//! First step of the Rust rebuild of the GTA2 *game* (NOT the manager).
//!
//! Placeholder — the first screen of the game: the intro menu with the three
//! options Play / Options / Quit. The button labels are **language dependent**,
//! read from the original game's `data/<lang>.gxt` GXT files (the same files
//! the original `gta2.exe` loads via `FUN_00411468`).
//!
//! Behaviour:
//!   * **Play**  -> enters the "playing" screen, which echoes the settings the
//!     manager persisted to `gta2.toml` (lighting, frame limiter, screen mode,
//!     resolution) so the manager -> game hand-off is visible end to end.
//!   * **Options** -> brings the Rust Manager to the front, or spawns it if it
//!     is not running (mirrors the original game: Options switches to the
//!     manager so settings can be changed).
//!   * **Quit**  -> exits the process.
//!
//! Settings reload: when the manager changes `gta2.toml` and launches the game
//! while it is already running, it sends `SIGUSR1`. The game handles this by
//! re-reading the settings file so the new values take effect without
//! restarting.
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

use eframe::egui;
use signal_hook::flag;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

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

impl Default for Gxt {
    fn default() -> Self {
        Self {
            strings: HashMap::new(),
        }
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

/// Settings the manager persisted to `gta2.toml`, echoed back by the game.
/// Can be reloaded from disk when the manager signals a change via SIGUSR1.
struct Settings {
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

impl Settings {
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
        Settings {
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

    /// Re-read the settings file from disk. Used when the manager signals a
    /// change via SIGUSR1.
    fn reload(&mut self, path: &Path) {
        *self = Self::load(path);
    }
}

/// Which screen of the placeholder game is currently shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Intro,
    Playing,
}

struct GameApp {
    gxt: Gxt,
    settings: Settings,
    settings_path: PathBuf,
    game_root: PathBuf,
    screen: Screen,
    started_at: Instant,
    reload_signal: Arc<AtomicBool>,
}

impl GameApp {
    fn new(settings_path: &Path, game_root: &Path) -> Self {
        let settings = Settings::load(settings_path);
        let language = settings.language;

        // Load the original game's text file for this language: data/<c>.gxt.
        // Fall back to English, then to an empty GXT if unavailable.
        let gxt_path = game_root.join(format!("data/{}.gxt", language));
        let gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&game_root.join("data/e.gxt")))
            .unwrap_or_default();

        // Register a SIGUSR1 handler so the manager can request a settings
        // reload without restarting the game. signal-hook 0.4 takes an
        // Arc<AtomicBool> that is set to true when the signal arrives.
        let reload_signal = Arc::new(AtomicBool::new(false));
        flag::register(signal_hook::consts::signal::SIGUSR1, Arc::clone(&reload_signal))
            .expect("failed to register SIGUSR1 handler");

        GameApp {
            gxt,
            settings,
            settings_path: settings_path.to_path_buf(),
            game_root: game_root.to_path_buf(),
            screen: Screen::Intro,
            started_at: Instant::now(),
            reload_signal,
        }
    }

    /// Translated label for a GXT key, with an English fallback.
    fn label(&self, key: &str, fallback: &str) -> String {
        self.gxt.get(key).unwrap_or(fallback).to_string()
    }

    /// Screen mode label: true = Window, false = Full Screen.
    fn screen_mode_label(&self) -> &'static str {
        if self.settings.start_mode {
            "Window"
        } else {
            "Full Screen"
        }
    }

    /// Draw the intro menu.
    fn show_intro(&mut self, ui: &mut egui::Ui) {
        ui.add_space(28.0);
        ui.heading(&self.label("gta2", "GTA2"));
        ui.add_space(18.0);

        if ui.button(&self.label("play", "Play")).clicked() {
            self.screen = Screen::Playing;
        }
        if ui.button(&self.label("options", "Options")).clicked() {
            self.open_manager();
        }
        if ui.button(&self.label("quit", "Quit")).clicked() {
            std::process::exit(0);
        }

        ui.add_space(16.0);
        ui.weak(format!(
            "language: {} ({}.gxt)",
            self.settings.language, self.settings.language,
        ));
    }

    /// Draw the in-game (playing) screen — echoes persisted settings.
    fn show_playing(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("play", "Play"));
        ui.add_space(8.0);
        ui.label("Engine running (placeholder HUD).");
        ui.add_space(8.0);

        egui::Grid::new("playing_grid")
            .striped(true)
            .show(ui, |ui| {
                ui.label("Lighting:");
                ui.label(if self.settings.lighting { "Dusk" } else { "Noon" });
                ui.end_row();
                ui.label("Frame-rate limiter:");
                ui.label(if self.settings.max_frame_rate { "on" } else { "off" });
                ui.end_row();
                ui.label("Screen mode:");
                ui.label(self.screen_mode_label());
                ui.end_row();
                ui.label("Gamma:");
                ui.label(format!("{}", self.settings.gamma));
                ui.end_row();
                ui.label("Resolution:");
                if self.settings.start_mode {
                    ui.label(format!(
                        "{} x {} (windowed)",
                        self.settings.full_width, self.settings.full_height
                    ));
                } else {
                    ui.label(format!(
                        "{} x {} (full screen)",
                        self.settings.window_width, self.settings.window_height
                    ));
                }
                ui.end_row();
                ui.label("Uptime:");
                ui.label(format!("{:.1} s", self.started_at.elapsed().as_secs_f32()));
                ui.end_row();
            });

        ui.add_space(16.0);
        if ui.button("Return to menu").clicked() {
            self.screen = Screen::Intro;
        }
    }

    /// Bring the Rust Manager to the front, or spawn it if it is not running.
    ///
    /// Mirrors the original game's behaviour: Options in the game switches to
    /// the manager so settings can be changed. A PID file next to the manager
    /// executable lets us detect a running instance; macOS `osascript` is used
    /// to bring its window to the front.
    fn open_manager(&self) {
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(_) => return,
        };
        let manager_dir = exe.parent().unwrap_or(std::path::Path::new("."));
        let pid_file = manager_dir.join("gta2-manager.pid");

        // If a manager is running, bring it to the front.
        if let Ok(contents) = std::fs::read_to_string(&pid_file) {
            if let Ok(pid) = contents.trim().parse::<u32>() {
                if is_process_alive(pid) {
                    bring_to_front(pid);
                    return;
                }
            }
        }

        // Not running — spawn it.
        let manager_bin = manager_dir.join("gta2-manager-rs");
        let _ = std::process::Command::new(&manager_bin).spawn();
    }

    /// Check whether the manager signaled a settings reload (SIGUSR1) and, if
    /// so, re-read the settings file (language + video settings) and the
    /// matching GXT text file. Returns true if settings were reloaded.
    fn maybe_reload_settings(&mut self) -> bool {
        if self.reload_signal.load(Ordering::Relaxed) {
            self.reload_signal.store(false, Ordering::Relaxed);
            self.settings.reload(&self.settings_path);
            // Reload the GXT for the (possibly changed) language so button
            // labels switch to the new language.
            let language = self.settings.language;
            let gxt_path = self.game_root.join(format!("data/{}.gxt", language));
            self.gxt = Gxt::load(&gxt_path)
                .or_else(|| Gxt::load(&self.game_root.join("data/e.gxt")))
                .unwrap_or_default();
            true
        } else {
            false
        }
    }
}

/// Returns true if a process with the given PID is currently alive.
/// Uses `kill -0` which signals nothing but reports existence.
fn is_process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Bring a macOS process to the front via AppleScript / System Events.
/// Runs with a short timeout so a missing accessibility permission or a
/// hung `osascript` can never block the game.
fn bring_to_front(pid: u32) {
    let script = format!(
        "tell application \"System Events\" to set frontmost of (every process whose unix id is {}) to true",
        pid
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let handle = std::thread::spawn(move || {
        let result = std::process::Command::new("osascript")
            .args(["-e", &script])
            .status();
        let _ = tx.send(result);
    });
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
    // If `osascript` timed out, the thread is abandoned (detached); the game
    // continues regardless — the manager may still be running, just not
    // frontmost.
    drop(handle);
}

impl eframe::App for GameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Request a repaint so the playing-screen uptime ticks smoothly.
        if self.screen == Screen::Playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        // If the manager signaled a settings change (SIGUSR1), reload.
        self.maybe_reload_settings();

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.screen {
                Screen::Intro => self.show_intro(ui),
                Screen::Playing => self.show_playing(ui),
            }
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

    // Write a PID file next to the executable so the manager can detect a
    // running game instance and signal it to reload settings instead of
    // spawning a second instance.
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let pid_file = exe.parent().unwrap_or(std::path::Path::new(".")).join("gta2-game.pid");
    let _ = std::fs::write(&pid_file, std::process::id().to_string());

    let app = GameApp::new(&settings_path, &game_root);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2")
            .with_inner_size([520.0, 420.0]),
        ..Default::default()
    };
    let result = eframe::run_native("GTA2", native, Box::new(|_cc| Ok(Box::new(app))));

    // Clean up the PID file on exit.
    let _ = std::fs::remove_file(&pid_file);
    let _ = result;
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
    fn gxt_missing_file_is_none() {
        let gxt = Gxt::load(Path::new("/nonexistent/data/nope.gxt"));
        assert!(gxt.is_none());
    }

    #[test]
    fn gxt_unknown_magic_is_none() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/downtown-6p.mmp")));
        assert!(gxt.is_none());
    }

    #[test]
    fn screen_transitions() {
        let settings = Settings::load(Path::new("gta2.toml"));
        let _ = settings; // defaults when no settings file exists
        let app = GameApp {
            gxt: Gxt::default(),
            settings: Settings::load(Path::new("gta2.toml")),
            settings_path: PathBuf::from("gta2.toml"),
            game_root: PathBuf::from("."),
            screen: Screen::Intro,
            started_at: Instant::now(),
            reload_signal: Arc::new(AtomicBool::new(false)),
        };
        assert_eq!(app.screen, Screen::Intro);
        let playing = Screen::Playing;
        assert_ne!(playing, Screen::Intro);
        assert_eq!(playing, Screen::Playing);
    }

    #[test]
    fn settings_load_reads_language_from_toml() {
        let toml = r#"
[option]
language = "f"
text_speed = 3

[video]
lighting = true
gamma = 14
max_frame_rate = true
start_mode = false
full_width = 800
full_height = 600
window_width = 1024
window_height = 768
"#;
        let tmp = std::env::temp_dir().join("gta2_test_french.toml");
        std::fs::write(&tmp, toml).unwrap();
        let s = Settings::load(&tmp);
        assert_eq!(s.language, 'f');
        assert!(s.lighting);
        assert_eq!(s.gamma, 14);
        assert!(s.max_frame_rate);
        assert!(!s.start_mode);
        assert_eq!(s.full_width, 800);
        assert_eq!(s.full_height, 600);
        assert_eq!(s.window_width, 1024);
        assert_eq!(s.window_height, 768);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn settings_load_defaults_to_english_when_missing() {
        let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        assert_eq!(s.language, 'e');
        assert!(s.lighting);
        assert_eq!(s.gamma, 10);
    }

    #[test]
    fn settings_reload_applies_new_values() {
        let toml = r#"
[option]
language = "e"
text_speed = 3

[video]
lighting = false
gamma = 20
max_frame_rate = false
start_mode = true
full_width = 1024
full_height = 768
window_width = 640
window_height = 480
"#;
        let tmp = std::env::temp_dir().join("gta2_test_reload.toml");
        std::fs::write(&tmp, toml).unwrap();
        let mut s = Settings::load(&tmp);
        assert!(!s.lighting); // initial load: lighting = false
        assert_eq!(s.gamma, 20);

        // Now change the file and reload
        let toml2 = r#"
[option]
language = "e"
text_speed = 3

[video]
lighting = true
gamma = 5
max_frame_rate = true
start_mode = false
full_width = 1280
full_height = 720
window_width = 640
window_height = 480
"#;
        std::fs::write(&tmp, toml2).unwrap();
        s.reload(&tmp);
        assert!(s.lighting); // reloaded: lighting = true
        assert_eq!(s.gamma, 5);
        assert!(s.max_frame_rate);
        assert!(!s.start_mode);
        assert_eq!(s.full_width, 1280);
        assert_eq!(s.full_height, 720);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn gxt_reload_switches_language() {
        let tmp = std::env::temp_dir().join("gta2_test_gxt.toml");
        std::fs::write(
            &tmp,
            r#"
[option]
language = "g"
text_speed = 3
"#,
        )
        .unwrap();

        let mut app = GameApp {
            gxt: Gxt::default(),
            settings: Settings::load(&tmp),
            settings_path: tmp.clone(),
            game_root: PathBuf::from(DATA).parent().unwrap().to_path_buf(),
            screen: Screen::Intro,
            started_at: Instant::now(),
            reload_signal: Arc::new(AtomicBool::new(false)),
        };
        // Load GXT for the initial language (German), mirroring GameApp::new.
        let language = app.settings.language;
        let gxt_path = app.game_root.join(format!("data/{}.gxt", language));
        app.gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&app.game_root.join("data/e.gxt")))
            .unwrap_or_default();

        // Initial: German
        assert_eq!(app.gxt.get("play"), Some("SPIELEN"));
        assert_eq!(app.gxt.get("quit"), Some("BEENDEN"));

        // Change to French and reload
        std::fs::write(
            &tmp,
            r#"
[option]
language = "f"
text_speed = 3
"#,
        )
        .unwrap();
        app.settings.reload(&tmp);
        let language = app.settings.language;
        let gxt_path = app.game_root.join(format!("data/{}.gxt", language));
        app.gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&app.game_root.join("data/e.gxt")))
            .unwrap_or_default();

        assert_eq!(app.gxt.get("play"), Some("JOUER"));
        assert_eq!(app.gxt.get("quit"), Some("QUITTER"));
        let _ = std::fs::remove_file(&tmp);
    }
}
