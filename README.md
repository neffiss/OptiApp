# OptiApp

[Türkçe](README.tr.md)

OptiApp is an unofficial Windows manager for [OptiScaler](https://github.com/optiscaler/OptiScaler). It installs, updates and removes OptiScaler in your games, so you don't have to copy files by hand.

I love using OptiScaler, but installing it by hand in every game is a chore, so I designed this small app. It does not change OptiScaler in any way: it downloads the official files and puts them in your game's folder, so you get the same performance as with a manual install. AI was used to make this app.

OptiApp is not made or supported by the OptiScaler team. Please report OptiApp problems here, not to them.

## What it does

- Finds your Steam, Epic and GOG games. You can add other games by choosing their `.exe` file.
- Shows whether a game ships DLSS, FSR, XeSS or frame generation files.
- Warns you when a game uses an anti-cheat.
- Downloads the latest stable OptiScaler from its official GitHub releases and checks its SHA-256 hash.
- Backs up every game file it replaces, and restores them when you remove OptiScaler.
- Tells you when a new OptiScaler version is out and updates your games without losing your settings.
- Lets you pick the key that opens the OptiScaler menu, for keyboards without an Insert key.
- Changes the main OptiScaler settings of each game without opening the game: upscaler, image quality, DLSS model, frame generation, sharpness, FPS limit, V-Sync and FPS display. You can apply them to your other games or reset them.
- Starts your games and lets you search the list.
- Works in English and Turkish.

**Do not use OptiScaler in online games.** Anti-cheat software may ban your account. OptiApp cannot detect every anti-cheat.

## Install and uninstall

**Only tested on Windows 11 (64-bit).**

Download `OptiApp.exe` from the [Releases page](https://github.com/neffiss/OptiApp/releases/latest) and run it. There is no installer. The app is not signed yet, so Windows may show a "Windows protected your PC" warning.

To uninstall, first use **Remove** on each game where you installed OptiScaler. Then delete `OptiApp.exe` and the folder `%LOCALAPPDATA%\OptiApp`.

## Changes it makes to your PC

OptiApp only writes to the folder of a game when you install, update or remove OptiScaler or change its settings or menu key, and to `%LOCALAPPDATA%\OptiApp`, where it keeps your language, your menu key, the games you added and the downloaded OptiScaler package. It lists the files it installed in `OptiApp.manifest` in the game's folder.

## Build

OptiApp is written in [Rust](https://rustup.rs), which is all you need to install. The script runs the tests first.

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1
```

## Privacy policy

OptiApp does not collect or send any information about you, your PC or your games, and has no telemetry.

It downloads the following from GitHub. As with any download, GitHub sees your IP address; see the [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-privacy-statement).

- At startup and when you press Refresh: the number of the latest OptiScaler version.
- At startup or when you press Refresh, at most once a day: the public anti-cheat list of [AreWeAntiCheatYet](https://github.com/AreWeAntiCheatYet/AreWeAntiCheatYet). The whole list is downloaded and compared on your PC.
- When you install or update: the OptiScaler package.

## Code signing policy

OptiApp releases are **not signed yet**. We plan to apply to [SignPath Foundation](https://signpath.org/).

- Authors and reviewers: the owner of this repository
- Approvers: the owner of this repository

Releases are built by [GitHub Actions](.github/workflows/build.yml) from the source code in this repository.

## License

[MIT](LICENSE). OptiScaler is a separate project under GPL-3.0. OptiApp does not contain any of its files.
