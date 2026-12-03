//! "Botones" page: pick an extra button, edit what it does on each layer.

use super::{App, theme, widgets};
use crate::config::{Action, Binding, Output, Repeat, Step, Trigger};
use crate::engine::Status;
use egui::{RichText, Ui};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const GROUPS: &[(&str, &[&str])] = &[
    ("Paletas traseras", &["P1", "P2", "P3", "P4"]),
    ("Botones laterales", &["S1", "S2"]),
    ("G-keys", &["G1", "G2", "G3", "G4", "G5"]),
];

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    ui.heading("Botones");
    ui.label(RichText::new("Elegí un botón extra y definí qué hace. Se guarda solo.").color(theme::WEAK));
    ui.add_space(10.0);

    ui.horizontal(|ui| {
        ui.label("Perfil:");
        let current = app.config.profiles[app.config.active_profile].name.clone();
        egui::ComboBox::from_id_salt("profile")
            .selected_text(current)
            .show_ui(ui, |ui| {
                for (i, p) in app.config.profiles.iter().enumerate() {
                    ui.selectable_value(&mut app.config.active_profile, i, &p.name);
                }
            });
        ui.add_space(16.0);
        ui.label("Capa:");
        for layer in 0..=3u8 {
            let label = if layer == 0 {
                "Base".to_string()
            } else {
                format!("Capa {layer}")
            };
            if widgets::chip(ui, &label, app.sel_layer == layer, theme::ACCENT) {
                app.sel_layer = layer;
            }
        }
    });
    if app.sel_layer > 0 {
        ui.label(
            RichText::new(
                "En esta capa, los botones sin asignar usan lo de la Base. Activala con una acción \"Capa\".",
            )
            .small()
            .color(theme::WEAK),
        );
    }
    ui.add_space(10.0);

    let names: Vec<String> = app.config.buttons.iter().map(|b| b.name.clone()).collect();
    if app.sel_button >= names.len() {
        app.sel_button = 0;
    }

    ui.columns(2, |cols| {
        button_grid(app, &mut cols[0], status, &names);
        let name = names[app.sel_button].clone();
        editor(app, &mut cols[1], &name);
    });
}

fn button_grid(app: &mut App, ui: &mut Ui, status: &Status, names: &[String]) {
    const CARD_W: f32 = 118.0;
    let profile = &app.config.profiles[app.config.active_profile];
    // Card width + frame margins/stroke + item spacing.
    let per_row = ((ui.available_width() + 8.0) / (CARD_W + 30.0 + 8.0)).floor().max(1.0) as usize;
    for (title, group) in GROUPS {
        theme::section_title(ui, title);
        for row in group.chunks(per_row) {
            ui.horizontal(|ui| {
                for name in row.iter() {
                    let Some(idx) = names.iter().position(|n| n == name) else {
                        continue;
                    };
                    let bit = app.config.buttons[idx].bit;
                    let pressed = status.extra & bit != 0;
                    let selected = app.sel_button == idx;
                    let summary = profile
                        .bindings
                        .iter()
                        .filter(|b| b.button == *name && b.layer == app.sel_layer)
                        .map(|b| b.action.summary())
                        .next()
                        .unwrap_or_else(|| "Sin asignar".into());
                    let frame = theme::card()
                        .fill(if selected { theme::ACCENT_DIM } else { theme::CARD })
                        .stroke(egui::Stroke::new(
                            if pressed { 2.0 } else { 1.0 },
                            if pressed || selected {
                                theme::ACCENT
                            } else {
                                theme::BORDER
                            },
                        ));
                    let resp = frame
                        .show(ui, |ui| {
                            ui.set_width(CARD_W);
                            ui.set_height(62.0);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(*name).size(20.0).strong().color(if pressed {
                                    theme::ACCENT
                                } else {
                                    theme::TEXT
                                }));
                                ui.add(egui::Label::new(RichText::new(summary).small().color(theme::WEAK)).truncate());
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    if resp.clicked() {
                        app.sel_button = idx;
                        app.expanded_step = None;
                    }
                }
            });
        }
        ui.add_space(10.0);
    }
}

fn editor(app: &mut App, ui: &mut Ui, name: &str) {
    let p = app.config.active_profile;
    let layer = app.sel_layer;
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).size(24.0).strong().color(theme::ACCENT));
            ui.label(
                RichText::new(if layer == 0 {
                    "Base".into()
                } else {
                    format!("Capa {layer}")
                })
                .color(theme::WEAK),
            );
        });
        let indices: Vec<usize> = app.config.profiles[p]
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.button == name && b.layer == layer)
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            ui.label(RichText::new("Este botón no hace nada en esta capa.").color(theme::WEAK));
        }
        let mut remove = None;
        for &i in &indices {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(theme::PANEL)
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if binding_editor(app, ui, p, i) {
                        remove = Some(i);
                    }
                });
        }
        if let Some(i) = remove {
            app.config.profiles[p].bindings.remove(i);
            app.expanded_step = None;
            if app.rec_target.is_some_and(|(rp, rb)| rp == p && rb >= i) {
                app.rec_stop.store(true, Ordering::Relaxed);
                app.rec_target = None;
            }
        }
        ui.add_space(8.0);
        if ui.button("➕  Agregar acción").clicked() {
            let used: Vec<Trigger> = indices
                .iter()
                .map(|&i| app.config.profiles[p].bindings[i].trigger)
                .collect();
            let trigger = Trigger::ALL
                .into_iter()
                .find(|t| !used.iter().any(|u| same_kind(u, t)))
                .unwrap_or(Trigger::Press);
            app.config.profiles[p].bindings.push(Binding {
                button: name.to_string(),
                layer,
                trigger,
                action: Action::Remap {
                    out: Output::buttons(0x1000),
                },
            });
        }
    });
}

fn same_kind(a: &Trigger, b: &Trigger) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// Returns true if the binding should be deleted.
fn binding_editor(app: &mut App, ui: &mut Ui, p: usize, i: usize) -> bool {
    let mut delete = false;
    let binding = &mut app.config.profiles[p].bindings[i];
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt(("trigger", i))
            .selected_text(binding.trigger.label())
            .show_ui(ui, |ui| {
                for t in Trigger::ALL {
                    if ui
                        .selectable_label(same_kind(&binding.trigger, &t), t.label())
                        .clicked()
                    {
                        binding.trigger = t;
                    }
                }
            });
        match &mut binding.trigger {
            Trigger::LongPress { ms } | Trigger::DoubleTap { ms } => {
                ui.add(egui::DragValue::new(ms).range(100..=2000).suffix(" ms"));
            }
            _ => {}
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("🗑").on_hover_text("Eliminar").clicked() {
                delete = true;
            }
        });
    });
    ui.horizontal_wrapped(|ui| {
        for def in Action::defaults() {
            let selected = std::mem::discriminant(&def) == std::mem::discriminant(&binding.action);
            if widgets::chip(ui, def.label(), selected, theme::ACCENT) && !selected {
                binding.action = convert(&binding.action, def);
            }
        }
    });
    ui.add_space(4.0);
    let is_macro = matches!(binding.action, Action::Macro { .. });
    match &mut binding.action {
        Action::Remap { out } | Action::Toggle { out } => {
            widgets::output_editor(ui, out);
        }
        Action::Turbo { out, hz } => {
            widgets::output_editor(ui, out);
            ui.add(egui::Slider::new(hz, 1.0..=30.0).text("pulsaciones por segundo"));
        }
        Action::Shift { layer, latch } => {
            ui.horizontal(|ui| {
                ui.label("Activa la");
                for l in 1..=3u8 {
                    if widgets::chip(ui, &format!("Capa {l}"), *layer == l, theme::ACCENT) {
                        *layer = l;
                    }
                }
            });
            ui.checkbox(
                latch,
                "Queda fija hasta volver a apretar (si no, solo mientras lo mantenés)",
            );
        }
        Action::Macro { .. } => {}
    }
    if is_macro {
        macro_editor(app, ui, p, i);
    }
    delete
}

/// Switching action type keeps the configured output when it makes sense.
fn convert(old: &Action, new: Action) -> Action {
    let out = match old {
        Action::Remap { out } | Action::Toggle { out } | Action::Turbo { out, .. } => Some(*out),
        _ => None,
    };
    match (new, out) {
        (Action::Remap { .. }, Some(out)) => Action::Remap { out },
        (Action::Toggle { .. }, Some(out)) => Action::Toggle { out },
        (Action::Turbo { hz, .. }, Some(out)) => Action::Turbo { out, hz },
        (
            Action::Macro {
                repeat,
                cancel_on_release,
                ..
            },
            Some(out),
        ) if !out.is_empty() => Action::Macro {
            steps: vec![
                Step { out, ms: 40 },
                Step {
                    out: Output::default(),
                    ms: 20,
                },
            ],
            repeat,
            cancel_on_release,
        },
        (new, _) => new,
    }
}

fn macro_editor(app: &mut App, ui: &mut Ui, p: usize, i: usize) {
    let recording_here = app.rec_target == Some((p, i));
    let recording_any = app.rec_target.is_some();
    let Action::Macro {
        steps,
        repeat,
        cancel_on_release,
    } = &mut app.config.profiles[p].bindings[i].action
    else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label("Repetir:");
        egui::ComboBox::from_id_salt(("repeat", i))
            .selected_text(repeat.label())
            .show_ui(ui, |ui| {
                for r in [
                    Repeat::Once,
                    Repeat::Times(3),
                    Repeat::WhileHeld,
                    Repeat::UntilPressedAgain,
                ] {
                    if ui
                        .selectable_label(std::mem::discriminant(repeat) == std::mem::discriminant(&r), r.label())
                        .clicked()
                    {
                        *repeat = r;
                    }
                }
            });
        if let Repeat::Times(n) = repeat {
            ui.add(egui::DragValue::new(n).range(1..=100).suffix(" veces"));
        }
    });
    ui.checkbox(cancel_on_release, "Cortar la macro al soltar el botón");

    ui.add_space(4.0);
    let total: u32 = steps.iter().map(|s| s.ms).sum();
    theme::section_title(ui, &format!("Pasos · {} ms en total", total));
    let mut action: Option<(usize, i32)> = None; // (step, -1 up / +1 down / 0 delete)
    for (si, step) in steps.iter_mut().enumerate() {
        let expanded = app.expanded_step == Some((i, si));
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{:>2}", si + 1)).monospace().color(theme::WEAK));
            let text = if step.out.is_empty() {
                "⏸  Espera".to_string()
            } else {
                step.out.describe()
            };
            let color = if step.out.is_empty() { theme::WEAK } else { theme::TEXT };
            if ui
                .add(egui::Button::new(RichText::new(text).color(color)).min_size(egui::vec2(170.0, 26.0)))
                .clicked()
            {
                app.expanded_step = if expanded { None } else { Some((i, si)) };
            }
            ui.add(egui::DragValue::new(&mut step.ms).range(1..=10000).suffix(" ms"));
            if ui.small_button("⬆").clicked() {
                action = Some((si, -1));
            }
            if ui.small_button("⬇").clicked() {
                action = Some((si, 1));
            }
            if ui.small_button("✖").clicked() {
                action = Some((si, 0));
            }
        });
        if expanded {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 28,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    widgets::output_editor(ui, &mut step.out);
                });
        }
    }
    if let Some((si, dir)) = action {
        match dir {
            0 => {
                steps.remove(si);
                app.expanded_step = None;
            }
            -1 if si > 0 => steps.swap(si, si - 1),
            1 if si + 1 < steps.len() => steps.swap(si, si + 1),
            _ => {}
        }
    }
    ui.horizontal(|ui| {
        if ui.button("➕ Botón").clicked() {
            steps.push(Step {
                out: Output::buttons(0x1000),
                ms: 40,
            });
            app.expanded_step = Some((i, steps.len() - 1));
        }
        if ui.button("➕ Espera").clicked() {
            steps.push(Step {
                out: Output::default(),
                ms: 50,
            });
        }
        if recording_here {
            let rec = app.recording.lock().unwrap();
            let n = rec.steps.len();
            drop(rec);
            if ui.button(RichText::new("⏹ Detener").color(theme::BAD)).clicked() {
                app.rec_stop.store(true, Ordering::Relaxed);
            }
            ui.label(RichText::new(format!("Grabando… {n} pasos")).color(theme::BAD));
        } else if ui
            .add_enabled(!recording_any, egui::Button::new("⏺ Grabar desde el control"))
            .clicked()
        {
            app.rec_stop = Arc::new(AtomicBool::new(false));
            let ctx = ui.ctx().clone();
            crate::xinput::record(app.recording.clone(), app.rec_stop.clone(), move || {
                ctx.request_repaint()
            });
            app.rec_target = Some((p, i));
        }
    });
    if recording_here {
        ui.label(
            RichText::new("Hacé la secuencia en el control. Se detiene sola tras 1,5 s sin tocar nada.")
                .small()
                .color(theme::WEAK),
        );
    }
}
