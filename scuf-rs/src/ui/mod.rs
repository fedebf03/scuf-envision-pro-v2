//! Main window: custom title bar, sidebar navigation, pages and toasts.
//! Config edits are autosaved and pushed to the engine.

mod buttons;
mod chrome;
mod device;
mod home;
mod library;
mod macro_edit;
mod monitor;
mod pad_art;
mod photo;
pub mod profiles;
mod settings;
pub mod theme;
mod timeline;
mod widgets;

use crate::config::{self, Config};
use crate::engine::{Cmd, Engine, Link, Status};
use crate::tray::{Tray, TrayMsg, TrayState};
use crate::xinput::Recording;
use egui::{Color32, Margin, RichText, Ui, ViewportCommand};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use theme::icons;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Buttons,
    Macros,
    Device,
    Monitor,
    Profiles,
    Settings,
}

/// A macro being edited: a button binding (profile, binding) or a library entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacroRef {
    Binding(usize, usize),
    Library(usize),
}

struct Toast {
    text: String,
    icon: &'static str,
    color: Color32,
    at: Instant,
}

pub struct App {
    config: Config,
    saved: Config,
    changed_at: Option<Instant>,
    engine: Engine,
    tray: Option<Tray>,
    logo: egui::TextureHandle,
    /// Controller photo from the local iCUE install, if available.
    photo: Option<egui::TextureHandle>,
    page: Page,
    page_changed: Instant,
    sel_button: usize,
    sel_layer: u8,
    sel_profile: usize,
    expanded_step: Option<(MacroRef, usize)>,
    sel_macro: usize,
    timeline: timeline::TimelineState,
    /// Macro being previewed on its timeline: (profile, binding, start).
    preview: Option<(MacroRef, Instant)>,
    /// `--demo`: simulated controllers instead of the engine's status (screenshots, design work).
    demo: bool,
    recording: Arc<Mutex<Recording>>,
    rec_stop: Arc<AtomicBool>,
    rec_target: Option<MacroRef>,
    new_game: String,
    new_protected: String,
    toasts: Vec<Toast>,
    last_status: Option<Status>,
    quitting: bool,
    /// Serial of the controller the pages show.
    pub sel_device: Option<String>,
    /// Saved configs before each change (Ctrl+Z) and undone ones (Ctrl+Y).
    history: Vec<Config>,
    future: Vec<Config>,
    /// Result of the USB selective suspend check (refreshed every 30 s).
    pub usb_suspend: bool,
    usb_checked: Option<Instant>,
    /// Id of a delete button waiting for confirmation.
    pub confirm: Option<String>,
    /// Drift measurement in progress: (start, max |value| per axis LX, LY, RX, RY).
    pub drift: Option<(Instant, [i32; 4])>,
    pub drift_result: Option<[u8; 2]>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config) -> App {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let engine = Engine::start(config.clone(), move || ctx.request_repaint());
        let ctx = cc.egui_ctx.clone();
        let tray = Tray::new(config.enabled, move || ctx.request_repaint()).ok();
        let logo = cc.egui_ctx.load_texture(
            "logo",
            egui::ColorImage::from_rgba_unmultiplied([64, 64], &crate::logo::logo_rgba(64, [34, 211, 238])),
            egui::TextureOptions::LINEAR,
        );
        App {
            saved: config.clone(),
            config,
            changed_at: None,
            engine,
            tray,
            logo,
            photo: photo::load(&cc.egui_ctx),
            page: std::env::args()
                .find_map(|a| match a.strip_prefix("--page=")? {
                    "buttons" => Some(Page::Buttons),
                    "macros" => Some(Page::Macros),
                    "device" => Some(Page::Device),
                    "monitor" => Some(Page::Monitor),
                    "profiles" => Some(Page::Profiles),
                    "settings" => Some(Page::Settings),
                    _ => None,
                })
                .unwrap_or(Page::Home),
            page_changed: Instant::now(),
            sel_button: 0,
            sel_layer: 0,
            sel_profile: 0,
            expanded_step: None,
            sel_macro: 0,
            timeline: Default::default(),
            preview: None,
            demo: std::env::args().any(|a| a == "--demo"),
            recording: Arc::default(),
            rec_stop: Arc::default(),
            rec_target: None,
            new_game: String::new(),
            new_protected: String::new(),
            toasts: Vec::new(),
            last_status: None,
            quitting: false,
            sel_device: None,
            history: Vec::new(),
            future: Vec::new(),
            usb_suspend: false,
            usb_checked: None,
            confirm: None,
            drift: None,
            drift_result: None,
        }
    }

    fn toast(&mut self, icon: &'static str, color: Color32, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            icon,
            color,
            at: Instant::now(),
        });
    }

    fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_changed = Instant::now();
        }
    }

    fn persist(&mut self, force: bool) {
        if self.config == self.saved {
            self.changed_at = None;
            return;
        }
        let since = *self.changed_at.get_or_insert_with(Instant::now);
        if !force && since.elapsed() < Duration::from_millis(400) {
            return;
        }
        if self.config.start_with_windows != self.saved.start_with_windows
            && let Err(e) = crate::autostart::set(self.config.start_with_windows)
        {
            self.toast(icons::WARNING, theme::BAD, format!("Inicio con Windows: {e}"));
        }
        if let Some(t) = &self.tray {
            t.set_enabled(self.config.enabled);
        }
        self.history.push(self.saved.clone());
        if self.history.len() > 50 {
            self.history.remove(0);
        }
        self.future.clear();
        self.engine.send(Cmd::Config(Box::new(self.config.clone())));
        if let Err(e) = config::save(&self.config) {
            self.toast(icons::WARNING, theme::BAD, format!("No se pudo guardar: {e}"));
        }
        self.saved = self.config.clone();
        self.changed_at = None;
    }

    /// Ctrl+Z / Ctrl+Y over the whole configuration.
    fn undo_redo(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return; // text fields have their own undo
        }
        let (undo, redo) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && i.key_pressed(egui::Key::Z) && !i.modifiers.shift,
                cmd && (i.key_pressed(egui::Key::Y) || (i.modifiers.shift && i.key_pressed(egui::Key::Z))),
            )
        });
        let (from, to, label) = if undo {
            (&mut self.history, &mut self.future, "Deshecho")
        } else if redo {
            (&mut self.future, &mut self.history, "Rehecho")
        } else {
            return;
        };
        let Some(cfg) = from.pop() else { return };
        to.push(self.config.clone());
        self.config = cfg;
        self.saved = self.config.clone();
        self.changed_at = None;
        self.engine.send(Cmd::Config(Box::new(self.config.clone())));
        let _ = config::save(&self.config);
        self.toast(icons::SYNC, theme::ACCENT, format!("{label} (Ctrl+Z / Ctrl+Y)"));
    }

    fn finish_recording(&mut self) {
        let Some(target) = self.rec_target else { return };
        let rec = self.recording.lock().unwrap();
        if rec.running {
            return;
        }
        let steps = rec.steps.clone();
        drop(rec);
        self.rec_target = None;
        if steps.is_empty() {
            self.toast(
                icons::INFO,
                theme::WARN,
                "No se grabó nada: apretá botones del control después de Grabar",
            );
            return;
        }
        let n = steps.len();
        if let Some((target_steps, ..)) = macro_edit::parts(&mut self.config, target) {
            *target_steps = steps;
            self.toast(icons::RECORD, theme::ACCENT, format!("Macro grabada: {n} pasos"));
        }
    }

    /// Toasts and tray icon follow engine status changes.
    /// Display name of a controller: the user's name for it, or "Control N".
    /// Engine status, or two simulated controllers with `--demo`.
    fn raw_status(&self) -> Status {
        if self.demo {
            return demo_status();
        }
        self.engine.status().clone()
    }

    /// Profile the editors work on: the selected controller's own profile, else the general one.
    pub fn edit_profile(&self) -> usize {
        self.sel_device
            .as_deref()
            .and_then(|s| self.config.controller(s))
            .and_then(|c| c.profile)
            .filter(|&p| p < self.config.profiles.len())
            .unwrap_or(self.config.active_profile)
    }

    pub fn device_name(&self, status: &Status, serial: &str) -> String {
        self.config
            .controller(serial)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| {
                format!(
                    "Control {}",
                    status
                        .devices
                        .iter()
                        .position(|d| d.serial == serial)
                        .map_or(1, |i| i + 1)
                )
            })
    }

    /// Toasts and tray icon follow engine status changes. `status` is the global one.
    fn react_to_status(&mut self, status: &Status) {
        // Remember each wired controller's pairing id so its receiver maps to it later (not an undo step).
        let mut paired = false;
        for d in status.devices.iter().filter(|d| !d.wireless) {
            let Some(p) = &d.pairing else { continue };
            if self.config.controller(&d.serial).and_then(|c| c.pairing.as_ref()) == Some(p) {
                continue;
            }
            for cfg in [&mut self.config, &mut self.saved] {
                for c in cfg.controllers.iter_mut().filter(|c| c.pairing.as_ref() == Some(p)) {
                    c.pairing = None; // re-paired to another controller
                }
                cfg.controller_mut(&d.serial).pairing = Some(p.clone());
            }
            paired = true;
        }
        if paired {
            self.engine.send(Cmd::Config(Box::new(self.config.clone())));
            let _ = config::save(&self.config);
        }
        let detail: Vec<String> = status
            .devices
            .iter()
            .map(|d| {
                let b = d.info.battery.map_or(String::new(), |b| format!(" {b} %"));
                format!("{}{b}", self.device_name(status, &d.serial))
            })
            .collect();
        if let Some(tray) = &mut self.tray {
            let state = match status.link {
                Link::Connected => TrayState::Active,
                Link::Icue => TrayState::Problem,
                _ => TrayState::Idle,
            };
            tray.set_state(state, detail.join(" · "));
        }
        // Low battery warning (once per controller per crossing).
        let low: Vec<(String, u32)> = self
            .last_status
            .as_ref()
            .map(|prev| {
                status
                    .devices
                    .iter()
                    .filter_map(|d| {
                        let before = prev
                            .devices
                            .iter()
                            .find(|p| p.serial == d.serial)
                            .and_then(|p| p.info.battery)?;
                        let b = d.info.battery?;
                        (b <= 15 && before > 15).then(|| (d.serial.clone(), b))
                    })
                    .collect()
            })
            .unwrap_or_default();
        for (serial, b) in low {
            let name = self.device_name(status, &serial);
            self.toast(icons::BATTERY, theme::WARN, format!("{name}: batería baja ({b} %)"));
        }
        // Keep the selection on a connected controller.
        if !self
            .sel_device
            .as_ref()
            .is_some_and(|s| status.devices.iter().any(|d| &d.serial == s))
        {
            self.sel_device = status.devices.first().map(|d| d.serial.clone());
        }
        let Some(prev) = self.last_status.replace(status.clone()) else {
            return;
        };
        for d in &status.devices {
            if prev.devices.iter().any(|p| p.serial == d.serial && p.mouse != d.mouse) {
                let name = self.device_name(status, &d.serial);
                let state = if d.mouse { "activado" } else { "desactivado" };
                self.toast(icons::MOUSE, theme::ACCENT, format!("{name}: modo mouse {state}"));
            }
        }
        if prev.link != status.link {
            match &status.link {
                Link::Protected(g) => self.toast(icons::SHIELD, theme::WARN, format!("En pausa: {g} está abierto")),
                Link::Icue => self.toast(icons::WARNING, theme::BAD, "iCUE está abierto: macros en pausa"),
                Link::Disabled => self.toast(icons::PAUSE, theme::WEAK, "Macros desactivadas"),
                _ => {}
            }
        }
        for d in &status.devices {
            let name = self.device_name(status, &d.serial);
            match prev.devices.iter().find(|p| p.serial == d.serial) {
                None => {
                    let how = if d.wireless { " (receptor)" } else { "" };
                    self.toast(icons::GAME, theme::OK, format!("{name} conectado{how}"));
                }
                Some(p) => {
                    if d.resyncs > p.resyncs {
                        self.toast(
                            icons::SYNC,
                            theme::ACCENT,
                            format!("{name} re-sincronizado (había vuelto a modo hardware)"),
                        );
                    }
                    if d.profile != p.profile
                        && let Some(pr) = self.config.profiles.get(d.profile)
                    {
                        let pn = pr.name.clone();
                        self.toast(icons::PROFILE, theme::ACCENT, format!("{name}: perfil {pn}"));
                    }
                }
            }
        }
        for p in &prev.devices {
            if !status.devices.iter().any(|d| d.serial == p.serial)
                && matches!(status.link, Link::Connected | Link::Searching)
            {
                let name = self.device_name(&prev, &p.serial);
                self.toast(icons::WARNING, theme::WARN, format!("{name} desconectado"));
            }
        }
    }

    /// Connected controllers; click to choose which one the pages show.
    fn device_picker(&mut self, ui: &mut Ui, status: &Status) {
        if status.devices.is_empty() {
            return;
        }
        theme::section_title(ui, "Controles");
        for d in &status.devices {
            let selected = self.sel_device.as_deref() == Some(d.serial.as_str());
            let name = self.device_name(status, &d.serial);
            let profile = self.config.profiles.get(d.profile);
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 46.0), egui::Sense::click());
            let p = ui.painter();
            if selected || resp.hovered() {
                p.rect_filled(
                    rect,
                    egui::CornerRadius::same(9),
                    if selected { theme::ACCENT_DIM } else { theme::CARD },
                );
            }
            if selected {
                let bar = egui::Rect::from_min_size(rect.min + egui::vec2(0.0, 10.0), egui::vec2(3.0, rect.height() - 20.0));
                p.rect_filled(bar, 2.0, theme::ACCENT);
            }
            // Connection icon in a soft circle.
            let ic = rect.left_center() + egui::vec2(22.0, 0.0);
            p.circle_filled(ic, 14.0, theme::BG.gamma_multiply(0.6));
            let icon = if d.wireless { "\u{E701}" } else { icons::GAME };
            p.text(ic, egui::Align2::CENTER_CENTER, icon, theme::icon_font(14.0), if selected { theme::ACCENT } else { theme::TEXT });
            // Name, then "● profile · cable/receptor".
            let x = rect.left() + 44.0;
            p.text(
                egui::pos2(x, rect.center().y - 8.0),
                egui::Align2::LEFT_CENTER,
                &name,
                egui::FontId::proportional(14.0),
                if selected { theme::TEXT } else { theme::TEXT.gamma_multiply(0.9) },
            );
            // Battery glyph + % at the right of the name line.
            let top_y = rect.center().y - 8.0;
            if let Some(b) = d.info.battery {
                let glyph = egui::Rect::from_min_size(egui::pos2(rect.right() - 32.0, top_y - 5.5), egui::vec2(22.0, 11.0));
                theme::battery(p, glyph, b);
                p.text(
                    egui::pos2(glyph.left() - 4.0, top_y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{b}%"),
                    egui::FontId::proportional(11.0),
                    theme::battery_color(b),
                );
            }
            // Second line: "● profile · cable/receptor", clipped to the room left by the mouse badge.
            let sub_y = rect.center().y + 10.0;
            let mut sub_right = rect.right() - 10.0;
            if d.mouse {
                p.text(egui::pos2(sub_right - 7.0, sub_y), egui::Align2::CENTER_CENTER, icons::MOUSE, theme::icon_font(12.0), theme::ACCENT);
                sub_right -= 18.0;
            }
            p.circle_filled(egui::pos2(x + 3.5, sub_y), 3.5, theme::profile_color(profile.and_then(|p| p.color)));
            let clip = egui::Rect::from_min_max(egui::pos2(x + 10.0, rect.top()), egui::pos2(sub_right, rect.bottom()));
            ui.painter_at(clip).text(
                egui::pos2(x + 11.0, sub_y),
                egui::Align2::LEFT_CENTER,
                profile.map_or("—", |p| p.name.as_str()),
                egui::FontId::proportional(11.5),
                theme::WEAK,
            );
            let link = if d.wireless { "por receptor" } else { "por cable" };
            let resp = resp.on_hover_text(if d.mouse {
                format!("Conectado {link} · modo mouse activo")
            } else {
                format!("Conectado {link}")
            });
            if resp.clicked() {
                self.sel_device = Some(d.serial.clone());
            }
        }
        ui.add_space(10.0);
    }

    fn draw_toasts(&mut self, ctx: &egui::Context) {
        const LIFE: f32 = 3.5;
        self.toasts.retain(|t| t.at.elapsed().as_secs_f32() < LIFE);
        if self.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(16));
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -20.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                for t in &self.toasts {
                    let age = t.at.elapsed().as_secs_f32();
                    let alpha = (age / 0.18).min(1.0).min((LIFE - age) / 0.4).clamp(0.0, 1.0);
                    ui.set_opacity(alpha);
                    egui::Frame::new()
                        .fill(theme::CARD)
                        .stroke(egui::Stroke::new(1.0, theme::BORDER))
                        .corner_radius(egui::CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(14, 10))
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 0,
                            color: Color32::from_black_alpha(120),
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(theme::icon(t.icon, 16.0).color(t.color));
                                ui.label(&t.text);
                            });
                        });
                    ui.add_space(6.0);
                }
            });
    }

    fn sidebar(&mut self, ui: &mut Ui, status: &Status) {
        ui.add_space(4.0);
        ui.label(theme::bold("SCUF", 30.0).color(theme::ACCENT));
        ui.horizontal(|ui| {
            ui.label(theme::bold("ENVISION PRO", 16.0));
            egui::Frame::new()
                .fill(theme::ACCENT)
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(Margin::symmetric(6, 1))
                .show(ui, |ui| ui.label(theme::bold("v2", 11.5).color(theme::BG)));
        });
        ui.add_space(18.0);
        let global = self.raw_status();
        self.device_picker(ui, &global);

        let mut indicator_y = None;
        for (page, icon, label) in [
            (Page::Home, icons::HOME, "Inicio"),
            (Page::Buttons, icons::GAME, "Botones"),
            (Page::Macros, icons::PLAY, "Macros"),
            (Page::Device, icons::SETTINGS_PAD, "Control"),
            (Page::Monitor, icons::MONITOR, "Monitor"),
            (Page::Profiles, icons::PROFILE, "Perfiles"),
            (Page::Settings, icons::SETTINGS, "Ajustes"),
        ] {
            let selected = self.page == page;
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 42.0), egui::Sense::click());
            let hover = ui
                .ctx()
                .animate_bool_with_time(resp.id, resp.hovered() || selected, 0.12);
            let p = ui.painter();
            if hover > 0.0 {
                p.rect_filled(rect, egui::CornerRadius::same(8), theme::CARD.gamma_multiply(hover));
            }
            let color = if selected { theme::ACCENT } else { theme::TEXT };
            p.text(
                rect.left_center() + egui::vec2(16.0, 0.0),
                egui::Align2::LEFT_CENTER,
                icon,
                egui::FontId::new(17.0, egui::FontFamily::Name("icons".into())),
                color,
            );
            p.text(
                rect.left_center() + egui::vec2(46.0, 0.0),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(15.5),
                color,
            );
            if selected {
                indicator_y = Some(rect.center().y);
            }
            if resp.clicked() {
                self.go(page);
            }
            ui.add_space(2.0);
        }
        if let Some(y) = indicator_y {
            let y = ui
                .ctx()
                .animate_value_with_time(egui::Id::unique("nav_indicator"), y, 0.18);
            let x = ui.min_rect().left() + 1.0;
            ui.painter().rect_filled(
                egui::Rect::from_center_size(egui::pos2(x, y), egui::vec2(3.0, 18.0)),
                egui::CornerRadius::same(2),
                theme::ACCENT,
            );
        }

        // Status card pinned to the bottom of the sidebar.
        const CARD_H: f32 = 92.0;
        ui.add_space((ui.available_height() - CARD_H).max(8.0));
        ui.scope(|ui| {
            let (color, title) = home::link_style(&status.link);
            theme::card().inner_margin(Margin::same(12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                        ui.painter().circle_filled(r.center(), 5.0, color);
                        ui.label(RichText::new(title).strong());
                    });
                    ui.horizontal(|ui| {
                        widgets::toggle(ui, &mut self.config.enabled);
                        ui.label("Macros activas");
                    });
                });
            });
        });
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let msgs: Vec<TrayMsg> = self
            .tray
            .as_ref()
            .map(|t| t.rx.try_iter().collect())
            .unwrap_or_default();
        for msg in msgs {
            match msg {
                TrayMsg::Show => {
                    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                }
                TrayMsg::ToggleEnabled => self.config.enabled = !self.config.enabled,
                TrayMsg::Quit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
        }
        if ctx.input(|i| i.viewport().close_requested())
            && self.config.close_to_tray
            && !self.quitting
            && self.tray.is_some()
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
        let status = self.raw_status();
        self.react_to_status(&status);
        if self.config.exit_on_protected && matches!(status.link, Link::Protected(_)) && !self.quitting {
            crate::log::event("juego protegido abierto: cerrando el programa");
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        self.undo_redo(ctx);
        if self.usb_checked.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            self.usb_checked = Some(Instant::now());
            self.usb_suspend = crate::power::usb_suspend_enabled();
        }
        self.finish_recording();
        self.persist(false);
        if self.changed_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(450));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let status = self.raw_status().view(self.sel_device.as_deref());
        let ctx = ui.ctx().clone();
        chrome::resize_edges(&ctx);
        egui::Panel::top("titlebar")
            .exact_size(38.0)
            .frame(egui::Frame::new().fill(theme::PANEL))
            .show(ui, |ui| chrome::title_bar(ui, &self.logo));
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(232.0)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin {
                left: 14,
                right: 14,
                top: 10,
                bottom: 14,
            }))
            .show(ui, |ui| self.sidebar(ui, &status));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin::same(26)))
            .show(ui, |ui| {
                let t = (self.page_changed.elapsed().as_secs_f32() / 0.2).min(1.0);
                if t < 1.0 {
                    ui.ctx().request_repaint();
                }
                let ease = 1.0 - (1.0 - t).powi(3);
                ui.set_opacity(ease);
                ui.add_space((1.0 - ease) * 10.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Home => home::show(self, ui, &status),
                        Page::Buttons => buttons::show(self, ui, &status),
                        Page::Macros => library::show(self, ui),
                        Page::Device => device::show(self, ui, &status),
                        Page::Monitor => monitor::show(self, ui, &status),
                        Page::Profiles => profiles::show(self, ui, &status),
                        Page::Settings => settings::show(self, ui, &status),
                    });
            });
        self.draw_toasts(&ctx);
        chrome::window_border(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist(true);
        self.engine.shutdown();
    }
}

/// `--demo`: one wired controller and one through a receiver (low battery, mouse mode on), with P1
/// held, so the sidebar, home cards and live highlights can be seen without hardware.
fn demo_status() -> Status {
    use crate::engine::{DeviceInfo, DeviceStatus};
    let device = |serial: &str, wireless: bool, battery: u32, mouse: bool, extra: u16| DeviceStatus {
        serial: serial.into(),
        name: String::new(),
        wireless,
        pairing: None,
        mouse,
        profile: 0,
        layer: 0,
        extra,
        output: Default::default(),
        info: DeviceInfo {
            firmware: Some("0.28.133".into()),
            battery: Some(battery),
            props: vec![(0x02, 660), (0x0b, 0)],
        },
        resyncs: 0,
        reconnects: 0,
    };
    Status {
        link: Link::Connected,
        devices: vec![
            device("DEMO-CABLE", false, 82, false, 0x0004),
            device("DEMO-RECEPTOR", true, 14, true, 0),
        ],
        ..Default::default()
    }
}
