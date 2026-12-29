#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use zenpen::win32::{
    app::AppController, enable_per_monitor_dpi_v2, shortcuts, SingleInstanceGuard,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--install-shortcuts") {
        let _ = shortcuts::create_desktop_and_start_menu_shortcuts();
        return;
    }

    enable_per_monitor_dpi_v2();

    // Prevent duplicate ZenPen overlays running simultaneously.
    let Some(_instance_guard) = SingleInstanceGuard::acquire() else {
        return;
    };

    if let Err(err) = AppController::start() {
        #[cfg(debug_assertions)]
        eprintln!("ZenPen failed to start: {err}");
        let _ = err;
    }
}
