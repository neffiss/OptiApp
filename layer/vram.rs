//! OptiApp's texture layer. It lies beside a game as d3d12.dll (vulkan.rs: vulkan-1.dll, direct3d11.rs: d3d11.dll) and hands everything to Windows' own
//! d3d12.dll, except that the largest pictures ("mips") of big textures get no video memory.
//!
//! Such a texture is created as a reserved resource: it keeps its size, layout and mip numbers, so copies, barriers and
//! DirectStorage go on working as the game wrote them. Only memory for the smaller mips is mapped. The hardware drops
//! writes to the rest (tiled resources tier 2), and views are told not to sample it. The size the game is told for its own
//! memory blocks shrinks as well, so games that place textures in blocks need fewer of them.
//!
//! The game is also told that the graphics card has less memory (budget.rs).
//!
//! build.rs compiles these files by themselves; they use nothing but the standard library.
#![allow(non_snake_case)] // the functions have the names Windows gave them
use std::collections::HashMap;
use std::ffi::{CStr, c_void};
use std::fs;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{LazyLock, Mutex, Once, PoisonError};

mod budget;
mod direct3d11;
mod spare;
mod vulkan;

type Ptr = *mut c_void;
type Hr = i32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleExW(flags: u32, name: *const c_void, module: *mut Ptr) -> i32;
    fn GetModuleFileNameW(module: Ptr, name: *mut u16, size: u32) -> u32;
    fn GetSystemDirectoryW(name: *mut u16, size: u32) -> u32;
    fn LoadLibraryW(name: *const u16) -> Ptr;
    fn GetProcAddress(module: Ptr, name: *const i8) -> usize;
    fn VirtualProtect(at: Ptr, size: usize, new: u32, old: *mut u32) -> i32;
}

#[repr(C)]
#[derive(PartialEq)]
struct Guid(u32, u16, u16, [u8; 8]);
/// Under this name a texture carries its `Kept` object.
const KEPT: Guid = Guid(0x5c1f7f0e, 0x3b0a, 0x4d56, [0x9c, 0x1e, 0x6f, 0x70, 0x74, 0x69, 0x41, 0x70]);
const IUNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const DEVICE4: Guid = Guid(0xe865df17, 0xa9ee, 0x46f9, [0xa4, 0x63, 0x30, 0x98, 0x31, 0x5a, 0xa2, 0xe5]);
const DEVICE8: Guid = Guid(0x9218e6bb, 0xf944, 0x4f7e, [0xa7, 0x5c, 0xb1, 0xb2, 0xc7, 0xb7, 0x01, 0xf3]);
const DEVICE10: Guid = Guid(0x517f8718, 0xaa66, 0x49f9, [0xb0, 0x2b, 0xa7, 0xab, 0x89, 0xc0, 0x60, 0x31]);
const DEVICE12: Guid = Guid(0x5af5c532, 0x4c91, 0x4cd0, [0xb5, 0x41, 0x15, 0xa4, 0x05, 0x39, 0x5f, 0xc5]);
const RESOURCE: Guid = Guid(0x696442be, 0xa72e, 0x4059, [0xbc, 0x79, 0x5b, 0x5c, 0x98, 0x04, 0x0f, 0xad]);
const RESOURCE2: Guid = Guid(0xbe36ec3b, 0xea85, 0x4aeb, [0xa4, 0x5a, 0xe9, 0xd7, 0x64, 0x04, 0xa4, 0x95]);
const HEAP: Guid = Guid(0x6b3b2502, 0x6e51, 0x45b3, [0x90, 0xee, 0x98, 0x84, 0x26, 0x5e, 0x8d, 0xf3]);
const QUEUE: Guid = Guid(0x0ec870a6, 0x5d7e, 0x4c22, [0x8c, 0xfc, 0x5b, 0xaa, 0xe0, 0x76, 0x16, 0xed]);
const FENCE: Guid = Guid(0x0a753dcf, 0xc4d8, 0x4b91, [0xad, 0xf6, 0xbe, 0x5a, 0x60, 0xd9, 0x5a, 0x76]);

/// D3D12_RESOURCE_DESC. D3D12_RESOURCE_DESC1 begins with the same fields.
#[repr(C)]
#[derive(Clone, Copy)]
struct Desc {
    dimension: i32,
    alignment: u64,
    width: u64,
    height: u32,
    depth: u16,
    mips: u16,
    format: i32,
    samples: [u32; 2],
    layout: i32,
    flags: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Desc1 {
    base: Desc,
    feedback: [u32; 3],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct HeapProperties {
    kind: i32,
    cpu_page: i32,
    pool: i32,
    nodes: [u32; 2],
}
#[repr(C)]
struct HeapDesc {
    size: u64,
    properties: HeapProperties,
    alignment: u64,
    flags: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    bytes: u64,
    alignment: u64,
}
#[repr(C)]
struct Place {
    offset: u64,
    alignment: u64,
    bytes: u64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct View {
    format: i32,
    dimension: i32,
    mapping: u32,
    // Unused, first mip, number of mips, then the plane and the lowest mip allowed; an array has two more fields between them.
    parts: [u32; 7],
}

const TILE: u64 = 65536;
const TEXTURE_2D: i32 = 3;
const LAYOUT_TILED: i32 = 2;

unsafe fn slot(object: Ptr, index: usize) -> *mut usize {
    unsafe { (*object.cast::<*mut usize>()).add(index) }
}

/// Calls a method of a COM object by its place in the method table.
macro_rules! com {
    ($object:expr, $index:expr, ($($arg:expr),*) : ($($kind:ty),*) -> $result:ty) => {
        std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, $($kind),*) -> $result>(*slot($object, $index))($object, $($arg),*)
    };
}

/// Calls what a hook replaced.
macro_rules! original {
    ($index:expr, ($($arg:expr),*) : ($($kind:ty),*) -> $result:ty) => {
        std::mem::transmute::<usize, unsafe extern "system" fn($($kind),*) -> $result>(ORIGINAL[$index].load(SeqCst))($($arg),*)
    };
}
use {com, original};

unsafe fn release(object: Ptr) {
    unsafe { com!(object, 2, () : () -> u32) };
}

unsafe fn query(object: Ptr, guid: &Guid) -> Option<Ptr> {
    let mut found = null_mut();
    unsafe { com!(object, 0, (guid, &mut found) : (*const Guid, *mut Ptr) -> Hr) };
    (!found.is_null()).then_some(found)
}

// ---- Which mips get no memory ----

static LIMIT: AtomicU32 = AtomicU32::new(0); // pixels; larger mips get no memory
static SMART: AtomicBool = AtomicBool::new(false); // the limit follows how full the memory is

/// The limit for a new texture with this longest side.
fn limit_for(side: u64) -> u32 {
    if side > 512 && SMART.load(SeqCst) {
        budget::tighten();
    }
    LIMIT.load(SeqCst)
}

/// Decided for each mip by its own size: games copy the mips they share from one texture to the next while streaming,
/// so the same picture must have memory in both. Shared with OptiApp's tests.
fn dropped(limit: u32, width: u64, height: u32, mips: u16) -> u32 {
    const SMALLEST: u64 = 512; // both sides fill at least one tile in every format below
    let height = u64::from(height);
    let all = 64 - width.max(height).max(1).leading_zeros();
    let mips = if mips == 0 { all } else { u32::from(mips) };
    let is_large = |mip: &u32| (width >> mip).max(height >> mip) > u64::from(limit) && (width >> mip).min(height >> mip) >= SMALLEST;
    (0..mips - 1).take_while(is_large).count() as u32
}

/// Whether the smaller mips of uncompressed textures come from the game's files. Other games may make them on the graphics card
/// from the largest one, which would be missing. Every exported Godot game for Windows has a section called "pck".
fn is_godot() -> bool {
    static ANSWER: LazyLock<bool> = LazyLock::new(|| {
        let mut game = null_mut();
        // SAFETY: Windows keeps the headers of the running program readable, and checked them when it started.
        unsafe {
            GetModuleHandleExW(2, null(), &mut game);
            has_section(game.cast(), b"pck\0\0\0\0\0")
        }
    });
    *ANSWER
}
unsafe fn has_section(program: *const u8, name: &[u8; 8]) -> bool {
    unsafe {
        let header = program.add(program.add(60).cast::<u32>().read_unaligned() as usize);
        let read = |at: usize| usize::from(header.add(at).cast::<u16>().read_unaligned());
        let (count, first) = (read(6), 24 + read(20));
        (0..count).any(|i| header.add(first + 40 * i).cast::<[u8; 8]>().read() == *name)
    }
}

/// BC1 to BC7, or uncompressed RGBA8, RG8 and R8.
fn is_picture(format: i32) -> bool {
    matches!(format, 70..=84 | 94..=99) || matches!(format, 27..=29 | 48 | 49 | 60 | 61) && is_godot()
}

/// D3D12_RESOURCE_FLAG_USE_TIGHT_ALIGNMENT only changes how closely textures are packed. Windows refuses it for textures made of tiles.
const TIGHT: u32 = 0x400;

/// Only ordinary pictures: nothing a game draws into, reads back or shares.
fn wanted(desc: &Desc) -> u32 {
    let is_plain = desc.dimension == TEXTURE_2D && desc.depth == 1 && desc.samples[0] == 1 && desc.layout == 0 && desc.flags & !TIGHT == 0;
    if !is_picture(desc.format) || !is_plain {
        return 0;
    }
    let limit = limit_for(desc.width.max(desc.height.into()));
    if limit > 0 { dropped(limit, desc.width, desc.height, desc.mips) } else { 0 }
}

/// What the memory of a texture looks like, in tiles of 64 KB.
#[derive(Clone, Copy)]
struct Plan {
    drop: u32,
    first: u32,
    tiles: u32,
}

type Shape = (usize, u64, u32, u16, i32, u32);
static PLANS: LazyLock<Mutex<HashMap<Shape, Option<Plan>>>> = LazyLock::new(Default::default);

unsafe fn plan(device: Ptr, desc: &Desc) -> Option<Plan> {
    let drop = wanted(desc);
    if drop == 0 {
        return None;
    }
    let shape = (device as usize, desc.width, desc.height, desc.mips, desc.format, drop);
    let mut plans = PLANS.lock().unwrap_or_else(PoisonError::into_inner);
    *plans.entry(shape).or_insert_with(|| unsafe {
        let texture = reserve(device, desc, Start::State(0), &RESOURCE)?;
        let (mut total, mut packed, mut count, mut first) = (0u32, [0u32; 3], 1u32, [0u32; 3]);
        com!(device, 42, (texture, &mut total, packed.as_mut_ptr(), null_mut(), &mut count, drop, first.as_mut_ptr()) : (Ptr, *mut u32, *mut u32, Ptr, *mut u32, u32, *mut u32) -> ());
        release(texture);
        let standard = packed[0] & 0xFF;
        (count == 1 && drop <= standard).then_some(())?;
        let first = if drop == standard { packed[2] } else { first[2] };
        (first > 0 && first < total).then_some(Plan { drop, first, tiles: total - first })
    })
}

// ---- What a texture carries ----

/// A COM object that lives as long as its texture, and keeps the texture's memory when that is ours.
#[repr(C)]
struct Kept {
    methods: *const [usize; 3],
    count: AtomicU32,
    drop: u32,
    heap: usize, // 0: the game's own memory
    saved: u64,
    promised: u64, // what a DirectX 11 texture takes on the card
}

static METHODS: LazyLock<[usize; 3]> = LazyLock::new(|| [kept_query as *const () as usize, kept_add as *const () as usize, kept_release as *const () as usize]);

unsafe extern "system" fn kept_query(this: Ptr, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        let is_known = *guid == IUNKNOWN;
        *out = if is_known { this } else { null_mut() };
        if !is_known {
            return 0x8000_4002u32 as Hr;
        }
        kept_add(this);
        0
    }
}
unsafe extern "system" fn kept_add(this: Ptr) -> u32 {
    unsafe { (*this.cast::<Kept>()).count.fetch_add(1, SeqCst) + 1 }
}
unsafe extern "system" fn kept_release(this: Ptr) -> u32 {
    unsafe {
        let left = (*this.cast::<Kept>()).count.fetch_sub(1, SeqCst) - 1;
        if left == 0 {
            let kept = Box::from_raw(this.cast::<Kept>());
            SAVED.fetch_sub(kept.saved, SeqCst);
            budget::PROMISED.fetch_sub(kept.promised, SeqCst);
            if kept.heap != 0 {
                release(kept.heap as Ptr);
            }
        }
        left
    }
}

/// The mips without memory and the texture's own memory, if this layer made it.
unsafe fn kept(texture: Ptr) -> Option<(u32, usize)> {
    unsafe { carried(texture, 3) }
}
/// `ask`: the place of GetPrivateData among the texture's methods.
unsafe fn carried(texture: Ptr, ask: usize) -> Option<(u32, usize)> {
    let (mut found, mut size) = (null_mut::<Kept>(), size_of::<Ptr>() as u32);
    unsafe {
        if texture.is_null() || com!(texture, ask, (&KEPT, &mut size, (&raw mut found).cast()) : (*const Guid, *mut u32, Ptr) -> Hr) < 0 || found.is_null() {
            return None;
        }
        let answer = ((*found).drop, (*found).heap);
        kept_release(found.cast()); // asking added a reference
        Some(answer)
    }
}

// ---- Making a texture ----

/// The older methods tell a texture's first state, the newer ones its first layout and other formats it may be read as.
#[derive(Clone, Copy)]
enum Start {
    State(u32),
    Layout(u32, u32, *const i32),
}

unsafe fn reserve(device: Ptr, desc: &Desc, start: Start, guid: *const Guid) -> Option<Ptr> {
    let desc = Desc { layout: LAYOUT_TILED, alignment: 0, flags: desc.flags & !TIGHT, ..*desc };
    let mut texture = null_mut();
    unsafe {
        match start {
            Start::State(state) => com!(device, 30, (&desc, state, null(), guid, &mut texture) : (*const Desc, u32, *const c_void, *const Guid, *mut Ptr) -> Hr),
            Start::Layout(layout, count, formats) => com!(device, 78, (&desc, layout, null(), null_mut(), count, formats, guid, &mut texture) : (*const Desc, u32, *const c_void, Ptr, u32, *const i32, *const Guid, *mut Ptr) -> Hr),
        };
    }
    (!texture.is_null()).then_some(texture)
}

/// Memory is mapped through a queue of our own, and the game gets the texture once that is done.
struct Mapper {
    queue: usize,
    fence: usize,
    value: u64,
}
static MAPPERS: LazyLock<Mutex<HashMap<usize, Mapper>>> = LazyLock::new(Default::default);

unsafe fn map(device: Ptr, texture: Ptr, plan: Plan, heap: Ptr, tile: u32) -> Option<()> {
    let mut mappers = MAPPERS.lock().unwrap_or_else(PoisonError::into_inner);
    unsafe {
        if !mappers.contains_key(&(device as usize)) {
            let (mut queue, mut fence) = (null_mut(), null_mut());
            let desc = [3u32, 0, 0, 0]; // a copy queue
            com!(device, 8, (desc.as_ptr(), &QUEUE, &mut queue) : (*const u32, *const Guid, *mut Ptr) -> Hr);
            com!(device, 36, (0, 0, &FENCE, &mut fence) : (u64, u32, *const Guid, *mut Ptr) -> Hr);
            if queue.is_null() || fence.is_null() {
                return None;
            }
            mappers.insert(device as usize, Mapper { queue: queue as usize, fence: fence as usize, value: 0 });
        }
        let mapper = mappers.get_mut(&(device as usize))?;
        let (queue, fence) = (mapper.queue as Ptr, mapper.fence as Ptr);
        let (start, region) = ([0u32, 0, 0, plan.drop], [plan.tiles, 0, 0, 0]); // counts on through all smaller mips
        com!(queue, 8, (texture, 1, start.as_ptr(), region.as_ptr(), heap, 1, null(), &tile, &plan.tiles, 0)
            : (Ptr, u32, *const u32, *const u32, Ptr, u32, *const u32, *const u32, *const u32, u32) -> ());
        mapper.value += 1;
        let signalled = com!(queue, 14, (fence, mapper.value) : (Ptr, u64) -> Hr);
        let waited = com!(fence, 9, (mapper.value, null_mut()) : (u64, Ptr) -> Hr); // without an event it waits here
        (signalled >= 0 && waited >= 0).then_some(())
    }
}

/// Our queue would otherwise keep a device alive that the driver gave up, and the game could not get a new one.
unsafe fn forget_lost_devices() {
    MAPPERS.lock().unwrap_or_else(PoisonError::into_inner).retain(|device, mapper| unsafe {
        let is_fine = com!(*device as Ptr, 37, () : () -> Hr) >= 0;
        if !is_fine {
            release(mapper.queue as Ptr);
            release(mapper.fence as Ptr);
        }
        is_fine
    });
}

/// `place`: the game's own block and the offset in it; otherwise the texture gets a block of its own.
unsafe fn make(device: Ptr, desc: &Desc, start: Start, place: Option<(Ptr, u64)>, node: [u32; 2], guid: *const Guid, out: *mut Ptr) -> Option<Hr> {
    unsafe {
        if out.is_null() {
            return None;
        }
        let plan = plan(device, desc)?;
        let bytes = u64::from(plan.tiles) * TILE;
        let (heap, offset) = match place {
            Some((heap, offset)) => {
                let mut about = std::mem::MaybeUninit::<HeapDesc>::uninit();
                com!(heap, 8, (about.as_mut_ptr()) : (*mut HeapDesc) -> *mut HeapDesc);
                let about = about.assume_init();
                if !is_video_memory(&about.properties) || !offset.is_multiple_of(TILE) || offset + bytes > about.size {
                    return None;
                }
                (heap, offset)
            }
            None => {
                let desc = HeapDesc { size: bytes, properties: HeapProperties { kind: 1, cpu_page: 0, pool: 0, nodes: node }, alignment: 0, flags: 0x44 }; // only for textures nobody draws into
                let mut heap = null_mut();
                com!(device, 28, (&desc, &HEAP, &mut heap) : (*const HeapDesc, *const Guid, *mut Ptr) -> Hr);
                if heap.is_null() {
                    return None;
                }
                (heap, 0)
            }
        };
        let give_up = |texture: Option<Ptr>| {
            texture.into_iter().for_each(|t| release(t));
            if place.is_none() {
                release(heap);
            }
        };
        let Some(texture) = reserve(device, desc, start, guid) else {
            give_up(None);
            return None;
        };
        if map(device, texture, plan, heap, (offset / TILE) as u32).is_none() {
            give_up(Some(texture));
            return None;
        }
        let saved = u64::from(plan.first) * TILE;
        let own = if place.is_none() { heap as usize } else { 0 };
        let object = Box::into_raw(Box::new(Kept { methods: &*METHODS, count: AtomicU32::new(1), drop: plan.drop, heap: own, saved, promised: 0 }));
        SAVED.fetch_add(saved, SeqCst);
        let carried = com!(texture, 5, (&KEPT, object.cast()) : (*const Guid, Ptr) -> Hr);
        hook_resource(texture);
        kept_release(object.cast()); // the texture has its own reference now
        if carried < 0 {
            release(texture);
            return None;
        }
        COUNT.fetch_add(1, SeqCst);
        PEAK.fetch_max(SAVED.load(SeqCst), SeqCst);
        *out = texture;
        Some(0)
    }
}

/// Ordinary memory of the graphics card that the processor cannot see. Some engines spell it as "custom".
fn is_video_memory(p: &HeapProperties) -> bool {
    p.kind == 1 || p.kind == 4 && p.cpu_page == 1 && p.pool != 1
}

unsafe fn make_committed(device: Ptr, heap: *const HeapProperties, flags: u32, desc: *const Desc, start: Start, session: Ptr, guid: *const Guid, out: *mut Ptr) -> Option<Hr> {
    const NOT_ZEROED: u32 = 0x1000;
    unsafe {
        let (heap, desc) = (heap.as_ref()?, desc.as_ref()?);
        let is_plain = is_video_memory(heap) && flags & !NOT_ZEROED == 0 && session.is_null();
        is_plain.then_some(())?;
        let state = if let Start::State(state) = start { state } else { 0 };
        make(device, desc, start, None, heap.nodes, guid, out).or_else(|| spare::make(device, heap, desc, state, guid, out))
    }
}

// ---- Hooks ----

const DEVICE_SLOTS: usize = 81;
const DIRECT3D11: usize = DEVICE_SLOTS + 20; // the resource's methods follow the device's, then come those of DirectX 11
const ADAPTER: usize = DIRECT3D11 + 75; // and last the graphics card's
static ORIGINAL: [AtomicUsize; ADAPTER + budget::SLOTS] = [const { AtomicUsize::new(0) }; ADAPTER + budget::SLOTS];

/// Replaces one method. shortcut: objects of another class than the first one stay as they are, so a second, different graphics driver layer is not covered.
unsafe fn hook(object: Ptr, index: usize, known: usize, ours: usize) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(()); // another thread would write-protect the page again too early
    let _alone = ONE_AT_A_TIME.lock();
    unsafe {
        let at = slot(object, index);
        let now = *at;
        if now == ours || ORIGINAL[known].compare_exchange(0, now, SeqCst, SeqCst).is_err_and(|o| o != now) {
            return;
        }
        let mut old = 0;
        if VirtualProtect(at.cast(), size_of::<usize>(), 4, &mut old) != 0 {
            (*at.cast::<AtomicUsize>()).store(ours, SeqCst);
            VirtualProtect(at.cast(), size_of::<usize>(), old, &mut old);
        }
    }
}

unsafe fn hook_device(device: Ptr) {
    unsafe {
        let mut options = [0u32; 15];
        com!(device, 13, (0, options.as_mut_ptr(), 60) : (i32, *mut u32, u32) -> Hr);
        if options[TIER] < 2 || LIMIT.load(SeqCst) == 0 {
            return;
        }
        if !stay() {
            return;
        }
        // Making comes before sizes: a game must never be told the smaller size of a texture that would then be made in full.
        let steps: [(Option<&Guid>, &[(usize, usize)]); 5] = [
            (None, &[(18, view as *const () as usize), (27, committed as *const () as usize), (29, placed as *const () as usize), (34, resident as *const () as usize), (35, evict as *const () as usize)]),
            (Some(&DEVICE4), &[(53, committed1 as *const () as usize), (50, enqueue_resident as *const () as usize), (46, priority as *const () as usize)]),
            (Some(&DEVICE8), &[(69, committed2 as *const () as usize), (70, placed1 as *const () as usize)]),
            (Some(&DEVICE10), &[(76, committed3 as *const () as usize), (77, placed2 as *const () as usize)]),
            (None, &[(25, sizes as *const () as usize)]),
        ];
        let sizes: [(&Guid, usize, usize); 3] = [(&DEVICE4, 56, sizes1 as *const () as usize), (&DEVICE8, 68, sizes2 as *const () as usize), (&DEVICE12, 80, sizes3 as *const () as usize)];
        let later = sizes.iter().map(|(guid, index, ours)| (Some(*guid), vec![(*index, *ours)]));
        for (guid, methods) in steps.iter().map(|(guid, m)| (*guid, m.to_vec())).chain(later) {
            let Some(object) = guid.map_or(Some(device), |g| query(device, g)) else { continue };
            for (index, ours) in methods {
                hook(object, index, index, ours);
            }
            if guid.is_some() {
                release(object);
            }
        }
        start_report();
    }
}
const TIER: usize = 3; // TiledResourcesTier in D3D12_FEATURE_DATA_D3D12_OPTIONS

unsafe fn hook_resource(texture: Ptr) {
    unsafe {
        hook(texture, 10, DEVICE_SLOTS + 10, describe as *const () as usize);
        hook(texture, 14, DEVICE_SLOTS + 14, heap_properties as *const () as usize);
        if let Some(newer) = query(texture, &RESOURCE2) {
            hook(newer, 16, DEVICE_SLOTS + 16, describe1 as *const () as usize);
            release(newer);
        }
    }
}

unsafe extern "system" fn committed(this: Ptr, heap: *const HeapProperties, flags: u32, desc: *const Desc, state: u32, clear: Ptr, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_committed(this, heap, flags, desc, Start::State(state), null_mut(), guid, out)
            .unwrap_or_else(|| original!(27, (this, heap, flags, desc, state, clear, guid, out) : (Ptr, *const HeapProperties, u32, *const Desc, u32, Ptr, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe extern "system" fn committed1(this: Ptr, heap: *const HeapProperties, flags: u32, desc: *const Desc, state: u32, clear: Ptr, session: Ptr, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_committed(this, heap, flags, desc, Start::State(state), session, guid, out)
            .unwrap_or_else(|| original!(53, (this, heap, flags, desc, state, clear, session, guid, out) : (Ptr, *const HeapProperties, u32, *const Desc, u32, Ptr, Ptr, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe extern "system" fn committed2(this: Ptr, heap: *const HeapProperties, flags: u32, desc: *const Desc1, state: u32, clear: Ptr, session: Ptr, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_committed(this, heap, flags, plain(desc), Start::State(state), session, guid, out)
            .unwrap_or_else(|| original!(69, (this, heap, flags, desc, state, clear, session, guid, out) : (Ptr, *const HeapProperties, u32, *const Desc1, u32, Ptr, Ptr, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe extern "system" fn committed3(this: Ptr, heap: *const HeapProperties, flags: u32, desc: *const Desc1, layout: u32, clear: Ptr, session: Ptr, count: u32, formats: *const i32, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_committed(this, heap, flags, plain(desc), Start::Layout(layout, count, formats), session, guid, out)
            .unwrap_or_else(|| original!(76, (this, heap, flags, desc, layout, clear, session, count, formats, guid, out) : (Ptr, *const HeapProperties, u32, *const Desc1, u32, Ptr, Ptr, u32, *const i32, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe extern "system" fn placed(this: Ptr, heap: Ptr, offset: u64, desc: *const Desc, state: u32, clear: Ptr, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_placed(this, heap, offset, desc, Start::State(state), guid, out)
            .unwrap_or_else(|| original!(29, (this, heap, offset, desc, state, clear, guid, out) : (Ptr, Ptr, u64, *const Desc, u32, Ptr, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe extern "system" fn placed1(this: Ptr, heap: Ptr, offset: u64, desc: *const Desc1, state: u32, clear: Ptr, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_placed(this, heap, offset, plain(desc), Start::State(state), guid, out)
            .unwrap_or_else(|| original!(70, (this, heap, offset, desc, state, clear, guid, out) : (Ptr, Ptr, u64, *const Desc1, u32, Ptr, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe extern "system" fn placed2(this: Ptr, heap: Ptr, offset: u64, desc: *const Desc1, layout: u32, clear: Ptr, count: u32, formats: *const i32, guid: *const Guid, out: *mut Ptr) -> Hr {
    unsafe {
        make_placed(this, heap, offset, plain(desc), Start::Layout(layout, count, formats), guid, out)
            .unwrap_or_else(|| original!(77, (this, heap, offset, desc, layout, clear, count, formats, guid, out) : (Ptr, Ptr, u64, *const Desc1, u32, Ptr, u32, *const i32, *const Guid, *mut Ptr) -> Hr))
    }
}
unsafe fn make_placed(device: Ptr, heap: Ptr, offset: u64, desc: *const Desc, start: Start, guid: *const Guid, out: *mut Ptr) -> Option<Hr> {
    unsafe { make(device, desc.as_ref()?, start, Some((heap, offset)).filter(|(h, _)| !h.is_null()), [0; 2], guid, out) }
}

/// The older description inside a newer one. The field after it means nothing for a picture, and Godot leaves random numbers there.
fn plain(desc: *const Desc1) -> *const Desc {
    desc.cast()
}

/// The sizes of several textures one after the other. `ask` gets the size of one from Windows.
unsafe fn all_sizes(device: Ptr, count: u32, desc: impl Fn(usize) -> *const Desc, places: *mut Place, ask: impl Fn(usize) -> Size) -> Option<Size> {
    unsafe {
        let plans: Vec<_> = (0..count as usize).map(|i| desc(i).as_ref().and_then(|d| plan(device, d))).collect();
        plans.iter().any(Option::is_some).then_some(())?;
        let mut all = Size { bytes: 0, alignment: TILE };
        for (i, plan) in plans.iter().enumerate() {
            let one = plan.map_or_else(|| ask(i), |p| Size { bytes: u64::from(p.tiles) * TILE, alignment: TILE });
            if one.bytes == u64::MAX {
                return Some(one); // Windows calls the description invalid
            }
            let offset = all.bytes.next_multiple_of(one.alignment.max(1));
            if !places.is_null() {
                places.add(i).write(Place { offset, alignment: one.alignment, bytes: one.bytes });
            }
            all = Size { bytes: offset + one.bytes, alignment: all.alignment.max(one.alignment) };
        }
        all.bytes = all.bytes.next_multiple_of(all.alignment);
        Some(all)
    }
}

// A method that returns a structure gets the place for it after `this`, and returns that place.
unsafe extern "system" fn sizes(this: Ptr, out: *mut Size, mask: u32, count: u32, descs: *const Desc) -> *mut Size {
    unsafe {
        let ask = |count: u32, descs: *const Desc, out: *mut Size| original!(25, (this, out, mask, count, descs) : (Ptr, *mut Size, u32, u32, *const Desc) -> *mut Size);
        let one = |i: usize| {
            let mut size = Size { bytes: 0, alignment: 0 };
            ask(1, descs.add(i), &mut size);
            size
        };
        match all_sizes(this, count, |i| descs.add(i), null_mut(), one) {
            Some(size) => out.write(size),
            None => return ask(count, descs, out),
        }
        out
    }
}
unsafe extern "system" fn sizes1(this: Ptr, out: *mut Size, mask: u32, count: u32, descs: *const Desc, places: *mut Place) -> *mut Size {
    unsafe {
        let ask = |count: u32, descs: *const Desc, places: *mut Place, out: *mut Size| original!(56, (this, out, mask, count, descs, places) : (Ptr, *mut Size, u32, u32, *const Desc, *mut Place) -> *mut Size);
        let one = |i: usize| {
            let mut size = Size { bytes: 0, alignment: 0 };
            ask(1, descs.add(i), null_mut(), &mut size);
            size
        };
        match all_sizes(this, count, |i| descs.add(i), places, one) {
            Some(size) => out.write(size),
            None => return ask(count, descs, places, out),
        }
        out
    }
}
unsafe extern "system" fn sizes2(this: Ptr, out: *mut Size, mask: u32, count: u32, descs: *const Desc1, places: *mut Place) -> *mut Size {
    unsafe {
        let ask = |count: u32, descs: *const Desc1, places: *mut Place, out: *mut Size| original!(68, (this, out, mask, count, descs, places) : (Ptr, *mut Size, u32, u32, *const Desc1, *mut Place) -> *mut Size);
        let one = |i: usize| {
            let mut size = Size { bytes: 0, alignment: 0 };
            ask(1, descs.add(i), null_mut(), &mut size);
            size
        };
        match all_sizes(this, count, |i| plain(descs.add(i)), places, one) {
            Some(size) => out.write(size),
            None => return ask(count, descs, places, out),
        }
        out
    }
}
unsafe extern "system" fn sizes3(this: Ptr, out: *mut Size, mask: u32, count: u32, descs: *const Desc1, counts: *const u32, formats: *const *const i32, places: *mut Place) -> *mut Size {
    type Ask = unsafe extern "system" fn(Ptr, *mut Size, u32, u32, *const Desc1, *const u32, *const *const i32, *mut Place) -> *mut Size;
    unsafe {
        let real = std::mem::transmute::<usize, Ask>(ORIGINAL[80].load(SeqCst));
        let one = |i: usize| {
            let mut size = Size { bytes: 0, alignment: 0 };
            let (counts, formats) = (if counts.is_null() { null() } else { counts.add(i) }, if formats.is_null() { null() } else { formats.add(i) });
            real(this, &mut size, mask, 1, descs.add(i), counts, formats, null_mut());
            size
        };
        match all_sizes(this, count, |i| plain(descs.add(i)), places, one) {
            Some(size) => out.write(size),
            None => return real(this, out, mask, count, descs, counts, formats, places),
        }
        out
    }
}

/// Where views begin and which mip they may not go below, for a texture whose first `drop` mips have no memory.
fn limited(first: u32, count: u32, lowest: f32, drop: u32) -> (u32, u32, f32) {
    let end = first.saturating_add(count); // a count of u32::MAX means "all"
    match first {
        0 if drop > 0 && end > drop => (0, count, lowest.max(drop as f32)), // shaders still see the full size
        _ => {
            let (first, count) = beyond(first, count, drop);
            (first, count, lowest)
        }
    }
}
/// The mips of a view without the first `drop`, but at least one.
fn beyond(first: u32, count: u32, drop: u32) -> (u32, u32) {
    match first.saturating_add(count) {
        _ if first >= drop => (first, count),
        u32::MAX => (drop, u32::MAX),
        end => (drop, end.saturating_sub(drop).max(1)),
    }
}

unsafe extern "system" fn view(this: Ptr, texture: Ptr, desc: *const View, handle: usize) {
    const TEXTURE: i32 = 4;
    const ARRAY: i32 = 5;
    unsafe {
        let real = |desc: *const View| original!(18, (this, texture, desc, handle) : (Ptr, Ptr, *const View, usize) -> ());
        let Some((drop, _)) = kept(texture) else { return real(desc) };
        let mut changed = match desc.as_ref() {
            Some(desc) => *desc,
            None => {
                let mut about = std::mem::MaybeUninit::<Desc>::uninit();
                com!(texture, 10, (about.as_mut_ptr()) : (*mut Desc) -> *mut Desc);
                View { format: about.assume_init().format, dimension: TEXTURE, mapping: 0x1688, parts: [0, 0, u32::MAX, 0, 0, 0, 0] }
            }
        };
        let lowest = match changed.dimension {
            TEXTURE => 4,
            ARRAY => 6,
            _ => return real(desc),
        };
        let p = &mut changed.parts;
        let (first, count, clamp) = limited(p[1], p[2], f32::from_bits(p[lowest]), drop);
        (p[1], p[2], p[lowest]) = (first, count, clamp.to_bits());
        real(&changed);
    }
}

/// A reserved texture has no memory of its own that could be moved in or out: the memory we made for it is meant.
unsafe fn with_memory(count: u32, objects: *const Ptr) -> Vec<Ptr> {
    unsafe {
        let objects = if objects.is_null() { &[] } else { std::slice::from_raw_parts(objects, count as usize) };
        objects.iter().map(|o| kept(*o).filter(|(_, heap)| *heap != 0).map_or(*o, |(_, heap)| heap as Ptr)).collect()
    }
}
unsafe extern "system" fn resident(this: Ptr, count: u32, objects: *const Ptr) -> Hr {
    unsafe { original!(34, (this, count, with_memory(count, objects).as_ptr()) : (Ptr, u32, *const Ptr) -> Hr) }
}
unsafe extern "system" fn evict(this: Ptr, count: u32, objects: *const Ptr) -> Hr {
    unsafe { original!(35, (this, count, with_memory(count, objects).as_ptr()) : (Ptr, u32, *const Ptr) -> Hr) }
}
unsafe extern "system" fn priority(this: Ptr, count: u32, objects: *const Ptr, values: *const u32) -> Hr {
    unsafe { original!(46, (this, count, with_memory(count, objects).as_ptr(), values) : (Ptr, u32, *const Ptr, *const u32) -> Hr) }
}
unsafe extern "system" fn enqueue_resident(this: Ptr, flags: u32, count: u32, objects: *const Ptr, fence: Ptr, value: u64) -> Hr {
    unsafe { original!(50, (this, flags, count, with_memory(count, objects).as_ptr(), fence, value) : (Ptr, u32, u32, *const Ptr, Ptr, u64) -> Hr) }
}

// The game reads back what it asked for: some make their next texture from this answer.
unsafe extern "system" fn describe(this: Ptr, out: *mut Desc) -> *mut Desc {
    unsafe {
        let out = original!(DEVICE_SLOTS + 10, (this, out) : (Ptr, *mut Desc) -> *mut Desc);
        if (*out).layout == LAYOUT_TILED && kept(this).is_some() {
            (*out).layout = 0;
        }
        out
    }
}
unsafe extern "system" fn describe1(this: Ptr, out: *mut Desc1) -> *mut Desc1 {
    unsafe {
        let out = original!(DEVICE_SLOTS + 16, (this, out) : (Ptr, *mut Desc1) -> *mut Desc1);
        if (*out).base.layout == LAYOUT_TILED && kept(this).is_some() {
            (*out).base.layout = 0;
        }
        out
    }
}
unsafe extern "system" fn heap_properties(this: Ptr, properties: *mut HeapProperties, flags: *mut u32) -> Hr {
    unsafe {
        if kept(this).is_none() {
            return original!(DEVICE_SLOTS + 14, (this, properties, flags) : (Ptr, *mut HeapProperties, *mut u32) -> Hr);
        }
        if let Some(p) = properties.as_mut() {
            *p = HeapProperties { kind: 1, cpu_page: 0, pool: 0, nodes: [1, 1] };
        }
        if let Some(f) = flags.as_mut() {
            *f = 0;
        }
        0
    }
}

// ---- Settings, and what OptiApp shows afterwards ----

static SAVED: AtomicU64 = AtomicU64::new(0); // bytes, by the textures and buffers that exist now
static PEAK: AtomicU64 = AtomicU64::new(0);
static COUNT: AtomicU64 = AtomicU64::new(0);

/// The number OptiApp wrote beside the game.
fn settings() {
    static SETTINGS: Once = Once::new();
    SETTINGS.call_once(|| {
        let limit = fs::read_to_string(beside("OptiApp-VRAM.txt")).ok().and_then(|t| t.trim().parse().ok());
        const SMART_SETTING: u32 = 1;
        SMART.store(limit == Some(SMART_SETTING), SeqCst);
        LIMIT.store(if limit == Some(SMART_SETTING) { u32::MAX } else { limit.unwrap_or(0) }, SeqCst);
    });
}

/// Some games try a graphics system once and unload it again, but hooks and the report go on. This file must then stay too.
fn stay() -> bool {
    const BY_ADDRESS_FOR_EVER: u32 = 4 | 1;
    // SAFETY: the flag says that the name is an address inside this file.
    unsafe { GetModuleHandleExW(BY_ADDRESS_FOR_EVER, stay as *const () as *const c_void, &mut null_mut()) != 0 }
}

fn start_report() {
    static REPORT: Once = Once::new();
    REPORT.call_once(|| {
        std::thread::spawn(report);
    });
}

/// Beside this file, whatever it is called.
fn beside(name: &str) -> PathBuf {
    let mut path = [0u16; 1024];
    let mut module = null_mut();
    // SAFETY: the flags say that the name is an address inside this file, and that its use is not counted.
    let len = unsafe {
        GetModuleHandleExW(4 | 2, beside as *const () as *const c_void, &mut module);
        GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32)
    };
    PathBuf::from(String::from_utf16_lossy(&path[..len as usize])).with_file_name(name)
}

/// Megabytes saved at best and textures made smaller, whenever that changed.
fn report() {
    let mut last = None;
    loop {
        let (peak, count) = (PEAK.load(SeqCst), COUNT.load(SeqCst));
        if last != Some((peak >> 20, count)) {
            last = Some((peak >> 20, count));
            // A game can use both graphics systems, and each has its own copy of this file. The one that saved nothing keeps quiet.
            const OTHER: &str = "OPTIAPP_VRAM_HAS_TEXTURES";
            if peak > 0 {
                // SAFETY: Windows itself guards the variables of a program.
                unsafe { std::env::set_var(OTHER, "1") };
            } else if std::env::var_os(OTHER).is_some() {
                continue;
            }
            let _ = fs::write(beside("OptiApp-VRAM.log"), format!("{} {count}", peak >> 20)); // the game goes on without a report
        }
        std::thread::sleep(std::time::Duration::from_secs(5));
    }
}

// ---- Standing in for d3d12.dll ----

/// Loads Windows' own file of that name.
fn system_file(name: &str) -> usize {
    let mut path = [0u16; 300];
    // SAFETY: the path has room for the folder, and the name with its end is added behind it.
    unsafe {
        let len = GetSystemDirectoryW(path.as_mut_ptr(), 260) as usize;
        format!("\\{name}").encode_utf16().enumerate().for_each(|(i, c)| path[len + i] = c);
        LoadLibraryW(path.as_ptr()) as usize
    }
}

fn real(name: &CStr) -> usize {
    static REAL: LazyLock<usize> = LazyLock::new(|| system_file("d3d12.dll"));
    // SAFETY: the name ends with a zero.
    unsafe { GetProcAddress(*REAL as Ptr, name.as_ptr().cast()) }
}

/// Games ask for some of these by number, so they need the numbers they have in Windows' own file.
macro_rules! exports {
    ($($name:ident $($number:literal)?)*) => {
        #[cfg(not(test))]
        const _: () = {
            const TEXT: &str = concat!($(" /EXPORT:", stringify!($name), "=OptiApp_", stringify!($name) $(, ",@", $number)?),*);
            #[used]
            #[unsafe(link_section = ".drectve")]
            static EXPORTS: [u8; TEXT.len()] = *TEXT.as_bytes().as_array().unwrap();
        };
    };
}
use exports;

/// Every other function jumps on through its address in `to`, so its arguments need not be known. At first those addresses
/// lead to `first`, which looks all of them up and jumps again.
macro_rules! jump_on {
    ($($name:ident $($number:literal)?)*) => {
        #[allow(non_upper_case_globals)] // it holds an address for each function under its own name
        mod to {
            use super::*;
            $(pub static $name: AtomicPtr<c_void> = AtomicPtr::new(first as *const () as *mut c_void);)*
        }
        extern "system" fn look_up() {
            $(
                let found = real(CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).unwrap());
                to::$name.store(if found == 0 { missing as *const () as Ptr } else { found as Ptr }, SeqCst);
            )*
        }
        $(
            #[unsafe(naked)]
            #[unsafe(export_name = concat!("OptiApp_", stringify!($name)))]
            unsafe extern "system" fn $name() {
                naked_asm!("lea rax, [rip + {to}]", "jmp qword ptr [rax]", to = sym to::$name)
            }
        )*
        /// Keeps the arguments in whole-number registers. The first call a game makes never has one in the others:
        /// it can only create something or ask what there is.
        #[unsafe(naked)]
        unsafe extern "system" fn first() {
            naked_asm!(
                "push rcx", "push rdx", "push r8", "push r9", "push rax", "sub rsp, 32",
                "call {look_up}",
                "add rsp, 32", "pop rax", "pop r9", "pop r8", "pop rdx", "pop rcx",
                "jmp qword ptr [rax]",
                look_up = sym look_up
            )
        }
        exports! { $($name $($number)?)* }
    };
}
use jump_on;

exports! {
    D3D12CreateDevice 101 D3D12GetDebugInterface 102 D3D12CoreCreateLayeredDevice 103 D3D12CoreGetLayeredDeviceSize 104
    D3D12CoreRegisterLayers 105 D3D12CreateRootSignatureDeserializer 106 D3D12CreateVersionedRootSignatureDeserializer 107
    D3D12EnableExperimentalFeatures 109 D3D12GetInterface 110 D3D12SerializeRootSignature 115 D3D12SerializeVersionedRootSignature 116
}

#[unsafe(export_name = "OptiApp_D3D12CreateDevice")]
pub unsafe extern "system" fn D3D12CreateDevice(adapter: Ptr, level: i32, guid: *const c_void, out: *mut Ptr) -> i32 {
    settings();
    unsafe {
        let real = real(c"D3D12CreateDevice");
        if real == 0 {
            return 0x8000_4005u32 as Hr;
        }
        forget_lost_devices();
        let result = std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, i32, *const c_void, *mut Ptr) -> Hr>(real)(adapter, level, guid, out);
        if result >= 0 && !out.is_null() && !(*out).is_null() {
            hook_device(*out);
        }
        result
    }
}

/// Hands a call on as it came. All of these take whole numbers and addresses only.
macro_rules! hand_on {
    ($($name:ident)*) => {$(
        #[unsafe(export_name = concat!("OptiApp_", stringify!($name)))]
        pub unsafe extern "system" fn $name(a: usize, b: usize, c: usize, d: usize, e: usize, f: usize) -> usize {
            // SAFETY: CStr::from_bytes_with_nul checks the end; surplus arguments do no harm in this calling convention.
            let real = real(CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).unwrap());
            if real == 0 {
                return 0x8000_4005; // E_FAIL
            }
            unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize>(real)(a, b, c, d, e, f) }
        }
    )*};
}
hand_on! {
    D3D12GetDebugInterface D3D12GetInterface D3D12SerializeRootSignature D3D12SerializeVersionedRootSignature
    D3D12CreateRootSignatureDeserializer D3D12CreateVersionedRootSignatureDeserializer D3D12EnableExperimentalFeatures
    D3D12CoreCreateLayeredDevice D3D12CoreGetLayeredDeviceSize D3D12CoreRegisterLayers
}

#[cfg(test)]
mod tests {
    use super::*;
    pub static ALONE: Mutex<()> = Mutex::new(()); // both tests of a texture count what is saved

    #[test]
    fn finds_a_section_of_the_program() {
        let mut game = null_mut();
        // SAFETY: the running test program stays where it is.
        unsafe {
            GetModuleHandleExW(2, null(), &mut game);
            assert!(has_section(game.cast(), b".text\0\0\0"));
        }
        assert!(!is_godot());
    }

    #[test]
    fn chooses_the_mips_and_views() {
        assert_eq!(dropped(2048, 4096, 4096, 13), 1);
        assert_eq!(dropped(1024, 4096, 4096, 0), 2, "0 stands for all mips");
        assert_eq!(dropped(2048, 2048, 2048, 12), 0);
        assert_eq!([dropped(512, 2048, 2048, 12), dropped(512, 1024, 512, 11), dropped(512, 512, 512, 10)], [2, 1, 0]);
        assert_eq!(dropped(1024, 8192, 8192, 1), 0, "a picture without smaller mips stays");
        assert_eq!(dropped(1024, 8192, 256, 14), 0, "too narrow to fill tiles");
        assert_eq!(limited(0, u32::MAX, 0.0, 1), (0, u32::MAX, 1.0));
        assert_eq!(limited(0, 1, 0.0, 1), (1, 1, 0.0), "only the missing mip: the next one instead");
        assert_eq!(limited(1, 3, 0.0, 2), (2, 2, 0.0));
        assert_eq!(limited(3, 2, 0.0, 2), (3, 2, 0.0));
    }

    /// With the graphics card that Windows imitates with the processor.
    #[test]
    fn makes_a_texture_smaller() {
        #[link(name = "dxgi", kind = "raw-dylib")]
        unsafe extern "system" {
            fn CreateDXGIFactory2(flags: u32, guid: *const Guid, out: *mut Ptr) -> Hr;
        }
        const FACTORY4: Guid = Guid(0x1bc6ea02, 0xef36, 0x464f, [0xbf, 0x0c, 0x21, 0xca, 0x39, 0xe5, 0x16, 0x8a]);
        const DEVICE: Guid = Guid(0x189819f1, 0x1db6, 0x4b57, [0xbe, 0x54, 0x18, 0x21, 0x33, 0x9b, 0x85, 0xf7]);
        let _alone = ALONE.lock().unwrap();
        unsafe {
            let (mut factory, mut adapter, mut device, mut texture) = (null_mut(), null_mut(), null_mut(), null_mut());
            assert!(CreateDXGIFactory2(0, &FACTORY4, &mut factory) >= 0);
            assert!(com!(factory, 27, (&IUNKNOWN, &mut adapter) : (*const Guid, *mut Ptr) -> Hr) >= 0);
            assert!(D3D12CreateDevice(adapter, 0xB000, std::ptr::from_ref(&DEVICE).cast(), &mut device) >= 0);
            LIMIT.store(2048, SeqCst); // there is no settings file beside the tests
            hook_device(device);
            let desc = Desc { dimension: TEXTURE_2D, alignment: 0, width: 4096, height: 4096, depth: 1, mips: 0, format: 98, samples: [1, 0], layout: 0, flags: TIGHT };
            let mut size = Size { bytes: 0, alignment: 0 };
            com!(device, 25, (&mut size, 0, 1, &desc) : (*mut Size, u32, u32, *const Desc) -> *mut Size);
            assert!(size.bytes > 5 << 20 && size.bytes < 6 << 20, "{} instead of 21 MB", size.bytes);
            let heap = HeapProperties { kind: 1, cpu_page: 0, pool: 0, nodes: [0; 2] };
            let made = com!(device, 27, (&heap, 0, &desc, 0, null_mut(), &RESOURCE, &mut texture) : (*const HeapProperties, u32, *const Desc, u32, Ptr, *const Guid, *mut Ptr) -> Hr);
            assert!(made >= 0 && kept(texture).is_some_and(|(drop, heap)| drop == 1 && heap != 0));
            let mut told = desc;
            com!(texture, 10, (&mut told) : (*mut Desc) -> *mut Desc);
            assert_eq!((told.width, told.mips, told.layout), (4096, 13, 0), "the game sees what it asked for");
            assert!(SAVED.load(SeqCst) == 16 << 20 && com!(device, 37, () : () -> Hr) >= 0);
            release(texture);
            assert_eq!(SAVED.load(SeqCst), 0);
        }
    }
}
