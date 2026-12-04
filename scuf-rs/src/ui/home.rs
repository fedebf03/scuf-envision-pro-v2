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

/// One card per connected controller: thumbnail, name, link, profile, battery and badges. Clicking a
/// card selects that controller for every page; "Ajustes" opens its Control page.
fn controller_cards(app: &mut App, ui: &mut Ui, status: &Status) {
    if status.devices.is_empty() {
        return;
    }
    theme::section_title(ui, "Controles conectados");
    ui.add_space(2.0);
    let devices = status.devices.clone();
    for row in devices.chunks(3) {
        ui.columns(3, |cols| {
            for (d, ui) in row.iter().zip(cols.iter_mut()) {
                controller_card(app, ui, status, d);
            }
        });
        ui.add_space(10.0);
    }
}

fn controller_card(app: &mut App, ui: &mut Ui, status: &Status, d: &crate::engine::DeviceStatus) {
    let selected = app.sel_device.as_deref() == Some(d.serial.as_str());
    let name = app.device_name(status, &d.serial);
    let profile = app.config.profiles.get(d.profile).cloned();
    let stroke = if selected { egui::Stroke::new(1.5, theme::ACCENT) } else { egui::Stroke::new(1.0, theme::BORDER) };
    let card = theme::card().stroke(stroke).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            // Front view of the real photo as thumbnail (uv crop), or an icon without iCUE.
            let (r, _) = ui.allocate_exact_size(egui::vec2(96.0, 76.0), egui::Sense::hover());
            match &app.photo {
                Some(tex) => {
                    // The photo has a black background: frame it so it reads as a deliberate tile.
                    ui.painter().rect(r, 10.0, Color32::BLACK, egui::Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
                    // Front controller in the photo spans ~8-50 % of the width and 10-91 % of the height.
                    let uv = egui::Rect::from_min_max(egui::pos2(0.08, 0.10), egui::pos2(0.50, 0.91));
                    let img = egui::Rect::from_center_size(r.center(), egui::vec2(88.0, 64.0));
                    ui.painter().image(tex.id(), img, uv, Color32::WHITE);
                }
                None => {
                    ui.painter().circle_filled(r.center(), 28.0, theme::BG);
                    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icons::GAME, theme::icon_font(26.0), theme::ACCENT);
                }
            }
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.label(theme::bold(&name, 17.0));
                ui.horizontal(|ui| {
                    let (icon, link) = if d.wireless { ("\u{E701}", "Por receptor") } else { (icons::GAME, "Por cable") };
                    ui.label(theme::icon(icon, 12.0).color(theme::WEAK));
                    ui.label(RichText::new(link).small().color(theme::WEAK));
                });
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.0, theme::profile_color(profile.as_ref().and_then(|p| p.color)));
                    ui.label(RichText::new(profile.as_ref().map_or("—", |p| p.name.as_str())).small());
                });
            });
        });
        ui.add_space(8.0);
        // Battery bar.
        if let Some(b) = d.info.battery {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Batería").small().color(theme::WEAK));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(theme::bold(format!("{b} %"), 13.0).color(theme::battery_color(b)));
                });
            });
            let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 3.0, theme::BG);
            let fill = egui::Rect::from_min_size(r.min, egui::vec2(r.width() * b.min(100) as f32 / 100.0, r.height()));
            ui.painter().rect_filled(fill, 3.0, theme::battery_color(b));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if d.mouse {
                widgets::pill(ui, "Modo mouse", true, theme::ACCENT);
            }
            if let Some(fw) = &d.info.firmware {
                ui.label(RichText::new(format!("Firmware {fw}")).small().color(theme::WEAK));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme::icon_button(ui, icons::SETTINGS_PAD, "Ajustes").clicked() {
                    app.sel_device = Some(d.serial.clone());
                    app.go(Page::Device);
                }
            });
        });
    });
    let resp = card.response.interact(egui::Sense::click());
    if resp.hovered() && !selected {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        app.sel_device = Some(d.serial.clone());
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
    ui.add_space(14.0);
    controller_cards(app, ui, status);
    ui.add_space(2.0);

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
        let rows: Vec<(String, String, bool, Option<&'static str>)> = app
            .config
            .buttons
            .iter()
            .map(|b| {
                let icon = profile
                    .bindings
                    .iter()
                    .find(|x| x.button == b.name)
                    .map(|x| super::buttons::action_icon(&x.action));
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
                (b.name.clone(), summary.join("   ·   "), status.extra & b.bit != 0, icon)
            })
            .collect();
        if rows.iter().all(|(_, s, ..)| s.is_empty()) {
            ui.label(
                RichText::new("Todavía no asignaste nada. Entrá a Botones para crear tu primera macro.")
                    .color(theme::WEAK),
            );
        }
        for (name, summary, pressed, icon) in rows.into_iter().filter(|(_, s, ..)| !s.is_empty()) {
            ui.horizontal(|ui| {
                widgets::pill(ui, &name, pressed, theme::ACCENT);
                if let Some(icon) = icon {
                    ui.label(theme::icon(icon, 13.0).color(theme::ACCENT));
                }
                ui.label(summary);
            });
        }
    });
}
