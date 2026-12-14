#![windows_subsystem = "windows"]

mod config;
mod overlay;
mod render;
mod settings;

// One exe, two processes: the overlay (tiny, always running) and the settings
// window (`--settings`, only while open), so the UI costs nothing while you play.
fn main() {
    if std::env::args().any(|a| a == "--settings") {
        settings::run();
    } else if overlay::find().is_some() {
        overlay::open_settings(); // already running: just bring up the UI
    } else {
        // --tray: start quietly (used by the "start with Windows" shortcut)
        if !std::env::args().any(|a| a == "--tray") {
            overlay::open_settings();
        }
        overlay::run();
    }
}
