//! Replaces a game's own DLSS, FSR and XeSS files with the newest ones from NVIDIA, AMD and Intel, and puts the old ones back.
//! The files come straight from the makers' public repositories and must carry a valid signature.
use crate::core::installer::{created_or_replaced, hash, with_suffix};
use crate::core::{Game, Result, download, fetch, lower};
use crate::strings::{t, tf};
use crate::win;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

const BACKUP: &str = ".optiapp-original";
const TEMP: &str = ".optiapp-new";
/// In the game's main folder: the hash of each new file and its path. An empty hash marks a file the game did not have.
const MANIFEST: &str = "OptiApp.libraries";

struct Source {
    repo: &'static str,
    folder: &'static str,
}

const NVIDIA: Source = Source { repo: "NVIDIA/DLSS", folder: "lib/Windows_x86_64/rel" };
const INTEL: Source = Source { repo: "intel/xess", folder: "bin" };
const AMD: Source = Source { repo: "GPUOpen-LibrariesAndSDKs/FidelityFX-SDK", folder: "Kits/FidelityFX/signedbin" };

struct Known {
    file: &'static str,
    label: &'static str,
    /// The oldest main version the new file can stand in for.
    oldest: u16,
    source: &'static Source,
    /// Files to place next to the game's file, the first one under the game's file name.
    new_files: &'static [&'static str],
}

const fn known(file: &'static str, label: &'static str, oldest: u16, source: &'static Source, new_files: &'static [&'static str]) -> Known {
    Known { file, label, oldest, source, new_files }
}

const KNOWN: [Known; 9] = [
    known("nvngx_dlss.dll", "DLSS", 2, &NVIDIA, &["nvngx_dlss.dll"]), // version 1 worked differently
    known("nvngx_dlssd.dll", "DLSS Ray Reconstruction", 3, &NVIDIA, &["nvngx_dlssd.dll"]),
    known("nvngx_dlssg.dll", "DLSS FG", 3, &NVIDIA, &["nvngx_dlssg.dll"]),
    known("libxess.dll", "XeSS", 1, &INTEL, &["libxess.dll"]),
    known("libxess_dx11.dll", "XeSS (DirectX 11)", 2, &INTEL, &["libxess_dx11.dll"]),
    known("amd_fidelityfx_upscaler_dx12.dll", "FSR", 0, &AMD, &["amd_fidelityfx_upscaler_dx12.dll"]),
    known("amd_fidelityfx_framegeneration_dx12.dll", "FSR FG", 0, &AMD, &["amd_fidelityfx_framegeneration_dx12.dll"]),
    known("amd_fidelityfx_loader_dx12.dll", "FSR", 0, &AMD, &["amd_fidelityfx_loader_dx12.dll"]),
    // FSR 3.1 had everything in one file. AMD's loader takes its place and finds the other two beside it.
    known(
        "amd_fidelityfx_dx12.dll",
        "FSR 3.1",
        0,
        &AMD,
        &["amd_fidelityfx_loader_dx12.dll", "amd_fidelityfx_upscaler_dx12.dll", "amd_fidelityfx_framegeneration_dx12.dll"],
    ),
];

fn known_as(name: &str) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.file == name)
}

pub fn is_known(lower_case_name: &str) -> bool {
    known_as(lower_case_name).is_some()
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().to_lowercase()
}

pub type Version = [u16; 4];

pub fn version_text(v: Version) -> String {
    let len = if v[3] == 0 { 3 } else { 4 };
    v[..len].iter().map(u16::to_string).collect::<Vec<_>>().join(".")
}

/// What the page shows for each file: its technology, path and version, and whether a backup of the original exists.
#[derive(Clone)]
pub struct Library {
    pub label: &'static str,
    pub path: PathBuf,
    pub version: Option<Version>,
    pub replaced: bool,
}

pub fn list(game: &Game) -> Vec<Library> {
    let read = |path: &PathBuf| {
        let label = known_as(&file_name(path))?.label;
        path.exists().then(|| Library { label, version: win::file_version(path), replaced: with_suffix(path, BACKUP).exists(), path: path.clone() })
    };
    game.libraries.iter().filter_map(read).collect()
}

/// The newest release of a repository. The tag becomes part of a path and an address.
fn latest_tag(repo: &str) -> Result<String> {
    let release: serde_json::Value = serde_json::from_str(&fetch(&format!("https://api.github.com/repos/{repo}/releases/latest"))?)?;
    let tag = release["tag_name"].as_str().unwrap_or_default();
    if !tag.starts_with('v') || tag.contains("..") || !tag.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
        return Err(tf("Beklenmeyen sürüm adı: {0}", &[tag]).into());
    }
    Ok(tag.into())
}

/// The downloaded file, from the cache when it is there. Only complete files with a valid signature get their final name.
fn get(cache: &Path, source: &Source, tag: &str, file: &str, progress: &dyn Fn(f32)) -> Result<PathBuf> {
    let dir = cache.join(format!("{}-{tag}", source.repo.replace('/', "-")));
    let target = dir.join(file);
    if !target.exists() {
        fs::create_dir_all(&dir)?;
        let temp = with_suffix(&target, ".partial");
        download(&format!("https://raw.githubusercontent.com/{}/{tag}/{}/{file}", source.repo, source.folder), &temp, progress)?;
        if !win::is_signed(&temp) {
            fs::remove_file(&temp)?;
            return Err(tf("{0} dosyasının imzası doğrulanamadı.", &[file]).into());
        }
        fs::rename(temp, &target)?;
    }
    Ok(target)
}

fn read_manifest(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    let text = match fs::read_to_string(root.join(MANIFEST)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        other => other?,
    };
    let root = std::path::absolute(root)?;
    let mut records = Vec::new();
    for (hash, file) in text.lines().filter_map(|l| l.split_once('\t')) {
        let path = std::path::absolute(root.join(file))?; // also resolves ".."
        if path == root || !path.starts_with(&root) {
            return Err(tf("Geçersiz kayıt: {0}", &[file]).into());
        }
        records.push((hash.to_string(), path));
    }
    Ok(records)
}

fn write_manifest(root: &Path, records: &[(String, PathBuf)]) -> Result<()> {
    let file = root.join(MANIFEST);
    if records.is_empty() {
        return Ok(fs::remove_file(file).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) })?);
    }
    let root = std::path::absolute(root)?;
    let line = |(hash, path): &(String, PathBuf)| format!("{hash}\t{}\r\n", path.strip_prefix(&root).unwrap_or(path).display());
    let temp = with_suffix(&file, TEMP);
    fs::write(&temp, records.iter().map(line).collect::<String>())?;
    Ok(fs::rename(temp, file)?)
}

/// Puts one new file in place. The original is kept once, however often the file is updated afterwards.
fn place(root: &Path, source: &Path, target: &Path) -> Result<()> {
    let (temp, backup) = (with_suffix(target, TEMP), with_suffix(target, BACKUP));
    let mut records = read_manifest(root)?;
    let target_abs = std::path::absolute(target)?;
    let old = records.iter().position(|r| r.1 == target_abs).map(|i| records.remove(i));
    let is_ours = target.exists() && old.as_ref().is_some_and(|(h, _)| hash(target).is_ok_and(|now| now == *h));
    fs::copy(source, &temp)?;
    // Written before the change: an interrupted update can then still be undone.
    records.push((hash(&temp)?, target_abs));
    write_manifest(root, &records)?;
    if target.exists() && !is_ours {
        // The game's own file, also after a game update brought a newer one than the backup.
        fs::rename(target, &backup)?;
    }
    if let Err(e) = fs::rename(&temp, target) {
        let _ = fs::remove_file(&temp);
        if !target.exists() && backup.exists() {
            fs::rename(&backup, target)?;
        }
        return Err(e.into());
    }
    Ok(())
}

/// Which of the game's files may be updated: not the ones that came with OptiScaler, and not too old ones.
fn updatable(game: &Game) -> Vec<(&'static Known, PathBuf, Version)> {
    let managed = created_or_replaced(game.dir());
    let usable = |path: &PathBuf| {
        let known = known_as(&file_name(path))?;
        let version = win::file_version(path)?;
        (!managed.contains(&lower(path)) && version[0] >= known.oldest && path.starts_with(&game.root)).then(|| (known, path.clone(), version))
    };
    game.libraries.iter().filter_map(usable).collect()
}

/// Updates everything that has a newer version. Returns one line for each changed file.
pub fn update(game: &Game, cache: &Path, progress: &dyn Fn(f32)) -> Result<Vec<String>> {
    let mut tags = HashMap::new();
    let mut plan = Vec::new();
    let managed = created_or_replaced(game.dir());
    // Everything is downloaded before the first change to the game.
    for (known, path, version) in updatable(game) {
        let tag = match tags.get(known.source.repo) {
            Some(tag) => String::clone(tag),
            None => tags.entry(known.source.repo).or_insert(latest_tag(known.source.repo)?).clone(),
        };
        let mut files = Vec::new();
        for file in known.new_files {
            files.push(get(cache, known.source, &tag, file, progress)?);
        }
        // The loader has its own version numbers, so the part that does the work decides for the old single file.
        let new = win::file_version(files.get(1).unwrap_or(&files[0])).ok_or(t("Yeni dosyanın sürümü okunamadı."))?;
        let is_same = hash(&path)? == hash(&files[0])?;
        let targets: Vec<PathBuf> = (0..files.len()).map(|i| if i == 0 { path.clone() } else { path.with_file_name(known.new_files[i]) }).collect();
        if targets.iter().any(|target| managed.contains(&lower(target))) {
            continue;
        }
        if !is_same && (files.len() > 1 || new > version) {
            plan.push((known, version, new, files, targets));
        }
    }
    let mut lines = Vec::new();
    for (known, old, new, files, targets) in &plan {
        for (file, target) in files.iter().zip(targets) {
            place(&game.root, file, target)?;
        }
        lines.push(format!("{} {} → {}", known.label, version_text(*old), version_text(*new)));
    }
    Ok(lines)
}

/// Puts the game's own files back. A file that a game update has replaced since is left alone.
pub fn restore(game: &Game) -> Result<usize> {
    let root = &game.root;
    let mut records = read_manifest(root)?;
    // OptiScaler's file is in the place of ours now, which would look like a game update and cost the backup.
    let managed = created_or_replaced(game.dir());
    if records.iter().any(|(_, path)| managed.contains(&lower(path))) {
        return Err(t("Bu dosyalardan birini şu an OptiScaler kullanıyor. Önce OptiScaler'ı kaldır.").into());
    }
    let mut count = 0;
    while let Some((expected, path)) = records.last().cloned() {
        let backup = with_suffix(&path, BACKUP);
        let is_ours = path.exists() && hash(&path)? == expected;
        if is_ours && backup.exists() {
            fs::rename(&backup, &path)?; // replaces our file in one step
            count += 1;
        } else if is_ours {
            fs::remove_file(&path)?; // the game did not have it
        } else if path.exists() && backup.exists() {
            fs::remove_file(&backup)?;
        } else if backup.exists() {
            fs::rename(&backup, &path)?;
            count += 1;
        }
        records.pop();
        write_manifest(root, &records)?;
    }
    Ok(count)
}

#[cfg(test)]
pub fn place_for_test(root: &Path, source: &Path, target: &Path) -> Result<()> {
    place(root, source, target)
}
