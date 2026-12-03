//! "Monitor" page: live view of extra buttons, injected output and what games see (XInput).

use super::{App, theme, widgets};
use crate::config::PAD_BUTTONS;
use crate::engine::Status;
use egui::{RichText, Ui};
use std::time::Duration;

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    ui.heading("Monitor");
    ui.label(RichText::new("Lo que llega del control y lo que ve el juego, en vivo.").color(theme::WEAK));
    ui.add_space(10.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_title(ui, "Botones extra");
        ui.horizontal_wrapped(|ui| {
            for b in &app.config.buttons {
                widgets::pill(ui, &b.name, status.extra & b.bit != 0, theme::ACCENT);
            }
        });
        ui.add_space(8.0);
        theme::section_title(ui, "Salida inyectada por macros");
        let out = &status.output;
        ui.label(if out.is_empty() {
            RichText::new("Nada").color(theme::WEAK)
        } else {
            RichText::new(out.describe()).color(theme::ACCENT)
        });
    });
    ui.add_space(10.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        theme::section_title(ui, "Lo que ve el juego (XInput)");
        let Some(s) = crate::xinput::read() else {
            ui.label(RichText::new("No hay ningún control XInput conectado.").color(theme::WEAK));
            return;
        };
        ui.horizontal_wrapped(|ui| {
            for (name, bit) in PAD_BUTTONS {
                widgets::pill(ui, name, s.buttons & bit != 0, theme::button_color(name));
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                widgets::bar(ui, "LT", s.lt);
                widgets::bar(ui, "RT", s.rt);
            });
            ui.add_space(24.0);
            widgets::stick_view(ui, "Stick izquierdo", s.lx, s.ly);
            ui.add_space(12.0);
            widgets::stick_view(ui, "Stick derecho", s.rx, s.ry);
        });
    });
}
