//! "What is this folder?" – a small built-in knowledge base of well-known Windows and
//! developer folders, with a safety rating. Purely local, no network.

use crate::i18n::{tr, Lang};
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Safety {
    /// Rebuilt automatically; safe to clean.
    Safe,
    /// Holds user or app data; understand it before touching it.
    Caution,
    /// Needed by Windows or by installed programs; leave it alone.
    Keep,
}

#[derive(Clone, Copy, Debug)]
pub struct Info {
    pub safety: Safety,
    en: &'static str,
    ro: &'static str,
}

impl Info {
    pub fn text(&self, l: Lang) -> &'static str {
        tr(l, self.en, self.ro)
    }
    pub fn tag(&self, l: Lang) -> &'static str {
        match self.safety {
            Safety::Safe => tr(l, "Safe to clean", "Se poate curăța"),
            Safety::Caution => tr(l, "Be careful", "Atenție"),
            Safety::Keep => tr(l, "Keep", "Nu atinge"),
        }
    }
}

const fn i(safety: Safety, en: &'static str, ro: &'static str) -> Info {
    Info { safety, en, ro }
}

use Safety::{Caution, Keep, Safe};

/// Matched against the end of the normalized path (lower-case, `/` separators).
const BY_SUFFIX: &[(&str, Info)] = &[
    ("windows/winsxs", i(Keep, "Windows component store. Never delete it by hand; shrink it with 'DISM /Online /Cleanup-Image /StartComponentCleanup'.", "Magazia de componente Windows. Nu o șterge manual; o poți reduce cu „DISM /Online /Cleanup-Image /StartComponentCleanup”.")),
    ("windows/installer", i(Keep, "Cache of installer (MSI) files. Programs need it to repair or uninstall.", "Cache cu fișiere de instalare (MSI). Programele au nevoie de el pentru reparare sau dezinstalare.")),
    ("windows/softwaredistribution/download", i(Safe, "Downloaded Windows Update files. Windows re-downloads them if needed.", "Fișiere descărcate de Windows Update. Windows le descarcă din nou dacă e nevoie.")),
    ("windows/softwaredistribution", i(Caution, "Windows Update working folder. Clean only the 'Download' subfolder.", "Folderul de lucru Windows Update. Curăță doar subfolderul „Download”.")),
    ("windows/temp", i(Safe, "System temporary files.", "Fișiere temporare de sistem.")),
    ("windows/logs", i(Safe, "Windows log files. Safe to clean, but useful when diagnosing problems.", "Jurnale Windows. Se pot șterge, dar ajută la diagnosticarea problemelor.")),
    ("windows/prefetch", i(Caution, "Startup-speed hints. Rebuilt automatically; deleting gains little.", "Indicii pentru pornire rapidă. Se refac automat; ștergerea câștigă puțin.")),
    ("windows/minidump", i(Safe, "Small crash dumps from blue screens.", "Dump-uri mici după erori de tip ecran albastru.")),
    ("windows/system32/driverstore", i(Keep, "Driver store. Remove old drivers with 'pnputil', not by deleting files.", "Magazia de drivere. Elimină driverele vechi cu „pnputil”, nu ștergând fișiere.")),
    ("windows/system32", i(Keep, "Core Windows system files. Deleting anything here can make Windows unbootable.", "Fișiere esențiale Windows. Ștergerea lor poate face sistemul să nu mai pornească.")),
    ("windows/syswow64", i(Keep, "32-bit Windows system files. Required by Windows.", "Fișiere de sistem Windows pe 32 de biți. Necesare pentru Windows.")),
    ("windows/fonts", i(Keep, "Installed fonts.", "Fonturile instalate.")),
    ("windows/assembly", i(Keep, ".NET assembly cache. Required by .NET applications.", "Cache-ul de assembly-uri .NET. Necesar aplicațiilor .NET.")),
    ("windows/servicing", i(Keep, "Windows servicing stack used by updates and features.", "Componente de servire folosite de actualizări și funcții Windows.")),
    ("program files", i(Caution, "Installed 64-bit programs. Uninstall them from the Programs view instead of deleting folders.", "Programe instalate pe 64 de biți. Dezinstalează-le din secțiunea Programe, nu șterge foldere.")),
    ("program files (x86)", i(Caution, "Installed 32-bit programs. Uninstall them from the Programs view instead of deleting folders.", "Programe instalate pe 32 de biți. Dezinstalează-le din secțiunea Programe, nu șterge foldere.")),
    ("programdata", i(Caution, "Shared data of installed programs. Removing a subfolder can reset or break its program.", "Date comune ale programelor instalate. Ștergerea unui subfolder poate reseta sau strica programul.")),
    ("appdata/local/temp", i(Safe, "Temporary files of the current user. Programs recreate what they need.", "Fișiere temporare ale utilizatorului. Programele recreează ce au nevoie.")),
    ("appdata/local/microsoft/windows/inetcache", i(Safe, "Internet cache of Edge/IE and Windows components.", "Cache de internet pentru Edge/IE și componente Windows.")),
    ("appdata/local/microsoft/windows/explorer", i(Safe, "Thumbnail and icon caches. Rebuilt by Explorer.", "Cache de miniaturi și iconițe. Se reconstruiește de Explorer.")),
    ("appdata/local/d3dscache", i(Safe, "DirectX shader cache. Rebuilt by games and apps.", "Cache de shadere DirectX. Se reconstruiește de jocuri și aplicații.")),
    ("appdata/local/crashdumps", i(Safe, "Crash dumps of applications.", "Dump-uri după închideri neașteptate ale aplicațiilor.")),
    ("appdata/local/packages", i(Caution, "Data of Microsoft Store apps. Reset an app from Windows Settings rather than deleting its folder.", "Datele aplicațiilor din Microsoft Store. Resetează aplicația din Setări, nu șterge folderul.")),
    ("appdata/local/programs", i(Caution, "Programs installed for the current user only.", "Programe instalate doar pentru utilizatorul curent.")),
    ("appdata/local/microsoft/onedrive", i(Keep, "OneDrive settings and sync state.", "Setările și starea de sincronizare OneDrive.")),
    ("appdata/local/nuget", i(Safe, "NuGet package cache. Packages are downloaded again when needed.", "Cache de pachete NuGet. Pachetele se descarcă din nou la nevoie.")),
    ("appdata/local/pip/cache", i(Safe, "pip download cache.", "Cache de descărcări pip.")),
    ("appdata/local/google/chrome/user data", i(Caution, "Chrome profile: bookmarks, passwords, extensions. Only the cache subfolders are safe to clean.", "Profilul Chrome: marcaje, parole, extensii. Doar subfoldere de cache se pot curăța.")),
    ("appdata/local/microsoft/edge/user data", i(Caution, "Edge profile: bookmarks, passwords, extensions. Only the cache subfolders are safe to clean.", "Profilul Edge: marcaje, parole, extensii. Doar subfoldere de cache se pot curăța.")),
    ("appdata/local", i(Caution, "Per-user application data on this PC (caches, settings, local databases).", "Date de aplicații ale utilizatorului, doar pe acest PC (cache, setări, baze de date locale).")),
    ("appdata/roaming", i(Caution, "Per-user application settings and data that can follow you between PCs.", "Setări și date ale aplicațiilor care pot urma utilizatorul între PC-uri.")),
    ("appdata/locallow", i(Caution, "Low-integrity application data (browser plug-ins, some games).", "Date de aplicații cu integritate redusă (plug-in-uri de browser, unele jocuri).")),
    ("steamapps/shadercache", i(Safe, "Steam shader cache. Rebuilt when you play.", "Cache de shadere Steam. Se reconstruiește când joci.")),
    ("steamapps/common", i(Caution, "Installed Steam games. Uninstall them from Steam to keep your library consistent.", "Jocuri Steam instalate. Dezinstalează-le din Steam ca biblioteca să rămână consistentă.")),
    (".cargo/registry", i(Safe, "Downloaded Rust crates. Re-downloaded by cargo when needed.", "Crate-uri Rust descărcate. Cargo le descarcă din nou la nevoie.")),
    (".nuget/packages", i(Safe, "NuGet global packages cache.", "Cache global de pachete NuGet.")),
    (".m2/repository", i(Safe, "Maven local repository. Dependencies are downloaded again.", "Depozitul local Maven. Dependențele se descarcă din nou.")),
    ("npm-cache", i(Safe, "npm download cache.", "Cache de descărcări npm.")),
];

/// Matched against the last path component (lower-case).
const BY_NAME: &[(&str, Info)] = &[
    ("$recycle.bin", i(Caution, "The Recycle Bin. Empty it from Windows to really free the space.", "Coșul de reciclare. Golește-l din Windows ca să eliberezi spațiul.")),
    ("system volume information", i(Keep, "System Restore points and shadow copies. Manage them in System Protection settings.", "Puncte de restaurare și copii shadow. Gestionează-le din setările Protecția sistemului.")),
    ("windows.old", i(Safe, "Previous Windows installation kept after an upgrade. Remove it with Disk Cleanup.", "Instalarea Windows anterioară, păstrată după upgrade. Elimin-o cu Disk Cleanup.")),
    ("$windows.~bt", i(Safe, "Leftover files from a Windows upgrade.", "Fișiere rămase după un upgrade Windows.")),
    ("$windows.~ws", i(Safe, "Leftover Windows setup files.", "Fișiere rămase de la instalarea Windows.")),
    ("perflogs", i(Safe, "Performance logs, usually empty.", "Jurnale de performanță, de obicei goale.")),
    ("recovery", i(Keep, "Windows recovery environment.", "Mediul de recuperare Windows.")),
    ("msocache", i(Caution, "Old Microsoft Office installation cache.", "Cache de instalare vechi pentru Microsoft Office.")),
    ("node_modules", i(Safe, "JavaScript dependencies. Recreate them with 'npm install'.", "Dependențe JavaScript. Le recreezi cu „npm install”.")),
    ("__pycache__", i(Safe, "Python bytecode cache. Rebuilt automatically.", "Cache de bytecode Python. Se reconstruiește automat.")),
    (".git", i(Caution, "Git repository history. Deleting it loses all version history.", "Istoricul depozitului Git. Ștergerea pierde tot istoricul versiunilor.")),
    (".gradle", i(Safe, "Gradle caches. Downloaded again by the next build.", "Cache Gradle. Se descarcă din nou la următorul build.")),
    (".venv", i(Caution, "Python virtual environment. Can be recreated if you have a requirements file.", "Mediu virtual Python. Se poate recrea dacă ai un fișier requirements.")),
    ("venv", i(Caution, "Python virtual environment. Can be recreated if you have a requirements file.", "Mediu virtual Python. Se poate recrea dacă ai un fișier requirements.")),
    (".cache", i(Safe, "Application cache. Tools rebuild it when needed.", "Cache de aplicații. Uneltele îl reconstruiesc la nevoie.")),
    ("code cache", i(Safe, "Browser/Electron code cache. Rebuilt automatically.", "Cache de cod pentru browser/Electron. Se reconstruiește automat.")),
    ("gpucache", i(Safe, "Browser/Electron GPU cache. Rebuilt automatically.", "Cache GPU pentru browser/Electron. Se reconstruiește automat.")),
    ("shadercache", i(Safe, "Shader cache. Rebuilt automatically.", "Cache de shadere. Se reconstruiește automat.")),
    ("grshadercache", i(Safe, "Browser shader cache. Rebuilt automatically.", "Cache de shadere al browserului. Se reconstruiește automat.")),
    // files
    ("pagefile.sys", i(Keep, "Windows virtual memory (page file). Change it in System > Advanced > Performance.", "Memoria virtuală Windows (page file). O schimbi din System > Advanced > Performance.")),
    ("swapfile.sys", i(Keep, "Windows swap file for modern apps. Managed together with the page file.", "Fișier swap Windows pentru aplicații moderne. Se gestionează împreună cu page file.")),
    ("hiberfil.sys", i(Caution, "Hibernation and Fast Startup file. Remove it with 'powercfg /h off' if you do not use hibernation.", "Fișierul de hibernare și Fast Startup. Îl elimini cu „powercfg /h off” dacă nu folosești hibernarea.")),
    ("memory.dmp", i(Safe, "Full memory dump after a system crash.", "Dump complet de memorie după un crash de sistem.")),
    ("ext4.vhdx", i(Caution, "Virtual disk of a WSL Linux distribution. Contains that distro's files.", "Discul virtual al unei distribuții Linux din WSL. Conține fișierele acelei distribuții.")),
    ("docker_data.vhdx", i(Caution, "Docker Desktop virtual disk: images, containers and volumes.", "Discul virtual Docker Desktop: imagini, containere și volume.")),
];

fn normalize(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase()
}

/// Look up an explanation for a folder or file path.
pub fn explain(p: &Path) -> Option<Info> {
    let n = normalize(p);
    // The Windows folder itself: "c:/windows".
    if n.len() == 10 && n.ends_with(":/windows") {
        return Some(i(Keep, "The Windows installation folder. Do not delete or move anything here manually.", "Folderul instalării Windows. Nu șterge și nu muta nimic manual de aici."));
    }
    for (suffix, info) in BY_SUFFIX {
        if n == *suffix || (n.ends_with(suffix) && n.as_bytes()[n.len() - suffix.len() - 1] == b'/') {
            return Some(*info);
        }
    }
    let name = n.rsplit('/').next().unwrap_or("");
    for (key, info) in BY_NAME {
        if name == *key {
            return Some(*info);
        }
    }
    // Rust build output: a `target` folder next to a Cargo.toml.
    if name == "target" && p.parent().map_or(false, |d| d.join("Cargo.toml").exists()) {
        return Some(i(Safe, "Rust build output. Recreated by 'cargo build'.", "Rezultatele build-ului Rust. Se recreează cu „cargo build”."));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn known_folders() {
        let w = explain(&PathBuf::from(r"C:\Windows\WinSxS")).unwrap();
        assert_eq!(w.safety, Safety::Keep);
        let t = explain(&PathBuf::from(r"C:\Users\Raul\AppData\Local\Temp")).unwrap();
        assert_eq!(t.safety, Safety::Safe);
        let d = explain(&PathBuf::from("/home/x/proj/node_modules")).unwrap();
        assert_eq!(d.safety, Safety::Safe);
        assert_eq!(explain(&PathBuf::from(r"C:\Windows")).unwrap().safety, Safety::Keep);
    }

    #[test]
    fn longest_rule_wins_and_unknown_is_none() {
        // 'appdata/local/temp' must win over the generic 'appdata/local'.
        let t = explain(&PathBuf::from(r"D:\Users\a\AppData\Local\Temp")).unwrap();
        assert_eq!(t.safety, Safety::Safe);
        assert!(explain(&PathBuf::from(r"C:\Users\a\Documents\Holiday")).is_none());
        // "windows" in a deeper path must not match the Windows folder rule.
        assert!(explain(&PathBuf::from(r"C:\Users\a\windows")).is_none());
    }
}
