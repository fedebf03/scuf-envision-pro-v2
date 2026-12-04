#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod config;
mod device;
mod engine;
mod keys;
mod lighting;
mod log;
mod logo;
mod machine;
mod mouse;
mod power;
mod tray;
mod ui;
mod watcher;
mod xinput;

pub const APP_NAME: &str = "SCUF ENVISION PRO v2";

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, RECT};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETWORKAREA, SystemParametersInfoW};

/// Initial window: 90 % of the screen's work area (enough for the Buttons page photo and editor side
/// by side), centered, never smaller than the minimum layout. Read before eframe makes the process
/// DPI-aware, so the values are already in logical points like egui's.
fn initial_window() -> ([f32; 2], Option<[f32; 2]>) {
    let mut wa = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut RECT as *mut _, 0) } != 0;
    let (w, h) = ((wa.right - wa.left) as f32, (wa.bottom - wa.top) as f32);
    if !ok || w < 1180.0 || h < 760.0 {
        return ([1180.0, 760.0], None);
    }
    let size = [(w * 0.9).min(1600.0), (h * 0.9).min(980.0)];
    let pos = [wa.left as f32 + (w - size[0]) / 2.0, wa.top as f32 + (h - size[1]) / 2.0];
    (size, Some(pos))
}

fn main() -> eframe::Result {
    // --stress N: forced-drop robustness test without UI; result in eventos.log.
    if let Some(n) = std::env::args().skip_while(|a| a != "--stress").nth(1) {
        let rounds = n.parse().unwrap_or(100);
        log::event(&format!("stress: inicio ({rounds} rondas)"));
        let t0 = std::time::Instant::now();
        let (done, failures, reconnects) = device::stress(rounds, log::event);
        log::event(&format!(
            "stress: fin, {done} rondas, {failures} fallas sin recuperar, {reconnects} reconexiones, {:.1} s",
            t0.elapsed().as_secs_f32()
        ));
        return Ok(());
    }
    // --preview: UI only, never touches the controller (for screenshots next to a running instance).
    // --demo: same, with two simulated controllers so every screen can be seen.
    let preview = std::env::args().any(|a| a == "--preview" || a == "--demo");
    // A second instance would fight over the controller.
    let name: Vec<u16> = "Local\\ScufMacrosSingleInstance\0".encode_utf16().collect();
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if !preview && unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }

    let mut config = config::load();
    if preview {
        config.enabled = false;
    }
    let minimized = config.start_minimized || std::env::args().any(|a| a == "--minimized");
    let icon = egui::IconData {
        rgba: logo::logo_rgba(64, [34, 211, 238]),
        width: 64,
        height: 64,
    };
    let (size, pos) = initial_window();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(APP_NAME)
        .with_inner_size(size)
        .with_min_inner_size([960.0, 600.0])
        .with_decorations(false)
        .with_icon(icon)
        .with_visible(!minimized);
    if let Some(p) = pos {
        viewport = viewport.with_position(p);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        APP_NAME,
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, config)))),
    )
}
