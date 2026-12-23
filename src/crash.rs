//! Finds a game's crash reports and explains them. Sources: Windows' event log, and what Unreal and Unity games write themselves.
use crate::core::{Game, Result, lower, package};
use crate::strings::{t, tf};
use crate::system::{days, now};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::UNIX_EPOCH;

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Crash {
    pub time: u64,
    pub module: String,
    pub code: String,
    pub path: String,
    /// The game's own words.
    pub message: String,
    /// Files that were running, the innermost first, without ".dll".
    pub stack: Vec<String>,
    pub driver_reset: bool,
    pub low_memory: bool,
}

const MONTH: u64 = 30 * 24 * 3600;
/// Records this close together belong to the same crash.
const SAME: u64 = 180;

/// Crashes of the last 30 days, newest first.
pub fn find(game: &Game) -> Result<Vec<Crash>> {
    let mut found = parse_crashes(&events("Application", "Provider[@Name='Application Error']")?, &game.root);
    let system = "((Provider[@Name='Display'] and EventID=4101) or (Provider[@Name='nvlddmkm'] and (EventID=13 or EventID=14 or EventID=153)) or (Provider[@Name='Microsoft-Windows-Resource-Exhaustion-Detector'] and EventID=2004))";
    let system = events("System", system).unwrap_or_default(); // only adds hints
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_default();
    found.extend(unreal_reports(&game.root, &local));
    found.extend(unity_reports(&game.root, &std::env::temp_dir()));
    found.retain(|c| c.time + MONTH > now());
    let mut found = merge(found);
    add_hints(&mut found, &system);
    Ok(found)
}

fn events(log: &str, which: &str) -> Result<String> {
    const NO_WINDOW: u32 = 0x0800_0000;
    let query = format!("/q:*[System[{which} and TimeCreated[timediff(@SystemTime) <= {}]]]", MONTH * 1000);
    let output = Command::new(package::system_dir().join("wevtutil.exe")).args(["qe", log, &query, "/f:xml", "/rd:true", "/c:300"]).creation_flags(NO_WINDOW).output()?;
    if !output.status.success() {
        return Err(tf("Windows kayıtları okunamadı: {0}", &[String::from_utf8_lossy(&output.stderr).trim()]).into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn between(text: &str, start: &str, end: &str) -> Option<String> {
    let rest = &text[text.find(start)? + start.len()..];
    let mut value = rest[..rest.find(end)?].to_string();
    for (code, character) in [("&apos;", "'"), ("&quot;", "\""), ("&lt;", "<"), ("&gt;", ">"), ("&amp;", "&")] {
        value = value.replace(code, character);
    }
    Some(value)
}

/// Seconds since 1970 of "2026-12-23T16:10:58.78Z".
fn event_time(event: &str) -> Option<u64> {
    let text = between(event, "SystemTime='", "'")?;
    let n: Vec<i64> = text.get(..19)?.split(['-', 'T', ':']).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [year, month, day, hour, minute, second] = n[..] else { return None };
    u64::try_from(days(year, month, day) * 86400 + hour * 3600 + minute * 60 + second).ok()
}

pub fn parse_crashes(xml: &str, root: &Path) -> Vec<Crash> {
    let root = format!("{}\\", lower(root).trim_end_matches('\\'));
    let read = |event: &str| {
        let data = |name: &str| between(event, &format!("<Data Name='{name}'>"), "</Data>");
        let crash = Crash { time: event_time(event)?, module: data("ModuleName")?, code: data("ExceptionCode")?.to_lowercase(), path: data("ModulePath").unwrap_or_default(), ..Crash::default() };
        data("AppPath")?.to_lowercase().starts_with(&root).then_some(crash)
    };
    xml.split("<Event ").skip(1).filter_map(read).collect()
}

pub fn add_hints(crashes: &mut [Crash], system_xml: &str) {
    for event in system_xml.split("<Event ").skip(1) {
        let Some(time) = event_time(event) else { continue };
        let is_memory = event.contains("Resource-Exhaustion");
        for crash in crashes.iter_mut().filter(|c| c.time.abs_diff(time) <= SAME) {
            *(if is_memory { &mut crash.low_memory } else { &mut crash.driver_reset }) = true;
        }
    }
}

fn dirs_in(dir: &Path) -> Vec<PathBuf> {
    let items = fs::read_dir(dir).into_iter().flatten().flatten();
    items.filter(|i| i.file_type().is_ok_and(|t| t.is_dir())).map(|i| i.path()).collect()
}

fn written(file: &Path) -> u64 {
    let time = fs::metadata(file).and_then(|m| m.modified()).ok();
    time.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// Unreal keeps reports beside the game or in %LOCALAPPDATA%, in a folder with the project's name.
pub fn unreal_reports(root: &Path, local: &Path) -> Vec<Crash> {
    let mut found = Vec::new();
    for project in dirs_in(root) {
        let Some(name) = project.file_name() else { continue };
        for report in [project.clone(), local.join(name)].iter().flat_map(|p| dirs_in(&p.join(r"Saved\Crashes"))) {
            let file = report.join("CrashContext.runtime-xml");
            let Ok(text) = fs::read(&file) else { continue };
            let text = String::from_utf8_lossy(&text);
            // Two games can share a project name such as "Game".
            let exe = between(&text, "<ExecutableName>", "</").unwrap_or_default();
            let is_ours = dirs_in(&project.join("Binaries")).iter().any(|d| d.join(format!("{exe}.exe")).exists());
            if is_ours {
                found.extend(parse_unreal(&text, written(&file)));
            }
        }
    }
    found
}

pub fn parse_unreal(xml: &str, time: u64) -> Option<Crash> {
    let value = |name: &str| between(xml, &format!("<{name}>"), &format!("</{name}>")).unwrap_or_default();
    if value("IsEnsure") == "true" {
        return None; // only a note, the game went on
    }
    let stack = Some(value("PCallStack")).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| value("CallStack"));
    let mut stack: Vec<String> = stack.lines().filter_map(|l| Some(l.split_whitespace().next()?.to_lowercase())).map(|m| m.trim_end_matches(".dll").to_string()).collect();
    stack.dedup();
    let message = value("ErrorMessage").lines().map(str::trim).filter(|l| !l.is_empty()).take(3).collect::<Vec<_>>().join(" ");
    let low_memory = value("MemoryStats.bIsOOM") == "1";
    let is_hang = value("CrashType") == "Hang" && !message.to_lowercase().contains("hang");
    let message = if is_hang { format!("Hang: {message}") } else { message };
    Some(Crash { time, message, stack, low_memory, ..Crash::default() })
}

/// Unity writes %TEMP%\company\product\Crashes\Crash_…\error.log.
pub fn unity_reports(root: &Path, temp: &Path) -> Vec<Crash> {
    let mut found = Vec::new();
    for data in dirs_in(root) {
        let Ok(info) = fs::read_to_string(data.join("app.info")) else { continue };
        let mut lines = info.lines().map(str::trim).filter(|l| !l.is_empty());
        let (Some(company), Some(product)) = (lines.next(), lines.next()) else { continue };
        for report in dirs_in(&temp.join(company).join(product).join("Crashes")) {
            let file = report.join("error.log");
            let Ok(text) = fs::read(&file) else { continue };
            found.push(parse_unity(&String::from_utf8_lossy(&text), written(&file)));
        }
    }
    found
}

pub fn parse_unity(text: &str, time: u64) -> Crash {
    let message = text.lines().find(|l| l.contains(" caused a")).unwrap_or_default().trim().to_string();
    let module = between(text, "in module ", " at").filter(|m| m.len() < 100).unwrap_or_default();
    let code = between(&message, "(0x", ")").unwrap_or_default().to_lowercase();
    Crash { time, message, module, code, ..Crash::default() }
}

/// Windows and the game often both report the same crash.
pub fn merge(mut crashes: Vec<Crash>) -> Vec<Crash> {
    crashes.sort_by_key(|c| std::cmp::Reverse(c.time));
    let mut merged: Vec<Crash> = Vec::new();
    let mut is_open = false; // the last entry has only one of the two records
    for crash in crashes {
        match merged.last_mut() {
            // Two records of the same kind are two crashes.
            Some(last) if is_open && last.time - crash.time <= SAME && last.message.is_empty() != crash.message.is_empty() => {
                is_open = false;
                if last.message.is_empty() {
                    (last.message, last.stack) = (crash.message, crash.stack);
                }
                if last.module.is_empty() {
                    (last.module, last.code, last.path) = (crash.module, crash.code, crash.path);
                }
                last.low_memory |= crash.low_memory;
            }
            _ => {
                merged.push(crash);
                is_open = true;
            }
        }
    }
    merged
}

/// Finds the cause a file name points to.
fn cause_of_module(name: &str) -> Option<(&'static str, &'static str)> {
    let starts = |list: &[&str]| list.iter().any(|p| name.starts_with(p));
    if starts(&["optiscaler"]) {
        Some(("OptiScaler çöktü", "FG'yi kapat, ayarları varsayılana döndür ya da başka bir yükleme adı dene."))
    } else if starts(&["nvwgf2", "nvoglv", "nvgpucomp", "nvd3dum", "nvcuda", "amdxx", "amdxc", "atidx", "amdvlk", "igd", "igc"]) {
        Some(("Ekran kartı sürücüsü çöktü", "Sürücüyü güncelle ve varsa hız aşırtmayı kapat. Yeni sürücüden sonra başladıysa eski sürücüye dön."))
    } else if starts(&["nvngx", "sl.", "libxess", "amd_fidelityfx", "ffx_"]) {
        Some(("DLSS, FSR ya da XeSS dosyası çöktü", "Oyunun kendi dosyalarını geri yükle ya da FG'yi kapat."))
    } else if starts(&["reshade", "specialk"]) {
        Some(("Başka bir mod çöktü", "O modu kaldırıp tekrar dene."))
    } else if starts(&["easyanticheat", "beclient", "beservice"]) {
        Some(("Hile koruması çöktü", "Bu oyunda OptiScaler gibi modlar kullanma."))
    } else {
        None
    }
}

/// What most likely went wrong and what to try. Reports name symptoms, so this is a guess, from the clearest sign to the vaguest.
pub fn explain(crash: &Crash, optiscaler: Option<&str>) -> (&'static str, &'static str) {
    let message = crash.message.to_lowercase();
    let says = |list: &[&str]| list.iter().any(|p| message.contains(p));
    let module = crash.module.to_lowercase();
    let is_windows_file = crash.path.to_lowercase().contains(r"\windows\");
    let is_optiscaler = !is_windows_file && !crash.path.is_empty() && optiscaler.is_some_and(|dll| module == dll.to_lowercase());
    let by_file = || cause_of_module(&module).or_else(|| crash.stack.iter().find_map(|m| cause_of_module(m)));

    let (what, advice) = if says(&["out of video memory", "video memory"]) {
        ("Ekran kartının belleği yetmedi", "Doku kalitesini düşür, FG'yi kapat ve arka plandaki programları kapat. Intel'in 13. ve 14. nesil işlemcilerinde bu hata bazen işlemciden gelir, BIOS'u güncelle.")
    } else if crash.low_memory || says(&["out of memory"]) || ["c0000017", "c000012d"].contains(&crash.code.as_str()) {
        ("Bilgisayarın belleği (RAM) yetmedi", "Tarayıcı gibi programları kapat ve Windows'un disk belleği dosyasını otomatik yönetmesine izin ver.")
    } else if crash.driver_reset || crash.code.starts_with("887a00") || says(&["dxgi_error", "device removed", "device hung", "device lost", "gpu crash", "gpu has crashed", "d3d device"]) {
        ("Ekran kartı yanıt vermeyi kesti", "Hız aşırtmayı kapat, sürücüyü güncelle ve FG kapalıyken dene. Sık oluyorsa sıcaklığa ve güç kablosuna bak.")
    } else if says(&["corrupt", "decompress", "oodle", "serial size mismatch", "pak file", "failed to load"]) {
        ("Oyun dosyaları bozuk olabilir", "Mağazadan oyun dosyalarını doğrula. Intel'in 13. ve 14. nesil işlemcilerinde bu hata bazen işlemciden gelir, BIOS'u güncelle.")
    } else if is_optiscaler {
        cause_of_module("optiscaler").unwrap_or_default()
    } else if let Some(cause) = by_file() {
        cause
    } else if says(&["hang", "timed out"]) {
        ("Oyun dondu ve kapandı", "Oyun bir işin bitmesini fazla bekledi. Shader önbelleğini temizle, oyunu SSD'ye taşı ve FG kapalıyken dene.")
    } else if crash.code == "c000001d" {
        ("İşlemci bir komutu çalıştıramadı", "Oyun daha yeni bir işlemci istiyor olabilir ya da işlemcinin hız aşırtması kararsızdır.")
    } else if ["crashhandler", "crashrpt"].iter().any(|p| module.starts_with(p)) {
        ("Asıl neden kayıtta yok", "Windows yalnızca çökmeyi bildiren dosyayı kaydetmiş ve oyunun kendi raporu bulunamadı. Tekrar olursa FG'yi kapatıp dene.")
    } else if is_windows_file {
        ("Çökme Windows'un genel bir dosyasında göründü", "Neden büyük ihtimalle başka bir yerde. Oyun dosyalarını doğrula ve bellek hız aşırtmasını kapat.")
    } else {
        ("Çökme oyunun kendi içinde oldu", "Oyun dosyalarını doğrula, sonra yeni eklediğin modları tek tek kaldır.")
    };
    (t(what), t(advice))
}

/// "nvwgf2umx.dll · c0000005 (geçersiz bellek erişimi)": the evidence, for people who want to search for it.
pub fn evidence(crash: &Crash) -> String {
    let meaning = match crash.code.as_str() {
        "c0000005" => t("geçersiz bellek erişimi"),
        "c0000409" => t("program kendini durdurdu"),
        "c0000374" => t("bellek bozulması"),
        "c00000fd" => t("yığın taşması"),
        "e06d7363" => t("yakalanmamış program hatası"),
        _ => "",
    };
    let code = if meaning.is_empty() { crash.code.clone() } else { format!("{} ({meaning})", crash.code) };
    let message: String = crash.message.chars().take(220).collect();
    let hint = if crash.driver_reset { t("Aynı anda ekran kartı sürücüsü yeniden başladı") } else { "" };
    [crash.module.as_str(), &code, &message, hint].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ·  ")
}
