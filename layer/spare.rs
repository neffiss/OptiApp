//! Large buffers that a game asks for but mostly leaves empty. When the card is nearly full, parts of them that have stayed
//! zero for a while move to the PC's memory. What the game writes there later is kept; that part is only slower.
//!
//! Such a buffer is a reserved resource over parts with memory of their own. The parts are looked at through buffers of ours
//! that lie in the same memory, so the game's own object is only used to map them.
//! shortcut: a part that the game starts to use in the same moment as it moves can read as zero for up to a second; move only
//! between frames when a game shows it.
//! shortcut: a part never comes back to the card, because it could be written during the copy; add that when a game fills one later.
use super::{Desc, FENCE, Guid, HEAP, HeapDesc, HeapProperties, Hr, KEPT, Kept, LIMIT, METHODS, ORIGINAL, PEAK, Ptr, QUEUE, RESOURCE, SAVED, SMART, TIGHT, TILE, budget, com, hook_resource, kept_release, original, release, slot};
use std::collections::HashMap;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

const SMALLEST: u64 = 16 << 20;
const PART: u64 = 4 << 20;
const MOST_MOVED: u64 = 704 << 20; // the PC's memory is not endless either
const EMPTY_FOR: u32 = 3; // looks in a row
const BETWEEN_LOOKS: Duration = Duration::from_secs(10);
const LOOK_AT_ONCE: Duration = Duration::from_millis(100); // then buffers the game gave back are freed first
const FRAMES_IN_FLIGHT: Duration = Duration::from_secs(1); // work given to the card before the move is done by then
const UNORDERED_ACCESS: u32 = 4;
const RAY_TRACING: u32 = 0x40_0000; // DirectX wants the data of ray tracing on the card
const ALLOCATOR: Guid = Guid(0x6102dee4, 0xaf59, 0x4b09, [0xb9, 0x99, 0xb4, 0x4d, 0x73, 0xf0, 0x9b, 0x24]);
const LIST: Guid = Guid(0x5b160d0f, 0xac1b, 0x4185, [0x8b, 0xa8, 0xb3, 0xae, 0x42, 0xa5, 0xa4, 0x55]);

/// Memory, and a buffer of ours over all of it.
struct Memory {
    heap: Ptr,
    window: Ptr,
}
struct Part {
    bytes: u64,
    now: Memory,
    /// Where it was on the card, until the last work that knew that place is done.
    before: Option<(Memory, Instant)>,
    empty: u32,
    is_moved: bool,
}
/// The game's buffer with a reference of ours, so it can't disappear while we use it.
struct Big {
    device: Ptr,
    buffer: Ptr,
    parts: Vec<Part>,
    looked: Instant,
}
unsafe impl Send for Big {}
static NEW: Mutex<Vec<Big>> = Mutex::new(Vec::new());

fn buffer(bytes: u64, flags: u32) -> Desc {
    Desc { dimension: 1, alignment: 0, width: bytes, height: 1, depth: 1, mips: 1, format: 0, samples: [1, 0], layout: 1, flags }
}

impl Memory {
    unsafe fn new(device: Ptr, bytes: u64, properties: HeapProperties) -> Option<Self> {
        const ONLY_BUFFERS: u32 = 0xC0;
        let (mut heap, mut window) = (null_mut(), null_mut());
        unsafe {
            com!(device, 28, (&HeapDesc { size: bytes, properties, alignment: 0, flags: ONLY_BUFFERS }, &HEAP, &mut heap) : (*const HeapDesc, *const Guid, *mut Ptr) -> Hr);
            if heap.is_null() {
                return None;
            }
            original!(29, (device, heap, 0, &buffer(bytes, 0), 0, null_mut(), &RESOURCE, &mut window) : (Ptr, Ptr, u64, *const Desc, u32, Ptr, *const Guid, *mut Ptr) -> Hr);
            if window.is_null() {
                release(heap);
                return None;
            }
        }
        Some(Self { heap, window })
    }
}
impl Drop for Memory {
    fn drop(&mut self) {
        unsafe {
            release(self.window);
            release(self.heap);
        }
    }
}

/// Maps one part to its memory. The caller waits for the queue.
unsafe fn map(queue: Ptr, buffer: Ptr, part: usize, bytes: u64, heap: Ptr) {
    let (tiles, start) = ((bytes / TILE) as u32, [part as u32 * (PART / TILE) as u32, 0, 0, 0]);
    let region = [tiles, 0, 0, 0];
    unsafe { com!(queue, 8, (buffer, 1, start.as_ptr(), region.as_ptr(), heap, 1, null(), &0, &tiles, 0) : (Ptr, u32, *const u32, *const u32, Ptr, u32, *const u32, *const u32, *const u32, u32) -> ()) };
}

/// Makes the game's buffer out of parts, or leaves it to Windows.
pub unsafe fn make(device: Ptr, heap: &HeapProperties, desc: &Desc, state: u32, guid: *const Guid, out: *mut Ptr) -> Option<Hr> {
    let fits = SMART.load(SeqCst) && desc.dimension == 1 && desc.width >= SMALLEST && desc.flags & !TIGHT == UNORDERED_ACCESS && state & RAY_TRACING == 0 && !out.is_null();
    if !fits {
        return None;
    }
    unsafe {
        let mut buffer = null_mut();
        let all = desc.width.next_multiple_of(TILE);
        let parts: Option<Vec<Part>> = (0..all.div_ceil(PART)).map(|i| {
            let bytes = PART.min(all - i * PART);
            Some(Part { bytes, now: Memory::new(device, bytes, *heap)?, before: None, empty: 0, is_moved: false })
        }).collect();
        let parts = parts?;
        com!(device, 30, (&Desc { alignment: 0, flags: desc.flags & !TIGHT, ..*desc }, state, null(), guid, &mut buffer) : (*const Desc, u32, *const std::ffi::c_void, *const Guid, *mut Ptr) -> Hr);
        if buffer.is_null() {
            return None;
        }
        let mut queue = Queue::new(device);
        let is_ready = queue.as_mut().is_some_and(|q| {
            parts.iter().enumerate().for_each(|(i, p)| map(q.queue, buffer, i, p.bytes, p.now.heap));
            q.wait()
        });
        if !is_ready {
            release(buffer);
            return None;
        }
        // What the game does with the buffer's memory as a whole is done to the first part, which never moves.
        com!(parts[0].now.heap, 1, () : () -> u32);
        let kept = Box::into_raw(Box::new(Kept { methods: &*METHODS, count: AtomicU32::new(1), drop: 0, heap: parts[0].now.heap as usize, saved: 0, promised: 0 }));
        com!(buffer, 5, (&KEPT, kept.cast()) : (*const Guid, Ptr) -> Hr);
        kept_release(kept.cast());
        hook_resource(buffer);
        com!(buffer, 1, () : () -> u32);
        com!(device, 1, () : () -> u32);
        NEW.lock().unwrap_or_else(PoisonError::into_inner).push(Big { device, buffer, parts, looked: Instant::now() });
        *out = buffer;
    }
    static START: Once = Once::new();
    START.call_once(|| {
        std::thread::spawn(watch);
    });
    Some(0)
}

struct Queue {
    queue: Ptr,
    fence: Ptr,
    value: u64,
}
impl Queue {
    unsafe fn new(device: Ptr) -> Option<Self> {
        let (mut queue, mut fence) = (null_mut(), null_mut());
        unsafe {
            com!(device, 8, (&[3, 0, 0, 0], &QUEUE, &mut queue) : (*const [u32; 4], *const Guid, *mut Ptr) -> Hr);
            com!(device, 36, (0, 0, &FENCE, &mut fence) : (u64, u32, *const Guid, *mut Ptr) -> Hr);
        }
        let made = Self { queue, fence, value: 0 };
        (!queue.is_null() && !fence.is_null()).then_some(made)
    }
    /// False when the device is lost.
    unsafe fn wait(&mut self) -> bool {
        self.value += 1;
        unsafe {
            com!(self.queue, 14, (self.fence, self.value) : (Ptr, u64) -> Hr) >= 0
                && com!(self.fence, 9, (self.value, null_mut()) : (u64, Ptr) -> Hr) >= 0
                && com!(self.fence, 8, () : () -> u64) != u64::MAX
        }
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        unsafe { [self.queue, self.fence].into_iter().filter(|o| !o.is_null()).for_each(|o| release(o)) };
    }
}

/// Reads parts back.
struct Reader {
    queue: Queue,
    allocator: Ptr,
    list: Ptr,
    back: Memory,
    words: *const u32,
}
impl Reader {
    unsafe fn new(device: Ptr) -> Option<Self> {
        let (mut allocator, mut list) = (null_mut(), null_mut());
        unsafe {
            let queue = Queue::new(device)?;
            let back = Memory::new(device, PART, PC_MEMORY)?;
            com!(device, 9, (3, &ALLOCATOR, &mut allocator) : (i32, *const Guid, *mut Ptr) -> Hr);
            if !allocator.is_null() {
                com!(device, 12, (0, 3, allocator, null_mut(), &LIST, &mut list) : (u32, i32, Ptr, Ptr, *const Guid, *mut Ptr) -> Hr);
            }
            let words = words(&back)?.cast_const();
            if list.is_null() {
                [allocator].into_iter().filter(|o| !o.is_null()).for_each(|o| release(o));
                return None;
            }
            com!(list, 9, () : () -> Hr);
            Some(Self { queue, allocator, list, back, words })
        }
    }
    unsafe fn read(&mut self, from: &Memory, bytes: u64) -> Option<&[u32]> {
        unsafe {
            com!(self.allocator, 8, () : () -> Hr);
            com!(self.list, 10, (self.allocator, null_mut()) : (Ptr, Ptr) -> Hr);
            com!(self.list, 15, (self.back.window, 0, from.window, 0, bytes) : (Ptr, u64, Ptr, u64, u64) -> ());
            if com!(self.list, 9, () : () -> Hr) < 0 {
                return None;
            }
            com!(self.queue.queue, 10, (1, &self.list) : (u32, *const Ptr) -> ());
            self.queue.wait().then(|| std::slice::from_raw_parts(self.words, bytes as usize / 4))
        }
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        unsafe { [self.list, self.allocator].into_iter().for_each(|o| release(o)) };
    }
}

/// Memory of the PC that both processors can use.
const PC_MEMORY: HeapProperties = HeapProperties { kind: 4, cpu_page: 3, pool: 1, nodes: [0; 2] };
unsafe fn words(memory: &Memory) -> Option<*mut u32> {
    let mut at = null_mut();
    unsafe { com!(memory.window, 8, (0, null(), &mut at) : (u32, *const u64, *mut Ptr) -> Hr) };
    (!at.is_null()).then_some(at.cast())
}

/// What still arrived at the old place goes to the new one, except where something newer is.
fn merge(old: &[u32], new: &mut [u32]) {
    old.iter().zip(new).filter(|(old, new)| **old != 0 && **new == 0).for_each(|(old, new)| *new = *old);
}

/// Parts that stayed empty and whose neighbours did too: what a game fills next lies beside what it uses.
fn movable(parts: &[(u32, bool)]) -> Vec<usize> {
    let is_empty = |i: usize| parts.get(i).is_none_or(|(empty, is_moved)| *is_moved || *empty >= EMPTY_FOR);
    (1..parts.len()).filter(|i| !parts[*i].1 && [i - 1, *i, i + 1].into_iter().all(is_empty)).collect()
}

fn watch() {
    let mut bigs: Vec<Big> = Vec::new();
    let mut readers: HashMap<usize, Reader> = HashMap::new();
    let mut moved = 0;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        bigs.append(&mut NEW.lock().unwrap_or_else(PoisonError::into_inner));
        bigs.retain_mut(|big| unsafe {
            com!(big.buffer, 1, () : () -> u32);
            let is_ours_alone = com!(big.buffer, 2, () : () -> u32) == 1;
            let is_lost = com!(big.device, 37, () : () -> Hr) < 0;
            if is_ours_alone || is_lost {
                let bytes = big.parts.iter().filter(|p| p.is_moved).map(|p| p.bytes).sum::<u64>();
                (moved, _) = (moved - bytes, SAVED.fetch_sub(bytes, SeqCst));
                if is_lost {
                    readers.remove(&(big.device as usize));
                }
                release(big.buffer);
                big.parts.clear();
                release(big.device);
            }
            !is_ours_alone && !is_lost
        });
        readers.retain(|device, _| bigs.iter().any(|b| b.device as usize == *device)); // it would keep the device alive
        for big in &mut bigs {
            let Some(reader) = readers.get_mut(&(big.device as usize)) else { continue };
            for part in &mut big.parts {
                if part.before.as_ref().is_none_or(|(_, since)| since.elapsed() < FRAMES_IN_FLIGHT) {
                    continue;
                }
                let Some((old, _)) = part.before.take() else { continue };
                unsafe {
                    if let (Some(old), Some(new)) = (reader.read(&old, part.bytes), words(&part.now)) {
                        merge(old, std::slice::from_raw_parts_mut(new, part.bytes as usize / 4));
                    }
                }
            }
        }
        if bigs.iter().all(|b| b.looked.elapsed() < BETWEEN_LOOKS) {
            continue;
        }
        let start = Instant::now();
        budget::tighten();
        if LIMIT.load(SeqCst) > 1024 {
            continue;
        }
        bigs.sort_by_key(|b| b.looked);
        for big in bigs.iter_mut().filter(|b| b.looked.elapsed() >= BETWEEN_LOOKS) {
            if start.elapsed() > LOOK_AT_ONCE {
                break;
            }
            big.looked = Instant::now();
            let device = big.device;
            if !readers.contains_key(&(device as usize)) {
                let Some(reader) = (unsafe { Reader::new(device) }) else { continue };
                readers.insert(device as usize, reader);
            }
            let Some(reader) = readers.get_mut(&(device as usize)) else { continue };
            for part in big.parts.iter_mut().filter(|p| !p.is_moved) {
                let is_empty = unsafe { reader.read(&part.now, part.bytes) }.is_some_and(|words| words.iter().all(|w| *w == 0));
                part.empty = if is_empty { part.empty + 1 } else { 0 };
                std::thread::sleep(Duration::from_millis(2)); // the game needs the way to the card too
            }
            let state: Vec<_> = big.parts.iter().map(|p| (p.empty, p.is_moved)).collect();
            for i in movable(&state) {
                let part = &mut big.parts[i];
                if moved + part.bytes > MOST_MOVED {
                    break;
                }
                unsafe {
                    let Some(new) = Memory::new(device, part.bytes, PC_MEMORY) else { break };
                    map(reader.queue.queue, big.buffer, i, part.bytes, new.heap);
                    reader.queue.wait();
                    part.before = Some((std::mem::replace(&mut part.now, new), Instant::now()));
                }
                part.is_moved = true;
                moved += part.bytes;
                SAVED.fetch_add(part.bytes, SeqCst);
                PEAK.fetch_max(SAVED.load(SeqCst), SeqCst);
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moves_only_what_stays_empty_and_loses_nothing() {
        let parts = |s: &str| s.chars().map(|c| (if c == '0' { EMPTY_FOR } else { 0 }, c == 'm')).collect::<Vec<_>>();
        assert_eq!(movable(&parts("x0000x00")), [2, 3, 7]);
        assert_eq!(movable(&parts("0000")), [1, 2, 3], "the first part stays");
        assert_eq!(movable(&parts("xm0m0x")), [2]);
        let mut new = [0, 5, 0, 7];
        merge(&[1, 2, 0, 0], &mut new);
        assert_eq!(new, [1, 5, 0, 7]);
    }
}
