# Changelog

All notable changes to this project are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.2.0] - 2026-12-16

### Added
- Windows apps view: lists apps that ship with Windows or the PC maker (Appx/MSIX), removes them for all users and from the Windows image, and can mark them as deprovisioned so Windows does not reinstall them. Protected components (Store, Security, Start, runtimes) are hidden and cannot be removed. Restore point and simulation mode included.
- Microsoft Edge and WebView2 are marked as Windows components: uninstalling them is disabled.

### Changed
- Support link now points to https://ko-fi.com/raulcapelaru.

### Fixed
- Leftover folders that the Recycle Bin refuses (for example `AppData\LocalLow\...`) are now deleted permanently as a fallback, and the result says so.

## [0.1.0] - 2026-12-07

First public release.

### Added
- Disk analyzer: fast parallel scan, expandable tree table (size, % of parent, files, last modified), sorting, search, largest files, file-type breakdown.
- "What is this?" explanations with safety tags (Safe to clean / Be careful / Keep) for well-known Windows and developer folders.
- Simulation mode for both views: preview what would be deleted or uninstalled, change nothing.
- Programs view: installed programs ranked by real footprint (install folder plus data in AppData, ProgramData and LocalLow), compared with the size Windows reports.
- Uninstaller: optional system restore point, the program's own uninstaller, then a scan for leftover files, folders and registry keys.
- Batch uninstall with one combined list of leftovers.
- Leftovers go to the Recycle Bin; registry keys are exported to `.reg` backups before deletion.
- Known data locations for browsers (Edge, Chrome, Brave, Firefox, Opera, Vivaldi); profiles are listed but never pre-checked.
- English and Romanian interface, Nord theme.
