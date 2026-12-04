//! "Ajustes" page: protected games, startup and tray behavior.

use super::theme::{self, icons};
use super::{App, widgets};
use crate::config::{self, DEFAULT_PROTECTED};
use egui::{RichText, Ui};

pub fn show(app: &mut App, ui: &mut Ui, status: &crate::engine::Status) {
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
            ui.label(theme::icon(icons::MOUSE, 16.0).color(theme::ACCENT));
            theme::section_title(ui, "Modo mouse");
        });
        ui.label(
            RichText::new(
                "Apretá el botón elegido en un control para manejar el puntero de Windows con él: stick izquierdo \
                 mueve, L2 clic izquierdo, R2 clic derecho, stick derecho scroll. Apretalo de nuevo para volver. \
                 Ese botón deja de hacer su macro.",
            )
            .small()
            .color(theme::WEAK),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label("Botón para activarlo");
            let current = app.config.mouse.button.clone().unwrap_or_else(|| "Desactivado".into());
            egui::ComboBox::from_id_salt("mouse_button")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut app.config.mouse.button, None, "Desactivado");
                    for b in &app.config.buttons {
                        ui.selectable_value(&mut app.config.mouse.button, Some(b.name.clone()), &b.name);
                    }
                });
        });
        if app.config.mouse.button.is_some() {
            ui.add(egui::Slider::new(&mut app.config.mouse.speed, 1..=100).text("velocidad del puntero"));
        }
    });
    ui.add_space(10.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::icon(icons::SETTINGS, 16.0).color(theme::ACCENT));
            theme::section_title(ui, "Inicio y bandeja");
        });
        for (value, label) in [
            (
                &mut app.config.exit_on_protected,
                "Cerrar el programa al abrir un juego protegido",
            ),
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
            ui.label(theme::icon(icons::SYNC, 16.0).color(theme::ACCENT));
            theme::section_title(ui, "Salud de la conexión");
        });
        ui.horizontal(|ui| {
            for (label, value) in [
                ("Re-sincronizaciones", status.resyncs),
                ("Reconexiones", status.reconnects),
                ("Reinicios del motor", status.restarts),
            ] {
                ui.vertical(|ui| {
                    ui.label(RichText::new(label).small().color(theme::WEAK));
                    let color = if value == 0 { theme::OK } else { theme::WARN };
                    ui.label(theme::bold(value.to_string(), 20.0).color(color));
                });
                ui.add_space(30.0);
            }
        });
        ui.label(
            RichText::new("Desde que se abrió el programa. Últimos eventos:")
                .small()
                .color(theme::WEAK),
        );
        let log = std::fs::read_to_string(config::dir().join("eventos.log")).unwrap_or_default();
        let last: Vec<&str> = log.lines().rev().take(10).collect();
        egui::Frame::new()
            .fill(theme::PANEL)
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if last.is_empty() {
                    ui.label(RichText::new("Sin eventos").small().color(theme::WEAK));
                }
                for line in last.iter().rev() {
                    ui.label(RichText::new(*line).monospace().size(12.0));
                }
            });
        if theme::icon_button(ui, icons::COPY, "Copiar diagnóstico").clicked() {
            let text = format!(
                "SCUF ENVISION PRO v2 {}\nestado: {:?}\nre-sincronizaciones: {}, reconexiones: {}, reinicios: {}\n\n{}",
                env!("CARGO_PKG_VERSION"),
                status.link,
                status.resyncs,
                status.reconnects,
                status.restarts,
                log.lines()
                    .rev()
                    .take(200)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<Vec<_>>()
                    .join("\n")
            );
            ui.ctx().copy_text(text);
            app.toast(icons::COPY, theme::OK, "Diagnóstico copiado al portapapeles");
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
