//! "Monitor" page: live controller drawing, injected output and what games see (XInput).

use super::theme::{self, icons};
use super::{App, pad_art, widgets};
use crate::config::PAD_BUTTONS;
use crate::engine::Status;
use egui::{RichText, Ui};
use std::time::Duration;

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    theme::page_header(ui, "Monitor", "Lo que llega del control y lo que ve el juego, en vivo.");

    let avail = ui.available_width();
    let art_w = (avail * 0.5).clamp(380.0, 560.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(art_w);
            theme::card().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::icon(icons::GAME, 16.0).color(theme::ACCENT));
                    theme::section_title(ui, "Botones extra");
                });
                let w = ui.available_width();
                let look = |name: &str| {
                    let bit = app.config.buttons.iter().find(|b| b.name == name).map_or(0, |b| b.bit);
                    pad_art::Look {
                        pressed: status.extra & bit != 0,
                        selected: false,
                        assigned: false,
                    }
                };
                let summary = |name: &str| {
                    let bit = app.config.buttons.iter().find(|b| b.name == name).map_or(0, |b| b.bit);
                    if status.extra & bit != 0 {
                        "apretado".into()
                    } else {
                        String::new()
                    }
                };
                pad_art::back_view(ui, w, look, summary);
                pad_art::g_strip(ui, w, look);
            });
        });
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.set_width(avail - art_w - 18.0);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::icon(icons::BOLT, 16.0).color(theme::ACCENT));
                    theme::section_title(ui, "Salida inyectada por macros");
                });
                let out = &status.output;
                ui.label(if out.is_empty() {
                    RichText::new("Nada").color(theme::WEAK)
                } else {
                    theme::bold(out.describe(), 16.0).color(theme::ACCENT)
                });
            });
            ui.add_space(12.0);
            theme::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::icon(icons::MONITOR, 16.0).color(theme::ACCENT));
                    theme::section_title(ui, "Lo que ve el juego (XInput)");
                });
                let Some(s) = crate::xinput::read() else {
                    ui.label(RichText::new("No hay ningún control XInput conectado.").color(theme::WEAK));
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    for (name, bit) in PAD_BUTTONS {
                        widgets::pill(ui, name, s.buttons & bit != 0, theme::button_color(name));
                    }
                });
                ui.add_space(10.0);
                widgets::bar(ui, "LT", s.lt);
                widgets::bar(ui, "RT", s.rt);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    widgets::stick_view(ui, "Stick izquierdo", s.lx, s.ly);
                    ui.add_space(16.0);
                    widgets::stick_view(ui, "Stick derecho", s.rx, s.ry);
                });
            });
        });
    });
}
