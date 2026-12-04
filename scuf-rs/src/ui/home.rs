//! "Inicio": status at a glance, master switch, active profile and what each button does.

use super::theme::{self, icons};
use super::{App, Page, widgets};
use crate::engine::{Link, Status};
use egui::{Color32, RichText, Ui};

pub fn link_style(link: &Link) -> (Color32, String) {
    match link {
        Link::Connected => (theme::OK, "Conectado".into()),
        Link::Searching => (theme::WARN, "Buscando control…".into()),
        Link::Disabled => (theme::WEAK, "Desactivado".into()),
        Link::Protected(_) => (theme::WARN, "En pausa".into()),
        Link::Icue => (theme::BAD, "iCUE abierto".into()),
    }
}

fn detail(link: &Link) -> String {
    match link {
        Link::Connected => {
            "Las macros están funcionando. El juego ve tu control normal más lo que inyectan las macros.".into()
        }
        Link::Searching => "Conectá el SCUF Envision Pro por cable. Se conecta solo apenas lo detecta.".into(),
        Link::Disabled => "El control funciona como de fábrica. Activá las macros con el interruptor.".into(),
        Link::Protected(g) => {
            format!("{g} está abierto. Para no arriesgar tu cuenta, el programa soltó el control hasta que lo cierres.")
        }
        Link::Icue => "iCUE y este programa usan el mismo canal del control. Cerrá iCUE para usar las macros.".into(),
    }
}

fn stat(ui: &mut Ui, icon: &str, label: &str, value: String) {
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::icon(icon, 18.0).color(theme::ACCENT));
            ui.label(RichText::new(label).color(theme::WEAK));
        });
        ui.label(theme::bold(value, 22.0));
    });
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    theme::page_header(ui, "Inicio", "Estado del control y resumen del perfil.");

    let missing_driver = status.error.as_deref().is_some_and(|e| e.contains("ScufOneCtl"));
    if app.usb_suspend || missing_driver {
        theme::card().stroke(egui::Stroke::new(1.0, theme::WARN)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::icon(icons::WARNING, 18.0).color(theme::WARN));
                ui.label(theme::bold("Revisión del sistema", 16.0));
            });
            if app.usb_suspend {
                ui.horizontal_wrapped(|ui| {
                    ui.label("La suspensión selectiva de USB está activada: Windows puede dormir el puerto y el control se cae a modo hardware.");
                    if theme::icon_button(ui, icons::CHECK, "Arreglar").clicked() {
                        if crate::power::disable_usb_suspend() {
                            app.usb_suspend = crate::power::usb_suspend_enabled();
                            app.toast(icons::CHECK, theme::OK, "Suspensión selectiva de USB desactivada");
                        } else {
                            app.toast(icons::WARNING, theme::BAD, "No se pudo cambiar (ver INSTALAR.md, paso 3)");
                        }
                    }
                });
            }
            if missing_driver {
                ui.label("No se encontró el driver de SCUF (\\\\.\\ScufOneCtl). Instalá iCUE una vez o el «Envision Driver (Without iCUE)» de SCUF.");
            }
        });
        ui.add_space(12.0);
    }

    let (color, title) = link_style(&status.link);
    let icon = match status.link {
        Link::Connected => icons::GAME,
        Link::Protected(_) => icons::SHIELD,
        Link::Icue => icons::WARNING,
        Link::Disabled => icons::PAUSE,
        Link::Searching => icons::SYNC,
    };
    theme::card().inner_margin(egui::Margin::same(22)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 32.0, color.gamma_multiply(0.18));
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                icon,
                egui::FontId::new(28.0, egui::FontFamily::Name("icons".into())),
                color,
            );
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(theme::bold(title, 24.0).color(color));
                ui.add(egui::Label::new(RichText::new(detail(&status.link)).color(theme::WEAK)).wrap());
            });
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            widgets::toggle(ui, &mut app.config.enabled);
            ui.label(RichText::new("Macros activas").strong());
            ui.add_space(24.0);
            ui.label(RichText::new("Perfil predeterminado").color(theme::WEAK));
            let current = app.config.profiles[app.config.active_profile].name.clone();
            egui::ComboBox::from_id_salt("home_profile")
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for (i, p) in app.config.profiles.iter().enumerate() {
                        ui.selectable_value(&mut app.config.active_profile, i, &p.name);
                    }
                });
        });
    });
    ui.add_space(12.0);

    let profile = app.config.profiles[status.profile.min(app.config.profiles.len() - 1)].clone();
    let assigned = app
        .config
        .buttons
        .iter()
        .filter(|b| profile.bindings.iter().any(|x| x.button == b.name))
        .count();
    ui.columns(3, |cols| {
        stat(&mut cols[0], icons::PROFILE, "Perfil en uso", profile.name.clone());
        stat(
            &mut cols[1],
            icons::GAME,
            "Botones asignados",
            format!("{assigned} de {}", app.config.buttons.len()),
        );
        stat(
            &mut cols[2],
            icons::LAYERS,
            "Capa activa",
            if status.layer == 0 {
                "Base".into()
            } else {
                format!("Capa {}", status.layer)
            },
        );
    });
    ui.add_space(12.0);

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_title(ui, &format!("Asignaciones de «{}»", profile.name));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, icons::GAME, "Editar botones").clicked() {
                    app.go(Page::Buttons);
                }
            });
        });
        let rows: Vec<(String, String, bool)> = app
            .config
            .buttons
            .iter()
            .map(|b| {
                let summary: Vec<String> = profile
                    .bindings
                    .iter()
                    .filter(|x| x.button == b.name)
                    .map(|x| {
                        let layer = if x.layer == 0 {
                            String::new()
                        } else {
                            format!(" (capa {})", x.layer)
                        };
                        format!("{}: {}{layer}", x.trigger.label(), x.action.summary())
                    })
                    .collect();
                (b.name.clone(), summary.join("   ·   "), status.extra & b.bit != 0)
            })
            .collect();
        if rows.iter().all(|(_, s, _)| s.is_empty()) {
            ui.label(
                RichText::new("Todavía no asignaste nada. Entrá a Botones para crear tu primera macro.")
                    .color(theme::WEAK),
            );
        }
        for (name, summary, pressed) in rows.into_iter().filter(|(_, s, _)| !s.is_empty()) {
            ui.horizontal(|ui| {
                widgets::pill(ui, &name, pressed, theme::ACCENT);
                ui.label(summary);
            });
        }
    });
}
