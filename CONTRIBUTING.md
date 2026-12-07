# Contributing to Spaceprint

Thanks for your interest! Bug reports, ideas and pull requests are welcome.

## Reporting a bug
Open an issue with: your Windows version, what you did, what you expected and what happened (a screenshot helps). Spaceprint never uploads anything, so please do not include private paths you do not want to share.

## Building
You need Rust (stable) and, on Windows, the Visual Studio Build Tools (C++ workload).

```
cargo run --release -p spaceprint
cargo test
```

Windows-only code (registry, restore point, elevation) is compiled only on Windows; the disk analyzer and the logic tests also run on Linux/macOS.

## Pull requests
- Keep changes focused; one topic per PR.
- Run `cargo fmt` and `cargo test`, and make sure `cargo build` shows no new warnings.
- UI texts go through `tr(lang, "English", "Română")`, so both languages stay in sync.
- Never add code that deletes anything without going through the Recycle Bin or a backup, and keep Simulation mode side-effect free.
- This is a clean-room project: do not copy code from proprietary or incompatibly licensed software.

By contributing you agree that your work is released under the MIT license.
