#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod config;
mod device;
mod engine;
mod machine;
mod tray;
mod ui;
mod watcher;
mod xinput;

use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::Threading::CreateMutexW;

fn main() -> eframe::Result {
    // A second instance would fight over the controller.
    let name: Vec<u16> = "Local\\ScufMacrosSingleInstance\0".encode_utf16().collect();
    let _mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        return Ok(());
    }

    let config = config::load();
    let minimized = config.start_minimized || std::env::args().any(|a| a == "--minimized");
    let icon = egui::IconData {
        rgba: tray::icon_rgba(64),
        width: 64,
        height: 64,
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("SCUF Macros")
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([900.0, 560.0])
            .with_icon(icon)
            .with_visible(!minimized),
        ..Default::default()
    };
    eframe::run_native(
        "SCUF Macros",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, config)))),
    )
}
