//! The few Windows calls that have no Rust equivalent.
use image::RgbaImage;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::MapVirtualKeyW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The "original file name" in a program file's version information.
pub fn original_file_name(file: &Path) -> Option<String> {
    let file = wide(file);
    // SAFETY: the buffer has the size Windows asked for, and VerQueryValueW returns pointers into it with their length.
    unsafe {
        let size = GetFileVersionInfoSizeW(file.as_ptr(), null_mut());
        let mut data = vec![0u8; size as usize];
        if size == 0 || GetFileVersionInfoW(file.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let query = |name: &str| {
            let (mut value, mut len) = (null_mut::<c_void>(), 0);
            let found = VerQueryValueW(data.as_ptr().cast(), wide(name).as_ptr(), &mut value, &mut len);
            (found != 0 && len > 0).then_some((value.cast::<u16>(), len as usize))
        };
        let (language, _) = query(r"\VarFileInfo\Translation").filter(|(_, bytes)| *bytes >= 4)?;
        let (language, code_page) = (language.read_unaligned(), language.add(1).read_unaligned());
        let (text, len) = query(&format!(r"\StringFileInfo\{language:04x}{code_page:04x}\OriginalFilename"))?;
        let text = std::slice::from_raw_parts(text, len);
        Some(String::from_utf16_lossy(text).trim_end_matches('\0').to_string())
    }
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

/// What is printed on the key in the user's keyboard layout, or the key's English name.
pub fn key_name(code: u8) -> String {
    // SAFETY: takes and returns plain numbers.
    let letter = unsafe { MapVirtualKeyW(code.into(), 2) } & 0x7FFF; // the top bit marks accent keys
    let is_numpad = (0x60..=0x6F).contains(&code);
    if let Some(letter) = char::from_u32(letter).filter(|c| *c > ' ' && !is_numpad) {
        return letter.to_uppercase().to_string();
    }
    let name = match code {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "Caps Lock",
        0x20 => "Space",
        0x21 => "Page Up",
        0x22 => "Page Down",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2C => "Print Screen",
        0x2D => "Insert",
        0x2E => "Delete",
        0x5D => "Menu",
        0x60..=0x69 => return format!("Num {}", code - 0x60),
        0x6A => "Num *",
        0x6B => "Num +",
        0x6D => "Num -",
        0x6E => "Num .",
        0x6F => "Num /",
        0x70..=0x87 => return format!("F{}", code - 0x6F),
        0x90 => "Num Lock",
        0x91 => "Scroll Lock",
        0xAD => "Mute",
        0xAE => "Volume Down",
        0xAF => "Volume Up",
        0xB0 => "Next Track",
        0xB1 => "Previous Track",
        0xB2 => "Stop",
        0xB3 => "Play/Pause",
        _ => return format!("0x{code:02X}"),
    };
    name.into()
}

pub fn is_turkish() -> bool {
    // SAFETY: no arguments. The low 10 bits are the language.
    unsafe { GetUserDefaultUILanguage() & 0x3FF == 0x1F }
}

/// Matches the title bar to the app; older Windows versions ignore this.
pub fn dark_title_bar(window: isize) {
    let (dark, caption) = (1u32, 0x001B_1614u32); // the colour is BGR
    for (attribute, value) in [(20, dark), (35, caption)] {
        // SAFETY: the pointer is valid for the 4 bytes passed.
        unsafe { DwmSetWindowAttribute(window as _, attribute, (&raw const value).cast(), 4) };
    }
}

/// Starts a program, or opens an address with the program Windows uses for it.
pub fn open(target: &str, dir: &Path) -> std::io::Result<()> {
    let (target, dir) = (wide(target), wide(dir));
    // SAFETY: both texts are zero-terminated and outlive the call.
    let result = unsafe { ShellExecuteW(null_mut(), null_mut(), target.as_ptr(), null_mut(), dir.as_ptr(), SW_SHOWNORMAL) };
    if result as usize > 32 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// For errors before the app's own window exists.
pub fn error_box(text: &str) {
    // SAFETY: both texts are zero-terminated and outlive the call.
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("OptiApp").as_ptr(), MB_ICONERROR) };
}
