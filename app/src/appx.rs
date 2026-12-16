//! Windows apps (Appx/MSIX): the apps that ship with Windows or were pushed by the OEM / Microsoft.
//!
//! Removing one for real takes three steps, all done by PowerShell:
//!   1. `Remove-AppxPackage -AllUsers`            – gone for everybody who has it,
//!   2. `Remove-AppxProvisionedPackage -Online`   – gone from the Windows image, so new users do not get it,
//!   3. the `Deprovisioned` registry key          – tells Windows Update not to bring it back.

use crate::i18n::{tr, Lang};
use crate::theme::*;
use crate::uninstall as un;
use crate::widgets::*;
use eframe::egui::{self, pos2, vec2, Align2, Margin, RichText, Sense};
use std::collections::{BTreeMap, HashSet};
use std::sync::mpsc::{channel, Receiver};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Risk {
    Safe,
    Caution,
    System,
}

#[derive(Clone, Debug)]
pub struct App {
    /// Package name, e.g. `Microsoft.WindowsCalculator`.
    pub name: String,
    /// One entry per installed architecture / version.
    pub full_names: Vec<String>,
    pub family: String,
    pub publisher: String,
    pub version: String,
    /// Still part of the Windows image: new user accounts get it.
    pub provisioned: bool,
    pub users: usize,
    pub risk: Risk,
}

impl App {
    pub fn title(&self) -> String {
        friendly(&self.name)
    }
}

// ───────────────────────────── knowledge ─────────────────────────────

const KNOWN: &[(&str, &str)] = &[
    ("microsoft.windowscalculator", "Calculator"),
    ("microsoft.bingnews", "News"),
    ("microsoft.bingweather", "Weather"),
    ("microsoft.bingsearch", "Bing Search"),
    ("microsoft.gamingapp", "Xbox"),
    ("microsoft.xboxgamingoverlay", "Xbox Game Bar"),
    ("microsoft.xboxgameoverlay", "Xbox Game Overlay"),
    ("microsoft.xboxidentityprovider", "Xbox Identity Provider"),
    ("microsoft.xboxspeechtotextoverlay", "Xbox Speech To Text Overlay"),
    ("microsoft.xbox.tcui", "Xbox Live in-game UI"),
    ("microsoft.gethelp", "Get Help"),
    ("microsoft.getstarted", "Tips"),
    ("microsoft.microsoftofficehub", "Microsoft 365 (Office)"),
    ("microsoft.microsoftsolitairecollection", "Solitaire Collection"),
    ("microsoft.microsoftstickynotes", "Sticky Notes"),
    ("microsoft.people", "People"),
    ("microsoft.powerautomatedesktop", "Power Automate"),
    ("microsoft.todos", "Microsoft To Do"),
    ("microsoft.windowsalarms", "Clock and Alarms"),
    ("microsoft.windowscamera", "Camera"),
    ("microsoft.windowscommunicationsapps", "Mail and Calendar"),
    ("microsoft.windowsfeedbackhub", "Feedback Hub"),
    ("microsoft.windowsmaps", "Maps"),
    ("microsoft.windowsnotepad", "Notepad"),
    ("microsoft.windowssoundrecorder", "Sound Recorder"),
    ("microsoft.windowsterminal", "Windows Terminal"),
    ("microsoft.yourphone", "Phone Link"),
    ("microsoft.zunemusic", "Media Player"),
    ("microsoft.zunevideo", "Movies and TV"),
    ("microsoft.paint", "Paint"),
    ("microsoft.screensketch", "Snipping Tool"),
    ("microsoft.windows.photos", "Photos"),
    ("microsoft.office.onenote", "OneNote"),
    ("microsoft.outlookforwindows", "Outlook (new)"),
    ("msteams", "Microsoft Teams"),
    ("microsoftteams", "Microsoft Teams (personal)"),
    ("clipchamp.clipchamp", "Clipchamp"),
    ("microsoft.copilot", "Copilot"),
    ("microsoft.mixedreality.portal", "Mixed Reality Portal"),
    ("microsoft.microsoft3dviewer", "3D Viewer"),
    ("microsoft.print3d", "Print 3D"),
    ("microsoft.skypeapp", "Skype"),
    ("microsoftcorporationii.quickassist", "Quick Assist"),
    ("microsoftcorporationii.microsoftfamily", "Microsoft Family"),
    ("microsoft.549981c3f5f10", "Cortana"),
    ("microsoft.devhome", "Dev Home"),
    ("microsoft.windows.devhome", "Dev Home"),
    ("microsoft.windowsstore", "Microsoft Store"),
    ("microsoft.desktopappinstaller", "App Installer (winget)"),
    ("microsoft.sechealthui", "Windows Security"),
];

/// Bloat nobody asked for: safe to remove.
const SAFE: &[&str] = &[
    "microsoft.bingnews",
    "microsoft.bingweather",
    "microsoft.bingsearch",
    "microsoft.gamingapp",
    "microsoft.gethelp",
    "microsoft.getstarted",
    "microsoft.microsoftofficehub",
    "microsoft.microsoftsolitairecollection",
    "microsoft.people",
    "microsoft.powerautomatedesktop",
    "microsoft.todos",
    "microsoft.windowsfeedbackhub",
    "microsoft.yourphone",
    "microsoft.zunemusic",
    "microsoft.zunevideo",
    "clipchamp.clipchamp",
    "msteams",
    "microsoftteams",
    "microsoft.outlookforwindows",
    "microsoft.windowsmaps",
    "microsoft.windowsalarms",
    "microsoft.microsoft3dviewer",
    "microsoft.print3d",
    "microsoft.mixedreality.portal",
    "microsoft.skypeapp",
    "microsoft.549981c3f5f10",
    "microsoft.copilot",
    "microsoft.office.onenote",
    "microsoftcorporationii.microsoftfamily",
];

/// Third-party promotional apps that OEM images and Windows tend to pre-install.
const SPONSORED: &[&str] = &[
    "spotify", "disney", "tiktok", "instagram", "facebook", "netflix", "amazon", "primevideo", "linkedin", "whatsapp",
    "candy", "king.com", "hulu", "twitter", "pinterest", "roblox", "hidden city", "bubblewitch", "farmville", "tunein",
    "iheartradio", "duolingo", "adobeexpress", "adobecreativecloud",
];

/// Never offered for removal: Windows depends on them.
const BLOCKED_PREFIXES: &[&str] = &[
    "microsoft.windows.",
    "windows.",
    "microsoftwindows.",
    "microsoft.ui.",
    "microsoft.vclibs",
    "microsoft.net.",
    "microsoft.windowsappruntime",
    "microsoft.winappruntime",
    "microsoft.desktopappinstaller",
    "microsoft.windowsstore",
    "microsoft.storepurchaseapp",
    "microsoft.sechealthui",
    "microsoft.aad.",
    "microsoft.accountscontrol",
    "microsoft.lockapp",
    "microsoft.biometrics",
    "microsoft.bioenrollment",
    "microsoft.creddialoghost",
    "microsoft.asynctextservice",
    "microsoft.win32webviewhost",
    "microsoft.ecapp",
    "microsoft.microsoftedge",
    "microsoft.edge",
    "microsoft.webview2",
    "ncsiuwpapp",
    "c5e2524a-ea46-4f67-841f-6a9465d9d515", // File Explorer
    "e2a4f912-2574-4a75-9bb0-0d023378592b", // App Resolver UX
    "f46d4000-fd22-4db4-ac8e-4e1ddde828fe", // Add Suggested Folders
    "1527c705-839a-4832-9118-54d4bd6a0c89", // File Picker
    "windowsapp",
];

/// Exceptions to the `microsoft.windows.` prefix that are ordinary apps.
const BLOCK_EXCEPTIONS: &[&str] = &["microsoft.windows.photos", "microsoft.windows.devhome"];

pub fn classify(name: &str, publisher: &str, non_removable: bool, framework: bool, sig_system: bool) -> Risk {
    let n = name.to_lowercase();
    let blocked = non_removable
        || framework
        || sig_system
        || (BLOCKED_PREFIXES.iter().any(|p| n.starts_with(p)) && !BLOCK_EXCEPTIONS.contains(&n.as_str()));
    if blocked {
        return Risk::System;
    }
    if SAFE.contains(&n.as_str()) || SPONSORED.iter().any(|s| n.contains(s)) {
        return Risk::Safe;
    }
    let _ = publisher;
    Risk::Caution
}

/// "Microsoft.WindowsCalculator" -> "Calculator"; unknown names are split at capital letters.
pub fn friendly(name: &str) -> String {
    let l = name.to_lowercase();
    if let Some((_, t)) = KNOWN.iter().find(|(k, _)| *k == l) {
        return (*t).to_string();
    }
    let mut s = name;
    for pre in ["MicrosoftCorporationII.", "Microsoft.", "microsoft."] {
        if let Some(r) = s.strip_prefix(pre) {
            s = r;
            break;
        }
    }
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if c == '.' || c == '_' {
            out.push(' ');
        } else {
            if c.is_uppercase() && prev.is_some_and(|p| p.is_lowercase()) {
                out.push(' ');
            }
            out.push(c);
        }
        prev = Some(c);
    }
    out
}

// ───────────────────────────── PowerShell ─────────────────────────────

/// Only plain package identifiers may reach a PowerShell script.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty() && s.len() < 200 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '~' | '-'))
}

#[cfg(any(windows, test))]
fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for ch in data.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if ch.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if ch.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

#[cfg(windows)]
fn powershell(script: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&utf16)])
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
fn powershell(_script: &str) -> Result<String, String> {
    Err("Windows apps are only available on Windows.".into())
}

const LIST_SCRIPT: &str = r#"
$ErrorActionPreference='SilentlyContinue'
[Console]::OutputEncoding=[Text.Encoding]::UTF8
$prov=@{}
Get-AppxProvisionedPackage -Online | ForEach-Object { $prov[$_.DisplayName]=$true }
Get-AppxPackage -AllUsers | ForEach-Object {
  $pub=$_.Publisher; if($pub -match 'CN=([^,]+)'){ $pub=$Matches[1].Trim('"') }
  $n=@($_.PackageUserInformation).Count
  "$($_.Name)|$($_.PackageFullName)|$($_.PackageFamilyName)|$pub|$($_.Version)|$($_.NonRemovable)|$($_.IsFramework)|$($_.SignatureKind)|$($prov.ContainsKey($_.Name))|$n"
}
"#;

/// Parses the `|`-separated output of [`LIST_SCRIPT`], merging architectures / versions of one package.
pub fn parse_list(text: &str) -> Vec<App> {
    let mut map: BTreeMap<String, App> = BTreeMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.trim().split('|').collect();
        if f.len() < 10 || !valid_id(f[0]) || !valid_id(f[1]) || !valid_id(f[2]) {
            continue;
        }
        let t = |s: &str| s.eq_ignore_ascii_case("true");
        let risk = classify(f[0], f[3], t(f[5]), t(f[6]), f[7].eq_ignore_ascii_case("system"));
        let e = map.entry(f[0].to_string()).or_insert_with(|| App {
            name: f[0].to_string(),
            full_names: vec![],
            family: f[2].to_string(),
            publisher: f[3].to_string(),
            version: f[4].to_string(),
            provisioned: t(f[8]),
            users: 0,
            risk,
        });
        if !e.full_names.iter().any(|n| n == f[1]) {
            e.full_names.push(f[1].to_string());
        }
        e.users = e.users.max(f[9].parse().unwrap_or(0));
        e.risk = e.risk.max(risk);
    }
    let mut v: Vec<App> = map.into_values().collect();
    v.sort_by(|a, b| a.risk.cmp(&b.risk).then(a.title().to_lowercase().cmp(&b.title().to_lowercase())));
    v
}

pub fn load_apps() -> Vec<App> {
    #[cfg(debug_assertions)]
    if std::env::var_os("SPACEPRINT_DEMO").is_some() {
        return demo_apps();
    }
    powershell(LIST_SCRIPT).map(|t| parse_list(&t)).unwrap_or_default()
}

#[cfg(debug_assertions)]
fn demo_apps() -> Vec<App> {
    let raw = "\
Microsoft.BingNews|Microsoft.BingNews_4.55.62231.0_x64__8wekyb3d8bbwe|Microsoft.BingNews_8wekyb3d8bbwe|Microsoft Corporation|4.55|False|False|Store|True|2
Microsoft.BingWeather|Microsoft.BingWeather_4.53.0_x64__8wekyb3d8bbwe|Microsoft.BingWeather_8wekyb3d8bbwe|Microsoft Corporation|4.53|False|False|Store|True|2
Clipchamp.Clipchamp|Clipchamp.Clipchamp_3.1.0_neutral__yxz26nhyzhsrt|Clipchamp.Clipchamp_yxz26nhyzhsrt|Microsoft Corporation|3.1|False|False|Store|True|1
Microsoft.GamingApp|Microsoft.GamingApp_2024.1_x64__8wekyb3d8bbwe|Microsoft.GamingApp_8wekyb3d8bbwe|Microsoft Corporation|2024.1|False|False|Store|True|1
Microsoft.MicrosoftSolitaireCollection|Microsoft.MicrosoftSolitaireCollection_4.20_x64__8wekyb3d8bbwe|Microsoft.MicrosoftSolitaireCollection_8wekyb3d8bbwe|Microsoft Corporation|4.20|False|False|Store|True|2
Microsoft.YourPhone|Microsoft.YourPhone_1.24_x64__8wekyb3d8bbwe|Microsoft.YourPhone_8wekyb3d8bbwe|Microsoft Corporation|1.24|False|False|Store|True|2
Microsoft.ZuneMusic|Microsoft.ZuneMusic_11.2_x64__8wekyb3d8bbwe|Microsoft.ZuneMusic_8wekyb3d8bbwe|Microsoft Corporation|11.2|False|False|Store|True|2
SpotifyAB.SpotifyMusic|SpotifyAB.SpotifyMusic_1.2_x64__zpdnekdrzrea0|SpotifyAB.SpotifyMusic_zpdnekdrzrea0|Spotify AB|1.2|False|False|Store|True|1
Microsoft.WindowsCalculator|Microsoft.WindowsCalculator_11.2_x64__8wekyb3d8bbwe|Microsoft.WindowsCalculator_8wekyb3d8bbwe|Microsoft Corporation|11.2|False|False|Store|True|2
Microsoft.WindowsNotepad|Microsoft.WindowsNotepad_11.2_x64__8wekyb3d8bbwe|Microsoft.WindowsNotepad_8wekyb3d8bbwe|Microsoft Corporation|11.2|False|False|Store|True|2
Microsoft.Windows.Photos|Microsoft.Windows.Photos_24.1_x64__8wekyb3d8bbwe|Microsoft.Windows.Photos_8wekyb3d8bbwe|Microsoft Corporation|24.1|False|False|Store|True|2
RealtekSemiconductorCorp.RealtekAudioControl|RealtekSemiconductorCorp.RealtekAudioControl_1.0_x64__dt26b99r8h8gj|RealtekSemiconductorCorp.RealtekAudioControl_dt26b99r8h8gj|Realtek Semiconductor Corp|1.0|False|False|Store|False|1
Microsoft.WindowsStore|Microsoft.WindowsStore_22.0_x64__8wekyb3d8bbwe|Microsoft.WindowsStore_8wekyb3d8bbwe|Microsoft Corporation|22.0|False|False|Store|True|2
Microsoft.SecHealthUI|Microsoft.SecHealthUI_1.0_x64__8wekyb3d8bbwe|Microsoft.SecHealthUI_8wekyb3d8bbwe|Microsoft Corporation|1.0|False|False|System|True|2
Microsoft.VCLibs.140.00|Microsoft.VCLibs.140.00_14.0_x64__8wekyb3d8bbwe|Microsoft.VCLibs.140.00_8wekyb3d8bbwe|Microsoft Corporation|14.0|False|True|Store|True|2";
    parse_list(raw)
}

fn remove_script(app: &App, block: bool) -> Option<String> {
    if !valid_id(&app.name) || !valid_id(&app.family) || app.full_names.is_empty() || !app.full_names.iter().all(|n| valid_id(n)) {
        return None;
    }
    let key = format!(r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Deprovisioned\{}", app.family);
    let mut s = String::from("$ErrorActionPreference='Stop'\n[Console]::OutputEncoding=[Text.Encoding]::UTF8\ntry {\n");
    if block {
        s += &format!("  New-Item -Path '{key}' -Force | Out-Null\n");
    }
    // Pipe the package object (that is how -AllUsers is meant to be used); if Windows still refuses,
    // remove it user by user.
    let names = app.full_names.iter().map(|n| format!("'{n}'")).collect::<Vec<_>>().join(",");
    s += &format!(
        "  foreach ($n in @({names})) {{\n    Get-AppxPackage -AllUsers | Where-Object {{ $_.PackageFullName -eq $n }} | ForEach-Object {{\n      $p=$_\n      try {{ $p | Remove-AppxPackage -AllUsers }}\n      catch {{\n        $m=$_.Exception.Message; $done=$false\n        foreach ($u in @($p.PackageUserInformation)) {{ try {{ Remove-AppxPackage -Package $p.PackageFullName -User $u.UserSecurityId.Sid; $done=$true }} catch {{ $m=$_.Exception.Message }} }}\n        if (-not $done) {{ throw $m }}\n      }}\n    }}\n  }}\n"
    );
    s += &format!(
        "  Get-AppxProvisionedPackage -Online | Where-Object {{ $_.DisplayName -eq '{}' }} | ForEach-Object {{ Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName | Out-Null }}\n  'OK'\n}} catch {{\n",
        app.name
    );
    if block {
        s += &format!("  Remove-Item -Path '{key}' -Force -ErrorAction SilentlyContinue\n");
    }
    s += "  'ERR|' + $_.Exception.Message\n}\n";
    Some(s)
}

/// Removes one app for all users. With `block`, Windows is also told not to reinstall it.
pub fn remove_app(app: &App, block: bool) -> Result<(), String> {
    let script = remove_script(app, block).ok_or("Invalid package name")?;
    let out = powershell(&script)?;
    let last = out.lines().map(str::trim).filter(|l| !l.is_empty()).last().unwrap_or("");
    if last == "OK" {
        Ok(())
    } else if let Some(pos) = out.find("ERR|") {
        let msg: Vec<&str> = out[pos + 4..].split_whitespace().collect();
        Err(msg.join(" "))
    } else {
        Err(if out.trim().is_empty() { "No answer from PowerShell".into() } else { out.trim().to_string() })
    }
}

// ───────────────────────────── view ─────────────────────────────

enum Msg {
    Started(usize),
    Done(String, Result<(), String>),
    Finished,
}

enum Wizard {
    None,
    Confirm { idx: Vec<usize>, block: bool, restore: bool },
    Preparing { idx: Vec<usize>, block: bool, rx: Receiver<Result<(), String>> },
    Running { items: Vec<App>, rx: Receiver<Msg>, current: usize, log: Vec<String>, ok: usize, fail: usize },
    Done { log: Vec<String>, ok: usize, fail: usize, sim: bool },
}

pub struct AppxView {
    apps: Vec<App>,
    loaded: bool,
    rx: Option<Receiver<Vec<App>>>,
    search: String,
    show_protected: bool,
    checked: HashSet<String>,
    wizard: Wizard,
    notice: Option<String>,
}

impl AppxView {
    pub fn new() -> Self {
        Self {
            apps: vec![],
            loaded: false,
            rx: None,
            search: String::new(),
            show_protected: false,
            checked: HashSet::new(),
            wizard: Wizard::None,
            notice: None,
        }
    }

    pub fn reload(&mut self) {
        self.loaded = true;
        self.apps.clear();
        self.checked.clear();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(load_apps());
        });
    }

    pub fn status(&mut self, ui: &mut egui::Ui, l: Lang) {
        if let Some(n) = self.notice.clone() {
            ui.label(RichText::new(n).color(WARN));
            if ui.small_button("OK").clicked() {
                self.notice = None;
            }
            return;
        }
        let removable = self.apps.iter().filter(|a| a.risk != Risk::System).count();
        ui.label(
            RichText::new(format!(
                "{} {}  ·  {} {}",
                self.apps.len(),
                tr(l, "packages", "pachete"),
                removable,
                tr(l, "can be removed", "se pot elimina")
            ))
            .color(DIM),
        );
        if self.rx.is_some() {
            ui.spinner();
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            if let Ok(v) = rx.try_recv() {
                self.apps = v;
                self.rx = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.search.trim().to_lowercase();
        (0..self.apps.len())
            .filter(|&i| {
                let a = &self.apps[i];
                (self.show_protected || a.risk != Risk::System)
                    && (q.is_empty() || a.name.to_lowercase().contains(&q) || a.title().to_lowercase().contains(&q) || a.publisher.to_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn ui(&mut self, ctx: &egui::Context, l: Lang, elevated: bool, sim: bool) {
        if !self.loaded {
            self.reload();
        }
        self.poll(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin::symmetric(20.0, 0.0)))
            .show(ctx, |ui| {
                if !elevated && !sim {
                    ui.add_space(10.0);
                    egui::Frame::none().fill(tint(WARN, 28)).rounding(8.0).inner_margin(Margin::symmetric(12.0, 7.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    l,
                                    "Not running as administrator – removing Windows apps needs administrator rights.",
                                    "Nu rulează ca administrator – eliminarea aplicațiilor Windows cere drepturi de administrator.",
                                ))
                                .color(WARN),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ghost_btn(ui, tr(l, "Restart as administrator", "Repornește ca administrator"), 200.0, true).clicked() {
                                    match un::relaunch_as_admin() {
                                        Ok(()) => std::process::exit(0),
                                        Err(e) => self.notice = Some(e),
                                    }
                                }
                            });
                        });
                    });
                }
                self.header(ui, l);
                self.info_card(ui, l);
                ui.add_space(12.0);
                self.action_bar(ui, l, elevated, sim);
                self.table(ui, l);
            });

        self.wizard_ui(ctx, l, elevated, sim);
    }

    fn header(&mut self, ui: &mut egui::Ui, l: Lang) {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 64.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.vertical(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(tr(l, "Windows apps", "Aplicații Windows")).size(20.0).strong());
                ui.label(
                    RichText::new(tr(l, "Apps that came with Windows or your PC maker", "Aplicații venite cu Windows sau cu producătorul PC-ului"))
                        .size(12.0)
                        .color(DIM),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ghost_btn(ui, tr(l, "Refresh list", "Reîmprospătează"), 124.0, true).clicked() {
                    self.reload();
                }
                ui.add_sized(
                    [210.0, 32.0],
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(tr(l, "Search apps…", "Caută aplicații…"))
                        .vertical_align(egui::Align::Center)
                        .margin(Margin::symmetric(10.0, 6.0)),
                );
            });
        });
    }

    fn info_card(&self, ui: &mut egui::Ui, l: Lang) {
        card_frame(PANEL, 14.0, 10.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(tr(
                    l,
                    "Removal covers every user account and the Windows image, and you can stop Windows from bringing the app back. Protected components (Store, Security, Start, runtimes) are hidden and cannot be removed.",
                    "Eliminarea acoperă toate conturile de utilizator și imaginea Windows, iar poți opri Windows să readucă aplicația. Componentele protejate (Store, Securitate, Start, runtime-uri) sunt ascunse și nu se pot elimina.",
                ))
                .size(12.0)
                .color(TEXT2),
            );
        });
    }

    fn action_bar(&mut self, ui: &mut egui::Ui, l: Lang, elevated: bool, sim: bool) {
        ui.horizontal(|ui| {
            if ghost_btn(ui, tr(l, "Select recommended", "Selectează recomandate"), 170.0, true).clicked() {
                for a in &self.apps {
                    if a.risk == Risk::Safe {
                        self.checked.insert(a.name.clone());
                    }
                }
            }
            if ghost_btn(ui, tr(l, "Select none", "Deselectează"), 110.0, !self.checked.is_empty()).clicked() {
                self.checked.clear();
            }
            ui.checkbox(&mut self.show_protected, tr(l, "Show protected components", "Arată componentele protejate"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = self.checked.len();
                let label = if sim {
                    format!("{} ({n})", tr(l, "Simulate removal…", "Simulează eliminarea…"))
                } else {
                    format!("{} ({n})", tr(l, "Remove selected…", "Elimină selecția…"))
                };
                if danger_btn(ui, &label, 220.0, n > 0 && (elevated || sim)).clicked() {
                    let idx: Vec<usize> = (0..self.apps.len()).filter(|&i| self.checked.contains(&self.apps[i].name) && self.apps[i].risk != Risk::System).collect();
                    if !idx.is_empty() {
                        self.wizard = Wizard::Confirm { idx, block: true, restore: elevated };
                    }
                }
            });
        });
        ui.add_space(8.0);
    }

    fn table(&mut self, ui: &mut egui::Ui, l: Lang) {
        if self.rx.is_some() {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.spinner();
                ui.label(RichText::new(tr(l, "Reading installed apps…", "Se citesc aplicațiile instalate…")).color(DIM));
            });
            return;
        }
        let vis = self.visible();
        if vis.is_empty() {
            ui.vertical_centered(|ui| {
                ui.add_space(80.0);
                ui.label(
                    RichText::new(tr(
                        l,
                        "No apps found (this view works on Windows, and needs PowerShell).",
                        "Nu am găsit aplicații (această secțiune funcționează pe Windows și cere PowerShell).",
                    ))
                    .color(DIM),
                );
            });
            return;
        }
        const ROW_H: f32 = 48.0;
        egui::Frame::none().fill(PANEL).rounding(12.0).inner_margin(Margin::symmetric(6.0, 6.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_H, vis.len(), |ui, range| {
                for r in range {
                    let i = vis[r];
                    let a = self.apps[i].clone();
                    let locked = a.risk == Risk::System;
                    let on = self.checked.contains(&a.name);
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                    let p = ui.painter();
                    if on {
                        p.rect_filled(rect.shrink2(vec2(0.0, 1.0)), 8.0, tint(ACCENT, 28));
                    } else if resp.hovered() && !locked {
                        p.rect_filled(rect.shrink2(vec2(0.0, 1.0)), 8.0, tint(TEXT, 10));
                    }
                    if !locked {
                        draw_check(p, pos2(rect.left() + 22.0, rect.center().y), on, resp.hovered());
                    } else {
                        text_at(p, pos2(rect.left() + 22.0, rect.center().y), Align2::CENTER_CENTER, "🔒", 12.0, DIM);
                    }
                    // right side: risk pill, "preinstalled" pill
                    let (rt, rc) = match a.risk {
                        Risk::Safe => (tr(l, "Safe to remove", "Se poate elimina"), OK),
                        Risk::Caution => (tr(l, "Be careful", "Atenție"), WARN),
                        Risk::System => (tr(l, "Protected", "Protejat"), DANGER_TEXT),
                    };
                    let rw = pill_width(p, rt);
                    pill(p, pos2(rect.right() - rw - 12.0, rect.center().y), rt, rc);
                    let mut right = rect.right() - rw - 22.0;
                    if a.provisioned {
                        let t = tr(l, "Preinstalled", "Preinstalată");
                        let w = pill_width(p, t);
                        pill(p, pos2(right - w, rect.center().y), t, BAR);
                        right -= w + 10.0;
                    }
                    let text_clip = egui::Rect::from_min_max(pos2(rect.left() + 44.0, rect.top()), pos2(right - 8.0, rect.bottom()));
                    let pc = p.with_clip_rect(text_clip);
                    text_at(&pc, pos2(rect.left() + 44.0, rect.center().y - 9.0), Align2::LEFT_CENTER, a.title(), 13.5, if locked { DIM } else { TEXT });
                    text_at(
                        &pc,
                        pos2(rect.left() + 44.0, rect.center().y + 9.0),
                        Align2::LEFT_CENTER,
                        format!("{} · v{} · {}", a.publisher, a.version, a.name),
                        11.0,
                        DIM,
                    );
                    if resp.on_hover_text(&a.name).clicked() && !locked {
                        if on {
                            self.checked.remove(&a.name);
                        } else {
                            self.checked.insert(a.name.clone());
                        }
                    }
                }
            });
        });
    }

    fn wizard_ui(&mut self, ctx: &egui::Context, l: Lang, elevated: bool, sim: bool) {
        let w = std::mem::replace(&mut self.wizard, Wizard::None);
        self.wizard = match w {
            Wizard::None => Wizard::None,

            Wizard::Confirm { idx, mut block, mut restore } => {
                let (mut go, mut cancel) = (false, false);
                egui::Window::new(if sim { tr(l, "Simulate removal", "Simulează eliminarea") } else { tr(l, "Remove Windows apps", "Elimină aplicații Windows") })
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_max_width(520.0);
                        egui::ScrollArea::vertical().max_height(170.0).show(ui, |ui| {
                            for &i in &idx {
                                if let Some(a) = self.apps.get(i) {
                                    ui.label(RichText::new(format!("•  {}", a.title())).color(if a.risk == Risk::Caution { WARN } else { TEXT }));
                                }
                            }
                        });
                        ui.add_space(8.0);
                        if idx.iter().any(|&i| self.apps.get(i).is_some_and(|a| a.risk == Risk::Caution)) {
                            ui.label(
                                RichText::new(tr(
                                    l,
                                    "Apps in orange are ones many people use (Calculator, Photos, Notepad…) or hardware tools (audio, graphics). Make sure you do not need them.",
                                    "Aplicațiile portocalii sunt folosite de mulți (Calculator, Fotografii, Notepad…) sau sunt unelte hardware (audio, grafică). Asigură-te că nu ai nevoie de ele.",
                                ))
                                .small()
                                .color(WARN),
                            );
                            ui.add_space(6.0);
                        }
                        ui.label(tr(
                            l,
                            "The apps are removed for all users and from the Windows image.",
                            "Aplicațiile se elimină pentru toți utilizatorii și din imaginea Windows.",
                        ));
                        ui.checkbox(&mut block, tr(l, "Also stop Windows from reinstalling them (recommended)", "Oprește și reinstalarea de către Windows (recomandat)"));
                        ui.label(
                            RichText::new(tr(
                                l,
                                "You can still install an app again by hand from the Microsoft Store. Big Windows upgrades may occasionally bring one back.",
                                "Poți instala oricând o aplicație manual din Microsoft Store. Unele upgrade-uri mari de Windows pot readuce uneori una.",
                            ))
                            .small()
                            .color(DIM),
                        );
                        ui.add_space(6.0);
                        if sim {
                            ui.label(RichText::new(tr(l, "Simulation mode: nothing is removed.", "Mod simulare: nu se elimină nimic.")).color(ACCENT));
                        } else {
                            ui.add_enabled(elevated, egui::Checkbox::new(&mut restore, tr(l, "Create a system restore point first (recommended)", "Creează întâi un punct de restaurare (recomandat)")));
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let (label, fill) = if sim { (tr(l, "Simulate", "Simulează"), PRIMARY) } else { (tr(l, "Remove", "Elimină"), DANGER) };
                            if ui.add(egui::Button::new(RichText::new(label).color(TEXT)).fill(fill)).clicked() {
                                go = true;
                            }
                            if ui.button(tr(l, "Cancel", "Anulează")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                if go {
                    if sim {
                        let mut log = vec![tr(l, "Simulation: nothing was removed.", "Simulare: nu s-a eliminat nimic.").to_string()];
                        for &i in &idx {
                            if let Some(a) = self.apps.get(i) {
                                log.push(format!(
                                    "{}: {}{}",
                                    a.title(),
                                    tr(l, "would be removed for all users", "ar fi eliminată pentru toți utilizatorii"),
                                    if block { tr(l, " and blocked from reinstalling", " și blocată la reinstalare") } else { "" }
                                ));
                            }
                        }
                        Wizard::Done { log, ok: idx.len(), fail: 0, sim: true }
                    } else if restore {
                        let (tx, rx) = channel();
                        std::thread::spawn(move || {
                            let _ = tx.send(un::create_restore_point("Windows apps"));
                        });
                        Wizard::Preparing { idx, block, rx }
                    } else {
                        self.start(idx, block, vec![])
                    }
                } else if cancel {
                    Wizard::None
                } else {
                    Wizard::Confirm { idx, block, restore }
                }
            }

            Wizard::Preparing { idx, block, rx } => match rx.try_recv() {
                Ok(res) => {
                    let log = match res {
                        Ok(()) => vec![tr(l, "Restore point created.", "Punct de restaurare creat.").to_string()],
                        Err(e) => vec![format!("{}: {e}", tr(l, "Restore point failed", "Punctul de restaurare a eșuat"))],
                    };
                    self.start(idx, block, log)
                }
                Err(_) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    egui::Window::new(tr(l, "Creating restore point…", "Se creează punctul de restaurare…"))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr(l, "This can take a minute.", "Poate dura un minut."));
                            });
                        });
                    Wizard::Preparing { idx, block, rx }
                }
            },

            Wizard::Running { items, rx, mut current, mut log, mut ok, mut fail } => {
                let mut finished = false;
                while let Ok(m) = rx.try_recv() {
                    match m {
                        Msg::Started(i) => current = i,
                        Msg::Done(name, Ok(())) => {
                            ok += 1;
                            log.push(format!("{}: {}", name, tr(l, "removed", "eliminată")));
                        }
                        Msg::Done(name, Err(e)) => {
                            fail += 1;
                            log.push(format!("{}: {} – {e}", tr(l, "Failed", "Eșuat"), name));
                        }
                        Msg::Finished => finished = true,
                    }
                }
                if finished {
                    Wizard::Done { log, ok, fail, sim: false }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    egui::Window::new(tr(l, "Removing apps…", "Se elimină aplicațiile…"))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ctx, |ui| {
                            ui.set_max_width(460.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(RichText::new(items.get(current).map(|a| a.title()).unwrap_or_default()).strong());
                                ui.label(RichText::new(format!("({}/{})", current + 1, items.len())).color(DIM));
                            });
                            ui.label(RichText::new(tr(l, "Please wait, do not close Spaceprint.", "Așteaptă, nu închide Spaceprint.")).color(DIM));
                        });
                    Wizard::Running { items, rx, current, log, ok, fail }
                }
            }

            Wizard::Done { log, ok, fail, sim } => {
                let mut close = false;
                egui::Window::new(tr(l, "Result", "Rezultat"))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_max_width(540.0);
                        egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                            for line in &log {
                                ui.label(RichText::new(line).size(12.0).color(TEXT2));
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!("{} {} · {} {}", ok, tr(l, "removed", "eliminate"), fail, tr(l, "failed", "eșuate")))
                                .strong()
                                .color(if fail > 0 { WARN } else { OK }),
                        );
                        ui.add_space(8.0);
                        if ui.button(tr(l, "Close", "Închide")).clicked() {
                            close = true;
                        }
                    });
                if close {
                    if !sim {
                        self.reload();
                    }
                    Wizard::None
                } else {
                    Wizard::Done { log, ok, fail, sim }
                }
            }
        };
    }

    fn start(&mut self, idx: Vec<usize>, block: bool, log: Vec<String>) -> Wizard {
        let items: Vec<App> = idx.iter().filter_map(|&i| self.apps.get(i).cloned()).collect();
        let (tx, rx) = channel();
        let work = items.clone();
        std::thread::spawn(move || {
            for (i, a) in work.iter().enumerate() {
                let _ = tx.send(Msg::Started(i));
                let _ = tx.send(Msg::Done(a.title(), remove_app(a, block)));
            }
            let _ = tx.send(Msg::Finished);
        });
        Wizard::Running { items, rx, current: 0, log, ok: 0, fail: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_names() {
        assert_eq!(friendly("Microsoft.WindowsCalculator"), "Calculator");
        assert_eq!(friendly("Microsoft.SomeNewThing"), "Some New Thing");
        assert_eq!(friendly("Contoso.CoolApp"), "Contoso Cool App");
    }

    #[test]
    fn classification() {
        assert_eq!(classify("Microsoft.BingNews", "Microsoft", false, false, false), Risk::Safe);
        assert_eq!(classify("Microsoft.WindowsStore", "Microsoft", false, false, false), Risk::System);
        assert_eq!(classify("Microsoft.Windows.ShellExperienceHost", "Microsoft", false, false, false), Risk::System);
        assert_eq!(classify("Microsoft.Windows.Photos", "Microsoft", false, false, false), Risk::Caution);
        assert_eq!(classify("Microsoft.VCLibs.140.00", "Microsoft", false, true, false), Risk::System);
        assert_eq!(classify("Anything", "X", true, false, false), Risk::System);
        assert_eq!(classify("SpotifyAB.SpotifyMusic", "Spotify AB", false, false, false), Risk::Safe);
        assert_eq!(classify("RealtekSemiconductorCorp.RealtekAudioControl", "Realtek", false, false, false), Risk::Caution);
    }

    #[test]
    fn id_validation_blocks_injection() {
        assert!(valid_id("Microsoft.BingNews_4.55.62231.0_x64__8wekyb3d8bbwe"));
        assert!(!valid_id("a'; Remove-Item C:\\ -Recurse; '"));
        assert!(!valid_id(""));
        assert!(!valid_id("a b"));
    }

    #[test]
    fn parses_and_merges_architectures() {
        let t = "Microsoft.BingNews|Microsoft.BingNews_1_x64__8w|Microsoft.BingNews_8w|Microsoft Corporation|1|False|False|Store|True|2\n\
                 Microsoft.BingNews|Microsoft.BingNews_1_x86__8w|Microsoft.BingNews_8w|Microsoft Corporation|1|False|False|Store|True|1\n\
                 bad line\n\
                 x y|z|w|p|1|False|False|Store|True|1";
        let v = parse_list(t);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].full_names.len(), 2);
        assert_eq!(v[0].users, 2);
        assert!(v[0].provisioned);
    }

    #[test]
    fn remove_script_shape() {
        let a = App {
            name: "Microsoft.BingNews".into(),
            full_names: vec!["Microsoft.BingNews_1_x64__8w".into()],
            family: "Microsoft.BingNews_8w".into(),
            publisher: "M".into(),
            version: "1".into(),
            provisioned: true,
            users: 1,
            risk: Risk::Safe,
        };
        let s = remove_script(&a, true).unwrap();
        assert!(s.contains("Deprovisioned\\Microsoft.BingNews_8w"));
        assert!(s.contains("'Microsoft.BingNews_1_x64__8w'"));
        assert!(s.contains("Remove-AppxPackage -AllUsers"));
        assert!(s.contains("Remove-AppxProvisionedPackage"));
        let s2 = remove_script(&a, false).unwrap();
        assert!(!s2.contains("New-Item"));
        let bad = App { name: "x'; calc".into(), ..a };
        assert!(remove_script(&bad, true).is_none());
    }

    #[test]
    fn base64_works() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }
}

