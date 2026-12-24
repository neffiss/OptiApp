//! Puts OptiApp's texture layer (layer/vram.rs) beside a game and reads what it saved there. Unreal Engine 5 games also get
//! smaller pools for shadows and geometry.
use crate::core::{Result, ini, installer};
use crate::crash::dirs_in;
use crate::strings::tf;
use crate::version;
use std::fs;
use std::path::{Path, PathBuf};

/// The layer chooses the limit while the game runs, from how full the memory is.
pub const SMART: u32 = 1;
/// The longest side a texture keeps, in pixels. 0: the layer is off.
pub const LIMITS: [u32; 6] = [0, SMART, 4096, 2048, 1024, 512];
/// The same file under three names: a game loads the one of the graphics system it uses.
const DLLS: [&str; 3] = ["d3d12.dll", "d3d11.dll", "vulkan-1.dll"];
const SETTING: &str = "OptiApp-VRAM.txt";
const REPORT: &str = "OptiApp-VRAM.log";
#[cfg(windows)]
pub const LAYER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/vram.dll"));
#[cfg(not(windows))]
pub const LAYER: &[u8] = &[]; // the page with its setting only exists on Windows

#[derive(Default, PartialEq, Debug)]
pub struct State {
    pub limit: u32,
    /// In the last session with this limit: megabytes saved at best, and textures made smaller.
    pub last: Option<(u64, u64)>,
}

fn is_ours(file: &Path) -> bool {
    version::original_file_name(file).is_some_and(|name| name == "OptiApp-VRAM.dll")
}

pub fn read(dir: &Path) -> State {
    if !DLLS.iter().any(|name| is_ours(&dir.join(name))) {
        return State::default();
    }
    let numbers = |file| fs::read_to_string(dir.join(file)).unwrap_or_default().split_whitespace().map_while(|n| n.parse().ok()).collect::<Vec<u64>>();
    let last = match numbers(REPORT)[..] {
        [saved, count] => Some((saved, count)),
        _ => None,
    };
    State { limit: numbers(SETTING).first().map_or(0, |n| *n as u32), last }
}

/// A file of another mod, or of the game itself, in the place of the layer.
pub fn blocked_by(dir: &Path) -> Option<&'static str> {
    DLLS.into_iter().find(|name| dir.join(name).exists() && !is_ours(&dir.join(name)))
}

pub fn set(dir: &Path, limit: u32) -> Result<()> {
    let dlls = DLLS.map(|name| dir.join(name));
    if limit == 0 {
        // The files that the game loads go first: when one is in use, the setting stays and it can be tried again.
        let ours = dlls.into_iter().filter(|dll| is_ours(dll));
        for file in ours.chain([SETTING, REPORT].map(|f| dir.join(f))).filter(|f| f.exists()) {
            fs::remove_file(file)?;
        }
        return Ok(());
    }
    if let Some(name) = blocked_by(dir) {
        return Err(tf("Oyunun klasöründeki {0} başka bir moda, OptiScaler'a ya da oyunun kendisine ait. OptiScaler'ınsa onu başka bir dosya adıyla kurup tekrar dene.", &[name]).into());
    }
    for dll in dlls.iter().filter(|dll| fs::read(dll).ok().as_deref() != Some(LAYER)) {
        let new = installer::with_suffix(dll, ".optiapp-new");
        let written = fs::write(&new, LAYER).and_then(|()| fs::rename(&new, dll));
        if written.is_err() {
            let _ = fs::remove_file(&new);
        }
        written?;
    }
    fs::write(dir.join(SETTING), limit.to_string())?;
    let _ = fs::remove_file(dir.join(REPORT)); // it was about the old limit
    Ok(())
}

const SECTION: &str = "[SystemSettings]";

/// Unreal reserves this much for shadows (4096 pages) and geometry (512 MB) at the start, used or not. These are a half and a quarter.
fn pool_lines(limit: u32) -> &'static [&'static str] {
    match limit {
        2048 => &["r.Shadow.Virtual.MaxPhysicalPages=2048", "r.Nanite.Streaming.StreamingPoolSize=256"],
        1024 | 512 => &["r.Shadow.Virtual.MaxPhysicalPages=1024", "r.Nanite.Streaming.StreamingPoolSize=128"],
        _ => &[], // many games already use fewer pages on low settings, so a smaller step could make them more
    }
}

/// How many shadow pages the game takes by itself on its shadow setting. A small pool on low settings must not grow to ours.
/// shortcut: read when OptiApp writes the lines, so a setting changed later in the game counts from the next time.
fn own_pages(settings: &str) -> u32 {
    let quality = settings.lines().find_map(|line| line.trim().strip_prefix("sg.ShadowQuality=")?.trim().parse().ok());
    match quality {
        Some(0 | 1) => 512,
        Some(2) => 2048,
        _ => 4096,
    }
}

fn is_pool_line(line: &str) -> bool {
    LIMITS.iter().any(|limit| pool_lines(*limit).contains(&line.trim()))
}

/// The settings files of an Unreal Engine 5 game in %LOCALAPPDATA%; they need not exist yet.
/// shortcut: finds nothing before the game's first start, which makes the folder; create it here if users trip over that.
fn engine_files(root: &Path, local: &Path) -> Vec<PathBuf> {
    let projects = dirs_in(root).into_iter().filter(|p| p.join("Binaries").is_dir() && !p.ends_with("Engine"));
    let configs = projects.filter_map(|p| Some(local.join(p.file_name()?).join("Saved").join("Config")));
    let is_ue5 = |dir: &PathBuf| dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with("Windows") && n != "WindowsNoEditor"); // that is Unreal Engine 4
    configs.flat_map(|c| dirs_in(&c)).filter(is_ue5).map(|dir| dir.join("Engine.ini")).collect()
}

pub fn has_small_pools(root: &Path, local: &Path) -> bool {
    engine_files(root, local).iter().any(|f| fs::read_to_string(f).is_ok_and(|text| text.lines().any(is_pool_line)))
}

pub fn set_pools(root: &Path, local: &Path, limit: u32) -> Result<()> {
    for file in engine_files(root, local) {
        let failed = |e: &dyn std::fmt::Display| tf("Unreal'ın ayar dosyası değiştirilemedi: {0} ({1})", &[&file.to_string_lossy(), &e.to_string()]);
        let old = if file.exists() { fs::read_to_string(&file).map_err(|e| failed(&e))? } else { String::new() };
        let settings = fs::read_to_string(file.with_file_name("GameUserSettings.ini")).unwrap_or_default(); // the game may not have written it yet
        let new = with_pools(&old, limit, own_pages(&settings));
        if new.is_empty() && !old.is_empty() {
            fs::remove_file(&file).map_err(|e| failed(&e))?;
        } else if new != old {
            ini::save(&file, new.as_bytes()).map_err(|e| failed(&e))?;
        }
    }
    Ok(())
}

/// Replaces our own lines and leaves a value that the player chose alone.
fn with_pools(old: &str, limit: u32, own_pages: u32) -> String {
    let mut lines: Vec<&str> = old.split_inclusive('\n').collect();
    while let Some(i) = lines.iter().position(|line| is_pool_line(line)) {
        lines.remove(i);
        let is_empty = lines.get(i).is_none_or(|next| next.starts_with('['));
        if i > 0 && lines[i - 1].trim() == SECTION && is_empty {
            lines.remove(i - 1);
        }
    }
    let mut new = lines.concat();
    let key = |line: &str| line.split('=').next().unwrap_or_default().trim().to_lowercase();
    let is_smaller = |line: &str| line.strip_prefix("r.Shadow.Virtual.MaxPhysicalPages=").is_none_or(|pages| pages.parse().is_ok_and(|pages: u32| pages < own_pages));
    let missing: Vec<&str> = pool_lines(limit).iter().copied().filter(|line| is_smaller(line) && !new.lines().any(|l| key(l) == key(line))).collect();
    if !missing.is_empty() {
        if !new.is_empty() && !new.ends_with('\n') {
            new += "\r\n";
        }
        new += &format!("{SECTION}\r\n{}\r\n", missing.join("\r\n"));
    }
    new
}
