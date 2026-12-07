use spaceprint_core::Category;
use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};

// Nord palette, tuned for the "Console" layout
pub const BG: Color32 = Color32::from_rgb(0x2E, 0x34, 0x40);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x27, 0x2C, 0x36);
pub const SURFACE: Color32 = Color32::from_rgb(0x2A, 0x30, 0x3B);
pub const PANEL: Color32 = Color32::from_rgb(0x3B, 0x42, 0x52);
pub const RAISED: Color32 = Color32::from_rgb(0x43, 0x4C, 0x5E);
pub const BORDER: Color32 = Color32::from_rgb(0x4C, 0x56, 0x6A);
pub const TEXT: Color32 = Color32::from_rgb(0xEC, 0xEF, 0xF4);
pub const TEXT2: Color32 = Color32::from_rgb(0xD8, 0xDE, 0xE9);
pub const DIM: Color32 = Color32::from_rgb(0xAE, 0xB8, 0xC9);
pub const ACCENT: Color32 = Color32::from_rgb(0x88, 0xC0, 0xD0);
/// Button fill (white text on it passes 4.5:1).
pub const PRIMARY: Color32 = Color32::from_rgb(0x4C, 0x6E, 0x9B);
/// Progress bars and links.
pub const BAR: Color32 = Color32::from_rgb(0x5E, 0x81, 0xAC);
/// Destructive button fill.
pub const DANGER: Color32 = Color32::from_rgb(0xA8, 0x50, 0x5A);
/// Destructive text on dark backgrounds.
pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xE5, 0x8F, 0x98);
pub const OK: Color32 = Color32::from_rgb(0xA3, 0xBE, 0x8C);
pub const WARN: Color32 = Color32::from_rgb(0xEB, 0xCB, 0x8B);
/// Selected row highlight.
pub const SEL: Color32 = Color32::from_rgba_premultiplied(36, 49, 65, 97);

pub fn category_color(c: Category) -> Color32 {
    match c {
        Category::Video => Color32::from_rgb(0xBF, 0x61, 0x6A),
        Category::Audio => Color32::from_rgb(0xD0, 0x87, 0x70),
        Category::Images => Color32::from_rgb(0xA3, 0xBE, 0x8C),
        Category::Documents => Color32::from_rgb(0xEB, 0xCB, 0x8B),
        Category::Archives => Color32::from_rgb(0xB4, 0x8E, 0xAD),
        Category::DiskImages => Color32::from_rgb(0x81, 0xA1, 0xC1),
        Category::Applications => Color32::from_rgb(0x88, 0xC0, 0xD0),
        Category::Code => Color32::from_rgb(0x8F, 0xBC, 0xBB),
        Category::Other => Color32::from_rgb(0x6B, 0x77, 0x8D),
    }
}

pub fn setup(ctx: &egui::Context) {
    // Prefer the native Windows UI font when available (falls back to egui's built-in).
    let mut fonts = FontDefinitions::default();
    for path in ["C:\\Windows\\Fonts\\segoeui.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts.font_data.insert("ui".to_owned(), FontData::from_owned(bytes));
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "ui".to_owned());
            break;
        }
    }
    ctx.set_fonts(fonts);

    let mut style = (*ctx.style()).clone();
    style.text_styles = [
        (TextStyle::Heading, FontId::proportional(22.0)),
        (TextStyle::Body, FontId::proportional(14.0)),
        (TextStyle::Button, FontId::proportional(14.0)),
        (TextStyle::Small, FontId::proportional(12.0)),
        (TextStyle::Monospace, FontId::monospace(13.0)),
    ]
    .into();
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(12.0, 6.0);
    style.spacing.interact_size.y = 26.0;

    let v = &mut style.visuals;
    v.dark_mode = true;
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.window_stroke = Stroke::new(1.0_f32, BORDER);
    v.window_rounding = 12.0.into();
    v.menu_rounding = 6.0.into();
    v.extreme_bg_color = BG;
    v.faint_bg_color = PANEL;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = PRIMARY;
    v.selection.stroke = Stroke::new(1.0_f32, TEXT);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.rounding = 5.0.into();
    }
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    v.widgets.hovered.bg_fill = BORDER;
    v.widgets.hovered.weak_bg_fill = BORDER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    v.widgets.active.bg_fill = PRIMARY;
    v.widgets.active.weak_bg_fill = PRIMARY;
    ctx.set_style(style);
}
