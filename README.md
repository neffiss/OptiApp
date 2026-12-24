# OptiApp: VRAM saver and OptiScaler manager for Windows and Linux

![OptiApp: one-click setup, VRAM saver, OptiScaler manager, crash analysis, FPS test and save backups](docs/banner.png)

[Türkçe](README.tr.md)

OptiApp is an unofficial Windows and Linux manager for [OptiScaler](https://github.com/optiscaler/OptiScaler). It installs, updates and removes OptiScaler in your games, so you don't have to copy files by hand. OptiScaler lets a game with DLSS, FSR or XeSS use another upscaler, for example FSR 4 or XeSS instead of DLSS on AMD and Intel graphics cards, and can add frame generation (FG).

I love using OptiScaler, but installing it by hand in every game is a chore, so I designed this small app. It does not change OptiScaler in any way: it downloads the official files and puts them in your game's folder, so you get the same performance as with a manual install. AI was used to make this app.

OptiApp started as an installer for OptiScaler. It now also has a technology of its own: a [VRAM saver](#vram-saver) for games that fill the graphics card's memory. It is not based on OptiScaler and works without it.

OptiApp is not made or supported by the OptiScaler team. Please report OptiApp problems here, not to them.

![Your games as a wall of covers](docs/en/library.png)

![The page of one game](docs/en/game.png)

![The settings that one-click setup suggests](docs/en/setup.png)

![The VRAM saver of a game](docs/en/vram.png)

![OptiScaler presets and settings of a game](docs/en/settings.png)

![Crash analysis](docs/en/crash.png)

![PC check](docs/en/pc.png)

![Settings of the app](docs/en/app.png)

"Demo Game" in the pictures is a small test program.

## What it does

- Finds your Steam, Epic, GOG, Xbox, EA, Ubisoft and Battle.net games. On Linux it finds Steam games, and Epic and GOG games installed with Heroic. You can add other games by choosing their `.exe` file.
- Shows whether a game ships DLSS, FSR, XeSS or frame generation files.
- Warns you when a game uses an anti-cheat.
- Shows what players wrote about the game in the [OptiScaler wiki](https://github.com/optiscaler/OptiScaler/wiki/Compatibility-List): whether it works, which option to turn on and what to watch out for.
- Downloads the latest stable OptiScaler from its official GitHub releases and checks its SHA-256 hash.
- Backs up every game file it replaces, and restores them when you remove OptiScaler.
- Tells you when a new OptiScaler version is out and updates your games without losing your settings.
- Lets you choose an older stable version or an untested Nightly version for a game, and keeps it until you change it.
- Notices when a game update changed or deleted OptiScaler's files, and repairs them without losing your settings.
- Starts a game without OptiScaler, to see whether a problem comes from it.
- Lets you pick the key that opens the OptiScaler menu, for keyboards without an Insert key.
- Changes the main OptiScaler settings of each game without opening the game: upscaler, image quality, DLSS model, frame generation, sharpness, FPS limit, V-Sync and FPS display. You can apply them to your other games or reset them. All other settings are in a list you can search.
- **One-click setup (new, Windows):** looks at your graphics card, its memory, your main screen and the game's files, and suggests OptiScaler settings and the VRAM saver. You see the list before anything changes, and one button brings your earlier settings back. OptiScaler has to be installed first for its settings.
- Has presets for those settings, and a short code to share them with a friend.
- Starts your games, also from the icon next to the clock. You can search and filter your games, mark favorites and hide games.
- Works in English and Turkish.

It also helps with things that have nothing to do with OptiScaler (some of them [only on Windows](#linux)):

- **Crashes:** when you select a game, and when it closes, it looks for crash reports of the last 30 days and explains the likely cause. It reads Windows' records and the reports of Unreal and Unity games. The causes are estimates.
- **DLSS, FSR and XeSS files:** updates a game's own files to the newest official version, and restores the originals.
- **While a game runs:** switches to the high performance power plan, turns on HDR or changes the refresh rate, and undoes it when the game closes. You can also choose the graphics card for each game.
- **VRAM saver (new):** makes DirectX 11, DirectX 12 and Vulkan games use less video memory, with OptiApp's own method. [How it works](#vram-saver).
- **FPS test:** measures the average FPS, 1% low and the game's video memory for a minute and compares the results with earlier ones. The FPS come from Intel's PresentMon.
- **Saves:** backs up and restores the saved games of the games in the Ludusavi list.
- **PC check:** driver, refresh rate, GPU scheduling, Game Mode, memory, drives, Visual C++ and DirectX files. It can also clean the shader cache.

**Do not use OptiScaler or the VRAM saver in online games.** Anti-cheat software may ban your account. OptiApp cannot detect every anti-cheat.

## VRAM saver

When a game needs more memory than the graphics card has, Windows moves parts of it to the much slower memory of the PC, and the game starts to stutter. The VRAM saver tries to keep a game from getting there. It does not need OptiScaler, and you choose it for each game on the Performance page.

**Smart (recommended)** changes nothing you can see while there is room, and does two things as the memory fills up:

1. **Smaller textures.** Games keep every texture in several sizes. For newly loaded ones, the largest size gets no memory: above 2048 pixels when the game has filled 70% of the memory it may use, above 1024 from 80% and above 512 from 95%. Textures already loaded stay as they are.
2. **Empty memory (DirectX 12).** Some games reserve large blocks and leave most of them empty. From 80% on, parts that stay empty move to the PC's memory (RAM), at most 0.7 GB. This is moving, not compressing: your RAM use grows by the same amount. How much it frees depends on the game, and in many games it may be nothing.

**Light, Balanced, Strongest and Extreme** always limit textures to 4096, 2048, 1024 or 512 pixels, so surfaces close to you get less sharp. All but Light also tell the game that the card has less memory, and give shadows and geometry in Unreal Engine 5 games less.

What we measured on one RTX 3080 with 10 GB:

| Game or program | Setting | Without | With |
|---|---|---|---|
| Monster Hunter Wilds demo, average of one run each | Strongest | 7.5 GB | 5.5 GB |
| Monster Hunter Wilds demo, average of one run each | Extreme | 7.5 GB | 5.3 GB, visibly blurry |
| Meltdown Crew, first room | Strongest | 2.5 GB | 1.6 GB |
| Standard Procedures, menu, DirectX 12 | Strongest | 1163 MB | 844 MB |
| Standard Procedures, menu, Vulkan | Strongest | 933 MB | 677 MB |
| Test program that overfills the card, DirectX 12 | Smart | 76 ms per frame | about 6 ms |
| Test program that overfills the card, DirectX 11 | Smart | 72 ms per frame | about 6 ms |

Moving empty memory freed 704 MB in the Monster Hunter Wilds demo. While standing still in the game, the average was 72 FPS with and without it. That was a trial version that did not wait for a full card.

Good to know:

- In Wilds, most of the saving with Strongest came from the game choosing smaller textures itself. It keeps that lower setting until you raise it again.
- Smart has not been tried yet in a real game that fills the card by itself, nor on AMD or Intel cards. We measured average FPS, not short stutters.
- If a game starts to use a part in the same moment as it moves, the picture could be wrong for up to a second. We have not seen it happen. If the picture breaks or a game does not start, choose Off and please [report it](https://github.com/neffiss/OptiApp/issues).
- It does nothing in games that use DirectX 10 or older, or OpenGL.
- Do not use it in online games: anti-cheat software may ban your account.

## Install and uninstall

**Windows:** only tested on Windows 11 (64-bit). Download `OptiApp.exe` from the [Releases page](https://github.com/neffiss/OptiApp/releases/latest) and run it. There is no installer. The app is not signed yet, so Windows may show a "Windows protected your PC" warning.

To uninstall, first use **Remove** on the OptiScaler tab of each game where you installed OptiScaler. If you updated DLSS, FSR or XeSS files, restore them first too, and turn the VRAM saver off in the games where you use it. Then delete `OptiApp.exe` and the folder `%LOCALAPPDATA%\OptiApp`. Your save backups stay in `Documents\OptiApp Saves` until you delete them.

### Linux

**Linux support is new.** It was only tested on a virtual Ubuntu 22.04 screen with a made-up Steam game, not with a real game yet. Please [report](https://github.com/neffiss/OptiApp/issues) what works and what doesn't.

Download `OptiApp-linux-x64.tar.gz` from the [Releases page](https://github.com/neffiss/OptiApp/releases/latest), extract it and run `OptiApp`. It needs a 64-bit PC with OpenSSL 3 and libxkbcommon, which current desktop distributions include.

Proton loads its own files unless it is told otherwise. After installing OptiScaler, the app shows a line such as `WINEDLLOVERRIDES=dxgi=n,b %command%` with a button that copies it. In Steam, paste it into the game's **Properties > Launch Options**. In Heroic, add it as an environment variable in the game's settings.

These parts only exist on Windows: updating DLSS, FSR and XeSS files, the VRAM saver, one-click setup, the FPS test, power plan, HDR, refresh rate, the choice of the graphics card, Windows' crash records, and most of the PC check.

The app keeps its data in `~/.local/share/OptiApp`.

## Changes it makes to your PC

OptiApp changes something only when you ask for it:

- **A game's folder:** when you install, update or remove OptiScaler, change its settings or menu key, or update or restore DLSS, FSR and XeSS files. It lists what it installed in `OptiApp.manifest` and `OptiApp.libraries` there. When you start a game without OptiScaler, its files are renamed to `.optiapp-off` until the game closes. The VRAM saver adds `d3d11.dll`, `d3d12.dll`, `vulkan-1.dll`, `OptiApp-VRAM.txt` and `OptiApp-VRAM.log`, and turning it off deletes them. In Unreal Engine 5 games, Balanced, Strongest and Extreme also add lines to the game's `Engine.ini` in its settings folder, and turning it off removes them. Its source code is in the [layer](layer) folder.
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
- At startup, or when you press Refresh or add a game, at most once a day: the compatibility list of the [OptiScaler wiki](https://github.com/optiscaler/OptiScaler/wiki/Compatibility-List). The whole list is downloaded and compared on your PC.
- When you open a game's OptiScaler tab: the lists of the stable and [Nightly](https://github.com/optiscaler/OptiScaler-nightly) OptiScaler versions.
- When you install, repair or update: the OptiScaler package, and for a version you chose, its release information.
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
