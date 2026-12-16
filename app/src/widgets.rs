//! Small shared UI pieces for the "Console" layout: buttons, pills, cards, icons.

use crate::theme::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Margin, Painter, Pos2, RichText, Sense, Shape, Stroke};

/// Where the "Support Spaceprint" button points.
pub const DONATE_URL: &str = "https://ko-fi.com/raulcapelaru";

pub fn open_url(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("cmd");
        c.raw_arg(format!("/C start \"\" \"{url}\""));
        c.creation_flags(0x0800_0000); // no console window
        let _ = c.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// A translucent version of `c`.
pub fn tint(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn safety_color(s: crate::knowledge::Safety) -> Color32 {
    use crate::knowledge::Safety;
    match s {
        Safety::Safe => OK,
        Safety::Caution => WARN,
        Safety::Keep => DANGER_TEXT,
    }
}

pub fn card_frame(fill: Color32, x: f32, y: f32) -> egui::Frame {
    egui::Frame::none().fill(fill).rounding(12.0).inner_margin(Margin::symmetric(x, y))
}

/// Small caps-style section label ("WORKSPACE", "INSPECTOR", ...).
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).size(11.0).strong().color(DIM));
}

fn button(ui: &mut egui::Ui, text: &str, color: Color32, fill: Color32, stroke: Stroke, w: f32, enabled: bool) -> egui::Response {
    let b = egui::Button::new(RichText::new(text).size(13.0).color(color))
        .fill(fill)
        .stroke(stroke)
        .rounding(8.0)
        .min_size(vec2(w, 34.0));
    ui.add_enabled(enabled, b)
}

pub fn primary_btn(ui: &mut egui::Ui, text: &str, w: f32) -> egui::Response {
    button(ui, text, Color32::WHITE, PRIMARY, Stroke::NONE, w, true)
}
pub fn danger_btn(ui: &mut egui::Ui, text: &str, w: f32, enabled: bool) -> egui::Response {
    button(ui, text, Color32::WHITE, DANGER, Stroke::NONE, w, enabled)
}
pub fn ghost_btn(ui: &mut egui::Ui, text: &str, w: f32, enabled: bool) -> egui::Response {
    button(ui, text, TEXT, Color32::TRANSPARENT, Stroke::new(1.0_f32, RAISED), w, enabled)
}
pub fn danger_ghost_btn(ui: &mut egui::Ui, text: &str, w: f32) -> egui::Response {
    button(ui, text, DANGER_TEXT, tint(Color32::from_rgb(0xBF, 0x61, 0x6A), 40), Stroke::new(1.0_f32, Color32::from_rgb(0xBF, 0x61, 0x6A)), w, true)
}

/// A rounded tinted label.
pub fn pill(painter: &Painter, left_center: Pos2, text: &str, color: Color32) -> f32 {
    let font = FontId::proportional(11.0);
    let g = painter.layout_no_wrap(text.to_owned(), font, Color32::WHITE);
    let w = g.size().x + 16.0;
    let r = egui::Rect::from_min_size(pos2(left_center.x, left_center.y - 9.0), vec2(w, 18.0));
    // solid, darkened background so white text stays readable on any row colour
    let bg = Color32::from_rgb((color.r() as f32 * 0.55) as u8, (color.g() as f32 * 0.55) as u8, (color.b() as f32 * 0.55) as u8);
    painter.rect_filled(r, 9.0, bg);
    painter.galley(pos2(r.left() + 8.0, r.center().y - g.size().y / 2.0), g, Color32::WHITE);
    w
}

pub fn pill_width(painter: &Painter, text: &str) -> f32 {
    painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), TEXT).size().x + 16.0
}

/// Square checkbox as in the mockup.
pub fn draw_check(p: &Painter, c: Pos2, on: bool, hot: bool) {
    let r = egui::Rect::from_center_size(c, vec2(16.0, 16.0));
    p.rect_filled(r, 3.0, if on { ACCENT } else { Color32::TRANSPARENT });
    p.rect_stroke(r, 3.0, Stroke::new(1.4_f32, if hot || on { ACCENT } else { DIM }));
    if on {
        let s = Stroke::new(2.0_f32, BG);
        p.line_segment([pos2(c.x - 4.0, c.y), pos2(c.x - 1.0, c.y + 3.5)], s);
        p.line_segment([pos2(c.x - 1.0, c.y + 3.5), pos2(c.x + 4.5, c.y - 3.5)], s);
    }
}

/// Arc from `a0` to `a1` (radians, 0 = right, clockwise on screen).
pub fn arc(p: &Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = 28;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            pos2(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(Shape::line(pts, stroke));
}

/// The Spaceprint mark: two concentric arcs and a dot on a rounded tile.
pub fn logo(p: &Painter, c: Pos2, size: f32) {
    let k = size / 32.0;
    p.rect_filled(egui::Rect::from_center_size(c, vec2(size, size)), 8.0 * k, PANEL);
    let tau = std::f32::consts::TAU;
    arc(p, c, 11.5 * k, 0.0, tau * 0.82, Stroke::new(2.6_f32 * k, ACCENT));
    arc(p, c, 6.0 * k, 0.0, tau * 0.82, Stroke::new(2.6_f32 * k, WARN));
    p.circle_filled(c, 1.8 * k, TEXT);
}

pub fn icon_disk(p: &Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    for dy in [-5.5_f32, 0.0, 5.5] {
        p.rect_stroke(egui::Rect::from_center_size(pos2(c.x, c.y + dy), vec2(15.0, 4.0)), 2.0, s);
    }
}

pub fn icon_apps(p: &Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    for (dx, dy) in [(-4.5_f32, -4.5_f32), (4.5, -4.5), (-4.5, 4.5)] {
        p.rect_stroke(egui::Rect::from_center_size(pos2(c.x + dx, c.y + dy), vec2(6.5, 6.5)), 1.5, s);
    }
    p.line_segment([pos2(c.x + 4.5, c.y + 1.5), pos2(c.x + 4.5, c.y + 8.0)], s);
    p.line_segment([pos2(c.x + 1.5, c.y + 4.5), pos2(c.x + 8.0, c.y + 4.5)], s);
}

/// Four panes, like a window.
pub fn icon_windows(p: &Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    for (dx, dy) in [(-4.0_f32, -4.0_f32), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
        p.rect_stroke(egui::Rect::from_center_size(pos2(c.x + dx, c.y + dy), vec2(6.5, 6.5)), 1.0, s);
    }
}

pub fn icon_shield(p: &Painter, c: Pos2, color: Color32) {
    let s = Stroke::new(1.6_f32, color);
    let pts = vec![
        pos2(c.x, c.y - 6.0),
        pos2(c.x + 5.5, c.y - 3.5),
        pos2(c.x + 5.0, c.y + 2.0),
        pos2(c.x, c.y + 6.5),
        pos2(c.x - 5.0, c.y + 2.0),
        pos2(c.x - 5.5, c.y - 3.5),
    ];
    p.add(Shape::closed_line(pts, s));
}

/// Toggle switch; returns true when clicked.
pub fn switch(ui: &mut egui::Ui, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(34.0, 20.0), Sense::click());
    let p = ui.painter();
    p.rect_filled(rect, 10.0, if on { PRIMARY } else { RAISED });
    let cx = if on { rect.right() - 10.0 } else { rect.left() + 10.0 };
    p.circle_filled(pos2(cx, rect.center().y), 7.0, if on { Color32::WHITE } else { TEXT2 });
    resp.clicked()
}

pub fn text_at(p: &Painter, pos: Pos2, anchor: Align2, text: impl ToString, size: f32, color: Color32) {
    p.text(pos, anchor, text.to_string(), FontId::proportional(size), color);
}
