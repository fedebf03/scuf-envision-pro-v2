//! Main window: sidebar navigation + pages. Config edits are autosaved and pushed to the engine.

mod buttons;
mod monitor;
mod profiles;
mod settings;
pub mod theme;
mod widgets;

use crate::config::{self, Config};
use crate::engine::{Cmd, Engine, Link, Status};
use crate::tray::{Tray, TrayMsg};
use crate::xinput::Recording;
use egui::{Margin, RichText, Ui, ViewportCommand};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Buttons,
    Monitor,
    Profiles,
    Settings,
}

/// Which macro is receiving a recording: (profile index, binding index).
type RecTarget = (usize, usize);

pub struct App {
    config: Config,
    saved: Config,
    changed_at: Option<Instant>,
    engine: Engine,
    tray: Option<Tray>,
    page: Page,
    sel_button: usize,
    sel_layer: u8,
    sel_profile: usize,
    expanded_step: Option<(usize, usize)>,
    recording: Arc<Mutex<Recording>>,
    rec_stop: Arc<AtomicBool>,
    rec_target: Option<RecTarget>,
    new_game: String,
    new_protected: String,
    notice: Option<String>,
    quitting: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, config: Config) -> App {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let engine = Engine::start(config.clone(), move || ctx.request_repaint());
        let ctx = cc.egui_ctx.clone();
        let tray = Tray::new(config.enabled, move || ctx.request_repaint()).ok();
        App {
            saved: config.clone(),
            config,
            changed_at: None,
            engine,
            tray,
            page: Page::Buttons,
            sel_button: 0,
            sel_layer: 0,
            sel_profile: 0,
            expanded_step: None,
            recording: Arc::default(),
            rec_stop: Arc::default(),
            rec_target: None,
            new_game: String::new(),
            new_protected: String::new(),
            notice: None,
            quitting: false,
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
            self.notice = Some(format!("Inicio con Windows: {e}"));
        }
        if let Some(t) = &self.tray {
            t.set_enabled(self.config.enabled);
        }
        self.engine.send(Cmd::Config(Box::new(self.config.clone())));
        if let Err(e) = config::save(&self.config) {
            self.notice = Some(format!("No se pudo guardar la configuración: {e}"));
        }
        self.saved = self.config.clone();
        self.changed_at = None;
    }

    fn finish_recording(&mut self) {
        let Some((p, b)) = self.rec_target else { return };
        let rec = self.recording.lock().unwrap();
        if rec.running {
            return;
        }
        let steps = rec.steps.clone();
        drop(rec);
        self.rec_target = None;
        if steps.is_empty() {
            self.notice = Some("No se grabó nada: apretá botones del control después de tocar Grabar.".into());
            return;
        }
        if let Some(config::Action::Macro { steps: target, .. }) = self
            .config
            .profiles
            .get_mut(p)
            .and_then(|pr| pr.bindings.get_mut(b))
            .map(|b| &mut b.action)
        {
            *target = steps;
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, status: &Status) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("SCUF").size(26.0).strong().color(theme::ACCENT));
            ui.label(RichText::new("Macros").size(26.0).color(theme::TEXT));
        });
        ui.label(RichText::new("Envision Pro").small().color(theme::WEAK));
        ui.add_space(14.0);

        let (color, title, detail) = match &status.link {
            Link::Connected => (theme::OK, "Conectado".to_string(), "Macros funcionando".to_string()),
            Link::Searching => (theme::WARN, "Buscando control…".into(), "Conectalo por cable".into()),
            Link::Disabled => (theme::WEAK, "Desactivado".into(), "Control como de fábrica".into()),
            Link::Protected(game) => (theme::WARN, "En pausa".into(), format!("Juego protegido: {game}")),
            Link::Icue => (theme::BAD, "iCUE abierto".into(), "Cerralo para usar macros".into()),
        };
        theme::card().inner_margin(Margin::same(12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, color);
                ui.label(RichText::new(title).strong());
            });
            ui.label(RichText::new(detail).small().color(theme::WEAK));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                widgets::toggle(ui, &mut self.config.enabled);
                ui.label("Macros activas");
            });
        });
        if let Some(e) = &status.error {
            ui.label(RichText::new(e).small().color(theme::BAD));
        }
        ui.add_space(14.0);

        for (page, icon, label) in [
            (Page::Buttons, "🎮", "Botones"),
            (Page::Monitor, "📈", "Monitor"),
            (Page::Profiles, "👤", "Perfiles"),
            (Page::Settings, "⚙", "Ajustes"),
        ] {
            let selected = self.page == page;
            let text = RichText::new(format!("{icon}   {label}"))
                .size(15.5)
                .color(if selected { theme::ACCENT } else { theme::TEXT });
            let button = egui::Button::new(text)
                .fill(if selected {
                    theme::CARD
                } else {
                    egui::Color32::TRANSPARENT
                })
                .stroke(egui::Stroke::NONE)
                .min_size(egui::vec2(ui.available_width(), 38.0));
            if ui.add(button).clicked() {
                self.page = page;
            }
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(6.0);
            let profile = self
                .config
                .profiles
                .get(status.profile)
                .map(|p| p.name.as_str())
                .unwrap_or("-");
            let layer = if status.layer == 0 {
                String::new()
            } else {
                format!(" · capa {}", status.layer)
            };
            ui.label(
                RichText::new(format!("Perfil en uso: {profile}{layer}"))
                    .small()
                    .color(theme::WEAK),
            );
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
        self.finish_recording();
        self.persist(false);
        if self.changed_at.is_some() {
            ctx.request_repaint_after(Duration::from_millis(450));
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let status = self.engine.status().clone();
        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(230.0)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin::same(16)))
            .show(ui, |ui| self.sidebar(ui, &status));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(Margin::same(22)))
            .show(ui, |ui| {
                if let Some(n) = self.notice.clone() {
                    theme::card().fill(theme::ACCENT_DIM).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(n);
                            if ui.small_button("✖").clicked() {
                                self.notice = None;
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Buttons => buttons::show(self, ui, &status),
                        Page::Monitor => monitor::show(self, ui, &status),
                        Page::Profiles => profiles::show(self, ui, &status),
                        Page::Settings => settings::show(self, ui),
                    });
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.persist(true);
        self.engine.shutdown();
    }
}
