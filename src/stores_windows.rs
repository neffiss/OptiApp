//! Where games are installed on Windows: the stores' own records.
use crate::core::Game;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::{fs, io};
use winreg::RegKey;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

pub fn games() -> Vec<Game> {
    epic_games().into_iter().chain(gog_games()).chain(ea_games()).chain(ubisoft_games()).chain(battle_net_games()).chain(xbox_games()).collect()
}

pub fn steam_dir() -> Option<PathBuf> {
    let key = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Valve\Steam");
    let steam: String = key.and_then(|k| k.get_value("SteamPath")).ok()?;
    Some(PathBuf::from(steam.replace('/', "\\")))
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
