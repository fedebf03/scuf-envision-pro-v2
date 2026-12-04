//! Dark theme, Windows 11 fonts (Segoe UI + Segoe Fluent Icons) and shared colors.

use egui::{
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, RichText, Stroke, TextStyle, Visuals,
};
use std::sync::Arc;

pub const BG: Color32 = Color32::from_rgb(13, 15, 19);
pub const PANEL: Color32 = Color32::from_rgb(18, 21, 27);
pub const CARD: Color32 = Color32::from_rgb(25, 29, 37);
pub const CARD_HOVER: Color32 = Color32::from_rgb(32, 37, 47);
pub const BORDER: Color32 = Color32::from_rgb(38, 44, 56);
pub const TEXT: Color32 = Color32::from_rgb(232, 235, 242);
pub const WEAK: Color32 = Color32::from_rgb(136, 145, 162);
pub const ACCENT: Color32 = Color32::from_rgb(34, 211, 238);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(14, 66, 78);
pub const OK: Color32 = Color32::from_rgb(52, 211, 153);
pub const WARN: Color32 = Color32::from_rgb(251, 191, 36);
pub const BAD: Color32 = Color32::from_rgb(248, 113, 113);

/// Segoe Fluent Icons / MDL2 Assets code points.
pub mod icons {
    pub const HOME: &str = "\u{E80F}";
    pub const GAME: &str = "\u{E7FC}";
    pub const MONITOR: &str = "\u{E9D9}";
    pub const PROFILE: &str = "\u{E77B}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const ADD: &str = "\u{E710}";
    pub const DELETE: &str = "\u{E74D}";
    pub const CLOSE: &str = "\u{E711}";
    pub const RECORD: &str = "\u{E7C8}";
    pub const STOP: &str = "\u{E71A}";
    pub const PLAY: &str = "\u{E768}";
    pub const PAUSE: &str = "\u{E769}";
    pub const COPY: &str = "\u{E8C8}";
    pub const STAR: &str = "\u{E734}";
    pub const WARNING: &str = "\u{E7BA}";
    pub const INFO: &str = "\u{E946}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const SAVE: &str = "\u{E74E}";
    pub const SETTINGS_PAD: &str = "\u{E9E9}";
    pub const LIGHT: &str = "\u{E793}";
    pub const BATTERY: &str = "\u{E83F}";
    pub const POWER: &str = "\u{E7E8}";
    pub const VIBRATE: &str = "\u{E877}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const MOUSE: &str = "\u{E962}";
    pub const BOLT: &str = "\u{E945}";
    pub const LAYERS: &str = "\u{E81E}";
    pub const SWITCH: &str = "\u{E8AB}";
    pub const SYNC: &str = "\u{E895}";
    pub const CHECK: &str = "\u{E8FB}";
    pub const CLOCK: &str = "\u{E916}";
    pub const REPEAT: &str = "\u{E8EE}";
    pub const WIN_MIN: &str = "\u{E921}";
    pub const WIN_MAX: &str = "\u{E922}";
    pub const WIN_RESTORE: &str = "\u{E923}";
    pub const WIN_CLOSE: &str = "\u{E8BB}";
}

fn icon_family() -> FontFamily {
    FontFamily::Name("icons".into())
}

fn bold_family() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn icon(code: &str, size: f32) -> RichText {
    RichText::new(code).family(icon_family()).size(size)
}

pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).family(bold_family()).size(size)
}

/// Icon font for direct painting.
pub fn icon_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, icon_family())
}

/// Bold font for direct painting.
pub fn bold_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, bold_family())
}

/// Color for a battery level: green, amber below 40 %, red below 20 %.
pub fn battery_color(pct: u32) -> Color32 {
    match pct {
        0..=19 => BAD,
        20..=39 => WARN,
        _ => OK,
    }
}

/// Small battery glyph (outline, terminal nub and fill by level) inside `rect`.
pub fn battery(painter: &egui::Painter, rect: egui::Rect, pct: u32) {
    let body = egui::Rect::from_min_max(rect.min, egui::pos2(rect.max.x - 3.0, rect.max.y));
    let nub = egui::Rect::from_center_size(
        egui::pos2(rect.max.x - 1.0, rect.center().y),
        egui::vec2(2.0, rect.height() * 0.45),
    );
    let color = battery_color(pct);
    painter.rect_stroke(body, 2.5, egui::Stroke::new(1.2, TEXT.gamma_multiply(0.6)), egui::StrokeKind::Inside);
    painter.rect_filled(nub, 1.0, TEXT.gamma_multiply(0.6));
    let inner = body.shrink(2.2);
    let fill = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width() * pct.min(100) as f32 / 100.0, inner.height()));
    painter.rect_filled(fill, 1.2, color);
}

/// Profile color as a `Color32`, or the accent when the profile has none.
pub fn profile_color(c: Option<[u8; 3]>) -> Color32 {
    c.map_or(ACCENT, |[r, g, b]| Color32::from_rgb(r, g, b))
}

pub fn button_color(name: &str) -> Color32 {
    match name {
        "A" => Color32::from_rgb(74, 222, 128),
        "B" => Color32::from_rgb(248, 113, 113),
        "X" => Color32::from_rgb(96, 165, 250),
        "Y" => Color32::from_rgb(250, 204, 21),
        _ => ACCENT,
    }
}

fn load_fonts(ctx: &egui::Context) {
    let read = |name: &str| std::fs::read(format!(r"C:\Windows\Fonts\{name}")).ok();
    let mut fonts = FontDefinitions::default();
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut add = |key: &str, bytes: Vec<u8>| {
        fonts
            .font_data
            .insert(key.into(), Arc::new(FontData::from_owned(bytes)));
    };
    let mut regular = Vec::new();
    if let Some(b) = read("segoeui.ttf") {
        add("segoe", b);
        regular.push("segoe".to_string());
    }
    let mut bold = Vec::new();
    if let Some(b) = read("segoeuib.ttf") {
        add("segoe-bold", b);
        bold.push("segoe-bold".to_string());
    }
    let mut icon_fonts = Vec::new();
    if let Some(b) = read("SegoeIcons.ttf").or_else(|| read("segmdl2.ttf")) {
        add("fluent", b);
        icon_fonts.push("fluent".to_string());
    }
    let chain = |first: Vec<String>| {
        first
            .into_iter()
            .chain(regular.clone())
            .chain(fallback.clone())
            .collect::<Vec<_>>()
    };
    fonts.families.insert(FontFamily::Proportional, chain(vec![]));
    fonts.families.insert(bold_family(), chain(bold));
    fonts.families.insert(icon_family(), chain(icon_fonts));
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    load_fonts(ctx);
    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = Color32::from_rgb(10, 12, 15);
    v.faint_bg_color = CARD;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    let r = CornerRadius::same(8);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_fill = CARD;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.hovered.bg_fill = CARD_HOVER;
    v.widgets.hovered.weak_bg_fill = CARD_HOVER;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_DIM);
    v.widgets.active.bg_fill = ACCENT_DIM;
    v.widgets.active.weak_bg_fill = ACCENT_DIM;
    v.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    v.window_corner_radius = CornerRadius::same(12);
    // Sliders: filled accent track to the left of a round handle.
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    ctx.set_visuals(v);

    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 6.0);
        s.spacing.interact_size.y = 30.0;
        s.spacing.slider_width = 220.0;
        s.text_styles = [
            (TextStyle::Heading, FontId::new(26.0, bold_family())),
            (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(15.0, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace)),
        ]
        .into();
    });
}

pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(16))
}

pub fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.label(bold(text.to_uppercase(), 11.5).color(WEAK));
}

/// Page header: big title + subtitle.
pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    ui.label(bold(title, 28.0));
    ui.label(RichText::new(subtitle).color(WEAK));
    ui.add_space(14.0);
}

/// Button with a Fluent icon and a label.
pub fn icon_button(ui: &mut egui::Ui, code: &str, label: &str) -> egui::Response {
    ui.button((icon(code, 14.0), RichText::new(label)))
}
