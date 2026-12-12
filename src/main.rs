#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocks;
mod blocks_data;
mod color;
mod export;
mod grid;
mod materials;
mod model;
mod mojang;
mod skin;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([640.0, 440.0]),
        // Smooths the edges of the 3D preview.
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        "statues-mc",
        options,
        Box::new(|_cc| Ok(Box::<ui::App>::default())),
    )
}
