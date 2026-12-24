//! What win.rs does on Windows, for Linux. Where Linux has no counterpart the answer is "not there", and the pages leave that part out.
use image::RgbaImage;
use std::fs::{self, File, Metadata};
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::Duration;

pub struct Screen {
    pub is_main: bool,
    pub width: u32,
    pub height: u32,
    pub rate: u32,
    pub rates: Vec<u32>,
}

pub const HIGH_PERFORMANCE: u128 = 0;

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

/// Where apps keep their data.
pub fn data_dir() -> PathBuf {
    let chosen = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
    chosen.unwrap_or_else(|| home().join(".local/share"))
}

/// The user's Documents folder; its name depends on the language.
pub fn documents() -> Option<PathBuf> {
    let text = fs::read_to_string(home().join(".config/user-dirs.dirs")).unwrap_or_default();
    let named = text.lines().find_map(|l| l.trim().strip_prefix("XDG_DOCUMENTS_DIR=\"")?.strip_suffix('"'));
    let named = named.map(|d| d.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(d), |below| home().join(below)));
    Some(named.filter(|d| d.is_absolute()).unwrap_or_else(|| home().join("Documents")))
}

/// The folder of the Windows user that a game sees: each game has its own small Windows drive.
pub fn user_folder(prefix: Option<&Path>) -> Option<PathBuf> {
    let users = fs::read_dir(prefix?.join("drive_c/users")).ok()?.flatten().map(|d| d.path());
    users.filter(|p| p.is_dir() && !p.ends_with("Public")).min_by_key(|p| !p.ends_with("steamuser"))
}

pub fn unpack(archive: &Path, target: &Path) -> Result<(), String> {
    sevenz_rust2::decompress_file(archive, target).map_err(|e| e.to_string())
}

/// Linux has no such log; what the games write themselves has to do.
pub fn events(_log: &str, _query: &str) -> Result<String, String> {
    Ok(String::new())
}

pub fn is_link(meta: &Metadata) -> bool {
    meta.is_symlink()
}

/// Files in use can be replaced on Linux, so this only finds out whether the file may be changed.
pub fn open_alone(file: &Path) -> io::Result<File> {
    File::options().read(true).write(true).open(file)
}

pub fn exe_icon(_file: &Path) -> Option<RgbaImage> {
    None
}

/// Signs next to the letters, with the numbers Windows gives their keys. Games run in Windows' American layout unless the user changed it.
const SIGNS: [(u8, char); 11] =
    [(0xBA, ';'), (0xBB, '='), (0xBC, ','), (0xBD, '-'), (0xBE, '.'), (0xBF, '/'), (0xC0, '`'), (0xDB, '['), (0xDC, '\\'), (0xDD, ']'), (0xDE, '\'')];

pub fn key_letter(code: u8) -> Option<char> {
    let sign = SIGNS.iter().find(|(number, _)| *number == code).map(|(_, sign)| *sign);
    sign.or(Some(char::from(code)).filter(char::is_ascii_alphanumeric).filter(|c| !c.is_ascii_lowercase()))
}

pub fn key_typing(letter: char) -> Option<u8> {
    let sign = SIGNS.iter().find(|(_, sign)| *sign == letter).map(|(number, _)| *number);
    sign.or(u8::try_from(letter).ok().filter(u8::is_ascii_digit))
}

pub fn is_turkish() -> bool {
    let set = |name| std::env::var(name).ok().filter(|v| !v.is_empty());
    set("LC_ALL").or_else(|| set("LC_MESSAGES")).or_else(|| set("LANG")).is_some_and(|l| l.starts_with("tr"))
}

fn xdg_open(target: &str) -> io::Result<Child> {
    Command::new("xdg-open").arg(target).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

/// Opens an address with the program the desktop uses for it.
pub fn open(target: &str, _dir: &Path) -> io::Result<()> {
    let mut child = xdg_open(target)?;
    // It ends at once when it fails, but can last as long as the program it started.
    for _ in 0..20 {
        thread::sleep(Duration::from_millis(100));
        if let Some(status) = child.try_wait()? {
            return if status.success() { Ok(()) } else { Err(io::Error::other(format!("xdg-open {target}: {status}"))) };
        }
    }
    thread::spawn(move || child.wait());
    Ok(())
}

pub fn open_folder(dir: &Path) {
    if let Ok(mut child) = xdg_open(&dir.to_string_lossy()) {
        thread::spawn(move || child.wait());
    }
}

/// Linux cannot check Windows signatures, so nothing passes.
pub fn is_signed(_file: &Path) -> bool {
    false
}

pub fn gpu_setting(_exe: &Path) -> String {
    String::new()
}

pub fn set_gpu_setting(_exe: &Path, _value: &str) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn screens() -> Vec<Screen> {
    Vec::new()
}

pub fn set_refresh_rate(_rate: u32) -> bool {
    false
}

pub fn reset_refresh_rate() {}

pub fn set_hdr(_on: bool) -> usize {
    0
}

pub fn power_plan() -> Option<u128> {
    None
}

pub fn set_power_plan(_plan: u128) -> bool {
    false
}

pub fn video_memory(_id: u32) -> u64 {
    0
}

pub fn run_as_admin(_program: &Path, _arguments: &str) -> io::Result<Option<u32>> {
    Err(io::ErrorKind::Unsupported.into())
}

/// The folder a drive is mounted at.
pub fn drive_of(dir: &Path) -> PathBuf {
    let device = |p: &Path| fs::metadata(p).map(|m| m.dev()).ok();
    let own = device(dir);
    dir.ancestors().take_while(|p| device(p) == own).last().unwrap_or(dir).into()
}

/// Free and total bytes.
pub fn disk_space(dir: &Path) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes()).ok()?;
    // SAFETY: the path is zero-terminated, and the structure is only read after the call filled it.
    let info = unsafe {
        let mut info = std::mem::zeroed::<libc::statvfs>();
        (libc::statvfs(path.as_ptr(), &mut info) == 0).then_some(info)?
    };
    Some((info.f_bavail * info.f_frsize, info.f_blocks * info.f_frsize))
}

/// None when the drive does not tell, as with network drives.
pub fn is_hard_disk(drive: &Path) -> Option<bool> {
    let device = fs::metadata(drive).ok()?.dev();
    let device = PathBuf::from(format!("/sys/dev/block/{}:{}", libc::major(device), libc::minor(device)));
    // A partition's settings are those of the disk it is on.
    let read = |file: &str| fs::read_to_string(device.join(file)).ok();
    read("queue/rotational").or_else(|| read("../queue/rotational")).map(|text| text.trim() == "1")
}

pub fn memory_gb() -> u64 {
    let text = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let kilobytes: u64 = text.lines().find_map(|l| l.strip_prefix("MemTotal:")?.trim().strip_suffix(" kB")?.parse().ok()).unwrap_or(0);
    (kilobytes + (1 << 19)) >> 20 // a little is reserved for the hardware, so 15.5 is 16
}

fn local(time: u64) -> libc::tm {
    // SAFETY: only reads the number and fills the structure.
    unsafe {
        let mut t = std::mem::zeroed();
        libc::localtime_r(&(time as libc::time_t), &mut t);
        t
    }
}

/// "2026-12-23 19:10" in the local time zone, from seconds since 1970.
pub fn local_text(time: u64) -> String {
    let t = local(time);
    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min)
}

/// The local time as "2026-12-23 19-44-05"; without colons, so it can name a folder.
pub fn local_time() -> String {
    let t = local(crate::system::now());
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday, t.tm_hour, t.tm_min, t.tm_sec)
}

/// Process number and program file of every Windows program that runs.
pub fn processes() -> Vec<(u32, PathBuf)> {
    let read = |process: fs::DirEntry| {
        let id = process.file_name().to_str()?.parse().ok()?;
        let line = fs::read(process.path().join("cmdline")).ok()?;
        let program = String::from_utf8_lossy(line.split(|b| *b == 0).next()?).replace('\\', "/");
        let is_program = program.to_lowercase().ends_with(".exe");
        is_program.then_some(())?;
        // Z: is Linux' own root. Other drives are links, but a game is started in its own folder.
        let path = match program.strip_prefix("Z:").or_else(|| program.strip_prefix("z:")) {
            Some(path) => path.into(),
            None => fs::read_link(process.path().join("cwd")).ok()?.join(program.rsplit('/').next()?),
        };
        Some((id, path))
    };
    fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(read).collect()
}
