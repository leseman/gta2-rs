//! The GTA2 game binary.
//!
//! The game itself lives in the library (`gta2_rs::game`); this is only
//! the entry point: it reads the command line, finds the game data and
//! opens the window.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui;
use gta2_rs::game::GameApp;

fn main() {
    let mut settings_path: Option<PathBuf> = None;
    let mut game_root: Option<PathBuf> = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--settings" => {
                if let Some(v) = args.next() {
                    settings_path = Some(PathBuf::from(v));
                }
            }
            "--game-root" => {
                if let Some(v) = args.next() {
                    game_root = Some(PathBuf::from(v));
                }
            }
            _ => {}
        }
    }
    let settings_path = settings_path.unwrap_or_else(|| PathBuf::from("gta2.toml"));
    let game_root = game_root.unwrap_or_else(|| {
        // Probe for GTA2 install: cwd, cwd/GTA2, cwd/GTA 2
        let here = std::path::Path::new(".");
        let cands = [here.to_path_buf(), here.join("GTA2"), here.join("GTA 2")];
        let mut chosen = here.to_path_buf();
        for c in &cands {
            if c.join("data").is_dir() {
                chosen = c.clone();
                break;
            }
        }
        chosen
    });
    eprintln!("gta2: game_root = {}", game_root.display());

    let app = GameApp::new(&settings_path, &game_root);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2")
            .with_inner_size([640.0, 480.0]),
        ..Default::default()
    };

    let font_data = load_font();
    let result = eframe::run_native(
        "GTA2",
        native,
        Box::new(move |cc| {
            if let Some(fonts) = font_data {
                cc.egui_ctx.set_fonts(fonts);
            }
            Ok(Box::new(app))
        }),
    );

    let _ = result;
}

/// Load MicrogrammaD-Bold.ttf font from cwd, next to the executable,
/// or in the gta2-rs directory.
/// Returns egui::FontDefinitions with the font registered as "microgramma".
fn load_font() -> Option<eframe::egui::FontDefinitions> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let candidates: Vec<PathBuf> = vec![
        exe_dir.join("MicrogrammaD-Bold.ttf"),
        exe_dir.join("gta2-rs").join("MicrogrammaD-Bold.ttf"),
        PathBuf::from("MicrogrammaD-Bold.ttf"),
        PathBuf::from("gta2-rs/MicrogrammaD-Bold.ttf"),
    ];

    for path in &candidates {
        if path.exists() {
            if let Ok(font_bytes) = std::fs::read(path) {
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "microgramma".to_string(),
                    Arc::new(egui::FontData::from_owned(font_bytes)),
                );
                fonts.families.insert(
                    egui::FontFamily::Proportional,
                    vec!["microgramma".to_string()],
                );
                eprintln!("gta2: loaded font from {}", path.display());
                return Some(fonts);
            }
        }
    }
    None
}
