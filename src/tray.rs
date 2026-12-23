//! The icon next to the clock: opens the window again and starts games. Runs on its own thread with its own hidden window.
use crate::strings::t;
use crate::win::wide;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub enum Event {
    Quit,
    Play(PathBuf),
}

const CLICKED: u32 = WM_APP + 1;
const OPEN: usize = 1;
const QUIT: usize = 2;
const FIRST_GAME: usize = 10;

/// Name and program of the games in the menu.
pub static GAMES: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
static SEND: OnceLock<Box<dyn Fn(Event) + Send + Sync>> = OnceLock::new();
static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
static ICON_WINDOW: AtomicIsize = AtomicIsize::new(0);

fn show(command: SHOW_WINDOW_CMD) {
    let window = MAIN_WINDOW.load(Ordering::Relaxed) as HWND;
    // SAFETY: these calls accept any window handle, also one that no longer exists.
    unsafe {
        ShowWindow(window, command);
        if command != SW_HIDE {
            SetForegroundWindow(window);
        }
    }
}

pub fn hide_window() {
    show(SW_HIDE);
}

fn icon_data(window: HWND) -> NOTIFYICONDATAW {
    let mut data = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: window, uID: 1, ..Default::default() };
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = CLICKED;
    let tip = wide("OptiApp");
    data.szTip[..tip.len()].copy_from_slice(&tip);
    data
}

fn add_icon(window: HWND) {
    let mut data = icon_data(window);
    // SAFETY: icon number 1 is this program's own (see build.rs), and the structure has its size set.
    unsafe {
        data.hIcon = LoadIconW(GetModuleHandleW(null()), 1 as *const u16);
        Shell_NotifyIconW(NIM_ADD, &data);
    }
}

/// Windows would otherwise show the icon until the mouse passes over it.
pub fn remove_icon() {
    let window = ICON_WINDOW.load(Ordering::Relaxed);
    if window != 0 {
        // SAFETY: the structure has its size set.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &icon_data(window as HWND)) };
    }
}

fn menu(window: HWND) {
    let games = GAMES.lock().unwrap().clone();
    // SAFETY: the menu is destroyed after use, and all texts outlive the calls.
    let choice = unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, OPEN, wide(t("OptiApp'i aç")).as_ptr());
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        for (i, (name, _)) in games.iter().enumerate() {
            AppendMenuW(menu, MF_STRING, FIRST_GAME + i, wide(name.replace('&', "&&")).as_ptr());
        }
        if !games.is_empty() {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        }
        AppendMenuW(menu, MF_STRING, QUIT, wide(t("Çık")).as_ptr());
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        SetForegroundWindow(window); // without this the menu stays open when the user clicks elsewhere
        let choice = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, 0, window, null());
        DestroyMenu(menu);
        choice as usize
    };
    choose(choice, &games);
}

fn choose(choice: usize, games: &[(String, PathBuf)]) {
    let Some(send) = SEND.get() else { return };
    match choice {
        0 => {}
        OPEN => show(SW_SHOW),
        QUIT => send(Event::Quit),
        _ => {
            if let Some((_, exe)) = games.get(choice - FIRST_GAME) {
                send(Event::Play(exe.clone()));
            }
        }
    }
}

unsafe extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    static TASKBAR_CREATED: OnceLock<u32> = OnceLock::new();
    // SAFETY: the text is zero-terminated.
    let taskbar_created = *TASKBAR_CREATED.get_or_init(|| unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) });
    match message {
        CLICKED if l as u32 == WM_LBUTTONUP => show(SW_SHOW),
        CLICKED if l as u32 == WM_RBUTTONUP => menu(window),
        WM_COMMAND => choose(w, &GAMES.lock().unwrap().clone()),
        _ if message == taskbar_created => add_icon(window), // Explorer was restarted
        // SAFETY: passes on what Windows sent.
        _ => return unsafe { DefWindowProcW(window, message, w, l) },
    }
    0
}

/// `window` is the app's main window; `send` is called on the tray's thread.
pub fn start(window: isize, send: impl Fn(Event) + Send + Sync + 'static) {
    MAIN_WINDOW.store(window, Ordering::Relaxed);
    if SEND.set(Box::new(send)).is_err() {
        return;
    }
    std::thread::spawn(|| {
        let name = wide("OptiAppTray");
        // SAFETY: the class name outlives the window, and the loop ends with the process.
        unsafe {
            let module = GetModuleHandleW(null());
            let class = WNDCLASSW { lpfnWndProc: Some(on_message), hInstance: module, lpszClassName: name.as_ptr(), ..Default::default() };
            RegisterClassW(&class);
            let window = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, null_mut(), null_mut(), module, null::<c_void>());
            ICON_WINDOW.store(window as isize, Ordering::Relaxed);
            add_icon(window);
            let mut message = MSG::default();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    });
}
