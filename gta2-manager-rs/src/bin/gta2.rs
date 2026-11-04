//! First step of the Rust rebuild of the GTA2 *game* (NOT the manager).
//!
//! Placeholder — the first screen of the game: the intro menu with the three
//! options Play / Options / Quit.
//!
//! Also reads the persisted settings file (`--settings PATH`, resolved from
//! the manager with the same shape as the manager's `gta2.toml` — see
//! `settings.rs` in the manager) and displays the key Video values on the
//! screen, so the manager -> game settings hand-off is visible end to end.
//!
//! Step 2 will replace the placeholder buttons with the real behaviour
//! (Play -> start/continue the engine loop, Options -> options UI, Quit ->
//! exit). Everything here is intentionally empty scaffolding.

use eframe::egui;
use std::path::PathBuf;

struct Persisted {
    lighting: bool,
    gamma: u32,
    max_frame_rate: bool,
    start_mode: bool,
    full_width: u32,
    full_height: u32,
    window_width: u32,
    window_height: u32,
}

impl Persisted {
    fn load(path: &std::path::Path) -> Persisted {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let doc: toml::Value = text
            .parse()
            .unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
        let table = doc.as_table().cloned().unwrap_or_default();
        let video = table
            .get("video")
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default();
        let get_u32 = |k: &str, d: u32| {
            video
                .get(k)
                .and_then(|v| v.as_integer())
                .map(|n| n as u32)
                .unwrap_or(d)
        };
        let get_bool = |k: &str, d: bool| video.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
        Persisted {
            lighting: get_bool("lighting", true),
            gamma: get_u32("gamma", 10),
            max_frame_rate: get_bool("max_frame_rate", true),
            start_mode: get_bool("start_mode", true),
            full_width: get_u32("full_width", 640),
            full_height: get_u32("full_height", 480),
            window_width: get_u32("window_width", 640),
            window_height: get_u32("window_height", 480),
        }
    }
}

struct GameApp {
    status: String,
    persisted: Persisted,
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
            ui.add_space(8.0);
            ui.weak(format!(
                "settings: lighting={} gamma={} max_frame_rate={} start_mode={} \
                 full={}x{} window={}x{}",
                self.persisted.lighting,
                self.persisted.gamma,
                self.persisted.max_frame_rate,
                self.persisted.start_mode,
                self.persisted.full_width,
                self.persisted.full_height,
                self.persisted.window_width,
                self.persisted.window_height,
            ));
        });
    }
}

fn main() {
    let mut settings_path: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--settings" {
            if let Some(v) = args.next() {
                settings_path = Some(PathBuf::from(v));
            }
        }
    }
    let path = settings_path.unwrap_or_else(|| PathBuf::from("gta2.toml"));
    let app = GameApp {
        status: "intro screen placeholder".into(),
        persisted: Persisted::load(&path),
    };
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2")
            .with_inner_size([420.0, 340.0]),
        ..Default::default()
    };
    let _ = eframe::run_native(
        "GTA2",
        native,
        Box::new(|_cc| Ok(Box::new(app))),
    );
}
