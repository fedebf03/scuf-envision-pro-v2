//! Custom window chrome (the native title bar is disabled): title bar, window buttons, resize edges, border.

use super::theme::{self, icons};
use egui::{
    Align2, Color32, CursorIcon, FontFamily, FontId, PointerButton, Rect, ResizeDirection, Sense, Ui, ViewportCommand,
    vec2,
};

fn is_maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

fn window_button(ui: &mut Ui, icon: &str, hover_fill: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(46.0, ui.available_height()), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 0.0, hover_fill);
    }
    let color = if resp.hovered() && hover_fill == theme::BAD {
        Color32::WHITE
    } else {
        theme::TEXT
    };
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        icon,
        FontId::new(10.0, FontFamily::Name("icons".into())),
        color,
    );
    resp
}

pub fn title_bar(ui: &mut Ui, logo: &egui::TextureHandle) {
    let ctx = ui.ctx().clone();
    let rect = ui.max_rect();
    let drag = ui.interact(rect, egui::Id::unique("titlebar_drag"), Sense::click_and_drag());
    if drag.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized(&ctx)));
    } else if drag.drag_started_by(PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }
    ui.horizontal_centered(|ui| {
        ui.add_space(14.0);
        ui.add(egui::Image::new((logo.id(), vec2(18.0, 18.0))));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(crate::APP_NAME).size(12.5).color(theme::WEAK));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if window_button(ui, icons::WIN_CLOSE, theme::BAD).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            let max_icon = if is_maximized(&ctx) {
                icons::WIN_RESTORE
            } else {
                icons::WIN_MAX
            };
            if window_button(ui, max_icon, theme::CARD_HOVER).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!is_maximized(&ctx)));
            }
            if window_button(ui, icons::WIN_MIN, theme::CARD_HOVER).clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
            }
        });
    });
}

/// Lets the user resize the borderless window from its edges.
pub fn resize_edges(ctx: &egui::Context) {
    if is_maximized(ctx) {
        return;
    }
    const EDGE: f32 = 6.0;
    let screen = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let left = pos.x - screen.left() < EDGE;
    let right = screen.right() - pos.x < EDGE;
    let top = pos.y - screen.top() < EDGE;
    let bottom = screen.bottom() - pos.y < EDGE;
    let dir = match (left, right, top, bottom) {
        (true, _, true, _) => ResizeDirection::NorthWest,
        (_, true, true, _) => ResizeDirection::NorthEast,
        (true, _, _, true) => ResizeDirection::SouthWest,
        (_, true, _, true) => ResizeDirection::SouthEast,
        (true, ..) => ResizeDirection::West,
        (_, true, ..) => ResizeDirection::East,
        (_, _, true, _) => ResizeDirection::North,
        (_, _, _, true) => ResizeDirection::South,
        _ => return,
    };
    let cursor = match dir {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

/// Thin outline so the borderless window stands out from what is behind it.
pub fn window_border(ctx: &egui::Context) {
    if is_maximized(ctx) {
        return;
    }
    let rect: Rect = ctx.content_rect().shrink(0.5);
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("border")))
        .rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, theme::BORDER),
            egui::StrokeKind::Inside,
        );
}
