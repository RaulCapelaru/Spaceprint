//! TreeSize-style disk analyzer: expandable tree table + side panel (largest files / file types).

use crate::i18n::{fmt_compact, fmt_n, fmt_time, tr, Lang};
use crate::knowledge::{self, Safety};
use crate::widgets::*;
use crate::theme::*;
use spaceprint_core::{
    by_category, category_of, find, human_size, largest, remove_path, scan_with_progress, CatStat, Category, Node,
    Progress,
};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, FontId, Layout, Margin, RichText, Rounding, Sense, Shape, Stroke};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const ROW_H: f32 = 36.0;

pub fn open_in_explorer(p: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", p.display()))
            .spawn();
    }
    #[cfg(not(windows))]
    {
        if let Some(par) = p.parent() {
            let _ = std::process::Command::new("xdg-open").arg(par).spawn();
        }
    }
}

pub fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| p.display().to_string())
}


#[derive(Clone, Copy, PartialEq, Eq)]
enum SortKey {
    Name,
    Size,
    Percent,
    Files,
    Modified,
}

#[derive(Clone, Copy, PartialEq)]
enum SideTab {
    Inspector,
    Files,
}

struct Row {
    path: PathBuf,
    name: String,
    size: u64,
    files: u64,
    modified: u64,
    is_dir: bool,
    depth: u32,
    expandable: bool,
    expanded: bool,
    parent_size: u64,
}

enum Action {
    Select(PathBuf),
    Toggle(PathBuf),
    Explorer(PathBuf),
    CopyPath(PathBuf),
    AskDelete(PathBuf),
    SimMark(PathBuf),
}

pub struct DiskView {
    root: Option<Node>,
    rx: Option<Receiver<Node>>,
    progress: Arc<Progress>,
    scanning: bool,
    scan_started: Option<Instant>,
    scan_time: Option<Duration>,
    generation: u64,
    version: u64,
    expanded: HashSet<PathBuf>,
    sort: (SortKey, bool), // key, descending
    rows: Vec<Row>,
    rows_key: Option<(u64, u64)>,
    top_files: Vec<(PathBuf, u64)>,
    cat_stats: [CatStat; 9],
    side_tab: SideTab,
    search: String,
    rows_search: String,
    selected: Option<PathBuf>,
    pending_delete: Option<PathBuf>,
    sim_removed: HashSet<PathBuf>,
    error: Option<String>,
}

impl DiskView {
    pub fn new() -> Self {
        Self {
            root: None,
            rx: None,
            progress: Arc::new(Progress::default()),
            scanning: false,
            scan_started: None,
            scan_time: None,
            generation: 0,
            version: 0,
            expanded: HashSet::new(),
            sort: (SortKey::Size, true),
            rows: vec![],
            rows_key: None,
            top_files: vec![],
            cat_stats: [CatStat::default(); 9],
            side_tab: SideTab::Inspector,
            search: String::new(),
            rows_search: String::new(),
            selected: None,
            pending_delete: None,
            sim_removed: HashSet::new(),
            error: None,
        }
    }

    pub fn start_scan(&mut self, path: PathBuf) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.scanning = true;
        self.scan_started = Some(Instant::now());
        self.root = None;
        self.selected = None;
        self.top_files.clear();
        self.rows.clear();
        self.rows_key = None;
        self.expanded.clear();
        self.progress = Arc::new(Progress::default());
        let prog = self.progress.clone();
        std::thread::spawn(move || {
            let _ = tx.send(scan_with_progress(&path, &prog));
        });
    }

    pub fn rescan(&mut self) {
        if let Some(r) = &self.root {
            let p = r.path.clone();
            let keep = self.expanded.clone();
            self.start_scan(p);
            self.expanded = keep;
        }
    }

    fn data_changed(&mut self) {
        self.generation += 1;
        if let Some(r) = &self.root {
            self.top_files = largest(r, 500, false);
            self.cat_stats = by_category(r);
        }
    }

    fn flatten(
        n: &Node,
        depth: u32,
        parent_size: u64,
        expanded: &HashSet<PathBuf>,
        sort: (SortKey, bool),
        out: &mut Vec<Row>,
    ) {
        let expandable = n.is_dir && !n.children.is_empty();
        let is_exp = expandable && expanded.contains(&n.path);
        out.push(Row {
            path: n.path.clone(),
            name: n.name.clone(),
            size: n.size,
            files: n.files,
            modified: n.modified,
            is_dir: n.is_dir,
            depth,
            expandable,
            expanded: is_exp,
            parent_size,
        });
        if is_exp {
            let mut kids: Vec<&Node> = n.children.iter().collect();
            kids.sort_by(|a, b| {
                let o = match sort.0 {
                    SortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    SortKey::Size | SortKey::Percent => a.size.cmp(&b.size),
                    SortKey::Files => a.files.cmp(&b.files),
                    SortKey::Modified => a.modified.cmp(&b.modified),
                };
                if sort.1 { o.reverse() } else { o }
            });
            for k in kids {
                Self::flatten(k, depth + 1, n.size, expanded, sort, out);
            }
        }
    }

    fn collect_matches(n: &Node, q: &str, parent_size: u64, out: &mut Vec<Row>) {
        if out.len() >= 3000 {
            return;
        }
        if n.name.to_lowercase().contains(q) {
            out.push(Row {
                path: n.path.clone(),
                name: n.name.clone(),
                size: n.size,
                files: n.files,
                modified: n.modified,
                is_dir: n.is_dir,
                depth: 0,
                expandable: false,
                expanded: false,
                parent_size,
            });
        }
        for c in &n.children {
            Self::collect_matches(c, q, n.size, out);
        }
    }

    fn ensure_rows(&mut self) {
        let key = (self.generation, self.version);
        if self.rows_key == Some(key) && self.rows_search == self.search {
            return;
        }
        self.rows.clear();
        let q = self.search.trim().to_lowercase();
        if let Some(r) = &self.root {
            if q.is_empty() {
                Self::flatten(r, 0, r.size, &self.expanded, self.sort, &mut self.rows);
            } else {
                for c in &r.children {
                    Self::collect_matches(c, &q, r.size, &mut self.rows);
                }
                self.rows.sort_by(|a, b| b.size.cmp(&a.size));
            }
        }
        self.rows_key = Some(key);
        self.rows_search = self.search.clone();
    }

    fn apply(&mut self, ctx: &egui::Context, a: Action) {
        match a {
            Action::Select(p) => self.selected = Some(p),
            Action::Toggle(p) => {
                if !self.expanded.remove(&p) {
                    self.expanded.insert(p);
                }
                self.version += 1;
            }
            Action::Explorer(p) => open_in_explorer(&p),
            Action::CopyPath(p) => ctx.copy_text(p.display().to_string()),
            Action::AskDelete(p) => self.pending_delete = Some(p),
            Action::SimMark(p) => self.sim_mark(p),
        }
    }

    /// Simulation: remember the item as "would be deleted" (keeping only top-most paths).
    fn sim_mark(&mut self, p: PathBuf) {
        if self.sim_removed.iter().any(|q| p.starts_with(q)) {
            return;
        }
        self.sim_removed.retain(|q| !q.starts_with(&p));
        self.sim_removed.insert(p);
    }

    fn sim_total(&self) -> u64 {
        let Some(r) = &self.root else { return 0 };
        self.sim_removed.iter().filter_map(|p| find(r, p)).map(|n| n.size).sum()
    }

    fn do_delete(&mut self, l: Lang, p: PathBuf, sim: bool) {
        if sim {
            self.sim_mark(p);
            return;
        }
        match trash::delete(&p) {
            Ok(_) => {
                if let Some(r) = &mut self.root {
                    remove_path(r, &p);
                }
                self.selected = None;
                self.data_changed();
            }
            Err(e) => self.error = Some(format!("{}: {e}", tr(l, "Could not delete", "Nu am putut șterge"))),
        }
    }

    fn expand_all(&mut self, depth_limit: u32) {
        fn walk(n: &Node, d: u32, lim: u32, set: &mut HashSet<PathBuf>) {
            if n.is_dir && d < lim {
                set.insert(n.path.clone());
                for c in &n.children {
                    walk(c, d + 1, lim, set);
                }
            }
        }
        self.expanded.clear();
        if let Some(r) = &self.root {
            walk(r, 0, depth_limit, &mut self.expanded);
        }
        self.version += 1;
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.rx {
            if let Ok(n) = rx.try_recv() {
                if self.expanded.is_empty() {
                    self.expanded.insert(n.path.clone());
                }
                self.root = Some(n);
                self.scanning = false;
                self.rx = None;
                self.scan_time = self.scan_started.map(|s| s.elapsed());
                self.data_changed();
                #[cfg(debug_assertions)]
                if let Ok(sel) = std::env::var("SPACEPRINT_DEMO_SELECT") {
                    self.expand_all(3);
                    if let Some(r) = &self.root {
                        self.selected = Some(r.path.join(sel));
                    }
                    if let Ok(m) = std::env::var("SPACEPRINT_DEMO_SIM") {
                        if let Some(r) = &self.root {
                            self.sim_removed.insert(r.path.join(m));
                        }
                    }
                }
            } else {
                ctx.request_repaint();
            }
        }
    }

    fn cat_short(l: Lang, c: Category) -> &'static str {
        match c {
            Category::Video => tr(l, "Video", "Video"),
            Category::Audio => tr(l, "Audio", "Audio"),
            Category::Images => tr(l, "Images", "Imagini"),
            Category::Documents => tr(l, "Documents", "Documente"),
            Category::Archives => tr(l, "Archives", "Arhive"),
            Category::DiskImages => tr(l, "VM & disks", "VM și discuri"),
            Category::Applications => tr(l, "Apps", "Aplicații"),
            Category::Code => tr(l, "Code", "Cod"),
            Category::Other => tr(l, "Other", "Altele"),
        }
    }

    /// Path segments of the selected item (or of the scanned root) for the breadcrumb.
    fn crumbs(&self) -> Vec<String> {
        let Some(p) = self.selected.as_ref().or(self.root.as_ref().map(|r| &r.path)) else {
            return vec![];
        };
        let s = p.display().to_string();
        let mut v: Vec<String> = s.split(|c| c == '\\' || c == '/').filter(|x| !x.is_empty()).map(str::to_owned).collect();
        if let Some(first) = v.first_mut() {
            if first.ends_with(':') {
                first.push('\\');
            }
        }
        if v.is_empty() {
            v.push(s);
        }
        v
    }

    pub fn root_path(&self) -> Option<&Path> {
        self.root.as_ref().map(|r| r.path.as_path())
    }


    fn header(&mut self, ui: &mut egui::Ui, l: Lang, pick: &mut Option<PathBuf>) {
        let ready = self.root.is_some() && !self.scanning;
        let crumbs = self.crumbs();
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 60.0), Layout::left_to_right(Align::Center), |ui| {
            let n = crumbs.len();
            let skip = n.saturating_sub(if ui.available_width() < 760.0 { 1 } else { 5 });
            if skip > 0 {
                ui.label(RichText::new("… ›").color(DIM));
            }
            for (i, c) in crumbs.iter().enumerate().skip(skip) {
                let last = i + 1 == n;
                ui.label(RichText::new(c).size(14.0).color(if last { TEXT } else { DIM }).strong());
                if !last {
                    ui.label(RichText::new("›").color(DIM));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if primary_btn(ui, tr(l, "Open folder…", "Alege folder…"), 120.0).clicked() {
                    *pick = rfd::FileDialog::new().pick_folder();
                }
                if ghost_btn(ui, tr(l, "Rescan", "Re-scanează"), 84.0, ready).clicked() {
                    self.rescan();
                }
                ui.add_sized(
                    [190.0, 32.0],
                    egui::TextEdit::singleline(&mut self.search)
                        .hint_text(tr(l, "Search in this scan", "Caută în scanare"))
                        .vertical_align(Align::Center)
                        .margin(Margin::symmetric(10.0, 6.0)),
                );
            });
        });
    }

    fn summary(&self, ui: &mut egui::Ui, l: Lang) {
        let Some(r) = &self.root else { return };
        let total_w = ui.available_width();
        let side_w = 112.0;
        let main_w = total_w - 2.0 * (side_w + 12.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            card_frame(PANEL, 14.0, 12.0).show(ui, |ui| {
              ui.vertical(|ui| {
                ui.set_width(main_w - 28.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("{} {}", file_name(&r.path), tr(l, "by file type", "pe tipuri de fișiere"))).size(12.0).color(DIM));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{} {}", human_size(r.size), tr(l, "scanned", "scanat"))).size(12.0).color(DIM));
                    });
                });
                ui.add_space(6.0);
                let total: u64 = self.cat_stats.iter().map(|c| c.size).sum::<u64>().max(1);
                let mut order: Vec<Category> = Category::ALL.to_vec();
                order.sort_by(|a, b| self.cat_stats[b.index()].size.cmp(&self.cat_stats[a.index()].size));
                let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0), Sense::hover());
                let mut x = bar.left();
                for c in &order {
                    let sz = self.cat_stats[c.index()].size;
                    if sz == 0 {
                        continue;
                    }
                    let w = (bar.width() * sz as f32 / total as f32).max(2.0);
                    let seg = egui::Rect::from_min_size(pos2(x, bar.top()), vec2((w - 2.0).max(1.0), bar.height()));
                    ui.painter().rect_filled(seg, 3.0, category_color(*c));
                    x += w;
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 3.0);
                    for c in &order {
                        let sz = self.cat_stats[c.index()].size;
                        if sz == 0 {
                            continue;
                        }
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 8.0), Sense::hover());
                        ui.painter().rect_filled(dot, 2.0, category_color(*c));
                        ui.label(RichText::new(format!("{} {}", Self::cat_short(l, *c), human_size(sz))).size(11.5).color(TEXT2));
                    }
                });
              });
            });
            for (label, value) in [
                (tr(l, "Files", "Fișiere"), fmt_compact(r.files)),
                (tr(l, "Scan time", "Timp scanare"), self.scan_time.map_or("—".into(), |d| format!("{:.1} s", d.as_secs_f32()))),
            ] {
                card_frame(PANEL, 14.0, 12.0).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(side_w - 28.0);
                        ui.set_min_height(60.0);
                        ui.label(RichText::new(label).size(12.0).color(DIM));
                        ui.label(RichText::new(value).size(20.0).strong());
                    });
                });
            }
        });
    }

    pub fn status(&mut self, ui: &mut egui::Ui, l: Lang) {
        if let Some(msg) = self.error.clone() {
            ui.colored_label(DANGER_TEXT, msg);
            if ui.small_button("OK").clicked() {
                self.error = None;
            }
        } else if !self.sim_removed.is_empty() {
            ui.label(
                RichText::new(format!(
                    "{}: {} {} · {} {}",
                    tr(l, "Simulation", "Simulare"),
                    fmt_n(l, self.sim_removed.len() as u64),
                    tr(l, "items marked", "elemente marcate"),
                    tr(l, "would free", "ar elibera"),
                    human_size(self.sim_total())
                ))
                .strong()
                .color(ACCENT),
            );
            if ui.small_button(tr(l, "Clear", "Golește")).clicked() {
                self.sim_removed.clear();
            }
        } else if self.scanning {
            ui.spinner();
            ui.label(format!(
                "{}  {} {}  ·  {}",
                tr(l, "Scanning…", "Se scanează…"),
                fmt_n(l, self.progress.files.load(Ordering::Relaxed)),
                tr(l, "files", "fișiere"),
                human_size(self.progress.bytes.load(Ordering::Relaxed)),
            ));
        } else if let Some(sel) = &self.selected {
            let size = self.root.as_ref().and_then(|r| find(r, sel)).map_or(0, |n| n.size);
            ui.label(RichText::new(format!("{}:", tr(l, "Selected", "Selectat"))).color(DIM));
            ui.label(sel.display().to_string());
            ui.label(RichText::new(format!("·  {}", human_size(size))).strong());
        } else if let Some(r) = &self.root {
            ui.label(
                RichText::new(format!(
                    "{}  ·  {} {}  ·  {} {}",
                    human_size(r.size),
                    fmt_n(l, r.files),
                    tr(l, "files", "fișiere"),
                    fmt_n(l, r.dirs),
                    tr(l, "folders", "foldere")
                ))
                .color(DIM),
            );
        }
        let ready = self.root.is_some() && !self.scanning && self.search.trim().is_empty();
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.add_enabled(ready, egui::Button::new(RichText::new(tr(l, "Collapse", "Restrânge")).size(12.0)).frame(false)).clicked() {
                self.expanded.clear();
                if let Some(r) = &self.root {
                    self.expanded.insert(r.path.clone());
                }
                self.version += 1;
            }
            if ui.add_enabled(ready, egui::Button::new(RichText::new(tr(l, "Expand 3 levels", "Extinde 3 niveluri")).size(12.0)).frame(false)).clicked() {
                self.expand_all(3);
            }
        });
    }

    fn welcome(&mut self, ui: &mut egui::Ui, l: Lang, pick: &mut Option<PathBuf>) {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.2).max(20.0));
            if self.scanning {
                ui.spinner();
                ui.add_space(8.0);
                ui.label(RichText::new(tr(l, "Scanning…", "Se scanează…")).size(18.0));
                ui.label(
                    RichText::new(format!(
                        "{} {}  ·  {}",
                        fmt_n(l, self.progress.files.load(Ordering::Relaxed)),
                        tr(l, "files", "fișiere"),
                        human_size(self.progress.bytes.load(Ordering::Relaxed))
                    ))
                    .color(DIM),
                );
            } else {
                ui.label(RichText::new(tr(l, "See what is using your disk space", "Vezi ce ocupă spațiu pe disc")).size(26.0).strong());
                ui.add_space(6.0);
                ui.label(
                    RichText::new(tr(
                        l,
                        "Pick a drive on the left or open a folder. Spaceprint scans it and shows a sortable tree: size, share of parent, files and last modified.",
                        "Alege o unitate din stânga sau deschide un folder. Spaceprint îl scanează și arată un arbore sortabil: mărime, pondere, fișiere și data modificării.",
                    ))
                    .color(DIM),
                );
                ui.add_space(18.0);
                if primary_btn(ui, tr(l, "Open folder…", "Alege folder…"), 190.0).clicked() {
                    *pick = rfd::FileDialog::new().pick_folder();
                }
            }
        });
    }

    fn inspector(&mut self, ctx: &egui::Context, l: Lang, sim: bool, actions: &mut Vec<Action>) {
        let root_path = self.root.as_ref().map(|r| r.path.clone()).unwrap_or_default();
        let root_size = self.root.as_ref().map_or(0, |r| r.size);
        egui::SidePanel::right("disk_side")
            .exact_width(296.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(SIDEBAR).stroke(Stroke::new(1.0_f32, PANEL)).inner_margin(Margin::symmetric(18.0, 18.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.side_tab, SideTab::Inspector, tr(l, "Inspector", "Detalii"));
                    ui.selectable_value(&mut self.side_tab, SideTab::Files, tr(l, "Largest files", "Fișiere mari"));
                });
                ui.add_space(8.0);
                match self.side_tab {
                    SideTab::Inspector => self.inspector_body(ui, l, sim, actions),
                    SideTab::Files => {

                            let max = self.top_files.first().map_or(1, |x| x.1).max(1);
                            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(
                                ui,
                                42.0,
                                self.top_files.len(),
                                |ui, range| {
                                    for i in range {
                                        let (p, size) = &self.top_files[i];
                                        let parent = p
                                            .parent()
                                            .and_then(|x| x.strip_prefix(&root_path).ok())
                                            .map(|x| x.display().to_string())
                                            .unwrap_or_default();
                                        let sub = if parent.is_empty() { root_path.display().to_string() } else { parent };
                                        let r = list_row(
                                            ui,
                                            self.selected.as_deref() == Some(p.as_path()),
                                            None,
                                            &file_name(p),
                                            &sub,
                                            &human_size(*size),
                                            &format!("{:.1}%", *size as f64 / root_size.max(1) as f64 * 100.0),
                                            *size as f32 / max as f32,
                                            category_color(category_of(&file_name(p))),
                                        );
                                        if r.clicked() {
                                            actions.push(Action::Select(p.clone()));
                                        }
                                        r.on_hover_text(p.display().to_string()).context_menu(|ui| {
                                            item_menu(ui, l, p, actions);
                                        });
                                    }
                                },
                            );
                        
                    }
                }
            });
    }

    fn inspector_body(&mut self, ui: &mut egui::Ui, l: Lang, sim: bool, actions: &mut Vec<Action>) {
        let Some(sel) = self.selected.clone() else {
            ui.add_space(20.0);
            ui.label(RichText::new(tr(l, "Select a file or folder to see its details.", "Selectează un fișier sau folder ca să vezi detaliile.")).color(DIM));
            return;
        };
        let (size, is_dir, files) = self
            .root
            .as_ref()
            .and_then(|r| find(r, &sel))
            .map_or((0, false, 0), |n| (n.size, n.is_dir, n.files));
        let (psize, pname) = sel
            .parent()
            .and_then(|p| self.root.as_ref().and_then(|r| find(r, p)))
            .map(|n| (n.size, file_name(&n.path)))
            .unwrap_or_else(|| (self.root.as_ref().map_or(0, |r| r.size), String::from("C:\\")));
        let info = knowledge::explain(&sel);

        ui.horizontal(|ui| {
            let (ic, _) = ui.allocate_exact_size(vec2(26.0, 22.0), Sense::hover());
            if is_dir {
                ui.painter().rect_filled(ic, 4.0, Color32::from_rgb(0xEB, 0xCB, 0x8B));
            } else {
                ui.painter().rect_filled(egui::Rect::from_center_size(ic.center(), vec2(18.0, 22.0)), 3.0, category_color(category_of(&file_name(&sel))));
            }
            ui.vertical(|ui| {
                ui.add(egui::Label::new(RichText::new(file_name(&sel)).size(17.0).strong()).truncate());
                ui.add(egui::Label::new(RichText::new(sel.display().to_string()).size(11.5).color(DIM).monospace()).truncate());
            });
        });
        ui.add_space(10.0);
        let half = (ui.available_width() - 10.0) / 2.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (label, value) in [
                (tr(l, "Size", "Mărime").to_string(), human_size(size)),
                (format!("{} {}", tr(l, "Of", "Din"), pname), format!("{:.1}%", size as f64 / psize.max(1) as f64 * 100.0)),
            ] {
                card_frame(BG, 12.0, 10.0).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(half - 24.0);
                        ui.add(egui::Label::new(RichText::new(label).size(11.5).color(DIM)).truncate());
                        ui.label(RichText::new(value).size(19.0).strong());
                    });
                });
            }
        });
        if is_dir {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{} {}", fmt_n(l, files), tr(l, "files inside", "fișiere înăuntru"))).size(12.0).color(DIM));
        }
        if let Some(i) = &info {
            ui.add_space(10.0);
            card_frame(BG, 14.0, 12.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(format!("● {}", i.tag(l))).size(12.0).strong().color(safety_color(i.safety)));
                ui.add_space(4.0);
                ui.label(RichText::new(i.text(l)).size(13.0).color(TEXT2));
            });
        }
        ui.add_space(10.0);
        let w = ui.available_width();
        if ghost_btn(ui, tr(l, "Show in Explorer", "Arată în Explorer"), w, true).clicked() {
            actions.push(Action::Explorer(sel.clone()));
        }
        if ghost_btn(ui, tr(l, "Copy path", "Copiază calea"), w, true).clicked() {
            actions.push(Action::CopyPath(sel.clone()));
        }
        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            if primary_btn(ui, tr(l, "Simulate deletion", "Simulează ștergerea"), w).clicked() {
                actions.push(Action::SimMark(sel.clone()));
            }
            if danger_ghost_btn(
                ui,
                if sim { tr(l, "Simulate move to Recycle Bin…", "Simulează mutarea în Coș…") } else { tr(l, "Move to Recycle Bin…", "Mută în Coșul de reciclare…") },
                w,
            )
            .clicked()
            {
                actions.push(Action::AskDelete(sel.clone()));
            }
            if let (Some(i), false) = (&info, sim) {
                if i.safety == Safety::Keep {
                    ui.label(
                        RichText::new(tr(l, "Deleting this can break Windows or installed programs.", "Ștergerea poate strica Windows sau programele instalate."))
                            .size(12.0)
                            .color(DANGER_TEXT),
                    );
                }
            }
        });
    }

    pub fn ui(&mut self, ctx: &egui::Context, l: Lang, sim: bool) {
        self.poll(ctx);
        let mut actions: Vec<Action> = Vec::new();
        let mut pick: Option<PathBuf> = None;

        if self.root.is_some() {
            self.ensure_rows();
            self.inspector(ctx, l, sim, &mut actions);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin::symmetric(20.0, 0.0)))
            .show(ctx, |ui| {
                if self.root.is_none() {
                    self.welcome(ui, l, &mut pick);
                    return;
                }
                self.header(ui, l, &mut pick);
                self.summary(ui, l);
                ui.add_space(14.0);
                self.tree_table(ui, l, &mut actions);
            });

        // delete confirmation
        if let Some(p) = self.pending_delete.clone() {
            let size = self.root.as_ref().and_then(|r| find(r, &p)).map_or(0, |n| n.size);
            let (mut cancel, mut confirm) = (false, false);
            let info = knowledge::explain(&p);
            egui::Window::new(if sim { tr(l, "Simulate deletion?", "Simulezi ștergerea?") } else { tr(l, "Move to Recycle Bin?", "Muți în Coșul de reciclare?") })
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                .show(ctx, |ui| {
                    ui.set_max_width(460.0);
                    ui.label(RichText::new(file_name(&p)).strong().size(15.0));
                    ui.label(RichText::new(p.display().to_string()).small().color(DIM));
                    ui.label(human_size(size));
                    ui.add_space(6.0);
                    if let Some(i) = &info {
                        ui.add_space(4.0);
                        ui.label(RichText::new(format!("● {}", i.tag(l))).strong().color(safety_color(i.safety)));
                        ui.label(RichText::new(i.text(l)).small().color(DIM));
                        if i.safety == Safety::Keep && !sim {
                            ui.label(
                                RichText::new(tr(
                                    l,
                                    "Deleting this can break Windows or installed programs.",
                                    "Ștergerea poate strica Windows sau programele instalate.",
                                ))
                                .color(DANGER)
                                .strong(),
                            );
                        }
                    }
                    ui.add_space(6.0);
                    ui.label(if sim {
                        tr(l, "Simulation: the item is only marked, nothing is deleted.", "Simulare: elementul e doar marcat, nu se șterge nimic.")
                    } else {
                        tr(l, "This item will be moved to the Recycle Bin.", "Elementul va fi mutat în Coșul de reciclare.")
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(if sim { tr(l, "Simulate", "Simulează") } else { tr(l, "Move to Recycle Bin", "Mută în Coș") }).color(TEXT),
                                )
                                .fill(if sim { PRIMARY } else { DANGER }),
                            )
                            .clicked()
                        {
                            confirm = true;
                        }
                        if ui.button(tr(l, "Cancel", "Anulează")).clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                self.pending_delete = None;
                self.do_delete(l, p, sim);
            } else if cancel {
                self.pending_delete = None;
            }
        }

        if let Some(p) = pick {
            self.start_scan(p);
        }
        for a in actions {
            self.apply(ctx, a);
        }
    }

    fn header_cell(&mut self, ui: &mut egui::Ui, rect: egui::Rect, label: &str, key: SortKey, right: bool) {
        let resp = ui.interact(rect, ui.id().with(label), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 0.0, tint(TEXT, 14));
        }
        let active = self.sort.0 == key;
        let arrow = if active { if self.sort.1 { " ▾" } else { " ▴" } } else { "" };
        let (pos, anchor) = if right {
            (pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER)
        } else {
            (pos2(rect.left() + 14.0, rect.center().y), Align2::LEFT_CENTER)
        };
        ui.painter().text(pos, anchor, format!("{label}{arrow}"), FontId::proportional(12.5), if active { ACCENT } else { DIM });
        if resp.clicked() {
            if self.sort.0 == key {
                self.sort.1 = !self.sort.1;
            } else {
                self.sort = (key, key != SortKey::Name);
            }
            self.version += 1;
        }
    }

    fn tree_table(&mut self, ui: &mut egui::Ui, l: Lang, actions: &mut Vec<Action>) {
        const W_MOD: f32 = 130.0;
        const W_FILES: f32 = 70.0;
        const W_PCT: f32 = 176.0;
        const W_SIZE: f32 = 92.0;

        let avail = ui.available_size();
        let sim_set = &self.sim_removed;
        let _ = sim_set;
        egui::Frame::none()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0_f32, PANEL))
            .rounding(12.0)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
                ui.set_min_size(vec2(avail.x - 2.0, avail.y - 2.0));
                let width = ui.available_width();
                // narrow window: drop Modified, then Files, so the name column keeps room
                let mut w_mod = W_MOD;
                let mut w_files = W_FILES;
                if width - (w_mod + w_files + W_PCT + W_SIZE) < 250.0 {
                    w_mod = 0.0;
                }
                if width - (w_mod + w_files + W_PCT + W_SIZE) < 250.0 {
                    w_files = 0.0;
                }
                let (hdr, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
                ui.painter().rect_filled(hdr, Rounding { nw: 11.0, ne: 11.0, sw: 0.0, se: 0.0 }, PANEL);
                let mut x = hdr.right();
                let mut cols: Vec<(egui::Rect, &str, SortKey, bool)> = vec![];
                for (w, label, key) in [
                    (w_mod, tr(l, "Modified", "Modificat"), SortKey::Modified),
                    (w_files, tr(l, "Files", "Fișiere"), SortKey::Files),
                    (W_PCT, tr(l, "% of parent", "% din părinte"), SortKey::Percent),
                    (W_SIZE, tr(l, "Size", "Mărime"), SortKey::Size),
                ] {
                    if w == 0.0 {
                        continue;
                    }
                    cols.push((egui::Rect::from_min_max(pos2(x - w, hdr.top()), pos2(x, hdr.bottom())), label, key, key != SortKey::Percent));
                    x -= w;
                }
                cols.push((egui::Rect::from_min_max(hdr.min, pos2(x, hdr.bottom())), tr(l, "Name", "Nume"), SortKey::Name, false));
                for (rect, label, key, right) in cols {
                    self.header_cell(ui, rect, label, key, right);
                }

                let name_right = hdr.right() - (w_mod + w_files + W_PCT + W_SIZE);
                let n = self.rows.len();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_H, n, |ui, range| {
                    for i in range {
                        let row = &self.rows[i];
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                        let p = ui.painter();
                        let selected = self.selected.as_deref() == Some(row.path.as_path());
                        if selected {
                            p.rect_filled(rect, 0.0, SEL);
                        } else if resp.hovered() {
                            p.rect_filled(rect, 0.0, tint(TEXT, 12));
                        } else if i % 2 == 1 {
                            p.rect_filled(rect, 0.0, tint(PANEL, 100));
                        }
                        let cy = rect.center().y;
                        let indent = 14.0 + row.depth as f32 * 18.0;
                        let ax = rect.left() + indent;
                        if row.expandable {
                            let c = pos2(ax + 6.0, cy);
                            let pts = if row.expanded {
                                vec![pos2(c.x - 4.5, c.y - 2.5), pos2(c.x + 4.5, c.y - 2.5), pos2(c.x, c.y + 3.5)]
                            } else {
                                vec![pos2(c.x - 2.5, c.y - 4.5), pos2(c.x - 2.5, c.y + 4.5), pos2(c.x + 3.5, c.y)]
                            };
                            p.add(Shape::convex_polygon(pts, DIM, Stroke::NONE));
                        }
                        let ix = ax + 20.0;
                        if row.is_dir {
                            let gold = Color32::from_rgb(0xEB, 0xCB, 0x8B);
                            p.rect_filled(egui::Rect::from_min_size(pos2(ix, cy - 6.0), vec2(15.0, 12.0)), 2.5, gold);
                            p.rect_filled(egui::Rect::from_min_size(pos2(ix, cy - 8.0), vec2(7.0, 3.0)), 1.5, gold);
                        } else {
                            p.rect_filled(
                                egui::Rect::from_min_size(pos2(ix + 2.0, cy - 7.0), vec2(11.0, 14.0)),
                                2.0,
                                category_color(category_of(&row.name)),
                            );
                        }
                        let info = knowledge::explain(&row.path);
                        let simmed = self.sim_removed.contains(&row.path);
                        let name_col = if simmed { DIM } else { TEXT };
                        let galley = p.layout_no_wrap(row.name.clone(), FontId::proportional(13.5), name_col);
                        let name_x = ix + 22.0;
                        let max_name = (name_right - 12.0 - name_x).max(30.0);
                        let clip = egui::Rect::from_min_max(pos2(name_x, rect.top()), pos2(name_x + max_name, rect.bottom()));
                        let gw = galley.size().x;
                        p.with_clip_rect(clip).galley(pos2(name_x, cy - galley.size().y / 2.0), galley, name_col);
                        let tag_x = name_x + gw.min(max_name) + 10.0;
                        if simmed {
                            let label = tr(l, "✕ would be deleted", "✕ s-ar șterge");
                            if tag_x + pill_width(p, label) < name_right {
                                pill(p, pos2(tag_x, cy), label, DANGER_TEXT);
                            }
                        } else if let Some(i) = &info {
                            if tag_x + pill_width(p, i.tag(l)) < name_right {
                                pill(p, pos2(tag_x, cy), i.tag(l), safety_color(i.safety));
                            }
                        }
                        let mut x = rect.right();
                        if w_mod > 0.0 {
                            p.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, fmt_time(row.modified), FontId::proportional(12.5), DIM);
                            x -= w_mod;
                        }
                        if w_files > 0.0 {
                            p.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, fmt_n(l, row.files), FontId::proportional(12.5), DIM);
                            x -= w_files;
                        }
                        let frac = if row.parent_size > 0 { (row.size as f32 / row.parent_size as f32).min(1.0) } else { 0.0 };
                        let bar = egui::Rect::from_min_size(pos2(x - W_PCT + 24.0, cy - 3.0), vec2(W_PCT - 24.0 - 52.0, 6.0));
                        p.rect_filled(bar, 3.0, RAISED);
                        if frac > 0.0 {
                            let fill = if row.is_dir { BAR } else { category_color(category_of(&row.name)) };
                            p.rect_filled(egui::Rect::from_min_size(bar.min, vec2((bar.width() * frac).max(2.0), 6.0)), 3.0, fill);
                        }
                        p.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, format!("{:.1}%", frac * 100.0), FontId::proportional(11.5), DIM);
                        x -= W_PCT;
                        p.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, human_size(row.size), FontId::proportional(13.0), TEXT);

                        if resp.clicked() {
                            let on_arrow = resp.interact_pointer_pos().map_or(false, |pp| pp.x < ax + 18.0);
                            actions.push(Action::Select(row.path.clone()));
                            if row.expandable && on_arrow {
                                actions.push(Action::Toggle(row.path.clone()));
                            }
                        }
                        if resp.double_clicked() && row.expandable {
                            actions.push(Action::Toggle(row.path.clone()));
                        }
                        let path = row.path.clone();
                        let tip = match &info {
                            Some(i) => format!("{}\n{}: {}", path.display(), i.tag(l), i.text(l)),
                            None => path.display().to_string(),
                        };
                        resp.on_hover_text(tip).context_menu(|ui| {
                            actions.push(Action::Select(path.clone()));
                            item_menu(ui, l, &path, actions);
                        });
                    }
                });
            });
    }
}

fn item_menu(ui: &mut egui::Ui, l: Lang, p: &Path, actions: &mut Vec<Action>) {
    if ui.button(tr(l, "Show in Explorer", "Arată în Explorer")).clicked() {
        actions.push(Action::Explorer(p.to_path_buf()));
        ui.close_menu();
    }
    if ui.button(tr(l, "Copy path", "Copiază calea")).clicked() {
        actions.push(Action::CopyPath(p.to_path_buf()));
        ui.close_menu();
    }
    ui.separator();
    if ui.button(RichText::new(tr(l, "Move to Recycle Bin…", "Mută în Coșul de reciclare…")).color(DANGER_TEXT)).clicked() {
        actions.push(Action::AskDelete(p.to_path_buf()));
        ui.close_menu();
    }
}

/// A custom-painted list row: title + subtitle on the left, size + percent on the right, usage bar below.
#[allow(clippy::too_many_arguments)]
pub fn list_row(
    ui: &mut egui::Ui,
    selected: bool,
    swatch: Option<Color32>,
    title: &str,
    sub: &str,
    size_txt: &str,
    pct_txt: &str,
    frac: f32,
    accent: Color32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 6.0, SEL);
    } else if resp.hovered() {
        p.rect_filled(rect, 6.0, tint(TEXT, 12));
    }
    let mut x = rect.left() + 10.0;
    if let Some(c) = swatch {
        p.rect_filled(egui::Rect::from_min_size(pos2(x, rect.top() + 9.0), vec2(12.0, 12.0)), 3.0, c);
        x += 20.0;
    }
    let clip = egui::Rect::from_min_max(rect.min, pos2(rect.right() - 86.0, rect.bottom()));
    let pc = p.with_clip_rect(clip);
    pc.text(pos2(x, rect.top() + 6.0), Align2::LEFT_TOP, title, FontId::proportional(14.0), TEXT);
    pc.text(pos2(x, rect.top() + 23.0), Align2::LEFT_TOP, sub, FontId::proportional(11.5), DIM);
    p.text(pos2(rect.right() - 10.0, rect.top() + 6.0), Align2::RIGHT_TOP, size_txt, FontId::proportional(14.0), TEXT);
    p.text(pos2(rect.right() - 10.0, rect.top() + 23.0), Align2::RIGHT_TOP, pct_txt, FontId::proportional(11.5), DIM);
    let bar_w = (rect.width() - 20.0) * frac.clamp(0.0, 1.0);
    p.rect_filled(
        egui::Rect::from_min_size(pos2(rect.left() + 10.0, rect.bottom() - 4.0), vec2(rect.width() - 20.0, 2.0)),
        1.0,
        BORDER.gamma_multiply(0.6),
    );
    if bar_w > 0.5 {
        p.rect_filled(egui::Rect::from_min_size(pos2(rect.left() + 10.0, rect.bottom() - 4.0), vec2(bar_w, 2.0)), 1.0, accent);
    }
    resp
}

pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        (b'A'..=b'Z')
            .map(|c| PathBuf::from(format!("{}:\\", c as char)))
            .filter(|p| p.exists())
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec![PathBuf::from("/")]
    }
}
