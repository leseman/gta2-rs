//! The GTA2 game binary.
//!
//! The game itself lives in the library (`gta2_rs::game`); this is only
//! the entry point: it reads the command line, finds the game data and
//! opens the window.

use std::path::PathBuf;

use eframe::egui;
use gta2_rs::game::{app_icon, load_font, GameApp};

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
        gta2_rs::game::probe_game_root(std::path::Path::new("."))
    });
    eprintln!("gta2: game_root = {}", game_root.display());

    let app = GameApp::new(&settings_path, &game_root);
    // The window starts maximized - the same as the zoom of the green button
    // of a macOS window - so the game fills the screen.  Un-maximizing it
    // brings it back to the 640x480 of the original game.
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("GTA2")
        .with_inner_size([640.0, 480.0])
        .with_maximized(true);
    // The artwork of the GTA2 box is the icon of the window and of the dock.
    if let Some(icon) = app_icon() {
        viewport = viewport.with_icon(icon);
    }
    let native = eframe::NativeOptions {
        viewport,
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
