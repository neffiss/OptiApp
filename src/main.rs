#![cfg_attr(not(test), windows_subsystem = "windows")]
//! The window. Slow work runs on another thread, which reports back with `Msg`.
mod care;
mod core;
mod crash;
mod libraries;
mod pages;
mod play;
mod settings;
mod strings;
#[cfg(test)]
mod tests;
mod system;
mod tray;
mod win;

use crate::crash::Crash;
use crate::core::{Error, Game, Result, anti_cheat_list, installer, package, scanner};
use crate::libraries::Library;
use crate::play::{Measurement, Profile};
use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit, pos2, vec2};
use image::RgbaImage;
use pages::{Details, Tab};
use settings::{PRESETS, SETTINGS, Setting};
use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;
use strings::{ENGLISH, t, tf};

const BACKGROUND: Color32 = Color32::from_rgb(0x0F, 0x10, 0x13);
const SIDE: Color32 = Color32::from_rgb(0x14, 0x16, 0x1B);
const SURFACE: Color32 = Color32::from_rgb(0x1D, 0x1F, 0x26);
const LINE: Color32 = Color32::from_rgb(0x2C, 0x2F, 0x38);
const STRONG_LINE: Color32 = Color32::from_rgb(0x4A, 0x4E, 0x5A);
const TEXT: Color32 = Color32::from_rgb(0xF2, 0xF1, 0xED);
const MUTED: Color32 = Color32::from_rgb(0xA4, 0xA6, 0xB0);
const ACCENT: Color32 = Color32::from_rgb(0xFF, 0x8A, 0x4C);
const ACCENT_TEXT: Color32 = Color32::from_rgb(0x1E, 0x0D, 0x04);
const DANGER: Color32 = Color32::from_rgb(0xFF, 0x9C, 0x8C);

// What each file name is in Windows, and when to pick it. Same order as installer::DLL_NAMES.
const DLL_HELP: [&str; 7] = [
    "Windows'un DirectX görüntü katmanı. DirectX 10, 11 ve 12 oyunlarının neredeyse hepsi yükler.\nNe zaman: İlk bunu dene. ReShade de bu adı kullanıyorsa başka bir ad seç.",
    "Windows'un ses ve zamanlayıcı kitaplığı. Grafik teknolojisinden bağımsızdır, birçok oyun yükler.\nNe zaman: Vulkan oyunlarında ve Xbox / Microsoft Store oyunlarında.",
    "Dosyaların sürüm bilgisini okuyan küçük bir Windows kitaplığı.\nNe zaman: Xbox / Microsoft Store oyunlarında ya da dxgi.dll başka bir moda aitse.",
    "Windows'un hata ayıklama kitaplığı. Çökme raporu hazırlayan oyunlar yükler.\nNe zaman: dxgi, winmm ve version işe yaramadıysa.",
    "DirectX 12'nin kendisi. Yalnızca DirectX 12 oyunları yükler.\nNe zaman: DirectX 12 oyununda DLSS çöküyorsa. DirectX 11 ve Vulkan oyunlarında seçme.",
    "Windows'un internet kitaplığı. Çevrimiçi servislere bağlanan bazı oyunlar yükler.\nNe zaman: Yedek seçenek, daha yaygın adlar işe yaramadıysa.",
    "Windows'un web istekleri (HTTP) kitaplığı. Sunucuyla konuşan bazı oyunlar yükler.\nNe zaman: Yedek seçenek, wininet.dll de işe yaramadıysa.",
];

fn data(file: &str) -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("OptiApp").join(file)
}

/// Remembers a choice; without write access it still works until the app closes.
fn save(file: &str, text: &str) {
    let _ = fs::create_dir_all(data("")).and_then(|()| fs::write(data(file), text));
}

// While the user picks a menu key, key presses go here instead of to the window: egui does not report every key.
static CHOOSING_KEY: AtomicBool = AtomicBool::new(false);
static PRESSED_KEY: AtomicU8 = AtomicU8::new(0);
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

/// Returns true when the message was a key press meant for the menu key button.
fn catch_key(message: u32, key: usize, details: isize) -> bool {
    const KEY_DOWN: [u32; 2] = [0x100, 0x104]; // WM_KEYDOWN and WM_SYSKEYDOWN
    if !KEY_DOWN.contains(&message) || !CHOOSING_KEY.load(Ordering::Relaxed) {
        return false;
    }
    let is_repeat = details & (1 << 30) != 0; // the Enter that pressed the button may still be held down
    let is_modifier = matches!(key, 0x10..=0x12 | 0x5B | 0x5C | 0xA0..=0xA5 | 0xE5);
    if !is_repeat && !is_modifier {
        PRESSED_KEY.store(key as u8, Ordering::Relaxed);
        CONTEXT.get().inspect(|ctx| ctx.request_repaint());
    }
    true
}

struct Found {
    game: Game,
    thumb: Option<RgbaImage>,
}

enum Msg {
    Found(Vec<Found>, Option<anti_cheat_list::List>),
    Added(Box<Found>),
    Status(String),
    Progress(f32),
    Ask(Dialog),
    Done(Result<String>),
    VersionChecked(bool),
    NewApp(String),
    Checked(Vec<system::Check>, u64),
    /// For the game with this program; `true`: it was just playing.
    Crashes(PathBuf, std::result::Result<Vec<Crash>, String>, bool),
    Started,
    GameEnded(Result<()>),
    Tray(tray::Event),
}

#[derive(Default)]
struct Dialog {
    title: String,
    text: String,
    yes: &'static str,
    no: Option<&'static str>, // None: a plain notice
    reply: Option<Sender<bool>>,
    shown: bool,
}

fn notice(title: &str, text: String) -> Dialog {
    Dialog { title: title.into(), text, yes: "Tamam", ..Dialog::default() }
}

/// The working thread's connection to the window.
#[derive(Clone)]
struct Reporter {
    tx: Sender<Msg>,
    ctx: egui::Context,
}

impl Reporter {
    fn send(&self, msg: Msg) {
        let _ = self.tx.send(msg); // fails only while the app is closing
        self.ctx.request_repaint();
    }

    fn ask(&self, title: String, text: &'static str, yes: &'static str) -> bool {
        let (reply, answer) = channel();
        self.send(Msg::Ask(Dialog { title, text: t(text).into(), yes, no: Some("Vazgeç"), reply: Some(reply), shown: false }));
        answer.recv().unwrap_or(false)
    }

    fn package(&self) -> Result<(PathBuf, String)> {
        self.send(Msg::Progress(0.0));
        let package = package::get_latest(&data("packages"), &|p| self.send(Msg::Progress(p)))?;
        let version = package.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok((package, version))
    }
}

fn explain(error: &Error) -> String {
    match error.downcast_ref::<std::io::Error>() {
        Some(e) if e.kind() == std::io::ErrorKind::PermissionDenied || installer::in_use(e) => {
            t("Dosyalara yazılamadı. Oyun açıksa kapat. Sorun sürerse OptiApp'i yönetici olarak çalıştır.").into()
        }
        _ if error.is::<ureq::Error>() => tf("İndirilemedi. İnternet bağlantını kontrol et. ({0})", &[&error.to_string()]),
        _ => error.to_string(),
    }
}

struct Row {
    game: Game,
    thumb: Option<egui::TextureHandle>,
}

enum Action {
    Select(PathBuf),
    English(bool),
    AddGame,
    Refresh,
    UpdateAll,
    Install,
    Remove,
    OpenFolder,
    ChangeExe,
    ChooseKey(bool),
    Dll(usize),
    Answer(bool),
    Search(String),
    Play,
    Choose(&'static Setting, usize),
    ResetSettings,
    CopySettings,
    Preset(usize),
    CopyCode(String),
    Code(String),
    ApplyCode,
    Tab(Tab),
    Favorite,
    Hide,
    ShowHidden,
    UpdateLibraries,
    RestoreLibraries,
    Gpu(usize),
    Profile(Profile),
    BackUpSaves,
    RestoreSaves(String),
    Measure,
    System,
    OpenAddress(&'static str),
    CleanShaders,
    StayInTray(bool),
}

struct App {
    reporter: Reporter,
    rx: Receiver<Msg>,
    rows: Vec<Row>,
    selected: PathBuf, // the selected game's exe
    shown: PathBuf,    // the game whose banner is loaded
    hero: Option<egui::TextureHandle>,
    anti_cheat_list: Option<anti_cheat_list::List>, // None when unavailable
    dll: usize,
    menu_key: u8,
    status: String,
    progress: Option<f32>,
    busy: bool,
    dialog: Option<Dialog>,
    version_check_failed: bool,
    scroll_to_selected: bool,
    search: String,
    tab: Tab,
    details: Details,
    watch: Sender<Game>,
    code: String,
    favorites: HashSet<String>,
    hidden: HashSet<String>,
    show_hidden: bool,
    system_open: bool,
    checks: Vec<system::Check>,
    shader_cache: u64,
    rates: Vec<u32>, // of the main screen
    stay_in_tray: bool,
    quitting: bool,
    playing: Option<String>, // the game whose profile is applied
    new_app: Option<String>,
}

/// Programs, one per line; compared without upper and lower case.
fn read_set(file: &str) -> HashSet<String> {
    fs::read_to_string(data(file)).unwrap_or_default().lines().map(str::to_lowercase).collect()
}

fn toggle(set: &mut HashSet<String>, file: &str, exe: &Path) -> bool {
    let exe = core::lower(exe);
    let is_new = !set.remove(&exe) && set.insert(exe);
    let mut lines: Vec<&str> = set.iter().map(String::as_str).collect();
    lines.sort();
    save(file, &lines.join("\r\n"));
    is_new
}

/// Looks for crash reports of the selected game: when it is selected, and each time it stops running.
fn watch_game(games: &Receiver<Game>, reporter: &Reporter) {
    let look = |game: &Game, since: u64| {
        let found = crash::find(game).map_err(|e| explain(&e));
        let has_new = found.as_ref().is_ok_and(|f| f.first().is_some_and(|c| c.time >= since));
        reporter.send(Msg::Crashes(game.exe.clone(), found, has_new));
    };
    let Ok(mut game) = games.recv() else { return };
    let mut started = None;
    look(&game, u64::MAX);
    loop {
        match games.recv_timeout(Duration::from_secs(3)) {
            Ok(next) => {
                (game, started) = (games.try_iter().last().unwrap_or(next), None);
                look(&game, u64::MAX);
            }
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => match (play::running(&game.root).is_empty(), started) {
                (false, None) => started = Some(system::now()),
                (true, Some(since)) => {
                    thread::sleep(Duration::from_secs(3)); // Windows writes its record a moment later
                    look(&game, since);
                    started = None;
                }
                _ => {}
            },
        }
    }
}

/// A second copy of the app must not end the profile of a game that the first one started.
fn is_only_copy() -> bool {
    let name = std::env::current_exe().ok().and_then(|exe| Some(exe.file_name()?.to_ascii_lowercase()));
    win::processes().iter().filter(|(_, path)| path.file_name().map(|n| n.to_ascii_lowercase()) == name).count() <= 1
}

fn main() {
    let icon = std::env::current_exe().ok().and_then(|exe| win::exe_icon(&exe));
    let mut viewport = egui::ViewportBuilder::default().with_title("OptiApp").with_inner_size([1080.0, 740.0]).with_min_inner_size([820.0, 560.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() });
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        event_loop_builder: Some(Box::new(|builder| {
            use winit::platform::windows::EventLoopBuilderExtWindows;
            builder.with_msg_hook(|msg| {
                // SAFETY: winit passes a pointer to the Windows MSG it just received.
                let msg = unsafe { &*msg.cast::<windows_sys::Win32::UI::WindowsAndMessaging::MSG>() };
                catch_key(msg.message, msg.wParam, msg.lParam)
            });
        })),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("OptiApp", options, Box::new(|cc| Ok(Box::new(App::new(cc)?)))) {
        win::error_box(&e.to_string());
    }
}

fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

/// Windows' own fonts, so nothing has to be shipped.
fn set_fonts(ctx: &egui::Context) -> Result<()> {
    let mut fonts = egui::FontDefinitions::empty();
    for file in ["segoeui.ttf", "seguisb.ttf", "seguisym.ttf"] {
        let bytes = fs::read(package::system_dir().join(r"..\Fonts").join(file)).map_err(|e| format!("{file}: {e}"))?;
        fonts.font_data.insert(file.into(), Arc::new(egui::FontData::from_owned(bytes)));
    }
    let family = |first: &str| vec![first.to_string(), "seguisym.ttf".into()];
    fonts.families.insert(FontFamily::Proportional, family("segoeui.ttf"));
    fonts.families.insert(FontFamily::Monospace, family("segoeui.ttf"));
    fonts.families.insert(FontFamily::Name("semibold".into()), family("seguisb.ttf"));
    ctx.set_fonts(fonts);
    Ok(())
}

fn set_style(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        style.text_styles.values_mut().for_each(|font| *font = FontId::proportional(14.0));
        style.interaction.selectable_labels = false;
        style.spacing.item_spacing = Vec2::ZERO;
        style.spacing.interact_size = Vec2::ZERO;
        style.spacing.scroll = egui::style::ScrollStyle { bar_width: 6.0, bar_inner_margin: 2.0, bar_outer_margin: 2.0, ..egui::style::ScrollStyle::solid() };
        let visuals = &mut style.visuals;
        visuals.override_text_color = Some(TEXT);
        visuals.panel_fill = BACKGROUND;
        visuals.window_fill = SURFACE;
        visuals.window_stroke = Stroke::new(1.0, LINE);
        visuals.extreme_bg_color = Color32::TRANSPARENT; // behind scroll bars
        visuals.disabled_alpha = 1.0; // only the buttons fade, so short waits don't make the window flicker
        visuals.selection.bg_fill = Color32::from_rgb(0x38, 0x25, 0x1C);
        visuals.selection.stroke = Stroke::new(1.0, ACCENT);
        let widgets = &mut visuals.widgets;
        for (widget, border) in [(&mut widgets.inactive, LINE), (&mut widgets.hovered, STRONG_LINE), (&mut widgets.active, TEXT), (&mut widgets.open, ACCENT)] {
            widget.bg_fill = STRONG_LINE; // scroll bars
            widget.weak_bg_fill = SURFACE; // drop-down lists
            widget.bg_stroke = Stroke::new(1.0, border);
            widget.corner_radius = CornerRadius::same(7);
            widget.expansion = 0.0;
        }
    });
}

fn color_image(image: &RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw())
}

const THUMB: Vec2 = vec2(36.0, 50.0);

/// The store cover, or else the program's icon. Artwork is decoration, so a damaged file is simply skipped.
fn thumb(game: &Game) -> Option<RgbaImage> {
    let cover = game.cover.as_ref().and_then(|file| image::open(file).ok());
    let (width, height) = (THUMB.x as u32 * 2, THUMB.y as u32 * 2); // sharp on high-resolution screens
    cover.map(|c| c.resize_to_fill(width, height, image::imageops::FilterType::Triangle).to_rgba8()).or_else(|| win::exe_icon(&game.exe))
}

impl App {
    fn new(cc: &eframe::CreationContext) -> Result<Self> {
        let ctx = &cc.egui_ctx;
        let _ = CONTEXT.set(ctx.clone());
        set_fonts(ctx)?;
        set_style(ctx);
        let mut window = 0;
        if let Ok(raw_window_handle::RawWindowHandle::Win32(handle)) = raw_window_handle::HasWindowHandle::window_handle(cc).map(|h| h.as_raw()) {
            win::dark_title_bar(handle.hwnd.get());
            window = handle.hwnd.get();
        }
        let language = fs::read_to_string(data("language.txt"));
        ENGLISH.store(language.map_or_else(|_| !win::is_turkish(), |l| l == "en"), Ordering::Relaxed);
        let (tx, rx) = channel();
        let reporter = Reporter { tx, ctx: ctx.clone() };
        let for_tray = reporter.clone();
        tray::start(window, move |event| for_tray.send(Msg::Tray(event)));
        let (watch, watched) = channel();
        let for_watcher = reporter.clone();
        thread::spawn(move || watch_game(&watched, &for_watcher));
        let mut app = App {
            reporter,
            rx,
            rows: Vec::new(),
            selected: PathBuf::new(),
            shown: PathBuf::new(),
            hero: None,
            anti_cheat_list: None,
            dll: 0,
            menu_key: installer::parse_key(&fs::read_to_string(data("menukey.txt")).unwrap_or_default()),
            status: String::new(),
            progress: None,
            busy: false,
            dialog: None,
            version_check_failed: false,
            scroll_to_selected: false,
            search: String::new(),
            tab: Tab::OptiScaler,
            details: Details::default(),
            watch,
            code: String::new(),
            favorites: read_set("favorites.txt"),
            hidden: read_set("hidden.txt"),
            show_hidden: false,
            system_open: false,
            checks: Vec::new(),
            shader_cache: 0,
            rates: win::screens().into_iter().find(|s| s.is_main).map(|s| s.rates).unwrap_or_default(),
            stay_in_tray: data("tray.txt").exists(),
            quitting: false,
            playing: None,
            new_app: None,
        };
        if data("undo.txt").exists() && is_only_copy() {
            play::undo_leftover(&data("undo.txt")); // the PC or the app stopped while a game ran
        }
        app.rescan();
        let reporter = app.reporter.clone();
        thread::spawn(move || {
            if let Some(version) = care::new_app_version() {
                reporter.send(Msg::NewApp(version));
            }
        });
        Ok(app)
    }

    /// Runs one job at a time; the window is disabled until it ends.
    fn run(&mut self, status: &'static str, work: impl FnOnce(&Reporter) -> Result<String> + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = t(status).into();
        let reporter = self.reporter.clone();
        thread::spawn(move || {
            let result = work(&reporter);
            reporter.send(Msg::Done(result));
        });
    }

    fn rescan(&mut self) {
        if self.busy {
            return;
        }
        self.run("Oyunlar aranıyor…", |reporter| {
            let list = thread::spawn(|| anti_cheat_list::load(&data("anticheat.json")));
            let mut found: Vec<Found> = scanner::scan_all(&data("games.txt")).into_iter().map(|game| Found { thumb: thumb(&game), game }).collect();
            let list = list.join().unwrap_or(None);
            if let Some(list) = &list {
                found.iter_mut().for_each(|f| scanner::add_listed(&mut f.game, list));
            }
            let status = count_text(found.len());
            reporter.send(Msg::Found(found, list));
            Ok(status)
        });
        // Beside the scan, so a slow connection never delays the list.
        self.version_check_failed = false;
        let reporter = self.reporter.clone();
        thread::spawn(move || reporter.send(Msg::VersionChecked(package::check_latest().is_ok())));
    }

    fn row(&self, found: Found) -> Row {
        let load = |image: &RgbaImage| self.reporter.ctx.load_texture("thumb", color_image(image), egui::TextureOptions::LINEAR);
        Row { thumb: found.thumb.as_ref().map(load), game: found.game }
    }

    fn selected_game(&self) -> Option<&Game> {
        self.rows.iter().map(|r| &r.game).find(|g| g.exe == self.selected)
    }

    /// Reads every game's install state again and updates the list and the details.
    fn refresh(&mut self) {
        self.rows.iter_mut().for_each(|r| r.game.refresh());
        let favorites = &self.favorites;
        self.rows.sort_by_cached_key(|r| (group_of(favorites, &r.game), r.game.name.to_lowercase()));
        self.update_tray();
        if self.selected_game().is_none() {
            self.selected = self.rows.first().map(|r| r.game.exe.clone()).unwrap_or_default();
        }
        let Some(game) = self.selected_game().cloned() else { return };
        let changed = self.shown != self.selected;
        let crashes = self.details.crashes.take().filter(|_| !changed);
        self.details = Details { crashes, ..Details::read(&game) };
        if let Some(installed) = &game.installed {
            self.dll = installer::DLL_NAMES.iter().position(|n| *n == installed.dll).unwrap_or(0);
        } else if changed {
            self.dll = 0;
        }
        if changed {
            self.shown = self.selected.clone();
            let _ = self.watch.send(game.clone());
            let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
            let image = game.hero.and_then(|file| image::open(file).ok()).map(|i| i.to_rgba8());
            self.hero = image.map(|i| self.reporter.ctx.load_texture("hero", color_image(&i), options));
        }
    }

    fn receive(&mut self, msg: Msg) {
        match msg {
            Msg::Found(found, list) => {
                self.rows = found.into_iter().map(|f| self.row(f)).collect();
                self.anti_cheat_list = list;
                self.scroll_to_selected = true;
            }
            Msg::Added(mut found) => {
                if let Some(list) = &self.anti_cheat_list {
                    scanner::add_listed(&mut found.game, list);
                }
                self.selected = found.game.exe.clone();
                self.scroll_to_selected = true;
                let row = self.row(*found);
                self.rows.push(row);
            }
            Msg::Status(text) => self.status = text,
            Msg::Progress(part) => self.progress = Some(part),
            Msg::Ask(dialog) => self.dialog = Some(dialog),
            Msg::Done(result) => {
                self.busy = false;
                self.progress = None;
                self.status = result.unwrap_or_else(|e| {
                    let title = t("İşlem tamamlanamadı");
                    self.dialog = Some(notice(title, explain(&e)));
                    title.into()
                });
                self.refresh();
            }
            Msg::NewApp(version) => self.new_app = Some(version),
            Msg::Checked(checks, shader_cache) => (self.checks, self.shader_cache, self.system_open) = (checks, shader_cache, true),
            Msg::Crashes(exe, found, has_new) => {
                if exe != self.selected {
                    return;
                }
                if has_new {
                    self.status = t("Oyun çöktü, raporu incelendi.").into();
                    self.tab = Tab::Care;
                    self.system_open = false;
                }
                self.details.crashes = Some(found);
            }
            Msg::Started => self.playing = None,
            Msg::GameEnded(result) => {
                let name = self.playing.take().unwrap_or_default();
                match result {
                    Ok(()) => self.status = tf("{0} kapandı.", &[&name]),
                    Err(e) => self.dialog = Some(notice(t("İşlem tamamlanamadı"), explain(&e))),
                }
            }
            Msg::Tray(tray::Event::Quit) => {
                self.quitting = true;
                self.reporter.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Msg::Tray(tray::Event::Play(exe)) => {
                if let Some(game) = self.rows.iter().map(|r| &r.game).find(|g| g.exe == exe).cloned() {
                    self.play(game);
                }
            }
            Msg::VersionChecked(ok) => {
                self.version_check_failed = !ok; // shown in the footer; installing shows the actual error
                self.refresh();
            }
        }
    }

    fn act(&mut self, action: Action, frame: &eframe::Frame) {
        match action {
            Action::Select(exe) => {
                self.system_open = false;
                self.selected = exe;
                self.refresh();
            }
            Action::English(english) => {
                ENGLISH.store(english, Ordering::Relaxed);
                save("language.txt", if english { "en" } else { "tr" });
                self.status = count_text(self.rows.len());
            }
            Action::Refresh => self.rescan(),
            Action::AddGame => self.add_game(frame),
            Action::ChangeExe => self.change_exe(frame),
            Action::OpenFolder => {
                if let Some(game) = self.selected_game() {
                    let _ = std::process::Command::new("explorer.exe").arg(game.dir()).spawn(); // nothing to undo if it fails
                }
            }
            Action::ChooseKey(start) => {
                CHOOSING_KEY.store(start, Ordering::Relaxed);
                self.status = if start { t("Menüyü açacak tuşa bas. Vazgeçmek için Esc'ye bas.").into() } else { count_text(self.rows.len()) };
            }
            Action::Dll(index) => self.dll = index,
            Action::Search(text) => self.search = text,
            Action::Play => {
                if let Some(game) = self.selected_game().cloned() {
                    self.play(game);
                }
            }
            Action::Preset(preset) => self.apply_preset(preset),
            Action::CopyCode(code) => {
                self.status = tf("Kopyalandı: {0}", &[&code]);
                self.reporter.ctx.copy_text(code);
            }
            Action::Code(text) => self.code = text,
            Action::ApplyCode => self.apply_code(),
            Action::Tab(tab) => self.tab = tab,
            Action::Favorite => {
                toggle(&mut self.favorites, "favorites.txt", &self.selected);
                self.scroll_to_selected = true;
                self.refresh();
            }
            Action::Hide => {
                if toggle(&mut self.hidden, "hidden.txt", &self.selected) && !self.show_hidden {
                    let next = self.visible().next().map(|r| r.game.exe.clone()).unwrap_or_default();
                    self.selected = next;
                }
                self.refresh();
            }
            Action::ShowHidden => self.show_hidden = !self.show_hidden,
            Action::UpdateLibraries => self.update_libraries(),
            Action::RestoreLibraries => self.restore_libraries(),
            Action::Gpu(choice) => {
                let exe = self.selected.clone();
                self.run("Kaydediliyor…", move |_| play::set_gpu_choice(&exe, choice).map(|()| t("Kaydedildi.").into()));
            }
            Action::Profile(profile) => {
                let exe = self.selected.clone();
                self.run("Kaydediliyor…", move |_| play::save_profile(&data("profiles.txt"), &exe, profile).map(|()| t("Kaydedildi.").into()));
            }
            Action::BackUpSaves => self.back_up_saves(),
            Action::RestoreSaves(backup) => self.restore_saves(backup),
            Action::Measure => self.measure(),
            Action::System => self.check_system(),
            Action::OpenAddress(address) => {
                let _ = win::open(address, Path::new("")); // nothing to undo if it fails
            }
            Action::CleanShaders => self.clean_shaders(),
            Action::StayInTray(stay) => {
                self.stay_in_tray = stay;
                if stay {
                    save("tray.txt", "1");
                } else {
                    let _ = fs::remove_file(data("tray.txt"));
                }
            }
            Action::Choose(setting, choice) => self.choose(setting, choice),
            Action::ResetSettings => self.reset_settings(),
            Action::CopySettings => self.copy_settings(),
            Action::Install => self.install(),
            Action::UpdateAll => self.update_all(),
            Action::Remove => self.remove(),
            Action::Answer(yes) => {
                if let Some(reply) = self.dialog.take().and_then(|d| d.reply) {
                    let _ = reply.send(yes);
                }
            }
        }
    }

    fn pick_exe(frame: &eframe::Frame, dir: Option<&Path>) -> Option<PathBuf> {
        let mut dialog = rfd::FileDialog::new().set_title(t("Oyunun .exe dosyasını seç")).add_filter(t("Oyun"), &["exe"]).set_parent(frame);
        if let Some(dir) = dir {
            dialog = dialog.set_directory(dir);
        }
        dialog.pick_file()
    }

    fn add_game(&mut self, frame: &eframe::Frame) {
        let Some(exe) = Self::pick_exe(frame, None) else { return };
        let same = |g: &&Row| g.game.exe.to_string_lossy().to_lowercase() == exe.to_string_lossy().to_lowercase();
        if let Some(row) = self.rows.iter().find(same) {
            self.status = tf("{0} eklendi.", &[&row.game.name]);
            self.selected = row.game.exe.clone();
            self.scroll_to_selected = true;
            self.refresh();
            return;
        }
        self.run("Oyun inceleniyor…", move |reporter| {
            let game = scanner::inspect_exe(&exe).ok_or_else(|| exe.display().to_string())?;
            fs::create_dir_all(data(""))?;
            let mut list = fs::File::options().create(true).append(true).open(data("games.txt"))?;
            write!(list, "{}\r\n", exe.display())?;
            let status = tf("{0} eklendi.", &[&game.name]);
            reporter.send(Msg::Added(Box::new(Found { thumb: thumb(&game), game })));
            Ok(status)
        });
    }

    fn change_exe(&mut self, frame: &eframe::Frame) {
        let Some(exe) = self.selected_game().and_then(|g| Self::pick_exe(frame, Some(g.dir()))) else { return };
        if let Some(row) = self.rows.iter_mut().find(|r| r.game.exe == self.selected) {
            row.game.exe = exe.clone();
            (self.shown, self.selected) = (exe.clone(), exe); // still the same game, so its banner stays
            self.refresh();
        }
    }

    fn install(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        let (dll, key) = (installer::DLL_NAMES[self.dll], self.menu_key);
        self.run("OptiScaler'ın son sürümü alınıyor…", move |reporter| {
            let dir = game.dir();
            if !installer::is_x64(&game.exe)? {
                return Err(t("Bu dosya 64 bit bir oyun değil. OptiScaler yalnızca 64 bit oyunlarda çalışır.").into());
            }
            if let Some(foreign) = installer::foreign_install(dir) {
                return Err(tf("Bu klasörde elle kurulmuş bir OptiScaler var ({0}). Önce klasördeki Remove_OptiScaler.bat ile onu kaldır.", &[foreign]).into());
            }
            let is_new = installer::installed(dir).is_none(); // an existing install keeps its own settings
            let anti_cheat = tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]);
            if is_new && !game.anti_cheats.is_empty() && !reporter.ask(anti_cheat, "OptiScaler hesabının banlanmasına yol açabilir.", "Yine de kur") {
                return Ok(t("Kurulum iptal edildi.").into());
            }
            let other_mod = "ReShade gibi başka bir moda ait olabilir. OptiScaler kuruluyken o dosya devre dışı kalır, kaldırınca geri gelir.";
            if is_new && dir.join(dll).exists() && !reporter.ask(tf("Klasörde zaten {0} var", &[dll]), other_mod, "Devam et") {
                return Ok(t("Kurulum iptal edildi.").into());
            }
            let (package, version) = reporter.package()?;
            reporter.send(Msg::Status(t("Kuruluyor…").into()));
            installer::install(&package, &version, dir, dll)?;
            if is_new {
                installer::set_menu_key(dir, key)?;
            }
            let key = installer::installed(dir).map_or(key, |i| i.menu_key());
            Ok(tf("{0}: OptiScaler {1} kuruldu. Oyunda {2} tuşuna bas.", &[&game.name, &version, &win::key_name(key)]))
        });
    }

    fn update_all(&mut self) {
        let outdated: Vec<Game> = self.rows.iter().map(|r| &r.game).filter(|g| g.outdated()).cloned().collect();
        self.run("OptiScaler'ın son sürümü alınıyor…", move |reporter| {
            let (package, version) = reporter.package()?;
            let mut failed = String::new();
            for game in &outdated {
                reporter.send(Msg::Status(tf("{0} güncelleniyor…", &[&game.name])));
                let dll = game.installed.as_ref().map_or(installer::DLL_NAMES[0], |i| &i.dll);
                if let Err(e) = installer::install(&package, &version, game.dir(), dll) {
                    failed += &format!("\n{}: {}", game.name, explain(&e)); // one locked game must not stop the others
                }
            }
            if !failed.is_empty() {
                return Err(format!("{}\n{failed}", t("Bazı oyunlar güncellenemedi:")).into());
            }
            Ok(tf("{0} oyun OptiScaler {1} sürümüne güncellendi.", &[&outdated.len().to_string(), &version]))
        });
    }

    fn remove(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Onay bekleniyor…", move |reporter| {
            let what = "OptiScaler ve bu oyundaki ayarları silinir. Oyunun orijinal dosyaları geri yüklenir.";
            if !reporter.ask(t("OptiScaler kaldırılsın mı?").into(), what, "Kaldır") {
                return Ok(t("Kaldırma iptal edildi.").into());
            }
            reporter.send(Msg::Status(t("Kaldırılıyor…").into()));
            installer::ensure_not_in_use(game.dir())?;
            installer::uninstall(game.dir(), false)?;
            Ok(tf("{0}: OptiScaler kaldırıldı.", &[&game.name]))
        });
    }

    /// Rows that the list shows, without the search.
    fn visible(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| self.show_hidden || !self.hidden.contains(&core::lower(&r.game.exe)))
    }

    /// The menu next to the clock lists favourites and games with OptiScaler.
    fn update_tray(&self) {
        let wanted = self.rows.iter().map(|r| &r.game).filter(|g| group_of(&self.favorites, g) < 2 && !self.hidden.contains(&core::lower(&g.exe)));
        *tray::GAMES.lock().unwrap() = wanted.take(20).map(|g| (g.name.clone(), g.exe.clone())).collect();
    }

    /// Runs beside other jobs, because it lasts until the game ends.
    fn play(&mut self, game: Game) {
        if self.playing.is_some() {
            self.status = t("Başka bir oyunun profili hâlâ açık. Önce o oyunu kapat.").into();
            return;
        }
        self.playing = Some(game.name.clone());
        let reporter = self.reporter.clone();
        thread::spawn(move || {
            let profile = play::load_profile(&data("profiles.txt"), &game.exe);
            let started = || reporter.send(Msg::Status(tf("{0} başlatılıyor…", &[&game.name])));
            let result = fs::create_dir_all(data("")).map_err(Error::from).and_then(|()| play::play(&game, profile, &data("undo.txt"), &started));
            if profile == Profile::default() && result.is_ok() {
                reporter.send(Msg::Started);
            } else {
                reporter.send(Msg::GameEnded(result));
            }
        });
    }

    fn apply_preset(&mut self, preset: usize) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Kaydediliyor…", move |_| {
            PRESETS[preset].apply(game.dir(), &game.frame_gen)?;
            Ok(tf("Kaydedildi: {0}. Oyun açıksa yeniden başlat.", &[t(PRESETS[preset].label)]))
        });
    }

    fn apply_code(&mut self) {
        let Some(dir) = self.selected_game().map(|g| g.dir().to_path_buf()) else { return };
        let code = std::mem::take(&mut self.code);
        self.run("Kaydediliyor…", move |_| {
            let choices = settings::from_code(&code).ok_or(t("Bu kod geçerli değil. Tamamını kopyaladığından emin ol."))?;
            for (setting, choice) in SETTINGS.iter().zip(choices) {
                choice.map_or(Ok(()), |c| setting.choose(&dir, c))?;
            }
            Ok(t("Gelen ayarlar uygulandı. Oyun açıksa yeniden başlat.").into())
        });
    }

    fn update_libraries(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Yeni dosyalar aranıyor…", move |reporter| {
            let anti_cheat = tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]);
            if !game.anti_cheats.is_empty() && !reporter.ask(anti_cheat, "Oyunun dosyalarını değiştirmek hesabının banlanmasına yol açabilir.", "Yine de güncelle") {
                return Ok(t("Güncelleme iptal edildi.").into());
            }
            let lines = libraries::update(&game, &data("libraries"), &|p| reporter.send(Msg::Progress(p)))?;
            Ok(if lines.is_empty() { t("Dosyalar zaten güncel ya da güncellenemiyor.").into() } else { tf("Güncellendi: {0}", &[&lines.join(", ")]) })
        });
    }

    fn restore_libraries(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Geri yükleniyor…", move |_| libraries::restore(&game).map(|_| t("Oyunun kendi dosyaları geri yüklendi.").into()));
    }

    fn back_up_saves(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Kayıtlar aranıyor…", move |_| {
            let files = find_saves(&game)?;
            if files.is_empty() {
                return Err(t("Bu oyunun kayıtları bulunamadı. Oyun yalnızca bulutta saklıyor ya da listede olmayabilir.").into());
            }
            let dir = care::backup_dir(&win::documents().ok_or("Documents")?, &game.name);
            care::back_up(&files, &dir, &win::local_time())?;
            Ok(tf("{0} kayıt dosyası yedeklendi.", &[&files.len().to_string()]))
        });
    }

    fn restore_saves(&mut self, backup: String) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Onay bekleniyor…", move |reporter| {
            let what = "Şimdiki kayıtların yerine bu yedek gelir. Şimdikiler önce ayrıca yedeklenir. Oyun kapalı olmalı.";
            if !reporter.ask(tf("{0} yedeği geri yüklensin mi?", &[&backup]), what, "Geri yükle") {
                return Ok(t("Geri yükleme iptal edildi.").into());
            }
            if !play::running(&game.root).is_empty() {
                return Err(t("Oyunun dosyaları kullanımda. Oyunu kapatıp tekrar dene.").into());
            }
            let dir = care::backup_dir(&win::documents().ok_or("Documents")?, &game.name);
            let current = find_saves(&game)?;
            if !current.is_empty() {
                care::back_up(&current, &dir, &win::local_time())?;
            }
            let count = care::restore(&dir.join(backup), &care::Places::of(&game))?;
            Ok(tf("{0} kayıt dosyası geri yüklendi.", &[&count.to_string()]))
        });
    }

    fn measure(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Ölçüm hazırlanıyor…", move |reporter| {
            let started = || {
                reporter.send(Msg::Progress(0.0));
                reporter.send(Msg::Status(t("Yönetici iznini onayla ve oyuna dön. Ölçüm 1 dakika sürer.").into()));
            };
            let result = play::measure(&game, &data("presentmon"), &|p| reporter.send(Msg::Progress(p)), &started)?;
            let Some((average, low)) = result else { return Ok(t("Ölçüm iptal edildi.").into()) };
            let code = installer::installed(game.dir()).map(|i| settings::to_code(&i.settings)).unwrap_or_default();
            let time = win::local_time().get(..16).unwrap_or_default().replacen(['-'], "-", 2);
            play::save_measurement(&data("fps.txt"), &game.exe, &Measurement { time, average, low, code })?;
            Ok(tf("Ortalama {0} FPS  ·  %1 düşük {1}", &[&format!("{average:.0}"), &format!("{low:.0}")]))
        });
    }

    fn check_system(&mut self) {
        let games: Vec<Game> = self.rows.iter().map(|r| r.game.clone()).collect();
        self.run("Bilgisayar kontrol ediliyor…", move |reporter| {
            reporter.send(Msg::Checked(system::check_all(&games), system::shader_cache_size()));
            Ok(t("Bilgisayar kontrol edildi.").into())
        });
    }

    fn clean_shaders(&mut self) {
        let checks = self.checks.clone();
        self.run("Onay bekleniyor…", move |reporter| {
            let what = "Windows ve ekran kartı sürücüsü bu dosyaları yeniden oluşturur. Oyunların ilk açılışı bir kez yavaşlar.";
            if !reporter.ask(t("Shader önbelleği temizlensin mi?").into(), what, "Temizle") {
                return Ok(t("Temizlik iptal edildi.").into());
            }
            let freed = system::clean_shader_cache();
            reporter.send(Msg::Checked(checks, system::shader_cache_size()));
            Ok(tf("{0} yer açıldı. Kullanımda olan dosyalar kaldı.", &[&system::size_text(freed)]))
        });
    }

    fn choose(&mut self, setting: &'static Setting, choice: usize) {
        let Some(dir) = self.selected_game().map(|g| g.dir().to_path_buf()) else { return };
        self.run("OptiScaler ayarları", move |_| {
            setting.choose(&dir, choice)?;
            Ok(tf("Kaydedildi: {0}. Oyun açıksa yeniden başlat.", &[t(setting.label)]))
        });
    }

    fn reset_settings(&mut self) {
        let Some(dir) = self.selected_game().map(|g| g.dir().to_path_buf()) else { return };
        self.run("Onay bekleniyor…", move |reporter| {
            let what = "Bu listedeki ayarlar sıfırlanır. Menü tuşu ve diğer ayarlar değişmez.";
            if !reporter.ask(t("Ayarlar varsayılana dönsün mü?").into(), what, "Sıfırla") {
                return Ok(t("Ayarlar değiştirilmedi.").into());
            }
            SETTINGS.iter().try_for_each(|s| s.choose(&dir, 0))?;
            Ok(t("Ayarlar varsayılana döndü.").into())
        });
    }

    fn copy_settings(&mut self) {
        let Some(settings) = self.selected_game().and_then(|g| g.installed.as_ref()).map(|i| i.settings.clone()) else { return };
        let others: Vec<PathBuf> = self.other_installed().map(|g| g.dir().into()).collect();
        self.run("Onay bekleniyor…", move |reporter| {
            let what = "Bu listedeki ayarlar, OptiScaler kurulu diğer bütün oyunlarındaki ayarların yerine geçer.";
            if !reporter.ask(t("Ayarlar diğer oyunlara uygulansın mı?").into(), what, "Uygula") {
                return Ok(t("Ayarlar değiştirilmedi.").into());
            }
            for dir in &others {
                SETTINGS.iter().try_for_each(|s| s.write(dir, &s.values(&settings)))?;
            }
            Ok(tf("Ayarlar {0} oyuna uygulandı.", &[&others.len().to_string()]))
        });
    }

    fn other_installed(&self) -> impl Iterator<Item = &Game> {
        self.rows.iter().map(|r| &r.game).filter(|g| g.installed.is_some() && g.exe != self.selected)
    }

    /// The key belongs to the keyboard, not to one game, so it applies to every installed game and to later installs.
    fn key_pressed(&mut self, key: u8) {
        const ESCAPE: u8 = 0x1B;
        if key == ESCAPE {
            CHOOSING_KEY.store(false, Ordering::Relaxed);
            self.status = count_text(self.rows.len());
            return;
        }
        if matches!(key, 0x21..=0x23) {
            // Page Up, Page Down and End; keep waiting for another key
            self.status = tf("{0} tuşunu OptiScaler başka bir iş için kullanıyor. Başka bir tuşa bas.", &[&win::key_name(key)]);
            return;
        }
        CHOOSING_KEY.store(false, Ordering::Relaxed);
        self.menu_key = key;
        save("menukey.txt", &format!("0x{key:02X}"));
        let dirs: Vec<PathBuf> = self.rows.iter().filter(|r| r.game.installed.is_some()).map(|r| r.game.dir().into()).collect();
        self.run("Menü tuşu ayarlanıyor…", move |_| {
            for dir in dirs {
                installer::set_menu_key(&dir, key)?;
            }
            Ok(tf("Menü tuşu: {0}. Oyun açıksa yeniden başlat.", &[&win::key_name(key)]))
        });
    }
}

fn find_saves(game: &Game) -> Result<Vec<PathBuf>> {
    let list = care::save_list(&data("saves.yaml"))?;
    let patterns = care::save_patterns(&list, &game.steam_id, &game.name);
    Ok(care::save_files(&care::Places::of(game), &patterns))
}

/// Position in the list: favourites, installed, supported, not supported.
fn group_of(favorites: &HashSet<String>, game: &Game) -> usize {
    if favorites.contains(&core::lower(&game.exe)) { 0 } else { game.rank() + 1 }
}

fn count_text(count: usize) -> String {
    match count {
        0 => t("Oyun bulunamadı. Soldaki düğmeyle oyunun .exe dosyasını ekleyebilirsin.").into(),
        _ => tf("{0} oyun bulundu.", &[&count.to_string()]),
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        while let Ok(msg) = self.rx.try_recv() {
            self.receive(msg);
        }
        let key = PRESSED_KEY.swap(0, Ordering::Relaxed);
        if key != 0 && CHOOSING_KEY.load(Ordering::Relaxed) {
            self.key_pressed(key);
        }
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.busy && self.dialog.is_none() {
            self.quitting = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.status = t("İşlem sürüyor, bitince kapatabilirsin.").into();
        } else if !self.quitting && (self.stay_in_tray || self.playing.is_some()) {
            // While a profile is applied the app has to stay to put everything back.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            tray::hide_window();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        tray::remove_icon();
        if self.playing.is_some() {
            play::undo_leftover(&data("undo.txt"));
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let mut action = None;
        ui.scope(|ui| {
            if self.busy || self.dialog.is_some() {
                ui.disable();
            }
            let panel = |fill, margin| Frame::new().fill(fill).inner_margin(margin);
            let footer = egui::Panel::bottom("footer").resizable(false).show_separator_line(false).exact_size(37.0);
            footer.frame(panel(SIDE, Margin::symmetric(22, 0))).show(ui, |ui| self.footer(ui));
            let side = egui::Panel::left("side").resizable(false).show_separator_line(false).exact_size(312.0);
            side.frame(panel(SIDE, Margin::ZERO)).show(ui, |ui| self.side(ui, &mut action));
            egui::CentralPanel::no_frame().frame(panel(BACKGROUND, Margin::ZERO)).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt((&self.selected, self.system_open)).auto_shrink(false).show(ui, |ui| {
                    if self.system_open {
                        self.system_page(ui, &mut action);
                    } else if let Some(game) = self.selected_game() {
                        self.details(ui, game, &mut action);
                    }
                });
            });
        });
        self.scroll_to_selected = false;
        if let Some(dialog) = &mut self.dialog {
            show_dialog(ui.ctx(), dialog, &mut action);
        }
        if let Some(action) = action {
            self.act(action, frame);
            ui.ctx().request_repaint(); // show the result right away
        }
    }

    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        BACKGROUND.to_normalized_gamma_f32()
    }
}

struct Look {
    fill: Color32,
    border: Color32,
    text: Color32,
    font: FontId,
    padding: Vec2,
    radius: u8,
    min_width: f32,
}

fn plain(padding: Vec2) -> Look {
    Look { fill: SURFACE, border: LINE, text: TEXT, font: FontId::proportional(14.0), padding, radius: 8, min_width: 0.0 }
}

fn primary(padding: Vec2) -> Look {
    Look { fill: ACCENT, border: ACCENT, text: ACCENT_TEXT, font: semibold(14.0), ..plain(padding) }
}

/// A button, or with `selected` one option of a group. `name` is what screen readers say.
fn button(ui: &mut Ui, text: &str, name: &str, look: Look, selected: Option<bool>) -> Response {
    let galley = ui.painter().layout_no_wrap(text.into(), look.font, Color32::PLACEHOLDER);
    let size = (galley.size() + 2.0 * look.padding + Vec2::splat(2.0)).max(vec2(look.min_width, 0.0));
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| match selected {
        Some(selected) => WidgetInfo::selected(accesskit::Role::RadioButton, enabled, selected, name),
        None => WidgetInfo::labeled(accesskit::Role::Button, enabled, name),
    });
    let (mut fill, mut border, mut opacity) = (look.fill, look.border, 1.0);
    match selected {
        Some(true) => (fill, border) = (Color32::from_rgb(0x38, 0x25, 0x1C), ACCENT),
        Some(false) if response.hovered() => border = STRONG_LINE,
        Some(false) => {}
        None if !enabled => opacity = 0.45,
        None if response.is_pointer_button_down_on() => opacity = 0.7,
        None if response.hovered() => opacity = 0.88,
        None => {}
    }
    if response.has_focus() {
        border = TEXT;
    }
    let fade = |color: Color32| color.gamma_multiply(opacity);
    ui.painter().rect(rect, look.radius, fade(fill), Stroke::new(1.0, fade(border)), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fade(look.text));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn pill(ui: &mut Ui, text: &str, name: &str, selected: bool, size: f32, padding: Vec2) -> bool {
    let look = Look { font: FontId::proportional(size), radius: 7, ..plain(padding) };
    button(ui, text, name, look, Some(selected)).clicked() && !selected
}

fn text(ui: &mut Ui, text: &str, font: FontId, color: Color32) -> Response {
    ui.add(egui::Label::new(RichText::new(text).font(font).color(color)).wrap())
}

/// One line that ends in "…" when it does not fit.
fn one_line(ui: &Ui, text: &str, size: f32, color: Color32, width: f32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

/// A texture that fills the rectangle, cut off evenly where its shape differs.
fn cover(ui: &Ui, texture: &egui::TextureHandle, rect: Rect) {
    let size = texture.resolution_vec2();
    let shown = rect.size() / (rect.size() / size).max_elem();
    let uv = Rect::from_center_size(pos2(0.5, 0.5), shown / size);
    ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
}

/// Horizontal bands of colour that blend into each other; `stops` are heights from 0 to 1.
fn vertical_gradient(ui: &Ui, rect: Rect, stops: &[(f32, Color32)]) {
    let mut mesh = egui::Mesh::default();
    for (i, (height, color)) in stops.iter().enumerate() {
        let y = rect.top() + rect.height() * height;
        mesh.colored_vertex(pos2(rect.left(), y), *color);
        mesh.colored_vertex(pos2(rect.right(), y), *color);
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n, n + 1);
        }
    }
    ui.painter().add(mesh);
}

fn warning(ui: &mut Ui, title: &str, title_size: f32, body: &str, icon_size: f32, [fill, border, icon, body_color]: [Color32; 4]) {
    let frame = Frame::new().fill(fill).stroke(Stroke::new(1.0, border)).corner_radius(12).inner_margin(Margin::symmetric(20, 16));
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        let indent = if icon_size > 0.0 { icon_size + 16.0 } else { 0.0 };
        let left = ui.max_rect().left();
        let content = ui.horizontal(|ui| {
            ui.add_space(indent);
            ui.vertical(|ui| {
                text(ui, title, semibold(title_size), TEXT);
                ui.add_space(4.0);
                text(ui, body, FontId::proportional(14.0), body_color);
            });
        });
        if icon_size > 0.0 {
            ui.painter().text(pos2(left, content.response.rect.center().y), egui::Align2::LEFT_CENTER, "⚠", FontId::proportional(icon_size), icon);
        }
    });
    ui.add_space(14.0);
}

fn card(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.add_space(16.0);
    Frame::new().fill(SIDE).corner_radius(12).inner_margin(Margin { left: 20, right: 20, top: 16, bottom: 18 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        text(ui, title, semibold(14.0), TEXT);
        ui.add_space(4.0);
        content(ui);
    });
}

fn show_dialog(ctx: &egui::Context, dialog: &mut Dialog, action: &mut Option<Action>) {
    let frame = Frame::new().fill(SURFACE).stroke(Stroke::new(1.0, LINE)).corner_radius(14).inner_margin(Margin::symmetric(28, 24));
    let modal = egui::Modal::new(egui::Id::unique("dialog")).backdrop_color(Color32::from_black_alpha(0xB3)).frame(frame);
    modal.show(ctx, |ui| {
        ui.set_width(404.0);
        text(ui, &dialog.title, semibold(20.0), TEXT);
        ui.add_space(10.0);
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| text(ui, &dialog.text, FontId::proportional(14.0), Color32::from_rgb(0xC6, 0xC8, 0xD0)));
        ui.add_space(22.0);
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let padding = vec2(20.0, 10.0);
            let mut safe = button(ui, t(dialog.yes), t(dialog.yes), primary(padding), None);
            if safe.clicked() {
                *action = Some(Action::Answer(true));
            }
            if let Some(no) = dialog.no {
                ui.add_space(10.0);
                safe = button(ui, t(no), t(no), plain(padding), None);
                if safe.clicked() {
                    *action = Some(Action::Answer(false));
                }
            }
            if !dialog.shown {
                safe.request_focus();
                dialog.shown = true;
            }
        });
    });
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *action = Some(Action::Answer(false));
    }
}

impl App {
    fn footer(&self, ui: &mut Ui) {
        let rect = ui.max_rect();
        ui.painter().hline(ui.ctx().content_rect().x_range(), rect.top(), Stroke::new(1.0, LINE));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            text(ui, t("Resmî olmayan OptiScaler yöneticisi"), FontId::proportional(12.0), MUTED);
            ui.add_space(16.0);
            let latest = match package::latest() {
                Some(latest) => tf("Son OptiScaler sürümü: {0}", &[&latest]),
                None if self.version_check_failed => t("Yeni sürüm kontrol edilemedi").into(),
                None => String::new(),
            };
            text(ui, &latest, FontId::proportional(12.0), MUTED);
            ui.add_space(16.0);
            if let Some(progress) = self.progress {
                let (bar, response) = ui.allocate_exact_size(vec2(200.0, 6.0), Sense::hover());
                response.widget_info(|| {
                    let mut info = WidgetInfo::labeled(accesskit::Role::ProgressIndicator, true, t("İndirme"));
                    info.value = Some(f64::from(progress * 100.0));
                    info
                });
                ui.painter().rect_filled(bar, 3, LINE);
                ui.painter().rect_filled(bar.with_max_x(bar.left() + bar.width() * progress.clamp(0.0, 1.0)), 3, ACCENT);
                ui.add_space(16.0);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let label = egui::Label::new(RichText::new(&self.status).size(13.0)).truncate();
                let status = ui.add(label);
                ui.ctx().accesskit_node_builder(status.id, |node| node.set_live(accesskit::Live::Polite)); // read out when it changes
            });
        });
    }

    fn side(&self, ui: &mut Ui, action: &mut Option<Action>) {
        let header = Frame::new().inner_margin(Margin { left: 22, right: 16, top: 16, bottom: 4 });
        header.show(ui, |ui| {
            ui.horizontal(|ui| {
                text(ui, t("Oyunların"), semibold(22.0), TEXT);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let english = ENGLISH.load(Ordering::Relaxed);
                    for (short, name, is_english) in [("EN", "English", true), ("TR", "Türkçe", false)] {
                        if pill(ui, short, name, english == is_english, 12.0, vec2(9.0, 4.0)) {
                            *action = Some(Action::English(is_english));
                        }
                        ui.add_space(4.0);
                    }
                });
            });
        });

        let buttons = egui::Panel::bottom("side-buttons").resizable(false).show_separator_line(false);
        buttons.frame(Frame::new().fill(SIDE).inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 16 })).show(ui, |ui| {
            let width = ui.available_width();
            if let Some(version) = &self.new_app {
                let label = tf("OptiApp {0} çıktı, indir", &[version]);
                if button(ui, &label, &label, Look { min_width: width, border: ACCENT, ..plain(vec2(12.0, 8.0)) }, None).clicked() {
                    *action = Some(Action::OpenAddress("https://github.com/neffiss/OptiApp/releases/latest"));
                }
                ui.add_space(10.0);
            }
            let outdated = self.rows.iter().filter(|r| r.game.outdated()).count();
            if outdated > 0 {
                let label = tf("{0} oyunu {1} sürümüne güncelle", &[&outdated.to_string(), &package::latest().unwrap_or_default()]);
                if button(ui, &label, &label, Look { min_width: width, ..primary(vec2(12.0, 9.0)) }, None).clicked() {
                    *action = Some(Action::UpdateAll);
                }
                ui.add_space(10.0);
            }
            ui.horizontal(|ui| {
                let half = || Look { min_width: (width - 8.0) / 2.0, ..plain(vec2(16.0, 8.0)) };
                if button(ui, t("Oyun ekle"), t("Oyun ekle"), half(), None).clicked() {
                    *action = Some(Action::AddGame);
                }
                ui.add_space(8.0);
                if button(ui, t("Yenile"), t("Yenile"), half(), None).clicked() {
                    *action = Some(Action::Refresh);
                }
            });
            ui.add_space(8.0);
            let look = Look { min_width: width, border: if self.system_open { ACCENT } else { LINE }, ..plain(vec2(16.0, 8.0)) };
            if button(ui, t("Bilgisayarı kontrol et"), t("Bilgisayarı kontrol et"), look, None).clicked() {
                *action = Some(Action::System);
            }
        });

        Frame::new().inner_margin(Margin { left: 16, right: 16, top: 8, bottom: 0 }).show(ui, |ui| {
            let mut search = self.search.clone();
            let edit = egui::TextEdit::singleline(&mut search).hint_text(RichText::new(t("Oyun ara")).color(MUTED)).desired_width(f32::INFINITY);
            let edit = edit.margin(Margin::symmetric(10, 7)).background_color(SURFACE);
            if ui.add(edit).accessible_name(t("Oyun ara")).changed() {
                *action = Some(Action::Search(search));
            }
        });

        let search = self.search.trim().to_lowercase();
        let shown: Vec<&Row> = self.visible().filter(|r| r.game.name.to_lowercase().contains(&search)).collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            if shown.is_empty() && !search.is_empty() {
                Frame::new().inner_margin(Margin::symmetric(22, 14)).show(ui, |ui| text(ui, t("Aramana uyan oyun yok."), FontId::proportional(13.0), MUTED));
            }
            Frame::new().inner_margin(Margin { left: 10, right: 4, top: 0, bottom: 0 }).show(ui, |ui| {
                let mut group = None;
                for row in shown {
                    let rank = group_of(&self.favorites, &row.game);
                    if group != Some(rank) {
                        group = Some(rank);
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            ui.add_space(12.0);
                            text(ui, t(["Favoriler", "Kurulu", "Kurulabilir", "Destek bulunamadı"][rank]), semibold(12.0), MUTED);
                        });
                        ui.add_space(6.0);
                    }
                    self.game_row(ui, row, action);
                    ui.add_space(2.0);
                }
                let hidden = self.rows.iter().filter(|r| self.hidden.contains(&core::lower(&r.game.exe))).count();
                if hidden > 0 {
                    ui.add_space(12.0);
                    let label = if self.show_hidden { t("Gizlenenleri gösterme").into() } else { tf("Gizlenenleri göster ({0})", &[&hidden.to_string()]) };
                    if button(ui, &label, &label, Look { font: FontId::proportional(12.0), ..plain(vec2(12.0, 6.0)) }, None).clicked() {
                        *action = Some(Action::ShowHidden);
                    }
                    ui.add_space(8.0);
                }
            });
        });
    }

    fn game_row(&self, ui: &mut Ui, row: &Row, action: &mut Option<Action>) {
        let game = &row.game;
        let selected = game.exe == self.selected && !self.system_open;
        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), THUMB.y + 16.0), Sense::click());
        response.widget_info(|| WidgetInfo::selected(accesskit::Role::ListBoxOption, ui.is_enabled(), selected, &game.name));
        // Moving with the arrow keys selects, as in any Windows list.
        if response.clicked() || (response.gained_focus() && !selected) {
            *action = Some(Action::Select(game.exe.clone()));
        }
        if response.gained_focus() || (selected && self.scroll_to_selected) {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(rect) {
            return;
        }
        let fill = match (selected, response.hovered()) {
            (true, _) => Color32::from_rgb(0x29, 0x2C, 0x35),
            (false, true) => Color32::from_rgb(0x1B, 0x1D, 0x23),
            _ => Color32::TRANSPARENT,
        };
        let border = if response.has_focus() { MUTED } else { Color32::TRANSPARENT };
        ui.painter().rect(rect, 8, fill, Stroke::new(1.0, border), StrokeKind::Inside);

        let art = Rect::from_min_size(rect.min + vec2(9.0, 8.0), THUMB);
        ui.painter().rect_filled(art, 5, Color32::from_rgb(0x24, 0x27, 0x2F));
        if let Some(texture) = &row.thumb {
            let is_cover = texture.resolution_vec2() == THUMB * 2.0;
            let size = if is_cover { THUMB } else { Vec2::splat(32.0) };
            egui::Image::new(texture).corner_radius(if is_cover { 5 } else { 0 }).paint_at(ui, Rect::from_center_size(art.center(), size));
        }

        let width = rect.right() - 9.0 - (art.right() + 12.0);
        let mut lines = vec![one_line(ui, &game.name, 14.0, TEXT, width)];
        let badge = game.badge();
        if !badge.is_empty() {
            lines.push(one_line(ui, &badge, 12.0, MUTED, width));
        }
        if !game.anti_cheats.is_empty() {
            lines.push(one_line(ui, &format!("⚠ {}", game.anti_cheat_names()), 12.0, DANGER, width));
        }
        let height: f32 = lines.iter().map(|l| l.size().y).sum();
        let mut at: Pos2 = pos2(art.right() + 12.0, rect.center().y - height / 2.0);
        let is_cut = lines.iter().any(|l| l.elided);
        for line in lines {
            let below = at + vec2(0.0, line.size().y);
            ui.painter().galley(at, line, TEXT);
            at = below;
        }
        if is_cut {
            response.on_hover_text([&game.name, &badge, &game.anti_cheat_names()].into_iter().filter(|l| !l.is_empty()).cloned().collect::<Vec<_>>().join("\n"));
        }
    }

    fn hero(&self, ui: &mut Ui, game: &Game) {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::hover());
        match &self.hero {
            Some(texture) => cover(ui, texture, rect),
            None => vertical_gradient(ui, rect, &[(0.0, Color32::from_rgb(0x2C, 0x22, 0x20)), (0.8, Color32::from_rgb(0x16, 0x18, 0x1E)), (1.0, BACKGROUND)]),
        }
        vertical_gradient(ui, rect, &[(0.1, Color32::TRANSPARENT), (0.6, BACKGROUND.gamma_multiply(0.7)), (1.0, BACKGROUND)]);

        let inner = rect.shrink2(vec2(32.0, 0.0));
        let mut chips = ui.new_child(UiBuilder::new().max_rect(inner.with_min_y(rect.bottom() - 30.0)).layout(Layout::left_to_right(Align::Min)));
        let mut chip = |tech: &str, found: bool| {
            let opacity = if found { 1.0 } else { 0.55 };
            let label = if found { format!("✓ {tech}") } else { tech.to_string() };
            let fill = SURFACE.gamma_multiply(0.8 * opacity);
            let frame = Frame::new().fill(fill).stroke(Stroke::new(1.0, STRONG_LINE.gamma_multiply(opacity))).corner_radius(6).inner_margin(Margin::symmetric(10, 4));
            let shown = frame.show(&mut chips, |ui| text(ui, &label, semibold(12.0), TEXT.gamma_multiply(opacity)));
            shown.response.on_hover_text(tf(if found { t("{0} dosyası oyunda bulundu") } else { t("{0} dosyası bulunamadı") }, &[tech]));
            chips.add_space(8.0);
        };
        for tech in ["DLSS", "FSR", "XeSS"] {
            chip(tech, game.upscalers.contains(&tech));
        }
        chip("FG", !game.frame_gen.is_empty());

        let mut job = egui::text::LayoutJob::simple(game.name.clone(), semibold(36.0), TEXT, inner.width());
        job.wrap.max_rows = 2;
        let name = ui.painter().layout_job(job);
        let area = Rect::from_min_size(pos2(inner.left(), rect.bottom() - 40.0 - name.size().y), name.size());
        ui.interact(area, ui.scope_id().with("name"), Sense::hover()).widget_info(|| WidgetInfo::labeled(accesskit::Role::Heading, true, &game.name));
        ui.painter().galley(area.min, name, TEXT);
    }

    fn details(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        self.hero(ui, game);
        let body = FontId::proportional(14.0);
        let supported = !game.upscalers.is_empty();
        let latest = package::latest().unwrap_or_default();
        let outdated = game.outdated();
        Frame::new().inner_margin(Margin { left: 32, right: 32, top: 14, bottom: 24 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let amber = [Color32::from_rgb(0x42, 0x30, 0x0F), Color32::from_rgb(0xE0, 0xA6, 0x3A), Color32::from_rgb(0xFF, 0xCB, 0x66), Color32::from_rgb(0xFF, 0xE3, 0xAE)];
            self.crash_notice(ui, game, amber);
            if !game.anti_cheats.is_empty() {
                let red = [Color32::from_rgb(0x47, 0x1C, 0x18), Color32::from_rgb(0xE5, 0x60, 0x4D), DANGER, Color32::from_rgb(0xFF, 0xD2, 0xC8)];
                let why = t("OptiScaler ile online oynarsan hesabın banlanabilir. Yalnızca çevrimdışı ve hile koruması kapalıyken kullan.");
                warning(ui, &tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]), 19.0, why, 34.0, red);
            }
            if !supported {
                let why = t("OptiScaler büyük ihtimalle çalışmaz. Kurmadan önce oyunun grafik ayarlarına bak: bu seçeneklerden biri yoksa kurma.");
                warning(ui, t("Bu oyunda DLSS, FSR ya da XeSS bulunamadı"), 21.0, why, 42.0, amber);
            } else if game.frame_gen.is_empty() {
                let why = t("Görüntü ölçekleme çalışabilir. FG için tek yol OptiScaler menüsündeki OptiFG; deneysel ve yalnızca DirectX 12 oyunlarında var.");
                warning(ui, t("Kare üretimi (FG) bulunamadı"), 17.0, why, 0.0, amber);
            }

            text(ui, &self.facts(game), FontId::proportional(13.0), MUTED);
            ui.add_space(4.0);
            let support = match &game.installed {
                Some(i) if outdated => tf("OptiScaler {0} kurulu, yeni sürüm {1} çıktı. Güncellerken ayarların korunur.", &[&i.version, &latest]),
                Some(i) => tf("OptiScaler {0} kurulu. Oyunda {1} tuşuyla menüyü aç.", &[&i.version, &win::key_name(i.menu_key())]),
                None => tf("Oyunda bulunan: {0}. OptiScaler kurulabilir.", &[&game.technologies()]),
            };
            if game.installed.is_some() || supported {
                text(ui, &support, body.clone(), MUTED);
            }
            if game.anti_cheats.is_empty() {
                ui.add_space(4.0);
                let none = match self.anti_cheat_list {
                    Some(_) => t("Hile koruması bulunamadı. Yine de online oynuyorsan dikkatli ol, her koruma tespit edilemeyebilir."),
                    None => t("Oyun dosyalarında hile koruması bulunamadı. Çevrimiçi liste alınamadığı için VAC gibi korumalar kontrol edilemedi."),
                };
                text(ui, none, body.clone(), MUTED);
            }

            ui.add_space(16.0);
            ui.scope(|ui| {
              ui.spacing_mut().item_spacing = Vec2::splat(10.0);
              ui.horizontal_wrapped(|ui| {
                let label = match &game.installed {
                    Some(_) if outdated => tf("{0} sürümüne güncelle", &[&latest]),
                    Some(_) => t("Yeniden kur").into(),
                    None if supported => t("OptiScaler'ı kur").into(),
                    None => t("Yine de kur").into(),
                };
                let padding = vec2(26.0, 11.0);
                let look = if supported || game.installed.is_some() { primary(padding) } else { plain(padding) };
                if button(ui, &label, &label, look, None).clicked() {
                    *action = Some(Action::Install);
                }
                if button(ui, t("Oyunu başlat"), t("Oyunu başlat"), plain(vec2(22.0, 11.0)), None).clicked() {
                    *action = Some(Action::Play);
                }
                if game.installed.is_some() && button(ui, t("Kaldır"), t("Kaldır"), plain(vec2(22.0, 11.0)), None).clicked() {
                    *action = Some(Action::Remove);
                }
                let exe = core::lower(&game.exe);
                let favorite = self.favorites.contains(&exe);
                let label = if favorite { t("★ Favorilerden çıkar") } else { t("☆ Favori") };
                if button(ui, label, label, plain(vec2(16.0, 11.0)), None).clicked() {
                    *action = Some(Action::Favorite);
                }
                let label = if self.hidden.contains(&exe) { t("Gizlemeyi kaldır") } else { t("Gizle") };
                if button(ui, label, label, plain(vec2(16.0, 11.0)), None).clicked() {
                    *action = Some(Action::Hide);
                }
              });
            });
            self.tabs(ui, game, action);
        });
    }

    fn optiscaler_page(&self, ui: &mut Ui, game: &Game, action: &mut Option<Action>) {
        let body = FontId::proportional(14.0);
        let small = FontId::proportional(13.0);
        {
            if let Some(installed) = &game.installed {
                self.settings(ui, &installed.settings, action);
            }

            ui.add_space(16.0);
            Frame::new().fill(SIDE).corner_radius(12).inner_margin(Margin { left: 20, right: 20, top: 16, bottom: 18 }).show(ui, |ui| {
                let full = ui.available_rect_before_wrap();
                let buttons_width = 200.0;
                let texts = ui.vertical(|ui| {
                    ui.set_max_width(full.width() - buttons_width - 16.0);
                    text(ui, t("Oyun dosyası"), semibold(14.0), TEXT);
                    ui.add_space(4.0);
                    text(ui, &game.exe.to_string_lossy(), small.clone(), MUTED);
                });
                let area = Rect::from_x_y_ranges(full.x_range(), texts.response.rect.y_range());
                ui.expand_to_include_rect(area);
                let mut buttons = ui.new_child(UiBuilder::new().max_rect(area).layout(Layout::right_to_left(Align::Center)));
                buttons.add_enabled_ui(game.installed.is_none(), |ui| {
                    if button(ui, t("Değiştir"), t("Değiştir"), plain(vec2(16.0, 8.0)), None).clicked() {
                        *action = Some(Action::ChangeExe);
                    }
                });
                buttons.add_space(8.0);
                if button(&mut buttons, t("Klasörü aç"), t("Klasörü aç"), plain(vec2(16.0, 8.0)), None).clicked() {
                    *action = Some(Action::OpenFolder);
                }
            });

            card(ui, t("Menü tuşu"), |ui| {
                text(ui, t("Oyunda OptiScaler menüsünü açan tuş. Kurulu olan bütün oyunlarda değişir."), small.clone(), MUTED);
                ui.add_space(12.0);
                let choosing = CHOOSING_KEY.load(Ordering::Relaxed);
                let label = if choosing { t("Bir tuşa bas…").into() } else { tf("{0} (değiştir)", &[&win::key_name(self.menu_key)]) };
                let mut look = Look { min_width: 150.0, ..plain(vec2(16.0, 8.0)) };
                if choosing {
                    look.border = ACCENT;
                }
                let response = button(ui, &label, &label, look, None);
                let window_left = ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(false))));
                if choosing && (response.clicked_elsewhere() || window_left) {
                    *action = Some(Action::ChooseKey(false));
                } else if response.clicked() {
                    *action = Some(Action::ChooseKey(true));
                }
            });

            card(ui, t("Yükleme adı"), |ui| {
                text(ui, t("OptiScaler, oyunun zaten yüklediği bir Windows dosyasının adını alarak çalışır. Menü oyunda açılmıyorsa başka bir ad dene."), small.clone(), MUTED);
                ui.add_space(12.0);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(8.0);
                    ui.horizontal_wrapped(|ui| {
                        for (i, name) in installer::DLL_NAMES.iter().enumerate() {
                            if pill(ui, name, name, i == self.dll, 14.0, vec2(12.0, 6.0)) {
                                *action = Some(Action::Dll(i));
                            }
                        }
                    });
                });
                ui.add_space(14.0);
                text(ui, t(DLL_HELP[self.dll]), body.clone(), TEXT);
                for (name, owner) in &self.details.occupied {
                    ui.add_space(8.0);
                    let owner = if owner.is_empty() { t("oyunun ya da başka bir modun") } else { owner };
                    let free = installer::DLL_NAMES.iter().find(|n| !self.details.occupied.iter().any(|(taken, _)| taken == *n)).copied().unwrap_or_default();
                    text(ui, &tf("⚠ {0} dosyası zaten var ({1}). OptiScaler'ı {2} adıyla kurarsan ikisi birlikte çalışabilir.", &[name, owner, free]), small.clone(), Color32::from_rgb(0xFF, 0xCB, 0x66));
                }
            });
        }
    }
}
