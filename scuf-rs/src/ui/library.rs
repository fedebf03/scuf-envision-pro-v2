//! "Macros" page: library of saved macros, with import/export and quick assignment to a button.

use super::theme::{self, icons};
use super::{App, MacroRef, macro_edit, widgets};
use crate::config::{self, Binding, SavedMacro, Step, Trigger};
use egui::{CornerRadius, RichText, Sense, Ui, vec2};

const EXT: &str = "scufmacros";

fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{}.{EXT}", clean.trim())
}

/// Thin proportional bar previewing a macro's steps.
fn mini_bar(ui: &mut Ui, steps: &[Step]) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), theme::PANEL);
    let total: u32 = steps.iter().map(|s| s.ms.max(1)).sum();
    if total == 0 {
        return;
    }
    let mut x = rect.left();
    for s in steps {
        let w = rect.width() * s.ms.max(1) as f32 / total as f32;
        if !s.out.is_empty() {
            let color = config::PAD_BUTTONS
                .iter()
                .find(|(_, b)| s.out.buttons & b != 0)
                .map(|(n, _)| theme::button_color(n))
                .unwrap_or(theme::ACCENT);
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, rect.top()), vec2(w.max(1.0), 8.0)),
                CornerRadius::same(2),
                color,
            );
        }
        x += w;
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    theme::page_header(
        ui,
        "Macros",
        "Tu biblioteca: guardá macros, reusalas en cualquier botón y compartilas como archivo.",
    );

    ui.horizontal(|ui| {
        if theme::icon_button(ui, icons::ADD, "Nueva macro").clicked() {
            let name = config::unique_name("Nueva macro", app.config.library.iter().map(|m| m.name.as_str()));
            app.config.library.push(SavedMacro {
                name,
                steps: vec![],
                repeat: crate::config::Repeat::Once,
                cancel_on_release: false,
            });
            app.sel_macro = app.config.library.len() - 1;
        }
        if theme::icon_button(ui, icons::FOLDER, "Importar").clicked() {
            import(app);
        }
        if theme::icon_button(ui, icons::STAR, "Agregar ejemplos").clicked() {
            let mut added = 0;
            for m in examples() {
                if !app.config.library.iter().any(|x| x.name == m.name) {
                    app.config.library.push(m);
                    added += 1;
                }
            }
            app.toast(icons::STAR, theme::ACCENT, format!("{added} ejemplos agregados"));
        }
        if ui
            .add_enabled(
                !app.config.library.is_empty(),
                egui::Button::new((theme::icon(icons::SAVE, 14.0), RichText::new("Exportar todas"))),
            )
            .clicked()
            && let Some(path) = rfd::FileDialog::new()
                .add_filter("Macros SCUF", &[EXT])
                .set_file_name(file_name("Mis macros"))
                .save_file()
        {
            match config::export_macros(&path, &app.config.library) {
                Ok(()) => app.toast(
                    icons::CHECK,
                    theme::OK,
                    format!("Exportadas {} macros", app.config.library.len()),
                ),
                Err(e) => app.toast(icons::WARNING, theme::BAD, format!("No se pudo exportar: {e}")),
            }
        }
    });
    ui.add_space(12.0);

    if app.config.library.is_empty() {
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(theme::icon(icons::PLAY, 28.0).color(theme::WEAK));
            ui.label(RichText::new("Todavía no hay macros guardadas.").strong());
            ui.label(
                RichText::new(
                    "Creá una con «Nueva macro», importá un archivo, o usá «Guardar en biblioteca» desde un botón.",
                )
                .color(theme::WEAK),
            );
        });
        return;
    }
    if app.sel_macro >= app.config.library.len() {
        app.sel_macro = 0;
    }

    let avail = ui.available_width();
    let list_w = (avail * 0.32).clamp(240.0, 340.0);
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(list_w);
            for (i, m) in app.config.library.iter().enumerate() {
                let selected = app.sel_macro == i;
                let resp = theme::card()
                    .fill(if selected { theme::ACCENT_DIM } else { theme::CARD })
                    .stroke(egui::Stroke::new(
                        1.0,
                        if selected { theme::ACCENT } else { theme::BORDER },
                    ))
                    .inner_margin(egui::Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(theme::bold(&m.name, 15.0));
                        ui.label(
                            RichText::new(format!(
                                "{} pasos · {} ms · {}",
                                m.steps.len(),
                                m.total_ms(),
                                m.repeat.label()
                            ))
                            .small()
                            .color(theme::WEAK),
                        );
                        mini_bar(ui, &m.steps);
                    })
                    .response
                    .interact(Sense::click());
                if resp.clicked() {
                    app.sel_macro = i;
                    app.expanded_step = None;
                }
                ui.add_space(2.0);
            }
        });
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.set_width(avail - list_w - 18.0);
            editor(app, ui);
        });
    });
}

fn editor(app: &mut App, ui: &mut Ui) {
    let i = app.sel_macro;
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut delete = false;
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.config.library[i].name)
                    .font(egui::FontId::new(20.0, egui::FontFamily::Name("bold".into())))
                    .desired_width(260.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button(theme::icon(icons::DELETE, 14.0))
                    .on_hover_text("Eliminar de la biblioteca")
                    .clicked()
                {
                    delete = true;
                }
                if delete && !super::profiles::confirmed(app, format!("macro-{i}")) {
                    delete = false;
                }
                if ui
                    .button(theme::icon(icons::SAVE, 14.0))
                    .on_hover_text("Exportar esta macro")
                    .clicked()
                {
                    let m = app.config.library[i].clone();
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Macros SCUF", &[EXT])
                        .set_file_name(file_name(&m.name))
                        .save_file()
                    {
                        match config::export_macros(&path, std::slice::from_ref(&m)) {
                            Ok(()) => app.toast(icons::CHECK, theme::OK, format!("Exportada «{}»", m.name)),
                            Err(e) => app.toast(icons::WARNING, theme::BAD, format!("No se pudo exportar: {e}")),
                        }
                    }
                }
                if ui
                    .button(theme::icon(icons::COPY, 14.0))
                    .on_hover_text("Duplicar")
                    .clicked()
                {
                    let mut copy = app.config.library[i].clone();
                    copy.name = config::unique_name(&copy.name, app.config.library.iter().map(|m| m.name.as_str()));
                    app.config.library.insert(i + 1, copy);
                    app.sel_macro = i + 1;
                }
            });
        });
        if delete {
            app.config.library.remove(i);
            app.expanded_step = None;
            app.preview = None;
            if app.rec_target == Some(MacroRef::Library(i)) {
                app.rec_stop.store(true, std::sync::atomic::Ordering::Relaxed);
                app.rec_target = None;
            }
            return;
        }
        ui.add_space(8.0);
        macro_edit::show(app, ui, MacroRef::Library(i));

        ui.add_space(12.0);
        ui.separator();
        theme::section_title(ui, "Asignar a un botón");
        ui.horizontal_wrapped(|ui| {
            let profile = app.config.active_profile;
            ui.label(
                RichText::new(format!("Perfil «{}», capa base:", app.config.profiles[profile].name)).color(theme::WEAK),
            );
            let names: Vec<String> = app.config.buttons.iter().map(|b| b.name.clone()).collect();
            for name in names {
                if widgets::chip(ui, &name, false, theme::ACCENT) {
                    let action = app.config.library[i].to_action();
                    let bindings = &mut app.config.profiles[profile].bindings;
                    bindings.retain(|b| !(b.button == name && b.layer == 0 && b.trigger == Trigger::Press));
                    bindings.push(Binding {
                        button: name.clone(),
                        layer: 0,
                        trigger: Trigger::Press,
                        action,
                    });
                    let macro_name = app.config.library[i].name.clone();
                    app.toast(icons::CHECK, theme::OK, format!("«{macro_name}» asignada a {name}"));
                }
            }
        });
    });
}

/// Ready-made macros to start from.
fn examples() -> Vec<SavedMacro> {
    use crate::config::{Output, Repeat};
    let step = |out: Output, ms: u32| Step {
        out,
        ms,
        ..Default::default()
    };
    let wait = |ms: u32| step(Output::default(), ms);
    let b = Output::buttons;
    let stick = |x: f32, y: f32| Output {
        lx: Some((x * 32767.0) as i16),
        ly: Some((y * 32767.0) as i16),
        ..Default::default()
    };
    let ramp = |out: Output, ms: u32| Step {
        out,
        ms,
        ramp: true,
        ..Default::default()
    };
    let circle: Vec<Step> = (0..=8)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 8.0;
            ramp(stick(a.cos(), a.sin()), 35)
        })
        .chain(std::iter::once(ramp(
            Output {
                lx: Some(0),
                ly: Some(0),
                ..Default::default()
            },
            30,
        )))
        .collect();
    let macro_ = |name: &str, steps: Vec<Step>, repeat: Repeat| SavedMacro {
        name: name.into(),
        steps,
        repeat,
        cancel_on_release: false,
    };
    vec![
        macro_(
            "Turbo A (mientras mantengo)",
            vec![step(b(0x1000), 30), wait(30)],
            Repeat::WhileHeld,
        ),
        macro_(
            "Doble toque A",
            vec![step(b(0x1000), 40), wait(50), step(b(0x1000), 40)],
            Repeat::Once,
        ),
        macro_("Giro 360° stick izquierdo", circle, Repeat::Once),
        macro_(
            "Flick stick derecho arriba",
            vec![
                step(
                    Output {
                        ry: Some(32767),
                        rx: Some(0),
                        ..Default::default()
                    },
                    80,
                ),
                ramp(
                    Output {
                        ry: Some(0),
                        rx: Some(0),
                        ..Default::default()
                    },
                    60,
                ),
            ],
            Repeat::Once,
        ),
        macro_(
            "Combo LB+A, luego B",
            vec![step(b(0x0100 | 0x1000), 50), wait(40), step(b(0x2000), 50)],
            Repeat::Once,
        ),
        macro_(
            "Mantener RT mientras aprieto",
            vec![Step {
                out: Output {
                    rt: Some(255),
                    ..Default::default()
                },
                ms: 20,
                until_release: true,
                ..Default::default()
            }],
            Repeat::Once,
        ),
    ]
}

fn import(app: &mut App) {
    let Some(path) = rfd::FileDialog::new()
        .add_filter("Macros SCUF", &[EXT])
        .add_filter("JSON", &["json"])
        .pick_file()
    else {
        return;
    };
    match config::import_macros(&path) {
        Ok(macros) => {
            let n = macros.len();
            for mut m in macros {
                m.name = config::unique_name(&m.name, app.config.library.iter().map(|x| x.name.as_str()));
                app.config.library.push(m);
            }
            app.sel_macro = app.config.library.len().saturating_sub(1);
            app.toast(icons::CHECK, theme::OK, format!("Importadas {n} macros"));
        }
        Err(e) => app.toast(icons::WARNING, theme::BAD, format!("No se pudo importar: {e}")),
    }
}
