//! Backs up and restores a game's saves, and looks for a new version of this app.
use crate::core::anti_cheat_list::name_key;
use crate::core::{Game, Result, fetch};
use crate::strings::{t, tf};
use crate::system::files_below;
use crate::win;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// Where games keep their saves, collected by the Ludusavi project from PCGamingWiki. The whole list is fetched.
const SAVES_URL: &str = "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";

pub fn save_list(cache_file: &Path) -> Result<String> {
    let age = fs::metadata(cache_file).and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok());
    if age.is_none_or(|age| age > Duration::from_secs(7 * 24 * 3600)) {
        match crate::core::fetch_large(SAVES_URL) {
            Ok(text) => {
                cache_file.parent().map_or(Ok(()), fs::create_dir_all)?;
                fs::write(cache_file, text)?;
            }
            Err(e) if !cache_file.exists() => return Err(e),
            Err(_) => {} // offline: the older copy will do
        }
    }
    Ok(fs::read_to_string(cache_file)?)
}

/// The Windows save paths of a game, with placeholders. Reads only the parts of YAML that this one list uses.
pub fn save_patterns(list: &str, steam_id: &str, name: &str) -> Vec<String> {
    let mut by_name = Vec::new();
    let mut block: Vec<&str> = Vec::new();
    let mut title = "";
    let unquote = |s: &str| s.trim().trim_end_matches(':').trim_matches('"').replace("\\\"", "\"");
    let wanted = name_key(name);
    for line in list.lines().chain(["end:"]) {
        if line.starts_with(' ') {
            block.push(line);
            continue;
        }
        let is_steam_game = !steam_id.is_empty() && block.windows(2).any(|w| w[0] == "  steam:" && w[1].trim().strip_prefix("id: ") == Some(steam_id));
        if is_steam_game {
            return paths_of(&block);
        }
        if name_key(&unquote(title)) == wanted {
            by_name = paths_of(&block);
        }
        (title, block) = (line, Vec::new());
    }
    by_name
}

fn paths_of(block: &[&str]) -> Vec<String> {
    let mut found = Vec::new();
    let mut in_files = false;
    let mut path = String::new();
    let (mut is_save, mut systems, mut conditions) = (false, Vec::new(), 0);
    for line in block.iter().copied().chain(["  end:"]) {
        let indent = line.len() - line.trim_start().len();
        if indent <= 4 {
            let for_windows = conditions == 0 || systems.contains(&"windows") || systems.len() < conditions;
            if in_files && is_save && for_windows && !path.is_empty() {
                found.push(std::mem::take(&mut path));
            }
            (is_save, systems, conditions) = (false, Vec::new(), 0);
            path = if indent == 4 { line.trim().trim_end_matches(": {}").trim_end_matches(':').trim_matches('"').into() } else { String::new() };
        }
        if indent == 2 {
            in_files = line == "  files:";
        }
        let item = line.trim();
        is_save |= item == "- save";
        conditions += usize::from(indent == 8 && (item.starts_with("- os:") || item.starts_with("- store:")));
        if let Some((_, system)) = item.split_once("os: ") {
            systems.push(system);
        }
    }
    found
}

/// `*` and `?` as in file names, ignoring case.
pub fn matches(pattern: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match (p.first(), n.first()) {
            (None, None) => true,
            (Some('*'), _) => go(&p[1..], n) || (!n.is_empty() && go(p, &n[1..])),
            (Some('?'), Some(_)) => go(&p[1..], &n[1..]),
            (Some(a), Some(b)) => a == b && go(&p[1..], &n[1..]),
            _ => false,
        }
    }
    let chars = |s: &str| s.to_lowercase().chars().collect::<Vec<_>>();
    go(&chars(pattern), &chars(name))
}

pub struct Places {
    pub base: PathBuf,
    pub store_root: PathBuf,
    pub home: PathBuf,
    pub documents: PathBuf,
    pub steam_id: String,
}

impl Places {
    pub fn of(game: &Game) -> Self {
        let home = win::user_folder(game.prefix.as_deref()).unwrap_or_default();
        Places {
            base: game.root.clone(),
            store_root: if game.store == "Steam" { crate::stores::steam_dir().unwrap_or_default() } else { PathBuf::new() },
            documents: win::documents().filter(|_| cfg!(windows)).unwrap_or_else(|| home.join("Documents")),
            home,
            steam_id: game.steam_id.clone(),
        }
    }

    fn known(&self) -> [(&'static str, PathBuf); 9] {
        let app_data = |name| self.home.join("AppData").join(name);
        // Windows tells where these are; a game's own drive on Linux always has them in the same place.
        let shared = |name: &str, usual: PathBuf| std::env::var_os(name).map_or(usual, PathBuf::from);
        let drive = self.home.ancestors().nth(2).unwrap_or(Path::new(""));
        [
            ("<base>", self.base.clone()),
            ("<root>", self.store_root.clone()),
            ("<home>", self.home.clone()),
            ("<winDocuments>", self.documents.clone()),
            ("<winAppData>", app_data("Roaming")),
            ("<winLocalAppData>", app_data("Local")),
            ("<winLocalAppDataLow>", app_data("LocalLow")),
            ("<winProgramData>", shared("ProgramData", drive.join("ProgramData"))),
            ("<winPublic>", shared("PUBLIC", self.home.with_file_name("Public"))),
        ]
    }

    /// The existing files a pattern stands for. A pattern that would mean a whole system folder finds nothing.
    pub fn find(&self, pattern: &str) -> Vec<PathBuf> {
        let Some((start, rest)) = pattern.split_once('/') else { return Vec::new() };
        let Some((_, folder)) = self.known().into_iter().find(|(name, dir)| *name == start && dir.is_absolute()) else { return Vec::new() };
        let rest = rest.replace("<storeUserId>", "*").replace("<storeGameId>", &self.steam_id).replace("<osUserName>", "*");
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        let is_vague = parts.first().is_none_or(|p| p.starts_with('*')) || parts == ["AppData"];
        if is_vague || rest.contains(['<', ':', '\\']) || parts.contains(&"..") {
            return Vec::new();
        }
        let mut found = Vec::new();
        expand(&folder, &parts, &mut found);
        found
    }

    /// Restoring may only write where games keep saves.
    fn allows(&self, path: &Path) -> bool {
        self.known().iter().any(|(_, dir)| dir.is_absolute() && path.starts_with(dir) && path != dir)
    }
}

fn expand(dir: &Path, parts: &[&str], found: &mut Vec<PathBuf>) {
    let Some((part, rest)) = parts.split_first() else {
        match fs::metadata(dir) {
            Ok(meta) if meta.is_file() => found.push(dir.into()),
            Ok(_) => found.extend(files_below(dir).into_iter().map(|f| f.0)),
            Err(_) => {}
        }
        return;
    };
    if cfg!(windows) && !part.contains(['*', '?']) {
        return expand(&dir.join(part), rest, found);
    }
    if *part == "**" {
        expand(dir, rest, found);
    }
    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
        let is_dir = item.file_type().is_ok_and(|kind| kind.is_dir());
        if *part == "**" && is_dir {
            expand(&item.path(), parts, found);
        } else if *part != "**" && matches(part, &item.file_name().to_string_lossy()) {
            expand(&item.path(), rest, found);
        }
    }
}

pub fn save_files(places: &Places, patterns: &[String]) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = patterns.iter().flat_map(|p| places.find(p)).collect();
    files.sort();
    files.dedup();
    files
}

/// Not in the app's own folder, so removing the app never takes the saves with it.
pub fn backup_dir(documents: &Path, game: &str) -> PathBuf {
    let name: String = game.chars().map(|c| if c.is_alphanumeric() || " -_.()'".contains(c) { c } else { '_' }).collect();
    documents.join("OptiApp Saves").join(name.trim_matches(['.', ' ']))
}

/// Newest first.
pub fn backups(dir: &Path) -> Vec<String> {
    let names = fs::read_dir(dir).into_iter().flatten().flatten().filter(|d| d.path().is_dir()).map(|d| d.file_name().to_string_lossy().into_owned());
    let mut names: Vec<String> = names.filter(|n| !n.ends_with(".partial")).collect();
    names.sort_by(|a, b| b.cmp(a));
    names
}

/// Copies the files into a new folder named after the time, as "C\Users\…", so they can also be copied back by hand.
pub fn back_up(files: &[PathBuf], dir: &Path, time: &str) -> Result<()> {
    const LIMIT: u64 = 10 << 30;
    let size: u64 = files.iter().filter_map(|f| fs::metadata(f).ok()).map(|m| m.len()).sum();
    if size > LIMIT {
        return Err(t("Kayıtlar 10 GB'tan büyük görünüyor. Yanlış klasör bulunmuş olabilir, yedeklenmedi.").into());
    }
    let (temp, target) = (dir.join(format!("{time}.partial")), dir.join(time));
    if target.exists() {
        return Err(tf("Bu yedek zaten var: {0}", &[time]).into());
    }
    if temp.exists() {
        fs::remove_dir_all(&temp)?; // left by an interrupted backup in the same second
    }
    for file in files {
        let mut to = temp.clone();
        for part in file.components() {
            match part {
                Component::Prefix(p) => to.push(p.as_os_str().to_string_lossy().trim_end_matches(':')),
                Component::Normal(name) => to.push(name),
                _ => {}
            }
        }
        to.parent().map_or(Ok(()), fs::create_dir_all)?;
        fs::copy(file, to)?;
    }
    Ok(fs::rename(temp, target)?)
}

/// Where a file in a backup came from; the first folder is the drive on Windows.
fn place_of(saved: &Path) -> PathBuf {
    if !cfg!(windows) {
        return Path::new("/").join(saved);
    }
    let mut parts = saved.components();
    let drive = parts.next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    Path::new(&format!("{drive}:\\")).join(parts.as_path())
}

/// Copies a backup over the current saves. Files that are not in the backup stay.
pub fn restore(backup: &Path, places: &Places) -> Result<usize> {
    let mut plan = Vec::new();
    for (file, _) in files_below(backup) {
        let target = place_of(file.strip_prefix(backup)?);
        if !places.allows(&target) {
            return Err(tf("Geçersiz kayıt: {0}", &[&target.to_string_lossy()]).into());
        }
        plan.push((file, target));
    }
    for (file, target) in &plan {
        target.parent().map_or(Ok(()), fs::create_dir_all)?;
        let temp = crate::core::installer::with_suffix(target, ".optiapp-new");
        fs::copy(file, &temp)?;
        fs::rename(temp, target)?; // whole or not at all
    }
    Ok(plan.len())
}

/// The newest version of OptiApp itself when it is newer than this one.
pub fn new_app_version() -> Option<String> {
    let release: serde_json::Value = serde_json::from_str(&fetch("https://api.github.com/repos/neffiss/OptiApp/releases/latest").ok()?).ok()?;
    let version = release["tag_name"].as_str()?.strip_prefix('v')?;
    is_newer(version, env!("CARGO_PKG_VERSION")).then(|| version.into())
}

pub fn is_newer(version: &str, than: &str) -> bool {
    let numbers = |v: &str| v.split('.').map(|p| p.parse::<u32>().ok()).collect::<Option<Vec<_>>>();
    matches!((numbers(version), numbers(than)), (Some(a), Some(b)) if a > b)
}
