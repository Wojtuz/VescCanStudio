// No console window next to the application on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod can;
mod compose;
mod frame;
mod history;
mod inspector;
mod store;
mod vesc;

use eframe::egui;

const NAME: &str = "LibVescCan Studio";
/// The name determines where the settings are stored.
const OLD_NAME: &str = "VESC CAN Studio";

/// Copies the settings saved under the old name, unless there are new ones.
fn copy_old_settings() -> Option<()> {
    let old = eframe::storage_dir(OLD_NAME)?.join("app.ron");
    let dir = eframe::storage_dir(NAME)?;
    let new = dir.join("app.ron");
    if old.exists() && !new.exists() {
        std::fs::create_dir_all(dir).ok()?;
        std::fs::copy(old, new).ok()?;
    }
    Some(())
}

fn main() -> eframe::Result {
    // Without them the application simply starts with the defaults.
    let _ = copy_old_settings();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([900.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(NAME, options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
