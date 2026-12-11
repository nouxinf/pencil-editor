#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod capture;
mod commands;
mod config;
mod editor;
mod filetree;
mod highlight;
mod keybinds;
mod palette;
mod preview;
mod terminal;

use eframe::egui;

fn main() -> eframe::Result {
    if cfg!(debug_assertions) {
        eprintln!("Pencil: this is a debug build. Run the release build: cargo run --release");
        std::process::exit(1);
    }

    let arg = std::env::args().nth(1).map(std::path::PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_maximized(true)
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([480.0, 320.0])
            .with_title("Pencil"),
        ..Default::default()
    };

    eframe::run_native(
        "Pencil",
        options,
        Box::new(move |cc| Ok(Box::new(app::Pencil::new(cc, arg.clone())))),
    )
}
