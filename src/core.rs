//! Finds games and installs, updates and removes OptiScaler. Knows nothing about the window.
use crate::libraries;
use crate::strings::{t, tf};
use crate::{version, win};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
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
    /// The user chose this version, so newer ones are not offered.
    pub pinned: bool,
    /// Files that a game update or another mod changed or deleted.
    pub damaged: Vec<String>,
    pub dll: String,
    pub settings: ini::Values,
}

impl Installed {
    /// The version as `installer::install` takes it.
    pub fn tag(&self) -> String {
        self.version.clone() + if self.pinned { installer::PINNED } else { "" }
    }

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
    /// On Linux: the folder with the small Windows drive the game runs in.
    pub prefix: Option<PathBuf>,
    pub installed: Option<Installed>,
    /// What OptiScaler's wiki says about the game.
    pub listed: Option<compat_list::Entry>,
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
            (Some(installed), Some(latest)) => !installed.pinned && installed.version != latest,
            _ => false,
        }
    }

    pub fn technologies(&self) -> String {
        [&self.upscalers[..], &self.frame_gen[..]].concat().join(", ")
    }

    pub fn badge(&self) -> String {
        match &self.installed {
            Some(i) if self.outdated() => format!("OptiScaler {} → {}", i.version, package::latest().unwrap_or_default()),
            Some(i) if !i.damaged.is_empty() => tf("OptiScaler {0} · onarılmalı", &[&i.version]),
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
    use crate::stores;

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
        for mut found in steam_games().into_iter().chain(stores::games()) {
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
                    prefix: found.prefix,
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

    fn has_folders(path: &Path, part: &str) -> bool {
        lower(path).replace('\\', "/").contains(part)
    }

    pub fn inspect_exe(exe: &Path) -> Option<Game> {
        // Unreal games: Game\Project\Binaries\Win64\Project-Win64-Shipping.exe, with Game\Engine beside the project.
        let unreal = exe.ancestors().nth(4).filter(|r| has_folders(exe, "/binaries/win") && r.join("Engine").is_dir());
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
        for item in fs::read_dir(dir).into_iter().flatten().flatten() {
            let Ok(meta) = item.metadata() else { continue };
            if !meta.is_dir() {
                files.push(Entry { path: item.path(), name: item.file_name().to_string_lossy().to_lowercase(), size: meta.len() });
            } else if !win::is_link(&meta) {
                // a link could lead outside the game or in circles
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
            let exes = files.iter().filter(|f| is_game_exe(&f.name) && !has_folders(&f.path, "/engine/"));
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

    fn steam_games() -> Vec<Game> {
        let mut games = Vec::new();
        let Some(steam) = stores::steam_dir() else { return games };
        let libraries = fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
        // Steam from Flatpak writes down its main folder as it sees it itself, so that one is taken from here.
        for library in [steam.clone()].into_iter().chain(vdf(&libraries, "path").map(|p| p.replace("\\\\", "\\").into())) {
            let apps = library.join("steamapps");
            for file in fs::read_dir(&apps).into_iter().flatten().flatten() {
                let file_name = file.file_name().to_string_lossy().into_owned();
                let Some(id) = file_name.strip_prefix("appmanifest_").and_then(|n| n.strip_suffix(".acf")) else { continue };
                let Ok(text) = fs::read_to_string(file.path()) else { continue };
                let (Some(name), Some(dir)) = (vdf(&text, "name").next(), vdf(&text, "installdir").next()) else { continue };
                let root = apps.join("common").join(dir);
                // Neither Steamworks redistributables nor Proton, which also contains Windows programs.
                if id == "228980" || dir.is_empty() || !root.is_dir() || root.join("toolmanifest.vdf").exists() {
                    continue;
                }
                let mut artwork = Vec::new();
                walk(&steam.join("appcache").join("librarycache").join(id), &mut artwork);
                games.push(Game {
                    name: name.into(),
                    root,
                    steam_id: id.into(),
                    store: "Steam",
                    launch: format!("steam://rungameid/{id}"),
                    last_played: vdf(&text, "LastPlayed").next().and_then(|n| n.parse().ok()).filter(|n| *n > 0),
                    cover: art(&artwork, &["library_600x900.jpg", "library_capsule.jpg"]),
                    hero: art(&artwork, &["library_hero.jpg"]),
                    prefix: Some(apps.join("compatdata").join(id).join("pfx")).filter(|p| p.is_dir()),
                    ..Game::default()
                });
            }
        }
        games
    }
}

/// Reads a public list, from a copy on the disk that is at most a day old. None when it was never downloaded and cannot be now.
fn load_list<T>(url: &str, cache_file: &Path, parse: fn(&str) -> Option<T>) -> Option<T> {
    let age = fs::metadata(cache_file).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
    if age.is_none_or(|age| age > Duration::from_secs(24 * 3600)) {
        // offline or changed format: fall back to the older copy
        if let Some((text, list)) = fetch(url).ok().and_then(|text| parse(&text).map(|list| (text, list))) {
            let _ = cache_file.parent().map(fs::create_dir_all);
            let _ = fs::write(cache_file, text); // only a cache; downloaded again next time
            return Some(list);
        }
    }
    parse(&fs::read_to_string(cache_file).ok()?)
}

/// The community list behind areweanticheatyet.com (MIT). The whole file is fetched, so nothing about the user's games is sent.
pub mod anti_cheat_list {
    use super::*;

    const URL: &str = "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/HEAD/games.json";
    pub type List = HashMap<String, Vec<String>>;

    pub fn name_key(name: &str) -> String {
        format!("name:{}", name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>())
    }

    pub fn load(cache_file: &Path) -> Option<List> {
        load_list(URL, cache_file, parse)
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

/// The games that players tried, from OptiScaler's wiki. Anyone can edit it, so its text is only shown and never changes a setting.
pub mod compat_list {
    use super::anti_cheat_list::name_key;
    use super::*;

    const URL: &str = "https://raw.githubusercontent.com/wiki/optiscaler/OptiScaler/Compatibility-List.md";
    const WIKI: &str = "https://github.com/optiscaler/OptiScaler/wiki/";
    pub type List = HashMap<String, Entry>;

    #[derive(Clone, Copy, PartialEq, Debug)]
    pub enum Support {
        Yes,
        WithMod,
        OneSystem, // only on Windows or only on Linux; the note tells which
        No,
    }

    #[derive(Clone, PartialEq, Debug)]
    pub struct Entry {
        pub name: String,
        pub support: Support,
        /// The game's own options that worked, such as "DLSS, FSR3.1".
        pub inputs: String,
        pub note: String,
        pub address: String,
    }

    pub fn load(cache_file: &Path) -> Option<List> {
        load_list(URL, cache_file, parse)
    }

    pub fn find(list: &List, game: &str) -> Option<Entry> {
        list.get(&name_key(game)).cloned()
    }

    /// The first `[label](target)` in the text, with what stands before and after it.
    fn link(text: &str) -> Option<[&str; 4]> {
        let middle = text.find("](")?;
        let start = text[..middle].rfind('[')?;
        let mut depth = 0; // page names contain brackets too
        let closes = |c: char| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            depth == 0
        };
        let end = middle + 1 + text[middle + 1..].find(closes)?;
        Some([&text[..start], &text[start + 1..middle], &text[middle + 2..end], &text[end + 1..]])
    }

    /// The text without links and formatting.
    fn plain(text: &str) -> String {
        let (mut out, mut rest) = (String::new(), text);
        while let Some([before, label, _, after]) = link(rest) {
            out = out + before + label;
            rest = after;
        }
        out += rest;
        // Each folder of a path is formatted on its own there: `Saved\` `Config\`
        for (from, to) in [("\\` `", "\\"), ("<br>", " "), ("`", ""), ("*", ""), ("_(", "("), (")_", ")")] {
            out = out.replace(from, to);
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The game's own page, or the whole list. Never leads outside the wiki.
    fn address(name: &str) -> String {
        let page = link(name).map(|[_, _, target, _]| target.strip_prefix(WIKI).unwrap_or(target));
        WIKI.to_string() + page.filter(|p| !p.contains(['/', '\\'])).unwrap_or("Compatibility-List")
    }

    /// Reads the tables of the page; None when there are none.
    pub fn parse(text: &str) -> Option<List> {
        let (mut list, mut without_year) = (List::new(), Vec::new());
        let (mut note_column, mut is_main) = (0, false);
        for line in text.lines().filter(|l| l.starts_with('|')) {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let cell = |i: usize| cells.get(i).copied().unwrap_or_default();
            if cell(1) == "Game" {
                note_column = cells.iter().position(|c| *c == "Notes").unwrap_or(0); // the first cell is always empty
                is_main = line.contains("OptiPatcher"); // the other tables list games that need a mod
                continue;
            }
            let support = match cell(2) {
                "✅" if is_main => Support::Yes,
                "✅" => Support::WithMod,
                "➖" => Support::OneSystem,
                "❌" => Support::No,
                _ => continue, // a ruler or an example for editors
            };
            let entry = Entry { name: plain(cell(1)), support, inputs: plain(cell(3)), note: plain(cell(note_column)), address: address(cell(1)) };
            // Stores call "Dead Space (2023)" just "Dead Space".
            if let Some((name, year)) = entry.name.rsplit_once(" (") && year.trim_end_matches(')').parse::<u16>().is_ok() {
                without_year.push((name_key(name), entry.clone()));
            }
            list.entry(name_key(&entry.name)).or_insert(entry);
        }
        for (key, entry) in without_year {
            list.entry(key).or_insert(entry);
        }
        (!list.is_empty()).then_some(list)
    }
}

pub mod installer {
    use super::*;
    use super::ini::INI;

    pub const MANIFEST: &str = "OptiApp.manifest";
    const BACKUP: &str = ".optiapp-bak";
    const TEMP: &str = ".optiapp-tmp";
    const ASIDE: &str = ".optiapp-off";
    /// Follows the version in the manifest when the user chose it.
    pub const PINNED: &str = "\tpinned";
    pub const DLL_NAMES: [&str; 7] = ["dxgi.dll", "winmm.dll", "version.dll", "dbghelp.dll", "d3d12.dll", "wininet.dll", "winhttp.dll"];
    const LOGS: [&str; 3] = ["OptiScaler.log", "fakenvapi.log", "dlssg_to_fsr3.log"];

    /// One manifest line: C = a file we added, B = a file we replaced, D = a folder we added.
    struct Record {
        kind: char,
        hash: String,
        path: String, // relative to the game's folder
        size: Option<u64>, // not in manifests from before 1.4
    }

    fn read_manifest(dir: &Path) -> io::Result<(String, Vec<Record>)> {
        let text = fs::read_to_string(dir.join(MANIFEST))?;
        let mut lines = text.lines();
        let version = lines.next().unwrap_or_default().to_string();
        let record = |line: &str| {
            let mut parts = line.split('\t');
            Some(Record { kind: parts.next()?.chars().next()?, hash: parts.next()?.into(), path: parts.next()?.into(), size: parts.next().and_then(|s| s.parse().ok()) })
        };
        Ok((version, lines.filter_map(record).collect()))
    }

    /// The records with their full paths. Refuses a manifest that leads outside the folder.
    fn read_paths(dir: &Path) -> Result<Vec<(Record, PathBuf)>> {
        let root = std::path::absolute(dir)?;
        let full = |r: Record| match inside(&root, &r.path) {
            Some(path) => Ok((r, path)),
            None => Err(tf("Geçersiz kayıt: {0}", &[&r.path]).into()),
        };
        read_manifest(dir)?.1.into_iter().map(full).collect()
    }

    fn is_dll(r: &Record) -> bool {
        r.kind != 'D' && r.path.to_lowercase().ends_with(".dll")
    }

    /// Compares sizes: hashing hundreds of megabytes for every game would make the app slow.
    fn is_damaged(r: &Record, path: &Path) -> bool {
        let aside = with_suffix(path, ASIDE);
        let file = if aside.exists() { &aside } else { path };
        if !is_dll(r) {
            return r.path.eq_ignore_ascii_case(INI) && !file.exists();
        }
        match (fs::metadata(file), r.size) {
            (Err(e), _) => e.kind() == io::ErrorKind::NotFound,
            (Ok(now), Some(size)) => now.len() != size,
            (Ok(_), None) => DLL_NAMES.iter().any(|n| n.eq_ignore_ascii_case(&r.path)) && version::original_file_name(file).is_some_and(|o| !o.eq_ignore_ascii_case("OptiScaler.dll")),
        }
    }

    pub fn version(dir: &Path) -> Option<String> {
        read_manifest(dir).ok().map(|m| m.0.trim_end_matches(PINNED).into())
    }

    pub fn installed(dir: &Path) -> Option<Installed> {
        let (version, records) = read_manifest(dir).ok()?;
        let dll = records.iter().find_map(|r| DLL_NAMES.into_iter().find(|n| n.eq_ignore_ascii_case(&r.path))).unwrap_or(DLL_NAMES[0]).to_string();
        let damaged = read_paths(dir).unwrap_or_default().into_iter().filter(|(r, path)| is_damaged(r, path)).map(|(r, _)| r.path).collect();
        let (version, pinned) = version.strip_suffix(PINNED).map_or((version.as_str(), false), |v| (v, true));
        Some(Installed { version: version.into(), pinned, damaged, dll, settings: ini::read(dir) })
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
            match win::open_alone(&dir.join(&record.path)) {
                Err(e) if in_use(&e) => return Err(t("Oyunun dosyaları kullanımda. Oyunu kapatıp tekrar dene.").into()),
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
        Ok(())
    }

    /// Leaves the game with its own files until `put_back`, to see whether it runs better without OptiScaler.
    pub fn set_aside(dir: &Path) -> Result<()> {
        ensure_not_in_use(dir)?;
        put_back(dir)?;
        let move_all = || -> Result<()> {
            for (_, path) in read_paths(dir)?.iter().filter(|(r, path)| is_dll(r) && !is_damaged(r, path)) {
                move_new(path, &with_suffix(path, ASIDE))?;
                let backup = with_suffix(path, BACKUP);
                if backup.exists() {
                    move_new(&backup, path)?;
                }
            }
            Ok(())
        };
        move_all().or_else(|e| put_back(dir).and(Err(e)))
    }

    /// Undoes `set_aside`, also one that was interrupted.
    pub fn put_back(dir: &Path) -> Result<()> {
        if !dir.join(MANIFEST).exists() {
            return Ok(());
        }
        for (_, path) in read_paths(dir)? {
            let (aside, backup) = (with_suffix(&path, ASIDE), with_suffix(&path, BACKUP));
            if !aside.exists() {
                continue;
            }
            if path.exists() {
                remove(&backup)?; // both only when the game brought a newer file meanwhile
                move_new(&path, &backup)?;
            }
            move_new(&aside, &path)?;
        }
        Ok(())
    }

    /// Another program has the file open or locked.
    pub fn in_use(e: &io::Error) -> bool {
        cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33))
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
        let is_opti = |n: &&str| version::original_file_name(&find(dir, n)).is_some_and(|o| o.eq_ignore_ascii_case("OptiScaler.dll"));
        DLL_NAMES.into_iter().chain(["OptiScaler.asi"]).find(is_opti)
    }

    /// Files with a name OptiScaler could take that belong to another mod or to the game: name and owner.
    pub fn occupied(dir: &Path) -> Vec<(&'static str, String)> {
        let ours = created_or_replaced(dir);
        let owner = |n: &'static str| {
            let file = find(dir, n);
            if !file.exists() || ours.contains(&lower(&file)) {
                return None;
            }
            let original = version::original_file_name(&file).unwrap_or_default();
            let known = [("reshade", "ReShade"), ("specialk", "Special K"), ("dxvk", "DXVK"), ("enb", "ENB"), ("optiapp", "OptiApp")];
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

    /// A file in the folder by its name. Windows ignores upper and lower case, so on Linux the game may spell it differently.
    pub fn find(dir: &Path, name: &str) -> PathBuf {
        let exact = dir.join(name);
        if cfg!(windows) || exact.exists() {
            return exact;
        }
        let same = |item: &fs::DirEntry| item.file_name().to_string_lossy().eq_ignore_ascii_case(name);
        fs::read_dir(dir).into_iter().flatten().flatten().find(same).map_or(exact, |item| item.path())
    }

    /// The full path of a file in a record, or None when it leads outside the folder.
    pub fn inside(root: &Path, file: &str) -> Option<PathBuf> {
        let file = if cfg!(windows) { file.into() } else { file.replace('\\', "/") };
        let path = std::path::absolute(root.join(file)).ok()?; // resolves ".." only on Windows
        let mut below = path.strip_prefix(root).ok()?.components().peekable();
        (below.peek().is_some() && below.all(|c| matches!(c, Component::Normal(_)))).then_some(path)
    }

    /// What Proton needs to load our file instead of its own: a line for Steam's launch options, or an environment variable elsewhere.
    pub fn launch_option(dll: &str, is_steam: bool) -> String {
        let name = dll.trim_end_matches(".dll");
        if is_steam { format!("WINEDLLOVERRIDES={name}=n,b %command%") } else { format!("WINEDLLOVERRIDES={name}=n,b") }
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

    /// `version` may end with `PINNED`.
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
            let name = if name.eq_ignore_ascii_case("OptiScaler.dll") { dll_name } else { &name };
            (!skip).then(|| find(dir, name).strip_prefix(dir).map_or_else(|_| name.into(), |n| n.to_string_lossy().into_owned()))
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
            plan += &format!("{kind}\t{}\t{name}\t{}\r\n", hash(source)?, fs::metadata(source)?.len());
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
        let records = read_paths(dir)?;
        put_back(dir)?;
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

    pub struct Entry {
        pub section: String,
        pub key: String,
        pub value: String,
        /// What OptiScaler's own comment above the line says.
        pub help: String,
    }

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

    /// Every setting in the file, in its order.
    pub fn entries(dir: &Path) -> Vec<Entry> {
        let (mut entries, mut section, mut help) = (Vec::new(), String::new(), Vec::new());
        for line in fs::read(dir.join(INI)).unwrap_or_default().split(|b| *b == b'\n') {
            let text = String::from_utf8_lossy(line.trim_ascii());
            if let Some(next) = section_of(line) {
                (section, help) = (next, Vec::new());
            } else if let Some((key, value)) = setting_of(line) {
                entries.push(Entry { section: section.clone(), key, value, help: help.join("\n") }); // lines below each other share a comment
            } else if text.is_empty() {
                help.clear();
            } else if let Some(comment) = text.strip_prefix(';').map(str::trim).filter(|c| !c.trim_matches('-').is_empty()) {
                help.push(comment.to_string());
            }
        }
        entries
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
        save(&path, &lines.concat())
    }

    /// Through a second file, so a crash or a full disk cannot leave half of the settings.
    pub fn save(path: &Path, settings: &[u8]) -> Result<()> {
        let temp = installer::with_suffix(path, ".optiapp-tmp");
        let written = fs::write(&temp, settings).and_then(|()| fs::rename(&temp, path));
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
    const NIGHTLY_REPO: &str = "optiscaler/OptiScaler-nightly";
    pub const NIGHTLY: &str = "nightly-";
    static LATEST: Mutex<Option<String>> = Mutex::new(None);

    /// Newest stable version seen on GitHub in this run, or None.
    pub fn latest() -> Option<String> {
        LATEST.lock().unwrap().clone()
    }

    pub fn set_latest(version: Option<&str>) {
        *LATEST.lock().unwrap() = version.map(String::from);
    }

    fn repo_of(version: &str) -> &'static str {
        if version.starts_with(NIGHTLY) { NIGHTLY_REPO } else { REPO }
    }

    /// Safe as a folder name and as part of an address.
    fn is_version(tag: &str) -> bool {
        let rest = tag.strip_prefix(NIGHTLY).or(tag.strip_prefix('v')).unwrap_or_default();
        !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    }

    /// Version 10 renamed some setting values; the nightly builds already have them.
    pub fn is_v10(version: &str) -> bool {
        let main = version.strip_prefix('v').and_then(|v| v.split('.').next()?.parse::<u32>().ok());
        version.starts_with(NIGHTLY) || main.is_some_and(|m| m >= 10)
    }

    pub fn parse_release(json: &str) -> Result<(String, Value)> {
        let release: Value = serde_json::from_str(json)?;
        let tag = release["tag_name"].as_str().unwrap_or_default().to_string();
        if !is_version(&tag) {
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

    /// The versions in a list of releases that can be installed, the newest first.
    pub fn parse_versions(json: &str) -> Result<Vec<String>> {
        let releases: Vec<Value> = serde_json::from_str(json)?;
        let usable = |r: &Value| {
            let tag = r["tag_name"].as_str().filter(|t| is_version(t))?;
            let is_final = !r["draft"].as_bool()? && r["prerelease"].as_bool()? == tag.starts_with(NIGHTLY);
            let is_known = !tag.starts_with("v0.7"); // without most of the settings this app changes
            (is_final && is_known && asset(r, repo_of(tag)).is_some()).then(|| tag.to_string())
        };
        Ok(releases.iter().filter_map(usable).collect())
    }

    /// The stable versions and the last nightly builds. Empty when GitHub cannot be reached.
    pub fn list() -> Vec<String> {
        let read = |repo, count| fetch(&format!("https://api.github.com/repos/{repo}/releases?per_page={count}")).and_then(|json| parse_versions(&json)).unwrap_or_default();
        [read(REPO, 30), read(NIGHTLY_REPO, 7)].concat()
    }

    /// The address and SHA-256 hash of the package. Refuses anything that is not a hashed file of the official project.
    pub fn asset<'a>(release: &'a Value, repo: &str) -> Option<(&'a str, &'a str)> {
        let assets = release["assets"].as_array()?;
        let asset = assets.iter().find(|a| a["name"].as_str().is_some_and(|n| n.to_lowercase().ends_with(".7z")))?;
        let url = asset["browser_download_url"].as_str()?;
        let hash = asset["digest"].as_str()?.strip_prefix("sha256:")?;
        url.starts_with(&format!("https://github.com/{repo}/")).then_some((url, hash))
    }

    /// Returns the folder of the extracted package; its name is the version.
    pub fn get_latest(cache: &Path, progress: &dyn Fn(f32)) -> Result<PathBuf> {
        fs::create_dir_all(cache)?;
        let (version, release) = match read_release() {
            Err(e) if e.is::<ureq::Error>() => return cached(cache).ok_or(e), // offline: use what we already have
            result => result?,
        };
        fetch_into(cache, &version, &release, progress)
    }

    /// Like `get_latest`, for a version the user chose. Kept apart, so it is never taken for the latest one.
    pub fn get(cache: &Path, version: &str, progress: &dyn Fn(f32)) -> Result<PathBuf> {
        if !is_version(version) {
            return Err(tf("Beklenmeyen sürüm adı: {0}", &[version]).into());
        }
        let chosen = cache.join("chosen");
        if let Some(ready) = [cache, &chosen].iter().map(|c| c.join(version)).find(|d| d.is_dir()) {
            return Ok(ready);
        }
        fs::create_dir_all(&chosen)?;
        let (_, release) = parse_release(&fetch(&format!("https://api.github.com/repos/{}/releases/tags/{version}", repo_of(version)))?)?;
        fetch_into(&chosen, version, &release, progress)
    }

    /// Downloads and checks a package unless it is there, and deletes the older ones beside it.
    fn fetch_into(cache: &Path, version: &str, release: &Value, progress: &dyn Fn(f32)) -> Result<PathBuf> {
        let target = cache.join(version);
        if target.is_dir() {
            return Ok(target);
        }
        let (url, hash) = asset(release, repo_of(version)).ok_or(t("İndirme adresi ya da SHA-256 özeti doğrulanamadı."))?;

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
        dirs.filter(|p| p.file_name().is_some_and(|n| is_version(&n.to_string_lossy())))
    }

    /// The newest downloaded package. Once a newer version is known, an older package is not offered as the latest.
    pub fn cached(cache: &Path) -> Option<PathBuf> {
        let usable = |p: &PathBuf| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            !name.ends_with(".partial") && latest().is_none_or(|l| l == name)
        };
        versions(cache).filter(usable).max_by_key(|p| fs::metadata(p).and_then(|m| m.created()).ok())
    }

    pub fn extract(archive: &Path, target: &Path) -> Result<()> {
        let mut temp = target.as_os_str().to_owned();
        temp.push(".partial"); // renamed only when complete
        let temp = PathBuf::from(temp);
        if temp.exists() {
            fs::remove_dir_all(&temp)?;
        }
        fs::create_dir_all(&temp)?;
        win::unpack(archive, &temp).map_err(|e| tf("Arşiv açılamadı: {0}", &[&e]))?;
        if !temp.join("OptiScaler.dll").exists() {
            return Err(t("Arşivde OptiScaler.dll yok.").into());
        }
        Ok(fs::rename(temp, target)?)
    }
}
