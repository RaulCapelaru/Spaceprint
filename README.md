<p align="center"><img src="docs/logo.png" width="96" alt="Spaceprint logo"></p>

# Spaceprint
> **No space left?** See exactly what is using your disk, and remove what you no longer need.

[![CI](https://github.com/RaulCapelaru/Spaceprint/actions/workflows/ci.yml/badge.svg)](https://github.com/RaulCapelaru/Spaceprint/actions)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Downloads](https://img.shields.io/github/downloads/RaulCapelaru/Spaceprint/total?label=downloads&color=2ea44f)](https://github.com/RaulCapelaru/Spaceprint/releases)
[![Built with Claude](https://img.shields.io/badge/Built%20with-Claude-D97757?logo=anthropic&logoColor=white)](https://claude.ai)
[![Support on Ko-fi](https://img.shields.io/badge/Support%20on-Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/raulcapelaru)

A free, open-source **disk analyzer** (TreeSize-style) and **program uninstaller** (Revo-style) for Windows, written in Rust. It shows the *real* footprint of every program, not just the size Windows reports. English and Romanian interface, Nord theme.

![Disk analyzer](docs/screenshots/disk.png)
![Programs](docs/screenshots/programs.png)
![Windows apps](docs/screenshots/apps.png)
<sub>Screenshots taken on a Windows 11 virtual machine.</sub>

## Video tutorial

<p align="center">
  <a href="https://www.youtube.com/watch?v=SSBO9nR4LEw">
    <img src="https://img.youtube.com/vi/SSBO9nR4LEw/maxresdefault.jpg" alt="Spaceprint video tutorial" width="100%">
  </a>
</p>

<p align="center"><a href="https://www.youtube.com/watch?v=SSBO9nR4LEw">Watch the tutorial on YouTube</a> (in Romanian)</p>

## Download
Get the latest `Spaceprint-…-windows-x64.zip` from the [Releases](https://github.com/RaulCapelaru/Spaceprint/releases) page, unzip it and run `Spaceprint.exe`. No installer and no Visual C++ Redistributable needed. Spaceprint works offline and never uploads anything.

> Windows may show a SmartScreen warning because the app is not code-signed yet. Choose *More info → Run anyway*.

## Build from source
```
git clone https://github.com/RaulCapelaru/Spaceprint
cd Spaceprint
cargo run --release -p spaceprint
```
Requires Rust (stable) and, on Windows, the Visual Studio Build Tools (C++ workload). Optional: `spaceprint C:\Folder` scans a folder immediately.

## Disk analyzer
Expandable tree table: size, % of parent, files, folders, last modified. Click headers to sort.
Side panel: largest files, file types. Right-click: show in Explorer, copy path, Recycle Bin.

- "What is this?": well-known Windows and developer folders (WinSxS, Temp, node_modules, pagefile.sys, ...) get a safety tag (Safe to clean / Be careful / Keep) and a short explanation
- Simulation mode: marks what would be deleted and shows how much space it would free, without touching anything

## Windows apps (Windows)
- Lists the apps that ship with Windows or your PC maker (Clipchamp, News, Xbox, Teams, Spotify, ...) with a risk tag: Safe to remove / Be careful / Protected
- Removes them for all users and from the Windows image; optionally marks them as deprovisioned so Windows does not reinstall them
- Protected components (Store, Security, Start, runtimes) are hidden and cannot be removed; Edge and WebView2 are never uninstalled
- Optional restore point and simulation mode; needs administrator rights

## Programs (Windows)
- Lists installed programs with their REAL footprint = install folder + data left in AppData/ProgramData/LocalLow
- Uninstall: optional restore point -> program's own uninstaller -> scan for leftovers (files, folders, registry)
- Leftovers go to the Recycle Bin; registry keys are exported to %APPDATA%\Spaceprint\backups\*.reg before deletion
- Batch uninstall: tick several programs, uninstall them one after another and review one combined list of leftovers
- Simulation mode previews the uninstall and the leftover cleanup without running anything
- Run as administrator for full cleanup (there is a "Restart as administrator" button)

## Support the project
Spaceprint is free and open source. If it saved you some disk space (or time), you can support its development:

[![Support on Ko-fi](https://img.shields.io/badge/Support%20on-Ko--fi-FF5E5B?logo=ko-fi&logoColor=white)](https://ko-fi.com/raulcapelaru)

<https://ko-fi.com/raulcapelaru> (card or PayPal, no account needed) — also available in the app via **♥ Support Spaceprint** in the sidebar.

## Safety
- Files and folders go to the Recycle Bin (only if Windows refuses it, e.g. for protected `LocalLow` folders, they are deleted permanently and the result says so); registry keys are exported to `%APPDATA%\Spaceprint\backups\*.reg` first.
- A system restore point can be created before each uninstall.
- Simulation mode previews everything without changing anything.

## Built with Claude
Spaceprint was designed and written by Raul Capelaru together with [Claude](https://claude.ai) (Anthropic) as an AI pair programmer.

## Contributing
See [CONTRIBUTING.md](CONTRIBUTING.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## License
[MIT](LICENSE) © 2026 Raul Capelaru
