//! First step of the Rust rebuild of the GTA2 *game* (NOT the manager).
//!
//! Placeholder — the first screen of the game: the intro menu with the three
//! options Play / Options / Quit.
//!
//! Step 2 will replace the placeholder buttons with the real behaviour
//! (Play -> start/continue the engine loop, Options -> options UI, Quit ->
//! exit). Everything here is intentionally empty scaffolding.

use eframe::egui;

struct GameApp {
    status: String,
}

impl eframe::App for GameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(28.0);
            ui.heading("GTA2");
            ui.add_space(18.0);
            if ui.button("Play").clicked() {
                self.status = "Play — not implemented yet".into();
            }
            if ui.button("Options").clicked() {
                self.status = "Options — not implemented yet".into();
            }
            if ui.button("Quit").clicked() {
                std::process::exit(0);
            }
            ui.add_space(16.0);
            ui.label(egui::RichText::new(&self.status).weak());
        });
    }
}

fn main() {
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2")
            .with_inner_size([420.0, 340.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "GTA2",
        native,
        Box::new(|_cc| Ok(Box::new(GameApp { status: "intro screen placeholder".into() }))),
    );
}
