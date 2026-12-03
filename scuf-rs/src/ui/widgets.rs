//! Reusable editors: pad output picker, analog stick pad, chips.

use super::theme;
use crate::config::{Output, PAD_BUTTONS};
use egui::{Color32, CornerRadius, Pos2, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};

/// Toggle chip. Returns true when clicked.
pub fn chip(ui: &mut Ui, label: &str, on: bool, color: Color32) -> bool {
    let text = egui::RichText::new(label)
        .strong()
        .color(if on { theme::BG } else { theme::TEXT });
    let button = egui::Button::new(text)
        .fill(if on { color } else { theme::CARD })
        .stroke(Stroke::new(1.0, if on { color } else { theme::BORDER }))
        .corner_radius(CornerRadius::same(14))
        .min_size(vec2(44.0, 28.0));
    ui.add(button).clicked()
}

/// Chip with a Fluent icon. Returns true when clicked.
pub fn chip_icon(ui: &mut Ui, icon: &str, label: &str, on: bool) -> bool {
    let color = if on { theme::BG } else { theme::TEXT };
    let button = egui::Button::new((
        theme::icon(icon, 13.0).color(color),
        egui::RichText::new(label).strong().color(color),
    ))
    .fill(if on { theme::ACCENT } else { theme::CARD })
    .stroke(Stroke::new(1.0, if on { theme::ACCENT } else { theme::BORDER }))
    .corner_radius(CornerRadius::same(14))
    .min_size(vec2(44.0, 30.0));
    ui.add(button).clicked()
}

/// Draggable 2D stick. `x`/`y` in -32768..=32767 (y up).
fn stick_pad(ui: &mut Ui, x: &mut i16, y: &mut i16) {
    let size = 96.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    let c = rect.center();
    let radius = size / 2.0 - 6.0;
    if let Some(p) = resp.interact_pointer_pos() {
        let d = (p - c) / radius;
        let d = if d.length() > 1.0 { d.normalized() } else { d };
        *x = (d.x * 32767.0) as i16;
        *y = (-d.y * 32767.0) as i16;
    }
    let painter = ui.painter_at(rect);
    painter.circle_filled(c, radius + 4.0, theme::PANEL);
    painter.circle_stroke(c, radius + 4.0, Stroke::new(1.0, theme::BORDER));
    painter.line_segment(
        [pos2(c.x - radius, c.y), pos2(c.x + radius, c.y)],
        Stroke::new(1.0, theme::BORDER),
    );
    painter.line_segment(
        [pos2(c.x, c.y - radius), pos2(c.x, c.y + radius)],
        Stroke::new(1.0, theme::BORDER),
    );
    let dot = c + vec2(*x as f32 / 32767.0, -(*y as f32) / 32767.0) * radius;
    painter.line_segment([c, dot], Stroke::new(2.0, theme::ACCENT_DIM));
    painter.circle_filled(dot, 9.0, theme::ACCENT);
}

fn axis_toggle(ui: &mut Ui, label: &str, on: bool) -> bool {
    let mut v = on;
    ui.checkbox(&mut v, label);
    v != on
}

/// Full editor for an `Output`. Returns true if changed.
pub fn output_editor(ui: &mut Ui, out: &mut Output) -> bool {
    let before = *out;
    ui.horizontal_wrapped(|ui| {
        for (name, bit) in PAD_BUTTONS {
            if chip(ui, name, out.buttons & bit != 0, theme::button_color(name)) {
                out.buttons ^= bit;
            }
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for (label, value) in [("LT", &mut out.lt), ("RT", &mut out.rt)] {
            ui.vertical(|ui| {
                if axis_toggle(ui, label, value.is_some()) {
                    *value = if value.is_some() { None } else { Some(255) };
                }
                if let Some(v) = value {
                    ui.add(egui::Slider::new(v, 0..=255).show_value(false));
                }
            });
        }
    });
    ui.horizontal(|ui| {
        for (label, (ax, ay)) in [
            ("Stick izquierdo", (&mut out.lx, &mut out.ly)),
            ("Stick derecho", (&mut out.rx, &mut out.ry)),
        ] {
            ui.vertical(|ui| {
                if axis_toggle(ui, label, ax.is_some()) {
                    let on = ax.is_none();
                    *ax = on.then_some(0);
                    *ay = on.then_some(32767);
                }
                if let (Some(x), Some(y)) = (ax.as_mut(), ay.as_mut()) {
                    stick_pad(ui, x, y);
                }
            });
        }
    });
    *out != before
}

/// iOS-style switch.
pub fn toggle(ui: &mut Ui, on: &mut bool) -> egui::Response {
    let size = vec2(40.0, 22.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    let bg = if *on { theme::ACCENT } else { theme::BORDER };
    p.rect_filled(rect, CornerRadius::same(11), bg);
    let x = egui::lerp(rect.left() + 11.0..=rect.right() - 11.0, t);
    p.circle_filled(pos2(x, rect.center().y), 8.0, if *on { theme::BG } else { theme::TEXT });
    resp
}

/// Small lit/unlit pill used in the monitor and button cards.
pub fn pill(ui: &mut Ui, label: &str, lit: bool, color: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), egui::FontId::proportional(12.5), theme::TEXT);
    let size = vec2(galley.size().x + 18.0, 22.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(11), if lit { color } else { theme::PANEL });
    p.rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, if lit { color } else { theme::BORDER }),
        egui::StrokeKind::Inside,
    );
    let text_color = if lit { theme::BG } else { theme::WEAK };
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.5),
        text_color,
    );
}

/// Horizontal fill bar (triggers).
pub fn bar(ui: &mut Ui, label: &str, value: u8) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(label).small().color(theme::WEAK));
        let (rect, _) = ui.allocate_exact_size(vec2(120.0, 10.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, CornerRadius::same(5), theme::PANEL);
        let w = rect.width() * value as f32 / 255.0;
        p.rect_filled(
            Rect::from_min_size(rect.min, vec2(w, rect.height())),
            CornerRadius::same(5),
            theme::ACCENT,
        );
    });
}

/// Read-only stick position view.
pub fn stick_view(ui: &mut Ui, label: &str, x: i16, y: i16) {
    ui.vertical(|ui| {
        ui.label(egui::RichText::new(label).small().color(theme::WEAK));
        let size = 80.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let c: Pos2 = rect.center();
        let r = size / 2.0 - 4.0;
        let p = ui.painter();
        p.circle_filled(c, r, theme::PANEL);
        p.circle_stroke(c, r, Stroke::new(1.0, theme::BORDER));
        let dot = c + vec2(x as f32 / 32767.0, -(y as f32) / 32767.0) * (r - 6.0);
        p.circle_filled(dot, 7.0, theme::ACCENT);
    });
}
