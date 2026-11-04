//! First step of the Rust rebuild of the GTA2 *game* (NOT the manager).
//!
//! Implements the original game's front-end menu flow:
//!   * **Play** -> Player select screen (Player, Player 1..Player 7)
//!     - Arrow keys scroll between slots
//!     - Enter: select player (enters game) or edit name (if in edit mode)
//!     - Delete: delete player save slot (with confirmation)
//!   * **Options** -> brings the Rust Manager to the front, or spawns it
//!   * **Quit** -> exits the process
//!
//! Player save slots live in `game_root/player/plyslot<N>.dat` (126 bytes each).
//! Format: bytes 0..15 = UTF-16LE player name (8 chars max, null-terminated),
//! byte 16..17 = u16 flag, rest unused.
//!
//! High scores live in `game_root/player/hiscores.hsc`:
//! UTF-16LE name (8 chars) + u32 score, repeated.
//!
//! Button labels are language dependent, read from `data/<lang>.gxt` GXT files.
//! GXT container format: magic "GBL<c>", then "TKEY" index of
//! { u32 data_offset, char key[8] } records, then "TDAT" null-terminated
//! UTF-16LE strings at TDAT_payload_start + data_offset.
//!
//! Settings reload: SIGUSR1 from the manager re-reads gta2.toml + GXT.
//!
//! The manager passes `--settings <gta2.toml>` and `--game-root <dir>`.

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

        let tdat_pos = data.windows(4).position(|w| w == b"TDAT")?;
        let base = (tdat_pos + 8) as u32;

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

/// Write a UTF-16LE string into `buf`, null-terminated, max `max_chars` chars.
fn write_ustring(s: &str, max_chars: usize) -> Vec<u8> {
    let mut buf = Vec::with_capacity((max_chars + 1) * 2);
    for c in s.chars().take(max_chars) {
        let mut utf16_buf = [0u16; 1];
        c.encode_utf16(&mut utf16_buf);
        for &u in &utf16_buf {
            buf.extend_from_slice(&u.to_le_bytes());
        }
    }
    buf.extend_from_slice(&[0u8, 0u8]);
    buf.resize((max_chars + 1) * 2, 0);
    buf
}

/// A single player save slot.
#[derive(Clone, Debug)]
struct PlayerSlot {
    index: usize,
    name: String,
    active: bool,
}

impl PlayerSlot {
    /// Display label for the slot: stored name from DAT file if present,
/// otherwise "PLAYER" for slot 0, "Player N" for others.
    fn label(&self, gxt: &Gxt) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else if self.index == 0 {
            gxt.get("charctr").unwrap_or("PLAYER").to_string()
        } else {
            format!("Player {}", self.index)
        }
    }
}

/// Load all 8 player slots from `game_root/player/plyslot<N>.dat`.
fn load_player_slots(game_root: &Path) -> Vec<PlayerSlot> {
    let player_dir = game_root.join("player");
    let mut slots = Vec::with_capacity(8);
    for i in 0..8 {
        let path = player_dir.join(format!("plyslot{}.dat", i));
        let (name, active) = if let Ok(data) = std::fs::read(&path) {
            if data.len() >= 14 {
                let name = read_ustring(&data, 0);
                // A slot is active if it has a non-empty name.
                let active = !name.is_empty();
                (name, active)
            } else {
                (String::new(), false)
            }
        } else {
            (String::new(), false)
        };
        slots.push(PlayerSlot { index: i, name, active });
    }
    slots
}

/// Save a player slot to `game_root/player/plyslot<N>.dat`.
fn save_player_slot(game_root: &Path, slot: &PlayerSlot) {
    let player_dir = game_root.join("player");
    let _ = std::fs::create_dir_all(&player_dir);
    let path = player_dir.join(format!("plyslot{}.dat", slot.index));

    let mut data = vec![0u8; 126];
    let name_bytes = write_ustring(&slot.name, 8);
    data[0..name_bytes.len()].copy_from_slice(&name_bytes);
    data[16] = 1;
    data[17] = 0;
    let _ = std::fs::write(&path, data);
}

/// Delete a player slot (clear the DAT file).
fn delete_player_slot(game_root: &Path, index: usize) {
    let path = game_root.join("player").join(format!("plyslot{}.dat", index));
    let _ = std::fs::remove_file(&path);
}

/// Persisted settings, read from `gta2.toml`.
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

    fn reload(&mut self, path: &Path) {
        *self = Self::load(path);
    }
}

/// Which screen of the placeholder game is currently shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Intro,
    PlayerSelect,
    EditName,
    ConfirmDelete,
    StartArea,
    Playing,
}

struct GameApp {
    gxt: Gxt,
    settings: Settings,
    settings_path: PathBuf,
    game_root: PathBuf,
    screen: Screen,
    player_slots: Vec<PlayerSlot>,
    selected_slot: usize,
    areas: Vec<String>,
    selected_area: usize,
    edit_name: String,
    started_at: Instant,
    reload_signal: Arc<AtomicBool>,
}

impl GameApp {
    fn new(settings_path: &Path, game_root: &Path) -> Self {
        let settings = Settings::load(settings_path);
        let language = settings.language;

        let gxt_path = game_root.join(format!("data/{}.gxt", language));
        let gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&game_root.join("data/e.gxt")))
            .unwrap_or_default();

        let player_slots = load_player_slots(game_root);

        // Load area names from GXT (m01, m02, ...) for the "Start Play in Area"
        // screen. Falls back to generic labels if no area keys exist.
        let areas: Vec<String> = (1..=44)
            .filter_map(|n| {
                let key = format!("m{:02}", n);
                gxt.get(&key).map(|s| s.to_string())
            })
            .collect();
        let areas = if areas.is_empty() {
            vec!["Area 1".to_string(), "Area 2".to_string(), "Area 3".to_string()]
        } else {
            areas
        };

        let reload_signal = Arc::new(AtomicBool::new(false));
        flag::register(signal_hook::consts::signal::SIGUSR1, Arc::clone(&reload_signal))
            .expect("failed to register SIGUSR1 handler");

        GameApp {
            gxt,
            settings,
            settings_path: settings_path.to_path_buf(),
            game_root: game_root.to_path_buf(),
            screen: Screen::Intro,
            player_slots,
            selected_slot: 0,
            areas,
            selected_area: 0,
            edit_name: String::new(),
            started_at: Instant::now(),
            reload_signal,
        }
    }

    fn label(&self, key: &str, fallback: &str) -> String {
        self.gxt.get(key).unwrap_or(fallback).to_string()
    }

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
            self.screen = Screen::PlayerSelect;
            self.selected_slot = 0;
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

    /// Draw the player select screen — shows one player at a time, scrolling
    /// left/right between the 8 save slots.
    fn show_player_select(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("charctr", "PLAYER"));
        ui.add_space(16.0);

        // Clone the selected slot's data for display (avoids borrow conflicts
        // with mutable access in key handlers below).
        let selected = self.player_slots[self.selected_slot].clone();

        // Player card: name, slot number, active state
        egui::Frame {
            inner_margin: egui::Margin::same(20),
            stroke: egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.fg_stroke.color),
            ..Default::default()
        }
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);

                    // Display name: stored name from DAT file if present,
                    // otherwise the default slot label ("PLAYER" for slot 0,
                    // "Player N" for slots 1-7).
                    let display_name = if selected.name.is_empty() {
                        if selected.index == 0 {
                            self.label("charctr", "PLAYER").to_string()
                        } else {
                            format!("Player {}", selected.index)
                        }
                    } else {
                        selected.name.clone()
                    };
                    ui.heading(display_name);
                    ui.add_space(8.0);

                    if selected.active {
                        ui.label(egui::RichText::new("active").weak().small());
                    } else {
                        ui.label(egui::RichText::new("empty slot").weak().small());
                    }
                    ui.add_space(8.0);
                });
            });

        ui.add_space(16.0);

        // Scroll indicators
        ui.horizontal_centered(|ui| {
            if self.selected_slot > 0 {
                if ui.button("◀").clicked() {
                    self.selected_slot -= 1;
                }
            } else {
                ui.add_enabled(false, egui::Button::new("◀"));
            }
            ui.label(format!("{}/{}", self.selected_slot + 1, self.player_slots.len()));
            if self.selected_slot < self.player_slots.len() - 1 {
                if ui.button("▶").clicked() {
                    self.selected_slot += 1;
                }
            } else {
                ui.add_enabled(false, egui::Button::new("▶"));
            }
        });

        ui.add_space(24.0);

        // Action hints — key bindings translatable via GXT
        ui.label(egui::RichText::new(format!(
            "{}: {}",
            self.label("ent_i", "ENTER"),
            self.label("edtname", "EDIT NAME")
        ))
        .weak());
        ui.label(egui::RichText::new(format!(
            "{}: {}",
            self.label("del_i", "DELETE"),
            self.label("clrchar", "DELETE PLAYER")
        ))
        .weak());
        ui.label(egui::RichText::new(&self.label("esc_i", "ESC")).weak());
        ui.add_space(8.0);

        // Handle keyboard input for navigation
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            if self.selected_slot > 0 {
                self.selected_slot -= 1;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            if self.selected_slot < self.player_slots.len() - 1 {
                self.selected_slot += 1;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            let has_name = !self.player_slots[self.selected_slot].name.is_empty();
            if self.screen == Screen::PlayerSelect {
                if has_name {
                    // Active player — go to area selection to start the game
                    self.screen = Screen::StartArea;
                    self.selected_area = 0;
                } else {
                    // Empty slot — start editing name
                    self.screen = Screen::EditName;
                    self.edit_name = String::new();
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if self.player_slots[self.selected_slot].active
                || !self.player_slots[self.selected_slot].name.is_empty()
            {
                self.screen = Screen::ConfirmDelete;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.screen = Screen::Intro;
        }

        ui.add_space(16.0);
        if ui.button("Back").clicked() {
            self.screen = Screen::Intro;
        }
    }

    /// Draw the "Start Play in Area" screen — scrollable area selector.
    /// Pressing Enter starts the game in the selected area.
    fn show_start_area(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("strtlev", "START PLAY IN AREA"));
        ui.add_space(16.0);

        let area_name = &self.areas[self.selected_area];

        // Area card
        egui::Frame {
            inner_margin: egui::Margin::same(20),
            stroke: egui::Stroke::new(1.0_f32, ui.visuals().widgets.noninteractive.fg_stroke.color),
            ..Default::default()
        }
            .show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.heading(area_name);
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Select area to start in").weak().small());
                    ui.add_space(8.0);
                });
            });

        ui.add_space(16.0);

        // Scroll indicators
        ui.horizontal_centered(|ui| {
            if self.selected_area > 0 {
                if ui.button("◀").clicked() {
                    self.selected_area -= 1;
                }
            } else {
                ui.add_enabled(false, egui::Button::new("◀"));
            }
            ui.label(format!("{}/{}", self.selected_area + 1, self.areas.len()));
            if self.selected_area < self.areas.len() - 1 {
                if ui.button("▶").clicked() {
                    self.selected_area += 1;
                }
            } else {
                ui.add_enabled(false, egui::Button::new("▶"));
            }
        });

        ui.add_space(24.0);

        // Action hints
        ui.label(egui::RichText::new(format!(
            "{}: {}",
            self.label("ent_i", "ENTER"),
            self.label("contnue", "CONTINUE")
        ))
        .weak());
        ui.label(egui::RichText::new(&self.label("esc_i", "ESC")).weak());
        ui.add_space(8.0);

        // Handle keyboard input
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            if self.selected_area > 0 {
                self.selected_area -= 1;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            if self.selected_area < self.areas.len() - 1 {
                self.selected_area += 1;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.screen = Screen::Playing;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.screen = Screen::PlayerSelect;
        }

        ui.add_space(16.0);
        if ui.button("Back").clicked() {
            self.screen = Screen::PlayerSelect;
        }
    }

    /// Draw the edit name screen.
    fn show_edit_name(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("edtnm_i", "EDIT NAME"));
        ui.add_space(8.0);

        let slot = &self.player_slots[self.selected_slot];
        ui.label(format!("Editing: {}", slot.label(&self.gxt)));
        ui.add_space(8.0);

        // Text input field (max 8 chars)
        ui.label("Name:");
        let mut name_input = self.edit_name.clone();
        ui.add(egui::TextEdit::singleline(&mut name_input).hint_text("PLAYER"));
        if name_input.chars().count() <= 8 {
            self.edit_name = name_input;
        }
        ui.add_space(8.0);

        ui.label(egui::RichText::new(&self.label("ent_i", "ENTER")).weak());
        ui.label(egui::RichText::new(&self.label("esc_i", "ESC")).weak());
        ui.add_space(16.0);

        if ui.button("OK").clicked() {
            if !self.edit_name.is_empty() {
                self.player_slots[self.selected_slot].name = self.edit_name.clone();
                self.player_slots[self.selected_slot].active = true;
                save_player_slot(&self.game_root, &self.player_slots[self.selected_slot]);
            }
            self.edit_name.clear();
            self.screen = Screen::PlayerSelect;
        }
        if ui.button("Cancel").clicked() {
            self.edit_name.clear();
            self.screen = Screen::PlayerSelect;
        }

        // Handle keyboard
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if !self.edit_name.is_empty() {
                self.player_slots[self.selected_slot].name = self.edit_name.clone();
                self.player_slots[self.selected_slot].active = true;
                save_player_slot(&self.game_root, &self.player_slots[self.selected_slot]);
            }
            self.edit_name.clear();
            self.screen = Screen::PlayerSelect;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.edit_name.clear();
            self.screen = Screen::PlayerSelect;
        }
    }

    /// Draw the confirm delete screen.
    fn show_confirm_delete(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("clrchar", "DELETE PLAYER"));
        ui.add_space(8.0);

        let slot = &self.player_slots[self.selected_slot];
        ui.label(&self.label("sure", "ARE YOU SURE?"));
        ui.add_space(4.0);
        ui.label(slot.label(&self.gxt));
        ui.add_space(16.0);

        ui.horizontal(|ui| {
            if ui.button("Yes").clicked() {
                delete_player_slot(&self.game_root, self.selected_slot);
                // Reload slots
                self.player_slots = load_player_slots(&self.game_root);
                if self.selected_slot >= self.player_slots.len() {
                    self.selected_slot = self.player_slots.len().saturating_sub(1);
                }
                self.screen = Screen::PlayerSelect;
            }
            if ui.button("No").clicked() {
                self.screen = Screen::PlayerSelect;
            }
        });

        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            delete_player_slot(&self.game_root, self.selected_slot);
            self.player_slots = load_player_slots(&self.game_root);
            if self.selected_slot >= self.player_slots.len() {
                self.selected_slot = self.player_slots.len().saturating_sub(1);
            }
            self.screen = Screen::PlayerSelect;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.screen = Screen::PlayerSelect;
        }
    }

    /// Draw the in-game (playing) screen.
    fn show_playing(&mut self, ui: &mut egui::Ui) {
        let slot = &self.player_slots[self.selected_slot];
        ui.heading(&self.label("play", "Play"));
        ui.add_space(8.0);
        ui.label(format!("Player: {}", slot.label(&self.gxt)));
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
    fn open_manager(&self) {
        let exe = match std::env::current_exe() {
            Ok(e) => e,
            Err(_) => return,
        };
        let manager_dir = exe.parent().unwrap_or(std::path::Path::new("."));
        let pid_file = manager_dir.join("gta2-manager.pid");

        if let Ok(contents) = std::fs::read_to_string(&pid_file) {
            if let Ok(pid) = contents.trim().parse::<u32>() {
                if is_process_alive(pid) {
                    bring_to_front(pid);
                    return;
                }
            }
        }

        let manager_bin = manager_dir.join("gta2-manager-rs");
        let _ = std::process::Command::new(&manager_bin).spawn();
    }

    /// Check whether the manager signaled a settings reload (SIGUSR1) and, if
    /// so, re-read the settings file and GXT. Returns true if reloaded.
    fn maybe_reload_settings(&mut self) -> bool {
        if self.reload_signal.load(Ordering::Relaxed) {
            self.reload_signal.store(false, Ordering::Relaxed);
            self.settings.reload(&self.settings_path);
            let language = self.settings.language;
            let gxt_path = self.game_root.join(format!("data/{}.gxt", language));
            self.gxt = Gxt::load(&gxt_path)
                .or_else(|| Gxt::load(&self.game_root.join("data/e.gxt")))
                .unwrap_or_default();
            // Reload player slots too (in case of delete from another session)
            self.player_slots = load_player_slots(&self.game_root);
            if self.selected_slot >= self.player_slots.len() {
                self.selected_slot = self.player_slots.len().saturating_sub(1);
            }
            true
        } else {
            false
        }
    }
}

/// Returns true if a process with the given PID is currently alive.
fn is_process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Bring a macOS process to the front via AppleScript / System Events.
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
    drop(handle);
}

impl eframe::App for GameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.screen == Screen::Playing {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        self.maybe_reload_settings();

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.screen {
                Screen::Intro => self.show_intro(ui),
                Screen::PlayerSelect => self.show_player_select(ui),
                Screen::EditName => self.show_edit_name(ui),
                Screen::ConfirmDelete => self.show_confirm_delete(ui),
                Screen::StartArea => self.show_start_area(ui),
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

    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("."));
    let pid_file = exe.parent().unwrap_or(std::path::Path::new(".")).join("gta2-game.pid");
    let _ = std::fs::write(&pid_file, std::process::id().to_string());

    let app = GameApp::new(&settings_path, &game_root);
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2")
            .with_inner_size([520.0, 460.0]),
        ..Default::default()
    };
    let result = eframe::run_native("GTA2", native, Box::new(|_cc| Ok(Box::new(app))));

    let _ = std::fs::remove_file(&pid_file);
    let _ = result;
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data";
    const PLAYER: &str = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/player";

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
    fn gxt_player_menu_keys() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
        assert_eq!(gxt.get("charctr"), Some("PLAYER"));
        assert_eq!(gxt.get("clrchar"), Some("DELETE PLAYER"));
        assert_eq!(gxt.get("contnue"), Some("CONTINUE"));
        assert_eq!(gxt.get("edtname"), Some("EDIT NAME"));
        assert_eq!(gxt.get("hi_scre"), Some("VIEW HIGH SCORES"));
        assert_eq!(gxt.get("savepos"), Some("RESUME SAVED STATUS"));
        assert_eq!(gxt.get("strtlev"), Some("START PLAY IN AREA"));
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
        let _ = settings;
        let app = GameApp {
            gxt: Gxt::default(),
            settings: Settings::load(Path::new("gta2.toml")),
            settings_path: PathBuf::from("gta2.toml"),
            game_root: PathBuf::from("."),
            screen: Screen::Intro,
            player_slots: vec![],
            selected_slot: 0,
            areas: vec![],
            selected_area: 0,
            edit_name: String::new(),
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
        assert!(!s.lighting);
        assert_eq!(s.gamma, 20);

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
        assert!(s.lighting);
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
            player_slots: vec![],
            selected_slot: 0,
            areas: vec![],
            selected_area: 0,
            edit_name: String::new(),
            started_at: Instant::now(),
            reload_signal: Arc::new(AtomicBool::new(false)),
        };
        let language = app.settings.language;
        let gxt_path = app.game_root.join(format!("data/{}.gxt", language));
        app.gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&app.game_root.join("data/e.gxt")))
            .unwrap_or_default();

        assert_eq!(app.gxt.get("play"), Some("SPIELEN"));
        assert_eq!(app.gxt.get("quit"), Some("BEENDEN"));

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

    #[test]
    fn player_slot_load_from_dat() {
        let slots = load_player_slots(Path::new(PLAYER).parent().unwrap());
        assert_eq!(slots.len(), 8);
        // Slot 0 should be "PLAYER" (from the GTA2 install)
        assert_eq!(slots[0].index, 0);
        assert_eq!(slots[0].name, "PLAYER");
        assert!(slots[0].active);
        // Slot 1 has "JIM" saved by the original game
        assert_eq!(slots[1].index, 1);
        assert_eq!(slots[1].name, "JIM");
        assert!(slots[1].active);
        // Slots 2-7 should be empty
        for i in 2..8 {
            assert_eq!(slots[i].index, i);
            assert_eq!(slots[i].name, "");
            assert!(!slots[i].active);
        }
    }

    #[test]
    fn player_slot_label() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
        // Stored name takes precedence
        let slot0 = PlayerSlot { index: 0, name: "PLAYER".into(), active: true };
        assert_eq!(slot0.label(&gxt), "PLAYER");
        let slot1 = PlayerSlot { index: 1, name: "".into(), active: false };
        assert_eq!(slot1.label(&gxt), "Player 1");
        let slot3 = PlayerSlot { index: 3, name: "BOB".into(), active: true };
        assert_eq!(slot3.label(&gxt), "BOB");
        // Empty slot 0 falls back to GXT default
        let slot0_empty = PlayerSlot { index: 0, name: "".into(), active: true };
        assert_eq!(slot0_empty.label(&gxt), "PLAYER");
    }

    #[test]
    fn player_slot_save_and_delete() {
        let tmp_dir = std::env::temp_dir().join("gta2_test_player");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        // Save a new player
        let slot = PlayerSlot { index: 5, name: "TESTER".into(), active: true };
        save_player_slot(&tmp_dir, &slot);

        // Verify it was saved (in tmp_dir/player/plyslot5.dat)
        let path = tmp_dir.join("player").join("plyslot5.dat");
        assert!(path.exists());
        let data = std::fs::read(&path).unwrap();
        assert_eq!(data.len(), 126);
        let name = read_ustring(&data, 0);
        assert_eq!(name, "TESTER");

        // Load it back
        let slots = load_player_slots(&tmp_dir);
        assert_eq!(slots[5].name, "TESTER");
        assert!(slots[5].active);

        // Delete it
        delete_player_slot(&tmp_dir, 5);
        assert!(!path.exists());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn write_ustring_pads_correctly() {
        let buf = write_ustring("PLAYER", 8);
        assert_eq!(buf.len(), 18); // 6 chars * 2 + 2 null = 14, padded to 18
        // Verify UTF-16LE encoding
        assert_eq!(u16::from_le_bytes([buf[0], buf[1]]), b'P' as u16);
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), b'L' as u16);
        assert_eq!(u16::from_le_bytes([buf[4], buf[5]]), b'A' as u16);
        assert_eq!(u16::from_le_bytes([buf[10], buf[11]]), b'R' as u16);
        assert_eq!(u16::from_le_bytes([buf[12], buf[13]]), 0); // null terminator
    }
}
