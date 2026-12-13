#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocks;
mod blocks_data;
mod cache;
mod color;
mod config;
mod export;
mod grid;
mod items;
mod materials;
mod model;
mod mojang;
mod skin;
mod textures;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 720.0])
            .with_min_inner_size([640.0, 440.0])
            // Matches the .desktop file, which is how Wayland finds the icon.
            .with_app_id("statues-mc")
            .with_icon(icon()),
        // Smooths the edges of the 3D preview.
        multisampling: 4,
        ..Default::default()
    };
    eframe::run_native(
        "statues-mc",
        options,
        Box::new(|cc| Ok(Box::new(ui::App::new(&cc.egui_ctx)))),
    )
}

fn icon() -> egui::IconData {
    // A logo that fails to decode only leaves the default icon.
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/logo.png")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn logo_decodes() {
        assert_eq!(super::icon().width, 256);
    }
}
