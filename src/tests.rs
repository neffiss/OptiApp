use crate::core::{ini as core_ini, *};
use crate::settings::SETTINGS;
use crate::strings::{EN, ENGLISH, t, tf};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::Ordering;

/// A temporary folder that is deleted when the test ends.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("optiapp-test-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn put(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn read(path: PathBuf) -> String {
    fs::read_to_string(path).unwrap()
}

/// Every file with its content, and every folder.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    for item in fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            all.append(&mut snapshot(&path));
            all.insert(path, None);
        } else {
            let content = fs::read(&path).unwrap();
            all.insert(path, Some(content));
        }
    }
    all
}

/// Opens a file the way a running game does: others may read it but not change it.
fn lock(path: PathBuf) -> File {
    const SHARE_READ: u32 = 1;
    File::options().read(true).share_mode(SHARE_READ).open(path).unwrap()
}

fn package(dir: &Path) {
    put(dir.join("OptiScaler.dll"), "opti");
    put(dir.join("OptiScaler.ini"), "Dxgi=auto");
    put(dir.join("amd_fidelityfx_dx12.dll"), "opti-ffx");
    put(dir.join(r"D3D12_Optiscaler\D3D12Core.dll"), "core");
    put(dir.join("setup_windows.bat"), "x");
    put(dir.join("!! README.txt"), "x");
}

/// An Unreal game that ships DLSS and FSR, with ReShade as dxgi.dll. Returns the folder of its program.
fn unreal_game(root: &Path) -> PathBuf {
    let bin = root.join(r"Proj\Binaries\Win64");
    put(root.join("Launcher.exe"), &"x".repeat(999));
    put(root.join("Boot.exe"), &"x".repeat(500));
    put(root.join(r"Engine\Tool.exe"), &"x".repeat(999));
    put(bin.join("Proj-Win64-Shipping.exe"), "x");
    put(root.join(r"Engine\Plugins\nvngx_dlss.dll"), "dlss");
    put(bin.join("amd_fidelityfx_dx12.dll"), "game-ffx");
    put(bin.join("dxgi.dll"), "reshade");
    bin
}

#[test]
fn every_text_is_translated() {
    let (mut used, mut literals) = (Vec::new(), Vec::new());
    for source in [include_str!("main.rs"), include_str!("core.rs")] {
        for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let mut rest = line;
            while let Some(start) = rest.find('"') {
                let before = &rest[..start];
                let body = &rest[start + 1..];
                let Some(end) = body.char_indices().find(|(i, c)| *c == '"' && !body[..*i].ends_with('\\')).map(|(i, _)| i) else { break };
                let text = body[..end].replace("\\n", "\n");
                let call = before.strip_suffix("tf(").or(before.strip_suffix("t("));
                literals.push(text.clone());
                let is_key = call.is_some_and(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_'));
                if is_key || text.contains(|c| "ğüşöçıİĞÜŞÖÇ".contains(c)) {
                    used.push(text);
                }
                rest = &body[end + 1..];
            }
        }
    }
    let is_name = |s: &str| ["DLSS", "FSR", "XeSS", "Preset", "OptiFG →"].iter().any(|p| s.starts_with(p)) || s.parse::<u32>().is_ok();
    for setting in &SETTINGS {
        let choices = setting.choices.iter().map(|c| c.0).filter(|c| !is_name(c));
        used.extend([setting.label, setting.help].into_iter().chain(choices).map(String::from));
    }
    used.retain(|u| u != "Türkçe"); // each language is listed under its own name
    let missing: Vec<_> = used.iter().filter(|u| !EN.iter().any(|(k, _)| k == u)).collect();
    let unused: Vec<_> = EN.iter().filter(|(k, _)| !used.iter().chain(&literals).any(|u| u == k)).collect();
    assert!(used.len() > 50 && missing.is_empty() && unused.is_empty(), "missing {missing:?}, unused {unused:?}");

    let holes = |s: &str| {
        let mut found: Vec<_> = s.match_indices('{').map(|(i, _)| s[i..i + 3].to_string()).collect();
        found.sort();
        found
    };
    for (turkish, english) in EN {
        assert_eq!(holes(turkish), holes(english), "{turkish}");
    }
    ENGLISH.store(true, Ordering::Relaxed);
    assert_eq!(tf("{0} eklendi.", &["{1}"]), "{1} added.", "a game's name is never treated as a placeholder");
    ENGLISH.store(false, Ordering::Relaxed);
    assert_eq!(t("Kaldır"), "Kaldır");
}

#[test]
fn extracts_the_package() {
    let t = Temp::new("extract");
    package(&t.0.join("src"));
    let archive = t.0.join("p.7z");
    let tar = Command::new(package::system_dir().join("tar.exe")).args(["-a", "-cf"]).arg(&archive).arg("-C").arg(t.0.join("src")).arg(".").status();
    assert!(tar.unwrap().success());
    package::extract(&archive, &t.0.join("v1")).unwrap();
    assert_eq!(read(t.0.join(r"v1\D3D12_Optiscaler\D3D12Core.dll")), "core");
    fs::write(&archive, "broken").unwrap();
    assert!(package::extract(&archive, &t.0.join("v2")).is_err() && !t.0.join("v2").exists());
}

#[test]
fn inspects_a_game() {
    let t = Temp::new("inspect");
    let bin = unreal_game(&t.0);
    let game = scanner::inspect("Proj", &t.0, None).unwrap();
    assert_eq!(game.exe, bin.join("Proj-Win64-Shipping.exe"));
    assert!(game.upscalers.contains(&"DLSS") && game.upscalers.contains(&"FSR") && game.anti_cheats.is_empty());
    assert!(!installer::is_x64(&game.exe).unwrap());
    assert!(installer::is_x64(&package::system_dir().join("cmd.exe")).unwrap());
}

#[test]
fn names_each_anti_cheat() {
    let t = Temp::new("anticheat");
    for f in ["Game.exe", "anticheat-notes.txt", "surface-base.dll", "gigantic_heat.dll", "nvngx_dlssg.dll", "libxess_fg.dll"] {
        put(t.0.join(f), "x");
    }
    let mut clean = scanner::inspect("Garry's Mod", &t.0, None).unwrap();
    assert!(clean.anti_cheats.is_empty(), "false alarm: {:?}", clean.anti_cheats);
    assert!(clean.frame_gen.len() == 2 && clean.upscalers.is_empty(), "frame generation is separate from upscaling");

    let list = r#"[{"name":"Garrys Mod","anticheats":["VAC"],"storeIds":{"steam":"4000"}},
        {"name":"Empty","anticheats":[],"storeIds":{}},{"name":"NoIds","anticheats":["X"]}]"#;
    let list = anti_cheat_list::parse(list).unwrap();
    scanner::add_listed(&mut clean, &list);
    assert_eq!(clean.anti_cheats, ["VAC"], "by name");
    let mut by_id = Game { name: "Other".into(), steam_id: "4000".into(), ..Game::default() };
    scanner::add_listed(&mut by_id, &list);
    assert_eq!(by_id.anti_cheats, ["VAC"], "by Steam id");

    let files = [
        "EasyAntiCheat_EOS_Setup.exe", "BEService_x64.exe", "GameMon.des", "x3.xem", "ACE-Base.sys",
        "EAAntiCheat.GameServiceLauncher.exe", "MyAntiCheat.dll", "Denuvo Anti-Cheat.sys",
    ];
    files.iter().for_each(|f| put(t.0.join("AC").join(f), "x"));
    let mut found = scanner::inspect("G", &t.0, None).unwrap().anti_cheats;
    found.sort();
    let expected = [
        "Anti-Cheat Expert", "BattlEye", "Denuvo Anti-Cheat", "EA anticheat", "Easy Anti-Cheat",
        "Unknown (Custom)", "XIGNCODE3", "nProtect GameGuard",
    ];
    assert_eq!(found, expected);
}

/// One test, because the newest known version is shared by the whole program.
#[test]
fn installs_updates_and_removes() {
    let t = Temp::new("install");
    let (pkg, root) = (t.0.join("v1"), t.0.join("game"));
    package(&pkg);
    let bin = unreal_game(&root);
    let before = snapshot(&root);
    let version = || installer::installed(&bin).map(|i| i.version);

    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    assert!(read(bin.join("dxgi.dll")) == "opti" && !bin.join("OptiScaler.dll").exists(), "dll renamed");
    assert!(!bin.join("setup_windows.bat").exists() && version().unwrap() == "v1");
    let found = scanner::inspect("Proj", &root, None).unwrap();
    assert!(found.installed.is_some() && found.exe.parent() == Some(&*bin), "finds the install again");
    fs::write(bin.join("OptiScaler.log"), "log").unwrap();
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&root), before, "uninstall restores the game exactly");

    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    fs::write(bin.join("OptiScaler.ini"), "Dxgi=false").unwrap();
    installer::install(&pkg, "v2", &bin, "winmm.dll").unwrap();
    assert_eq!(read(bin.join("OptiScaler.ini")), "Dxgi=false", "update keeps the user's settings");
    assert!(read(bin.join("dxgi.dll")) == "reshade" && read(bin.join("winmm.dll")) == "opti", "switching the dll name");
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&root), before, "uninstall after an update restores the game exactly");

    installer::install(&pkg, "v1", &bin, "winmm.dll").unwrap();
    fs::write(bin.join("OptiScaler.ini"), "Dxgi=false").unwrap();
    let mut game = Game { exe: bin.join("Proj-Win64-Shipping.exe"), ..Game::default() };
    game.refresh();
    assert!(!game.outdated(), "no update notice before the version check");
    package::set_latest(Some("v2"));
    assert!(game.outdated() && game.badge() == "OptiScaler v1 → v2");
    assert_eq!(game.installed.as_ref().unwrap().dll, "winmm.dll", "remembers the installed file name");
    let installed_state = snapshot(&root);
    let running = lock(bin.join("winmm.dll"));
    assert!(installer::install(&pkg, "v2", &bin, "winmm.dll").is_err(), "refuses while the game runs");
    drop(running);
    assert_eq!(snapshot(&root), installed_state, "a refused update leaves the old version intact");
    installer::install(&pkg, "v2", &bin, "winmm.dll").unwrap();
    game.refresh();
    assert!(!game.outdated() && read(bin.join("OptiScaler.ini")) == "Dxgi=false");
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&root), before);

    fs::create_dir_all(t.0.join(r"cache\v1")).unwrap();
    fs::create_dir_all(t.0.join(r"cache\v3.partial")).unwrap();
    assert_eq!(package::cached(&t.0.join("cache")), None, "an older package is not passed off as the latest");
    package::set_latest(None);
    assert_eq!(package::cached(&t.0.join("cache")), Some(t.0.join(r"cache\v1")), "offline: uses the downloaded package");

    let locked = lock(bin.join("dxgi.dll"));
    assert!(installer::install(&pkg, "v1", &bin, "dxgi.dll").is_err());
    drop(locked);
    assert_eq!(snapshot(&root), before, "a failed install rolls back");

    // A leftover backup may be the only copy of the game's own file.
    fs::write(bin.join("dxgi.dll.optiapp-bak"), "precious").unwrap();
    let with_backup = snapshot(&root);
    assert!(installer::install(&pkg, "v1", &bin, "dxgi.dll").is_err());
    assert_eq!(snapshot(&root), with_backup, "does not touch a leftover backup");
    assert!(installer::install(&pkg, "v1", &bin, "winmm.dll").is_ok());
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&root), with_backup, "leaves a backup it did not make alone");
    fs::remove_file(bin.join("dxgi.dll.optiapp-bak")).unwrap();

    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    fs::write(bin.join("amd_fidelityfx_dx12.dll"), "game-ffx-new").unwrap();
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(read(bin.join("amd_fidelityfx_dx12.dll")), "game-ffx-new", "keeps a file the game updated");

    for path in [r"..\..\..\Boot.exe", r"C:\Windows\x.dll", "."] {
        put(bin.join(installer::MANIFEST), &format!("v1\nC\t\t{path}\n"));
        assert!(installer::uninstall(&bin, false).is_err() && root.join("Boot.exe").exists(), "refuses {path}");
    }
}

#[test]
fn menu_key_changes_only_its_own_line() {
    let t = Temp::new("key");
    put(t.0.join(installer::MANIFEST), "v1\r\n");
    let ini = t.0.join("OptiScaler.ini");
    let key = || installer::installed(&t.0).unwrap().menu_key();
    let text = |value: &str| [b"[Menu]\r\n; ShortcutKey=0x08\r\n\xFE", b"\r\n".as_slice(), value.as_bytes(), b"\r\nFGShortcutKey=auto\r\nPath = \xFE"].concat();
    fs::write(&ini, text("ShortcutKey = auto")).unwrap();
    assert_eq!(key(), installer::INSERT_KEY);
    installer::set_menu_key(&t.0, 0x77).unwrap();
    assert_eq!(key(), 0x77);
    assert_eq!(fs::read(&ini).unwrap(), text("ShortcutKey=0x77"));
    assert!(installer::parse_key("0x0D") == 13 && installer::parse_key(" 119\r") == 119);
    for bad in ["", "-1", "0x", "F8", "0xFFFF", "0", "255"] {
        assert_eq!(installer::parse_key(bad), installer::INSERT_KEY, "{bad}");
    }
}

#[test]
fn an_update_keeps_the_settings_beside_an_older_file() {
    let t = Temp::new("old-ini");
    let (files, game) = (t.0.join("package"), t.0.join("game"));
    package(&files);
    put(game.join("OptiScaler.ini"), "[Menu]\r\nScale=left from an earlier manual install");
    let before = snapshot(&game);
    installer::install(&files, "v1", &game, "dxgi.dll").unwrap();
    installer::set_menu_key(&game, 0x77).unwrap();
    for version in ["v2", "v3"] {
        installer::install(&files, version, &game, "dxgi.dll").unwrap();
        assert_eq!(installer::installed(&game).unwrap().menu_key(), 0x77, "{version}");
    }
    installer::uninstall(&game, false).unwrap();
    assert_eq!(snapshot(&game), before);
}

#[test]
fn settings_change_only_their_own_lines() {
    let t = Temp::new("settings");
    let ini = t.0.join("OptiScaler.ini");
    let find = |label: &str| SETTINGS.iter().find(|s| s.label.starts_with(label)).unwrap();
    let (fg, sharpness, upscaler) = (find("Kare"), find("Keskinlik"), find("Görüntü ölçekleyici"));

    // As OptiScaler's own menu saves it, with a setting named Enabled in several sections.
    let before = "; note\r\n[Upscalers]\r\nDx12Upscaler = dlss\r\n[FrameGen]\r\n; Enabled=no\r\nEnabled = true\r\nFGInput = DLSSG\r\nFGOutput = FSRFG\r\n[CAS]\r\nEnabled = true\r\n[Sharpness]\r\nSharpness = 0.400000\r\nOverrideSharpness = true";
    fs::write(&ini, before).unwrap();
    let shown = |s: &crate::settings::Setting| s.current(&core_ini::read(&t.0)).map(|c| s.choices[c].0);
    assert_eq!(shown(fg), Some("DLSS FG → FSR FG"));
    assert_eq!(shown(sharpness), Some("Orta"));
    assert_eq!(shown(upscaler), Some("DLSS"), "the menu saves only the line for the game's own DirectX version");

    fg.choose(&t.0, 0).unwrap();
    assert_eq!(shown(fg), Some("Kapalı"));
    let after = before.replace("\nEnabled = true\r\nFGInput = DLSSG\r\nFGOutput = FSRFG", "\nEnabled=auto\r\nFGInput=auto\r\nFGOutput=auto");
    assert_eq!(read(ini.clone()), after);

    fs::write(&ini, "[Sharpness]\r\nSharpness=0.35\r\nOverrideSharpness=true").unwrap();
    assert_eq!(shown(sharpness), None, "a value from elsewhere is not passed off as one of ours");
    fs::write(&ini, "[FrameGen]\r\nEnabled = false\r\nFGInput = nofg\r\nFGOutput = nofg\r\n[CAS]\r\nEnabled = false\r\n[Sharpness]\r\nSharpness = 0.5\r\nOverrideSharpness = false\r\n[Upscalers]\r\nDx11Upscaler = fsr22").unwrap();
    assert_eq!((shown(fg), shown(sharpness)), (Some("Kapalı"), Some("Otomatik")), "turned off in OptiScaler's menu");
    assert_eq!(shown(upscaler), Some("FSR 2.2"), "chosen in a DirectX 11 game");
    fs::write(&ini, "[FrameGen]\r\nEnabled = true\r\nFGInput = nofg\r\nFGOutput = fsrfg").unwrap();
    assert_eq!(shown(fg), Some("Kapalı"), "nothing to work with");
    // Every choice can be saved and is recognised again, also in a file that has none of the lines yet.
    fs::write(&ini, "[Menu]\r\nScale=2.0").unwrap();
    for setting in &SETTINGS {
        for (i, (_, values)) in setting.choices.iter().enumerate() {
            setting.choose(&t.0, i).unwrap();
            assert_eq!(setting.current(&core_ini::read(&t.0)), Some(i), "{}", setting.label);
            assert_eq!(setting.values(&core_ini::read(&t.0)), *values, "{}", setting.label);
        }
    }
    assert!(read(ini).contains("Scale=2.0"));
}

#[test]
fn only_accepts_official_hashed_downloads() {
    let release = |url: &str, digest: &str| {
        serde_json::from_str(&format!(r#"{{"assets":[{{"name":"notes.txt"}},{{"name":"Opti.7z","browser_download_url":"{url}","digest":{digest}}}]}}"#)).unwrap()
    };
    let official = "https://github.com/optiscaler/OptiScaler/releases/download/v1/Opti.7z";
    assert_eq!(package::asset(&release(official, r#""sha256:abc""#)), Some((official, "abc")));
    assert_eq!(package::asset(&release(official, "null")), None);
    assert_eq!(package::asset(&release("https://github.com/optiscaler/OptiScalerX/a.7z", r#""sha256:abc""#)), None);
    for tag in ["v0.9.5", "v1.0-rc.1_x"] {
        assert_eq!(package::parse_release(&format!(r#"{{"tag_name":"{tag}"}}"#)).unwrap().0, tag);
    }
    for tag in ["", "v", "1.0", r"v..\\..\\x", "v1/x"] {
        assert!(package::parse_release(&format!(r#"{{"tag_name":"{tag}"}}"#)).is_err(), "{tag}");
    }
}
