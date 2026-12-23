//! Where games are installed on Linux: Steam, and Epic and GOG through the Heroic launcher.
use crate::core::Game;
use crate::win::home;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// Steam from the system's packages, from Flatpak or from Snap.
pub fn steam_dir() -> Option<PathBuf> {
    let dirs = [".steam/steam", ".local/share/Steam", ".var/app/com.valvesoftware.Steam/.local/share/Steam", "snap/steam/common/.local/share/Steam"];
    // The first one is often a link to the second.
    dirs.iter().map(|d| home().join(d)).find(|d| d.join("steamapps").is_dir())?.canonicalize().ok()
}

pub fn games() -> Vec<Game> {
    let settings = [home().join(".config/heroic"), home().join(".var/app/com.heroicgameslauncher.hgl/config/heroic")];
    settings.iter().flat_map(|dir| heroic_games(dir)).collect()
}

fn json(file: PathBuf) -> Value {
    fs::read(file).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default()
}

pub fn heroic_games(heroic: &Path) -> Vec<Game> {
    let game = |name: Option<&str>, root: &str, store: &'static str, runner: &str, id: &str| {
        let root = PathBuf::from(root);
        let name = name.map(String::from).or_else(|| Some(root.file_name()?.to_string_lossy().into_owned()))?;
        let launch = format!("heroic://launch/{runner}/{id}");
        root.is_dir().then(|| Game { name, root, store, launch, prefix: prefix(heroic, id), ..Game::default() })
    };
    let is_wanted = |g: &Value| g["platform"].as_str().is_some_and(|p| p.eq_ignore_ascii_case("windows")) && g["is_dlc"] != true;

    let epic = json(heroic.join("legendaryConfig/legendary/installed.json"));
    let epic = epic.as_object().into_iter().flatten().map(|(_, g)| g).filter(|g| is_wanted(g));
    let epic = epic.filter_map(|g| game(g["title"].as_str(), g["install_path"].as_str()?, "Epic", "legendary", g["app_name"].as_str()?));

    let (installed, library) = (json(heroic.join("gog_store/installed.json")), json(heroic.join("store_cache/gog_library.json")));
    let title = |id: &str| library["games"].as_array()?.iter().find(|g| g["app_name"] == id)?["title"].as_str();
    let gog = installed["installed"].as_array().into_iter().flatten().filter(|g| is_wanted(g));
    let gog = gog.filter_map(|g| {
        let id = g["appName"].as_str()?;
        game(title(id), g["install_path"].as_str()?, "GOG", "gog", id)
    });
    epic.chain(gog).collect()
}

/// The game's own small Windows drive. Proton puts it one folder deeper than Wine.
fn prefix(heroic: &Path, id: &str) -> Option<PathBuf> {
    let settings = json(heroic.join(format!("GamesConfig/{id}.json")));
    let chosen = settings[id]["winePrefix"].as_str()?;
    let dir = chosen.strip_prefix("~/").map_or_else(|| PathBuf::from(chosen), |below| home().join(below));
    [dir.join("pfx"), dir].into_iter().find(|d| d.join("drive_c").is_dir())
}
