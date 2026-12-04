//! Macro editor shared by button bindings and the library: repeat options, timeline, step editor,
//! preview and recording.

use super::theme::{self, icons};
use super::{App, MacroRef, timeline, widgets};
use crate::config::{Action, Config, Output, Repeat, Step};
use egui::{RichText, Ui};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// Mutable access to the macro behind `r`: (steps, repeat, cancel on release).
pub fn parts(config: &mut Config, r: MacroRef) -> Option<(&mut Vec<Step>, &mut Repeat, &mut bool)> {
    match r {
        MacroRef::Binding(p, b) => match &mut config.profiles.get_mut(p)?.bindings.get_mut(b)?.action {
            Action::Macro {
                steps,
                repeat,
                cancel_on_release,
            } => Some((steps, repeat, cancel_on_release)),
            _ => None,
        },
        MacroRef::Library(i) => config
            .library
            .get_mut(i)
            .map(|m| (&mut m.steps, &mut m.repeat, &mut m.cancel_on_release)),
    }
}

pub fn show(app: &mut App, ui: &mut Ui, target: MacroRef) {
    let recording_here = app.rec_target == Some(target);
    let recording_any = app.rec_target.is_some();
    let live_steps = recording_here.then(|| app.recording.lock().unwrap().steps.clone());
    let preview = app.preview.filter(|(r, _)| *r == target).map(|(_, t)| t);
    let id = ui.scope_id().with(("macro", format!("{target:?}")));
    let buttons: Vec<(String, u16)> = app.config.buttons.iter().map(|b| (b.name.clone(), b.bit)).collect();
    let connected = app.engine.status().link == crate::engine::Link::Connected;
    let Some((steps, repeat, cancel_on_release)) = parts(&mut app.config, target) else {
        return;
    };

    ui.horizontal(|ui| {
        ui.label(theme::icon(icons::REPEAT, 15.0).color(theme::WEAK));
        egui::ComboBox::from_id_salt(id.with("repeat"))
            .selected_text(repeat.label())
            .show_ui(ui, |ui| {
                for r in [
                    Repeat::Once,
                    Repeat::Times(3),
                    Repeat::WhileHeld,
                    Repeat::UntilPressedAgain,
                    Repeat::WhileButton(buttons.iter().find(|(n, _)| n == "S1").map_or(0x40, |(_, b)| *b)),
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
    if let Repeat::WhileButton(bit) = repeat {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Mientras esté apretado:").color(theme::WEAK));
            for (name, b) in &buttons {
                if widgets::chip(ui, name, *bit == *b, theme::ACCENT) {
                    *bit = *b;
                }
            }
        });
    }
    ui.checkbox(cancel_on_release, "Cortar la macro al soltar el botón");
    ui.add_space(6.0);

    let total: u32 = steps.iter().map(|s| s.ms).sum();
    let playhead = preview.and_then(|t| {
        let ms = t.elapsed().as_millis() as u32;
        (ms < total).then_some(ms)
    });
    if preview.is_some() && playhead.is_none() {
        app.preview = None;
    }
    if playhead.is_some() {
        ui.ctx().request_repaint();
    }
    let mut selected = app.expanded_step.filter(|(r, _)| *r == target).map(|(_, s)| s);
    if let Some(mut live) = live_steps {
        timeline::show(ui, &mut live, &mut None, &mut app.timeline, None, false);
    } else {
        timeline::show(ui, steps, &mut selected, &mut app.timeline, playhead, true);
    }
    ui.label(
        RichText::new("Tocá un bloque para editarlo · arrastrá su borde derecho para cambiar la duración · arrastralo para reordenar")
            .small()
            .color(theme::WEAK),
    );

    if let Some(si) = selected.filter(|s| *s < steps.len()) {
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(theme::CARD)
            .stroke(egui::Stroke::new(1.0, theme::BORDER))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let mut remove = false;
                let mut duplicate = false;
                ui.horizontal(|ui| {
                    ui.label(theme::bold(format!("Paso {}", si + 1), 15.0));
                    ui.add(egui::DragValue::new(&mut steps[si].ms).range(1..=10000).suffix(" ms"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button(theme::icon(icons::DELETE, 14.0))
                            .on_hover_text("Eliminar paso")
                            .clicked()
                        {
                            remove = true;
                        }
                        if ui
                            .button(theme::icon(icons::COPY, 14.0))
                            .on_hover_text("Duplicar paso")
                            .clicked()
                        {
                            duplicate = true;
                        }
                    });
                });
                widgets::output_editor(ui, &mut steps[si].out);
                ui.add_space(4.0);
                ui.checkbox(
                    &mut steps[si].ramp,
                    "Transición suave: sticks y gatillos se mueven gradualmente desde el paso anterior",
                );
                ui.checkbox(
                    &mut steps[si].until_release,
                    "Mantener este paso mientras el botón siga apretado",
                );
                if duplicate {
                    let copy = steps[si].clone();
                    steps.insert(si + 1, copy);
                    selected = Some(si + 1);
                }
                if remove {
                    steps.remove(si);
                    selected = None;
                }
            });
    }

    ui.add_space(6.0);
    let mut start_recording = false;
    ui.horizontal_wrapped(|ui| {
        if theme::icon_button(ui, icons::ADD, "Botón").clicked() {
            steps.push(Step {
                out: Output::buttons(0x1000),
                ms: 40,
                ..Default::default()
            });
            selected = Some(steps.len() - 1);
        }
        if theme::icon_button(ui, icons::PAUSE, "Espera").clicked() {
            steps.push(Step {
                out: Output::default(),
                ms: 50,
                ..Default::default()
            });
        }
        if ui
            .add_enabled(
                !steps.is_empty() && !recording_here,
                egui::Button::new((theme::icon(icons::PLAY, 14.0), RichText::new("Probar"))),
            )
            .on_hover_text("Muestra la secuencia en la línea de tiempo (no la envía al control)")
            .clicked()
        {
            app.preview = Some((target, Instant::now()));
        }
        if ui
            .add_enabled(
                connected && !steps.is_empty() && !recording_here,
                egui::Button::new((theme::icon(icons::GAME, 14.0), RichText::new("Probar en el control"))),
            )
            .on_hover_text("La ejecuta una vez de verdad (mirala en el Monitor). Requiere el control conectado.")
            .clicked()
        {
            app.engine
                .send(crate::engine::Cmd::Test(app.sel_device.clone(), steps.clone()));
            app.preview = Some((target, Instant::now()));
        }
        if recording_here {
            if ui
                .button((
                    theme::icon(icons::STOP, 14.0).color(theme::BAD),
                    RichText::new("Detener").color(theme::BAD),
                ))
                .clicked()
            {
                app.rec_stop.store(true, Ordering::Relaxed);
            }
        } else if ui
            .add_enabled(
                !recording_any,
                egui::Button::new((
                    theme::icon(icons::RECORD, 14.0).color(theme::BAD),
                    RichText::new("Grabar desde el control"),
                )),
            )
            .clicked()
        {
            start_recording = true;
        }
    });
    app.expanded_step = selected.map(|s| (target, s));
    if start_recording {
        app.rec_stop = Arc::new(AtomicBool::new(false));
        let ctx = ui.ctx().clone();
        crate::xinput::record(app.recording.clone(), app.rec_stop.clone(), move || {
            ctx.request_repaint()
        });
        app.rec_target = Some(target);
    }
    if recording_here {
        ui.label(
            RichText::new("● Grabando: hacé la secuencia en el control. Se detiene sola tras 1,5 s sin tocar nada.")
                .small()
                .color(theme::BAD),
        );
    }
}
