//! The same for Vulkan: beside a game this file is also called vulkan-1.dll and hands everything to Windows' own one.
//!
//! Vulkan lets a game use a texture only through commands that name it, so the texture is simply created without its largest
//! mips, and the mip numbers in the views, barriers and copies that the game makes for it are counted from there.
use super::{COUNT, GetProcAddress, LIMIT, PEAK, Ptr, SAVED, budget, dropped, exports, is_godot, jump_on, limit_for, settings, start_report, stay, system_file};
use std::arch::naked_asm;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::atomic::{AtomicPtr, Ordering::SeqCst};
use std::sync::{Arc, LazyLock, PoisonError, RwLock};

// ---- Vulkan's structures, as far as they are needed ----

/// Every structure that can be extended begins like this.
#[repr(C)]
#[derive(Clone, Copy)]
struct Head {
    kind: i32,
    next: *const Head,
}
#[repr(C)]
struct DeviceInfo {
    head: Head,
    flags: u32,
    queue_count: u32,
    queues: Ptr,
    layer_count: u32,
    layers: Ptr,
    extension_count: u32,
    extensions: *const *const c_char,
    features: Ptr,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ImageInfo {
    head: Head,
    flags: u32,
    dimension: i32,
    format: i32,
    extent: [u32; 3],
    mips: u32,
    layers: u32,
    samples: u32,
    tiling: i32,
    usage: u32,
    sharing: i32,
    family_count: u32,
    families: Ptr,
    layout: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ImageRequirements {
    head: Head,
    info: *const ImageInfo,
    plane: u32,
}
/// VkImageSubresourceRange
#[repr(C)]
#[derive(Clone, Copy)]
struct Range {
    aspect: u32,
    first: u32,
    count: u32,
    layers: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ViewInfo {
    head: Head,
    flags: u32,
    image: u64,
    dimension: i32,
    format: i32,
    channels: [i32; 4],
    range: Range,
}
/// VkImageViewMinLodCreateInfoEXT
#[repr(C)]
#[derive(Clone, Copy)]
struct Lowest {
    head: Head,
    mip: f32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Barrier {
    head: Head,
    access: [u32; 2],
    layouts: [i32; 2],
    families: [u32; 2],
    image: u64,
    range: Range,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Barrier2 {
    head: Head,
    stages_and_access: [u64; 4],
    layouts: [i32; 2],
    families: [u32; 2],
    image: u64,
    range: Range,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Dependency {
    head: Head,
    flags: u32,
    memory_count: u32,
    memory: Ptr,
    buffer_count: u32,
    buffers: Ptr,
    image_count: u32,
    images: *const Barrier2,
}
/// VkImageSubresourceLayers
#[repr(C)]
#[derive(Clone, Copy)]
struct Picture {
    aspect: u32,
    mip: u32,
    layers: [u32; 2],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct BufferCopy {
    offset: u64,
    row: [u32; 2],
    picture: Picture,
    at: [i32; 3],
    extent: [u32; 3],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ImageCopy {
    from: Picture,
    from_at: [i32; 3],
    to: Picture,
    to_at: [i32; 3],
    extent: [u32; 3],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Blit {
    from: Picture,
    from_at: [[i32; 3]; 2],
    to: Picture,
    to_at: [[i32; 3]; 2],
}
/// The newer commands take the same regions with a head.
#[repr(C)]
#[derive(Clone, Copy)]
struct New<T> {
    head: Head,
    old: T,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct BufferToImage {
    head: Head,
    buffer: u64,
    image: u64,
    layout: i32,
    count: u32,
    regions: *const New<BufferCopy>,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ImageToBuffer {
    head: Head,
    image: u64,
    layout: i32,
    buffer: u64,
    count: u32,
    regions: *const New<BufferCopy>,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ImageToImage<T> {
    head: Head,
    from: u64,
    from_layout: i32,
    to: u64,
    to_layout: i32,
    count: u32,
    regions: *const New<T>,
    filter: i32, // only blits have one, a copy's structure ends before it
}

/// VkPhysicalDeviceMemoryProperties
#[repr(C)]
struct Memory {
    type_count: u32,
    types: [[u32; 2]; 32],
    heap_count: u32,
    heaps: [Heap; 16],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Heap {
    size: u64,
    flags: u32,
}
#[repr(C)]
struct Memory2 {
    head: Head,
    memory: Memory,
}
/// VkPhysicalDeviceMemoryBudgetPropertiesEXT, without what the game uses already
#[repr(C)]
struct Budget {
    head: Head,
    budgets: [u64; 16],
}

// ---- What is known about a device ----

struct Device {
    real: [usize; NAMES.len()],
    is_on: bool,
    /// The images made smaller: how many mips are missing and how many bytes that saves.
    images: RwLock<HashMap<u64, (u32, u64)>>,
}

impl Device {
    fn new(is_on: bool, real: impl Fn(&CStr) -> usize) -> Arc<Device> {
        let find = |name: &str| ["", "KHR"].iter().map(|end| real(&CString::new(format!("{name}{end}")).unwrap())).find(|f| *f != 0);
        Arc::new(Device { real: NAMES.map(|name| find(name).unwrap_or(missing as *const () as usize)), is_on, images: RwLock::default() })
    }

    fn missing_mips(&self, image: u64) -> u32 {
        self.images.read().unwrap_or_else(PoisonError::into_inner).get(&image).map_or(0, |(drop, _)| *drop)
    }
}

static DEVICES: LazyLock<RwLock<HashMap<usize, Arc<Device>>>> = LazyLock::new(Default::default);

/// A device and its command buffers begin with the same address; that is how Windows' own file tells them apart too.
unsafe fn device(object: Ptr) -> Arc<Device> {
    static UNKNOWN: LazyLock<Arc<Device>> = LazyLock::new(|| Device::new(false, real));
    let key = unsafe { *object.cast::<usize>() };
    DEVICES.read().unwrap_or_else(PoisonError::into_inner).get(&key).unwrap_or(&UNKNOWN).clone()
}

macro_rules! call {
    ($device:expr, $name:ident, ($($arg:expr),*) : ($($kind:ty),*) -> $result:ty) => {
        std::mem::transmute::<usize, unsafe extern "system" fn($($kind),*) -> $result>($device.real[Hook::$name as usize])($($arg),*)
    };
}

// ---- Which mips are left out ----

/// Only ordinary pictures: nothing a game draws into, shares or fills without a command.
unsafe fn smaller(info: &ImageInfo) -> Option<(ImageInfo, u32)> {
    const SAMPLED: u32 = 4;
    const SAMPLED_OR_COPIED: u32 = SAMPLED | 2 | 1;
    const OTHER_FORMATS_OR_CUBE: u32 = 0x8 | 0x10;
    const HARMLESS: [i32; 2] = [1_000_147_000, 1_000_246_000]; // the formats of its views, the use of its stencil part
    let is_picture = matches!(info.format, 131..=146) || matches!(info.format, 9 | 16 | 37 | 43) && is_godot(); // BC1 to BC7, or uncompressed R8, RG8 and RGBA8
    let is_plain = info.dimension == 1 && info.samples == 1 && info.tiling == 0 && info.layout == 0 && info.flags & !OTHER_FORMATS_OR_CUBE == 0;
    let is_only_read = info.usage & SAMPLED != 0 && info.usage & !SAMPLED_OR_COPIED == 0;
    let mut next = info.head.next;
    while let Some(head) = unsafe { next.as_ref() } {
        if !HARMLESS.contains(&head.kind) {
            return None;
        }
        next = head.next;
    }
    if !(is_picture && is_plain && is_only_read) || info.mips == 0 {
        return None;
    }
    let limit = limit_for(info.extent[0].max(info.extent[1]).into());
    if limit == 0 {
        return None;
    }
    let drop = dropped(limit, info.extent[0].into(), info.extent[1], info.mips as u16);
    let extent = info.extent.map(|side| (side >> drop).max(1));
    (drop > 0).then_some((ImageInfo { extent, mips: info.mips - drop, ..*info }, drop))
}

fn bytes(info: &ImageInfo, mips: u32) -> u64 {
    let (side_of_block, block) = match info.format {
        9 => (1, 1),
        16 => (1, 2),
        37 | 43 => (1, 4),
        131..=134 | 139 | 140 => (4, 8),
        _ => (4, 16),
    };
    let blocks = |side: u32, mip: u32| u64::from((side >> mip).max(1).div_ceil(side_of_block));
    (0..mips).map(|mip| blocks(info.extent[0], mip) * blocks(info.extent[1], mip) * block).sum::<u64>() * u64::from(info.layers)
}

/// The same mips in an image without its first `drop` ones; None when nothing is left of them.
fn shifted(first: u32, count: u32, drop: u32) -> Option<(u32, u32)> {
    if count == u32::MAX {
        return Some((first.saturating_sub(drop), count)); // "all others"
    }
    let end = (first + count).checked_sub(drop).filter(|end| *end > 0)?;
    let first = first.saturating_sub(drop);
    Some((first, end - first))
}

unsafe fn list<'a, T>(items: *const T, count: u32) -> &'a [T] {
    if items.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(items, count as usize) } }
}

/// The regions that still exist, changed by `change`. It says whether to keep one.
unsafe fn kept<T: Copy>(items: *const T, count: u32, change: impl Fn(&mut T) -> bool) -> Vec<T> {
    let mut items = unsafe { list(items, count) }.to_vec();
    items.retain_mut(change);
    items
}

/// shortcut: what a game copies out of a missing mip is not written at all, until a game turns up that needs a stretched picture there.
fn has(picture: &mut Picture, drop: u32) -> bool {
    let there = picture.mip >= drop;
    picture.mip = picture.mip.saturating_sub(drop);
    there
}

// ---- Hooks ----

macro_rules! hooks {
    ($($name:ident)*) => {
        #[allow(non_camel_case_types, dead_code)] // some of them are asked for before a device is known
        enum Hook { $($name),* }
        const NAMES: [&str; [$(stringify!($name)),*].len()] = [$(stringify!($name)),*];
        fn ours(name: &CStr) -> Option<usize> {
            let name = name.to_str().ok()?;
            match name.strip_suffix("KHR").unwrap_or(name) {
                $(stringify!($name) => Some($name as *const () as usize),)*
                _ => None,
            }
        }
        exports! { $($name)* }
    };
}
hooks! {
    vkGetInstanceProcAddr vkGetDeviceProcAddr vkCreateDevice vkDestroyDevice vkCreateImage vkDestroyImage vkCreateImageView
    vkGetDeviceImageMemoryRequirements vkCmdPipelineBarrier vkCmdPipelineBarrier2 vkCmdWaitEvents vkCmdWaitEvents2 vkCmdSetEvent2
    vkCmdCopyBufferToImage vkCmdCopyBufferToImage2 vkCmdCopyImageToBuffer vkCmdCopyImageToBuffer2 vkCmdCopyImage vkCmdCopyImage2
    vkCmdBlitImage vkCmdBlitImage2 vkGetPhysicalDeviceMemoryProperties vkGetPhysicalDeviceMemoryProperties2
}

#[unsafe(export_name = "OptiApp_vkGetInstanceProcAddr")]
unsafe extern "system" fn vkGetInstanceProcAddr(instance: Ptr, name: *const c_char) -> usize {
    unsafe {
        let real = real(c"vkGetInstanceProcAddr");
        if real == 0 || name.is_null() {
            return 0;
        }
        let found = std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, *const c_char) -> usize>(real)(instance, name);
        if found == 0 { 0 } else { ours(CStr::from_ptr(name)).unwrap_or(found) }
    }
}

#[unsafe(export_name = "OptiApp_vkGetDeviceProcAddr")]
unsafe extern "system" fn vkGetDeviceProcAddr(this: Ptr, name: *const c_char) -> usize {
    unsafe {
        let found = call!(device(this), vkGetDeviceProcAddr, (this, name) : (Ptr, *const c_char) -> usize);
        if found == 0 { 0 } else { ours(CStr::from_ptr(name)).unwrap_or(found) }
    }
}

#[unsafe(export_name = "OptiApp_vkCreateDevice")]
unsafe extern "system" fn vkCreateDevice(adapter: Ptr, info: *const DeviceInfo, allocator: Ptr, out: *mut Ptr) -> i32 {
    /// With these a game fills or reads images in ways that no hook here sees.
    const OTHER_WAYS: [&CStr; 4] = [c"VK_EXT_descriptor_heap", c"VK_KHR_copy_memory_indirect", c"VK_KHR_device_address_commands", c"VK_NV_copy_memory_indirect"];
    unsafe {
        let (create, find) = (real(c"vkCreateDevice"), real(c"vkGetDeviceProcAddr"));
        if create == 0 || find == 0 {
            return NOT_THERE;
        }
        let result = std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, *const DeviceInfo, Ptr, *mut Ptr) -> i32>(create)(adapter, info, allocator, out);
        if result < 0 {
            return result;
        }
        settings();
        let extensions = list((*info).extensions, (*info).extension_count);
        let is_on = LIMIT.load(SeqCst) > 0 && !extensions.iter().any(|e| OTHER_WAYS.contains(&CStr::from_ptr(*e))) && stay();
        let find = std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, *const c_char) -> usize>(find);
        let known = Device::new(is_on, |name| find(*out, name.as_ptr()));
        DEVICES.write().unwrap_or_else(PoisonError::into_inner).insert(*(*out).cast::<usize>(), known);
        if is_on {
            start_report();
        }
        result
    }
}

#[unsafe(export_name = "OptiApp_vkDestroyDevice")]
unsafe extern "system" fn vkDestroyDevice(this: Ptr, allocator: Ptr) {
    unsafe {
        if this.is_null() {
            return;
        }
        let device = device(this);
        DEVICES.write().unwrap_or_else(PoisonError::into_inner).remove(&*this.cast::<usize>());
        SAVED.fetch_sub(device.images.read().unwrap_or_else(PoisonError::into_inner).values().map(|(_, saved)| saved).sum(), SeqCst);
        call!(device, vkDestroyDevice, (this, allocator) : (Ptr, Ptr) -> ());
    }
}

#[unsafe(export_name = "OptiApp_vkCreateImage")]
unsafe extern "system" fn vkCreateImage(this: Ptr, info: *const ImageInfo, allocator: Ptr, out: *mut u64) -> i32 {
    unsafe {
        let device = device(this);
        let create = |info: *const ImageInfo| call!(device, vkCreateImage, (this, info, allocator, out) : (Ptr, *const ImageInfo, Ptr, *mut u64) -> i32);
        let Some((changed, drop)) = smaller(&*info).filter(|_| device.is_on) else { return create(info) };
        let result = create(&changed);
        if result >= 0 {
            let saved = bytes(&*info, drop);
            device.images.write().unwrap_or_else(PoisonError::into_inner).insert(*out, (drop, saved));
            PEAK.fetch_max(SAVED.fetch_add(saved, SeqCst) + saved, SeqCst);
            COUNT.fetch_add(1, SeqCst);
        }
        result
    }
}

#[unsafe(export_name = "OptiApp_vkDestroyImage")]
unsafe extern "system" fn vkDestroyImage(this: Ptr, image: u64, allocator: Ptr) {
    unsafe {
        let device = device(this);
        // Forgotten first: the driver may give the same number to the next image at once.
        if let Some((_, saved)) = device.images.write().unwrap_or_else(PoisonError::into_inner).remove(&image) {
            SAVED.fetch_sub(saved, SeqCst);
        }
        call!(device, vkDestroyImage, (this, image, allocator) : (Ptr, u64, Ptr) -> ());
    }
}

/// Some games ask for the size before they create the image.
#[unsafe(export_name = "OptiApp_vkGetDeviceImageMemoryRequirements")]
unsafe extern "system" fn vkGetDeviceImageMemoryRequirements(this: Ptr, info: *const ImageRequirements, out: Ptr) {
    unsafe {
        let device = device(this);
        let ask = |info: *const ImageRequirements| call!(device, vkGetDeviceImageMemoryRequirements, (this, info, out) : (Ptr, *const ImageRequirements, Ptr) -> ());
        match smaller(&*(*info).info).filter(|_| device.is_on) {
            Some((changed, _)) => ask(&ImageRequirements { info: &changed, ..*info }),
            None => ask(info),
        }
    }
}

#[unsafe(export_name = "OptiApp_vkCreateImageView")]
unsafe extern "system" fn vkCreateImageView(this: Ptr, info: *const ViewInfo, allocator: Ptr, out: *mut u64) -> i32 {
    const LOWEST: i32 = 1_000_391_001;
    unsafe {
        let device = device(this);
        let mut changed = *info;
        let drop = device.missing_mips(changed.image);
        let range = &mut changed.range;
        (range.first, range.count) = shifted(range.first, range.count, drop).unwrap_or((0, 1)); // only missing mips: the next one instead
        // shortcut: a lowest mip further back in the chain keeps its number, which only makes that view less sharp.
        let mut lowest = changed.head.next.cast::<Lowest>().as_ref().filter(|l| l.head.kind == LOWEST).copied();
        if let Some(lowest) = &mut lowest {
            lowest.mip = (lowest.mip - drop as f32).max(0.0);
            changed.head.next = std::ptr::from_ref(lowest).cast();
        }
        call!(device, vkCreateImageView, (this, if drop == 0 { info } else { &changed }, allocator, out) : (Ptr, *const ViewInfo, Ptr, *mut u64) -> i32)
    }
}

/// Barriers for the mips that exist.
fn move_range(range: &mut Range, drop: u32) -> bool {
    shifted(range.first, range.count, drop).map(|(first, count)| (range.first, range.count) = (first, count)).is_some()
}

unsafe fn barriers(device: &Device, items: *const Barrier, count: u32) -> Vec<Barrier> {
    unsafe { kept(items, count, |b| move_range(&mut b.range, device.missing_mips(b.image))) }
}

/// `images` is the place where the changed barriers live as long as the answer is used.
unsafe fn dependency(device: &Device, info: &Dependency, images: &mut Vec<Barrier2>) -> Dependency {
    let first = images.len();
    images.extend(unsafe { kept(info.images, info.image_count, |b| move_range(&mut b.range, device.missing_mips(b.image))) });
    Dependency { image_count: (images.len() - first) as u32, images: images[first..].as_ptr(), ..*info }
}

#[unsafe(export_name = "OptiApp_vkCmdPipelineBarrier")]
unsafe extern "system" fn vkCmdPipelineBarrier(this: Ptr, from: u32, to: u32, flags: u32, memory_count: u32, memory: Ptr, buffer_count: u32, buffers: Ptr, count: u32, images: *const Barrier) {
    unsafe {
        let device = device(this);
        let images = barriers(&device, images, count);
        call!(device, vkCmdPipelineBarrier, (this, from, to, flags, memory_count, memory, buffer_count, buffers, images.len() as u32, images.as_ptr())
            : (Ptr, u32, u32, u32, u32, Ptr, u32, Ptr, u32, *const Barrier) -> ());
    }
}

#[unsafe(export_name = "OptiApp_vkCmdPipelineBarrier2")]
unsafe extern "system" fn vkCmdPipelineBarrier2(this: Ptr, info: *const Dependency) {
    unsafe {
        let device = device(this);
        let mut images = Vec::new();
        call!(device, vkCmdPipelineBarrier2, (this, &dependency(&device, &*info, &mut images)) : (Ptr, *const Dependency) -> ());
    }
}

#[unsafe(export_name = "OptiApp_vkCmdSetEvent2")]
unsafe extern "system" fn vkCmdSetEvent2(this: Ptr, event: u64, info: *const Dependency) {
    unsafe {
        let device = device(this);
        let mut images = Vec::new();
        call!(device, vkCmdSetEvent2, (this, event, &dependency(&device, &*info, &mut images)) : (Ptr, u64, *const Dependency) -> ());
    }
}

#[unsafe(export_name = "OptiApp_vkCmdWaitEvents")]
unsafe extern "system" fn vkCmdWaitEvents(this: Ptr, event_count: u32, events: Ptr, from: u32, to: u32, memory_count: u32, memory: Ptr, buffer_count: u32, buffers: Ptr, count: u32, images: *const Barrier) {
    unsafe {
        let device = device(this);
        let images = barriers(&device, images, count);
        call!(device, vkCmdWaitEvents, (this, event_count, events, from, to, memory_count, memory, buffer_count, buffers, images.len() as u32, images.as_ptr())
            : (Ptr, u32, Ptr, u32, u32, u32, Ptr, u32, Ptr, u32, *const Barrier) -> ());
    }
}

#[unsafe(export_name = "OptiApp_vkCmdWaitEvents2")]
unsafe extern "system" fn vkCmdWaitEvents2(this: Ptr, count: u32, events: Ptr, infos: *const Dependency) {
    unsafe {
        let device = device(this);
        let mut images: Vec<Vec<Barrier2>> = vec![Vec::new(); count as usize];
        let infos: Vec<_> = list(infos, count).iter().zip(&mut images).map(|(info, images)| dependency(&device, info, images)).collect();
        call!(device, vkCmdWaitEvents2, (this, count, events, infos.as_ptr()) : (Ptr, u32, Ptr, *const Dependency) -> ());
    }
}

#[unsafe(export_name = "OptiApp_vkCmdCopyBufferToImage")]
unsafe extern "system" fn vkCmdCopyBufferToImage(this: Ptr, buffer: u64, image: u64, layout: i32, count: u32, regions: *const BufferCopy) {
    unsafe {
        let device = device(this);
        let drop = device.missing_mips(image);
        let regions = kept(regions, count, |r| has(&mut r.picture, drop));
        if !regions.is_empty() {
            call!(device, vkCmdCopyBufferToImage, (this, buffer, image, layout, regions.len() as u32, regions.as_ptr()) : (Ptr, u64, u64, i32, u32, *const BufferCopy) -> ());
        }
    }
}

#[unsafe(export_name = "OptiApp_vkCmdCopyBufferToImage2")]
unsafe extern "system" fn vkCmdCopyBufferToImage2(this: Ptr, info: *const BufferToImage) {
    unsafe {
        let device = device(this);
        let drop = device.missing_mips((*info).image);
        let regions = kept((*info).regions, (*info).count, |r| has(&mut r.old.picture, drop));
        if !regions.is_empty() {
            call!(device, vkCmdCopyBufferToImage2, (this, &BufferToImage { count: regions.len() as u32, regions: regions.as_ptr(), ..*info }) : (Ptr, *const BufferToImage) -> ());
        }
    }
}

#[unsafe(export_name = "OptiApp_vkCmdCopyImageToBuffer")]
unsafe extern "system" fn vkCmdCopyImageToBuffer(this: Ptr, image: u64, layout: i32, buffer: u64, count: u32, regions: *const BufferCopy) {
    unsafe {
        let device = device(this);
        let drop = device.missing_mips(image);
        let regions = kept(regions, count, |r| has(&mut r.picture, drop));
        if !regions.is_empty() {
            call!(device, vkCmdCopyImageToBuffer, (this, image, layout, buffer, regions.len() as u32, regions.as_ptr()) : (Ptr, u64, i32, u64, u32, *const BufferCopy) -> ());
        }
    }
}

#[unsafe(export_name = "OptiApp_vkCmdCopyImageToBuffer2")]
unsafe extern "system" fn vkCmdCopyImageToBuffer2(this: Ptr, info: *const ImageToBuffer) {
    unsafe {
        let device = device(this);
        let drop = device.missing_mips((*info).image);
        let regions = kept((*info).regions, (*info).count, |r| has(&mut r.old.picture, drop));
        if !regions.is_empty() {
            call!(device, vkCmdCopyImageToBuffer2, (this, &ImageToBuffer { count: regions.len() as u32, regions: regions.as_ptr(), ..*info }) : (Ptr, *const ImageToBuffer) -> ());
        }
    }
}

/// How the regions of a copy or blit change, for images that miss `from` and `to` mips.
fn copy(region: &mut ImageCopy, from: u32, to: u32) -> bool {
    has(&mut region.from, from) & has(&mut region.to, to)
}
/// A blit stretches anyway, so it can take the next mip instead of a missing one.
fn blit(region: &mut Blit, from: u32, to: u32) -> bool {
    let smaller = from.saturating_sub(region.from.mip);
    region.from_at = region.from_at.map(|at| [at[0] >> smaller, at[1] >> smaller, at[2]]);
    has(&mut region.from, from);
    has(&mut region.to, to)
}

#[unsafe(export_name = "OptiApp_vkCmdCopyImage")]
unsafe extern "system" fn vkCmdCopyImage(this: Ptr, from: u64, from_layout: i32, to: u64, to_layout: i32, count: u32, regions: *const ImageCopy) {
    unsafe {
        let device = device(this);
        let drop = (device.missing_mips(from), device.missing_mips(to));
        let regions = kept(regions, count, |r| copy(r, drop.0, drop.1));
        if !regions.is_empty() {
            call!(device, vkCmdCopyImage, (this, from, from_layout, to, to_layout, regions.len() as u32, regions.as_ptr()) : (Ptr, u64, i32, u64, i32, u32, *const ImageCopy) -> ());
        }
    }
}

#[unsafe(export_name = "OptiApp_vkCmdBlitImage")]
unsafe extern "system" fn vkCmdBlitImage(this: Ptr, from: u64, from_layout: i32, to: u64, to_layout: i32, count: u32, regions: *const Blit, filter: i32) {
    unsafe {
        let device = device(this);
        let drop = (device.missing_mips(from), device.missing_mips(to));
        let regions = kept(regions, count, |r| blit(r, drop.0, drop.1));
        if !regions.is_empty() {
            call!(device, vkCmdBlitImage, (this, from, from_layout, to, to_layout, regions.len() as u32, regions.as_ptr(), filter) : (Ptr, u64, i32, u64, i32, u32, *const Blit, i32) -> ());
        }
    }
}

/// `filter` is read only for blits: a copy's structure ends before it.
unsafe fn between<T: Copy>(device: &Device, info: *const ImageToImage<T>, filter: i32, change: fn(&mut T, u32, u32) -> bool, go: impl Fn(&ImageToImage<T>)) {
    unsafe {
        let (from, to) = (&raw const (*info).from, &raw const (*info).to);
        let drop = (device.missing_mips(*from), device.missing_mips(*to));
        let regions = kept((*info).regions, (*info).count, |r| change(&mut r.old, drop.0, drop.1));
        if !regions.is_empty() {
            let (head, from_layout, to_layout) = ((*info).head, (*info).from_layout, (*info).to_layout);
            go(&ImageToImage { head, from: *from, from_layout, to: *to, to_layout, count: regions.len() as u32, regions: regions.as_ptr(), filter });
        }
    }
}

#[unsafe(export_name = "OptiApp_vkCmdCopyImage2")]
unsafe extern "system" fn vkCmdCopyImage2(this: Ptr, info: *const ImageToImage<ImageCopy>) {
    unsafe {
        let device = device(this);
        between(&device, info, 0, copy, |info| call!(device, vkCmdCopyImage2, (this, info) : (Ptr, *const ImageToImage<ImageCopy>) -> ()));
    }
}

#[unsafe(export_name = "OptiApp_vkCmdBlitImage2")]
unsafe extern "system" fn vkCmdBlitImage2(this: Ptr, info: *const ImageToImage<Blit>) {
    unsafe {
        let device = device(this);
        between(&device, info, (*info).filter, blit, |info| call!(device, vkCmdBlitImage2, (this, info) : (Ptr, *const ImageToImage<Blit>) -> ()));
    }
}

/// The graphics card's own memory gets smaller, see budget.rs.
fn tell_less(memory: &mut Memory, mut budget: Option<&mut Budget>) {
    const OF_THE_CARD: u32 = 1;
    settings();
    for (i, heap) in memory.heaps.iter_mut().take(memory.heap_count as usize).enumerate().filter(|(_, h)| h.flags & OF_THE_CARD != 0) {
        heap.size = budget::card(heap.size);
        if let Some(budget) = &mut budget {
            budget.budgets[i] = budget::budget(budget.budgets[i]);
        }
    }
}

#[unsafe(export_name = "OptiApp_vkGetPhysicalDeviceMemoryProperties")]
unsafe extern "system" fn vkGetPhysicalDeviceMemoryProperties(card: Ptr, out: *mut Memory) {
    let real = real(c"vkGetPhysicalDeviceMemoryProperties");
    if real != 0 {
        unsafe {
            std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, *mut Memory)>(real)(card, out);
            tell_less(&mut *out, None);
        }
    }
}

#[unsafe(export_name = "OptiApp_vkGetPhysicalDeviceMemoryProperties2")]
unsafe extern "system" fn vkGetPhysicalDeviceMemoryProperties2(card: Ptr, out: *mut Memory2) {
    const BUDGET: i32 = 1_000_237_000;
    let real = real(c"vkGetPhysicalDeviceMemoryProperties2");
    if real != 0 {
        unsafe {
            std::mem::transmute::<usize, unsafe extern "system" fn(Ptr, *mut Memory2)>(real)(card, out);
            let mut next = (*out).head.next.cast_mut();
            while !next.is_null() && (*next).kind != BUDGET {
                next = (*next).next.cast_mut();
            }
            tell_less(&mut (*out).memory, next.cast::<Budget>().as_mut());
        }
    }
}

// ---- Standing in for vulkan-1.dll ----

const NOT_THERE: i32 = -7; // VK_ERROR_EXTENSION_NOT_PRESENT

/// Stands for functions that this PC's vulkan-1.dll does not have yet.
extern "system" fn missing() -> i32 {
    NOT_THERE
}

fn real(name: &CStr) -> usize {
    static REAL: LazyLock<usize> = LazyLock::new(|| system_file("vulkan-1.dll"));
    // SAFETY: the name ends with a zero.
    unsafe { GetProcAddress(*REAL as Ptr, name.as_ptr().cast()) }
}

jump_on! {
    vkAcquireNextImage2KHR vkAcquireNextImageKHR vkAllocateCommandBuffers vkAllocateDescriptorSets vkAllocateMemory vkBeginCommandBuffer
    vkBindBufferMemory vkBindBufferMemory2 vkBindImageMemory vkBindImageMemory2 vkCmdBeginQuery vkCmdBeginRenderPass vkCmdBeginRenderPass2
    vkCmdBeginRendering vkCmdBindDescriptorSets vkCmdBindDescriptorSets2 vkCmdBindIndexBuffer vkCmdBindIndexBuffer2 vkCmdBindPipeline
    vkCmdBindVertexBuffers vkCmdBindVertexBuffers2 vkCmdClearAttachments vkCmdClearColorImage vkCmdClearDepthStencilImage vkCmdCopyBuffer
    vkCmdCopyBuffer2 vkCmdCopyQueryPoolResults vkCmdDispatch vkCmdDispatchBase vkCmdDispatchIndirect vkCmdDraw vkCmdDrawIndexed
    vkCmdDrawIndexedIndirect vkCmdDrawIndexedIndirectCount vkCmdDrawIndirect vkCmdDrawIndirectCount vkCmdEndQuery vkCmdEndRenderPass
    vkCmdEndRenderPass2 vkCmdEndRendering vkCmdExecuteCommands vkCmdFillBuffer vkCmdNextSubpass vkCmdNextSubpass2 vkCmdPushConstants
    vkCmdPushConstants2 vkCmdPushDescriptorSet vkCmdPushDescriptorSet2 vkCmdPushDescriptorSetWithTemplate vkCmdPushDescriptorSetWithTemplate2
    vkCmdResetEvent vkCmdResetEvent2 vkCmdResetQueryPool vkCmdResolveImage vkCmdResolveImage2 vkCmdSetBlendConstants vkCmdSetCullMode
    vkCmdSetDepthBias vkCmdSetDepthBiasEnable vkCmdSetDepthBounds vkCmdSetDepthBoundsTestEnable vkCmdSetDepthCompareOp vkCmdSetDepthTestEnable
    vkCmdSetDepthWriteEnable vkCmdSetDeviceMask vkCmdSetEvent vkCmdSetFrontFace vkCmdSetLineStipple vkCmdSetLineWidth vkCmdSetPrimitiveRestartEnable
    vkCmdSetPrimitiveTopology vkCmdSetRasterizerDiscardEnable vkCmdSetRenderingAttachmentLocations vkCmdSetRenderingInputAttachmentIndices
    vkCmdSetScissor vkCmdSetScissorWithCount vkCmdSetStencilCompareMask vkCmdSetStencilOp vkCmdSetStencilReference vkCmdSetStencilTestEnable
    vkCmdSetStencilWriteMask vkCmdSetViewport vkCmdSetViewportWithCount vkCmdUpdateBuffer vkCmdWriteTimestamp vkCmdWriteTimestamp2 vkCopyImageToImage
    vkCopyImageToMemory vkCopyMemoryToImage vkCreateBuffer vkCreateBufferView vkCreateCommandPool vkCreateComputePipelines vkCreateDescriptorPool
    vkCreateDescriptorSetLayout vkCreateDescriptorUpdateTemplate vkCreateDisplayModeKHR vkCreateDisplayPlaneSurfaceKHR vkCreateEvent vkCreateFence
    vkCreateFramebuffer vkCreateGraphicsPipelines vkCreateHeadlessSurfaceEXT vkCreateInstance vkCreatePipelineCache vkCreatePipelineLayout
    vkCreatePrivateDataSlot vkCreateQueryPool vkCreateRenderPass vkCreateRenderPass2 vkCreateSampler vkCreateSamplerYcbcrConversion vkCreateSemaphore
    vkCreateShaderModule vkCreateSharedSwapchainsKHR vkCreateSwapchainKHR vkCreateWin32SurfaceKHR vkDestroyBuffer vkDestroyBufferView
    vkDestroyCommandPool vkDestroyDescriptorPool vkDestroyDescriptorSetLayout vkDestroyDescriptorUpdateTemplate vkDestroyEvent vkDestroyFence
    vkDestroyFramebuffer vkDestroyImageView vkDestroyInstance vkDestroyPipeline vkDestroyPipelineCache vkDestroyPipelineLayout
    vkDestroyPrivateDataSlot vkDestroyQueryPool vkDestroyRenderPass vkDestroySampler vkDestroySamplerYcbcrConversion vkDestroySemaphore
    vkDestroyShaderModule vkDestroySurfaceKHR vkDestroySwapchainKHR vkDeviceWaitIdle vkEndCommandBuffer vkEnumerateDeviceExtensionProperties
    vkEnumerateDeviceLayerProperties vkEnumerateInstanceExtensionProperties vkEnumerateInstanceLayerProperties vkEnumerateInstanceVersion
    vkEnumeratePhysicalDeviceGroups vkEnumeratePhysicalDevices vkFlushMappedMemoryRanges vkFreeCommandBuffers vkFreeDescriptorSets vkFreeMemory
    vkGetBufferDeviceAddress vkGetBufferMemoryRequirements vkGetBufferMemoryRequirements2 vkGetBufferOpaqueCaptureAddress
    vkGetDescriptorSetLayoutSupport vkGetDeviceBufferMemoryRequirements vkGetDeviceGroupPeerMemoryFeatures vkGetDeviceGroupPresentCapabilitiesKHR
    vkGetDeviceGroupSurfacePresentModesKHR vkGetDeviceImageSparseMemoryRequirements vkGetDeviceImageSubresourceLayout vkGetDeviceMemoryCommitment
    vkGetDeviceMemoryOpaqueCaptureAddress vkGetDeviceQueue vkGetDeviceQueue2 vkGetDisplayModeProperties2KHR vkGetDisplayModePropertiesKHR
    vkGetDisplayPlaneCapabilities2KHR vkGetDisplayPlaneCapabilitiesKHR vkGetDisplayPlaneSupportedDisplaysKHR vkGetEventStatus vkGetFenceStatus
    vkGetImageMemoryRequirements vkGetImageMemoryRequirements2 vkGetImageSparseMemoryRequirements vkGetImageSparseMemoryRequirements2
    vkGetImageSubresourceLayout vkGetImageSubresourceLayout2 vkGetPhysicalDeviceDisplayPlaneProperties2KHR
    vkGetPhysicalDeviceDisplayPlanePropertiesKHR vkGetPhysicalDeviceDisplayProperties2KHR vkGetPhysicalDeviceDisplayPropertiesKHR
    vkGetPhysicalDeviceExternalBufferProperties vkGetPhysicalDeviceExternalFenceProperties vkGetPhysicalDeviceExternalSemaphoreProperties
    vkGetPhysicalDeviceFeatures vkGetPhysicalDeviceFeatures2 vkGetPhysicalDeviceFormatProperties vkGetPhysicalDeviceFormatProperties2
    vkGetPhysicalDeviceImageFormatProperties vkGetPhysicalDeviceImageFormatProperties2
    vkGetPhysicalDevicePresentRectanglesKHR vkGetPhysicalDeviceProperties vkGetPhysicalDeviceProperties2
    vkGetPhysicalDeviceQueueFamilyProperties vkGetPhysicalDeviceQueueFamilyProperties2 vkGetPhysicalDeviceSparseImageFormatProperties
    vkGetPhysicalDeviceSparseImageFormatProperties2 vkGetPhysicalDeviceSurfaceCapabilities2KHR vkGetPhysicalDeviceSurfaceCapabilitiesKHR
    vkGetPhysicalDeviceSurfaceFormats2KHR vkGetPhysicalDeviceSurfaceFormatsKHR vkGetPhysicalDeviceSurfacePresentModesKHR
    vkGetPhysicalDeviceSurfaceSupportKHR vkGetPhysicalDeviceToolProperties vkGetPhysicalDeviceWin32PresentationSupportKHR vkGetPipelineCacheData
    vkGetPrivateData vkGetQueryPoolResults vkGetRenderAreaGranularity vkGetRenderingAreaGranularity vkGetSemaphoreCounterValue vkGetSwapchainImagesKHR
    vkInvalidateMappedMemoryRanges vkMapMemory vkMapMemory2 vkMergePipelineCaches vkQueueBindSparse vkQueuePresentKHR vkQueueSubmit vkQueueSubmit2
    vkQueueWaitIdle vkResetCommandBuffer vkResetCommandPool vkResetDescriptorPool vkResetEvent vkResetFences vkResetQueryPool vkSetEvent
    vkSetPrivateData vkSignalSemaphore vkTransitionImageLayout vkTrimCommandPool vkUnmapMemory vkUnmapMemory2 vkUpdateDescriptorSetWithTemplate
    vkUpdateDescriptorSets vkWaitForFences vkWaitSemaphores
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null;

    #[test]
    fn counts_mips_from_the_first_one_left() {
        assert_eq!(shifted(0, 13, 1), Some((0, 12)));
        assert_eq!(shifted(0, u32::MAX, 2), Some((0, u32::MAX)));
        assert_eq!(shifted(5, u32::MAX, 2), Some((3, u32::MAX)));
        assert_eq!((shifted(0, 1, 1), shifted(1, 1, 1), shifted(3, 2, 0)), (None, Some((0, 1)), Some((3, 2))));
        let picture = |mip| Picture { aspect: 1, mip, layers: [0, 1] };
        let mut region = Blit { from: picture(0), from_at: [[0; 3], [4096, 2048, 1]], to: picture(0), to_at: [[0; 3], [64, 64, 1]] };
        assert!(blit(&mut region, 2, 0) && region.from.mip == 0 && region.from_at[1] == [1024, 512, 1]);
        let info = ImageInfo { head: Head { kind: 14, next: null() }, flags: 0, dimension: 1, format: 145, extent: [4096, 4096, 1], mips: 13, layers: 1, samples: 1, tiling: 0, usage: 6, sharing: 0, family_count: 0, families: std::ptr::null_mut(), layout: 0 };
        assert_eq!((bytes(&info, 1), bytes(&ImageInfo { format: 133, layers: 6, ..info }, 1)), (16 << 20, 48 << 20));
        settings(); // reads the missing file only once
        LIMIT.store(2048, SeqCst); // all tests set the same
        // SAFETY: neither description has a chain.
        unsafe {
            assert!(smaller(&info).is_some_and(|(i, drop)| drop == 1 && i.extent == [2048, 2048, 1] && i.mips == 12));
            assert!(smaller(&ImageInfo { usage: 6 | 0x10, ..info }).is_none(), "a game draws into it");
            let raw = ImageInfo { format: 37, ..info };
            assert!(smaller(&raw).is_none() && bytes(&raw, 1) == 64 << 20, "this program is not a Godot game");
        }
    }

    #[test]
    fn tells_less_memory_of_the_card_only() {
        const GB: u64 = 1 << 30;
        let heap = |size, flags| Heap { size, flags };
        let mut heaps = [heap(0, 0); 16];
        heaps[..3].copy_from_slice(&[heap(16 * GB, 1), heap(32 * GB, 0), heap(GB / 4, 1)]); // the last one is seen by the processor too
        let mut memory = Memory { type_count: 0, types: [[0; 2]; 32], heap_count: 3, heaps };
        let mut budget = Budget { head: Head { kind: 0, next: null() }, budgets: [15 * GB; 16] };
        budget.budgets[2] = GB / 4;
        settings();
        LIMIT.store(2048, SeqCst); // the other tests here set the same
        tell_less(&mut memory, Some(&mut budget));
        assert_eq!([0, 1, 2].map(|i| memory.heaps[i].size), [12 * GB, 32 * GB, GB / 4]);
        assert_eq!(budget.budgets[..3], [45 * GB / 4, 15 * GB, GB / 4]);
        assert_eq!((size_of::<Memory>(), std::mem::offset_of!(Memory, heaps), std::mem::offset_of!(Memory2, memory)), (520, 264, 16));
    }

    /// All names have to lead somewhere, also on a PC without Vulkan.
    #[test]
    fn has_an_answer_for_every_function() {
        look_up();
        assert_ne!(to::vkCreateInstance.load(SeqCst), first as *const () as Ptr);
        assert_eq!(ours(c"vkCmdCopyImage2KHR"), Some(vkCmdCopyImage2 as *const () as usize));
        assert_eq!(ours(c"vkCreateInstance"), None);
    }
}
