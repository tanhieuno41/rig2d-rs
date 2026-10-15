//! rig2d — native 2D rig editor (Spine 4.2 compatible project & JSON formats).
#![forbid(unsafe_code)]

mod app;
mod panels;
mod settings;
mod view;

fn main() -> eframe::Result<()> {
    // Last session's window size, if it was recorded. Anything larger than the
    // monitor is clamped on the first frame.
    let saved = settings::Settings::load();
    let size = saved.window.unwrap_or([1440.0, 820.0]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([1000.0, 640.0])
            .with_title("rig2d — 2D rig editor"),
        ..Default::default()
    };
    eframe::run_native("rig2d", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}
