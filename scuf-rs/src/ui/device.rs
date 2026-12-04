//! "Control" page: controller info and hardware settings (light bar, rumble, sticks, triggers, power).
//! Every section starts as "sin modificar" and only writes to the controller once enabled.

use super::theme::{self, icons};
use super::{App, widgets};
use crate::config::{CURVES, DeviceSettings, LIGHT_MODES, LightMode};
use crate::engine::{DeviceInfo, Link, Status};
use egui::{RichText, Ui};

const FACTORY_STICK_DZ: [u8; 2] = [5, 5];
const FACTORY_TRIGGER_DZ: [u8; 2] = [2, 2];
const FACTORY_CURVE: u8 = 2;
const SWATCHES: [[u8; 3]; 8] = [
    [34, 211, 238],
    [59, 130, 246],
    [168, 85, 247],
    [236, 72, 153],
    [239, 68, 68],
    [249, 115, 22],
    [234, 179, 8],
    [34, 197, 94],
];

fn header(ui: &mut Ui, icon: &str, title: &str, custom: &mut bool) -> bool {
    let before = *custom;
    ui.horizontal(|ui| {
        ui.label(theme::icon(icon, 18.0).color(theme::ACCENT));
        ui.label(theme::bold(title, 17.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::toggle(ui, custom);
            ui.label(RichText::new(if *custom { "Personalizado" } else { "Sin modificar" }).color(theme::WEAK));
        });
    });
    *custom != before
}

fn current(ui: &mut Ui, text: String) {
    ui.label(
        RichText::new(format!("Valor actual del control: {text}"))
            .small()
            .color(theme::WEAK),
    );
}

fn curve_name(v: u32) -> String {
    CURVES
        .iter()
        .find(|(id, _)| *id as u32 == v)
        .map(|(_, n)| n.to_string())
        .unwrap_or(if v == 0 { "Personalizada".into() } else { format!("{v}") })
}

fn pct_slider(ui: &mut Ui, v: &mut u8, label: &str) {
    ui.add(egui::Slider::new(v, 0..=100).suffix(" %").text(label));
}

/// Color picker plus the quick swatches.
fn color_row(ui: &mut Ui, color: &mut [u8; 3]) {
    ui.horizontal(|ui| {
        ui.color_edit_button_srgb(color);
        for s in SWATCHES {
            let c = egui::Color32::from_rgb(s[0], s[1], s[2]);
            let (r, resp) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::click());
            ui.painter().circle_filled(r.center(), 11.0, c);
            if *color == s {
                ui.painter().circle_stroke(r.center(), 12.5, egui::Stroke::new(2.0, theme::TEXT));
            }
            if resp.clicked() {
                *color = s;
            }
        }
    });
}

fn get(info: Option<&DeviceInfo>, prop: u8) -> Option<u32> {
    info.and_then(|i| i.prop(prop))
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    theme::page_header(ui, "Control", "Información y ajustes de hardware del SCUF.");
    let info = status.device.as_ref();
    let connected = status.link == Link::Connected;

    theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            for (icon, label, value) in [
                (
                    icons::INFO,
                    "Firmware",
                    info.and_then(|i| i.firmware.clone()).unwrap_or_else(|| "—".into()),
                ),
                (
                    icons::BATTERY,
                    "Batería",
                    info.and_then(|i| i.battery).map_or("—".into(), |b| format!("{b} %")),
                ),
                (
                    icons::GAME,
                    "Conexión",
                    if connected {
                        "Cable USB".into()
                    } else {
                        "Sin conexión".into()
                    },
                ),
            ] {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(theme::icon(icon, 15.0).color(theme::ACCENT));
                        ui.label(RichText::new(label).color(theme::WEAK));
                    });
                    ui.label(theme::bold(value, 20.0));
                });
                ui.add_space(40.0);
            }
        });
        if !connected {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Los ajustes se aplican cuando el control está conectado y las macros activas.")
                    .color(theme::WARN),
            );
        }
    });
    ui.add_space(12.0);

    // Per-controller settings (shared defaults when no controller is connected).
    let serial = app.sel_device.clone();
    if let Some(serial) = &serial {
        let fallback_name = app.device_name(status, serial);
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let profiles: Vec<String> = app.config.profiles.iter().map(|p| p.name.clone()).collect();
            let new_entry = app.config.controller(serial).is_none();
            let c = app.config.controller_mut(serial);
            if new_entry {
                c.name = fallback_name;
            }
            ui.horizontal(|ui| {
                ui.label(theme::icon(icons::GAME, 16.0).color(theme::ACCENT));
                ui.label(RichText::new("Nombre").color(theme::WEAK));
                ui.add(egui::TextEdit::singleline(&mut c.name).desired_width(180.0));
                ui.add_space(20.0);
                ui.label(RichText::new("Perfil de este control").color(theme::WEAK));
                let current = c
                    .profile
                    .and_then(|i| profiles.get(i).cloned())
                    .unwrap_or_else(|| "Automático / predeterminado".into());
                egui::ComboBox::from_id_salt("ctl_profile")
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut c.profile, None, "Automático / predeterminado");
                        for (i, name) in profiles.iter().enumerate() {
                            ui.selectable_value(&mut c.profile, Some(i), name);
                        }
                    });
            });
            ui.label(RichText::new(format!("Serie {serial}")).small().color(theme::WEAK));
        });
        ui.add_space(12.0);
    }
    let app_drift = (&mut app.drift, &mut app.drift_result);
    let d: &mut DeviceSettings = match &serial {
        Some(s) => &mut app.config.controller_mut(s).settings,
        None => &mut app.config.device,
    };
    ui.columns(2, |cols| {
        // Left column: light, rumble, power.
        let ui = &mut cols[0];
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut custom = d.color.is_some() || d.brightness.is_some();
            if header(ui, icons::LIGHT, "Iluminación", &mut custom) {
                if custom {
                    d.color = Some(SWATCHES[0]);
                    let b = get(info, 0x02).map_or(100, |raw| (raw * 100 / 660).min(100) as u8);
                    d.brightness = Some(b);
                } else {
                    d.color = None;
                    d.brightness = None;
                    d.light_mode = None;
                    d.color2 = None;
                    d.light_speed = None;
                }
            }
            if let (Some(color), Some(bright)) = (d.color.as_mut(), d.brightness.as_mut()) {
                let mode = d.light_mode.unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    for (m, label) in LIGHT_MODES {
                        if widgets::chip(ui, label, mode == m, theme::ACCENT) {
                            d.light_mode = Some(m);
                        }
                    }
                });
                ui.add_space(4.0);
                let mode = d.light_mode.unwrap_or_default();
                match mode {
                    LightMode::Rainbow | LightMode::Battery => {}
                    LightMode::Shift | LightMode::Reactive => {
                        color_row(ui, color);
                        ui.label(
                            RichText::new(if mode == LightMode::Shift { "y" } else { "destello al apretar una paleta o tecla G" })
                                .small()
                                .color(theme::WEAK),
                        );
                        color_row(ui, d.color2.get_or_insert([255, 255, 255]));
                    }
                    _ => color_row(ui, color),
                }
                if !matches!(mode, LightMode::Static | LightMode::Battery) {
                    let speed = d.light_speed.get_or_insert(50);
                    ui.add(egui::Slider::new(speed, 1..=100).text("velocidad"));
                }
                if mode == LightMode::Battery {
                    ui.label(RichText::new("Verde con carga completa, amarillo a la mitad y rojo cuando se agota.").small().color(theme::WEAK));
                }
                pct_slider(ui, bright, "brillo");
                ui.label(
                    RichText::new("El color se mantiene mientras el programa está conectado; sin él, el control vuelve a su arcoíris.")
                        .small()
                        .color(theme::WEAK),
                );
            } else {
                current(ui, get(info, 0x02).map_or("—".into(), |raw| format!("brillo {} %", (raw * 100 / 660).min(100))));
            }
            if get(info, 0x0b).is_some_and(|v| v != 0) {
                ui.label(
                    RichText::new("El modo eco está activo y apaga la tira (se activa con G5). Desactivalo en Energía.")
                        .small()
                        .color(theme::WARN),
                );
            }
        });
        ui.add_space(12.0);
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut custom = d.rumble.is_some();
            if header(ui, icons::VIBRATE, "Vibración", &mut custom) {
                d.rumble = custom.then_some([100, 100]);
            }
            if let Some([l, r]) = d.rumble.as_mut() {
                pct_slider(ui, l, "motor izquierdo");
                pct_slider(ui, r, "motor derecho");
            } else {
                current(ui, "100 % en ambos motores".into());
            }
        });
        ui.add_space(12.0);
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut custom = d.eco.is_some() || d.auto_off_min.is_some();
            if header(ui, icons::POWER, "Energía", &mut custom) {
                if custom {
                    d.eco = Some(get(info, 0x0b).unwrap_or(0) != 0);
                    let on = get(info, 0x0d).unwrap_or(1) != 0;
                    d.auto_off_min = Some(if on { get(info, 0x0e).map_or(10, |ms| ms / 60_000) } else { 0 });
                } else {
                    d.eco = None;
                    d.auto_off_min = None;
                }
            }
            if let (Some(eco), Some(mins)) = (d.eco.as_mut(), d.auto_off_min.as_mut()) {
                ui.horizontal(|ui| {
                    widgets::toggle(ui, eco);
                    ui.label("Modo Eco (apaga vibración y luces para ahorrar batería)");
                });
                ui.add(egui::Slider::new(mins, 0..=60).suffix(" min").text("apagado automático (0 = nunca)"));
            } else {
                let eco = get(info, 0x0b).map_or("—".into(), |v| if v != 0 { "Eco activado" } else { "Eco desactivado" }.to_string());
                let off = match (get(info, 0x0d), get(info, 0x0e)) {
                    (Some(0), _) => "sin apagado automático".to_string(),
                    (_, Some(ms)) => format!("se apaga a los {} min", ms / 60_000),
                    _ => "—".into(),
                };
                current(ui, format!("{eco}, {off}"));
            }
        });

        // Right column: sticks and triggers.
        let ui = &mut cols[1];
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut custom = d.stick_curve.is_some() || d.stick_deadzone.is_some();
            if header(ui, icons::GAME, "Sticks", &mut custom) {
                if custom {
                    let c = |p| get(info, p).map_or(FACTORY_CURVE, |v| v.clamp(1, 4) as u8);
                    d.stick_curve = Some([c(0x80), c(0x81)]);
                    let v = |p, def: u8| get(info, p).map_or(def, |v| v.min(100) as u8);
                    d.stick_deadzone = Some([[v(0x7c, 5), v(0xdd, 5)], [v(0x7d, 5), v(0xde, 5)]]);
                } else {
                    d.stick_curve = None;
                    d.stick_deadzone = None;
                }
            }
            if let (Some(curves), Some(dz)) = (d.stick_curve.as_mut(), d.stick_deadzone.as_mut()) {
                let pad = live_pad(ui);
                let axes = |lx: i16, ly: i16| (lx as f32 / 32767.0, ly as f32 / 32767.0);
                for (i, side) in ["Stick izquierdo", "Stick derecho"].iter().enumerate() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(*side).strong());
                    ui.horizontal_wrapped(|ui| {
                        for (id, name) in CURVES {
                            if widgets::chip(ui, name, curves[i] == id, theme::ACCENT) {
                                curves[i] = id;
                            }
                        }
                    });
                    ui.horizontal_top(|ui| {
                        let pos = pad.as_ref().map(|p| if i == 0 { axes(p.lx, p.ly) } else { axes(p.rx, p.ry) });
                        stick_viz(ui, dz[i][0], dz[i][1], pos);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            ui.label(RichText::new("Zona muerta").small().color(theme::WEAK));
                            fitted_sliders(ui, &mut dz[i], ["interior", "exterior"]);
                        });
                    });
                }
                live_caption(ui, pad.is_some());
                ui.add_space(4.0);
                if theme::icon_button(ui, icons::SYNC, "Valores de fábrica").clicked() {
                    *curves = [FACTORY_CURVE; 2];
                    *dz = [FACTORY_STICK_DZ; 2];
                }
                drift_test(app_drift, ui, dz);
                ui.label(
                    RichText::new("SCUF recomienda no bajar la zona muerta interior de 2 % para evitar drift.")
                        .small()
                        .color(theme::WEAK),
                );
            } else {
                let c = |p| get(info, p).map_or("—".into(), curve_name);
                let v = |p| get(info, p).map_or("—".into(), |x| format!("{x} %"));
                current(
                    ui,
                    format!(
                        "izq. {} ({}/{}), der. {} ({}/{})",
                        c(0x80),
                        v(0x7c),
                        v(0xdd),
                        c(0x81),
                        v(0x7d),
                        v(0xde)
                    ),
                );
            }
        });
        ui.add_space(12.0);
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut custom = d.trigger_deadzone.is_some();
            if header(ui, icons::BOLT, "Gatillos", &mut custom) {
                d.trigger_deadzone = custom.then(|| {
                    let v = |p, def: u8| get(info, p).map_or(def, |v| v.min(100) as u8);
                    [[v(0x7a, 2), v(0xdb, 2)], [v(0x7b, 2), v(0xdc, 2)]]
                });
            }
            if let Some(dz) = d.trigger_deadzone.as_mut() {
                let pad = live_pad(ui);
                for (i, side) in ["Gatillo izquierdo (LT)", "Gatillo derecho (RT)"].iter().enumerate() {
                    ui.add_space(4.0);
                    ui.label(RichText::new(*side).strong());
                    let v = pad.as_ref().map(|p| (if i == 0 { p.lt } else { p.rt }) as f32 / 255.0);
                    trigger_viz(ui, dz[i][0], dz[i][1], v);
                    fitted_sliders(ui, &mut dz[i], ["zona muerta inicial", "zona muerta final"]);
                }
                live_caption(ui, pad.is_some());
                if theme::icon_button(ui, icons::SYNC, "Valores de fábrica").clicked() {
                    *dz = [FACTORY_TRIGGER_DZ; 2];
                }
            } else {
                let v = |p| get(info, p).map_or("—".into(), |x| format!("{x} %"));
                current(ui, format!("LT {}/{}, RT {}/{}", v(0x7a), v(0xdb), v(0x7b), v(0xdc)));
            }
        });
    });
}

/// Live sticks and triggers for the deadzone diagrams, as the game receives them (after the
/// controller's own deadzones). Only with a single controller on XInput, so the dot is never another
/// controller's; asks for ~30 fps repaints instead of redrawing every frame.
fn live_pad(ui: &Ui) -> Option<crate::xinput::PadState> {
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    crate::xinput::read_single()
}

/// The two deadzone sliders of a stick or trigger, sized to the space left so the row never overflows
/// the half-width card.
fn fitted_sliders(ui: &mut Ui, dz: &mut [u8; 2], labels: [&str; 2]) {
    let label_w = if labels[0].len() > 10 { 150.0 } else { 70.0 };
    ui.spacing_mut().slider_width = (ui.available_width() - 70.0 - label_w).clamp(60.0, 220.0);
    for (v, label) in dz.iter_mut().zip(labels) {
        pct_slider(ui, v, label);
    }
}

/// Caption under the diagrams: what the dot means, or why it is missing.
fn live_caption(ui: &mut Ui, pad: bool) {
    let text = if pad {
        "Rojo: zona muerta (no llega al juego). Verde: zona activa. El punto es lo que recibe el juego, en vivo."
    } else {
        "Rojo: zona muerta (no llega al juego). Verde: zona activa. Para ver el stick en vivo, dejá conectado solo este control."
    };
    ui.label(RichText::new(text).small().color(theme::WEAK));
}

/// Draws a stick as a circle: red inner disc = inner deadzone, the ring outside the green circle =
/// outer deadzone (saturation), and a live dot. `inner`/`outer` are percentages; `pos` is -1..1 (y up).
fn stick_viz(ui: &mut Ui, inner: u8, outer: u8, pos: Option<(f32, f32)>) {
    use egui::{Sense, Stroke, vec2};
    let d = 118.0;
    let (rect, _) = ui.allocate_exact_size(vec2(d, d), Sense::hover());
    let p = ui.painter_at(rect);
    let c = rect.center();
    let r = d / 2.0 - 4.0;
    let ri = r * (inner.min(100) as f32 / 100.0);
    let ro = (r * (1.0 - outer.min(100) as f32 / 100.0)).max(ri);
    // Outer band (saturation, red), active zone (green), dead center (red), outline.
    p.circle_filled(c, r, theme::BAD.gamma_multiply(0.35));
    p.circle_filled(c, ro, theme::PANEL);
    p.circle_filled(c, ro, theme::OK.gamma_multiply(0.16));
    p.circle_filled(c, ri, theme::BAD.gamma_multiply(0.55));
    // Edges of both zones, so they read even at small percentages.
    p.circle_stroke(c, ri, Stroke::new(1.5, theme::BAD));
    p.circle_stroke(c, ro, Stroke::new(1.5, theme::OK.gamma_multiply(0.8)));
    p.circle_stroke(c, r, Stroke::new(1.5, theme::BORDER));
    for a in [vec2(r, 0.0), vec2(0.0, r)] {
        p.line_segment([c - a, c + a], Stroke::new(1.0, theme::BORDER.gamma_multiply(0.6)));
    }
    if let Some((x, y)) = pos {
        let mag = (x * x + y * y).sqrt().min(1.0);
        let dot = c + vec2(x.clamp(-1.0, 1.0) * r, -y.clamp(-1.0, 1.0) * r);
        let col = if mag <= inner as f32 / 100.0 { theme::WEAK } else { theme::ACCENT };
        p.line_segment([c, dot], Stroke::new(1.5, col.gamma_multiply(0.5)));
        p.circle_filled(dot, 3.5, col);
        p.circle_stroke(dot, 3.5, Stroke::new(1.0, theme::BG));
    }
}

/// Draws a trigger as a bar: red start band, red end band, green active middle, and a live fill.
fn trigger_viz(ui: &mut Ui, start: u8, end: u8, value: Option<f32>) {
    use egui::{Sense, Stroke, vec2};
    let (w, h) = (ui.available_width().min(240.0), 16.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    let x = |f: f32| rect.left() + rect.width() * f;
    let band = |a: f32, b: f32, col| {
        p.rect_filled(egui::Rect::from_x_y_ranges(x(a)..=x(b), rect.y_range()), 3.0, col);
    };
    band(0.0, 1.0, theme::OK.gamma_multiply(0.30));
    band(0.0, start.min(100) as f32 / 100.0, theme::BAD.gamma_multiply(0.45));
    band(1.0 - end.min(100) as f32 / 100.0, 1.0, theme::BAD.gamma_multiply(0.45));
    if let Some(v) = value {
        let vx = x(v.clamp(0.0, 1.0));
        p.line_segment([egui::pos2(vx, rect.top()), egui::pos2(vx, rect.bottom())], Stroke::new(2.5, theme::ACCENT));
    }
    p.rect_stroke(rect, 3.0, Stroke::new(1.0, theme::BORDER), egui::StrokeKind::Inside);
}

/// (measurement in progress: start + max |value| per axis, last suggestion).
type DriftState<'a> = (&'a mut Option<(std::time::Instant, [i32; 4])>, &'a mut Option<[u8; 2]>);

/// Samples the sticks at rest for 3 s and suggests the inner deadzone (max deviation + 1 %).
fn drift_test(state: DriftState, ui: &mut Ui, dz: &mut [[u8; 2]; 2]) {
    let (drift, result) = state;
    ui.horizontal(|ui| {
        if let Some((start, max)) = drift.as_mut() {
            ui.ctx().request_repaint();
            if let Some(s) = crate::xinput::read() {
                for (m, v) in max.iter_mut().zip([s.lx, s.ly, s.rx, s.ry]) {
                    *m = (*m).max((v as i32).abs());
                }
            }
            let left = 3.0 - start.elapsed().as_secs_f32();
            ui.label(RichText::new(format!("Midiendo… no toques los sticks ({left:.1} s)")).color(theme::WARN));
            if left <= 0.0 {
                let pct = |a: i32, b: i32| ((a.max(b) as f32 / 327.67).ceil() as u8 + 1).min(30);
                *result = Some([pct(max[0], max[1]), pct(max[2], max[3])]);
                *drift = None;
            }
        } else if theme::icon_button(ui, icons::CLOCK, "Medir drift (3 s sin tocar)").clicked() {
            *drift = Some((std::time::Instant::now(), [0; 4]));
            *result = None;
        }
    });
    if let Some([l, r]) = *result {
        ui.horizontal(|ui| {
            ui.label(format!(
                "Sugerencia de zona muerta interior: izquierdo {l} %, derecho {r} %"
            ));
            if ui.button("Aplicar").clicked() {
                dz[0][0] = l;
                dz[1][0] = r;
                *result = None;
            }
        });
    }
}
