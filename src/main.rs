mod app;
mod config;
mod ai;
mod os;
mod agent;
mod voice;

use app::RustDiveApp;
use eframe::egui;

#[tokio::main]
async fn main() -> Result<(), eframe::Error> {
    env_logger::init();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_transparent(true)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_inner_size([400.0, 300.0])
            .with_title("RustDive"),
        ..Default::default()
    };

    eframe::run_native(
        "RustDive",
        options,
        Box::new(|cc| Ok(Box::new(RustDiveApp::new(cc)))),
    )
}
