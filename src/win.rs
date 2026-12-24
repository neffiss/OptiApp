//! The few Windows calls that have no Rust equivalent.
use image::RgbaImage;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::fs::{File, Metadata};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Devices::Display::*;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE, LocalFree, SYSTEMTIME};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Security::WinTrust::*;
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{IOCTL_STORAGE_QUERY_PROPERTY, StorageDeviceSeekPenaltyProperty};
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::Power::{PowerGetActiveScheme, PowerSetActiveScheme};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, VkKeyScanW};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Where apps keep their data.
pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default()
}

/// The folder of the user who plays; only on Linux it depends on the game.
pub fn user_folder(_prefix: Option<&Path>) -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").map(PathBuf::from)
}

pub fn system_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32")
}

/// Runs one of Windows' own tools without a window and returns what it printed, or what went wrong.
fn run_tool(name: &str, arguments: &[&std::ffi::OsStr]) -> Result<String, String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new(system_dir().join(name)).args(arguments).creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if output.status.success() { Ok(text(&output.stdout)) } else { Err(text(&output.stderr).trim().into()) }
}

// shortcut: relies on Windows' own tar.exe, which opens .7z on Windows 11; use the same crate as on Linux to support Windows 10.
pub fn unpack(archive: &Path, target: &Path) -> Result<(), String> {
    run_tool("tar.exe", &["-xf".as_ref(), archive.as_ref(), "-C".as_ref(), target.as_ref()]).map(|_| ())
}

/// Entries of Windows' event log as XML, newest first.
pub fn events(log: &str, query: &str) -> Result<String, String> {
    run_tool("wevtutil.exe", &["qe", log, query, "/f:xml", "/rd:true", "/c:300"].map(AsRef::as_ref))
}

pub fn is_link(meta: &Metadata) -> bool {
    const REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & REPARSE_POINT != 0
}

/// Fails while another program has the file open.
pub fn open_alone(file: &Path) -> std::io::Result<File> {
    File::options().read(true).write(true).share_mode(0).open(file)
}

pub fn drive_of(dir: &Path) -> PathBuf {
    dir.ancestors().last().unwrap_or(dir).into()
}

const GPU_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";

/// What Windows' own graphics settings hold for a program.
pub fn gpu_setting(exe: &Path) -> String {
    RegKey::predef(HKEY_CURRENT_USER).open_subkey(GPU_KEY).and_then(|k| k.get_value(exe.as_os_str())).unwrap_or_default()
}

pub fn set_gpu_setting(exe: &Path, value: &str) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(GPU_KEY)?;
    if !value.is_empty() {
        return key.set_value(exe.as_os_str(), &value);
    }
    key.delete_value(exe.as_os_str()).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// The picture Windows shows for a program.
pub fn exe_icon(file: &Path) -> Option<RgbaImage> {
    const SIZE: i32 = 48;
    let mut path = [0u16; 260];
    let name = wide(file);
    path.get_mut(..name.len())?.copy_from_slice(&name);
    // SAFETY: all handles are checked and released, and GetDIBits writes exactly SIZE * SIZE pixels.
    unsafe {
        let mut icon: HICON = null_mut();
        if PrivateExtractIconsW(path.as_ptr(), 0, SIZE, SIZE, &mut icon, null_mut(), 1, 0) != 1 || icon.is_null() {
            return None;
        }
        let mut info: ICONINFO = std::mem::zeroed();
        let ok = GetIconInfo(icon, &mut info) != 0;
        DestroyIcon(icon);
        if !ok {
            return None;
        }
        let screen = GetDC(null_mut());
        let pixels = |bitmap: HBITMAP| {
            let mut format: BITMAPINFO = std::mem::zeroed();
            format.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            format.bmiHeader.biWidth = SIZE;
            format.bmiHeader.biHeight = -SIZE; // top row first
            format.bmiHeader.biPlanes = 1;
            format.bmiHeader.biBitCount = 32;
            let mut out = vec![0u8; (SIZE * SIZE * 4) as usize];
            let rows = GetDIBits(screen, bitmap, 0, SIZE as u32, out.as_mut_ptr().cast(), &mut format, DIB_RGB_COLORS);
            (rows == SIZE).then_some(out)
        };
        let (color, mask) = (pixels(info.hbmColor), pixels(info.hbmMask));
        ReleaseDC(null_mut(), screen);
        DeleteObject(info.hbmColor);
        DeleteObject(info.hbmMask);

        let (mut color, mask) = (color?, mask?);
        let has_alpha = color.chunks(4).any(|p| p[3] != 0); // old icons use the mask instead
        for (pixel, mask) in color.chunks_mut(4).zip(mask.chunks(4)) {
            pixel.swap(0, 2); // Windows stores blue first
            if !has_alpha {
                pixel[3] = if mask[0] == 0 { 255 } else { 0 };
            }
        }
        RgbaImage::from_raw(SIZE as u32, SIZE as u32, color)
    }
}

/// What a key types in the user's keyboard layout, if anything. Keys have the numbers Windows gives them.
pub fn key_letter(code: u8) -> Option<char> {
    // SAFETY: takes and returns plain numbers.
    char::from_u32(unsafe { MapVirtualKeyW(code.into(), 2) } & 0x7FFF) // the top bit marks accent keys
}

/// The key that types this character in the user's keyboard layout.
pub fn key_typing(letter: char) -> Option<u8> {
    // SAFETY: takes and returns plain numbers. The low half is the key, or -1 when no key types it.
    let key = unsafe { VkKeyScanW(u16::try_from(u32::from(letter)).ok()?) };
    (key != -1).then_some(key as u8)
}

pub fn is_turkish() -> bool {
    // SAFETY: no arguments. The low 10 bits are the language.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}

/// Starts a program, or opens an address with the program Windows uses for it.
pub fn open(target: &str, dir: &Path) -> std::io::Result<()> {
    let (target, dir) = (wide(target), wide(dir));
    // SAFETY: both texts are zero-terminated and outlive the call.
    let result = unsafe { ShellExecuteW(null_mut(), null_mut(), target.as_ptr(), null_mut(), dir.as_ptr(), SW_SHOWNORMAL) };
    if result as usize > 32 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Shows a folder in Explorer.
pub fn open_folder(dir: &Path) {
    let _ = std::process::Command::new("explorer.exe").arg(dir).spawn(); // nothing to undo if it fails
}

/// Whether the file is unchanged since a publisher that Windows trusts signed it.
pub fn is_signed(file: &Path) -> bool {
    let path = wide(file);
    let mut info = WINTRUST_FILE_INFO { cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32, pcwszFilePath: path.as_ptr(), ..Default::default() };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        dwStateAction: WTD_STATEACTION_VERIFY,
        ..Default::default()
    };
    data.Anonymous.pFile = &mut info;
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: both structures and the path outlive the two calls; the second one frees what the first one kept.
    unsafe {
        let result = WinVerifyTrust(null_mut(), &mut action, (&raw mut data).cast());
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut action, (&raw mut data).cast());
        result == 0
    }
}

pub struct Screen {
    pub is_main: bool,
    pub width: u32,
    pub height: u32,
    pub rate: u32,
    /// What the screen offers at its current resolution.
    pub rates: Vec<u32>,
}

/// Where the registry describes each graphics card in use, below HKEY_LOCAL_MACHINE.
pub fn card_keys() -> Vec<String> {
    let mut keys = Vec::new();
    for number in 0.. {
        let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: the structure has its size set.
        if unsafe { EnumDisplayDevicesW(null_mut(), number, &mut device, 0) } == 0 {
            break;
        }
        let end = device.DeviceKey.iter().position(|c| *c == 0).unwrap_or(device.DeviceKey.len());
        let key = String::from_utf16_lossy(&device.DeviceKey[..end]);
        keys.extend(key.get(r"\Registry\Machine\".len()..).map(String::from)); // Windows varies the upper and lower case
    }
    keys
}

fn screen_mode(device: &[u16], number: u32) -> Option<DEVMODEW> {
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: the name is zero-terminated and the structure has its size set.
    (unsafe { EnumDisplaySettingsExW(device.as_ptr(), number, &mut mode, 0) } != 0).then_some(mode)
}

pub fn screens() -> Vec<Screen> {
    let mut found = Vec::new();
    for number in 0.. {
        let mut device = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: the structure has its size set.
        if unsafe { EnumDisplayDevicesW(null_mut(), number, &mut device, 0) } == 0 {
            break;
        }
        if device.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP == 0 {
            continue;
        }
        let Some(now) = screen_mode(&device.DeviceName, ENUM_CURRENT_SETTINGS) else { continue };
        let is_same_size = |m: &DEVMODEW| (m.dmPelsWidth, m.dmPelsHeight) == (now.dmPelsWidth, now.dmPelsHeight);
        let modes = (0..).map_while(|n| screen_mode(&device.DeviceName, n)).filter(is_same_size);
        let mut rates: Vec<u32> = modes.map(|m| m.dmDisplayFrequency).filter(|r| *r > 1).collect();
        rates.sort();
        rates.dedup();
        let is_main = device.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0;
        found.push(Screen { is_main, width: now.dmPelsWidth, height: now.dmPelsHeight, rate: now.dmDisplayFrequency, rates });
    }
    found
}

/// Changes the main screen until `reset_refresh_rate` or the next restart; Windows' own setting stays as it is.
pub fn set_refresh_rate(rate: u32) -> bool {
    let mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, dmFields: DM_DISPLAYFREQUENCY, dmDisplayFrequency: rate, ..Default::default() };
    // SAFETY: a null name is the main screen, and the structure outlives the call.
    unsafe { ChangeDisplaySettingsExW(null_mut(), &mode, null_mut(), 0, null_mut()) == DISP_CHANGE_SUCCESSFUL }
}

pub fn reset_refresh_rate() {
    // SAFETY: null everywhere means "back to the saved settings".
    unsafe { ChangeDisplaySettingsExW(null_mut(), null_mut(), null_mut(), 0, null_mut()) };
}

/// Turns HDR on or off on every screen that has it. Returns how many screens changed.
pub fn set_hdr(on: bool) -> usize {
    const SUPPORTED: u32 = 1;
    const ENABLED: u32 = 2;
    let (mut path_count, mut mode_count) = (0, 0);
    // SAFETY: Windows gets arrays of the sizes it asked for, and every request states its own type and size.
    unsafe {
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count) != 0 {
            return 0;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); path_count as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); mode_count as usize];
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut path_count, paths.as_mut_ptr(), &mut mode_count, modes.as_mut_ptr(), null_mut()) != 0 {
            return 0;
        }
        let mut changed = 0;
        for path in &paths[..path_count as usize] {
            let mut info = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
            let header = |kind, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER { r#type: kind, size: size as u32, adapterId: path.targetInfo.adapterId, id: path.targetInfo.id };
            info.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO, size_of_val(&info));
            if DisplayConfigGetDeviceInfo(&mut info.header) != 0 {
                continue;
            }
            let flags = info.Anonymous.value;
            if flags & SUPPORTED == 0 || (flags & ENABLED != 0) == on {
                continue;
            }
            let mut state = DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE::default();
            state.header = header(DISPLAYCONFIG_DEVICE_INFO_SET_ADVANCED_COLOR_STATE, size_of_val(&state));
            state.Anonymous.value = u32::from(on);
            changed += usize::from(DisplayConfigSetDeviceInfo(&state.header) == 0);
        }
        changed
    }
}

/// Windows' "High performance" power plan.
pub const HIGH_PERFORMANCE: u128 = 0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c;

pub fn power_plan() -> Option<u128> {
    let mut plan = null_mut();
    // SAFETY: on success Windows returns a GUID that has to be freed after reading.
    unsafe {
        if PowerGetActiveScheme(null_mut(), &mut plan) != 0 || plan.is_null() {
            return None;
        }
        let g = *plan;
        LocalFree(plan.cast());
        Some((u128::from(g.data1) << 96) | (u128::from(g.data2) << 80) | (u128::from(g.data3) << 64) | u128::from(u64::from_be_bytes(g.data4)))
    }
}

pub fn set_power_plan(plan: u128) -> bool {
    // SAFETY: the GUID outlives the call.
    unsafe { PowerSetActiveScheme(null_mut(), &windows_sys::core::GUID::from_u128(plan)) == 0 }
}

/// The user's real Documents folder; it is often moved to OneDrive.
pub fn documents() -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: Windows returns a zero-terminated text that has to be freed after reading.
    unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &mut path) == 0;
        let text = (ok && !path.is_null()).then(|| {
            let len = (0..).take_while(|i| *path.add(*i) != 0).count();
            std::ffi::OsString::from_wide(std::slice::from_raw_parts(path, len)).into()
        });
        CoTaskMemFree(path.cast());
        text
    }
}

/// Free and total bytes.
pub fn disk_space(dir: &Path) -> Option<(u64, u64)> {
    let (mut free, mut total) = (0, 0);
    // SAFETY: the path is zero-terminated and both numbers outlive the call.
    (unsafe { GetDiskFreeSpaceExW(wide(dir).as_ptr(), &mut free, &mut total, null_mut()) } != 0).then_some((free, total))
}

/// None when the drive does not tell, as with network drives.
pub fn is_hard_disk(drive: &Path) -> Option<bool> {
    let device = format!(r"\\.\{}", drive.to_string_lossy().trim_end_matches('\\'));
    let file = std::fs::File::options().access_mode(0).share_mode(3).open(device).ok()?; // asks about the drive only, needs no rights
    let (question, mut answer, mut len) = ([StorageDeviceSeekPenaltyProperty as u32, 0, 0], [0u32; 3], 0);
    // SAFETY: both buffers have the layout and the 12 bytes of STORAGE_PROPERTY_QUERY and DEVICE_SEEK_PENALTY_DESCRIPTOR.
    let ok = unsafe { DeviceIoControl(file.as_raw_handle(), IOCTL_STORAGE_QUERY_PROPERTY, question.as_ptr().cast(), 12, answer.as_mut_ptr().cast(), 12, &mut len, null_mut()) };
    (ok != 0 && len >= 9).then_some(answer[2] & 0xFF != 0)
}

pub fn memory_gb() -> u64 {
    let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the structure has its size set.
    unsafe { GlobalMemoryStatusEx(&mut memory) };
    (memory.ullTotalPhys + (1 << 29)) >> 30 // a little is reserved for the hardware, so 15.9 is 16
}

/// "2026-12-23 19:10" in the local time zone, from seconds since 1970.
pub fn local_text(time: u64) -> String {
    let ticks = (time + 11_644_473_600) * 10_000_000; // Windows counts from 1601
    let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut utc, mut t) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: only reads and fills the structures; null is the current time zone.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut utc);
        SystemTimeToTzSpecificLocalTime(null(), &utc, &mut t);
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute)
}

/// The local time as "2026-12-23 19-44-05"; without colons, so it can name a folder.
pub fn local_time() -> String {
    let mut t = SYSTEMTIME::default();
    // SAFETY: only fills the structure.
    unsafe { GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Process number and program file of everything that runs, as far as this user may see it.
/// Bytes of the graphics card's own memory that a program uses, as in the Task Manager. 0 when unknown.
pub fn video_memory(id: u32) -> u64 {
    let path = wide(format!(r"\GPU Process Memory(pid_{id}_*)\Dedicated Usage"));
    let (mut query, mut counter) = (null_mut(), null_mut());
    let (mut size, mut count, mut sum) = (0, 0, 0);
    // SAFETY: Windows says how large the list is, and it is only read when that size was filled.
    unsafe {
        if PdhOpenQueryW(null(), 0, &mut query) != 0 {
            return 0;
        }
        if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) == 0 && PdhCollectQueryData(query) == 0 {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, null_mut());
            let mut list = vec![0u64; (size as usize).div_ceil(8)];
            let items = list.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if size > 0 && PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut size, &mut count, items) == 0 {
                sum = (0..count as usize).map(|i| (*items.add(i)).FmtValue.Anonymous.largeValue.max(0) as u64).sum();
            }
        }
        PdhCloseQuery(query);
    }
    sum
}

pub fn processes() -> Vec<(u32, PathBuf)> {
    let mut found = Vec::new();
    // SAFETY: all handles are checked and closed, and the path buffer is passed with its length.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return found;
        }
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(list, &mut entry) != 0;
        while more {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
            if !process.is_null() {
                let mut path = [0u16; 1024];
                let mut len = path.len() as u32;
                if QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut len) != 0 {
                    found.push((entry.th32ProcessID, std::ffi::OsString::from_wide(&path[..len as usize]).into()));
                }
                CloseHandle(process);
            }
            more = Process32NextW(list, &mut entry) != 0;
        }
        CloseHandle(list);
    }
    found
}

/// Runs a program as administrator after Windows asked the user, and waits for it. None when the user said no.
pub fn run_as_admin(program: &Path, arguments: &str) -> std::io::Result<Option<u32>> {
    const CANCELLED: i32 = 1223;
    let (verb, program, arguments) = (wide("runas"), wide(program), wide(arguments));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: verb.as_ptr(),
        lpFile: program.as_ptr(),
        lpParameters: arguments.as_ptr(),
        nShow: SW_HIDE,
        ..Default::default()
    };
    // SAFETY: all texts outlive the call, and the process handle is closed after use.
    unsafe {
        if ShellExecuteExW(&mut info) == 0 {
            let error = std::io::Error::last_os_error();
            return if error.raw_os_error() == Some(CANCELLED) { Ok(None) } else { Err(error) };
        }
        let mut code = 0;
        if !info.hProcess.is_null() {
            WaitForSingleObject(info.hProcess, INFINITE);
            GetExitCodeProcess(info.hProcess, &mut code);
            CloseHandle(info.hProcess);
        }
        Ok(Some(code))
    }
}
