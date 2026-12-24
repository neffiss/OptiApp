#![cfg_attr(not(test), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))] // features that only Windows has stay unused there
//! The window. Slow work runs on another thread, which reports back with `Msg`.
mod care;
#[cfg(all(test, windows))]
#[path = "../layer/vram.rs"]
mod layer;
mod core;
mod crash;
mod keys;
mod libraries;
mod pages;
mod play;
mod settings;
mod setup;
#[cfg_attr(windows, path = "stores_windows.rs")]
#[cfg_attr(not(windows), path = "stores_linux.rs")]
mod stores;
mod strings;
#[cfg(test)]
mod tests;
mod system;
mod tray;
mod version;
mod vram;
mod widgets;
#[cfg_attr(not(windows), path = "linux.rs")]
mod win;

use crate::crash::Crash;
use crate::core::{Error, Game, Result, anti_cheat_list, compat_list, installer, package, scanner};
use crate::libraries::Library;
use crate::play::{Measurement, Profile};
use image::RgbaImage;
use pages::{BAND, Details, Filter, Page, Tab};
use rune::{App as Window, AppHandle, AppSpec, CloseResponse, Color, ColorScheme, CpuFirst, Cx, El, FileDialogOptions, Label, Pixels, PointerButton, TextEdit, Titlebar, Tray, Tx, col, el, row, text};
use rune_kit::{Kit, SelectState};
use settings::{PRESETS, SETTINGS, Setting};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ops::Range;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};
use strings::{ENGLISH, t, tf};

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

/// Linux only: Proton loads its own files unless it is told otherwise.
const LAUNCH_HELP: &str = "Oyunun OptiScaler'ı yüklemesi için bu satır gerekli. Steam: oyunun Özellikler > Başlatma Seçenekleri alanına yapıştır. Heroic: oyunun ayarlarında ortam değişkeni olarak ekle.";

fn data(file: &str) -> PathBuf {
    win::data_dir().join("OptiApp").join(file)
}

/// Remembers a choice; without write access it still works until the app closes.
fn save(file: &str, text: &str) {
    let _ = fs::create_dir_all(data("")).and_then(|()| fs::write(data(file), text));
}

enum Msg {
    Found(Vec<Game>, Option<anti_cheat_list::List>),
    Added(Box<Game>),
    /// The picture and its mood colour.
    Cover(PathBuf, Option<RgbaImage>, Option<[u8; 3]>),
    Hero(PathBuf, Option<RgbaImage>),
    Status(String),
    Progress(f32),
    Ask(Dialog),
    Copy(String),
    Done(Result<String>),
    VersionChecked(bool),
    Versions(Vec<String>),
    NewApp(String),
    Checked(Vec<system::Check>, u64),
    /// For the game with this program; `true`: it was just playing.
    Crashes(PathBuf, std::result::Result<Vec<Crash>, String>, bool),
    Started,
    GameEnded(Result<()>),
}

#[derive(Default)]
struct Dialog {
    title: String,
    text: String,
    yes: &'static str,
    no: Option<&'static str>, // None: a plain notice
    reply: Option<Sender<bool>>,
}

fn notice(title: &str, text: String) -> Dialog {
    Dialog { title: title.into(), text, yes: "Tamam", ..Dialog::default() }
}

/// The working thread's connection to the window.
#[derive(Clone)]
struct Reporter {
    app: AppHandle<App>,
}

impl Reporter {
    fn send(&self, msg: Msg) {
        self.app.update(move |s, tx| s.receive(msg, tx));
    }

    fn ask(&self, title: String, text: &'static str, yes: &'static str) -> bool {
        self.ask_text(title, t(text).into(), yes)
    }

    fn ask_text(&self, title: String, text: String, yes: &'static str) -> bool {
        let (reply, answer) = channel();
        self.send(Msg::Ask(Dialog { title, text, yes, no: Some("Vazgeç"), reply: Some(reply) }));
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
    Ready(Option<Pixels>),
}

struct Row {
    game: Game,
    cover: Cover,
    tint: Option<Color>, // the mood of its cover
}

/// The game played last, shown large above the others.
struct Spotlight {
    exe: PathBuf,
    art: Option<Pixels>,
}

#[derive(Clone)]
enum Action {
    Select(PathBuf),
    English(bool),
    AddGame,
    Refresh,
    UpdateAll,
    /// None: the newest stable version. Ends with `installer::PINNED` when the user chose it.
    Install(Option<String>),
    Remove,
    OpenFolder,
    ChangeExe,
    ChooseKey(bool),
    Dll(usize),
    Answer(bool),
    Play,
    PlayGame(PathBuf),
    PlayWithout,
    MoreEntries,
    /// Opens the field for a setting's value.
    EditEntry(String, String),
    /// Section, name and value.
    SetEntry(String, String, String),
    Choose(&'static Setting, usize),
    ResetSettings,
    CopySettings,
    Preset(usize),
    CopyCode(String),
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
    /// One of `vram::LIMITS`.
    Vram(usize),
    SetUp,
    UndoSetup,
    Profile(Profile),
    BackUpSaves,
    RestoreSaves(String),
    Measure,
    OpenAddress(String),
    CleanShaders,
    StayInTray(bool),
}

impl Action {
    /// Starts a job or changes what a running one works on.
    fn needs_idle(&self) -> bool {
        use Action::*;
        !matches!(self, Select(_) | English(_) | OpenFolder | Dll(_) | Answer(_) | CopyCode(_) | Tab(_) | Favorite | Hide | Filter(_) | Page(_) | Advanced | MoreEntries | EditEntry(..) | OpenAddress(_) | StayInTray(_) | ChooseKey(false))
    }
}

struct App {
    reporter: Reporter,
    kit: Kit,
    lists: HashMap<&'static str, SelectState>, // the drop-down lists that were opened
    closed_list: SelectState,
    tray: Option<Tray>,
    rows: Vec<Row>,
    selected: PathBuf, // the selected game's exe
    shown: PathBuf,    // the game whose banner is loaded
    spotlight: Option<Spotlight>,
    hero: Option<Pixels>,
    anti_cheat_list: Option<anti_cheat_list::List>, // None when unavailable
    dll: usize,
    menu_key: u8,
    choosing_key: bool,
    status: String,
    progress: Option<f32>,
    busy: bool,
    dialog: Option<Dialog>,
    version_check_failed: bool,
    search: TextEdit,
    tab: Tab,
    details: Details,
    watch: Sender<Game>,
    code: TextEdit,
    versions: Vec<String>, // that can be chosen; empty until the OptiScaler tab was opened
    entry_search: TextEdit,
    entry_value: TextEdit,
    editing: Option<String>, // the setting whose field is open
    entries_shown: usize,
    favorites: HashSet<String>,
    hidden: HashSet<String>,
    page: Page,
    filter: Filter,
    advanced: bool,
    art: Sender<Art>,
    visible: Range<usize>, // the covers on screen, counted among the games shown
    scale: f32,
    announced: String, // the last status and when it appeared
    status_since: Instant,
    checks: Vec<system::Check>,
    shader_cache: u64,
    rates: Vec<u32>, // of the main screen
    stay_in_tray: bool,
    playing: Option<String>, // the game whose profile is applied
    new_app: Option<String>,
}

/// Programs, one per line; compared without upper and lower case.
fn read_set(file: &str) -> HashSet<String> {
    fs::read_to_string(data(file)).unwrap_or_default().lines().map(str::to_lowercase).collect()
}

/// GitHub answers only so many questions an hour, so one of the two lists may be missing.
fn has_all_kinds(versions: &[String]) -> bool {
    ["v", package::NIGHTLY].iter().all(|kind| versions.iter().any(|v| v.starts_with(kind)))
}

/// The layer beside the game, and the pools of an Unreal Engine 5 game.
fn set_vram(game: &Game, limit: u32) -> Result<()> {
    vram::set(game.dir(), limit)?;
    match win::user_folder(game.prefix.as_deref()) {
        Some(user) => vram::set_pools(&game.root, &user.join("AppData").join("Local"), limit),
        None => Ok(()),
    }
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

const APP_ID: &str = "io.github.neffiss.OptiApp";

fn main() {
    rune::set_app_id(APP_ID);
    #[cfg(windows)]
    rune::set_app_icon_resource(1); // see build.rs
    // A second copy must not end the profile of a game that the first one started; it brings the first one's window up.
    if !rune::single_instance(APP_ID) {
        return;
    }
    rune::set_labels(|label| match label {
        Label::Minimize => Some(t("Küçült").into()),
        Label::Maximize => Some(t("Ekranı kapla").into()),
        Label::Restore => Some(t("Önceki boyut").into()),
        Label::Close => Some(t("Kapat").into()),
        _ => None,
    });
    let spec = AppSpec { min_size: Some((900.0, 600.0)), poll: Some(App::poll), on_key: Some(App::key_down), ..AppSpec::without_init("OptiApp", (1200.0, 800.0), App::view) };
    let window = Window::new(spec).centered().titlebar(Titlebar::new(BAND)).color_scheme(ColorScheme::Dark).keep_running();
    // Drawing with the processor keeps the app at a fraction of the memory that a graphics driver takes.
    let window = window.cpu_first(CpuFirst::Only).on_close_request(App::close_requested).on_quit(|s, _| s.clean_up());
    let handle = window.handle();
    window.init(move || App::new(handle)).run();
}

/// How long the last status stays on screen.
const TOAST: Duration = Duration::from_secs(5);

/// Covers beyond this many are dropped again when they are out of sight.
const MAX_COVERS: usize = 60;

/// So many of OptiScaler's settings are drawn at first, and more with each press.
const ENTRIES: usize = 20;

enum Art {
    /// The game's program, its store cover and the wanted width.
    Cover(PathBuf, Option<PathBuf>, u32),
    /// The game's program, its wide picture and its store cover.
    Hero(PathBuf, Option<PathBuf>, Option<PathBuf>),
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
                let tint = cover.as_ref().and_then(mood);
                Msg::Cover(exe, cover, tint)
            }
            Art::Hero(exe, wide, cover) => {
                let wide = open(wide).map(|i| if i.width() > 1280 { i.resize(1280, 1280, Triangle) } else { i }.to_rgba8());
                // Without a wide picture a blurred cover sets the mood; this small it stays soft when enlarged.
                let blurred = || open(cover).map(|i| image::imageops::blur(&i.resize_to_fill(96, 36, Triangle).to_rgba8(), 4.0));
                Msg::Hero(exe, wide.or_else(blurred))
            }
        });
    }
}

impl App {
    fn new(handle: AppHandle<App>) -> Self {
        let language = fs::read_to_string(data("language.txt"));
        ENGLISH.store(language.map_or_else(|_| !win::is_turkish(), |l| l == "en"), Ordering::Relaxed);
        let tray = tray::start(handle.clone());
        let reporter = Reporter { app: handle };
        let (watch, watched) = channel();
        let for_watcher = reporter.clone();
        thread::spawn(move || watch_game(&watched, &for_watcher));
        let (art, requests) = channel();
        let for_art = reporter.clone();
        thread::spawn(move || load_art(&requests, &for_art));
        let mut app = App {
            reporter,
            kit: widgets::theme(),
            lists: HashMap::new(),
            closed_list: SelectState::default(),
            tray,
            rows: Vec::new(),
            selected: PathBuf::new(),
            shown: PathBuf::new(),
            hero: None,
            spotlight: None,
            anti_cheat_list: None,
            dll: 0,
            menu_key: installer::parse_key(&fs::read_to_string(data("menukey.txt")).unwrap_or_default()),
            choosing_key: false,
            status: String::new(),
            progress: None,
            busy: false,
            dialog: None,
            version_check_failed: false,
            search: TextEdit::new(""),
            tab: Tab::Overview,
            details: Details::default(),
            watch,
            code: TextEdit::new(""),
            versions: Vec::new(),
            entry_search: TextEdit::new(""),
            entry_value: TextEdit::new(""),
            editing: None,
            entries_shown: ENTRIES,
            favorites: read_set("favorites.txt"),
            hidden: read_set("hidden.txt"),
            page: Page::Library,
            filter: Filter::All,
            advanced: false,
            art,
            visible: 0..0,
            scale: 1.0,
            announced: String::new(),
            status_since: Instant::now(),
            checks: Vec::new(),
            shader_cache: 0,
            rates: win::screens().into_iter().find(|s| s.is_main).map(|s| s.rates).unwrap_or_default(),
            stay_in_tray: data("tray.txt").exists(),
            playing: None,
            new_app: None,
        };
        let _ = play::undo(&data("undo.txt")); // the PC or the app stopped while a game ran; tried again before the next game
        app.rescan();
        let reporter = app.reporter.clone();
        thread::spawn(move || {
            if let Some(version) = care::new_app_version() {
                reporter.send(Msg::NewApp(version));
            }
        });
        app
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
            let wiki = thread::spawn(|| compat_list::load(&data("compat.md")));
            let mut found = scanner::scan_all(&data("games.txt"));
            let list = list.join().unwrap_or(None);
            if let Some(list) = &list {
                found.iter_mut().for_each(|g| scanner::add_listed(g, list));
            }
            if let Ok(Some(wiki)) = wiki.join() {
                found.iter_mut().for_each(|g| g.listed = compat_list::find(&wiki, &g.name)); // the rest of the list is not kept in memory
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

    /// Asks for the covers that came into view and lets go of those far away.
    fn load_covers(&mut self) {
        let shown = self.shown_games();
        let wanted: HashSet<usize> = self.visible.clone().filter_map(|i| shown.get(i).copied()).collect();
        let width = (190.0 * self.scale).round() as u32;
        let mut loaded = self.rows.iter().filter(|r| matches!(r.cover, Cover::Ready(_))).count();
        for (i, row) in self.rows.iter_mut().enumerate() {
            match row.cover {
                Cover::Unloaded if wanted.contains(&i) => {
                    row.cover = Cover::Loading;
                    let _ = self.art.send(Art::Cover(row.game.exe.clone(), row.game.cover.clone(), width));
                }
                Cover::Ready(_) if loaded > MAX_COVERS && !wanted.contains(&i) => {
                    row.cover = Cover::Unloaded;
                    loaded -= 1;
                }
                _ => {}
            }
        }
    }

    /// After every change: shows a new status for a while and loads the covers in view.
    fn settle(&mut self, tx: &mut Tx) {
        if self.busy || self.announced != self.status {
            self.announced.clone_from(&self.status);
            self.status_since = Instant::now();
            tx.wake_after(TOAST);
        }
        self.scale = tx.scale();
        if self.page == Page::Library {
            self.load_covers();
        }
    }

    /// Runs when a wait set with `wake_after` ends; `true` draws the window again.
    fn poll(&mut self, _time: f64, tx: &mut Tx) -> bool {
        if self.busy || self.status.is_empty() {
            return false;
        }
        let left = TOAST.saturating_sub(self.status_since.elapsed());
        if !left.is_zero() {
            tx.wake_after(left);
        }
        left.is_zero()
    }

    fn close_requested(&mut self, tx: &mut Tx) -> CloseResponse {
        if self.busy && self.dialog.is_none() {
            self.status = t("İşlem sürüyor, bitince kapatabilirsin.").into();
            self.settle(tx);
            return CloseResponse::Defer;
        }
        // While a profile is applied the app has to stay to put everything back. Starting it again opens the window.
        if self.playing.is_none() && !(self.stay_in_tray && self.tray.is_some()) {
            self.clean_up();
            tx.quit();
        }
        CloseResponse::Close
    }

    /// From the menu next to the clock.
    fn quit(&mut self, tx: &mut Tx) {
        if self.busy && self.dialog.is_none() {
            self.status = t("İşlem sürüyor, bitince kapatabilirsin.").into();
            return self.settle(tx);
        }
        self.clean_up();
        tx.quit();
    }

    fn play_from_tray(&mut self, exe: &Path, tx: &mut Tx) {
        if let Some(game) = self.rows.iter().map(|r| &r.game).find(|g| g.exe == exe).cloned() {
            self.play(game, false);
            self.settle(tx);
        }
    }

    fn clean_up(&mut self) {
        self.tray = None; // Windows would otherwise show the icon until the mouse passes over it
        if self.playing.take().is_some() {
            let _ = play::undo(&data("undo.txt")); // tried again at the next start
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
        self.choose_spotlight();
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
            self.hero = self.spotlight.as_ref().filter(|s| s.exe == game.exe).and_then(|s| s.art.clone());
            if self.hero.is_none() {
                let _ = self.art.send(Art::Hero(game.exe, game.hero, game.cover));
            }
        }
    }

    fn choose_spotlight(&mut self) {
        let shown = self.rows.iter().map(|r| &r.game).filter(|g| g.hero.is_some() && !self.is_hidden(g));
        let last = shown.filter(|g| g.last_played.is_some()).max_by_key(|g| g.last_played);
        if last.map(|g| &g.exe) == self.spotlight.as_ref().map(|s| &s.exe) {
            return;
        }
        if let Some(game) = last {
            let _ = self.art.send(Art::Hero(game.exe.clone(), game.hero.clone(), game.cover.clone()));
        }
        self.spotlight = last.map(|g| Spotlight { exe: g.exe.clone(), art: None });
    }

    fn receive(&mut self, msg: Msg, tx: &mut Tx) {
        match msg {
            Msg::Found(found, list) => {
                let mut covers: HashMap<PathBuf, _> = self.rows.drain(..).map(|r| (r.game.exe, (r.cover, r.tint))).collect();
                let row = |game: Game| {
                    let (cover, tint) = covers.remove(&game.exe).unwrap_or((Cover::Unloaded, None));
                    Row { game, cover, tint }
                };
                self.rows = found.into_iter().map(row).collect();
                self.anti_cheat_list = list;
            }
            Msg::Added(mut game) => {
                if let Some(list) = &self.anti_cheat_list {
                    scanner::add_listed(&mut game, list);
                }
                (self.selected, self.page, self.tab) = (game.exe.clone(), Page::Game, Tab::Overview);
                self.rows.push(Row { game: *game, cover: Cover::Unloaded, tint: None });
            }
            Msg::Cover(exe, image, tint) => {
                let pixels = image.map(pixels);
                if let Some(row) = self.rows.iter_mut().find(|r| r.game.exe == exe) {
                    row.cover = Cover::Ready(pixels);
                    row.tint = tint.map(|[r, g, b]| Color::srgb_u8(r, g, b));
                }
            }
            Msg::Hero(exe, image) => {
                let art = image.map(pixels);
                if let Some(spotlight) = self.spotlight.as_mut().filter(|s| s.exe == exe) {
                    spotlight.art.clone_from(&art);
                }
                if exe == self.shown {
                    self.hero = art; // otherwise another game was opened meanwhile
                }
            }
            Msg::Status(text) => self.status = text,
            Msg::Progress(part) => self.progress = Some(part),
            Msg::Ask(dialog) => self.dialog = Some(dialog),
            Msg::Copy(text) => tx.copy(text),
            Msg::Done(result) => {
                self.busy = false;
                self.progress = None;
                self.status = result.unwrap_or_else(|e| {
                    let title = t("İşlem tamamlanamadı");
                    self.dialog = Some(notice(title, explain(&e)));
                    title.into()
                });
                self.refresh();
                if self.page == Page::System && self.checks.is_empty() {
                    self.check_system(); // the page was opened while another job ran
                }
            }
            Msg::NewApp(version) => self.new_app = Some(version),
            Msg::Checked(checks, shader_cache) => (self.checks, self.shader_cache) = (checks, shader_cache),
            Msg::Crashes(exe, found, has_new) => {
                if exe == self.selected {
                    if has_new {
                        self.status = t("Oyun çöktü, raporu incelendi.").into();
                        self.tab = Tab::Care;
                        self.page = Page::Game;
                    }
                    self.details.crashes = Some(found);
                    self.details.vram = vram::read(exe.parent().unwrap_or(&exe)); // the layer has written what it saved
                }
            }
            Msg::Started => self.playing = None,
            Msg::GameEnded(result) => {
                let name = self.playing.take().unwrap_or_default();
                match result {
                    Ok(()) => self.status = tf("{0} kapandı.", &[&name]),
                    Err(e) => self.dialog = Some(notice(t("İşlem tamamlanamadı"), explain(&e))),
                }
                self.refresh(); // a store may have updated the game before it started
            }
            Msg::Versions(versions) => {
                if !has_all_kinds(&versions) {
                    self.status = t("Sürüm listesinin tamamı alınamadı. Birazdan bu sekmeyi yeniden aç.").into();
                }
                if versions.len() >= self.versions.len() {
                    self.versions = versions;
                }
            }
            Msg::VersionChecked(ok) => {
                self.version_check_failed = !ok; // shown in the settings; installing shows the actual error
                self.refresh();
            }
        }
        self.settle(tx);
    }

    fn act(&mut self, action: Action, tx: &mut Tx) {
        if self.is_off(&action) {
            return;
        }
        match action {
            Action::Select(exe) => {
                self.page = Page::Game;
                self.tab = Tab::Overview;
                self.selected = exe;
                (self.editing, self.entries_shown) = (None, ENTRIES);
                self.refresh();
            }
            Action::English(english) => {
                ENGLISH.store(english, Ordering::Relaxed);
                save("language.txt", if english { "en" } else { "tr" });
                self.update_tray();
                self.status = count_text(self.rows.len());
            }
            Action::Refresh => self.rescan(),
            Action::AddGame => self.add_game(tx),
            Action::ChangeExe => self.change_exe(tx),
            Action::OpenFolder => {
                if let Some(game) = self.selected_game() {
                    win::open_folder(game.dir());
                }
            }
            Action::ChooseKey(start) => self.choosing_key = start,
            Action::Dll(index) => self.dll = index,
            Action::Play => {
                if let Some(game) = self.selected_game().cloned() {
                    self.play(game, false);
                }
            }
            Action::PlayWithout => {
                if let Some(game) = self.selected_game().cloned() {
                    self.play(game, true);
                }
            }
            Action::MoreEntries => self.entries_shown += ENTRIES,
            Action::EditEntry(name, value) => (self.editing, self.entry_value) = (Some(name), TextEdit::new(value)),
            Action::SetEntry(section, key, value) => self.set_entry(section, key, value),
            Action::PlayGame(exe) => self.play_from_tray(&exe, tx),
            Action::Preset(preset) => self.apply_preset(preset),
            Action::CopyCode(code) => {
                self.status = tf("Kopyalandı: {0}", &[&code]);
                tx.copy(code);
            }
            Action::ApplyCode => self.apply_code(),
            Action::Tab(tab) => {
                self.tab = tab;
                if tab == Tab::OptiScaler && !has_all_kinds(&self.versions) {
                    let reporter = self.reporter.clone();
                    thread::spawn(move || reporter.send(Msg::Versions(package::list())));
                }
            }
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
            Action::Vram(choice) => self.limit_textures(vram::LIMITS[choice]),
            Action::SetUp => self.set_up(),
            Action::UndoSetup => self.undo_setup(),
            Action::Profile(profile) => {
                let exe = self.selected.clone();
                self.run("Kaydediliyor…", move |_| play::save_profile(&data("profiles.txt"), &exe, profile).map(|()| t("Kaydedildi.").into()));
            }
            Action::BackUpSaves => self.back_up_saves(),
            Action::RestoreSaves(backup) => self.restore_saves(backup),
            Action::Measure => self.measure(),
            Action::OpenAddress(address) => {
                // The window library only opens web and mail addresses, not Windows' settings.
                if tx.open_url(&address).is_err() {
                    let reporter = self.reporter.clone();
                    thread::spawn(move || {
                        if let Err(e) = win::open(&address, Path::new("")) {
                            reporter.send(Msg::Status(e.to_string()));
                        }
                    });
                }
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
            Action::Install(version) => self.install(version),
            Action::UpdateAll => self.update_all(),
            Action::Remove => self.remove(),
            Action::Answer(yes) => {
                if let Some(reply) = self.dialog.take().and_then(|d| d.reply) {
                    let _ = reply.send(yes);
                }
            }
        }
        self.settle(tx);
    }

    fn pick_exe(tx: &mut Tx, dir: Option<&Path>, chosen: fn(&mut App, PathBuf)) {
        let options = FileDialogOptions { title: t("Oyunun .exe dosyasını seç").into(), directory: dir.map(Path::to_path_buf), ..FileDialogOptions::default() };
        tx.open_file(options.filter(t("Oyun"), &["exe"]), move |s: &mut App, answer, tx| {
            match answer {
                Ok(Some(exe)) => chosen(s, exe),
                Ok(None) => {}
                Err(e) => s.dialog = Some(notice(t("İşlem tamamlanamadı"), e.to_string())),
            }
            s.settle(tx);
        });
    }

    fn add_game(&mut self, tx: &mut Tx) {
        Self::pick_exe(tx, None, |s, exe| {
            let same = |g: &&Row| g.game.exe.to_string_lossy().to_lowercase() == exe.to_string_lossy().to_lowercase();
            if let Some(row) = s.rows.iter().find(same) {
                s.status = tf("{0} eklendi.", &[&row.game.name]);
                (s.selected, s.page, s.tab) = (row.game.exe.clone(), Page::Game, Tab::Overview);
                s.refresh();
                return;
            }
            s.run("Oyun inceleniyor…", move |reporter| {
                let mut game = scanner::inspect_exe(&exe).ok_or_else(|| exe.display().to_string())?;
                game.listed = compat_list::load(&data("compat.md")).and_then(|wiki| compat_list::find(&wiki, &game.name));
                fs::create_dir_all(data(""))?;
                let mut list = fs::File::options().create(true).append(true).open(data("games.txt"))?;
                write!(list, "{}\r\n", exe.display())?;
                let status = tf("{0} eklendi.", &[&game.name]);
                reporter.send(Msg::Added(Box::new(game)));
                Ok(status)
            });
        });
    }

    fn change_exe(&mut self, tx: &mut Tx) {
        let Some(game) = self.selected_game() else { return };
        Self::pick_exe(tx, Some(game.dir()), |s, exe| {
            if let Some(row) = s.rows.iter_mut().find(|r| r.game.exe == s.selected) {
                row.game.exe = exe.clone();
                (s.shown, s.selected) = (exe.clone(), exe); // still the same game, so its banner stays
                s.refresh();
            }
        });
    }

    fn install(&mut self, wanted: Option<String>) {
        let Some(game) = self.selected_game().cloned() else { return };
        let (dll, key) = (installer::DLL_NAMES[self.dll], self.menu_key);
        self.run("OptiScaler hazırlanıyor…", move |reporter| {
            let dir = game.dir();
            if !installer::is_x64(&game.exe)? {
                return Err(t("Bu dosya 64 bit bir oyun değil. OptiScaler yalnızca 64 bit oyunlarda çalışır.").into());
            }
            if let Some(foreign) = installer::foreign_install(dir) {
                return Err(tf("Bu klasörde elle kurulmuş bir OptiScaler var ({0}). Önce klasördeki {1} ile onu kaldır.", &[foreign, if cfg!(windows) { "Remove_OptiScaler.bat" } else { "remove_optiscaler.sh" }]).into());
            }
            let is_new = installer::installed(dir).is_none(); // an existing install keeps its own settings
            let anti_cheat = tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]);
            if is_new && !game.anti_cheats.is_empty() && !reporter.ask(anti_cheat, "OptiScaler hesabının banlanmasına yol açabilir.", "Yine de kur") {
                return Ok(t("Kurulum iptal edildi.").into());
            }
            let other_mod = "ReShade gibi başka bir moda ait olabilir. OptiScaler kuruluyken o dosya devre dışı kalır, kaldırınca geri gelir.";
            if is_new && installer::find(dir, dll).exists() && !reporter.ask(tf("Klasörde zaten {0} var", &[dll]), other_mod, "Devam et") {
                return Ok(t("Kurulum iptal edildi.").into());
            }
            let is_nightly = |v: &str| v.starts_with(package::NIGHTLY);
            let unstable = "Nightly sürümler her gün kendiliğinden hazırlanır ve denenmemiştir. Oyun açılmazsa buradan kararlı sürüme dönebilirsin.";
            if let Some(wanted) = wanted.as_deref().filter(|w| is_nightly(w) && !game.installed.as_ref().is_some_and(|i| is_nightly(&i.version))) {
                if !reporter.ask(tf("{0} kurulsun mu?", &[wanted.trim_end_matches(installer::PINNED)]), unstable, "Kur") {
                    return Ok(t("Kurulum iptal edildi.").into());
                }
            }
            let (package, version) = match wanted {
                None => reporter.package()?,
                Some(wanted) => (package::get(&data("packages"), wanted.trim_end_matches(installer::PINNED), &|p| reporter.send(Msg::Progress(p)))?, wanted),
            };
            reporter.send(Msg::Status(t("Kuruluyor…").into()));
            installer::install(&package, &version, dir, dll)?;
            settings::adapt(dir)?;
            let version = version.trim_end_matches(installer::PINNED);
            if is_new {
                installer::set_menu_key(dir, key)?;
            }
            let key = installer::installed(dir).map_or(key, |i| i.menu_key());
            let loads_already = game.installed.as_ref().is_some_and(|i| i.dll == dll);
            if !cfg!(windows) && !loads_already {
                let line = installer::launch_option(dll, game.store != "Epic" && game.store != "GOG");
                if reporter.ask(line.clone(), LAUNCH_HELP, "Kopyala") {
                    reporter.send(Msg::Copy(line));
                }
            }
            Ok(tf("{0}: OptiScaler {1} kuruldu. Oyunda {2} tuşuna bas.", &[&game.name, version, &keys::name(key)]))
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
                if let Err(e) = installer::install(&package, &version, game.dir(), dll).and_then(|()| settings::adapt(game.dir())) {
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
        let games: Vec<_> = wanted.take(20).map(|g| (g.name.clone(), g.exe.clone())).collect();
        if let Some(tray) = &self.tray {
            tray.set_menu(tray::menu(&games));
        }
    }

    /// Runs beside other jobs, because it lasts until the game ends.
    fn play(&mut self, game: Game, without: bool) {
        if self.playing.is_some() {
            self.status = t("Başka bir oyunun profili hâlâ açık. Önce o oyunu kapat.").into();
            return;
        }
        self.playing = Some(game.name.clone());
        let reporter = self.reporter.clone();
        thread::spawn(move || {
            let profile = play::load_profile(&data("profiles.txt"), &game.exe);
            let started = || reporter.send(Msg::Status(tf("{0} başlatılıyor…", &[&game.name])));
            let result = fs::create_dir_all(data("")).map_err(Error::from).and_then(|()| play::play(&game, profile, without, &data("undo.txt"), &started));
            if profile == Profile::default() && !without && result.is_ok() {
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
        let code = self.code.text.to_string();
        self.code = TextEdit::new("");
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

    fn limit_textures(&mut self, limit: u32) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Kaydediliyor…", move |reporter| {
            let dir = game.dir();
            if limit > 0 && !installer::is_x64(&game.exe)? {
                return Err(t("Bu dosya 64 bit bir oyun değil.").into());
            }
            let is_new = limit > 0 && vram::read(dir).limit == 0;
            let anti_cheat = tf("Hile koruması var: {0}", &[&game.anti_cheat_names()]);
            if is_new && !game.anti_cheats.is_empty() && !reporter.ask(anti_cheat, "Oyunun dosyalarını değiştirmek hesabının banlanmasına yol açabilir.", "Yine de aç") {
                return Ok(t("VRAM tasarrufu açılmadı.").into());
            }
            set_vram(&game, limit)?;
            Ok(t(if limit > 0 { "VRAM tasarrufu açık. Oyunu yeniden başlatınca geçerli olur." } else { "VRAM tasarrufu kapatıldı, dosyaları silindi." }).into())
        });
    }

    fn set_up(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Ekran kartına ve oyuna bakılıyor…", move |reporter| {
            let card = system::card().ok_or(t("NVIDIA, AMD ya da Intel ekran kartı bulunamadı."))?;
            let screen = win::screens().into_iter().find(|s| s.is_main).ok_or(t("Ana monitör bulunamadı."))?;
            let plan = setup::Plan::new(&game, &card, u64::from(screen.width) * u64::from(screen.height))?;
            if plan.is_empty() {
                return Ok([t("Değiştirilecek bir ayar yok.").into(), plan.notes()].join(" ").trim().into());
            }
            let memory = if card.memory > 0 { format!(" ({} GB)", card.memory) } else { String::new() };
            let pc = format!("{}{memory}, {}x{}", card.name, screen.width, screen.height);
            let after = t("Öteki ayarlarına dokunmam. Beğenmezsen \"Önceki ayarlarıma dön\" düğmesine bas.").to_string();
            let text = [pc, plan.text(game.dir()), plan.notes(), after].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join("\n\n");
            if !reporter.ask_text(tf("{0} için önerilen ayarlar", &[&game.name]), text, "Uygula") {
                return Ok(t("Hiçbir ayar değişmedi.").into());
            }
            plan.apply(&game, &data("setup.txt"), &|limit| set_vram(&game, limit))?;
            Ok(t("Önerilen ayarlar uygulandı. Oyun açıksa yeniden başlat.").into())
        });
    }

    fn undo_setup(&mut self) {
        let Some(game) = self.selected_game().cloned() else { return };
        self.run("Geri yükleniyor…", move |_| {
            setup::undo(&game, &data("setup.txt"), &|limit| set_vram(&game, limit))?;
            Ok(t("Önceki ayarların geri geldi. Oyun açıksa yeniden başlat.").into())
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
            let Some((average, low, vram)) = result else { return Ok(t("Ölçüm iptal edildi.").into()) };
            let code = installer::installed(game.dir()).map(|i| settings::to_code(&i.settings)).unwrap_or_default();
            let time = win::local_time().get(..16).unwrap_or_default().replacen(['-'], "-", 2);
            play::save_measurement(&data("fps.txt"), &game.exe, &Measurement { time, average, low, code, vram })?;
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
            let what = "Sistem ve ekran kartı sürücüsü bu dosyaları yeniden oluşturur. Oyunların ilk açılışı bir kez yavaşlar.";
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

    fn set_entry(&mut self, section: String, key: String, value: String) {
        let Some(dir) = self.selected_game().map(|g| g.dir().to_path_buf()) else { return };
        self.editing = None;
        self.run("Kaydediliyor…", move |_| {
            // A line break would add lines of its own to the file.
            let value: String = value.chars().filter(|c| !c.is_control()).collect();
            let value = if value.trim().is_empty() { "auto" } else { value.trim() };
            core::ini::set(&dir, &[(&section, &key, value)])?;
            Ok(tf("Kaydedildi: {0}. Oyun açıksa yeniden başlat.", &[&key]))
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
        if matches!(key, 0x21..=0x23) {
            // Page Up, Page Down and End; keep waiting for another key
            self.status = tf("{0} tuşunu OptiScaler başka bir iş için kullanıyor. Başka bir tuşa bas.", &[&keys::name(key)]);
            return;
        }
        self.choosing_key = false;
        self.menu_key = key;
        save("menukey.txt", &format!("0x{key:02X}"));
        let dirs: Vec<PathBuf> = self.rows.iter().filter(|r| r.game.installed.is_some()).map(|r| r.game.dir().into()).collect();
        self.run("Menü tuşu ayarlanıyor…", move |_| {
            for dir in dirs {
                installer::set_menu_key(&dir, key)?;
            }
            Ok(tf("Menü tuşu: {0}. Oyun açıksa yeniden başlat.", &[&keys::name(key)]))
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

/// The colour that gives a picture its mood: the average of its most vivid hue, bright enough to glow on black.
fn mood(image: &RgbaImage) -> Option<[u8; 3]> {
    let mut hues = [[0u64; 4]; 12]; // red, green and blue times the weight, and the weight
    for [r, g, b, a] in image.pixels().step_by(5).map(|p| p.0) {
        let (high, low) = (r.max(g).max(b), r.min(g).min(b));
        let spread = i32::from(high - low);
        if a < 128 || spread < 40 {
            continue;
        }
        let (r2, g2, b2) = (i32::from(r), i32::from(g), i32::from(b));
        let sector = if high == r { (g2 - b2) * 2 / spread } else if high == g { 4 + (b2 - r2) * 2 / spread } else { 8 + (r2 - g2) * 2 / spread };
        let weight = (spread * spread) as u64;
        let hue = &mut hues[sector.rem_euclid(12) as usize];
        for (sum, value) in hue.iter_mut().zip([u64::from(r), u64::from(g), u64::from(b), 1]) {
            *sum += value * weight;
        }
    }
    let [r, g, b, weight] = hues.into_iter().max_by_key(|h| h[3])?;
    let high = r.max(g).max(b);
    (weight > 0).then(|| [r, g, b].map(|c| (c * 235 / high) as u8))
}

fn pixels(image: RgbaImage) -> Pixels {
    Pixels::from_rgba(image.width(), image.height(), image.into_raw())
}
