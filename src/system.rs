//! Looks for things on this PC that cost performance or keep games from starting. Only reads, except for `clean_shader_cache`.
use crate::core::Game;
use crate::setup::Card;
#[cfg(windows)]
use crate::setup::Vendor;
use crate::strings::{t, tf};
use crate::win;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
#[cfg(windows)]
use winreg::{RegKey, enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE}};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Level {
    Good,
    Info,
    Problem,
}

#[derive(Clone)]
pub struct Check {
    pub level: Level,
    pub title: String,
    pub text: String,
    /// What the button says and the address it opens: a page of Windows Settings or an official website.
    pub link: Option<(&'static str, &'static str)>,
}

fn check(level: Level, title: impl Into<String>, text: impl Into<String>, link: Option<(&'static str, &'static str)>) -> Check {
    Check { level, title: title.into(), text: text.into(), link }
}

/// Days since 1970 for a date (Howard Hinnant's algorithm).
pub fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// NVIDIA's own number is hidden in the last five digits of Windows' version: 32.0.16.2147 is 621.47.
pub fn driver_name(version: &str, is_nvidia: bool) -> String {
    let digits: String = version.chars().filter(char::is_ascii_digit).collect();
    match digits.len().checked_sub(5) {
        Some(start) if is_nvidia => format!("{}.{}", &digits[start..start + 3], &digits[start + 3..]),
        _ => version.into(),
    }
}

/// Registry dates look like "11-28-2026".
pub fn driver_age(date: &str, today: i64) -> Option<i64> {
    let parts: Vec<i64> = date.split('-').filter_map(|p| p.parse().ok()).collect();
    let [month, day, year] = parts[..] else { return None };
    Some(today - days(year, month, day))
}

/// The card in use with the most memory, which is the one that games run on.
#[cfg(windows)]
pub fn card() -> Option<Card> {
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let read = |key: String| {
        let key = machine.open_subkey(key).ok()?;
        let id = key.get_value::<String, _>("MatchingDeviceId").ok()?.to_lowercase();
        let vendors = [("ven_10de", Vendor::Nvidia), ("ven_1002", Vendor::Amd), ("ven_8086", Vendor::Intel)];
        let vendor = vendors.into_iter().find(|(code, _)| id.contains(code))?.1;
        let bytes = key.get_value::<u64, _>("HardwareInformation.qwMemorySize").unwrap_or(0);
        Some(Card { name: key.get_value("DriverDesc").unwrap_or_default(), vendor, memory: (bytes + (1 << 29)) >> 30 })
    };
    win::card_keys().into_iter().filter_map(read).max_by_key(|card| card.memory)
}

#[cfg(not(windows))]
pub fn card() -> Option<Card> {
    None // the button for it only exists on Windows
}

#[cfg(windows)]
fn graphics(checks: &mut Vec<Check>) {
    const CARDS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(cards) = machine.open_subkey(CARDS) else { return };
    let mut has_nvidia = false;
    for card in cards.enum_keys().flatten().filter_map(|k| cards.open_subkey(k).ok()) {
        let text = |name: &str| card.get_value::<String, _>(name).unwrap_or_default();
        let id = text("MatchingDeviceId").to_lowercase();
        let page = match id {
            _ if id.contains("ven_10de") => "https://www.nvidia.com/drivers",
            _ if id.contains("ven_1002") => "https://www.amd.com/support",
            _ if id.contains("ven_8086") => "https://www.intel.com/content/www/us/en/download-center/home.html",
            _ => continue, // virtual screens and Windows' basic driver
        };
        let is_nvidia = id.contains("ven_10de");
        has_nvidia |= is_nvidia;
        let memory = card.get_value::<u64, _>("HardwareInformation.qwMemorySize").unwrap_or(0) >> 30;
        let name = if memory > 0 { format!("{} ({memory} GB)", text("DriverDesc")) } else { text("DriverDesc") };
        let version = driver_name(&text("DriverVersion"), is_nvidia);
        let age = driver_age(&text("DriverDate"), now() as i64 / 86400).unwrap_or(0);
        checks.push(if age > 180 {
            let text = tf("Sürücü {0}, {1} günlük. Yeni oyunlar için güncellemeni öneririm.", &[&version, &age.to_string()]);
            check(Level::Problem, name, text, Some(("Sürücü sayfasını aç", page)))
        } else {
            check(Level::Good, name, tf("Sürücü {0}, güncel sayılır.", &[&version]), None)
        });
    }
    let scheduling = machine.open_subkey(r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers").and_then(|k| k.get_value::<u32, _>("HwSchMode"));
    let title = t("Donanım hızlandırmalı GPU zamanlaması");
    checks.push(match scheduling {
        Ok(2) => check(Level::Good, title, t("Açık. DLSS FG için gerekiyor."), None),
        _ if has_nvidia => {
            let link = Some(("Grafik ayarlarını aç", "ms-settings:display-advancedgraphics"));
            check(Level::Problem, title, t("Kapalı. Oyunların kendi DLSS FG seçeneği bunu istiyor. Açtıktan sonra bilgisayarı yeniden başlat."), link)
        }
        _ => check(Level::Info, title, t("Kapalı. Sorun değil, yalnızca bazı FG türleri için gerekiyor."), None),
    });
}

fn screens(checks: &mut Vec<Check>) {
    for screen in win::screens() {
        let title = tf("Monitör: {0}x{1}", &[&screen.width.to_string(), &screen.height.to_string()]);
        let best = screen.rates.iter().max().copied().unwrap_or(screen.rate);
        // 143 beside 144 is only rounding.
        checks.push(if best > screen.rate + 1 {
            let text = tf("{0} Hz'de çalışıyor ama {1} Hz destekliyor. Fazlasını göremiyorsun.", &[&screen.rate.to_string(), &best.to_string()]);
            check(Level::Problem, title, text, Some(("Ekran ayarlarını aç", "ms-settings:display-advanced")))
        } else {
            check(Level::Good, title, tf("{0} Hz, desteklediği en yüksek hız.", &[&screen.rate.to_string()]), None)
        });
    }
}

#[cfg(windows)]
fn windows(checks: &mut Vec<Check>) {
    let game_mode = RegKey::predef(HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\GameBar").and_then(|k| k.get_value::<u32, _>("AutoGameModeEnabled"));
    let title = t("Oyun Modu");
    checks.push(match game_mode {
        Ok(0) => check(Level::Problem, title, t("Kapalı. Açıkken Windows, oyun sırasında güncelleme gibi işleri erteler."), Some(("Oyun Modu ayarını aç", "ms-settings:gaming-gamemode"))),
        _ => check(Level::Good, title, t("Açık."), None),
    });
}

fn memory(checks: &mut Vec<Check>) {
    let memory = win::memory_gb();
    let title = tf("Bellek: {0} GB", &[&memory.to_string()]);
    checks.push(match memory {
        ..15 => check(Level::Problem, title, t("Yeni oyunların çoğu 16 GB istiyor. Az bellek takılmalara yol açabilir."), None),
        _ => check(Level::Good, title, t("Oyunlar için yeterli."), None),
    });
}

#[cfg(windows)]
fn components(checks: &mut Vec<Check>) {
    let has_runtime = |path: &str| RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(path).and_then(|k| k.get_value::<u32, _>("Installed")).is_ok_and(|v| v == 1);
    let runtimes = [(r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\X64", "x64"), (r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\X86", "x86")];
    let missing: Vec<&str> = runtimes.iter().filter(|(path, _)| !has_runtime(path)).map(|(_, name)| *name).collect();
    let page = "https://learn.microsoft.com/cpp/windows/latest-supported-vc-redist";
    checks.push(if missing.is_empty() {
        check(Level::Good, "Visual C++", t("Kurulu."), None)
    } else {
        let text = tf("Eksik: {0}. \"VCRUNTIME140.dll bulunamadı\" hatasının nedeni budur.", &[&missing.join(", ")]);
        check(Level::Problem, "Visual C++", text, Some(("Microsoft'un sayfasını aç", page)))
    });
    let system = win::system_dir();
    let has_directx = [system.clone(), system.with_file_name("SysWOW64")].iter().all(|dir| dir.join("d3dx9_43.dll").exists());
    checks.push(if has_directx {
        check(Level::Good, t("Eski DirectX dosyaları"), t("Kurulu."), None)
    } else {
        let text = t("Eksik. Yalnızca eski oyunlar ister; \"d3dx9_43.dll bulunamadı\" hatası alırsan kur.");
        check(Level::Info, t("Eski DirectX dosyaları"), text, Some(("Microsoft'un sayfasını aç", "https://www.microsoft.com/download/details.aspx?id=35")))
    });
}

pub fn size_text(bytes: u64) -> String {
    match bytes {
        0x4000_0000.. => format!("{:.1} GB", bytes as f64 / f64::from(1 << 30)),
        _ => format!("{} MB", bytes >> 20),
    }
}

fn disks(checks: &mut Vec<Check>, games: &[Game]) {
    let mut drives: BTreeMap<PathBuf, Vec<&str>> = BTreeMap::new();
    for game in games {
        drives.entry(win::drive_of(&game.root)).or_default().push(&game.name);
    }
    for (drive, on_it) in drives {
        let Some((free, total)) = win::disk_space(&drive) else { continue };
        let title = tf("Disk {0}", &[drive.to_string_lossy().trim_end_matches('\\')]);
        let room = tf("{0} boş, toplam {1}.", &[&size_text(free), &size_text(total)]);
        checks.push(if win::is_hard_disk(&drive) == Some(true) {
            let names = on_it.iter().take(5).copied().collect::<Vec<_>>().join(", ");
            check(Level::Problem, title, format!("{room} {}", tf("Bu yavaş bir sabit disk (HDD). SSD'ye taşırsan şu oyunlar daha hızlı yüklenir: {0}", &[&names])), None)
        } else if free < 20 << 30 {
            check(Level::Problem, title, format!("{room} {}", t("Yer azaldı. Güncellemeler ve shader önbelleği için en az 20 GB boş bırak.")), cfg!(windows).then_some(("Depolama ayarlarını aç", "ms-settings:storagesense")))
        } else {
            check(Level::Good, title, room, None)
        });
    }
}

/// Everything at once, problems first.
pub fn check_all(games: &[Game]) -> Vec<Check> {
    let mut checks = Vec::new();
    #[cfg(windows)]
    {
        graphics(&mut checks);
        screens(&mut checks);
        windows(&mut checks);
        components(&mut checks);
    }
    memory(&mut checks);
    disks(&mut checks, games);
    checks.sort_by_key(|c| c.level != Level::Problem);
    checks
}

/// Only folders where the system and the graphics drivers keep compiled shaders; they fill them again on their own.
fn shader_dirs() -> Vec<PathBuf> {
    let Some(user) = win::user_folder(None).filter(|p| cfg!(windows) && p.is_absolute()) else {
        let cache = std::env::var_os("XDG_CACHE_HOME").or_else(|| Some(Path::new(&std::env::var_os("HOME")?).join(".cache").into())).map(PathBuf::from);
        let dirs = ["mesa_shader_cache", "mesa_shader_cache_db", "nvidia/GLCache"];
        return cache.filter(|c| c.is_absolute()).into_iter().flat_map(|c| dirs.map(|d| c.join(d))).collect();
    };
    let local = user.join("AppData").join("Local");
    let mut dirs: Vec<PathBuf> = [r"NVIDIA\DXCache", r"NVIDIA\GLCache", "D3DSCache", r"AMD\DxCache", r"AMD\DxcCache", r"AMD\VkCache", r"Intel\ShaderCache"].iter().map(|d| local.join(d)).collect();
    dirs.extend(local.parent().map(|p| p.join(r"LocalLow\NVIDIA\PerDriverVersion\DXCache")));
    dirs
}

/// All files below a folder with their size, without following links.
pub fn files_below(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut found = Vec::new();
    for item in fs::read_dir(dir).into_iter().flatten().flatten() {
        match item.file_type() {
            Ok(kind) if kind.is_dir() => found.extend(files_below(&item.path())),
            Ok(kind) if kind.is_file() => found.push((item.path(), item.metadata().map_or(0, |m| m.len()))),
            _ => {}
        }
    }
    found
}

pub fn shader_cache_size() -> u64 {
    shader_dirs().iter().flat_map(|d| files_below(d)).map(|f| f.1).sum()
}

/// Returns how many bytes were freed. Files in use by a running program stay.
pub fn clean_shader_cache() -> u64 {
    let files = shader_dirs().into_iter().flat_map(|d| files_below(&d));
    files.filter(|(file, _)| fs::remove_file(file).is_ok()).map(|(_, size)| size).sum()
}
