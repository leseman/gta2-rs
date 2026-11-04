//! First step of the Rust rebuild of the GTA2 *game* (NOT the manager).
//!
//! Placeholder — the first screen of the game: the intro menu with the three
//! options Play / Options / Quit. The button labels are **language dependent**,
//! read from the original game's `data/<lang>.gxt` GXT files (the same files
//! the original `gta2.exe` loads via `FUN_00411468`).
//!
//! GXT container format (reverse engineered, see notes/gta2-re.md §10):
//!   magic "GBL<c>" (c = language char), then
//!   "TKEY" + u32 size  +  N records of { u32 data_offset, char key[8] }
//!   "TDAT" + u32 size  +  N null-terminated UTF-16LE strings
//!   Each record's `data_offset` is relative to the start of the TDAT string
//!   payload (i.e. absolute string offset = TDAT_payload_start + data_offset).
//!
//! The manager passes `--settings <gta2.toml>` (for the persisted language)
//! and `--game-root <dir>` (to locate `data/<lang>.gxt`).
//!
//! Step 2 will replace the placeholder buttons with real behaviour.

use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A loaded GXT file: key -> translated string.
struct Gxt {
    strings: HashMap<String, String>,
}

impl Gxt {
    /// Load a GXT file from `path`. Returns None if the file is missing or
    /// not a recognizable GXT container.
    fn load(path: &Path) -> Option<Self> {
        let data = std::fs::read(path).ok()?;
        if data.len() < 12 || &data[0..3] != b"GBL" {
            return None;
        }

        // --- TKEY index ---
        let tkey_pos = data.windows(4).position(|w| w == b"TKEY")?;
        let tsize = u32::from_le_bytes(data[tkey_pos + 4..tkey_pos + 8].try_into().ok()?) as usize;
        let mut off = tkey_pos + 8;
        let mut records: Vec<(u32, String)> = Vec::with_capacity(tsize / 12);
        for _ in 0..tsize / 12 {
            if off + 12 > data.len() {
                break;
            }
            let doff = u32::from_le_bytes(data[off..off + 4].try_into().ok()?);
            let key = String::from_utf8_lossy(&data[off + 4..off + 12])
                .trim_end_matches('\0')
                .to_string();
            records.push((doff, key));
            off += 12;
        }

        // --- TDAT string payload ---
        let tdat_pos = data.windows(4).position(|w| w == b"TDAT")?;
        let base = (tdat_pos + 8) as u32; // start of string data

        let mut strings = HashMap::with_capacity(records.len());
        for (doff, key) in records {
            let s = read_ustring(&data, (base + doff) as usize);
            if !s.is_empty() {
                strings.insert(key, s);
            }
        }

        Some(Self { strings })
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.strings.get(key).map(|s| s.as_str())
    }
}

/// Read a null-terminated UTF-16LE string starting at `at`.
fn read_ustring(data: &[u8], mut at: usize) -> String {
    let mut chars = Vec::new();
    while at + 2 <= data.len() {
        let c = u16::from_le_bytes([data[at], data[at + 1]]);
        at += 2;
        if c == 0 {
            break;
        }
        chars.push(c);
    }
    String::from_utf16(&chars).unwrap_or_else(|_| String::new())
}

/// Persisted video settings, read from the manager's `gta2.toml` so the game
/// can echo back what the manager configured.
struct Persisted {
    language: char,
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
    fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let doc: toml::Value = text
            .parse()
            .unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
        let table = doc.as_table().cloned().unwrap_or_default();
        let option = table
            .get("option")
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default();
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
        let get_bool = |k: &str, d: bool| {
            video.get(k).and_then(|v| v.as_bool()).unwrap_or(d)
        };
        let language = option
            .get("language")
            .and_then(|v| v.as_str())
            .map(|s| s.chars().next().unwrap_or('e'))
            .unwrap_or('e');
        Persisted {
            language,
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
    gxt: Gxt,
    language: char,
    persisted: Persisted,
    status: String,
}

impl GameApp {
    fn new(settings_path: &Path, game_root: &Path) -> Self {
        let persisted = Persisted::load(settings_path);
        let language = persisted.language;

        // Load the original game's text file for this language: data/<c>.gxt.
        // Fall back to English, then to an empty GXT if unavailable.
        let gxt_path = game_root.join(format!("data/{}.gxt", language));
        let gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&game_root.join("data/e.gxt")))
            .unwrap_or_default();

        GameApp {
            gxt,
            language,
            persisted,
            status: "".into(),
        }
    }

    fn label(&self, key: &str, fallback: &str) -> String {
        self.gxt.get(key).unwrap_or(fallback).to_string()
    }
}

impl Default for Gxt {
    fn default() -> Self {
        Self {
            strings: HashMap::new(),
        }
    }
}

impl eframe::App for GameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(28.0);
            ui.heading(&self.label("gta2", "GTA2"));
            ui.add_space(18.0);

            if ui.button(&self.label("play", "Play")).clicked() {
                self.status = "Play — not implemented yet".into();
            }
            if ui.button(&self.label("options", "Options")).clicked() {
                self.status = "Options — not implemented yet".into();
            }
            if ui.button(&self.label("quit", "Quit")).clicked() {
                std::process::exit(0);
            }

            ui.add_space(16.0);
            ui.label(egui::RichText::new(&self.status).weak());
            ui.add_space(8.0);
            ui.weak(format!(
                "language: {} ({}.gxt)  |  settings: lighting={} gamma={} \
                 max_frame_rate={} start_mode={} full={}x{} window={}x{}",
                self.language,
                self.language,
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
    let game_root = game_root.unwrap_or_else(|| PathBuf::from("."));

    let app = GameApp::new(&settings_path, &game_root);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2")
            .with_inner_size([460.0, 360.0]),
        ..Default::default()
    };
    let _ = eframe::run_native("GTA2", native, Box::new(|_cc| Ok(Box::new(app))));
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data";

    #[test]
    fn gxt_parses_english_menu_keys() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
        assert_eq!(gxt.get("play"), Some("PLAY"));
        assert_eq!(gxt.get("options"), Some("OPTIONS"));
        assert_eq!(gxt.get("quit"), Some("QUIT"));
    }

    #[test]
    fn gxt_french_translations() {
        let fr = Gxt::load(Path::new(&format!("{DATA}/f.gxt"))).expect("f.gxt loads");
        assert_eq!(fr.get("play"), Some("JOUER"));
        assert_eq!(fr.get("options"), Some("OPTIONS"));
        assert_eq!(fr.get("quit"), Some("QUITTER"));
    }

    #[test]
    fn gxt_bob_e_frontend_keys() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/bob_e.gxt"))).expect("bob_e.gxt loads");
        assert_eq!(gxt.get("quit"), Some("Quit"));
        assert_eq!(gxt.get("welcome"), Some("Welcome"));
        assert_eq!(gxt.get("domovie"), Some("Play Movie"));
    }

    #[test]
    fn gxt_missing_file_is_empty() {
        let gxt = Gxt::load(Path::new("/nonexistent/data/nope.gxt"));
        assert!(gxt.is_none());
    }

    #[test]
    fn gxt_unknown_magic_is_none() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/downtown-6p.mmp")));
        assert!(gxt.is_none());
    }
}
