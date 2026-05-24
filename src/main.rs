#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod backup;
mod discord;
mod download;
mod fs_util;
mod logger;
mod patch;
mod platform;
mod process;

fn main() {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Discord Stereo Hub")
            .with_inner_size([820.0, 600.0])
            .with_min_inner_size([520.0, 500.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Discord Stereo Hub",
        native_options,
        Box::new(|_cc| Ok(Box::new(app::App::new()))),
    )
    .unwrap();
}
