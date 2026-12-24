//! What is known about the graphics card's memory. The smart setting watches how full it is and makes textures smaller only
//! when it runs out.
//!
//! The other settings tell the game that the graphics card has less memory than it does. Games that fit
//! their textures to the card then take less by themselves, whatever engine they are made with. What a game uses already is
//! told as it is.
//!
//! shortcut: a game that asks the driver itself (NVAPI, AGS) or that loads this file only after it asked for the card's size
//! still learns the real size; add those functions when a game turns up that needs them.
use super::{Guid, Hr, LIMIT, ORIGINAL, Ptr, SMART, com, hook, original, query, release, settings, slot, system_file};
use std::cell::Cell;
use std::ptr::null_mut;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::time::{Duration, Instant};

const FACTORY1: Guid = Guid(0x770aae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
const ADAPTER2: Guid = Guid(0x0aa1ae0a, 0xfa0e, 0x4b84, [0x86, 0x44, 0xe0, 0x5f, 0xf8, 0xe5, 0xac, 0xb5]);
const ADAPTER3: Guid = Guid(0x645967a4, 0x1392, 0x4310, [0xa7, 0x98, 0x80, 0x53, 0xce, 0x3e, 0x93, 0xfd]);
const ADAPTER4: Guid = Guid(0x3c8d99d1, 0x4fbf, 0x4181, [0xa8, 0x2c, 0xaf, 0x66, 0xbf, 0x7b, 0xd2, 0x4e]);
pub const SLOTS: usize = 19;
const LOCAL: i32 = 0;

/// Some games refuse to start on a card with less than 6 GB.
const LEAST_CARD: u64 = 6 << 30;
const LEAST_BUDGET: u64 = 4 << 30;

fn share(real: u64, limit: u32, least: u64) -> u64 {
    let part = match limit {
        512 | 1024 => real / 2,
        2048 => real / 4 * 3,
        _ => real,
    };
    part.max(least).min(real)
}
/// The smart limit changes while the game runs, but the card cannot.
fn told() -> u32 {
    if SMART.load(SeqCst) { 0 } else { LIMIT.load(SeqCst) }
}
/// The size of the whole card.
pub fn card(real: u64) -> u64 {
    share(real, told(), LEAST_CARD)
}
/// What Windows lets the game use at the moment.
pub fn budget(real: u64) -> u64 {
    share(real, told(), LEAST_BUDGET)
}

/// All versions of DXGI_ADAPTER_DESC begin like this.
#[repr(C)]
struct Desc {
    name: [u16; 128],
    numbers: [u32; 4],
    memory: usize,
}
#[repr(C)]
struct Memory {
    budget: u64,
    used: u64,
    reservable: u64,
    reserved: u64,
}

thread_local! {
    /// Windows answers some of these questions by asking itself another one, and only the game's own may be changed.
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

macro_rules! describe {
    ($($name:ident $index:literal)*) => {$(
        unsafe extern "system" fn $name(this: Ptr, out: *mut Desc) -> Hr {
            unsafe {
                let is_inner = ASKING.replace(true);
                let result = original!(super::ADAPTER + $index, (this, out) : (Ptr, *mut Desc) -> Hr);
                ASKING.set(is_inner);
                if result >= 0 && !is_inner && !out.is_null() {
                    (*out).memory = card((*out).memory as u64) as usize;
                }
                result
            }
        }
    )*};
}
describe! { describe 8 describe1 10 describe2 11 describe3 18 }

unsafe extern "system" fn memory(this: Ptr, node: u32, group: i32, out: *mut Memory) -> Hr {
    unsafe {
        let result = original!(super::ADAPTER + 14, (this, node, group, out) : (Ptr, u32, i32, *mut Memory) -> Hr);
        if result >= 0 && group == LOCAL && !out.is_null() {
            (*out).budget = budget((*out).budget).max((*out).reserved);
        }
        result
    }
}

/// The longest side that new textures may keep. Large steps wait until there is really little left.
fn step(used: u64, budget: u64) -> u32 {
    const TOO_LITTLE_TO_MATTER: u64 = 256 << 20; // then other programs fill the card, or it is one that the game doesn't use
    match used.saturating_mul(100) / budget.max(1) {
        _ if used < TOO_LITTLE_TO_MATTER => u32::MAX,
        0..70 => u32::MAX,
        70..80 => 2048,
        80..95 => 1024, // well before the end: many games have no larger textures than 2048, and those already loaded stay
        _ => 512,
    }
}

/// Windows gives a game less for a moment when the player looks at another window. As the limit never grows again, that has
/// to last before it counts. What the game itself fills counts at once.
#[derive(Default)]
struct Watch {
    most: u64,
    low_since: Option<Instant>,
}
impl Watch {
    fn limit(&mut self, used: u64, budget: u64, now: Instant) -> u32 {
        self.most = self.most.max(budget);
        let (sure, maybe) = (step(used, self.most), step(used, budget));
        if maybe == sure {
            self.low_since = None;
            return sure;
        }
        let since = *self.low_since.get_or_insert(now);
        if now.duration_since(since) >= Duration::from_secs(5) { maybe } else { sure }
    }
}

/// The bytes of the large DirectX 11 textures that exist, whether or not they have their memory already.
pub static PROMISED: AtomicU64 = AtomicU64::new(0);

/// Called before a large texture is made. The limit never grows again while the game runs: games copy mips from older
/// textures to newer ones, and an older texture must not miss one that the newer has.
/// shortcut: a texture made late and copied into one made early leaves that one's largest mips empty; follow the copies when
/// a game turns up that does this.
pub fn tighten() {
    static CARDS: LazyLock<Vec<(usize, Mutex<Watch>)>> = LazyLock::new(|| {
        let newer = unsafe { cards() }.into_iter().filter_map(|card| unsafe { query(card, &ADAPTER3) });
        newer.map(|card| (card as usize, Mutex::default())).collect()
    });
    let now = CARDS.iter().filter_map(|(card, watch)| {
        let mut memory = Memory { budget: 0, used: 0, reservable: 0, reserved: 0 };
        let result = unsafe { com!(*card as Ptr, 14, (0, LOCAL, &mut memory) : (u32, i32, *mut Memory) -> Hr) };
        (result >= 0 && memory.budget > 0).then_some((memory, watch))
    });
    // A PC can have two graphics cards. The game uses only the one it runs on.
    if let Some((memory, watch)) = now.max_by_key(|(memory, _)| memory.used) {
        let used = memory.used.max(PROMISED.load(SeqCst));
        let limit = watch.lock().unwrap_or_else(PoisonError::into_inner).limit(used, memory.budget, Instant::now());
        LIMIT.fetch_min(limit, SeqCst);
    }
}

unsafe fn cards() -> Vec<Ptr> {
    let mut cards = Vec::new();
    unsafe {
        let dxgi = system_file("dxgi.dll") as Ptr;
        let create = if dxgi.is_null() { 0 } else { super::GetProcAddress(dxgi, c"CreateDXGIFactory1".as_ptr()) };
        if create == 0 {
            return cards;
        }
        let mut factory = null_mut();
        std::mem::transmute::<usize, unsafe extern "system" fn(*const Guid, *mut Ptr) -> Hr>(create)(&FACTORY1, &mut factory);
        if factory.is_null() {
            return cards;
        }
        let next = |i| {
            let mut card = null_mut();
            com!(factory, 12, (i, &mut card) : (u32, *mut Ptr) -> Hr);
            (!card.is_null()).then_some(card)
        };
        cards.extend((0..).map_while(next));
        release(factory);
    }
    cards
}

/// All graphics cards are objects of the same class, so changing the first one's methods is enough.
unsafe fn hook_cards() -> Option<()> {
    unsafe {
        let all = cards();
        let adapter = *all.first()?;
        hook(adapter, 8, super::ADAPTER + 8, describe as *const () as usize);
        hook(adapter, 10, super::ADAPTER + 10, describe1 as *const () as usize);
        let newer = [(&ADAPTER2, 11, describe2 as *const () as usize), (&ADAPTER3, 14, memory as *const () as usize), (&ADAPTER4, 18, describe3 as *const () as usize)];
        for (guid, index, ours) in newer {
            if let Some(object) = query(adapter, guid) {
                hook(object, index, super::ADAPTER + index, ours);
                release(object);
            }
        }
        all.into_iter().for_each(|card| release(card));
        Some(())
    }
}

/// Games ask for the card's size before they create anything, so this begins when the game loads the file.
#[cfg(not(test))]
#[unsafe(no_mangle)]
extern "system" fn DllMain(_: Ptr, reason: u32, _: Ptr) -> i32 {
    const LOADED: u32 = 1;
    const DONE: &str = "OPTIAPP_VRAM_TELLS_LESS"; // up to three copies of this file are in a game, and only one may do it
    if reason == LOADED {
        settings();
        let this = std::process::id().to_string(); // programs that the game starts get its variables too
        if budget(u64::MAX) < u64::MAX && std::env::var(DONE).as_ref() != Ok(&this) && super::stay() {
            // SAFETY: Windows itself guards the variables of a program, and it loads one file at a time.
            unsafe { std::env::set_var(DONE, this) };
            // Nothing else may be loaded here; the thread begins once Windows is done with this file.
            let _ = std::thread::Builder::new().spawn(|| unsafe { hook_cards() }); // without it the game sees the real size
        }
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_less_memory_but_never_too_little() {
        const GB: u64 = 1 << 30;
        let told = |real: u64, limit| (share(real * GB, limit, LEAST_CARD) / GB, share(real * GB, limit, LEAST_BUDGET) / GB);
        assert_eq!([told(24, 4096), told(24, 2048), told(24, 1024)], [(24, 24), (18, 18), (12, 12)]);
        assert_eq!([told(8, 2048), told(8, 1024), told(4, 1024), told(24, 512)], [(6, 6), (6, 4), (4, 4), (12, 12)]);
    }

    #[test]
    fn acts_only_when_memory_runs_out() {
        const GB: u64 = 1 << 30;
        assert_eq!([0, 69, 70, 80, 94, 95, 130].map(|used| step(used * GB, 100 * GB)), [u32::MAX, u32::MAX, 2048, 1024, 1024, 512, 512]);
        assert_eq!(step(GB / 5, GB / 5), u32::MAX);
        let (mut watch, start) = (Watch::default(), Instant::now());
        let at = |seconds| start + Duration::from_secs(seconds);
        assert_eq!(watch.limit(5 * GB, 9 * GB, at(0)), u32::MAX);
        assert_eq!([1, 5].map(|s| watch.limit(5 * GB, 5 * GB, at(s))), [u32::MAX; 2], "less for a moment");
        assert_eq!(watch.limit(5 * GB, 9 * GB, at(6)), u32::MAX);
        assert_eq!([7, 11, 12].map(|s| watch.limit(5 * GB, 5 * GB, at(s))), [u32::MAX, u32::MAX, 512], "less for good");
        assert_eq!(watch.limit(8 * GB, 9 * GB, at(13)), 1024, "filled by the game");
    }

    /// Whatever graphics card this PC has: every way to ask must give the smaller number once.
    #[test]
    fn changes_what_windows_says() {
        let _alone = super::super::tests::ALONE.lock().unwrap();
        #[link(name = "dxgi", kind = "raw-dylib")]
        unsafe extern "system" {
            fn CreateDXGIFactory1(guid: *const Guid, out: *mut Ptr) -> Hr;
        }
        unsafe {
            let (mut factory, mut adapter) = (null_mut(), null_mut());
            assert!(CreateDXGIFactory1(&FACTORY1, &mut factory) >= 0);
            assert!(com!(factory, 12, (0, &mut adapter) : (u32, *mut Ptr) -> Hr) >= 0);
            let newest = query(adapter, &ADAPTER4).unwrap();
            let ask = || {
                let sizes = [(adapter, 8), (adapter, 10), (newest, 11), (newest, 18)].map(|(object, index)| {
                    let mut about = [0u64; 64];
                    assert!(com!(object, index, (about.as_mut_ptr()) : (*mut u64) -> Hr) >= 0);
                    (*about.as_ptr().cast::<Desc>()).memory as u64
                });
                let mut memory = Memory { budget: 0, used: 0, reservable: 0, reserved: 0 };
                assert!(com!(newest, 14, (0, 0, &mut memory) : (u32, i32, *mut Memory) -> Hr) >= 0);
                (sizes, memory.budget)
            };
            let before = ask();
            hook_cards().unwrap();
            settings(); // reads the missing file only once
            LIMIT.store(2048, SeqCst); // what the other tests use too
            let after = ask();
            assert_eq!(after.0, before.0.map(card), "the size of the card");
            SMART.store(true, SeqCst);
            assert_eq!(ask().0, before.0, "the smart limit is not told");
            SMART.store(false, SeqCst);
            assert!(after.1.abs_diff(budget(before.1)) < 1 << 28, "{} of {}", after.1, before.1); // other programs move it a little
            [newest, adapter, factory].into_iter().for_each(|o| release(o));
        }
    }
}
