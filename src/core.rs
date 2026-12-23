//! Finds games and installs, updates and removes OptiScaler. Knows nothing about the window.
use crate::libraries;
use crate::strings::{t, tf};
use crate::win;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::Duration;

pub type Error = Box<dyn std::error::Error + Send + Sync>;
pub type Result<T> = std::result::Result<T, Error>;

pub fn lower(path: &Path) -> String {
    path.to_string_lossy().to_lowercase()
}

/// What this app installed in a game, read from its folder.
#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub version: String,
    pub dll: String,
    pub settings: ini::Values,
}

impl Installed {
    /// The key that opens OptiScaler's menu in this game.
    pub fn menu_key(&self) -> u8 {
        installer::parse_key(self.settings.get(&ini::name("Menu", "ShortcutKey")).map_or("", |v| v))
    }
}

#[derive(Clone, Default)]
pub struct Game {
    pub name: String,
    pub root: PathBuf,
    pub exe: PathBuf,
    pub upscalers: Vec<&'static str>,
    pub frame_gen: Vec<&'static str>,
    pub anti_cheats: Vec<String>,
    pub steam_id: String,
    pub store: &'static str,
    /// The address that starts the game through its store, or "" to start the program itself.
    pub launch: String,
    pub size: u64,
    /// Seconds since 1970; only Steam tells.
    pub last_played: Option<u64>,
    /// DLSS, FSR and XeSS files of the game itself.
    pub libraries: Vec<PathBuf>,
    pub cover: Option<PathBuf>,
    pub hero: Option<PathBuf>,
    pub installed: Option<Installed>,
}

impl Game {
    pub fn dir(&self) -> &Path {
        self.exe.parent().unwrap_or(&self.root)
    }

    /// Reads the install state again; call after anything that may have changed it.
    pub fn refresh(&mut self) {
        self.installed = installer::installed(self.dir());
    }

    pub fn outdated(&self) -> bool {
        match (&self.installed, package::latest()) {
            (Some(installed), Some(latest)) => installed.version != latest,
            _ => false,
        }
    }

    pub fn technologies(&self) -> String {
        [&self.upscalers[..], &self.frame_gen[..]].concat().join(", ")
    }

    pub fn badge(&self) -> String {
        match &self.installed {
            Some(i) if self.outdated() => format!("OptiScaler {} → {}", i.version, package::latest().unwrap_or_default()),
            Some(i) => format!("OptiScaler {}", i.version),
            None => self.technologies(),
        }
    }

    pub fn anti_cheat_names(&self) -> String {
        let name = |a: &String| if a == scanner::UNKNOWN_ANTI_CHEAT { t("Tanınmayan koruma").to_string() } else { a.clone() };
        self.anti_cheats.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    /// Position of the game's group in the list: installed, supported, not supported.
    pub fn rank(&self) -> usize {
        if self.installed.is_some() {
            0
        } else if !self.upscalers.is_empty() {
            1
        } else {
            2
        }
    }
}

pub mod scanner {
    use super::*;
    use winreg::RegKey;
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    pub const UNKNOWN_ANTI_CHEAT: &str = "Unknown (Custom)"; // the label the public list uses

    /// The anti-cheat that ships a file with this name (lower case). Labels match the public list so both sources merge.
    fn anti_cheat_of(n: &str) -> Option<&'static str> {
        let starts = |list: &[&str]| list.iter().any(|p| n.starts_with(p));
        let has = |list: &[&str]| list.iter().any(|p| n.contains(p));
        let is = |list: &[&str]| list.contains(&n);
        let anti_cheat = has(&["anticheat", "anti-cheat", "anti_cheat", "anti cheat", "anti.cheat"]);
        Some(if has(&["easyanticheat"]) {
            "Easy Anti-Cheat"
        } else if starts(&["beservice", "beclient", "bedaisy", "battleye"]) {
            "BattlEye"
        } else if starts(&["eaanticheat"]) {
            "EA anticheat"
        } else if is(&["randgrid.sys"]) {
            "RICOCHET"
        } else if is(&["gameguard.des", "gamemon.des", "gamemon64.des", "npggnt.des"]) {
            "nProtect GameGuard"
        } else if starts(&["xigncode"]) || n.ends_with(".xem") {
            "XIGNCODE3"
        } else if starts(&["ace-base", "ace-core", "ace-game", "ace-safe", "ace-setup", "sguard", "anticheatexpert"]) {
            "Anti-Cheat Expert"
        } else if starts(&["pbsvc", "pbcl", "pbsv", "pnkbstr"]) {
            "PunkBuster"
        } else if starts(&["mhyprot", "hoyokprotect"]) {
            "miHoYo Protect"
        } else if starts(&["neacclient", "neacprotect", "neacsafe"]) {
            "NEAC Protect"
        } else if anti_cheat && has(&["denuvo"]) {
            "Denuvo Anti-Cheat"
        } else if starts(&["equ8"]) {
            "EQU8"
        } else if starts(&["xtrap"]) {
            "X-Trap"
        } else if starts(&["hshield", "ehsvc.dll"]) {
            "AhnLab HackShield"
        } else if anti_cheat && [".exe", ".dll", ".sys"].iter().any(|e| n.ends_with(e)) {
            UNKNOWN_ANTI_CHEAT // last: only when nothing above matches the file
        } else {
            return None;
        })
    }

    fn is_game_exe(n: &str) -> bool {
        const NOT_GAME: [&str; 16] = [
            "unins", "crash", "redist", "setup", "install", "launcher", "helper", "report", "anticheat", "battleye",
            "beservice", "vc_", "dotnet", "dxweb", "cefprocess", "webengine",
        ];
        n.ends_with(".exe") && !n.starts_with("be_") && !NOT_GAME.iter().any(|p| n.contains(p))
    }

    fn frame_gen_of(n: &str) -> Option<&'static str> {
        match n {
            _ if !n.ends_with(".dll") => None,
            "nvngx_dlssg.dll" | "sl.dlss_g.dll" => Some("DLSS FG"),
            "libxess_fg.dll" => Some("XeSS FG"),
            _ if n.starts_with("amd_fidelityfx_framegeneration") || n.starts_with("ffx_frameinterpolation") => Some("FSR FG"),
            _ => None,
        }
    }

    fn upscaler_of(n: &str) -> Option<&'static str> {
        match n {
            _ if !n.ends_with(".dll") => None,
            "nvngx_dlss.dll" => Some("DLSS"),
            _ if n.starts_with("libxess") => Some("XeSS"),
            _ if n.starts_with("amd_fidelityfx") || n.starts_with("ffx_fsr") => Some("FSR"),
            _ => None,
        }
    }

    fn add_once<T: PartialEq>(list: &mut Vec<T>, item: Option<T>) {
        if let Some(item) = item.filter(|i| !list.contains(i)) {
            list.push(item);
        }
    }

    /// Adds what the public list knows about this game; catches protections that leave no files, such as VAC.
    pub fn add_listed(game: &mut Game, listed: &anti_cheat_list::List) {
        for key in [format!("steam:{}", game.steam_id), anti_cheat_list::name_key(&game.name)] {
            for name in listed.get(&key).into_iter().flatten() {
                if !game.anti_cheats.iter().any(|a| a.eq_ignore_ascii_case(name)) {
                    game.anti_cheats.push(name.clone());
                }
            }
        }
    }

    pub fn scan_all(manual_list: &Path) -> Vec<Game> {
        let mut games: Vec<Game> = Vec::new();
        let launchers = epic_games().into_iter().chain(gog_games()).chain(ea_games()).chain(ubisoft_games()).chain(battle_net_games()).chain(xbox_games());
        for mut found in steam_games().into_iter().chain(launchers) {
            found.root = found.root.components().collect(); // without a trailing slash, so the same folder is recognised
            if games.iter().any(|g| lower(&g.root) == lower(&found.root)) {
                continue;
            }
            if let Some(game) = inspect(&found.name, &found.root, None) {
                games.push(Game {
                    steam_id: found.steam_id,
                    store: found.store,
                    launch: found.launch,
                    last_played: found.last_played,
                    cover: found.cover,
                    hero: found.hero,
                    ..game
                });
            }
        }
        for line in fs::read_to_string(manual_list).unwrap_or_default().lines() {
            let exe = Path::new(line);
            if exe.is_file() && !games.iter().any(|g| lower(&g.exe) == lower(exe)) {
                games.extend(inspect_exe(exe));
            }
        }
        games
    }

    pub fn inspect_exe(exe: &Path) -> Option<Game> {
        // Unreal games: Game\Project\Binaries\Win64\Project-Win64-Shipping.exe, with Game\Engine beside the project.
        let unreal = exe.ancestors().nth(4).filter(|r| lower(exe).contains(r"\binaries\win") && r.join("Engine").is_dir());
        match unreal.and_then(|r| Some((r, r.file_name()?))) {
            Some((root, name)) => inspect(&name.to_string_lossy(), root, Some(exe)),
            None => inspect(&exe.file_stem()?.to_string_lossy(), exe.parent()?, Some(exe)),
        }
    }

    struct Entry {
        path: PathBuf,
        name: String, // lower case
        size: u64,
    }

    fn walk(dir: &Path, files: &mut Vec<Entry>) {
        const REPARSE_POINT: u32 = 0x400; // a link could lead outside the game or in circles
        for item in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(meta) = item.metadata() else { continue };
            if !meta.is_dir() {
                files.push(Entry { path: item.path(), name: item.file_name().to_string_lossy().to_lowercase(), size: meta.len() });
            } else if meta.file_attributes() & REPARSE_POINT == 0 {
                walk(&item.path(), files);
            }
        }
    }

    /// Looks through a game's folder. None when it holds no game program.
    pub fn inspect(name: &str, root: &Path, exe: Option<&Path>) -> Option<Game> {
        let mut files = Vec::new();
        walk(root, &mut files);
        let size = files.iter().map(|f| f.size).sum();
        let mut game = Game { name: name.into(), root: root.into(), size, ..Game::default() };
        let installed_dir = files.iter().find(|f| f.name == installer::MANIFEST.to_lowercase()).and_then(|f| f.path.parent());
        // Files we installed ourselves must not count as the game's own upscaler support.
        let ours = installed_dir.map(installer::created_files).unwrap_or_default();
        for f in &files {
            add_once(&mut game.anti_cheats, anti_cheat_of(&f.name).map(String::from));
            if !ours.contains(&lower(&f.path)) {
                if libraries::is_known(&f.name) {
                    game.libraries.push(f.path.clone());
                }
                let frame_gen = frame_gen_of(&f.name);
                add_once(&mut game.frame_gen, frame_gen);
                if frame_gen.is_none() {
                    add_once(&mut game.upscalers, upscaler_of(&f.name));
                }
            }
        }
        let best = || {
            let exes = files.iter().filter(|f| is_game_exe(&f.name) && !lower(&f.path).contains("\\engine\\"));
            // reversed: max_by_key keeps the last of equals, and the first file found should win
            exes.rev().max_by_key(|f| (installed_dir.is_some() && f.path.parent() == installed_dir, f.name.contains("-shipping"), f.size))
        };
        game.exe = match exe {
            Some(exe) => exe.into(),
            None => best()?.path.clone(),
        };
        game.refresh();
        Some(game)
    }

    /// Steam keeps artwork either directly in the app's cache folder or one hashed folder below it.
    fn art(files: &[Entry], names: &[&str]) -> Option<PathBuf> {
        names.iter().find_map(|n| files.iter().find(|f| f.name == *n)).map(|f| f.path.clone())
    }

    /// The values of a key in Steam's text format: `"key"  "value"`, one per line.
    fn vdf<'a>(text: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
        text.lines().filter_map(move |line| {
            let mut parts = line.split('"').skip(1);
            (parts.next()? == key).then(|| parts.nth(1)).flatten()
        })
    }

    pub fn steam_dir() -> Option<PathBuf> {
        let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam");
        let steam: String = key.and_then(|k| k.get_value("SteamPath")).ok()?;
        Some(PathBuf::from(steam.replace('/', "\\")))
    }

    fn steam_games() -> Vec<Game> {
        let mut games = Vec::new();
        let Some(steam) = steam_dir() else { return games };
        let libraries = fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")).unwrap_or_default();
        for library in vdf(&libraries, "path") {
            let apps = Path::new(&library.replace("\\\\", "\\")).join("steamapps");
            for file in fs::read_dir(&apps).into_iter().flatten().flatten() {
                let file_name = file.file_name().to_string_lossy().into_owned();
                let Some(id) = file_name.strip_prefix("appmanifest_").and_then(|n| n.strip_suffix(".acf")) else { continue };
                let Ok(text) = fs::read_to_string(file.path()) else { continue };
                let (Some(name), Some(dir)) = (vdf(&text, "name").next(), vdf(&text, "installdir").next()) else { continue };
                let root = apps.join("common").join(dir);
                if id == "228980" || dir.is_empty() || !root.is_dir() {
                    continue; // 228980: Steamworks redistributables
                }
                let mut artwork = Vec::new();
                walk(&steam.join(r"appcache\librarycache").join(id), &mut artwork);
                games.push(Game {
                    name: name.into(),
                    root,
                    steam_id: id.into(),
                    store: "Steam",
                    launch: format!("steam://rungameid/{id}"),
                    last_played: vdf(&text, "LastPlayed").next().and_then(|n| n.parse().ok()).filter(|n| *n > 0),
                    cover: art(&artwork, &["library_600x900.jpg", "library_capsule.jpg"]),
                    hero: art(&artwork, &["library_hero.jpg"]),
                    ..Game::default()
                });
            }
        }
        games
    }

    fn epic_games() -> Vec<Game> {
        let data = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_default();
        let read = |file: fs::DirEntry| {
            let path = file.path();
            if path.extension()? != "item" {
                return None;
            }
            let json: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
            let root = std::path::absolute(json["InstallLocation"].as_str()?).ok()?;
            let launch = json["AppName"].as_str().map(|id| format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true")).unwrap_or_default();
            root.is_dir().then_some(Game { name: json["DisplayName"].as_str()?.into(), root, store: "Epic", launch, ..Game::default() })
        };
        fs::read_dir(data.join(r"Epic\EpicGamesLauncher\Data\Manifests")).into_iter().flatten().flatten().filter_map(read).collect()
    }

    fn gog_games() -> Vec<Game> {
        let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\GOG.com\Games") else { return Vec::new() };
        let read = |id: io::Result<String>| {
            let game = key.open_subkey(id.ok()?).ok()?;
            let root = PathBuf::from(game.get_value::<String, _>("path").ok()?);
            root.is_dir().then_some(Game { name: game.get_value("gameName").ok()?, root, store: "GOG", ..Game::default() })
        };
        key.enum_keys().filter_map(read).collect()
    }

    /// Every subkey of a registry key, with its name.
    fn subkeys(path: &str) -> Vec<(String, RegKey)> {
        let Ok(key) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path) else { return Vec::new() };
        key.enum_keys().flatten().filter_map(|name| Some((name.clone(), key.open_subkey(name).ok()?))).collect()
    }

    fn folder_name(root: &Path) -> Option<String> {
        Some(root.file_name()?.to_string_lossy().into_owned())
    }

    fn ea_games() -> Vec<Game> {
        let read = |(name, key): (String, RegKey)| {
            let root = PathBuf::from(key.get_value::<String, _>("Install Dir").ok()?);
            let name = key.get_value("DisplayName").unwrap_or(name);
            root.is_dir().then_some(Game { name, root, store: "EA", ..Game::default() })
        };
        [r"SOFTWARE\WOW6432Node\EA Games", r"SOFTWARE\EA Games"].into_iter().flat_map(subkeys).filter_map(read).collect()
    }

    fn ubisoft_games() -> Vec<Game> {
        let read = |(id, key): (String, RegKey)| {
            let root = PathBuf::from(key.get_value::<String, _>("InstallDir").ok()?.replace('/', "\\"));
            let game = Game { name: folder_name(&root)?, store: "Ubisoft", launch: format!("uplay://launch/{id}/0"), ..Game::default() };
            root.is_dir().then_some(Game { root, ..game })
        };
        subkeys(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs").into_iter().filter_map(read).collect()
    }

    fn battle_net_games() -> Vec<Game> {
        let read = |(_, key): (String, RegKey)| {
            let text = |value| key.get_value::<String, _>(value).ok();
            let (name, root) = (text("DisplayName")?, PathBuf::from(text("InstallLocation")?));
            let is_game = text("Publisher")?.starts_with("Blizzard") && name != "Battle.net";
            (is_game && root.is_dir()).then_some(Game { name, root, store: "Battle.net", ..Game::default() })
        };
        subkeys(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall").into_iter().filter_map(read).collect()
    }

    /// Each drive with Xbox games has a .GamingRoot file: "RGBX", a count, then the folder as UTF-16.
    pub fn gaming_root(file: &[u8]) -> Option<String> {
        let units = file.strip_prefix(b"RGBX")?.get(4..)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]));
        let folder = String::from_utf16(&units.take_while(|c| *c != 0).collect::<Vec<_>>()).ok()?;
        (!folder.is_empty() && !folder.contains("..")).then_some(folder)
    }

    fn xbox_games() -> Vec<Game> {
        let mut games = Vec::new();
        for drive in ('A'..='Z').map(|c| PathBuf::from(format!("{c}:\\"))) {
            let Some(folder) = fs::read(drive.join(".GamingRoot")).ok().and_then(|f| gaming_root(&f)) else { continue };
            for item in fs::read_dir(drive.join(folder)).into_iter().flatten().flatten() {
                let root = item.path().join("Content");
                if root.join("MicrosoftGame.config").is_file() {
                    games.push(Game { name: item.file_name().to_string_lossy().into_owned(), root, store: "Xbox", ..Game::default() });
                }
            }
        }
        games
    }
}

/// The community list behind areweanticheatyet.com (MIT). The whole file is fetched, so nothing about the user's games is sent.
pub mod anti_cheat_list {
    use super::*;

    const URL: &str = "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/HEAD/games.json";
    pub type List = HashMap<String, Vec<String>>;

    pub fn name_key(name: &str) -> String {
        format!("name:{}", name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>())
    }

    /// Returns None when the list was never downloaded and cannot be now.
    pub fn load(cache_file: &Path) -> Option<List> {
        let age = fs::metadata(cache_file).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
        if age.is_none_or(|age| age > Duration::from_secs(24 * 3600)) {
            // offline or changed format: fall back to the older copy
            if let Some((json, list)) = fetch(URL).ok().and_then(|json| parse(&json).map(|list| (json, list))) {
                let _ = cache_file.parent().map(fs::create_dir_all);
                let _ = fs::write(cache_file, json); // only a cache; downloaded again next time
                return Some(list);
            }
        }
        parse(&fs::read_to_string(cache_file).ok()?)
    }

    pub fn parse(json: &str) -> Option<List> {
        let mut list = List::new();
        for game in serde_json::from_str::<Value>(json).ok()?.as_array()? {
            let names: Vec<String> = game["anticheats"].as_array()?.iter().filter_map(|n| n.as_str().map(String::from)).collect();
            if names.is_empty() {
                continue;
            }
            list.entry(name_key(game["name"].as_str()?)).or_default().extend(names.clone());
            match &game["storeIds"]["steam"] {
                Value::String(id) => list.entry(format!("steam:{id}")).or_default().extend(names),
                Value::Number(id) => list.entry(format!("steam:{id}")).or_default().extend(names),
                _ => {}
            }
        }
        Some(list)
    }
}

pub mod installer {
    use super::*;
    use super::ini::INI;

    pub const MANIFEST: &str = "OptiApp.manifest";
    const BACKUP: &str = ".optiapp-bak";
    const TEMP: &str = ".optiapp-tmp";
    pub const DLL_NAMES: [&str; 7] = ["dxgi.dll", "winmm.dll", "version.dll", "dbghelp.dll", "d3d12.dll", "wininet.dll", "winhttp.dll"];
    const LOGS: [&str; 3] = ["OptiScaler.log", "fakenvapi.log", "dlssg_to_fsr3.log"];

    /// One manifest line: C = a file we added, B = a file we replaced, D = a folder we added.
    struct Record {
        kind: char,
        hash: String,
        path: String, // relative to the game's folder
    }

    fn read_manifest(dir: &Path) -> io::Result<(String, Vec<Record>)> {
        let text = fs::read_to_string(dir.join(MANIFEST))?;
        let mut lines = text.lines();
        let version = lines.next().unwrap_or_default().to_string();
        let record = |line: &str| {
            let mut parts = line.split('\t');
            Some(Record { kind: parts.next()?.chars().next()?, hash: parts.next()?.into(), path: parts.next()?.into() })
        };
        Ok((version, lines.filter_map(record).collect()))
    }

    pub fn installed(dir: &Path) -> Option<Installed> {
        let (version, records) = read_manifest(dir).ok()?;
        let dll = records.iter().map(|r| r.path.as_str()).find(|p| DLL_NAMES.contains(p)).unwrap_or(DLL_NAMES[0]).to_string();
        Some(Installed { version, dll, settings: ini::read(dir) })
    }

    pub fn created_files(dir: &Path) -> HashSet<String> {
        let records = read_manifest(dir).map(|m| m.1).unwrap_or_default();
        records.iter().filter(|r| r.kind == 'C').map(|r| lower(&dir.join(&r.path))).collect()
    }

    pub const INSERT_KEY: u8 = 0x2D; // OptiScaler's default; keys are Windows virtual-key codes

    /// Reads "0x77" or "119"; anything else, such as "auto", is the default key.
    pub fn parse_key(text: &str) -> u8 {
        let text = text.trim();
        let hex = text.strip_prefix("0x").or(text.strip_prefix("0X"));
        let key = hex.map_or_else(|| text.parse(), |digits| u8::from_str_radix(digits, 16));
        key.ok().filter(|k| (1..0xFF).contains(k)).unwrap_or(INSERT_KEY)
    }

    pub fn set_menu_key(dir: &Path, key: u8) -> Result<()> {
        if !dir.join(INI).exists() {
            return Ok(());
        }
        ini::set(dir, &[("Menu", "ShortcutKey", &format!("0x{key:02X}"))])
    }

    /// Call before changing an existing install: a running game would otherwise leave it half removed.
    pub fn ensure_not_in_use(dir: &Path) -> Result<()> {
        for record in read_manifest(dir)?.1.iter().filter(|r| r.kind != 'D') {
            match File::options().read(true).write(true).share_mode(0).open(dir.join(&record.path)) {
                Err(e) if in_use(&e) => return Err(t("Oyunun dosyaları kullanımda. Oyunu kapatıp tekrar dene.").into()),
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Another program has the file open or locked.
    pub fn in_use(e: &io::Error) -> bool {
        matches!(e.raw_os_error(), Some(32 | 33))
    }

    pub fn is_x64(exe: &Path) -> io::Result<bool> {
        let mut file = File::open(exe)?;
        let mut header = [0; 0x40];
        let mut machine = [0; 6]; // "PE\0\0", then the processor type
        let read = file.read_exact(&mut header).and_then(|()| {
            let start = u32::from_le_bytes([header[0x3C], header[0x3D], header[0x3E], header[0x3F]]);
            file.seek(SeekFrom::Start(start.into()))?;
            file.read_exact(&mut machine)
        });
        match read {
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
            Err(e) => Err(e),
            Ok(()) => Ok(header.starts_with(b"MZ") && machine[4..] == [0x64, 0x86]),
        }
    }

    /// An OptiScaler copy that this app did not install, or None.
    pub fn foreign_install(dir: &Path) -> Option<&'static str> {
        if dir.join(MANIFEST).exists() {
            return None;
        }
        let is_opti = |n: &&str| win::original_file_name(&dir.join(n)).is_some_and(|o| o.eq_ignore_ascii_case("OptiScaler.dll"));
        DLL_NAMES.into_iter().chain(["OptiScaler.asi"]).find(is_opti)
    }

    /// Files with a name OptiScaler could take that belong to another mod or to the game: name and owner.
    pub fn occupied(dir: &Path) -> Vec<(&'static str, String)> {
        let ours = created_or_replaced(dir);
        let owner = |n: &'static str| {
            let file = dir.join(n);
            if !file.exists() || ours.contains(&lower(&file)) {
                return None;
            }
            let original = win::original_file_name(&file).unwrap_or_default();
            let known = [("reshade", "ReShade"), ("specialk", "Special K"), ("dxvk", "DXVK"), ("enb", "ENB")];
            let mod_name = known.iter().find(|(key, _)| original.to_lowercase().contains(key)).map(|(_, name)| name.to_string());
            Some((n, mod_name.unwrap_or_default()))
        };
        DLL_NAMES.into_iter().filter_map(owner).collect()
    }

    /// Everything the manifest lists; other parts of the app must leave these files alone.
    pub fn created_or_replaced(dir: &Path) -> HashSet<String> {
        let records = read_manifest(dir).map(|m| m.1).unwrap_or_default();
        records.iter().filter(|r| r.kind != 'D').map(|r| lower(&dir.join(&r.path))).collect()
    }

    pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        name.into()
    }

    fn remove(path: &Path) -> io::Result<()> {
        fs::remove_file(path).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
    }

    /// fs::rename replaces an existing target, which could destroy the only copy of a game's file.
    fn move_new(from: &Path, to: &Path) -> io::Result<()> {
        if to.exists() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, to.display().to_string()));
        }
        fs::rename(from, to)
    }

    /// Every file and folder below `dir`, relative to it.
    fn list(dir: &Path, below: &Path, files: &mut Vec<PathBuf>, dirs: &mut Vec<PathBuf>) -> io::Result<()> {
        for item in fs::read_dir(dir.join(below))? {
            let item = item?;
            let path = below.join(item.file_name());
            if item.file_type()?.is_dir() {
                dirs.push(path.clone());
                list(dir, &path, files, dirs)?;
            } else {
                files.push(path);
            }
        }
        Ok(())
    }

    pub fn install(package: &Path, version: &str, dir: &Path, dll_name: &str) -> Result<()> {
        let keep_ini = dir.join(MANIFEST).exists();
        if keep_ini {
            ensure_not_in_use(dir)?;
            uninstall(dir, true)?;
        }

        let (mut files, mut dirs) = (Vec::new(), Vec::new());
        list(package, Path::new(""), &mut files, &mut dirs)?;
        let target = |file: &Path| {
            let name = file.to_string_lossy();
            let skip = name.starts_with("!!") || name.to_lowercase().starts_with("setup_");
            (!skip).then(|| if name.eq_ignore_ascii_case("OptiScaler.dll") { dll_name.to_string() } else { name.into_owned() })
        };
        let copies: Vec<(PathBuf, String)> = files.iter().filter_map(|f| Some((package.join(f), target(f)?))).collect();
        let is_kept_ini = |name: &str| keep_ini && name.eq_ignore_ascii_case(INI);
        let backup = |name: &str| with_suffix(&dir.join(name), BACKUP);
        // Undoing a failed install would take such a leftover for our own backup, and it may be the game's only copy.
        if let Some(leftover) = copies.iter().filter(|(_, name)| !is_kept_ini(name)).map(|(_, name)| backup(name)).find(|b| b.exists()) {
            return Err(tf("Bu klasörde eski bir yedek var: {0}. Kurmadan önce onu başka bir yere taşı.", &[&leftover.to_string_lossy()]).into());
        }

        // The whole plan is on disk before the first change, so an interrupted install can still be undone.
        let mut plan = format!("{version}\r\n");
        for sub in dirs.iter().filter(|d| !dir.join(d).is_dir()) {
            plan += &format!("D\t\t{}\r\n", sub.display());
        }
        for (source, name) in &copies {
            let replaces = if is_kept_ini(name) { backup(name).exists() } else { dir.join(name).exists() };
            let kind = if replaces { 'B' } else { 'C' };
            plan += &format!("{kind}\t{}\t{name}\r\n", hash(source)?);
        }
        fs::write(dir.join(MANIFEST), plan)?;

        let copy = || -> io::Result<()> {
            for (source, name) in &copies {
                let path = dir.join(name);
                if is_kept_ini(name) && path.exists() {
                    continue;
                }
                path.parent().map_or(Ok(()), fs::create_dir_all)?;
                let temp = with_suffix(&path, TEMP);
                fs::copy(source, &temp)?;
                if path.exists() {
                    move_new(&path, &backup(name))?;
                }
                move_new(&temp, &path)?;
            }
            Ok(())
        };
        copy().or_else(|e| {
            uninstall(dir, keep_ini)?;
            Err(e.into())
        })
    }

    pub fn uninstall(dir: &Path, keep_ini: bool) -> Result<()> {
        let root = std::path::absolute(dir)?;
        let mut records = Vec::new();
        for r in read_manifest(dir)?.1 {
            let path = std::path::absolute(root.join(&r.path))?; // also resolves ".."
            if path == root || !path.starts_with(&root) {
                return Err(tf("Geçersiz kayıt: {0}", &[&r.path]).into());
            }
            records.push((r, path));
        }
        for (r, path) in records.iter().filter(|(r, _)| r.kind != 'D') {
            remove(&with_suffix(path, TEMP))?;
            if keep_ini && r.path.eq_ignore_ascii_case(INI) {
                continue;
            }
            let backup = with_suffix(path, BACKUP);
            let has_backup = backup.exists();
            if r.kind == 'B' && !has_backup {
                continue; // never replaced, or already restored
            }
            // A changed file means a game update replaced ours: keep the game's newer copy.
            if path.exists() && (r.path.to_lowercase().ends_with(".ini") || hash(path)? == r.hash) {
                remove(path)?;
            }
            if has_backup && path.exists() {
                remove(&backup)?;
            } else if has_backup {
                move_new(&backup, path)?;
            }
        }
        for log in LOGS {
            remove(&dir.join(log))?;
        }
        let mut dirs: Vec<&PathBuf> = records.iter().filter(|(r, _)| r.kind == 'D').map(|(_, path)| path).collect();
        dirs.sort_by_key(|d| std::cmp::Reverse(d.as_os_str().len())); // the innermost first
        for d in dirs {
            if fs::read_dir(d).is_ok_and(|mut items| items.next().is_none()) {
                fs::remove_dir(d)?;
            }
        }
        Ok(remove(&dir.join(MANIFEST))?)
    }

    pub fn hash(file: &Path) -> io::Result<String> {
        let (mut file, mut sha, mut buffer) = (File::open(file)?, Sha256::new(), vec![0; 1 << 16]);
        loop {
            match file.read(&mut buffer)? {
                0 => return Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect()),
                n => sha.update(&buffer[..n]),
            }
        }
    }
}

/// Reads and changes OptiScaler.ini. Works on bytes, so comments and text in any encoding survive.
pub mod ini {
    use super::*;

    pub const INI: &str = "OptiScaler.ini";
    pub type Values = HashMap<String, String>;

    /// How a setting is called in `Values`; several sections have settings with the same name.
    pub fn name(section: &str, key: &str) -> String {
        format!("{section}/{key}").to_lowercase()
    }

    fn section_of(line: &[u8]) -> Option<String> {
        let inside = line.trim_ascii().strip_prefix(b"[")?.strip_suffix(b"]")?;
        Some(String::from_utf8_lossy(inside).into_owned())
    }

    fn setting_of(line: &[u8]) -> Option<(String, String)> {
        let line = String::from_utf8_lossy(line.trim_ascii());
        let (key, value) = line.split_once('=').filter(|_| !line.starts_with(';'))?;
        Some((key.trim().into(), value.trim().into()))
    }

    pub fn read(dir: &Path) -> Values {
        let (mut values, mut section) = (Values::new(), String::new());
        for line in fs::read(dir.join(INI)).unwrap_or_default().split(|b| *b == b'\n') {
            if let Some(next) = section_of(line) {
                section = next;
            } else if let Some((key, value)) = setting_of(line) {
                values.entry(name(&section, &key)).or_insert(value);
            }
        }
        values
    }

    /// Changes only the lines of the given settings (section, name, value), and adds the ones that are missing.
    pub fn set(dir: &Path, settings: &[(&str, &str, &str)]) -> Result<()> {
        let path = dir.join(INI);
        let mut lines: Vec<Vec<u8>> = fs::read(&path)?.split_inclusive(|b| *b == b'\n').map(<[u8]>::to_vec).collect();
        for (section, key, value) in settings {
            let is_section = |line: &Vec<u8>| section_of(line).is_some_and(|s| s.eq_ignore_ascii_case(section));
            let start = lines.iter().position(is_section).map(|i| i + 1).unwrap_or_else(|| {
                if let Some(last) = lines.last_mut().filter(|l| !l.ends_with(b"\n")) {
                    last.extend(b"\r\n");
                }
                lines.push(format!("[{section}]\r\n").into_bytes());
                lines.len()
            });
            let end = lines[start..].iter().position(|l| section_of(l).is_some()).map_or(lines.len(), |n| start + n);
            let is_key = |line: &Vec<u8>| setting_of(line).is_some_and(|(k, _)| k.eq_ignore_ascii_case(key));
            match lines[start..end].iter().position(is_key) {
                Some(i) => {
                    let line = &mut lines[start + i];
                    let line_end = line.split_off(line.trim_ascii_end().len());
                    *line = [format!("{key}={value}").as_bytes(), &line_end].concat();
                }
                None => lines.insert(start, format!("{key}={value}\r\n").into_bytes()),
            }
        }
        // Through a second file, so a crash or a full disk cannot leave half of the settings.
        let temp = dir.join("OptiScaler.ini.optiapp-tmp");
        let written = fs::write(&temp, lines.concat()).and_then(|()| fs::rename(&temp, path));
        if written.is_err() {
            let _ = fs::remove_file(temp);
        }
        Ok(written?)
    }
}

pub fn agent(whole_request: Option<Duration>) -> ureq::Agent {
    let quick = Some(Duration::from_secs(8));
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .https_only(true)
        .user_agent("OptiApp")
        .timeout_global(whole_request)
        .timeout_connect(quick)
        .timeout_recv_response(quick)
        .timeout_per_read(Some(Duration::from_secs(30))) // a stalled download must end, or the app stays busy forever
        .build()
        .into()
}

/// Downloads a small text; the user is waiting, so it gives up quickly.
pub fn fetch(url: &str) -> Result<String> {
    let mut response = agent(Some(Duration::from_secs(8))).get(url).call()?;
    Ok(response.body_mut().with_config().limit(50 << 20).read_to_string()?)
}

/// Downloads a text of many megabytes that is needed to go on, so it may take a while.
pub fn fetch_large(url: &str) -> Result<String> {
    let mut response = agent(None).get(url).call()?;
    Ok(response.body_mut().with_config().limit(200 << 20).read_to_string()?)
}

/// Saves a large file; `progress` gets the finished part from 0 to 1.
pub fn download(url: &str, target: &Path, progress: &dyn Fn(f32)) -> Result<()> {
    let mut response = agent(None).get(url).call()?;
    let total = response.body().content_length();
    let (mut body, mut file, mut buffer) = (response.body_mut().as_reader(), File::create(target)?, vec![0; 1 << 16]);
    let mut done = 0;
    loop {
        let n = body.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n])?;
        done += n as u64;
        progress(done as f32 / total.unwrap_or(0).max(1) as f32);
    }
    if total.is_some_and(|total| total != done) {
        return Err(t("İndirme yarıda kesildi.").into());
    }
    Ok(())
}

/// Fetches the latest stable OptiScaler from its official GitHub releases into a local cache.
pub mod package {
    use super::*;

    const REPO: &str = "optiscaler/OptiScaler";
    static LATEST: Mutex<Option<String>> = Mutex::new(None);

    /// Newest stable version seen on GitHub in this run, or None.
    pub fn latest() -> Option<String> {
        LATEST.lock().unwrap().clone()
    }

    pub fn set_latest(version: Option<&str>) {
        *LATEST.lock().unwrap() = version.map(String::from);
    }

    pub fn parse_release(json: &str) -> Result<(String, Value)> {
        let release: Value = serde_json::from_str(json)?;
        let tag = release["tag_name"].as_str().unwrap_or_default().to_string();
        // the tag becomes a folder name
        let rest = tag.strip_prefix('v').unwrap_or_default();
        if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c)) {
            return Err(tf("Beklenmeyen sürüm adı: {0}", &[&tag]).into());
        }
        Ok((tag, release))
    }

    pub fn check_latest() -> Result<()> {
        read_release().map(|_| ())
    }

    fn read_release() -> Result<(String, Value)> {
        let release = parse_release(&fetch(&format!("https://api.github.com/repos/{REPO}/releases/latest"))?)?;
        set_latest(Some(&release.0));
        Ok(release)
    }

    /// The address and SHA-256 hash of the package. Refuses anything that is not a hashed file of the official project.
    pub fn asset(release: &Value) -> Option<(&str, &str)> {
        let assets = release["assets"].as_array()?;
        let asset = assets.iter().find(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".7z")))?;
        let url = asset["browser_download_url"].as_str()?;
        let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
        url.starts_with(&format!("https://github.com/{REPO}/")).then_some((url, hash))
    }

    /// Returns the folder of the extracted package; its name is the version.
    pub fn get_latest(cache: &Path, progress: &dyn Fn(f32)) -> Result<PathBuf> {
        fs::create_dir_all(cache)?;
        let (version, release) = match read_release() {
            Err(e) if e.is::<ureq::Error>() => return cached(cache).ok_or(e), // offline: use what we already have
            result => result?,
        };
        let target = cache.join(version);
        if target.is_dir() {
            return Ok(target);
        }
        let (url, hash) = asset(&release).ok_or(t("İndirme adresi ya da SHA-256 özeti doğrulanamadı."))?;

        let archive = cache.join("download.7z");
        download(url, &archive, progress)?;
        if installer::hash(&archive)? != hash {
            return Err(t("İndirilen dosyanın SHA-256 özeti tutmuyor.").into());
        }
        extract(&archive, &target)?;
        fs::remove_file(archive)?;
        for old in versions(cache).filter(|d| *d != target) {
            let _ = fs::remove_dir_all(old); // only disk space; retried at the next update
        }
        Ok(target)
    }

    fn versions(cache: &Path) -> impl Iterator<Item = PathBuf> {
        let dirs = fs::read_dir(cache).into_iter().flatten().flatten().map(|d| d.path()).filter(|p| p.is_dir());
        dirs.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('v')))
    }

    /// The newest downloaded package. Once a newer version is known, an older package is not offered as the latest.
    pub fn cached(cache: &Path) -> Option<PathBuf> {
        let usable = |p: &PathBuf| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            !name.ends_with(".partial") && latest().is_none_or(|l| l == name)
        };
        versions(cache).filter(usable).max_by_key(|p| fs::metadata(p).and_then(|m| m.created()).ok())
    }

    // shortcut: relies on Windows' own tar.exe, which opens .7z on Windows 11; bundle an extractor to support Windows 10.
    pub fn extract(archive: &Path, target: &Path) -> Result<()> {
        let mut temp = target.as_os_str().to_owned();
        temp.push(".partial"); // renamed only when complete
        let temp = PathBuf::from(temp);
        if temp.exists() {
            fs::remove_dir_all(&temp)?;
        }
        fs::create_dir_all(&temp)?;
        const NO_WINDOW: u32 = 0x0800_0000;
        let result = Command::new(system_dir().join("tar.exe")).arg("-xf").arg(archive).arg("-C").arg(&temp).creation_flags(NO_WINDOW).output()?;
        if !result.status.success() {
            return Err(tf("Arşiv açılamadı: {0}", &[&String::from_utf8_lossy(&result.stderr)]).into());
        }
        if !temp.join("OptiScaler.dll").exists() {
            return Err(t("Arşivde OptiScaler.dll yok.").into());
        }
        Ok(fs::rename(temp, target)?)
    }

    pub fn system_dir() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32")
    }
}
