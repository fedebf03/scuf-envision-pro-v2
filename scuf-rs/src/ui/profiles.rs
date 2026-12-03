//! "Perfiles" page: create/rename/delete profiles and the games that switch to them.

use super::{App, theme, widgets};
use crate::config::Profile;
use crate::engine::Status;
use egui::{RichText, Ui};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    ui.heading("Perfiles");
    ui.label(
        RichText::new("Cada perfil tiene sus propias asignaciones. Pueden activarse solos según el juego.")
            .color(theme::WEAK),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        widgets::toggle(ui, &mut app.config.auto_switch);
        ui.label("Cambiar de perfil automáticamente según la ventana activa");
    });
    ui.add_space(10.0);
    if app.sel_profile >= app.config.profiles.len() {
        app.sel_profile = 0;
    }

    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        for (i, p) in app.config.profiles.iter().enumerate() {
            let selected = app.sel_profile == i;
            let mut tags = Vec::new();
            if app.config.active_profile == i {
                tags.push("predeterminado");
            }
            if status.profile == i {
                tags.push("en uso");
            }
            let resp = theme::card()
                .fill(if selected { theme::ACCENT_DIM } else { theme::CARD })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&p.name).strong().size(16.0));
                    let games = if p.games.is_empty() {
                        "Sin juegos asociados".into()
                    } else {
                        p.games.join(", ")
                    };
                    ui.label(RichText::new(games).small().color(theme::WEAK));
                    if !tags.is_empty() {
                        ui.label(RichText::new(tags.join(" · ")).small().color(theme::ACCENT));
                    }
                })
                .response
                .interact(egui::Sense::click());
            if resp.clicked() {
                app.sel_profile = i;
            }
        }
        ui.horizontal(|ui| {
            if ui.button("➕ Nuevo perfil").clicked() {
                app.config.profiles.push(Profile {
                    name: format!("Perfil {}", app.config.profiles.len() + 1),
                    games: vec![],
                    bindings: vec![],
                });
                app.sel_profile = app.config.profiles.len() - 1;
            }
            if ui.button("📋 Duplicar").clicked() {
                let mut copy = app.config.profiles[app.sel_profile].clone();
                copy.name = format!("{} (copia)", copy.name);
                copy.games.clear();
                app.config.profiles.push(copy);
                app.sel_profile = app.config.profiles.len() - 1;
            }
        });

        let ui = &mut cols[1];
        let sel = app.sel_profile;
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            theme::section_title(ui, "Nombre");
            ui.text_edit_singleline(&mut app.config.profiles[sel].name);
            ui.add_space(8.0);
            theme::section_title(ui, "Juegos que lo activan (nombre del .exe, admite *)");
            let mut remove = None;
            for (gi, g) in app.config.profiles[sel].games.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(g);
                    if ui.small_button("✖").clicked() {
                        remove = Some(gi);
                    }
                });
            }
            if let Some(gi) = remove {
                app.config.profiles[sel].games.remove(gi);
            }
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.new_game)
                        .hint_text("juego.exe")
                        .desired_width(160.0),
                );
                if ui.button("Agregar").clicked() && !app.new_game.trim().is_empty() {
                    app.config.profiles[sel].games.push(app.new_game.trim().to_string());
                    app.new_game.clear();
                }
            });
            egui::ComboBox::from_id_salt("running")
                .selected_text("Elegir de los programas abiertos…")
                .height(320.0)
                .show_ui(ui, |ui| {
                    for name in status
                        .processes
                        .iter()
                        .filter(|n| n.to_ascii_lowercase().ends_with(".exe"))
                    {
                        if ui.selectable_label(false, name).clicked() {
                            app.config.profiles[sel].games.push(name.clone());
                        }
                    }
                });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        app.config.active_profile != sel,
                        egui::Button::new("⭐ Usar como predeterminado"),
                    )
                    .clicked()
                {
                    app.config.active_profile = sel;
                }
                let can_delete = app.config.profiles.len() > 1;
                if ui
                    .add_enabled(
                        can_delete,
                        egui::Button::new(RichText::new("🗑 Eliminar").color(theme::BAD)),
                    )
                    .clicked()
                {
                    app.config.profiles.remove(sel);
                    if app.config.active_profile >= sel && app.config.active_profile > 0 {
                        app.config.active_profile -= 1;
                    }
                    app.sel_profile = sel.saturating_sub(1);
                }
            });
        });
    });
}
