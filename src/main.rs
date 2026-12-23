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
mod widgets;
mod win;

use crate::crash::Crash;
use crate::core::{Error, Game, Result, anti_cheat_list, installer, package, scanner};
use crate::libraries::Library;
use crate::play::{Measurement, Profile};
use eframe::egui::{self, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Layout, Margin, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, WidgetInfo, accesskit, pos2, vec2};
use image::RgbaImage;
use pages::{Details, Filter, Page, Tab};
use settings::{PRESETS, SETTINGS, Setting};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use strings::{ENGLISH, t, tf};
use widgets::{BACKGROUND, SIDE, set_fonts, set_style, show_dialog, toast};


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

enum Msg {
    Found(Vec<Game>, Option<anti_cheat_list::List>),
    Added(Box<Game>),
    Cover(PathBuf, Option<RgbaImage>),
    Hero(PathBuf, Option<RgbaImage>),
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

enum Cover {
    Unloaded,
    Loading,
    Ready(Option<egui::TextureHandle>),
}

struct Row {
    game: Game,
    cover: Cover,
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
    Filter(Filter),
    Page(Page),
    Advanced,
    UpdateLibraries,
    RestoreLibraries,
    Gpu(usize),
    Profile(Profile),
    BackUpSaves,
    RestoreSaves(String),
    Measure,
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
    search: String,
    tab: Tab,
    details: Details,
    watch: Sender<Game>,
    code: String,
    favorites: HashSet<String>,
    hidden: HashSet<String>,
    page: Page,
    filter: Filter,
    advanced: bool,
    art: Sender<Art>,
    wanted: RefCell<Vec<PathBuf>>, // games whose cover is on screen
    toast: (String, Instant),      // the last status and when it appeared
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
    let mut viewport = egui::ViewportBuilder::default().with_title("OptiApp").with_inner_size([1180.0, 780.0]).with_min_inner_size([860.0, 580.0]);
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

fn color_image(image: &RgbaImage) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw())
}

/// Covers beyond this many are dropped again when they are out of sight.
const MAX_COVERS: usize = 60;

enum Art {
    /// The game's program, its store cover and the wanted width.
    Cover(PathBuf, Option<PathBuf>, u32),
    Hero(PathBuf, Option<PathBuf>),
}

/// Reads pictures beside the window and shrinks them to the size they are shown at. Artwork is decoration, so a damaged file is simply skipped.
fn load_art(requests: &Receiver<Art>, reporter: &Reporter) {
    use image::imageops::FilterType::Triangle;
    let open = |file: Option<PathBuf>| file.and_then(|f| image::open(f).ok());
    for request in requests {
        reporter.send(match request {
            Art::Cover(exe, file, width) => {
                let cover = open(file).map(|i| i.resize_to_fill(width, width * 3 / 2, Triangle).to_rgba8());
                let cover = cover.or_else(|| win::exe_icon(&exe));
                Msg::Cover(exe, cover)
            }
            Art::Hero(exe, file) => Msg::Hero(exe, open(file).map(|i| if i.width() > 1280 { i.resize(1280, 1280, Triangle) } else { i }.to_rgba8())),
        });
    }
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
        let (art, requests) = channel();
        let for_art = reporter.clone();
        thread::spawn(move || load_art(&requests, &for_art));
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
            search: String::new(),
            tab: Tab::Overview,
            details: Details::default(),
            watch,
            code: String::new(),
            favorites: read_set("favorites.txt"),
            hidden: read_set("hidden.txt"),
            page: Page::Library,
            filter: Filter::All,
            advanced: false,
            art,
            wanted: RefCell::default(),
            toast: (String::new(), Instant::now()),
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
            let mut found = scanner::scan_all(&data("games.txt"));
            let list = list.join().unwrap_or(None);
            if let Some(list) = &list {
                found.iter_mut().for_each(|g| scanner::add_listed(g, list));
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

    fn texture(&self, name: &str, image: &RgbaImage) -> egui::TextureHandle {
        self.reporter.ctx.load_texture(name, color_image(image), egui::TextureOptions::LINEAR)
    }

    /// Asks for the covers that came into view and lets go of those far away.
    fn load_covers(&mut self) {
        let wanted: HashSet<PathBuf> = self.wanted.take().into_iter().collect();
        let width = (160.0 * self.reporter.ctx.pixels_per_point()).round() as u32;
        let mut loaded = self.rows.iter().filter(|r| matches!(r.cover, Cover::Ready(_))).count();
        for row in &mut self.rows {
            match row.cover {
                Cover::Unloaded if wanted.contains(&row.game.exe) => {
                    row.cover = Cover::Loading;
                    let _ = self.art.send(Art::Cover(row.game.exe.clone(), row.game.cover.clone(), width));
                }
                Cover::Ready(_) if loaded > MAX_COVERS && !wanted.contains(&row.game.exe) => {
                    row.cover = Cover::Unloaded;
                    loaded -= 1;
                }
                _ => {}
            }
        }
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
        if self.selected_game().is_none() && self.page == Page::Game {
            self.page = Page::Library;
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
            self.hero = None;
            let _ = self.art.send(Art::Hero(game.exe, game.hero));
        }
    }

    fn receive(&mut self, msg: Msg) {
        match msg {
            Msg::Found(found, list) => {
                let mut covers: HashMap<PathBuf, Cover> = self.rows.drain(..).map(|r| (r.game.exe, r.cover)).collect();
                self.rows = found.into_iter().map(|game| Row { cover: covers.remove(&game.exe).unwrap_or(Cover::Unloaded), game }).collect();
                self.anti_cheat_list = list;
            }
            Msg::Added(mut game) => {
                if let Some(list) = &self.anti_cheat_list {
                    scanner::add_listed(&mut game, list);
                }
                (self.selected, self.page, self.tab) = (game.exe.clone(), Page::Game, Tab::Overview);
                self.rows.push(Row { game: *game, cover: Cover::Unloaded });
            }
            Msg::Cover(exe, image) => {
                let texture = image.map(|i| self.texture("cover", &i));
                if let Some(row) = self.rows.iter_mut().find(|r| r.game.exe == exe) {
                    row.cover = Cover::Ready(texture);
                }
            }
            Msg::Hero(exe, image) if exe == self.shown => self.hero = image.map(|i| self.texture("hero", &i)),
            Msg::Hero(..) => {} // another game was opened meanwhile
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
            Msg::Checked(checks, shader_cache) => (self.checks, self.shader_cache) = (checks, shader_cache),
            Msg::Crashes(exe, found, has_new) => {
                if exe != self.selected {
                    return;
                }
                if has_new {
                    self.status = t("Oyun çöktü, raporu incelendi.").into();
                    self.tab = Tab::Care;
                    self.page = Page::Game;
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
                self.version_check_failed = !ok; // shown in the settings; installing shows the actual error
                self.refresh();
            }
        }
    }

    fn act(&mut self, action: Action, frame: &eframe::Frame) {
        match action {
            Action::Select(exe) => {
                self.page = Page::Game;
                self.tab = Tab::Overview;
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
                self.refresh();
            }
            Action::Hide => {
                if toggle(&mut self.hidden, "hidden.txt", &self.selected) {
                    self.page = Page::Library;
                }
                self.refresh();
            }
            Action::Filter(filter) => self.filter = filter,
            Action::Advanced => self.advanced = !self.advanced,
            Action::Page(page) => {
                self.page = page;
                if page == Page::System {
                    self.check_system();
                }
            }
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
            (self.selected, self.page, self.tab) = (row.game.exe.clone(), Page::Game, Tab::Overview);
            self.refresh();
            return;
        }
        self.run("Oyun inceleniyor…", move |reporter| {
            let game = scanner::inspect_exe(&exe).ok_or_else(|| exe.display().to_string())?;
            fs::create_dir_all(data(""))?;
            let mut list = fs::File::options().create(true).append(true).open(data("games.txt"))?;
            write!(list, "{}\r\n", exe.display())?;
            let status = tf("{0} eklendi.", &[&game.name]);
            reporter.send(Msg::Added(Box::new(game)));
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
        let in_list = egui::Popup::is_any_open(ui.ctx()); // then Escape closes only the list
        ui.scope(|ui| {
            if self.busy || self.dialog.is_some() {
                ui.disable();
            }
            let side = egui::Panel::left("side").resizable(false).show_separator_line(false).exact_size(92.0);
            side.frame(Frame::new().fill(SIDE)).show(ui, |ui| self.nav(ui, &mut action));
            egui::CentralPanel::no_frame().frame(Frame::new().fill(BACKGROUND)).show(ui, |ui| {
                if self.page == Page::Library {
                    return self.library_page(ui, &mut action);
                }
                let tab = self.tab as u8; // each page and tab keeps its own position
                let place = (&self.selected, format!("{:?}", self.page), tab);
                egui::ScrollArea::vertical().id_salt(place).auto_shrink(false).show(ui, |ui| match self.page {
                    Page::System => self.system_page(ui, &mut action),
                    Page::Settings => self.settings_page(ui, &mut action),
                    _ => {
                        if let Some(game) = self.selected_game() {
                            self.game_page(ui, game, &mut action);
                        }
                    }
                });
            });
        });
        self.load_covers();
        let ctx = ui.ctx().clone();
        let wants_back = ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.pointer.button_clicked(egui::PointerButton::Extra1));
        if wants_back && self.page == Page::Game && self.dialog.is_none() && !self.busy && !in_list {
            action = Some(Action::Page(Page::Library));
        }
        const TOAST: Duration = Duration::from_secs(5);
        if self.busy || self.toast.0 != self.status {
            self.toast = (self.status.clone(), Instant::now());
        }
        let age = self.toast.1.elapsed();
        if age < TOAST && !self.status.is_empty() {
            toast(&ctx, &self.status, self.busy, self.progress);
            ctx.request_repaint_after(TOAST - age);
        }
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

