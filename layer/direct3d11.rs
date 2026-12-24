//! The same for DirectX 11: beside a game this file is also called d3d11.dll and hands everything to Windows' own one.
//!
//! The texture becomes a tiled resource that keeps its size and mip numbers, so copies and updates go on working as the game
//! wrote them. Only the smaller mips get memory from a tile pool; all of the largest ones lead to a single tile, because
//! not every graphics card drops writes to a place without memory in DirectX 11.
//! DirectX 11 has no lowest mip in its views, so a view begins at the first mip with memory instead.
use super::{
    COUNT, DIRECT3D11, GetProcAddress, Guid, Hr, Kept, LIMIT, METHODS, ORIGINAL, PEAK, Ptr, SAVED, SMART, TILE, beyond, budget::PROMISED, carried, com, dropped, exports, hook,
    jump_on, kept_release, limit_for, original, query, release, settings, slot, start_report, stay, system_file,
};
use std::arch::naked_asm;
use std::ffi::{CStr, c_void};
use std::ptr::{null, null_mut};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering::SeqCst};

const DEVICE2: Guid = Guid(0x9d06dffa, 0xd1e5, 0x4d07, [0x83, 0xa8, 0x1b, 0xb1, 0x23, 0xf2, 0xf8, 0x41]);
const DEVICE3: Guid = Guid(0xa05c8c37, 0xd2c6, 0x4732, [0xb3, 0xa0, 0x9c, 0xe0, 0xb0, 0xdc, 0x9a, 0xe6]);
const TEXTURE1: Guid = Guid(0x51218251, 0x1e33, 0x4617, [0x9c, 0xcb, 0x4d, 0x3a, 0x43, 0x67, 0xe7, 0xbb]);
const MULTITHREAD: Guid = Guid(0x9b7e4e00, 0x342c, 0x4106, [0xa1, 0x9f, 0x4f, 0x27, 0x04, 0xf6, 0x89, 0xf0]);

/// D3D11_TEXTURE2D_DESC. D3D11_TEXTURE2D_DESC1 has one more field at its end.
#[repr(C)]
#[derive(Clone, Copy)]
struct Desc {
    width: u32,
    height: u32,
    mips: u32,
    layers: u32,
    format: i32,
    samples: [u32; 2],
    usage: u32,
    bind: u32,
    cpu: u32,
    misc: u32,
}
#[repr(C)]
struct Desc1 {
    base: Desc,
    layout: u32,
}
/// What the game fills a mip with.
#[repr(C)]
struct Data {
    bytes: *const c_void,
    row: u32,
    slice: u32,
}

const TILED: u32 = 0x40000;
const ASK: usize = 4; // GetPrivateData
const TEXTURE_SLOTS: usize = DIRECT3D11 + 60; // the texture's methods follow the device's

/// Only ordinary compressed pictures: nothing a game draws into, writes to directly or shares.
fn wanted(desc: &Desc) -> u32 {
    let is_compressed = matches!(desc.format, 70..=84 | 94..=99); // BC1 to BC7
    let is_plain = desc.layers == 1 && desc.samples[0] == 1 && desc.usage <= 1 && desc.bind == 8 && desc.cpu == 0 && desc.misc == 0;
    if !is_compressed || !is_plain {
        return 0;
    }
    let limit = limit_for(desc.width.max(desc.height).into());
    if limit > 0 { dropped(limit, desc.width.into(), desc.height, desc.mips as u16) } else { 0 }
}

/// Windows gives a texture its memory only once it is used, so a game that makes many at once would fill the card unnoticed.
unsafe fn count_in(texture: Ptr, desc: &Desc) {
    let is_large = desc.width.max(desc.height) > 512 && desc.bind == 8 && desc.layers == 1 && desc.misc & TILED == 0;
    if texture.is_null() || !is_large || !matches!(desc.format, 70..=84 | 94..=99) || !SMART.load(SeqCst) {
        return;
    }
    let half = if matches!(desc.format, 70..=72 | 79..=81) { 2 } else { 1 }; // BC1 and BC4 take half a byte per pixel
    let largest = u64::from(desc.width) * u64::from(desc.height) / half;
    let promised = if desc.mips == 1 { largest } else { largest * 4 / 3 };
    PROMISED.fetch_add(promised, SeqCst);
    let object = Box::into_raw(Box::new(Kept { methods: &*METHODS, count: AtomicU32::new(1), drop: 0, heap: 0, saved: 0, promised }));
    unsafe {
        com!(texture, 6, (&super::KEPT, object.cast()) : (*const Guid, Ptr) -> Hr);
        kept_release(object.cast()); // the texture has its own reference now
    }
}

/// `create` is Windows' own function for the description the game used.
unsafe fn make(device: Ptr, desc: &Desc, data: *const Data, create: impl Fn(&Desc) -> Ptr) -> Option<Ptr> {
    unsafe {
        let drop = wanted(desc);
        if drop == 0 || desc.mips == 0 && !data.is_null() {
            return None;
        }
        let newer = query(device, &DEVICE2)?;
        let mut context = null_mut();
        com!(newer, 50, (&mut context) : (*mut Ptr) -> ());
        // Windows takes the context's lock while it makes a tiled texture. Another thread that draws can hold that lock and wait
        // for the one this thread holds then, so this thread takes the context's lock first.
        let guard = query(context, &MULTITHREAD);
        if let Some(guard) = guard {
            com!(guard, 3, () : () -> ());
        }
        let texture = create(&Desc { usage: 0, misc: TILED, ..*desc });
        let is_ready = !texture.is_null() && give_memory(newer, context, texture, drop).is_some();
        if is_ready && !data.is_null() {
            for mip in drop..desc.mips {
                let data = &*data.add(mip as usize);
                com!(context, 48, (texture, mip, null(), data.bytes, data.row, data.slice) : (Ptr, u32, *const c_void, *const c_void, u32, u32) -> ());
            }
        }
        if !is_ready && !texture.is_null() {
            release(texture);
        }
        if let Some(guard) = guard {
            com!(guard, 4, () : () -> ());
            release(guard);
        }
        [newer, context].into_iter().for_each(|o| release(o));
        is_ready.then_some(())?;
        COUNT.fetch_add(1, SeqCst);
        PEAK.fetch_max(SAVED.load(SeqCst), SeqCst);
        Some(texture)
    }
}

unsafe fn give_memory(device: Ptr, context: Ptr, texture: Ptr, drop: u32) -> Option<()> {
    unsafe {
        let (mut total, mut packed, mut count, mut first) = (0u32, [0u32; 3], 1u32, [0u32; 3]);
        com!(device, 52, (texture, &mut total, packed.as_mut_ptr(), null_mut(), &mut count, drop, first.as_mut_ptr()) : (Ptr, *mut u32, *mut u32, Ptr, *mut u32, u32, *mut u32) -> ());
        let standard = packed[0] & 0xFF;
        let first = if drop == standard { packed[2] } else { first[2] };
        (count == 1 && drop <= standard && first > 0 && first < total).then_some(())?;
        let tiles = total - first;

        const TILE_POOL: u32 = 0x20000;
        let (about, mut pool) = ([(1 + tiles) * TILE as u32, 0, 0, 0, TILE_POOL, 0], null_mut());
        com!(device, 3, (about.as_ptr(), null(), &mut pool) : (*const u32, *const c_void, *mut Ptr) -> Hr);
        if pool.is_null() {
            return None;
        }
        let saved = u64::from(first - 1) * TILE;
        let promised = u64::from(1 + tiles) * TILE;
        PROMISED.fetch_add(promised, SeqCst);
        let object = Box::into_raw(Box::new(Kept { methods: &*METHODS, count: AtomicU32::new(1), drop, heap: pool as usize, saved, promised }));
        SAVED.fetch_add(saved, SeqCst);
        const SAME_TILE: u32 = 4;
        let (start, region) = ([0u32; 4], [total, 0, 0, 0]); // counts on through all mips
        let (kinds, places, counts) = ([SAME_TILE, 0], [0, 1], [first, tiles]);
        let mapped = com!(context, 134, (texture, 1, start.as_ptr(), region.as_ptr(), pool, 2, kinds.as_ptr(), places.as_ptr(), counts.as_ptr(), 0)
            : (Ptr, u32, *const u32, *const u32, Ptr, u32, *const u32, *const u32, *const u32, u32) -> Hr);
        let carried = com!(texture, 6, (&super::KEPT, object.cast()) : (*const Guid, Ptr) -> Hr);
        kept_release(object.cast()); // the texture has its own reference now
        (mapped >= 0 && carried >= 0).then_some(())?;

        hook(texture, 10, TEXTURE_SLOTS + 10, describe as *const () as usize);
        if let Some(newer) = query(texture, &TEXTURE1) {
            hook(newer, 11, TEXTURE_SLOTS + 11, describe1 as *const () as usize);
            release(newer);
        }
        Some(())
    }
}

// ---- Hooks ----

unsafe fn hook_device(device: Ptr) {
    unsafe {
        let mut options = [0u32; 4]; // D3D11_FEATURE_DATA_D3D11_OPTIONS1 begins with the tier of tiled resources
        com!(device, 33, (10, options.as_mut_ptr(), 16) : (i32, *mut u32, u32) -> Hr);
        if options[0] == 0 || LIMIT.load(SeqCst) == 0 || !stay() {
            return;
        }
        // Games make textures on several threads, and memory is given through the context that only one of them may use.
        const ONE_THREAD_ONLY: u32 = 1;
        if com!(device, 38, () : () -> u32) & ONE_THREAD_ONLY == 0 {
            let mut context = null_mut();
            com!(device, 40, (&mut context) : (*mut Ptr) -> ());
            let guard = query(context, &MULTITHREAD);
            release(context);
            let Some(guard) = guard else { return };
            com!(guard, 5, (1) : (i32) -> i32);
            release(guard);
        }
        // Views come first: none may be made with the usual function for a smaller texture.
        hook(device, 7, DIRECT3D11 + 7, view as *const () as usize);
        if let Some(newer) = query(device, &DEVICE3) {
            hook(newer, 57, DIRECT3D11 + 57, view1 as *const () as usize);
            hook(newer, 54, DIRECT3D11 + 54, create1 as *const () as usize);
            release(newer);
        }
        hook(device, 5, DIRECT3D11 + 5, create as *const () as usize);
        start_report();
    }
}

unsafe extern "system" fn create(this: Ptr, desc: *const Desc, data: *const Data, out: *mut Ptr) -> Hr {
    unsafe {
        let real = |desc: *const Desc, data: *const Data, out: *mut Ptr| original!(DIRECT3D11 + 5, (this, desc, data, out) : (Ptr, *const Desc, *const Data, *mut Ptr) -> Hr);
        let ours = |desc: &Desc| {
            let mut texture = null_mut();
            real(desc, null(), &mut texture);
            texture
        };
        let made = desc.as_ref().filter(|_| !out.is_null()).and_then(|d| make(this, d, data, ours));
        if let Some(texture) = made {
            *out = texture;
            return 0;
        }
        let result = real(desc, data, out);
        if result >= 0 && !out.is_null() {
            count_in(*out, &*desc);
        }
        result
    }
}
unsafe extern "system" fn create1(this: Ptr, desc: *const Desc1, data: *const Data, out: *mut Ptr) -> Hr {
    unsafe {
        let real = |desc: *const Desc1, data: *const Data, out: *mut Ptr| original!(DIRECT3D11 + 54, (this, desc, data, out) : (Ptr, *const Desc1, *const Data, *mut Ptr) -> Hr);
        let ours = |desc: &Desc| {
            let mut texture = null_mut();
            real(&Desc1 { base: *desc, layout: 0 }, null(), &mut texture);
            texture
        };
        let made = desc.as_ref().filter(|d| !out.is_null() && d.layout == 0).and_then(|d| make(this, &d.base, data, ours));
        if let Some(texture) = made {
            *out = texture;
            return 0;
        }
        let result = real(desc, data, out);
        if result >= 0 && !out.is_null() {
            count_in(*out, &(*desc).base);
        }
        result
    }
}

/// A view description is the format, the kind of view, then for a texture its first mip and their number.
unsafe fn moved<const FIELDS: usize>(texture: Ptr, desc: *const [u32; FIELDS]) -> Option<[u32; FIELDS]> {
    const TEXTURE: u32 = 4;
    const ARRAY: u32 = 5;
    unsafe {
        let (drop, _) = carried(texture, ASK).filter(|(drop, _)| *drop > 0)?;
        let mut view = desc.as_ref().copied().unwrap_or_else(|| {
            let mut about = std::mem::MaybeUninit::<Desc>::uninit();
            com!(texture, 10, (about.as_mut_ptr()) : (*mut Desc) -> ());
            let mut view = [0; FIELDS];
            view[..4].copy_from_slice(&[about.assume_init().format as u32, TEXTURE, 0, u32::MAX]);
            view
        });
        matches!(view[1], TEXTURE | ARRAY).then_some(())?;
        (view[2], view[3]) = beyond(view[2], view[3], drop);
        Some(view)
    }
}
unsafe extern "system" fn view(this: Ptr, texture: Ptr, desc: *const [u32; 6], out: *mut Ptr) -> Hr {
    unsafe {
        let changed = moved(texture, desc);
        original!(DIRECT3D11 + 7, (this, texture, changed.as_ref().map_or(desc, |c| c), out) : (Ptr, Ptr, *const [u32; 6], *mut Ptr) -> Hr)
    }
}
unsafe extern "system" fn view1(this: Ptr, texture: Ptr, desc: *const [u32; 7], out: *mut Ptr) -> Hr {
    unsafe {
        let changed = moved(texture, desc);
        original!(DIRECT3D11 + 57, (this, texture, changed.as_ref().map_or(desc, |c| c), out) : (Ptr, Ptr, *const [u32; 7], *mut Ptr) -> Hr)
    }
}

// Games make copies for the processor from this answer, and those cannot be tiled.
unsafe extern "system" fn describe(this: Ptr, out: *mut Desc) {
    unsafe {
        original!(TEXTURE_SLOTS + 10, (this, out) : (Ptr, *mut Desc) -> ());
        if carried(this, ASK).is_some_and(|(drop, _)| drop > 0) {
            (*out).misc &= !TILED;
        }
    }
}
unsafe extern "system" fn describe1(this: Ptr, out: *mut Desc1) {
    unsafe {
        original!(TEXTURE_SLOTS + 11, (this, out) : (Ptr, *mut Desc1) -> ());
        if carried(this, ASK).is_some_and(|(drop, _)| drop > 0) {
            (*out).base.misc &= !TILED;
            (*out).layout = 0;
        }
    }
}

// ---- Standing in for d3d11.dll ----

const FAILED: Hr = 0x8000_4005u32 as Hr;

/// Stands for functions that this PC's d3d11.dll does not have.
extern "system" fn missing() -> Hr {
    FAILED
}

fn real(name: &CStr) -> usize {
    static REAL: LazyLock<usize> = LazyLock::new(|| system_file("d3d11.dll"));
    // SAFETY: the name ends with a zero.
    unsafe { GetProcAddress(*REAL as Ptr, name.as_ptr().cast()) }
}

unsafe fn after_creating(result: Hr, device: *mut Ptr) -> Hr {
    settings();
    unsafe {
        if result >= 0 && !device.is_null() && !(*device).is_null() {
            hook_device(*device);
        }
    }
    result
}

#[unsafe(export_name = "OptiApp_D3D11CreateDevice")]
unsafe extern "system" fn D3D11CreateDevice(adapter: Ptr, kind: i32, software: Ptr, flags: u32, levels: *const i32, count: u32, sdk: u32, device: *mut Ptr, level: *mut i32, context: *mut Ptr) -> Hr {
    type Real = unsafe extern "system" fn(Ptr, i32, Ptr, u32, *const i32, u32, u32, *mut Ptr, *mut i32, *mut Ptr) -> Hr;
    match real(c"D3D11CreateDevice") {
        0 => FAILED,
        real => unsafe { after_creating(std::mem::transmute::<usize, Real>(real)(adapter, kind, software, flags, levels, count, sdk, device, level, context), device) },
    }
}

#[unsafe(export_name = "OptiApp_D3D11CreateDeviceAndSwapChain")]
unsafe extern "system" fn D3D11CreateDeviceAndSwapChain(
    adapter: Ptr, kind: i32, software: Ptr, flags: u32, levels: *const i32, count: u32, sdk: u32, desc: Ptr, chain: *mut Ptr, device: *mut Ptr, level: *mut i32, context: *mut Ptr,
) -> Hr {
    type Real = unsafe extern "system" fn(Ptr, i32, Ptr, u32, *const i32, u32, u32, Ptr, *mut Ptr, *mut Ptr, *mut i32, *mut Ptr) -> Hr;
    match real(c"D3D11CreateDeviceAndSwapChain") {
        0 => FAILED,
        real => unsafe { after_creating(std::mem::transmute::<usize, Real>(real)(adapter, kind, software, flags, levels, count, sdk, desc, chain, device, level, context), device) },
    }
}

exports! { D3D11CreateDevice 22 D3D11CreateDeviceAndSwapChain 23 }
jump_on! {
    CreateDirect3D11DeviceFromDXGIDevice 16 CreateDirect3D11SurfaceFromDXGISurface 17 D3D11CoreCreateDevice 18 D3D11CoreCreateLayeredDevice 19
    D3D11CoreGetLayeredDeviceSize 20 D3D11CoreRegisterLayers 21 D3D11CreateDeviceForD3D12 1 D3D11On12CreateDevice 24 D3DKMTCloseAdapter 2
    D3DKMTCreateAllocation 25 D3DKMTCreateContext 26 D3DKMTCreateDevice 27 D3DKMTCreateSynchronizationObject 28 D3DKMTDestroyAllocation 3
    D3DKMTDestroyContext 4 D3DKMTDestroyDevice 5 D3DKMTDestroySynchronizationObject 6 D3DKMTEscape 29 D3DKMTGetContextSchedulingPriority 30
    D3DKMTGetDeviceState 31 D3DKMTGetDisplayModeList 32 D3DKMTGetMultisampleMethodList 33 D3DKMTGetRuntimeData 34 D3DKMTGetSharedPrimaryHandle 35
    D3DKMTLock 36 D3DKMTOpenAdapterFromHdc 37 D3DKMTOpenResource 38 D3DKMTPresent 7 D3DKMTQueryAdapterInfo 8 D3DKMTQueryAllocationResidency 39
    D3DKMTQueryResourceInfo 40 D3DKMTRender 41 D3DKMTSetAllocationPriority 42 D3DKMTSetContextSchedulingPriority 43 D3DKMTSetDisplayMode 44
    D3DKMTSetDisplayPrivateDriverFormat 9 D3DKMTSetGammaRamp 45 D3DKMTSetVidPnSourceOwner 46 D3DKMTSignalSynchronizationObject 10 D3DKMTUnlock 11
    D3DKMTWaitForSynchronizationObject 12 D3DKMTWaitForVerticalBlankEvent 47 D3DPerformance_BeginEvent 48 D3DPerformance_EndEvent 49
    D3DPerformance_GetStatus 50 D3DPerformance_SetMarker 51 EnableFeatureLevelUpgrade 13 OpenAdapter10 14 OpenAdapter10_2 15
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the graphics card that Windows imitates with the processor.
    #[test]
    fn makes_a_texture_smaller() {
        let _alone = super::super::tests::ALONE.lock().unwrap();
        unsafe {
            let (mut device, mut context, mut texture, mut copy, mut shown) = (null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
            LIMIT.store(2048, SeqCst); // there is no settings file beside the tests
            assert!(D3D11CreateDevice(null_mut(), 5, null_mut(), 0, null(), 0, 7, &mut device, null_mut(), &mut context) >= 0);
            LIMIT.store(2048, SeqCst); // creating read the missing file
            hook_device(device);
            let mips: Vec<Vec<u8>> = (0..13).map(|m| vec![m + 1; (1024usize >> m).max(1).pow(2) * 16]).collect();
            let data: Vec<Data> = mips.iter().enumerate().map(|(m, b)| Data { bytes: b.as_ptr().cast(), row: (1024 >> m).max(1) * 16, slice: 0 }).collect();
            let desc = Desc { width: 4096, height: 4096, mips: 13, layers: 1, format: 98, samples: [1, 0], usage: 1, bind: 8, cpu: 0, misc: 0 };
            assert!(com!(device, 5, (&desc, data.as_ptr(), &mut texture) : (*const Desc, *const Data, *mut Ptr) -> Hr) >= 0);
            assert!(carried(texture, ASK).is_some_and(|(drop, pool)| drop == 1 && pool != 0));

            let mut told = desc;
            com!(texture, 10, (&mut told) : (*mut Desc) -> ());
            assert_eq!((told.width, told.mips, told.misc), (4096, 13, 0), "the game sees what it asked for");
            told = Desc { usage: 3, bind: 0, cpu: 0x20000, ..told };
            assert!(com!(device, 5, (&told, null(), &mut copy) : (*const Desc, *const Data, *mut Ptr) -> Hr) >= 0, "a copy to read");
            com!(context, 47, (copy, texture) : (Ptr, Ptr) -> ());
            for mip in 1..13u32 {
                let mut mapped = Data { bytes: null(), row: 0, slice: 0 };
                assert!(com!(context, 14, (copy, mip, 1, 0, (&raw mut mapped).cast()) : (Ptr, u32, u32, u32, Ptr) -> Hr) >= 0);
                assert_eq!(*mapped.bytes.cast::<u8>(), mip as u8 + 1, "mip {mip}");
                com!(context, 15, (copy, mip) : (Ptr, u32) -> ());
            }
            assert!(com!(device, 7, (texture, null(), &mut shown) : (Ptr, *const c_void, *mut Ptr) -> Hr) >= 0);
            let mut about = [0u32; 6];
            com!(shown, 8, (about.as_mut_ptr()) : (*mut u32) -> ());
            assert_eq!(about[..4], [98, 4, 1, 12], "the view begins at the first mip with memory");
            [shown, copy, texture].into_iter().for_each(|o| release(o));
            com!(context, 111, () : () -> ());
            assert_eq!((SAVED.load(SeqCst), com!(device, 39, () : () -> Hr)), (0, 0));
        }
    }

    #[test]
    fn has_an_answer_for_every_function() {
        look_up();
        assert_ne!(to::D3D11On12CreateDevice.load(SeqCst), first as *const () as Ptr);
        assert_ne!(to::D3D11On12CreateDevice.load(SeqCst), missing as *const () as Ptr);
    }
}
