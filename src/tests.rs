use crate::core::{compat_list::Support, ini as core_ini, *};
use crate::settings::{PRESETS, SETTINGS, from_code, to_code};
use crate::{care, crash, keys, libraries, play, settings, stores, system, version, win};
use crate::strings::{EN, ENGLISH, t, tf};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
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
#[cfg(windows)]
fn lock(path: PathBuf) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const SHARE_READ: u32 = 1;
    fs::File::options().read(true).share_mode(SHARE_READ).open(path).unwrap()
}

fn package(dir: &Path) {
    put(dir.join("OptiScaler.dll"), "opti");
    put(dir.join("OptiScaler.ini"), "Dxgi=auto");
    put(dir.join("amd_fidelityfx_dx12.dll"), "opti-ffx");
    put(dir.join("D3D12_Optiscaler/D3D12Core.dll"), "core");
    put(dir.join("setup_windows.bat"), "x");
    put(dir.join("!! README.txt"), "x");
}

/// An Unreal game that ships DLSS and FSR, with ReShade as dxgi.dll. Returns the folder of its program.
fn unreal_game(root: &Path) -> PathBuf {
    let bin = root.join("Proj/Binaries/Win64");
    put(root.join("Launcher.exe"), &"x".repeat(999));
    put(root.join("Boot.exe"), &"x".repeat(500));
    put(root.join("Engine/Tool.exe"), &"x".repeat(999));
    put(bin.join("Proj-Win64-Shipping.exe"), "x");
    put(root.join("Engine/Plugins/nvngx_dlss.dll"), "dlss");
    put(bin.join("amd_fidelityfx_dx12.dll"), "game-ffx");
    put(bin.join("dxgi.dll"), "reshade");
    bin
}

#[test]
fn every_text_is_translated() {
    let (mut used, mut literals) = (Vec::new(), Vec::new());
    for source in [include_str!("main.rs"), include_str!("core.rs"), include_str!("pages.rs"), include_str!("care.rs"), include_str!("crash.rs"), include_str!("keys.rs"), include_str!("libraries.rs"), include_str!("play.rs"), include_str!("setup.rs"), include_str!("system.rs"), include_str!("tray.rs"), include_str!("vram.rs"), include_str!("widgets.rs")] {
        for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
            let mut rest = line;
            while let Some(start) = rest.find('"') {
                let before = &rest[..start];
                let body = &rest[start + 1..];
                let Some(end) = body.char_indices().find(|(i, c)| *c == '"' && !body[..*i].ends_with('\\')).map(|(i, _)| i) else { break };
                let text = body[..end].replace("\\n", "\n").replace("\\\"", "\"").replace("//", "/");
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
    used.extend(PRESETS.iter().flat_map(|p| [p.label, p.help]).map(String::from));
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
    sevenz_rust2::compress_to_path(t.0.join("src"), &archive).unwrap();
    package::extract(&archive, &t.0.join("v1")).unwrap();
    assert_eq!(read(t.0.join("v1/D3D12_Optiscaler/D3D12Core.dll")), "core");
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
    #[cfg(windows)]
    assert!(installer::is_x64(&win::system_dir().join("cmd.exe")).unwrap());
}

#[test]
fn reads_the_wiki_list() {
    let wiki = r"
| GAME NAME | ✅/❌/➖ | DLSS | ✨ | Notes go here | [#](url) |
| Game | Compatibility | Upscaler <br>Inputs | OptiPatcher <br>Support | Notes | Images |
| ---- | :-----------: | :-----------------: | :---: | ----- | :----: |
| [Dead Space (2023)](Dead-Space-(2023)) | ✅ | DLSS, FSR3.1 | ✨ | Read [this](https://x.y/a_(b)) **first**.<br>Copy to `%APPDATA%\` `Game\` _(or not)_ | [1](https://x.y) |
| Plain™ | ❌ | | | EAC |
| [Evil](../../../evil/repo) | ➖ | DLSS | | | |
| Game | Compatibility | Upscaler <br>Inputs | Notes | Images |
| [Modded](https://github.com/optiscaler/OptiScaler/wiki/Modded) | ✅ | DLSS | Requires a mod | |
| Dead Space | ✅ | DLSS | Another one | |
";
    let list = compat_list::parse(wiki).unwrap();
    let find = |name: &str| compat_list::find(&list, name).unwrap();
    let page = |name: &str| format!("https://github.com/optiscaler/OptiScaler/wiki/{name}");
    let game = find("DEAD SPACE (2023)");
    assert_eq!((game.support, &*game.inputs, game.address), (Support::Yes, "DLSS, FSR3.1", page("Dead-Space-(2023)")));
    assert_eq!(game.note, r"Read this first. Copy to %APPDATA%\Game\ (or not)");
    assert_eq!(find("Dead Space").note, "Another one", "the exact name comes first");
    assert_eq!((find("Plain").support, find("Plain").address), (Support::No, page("Compatibility-List")));
    assert_eq!((find("Evil").support, find("Evil").address), (Support::OneSystem, page("Compatibility-List")), "stays in the wiki");
    assert_eq!((find("Modded").support, find("Modded").address), (Support::WithMod, page("Modded")));
    assert!(compat_list::find(&list, "GAME NAME").is_none() && compat_list::find(&list, "Unknown").is_none());
    let only_year = compat_list::parse(&wiki.replace("| Dead Space |", "| Other |")).unwrap();
    assert_eq!(compat_list::find(&only_year, "Dead Space").unwrap().name, "Dead Space (2023)");
    assert!(compat_list::parse("404: Not Found").is_none(), "a changed page does not replace the saved copy");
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
    #[cfg(windows)]
    {
        let _running = lock(bin.join("winmm.dll"));
        assert!(installer::install(&pkg, "v2", &bin, "winmm.dll").is_err(), "refuses while the game runs");
    }
    assert_eq!(snapshot(&root), installed_state, "a refused update leaves the old version intact");
    installer::install(&pkg, &format!("v1{}", installer::PINNED), &bin, "winmm.dll").unwrap();
    game.refresh();
    assert!(!game.outdated() && game.badge() == "OptiScaler v1", "a chosen version stays");
    installer::install(&pkg, "v2", &bin, "winmm.dll").unwrap();
    game.refresh();
    assert!(!game.outdated() && read(bin.join("OptiScaler.ini")) == "Dxgi=false");
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&root), before);

    fs::create_dir_all(t.0.join("cache/v1")).unwrap();
    fs::create_dir_all(t.0.join("cache/v3.partial")).unwrap();
    fs::create_dir_all(t.0.join("cache/chosen/v9")).unwrap();
    assert_eq!(package::cached(&t.0.join("cache")), None, "an older package is not passed off as the latest");
    package::set_latest(None);
    assert_eq!(package::cached(&t.0.join("cache")), Some(t.0.join("cache/v1")), "offline: uses the downloaded package");

    #[cfg(windows)]
    {
        let _locked = lock(bin.join("dxgi.dll"));
        assert!(installer::install(&pkg, "v1", &bin, "dxgi.dll").is_err());
    }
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

    for path in [r"..\..\..\Boot.exe", if cfg!(windows) { r"C:\Windows\x.dll" } else { "/etc/x.dll" }, "."] {
        put(bin.join(installer::MANIFEST), &format!("v1\nC\t\t{path}\n"));
        assert!(installer::uninstall(&bin, false).is_err() && root.join("Boot.exe").exists(), "refuses {path}");
    }
}

#[test]
fn notices_damage_and_starts_without() {
    let t = Temp::new("repair");
    let (pkg, root) = (t.0.join("package"), t.0.join("game"));
    package(&pkg);
    let bin = unreal_game(&root);
    let before = snapshot(&root);
    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    let damaged = || installer::installed(&bin).unwrap().damaged;
    let complete = snapshot(&root);
    assert!(damaged().is_empty());

    installer::set_aside(&bin).unwrap();
    let dlls = |files: &BTreeMap<PathBuf, Option<Vec<u8>>>| files.iter().filter(|(p, _)| p.extension().is_some_and(|e| e == "dll")).map(|(p, c)| (p.clone(), c.clone())).collect::<Vec<_>>();
    assert_eq!(dlls(&snapshot(&root)), dlls(&before), "the game has its own files");
    assert!(damaged().is_empty());
    installer::set_aside(&bin).unwrap(); // again, as after a crash
    installer::put_back(&bin).unwrap();
    installer::put_back(&bin).unwrap();
    assert_eq!(snapshot(&root), complete);
    // Stopped between the two moves of one file.
    fs::rename(bin.join("dxgi.dll"), bin.join("dxgi.dll.optiapp-off")).unwrap();
    installer::put_back(&bin).unwrap();
    assert_eq!(snapshot(&root), complete);
    installer::set_aside(&bin).unwrap();
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&root), before, "removing works while the files are aside");

    // The game brings new files while ours are aside: they become the backup.
    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    installer::set_aside(&bin).unwrap();
    fs::write(bin.join("dxgi.dll"), "newer from the game").unwrap();
    installer::put_back(&bin).unwrap();
    assert!(damaged().is_empty() && read(bin.join("dxgi.dll")) == "opti");
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(read(bin.join("dxgi.dll")), "newer from the game");

    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    fs::write(bin.join("OptiScaler.ini"), "Dxgi=false").unwrap();
    fs::write(bin.join("dxgi.dll"), "from a game update").unwrap();
    fs::remove_file(bin.join("D3D12_Optiscaler/D3D12Core.dll")).unwrap();
    assert_eq!(damaged().len(), 2, "{:?}", damaged());
    installer::install(&pkg, "v1", &bin, "dxgi.dll").unwrap();
    assert!(damaged().is_empty() && read(bin.join("dxgi.dll")) == "opti" && read(bin.join("OptiScaler.ini")) == "Dxgi=false");
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(read(bin.join("dxgi.dll")), "from a game update", "the game's newer file is kept");
}

#[test]
fn lists_every_setting_and_renames_values() {
    let t = Temp::new("entries");
    let ini = t.0.join("OptiScaler.ini");
    fs::write(&ini, "; ----\r\n[Upscalers]\r\n; ----\r\n; For games\r\n; xess, ffx\r\nDx12Upscaler=ffx\r\n\r\nPlain = 1\r\n[FrameGen]\r\n; true or false\r\nEnabled=true\r\nFGInput=nvngxfg\r\nFGOutput=auto\r\n").unwrap();
    let list: Vec<_> = core_ini::entries(&t.0).into_iter().map(|e| (e.section, e.key, e.value, e.help)).collect();
    let row = |s: &str, k: &str, v: &str, h: &str| (s.to_string(), k.to_string(), v.to_string(), h.to_string());
    assert_eq!(list[..3], [row("Upscalers", "Dx12Upscaler", "ffx", "For games\nxess, ffx"), row("Upscalers", "Plain", "1", ""), row("FrameGen", "Enabled", "true", "true or false")]);

    let fg = SETTINGS.iter().find(|s| s.label == "Kare üretimi (FG)").unwrap();
    let shown = || fg.current(&core_ini::read(&t.0)).map(|c| fg.choices[c].0);
    for (version, input, output) in [("v0.9.5", "nukems", "nukems"), ("nightly-20261223\tpinned", "nvngxfg", "auto"), ("v0.9.4", "nukems", "nukems"), ("v10.0.0", "nvngxfg", "auto")] {
        put(t.0.join(installer::MANIFEST), version);
        settings::adapt(&t.0).unwrap();
        let now = core_ini::read(&t.0);
        assert_eq!((now["framegen/fginput"].as_str(), now["framegen/fgoutput"].as_str()), (input, output), "{version}");
        assert_eq!(shown(), Some("DLSS FG → FSR FG (Nukem)"), "{version}");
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
    let repo = "optiscaler/OptiScaler";
    assert_eq!(package::asset(&release(official, r#""sha256:abc""#), repo), Some((official, "abc")));
    assert_eq!(package::asset(&release(official, "null"), repo), None);
    assert_eq!(package::asset(&release("https://github.com/optiscaler/OptiScalerX/a.7z", r#""sha256:abc""#), repo), None);

    let entry = |tag: &str, repo: &str, early: bool| format!(r#"{{"tag_name":"{tag}","draft":false,"prerelease":{early},"assets":[{{"name":"a.7z","browser_download_url":"https://github.com/optiscaler/{repo}/a.7z","digest":"sha256:abc"}}]}}"#);
    let (stable, nightly) = ("OptiScaler", "OptiScaler-nightly");
    let list = [entry("nightly", stable, true), entry("v1.0", stable, false), entry("v1.1-pre", stable, true), entry("v0.7.9", stable, false), entry("nightly-20261223", nightly, true), entry("nightly-20261222", stable, true), entry("v0.9.4", nightly, false)];
    assert_eq!(package::parse_versions(&format!("[{}]", list.join(","))).unwrap(), ["v1.0", "nightly-20261223"]);
    for tag in ["v0.9.5", "v1.0-rc.1_x", "nightly-20261223"] {
        assert_eq!(package::parse_release(&format!(r#"{{"tag_name":"{tag}"}}"#)).unwrap().0, tag);
    }
    for tag in ["", "v", "1.0", r"v..\\..\\x", "v1/x", "nightly-", "nightly-../x"] {
        assert!(package::parse_release(&format!(r#"{{"tag_name":"{tag}"}}"#)).is_err(), "{tag}");
    }
}

#[test]
fn presets_and_codes() {
    let t = Temp::new("presets");
    put(t.0.join("OptiScaler.ini"), "[Menu]\r\nScale=2.0\r\n");
    let shown = |label: &str| {
        let setting = SETTINGS.iter().find(|s| s.label == label).unwrap();
        setting.current(&core_ini::read(&t.0)).map(|c| setting.choices[c].0)
    };
    for preset in &PRESETS {
        preset.apply(&t.0, &["DLSS FG"]).unwrap();
    }
    assert_eq!((shown("Görüntü kalitesi"), shown("Kare üretimi (FG)")), (Some("Performans (2.0x)"), Some("DLSS FG → FSR FG")));
    let code = to_code(&core_ini::read(&t.0));
    PRESETS[2].apply(&t.0, &[]).unwrap();
    assert_eq!(shown("Kare üretimi (FG)"), Some("Kapalı"), "a game without frame generation");

    let choices = from_code(&format!(" {} ", code.to_lowercase())).unwrap();
    for (setting, choice) in SETTINGS.iter().zip(&choices) {
        setting.choose(&t.0, choice.unwrap()).unwrap();
    }
    assert_eq!(to_code(&core_ini::read(&t.0)), code, "a code brings the same settings back");
    put(t.0.join("OptiScaler.ini"), "[Framerate]\r\nFramerateLimit=77");
    assert_eq!(from_code(&to_code(&core_ini::read(&t.0))).unwrap()[6], None, "leaves a value of its own alone");
    for bad in ["", "OPTI1-", "OPTI1-ZZZZZZZZZZZ", "OPTI1-000000000000", "OPTI2-00000000000", "OPTI1-0000000000ü"] {
        assert!(from_code(bad).is_none(), "{bad}");
    }
}

#[test]
fn replaces_and_restores_libraries() {
    let t = Temp::new("libraries");
    let (game_dir, new, newer) = (t.0.join("game"), t.0.join("new.dll"), t.0.join("newer.dll"));
    let dll = game_dir.join("bin/nvngx_dlss.dll");
    let extra = game_dir.join("bin/amd_fidelityfx_upscaler_dx12.dll");
    put(dll.clone(), "original");
    put(new.clone(), "new");
    put(newer.clone(), "newer");
    let before = snapshot(&game_dir);
    let game = Game { root: game_dir.clone(), exe: game_dir.join("bin/game.exe"), ..Game::default() };

    libraries::place_for_test(&game_dir, &new, &dll).unwrap();
    libraries::place_for_test(&game_dir, &newer, &dll).unwrap();
    libraries::place_for_test(&game_dir, &new, &extra).unwrap();
    assert_eq!((read(dll.clone()), read(extra.clone())), ("newer".into(), "new".into()));
    assert_eq!(libraries::restore(&game).unwrap(), 1);
    assert_eq!(snapshot(&game_dir), before, "two updates in a row still restore the original");

    // A game update replaced our file: its version wins, also as the next backup.
    libraries::place_for_test(&game_dir, &new, &dll).unwrap();
    put(dll.clone(), "from a game update");
    libraries::place_for_test(&game_dir, &newer, &dll).unwrap();
    libraries::restore(&game).unwrap();
    assert_eq!(read(dll.clone()), "from a game update");
    libraries::place_for_test(&game_dir, &new, &dll).unwrap();
    put(dll.clone(), "second update");
    libraries::restore(&game).unwrap();
    assert_eq!(read(dll.clone()), "second update");
    assert_eq!(snapshot(&game_dir).len(), before.len(), "nothing left behind");

    // OptiScaler took the place of our file: the original must survive.
    let (package_dir, ffx) = (t.0.join("package"), game_dir.join("bin/amd_fidelityfx_dx12.dll"));
    package(&package_dir);
    put(ffx.clone(), "game-ffx");
    let before = snapshot(&game_dir);
    libraries::place_for_test(&game_dir, &new, &ffx).unwrap();
    installer::install(&package_dir, "v1", &game_dir.join("bin"), "dxgi.dll").unwrap();
    let state = snapshot(&game_dir);
    assert!(libraries::restore(&game).is_err());
    assert_eq!(snapshot(&game_dir), state);
    installer::uninstall(&game_dir.join("bin"), false).unwrap();
    libraries::restore(&game).unwrap();
    assert_eq!(snapshot(&game_dir), before);

    put(game_dir.join("OptiApp.libraries"), "x\t..\\new.dll\r\n");
    assert!(libraries::restore(&game).is_err() && new.exists(), "refuses paths outside the game");
}

#[test]
fn explains_crashes() {
    let t = Temp::new("crash");
    let event = |app: &str, module: &str, dir: &str, minute: u32| {
        format!("<Event xmlns='x'><System><TimeCreated SystemTime='2026-12-23T16:{minute:02}:58.7881572Z'/></System><EventData><Data Name='ModuleName'>{module}</Data><Data Name='ExceptionCode'>C0000005</Data><Data Name='AppPath'>{app}</Data><Data Name='ModulePath'>{dir}\\{module}</Data></EventData></Event>")
    };
    let (game, windows) = (r"C:\Games\Tom &amp; Co", r"C:\WINDOWS\System32");
    let xml = event(r"C:\games\Tom &amp; Co\bin\x.exe", "nvwgf2umx.dll", windows, 50) + &event(r"C:\Games\Tom &amp; Co 2\x.exe", "x.exe", game, 40) + &event(r"C:\Games\Tom &amp; Co\x.exe", "dxgi.dll", game, 30) + &event(r"C:\Games\Tom &amp; Co\x.exe", "dxgi.dll", windows, 10);
    let mut found = crash::parse_crashes(&xml, Path::new(r"C:\Games\Tom & Co"));
    assert_eq!(found.iter().map(|c| c.module.as_str()).collect::<Vec<_>>(), ["nvwgf2umx.dll", "dxgi.dll", "dxgi.dll"], "not the game next to it");
    assert_eq!((found[0].time, found[0].code.as_str()), (system::days(2026, 12, 23) as u64 * 86400 + 16 * 3600 + 50 * 60 + 58, "c0000005"));
    let what = |c: &crash::Crash| crash::explain(c, Some("dxgi.dll")).0;
    assert_eq!(what(&found[0]), "Ekran kartı sürücüsü çöktü");
    assert_eq!(what(&found[1]), "OptiScaler çöktü");
    assert_eq!(what(&found[2]), "Çökme Windows'un genel bir dosyasında göründü", "Windows has a dxgi.dll too");
    crash::add_hints(&mut found, "<Event ><Provider Name='Display'/><EventID>4101</EventID><TimeCreated SystemTime='2026-12-23T16:11:30.0Z'/></Event>");
    assert_eq!(found.iter().map(|c| c.driver_reset).collect::<Vec<_>>(), [false, false, true]);
    assert_eq!(what(&found[2]), "Ekran kartı yanıt vermeyi kesti");

    // Shortened from real reports.
    let unreal = |kind: &str, message: &str, stack: &str| {
        format!("<FGenericCrashContext><RuntimeProperties><IsEnsure>false</IsEnsure><CrashType>{kind}</CrashType><ErrorMessage>{message}</ErrorMessage><ExecutableName>Squad-Win64-Shipping</ExecutableName><MemoryStats.bIsOOM>0</MemoryStats.bIsOOM><CallStack></CallStack><PCallStack>{stack}</PCallStack></RuntimeProperties></FGenericCrashContext>")
    };
    let of = |kind: &str, message: &str, stack: &str| crash::parse_unreal(&unreal(kind, message, stack), 1).unwrap();
    let game_only = "\nSquad-Win64-Shipping 0x00007ff68de80000 + 750f1e0 \nSquad-Win64-Shipping 0x00007ff68de80000 + 13727ad \nntdll                  0x00000000c4560000 + 8c40c";
    let timeout = of("Assert", "LowLevelFatalError [File:Unknown] [Line: 1157] \nGameThread timed out waiting for RenderThread after 120.00 secs", game_only);
    assert_eq!((timeout.stack.join(" ").as_str(), what(&timeout)), ("squad-win64-shipping ntdll", "Oyun dondu ve kapandı"));
    assert_eq!(what(&of("Hang", "Hang detected on GameThread:\n0x00007ff69538f1e0 x!UnknownFunction []", game_only)), "Oyun dondu ve kapandı");
    assert_eq!(what(&of("Crash", "Unhandled Exception: EXCEPTION_ACCESS_VIOLATION reading address 0x0", "\nnvngx_dlssg 0x1 + 2\nntdll 0x1 + 2")), "DLSS, FSR ya da XeSS dosyası çöktü");
    assert_eq!(what(&of("GPUCrash", "Unreal Engine is exiting due to D3D device being lost. (Error: 0x887A0006 - &apos;HUNG&apos;)", game_only)), "Ekran kartı yanıt vermeyi kesti");
    assert_eq!(what(&of("Assert", "Out of video memory trying to allocate a rendering resource", game_only)), "Ekran kartının belleği yetmedi");
    assert_eq!(what(&of("Crash", "Unhandled Exception: EXCEPTION_ACCESS_VIOLATION", game_only)), "Çökme oyunun kendi içinde oldu");
    assert!(crash::parse_unreal(&unreal("Ensure", "x", "").replace("false", "true"), 1).is_none(), "the game went on");

    // A report counts only for the game whose program wrote it.
    let (root, local) = (t.0.join("game"), t.0.join("local"));
    put(root.join("Squad/Binaries/Win64/Squad-Win64-Shipping.exe"), "x");
    fs::create_dir_all(root.join("Other")).unwrap();
    put(local.join("Squad/Saved/Crashes/UECC-1/CrashContext.runtime-xml"), &unreal("Crash", "one", game_only));
    put(local.join("Other/Saved/Crashes/UECC-1/CrashContext.runtime-xml"), &unreal("Crash", "two", game_only));
    let exe = root.join("Squad/Binaries/Win64/Squad-Win64-Shipping.exe");
    assert_eq!(scanner::inspect_exe(&exe).unwrap().root, exe.parent().unwrap());
    fs::create_dir_all(root.join("Engine")).unwrap();
    let added = scanner::inspect_exe(&exe).unwrap();
    assert_eq!((added.name.as_str(), &added.root, &added.exe), ("game", &root, &exe), "a program added by hand");
    let reports = crash::unreal_reports(&root, &local);
    assert_eq!(reports.iter().map(|c| c.message.as_str()).collect::<Vec<_>>(), ["one"]);
    assert!(reports[0].time + 60 > system::now());

    put(root.join("Game_Data/app.info"), "Company\nProduct\n");
    put(t.0.join("temp/Company/Product/Crashes/Crash_1/error.log"), "Unity Player [version: 2022.3]\n\nUnityPlayer.dll caused an Access Violation (0xc0000005)\n  in module nvwgf2umx.dll at 0033:97b1a2d0.\n");
    let unity = crash::unity_reports(&root, &t.0.join("temp"));
    assert_eq!((unity[0].module.as_str(), unity[0].code.as_str(), what(&unity[0])), ("nvwgf2umx.dll", "c0000005", "Ekran kartı sürücüsü çöktü"));

    // Windows' record and the game's own report of one crash become one entry; two records stay two.
    let record = |time, module: &str| crash::Crash { time, module: module.into(), ..crash::Crash::default() };
    let report = crash::Crash { time: 1050, message: "words".into(), ..crash::Crash::default() };
    let merged = crash::merge(vec![record(500, "b.dll"), record(1000, "a.dll"), record(900, "c.dll"), report, record(450, "b.dll")]);
    assert_eq!(merged.iter().map(|c| (c.time, c.module.as_str(), c.message.as_str())).collect::<Vec<_>>(), [(1050, "a.dll", "words"), (900, "c.dll", ""), (500, "b.dll", ""), (450, "b.dll", "")]);
}

#[test]
fn backs_up_and_restores_saves() {
    let t = Temp::new("saves");
    let list = r#"Other Game:
  files:
    "<base>/wrong":
      tags:
        - save
  steam:
    id: 111
"Some: Game":
  files:
    "<winDocuments>/Some Game/<storeUserId>/*.sav":
      tags:
        - save
      when:
        - os: windows
    "<home>/.config/some":
      tags:
        - save
      when:
        - os: linux
    <base>/settings.ini:
      tags:
        - config
    <base>/saves:
      tags:
        - config
        - save
  installDir:
    Some Game: {}
  steam:
    id: 222
"#;
    let wanted = vec!["<winDocuments>/Some Game/<storeUserId>/*.sav".to_string(), "<base>/saves".to_string()];
    assert_eq!(care::save_patterns(list, "222", "another name"), wanted);
    assert_eq!(care::save_patterns(list, "", "some game"), wanted);
    assert!(care::save_patterns(list, "999", "Unknown").is_empty());

    let (base, documents) = (t.0.join("game"), t.0.join("documents"));
    put(documents.join("Some Game/7656/a.sav"), "save a");
    put(documents.join("Some Game/7656/a.log"), "log");
    put(base.join("saves/slot/1.dat"), "slot");
    let places = care::Places { base: base.clone(), store_root: PathBuf::new(), home: t.0.join("home"), documents: documents.clone(), steam_id: String::new() };
    let files = care::save_files(&places, &wanted);
    assert_eq!(files.len(), 2);
    for vague in ["<winDocuments>", "<home>/", "<home>/*", "<home>/AppData", "<base>/**", "<winDocuments>/../x", "<unknown>/x", "C:/Windows"] {
        assert!(places.find(vague).is_empty(), "{vague}");
    }

    let backups = care::backup_dir(&documents, "Some: Game");
    care::back_up(&files, &backups, "2026-01-01 10-00-00").unwrap();
    assert_eq!(care::backups(&backups), ["2026-01-01 10-00-00"]);
    put(documents.join("Some Game/7656/a.sav"), "broken");
    put(documents.join("Some Game/7656/b.sav"), "newer slot");
    fs::remove_dir_all(base.join("saves")).unwrap();
    assert_eq!(care::restore(&backups.join("2026-01-01 10-00-00"), &places).unwrap(), 2);
    assert_eq!((read(documents.join("Some Game/7656/a.sav")), read(base.join("saves/slot/1.dat"))), ("save a".into(), "slot".into()));
    assert!(documents.join("Some Game/7656/b.sav").exists(), "does not delete saves");
    put(backups.join("evil/C/Windows/x.txt"), "x");
    assert!(care::restore(&backups.join("evil"), &places).is_err(), "never writes outside the places for saves");
}

#[test]
fn profiles_graphics_choice_and_measurements() {
    let t = Temp::new("play");
    let (file, exe, other) = (t.0.join("profiles.txt"), Path::new(r"C:\Games\A.exe"), Path::new(r"C:\Games\B.exe"));
    let profile = play::Profile { power: true, hdr: false, rate: 144 };
    play::save_profile(&file, exe, profile).unwrap();
    play::save_profile(&file, other, play::Profile { hdr: true, ..play::Profile::default() }).unwrap();
    assert_eq!(play::load_profile(&file, Path::new(r"c:\games\a.EXE")), profile);
    play::save_profile(&file, exe, play::Profile::default()).unwrap();
    assert!(play::load_profile(&file, exe) == play::Profile::default() && play::load_profile(&file, other).hdr);

    assert_eq!(play::with_gpu_choice("SwapEffectUpgradeEnable=1;GpuPreference=1;", 2), "SwapEffectUpgradeEnable=1;GpuPreference=2;");
    assert_eq!(play::with_gpu_choice("GpuPreference=2;", 0), "");

    let mut csv = String::from("Application,ProcessID,MsBetweenPresents,MsBetweenDisplayChange\n");
    (0..980).for_each(|_| csv += "a.exe,1,5.0,10.0\n");
    (0..20).for_each(|_| csv += "a.exe,1,5.0,40.0\n");
    csv += "a.exe,1,5.0,NA\n";
    let (average, low) = play::parse_frames(&csv).unwrap();
    assert!((average - 1000.0 / 10.6).abs() < 0.01 && (low - 25.0).abs() < 0.01, "{average} {low}");
    assert!((play::parse_frames(&csv.replace("DisplayChange", "Nothing")).unwrap().0 - 200.0).abs() < 0.01);
    let mut two = String::from("SwapChainAddress,MsBetweenDisplayChange\n");
    (0..200).for_each(|i| two += if i % 4 == 0 { "0x2,40.0\n" } else { "0x1,10.0\n" });
    assert_eq!(play::parse_frames(&two), Some((100.0, 100.0)), "only the busiest swap chain");
    assert!(play::parse_frames("a,b\n1,2").is_none() && play::parse_frames("").is_none());

    let m = play::Measurement { time: "2026-12-23 20-00-00".into(), average: 94.3, low: 25.0, code: "OPTI1-0".into(), vram: 6985 };
    play::save_measurement(&t.0.join("fps.txt"), exe, &m).unwrap();
    assert_eq!(play::load_measurements(&t.0.join("fps.txt"), exe), [m]);
    fs::write(t.0.join("old.txt"), format!("{}\t2026-12-23 20-00-00\t94.3\t25.0\t\r\n", exe.display())).unwrap();
    assert_eq!(play::load_measurements(&t.0.join("old.txt"), exe)[0].vram, 0, "saved by an older version");
    assert_eq!(play::change(50.0, 100.0), "+100%");

    let json = |url: &str| format!(r#"{{"assets":[{{"name":"PresentMon-2.6.1-x64.exe","digest":"sha256:ab","browser_download_url":"{url}"}}]}}"#);
    assert!(play::present_mon_asset(&json("https://github.com/GameTechDev/PresentMon/releases/x.exe")).is_some());
    assert!(play::present_mon_asset(&json("https://example.com/x.exe")).is_none());
}

#[test]
fn reads_system_details() {
    assert_eq!(system::driver_name("32.0.16.2147", true), "621.47");
    assert_eq!(system::driver_name("31.0.24.1", false), "31.0.24.1");
    assert_eq!((system::days(1970, 1, 1), system::days(2026, 12, 23), system::days(2024, 2, 29)), (0, 20810, 19782));
    assert_eq!(system::driver_age("12-1-2026", 20810), Some(22));
    #[cfg(windows)]
    {
    let folder: Vec<u8> = "XboxGames\0".encode_utf16().flat_map(u16::to_le_bytes).collect();
    assert_eq!(stores::gaming_root(&[b"RGBX\x01\0\0\0", &folder[..]].concat()).as_deref(), Some("XboxGames"));
    assert_eq!(stores::gaming_root(b"nothing"), None);
    }
    assert!(care::is_newer("1.10.0", "1.9.3") && !care::is_newer("1.2.0", "1.2.0") && !care::is_newer("x", "1.0.0"));
    #[cfg(windows)]
    {
        let own = std::env::current_exe().unwrap(); // built with the app's version information
        assert_eq!(version::file_version(&own).map(|v| format!("{}.{}.{}", v[0], v[1], v[2])).as_deref(), Some(env!("CARGO_PKG_VERSION")));
        assert_eq!(version::original_file_name(&own).as_deref(), Some("OptiApp.exe"));
        assert!(win::processes().len() > 5);
    }
    assert!(version::file_version(Path::new("Cargo.toml")).is_none() && win::memory_gb() > 0);
    let here = std::env::current_dir().unwrap();
    assert!(here.starts_with(win::drive_of(&here)) && win::disk_space(&here).is_some_and(|(free, total)| free <= total && total > 0));
    assert!(win::local_text(system::now()).starts_with("20") && win::local_time().len() == 19);
}

/// Not a check: prints what the app sees on the PC it runs on. Needs the internet. `cargo test on_this_pc -- --ignored --nocapture`
#[test]
#[ignore]
fn on_this_pc() {
    let games = scanner::scan_all(Path::new("none"));
    for g in &games {
        println!("{} | {} | {} | {:?} | {} | {:?}", g.name, g.store, g.launch, g.last_played, system::size_text(g.size), libraries::list(g).iter().map(|l| (l.label, l.version)).collect::<Vec<_>>());
    }
    for c in system::check_all(&games) {
        println!("{:?} {}: {}", c.level, c.title, c.text);
    }
    println!("shaders {}", system::size_text(system::shader_cache_size()));

    let removed = Game { root: r"C:\Program Files (x86)\Steam\steamapps\common\Black Myth Wukong Benchmark Tool".into(), ..Game::default() };
    for g in games.iter().chain([&removed]) {
        let found = crash::find(g).unwrap();
        println!("{} crashes in {}", found.len(), g.root.display());
        found.iter().take(3).for_each(|c| println!("    {} {:?} | {}", win::local_text(c.time), crash::explain(c, None), crash::evidence(c)));
    }
    let list = care::save_list(&std::env::temp_dir().join("optiapp-saves.yaml")).unwrap();
    for g in &games {
        let patterns = care::save_patterns(&list, &g.steam_id, &g.name);
        println!("{} {patterns:?} {} files", g.name, care::save_files(&care::Places::of(g), &patterns).len());
    }
    let most = win::processes().into_iter().map(|(id, path)| (win::video_memory(id) >> 20, path)).max();
    println!("most VRAM {most:?} MB");
    println!("plan {:x?} new app {:?}", win::power_plan(), care::new_app_version());
}

#[test]
fn knows_the_keys() {
    for (key, typed, number) in [("Insert", None, 0x2D), ("F9", None, 0x78), ("Numpad5", Some("5"), 0x65), ("Digit3", Some("+"), b'3'), ("KeyA", Some("q"), b'Q')] {
        assert_eq!(keys::number(key, typed), Some(number), "{key}");
    }
    assert_eq!(keys::number("ShiftLeft", None), None);
    assert_eq!(keys::number("F25", None), None);
    assert_eq!((keys::name(0x2D), keys::name(0x78), keys::name(0x65)), ("Insert".into(), "F9".into(), "Num 5".into()));
}

#[test]
fn finds_the_mood_of_a_picture() {
    use image::{Rgba, RgbaImage};
    let picture = RgbaImage::from_fn(40, 40, |x, y| Rgba(if y < 25 { [40, 40, 44, 255] } else if x < 30 { [120, 20, 10, 255] } else { [10, 60, 90, 255] }));
    let [r, g, b] = crate::mood(&picture).unwrap();
    assert!(r == 235 && g < 60 && b < 60, "{r} {g} {b}");
    assert_eq!(crate::mood(&RgbaImage::from_pixel(8, 8, Rgba([90, 90, 90, 255]))), None);
    assert_eq!(crate::mood(&RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 0]))), None);
}

#[cfg(not(windows))]
#[test]
fn finds_games_on_linux() {
    let t = Temp::new("heroic");
    let (epic, gog, native) = (t.0.join("Epic Game"), t.0.join("gog"), t.0.join("native"));
    for dir in [&epic, &gog, &native, &t.0.join("prefix/pfx/drive_c/users/steamuser"), &t.0.join("prefix/pfx/drive_c/users/Public")] {
        fs::create_dir_all(dir).unwrap();
    }
    let at = |p: &Path| p.display().to_string();
    put(t.0.join("legendaryConfig/legendary/installed.json"), &format!(r#"{{"Quail":{{"app_name":"Quail","title":"An Epic Game","install_path":"{}","platform":"Windows","is_dlc":false}}}}"#, at(&epic)));
    put(t.0.join("GamesConfig/Quail.json"), &format!(r#"{{"Quail":{{"winePrefix":"{}"}}}}"#, at(&t.0.join("prefix"))));
    put(t.0.join("gog_store/installed.json"), &format!(r#"{{"installed":[{{"appName":"12","platform":"windows","install_path":"{}","is_dlc":false}},{{"appName":"13","platform":"linux","install_path":"{}"}}]}}"#, at(&gog), at(&native)));
    put(t.0.join("store_cache/gog_library.json"), r#"{"games":[{"app_name":"12","title":"A GOG Game"}]}"#);
    let games = stores::heroic_games(&t.0);
    let shown: Vec<_> = games.iter().map(|g| (g.name.as_str(), g.store, g.launch.as_str())).collect();
    assert_eq!(shown, [("An Epic Game", "Epic", "heroic://launch/legendary/Quail"), ("A GOG Game", "GOG", "heroic://launch/gog/12")]);
    let user = win::user_folder(games[0].prefix.as_deref()).unwrap();
    assert!(user.ends_with("prefix/pfx/drive_c/users/steamuser") && games[1].prefix.is_none());
    let drive = t.0.join("prefix/pfx/drive_c");
    for (pattern, file) in [("<winPublic>/Save/*.sav", "users/Public/save/a.sav"), ("<winProgramData>/Save/b.sav", "ProgramData/Save/B.sav"), ("<winAppData>/G/c.sav", "users/steamuser/AppData/Roaming/G/c.sav")] {
        put(drive.join(file), "save");
        assert_eq!(care::Places::of(&games[0]).find(pattern), [drive.join(file)], "in any spelling");
    }

    // The game spells the file differently: it is replaced, not doubled, and comes back as it was.
    let (files, bin) = (t.0.join("package"), t.0.join("bin"));
    package(&files);
    put(bin.join("DXGI.dll"), "the game's");
    let before = snapshot(&bin);
    assert_eq!(installer::occupied(&bin).first().map(|o| o.0), Some("dxgi.dll"));
    installer::install(&files, "v1", &bin, "dxgi.dll").unwrap();
    assert!(read(bin.join("DXGI.dll")) == "opti" && !bin.join("dxgi.dll").exists());
    assert_eq!(installer::installed(&bin).unwrap().dll, "dxgi.dll");
    installer::uninstall(&bin, false).unwrap();
    assert_eq!(snapshot(&bin), before);
}

#[test]
fn names_the_launch_option() {
    assert_eq!(installer::launch_option("dxgi.dll", true), "WINEDLLOVERRIDES=dxgi=n,b %command%");
    assert_eq!(installer::launch_option("winmm.dll", false), "WINEDLLOVERRIDES=winmm=n,b");
}

#[test]
fn makes_the_pools_of_unreal_games_smaller() {
    use crate::vram::{has_small_pools, set_pools};
    let t = Temp::new("pools");
    let (root, local) = (t.0.join("Game"), t.0.join("Local"));
    let config = |project: &str, system: &str| local.join(project).join("Saved").join("Config").join(system);
    for project in ["Project", "Engine"] {
        put(root.join(project).join("Binaries").join("Win64").join("a.exe"), "game");
    }
    let (new, old) = (config("Project", "Windows").join("Engine.ini"), config("Project", "WindowsNoEditor").join("Engine.ini"));
    put(old.clone(), "[Core.System]\r\n");
    put(config("Engine", "Windows").join("Engine.ini"), "");
    for own in ["", "[Core.System]\r\nPaths=../../../Engine/Content\r\n", "[SystemSettings]\r\nr.Shadow.Virtual.MaxPhysicalPages = 8192\r\n[Other]\r\na=1\r\n"] {
        put(new.clone(), own);
        if own.is_empty() {
            fs::remove_file(&new).unwrap(); // the usual case: only the folder is there
        }
        let before = snapshot(&t.0);
        set_pools(&root, &local, 2048).unwrap();
        assert!(has_small_pools(&root, &local) && read(new.clone()).starts_with(own));
        assert_eq!(read(new.clone()).contains("MaxPhysicalPages=2048"), !own.contains("8192"), "the player's own value stays");
        set_pools(&root, &local, 1024).unwrap();
        let text = read(new.clone());
        assert!(text.contains("StreamingPoolSize=128") && !text.contains("StreamingPoolSize=256") && text.matches("[SystemSettings]").count() <= 2);
        put(new.clone(), &format!("{text}[Written.By.The.Game]\r\nb=2\r\n"));
        set_pools(&root, &local, crate::vram::SMART).unwrap();
        assert_eq!(read(new.clone()), format!("{own}[Written.By.The.Game]\r\nb=2\r\n"));
        put(new.clone(), &text);
        set_pools(&root, &local, 0).unwrap();
        assert!(!has_small_pools(&root, &local));
        assert_eq!(snapshot(&t.0), before);
        let _ = fs::remove_file(&new);
    }
    for (quality, limit, has_pages) in [("0", 1024, false), ("2", 2048, false), ("2", 1024, true), ("2", 512, true), ("3", 2048, true)] {
        put(new.with_file_name("GameUserSettings.ini"), &format!("[ScalabilityGroups]\r\nsg.ShadowQuality={quality}\r\n"));
        set_pools(&root, &local, limit).unwrap();
        let text = read(new.clone());
        assert_eq!((text.contains("MaxPhysicalPages"), text.contains("StreamingPoolSize")), (has_pages, true), "shadow setting {quality}");
    }
}

#[cfg(windows)]
#[test]
fn puts_the_texture_layer_beside_a_game() {
    use crate::vram;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    let t = Temp::new("vram");
    let dir = &t.0;
    put(dir.join("game.exe"), "game");
    let before = snapshot(dir);
    vram::set(dir, 2048).unwrap();
    assert_eq!(vram::read(dir), vram::State { limit: 2048, last: None });
    assert_eq!(installer::occupied(dir), [("d3d12.dll", "OptiApp".to_string())]);
    assert!(["d3d11.dll", "vulkan-1.dll"].iter().all(|name| fs::read(dir.join(name)).unwrap() == vram::LAYER));
    put(dir.join("OptiApp-VRAM.log"), "812 40");
    assert_eq!(vram::read(dir).last, Some((812, 40)));
    vram::set(dir, vram::SMART).unwrap();
    assert_eq!(vram::read(dir), vram::State { limit: vram::SMART, last: None });
    vram::set(dir, 0).unwrap();
    assert_eq!(snapshot(dir), before);

    vram::set(dir, 2048).unwrap();
    put(dir.join("vulkan-1.dll"), "came with a game update");
    assert!(vram::set(dir, 1024).is_err() && vram::read(dir).limit == 2048);
    vram::set(dir, 0).unwrap();
    assert_eq!((read(dir.join("vulkan-1.dll")), dir.join("d3d12.dll").exists()), ("came with a game update".into(), false));

    put(dir.join("d3d12.dll"), "another mod");
    let before = snapshot(dir);
    assert!(vram::set(dir, 2048).is_err() && vram::read(dir).limit == 0);
    assert_eq!(snapshot(dir), before);

    // Many games ask for these functions by number. The file stays loaded, so it lies outside the folder that is deleted.
    let file = std::env::temp_dir().join("optiapp-test-vram.dll");
    fs::write(&file, vram::LAYER).unwrap();
    // SAFETY: the file is our own, and a number may stand in for the name.
    unsafe {
        let layer = LoadLibraryW(win::wide(&file).as_ptr());
        for (number, name) in [(101, c"D3D12CreateDevice"), (102, c"D3D12GetDebugInterface"), (115, c"D3D12SerializeRootSignature"), (22, c"D3D11CreateDevice")] {
            let by_name = GetProcAddress(layer, name.as_ptr().cast()).map(|f| f as usize);
            assert!(by_name.is_some() && by_name == GetProcAddress(layer, number as *const u8).map(|f| f as usize), "{name:?}");
        }
        for name in [c"vkGetInstanceProcAddr", c"vkCreateInstance", c"vkCmdPipelineBarrier2"] {
            assert!(GetProcAddress(layer, name.as_ptr().cast()).is_some(), "{name:?}");
        }
    }
}

#[cfg(windows)]
#[test]
fn one_click_setup_changes_only_what_it_lists_and_goes_back() {
    use crate::setup::{self, Card, Plan, Vendor};
    let card = |name: &str, vendor, memory| Card { name: name.into(), vendor, memory };
    let wanted = |c: &Card, pixels| setup::wanted(c, pixels, &["DLSS"]).into_iter().map(|w| w.1).collect::<Vec<_>>();
    let (full_hd, qhd, uhd) = (1920 * 1080, 2560 * 1440, 3840 * 2160);
    let rtx = card("NVIDIA GeForce RTX 3080", Vendor::Nvidia, 10);
    assert_eq!(wanted(&rtx, full_hd), ["DLSS"]);
    assert_eq!(wanted(&rtx, qhd), ["DLSS", "Kalite (1.5x)", "Otomatik"]);
    assert_eq!(wanted(&rtx, uhd), ["DLSS", "Performans (2.0x)", "Orta"]);
    assert!(setup::wanted(&rtx, full_hd, &["FSR"]).is_empty(), "no DLSS without the game's file");
    assert_eq!(wanted(&card("NVIDIA GeForce GTX 1060", Vendor::Nvidia, 6), full_hd)[0], "FSR 3.1 / FSR 4");
    assert_eq!(wanted(&card("AMD Radeon RX 9070 XT", Vendor::Amd, 16), uhd), ["FSR 3.1 / FSR 4", "Dengeli (1.7x)", "Hafif"]);
    assert_eq!(wanted(&card("Intel Arc", Vendor::Intel, 0), uhd), ["XeSS"], "unknown memory changes no quality");
    // Every label exists, or `Plan::new` would fail for some card.
    for pixels in [full_hd, qhd, uhd] {
        for c in [&rtx, &card("x", Vendor::Amd, 8), &card("x", Vendor::Intel, 4)] {
            for (label, choice) in setup::wanted(c, pixels, &["DLSS"]) {
                assert!(SETTINGS.iter().any(|s| s.label == label && s.choices.iter().any(|c| c.0 == choice)), "{label}: {choice}");
            }
        }
    }

    let t = Temp::new("setup");
    let (dir, undo_file) = (t.0.join("game"), t.0.join("data/setup.txt"));
    fs::create_dir_all(&dir).unwrap();
    let exe = dir.join("game.exe");
    fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let mut game = Game { root: dir.clone(), exe, upscalers: vec!["DLSS"], ..Game::default() };
    let set_vram = |limit| crate::vram::set(&dir, limit);
    let plan = Plan::new(&game, &rtx, qhd).unwrap();
    assert!(plan.vram && plan.choices.is_empty() && !plan.notes().is_empty(), "without OptiScaler only the VRAM saver");

    put(dir.join(installer::MANIFEST), "v0.9.5\r\n");
    let own = "[Upscalers]\r\nDx12Upscaler=my_own\r\n[UpscaleRatio]\r\nUpscaleRatioOverrideEnabled=true\r\nUpscaleRatioOverrideValue=1.234\r\n[Sharpness]\r\nSharpness=0.4\r\nOverrideSharpness=true\r\n[CAS]\r\nEnabled=true\r\n[V-Sync]\r\nForceVsync=true\r\n";
    put(dir.join("OptiScaler.ini"), own);
    game.installed = installer::installed(&dir);
    let before = core_ini::read(&dir);
    let plan = Plan::new(&game, &rtx, qhd).unwrap();
    assert_eq!(plan.text(&dir).lines().count(), 4);
    plan.apply(&game, &undo_file, &set_vram).unwrap();
    assert!(Plan::new(&game, &rtx, qhd).unwrap().is_empty(), "nothing left to suggest");
    assert!(setup::can_undo(&undo_file, &game.exe) && crate::vram::read(&dir).limit == crate::vram::SMART);
    core_ini::set(&dir, &[("V-Sync", "ForceVsync", "false")]).unwrap();
    setup::undo(&game, &undo_file, &set_vram).unwrap();
    let after = core_ini::read(&dir);
    assert_eq!(after["v-sync/forcevsync"], "false", "a setting changed since then stays");
    assert!(before.iter().filter(|(k, _)| *k != "v-sync/forcevsync").all(|(k, v)| after[k] == *v), "{after:?}");
    assert!(!setup::can_undo(&undo_file, &game.exe) && crate::vram::read(&dir).limit == 0);

    let failing = |limit| if limit > 0 { Err("in use".into()) } else { Ok(()) };
    let now = snapshot(&dir);
    assert!(Plan::new(&game, &rtx, qhd).unwrap().apply(&game, &undo_file, &failing).is_err());
    let values = core_ini::read(&dir);
    assert!(after.iter().all(|(k, v)| values[k] == *v) && snapshot(&dir).len() == now.len(), "a failure leaves the settings as they were");

    game.anti_cheats = vec!["EasyAntiCheat".into()];
    assert!(!Plan::new(&game, &rtx, qhd).unwrap().vram);
    game.anti_cheats.clear();
    put(dir.join("d3d11.dll"), "another mod");
    assert!(!Plan::new(&game, &rtx, qhd).unwrap().vram);
}
