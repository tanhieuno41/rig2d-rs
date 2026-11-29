//! rig2d — native 2D rig editor (Spine 4.2 compatible project, JSON and binary
//! skeleton formats).
//!
//! Two entry points share one binary: no arguments opens the editor, a subcommand
//! runs the headless CLI (`export`, `import`, `clean`, `pack`, `unpack`, `info`).
#![forbid(unsafe_code)]

mod app;
mod cli;
mod icons;
mod panes;
mod panels;
mod settings;
mod theme;
mod view;

/// Start the editor window. Returns when the window closes.
fn run_editor() -> eframe::Result<()> {
    // Last session's window size, if it was recorded. Anything larger than the
    // monitor is clamped on the first frame.
    let saved = settings::Settings::load();
    let size = saved.window.unwrap_or([1440.0, 820.0]);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([1000.0, 640.0])
            .with_title("rig2d — Spine 4.2 rig editor")
            .with_app_id("rig2d"),
        ..Default::default()
    };
    eframe::run_native("rig2d", options, Box::new(|cc| Ok(Box::new(app::App::new(cc)))))
}

fn main() -> std::process::ExitCode {
    cli::main()
}
