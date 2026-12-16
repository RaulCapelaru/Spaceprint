#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]

mod appx;
mod disk;
mod i18n;
mod knowledge;
mod programs;
mod theme;
mod uninstall;
mod widgets;

use eframe::egui::{self, pos2, vec2, Align, Align2, FontId, Layout, Margin, RichText, Sense, Stroke};
use i18n::{tr, Lang};
use spaceprint_core::human_size;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use theme::*;
use widgets::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Disk,
    Programs,
    Apps,
}

struct DriveInfo {
    path: PathBuf,
    total: u64,
    free: u64,
}

fn read_drives() -> Vec<DriveInfo> {
    disk::drives()
        .into_iter()
        .filter_map(|path| {
            let total = fs2::total_space(&path).ok()?;
            let free = fs2::available_space(&path).unwrap_or(0);
            (total > 0).then_some(DriveInfo { path, total, free })
        })
        .collect()
}

struct App {
    lang: Lang,
    mode: Mode,
    elevated: bool,
    sim: bool,
    drives: Vec<DriveInfo>,
    drives_at: Instant,
    disk: disk::DiskView,
    programs: programs::ProgramsView,
    apps: appx::AppxView,
}

impl App {
    fn new() -> Self {
        Self {
            lang: i18n::load_lang(),
            mode: Mode::Disk,
            elevated: uninstall::is_elevated(),
            sim: false,
            drives: read_drives(),
            drives_at: Instant::now(),
            disk: disk::DiskView::new(),
            programs: programs::ProgramsView::new(),
            apps: appx::AppxView::new(),
        }
    }

    fn nav_item(ui: &mut egui::Ui, active: bool, label: &str, icon: fn(&egui::Painter, egui::Pos2, egui::Color32)) -> bool {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let p = ui.painter();
        if active {
            p.rect_filled(rect, 8.0, PANEL);
        } else if resp.hovered() {
            p.rect_filled(rect, 8.0, tint(TEXT, 12));
        }
        icon(p, pos2(rect.left() + 20.0, rect.center().y), if active { ACCENT } else { DIM });
        p.text(
            pos2(rect.left() + 40.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(13.5),
            if active { TEXT } else { TEXT2 },
        );
        resp.clicked()
    }

    /// Left navigation: brand, views, drives, simulation switch, language, donation.
    fn sidebar(&mut self, ui: &mut egui::Ui, l: Lang, new_lang: &mut Option<Lang>) -> Option<PathBuf> {
        let mut start: Option<PathBuf> = None;
        ui.spacing_mut().item_spacing.y = 4.0;

        let (brand, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        logo(ui.painter(), pos2(brand.left() + 18.0, brand.center().y), 34.0);
        text_at(ui.painter(), pos2(brand.left() + 44.0, brand.center().y - 8.0), Align2::LEFT_CENTER, "Spaceprint", 16.0, TEXT);
        text_at(ui.painter(), pos2(brand.left() + 44.0, brand.center().y + 9.0), Align2::LEFT_CENTER, tr(l, "No space left?", "Nu mai ai spațiu?"), 11.0, DIM);
        ui.add_space(10.0);

        section_label(ui, tr(l, "Workspace", "Spațiu de lucru"));
        if Self::nav_item(ui, self.mode == Mode::Disk, tr(l, "Disk analyzer", "Analiză disc"), icon_disk) {
            self.mode = Mode::Disk;
        }
        if Self::nav_item(ui, self.mode == Mode::Programs, tr(l, "Programs", "Programe"), icon_apps) {
            self.mode = Mode::Programs;
        }
        if Self::nav_item(ui, self.mode == Mode::Apps, tr(l, "Windows apps", "Aplicații Windows"), icon_windows) {
            self.mode = Mode::Apps;
        }

        ui.add_space(12.0);
        section_label(ui, tr(l, "Drives", "Unități"));
        let root = self.disk.root_path().map(|p| p.to_path_buf());
        for d in &self.drives {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::click());
            let p = ui.painter();
            let active = self.mode == Mode::Disk && root.as_deref() == Some(d.path.as_path());
            if active {
                p.rect_filled(rect, 8.0, PANEL);
            } else if resp.hovered() {
                p.rect_filled(rect, 8.0, tint(TEXT, 12));
            }
            let used = d.total.saturating_sub(d.free);
            let frac = used as f32 / d.total.max(1) as f32;
            text_at(p, pos2(rect.left() + 10.0, rect.top() + 15.0), Align2::LEFT_CENTER, d.path.display(), 13.0, TEXT);
            text_at(
                p,
                pos2(rect.right() - 10.0, rect.top() + 15.0),
                Align2::RIGHT_CENTER,
                format!("{} / {}", human_size(used), human_size(d.total)),
                11.5,
                DIM,
            );
            let bar = egui::Rect::from_min_size(pos2(rect.left() + 10.0, rect.top() + 29.0), vec2(rect.width() - 20.0, 5.0));
            p.rect_filled(bar, 2.5, RAISED);
            let col = if frac > 0.95 { DANGER_TEXT } else if frac > 0.85 { WARN } else { ACCENT };
            p.rect_filled(egui::Rect::from_min_size(bar.min, vec2((bar.width() * frac).max(2.0), 5.0)), 2.5, col);
            if resp.on_hover_text(tr(l, "Scan this drive", "Scanează această unitate")).clicked() {
                start = Some(d.path.clone());
            }
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                let (ic, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                let (col, label) = if self.elevated && cfg!(windows) {
                    (OK, tr(l, "Administrator", "Administrator"))
                } else {
                    (DIM, tr(l, "Standard", "Standard"))
                };
                icon_shield(ui.painter(), ic.center(), col);
                ui.label(RichText::new(label).size(12.0).color(col));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("lang").selected_text(l.label()).width(84.0).show_ui(ui, |ui| {
                        for opt in [Lang::En, Lang::Ro] {
                            if ui.selectable_label(l == opt, opt.label()).clicked() {
                                *new_lang = Some(opt);
                            }
                        }
                    });
                });
            });
            card_frame(BG, 10.0, 8.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(tr(l, "Simulation mode", "Mod simulare")).size(13.0).strong());
                        ui.label(RichText::new(tr(l, "Preview, change nothing", "Previzualizezi, nu schimbi nimic")).size(11.0).color(DIM));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if switch(ui, self.sim) {
                            self.sim = !self.sim;
                        }
                    });
                })
                .response
                .on_hover_text(tr(
                    l,
                    "Shows what would be deleted or uninstalled and how much space it would free, without changing anything.",
                    "Arată ce s-ar șterge sau dezinstala și cât spațiu s-ar elibera, fără să schimbe nimic.",
                ));
            });
            let w = ui.available_width();
            let donate = egui::Button::new(RichText::new(format!("♥  {}", tr(l, "Support Spaceprint", "Susține Spaceprint"))).size(13.0).color(WARN))
                .fill(tint(WARN, 22))
                .stroke(Stroke::new(1.0_f32, tint(WARN, 90)))
                .rounding(8.0)
                .min_size(vec2(w, 34.0));
            if ui
                .add(donate)
                .on_hover_text(tr(l, "Free and open source. A donation keeps it going (opens Ko-fi).", "Gratuit și open source. O donație îl ține în viață (deschide Ko-fi)."))
                .clicked()
            {
                open_url(DONATE_URL);
            }
        });
        start
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let l = self.lang;
        let mut new_lang: Option<Lang> = None;
        let mut start_drive: Option<PathBuf> = None;

        if self.drives_at.elapsed() > Duration::from_secs(5) || self.drives.is_empty() && self.drives_at.elapsed() > Duration::from_secs(1) {
            self.drives = read_drives();
            self.drives_at = Instant::now();
        }
        ctx.request_repaint_after(Duration::from_secs(5));

        egui::SidePanel::left("nav")
            .exact_width(232.0)
            .resizable(false)
            .frame(egui::Frame::none().fill(SIDEBAR).stroke(Stroke::new(1.0_f32, PANEL)).inner_margin(Margin::symmetric(14.0, 18.0)))
            .show(ctx, |ui| {
                start_drive = self.sidebar(ui, l, &mut new_lang);
            });
        if let Some(d) = start_drive {
            self.mode = Mode::Disk;
            self.disk.start_scan(d);
        }

        if self.sim {
            egui::TopBottomPanel::top("simbar")
                .frame(egui::Frame::none().fill(egui::Color32::from_rgb(0x2F, 0x43, 0x4F)).inner_margin(Margin::symmetric(20.0, 5.0)))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new(tr(
                            l,
                            "SIMULATION MODE – nothing will be deleted, moved or uninstalled.",
                            "MOD SIMULARE – nu se șterge, mută sau dezinstalează nimic.",
                        ))
                        .size(12.5)
                        .strong()
                        .color(ACCENT),
                    );
                });
        }

        egui::TopBottomPanel::bottom("status")
            .frame(egui::Frame::none().fill(BG).inner_margin(Margin::symmetric(22.0, 7.0)))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.style_mut().override_text_style = Some(egui::TextStyle::Small);
                    match self.mode {
                        Mode::Disk => self.disk.status(ui, l),
                        Mode::Programs => self.programs.status(ui, l),
                        Mode::Apps => self.apps.status(ui, l),
                    }
                });
            });

        match self.mode {
            Mode::Disk => self.disk.ui(ctx, l, self.sim),
            Mode::Programs => self.programs.ui(ctx, l, self.elevated, self.sim),
            Mode::Apps => self.apps.ui(ctx, l, self.elevated, self.sim),
        }

        if let Some(nl) = new_lang {
            self.lang = nl;
            i18n::save_lang(nl);
        }
    }
}

fn main() -> eframe::Result<()> {
    let icon = egui::IconData { rgba: include_bytes!("../assets/icon-256.rgba").to_vec(), width: 256, height: 256 };
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1120.0, 660.0])
            .with_min_inner_size([940.0, 540.0])
            .with_title("Spaceprint")
            .with_position([60.0, 40.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Spaceprint",
        opts,
        Box::new(|cc| {
            theme::setup(&cc.egui_ctx);
            let mut app = App::new();
            #[cfg(debug_assertions)]
            {
                if std::env::var("SPACEPRINT_START").as_deref() == Ok("programs") {
                    app.mode = Mode::Programs;
                }
                if std::env::var("SPACEPRINT_START").as_deref() == Ok("apps") {
                    app.mode = Mode::Apps;
                }
                if std::env::var("SPACEPRINT_DEMO_SIM").is_ok() {
                    app.sim = true;
                }
            }
            // Optional: `spaceprint <folder>` starts scanning right away.
            if let Some(arg) = std::env::args_os().nth(1) {
                let p = PathBuf::from(arg);
                if p.is_dir() {
                    app.disk.start_scan(p);
                }
            }
            Ok(Box::new(app))
        }),
    )
}
