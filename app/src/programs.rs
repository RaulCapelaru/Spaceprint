//! "Programs" view: installed software ranked by real disk footprint + Revo-style uninstaller.

use crate::disk::open_in_explorer;
use crate::i18n::{fmt_n, tr, Lang};
use crate::theme::*;
use crate::widgets::{card_frame, danger_btn, draw_check, ghost_btn, section_label, text_at, tint};
use crate::uninstall::{self as un, Confidence, Footprint, Leftover, Program};
use spaceprint_core::human_size;
use eframe::egui::{self, pos2, vec2, Align2, FontId, RichText, Sense};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver};

const ROW_H: f32 = 44.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Col {
    Name,
    Version,
    Date,
    Reported,
    Footprint,
}

enum Msg {
    Started(usize),
    Done(String),
    Finished,
}

enum Wizard {
    None,
    Confirm { progs: Vec<Program>, restore: bool, silent: bool },
    Preparing { progs: Vec<Program>, silent: bool, rx: Receiver<Result<(), String>> },
    RestoreFailed { progs: Vec<Program>, silent: bool, err: String },
    Running { progs: Vec<Program>, rx: Receiver<Msg>, current: usize, log: Vec<String> },
    Scanning { progs: Vec<Program>, rx: Receiver<Vec<Leftover>>, log: Vec<String>, uninstalled: bool },
    Leftovers { progs: Vec<Program>, items: Vec<Leftover>, log: Vec<String>, uninstalled: bool },
}

pub struct ProgramsView {
    programs: Vec<Program>,
    footprints: Vec<Option<Footprint>>,
    fp_rx: Option<Receiver<(usize, Footprint)>>,
    fp_done: usize,
    loaded: bool,
    search: String,
    sort: (Col, bool),
    selected: Option<usize>,
    wizard: Wizard,
    notice: Option<String>,
    elevated: bool,
    sim: bool,
    checked: HashSet<usize>,
}

impl ProgramsView {
    pub fn new() -> Self {
        Self {
            programs: vec![],
            footprints: vec![],
            fp_rx: None,
            fp_done: 0,
            loaded: false,
            search: String::new(),
            sort: (Col::Footprint, true),
            selected: None,
            wizard: Wizard::None,
            notice: None,
            elevated: false,
            sim: false,
            checked: HashSet::new(),
        }
    }

    pub fn reload(&mut self) {
        self.programs = un::load_programs();
        self.footprints = vec![None; self.programs.len()];
        self.fp_done = 0;
        self.selected = None;
        self.checked.clear();
        self.loaded = true;
        #[cfg(debug_assertions)]
        if let Ok(v) = std::env::var("SPACEPRINT_DEMO_BATCH") {
            for i in 0..3.min(self.programs.len()) {
                self.checked.insert(i);
            }
            if v == "confirm" {
                let progs: Vec<Program> = self.programs.iter().take(3).cloned().collect();
                self.wizard = Wizard::Confirm { progs, restore: false, silent: false };
            }
        }
        let progs = self.programs.clone();
        let (tx, rx) = channel();
        self.fp_rx = Some(rx);
        std::thread::spawn(move || {
            for (i, p) in progs.iter().enumerate() {
                if tx.send((i, un::footprint(p))).is_err() {
                    break; // view was reloaded
                }
            }
        });
    }

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.fp_rx {
            let mut got = false;
            while let Ok((i, f)) = rx.try_recv() {
                if i < self.footprints.len() {
                    self.footprints[i] = Some(f);
                    self.fp_done += 1;
                    got = true;
                }
            }
            if self.fp_done >= self.programs.len() {
                self.fp_rx = None;
            } else if got || self.fp_rx.is_some() {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
    }


    pub fn status(&mut self, ui: &mut egui::Ui, l: Lang) {
        if let Some(n) = self.notice.clone() {
            ui.label(RichText::new(n).color(WARN));
            if ui.small_button("OK").clicked() {
                self.notice = None;
            }
            return;
        }
        let total: u64 = self.footprints.iter().flatten().map(|f| f.total()).sum();
        ui.label(
            RichText::new(format!(
                "{} {}  ·  {} {}",
                fmt_n(l, self.programs.len() as u64),
                tr(l, "programs", "programe"),
                human_size(total),
                tr(l, "real footprint", "amprentă reală")
            ))
            .color(DIM),
        );
        if self.fp_rx.is_some() {
            ui.spinner();
            ui.label(RichText::new(format!("{} {}/{}", tr(l, "Analyzing", "Se analizează"), self.fp_done, self.programs.len())).color(DIM));
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, l: Lang, elevated: bool, sim: bool) {
        self.elevated = elevated;
        self.sim = sim;
        if !self.loaded {
            self.reload();
        }
        self.poll(ctx);

        if let Some(idx) = self.selected.filter(|i| *i < self.programs.len()) {
            self.inspector(ctx, l, idx, elevated, sim);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(20.0, 0.0)))
            .show(ctx, |ui| {
                if !elevated {
                    ui.add_space(10.0);
                    egui::Frame::none().fill(tint(WARN, 28)).rounding(8.0).inner_margin(egui::Margin::symmetric(12.0, 7.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(tr(
                                    l,
                                    "Not running as administrator – some uninstallers and the restore point will fail.",
                                    "Nu rulează ca administrator – unele dezinstalări și punctul de restaurare vor eșua.",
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
                if self.programs.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(120.0);
                        ui.label(
                            RichText::new(tr(
                                l,
                                "No installed programs found (this view works on Windows).",
                                "Nu am găsit programe instalate (această secțiune funcționează pe Windows).",
                            ))
                            .color(DIM),
                        );
                    });
                    return;
                }
                self.header(ui, l);
                self.summary(ui, l, elevated, sim);
                ui.add_space(14.0);
                self.batch_bar(ui, l, elevated);
                self.table(ui, l);
            });

        self.wizard_ui(ctx, l);
    }

    fn header(&mut self, ui: &mut egui::Ui, l: Lang) {
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 64.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.vertical(|ui| {
                ui.add_space(10.0);
                ui.label(RichText::new(tr(l, "Programs", "Programe")).size(20.0).strong());
                ui.label(
                    RichText::new(format!(
                        "{} {} · {}",
                        fmt_n(l, self.programs.len() as u64),
                        tr(l, "installed", "instalate"),
                        tr(l, "ranked by real footprint", "ordonate după amprenta reală")
                    ))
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
                        .hint_text(tr(l, "Search programs…", "Caută programe…"))
                        .vertical_align(egui::Align::Center)
                        .margin(egui::Margin::symmetric(10.0, 6.0)),
                );
            });
        });
    }

    fn summary(&self, ui: &mut egui::Ui, l: Lang, elevated: bool, sim: bool) {
        let reported: u64 = self.programs.iter().map(|p| p.reported_size).sum();
        let real: u64 = self.footprints.iter().flatten().map(|f| f.total()).sum();
        let hidden = real.saturating_sub(reported);
        let total_w = ui.available_width();
        let side_w = 220.0;
        let main_w = total_w - side_w - 12.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            card_frame(PANEL, 14.0, 12.0).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(main_w - 28.0);
                    ui.set_min_height(66.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr(l, "Windows reports vs. what is really on disk", "Ce raportează Windows vs. ce e de fapt pe disc")).size(12.0).color(DIM));
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{}", human_size(reported))).size(20.0).strong());
                        ui.label(RichText::new(tr(l, "reported", "raportat")).size(12.0).color(DIM));
                        ui.add_space(10.0);
                        ui.label(RichText::new(human_size(real)).size(20.0).strong().color(ACCENT));
                        ui.label(RichText::new(tr(l, "found by Spaceprint", "găsit de Spaceprint")).size(12.0).color(DIM));
                    });
                    ui.add_space(6.0);
                    let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
                    let pa = ui.painter();
                    pa.rect_filled(bar, 4.0, BG);
                    let denom = real.max(reported).max(1) as f32;
                    let w1 = bar.width() * (reported.min(real) as f32 / denom);
                    let w2 = bar.width() * (hidden as f32 / denom);
                    if w1 > 0.0 {
                        pa.rect_filled(egui::Rect::from_min_size(bar.min, vec2(w1.max(3.0), 8.0)), 4.0, BAR);
                    }
                    if w2 > 0.0 {
                        pa.rect_filled(egui::Rect::from_min_size(pos2(bar.min.x + w1, bar.min.y), vec2(w2.max(3.0), 8.0)), 4.0, ACCENT);
                    }
                });
            });
            card_frame(PANEL, 14.0, 12.0).show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(side_w - 28.0);
                    ui.set_min_height(66.0);
                    ui.label(RichText::new(tr(l, "Restore point", "Punct de restaurare")).size(12.0).color(DIM));
                    let (txt, col) = if sim {
                        (tr(l, "Skipped (simulation)", "Omis (simulare)"), DIM)
                    } else if elevated {
                        (tr(l, "Ready", "Pregătit"), OK)
                    } else {
                        (tr(l, "Needs admin", "Cere admin"), WARN)
                    };
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 4.5, col);
                        ui.label(RichText::new(txt).size(17.0).strong());
                    });
                    ui.label(RichText::new(tr(l, "Created before every uninstall", "Creat înainte de fiecare dezinstalare")).size(11.0).color(DIM));
                });
            });
        });
    }

    fn batch_bar(&mut self, ui: &mut egui::Ui, l: Lang, elevated: bool) {
        if self.checked.is_empty() {
            return;
        }
        let mut idx: Vec<usize> = self
            .checked
            .iter()
            .copied()
            .filter(|i| *i < self.programs.len() && !self.programs[*i].is_system_component())
            .collect();
        if idx.is_empty() {
            return;
        }
        idx.sort_unstable();
        let total: u64 = idx.iter().filter_map(|&i| self.footprints[i].as_ref()).map(|f| f.total()).sum();
        card_frame(tint(PRIMARY, 90), 14.0, 9.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} {}  ·  {} {}",
                        idx.len(),
                        tr(l, "selected", "selectate"),
                        human_size(total),
                        tr(l, "real footprint", "amprentă reală"),
                    ))
                    .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.sim { tr(l, "Simulate uninstall…", "Simulează dezinstalarea…") } else { tr(l, "Uninstall selected…", "Dezinstalează selecția…") };
                    if danger_btn(ui, label, 190.0, true).clicked() {
                        let progs: Vec<Program> = idx.iter().map(|&i| self.programs[i].clone()).collect();
                        self.wizard = Wizard::Confirm { progs, restore: elevated, silent: false };
                    }
                    if ghost_btn(ui, tr(l, "Clear", "Șterge"), 70.0, true).clicked() {
                        self.checked.clear();
                    }
                });
            });
        });
        ui.add_space(10.0);
    }

    fn inspector(&mut self, ctx: &egui::Context, l: Lang, idx: usize, elevated: bool, sim: bool) {
        let prog = self.programs[idx].clone();
        let fp = self.footprints[idx].clone();
        egui::SidePanel::right("prog_inspector")
            .exact_width(296.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(SIDEBAR).inner_margin(egui::Margin::same(16.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::hover());
                    ui.painter().rect_filled(r, 8.0, tint(ACCENT, 40));
                    let ch = prog.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                    text_at(ui.painter(), r.center(), Align2::CENTER_CENTER, ch, 16.0, ACCENT);
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(RichText::new(&prog.name).size(15.0).strong()).truncate());
                        let mut meta = vec![];
                        if !prog.publisher.is_empty() {
                            meta.push(prog.publisher.clone());
                        }
                        if !prog.version.is_empty() {
                            meta.push(format!("v{}", prog.version));
                        }
                        ui.add(egui::Label::new(RichText::new(meta.join(" · ")).size(11.5).color(DIM)).truncate());
                    });
                });
                ui.add_space(12.0);
                match &fp {
                    Some(f) => {
                        let half = (ui.available_width() - 8.0) / 2.0;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for (label, value) in [
                                (tr(l, "Real footprint", "Amprentă reală").to_string(), human_size(f.total())),
                                (tr(l, "Reported", "Raportat").to_string(), if prog.reported_size > 0 { human_size(prog.reported_size) } else { "—".into() }),
                            ] {
                                card_frame(BG, 12.0, 10.0).show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(half - 24.0);
                                        ui.add(egui::Label::new(RichText::new(label).size(11.5).color(DIM)).truncate());
                                        ui.label(RichText::new(value).size(18.0).strong());
                                    });
                                });
                            }
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "{} {} + {} {}",
                                human_size(f.install),
                                tr(l, "program", "program"),
                                human_size(f.data),
                                tr(l, "user data", "date utilizator")
                            ))
                            .size(12.0)
                            .color(DIM),
                        );
                        ui.add_space(10.0);
                        section_label(ui, tr(l, "WHERE IT LIVES", "UNDE SE AFLĂ"));
                        for (p, s) in f.items.iter().take(6) {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("{:>9}", human_size(*s))).monospace().size(11.5).color(ACCENT));
                                ui.add(egui::Label::new(RichText::new(p.display().to_string()).size(11.5).color(TEXT2)).truncate());
                            });
                        }
                    }
                    None => {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(RichText::new(tr(l, "Measuring footprint…", "Se măsoară amprenta…")).color(DIM));
                        });
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    let w = ui.available_width();
                    let label = if sim { tr(l, "Simulate uninstall…", "Simulează dezinstalarea…") } else { tr(l, "Uninstall…", "Dezinstalează…") };
                    let system = prog.is_system_component();
                    if danger_btn(ui, label, w, !system).clicked() && !system {
                        self.wizard = Wizard::Confirm { progs: vec![prog.clone()], restore: elevated, silent: false };
                    }
                    if !system && ghost_btn(ui, tr(l, "Scan for leftovers", "Caută resturi"), w, true).clicked() {
                        self.wizard = Self::scan_wizard(vec![prog.clone()], vec![], false);
                    }
                    if let Some(loc) = &prog.install_location {
                        if ghost_btn(ui, tr(l, "Open install folder", "Deschide folderul"), w, true).clicked() {
                            open_in_explorer(loc);
                        }
                    }
                    if system {
                        ui.label(
                            RichText::new(tr(
                                l,
                                "Windows component in use by the system. Uninstalling it can break Windows and apps (Teams, Widgets, Outlook). Not recommended.",
                                "Componentă Windows folosită de sistem. Dezinstalarea poate strica Windows și aplicații (Teams, Widgets, Outlook). Nu se recomandă.",
                            ))
                            .size(11.5)
                            .color(WARN),
                        );
                    }
                    ui.label(
                        RichText::new(if sim {
                            tr(l, "Simulation: nothing will be changed.", "Simulare: nu se schimbă nimic.")
                        } else {
                            tr(l, "A restore point is created first.", "Se creează întâi un punct de restaurare.")
                        })
                        .size(11.5)
                        .color(DIM),
                    );
                });
            });
    }

    fn visible(&self) -> Vec<usize> {
        let q = self.search.to_lowercase();
        let mut v: Vec<usize> = (0..self.programs.len())
            .filter(|&i| {
                q.is_empty()
                    || self.programs[i].name.to_lowercase().contains(&q)
                    || self.programs[i].publisher.to_lowercase().contains(&q)
            })
            .collect();
        let fp = |i: usize| self.footprints[i].as_ref().map_or(0, |f| f.total());
        v.sort_by(|&a, &b| {
            let (pa, pb) = (&self.programs[a], &self.programs[b]);
            let o = match self.sort.0 {
                Col::Name => pa.name.to_lowercase().cmp(&pb.name.to_lowercase()),
                Col::Version => pa.version.cmp(&pb.version),
                Col::Date => pa.install_date.cmp(&pb.install_date),
                Col::Reported => pa.reported_size.cmp(&pb.reported_size),
                Col::Footprint => fp(a).cmp(&fp(b)),
            };
            if self.sort.1 { o.reverse() } else { o }
        });
        v
    }

    fn hcell(&mut self, ui: &mut egui::Ui, rect: egui::Rect, label: &str, col: Col, right: bool) {
        let resp = ui.interact(rect, ui.id().with(("ph", label)), Sense::click());
        if resp.hovered() {
            ui.painter().rect_filled(rect, 0.0, tint(TEXT, 14));
        }
        let active = self.sort.0 == col;
        let arrow = if active { if self.sort.1 { " ▾" } else { " ▴" } } else { "" };
        let (pos, anchor) = if right {
            (pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER)
        } else {
            (pos2(rect.left() + 6.0, rect.center().y), Align2::LEFT_CENTER)
        };
        ui.painter().text(pos, anchor, format!("{label}{arrow}"), FontId::proportional(12.5), if active { ACCENT } else { DIM });
        if resp.clicked() {
            if active {
                self.sort.1 = !self.sort.1;
            } else {
                self.sort = (col, col != Col::Name && col != Col::Version);
            }
        }
    }

    fn table(&mut self, ui: &mut egui::Ui, l: Lang) {
        const W_FP: f32 = 190.0;
        const W_REP: f32 = 100.0;
        const W_DATE: f32 = 96.0;
        const W_VER: f32 = 110.0;
        const W_CHK: f32 = 40.0;
        const W_TILE: f32 = 32.0;

        let order = self.visible();
        let max_fp = self.footprints.iter().flatten().map(|f| f.total()).max().unwrap_or(1).max(1);
        let mut toggle: Option<usize> = None;
        let mut select: Option<usize> = None;
        egui::Frame::none().fill(SURFACE).stroke(egui::Stroke::new(1.0_f32, PANEL)).rounding(12.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let width = ui.available_width();
            let (hdr, _) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
            ui.painter().rect_filled(hdr, egui::Rounding { nw: 12.0, ne: 12.0, sw: 0.0, se: 0.0 }, PANEL);
            let mut x = hdr.right();
            let mut cells: Vec<(egui::Rect, &str, Col, bool)> = vec![];
            for (w, label, col) in [
                (W_FP, tr(l, "Real footprint", "Amprentă reală"), Col::Footprint),
                (W_REP, tr(l, "Reported", "Raportat"), Col::Reported),
                (W_DATE, tr(l, "Installed", "Instalat"), Col::Date),
                (W_VER, tr(l, "Version", "Versiune"), Col::Version),
            ] {
                cells.push((egui::Rect::from_min_max(pos2(x - w, hdr.top()), pos2(x, hdr.bottom())), label, col, true));
                x -= w;
            }
            cells.push((egui::Rect::from_min_max(pos2(hdr.left() + W_CHK, hdr.top()), pos2(x, hdr.bottom())), tr(l, "Program", "Program"), Col::Name, false));
            for (r, label, col, right) in cells {
                self.hcell(ui, r, label, col, right);
            }
            let name_right = hdr.right() - (W_FP + W_REP + W_DATE + W_VER);
            {
                let r = egui::Rect::from_min_size(hdr.left_top(), vec2(W_CHK, hdr.height()));
                let all = !order.is_empty() && order.iter().all(|i| self.checked.contains(i));
                let resp = ui.interact(r, ui.id().with("chk_all"), Sense::click());
                draw_check(ui.painter(), r.center(), all, resp.hovered());
                if resp.clicked() {
                    if all {
                        for i in &order {
                            self.checked.remove(i);
                        }
                    } else {
                        self.checked.extend(order.iter().copied());
                    }
                }
            }
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, ROW_H, order.len(), |ui, range| {
                for k in range {
                    let i = order[k];
                    let p = &self.programs[i];
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
                    let pa = ui.painter();
                    let sel = self.selected == Some(i);
                    if sel {
                        pa.rect_filled(rect, 0.0, SEL);
                    } else if resp.hovered() {
                        pa.rect_filled(rect, 0.0, tint(TEXT, 12));
                    } else if k % 2 == 1 {
                        pa.rect_filled(rect, 0.0, tint(PANEL, 70));
                    }
                    let cy = rect.center().y;
                    // letter tile
                    let tile = egui::Rect::from_center_size(pos2(rect.left() + W_CHK + W_TILE / 2.0, cy), vec2(W_TILE, W_TILE));
                    pa.rect_filled(tile, 8.0, tint(category_tile(&p.name), 46));
                    let ch = p.name.chars().next().unwrap_or('?').to_uppercase().to_string();
                    text_at(pa, tile.center(), Align2::CENTER_CENTER, ch, 14.0, category_tile(&p.name));
                    let tx = tile.right() + 10.0;
                    let clip = egui::Rect::from_min_max(rect.min, pos2(name_right - 8.0, rect.bottom()));
                    let pc = pa.with_clip_rect(clip);
                    pc.text(pos2(tx, cy - 8.0), Align2::LEFT_CENTER, &p.name, FontId::proportional(14.0), TEXT);
                    pc.text(pos2(tx, cy + 9.0), Align2::LEFT_CENTER, &p.publisher, FontId::proportional(11.5), DIM);
                    let mut x = rect.right();
                    // footprint: two-tone bar (program / user data) + size
                    match &self.footprints[i] {
                        Some(f) => {
                            let bar_w = W_FP - 92.0;
                            let bar = egui::Rect::from_min_size(pos2(x - W_FP + 10.0, cy - 3.0), vec2(bar_w, 6.0));
                            pa.rect_filled(bar, 3.0, tint(BORDER, 150));
                            let frac = f.total() as f32 / max_fp as f32;
                            let full = (bar_w * frac).max(2.0);
                            let w_inst = if f.total() > 0 { full * f.install as f32 / f.total() as f32 } else { 0.0 };
                            pa.rect_filled(egui::Rect::from_min_size(bar.min, vec2(full, 6.0)), 3.0, ACCENT);
                            if w_inst > 1.0 {
                                pa.rect_filled(egui::Rect::from_min_size(bar.min, vec2(w_inst, 6.0)), 3.0, BAR);
                            }
                            pa.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, human_size(f.total()), FontId::proportional(13.5), TEXT);
                        }
                        None => {
                            pa.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, "…", FontId::proportional(13.5), DIM);
                        }
                    }
                    x -= W_FP;
                    let rep = if p.reported_size > 0 { human_size(p.reported_size) } else { "—".into() };
                    pa.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, rep, FontId::proportional(13.0), DIM);
                    x -= W_REP;
                    pa.text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, &p.install_date, FontId::proportional(13.0), DIM);
                    x -= W_DATE;
                    pa.with_clip_rect(egui::Rect::from_min_max(pos2(x - W_VER, rect.top()), pos2(x, rect.bottom())))
                        .text(pos2(x - 10.0, cy), Align2::RIGHT_CENTER, &p.version, FontId::proportional(13.0), DIM);
                    let chk_rect = egui::Rect::from_min_size(rect.left_top(), vec2(W_CHK, ROW_H));
                    let chk = ui.interact(chk_rect, ui.id().with(("chk", i)), Sense::click());
                    draw_check(ui.painter(), chk_rect.center(), self.checked.contains(&i), chk.hovered());
                    if chk.clicked() {
                        toggle = Some(i);
                    } else if resp.clicked() || resp.double_clicked() {
                        select = Some(i);
                    }
                }
            });
        });
        if let Some(i) = select {
            self.selected = Some(i);
        }
        if let Some(i) = toggle {
            if !self.checked.remove(&i) {
                self.checked.insert(i);
            }
        }
    }


    // ───────────── wizard ─────────────

    fn title(l: Lang, progs: &[Program]) -> String {
        match progs {
            [one] => one.name.clone(),
            _ => format!("{} {}", progs.len(), tr(l, "programs", "programe")),
        }
    }

    /// Scan for leftovers of all given programs (results merged, duplicates removed).
    fn scan_wizard(progs: Vec<Program>, log: Vec<String>, uninstalled: bool) -> Wizard {
        let (tx, rx) = channel();
        let p2 = progs.clone();
        std::thread::spawn(move || {
            let mut all: Vec<Leftover> = vec![];
            let mut seen = HashSet::new();
            for p in &p2 {
                for it in un::find_leftovers(p) {
                    if seen.insert(it.display()) {
                        all.push(it);
                    }
                }
            }
            all.sort_by(|a, b| {
                b.confidence.cmp(&a.confidence).then(a.is_registry().cmp(&b.is_registry())).then(b.size.cmp(&a.size))
            });
            let _ = tx.send(all);
        });
        Wizard::Scanning { progs, rx, log, uninstalled }
    }

    fn command_for(p: &Program, silent: bool) -> String {
        if silent { p.quiet_uninstall.clone() } else { p.uninstall.clone() }
            .or_else(|| p.uninstall.clone())
            .unwrap_or_default()
    }

    /// Run the uninstallers one after another in a background thread.
    fn start_uninstall(progs: Vec<Program>, silent: bool, log: Vec<String>) -> Wizard {
        let jobs: Vec<(String, String)> = progs.iter().map(|p| (p.name.clone(), Self::command_for(p, silent))).collect();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for (i, (name, cmd)) in jobs.iter().enumerate() {
                let _ = tx.send(Msg::Started(i));
                let line = if cmd.trim().is_empty() {
                    format!("{name}: no uninstaller is registered for this program.")
                } else {
                    match un::run_uninstaller(cmd) {
                        Ok(code) => format!("{name}: uninstaller finished (exit code {code})."),
                        Err(e) => format!("{name}: could not start the uninstaller: {e}"),
                    }
                };
                let _ = tx.send(Msg::Done(line));
            }
            let _ = tx.send(Msg::Finished);
        });
        Wizard::Running { progs, rx, current: 0, log }
    }

    fn wizard_ui(&mut self, ctx: &egui::Context, l: Lang) {
        let w = std::mem::replace(&mut self.wizard, Wizard::None);
        self.wizard = match w {
            Wizard::None => Wizard::None,

            Wizard::Confirm { progs, mut restore, mut silent } => {
                let sim = self.sim;
                let (mut go, mut cancel) = (false, false);
                let has_quiet = progs.iter().any(|p| p.quiet_uninstall.is_some());
                egui::Window::new(format!("{} {}", tr(l, "Uninstall", "Dezinstalează"), Self::title(l, &progs)))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_max_width(540.0);
                        if progs.len() > 1 {
                            egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                                for p in &progs {
                                    ui.label(RichText::new(format!("•  {}", p.name)).color(TEXT));
                                }
                            });
                            ui.add_space(6.0);
                        }
                        ui.label(if progs.len() > 1 {
                            tr(
                                l,
                                "1. Each program's own uninstaller runs, one after another.\n2. Spaceprint scans for files, folders and registry keys left behind by all of them.\n3. You review one combined list and choose what to remove.",
                                "1. Dezinstalatorul fiecărui program rulează, pe rând.\n2. Spaceprint caută fișierele, folderele și cheile de registru rămase de la toate.\n3. Verifici o listă comună și alegi ce se șterge.",
                            )
                        } else {
                            tr(
                                l,
                                "1. The program's own uninstaller runs.\n2. Spaceprint scans for files, folders and registry keys it left behind.\n3. You review the list and choose what to remove.",
                                "1. Rulează dezinstalatorul programului.\n2. Spaceprint caută fișierele, folderele și cheile de registru rămase.\n3. Verifici lista și alegi ce se șterge.",
                            )
                        });
                        ui.add_space(8.0);
                        if sim {
                            ui.label(
                                RichText::new(tr(
                                    l,
                                    "Simulation mode: no restore point is created and no uninstaller runs. You will see what would happen.",
                                    "Mod simulare: nu se creează punct de restaurare și nu rulează niciun dezinstalator. Vei vedea ce s-ar întâmpla.",
                                ))
                                .color(ACCENT),
                            );
                        } else {
                            if !self.elevated {
                                restore = false;
                            }
                            ui.add_enabled(
                                self.elevated,
                                egui::Checkbox::new(&mut restore, tr(l, "Create a system restore point first (recommended)", "Creează întâi un punct de restaurare (recomandat)")),
                            );
                            if self.elevated {
                                ui.label(
                                    RichText::new(tr(
                                        l,
                                        "System Protection is switched on automatically if it is off.",
                                        "Protecția sistemului se pornește automat dacă e oprită.",
                                    ))
                                    .small()
                                    .color(DIM),
                                );
                            } else {
                                ui.label(
                                    RichText::new(tr(
                                        l,
                                        "Restore points need administrator rights – use \"Restart as administrator\".",
                                        "Punctele de restaurare cer drepturi de administrator – folosește „Restart as administrator”.",
                                    ))
                                    .small()
                                    .color(DIM),
                                );
                            }
                            ui.add_enabled(
                                has_quiet,
                                egui::Checkbox::new(&mut silent, tr(l, "Silent uninstall where available (no wizard windows)", "Dezinstalare silențioasă unde se poate (fără ferestre)")),
                            );
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            let (label, fill) = if sim {
                                (tr(l, "Simulate", "Simulează"), PRIMARY)
                            } else {
                                (tr(l, "Uninstall", "Dezinstalează"), DANGER)
                            };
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
                        let mut log = vec![tr(l, "Simulation: nothing was uninstalled.", "Simulare: nu s-a dezinstalat nimic.").to_string()];
                        for p in &progs {
                            log.push(format!("{}: {} {}", p.name, tr(l, "would run", "ar rula"), Self::command_for(p, silent)));
                        }
                        Self::scan_wizard(progs, log, false)
                    } else if restore {
                        let (tx, rx) = channel();
                        let name = Self::title(Lang::En, &progs);
                        std::thread::spawn(move || {
                            let _ = tx.send(un::create_restore_point(&name));
                        });
                        Wizard::Preparing { progs, silent, rx }
                    } else {
                        Self::start_uninstall(progs, silent, vec!["Restore point skipped.".into()])
                    }
                } else if cancel {
                    Wizard::None
                } else {
                    Wizard::Confirm { progs, restore, silent }
                }
            }

            Wizard::Preparing { progs, silent, rx } => match rx.try_recv() {
                Ok(Ok(())) => Self::start_uninstall(progs, silent, vec!["Restore point created.".into()]),
                Ok(Err(err)) => Wizard::RestoreFailed { progs, silent, err },
                Err(_) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    egui::Window::new(tr(l, "Creating restore point…", "Se creează punctul de restaurare…"))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr(l, "This can take a minute. Nothing is uninstalled yet.", "Poate dura un minut. Nimic nu a fost încă dezinstalat."));
                            });
                        });
                    Wizard::Preparing { progs, silent, rx }
                }
            },

            Wizard::RestoreFailed { progs, silent, err } => {
                let (mut cont, mut cancel) = (false, false);
                egui::Window::new(tr(l, "Restore point failed", "Punctul de restaurare a eșuat"))
                    .collapsible(false)
                    .resizable(false)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        ui.set_max_width(520.0);
                        ui.label(tr(l, "No restore point was created, and nothing has been uninstalled.", "Nu s-a creat niciun punct de restaurare și nimic nu a fost dezinstalat."));
                        ui.add_space(4.0);
                        ui.label(RichText::new(&err).small().color(DIM));
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.add(egui::Button::new(RichText::new(tr(l, "Continue without restore point", "Continuă fără punct de restaurare")).color(TEXT)).fill(DANGER)).clicked() {
                                cont = true;
                            }
                            if ui.button(tr(l, "Cancel", "Anulează")).clicked() {
                                cancel = true;
                            }
                        });
                    });
                if cont {
                    Self::start_uninstall(progs, silent, vec!["Restore point failed – continued without it.".into()])
                } else if cancel {
                    Wizard::None
                } else {
                    Wizard::RestoreFailed { progs, silent, err }
                }
            }

            Wizard::Running { progs, rx, mut current, mut log } => {
                let mut finished = false;
                while let Ok(m) = rx.try_recv() {
                    match m {
                        Msg::Started(i) => current = i,
                        Msg::Done(s) => log.push(s),
                        Msg::Finished => finished = true,
                    }
                }
                if finished {
                    Self::scan_wizard(progs, log, true)
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    egui::Window::new(tr(l, "Uninstalling…", "Se dezinstalează…"))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ctx, |ui| {
                            ui.set_max_width(480.0);
                            ui.horizontal(|ui| {
                                ui.spinner();
                                let name = progs.get(current).map_or("", |p| p.name.as_str());
                                ui.label(RichText::new(name).strong());
                                if progs.len() > 1 {
                                    ui.label(RichText::new(format!("({}/{})", current + 1, progs.len())).color(DIM));
                                }
                            });
                            ui.label(tr(
                                l,
                                "Complete the uninstaller window. Spaceprint continues automatically when it closes.",
                                "Finalizează fereastra dezinstalatorului. Spaceprint continuă automat când se închide.",
                            ));
                        });
                    Wizard::Running { progs, rx, current, log }
                }
            }

            Wizard::Scanning { progs, rx, log, uninstalled } => {
                if let Ok(items) = rx.try_recv() {
                    Wizard::Leftovers { progs, items, log, uninstalled }
                } else {
                    ctx.request_repaint_after(std::time::Duration::from_millis(200));
                    egui::Window::new(tr(l, "Scanning for leftovers…", "Se caută resturi…"))
                        .collapsible(false)
                        .resizable(false)
                        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                        .show(ctx, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(tr(l, "Checking files, folders and registry…", "Se verifică fișiere, foldere și registru…"));
                            });
                        });
                    Wizard::Scanning { progs, rx, log, uninstalled }
                }
            }

            Wizard::Leftovers { progs, mut items, mut log, uninstalled } => {
                let sim = self.sim;
                let (mut close, mut rescan, mut delete) = (false, false, false);
                egui::Window::new(format!("{} – {}", tr(l, "Leftovers", "Resturi"), Self::title(l, &progs)))
                    .collapsible(false)
                    .default_width(780.0)
                    .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
                    .show(ctx, |ui| {
                        egui::ScrollArea::vertical().id_salt("lo_log").max_height(90.0).show(ui, |ui| {
                            for line in &log {
                                ui.label(RichText::new(line).small().color(DIM));
                            }
                        });
                        if items.is_empty() {
                            ui.add_space(8.0);
                            ui.label(RichText::new(tr(l, "No leftovers found.", "Nu am găsit resturi.")).color(ACCENT));
                        } else {
                            ui.label(tr(
                                l,
                                "Review before deleting. Files go to the Recycle Bin (deleted permanently if Windows refuses it); registry keys are exported to a .reg backup first. 'Likely' items are pre-selected, 'Possible' ones are not.",
                                "Verifică înainte de ștergere. Fișierele merg în Coșul de reciclare (sau se șterg definitiv dacă Windows îl refuză); cheile de registru sunt exportate întâi într-un backup .reg. Elementele „Probabile” sunt bifate, cele „Posibile” nu.",
                            ));
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                if ui.small_button(tr(l, "Select all", "Bifează tot")).clicked() {
                                    items.iter_mut().for_each(|i| i.checked = true);
                                }
                                if ui.small_button(tr(l, "Select none", "Debifează tot")).clicked() {
                                    items.iter_mut().for_each(|i| i.checked = false);
                                }
                            });
                            egui::ScrollArea::vertical().id_salt("lo_items").max_height(320.0).show(ui, |ui| {
                                for it in items.iter_mut() {
                                    ui.horizontal(|ui| {
                                        ui.checkbox(&mut it.checked, "");
                                        let (tag, col) = match it.confidence {
                                            Confidence::High => (tr(l, "Likely", "Probabil"), ACCENT),
                                            Confidence::Medium => (tr(l, "Possible", "Posibil"), DIM),
                                        };
                                        ui.label(RichText::new(tag).small().color(col));
                                        ui.label(RichText::new(if it.is_registry() { "REG" } else { "FS" }).small().color(DIM));
                                        ui.label(it.display());
                                        if !it.is_registry() {
                                            ui.label(RichText::new(human_size(it.size)).color(DIM));
                                        }
                                    });
                                }
                            });
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            let n = items.iter().filter(|i| i.checked).count();
                            let bytes: u64 = items.iter().filter(|i| i.checked).map(|i| i.size).sum();
                            let label = if sim { tr(l, "Simulate removal", "Simulează ștergerea") } else { tr(l, "Delete selected", "Șterge selecția") };
                            if ui
                                .add_enabled(
                                    n > 0,
                                    egui::Button::new(RichText::new(format!("{label} ({n})")).color(TEXT)).fill(if sim { PRIMARY } else { DANGER }),
                                )
                                .clicked()
                            {
                                delete = true;
                            }
                            if ui.button(tr(l, "Scan again", "Scanează din nou")).clicked() {
                                rescan = true;
                            }
                            if ui.button(tr(l, "Close", "Închide")).clicked() {
                                close = true;
                            }
                            ui.label(RichText::new(format!("{}: {}", tr(l, "Selected", "Selectat"), human_size(bytes))).color(DIM));
                        });
                    });
                if delete && sim {
                    let n = items.iter().filter(|i| i.checked).count();
                    let bytes: u64 = items.iter().filter(|i| i.checked).map(|i| i.size).sum();
                    log.push(format!(
                        "{} {} {} {} {}",
                        tr(l, "Simulation: would remove", "Simulare: s-ar elimina"),
                        n,
                        tr(l, "items, freeing", "elemente, eliberând"),
                        human_size(bytes),
                        tr(l, "(registry keys would be backed up first).", "(cheile de registru ar fi salvate întâi).")
                    ));
                    Wizard::Leftovers { progs, items, log, uninstalled }
                } else if delete {
                    let mut remaining = vec![];
                    let (mut ok, mut fail) = (0, 0);
                    for it in items.drain(..) {
                        if !it.checked {
                            remaining.push(it);
                            continue;
                        }
                        match un::delete_leftover(&it) {
                            Ok(perm) => {
                                ok += 1;
                                if perm {
                                    log.push(format!(
                                        "{}: {}",
                                        tr(l, "Deleted permanently (Recycle Bin not allowed here)", "Șters definitiv (Coșul nu e permis aici)"),
                                        it.display()
                                    ));
                                }
                            }
                            Err(e) => {
                                fail += 1;
                                log.push(format!("{}: {} – {e}", tr(l, "Failed", "Eșuat"), it.display()));
                                remaining.push(Leftover { checked: false, ..it });
                            }
                        }
                    }
                    log.push(format!("{} {} · {} {}", ok, tr(l, "removed", "eliminate"), fail, tr(l, "failed", "eșuate")));
                    Wizard::Leftovers { progs, items: remaining, log, uninstalled: true }
                } else if rescan {
                    Self::scan_wizard(progs, vec![], uninstalled)
                } else if close {
                    if uninstalled {
                        self.reload();
                    }
                    Wizard::None
                } else {
                    Wizard::Leftovers { progs, items, log, uninstalled }
                }
            }
        };
    }
}

fn category_tile(name: &str) -> egui::Color32 {
    const COLS: [egui::Color32; 5] = [ACCENT, OK, WARN, DANGER_TEXT, BAR];
    let h = name.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(b as usize));
    COLS[h % COLS.len()]
}

