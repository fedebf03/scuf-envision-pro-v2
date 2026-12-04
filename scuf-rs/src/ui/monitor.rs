//! "Monitor" page: live view of the controller (photo or drawing), injected output and what games see.

use super::theme::{self, icons};
use super::{App, pad_art, photo, widgets};
use crate::config::PAD_BUTTONS;
use crate::engine::Status;
use egui::{RichText, Ui};
use std::time::Duration;

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    ui.ctx().request_repaint_after(Duration::from_millis(16));
    theme::page_header(ui, "Monitor", "Lo que llega del control y lo que ve el juego, en vivo.");
    let pad = crate::xinput::read();
    let bit_of = |name: &str| app.config.buttons.iter().find(|b| b.name == name).map_or(0, |b| b.bit);

    theme::card().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
        let w = ui.available_width();
        if let Some(tex) = &app.photo {
            let (_, at) = photo::draw(ui, tex, w);
            let r = (w * 0.016).max(13.0);
            if let Some(s) = &pad {
                for (bit, pos) in photo::FRONT {
                    if s.buttons & bit != 0 {
                        photo::glow(ui, at(pos), r, theme::ACCENT);
                    }
                }
            }
            for (name, pos) in photo::BACK.iter().chain(photo::GKEYS.iter()) {
                let look = photo::Look {
                    pressed: status.extra & bit_of(name) != 0,
                    selected: false,
                    assigned: false,
                    badge: None,
                };
                photo::hotspot(ui, at(*pos), r, name, look, "");
            }
        } else {
            let look = |name: &str| pad_art::Look {
                pressed: status.extra & bit_of(name) != 0,
                selected: false,
                assigned: false,
            };
            let summary = |name: &str| {
                if status.extra & bit_of(name) != 0 {
                    "apretado".into()
                } else {
                    String::new()
                }
            };
            pad_art::back_view(ui, w, look, summary);
            pad_art::g_strip(ui, w, look);
        }
    });
    ui.add_space(12.0);

    ui.columns(2, |cols| {
        theme::card().show(&mut cols[0], |ui| {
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
        theme::card().show(&mut cols[1], |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::icon(icons::MONITOR, 16.0).color(theme::ACCENT));
                theme::section_title(ui, "Lo que ve el juego (XInput)");
            });
            let Some(s) = pad else {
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
                ui.add_space(12.0);
                widgets::stick_view(ui, "Stick izq.", s.lx, s.ly);
                widgets::stick_view(ui, "Stick der.", s.rx, s.ry);
            });
        });
    });
}
