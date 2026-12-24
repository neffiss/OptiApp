//! What changes while a game runs (power plan, refresh rate, HDR), which graphics card it uses, and how fast it runs.
use crate::core::installer::{self, hash};
use crate::core::{Error, Game, Result, download, fetch, lower};
use crate::strings::t;
use crate::win;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::thread;
use std::time::Duration;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Profile {
    pub power: bool,
    pub hdr: bool,
    pub rate: u32, // 0: leave as it is
}

/// One line per game: program, power, HDR and refresh rate, separated by tabs.
pub fn load_profile(file: &Path, exe: &Path) -> Profile {
    let text = fs::read_to_string(file).unwrap_or_default();
    let read = |line: &str| {
        let mut parts = line.split('\t');
        (parts.next()?.to_lowercase() == lower(exe)).then_some(())?;
        Some(Profile { power: parts.next()? == "1", hdr: parts.next()? == "1", rate: parts.next()?.parse().ok()? })
    };
    text.lines().find_map(read).unwrap_or_default()
}

pub fn save_profile(file: &Path, exe: &Path, profile: Profile) -> Result<()> {
    let old = fs::read_to_string(file).unwrap_or_default();
    let other = |line: &&str| line.split('\t').next().is_some_and(|p| p.to_lowercase() != lower(exe));
    let mut text: String = old.lines().filter(other).map(|l| format!("{l}\r\n")).collect();
    if profile != Profile::default() {
        text += &format!("{}\t{}\t{}\t{}\r\n", exe.display(), u8::from(profile.power), u8::from(profile.hdr), profile.rate);
    }
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    Ok(fs::write(file, text)?)
}

/// What has to be put back after the game. Kept in a file, so it also happens after a crash or a power cut.
pub fn undo(file: &Path) -> Result<()> {
    let Ok(text) = fs::read_to_string(file) else { return Ok(()) };
    let mut result = Ok(());
    for line in text.lines() {
        match line.split_once('=') {
            Some(("power", plan)) => {
                u128::from_str_radix(plan, 16).ok().map(win::set_power_plan);
            }
            Some(("hdr", _)) => {
                win::set_hdr(false);
            }
            Some(("rate", _)) => win::reset_refresh_rate(),
            Some(("optiscaler", dir)) => result = installer::put_back(Path::new(dir)).inspect_err(|_| {
                let _ = fs::write(file, line); // tried again at the next start
            }),
            _ => {}
        }
    }
    if result.is_ok() {
        let _ = fs::remove_file(file);
    }
    result
}

pub fn running(root: &Path) -> Vec<(u32, PathBuf)> {
    let root = PathBuf::from(lower(root));
    win::processes().into_iter().filter(|(_, path)| Path::new(&lower(path)).starts_with(&root)).collect()
}

/// Applies the profile, starts the game, waits until it ends and puts everything back. `without`: OptiScaler is off meanwhile.
pub fn play(game: &Game, profile: Profile, without: bool, undo_file: &Path, started: &dyn Fn()) -> Result<()> {
    let start = || {
        if !cfg!(windows) && game.launch.is_empty() {
            return Err(std::io::Error::other(t("Bu oyunu kendi başlatıcısından aç."))); // Linux cannot start an .exe by itself
        }
        let target = if game.launch.is_empty() { game.exe.to_string_lossy().into_owned() } else { game.launch.clone() };
        win::open(&target, game.dir())
    };
    undo(undo_file)?; // left over when an earlier game's files were still in use
    if profile == Profile::default() && !without {
        start()?;
        started();
        return Ok(());
    }
    let plan = win::power_plan().filter(|p| profile.power && *p != win::HIGH_PERFORMANCE);
    let mut text = if without { format!("optiscaler={}\n", game.dir().display()) } else { String::new() };
    text += &plan.map(|p| format!("power={p:032x}\n")).unwrap_or_default();
    text += if profile.rate > 0 { "rate=1\n" } else { "" };
    fs::write(undo_file, &text)?; // before the first change
    if without && let Err(e) = installer::set_aside(game.dir()) {
        undo(undo_file)?;
        return Err(e);
    }
    if plan.is_some() {
        win::set_power_plan(win::HIGH_PERFORMANCE);
    }
    if profile.rate > 0 {
        win::set_refresh_rate(profile.rate);
    }
    if profile.hdr && win::set_hdr(true) > 0 {
        fs::write(undo_file, text + "hdr=1\n")?;
    }
    let result = start();
    if result.is_ok() {
        started();
        wait_for_end(&game.root);
    }
    undo(undo_file)?;
    Ok(result?)
}

fn wait_for_end(root: &Path) {
    const STEP: Duration = Duration::from_secs(2);
    // A store may first update the game or ask something.
    let has_started = (0..90).any(|_| {
        thread::sleep(STEP);
        !running(root).is_empty()
    });
    let mut gone = if has_started { 0 } else { 5 };
    while gone < 5 {
        thread::sleep(STEP); // a launcher may end a moment before the game itself appears
        gone = if running(root).is_empty() { gone + 1 } else { 0 };
    }
}

// ---- Graphics card choice, the same setting as in Windows' own graphics settings ----

/// 0: Windows decides, 1: power saving, 2: high performance.
pub fn gpu_choice(exe: &Path) -> usize {
    let value = win::gpu_setting(exe);
    let choice = value.split(';').find_map(|p| p.strip_prefix("GpuPreference="));
    choice.and_then(|c| c.parse().ok()).filter(|c| *c <= 2).unwrap_or(0)
}

/// Changes only the choice; Windows keeps other settings of the same game in the same text.
pub fn with_gpu_choice(value: &str, choice: usize) -> String {
    let mut parts: Vec<String> = value.split(';').filter(|p| !p.is_empty() && !p.starts_with("GpuPreference=")).map(String::from).collect();
    if choice > 0 {
        parts.push(format!("GpuPreference={choice}"));
    }
    parts.iter().map(|p| format!("{p};")).collect()
}

pub fn set_gpu_choice(exe: &Path, choice: usize) -> Result<()> {
    Ok(win::set_gpu_setting(exe, &with_gpu_choice(&win::gpu_setting(exe), choice))?)
}

// ---- FPS measurement with Intel's PresentMon ----

#[derive(Clone, PartialEq, Debug)]
pub struct Measurement {
    pub time: String,
    pub average: f64,
    /// 99 of 100 frames were at least this fast.
    pub low: f64,
    /// The OptiScaler settings at that time as a sharing code, or "" without OptiScaler.
    pub code: String,
    /// The most video memory the game used, in megabytes. 0: not measured.
    pub vram: u64,
}

pub fn load_measurements(file: &Path, exe: &Path) -> Vec<Measurement> {
    let read = |line: &str| {
        let mut parts = line.split('\t');
        (parts.next()?.to_lowercase() == lower(exe)).then_some(())?;
        Some(Measurement { time: parts.next()?.into(), average: parts.next()?.parse().ok()?, low: parts.next()?.parse().ok()?, code: parts.next()?.into(), vram: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0) })
    };
    let mut found: Vec<Measurement> = fs::read_to_string(file).unwrap_or_default().lines().filter_map(read).collect();
    found.reverse(); // newest first
    found
}

pub fn save_measurement(file: &Path, exe: &Path, m: &Measurement) -> Result<()> {
    use std::io::Write;
    file.parent().map_or(Ok(()), fs::create_dir_all)?;
    let mut file = fs::File::options().create(true).append(true).open(file)?;
    Ok(write!(file, "{}\t{}\t{:.1}\t{:.1}\t{}\t{}\r\n", exe.display(), m.time, m.average, m.low, m.code, m.vram)?)
}

/// Average FPS and 1% low from PresentMon's table. Uses what reached the screen, so generated frames count too.
pub fn parse_frames(csv: &str) -> Option<(f64, f64)> {
    let mut lines = csv.lines();
    let columns: Vec<&str> = lines.next()?.split(',').collect();
    let mut rows: Vec<Vec<&str>> = lines.map(|l| l.split(',').collect()).collect();
    // Frame generation can add a second chain of images; only the busiest one is what the player sees.
    if let Some(chain) = columns.iter().position(|c| *c == "SwapChainAddress") {
        let mut counts = std::collections::HashMap::new();
        rows.iter().filter_map(|r| r.get(chain)).for_each(|c| *counts.entry(*c).or_insert(0) += 1);
        let busiest = counts.into_iter().max_by_key(|(_, n)| *n).map(|(c, _)| c);
        rows.retain(|r| r.get(chain).copied() == busiest);
    }
    let column = |names: &[&str]| -> Vec<f64> {
        let Some(i) = columns.iter().position(|c| names.contains(c)) else { return Vec::new() };
        rows.iter().filter_map(|r| r.get(i)?.parse::<f64>().ok()).filter(|ms| *ms > 0.0 && ms.is_finite()).collect()
    };
    let mut times = column(&["MsBetweenDisplayChange"]);
    if times.len() < rows.len() / 2 {
        times = column(&["MsBetweenPresents"]);
    }
    if times.len() < 100 {
        return None;
    }
    times.sort_by(f64::total_cmp);
    let average = times.len() as f64 * 1000.0 / times.iter().sum::<f64>();
    let slow = times[times.len() * 99 / 100];
    Some((average, 1000.0 / slow))
}

/// The address and hash of the console version of PresentMon in a release.
pub fn present_mon_asset(json: &str) -> Option<(String, String)> {
    let release: serde_json::Value = serde_json::from_str(json).ok()?;
    let is_console = |n: &str| n.starts_with("PresentMon-") && n.ends_with("-x64.exe");
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"].as_str().is_some_and(is_console))?;
    let (url, hash) = (asset["browser_download_url"].as_str()?, asset["digest"].as_str()?.strip_prefix("sha256:")?);
    url.starts_with("https://github.com/GameTechDev/PresentMon/").then(|| (url.into(), hash.into()))
}

pub const SECONDS: u32 = 60;

/// Measures the running game for a minute: average FPS, 1% low and megabytes of video memory. None when the user refused the administrator question.
pub fn measure(game: &Game, dir: &Path, progress: &dyn Fn(f32), started: &dyn Fn()) -> Result<Option<(f64, f64, u64)>> {
    let processes = running(&game.root);
    let main = processes.iter().find(|(_, path)| lower(path) == lower(&game.exe)).or(processes.first());
    let &(id, _) = main.ok_or(t("Önce oyunu başlat, sonra buraya dönüp ölçümü başlat."))?;
    fs::create_dir_all(dir)?;
    let tool = dir.join("PresentMon.exe");
    let release = fetch("https://api.github.com/repos/GameTechDev/PresentMon/releases/latest");
    let (url, expected) = present_mon_asset(&release?).ok_or(t("İndirme adresi ya da SHA-256 özeti doğrulanamadı."))?;
    if !tool.exists() || hash(&tool)? != expected {
        download(&url, &tool, progress)?;
    }
    // Checked on every run: it is about to run as administrator.
    if hash(&tool)? != expected || !win::is_signed(&tool) {
        fs::remove_file(&tool)?;
        return Err(t("İndirilen dosyanın SHA-256 özeti tutmuyor.").into());
    }
    let table = dir.join("frames.csv");
    if table.exists() {
        fs::remove_file(&table)?;
    }
    started();
    let arguments = format!(
        "--process_id {id} --output_file \"{}\" --delay 5 --timed {SECONDS} --terminate_after_timed --terminate_on_proc_exit --session_name OptiApp --stop_existing_session --no_console_stats",
        table.display()
    );
    let (is_done, peak) = (AtomicBool::new(false), AtomicU64::new(0));
    let answer = thread::scope(|scope| {
        scope.spawn(|| {
            while !is_done.load(Relaxed) {
                peak.fetch_max(win::video_memory(id), Relaxed);
                thread::park_timeout(Duration::from_secs(3));
            }
        });
        let answer = win::run_as_admin(&tool, &arguments);
        is_done.store(true, Relaxed);
        answer
    });
    if answer?.is_none() {
        return Ok(None);
    }
    let not_measured = || -> Error { t("Oyundan yeterli kare gelmedi. Ölçüm sürerken oyuna geri dön ve oynamaya devam et.").into() };
    let text = fs::read_to_string(&table).map_err(|_| not_measured())?;
    let _ = fs::remove_file(&table);
    let (average, low) = parse_frames(&text).ok_or_else(not_measured)?;
    Ok(Some((average, low, peak.into_inner() >> 20)))
}

/// "+38%" from the older to the newer value.
pub fn change(old: f64, new: f64) -> String {
    format!("{:+.0}%", (new / old - 1.0) * 100.0)
}
