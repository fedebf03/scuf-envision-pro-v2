//! System tray icon with a small menu. Events are forwarded to the UI through a channel.

use crossbeam_channel::{Receiver, unbounded};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

pub enum TrayMsg {
    Show,
    ToggleEnabled,
    Quit,
}

pub struct Tray {
    _icon: TrayIcon,
    enabled_item: CheckMenuItem,
    pub rx: Receiver<TrayMsg>,
}

/// Round accent-colored badge used for the tray and window icons.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let mut px = Vec::with_capacity((size * size * 4) as usize);
    let c = size as f32 / 2.0;
    for y in 0..size {
        for x in 0..size {
            let d = ((x as f32 + 0.5 - c).powi(2) + (y as f32 + 0.5 - c).powi(2)).sqrt() / c;
            let (r, g, b, a) = if d > 1.0 {
                (0, 0, 0, 0)
            } else if d > 0.78 {
                (34, 211, 238, 255)
            } else if d > 0.62 {
                (15, 17, 21, 255)
            } else if d > 0.36 {
                (34, 211, 238, 255)
            } else {
                (15, 17, 21, 255)
            };
            px.extend_from_slice(&[r, g, b, a]);
        }
    }
    px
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
        let icon = tray_icon::Icon::from_rgba(icon_rgba(32), 32, 32).map_err(|e| e.to_string())?;
        let tray = TrayIconBuilder::new()
            .with_tooltip("SCUF Macros")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()
            .map_err(|e| e.to_string())?;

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
            _icon: tray,
            enabled_item,
            rx,
        })
    }

    pub fn set_enabled(&self, enabled: bool) {
        self.enabled_item.set_checked(enabled);
    }
}
