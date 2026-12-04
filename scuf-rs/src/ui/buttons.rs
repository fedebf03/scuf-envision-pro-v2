//! "Botones" page: the controller drawing to pick a button, and the editor of what it does.

use super::theme::{self, icons};
use super::{App, MacroRef, macro_edit, pad_art, photo, widgets};
use crate::config::{self, Action, Binding, Output, SavedMacro, Step, Trigger};
use crate::engine::Status;
use egui::{RichText, Ui};
use std::sync::atomic::Ordering;

/// Content width from which the photo and the editor go side by side.
const SIDE_BY_SIDE: f32 = 1000.0;

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    theme::page_header(
        ui,
        "Botones",
        "Tocá un botón en el dibujo para elegir qué hace. Todo se guarda solo.",
    );

    let sel = app.sel_device.clone();
    let device = sel.as_deref().map(|s| app.device_name(status, s));
    let fixed = sel.as_deref().and_then(|s| app.config.controller(s)).and_then(|c| c.profile);
    ui.horizontal(|ui| {
        ui.label(theme::icon(icons::PROFILE, 15.0).color(theme::WEAK));
        if let Some(name) = &device {
            ui.label(RichText::new(format!("Macros de {name}:")).color(theme::WEAK));
        }
        let current = app.config.profiles[app.edit_profile()].name.clone();
        let mut choice = None;
        egui::ComboBox::from_id_salt("profile")
            .selected_text(if sel.is_some() && fixed.is_none() { format!("Automático ({current})") } else { current })
            .show_ui(ui, |ui| {
                if sel.is_some() && ui.selectable_label(fixed.is_none(), "Automático (perfil general o del juego)").clicked() {
                    choice = Some(None);
                }
                for (i, p) in app.config.profiles.iter().enumerate() {
                    let on = if sel.is_some() { fixed == Some(i) } else { app.config.active_profile == i };
                    if ui.selectable_label(on, &p.name).clicked() {
                        choice = Some(Some(i));
                    }
                }
            });
        match (choice, &sel) {
            (Some(p), Some(s)) => app.config.controller_mut(s).profile = p,
            (Some(Some(p)), None) => app.config.active_profile = p,
            _ => {}
        }
        if let (Some(s), Some(name)) = (&sel, &device)
            && ui
                .button((theme::icon(icons::ADD, 13.0), " Perfil propio"))
                .on_hover_text("Copia el perfil actual como uno nuevo solo para este control, para que tenga sus propias macros")
                .clicked()
        {
            let mut p = app.config.profiles[app.edit_profile()].clone();
            p.name = config::unique_name(name, app.config.profiles.iter().map(|p| p.name.as_str()));
            p.games.clear();
            app.config.profiles.push(p);
            app.config.controller_mut(s).profile = Some(app.config.profiles.len() - 1);
        }
        ui.add_space(18.0);
        ui.label(theme::icon(icons::LAYERS, 15.0).color(theme::WEAK));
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
            RichText::new("En esta capa, los botones sin asignar usan lo de la Base. Se activa con una acción «Capa».")
                .small()
                .color(theme::WEAK),
        );
    }
    ui.add_space(12.0);

    let names: Vec<String> = app.config.buttons.iter().map(|b| b.name.clone()).collect();
    if app.sel_button >= names.len() {
        app.sel_button = 0;
    }
    let mut clicked = None;
    let name = names[app.sel_button].clone();
    if let Some(tex) = app.photo.clone()
        && ui.available_width() >= SIDE_BY_SIDE
    {
        // Photo on the left, editor on the right with its own scroll: the photo stays in view and the
        // page itself does not scroll.
        let avail = ui.available_width();
        let photo_w = avail * 0.58;
        let visible = (ui.clip_rect().bottom() - ui.cursor().top() - 4.0).max(320.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(photo_w);
                theme::card().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    let w = ui.available_width();
                    clicked = photo_art(app, ui, status, &tex, w);
                });
                ui.add_space(12.0);
                if let Some(n) = assignments(app, ui, status) {
                    clicked = Some(n);
                }
            });
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                egui::ScrollArea::vertical()
                    .id_salt("button_editor")
                    .max_height(visible)
                    .auto_shrink([false, true])
                    .show(ui, |ui| editor(app, ui, &name));
            });
        });
    } else if let Some(tex) = app.photo.clone() {
        // Narrow window: photo across the full width, editor below.
        theme::card().inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            let w = ui.available_width();
            clicked = photo_art(app, ui, status, &tex, w);
        });
        ui.add_space(14.0);
        editor(app, ui, &name);
    } else {
        let avail = ui.available_width();
        let art_w = (avail * 0.54).clamp(420.0, 640.0);
        let editor_w = avail - art_w - 18.0;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(art_w);
                theme::card().show(ui, |ui| {
                    let w = ui.available_width();
                    clicked = art(app, ui, status, w);
                });
            });
            ui.add_space(18.0);
            ui.vertical(|ui| {
                ui.set_width(editor_w);
                editor(app, ui, &name);
            });
        });
    }
    if let Some(name) = clicked
        && let Some(i) = names.iter().position(|n| n == name)
    {
        app.sel_button = i;
        app.expanded_step = None;
    }
}

struct Looks<'a> {
    app: &'a App,
    status: &'a Status,
}

impl Looks<'_> {
    fn profile(&self) -> &crate::config::Profile {
        &self.app.config.profiles[self.app.edit_profile()]
    }

    fn look(&self, name: &str) -> (bool, bool, bool) {
        let bit = self
            .app
            .config
            .buttons
            .iter()
            .find(|b| b.name == name)
            .map_or(0, |b| b.bit);
        let selected = self
            .app
            .config
            .buttons
            .get(self.app.sel_button)
            .is_some_and(|b| b.name == name);
        let assigned = self
            .profile()
            .bindings
            .iter()
            .any(|b| b.button == name && b.layer == self.app.sel_layer);
        (self.status.extra & bit != 0, selected, assigned)
    }

    /// First action bound to `name` on the layer being edited.
    fn action(&self, name: &str) -> Option<&Action> {
        self.profile()
            .bindings
            .iter()
            .find(|b| b.button == name && b.layer == self.app.sel_layer)
            .map(|b| &b.action)
    }

    fn summary(&self, name: &str) -> String {
        self.profile()
            .bindings
            .iter()
            .find(|b| b.button == name && b.layer == self.app.sel_layer)
            .map(|b| b.action.summary())
            .unwrap_or_else(|| "Sin asignar".into())
    }
}

/// Extra buttons grouped as on the controller, for the assignments panel.
const GROUPS: [(&str, &[&str]); 3] = [
    ("Paletas", &["P1", "P2", "P3", "P4"]),
    ("Laterales", &["S1", "S2"]),
    ("Teclas G", &["G1", "G2", "G3", "G4", "G5"]),
];

/// Under the photo: every extra button with what it does on the layer being edited. Clicking a row
/// selects that button in the editor.
fn assignments(app: &App, ui: &mut Ui, status: &Status) -> Option<&'static str> {
    let looks = Looks { app, status };
    let profile = looks.profile();
    let layer = app.sel_layer;
    let count = |name: &str| profile.bindings.iter().filter(|b| b.button == name && b.layer == layer).count();
    let all: Vec<&'static str> = GROUPS.iter().flat_map(|(_, names)| names.iter().copied()).collect();
    let used = all.iter().filter(|n| count(n) > 0).count();
    let mut clicked = None;
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            theme::section_title(ui, "Asignaciones");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let layer_name = if layer == 0 { "capa base".to_string() } else { format!("capa {layer}") };
                ui.label(RichText::new(format!("{used} de {} · {layer_name}", all.len())).small().color(theme::WEAK));
            });
        });
        ui.add_space(2.0);
        ui.columns(2, |cols| {
            for (g, (title, names)) in GROUPS.iter().enumerate() {
                let ui = &mut cols[if g < 2 { 0 } else { 1 }];
                if g == 1 {
                    ui.add_space(6.0);
                }
                ui.label(RichText::new(*title).small().color(theme::WEAK));
                for name in names.iter() {
                    if assignment_row(ui, &looks, name, count(name)) {
                        clicked = Some(*name);
                    }
                }
            }
        });
    });
    clicked
}

/// One row of the assignments panel: name chip, action icon and summary. True when clicked.
fn assignment_row(ui: &mut Ui, looks: &Looks, name: &str, bindings: usize) -> bool {
    let (pressed, selected, assigned) = looks.look(name);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 30.0), egui::Sense::click());
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, 7.0, theme::ACCENT_DIM);
    } else if resp.hovered() {
        p.rect_filled(rect, 7.0, theme::CARD_HOVER);
    }
    // Name chip: solid when held on the controller, outlined when assigned, faint when free.
    let chip = egui::Rect::from_min_size(rect.left_center() + egui::vec2(6.0, -10.0), egui::vec2(30.0, 20.0));
    let (fill, stroke, text) = if pressed {
        (theme::ACCENT, theme::ACCENT, theme::BG)
    } else if assigned {
        (theme::ACCENT.gamma_multiply(0.15), theme::ACCENT.gamma_multiply(0.8), theme::TEXT)
    } else {
        (theme::BG.gamma_multiply(0.5), theme::BORDER, theme::WEAK)
    };
    p.rect(chip, 6.0, fill, egui::Stroke::new(1.0, stroke), egui::StrokeKind::Inside);
    p.text(chip.center(), egui::Align2::CENTER_CENTER, name, theme::bold_font(12.0), text);
    let x = chip.right() + 10.0;
    match looks.action(name) {
        Some(action) => {
            p.text(egui::pos2(x + 7.0, rect.center().y), egui::Align2::CENTER_CENTER, action_icon(action), theme::icon_font(13.0), theme::ACCENT);
            let extra = if bindings > 1 { format!("  +{}", bindings - 1) } else { String::new() };
            let clip = egui::Rect::from_min_max(egui::pos2(x + 18.0, rect.top()), egui::pos2(rect.right() - 6.0, rect.bottom()));
            ui.painter_at(clip).text(
                egui::pos2(x + 20.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{}{extra}", action.summary()),
                egui::FontId::proportional(13.0),
                theme::TEXT,
            );
        }
        None => {
            p.text(egui::pos2(x, rect.center().y), egui::Align2::LEFT_CENTER, "Sin asignar", egui::FontId::proportional(13.0), theme::WEAK.gamma_multiply(0.8));
        }
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.on_hover_text(looks.summary(name)).clicked()
}

fn photo_art(app: &App, ui: &mut Ui, status: &Status, tex: &egui::TextureHandle, width: f32) -> Option<&'static str> {
    let looks = Looks { app, status };
    let (rect, at) = photo::draw(ui, tex, width);
    // Smaller markers on a smaller photo so P1/P2 and P3/P4 never overlap.
    let r = (width * 0.016).clamp(11.0, 18.0);
    let mut clicked = None;
    for (name, pos) in photo::BACK.iter().chain(photo::GKEYS.iter()) {
        let (pressed, selected, assigned) = looks.look(name);
        let look = photo::Look {
            pressed,
            selected,
            assigned,
            badge: looks.action(name).map(action_icon),
        };
        if photo::hotspot(ui, at(*pos), r, name, look, &looks.summary(name)) {
            clicked = Some(*name);
        }
    }
    let p = ui.painter();
    let small = egui::FontId::proportional(11.5);
    p.text(
        at([640.0, 1080.0]),
        egui::Align2::CENTER_CENTER,
        "FRENTE",
        small.clone(),
        theme::WEAK,
    );
    p.text(
        at([2100.0, 1080.0]),
        egui::Align2::CENTER_CENTER,
        "ATRÁS",
        small,
        theme::WEAK,
    );
    let _ = rect;
    clicked
}

fn art(app: &App, ui: &mut Ui, status: &Status, width: f32) -> Option<&'static str> {
    let looks = Looks { app, status };
    let look = |name: &str| {
        let (pressed, selected, assigned) = looks.look(name);
        pad_art::Look {
            pressed,
            selected,
            assigned,
        }
    };
    let summary = |name: &str| looks.summary(name);
    let a = pad_art::back_view(ui, width, look, summary);
    ui.add_space(6.0);
    let g = pad_art::g_strip(ui, width, look);
    a.or(g)
}

fn editor(app: &mut App, ui: &mut Ui, name: &str) {
    let p = app.edit_profile();
    let layer = app.sel_layer;
    let indices: Vec<usize> = app.config.profiles[p]
        .bindings
        .iter()
        .enumerate()
        .filter(|(_, b)| b.button == name && b.layer == layer)
        .map(|(i, _)| i)
        .collect();
    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(theme::bold(name, 30.0).color(theme::ACCENT));
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(if layer == 0 {
                        "Capa base".into()
                    } else {
                        format!("Capa {layer}")
                    })
                    .color(theme::WEAK),
                );
            });
        });
        if indices.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("Este botón no hace nada todavía.").color(theme::WEAK));
        }
        let mut remove = None;
        for &i in &indices {
            ui.add_space(8.0);
            egui::Frame::new()
                .fill(theme::PANEL)
                .stroke(egui::Stroke::new(1.0, theme::BORDER))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(egui::Margin::same(14))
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
            app.preview = None;
            if let Some(MacroRef::Binding(rp, rb)) = app.rec_target
                && rp == p
                && rb >= i
            {
                app.rec_stop.store(true, Ordering::Relaxed);
                app.rec_target = None;
            }
        }
        ui.add_space(10.0);
        if theme::icon_button(ui, icons::ADD, "Agregar acción").clicked() {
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

pub(super) fn action_icon(a: &Action) -> &'static str {
    match a {
        Action::Remap { .. } => icons::SWITCH,
        Action::Macro { .. } => icons::PLAY,
        Action::Turbo { .. } => icons::BOLT,
        Action::Toggle { .. } => icons::CHECK,
        Action::Shift { .. } => icons::LAYERS,
        Action::Key { .. } => "\u{E765}",
        Action::Mouse { .. } => icons::MOUSE,
    }
}

fn trigger_help(t: &Trigger) -> &'static str {
    match t {
        Trigger::Press => "Empieza apenas lo apretás.",
        Trigger::Release => "Se dispara cuando lo soltás.",
        Trigger::Tap => "Solo si lo soltás rápido (sirve junto con pulsación larga).",
        Trigger::LongPress { .. } => "Se dispara si lo mantenés apretado este tiempo.",
        Trigger::DoubleTap { .. } => "Dos toques seguidos dentro de este tiempo.",
    }
}

/// Returns true if the binding should be deleted.
fn binding_editor(app: &mut App, ui: &mut Ui, p: usize, i: usize) -> bool {
    let mut delete = false;
    let binding = &mut app.config.profiles[p].bindings[i];
    ui.horizontal(|ui| {
        ui.label(theme::icon(icons::CLOCK, 15.0).color(theme::WEAK));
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
        if let Trigger::LongPress { ms } | Trigger::DoubleTap { ms } = &mut binding.trigger {
            ui.add(egui::DragValue::new(ms).range(100..=2000).suffix(" ms"));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(theme::icon(icons::DELETE, 14.0))
                .on_hover_text("Eliminar esta acción")
                .clicked()
            {
                delete = true;
            }
        });
    });
    ui.label(RichText::new(trigger_help(&binding.trigger)).small().color(theme::WEAK));
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for def in Action::defaults() {
            let selected = std::mem::discriminant(&def) == std::mem::discriminant(&binding.action);
            if widgets::chip_icon(ui, action_icon(&def), def.label(), selected) && !selected {
                binding.action = convert(&binding.action, def);
            }
        }
    });
    ui.add_space(6.0);
    let is_macro = matches!(binding.action, Action::Macro { .. });
    match &mut binding.action {
        Action::Remap { out } => {
            ui.label(
                RichText::new("Mientras lo mantenés, el control aprieta:")
                    .small()
                    .color(theme::WEAK),
            );
            widgets::output_editor(ui, out);
        }
        Action::Toggle { out } => {
            ui.label(
                RichText::new("Un toque lo deja apretado, otro toque lo suelta:")
                    .small()
                    .color(theme::WEAK),
            );
            widgets::output_editor(ui, out);
        }
        Action::Turbo { out, hz } => {
            ui.label(
                RichText::new("Mientras lo mantenés, repite rápido:")
                    .small()
                    .color(theme::WEAK),
            );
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
        Action::Key { vk, ctrl, shift, alt } => {
            ui.label(
                RichText::new("Mientras lo mantenés, la PC recibe esta tecla o clic:")
                    .small()
                    .color(theme::WEAK),
            );
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("key", i))
                    .selected_text(config::key_name(*vk))
                    .height(320.0)
                    .show_ui(ui, |ui| {
                        for (code, name) in config::KEYS {
                            ui.selectable_value(vk, *code, *name);
                        }
                    });
                ui.checkbox(ctrl, "Ctrl");
                ui.checkbox(shift, "Shift");
                ui.checkbox(alt, "Alt");
            });
            ui.label(RichText::new("Ideal para push-to-talk, multimedia o atajos. En juegos protegidos se desactiva junto con todo lo demás.").small().color(theme::WEAK));
        }
        Action::Mouse { speed } => {
            ui.label(
                RichText::new(
                    "Un toque convierte este control en mouse, otro toque lo vuelve a la normalidad. Stick \
                     izquierdo: puntero (más rápido cuanto más lo empujás, y acelera si lo dejás al borde). \
                     L2: clic izquierdo. R2: clic derecho. Stick derecho: scroll.",
                )
                .small()
                .color(theme::WEAK),
            );
            ui.add(egui::Slider::new(speed, 1..=100).text("velocidad del puntero"));
            ui.label(
                RichText::new("El juego sigue recibiendo los sticks y gatillos: usalo en el escritorio o en menús.")
                    .small()
                    .color(theme::WEAK),
            );
        }
        Action::Macro { .. } => {}
    }
    if is_macro {
        library_row(app, ui, p, i);
        ui.add_space(4.0);
        macro_edit::show(app, ui, MacroRef::Binding(p, i));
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
                Step {
                    out,
                    ms: 40,
                    ..Default::default()
                },
                Step {
                    out: Output::default(),
                    ms: 20,
                    ..Default::default()
                },
            ],
            repeat,
            cancel_on_release,
        },
        (new, _) => new,
    }
}

/// Load a library macro into this binding, or save this binding's macro to the library.
fn library_row(app: &mut App, ui: &mut Ui, p: usize, i: usize) {
    ui.horizontal_wrapped(|ui| {
        ui.label(theme::icon(icons::FOLDER, 14.0).color(theme::WEAK));
        let mut load = None;
        egui::ComboBox::from_id_salt(("load_macro", i))
            .selected_text("Cargar de la biblioteca…")
            .show_ui(ui, |ui| {
                if app.config.library.is_empty() {
                    ui.label(RichText::new("La biblioteca está vacía").color(theme::WEAK));
                }
                for (k, m) in app.config.library.iter().enumerate() {
                    if ui.selectable_label(false, &m.name).clicked() {
                        load = Some(k);
                    }
                }
            });
        if let Some(k) = load {
            let saved = app.config.library[k].clone();
            app.config.profiles[p].bindings[i].action = saved.to_action();
            app.expanded_step = None;
            app.toast(icons::CHECK, theme::OK, format!("Cargada «{}»", saved.name));
        }
        if theme::icon_button(ui, icons::SAVE, "Guardar en biblioteca").clicked()
            && let Action::Macro {
                steps,
                repeat,
                cancel_on_release,
            } = &app.config.profiles[p].bindings[i].action
        {
            let base = format!(
                "{} · {}",
                app.config.profiles[p].bindings[i].button, app.config.profiles[p].name
            );
            let name = config::unique_name(&base, app.config.library.iter().map(|m| m.name.as_str()));
            let saved = SavedMacro {
                name: name.clone(),
                steps: steps.clone(),
                repeat: *repeat,
                cancel_on_release: *cancel_on_release,
            };
            app.config.library.push(saved);
            app.toast(
                icons::SAVE,
                theme::ACCENT,
                format!("Guardada en la biblioteca como «{name}»"),
            );
        }
    });
}
