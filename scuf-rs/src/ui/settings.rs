//! "Ajustes" page: protected games, startup and tray behavior.

use super::theme::{self, icons};
use super::{App, widgets};
use crate::config::{self, DEFAULT_PROTECTED};
use egui::{RichText, Ui};

pub fn show(app: &mut App, ui: &mut Ui) {
    theme::page_header(
        ui,
        "Ajustes",
        "Juegos protegidos, inicio con Windows y bandeja del sistema.",
    );

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::icon(icons::SHIELD, 16.0).color(theme::ACCENT));
            theme::section_title(ui, "Juegos protegidos");
        });
        ui.label(
            RichText::new(
                "Mientras alguno de estos programas esté abierto, el programa suelta el control por completo \
                 (queda como de fábrica). Pensado para juegos con antitrampas o reglas contra macros.",
            )
            .color(theme::WEAK),
        );
        ui.add_space(6.0);
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, g) in app.config.protected_games.iter().enumerate() {
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .corner_radius(egui::CornerRadius::same(12))
                    .inner_margin(egui::Margin::symmetric(10, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(g);
                            if ui.small_button(theme::icon(icons::CLOSE, 11.0)).clicked() {
                                remove = Some(i);
                            }
                        });
                    });
            }
        });
        if let Some(i) = remove {
            app.config.protected_games.remove(i);
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.new_protected)
                    .hint_text("juego.exe o patrón*")
                    .desired_width(200.0),
            );
            if theme::icon_button(ui, icons::ADD, "Agregar").clicked() && !app.new_protected.trim().is_empty() {
                app.config.protected_games.push(app.new_protected.trim().to_string());
                app.new_protected.clear();
            }
            if theme::icon_button(ui, icons::SYNC, "Restaurar lista recomendada").clicked() {
                app.config.protected_games = DEFAULT_PROTECTED.iter().map(|s| s.to_string()).collect();
            }
        });
    });
    ui.add_space(10.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::icon(icons::SETTINGS, 16.0).color(theme::ACCENT));
            theme::section_title(ui, "Inicio y bandeja");
        });
        for (value, label) in [
            (&mut app.config.start_with_windows, "Iniciar con Windows"),
            (&mut app.config.start_minimized, "Iniciar minimizado en la bandeja"),
            (
                &mut app.config.close_to_tray,
                "Al cerrar la ventana, seguir en la bandeja",
            ),
        ] {
            ui.horizontal(|ui| {
                widgets::toggle(ui, value);
                ui.label(label);
            });
        }
    });
    ui.add_space(10.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::icon(icons::INFO, 16.0).color(theme::ACCENT));
            theme::section_title(ui, "Información");
        });
        let dir = config::dir();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("Configuración: {}", dir.display())).small().color(theme::WEAK));
            if ui.small_button((theme::icon(icons::FOLDER, 12.0), egui::RichText::new("Abrir carpeta"))).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                let _ = std::process::Command::new("explorer").arg(&dir).spawn();
            }
        });
        ui.label(RichText::new(format!("Versión {}", env!("CARGO_PKG_VERSION"))).small().color(theme::WEAK));
        ui.label(
            RichText::new("Al salir, el control vuelve a modo hardware. Si el programa se cierra a la fuerza, reconectá el control.")
                .small()
                .color(theme::WEAK),
        );
    });
}
