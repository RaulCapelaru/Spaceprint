#![cfg_attr(not(windows), allow(dead_code))]
//! Installed-program discovery, "real footprint" analysis and Revo-style leftover cleanup.
//!
//! Everything that touches the Windows registry lives in the `reg` module at the bottom;
//! the matching / analysis logic is plain, cross-platform Rust and is unit-tested.

use spaceprint_core::scan;
use std::fs;
use std::path::{Path, PathBuf};

// ───────────────────────────── data model ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hive {
    Machine64,
    Machine32,
    User,
}

#[derive(Clone, Debug)]
pub struct Program {
    /// Registry key name under ...\Uninstall
    pub id: String,
    pub hive: Hive,
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub install_location: Option<PathBuf>,
    pub uninstall: Option<String>,
    pub quiet_uninstall: Option<String>,
    /// "EstimatedSize" as reported by the installer, in bytes (0 = not reported).
    pub reported_size: u64,
    pub install_date: String,
}

impl Program {
    /// Windows components that are in use by the system and must not be removed (Edge, WebView2).
    pub fn is_system_component(&self) -> bool {
        let n = self.name.to_lowercase();
        n.contains("microsoft edge") || n.contains("webview2")
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Confidence {
    Medium,
    High,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RegRoot {
    Hklm,
    Hkcu,
}

#[derive(Clone, Debug)]
pub enum Target {
    Path(PathBuf),
    Reg { root: RegRoot, key: String },
}

#[derive(Clone, Debug)]
pub struct Leftover {
    pub target: Target,
    pub size: u64,
    pub confidence: Confidence,
    pub checked: bool,
}

impl Leftover {
    pub fn display(&self) -> String {
        match &self.target {
            Target::Path(p) => p.display().to_string(),
            Target::Reg { root, key } => format!("{}\\{}", root_name(*root), key),
        }
    }
    pub fn is_registry(&self) -> bool {
        matches!(self.target, Target::Reg { .. })
    }
}

fn root_name(r: RegRoot) -> &'static str {
    match r {
        RegRoot::Hklm => "HKLM",
        RegRoot::Hkcu => "HKCU",
    }
}

/// How much disk space a program really uses: its install folder plus the data folders it
/// left in AppData / ProgramData / LocalLow etc.
#[derive(Default, Clone, Debug)]
pub struct Footprint {
    pub install: u64,
    pub data: u64,
    pub items: Vec<(PathBuf, u64)>,
}

impl Footprint {
    pub fn total(&self) -> u64 {
        self.install + self.data
    }
}

// ───────────────────────────── name matching ─────────────────────────────

/// Lower-case alphanumerics only.
pub fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

const ARCH_WORDS: &[&str] = &["x64", "x86", "64-bit", "32-bit", "64bit", "32bit", "(x64)", "(x86)"];
const COMPANY_WORDS: &[&str] = &[
    "inc", "inc.", "ltd", "ltd.", "llc", "corp", "corp.", "corporation", "co.", "co", "gmbh", "limited", "the",
    "foundation", "team", "project", "software", "technologies", "solutions",
];
const GENERIC: &[&str] = &[
    "microsoft", "windows", "office", "google", "intel", "nvidia", "amd", "java", "visual", "runtime", "update",
    "driver", "drivers", "redistributable", "tools", "setup", "installer", "software", "system", "app", "apps",
    "common", "data", "program",
];

/// Significant words of a display name: no versions, architecture tags or parenthesised text.
fn core_tokens(name: &str) -> Vec<String> {
    let mut cleaned = String::new();
    let mut depth = 0;
    for ch in name.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            _ if depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }
    cleaned
        .split_whitespace()
        .filter(|t| {
            let l = t.to_lowercase();
            let versionish = t.chars().any(|c| c.is_ascii_digit()) && t.contains('.');
            !versionish && !ARCH_WORDS.contains(&l.as_str())
        })
        .map(norm)
        .filter(|t| !t.is_empty())
        .collect()
}

/// Display name without versions, architecture tags and parenthesised text, normalised.
#[cfg(test)]
pub fn core_name(name: &str) -> String {
    core_tokens(name).concat()
}

/// Publisher without "Inc", "Ltd" ... normalised.
pub fn publisher_key(p: &str) -> String {
    let kept: Vec<&str> = p
        .split_whitespace()
        .filter(|t| !COMPANY_WORDS.contains(&t.to_lowercase().as_str()))
        .collect();
    norm(&kept.join(" "))
}

pub struct Matcher {
    core: String,
    publisher: String,
}

impl Matcher {
    /// None when the program name is too short / generic to match safely.
    pub fn new(p: &Program) -> Option<Matcher> {
        let tokens = core_tokens(&p.name);
        let core = tokens.concat();
        if core.chars().count() < 4 || tokens.iter().all(|t| GENERIC.contains(&t.as_str())) {
            return None;
        }
        Some(Matcher { core, publisher: publisher_key(&p.publisher) })
    }

    pub fn name_match(&self, dir_name: &str) -> Option<Confidence> {
        let n = norm(dir_name);
        if n.is_empty() {
            return None;
        }
        if n == self.core {
            return Some(Confidence::High);
        }
        if self.core.len() >= 5 && n.contains(&self.core) {
            return Some(Confidence::Medium);
        }
        if n.len() >= 5 && self.core.contains(&n) && !GENERIC.contains(&n.as_str()) {
            return Some(Confidence::Medium);
        }
        None
    }

    /// True when a folder/key looks like the vendor's container (e.g. "BraveSoftware").
    pub fn publisher_match(&self, dir_name: &str) -> bool {
        if self.publisher.len() < 4 || GENERIC.contains(&self.publisher.as_str()) {
            return false;
        }
        let n = norm(dir_name);
        n == self.publisher || (n.len() >= 4 && n.contains(&self.publisher))
    }
}

// ───────────────────────────── path safety & roots ─────────────────────────────

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string()
}

/// `p` equals `root` or lies below it (case-insensitive).
pub fn within(p: &Path, root: &Path) -> bool {
    let (lp, lr) = (lower(p), lower(root));
    lp == lr || lp.starts_with(&format!("{lr}\\"))
}

/// Never touch drive roots, system folders, the user profile or the well-known container folders.
pub fn is_safe_dir(p: &Path) -> bool {
    // e.g. "c:\\program files\\foo" -> 3 segments; drive roots and top-level folders are refused.
    if lower(p).split('\\').filter(|s| !s.is_empty()).count() < 3 {
        return false;
    }
    for n in ["SystemRoot", "windir"] {
        if let Some(w) = env_path(n) {
            if within(p, &w) {
                return false;
            }
        }
    }
    for n in [
        "USERPROFILE", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData", "APPDATA",
        "LOCALAPPDATA", "SystemDrive", "PUBLIC",
    ] {
        if let Some(r) = env_path(n) {
            if lower(p) == lower(&r) {
                return false;
            }
        }
    }
    true
}

fn data_roots() -> Vec<PathBuf> {
    let mut v = vec![];
    for n in ["ProgramData", "APPDATA", "LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = env_path(n) {
            v.push(p);
        }
    }
    if let Some(l) = env_path("LOCALAPPDATA") {
        v.push(l.join("Programs"));
        if let Some(up) = l.parent() {
            v.push(up.join("LocalLow"));
        }
    }
    v.sort();
    v.dedup();
    v
}

fn shortcut_roots() -> Vec<PathBuf> {
    let mut v = vec![];
    for n in ["APPDATA", "ProgramData"] {
        if let Some(p) = env_path(n) {
            v.push(p.join("Microsoft").join("Windows").join("Start Menu").join("Programs"));
        }
    }
    v
}

fn dedup_nested(mut v: Vec<(PathBuf, Confidence)>) -> Vec<(PathBuf, Confidence)> {
    v.sort_by_key(|(p, _)| p.components().count());
    let mut out: Vec<(PathBuf, Confidence)> = vec![];
    for (p, c) in v {
        if let Some(existing) = out.iter_mut().find(|(q, _)| within(&p, q)) {
            if within(&existing.0, &p) && c > existing.1 {
                existing.1 = c; // identical path seen again with higher confidence
            }
            continue;
        }
        out.push((p, c));
    }
    out
}

/// Existing files/folders that belong to the program (install folder, AppData, Start Menu ...).
pub fn find_paths(p: &Program) -> Vec<(PathBuf, Confidence)> {
    let mut out: Vec<(PathBuf, Confidence)> = vec![];
    if let Some(loc) = &p.install_location {
        if loc.exists() && is_safe_dir(loc) {
            out.push((loc.clone(), Confidence::High));
        }
    }
    let Some(m) = Matcher::new(p) else {
        return dedup_nested(out);
    };
    for root in data_roots() {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            if !path.is_dir() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if let Some(c) = m.name_match(&name) {
                out.push((path, c));
            } else if m.publisher_match(&name) {
                if let Ok(rd2) = fs::read_dir(&path) {
                    for e2 in rd2.flatten() {
                        let p2 = e2.path();
                        if p2.is_dir() {
                            if let Some(c) = m.name_match(&e2.file_name().to_string_lossy()) {
                                out.push((p2, c));
                            }
                        }
                    }
                }
            }
        }
    }
    for root in shortcut_roots() {
        let Ok(rd) = fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let path = e.path();
            let label = if path.is_dir() {
                e.file_name().to_string_lossy().into_owned()
            } else {
                path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
            };
            if let Some(c) = m.name_match(&label) {
                out.push((path, c));
            }
        }
    }
    dedup_nested(out)
}

/// Data folders of well-known apps whose names are too generic to match automatically
/// (e.g. "Microsoft Edge" keeps its profile in `Microsoft\Edge`). Only existing, safe paths.
pub fn known_paths(p: &Program) -> Vec<PathBuf> {
    let n = p.name.to_lowercase();
    // (name must contain, name must not contain, env var, sub path)
    const RULES: &[(&str, &str, &str, &str)] = &[
        ("microsoft edge", "webview", "LOCALAPPDATA", "Microsoft\\Edge"),
        ("microsoft edge", "webview", "ProgramFiles(x86)", "Microsoft\\EdgeCore"),
        ("google chrome", "", "LOCALAPPDATA", "Google\\Chrome"),
        ("brave", "", "LOCALAPPDATA", "BraveSoftware"),
        ("mozilla firefox", "", "APPDATA", "Mozilla\\Firefox"),
        ("mozilla firefox", "", "LOCALAPPDATA", "Mozilla\\Firefox"),
        ("opera", "", "APPDATA", "Opera Software"),
        ("opera", "", "LOCALAPPDATA", "Opera Software"),
        ("vivaldi", "", "LOCALAPPDATA", "Vivaldi"),
    ];
    let mut out = vec![];
    for (has, not, var, sub) in RULES {
        if n.contains(has) && (not.is_empty() || !n.contains(not)) {
            if let Some(base) = env_path(var) {
                let path = base.join(sub);
                if path.is_dir() && is_safe_dir(&path) {
                    out.push(path);
                }
            }
        }
    }
    out
}

/// Sizes of the install folder and of the data it keeps elsewhere.
pub fn footprint(p: &Program) -> Footprint {
    let mut f = Footprint::default();
    let install = p.install_location.clone().filter(|l| l.exists() && is_safe_dir(l));
    if let Some(l) = &install {
        f.install = scan(l).size;
        f.items.push((l.clone(), f.install));
    }
    for (path, c) in find_paths(p) {
        if c != Confidence::High {
            continue;
        }
        if let Some(l) = &install {
            if within(&path, l) {
                continue;
            }
        }
        let sz = scan(&path).size;
        f.data += sz;
        f.items.push((path, sz));
    }
    for path in known_paths(p) {
        if f.items.iter().any(|(q, _)| within(&path, q) || within(q, &path)) {
            continue;
        }
        let sz = scan(&path).size;
        f.data += sz;
        f.items.push((path, sz));
    }
    f.items.sort_by(|a, b| b.1.cmp(&a.1));
    f
}

/// Everything that is still around after (or instead of) an uninstall.
pub fn find_leftovers(p: &Program) -> Vec<Leftover> {
    let mut v: Vec<Leftover> = find_paths(p)
        .into_iter()
        .map(|(path, c)| Leftover {
            size: scan(&path).size,
            target: Target::Path(path),
            confidence: c,
            checked: c == Confidence::High,
        })
        .collect();
    for path in known_paths(p) {
        if v.iter().any(|l| matches!(&l.target, Target::Path(q) if within(&path, q) || within(q, &path))) {
            continue;
        }
        // browser profiles hold bookmarks and passwords: listed, but never pre-checked
        v.push(Leftover { size: scan(&path).size, target: Target::Path(path), confidence: Confidence::Medium, checked: false });
    }
    for (root, key, c) in reg::find_keys(p) {
        v.push(Leftover { target: Target::Reg { root, key }, size: 0, confidence: c, checked: c == Confidence::High });
    }
    v.sort_by(|a, b| b.confidence.cmp(&a.confidence).then(a.is_registry().cmp(&b.is_registry())).then(b.size.cmp(&a.size)));
    v
}

// ───────────────────────────── actions ─────────────────────────────

pub fn backup_dir() -> PathBuf {
    let base = env_path("APPDATA").or_else(|| env_path("HOME")).unwrap_or_else(std::env::temp_dir);
    base.join("Spaceprint").join("backups")
}

/// Remove a file/folder even when the Recycle Bin refuses it (protected / low-integrity folders such
/// as `AppData\LocalLow`): clears read-only flags, then deletes permanently.
fn force_remove(p: &Path) -> std::io::Result<()> {
    fn unlock(p: &Path) {
        if let Ok(m) = fs::symlink_metadata(p) {
            let mut perm = m.permissions();
            if perm.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = fs::set_permissions(p, perm);
            }
            if m.is_dir() {
                if let Ok(rd) = fs::read_dir(p) {
                    for e in rd.flatten() {
                        unlock(&e.path());
                    }
                }
            }
        }
    }
    unlock(p);
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(p),
        Ok(_) => fs::remove_file(p),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Move a folder/file to the Recycle Bin, or back up (.reg) and delete a registry key.
/// Returns `Ok(true)` when the item had to be deleted permanently because the Recycle Bin failed.
pub fn delete_leftover(l: &Leftover) -> Result<bool, String> {
    match &l.target {
        Target::Path(p) => match trash::delete(p) {
            Ok(()) => Ok(false),
            Err(e) => {
                if !is_safe_dir(p) {
                    return Err(e.to_string());
                }
                force_remove(p).map(|_| true).map_err(|e2| format!("{e2} ({e})"))
            }
        },
        Target::Reg { root, key } => {
            let dir = backup_dir();
            let _ = fs::create_dir_all(&dir);
            let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
            let safe: String = key.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
            let file = dir.join(format!("{stamp}_{safe}.reg"));
            reg::export(*root, key, &file)?;
            reg::delete(*root, key).map(|_| false).map_err(|e| e.to_string())
        }
    }
}

/// `MsiExec /I{GUID}` opens the *modify* dialog; we want the real uninstall.
pub fn fix_msi(cmd: &str) -> String {
    if cmd.to_lowercase().contains("msiexec") {
        cmd.replace("/I{", "/X{").replace("/i{", "/X{")
    } else {
        cmd.to_string()
    }
}

#[cfg(windows)]
pub fn run_uninstaller(cmd: &str) -> Result<i32, String> {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new("cmd");
    c.raw_arg(format!("/S /C \"{}\"", fix_msi(cmd)));
    let st = c.status().map_err(|e| e.to_string())?;
    Ok(st.code().unwrap_or(-1))
}

#[cfg(not(windows))]
pub fn run_uninstaller(_cmd: &str) -> Result<i32, String> {
    Err("Uninstalling programs is only available on Windows.".into())
}

#[cfg(windows)]
pub fn create_restore_point(name: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let safe: String = name.chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect();
    let desc = format!("Spaceprint - before uninstalling {safe}");
    // Turn System Protection on if it is off, lift the "one restore point per 24 h"
    // throttle for this call, create the point and verify that it really exists.
    let ps = format!(
        "$ErrorActionPreference='Stop'; \
         $k='HKLM:\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\SystemRestore'; \
         Enable-ComputerRestore -Drive ($env:SystemDrive + '\\'); \
         New-ItemProperty -Path $k -Name SystemRestorePointCreationFrequency -Value 0 -PropertyType DWord -Force | Out-Null; \
         try {{ Checkpoint-Computer -Description '{desc}' -RestorePointType APPLICATION_UNINSTALL -WarningAction Stop }} \
         finally {{ Remove-ItemProperty -Path $k -Name SystemRestorePointCreationFrequency -ErrorAction SilentlyContinue }}; \
         if (-not (Get-ComputerRestorePoint | Where-Object {{ $_.Description -eq '{desc}' }})) {{ throw 'The restore point was not created.' }}"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(err.lines().find(|l| !l.trim().is_empty()).unwrap_or("unknown error").trim().to_string())
    }
}

#[cfg(not(windows))]
pub fn create_restore_point(_name: &str) -> Result<(), String> {
    Err("Restore points are only available on Windows.".into())
}

/// Running with administrator rights? (`fltmc` only succeeds when elevated.)
#[cfg(windows)]
pub fn is_elevated() -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("fltmc")
        .creation_flags(0x0800_0000)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    true
}

/// Start an elevated copy of this program. Returns Ok(()) if the user accepted the UAC prompt.
#[cfg(windows)]
pub fn relaunch_as_admin() -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let ps = format!("Start-Process -FilePath '{}' -Verb RunAs -ErrorAction Stop", exe.display().to_string().replace('\'', "''"));
    let st = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
        .creation_flags(0x0800_0000)
        .status()
        .map_err(|e| e.to_string())?;
    if st.success() {
        Ok(())
    } else {
        Err("Elevation was cancelled.".into())
    }
}

#[cfg(not(windows))]
pub fn relaunch_as_admin() -> Result<(), String> {
    Err("Only available on Windows.".into())
}

pub fn load_programs() -> Vec<Program> {
    #[cfg(debug_assertions)]
    if std::env::var_os("SPACEPRINT_DEMO").is_some() {
        return demo_programs();
    }
    reg::load_programs()
}

/// Debug-builds only (`SPACEPRINT_DEMO=1`): fake entries for trying the UI on non-Windows machines.
#[cfg(debug_assertions)]
fn demo_programs() -> Vec<Program> {
    let mk = |n: &str, v: &str, p: &str, loc: &str, kb: u64, d: &str| Program {
        id: n.into(),
        hive: Hive::Machine64,
        name: n.into(),
        version: v.into(),
        publisher: p.into(),
        install_location: Some(PathBuf::from(loc)),
        uninstall: Some("true".into()),
        quiet_uninstall: Some("true".into()),
        reported_size: kb * 1024,
        install_date: d.into(),
    };
    vec![
        mk("LLVM Toolchain", "18.1.3", "LLVM Foundation", "/usr/lib/llvm-18", 380_000, "2025-03-14"),
        mk("LibreOffice", "7.6.4", "The Document Foundation", "/usr/lib/libreoffice", 300_000, "2025-01-02"),
        mk("Python 3.13", "3.13.1", "Python Software Foundation", "/usr/lib/python3.13", 0, "2024-11-20"),
        mk("OpenJDK 21", "21.0.5", "Eclipse Adoptium", "/usr/lib/jvm", 285_000, "2024-09-30"),
        mk("PostgreSQL 16", "16.4", "PostgreSQL Global Development Group", "/usr/lib/postgresql", 40_000, "2024-08-01"),
    ]
}

// ───────────────────────────── registry access ─────────────────────────────

#[cfg(windows)]
mod reg {
    use super::*;
    use winreg::enums::*;
    use winreg::RegKey;

    const UNINSTALL: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall";
    const SKIP_TOP: [&str; 9] =
        ["microsoft", "classes", "policies", "wow6432node", "clients", "registeredapplications", "odbc", "windows", "javasoft"];

    fn root_key(r: RegRoot) -> RegKey {
        RegKey::predef(match r {
            RegRoot::Hklm => HKEY_LOCAL_MACHINE,
            RegRoot::Hkcu => HKEY_CURRENT_USER,
        })
    }

    fn subkeys(r: RegRoot, path: &str) -> Vec<String> {
        root_key(r)
            .open_subkey_with_flags(path, KEY_READ)
            .map(|k| k.enum_keys().filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    fn exists(r: RegRoot, path: &str) -> bool {
        root_key(r).open_subkey_with_flags(path, KEY_READ).is_ok()
    }

    pub fn delete(r: RegRoot, path: &str) -> std::io::Result<()> {
        match path.rsplit_once('\\') {
            Some((parent, name)) => root_key(r).open_subkey_with_flags(parent, KEY_ALL_ACCESS)?.delete_subkey_all(name),
            None => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "refusing to delete a top-level key")),
        }
    }

    pub fn export(r: RegRoot, path: &str, file: &Path) -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        let full = format!("{}\\{}", root_name(r), path);
        let out = std::process::Command::new("reg")
            .arg("export")
            .arg(&full)
            .arg(file)
            .arg("/y")
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("reg export failed: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }

    pub fn find_keys(p: &Program) -> Vec<(RegRoot, String, Confidence)> {
        let mut out = vec![];
        // The program's own uninstall entry, if it is still there.
        let (root, own) = match p.hive {
            Hive::Machine64 => (RegRoot::Hklm, format!("{UNINSTALL}\\{}", p.id)),
            Hive::Machine32 => (RegRoot::Hklm, format!("SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", p.id)),
            Hive::User => (RegRoot::Hkcu, format!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{}", p.id)),
        };
        if exists(root, &own) {
            out.push((root, own, Confidence::High));
        }
        let Some(m) = Matcher::new(p) else { return out };
        for (r, base) in [
            (RegRoot::Hkcu, "Software"),
            (RegRoot::Hklm, "SOFTWARE"),
            (RegRoot::Hklm, "SOFTWARE\\WOW6432Node"),
        ] {
            for name in subkeys(r, base) {
                if SKIP_TOP.contains(&name.to_lowercase().as_str()) {
                    continue;
                }
                if let Some(c) = m.name_match(&name) {
                    out.push((r, format!("{base}\\{name}"), c));
                } else if m.publisher_match(&name) {
                    let vendor = format!("{base}\\{name}");
                    for child in subkeys(r, &vendor) {
                        if let Some(c) = m.name_match(&child) {
                            out.push((r, format!("{vendor}\\{child}"), c));
                        }
                    }
                }
            }
        }
        out
    }

    fn text(k: &RegKey, name: &str) -> String {
        k.get_value::<String, _>(name).unwrap_or_default().trim().to_string()
    }

    pub fn load_programs() -> Vec<Program> {
        let sources = [
            (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_64KEY, Hive::Machine64),
            (HKEY_LOCAL_MACHINE, KEY_READ | KEY_WOW64_32KEY, Hive::Machine32),
            (HKEY_CURRENT_USER, KEY_READ, Hive::User),
        ];
        let mut out: Vec<Program> = vec![];
        for (hk, flags, hive) in sources {
            let Ok(base) = RegKey::predef(hk).open_subkey_with_flags(UNINSTALL, flags) else { continue };
            for id in base.enum_keys().filter_map(|x| x.ok()) {
                let Ok(k) = base.open_subkey_with_flags(&id, KEY_READ) else { continue };
                let name = text(&k, "DisplayName");
                if name.is_empty() || k.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1 {
                    continue;
                }
                if !text(&k, "ParentKeyName").is_empty() {
                    continue;
                }
                let rel = text(&k, "ReleaseType");
                if ["Update", "Hotfix", "Security Update", "Update Rollup", "ServicePack"].contains(&rel.as_str()) {
                    continue;
                }
                let uninstall = Some(text(&k, "UninstallString")).filter(|s| !s.is_empty());
                let quiet = Some(text(&k, "QuietUninstallString")).filter(|s| !s.is_empty());
                if uninstall.is_none() && quiet.is_none() {
                    continue;
                }
                let version = text(&k, "DisplayVersion");
                let publisher = text(&k, "Publisher");
                if out.iter().any(|p| p.name == name && p.version == version && p.publisher == publisher) {
                    continue;
                }
                let loc = text(&k, "InstallLocation").trim_matches('"').to_string();
                let d = text(&k, "InstallDate");
                let install_date = if d.len() == 8 && d.chars().all(|c| c.is_ascii_digit()) {
                    format!("{}-{}-{}", &d[0..4], &d[4..6], &d[6..8])
                } else {
                    String::new()
                };
                out.push(Program {
                    id,
                    hive,
                    name,
                    version,
                    publisher,
                    install_location: if loc.is_empty() { None } else { Some(PathBuf::from(loc)) },
                    uninstall,
                    quiet_uninstall: quiet,
                    reported_size: k.get_value::<u32, _>("EstimatedSize").unwrap_or(0) as u64 * 1024,
                    install_date,
                });
            }
        }
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        out
    }
}

#[cfg(not(windows))]
mod reg {
    use super::*;
    pub fn find_keys(_p: &Program) -> Vec<(RegRoot, String, Confidence)> {
        vec![]
    }
    pub fn export(_r: RegRoot, _path: &str, _file: &Path) -> Result<(), String> {
        Err("Registry access is only available on Windows.".into())
    }
    pub fn delete(_r: RegRoot, _path: &str) -> std::io::Result<()> {
        Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "Registry access is only available on Windows."))
    }
    pub fn load_programs() -> Vec<Program> {
        vec![]
    }
}

// ───────────────────────────── tests ─────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    fn prog(name: &str, publisher: &str, loc: Option<PathBuf>) -> Program {
        Program {
            id: "x".into(),
            hive: Hive::Machine64,
            name: name.into(),
            version: String::new(),
            publisher: publisher.into(),
            install_location: loc,
            uninstall: Some("x".into()),
            quiet_uninstall: None,
            reported_size: 0,
            install_date: String::new(),
        }
    }

    #[test]
    fn core_names() {
        assert_eq!(core_name("Mozilla Firefox (x64 en-US)"), "mozillafirefox");
        assert_eq!(core_name("7-Zip 24.08 (x64)"), "7zip");
        assert_eq!(core_name("Foo Bar 1.2.3 (x64)"), "foobar");
        assert_eq!(core_name("Notepad++ (64-bit x64)"), "notepad");
        assert_eq!(publisher_key("Brave Software Inc."), "brave");
    }

    #[test]
    fn matching() {
        let m = Matcher::new(&prog("Foo Bar 1.2.3 (x64)", "Acme Inc", None)).unwrap();
        assert_eq!(m.name_match("Foo Bar"), Some(Confidence::High));
        assert_eq!(m.name_match("foo-bar"), Some(Confidence::High));
        assert_eq!(m.name_match("Foo Bar Helper"), Some(Confidence::Medium));
        assert_eq!(m.name_match("Something"), None);
        assert!(m.publisher_match("Acme"));
        assert!(!m.publisher_match("Other"));
        // Generic / short names are never matched.
        assert!(Matcher::new(&prog("Microsoft Windows", "Microsoft", None)).is_none());
        assert!(Matcher::new(&prog("Go", "Google", None)).is_none());
    }

    #[test]
    fn safe_dirs() {
        assert!(!is_safe_dir(Path::new("C:\\")));
        assert!(!is_safe_dir(Path::new("C:\\Program Files")));
        assert!(is_safe_dir(Path::new("C:\\Program Files\\Foo")));
        assert!(is_safe_dir(Path::new("D:\\Games\\Foo")));
        assert!(!is_safe_dir(Path::new("D:\\Games")));
    }

    #[test]
    fn msi_fix() {
        assert_eq!(fix_msi("MsiExec.exe /I{ABC}"), "MsiExec.exe /X{ABC}");
        assert_eq!(fix_msi("\"C:\\x\\unins000.exe\" /I{ABC}"), "\"C:\\x\\unins000.exe\" /I{ABC}");
    }

    #[test]
    fn finds_and_measures_data_folders() {
        let base = std::env::temp_dir().join(format!("dm_unin_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let roaming = base.join("Roaming");
        let local = base.join("Local");
        fs::create_dir_all(roaming.join("Foo Bar")).unwrap();
        fs::write(roaming.join("Foo Bar").join("cfg.json"), vec![0u8; 700]).unwrap();
        fs::create_dir_all(local.join("Acme").join("FooBar")).unwrap();
        fs::write(local.join("Acme").join("FooBar").join("cache"), vec![0u8; 300]).unwrap();
        fs::create_dir_all(local.join("Unrelated")).unwrap();
        fs::write(local.join("Unrelated").join("keep"), b"x").unwrap();
        let inst = base.join("Apps").join("Foo Bar App");
        fs::create_dir_all(&inst).unwrap();
        fs::write(inst.join("app.exe"), vec![0u8; 5000]).unwrap();

        std::env::set_var("APPDATA", &roaming);
        std::env::set_var("LOCALAPPDATA", &local);
        std::env::set_var("ProgramData", base.join("nothing"));

        let p = prog("Foo Bar 1.2.3 (x64)", "Acme Inc", Some(inst.clone()));
        let paths = find_paths(&p);
        let names: Vec<String> = paths.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert!(names.contains(&"Foo Bar".to_string()), "{names:?}");
        assert!(names.contains(&"FooBar".to_string()), "{names:?}");
        assert!(!names.contains(&"Unrelated".to_string()));
        let f = footprint(&p);
        assert_eq!(f.install, 5000);
        assert_eq!(f.data, 1000);
        assert_eq!(f.total(), 6000);
        fs::remove_dir_all(&base).unwrap();
    }
}
