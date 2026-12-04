//! "Perfiles" page: create/rename/delete profiles and the games that switch to them.

use super::theme::{self, icons};
use super::{App, widgets};
use crate::config::Profile;
use crate::engine::Status;
use egui::{RichText, Ui};

const PROFILE_EXT: &str = "scufperfil";

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    theme::page_header(
        ui,
        "Perfiles",
        "Cada perfil tiene sus propias asignaciones. Pueden activarse solos según el juego.",
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        widgets::toggle(ui, &mut app.config.auto_switch);
        ui.label("Cambiar de perfil automáticamente según la ventana activa");
    });
    ui.horizontal(|ui| {
        widgets::toggle(ui, &mut app.config.combo_profile_switch);
        ui.label("Mantener S1+S2 un segundo en el control pasa al perfil siguiente");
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
            if theme::icon_button(ui, icons::ADD, "Nuevo").clicked() {
                app.config.profiles.push(Profile {
                    color: None,
                    name: format!("Perfil {}", app.config.profiles.len() + 1),
                    games: vec![],
                    bindings: vec![],
                });
                app.sel_profile = app.config.profiles.len() - 1;
            }
            if theme::icon_button(ui, icons::FOLDER, "Importar").clicked()
                && let Some(path) = rfd::FileDialog::new()
                    .add_filter("Perfil SCUF", &[PROFILE_EXT])
                    .add_filter("JSON", &["json"])
                    .pick_file()
            {
                match crate::config::import_profile(&path) {
                    Ok(mut profile) => {
                        profile.name = crate::config::unique_name(
                            &profile.name,
                            app.config.profiles.iter().map(|p| p.name.as_str()),
                        );
                        let name = profile.name.clone();
                        app.config.profiles.push(profile);
                        app.sel_profile = app.config.profiles.len() - 1;
                        app.toast(icons::CHECK, theme::OK, format!("Perfil «{name}» importado"));
                    }
                    Err(e) => app.toast(icons::WARNING, theme::BAD, format!("No se pudo importar: {e}")),
                }
            }
            if theme::icon_button(ui, icons::COPY, "Duplicar").clicked() {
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
            theme::section_title(ui, "Color de la tira con este perfil");
            ui.horizontal(|ui| {
                let mut on = app.config.profiles[sel].color.is_some();
                if widgets::toggle(ui, &mut on).changed() {
                    app.config.profiles[sel].color = on.then_some([34, 211, 238]);
                }
                if let Some(c) = app.config.profiles[sel].color.as_mut() {
                    ui.color_edit_button_srgb(c);
                    ui.label(
                        RichText::new("se aplica al activar el perfil")
                            .small()
                            .color(theme::WEAK),
                    );
                } else {
                    ui.label(RichText::new("usa el color del control").small().color(theme::WEAK));
                }
            });
            ui.add_space(8.0);
            theme::section_title(ui, "Juegos que lo activan (nombre del .exe, admite *)");
            let mut remove = None;
            for (gi, g) in app.config.profiles[sel].games.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(g);
                    if ui.small_button(theme::icon(icons::CLOSE, 11.0)).clicked() {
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
                        egui::Button::new((
                            theme::icon(icons::STAR, 14.0),
                            RichText::new("Usar como predeterminado"),
                        )),
                    )
                    .clicked()
                {
                    app.config.active_profile = sel;
                }
                if theme::icon_button(ui, icons::SAVE, "Exportar").clicked() {
                    let profile = app.config.profiles[sel].clone();
                    let clean: String = profile
                        .name
                        .chars()
                        .map(|c| {
                            if c.is_alphanumeric() || c == ' ' || c == '-' {
                                c
                            } else {
                                '_'
                            }
                        })
                        .collect();
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Perfil SCUF", &[PROFILE_EXT])
                        .set_file_name(format!("{}.{PROFILE_EXT}", clean.trim()))
                        .save_file()
                    {
                        match crate::config::export_profile(&path, &profile) {
                            Ok(()) => {
                                app.toast(icons::CHECK, theme::OK, format!("Perfil «{}» exportado", profile.name))
                            }
                            Err(e) => app.toast(icons::WARNING, theme::BAD, format!("No se pudo exportar: {e}")),
                        }
                    }
                }
                let can_delete = app.config.profiles.len() > 1;
                if ui
                    .add_enabled(
                        can_delete,
                        egui::Button::new((
                            theme::icon(icons::DELETE, 14.0).color(theme::BAD),
                            RichText::new("Eliminar").color(theme::BAD),
                        )),
                    )
                    .clicked()
                    && confirmed(app, format!("profile-{sel}"))
                {
                    app.config.profiles.remove(sel);
                    if app.config.active_profile >= sel && app.config.active_profile > 0 {
                        app.config.active_profile -= 1;
                    }
                    // Controllers on the deleted profile go back to automatic; later ones shift down.
                    for c in &mut app.config.controllers {
                        c.profile = match c.profile {
                            Some(p) if p == sel => None,
                            Some(p) if p > sel => Some(p - 1),
                            other => other,
                        };
                    }
                    app.sel_profile = sel.saturating_sub(1);
                }
            });
        });
    });
}

/// Two-step delete: the first click arms the button (and warns), the second one confirms.
pub fn confirmed(app: &mut App, id: String) -> bool {
    if app.confirm.as_deref() == Some(id.as_str()) {
        app.confirm = None;
        true
    } else {
        app.confirm = Some(id);
        app.toast(
            icons::WARNING,
            theme::WARN,
            "Tocá de nuevo para confirmar (se puede deshacer con Ctrl+Z)",
        );
        false
    }
}
