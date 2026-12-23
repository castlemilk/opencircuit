mod app;
mod icons;
mod schematic;
mod theme;
mod tokens;

use app::OpenCircuitApp;
use eframe::egui;

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title("OpenCircuit")
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([1024.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "OpenCircuit",
        native_options,
        Box::new(|cc| Ok(Box::new(OpenCircuitApp::new(cc)))),
    )
}
