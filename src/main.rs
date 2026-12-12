// No console window next to the application on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod can;
mod compose;
mod frame;
mod history;
mod i18n;
mod inspector;
mod recording;
mod store;
mod vesc;

use eframe::egui;

const NAME: &str = "VescCanStudio";
/// The name determines where the settings are stored. Newest first.
const OLD_NAMES: [&str; 2] = ["LibVescCan Studio", "VESC CAN Studio"];

/// Copies the settings saved under an old name, unless there are new ones.
fn copy_old_settings() -> Option<()> {
    let dir = eframe::storage_dir(NAME)?;
    let new = dir.join("app.ron");
    if new.exists() {
        return Some(());
    }
    let old = OLD_NAMES
        .iter()
        .filter_map(|name| Some(eframe::storage_dir(name)?.join("app.ron")))
        .find(|old| old.exists())?;
    std::fs::create_dir_all(dir).ok()?;
    std::fs::copy(old, new).ok()?;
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
