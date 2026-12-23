# OptiApp: OptiScaler installer and manager for Windows and Linux

[Türkçe](README.tr.md)

OptiApp is an unofficial Windows and Linux manager for [OptiScaler](https://github.com/optiscaler/OptiScaler). It installs, updates and removes OptiScaler in your games, so you don't have to copy files by hand. OptiScaler lets a game with DLSS, FSR or XeSS use another upscaler, for example FSR 4 or XeSS instead of DLSS on AMD and Intel graphics cards, and can add frame generation (FG).

I love using OptiScaler, but installing it by hand in every game is a chore, so I designed this small app. It does not change OptiScaler in any way: it downloads the official files and puts them in your game's folder, so you get the same performance as with a manual install. AI was used to make this app.

OptiApp is not made or supported by the OptiScaler team. Please report OptiApp problems here, not to them.

![Your games as a wall of covers](docs/en/library.png)

![The page of one game](docs/en/game.png)

![OptiScaler presets and settings of a game](docs/en/settings.png)

![Crash analysis](docs/en/crash.png)

![PC check](docs/en/pc.png)

![Settings of the app](docs/en/app.png)

"Demo Game" in the pictures is a small test program.

## What it does

- Finds your Steam, Epic, GOG, Xbox, EA, Ubisoft and Battle.net games. On Linux it finds Steam games, and Epic and GOG games installed with Heroic. You can add other games by choosing their `.exe` file.
- Shows whether a game ships DLSS, FSR, XeSS or frame generation files.
- Warns you when a game uses an anti-cheat.
- Downloads the latest stable OptiScaler from its official GitHub releases and checks its SHA-256 hash.
- Backs up every game file it replaces, and restores them when you remove OptiScaler.
- Tells you when a new OptiScaler version is out and updates your games without losing your settings.
- Lets you pick the key that opens the OptiScaler menu, for keyboards without an Insert key.
- Changes the main OptiScaler settings of each game without opening the game: upscaler, image quality, DLSS model, frame generation, sharpness, FPS limit, V-Sync and FPS display. You can apply them to your other games or reset them.
- Has presets for those settings, and a short code to share them with a friend.
- Starts your games, also from the icon next to the clock. You can search and filter your games, mark favorites and hide games.
- Works in English and Turkish.

It also helps with things that have nothing to do with OptiScaler (some of them [only on Windows](#linux)):

- **Crashes:** when you select a game, and when it closes, it looks for crash reports of the last 30 days and explains the likely cause. It reads Windows' records and the reports of Unreal and Unity games. The causes are estimates.
- **DLSS, FSR and XeSS files:** updates a game's own files to the newest official version, and restores the originals.
- **While a game runs:** switches to the high performance power plan, turns on HDR or changes the refresh rate, and undoes it when the game closes. You can also choose the graphics card for each game.
- **FPS test:** measures the average FPS and 1% low for a minute with Intel's PresentMon and compares the results with earlier ones.
- **Saves:** backs up and restores the saved games of the games in the Ludusavi list.
- **PC check:** driver, refresh rate, GPU scheduling, Game Mode, memory, drives, Visual C++ and DirectX files. It can also clean the shader cache.

**Do not use OptiScaler in online games.** Anti-cheat software may ban your account. OptiApp cannot detect every anti-cheat.

## Install and uninstall

**Windows:** only tested on Windows 11 (64-bit). Download `OptiApp.exe` from the [Releases page](https://github.com/neffiss/OptiApp/releases/latest) and run it. There is no installer. The app is not signed yet, so Windows may show a "Windows protected your PC" warning.

To uninstall, first use **Remove** on the OptiScaler tab of each game where you installed OptiScaler. If you updated DLSS, FSR or XeSS files, restore them first too. Then delete `OptiApp.exe` and the folder `%LOCALAPPDATA%\OptiApp`. Your save backups stay in `Documents\OptiApp Saves` until you delete them.

### Linux

**Linux support is new.** It was only tested on a virtual Ubuntu 22.04 screen with a made-up Steam game, not with a real game yet. Please [report](https://github.com/neffiss/OptiApp/issues) what works and what doesn't.

Download `OptiApp-linux-x64.tar.gz` from the [Releases page](https://github.com/neffiss/OptiApp/releases/latest), extract it and run `OptiApp`. It needs a 64-bit PC with OpenSSL 3 and libxkbcommon, which current desktop distributions include.

Proton loads its own files unless it is told otherwise. After installing OptiScaler, the app shows a line such as `WINEDLLOVERRIDES=dxgi=n,b %command%` with a button that copies it. In Steam, paste it into the game's **Properties > Launch Options**. In Heroic, add it as an environment variable in the game's settings.

These parts only exist on Windows: updating DLSS, FSR and XeSS files, the FPS test, power plan, HDR, refresh rate, the choice of the graphics card, Windows' crash records, and most of the PC check.

The app keeps its data in `~/.local/share/OptiApp`.

## Changes it makes to your PC

OptiApp changes something only when you ask for it:

- **A game's folder:** when you install, update or remove OptiScaler, change its settings or menu key, or update or restore DLSS, FSR and XeSS files. It lists what it installed in `OptiApp.manifest` and `OptiApp.libraries` there.
- **`%LOCALAPPDATA%\OptiApp`:** your choices, the games you added, FPS results and downloaded files.
- **`Documents\OptiApp Saves`:** the save backups you make. Restoring one writes to the game's save folders, after backing up the current saves.
- **Windows settings:** the graphics card you choose for a game is saved in Windows' own list. Power plan, HDR and refresh rate change only while a game with such a profile runs. If the PC stops before they are undone, OptiApp undoes them at its next start.
- **Shader cache:** deleted when you confirm it. Windows and the driver create it again.

The FPS test needs administrator permission, because Windows allows PresentMon to measure other programs only that way. OptiApp itself never runs as administrator.

## Build

OptiApp is written in [Rust](https://rustup.rs) and its window is drawn with [Rune](https://github.com/anomalyco/rune). On Windows, Rust is all you need to install. The script runs the tests first.

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

On Linux you also need a C compiler, `pkg-config` and the OpenSSL development files:

```bash
cargo test --locked && cargo build --release --locked
```

## Privacy policy

OptiApp does not collect or send any information about you, your PC or your games, and has no telemetry.

It reads crash reports on your PC only and sends them nowhere. It downloads the following from GitHub. As with any download, GitHub sees your IP address; see the [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement).

- At startup: the number of the latest OptiApp version.
- At startup and when you press Refresh: the number of the latest OptiScaler version.
- At startup or when you press Refresh, at most once a day: the public anti-cheat list of [AreWeAntiCheatYet](https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet). The whole list is downloaded and compared on your PC.
- When you install or update: the OptiScaler package.
- When you update DLSS, FSR or XeSS: the files from the official pages of [NVIDIA](https://github.com/NVIDIA/DLSS), [AMD](https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK) and [Intel](https://github.com/intel/xess). Their licenses apply. OptiApp checks that each file is signed.
- When you back up or restore saves, at most once a week: the whole [Ludusavi list](https://github.com/mtkennerly/ludusavi-manifest), which is based on PCGamingWiki. It is searched on your PC.
- When you start an FPS test: [PresentMon](https://github.com/GameTechDev/PresentMon). OptiApp checks its SHA-256 hash and signature.

## Code signing policy

OptiApp releases are **not signed yet**. We plan to apply to [SignPath Foundation](https://signpath.org/).

- Authors and reviewers: the owner of this repository
- Approvers: the owner of this repository

Releases are built by [GitHub Actions](.github/workflows/build.yml) from the source code in this repository.

## License

[MIT](LICENSE). OptiScaler is a separate project under GPL-3.0. OptiApp does not contain any of its files.
