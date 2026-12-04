//! System tray icon with a small menu. Events are forwarded to the UI through a channel.

use crate::logo::logo_rgba;
use crossbeam_channel::{Receiver, unbounded};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayMsg {
    Show,
    ToggleEnabled,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TrayState {
    Active,
    Idle,
    Problem,
}

impl TrayState {
    fn color(self) -> [u8; 3] {
        match self {
            TrayState::Active => [34, 211, 238],
            TrayState::Idle => [120, 128, 142],
            TrayState::Problem => [248, 113, 113],
        }
    }

    fn tooltip(self, extra: &str) -> String {
        let detail = match self {
            TrayState::Active => "macros activas",
            TrayState::Idle => "en pausa",
            TrayState::Problem => "iCUE abierto",
        };
        format!(
            "{} · {detail}{}",
            crate::APP_NAME,
            if extra.is_empty() {
                String::new()
            } else {
                format!("\n{extra}")
            }
        )
    }
}

pub struct Tray {
    icon: TrayIcon,
    enabled_item: CheckMenuItem,
    state: TrayState,
    detail: String,
    pub rx: Receiver<TrayMsg>,
}

fn icon_for(state: TrayState) -> Option<tray_icon::Icon> {
    tray_icon::Icon::from_rgba(logo_rgba(32, state.color()), 32, 32).ok()
}

impl Tray {
    /// `wake` is called from the tray thread so the (possibly hidden) UI processes the message.
    pub fn new(enabled: bool, wake: impl Fn() + Send + Sync + 'static) -> Result<Tray, String> {
        let show = MenuItem::new("Mostrar", true, None);
        let enabled_item = CheckMenuItem::new("Macros activas", true, enabled, None);
        let quit = MenuItem::new("Salir", true, None);
        let menu = Menu::new();
        menu.append_items(&[&show, &enabled_item, &PredefinedMenuItem::separator(), &quit])
            .map_err(|e| e.to_string())?;
        let state = TrayState::Idle;
        let mut builder = TrayIconBuilder::new()
            .with_tooltip(state.tooltip(""))
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false);
        if let Some(icon) = icon_for(state) {
            builder = builder.with_icon(icon);
        }
        let icon = builder.build().map_err(|e| e.to_string())?;

        let (tx, rx) = unbounded();
        let wake = std::sync::Arc::new(wake);
        let (show_id, enabled_id, quit_id) = (show.id().clone(), enabled_item.id().clone(), quit.id().clone());
        let menu_tx = tx.clone();
        let menu_wake = wake.clone();
        MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |e: MenuEvent| {
            let msg = if e.id == show_id {
                TrayMsg::Show
            } else if e.id == enabled_id {
                TrayMsg::ToggleEnabled
            } else if e.id == quit_id {
                TrayMsg::Quit
            } else {
                return;
            };
            let _ = menu_tx.send(msg);
            menu_wake();
        })));
        TrayIconEvent::set_event_handler(Some(move |e: TrayIconEvent| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                ..
            } = e
            {
                let _ = tx.send(TrayMsg::Show);
                wake();
            }
        }));
        Ok(Tray {
            icon,
            enabled_item,
            state,
            detail: String::new(),
            rx,
        })
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled_item.set_checked(enabled);
    }

    /// Icon color by state; `detail` (e.g. battery per controller) goes on a second tooltip line.
    pub fn set_state(&mut self, state: TrayState, detail: String) {
        if state == self.state && detail == self.detail {
            return;
        }
        if state != self.state {
            let _ = self.icon.set_icon(icon_for(state));
        }
        self.state = state;
        let _ = self.icon.set_tooltip(Some(state.tooltip(&detail)));
        self.detail = detail;
    }
}
