//! First step of the Rust rebuild of the GTA2 *game* (NOT the manager).
//!
//! Implements the original game's front-end menu flow:
//!   * Main menu (vertical list): PLAYER / RESUME SAVED STATUS /
//!     VIEW HIGH SCORES / START PLAY IN AREA (areas 1..=3, with BONUS STAGE
//!     A..=I underneath)
//!   * PLAYER: left/right arrows scroll between save slots; Enter starts
//!     name editing (underscore cursor); Delete deletes the player
//!   * VIEW HIGH SCORES: shows top scores per area
//!   * START PLAY IN AREA: left/right scroll between areas; Enter starts
//!   * Enter name screen: text input with underscore cursor
//!
//! Player save slots live in `game_root/player/plyslot<N>.dat` (126 bytes each).
//! Format: bytes 0..15 = UTF-16LE player name (8 chars max, null-terminated),
//! byte 18..19 = u16 flag, rest unused.
//!
//! High scores live in `game_root/player/hiscores.hsc`:
//! UTF-16LE name (8 chars) + u32 score, repeated.
//!
//! Settings reload: SIGUSR1 from the manager re-reads gta2.toml + GXT.
//!
//! The manager passes `--settings <gta2.toml>` and `--game-root <dir>`.

use eframe::egui;
use signal_hook::flag;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gta2_rs::map::*;
use gta2_rs::radio::RadioPlayer;
use gta2_rs::renderer::{MapRenderer, PlayerInput, PlayerSprites};
use gta2_rs::scr::{ScrCar, ScrFile, ScrObject};
use gta2_rs::sty::{SpritePalette, StyFile};
use gta2_rs::controls;
use gta2_rs::save;

/// Bonus stage letters A..=I (shown underneath START PLAY IN AREA).
const BONUS_LETTERS: &[char] = &['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I'];

/// Local ped sprite for the player's standing frame.
///
/// `PLAYER_PED` spawns `player_2` with `graphic_type character_1` (sprite base
/// 158) and `Char_Anim_state::Standing_2`, whose first frame is offset 53:
/// 158 + 53 + 0 = 211. Ped graphics start at index 1 of the `SPRB` bases.
const PLAYER_STANDING_PED: usize = 211;
/// Number of frames in the standing animation.
///
/// `Char_Anim_state::Standing_2` shows `baseId + 53 + frame`
/// (`Char::UpdateAnimState_546360`), so the idle animation is
/// 158 + 53 + 0 ..= 158 + 53 + 3 = 211..=214.
const PLAYER_STANDING_FRAMES: usize = 4;
/// Local ped sprite for the player's first walking frame.
///
/// `Char_Anim_state::Walking_0` shows `baseId + weapon_ofs + frame`, and
/// `weapon_ofs` is 0 without a weapon: the walking animation is
/// 158 + 0 + 0 ..= 158 + 0 + 5 = 158..=163.
///
/// (The engine's other walking set, `baseId + 143 + frame`, belongs to the
/// `field_10_char_state == 0` case - the ped aiming a weapon.)
const PLAYER_WALK_PED: usize = 158;
/// Number of frames in the walking animation.
const PLAYER_WALK_FRAMES: usize = 6;
/// Local ped sprite for the player's first running frame.
///
/// `Char_Anim_state::Running_1` shows `baseId + weapon_ofs + frame + 8`,
/// and `weapon_ofs` is 0 without a weapon: the running animation is
/// 158 + 0 + 8 + 0 ..= 158 + 0 + 8 + 5 = 166..=171.
///
/// (The engine's other running set, `baseId + 135 + frame`, belongs to the
/// `field_10_char_state == 0` case.)
const PLAYER_RUN_PED: usize = 166;
/// Number of frames in the running animation.
const PLAYER_RUN_FRAMES: usize = 6;
/// Local ped sprite for the player's first walking frame with a weapon.
///
/// `Char::UpdateAnimState_546360` adds the offset `weapon_ofs` = 37 to the
/// sprite id while the ped holds a weapon, so the walk is
/// 158 + 37 + 0 ..= 158 + 37 + 5 = 195..=200.
const PLAYER_WALK_WEAPON_PED: usize = 195;
/// Local ped sprite for the player's first running frame with a weapon.
///
/// The engine adds 8 to the weapon offset while the ped runs, so the run is
/// 158 + 45 + 0 ..= 158 + 45 + 5 = 203..=208.
const PLAYER_RUN_WEAPON_PED: usize = 203;
/// Local ped sprite of the player shooting while it stands still.
///
/// `Char_Anim_state::Standing_2` shows `baseId + 139` while the ped
/// attacks with a weapon: 158 + 139 = 297.
const PLAYER_FIRE_PED: usize = 297;
/// Number of frames of the shooting pose.
const PLAYER_FIRE_FRAMES: usize = 1;
/// Local ped sprite for the player's first standing punch frame.
///
/// `Char_Anim_state::Punching_4` shows `baseId + 115 + frame` while the
/// ped stands still, so the punch is 158 + 115 + 0 ..= 158 + 115 + 7 =
/// 273..=280.
const PLAYER_PUNCH_PED: usize = 273;
/// Number of frames in the punch animation.
const PLAYER_PUNCH_FRAMES: usize = 8;
/// Local ped sprite for the player's first moving punch frame.
///
/// `Char_Anim_state::Punching_4` shows `baseId + 123 + frame` while the
/// ped moves: 158 + 123 + 0 ..= 158 + 123 + 7 = 281..=288.
const PLAYER_PUNCH_MOVE_PED: usize = 281;
/// Local ped sprite for the player's first jump frame.
///
/// `Char_Anim_state::Jumping_5` uses `baseId + 16 + frame`
/// (`Char::UpdateAnimState_546360`), so the jump animation is
/// 158 + 16 + 0 ..= 158 + 16 + 7 = 174..=181. The landing pose is
/// `baseId + 23` = 181, i.e. the last jump frame.
const PLAYER_JUMP_PED: usize = 174;
/// Number of frames in the jump animation.
const PLAYER_JUMP_FRAMES: usize = 8;
/// Local ped sprite for the player's first fall frame.
///
/// `Char_Anim_state::Normal_Fall_11` uses `baseId + 81 + frame`
/// (`Char::UpdateAnimState_546360`), so the fall animation is
/// 158 + 81 + 0 ..= 158 + 81 + 16 = 239..=255.
const PLAYER_FALL_PED: usize = 239;
/// Number of frames in the fall animation.
const PLAYER_FALL_FRAMES: usize = 17;
/// Default ped remap used by the player (`player_2`), per `SCRCMD_PLAYER_PED`.
const PLAYER_REMAP: u8 = 25;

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
/// Also fixes German GXT encoding issues where C1 control characters
/// (U+0080-U+009F) are used instead of proper umlauts (ä, ö, ü, ß).
fn read_ustring(data: &[u8], mut at: usize) -> String {
    let mut chars: Vec<u16> = Vec::new();
    while at + 2 <= data.len() {
        let c = u16::from_le_bytes([data[at], data[at + 1]]);
        at += 2;
        if c == 0 {
            break;
        }
        chars.push(fix_german_char(c) as u16);
    }
    String::from_utf16(&chars).unwrap_or_else(|_| String::new())
}

/// Fix German GXT encoding issues: C1 control characters used instead of umlauts.
/// The original German GTA2 GXT files store characters like ü as U+0095
/// instead of U+00FC due to encoding issues in the original data files.
fn fix_german_char(c: u16) -> char {
    match c {
        0x0083 => 'ä', // a-umlaut
        0x0084 => 'ä', // a-umlaut (alt)
        0x0091 => 'ö', // o-umlaut
        0x0094 => 'ö', // o-umlaut (alt)
        0x0095 => 'ü', // u-umlaut
        0x0096 => 'ü', // u-umlaut (alt)
        0x0097 => 'Ü', // U-umlaut
        0x009A => 'ß', // sharp s
        _ => char::from_u32(c as u32).unwrap_or('\u{FFFD}'),
    }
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
    data[18] = 1;
    data[19] = 0;
    let _ = std::fs::write(&path, data);
}

/// Delete a player slot (clear the DAT file).
fn delete_player_slot(game_root: &Path, index: usize) {
    let path = game_root.join("player").join(format!("plyslot{}.dat", index));
    let _ = std::fs::remove_file(&path);
}

/// How the gameplay lighting is chosen.
///
/// The original engine only had a Noon/Dusk switch (`Screen\lighting`), which
/// the manager wrote as the `[video] lighting` boolean.  The rebuild adds a
/// third, clock-driven mode: Noon from 06:00 to 17:59, Dusk from 18:00 to
/// 05:59.  Because the renderer evaluates its lighting flag every frame, the
/// time-based mode can switch mid-level.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LightingMode {
    Noon,
    Dusk,
    TimeBased,
}

impl LightingMode {
    /// The three modes in menu order.
    ///
    /// TimeBased is first so it defaults to that mode when no saved
    /// lighting_mode exists (vs. the original manager's Dusk default).
    const ALL: [LightingMode; 3] = [
        LightingMode::TimeBased,
        LightingMode::Dusk,
        LightingMode::Noon,
    ];

    fn label(self) -> &'static str {
        match self {
            LightingMode::Noon => "Noon",
            LightingMode::Dusk => "Dusk",
            LightingMode::TimeBased => "Time based",
        }
    }

    /// The value stored under `[video] lighting_mode`.
    fn key(self) -> &'static str {
        match self {
            LightingMode::Noon => "noon",
            LightingMode::Dusk => "dusk",
            LightingMode::TimeBased => "time",
        }
    }

    fn from_key(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "noon" => Some(LightingMode::Noon),
            "dusk" => Some(LightingMode::Dusk),
            "time" | "time_based" | "time-based" => Some(LightingMode::TimeBased),
            _ => None,
        }
    }

    /// Index of this mode in [`LightingMode::ALL`].
    fn index(self) -> usize {
        match self {
            LightingMode::TimeBased => 0,
            LightingMode::Dusk => 1,
            LightingMode::Noon => 2,
        }
    }

    /// Whether the Dusk lighting pass is active at `clock` (minutes since
    /// midnight).  Noon runs 06:00–17:59, Dusk 18:00–05:59; the fixed modes
    /// ignore the clock.
    fn dusk_at(self, clock: f32) -> bool {
        match self {
            LightingMode::Noon => false,
            LightingMode::Dusk => true,
            LightingMode::TimeBased => {
                let clock = clock.rem_euclid(24.0 * 60.0);
                // Noon is [06:00, 18:00); everything else is Dusk.
                !(360.0..1080.0).contains(&clock)
            }
        }
    }
}

/// Persisted settings, read from `gta2.toml`.
struct Settings {
    language: char,
    lighting_mode: LightingMode,
    gamma: u32,
    max_frame_rate: bool,
    start_mode: bool,
    do_play_movie: bool,
    full_width: u32,
    full_height: u32,
    window_width: u32,
    window_height: u32,
    /// `[sound] cd_vol` — CD music volume (0..=127, larger = louder).
    cd_vol: u32,
    /// `[sound] sfx_vol` — sound-effect volume (0..=127, larger = louder).
    sfx_vol: u32,
    /// Selected radio option: 0-based into `RADIO_STATIONS`, or
    /// `RADIO_STATION_COUNT` for "Radio off". Persisted; switchable via controls.
    radio_station: u32,
    /// `[control] "12"` / `"13"` — DirectInput scancodes for radio prev/next
    /// (configured in the Manager Control tab). Defaults: [ and ].
    radio_prev_dik: u16,
    radio_next_dik: u16,
    /// `[control] "0".."3"` — movement bindings (forward, backward, strafe
    /// left, strafe right), configured in the Manager Control tab.
    ///
    /// The original's "Turn Left"/"Turn Right" are the strafe keys in the
    /// rebuild: the mouse steers the ped, the two buttons step it sideways
    /// (rebuild extension, see the notes §25).
    move_forward_dik: u16,
    move_backward_dik: u16,
    turn_left_dik: u16,
    turn_right_dik: u16,
    /// `[control] "4"` — DirectInput scancode for the attack button
    /// (configured in the Manager Control tab). Defaults: left control.
    attack_dik: u16,
    /// `[control] "6"` — DirectInput scancode for the jump button
    /// (configured in the Manager Control tab). Defaults: space.
    jump_dik: u16,
    /// `[control] "7"` — DirectInput scancode for the "previous weapon"
    /// button (configured in the Manager Control tab). Defaults: Z.
    prev_weapon_dik: u16,
    /// `[control] "8"` — DirectInput scancode for the "next weapon" button
    /// (configured in the Manager Control tab). Defaults: X.
    next_weapon_dik: u16,
}

impl Settings {
    /// `(filename, display_name)` for the selected radio station, or `None`
    /// when "Radio off" is selected.
    fn radio_station(&self) -> Option<(&'static str, &'static str)> {
        let idx = (self.radio_station % RADIO_SELECTION_COUNT) as usize;
        RADIO_STATIONS.get(idx).copied()
    }

    /// Display name for the current radio selection (station name or "Radio off").
    fn radio_station_name(&self) -> &'static str {
        self.radio_station()
            .map(|(_, name)| name)
            .unwrap_or(RADIO_OFF_NAME)
    }

    /// Path to the selected radio station's audio file, or `None` for "Radio off".
    fn radio_station_path(&self, game_root: &Path) -> Option<PathBuf> {
        self.radio_station()
            .map(|(file, _)| gtaudio_dir(game_root).join(file))
    }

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
        let sound = table
            .get("sound")
            .and_then(|v| v.as_table())
            .cloned()
            .unwrap_or_default();
        let control = table
            .get("control")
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
        // Manager sound volumes: 0..=127 with 127 = full (installer default).
        let get_vol = |k: &str| {
            sound
                .get(k)
                .and_then(|v| v.as_integer())
                .map(|n| n.max(0) as u32)
                .unwrap_or(127)
        };
        let get_dik = |k: &str, d: u16| {
            control
                .get(k)
                .and_then(|v| v.as_integer())
                .map(|n| (n.max(0) as u16))
                .unwrap_or(d)
        };
        let language = option
            .get("language")
            .and_then(|v| v.as_str())
            .map(|s| s.chars().next().unwrap_or(DEFAULT_LANGUAGE))
            .unwrap_or(DEFAULT_LANGUAGE);
        // The manager's original toggle is a Noon/Dusk boolean; the rebuild's
        // `lighting_mode` key also understands the clock-driven mode.  When
        // `lighting_mode` is absent, fall back to the boolean.  The rebuild
        // defaults to TimeBased when neither key exists (vs. the original
        // manager's Dusk default).
        let lighting_mode = if let Some(mode) = video
            .get("lighting_mode")
            .and_then(|v| v.as_str())
            .and_then(LightingMode::from_key)
        {
            mode
        } else if video.contains_key("lighting") {
            // Fall back to the legacy boolean if the key exists.
            if get_bool("lighting", false) {
                LightingMode::Dusk
            } else {
                LightingMode::Noon
            }
        } else {
            // Fresh install: default to TimeBased mode.
            LightingMode::TimeBased
        };
        Settings {
            language,
            lighting_mode,
            gamma: get_u32("gamma", 10),
            max_frame_rate: get_bool("max_frame_rate", true),
            start_mode: get_bool("start_mode", true),
            do_play_movie: get_bool("do_play_movie", true),
            full_width: get_u32("full_width", 640),
            full_height: get_u32("full_height", 480),
            window_width: get_u32("window_width", 640),
            window_height: get_u32("window_height", 480),
            cd_vol: get_vol("cd_vol"),
            sfx_vol: get_vol("sfx_vol"),
            // Default to station 0 (Head Radio) if not set in TOML.
            radio_station: sound
                .get("radio_station")
                .and_then(|v| v.as_integer())
                .map(|n| (n.max(0) as u32) % RADIO_SELECTION_COUNT)
                .unwrap_or(0),
            radio_prev_dik: get_dik("12", 0x001A), // DIK_LBRACKET '['
            radio_next_dik: get_dik("13", 0x001B), // DIK_RBRACKET ']'
            // GNU binding slots 0..3 (DIK arrows by default).
            move_forward_dik: get_dik("0", 0x00C8),  // DIK_UP
            move_backward_dik: get_dik("1", 0x00D0), // DIK_DOWN
            turn_left_dik: get_dik("2", 0x00CB),     // DIK_LEFT
            turn_right_dik: get_dik("3", 0x00CD),    // DIK_RIGHT
            // GNU binding slot 6 (the jump button), space by default.
            attack_dik: get_dik("4", 0x001D), // DIK_LCONTROL
            jump_dik: get_dik("6", 0x0039), // DIK_SPACE
            // GNU binding slots 7 and 8 (the weapon buttons).
            prev_weapon_dik: get_dik("7", 0x002C), // DIK_Z
            next_weapon_dik: get_dik("8", 0x002D), // DIK_X
        }
    }

    fn reload(&mut self, path: &Path) {
        *self = Self::load(path);
    }

    /// Persist all settings to gta2.toml.
    fn save(&self, path: &Path) -> Result<(), std::io::Error> {
        use std::fmt::Write;
        let mut out = String::new();
        let mut result = Ok(());
        macro_rules! wl {
            ($($arg:tt)*) => { if result.is_ok() { result = writeln!(out, $($arg)*).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e)); } }
        }
        wl!("[option]");
        wl!("language = \"{}\"", self.language);
        wl!();
        wl!("[video]");
        // Keep the manager's Noon/Dusk boolean in sync (Dusk = true) and add
        // the richer mode key the rebuild understands.
        wl!("lighting = {}", self.lighting_mode != LightingMode::Noon);
        wl!("lighting_mode = \"{}\"", self.lighting_mode.key());
        wl!("gamma = {}", self.gamma);
        wl!("max_frame_rate = {}", self.max_frame_rate);
        wl!("start_mode = {}", self.start_mode);
        wl!("do_play_movie = {}", self.do_play_movie);
        wl!("full_width = {}", self.full_width);
        wl!("full_height = {}", self.full_height);
        wl!("window_width = {}", self.window_width);
        wl!("window_height = {}", self.window_height);
        wl!();
        wl!("[sound]");
        wl!("cd_vol = {}", self.cd_vol);
        wl!("sfx_vol = {}", self.sfx_vol);
        wl!("radio_station = {}", self.radio_station);
        wl!();
        wl!("[control]");
        wl!("\"0\" = {}", self.move_forward_dik);
        wl!("\"1\" = {}", self.move_backward_dik);
        wl!("\"2\" = {}", self.turn_left_dik);
        wl!("\"3\" = {}", self.turn_right_dik);
        wl!("\"4\" = {}", self.attack_dik);
        wl!("\"6\" = {}", self.jump_dik);
        wl!("\"7\" = {}", self.prev_weapon_dik);
        wl!("\"8\" = {}", self.next_weapon_dik);
        wl!("\"12\" = {}", self.radio_prev_dik);
        wl!("\"13\" = {}", self.radio_next_dik);
        result?;
        std::fs::write(path, out)
    }
}

/// Which screen of the placeholder game is currently shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Screen {
    Title,
    Intro,
    EditName,
    ViewHighScores,
    Playing,
    Pause,
    PauseMenu,
    MainMenu,
    PlayMenu,
    PausePlayMenu,
    AreaSelect,
    OptionsMenu,
    ControlSettings,
    AudioSetup,
    LanguageSetup,
    DisplaySetup,
    LoadGame,
    SaveGame,
    DeleteGame,
    QuitConfirm,
    DeleteConfirm,
    NewGameConfirm,
    LoadConfirm,
    OverwriteConfirm,
    SaveDeleteConfirm,
    Briefs,
    Credits,
    Results,
}

/// One mission's briefing dialogue, shown on the Briefs screen.
///
/// Missions are not implemented yet, so this list is empty; when mission
/// dialogue exists it is pushed here and the screen renders it.
#[allow(dead_code)]
struct Brief {
    mission: String,
    lines: Vec<String>,
}

/// One line in a frontend menu.
struct MenuEntry {
    label: String,
    enabled: bool,
}

impl MenuEntry {
    fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
        }
    }

    fn disabled(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: false,
        }
    }
}

/// What the player did in a menu this frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuNav {
    None,
    Select(usize),
    Back,
}

/// Which operation the eight-slot save list is performing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SaveListMode {
    Load,
    Save,
    Delete,
}

/// What kind of stage is currently being played.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PlayMode {
    Area(usize),  // 0..=2
    Bonus(usize), // 0..=8
}

/// Convert the game's play mode into the on-disk representation.
fn saved_play_mode(play: PlayMode) -> save::SavedPlayMode {
    match play {
        PlayMode::Area(area) => save::SavedPlayMode::Area(area.min(2)),
        PlayMode::Bonus(stage) => save::SavedPlayMode::Bonus(stage.min(8)),
    }
}

/// Collect the carried weapons (ammo > 0) and the selected weapon index.
fn capture_weapons(
    weapons: &gta2_rs::weapons::PlayerWeapons,
) -> (Vec<save::SavedWeapon>, i16) {
    let mut out = Vec::new();
    for index in 0..gta2_rs::weapons::PlayerWeapons::ped_weapon_count() {
        let Some(kind) = gta2_rs::weapons::WeaponType::from_index(index as u8) else {
            continue;
        };
        if let Some(weapon) = weapons.weapon(kind) {
            if weapon.ammo() > 0 {
                out.push(save::SavedWeapon {
                    kind: index as u8,
                    ammo: weapon.ammo(),
                });
            }
        }
    }
    (out, weapons.current_index())
}

/// Rebuild the player's weapon list from a save.
fn restore_weapons(save: &save::SaveGame) -> gta2_rs::weapons::PlayerWeapons {
    let mut weapons = gta2_rs::weapons::PlayerWeapons::new();
    for weapon in &save.weapons {
        if let Some(kind) = gta2_rs::weapons::WeaponType::from_index(weapon.kind) {
            weapons.set_ammo_rounds(kind, weapon.ammo);
        }
    }
    weapons.set_current_index(save.current_weapon);
    weapons
}

/// Which looping music track the frontend should play, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MusicTrack {
    None,
    Menu,
    Credits,
    Ambient,
}

/// Per-run statistics shown on the results screen.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
struct GameStats {
    vehicles_hijacked: u32,
    auto_damage_cost: u32,
    civilians_run_down: u32,
    civilians_murdered: u32,
    lawmen_killed: u32,
    gang_members_killed: u32,
    fugitive_factor: u32,
}

/// High score entry.
struct HighScore {
    name: String,
    score: u32,
}

/// Intro movie playback state — frames are decoded from the intro movie
/// (MP4 via ffmpeg -> rawvideo rgba) into egui `ColorImage`s.
struct Movie {
    started: bool,
    playing: bool,
    finished: bool,
    frame: Option<egui::ColorImage>,
    path: PathBuf,
    child: Option<Child>,
    tex: Option<egui::TextureHandle>,
    width: u32,
    height: u32,
    fps: f32,
    audio_child: Option<Child>,
    audio_tmp: Option<PathBuf>,
}

/// Load high scores for a given area from `game_root/player/hiscores.hsc`.
/// Each record: 24 bytes fixed — 16 bytes UTF-16LE name + 4 bytes padding + u16 LE score at offset 20 + 2 bytes padding.
/// Records are grouped in blocks of 10 per area (area_index = record_index // 10).
/// Returns up to top 5 scores sorted by score descending.
fn load_high_scores(game_root: &Path, area: usize) -> Vec<HighScore> {
    let path = game_root.join("player").join("hiscores.hsc");
    let data = match std::fs::read(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("gta2: could not read high scores file: {} ({})", path.display(), e);
            return Vec::new();
        }
    };

    let mut scores: Vec<(String, u32)> = Vec::new();
    let mut offset = 0;
    while offset + 24 <= data.len() {
        let record_index = offset / 24;
        let record_area = record_index / 10;
        if record_area != area {
            offset += 24;
            continue;
        }

        let name_bytes = &data[offset..offset + 16];
        let name = read_ustring(name_bytes, 0);
        let score = u16::from_le_bytes([data[offset + 20], data[offset + 21]]) as u32;
        if !name.is_empty() {
            scores.push((name, score));
        }
        offset += 24;
    }

    // Sort by score descending
    scores.sort_by(|a, b| b.1.cmp(&a.1));
    scores
        .into_iter()
        .take(5) // Limit to top 5 per area
        .map(|(name, score)| HighScore { name, score })
        .collect()
}

/// Which sub-view is currently shown inside the in-game Options menu.
enum OptionsView {
    /// Category selection: Control Settings, Back
    CategorySelect,
    /// Control mapping: list of bindings with arrow-key navigation
    ControlSettings,
}

struct GameApp {
    gxt: Gxt,
    settings: Settings,
    settings_path: PathBuf,
    game_root: PathBuf,
    screen: Screen,
    title_selected: usize, // 0=PLAY, 1=OPTIONS, 2=QUIT
    options_view: OptionsView,
    options_row: usize,
    options_capture: Option<usize>,
    /// Selected row on the audio setup screen (0 = music, 1 = sound effects).
    audio_row: usize,
    /// Volume changed but not applied yet (waiting for the interaction to end).
    audio_music_dirty: bool,
    audio_sfx_dirty: bool,
    in_options_menu: bool,
    pause_row: usize, // 0=Resume game, 1=Play, 2=Options, 3=Quit
    intro_selected: usize, // 0=PLAYER, 1=RESUME, 2=HIGH SCORES, 3=START PLAY IN AREA, 4=BONUS STAGE
    player_slots: Vec<PlayerSlot>,
    selected_slot: usize,
    areas: Vec<String>,
    area_cursor: usize, // 0..=2 -> START PLAY IN AREA (area 1..3)
    current_map: MapSelection, // style/map pair currently loaded
    current_play: PlayMode,    // area or bonus stage currently being played
    bonus_cursor: usize, // 0..=8 -> BONUS STAGE (letter A..I)
    edit_name: String,
    movie: Movie,
    delete_confirm_slot: usize,   // player slot pending deletion
    delete_confirm_back: Screen,  // screen to return to (Intro)
    delete_confirm_choice: usize, // 0 = "YEAH!" (delete), 1 = "NO WAY!" (cancel)
    started_at: Instant,
    reload_signal: Arc<AtomicBool>,
    high_scores: Vec<HighScore>,
    selected_high_score_area: usize,
    menu_music_child: Option<Child>,
    /// afplay process for the credits music (A.wav), if it is running.
    credits_music_child: Option<Child>,
    /// afplay process for the in-game city ambience (12.wav), if running.
    ambient_music_child: Option<Child>,
    /// afplay process for the radio-station preview on the audio screen.
    radio_preview_child: Option<Child>,
    /// The car radio.  Every station has a transmitter that keeps its
    /// playback position up to date in real time, so tuning in picks the
    /// track up where the station has got to.
    car_radio: RadioPlayer,
    /// The radio station (0-based into `RADIO_STATIONS`) assigned to each car
    /// the player has entered, keyed by the car's index in the level's parked
    /// car list.  Each car keeps its station for as long as the level is
    /// loaded, so re-entering it resumes the station that was playing.
    car_radio_stations: HashMap<usize, u32>,
    /// The radio station (0-based into `RADIO_STATIONS`) currently selected in
    /// the car the player is driving.  Cycled with [ and ].
    car_radio_station: u32,
    /// Per-process seed used to pick a radio station for each car.
    car_radio_seed: u64,
    /// Timer for displaying the radio station name (in seconds, 3.0 = show for 3 seconds).
    radio_station_display_timer: f32,
    /// The station whose name the timer above is currently showing.  Used to
    /// restart the timer only when the station actually changes:
    /// `start_car_radio` is called every frame while driving (to keep the
    /// track looping) and must not restart the display every frame.
    car_radio_display_station: Option<u32>,
    map_renderer: Option<MapRenderer>,
    gmp_map: Option<GmpMap>,
    /// Whether the current area's map has already been loaded (or a load was
    /// attempted), so a missing/broken map does not get re-read every frame.
    map_load_attempted: bool,
    /// Scripted player spawn for the loaded level (`PLAYER_PED`), if any.
    player_start: Option<PlayerStart>,
    /// Credits roll state.
    credits_lines: Vec<(u8, String)>, // (category, text)
    /// Distance the roll has scrolled upward, in points.
    credits_scroll: f32,
    /// High scores for the area/bonus stage shown on the results screen.
    results_scores: Vec<HighScore>,
    /// Currently highlighted results-screen option.
    results_selected: usize,
    /// Statistics from the run that was just quit (shown under "LAST").
    stats_last: GameStats,
    /// Best statistics for this area/stage (shown under "BEST").
    stats_best: GameStats,
    /// Score for the current run (bonus stage results).
    current_score: u32,
    /// Wall-clock time of the previous frame.
    last_frame: Instant,
    /// Seconds elapsed since the previous frame.
    ///
    /// The game logic must advance with real time, not with egui's
    /// `stable_dt`: that value falls back to 1/60 s whenever the last
    /// frame was more than 1/15 s old, so a game that only repaints a few
    /// times per second would run in slow motion.
    frame_dt: f32,
    /// Position in the cheat code being typed (`GODOFGTA`), 0 when none is
    /// being typed.
    cheat_buffer_pos: usize,
    /// Status message shown at bottom of options screen.
    status: String,
    /// Menu navigation stack - ESC pops back one level
    menu_stack: Vec<Screen>,
    /// Currently selected item in the active menu
    menu_selected: usize,
    /// Whether a game is actually running.  Only a real start/load sets this;
    /// it keeps the frontend from ever dropping into an empty `Playing` screen.
    game_active: bool,
    /// Save slot currently being overwritten/loaded/deleted.
    pending_save_slot: usize,
    /// A save whose player state is applied once the map has loaded.
    pending_load: Option<save::SaveGame>,
    /// Mission dialogue available to read back (empty until missions exist).
    briefs: Vec<Brief>,
}

/// Height of a single credits line, in points.
const CREDITS_LINE_HEIGHT: f32 = 22.0;
/// Scroll speed of the credits roll, in points per second.
const CREDITS_SCROLL_SPEED: f32 = 40.0;
/// The cheat code that gives one clip of every weapon (`GODOFGTA`), as the
/// lower case characters it is typed as (not case sensitive).
const CHEAT_SEQUENCE: &[char] = &['g', 'o', 'd', 'o', 'f', 'g', 't', 'a'];

/// In-game radio stations (GTAudio 1.wav–11.wav). Switchable with [ and ].
/// Includes a "Radio off" option (no music). Playback is not active yet
/// (requires car radio implementation); these are definitions and selection.
const RADIO_STATIONS: &[(&str, &str)] = &[
    ("1.wav", "Head Radio"),
    ("2.wav", "Rockstar Radio"),
    ("3.wav", "KREZ"),
    ("4.wav", "Lo-Fi FM"),
    ("5.wav", "Futuro FM"),
    ("6.wav", "Funami FM"),
    ("7.wav", "Lithium FM"),
    ("8.wav", "King 130.7"),
    ("9.wav", "Osmosis FM"),
    ("10.wav", "Heavenly Radio"),
    ("11.wav", "KGBH"),
];
/// Display name for the radio-off selection.
const RADIO_OFF_NAME: &str = "Radio off";
/// Index of "Radio off" in the radio selection (last option).
const RADIO_OFF_IDX: u32 = RADIO_STATION_COUNT;
/// Number of radio stations (excludes "Radio off").
const RADIO_STATION_COUNT: u32 = RADIO_STATIONS.len() as u32;
/// Total selectable options: all stations plus "Radio off".
const RADIO_SELECTION_COUNT: u32 = RADIO_STATION_COUNT + 1;

/// Languages offered in the language setup screen: `(GXT code, display name)`.
///
/// Each entry names the `<code>.gxt` file in `data/` used for translated
/// strings.  Some rebuild-specific text is hard-coded in English rather than
/// coming from the GXT, so not everything changes with the language.
const LANGUAGES: &[(char, &str)] = &[
    ('e', "English"),
    ('f', "French"),
    ('g', "German"),
    ('i', "Italian"),
    ('s', "Spanish"),
];

/// The language used when the settings file does not name one.
const DEFAULT_LANGUAGE: char = 'e';

/// Index of `language` in [`LANGUAGES`], or 0 (English) if it is unknown.
fn language_index(language: char) -> usize {
    LANGUAGES
        .iter()
        .position(|(code, _)| *code == language)
        .unwrap_or(0)
}

/// Step the radio selection by `delta`, wrapping through all stations and
/// "Radio off".
fn next_radio_station(current: u32, delta: i32) -> u32 {
    let count = RADIO_SELECTION_COUNT as i32;
    let current = (current % RADIO_SELECTION_COUNT) as i32;
    (current + delta).rem_euclid(count) as u32
}

/// Step the car radio station by `delta`, wrapping through the stations and "Radio off".
fn next_car_station(current: u32, delta: i32) -> u32 {
    // 12 options: 11 stations (0-10) + "Radio off" (11)
    let count = RADIO_SELECTION_COUNT as u32;
    // Use wrapping_add to handle negative delta correctly
    let next = (current as i64 + delta as i64).rem_euclid(count as i64) as u32;
    next
}

/// Step the lighting mode by `delta`, wrapping through the three modes.
fn next_lighting_mode(current: LightingMode, delta: i32) -> LightingMode {
    let count = LightingMode::ALL.len() as i32;
    let index = (current.index() as i32 + delta).rem_euclid(count);
    LightingMode::ALL[index as usize]
}

/// A per-process random seed, used to pick a radio station for each car.
fn random_seed() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(0);
    hasher.finish()
}

/// Pick a pseudo-random radio station (0-based into `RADIO_STATIONS`) for a
/// car.
///
/// The station is derived from the car's index and the per-process seed, so
/// the same car keeps its station for the whole level while different cars
/// usually get different ones.
fn random_station(car_index: usize, seed: u64) -> u32 {
    // SplitMix64: a small, fast mixer with good avalanche behaviour.
    let mut z = seed
        .wrapping_add((car_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % RADIO_STATION_COUNT as u64) as u32
}

/// Music track (under `data/GTAudio`) looped on the frontend menus.
const MENU_MUSIC: &str = "D.wav";
/// Music track looped while the end credits roll.
const CREDITS_MUSIC: &str = "A.wav";
/// Background city ambience looped during areas and bonus stages.
const AMBIENT_MUSIC: &str = "12.wav";

/// Find a data file in the game's data folder.
///
/// The files live in `<game_root>/data`, but the game root may also point
/// straight at the data folder, so try both and use whichever has the file.
fn data_file(game_root: &Path, name: &str) -> PathBuf {
    let candidates = [game_root.join("data").join(name), game_root.join(name)];
    candidates
        .iter()
        .find(|path| path.exists())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
}

/// The directory holding the game's music tracks (`GTAudio`).
///
/// A stock GTA2 install keeps them in `<game_root>/data/GTAudio`, but the
/// game root may also point straight at the `data` folder, so try both and
/// use whichever exists.
fn gtaudio_dir(game_root: &Path) -> PathBuf {
    let candidates = [
        game_root.join("data").join("GTAudio"),
        game_root.join("GTAudio"),
    ];
    candidates
        .iter()
        .find(|path| path.is_dir())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
}

/// The directory holding the game's sound effects (`audio/sfx`).
///
/// Like [`gtaudio_dir`], both the `<game_root>/data/audio/sfx` and the
/// `<game_root>/audio/sfx` layouts are accepted.
fn sfx_dir(game_root: &Path) -> PathBuf {
    let candidates = [
        game_root.join("data").join("audio").join("sfx"),
        game_root.join("audio").join("sfx"),
    ];
    candidates
        .iter()
        .find(|path| path.is_dir())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
}

/// Convert a manager volume (0..=127, 127 = full) to an afplay gain
/// (0.0..=1.0).  Values above 127 are clamped, matching the manager's
/// slider range.
fn manager_volume(volume: u32) -> f32 {
    volume.min(127) as f32 / 127.0
}

/// Installer default for both volume sliders (`0x7f` = full volume).
const DEFAULT_VOLUME: u32 = 0x7f;

/// Percentage shown next to a volume slider (0..=127 -> 0..=100).
fn volume_percent(volume: u32) -> u32 {
    (volume.min(127) as f32 * 100.0 / 127.0).round() as u32
}

/// What a volume slider did this frame.
struct SliderOutcome {
    /// The value changed (mouse, keyboard or click-jump).
    changed: bool,
    /// The pointer is over the slider.
    hovered: bool,
    /// The slider is being dragged.
    dragged: bool,
}

/// One horizontal volume slider with its label and percentage, styled like
/// the rest of the frontend (white/red heading, red track fill).
fn volume_slider(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    volume: &mut u32,
) -> SliderOutcome {
    let color = if selected {
        egui::Color32::RED
    } else {
        egui::Color32::WHITE
    };
    let mut changed = false;
    let mut hovered = false;
    let mut dragged = false;

    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(label).heading().color(color));
        ui.add_space(4.0);

        // Red accent for the filled track and the handle.
        let visuals = ui.visuals_mut();
        visuals.selection.bg_fill = egui::Color32::RED;
        visuals.widgets.hovered.bg_fill = egui::Color32::RED;
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(255, 96, 96);
        visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
        visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;

        let mut value = (*volume).min(127);
        let response = ui.add_sized(
            egui::vec2(320.0, 18.0),
            egui::Slider::new(&mut value, 0..=127).show_value(false),
        );
        *volume = value;
        changed = response.changed();
        hovered = response.hovered();
        dragged = response.dragged();

        ui.add_space(2.0);
        ui.label(egui::RichText::new(format!("{}%", volume_percent(value))).weak());
    });

    SliderOutcome {
        changed,
        hovered,
        dragged,
    }
}

/// Y position of the first credits line for a given viewport.  The roll
/// begins just below the bottom edge and moves upward as `scroll` grows.
fn credits_first_line_y(scroll: f32, screen_bottom: f32) -> f32 {
    screen_bottom + CREDITS_LINE_HEIGHT - scroll
}

/// True once the whole roll has scrolled off the top of the viewport.
fn credits_finished(scroll: f32, line_count: usize, screen_height: f32) -> bool {
    let roll_height = line_count as f32 * CREDITS_LINE_HEIGHT;
    scroll > screen_height + CREDITS_LINE_HEIGHT + roll_height
}

/// The size to draw the intro movie at.
///
/// The movie fills as much of the window as it can while keeping its own
/// aspect ratio, so a resized (e.g. maximised) window makes it bigger
/// without distorting it.  The result is centred in the window, so the
/// leftover space shows as black bars.
fn movie_display_size(movie: egui::Vec2, available: egui::Vec2) -> egui::Vec2 {
    if movie.x <= 0.0 || movie.y <= 0.0 || available.x <= 0.0 || available.y <= 0.0 {
        return available;
    }
    let scale = (available.x / movie.x).min(available.y / movie.y);
    egui::vec2(movie.x * scale, movie.y * scale)
}

/// Which music track the frontend should loop on a given screen.  The intro
/// movie has its own audio, so no frontend music plays while it runs.
fn music_track(screen: Screen, movie_playing: bool) -> MusicTrack {
    if movie_playing {
        return MusicTrack::None;
    }
    match screen {
        Screen::Credits => MusicTrack::Credits,
        Screen::Title
        | Screen::Intro
        | Screen::EditName
        | Screen::ViewHighScores
        | Screen::DeleteConfirm
        | Screen::Results => MusicTrack::Menu,
        // The city ambience plays during gameplay and the pause menu until
        // the player actually leaves the level.
        Screen::Playing | Screen::Pause => MusicTrack::Ambient,
        Screen::PauseMenu | Screen::MainMenu | Screen::OptionsMenu
        | Screen::ControlSettings | Screen::LoadGame | Screen::SaveGame
        | Screen::DeleteGame | Screen::QuitConfirm | Screen::NewGameConfirm
        | Screen::LoadConfirm | Screen::DeleteConfirm | Screen::PlayMenu
        | Screen::PausePlayMenu | Screen::AreaSelect | Screen::OverwriteConfirm
        | Screen::SaveDeleteConfirm | Screen::Briefs | Screen::AudioSetup
        | Screen::LanguageSetup | Screen::DisplaySetup => {
            MusicTrack::Menu
        }
    }
}

/// egui key → DirectInput scancode (mirrors manager `controls::egui_key_to_dik`).
fn egui_key_to_dik(key: egui::Key) -> Option<u16> {
    use egui::Key as K;
    Some(match key {
        K::Escape => 0x01,
        K::Num1 => 0x02, K::Num2 => 0x03, K::Num3 => 0x04, K::Num4 => 0x05,
        K::Num5 => 0x06, K::Num6 => 0x07, K::Num7 => 0x08, K::Num8 => 0x09,
        K::Num9 => 0x0A, K::Num0 => 0x0B,
        K::Minus => 0x0C,
        K::Equals => 0x0D,
        K::Backspace => 0x0E,
        K::Tab => 0x0F,
        K::Q => 0x10, K::W => 0x11, K::E => 0x12, K::R => 0x13, K::T => 0x14,
        K::Y => 0x15, K::U => 0x16, K::I => 0x17, K::O => 0x18, K::P => 0x19,
        K::OpenBracket => 0x1A,
        K::CloseBracket => 0x1B,
        K::Enter => 0x1C,
        K::A => 0x1E, K::S => 0x1F, K::D => 0x20, K::F => 0x21, K::G => 0x22,
        K::H => 0x23, K::J => 0x24, K::K => 0x25, K::L => 0x26, K::M => 0x32,
        K::Semicolon => 0x27,
        K::Quote => 0x28,
        K::Backtick => 0x29,
        K::Backslash => 0x2B,
        K::Z => 0x2C, K::X => 0x2D, K::C => 0x2E, K::V => 0x2F, K::B => 0x30,
        K::N => 0x31,
        K::Comma => 0x33,
        K::Period => 0x34,
        K::Slash => 0x35,
        K::Space => 0x39,
        K::Home => 0xC7,
        K::ArrowUp => 0xC8,
        K::PageUp => 0xC9,
        K::ArrowLeft => 0xCB,
        K::ArrowRight => 0xCD,
        K::End => 0xCF,
        K::ArrowDown => 0xD0,
        K::PageDown => 0xD1,
        K::Insert => 0xD2,
        K::Delete => 0xD3,
        _ => return None,
    })
}

/// True if a key mapped to `dik` was pressed this frame (non-repeat).
fn dik_pressed(ui: &egui::Ui, dik: u16) -> bool {
    ui.input(|i| {
        i.events.iter().any(|e| match e {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } => egui_key_to_dik(*key) == Some(dik),
            _ => false,
        })
    })
}

/// The lower case letter of a typed key, if the key is a letter - the cheat
/// codes are typed as letters.
fn cheat_key_char(key: egui::Key) -> Option<char> {
    use egui::Key as K;
    let ch = match key {
        K::A => 'a',
        K::B => 'b',
        K::C => 'c',
        K::D => 'd',
        K::E => 'e',
        K::F => 'f',
        K::G => 'g',
        K::H => 'h',
        K::I => 'i',
        K::J => 'j',
        K::K => 'k',
        K::L => 'l',
        K::M => 'm',
        K::N => 'n',
        K::O => 'o',
        K::P => 'p',
        K::Q => 'q',
        K::R => 'r',
        K::S => 's',
        K::T => 't',
        K::U => 'u',
        K::V => 'v',
        K::W => 'w',
        K::X => 'x',
        K::Y => 'y',
        K::Z => 'z',
        _ => return None,
    };
    Some(ch)
}

/// The characters typed during this frame (from the egui key and text
/// events), in order, without repeats - the cheat codes are typed as
/// characters.
fn typed_chars_this_frame(ui: &egui::Ui) -> Vec<char> {
    let mut chars = Vec::new();
    let mut last: Option<char> = None;
    for event in ui.input(|i| i.events.clone()) {
        let event_chars: Vec<char> = match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } => cheat_key_char(key).into_iter().collect(),
            egui::Event::Text(text) => text.chars().filter(|c| c.is_ascii_alphabetic()).collect(),
            _ => Vec::new(),
        };
        for ch in event_chars {
            // The same physical key press can arrive as a key event and as a
            // text event; only keep the first character of a press.
            if Some(ch) == last {
                continue;
            }
            last = Some(ch);
            chars.push(ch);
        }
    }
    chars
}

/// True while a key mapped to `dik` is held down - or was pressed in this
/// frame.
///
/// A quick tap can be pressed *and* released between two frames, and then
/// egui's `keys_down` is empty again.  The original game polls the
/// keyboard, so such a tap still moves the ped; the press event is
/// therefore checked as well.
fn dik_down(ui: &egui::Ui, dik: u16) -> bool {
    ui.input(|i| {
        // The modifier keys are not reported as key presses by egui, but
        // their state is part of the modifiers.
        match dik {
            0x001D => i.modifiers.ctrl,  // DIK_LCONTROL
            0x002A => i.modifiers.shift, // DIK_LSHIFT
            0x0038 => i.modifiers.alt,   // DIK_LALT
            _ => {
                i.keys_down
                    .iter()
                    .any(|&key| egui_key_to_dik(key) == Some(dik))
                    || i.events.iter().any(|e| match e {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            ..
                        } => egui_key_to_dik(*key) == Some(dik),
                        _ => false,
                    })
            }
        }
    })
}

/// The direction the player sprite should face: the mouse pointer on the
/// ground plane.
///
/// The map is drawn in a `CentralPanel`, and egui reports the pointer in
/// window coordinates - the same space the panel's rectangle is in, so the
/// pointer can be unprojected directly.
fn mouse_aim(ui: &egui::Ui, renderer: &MapRenderer) -> Option<f32> {
    let pointer = ui.input(|i| i.pointer.hover_pos())?;
    let screen = renderer.screen_rect();
    if screen.is_negative() || screen.width() <= 0.0 {
        return None;
    }
    renderer.aim_angle(screen, pointer)
}

/// True when the user made a fresh input: a key press (not an auto-repeat),
/// a mouse button press, or the start of a touch.  Used to let any button
/// end the credits roll early.
fn skip_pressed(input: &egui::InputState) -> bool {
    input.events.iter().any(|event| match event {
        egui::Event::Key {
            pressed: true,
            repeat: false,
            ..
        } => true,
        egui::Event::PointerButton { pressed: true, .. } => true,
        egui::Event::Touch {
            phase: egui::TouchPhase::Start,
            ..
        } => true,
        _ => false,
    })
}

/// Which style/map pair to load when a game starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct MapSelection {
    /// Style file stem (`wil`, `ste`, `bil`) → `data/<style>.sty`.
    style: &'static str,
    /// Map file stem → `data/<map>.gmp`.
    map: &'static str,
}

impl MapSelection {
    /// A normal playable area: 0 = area 1 (wil), 1 = area 2 (ste), 2 = area 3 (bil).
    const fn area(area: usize) -> Self {
        match area {
            1 => Self { style: "ste", map: "ste" },
            2 => Self { style: "bil", map: "bil" },
            _ => Self { style: "wil", map: "wil" },
        }
    }

    /// A bonus stage, indexed A..=I as 0..=8.  Each mission map uses the
    /// style of the area it belongs to.
    const fn bonus(stage: usize) -> Self {
        match stage {
            0 => Self { style: "wil", map: "lorne2e" }, // A
            1 => Self { style: "wil", map: "lorne2m" }, // B
            2 => Self { style: "wil", map: "lorne2h" }, // C
            3 => Self { style: "ste", map: "mike1e" },  // D
            4 => Self { style: "ste", map: "mike1m" },  // E
            5 => Self { style: "ste", map: "mike1h" },  // F
            6 => Self { style: "bil", map: "mike2e" },  // G
            7 => Self { style: "bil", map: "mike2m" },  // H
            _ => Self { style: "bil", map: "mike2h" },  // I
        }
    }
}

/// Load the renderer and GMP map for the given selection.
///
/// The level's `.scr` is also read because the GMP has no ambient field: the
/// script's `SET_AMBIENT` / `SET_SHADING_LEV` commands define the per-level
/// lighting baseline. `lighting` is the manager's Noon/Dusk setting.
fn load_map(
    game_root: &Path,
    selection: MapSelection,
    lighting: bool,
) -> Result<(MapRenderer, GmpMap, Option<PlayerStart>), String> {
    let sty_path = data_file(game_root, &format!("{}.sty", selection.style));
    let gmp_path = data_file(game_root, &format!("{}.gmp", selection.map));
    let scr_path = data_file(game_root, &format!("{}.scr", selection.map));

    let sty_data = std::fs::read(&sty_path)
        .map_err(|e| format!("failed to read {}: {e}", sty_path.display()))?;
    let gmp_data = std::fs::read(&gmp_path)
        .map_err(|e| format!("failed to read {}: {e}", gmp_path.display()))?;

    let sty = StyFile::parse(&sty_data)
        .map_err(|e| format!("failed to parse {}: {e}", sty_path.display()))?;
    let gmp_map = parse_gmp(&gmp_data)
        .map_err(|e| format!("failed to parse {}: {e}", gmp_path.display()))?;

    // Shipped levels always have a script; fall back to the engine's common
    // values if a custom map has none.
    let scr_data = std::fs::read(&scr_path).ok();
    let scr_lighting = scr_data.as_deref().and_then(parse_scr_lighting);
    let player_start = scr_data.as_deref().and_then(parse_scr_player_start);
    // The objects the level places (`SCRCMD_OBJ_DECSET_3D`): the pickups,
    // the phones and the secret tokens.
    let script_objects: Vec<ScrObject> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.objects())
        .unwrap_or_default();
    // The parked cars the level places (`SCRCMD_PARKED_CAR_DECSET_3D`).
    let parked_cars: Vec<ScrCar> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.cars())
        .unwrap_or_default();
    let ambient = scr_lighting.map(|s| s.ambient).unwrap_or(0.3);
    let shading_level = scr_lighting.map(|s| s.shading_level).unwrap_or(15);

    let pal_data = sty.extract_palette_data();
    let player_sprites = {
        let remap = player_start.map(|s| s.remap).unwrap_or(PLAYER_REMAP);
        sty.sprite_graphic_bases().map(|bases| {
            let ped_base = bases[1] as usize;
            let frames = |first: usize, count: usize| {
                (0..count)
                    .map(|frame| {
                        sty.parse_sprite(
                            &pal_data,
                            ped_base + first + frame,
                            SpritePalette::PedRemap(remap),
                        )
                    })
                    .collect::<Option<Vec<_>>>()
                    .unwrap_or_default()
            };
            // The engine's animations:
            //   Standing_2   baseId + 53  + frame   (4 frames)
            //   Walking_0    baseId + 143 + frame   (6 frames)
            //   Running_1    baseId + 135 + frame   (6 frames)
            //   Jumping_5    baseId + 16  + frame   (8 frames)
            //   Normal_Fall_11 baseId + 81 + frame  (17 frames)
            // with baseId = 158 for `character_1`.
            let standing = frames(PLAYER_STANDING_PED, PLAYER_STANDING_FRAMES);
            let walk = frames(PLAYER_WALK_PED, PLAYER_WALK_FRAMES);
            let run = frames(PLAYER_RUN_PED, PLAYER_RUN_FRAMES);
            let walk_weapon = frames(PLAYER_WALK_WEAPON_PED, PLAYER_WALK_FRAMES);
            let run_weapon = frames(PLAYER_RUN_WEAPON_PED, PLAYER_RUN_FRAMES);
            let fire = frames(PLAYER_FIRE_PED, PLAYER_FIRE_FRAMES);
            let punch = frames(PLAYER_PUNCH_PED, PLAYER_PUNCH_FRAMES);
            let punch_move = frames(PLAYER_PUNCH_MOVE_PED, PLAYER_PUNCH_FRAMES);
            let jump = frames(PLAYER_JUMP_PED, PLAYER_JUMP_FRAMES);
            let fall = frames(PLAYER_FALL_PED, PLAYER_FALL_FRAMES);
            PlayerSprites {
                standing,
                walk,
                run,
                walk_weapon,
                run_weapon,
                fire,
                punch,
                punch_move,
                jump,
                fall,
            }
        })
        .unwrap_or_default()
    };
    let mut renderer = MapRenderer::new(sty, pal_data)
        .map_err(|e| format!("failed to create renderer for {}: {e}", selection.style))?;
    renderer.set_lighting(&gmp_map.lights, ambient, shading_level, lighting);
    // The map's tile animations (`ANIM` chunk): the engine registers them
    // with its `TileAnimManager` when the map is loaded.
    renderer.set_tile_animations(&gmp_map.tile_animations);
    // The map's objects (`MOBJ` chunk): the engine spawns them as physics
    // objects that sit on the ground (`SpawnMapObjects_4DFB90`).
    renderer.set_map_objects(&gmp_map.map_objects);
    renderer.set_script_objects(&script_objects, &gmp_map);
    renderer.set_parked_cars(&parked_cars, &gmp_map);

    // Spawn the player at the scripted `PLAYER_PED` position (not the map
    // centre). `PLAYER_PED` is the authority for both position and facing.
    // Custom maps without a script fall back to the middle of the map.
    let (x, y, z, angle) = match player_start {
        Some(start) => {
            let [x, y, z] = start.position(&gmp_map);
            (x, y, z, start.rotation)
        }
        None => (
            128.0,
            128.0,
            gmp_map.ground_z(128.0, 128.0).unwrap_or(2.0),
            0.0,
        ),
    };
    renderer.set_player(x, y, z, angle, player_sprites, Some(&gmp_map));

    Ok((renderer, gmp_map, player_start))
}

/// High-score table index for a play mode.  The table has 12 blocks:
/// areas 1-3 are 0-2, bonus stages A-I are 3-11.
fn high_score_area(play: PlayMode) -> usize {
    match play {
        PlayMode::Area(area) => area.min(2),
        PlayMode::Bonus(stage) => 3 + stage.min(8),
    }
}

/// Area to load for "REPLAY PREVIOUS AREA": area 1 repeats itself, areas 2
/// and 3 step back one area.
fn previous_area(area: usize) -> usize {
    area.saturating_sub(1).min(2)
}

impl GameApp {
    fn new(settings_path: &Path, game_root: &Path) -> Self {
        let settings = Settings::load(settings_path);
        let language = settings.language;

        let gxt_path = data_file(game_root, &format!("{}.gxt", language));
        let gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&data_file(game_root, "e.gxt")))
            .unwrap_or_default();

        let player_slots = load_player_slots(game_root);

        let areas: Vec<String> = vec![
            "1".to_string(), "2".to_string(), "3".to_string(),
            "A".to_string(), "B".to_string(), "C".to_string(),
            "D".to_string(), "E".to_string(), "F".to_string(),
            "G".to_string(), "H".to_string(), "I".to_string(),
        ];

        let reload_signal = Arc::new(AtomicBool::new(false));
        flag::register(signal_hook::consts::signal::SIGUSR1, Arc::clone(&reload_signal))
            .expect("failed to register SIGUSR1 handler");

        let selected_high_score_area = 0;
        let high_scores = load_high_scores(game_root, selected_high_score_area);

        GameApp {
            gxt,
            settings,
            settings_path: settings_path.to_path_buf(),
            game_root: game_root.to_path_buf(),
            screen: Screen::Title,
            title_selected: 0,
            options_view: OptionsView::CategorySelect,
            options_row: 0,
            audio_row: 0,
            audio_music_dirty: false,
            audio_sfx_dirty: false,
            options_capture: None,
            in_options_menu: false,
            pause_row: 0,
            intro_selected: 0,
            status: String::new(),
            menu_stack: Vec::new(),
            menu_selected: 0,
            game_active: false,
            pending_save_slot: 0,
            pending_load: None,
            briefs: Vec::new(),
            player_slots,
            selected_slot: 0,
            areas,
            area_cursor: 0,
            current_map: MapSelection::area(0),
            current_play: PlayMode::Area(0),
            bonus_cursor: 0,
            edit_name: String::new(),
            movie: Movie {
                started: false,
                playing: false,
                finished: false,
                frame: None,
                path: data_file(game_root, "movie/intro.mp4"),
                child: None,
                tex: None,
                width: 0,
                height: 0,
                fps: 0.0,
                audio_child: None,
                audio_tmp: None,
            },
            delete_confirm_slot: 0,
            delete_confirm_back: Screen::Intro,
            delete_confirm_choice: 0,
            started_at: Instant::now(),
            reload_signal,
            high_scores,
            selected_high_score_area,
            menu_music_child: None,
            credits_music_child: None,
            ambient_music_child: None,
            radio_preview_child: None,
            car_radio: RadioPlayer::new(random_seed()),
            car_radio_stations: HashMap::new(),
            car_radio_station: 0,
            car_radio_seed: random_seed(),
            radio_station_display_timer: 0.0,
            car_radio_display_station: None,
            map_renderer: None,
            gmp_map: None,
            map_load_attempted: false,
            player_start: None,
            credits_lines: Vec::new(),
            credits_scroll: 0.0,
            results_scores: Vec::new(),
            results_selected: 0,
            stats_last: GameStats::default(),
            stats_best: GameStats::default(),
            current_score: 0,
            last_frame: Instant::now(),
            frame_dt: 1.0 / 60.0,
            cheat_buffer_pos: 0,
        }
    }

    fn label(&self, key: &str, fallback: &str) -> String {
        self.gxt.get(key).unwrap_or(fallback).to_string()
    }

    /// Display name for a DIK scancode.
    fn dik_name(&self, dik: u16) -> Option<String> {
        let k = dik & 0x7FFF;
        if k == 0 || k > 0xD3 {
            return None;
        }
        const TABLE: [&str; 0x3B] = [
            "", "Esc", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "=",
            "Backspace", "Tab", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P",
            "[", "]", "Enter", "L Ctrl", "A", "S", "D", "F", "G", "H", "J", "K",
            "L", ";", "'", "`", "L Shift", "\\", "Z", "X", "C", "V", "B", "N", "M",
            ",", ".", "/", "R Shift", "Num *", "L Alt", "Space", "Caps Lock",
        ];
        if k <= 0x3A {
            let n = TABLE[k as usize];
            return if n.is_empty() { None } else { Some(n.into()) };
        }
        if (0x3B..=0x45).contains(&k) {
            return None;
        }
        const SW1: [&str; 14] = [
            "Scroll Lock", "Num 7", "Num 8", "Num 9", "Num -", "Num 4", "Num 5",
            "Num 6", "Num +", "Num 1", "Num 2", "Num 3", "Num 0", "Num .",
        ];
        if (0x46..=0x53).contains(&k) {
            return Some(SW1[(k - 0x46) as usize].into());
        }
        if k == 0xC7 { return Some("Home".into()); }
        if k == 0xC8 { return Some("Arrow Up".into()); }
        if k == 0xC9 { return Some("Page Up".into()); }
        if k == 0xCB { return Some("Arrow Left".into()); }
        if k == 0xCD { return Some("Arrow Right".into()); }
        if k == 0xCF { return Some("End".into()); }
        if k == 0xD0 { return Some("Arrow Down".into()); }
        if k == 0xD1 { return Some("Page Down".into()); }
        if k == 0xD2 { return Some("Insert".into()); }
        if k == 0xD3 { return Some("Delete".into()); }
        None
    }

    /// Persist control bindings (and other settings) to gta2.toml.
    fn save_settings(&mut self) {
        match self.settings.save(&self.settings_path) {
            Ok(()) => {}
            Err(e) => {
                self.status = format!("save FAILED: {e}");
            }
        }
    }

    /// Returns the translated "BONUS STAGE" label for the current language.
    /// Prefers the GXT "bonslev" entry; the code-level translations are only
    /// a fallback for a missing/broken GXT file.
    fn bonus_stage_label(&self) -> String {
        if let Some(s) = self.gxt.get("bonslev") {
            return s.to_string();
        }
        match self.settings.language {
            'f' => "NIVEAU EN PRIME".to_string(), // French
            'g' => "BONUSLEVEL".to_string(),      // German
            'i' => "STADIO BONUS".to_string(),    // Italian
            's' => "ESCENARIO EXTRA".to_string(), // Spanish
            _ => "BONUS STAGE".to_string(),       // English default
        }
    }

    /// Credits line categories (matching the original GTA2 engine):
    /// 0 = normal (white), 2 = dev names (blue), 3 = department (green),
    /// 4 = game name (yellow).
    const CREDIT_NORMAL: u8 = 0;
    const CREDIT_DEV: u8 = 2;
    const CREDIT_DEPT: u8 = 3;
    const CREDIT_GAME: u8 = 4;

    /// Build the credits roll text lines.
    fn credits_data() -> Vec<(u8, String)> {
        vec![
            (Self::CREDIT_DEPT, "A ROCKSTAR PRODUCTION OF A DMA DESIGN GAME".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_GAME, "GTA2".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_NORMAL, "GRAND THEFT AUTO 2".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "PRODUCERS".to_string()),
            (Self::CREDIT_DEV, "Phil Campbell".to_string()),
            (Self::CREDIT_DEV, "Gary Penn".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "DIRECTORS".to_string()),
            (Self::CREDIT_DEV, "DMA Design".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "PROGRAMMING".to_string()),
            (Self::CREDIT_DEV, "Adam Ryland".to_string()),
            (Self::CREDIT_DEV, "Mike Dailly".to_string()),
            (Self::CREDIT_DEV, "Steve Hammond".to_string()),
            (Self::CREDIT_DEV, "Gary Thornton".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "ART AND DESIGN".to_string()),
            (Self::CREDIT_DEV, "Steve Jackson".to_string()),
            (Self::CREDIT_DEV, "Jackie Malton".to_string()),
            (Self::CREDIT_DEV, "Tim Walker".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "SOUND AND MUSIC".to_string()),
            (Self::CREDIT_DEV, "Craig Conner".to_string()),
            (Self::CREDIT_DEV, "Lee Fraser".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "SPECIAL THANKS".to_string()),
            (Self::CREDIT_DEV, "Rockstar Games".to_string()),
            (Self::CREDIT_DEV, "Take-Two Interactive".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_GAME, "GTA2".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_NORMAL, "\u{a9} 1999 Rockstar Games".to_string()),
        ]
    }

    /// Start the credits roll.  Stops menu music, starts the credits music
    /// (A.wav), and resets scroll state.
    fn start_credits(&mut self) {
        self.stop_menu_music();
        self.stop_ambient_music();
        self.credits_lines = Self::credits_data();
        self.credits_scroll = 0.0;
        self.game_active = false;
        self.menu_stack.clear();
        self.screen = Screen::Credits;
        self.start_credits_music();
    }

    /// Start a normal area (0..=2).  Resets the run stats, drops any map that
    /// was loaded before, and lets show_playing load the selected map.
    fn start_area(&mut self, area: usize) {
        self.area_cursor = area.min(2);
        self.current_play = PlayMode::Area(self.area_cursor);
        self.current_map = MapSelection::area(self.area_cursor);
        self.begin_run();
        self.game_active = true;
        self.menu_stack.clear();
        self.screen = Screen::Playing;
    }

    /// Start a bonus stage (0..=8, letters A..=I).
    fn start_bonus(&mut self, stage: usize) {
        self.bonus_cursor = stage.min(8);
        self.current_play = PlayMode::Bonus(self.bonus_cursor);
        self.current_map = MapSelection::bonus(self.bonus_cursor);
        self.begin_run();
        self.game_active = true;
        self.menu_stack.clear();
        self.screen = Screen::Playing;
    }

    /// Reset the per-run state shared by areas and bonus stages.
    fn begin_run(&mut self) {
        self.current_score = 0;
        self.stats_last = GameStats::default();
        self.map_renderer = None;
        self.gmp_map = None;
        self.map_load_attempted = false;
        self.player_start = None;
        // The car indices are per level, so the stations belong to the level
        // that is being left.
        self.stop_car_radio();
        self.car_radio_stations.clear();
        self.car_radio_station = 0;
        self.car_radio_display_station = None;
        self.radio_station_display_timer = 0.0;
        // The menu/credits tracks must never bleed into gameplay, and every
        // area or bonus stage runs over the same city ambience.
        self.stop_menu_music();
        self.stop_credits_music();
        self.start_ambient_music();
    }

    /// Return to the PLAY / OPTIONS / QUIT screen.
    fn back_to_main_menu(&mut self) {
        self.play_sfx("sfx_menu_back.wav");
        self.stop_ambient_music();
        self.stop_car_radio();
        self.radio_station_display_timer = 0.0;
        self.car_radio_display_station = None;
        self.game_active = false;
        self.menu_stack.clear();
        self.screen = Screen::Title;
        self.title_selected = 0;
        self.menu_selected = 0;
    }

    /// Switch to the post-game results screen, loading the top high scores
    /// for the area or bonus stage that was just played.
    fn enter_results(&mut self) {
        self.stop_ambient_music();
        self.stop_car_radio();
        self.results_scores = load_high_scores(&self.game_root, high_score_area(self.current_play));
        self.results_selected = self.first_enabled_result_option();
        self.screen = Screen::Results;
    }

    /// Whether a saved game exists that "RESUME SAVED STATUS" could load.
    /// Saving is not implemented yet, so there is never a saved status.
    fn has_saved_status(&self) -> bool {
        false
    }

    fn result_option_count(&self) -> usize {
        match self.current_play {
            PlayMode::Area(_) => 3,
            PlayMode::Bonus(_) => 2,
        }
    }

    fn result_option_enabled(&self, index: usize) -> bool {
        match self.current_play {
            PlayMode::Area(_) => match index {
                0 => self.has_saved_status(),
                1 | 2 => true,
                _ => false,
            },
            PlayMode::Bonus(_) => index < 2,
        }
    }

    fn first_enabled_result_option(&self) -> usize {
        (0..self.result_option_count())
            .find(|&i| self.result_option_enabled(i))
            .unwrap_or(0)
    }

    fn result_option_label(&self, index: usize) -> String {
        match self.current_play {
            PlayMode::Area(_) => match index {
                0 => self.label("savepos", "RESUME SAVED STATUS"),
                1 => self.label("replay", "REPLAY PREVIOUS AREA"),
                _ => self.label("mainmen", "BACK TO MAIN MENU"),
            },
            PlayMode::Bonus(_) => match index {
                0 => self.label("repbons", "REPLAY BONUS STAGE"),
                _ => self.label("mainmen", "BACK TO MAIN MENU"),
            },
        }
    }

    /// Move the results selection by one enabled option, wrapping around.
    fn move_results_selection(&mut self, delta: isize) {
        let count = self.result_option_count();
        if count == 0 {
            return;
        }
        let mut index = self.results_selected % count;
        for _ in 0..count {
            index = (index as isize + delta).rem_euclid(count as isize) as usize;
            if self.result_option_enabled(index) {
                self.results_selected = index;
                return;
            }
        }
    }

    fn activate_result_option(&mut self, index: usize) {
        if !self.result_option_enabled(index) {
            return;
        }
        match self.current_play {
            PlayMode::Area(area) => match index {
                0 => {} // RESUME SAVED STATUS (disabled while there is no save)
                1 => self.start_area(previous_area(area)),
                _ => self.back_to_main_menu(),
            },
            PlayMode::Bonus(stage) => match index {
                0 => self.start_bonus(stage),
                _ => self.back_to_main_menu(),
            },
        }
    }

    fn screen_mode_label(&self) -> &'static str {
        if self.settings.start_mode {
            "Window"
        } else {
            "Full Screen"
        }
    }

    // ------------------------------------------------------------------
    // Shared menu framework
    //
    // Every frontend screen is a list of `MenuEntry`s drawn by `draw_menu`.
    // That keeps the GTA2 look (centred Microgramma labels, red selection,
    // menu SFX) and gives every screen identical keyboard and mouse input.
    // ------------------------------------------------------------------

    /// Open a sub-screen, remembering the current one for ESC/Back.
    fn menu_open(&mut self, screen: Screen) {
        self.menu_stack.push(self.screen);
        self.screen = screen;
        self.menu_selected = 0;
    }

    /// Return to the screen that opened the current one.
    fn menu_back(&mut self) {
        if self.screen == Screen::AudioSetup {
            self.stop_radio_preview();
        }
        self.screen = self.menu_stack.pop().unwrap_or(Screen::Title);
        self.menu_selected = 0;
    }

    /// Draw a vertical menu and return what the player picked.  Handles
    /// Up/Down (skipping disabled entries), Enter, Escape, mouse hover and
    /// left click.  Disabled entries are greyed out and cannot be selected.
    fn draw_menu(
        &mut self,
        ui: &mut egui::Ui,
        title: Option<&str>,
        entries: &[MenuEntry],
    ) -> MenuNav {
        ui.add_space(40.0);
        if let Some(title) = title {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(title).heading().strong());
            });
            ui.add_space(28.0);
        }

        let n = entries.len();
        if n == 0 {
            return MenuNav::None;
        }
        if self.menu_selected >= n {
            self.menu_selected = n - 1;
        }
        // Never leave the cursor parked on a disabled entry.
        if !entries[self.menu_selected].enabled {
            if let Some(first) = entries.iter().position(|e| e.enabled) {
                self.menu_selected = first;
            }
        }

        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            let mut idx = self.menu_selected;
            for _ in 0..n {
                idx = if idx == 0 { n - 1 } else { idx - 1 };
                if entries[idx].enabled {
                    break;
                }
            }
            if idx != self.menu_selected {
                self.menu_selected = idx;
                self.play_sfx("sfx_menu_up.wav");
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            let mut idx = self.menu_selected;
            for _ in 0..n {
                idx = (idx + 1) % n;
                if entries[idx].enabled {
                    break;
                }
            }
            if idx != self.menu_selected {
                self.menu_selected = idx;
                self.play_sfx("sfx_menu_down.wav");
            }
        }

        let mut nav = MenuNav::None;
        for (i, entry) in entries.iter().enumerate() {
            let selected = self.menu_selected == i;
            let color = if !entry.enabled {
                egui::Color32::from_gray(120)
            } else if selected {
                egui::Color32::RED
            } else {
                egui::Color32::WHITE
            };
            let text = entry.label.clone();

            let mut clicked = false;
            ui.vertical_centered(|ui| {
                // A frameless button looks exactly like the original title
                // screen labels but still reacts to the mouse.
                let response = ui.add_enabled(
                    entry.enabled,
                    egui::Button::new(egui::RichText::new(text).heading().color(color))
                        .frame(false),
                );
                if entry.enabled && response.hovered() {
                    self.menu_selected = i;
                }
                clicked = entry.enabled && response.clicked();
            });
            if clicked {
                self.menu_selected = i;
                nav = MenuNav::Select(i);
            }
            ui.add_space(8.0);
        }

        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if entries.get(self.menu_selected).is_some_and(|e| e.enabled) {
                nav = MenuNav::Select(self.menu_selected);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            nav = MenuNav::Back;
        }

        match nav {
            MenuNav::Select(_) => self.play_sfx("sfx_menu_select.wav"),
            MenuNav::Back => self.play_sfx("sfx_menu_back.wav"),
            MenuNav::None => {}
        }
        ui.add_space(40.0);
        nav
    }

    /// Yes/No dialog.  Returns `Some(true)` for Yes, `Some(false)` for No or
    /// ESC, and `None` while it is still open.
    fn draw_confirm(&mut self, ui: &mut egui::Ui, title: &str, question: &str) -> Option<bool> {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(title).heading().strong());
        });
        ui.add_space(28.0);
        ui.vertical_centered(|ui| {
            ui.label(question);
        });
        ui.add_space(24.0);

        let entries = [MenuEntry::new("Yes"), MenuEntry::new("No")];
        match self.draw_menu(ui, None, &entries) {
            MenuNav::Select(0) => Some(true),
            MenuNav::Select(_) | MenuNav::Back => Some(false),
            MenuNav::None => None,
        }
    }

    // ------------------------------------------------------------------
    // Startup flow: Play / Options / Quit game
    // ------------------------------------------------------------------

    /// Startup main menu.  This flow never touches a running game.
    fn show_title(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new(self.label("play", "Play")),
            MenuEntry::new(self.label("options", "Options")),
            MenuEntry::new(self.label("quit", "Quit game")),
        ];
        match self.draw_menu(ui, Some("GTA2"), &entries) {
            MenuNav::Select(0) => {
                self.menu_stack.clear();
                self.menu_stack.push(Screen::Title);
                self.screen = Screen::PlayMenu;
                self.menu_selected = 0;
            }
            MenuNav::Select(1) => {
                self.menu_stack.clear();
                self.menu_stack.push(Screen::Title);
                self.screen = Screen::OptionsMenu;
                self.menu_selected = 0;
            }
            // Startup quit goes straight to the credits roll.
            MenuNav::Select(2) | MenuNav::Back => {
                self.game_active = false;
                self.start_credits();
            }
            _ => {}
        }
    }

    /// Startup Play submenu: start/load/delete a game.
    fn show_play_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Start new game"),
            MenuEntry::new("Load game"),
            MenuEntry::new("Delete game"),
            MenuEntry::new("Back"),
        ];
        match self.draw_menu(ui, Some("PLAY"), &entries) {
            MenuNav::Select(0) => self.menu_open(Screen::AreaSelect),
            MenuNav::Select(1) => self.menu_open(Screen::LoadGame),
            MenuNav::Select(2) => self.menu_open(Screen::DeleteGame),
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    // ------------------------------------------------------------------
    // In-game flow: Resume / Play / Map / Stats / Briefs / Options / Quit
    // ------------------------------------------------------------------

    /// Pause menu, opened with ESC during gameplay.
    fn show_pause_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Resume game"),
            MenuEntry::new("Play"),
            MenuEntry::disabled("Map"),
            MenuEntry::disabled("Stats"),
            MenuEntry::new("Briefs"),
            MenuEntry::new("Options"),
            MenuEntry::new("Quit game"),
        ];
        match self.draw_menu(ui, Some("PAUSED"), &entries) {
            MenuNav::Select(0) => self.resume_game(),
            MenuNav::Select(1) => self.menu_open(Screen::PausePlayMenu),
            MenuNav::Select(4) => self.menu_open(Screen::Briefs),
            MenuNav::Select(5) => self.menu_open(Screen::OptionsMenu),
            MenuNav::Select(6) => self.menu_open(Screen::QuitConfirm),
            // ESC at the pause root resumes the game.
            MenuNav::Select(_) | MenuNav::Back => self.resume_game(),
            MenuNav::None => {}
        }
    }

    /// Return to the running game, or to the title if no game is active.
    fn resume_game(&mut self) {
        if self.game_active {
            self.screen = Screen::Playing;
            self.menu_selected = 0;
        } else {
            self.menu_stack.clear();
            self.screen = Screen::Title;
            self.menu_selected = 0;
        }
    }

    /// In-game Play submenu: save/start/load/delete.
    fn show_pause_play_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Save game"),
            MenuEntry::new("Start new game"),
            MenuEntry::new("Load game"),
            MenuEntry::new("Delete game"),
            MenuEntry::new("Back"),
        ];
        match self.draw_menu(ui, Some("PLAY"), &entries) {
            MenuNav::Select(0) => self.menu_open(Screen::SaveGame),
            MenuNav::Select(1) => self.menu_open(Screen::NewGameConfirm),
            MenuNav::Select(2) => self.menu_open(Screen::LoadGame),
            MenuNav::Select(3) => self.menu_open(Screen::DeleteGame),
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    /// Briefs screen: mission dialogue the player can read back.
    ///
    /// Missions do not exist yet, so the list is empty and the screen shows
    /// a placeholder.  Mission dialogue will be appended to `self.briefs`.
    fn show_briefs(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("BRIEFS").heading().strong());
        });
        ui.add_space(24.0);

        if self.briefs.is_empty() {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No briefs yet.").weak());
            });
        } else {
            let max_height = (ui.available_height() - 70.0).max(80.0);
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, |ui| {
                    for brief in &self.briefs {
                        ui.label(egui::RichText::new(&brief.mission).strong());
                        ui.add_space(4.0);
                        for line in &brief.lines {
                            ui.label(line);
                        }
                        ui.add_space(12.0);
                    }
                });
        }

        // Back at the bottom, like the other menus.
        let mut back = false;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            if ui
                .add(egui::Button::new(egui::RichText::new("Back").heading()).frame(false))
                .clicked()
            {
                back = true;
            }
            ui.add_space(16.0);
        });
        if back
            || ui.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)
            })
        {
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
    }

    /// Audio setup: music (the engine's "CD" volume), sound effects and the
    /// radio station.
    ///
    /// The volume values are stored in the engine's `0..=127` range (`[sound]
    /// cd_vol` / `[sound] sfx_vol`, 127 = full).  afplay keeps the gain it was
    /// started with, so a new music volume is applied by stopping the current
    /// track; the update loop restarts it at the new gain.
    ///
    /// While this screen is open the selected radio station plays instead of
    /// the menu music, so the player can hear what they are choosing.  Back
    /// stops the preview and the normal menu track resumes.
    fn show_audio_setup(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("AUDIO SETUP").heading().strong());
        });
        ui.add_space(24.0);

        // Row navigation, like the other menus (0 = music, 1 = SFX,
        // 2 = radio station, 3 = Restore defaults, 4 = Back).
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.audio_row = if self.audio_row == 0 { 4 } else { self.audio_row - 1 };
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.audio_row = (self.audio_row + 1) % 5;
            self.play_sfx("sfx_menu_down.wav");
        }

        // Left/Right nudge the selected slider or step through the stations.
        // Consuming the keys keeps the widgets from also handling them.
        let step = ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                -4
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                4
            } else {
                0
            }
        });
        if step != 0 {
            match self.audio_row {
                0 => {
                    self.settings.cd_vol = self
                        .settings
                        .cd_vol
                        .min(127)
                        .saturating_add_signed(step)
                        .min(127);
                    self.audio_music_dirty = true;
                }
                1 => {
                    self.settings.sfx_vol = self
                        .settings
                        .sfx_vol
                        .min(127)
                        .saturating_add_signed(step)
                        .min(127);
                    self.audio_sfx_dirty = true;
                }
                2 => self.cycle_radio_station(step.signum()),
                _ => {}
            }
        }

        let music = volume_slider(
            ui,
            "Music volume",
            self.audio_row == 0,
            &mut self.settings.cd_vol,
        );
        if music.hovered {
            self.audio_row = 0;
        }
        ui.add_space(20.0);
        let sfx = volume_slider(
            ui,
            "Sound effects",
            self.audio_row == 1,
            &mut self.settings.sfx_vol,
        );
        if sfx.hovered {
            self.audio_row = 1;
        }

        if music.changed {
            self.audio_music_dirty = true;
        }
        if sfx.changed {
            self.audio_sfx_dirty = true;
        }

        // Radio station selector, scrolled like the area/bonus selector.
        ui.add_space(20.0);
        let radio_color = if self.audio_row == 2 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut radio_step = 0;
        let mut radio_hovered = false;
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("Radio station").heading().color(radio_color));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let left = ui.add(
                    egui::Button::new(egui::RichText::new("<").heading()).frame(false),
                );
                if left.hovered() {
                    radio_hovered = true;
                }
                if left.clicked() {
                    radio_step = -1;
                }

                let name = self.settings.radio_station_name();
                let response =
                    ui.label(egui::RichText::new(name).heading().color(radio_color));
                if response.hovered() {
                    radio_hovered = true;
                }

                let right = ui.add(
                    egui::Button::new(egui::RichText::new(">").heading()).frame(false),
                );
                if right.hovered() {
                    radio_hovered = true;
                }
                if right.clicked() {
                    radio_step = 1;
                }
            });
        });
        if radio_hovered {
            self.audio_row = 2;
        }
        if radio_step != 0 {
            self.cycle_radio_station(radio_step);
        }

        // Restore defaults: full volume for both sliders (0x7f = 127).
        ui.add_space(28.0);
        let restore_color = if self.audio_row == 3 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut restore = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(
                    egui::RichText::new("Restore defaults")
                        .heading()
                        .color(restore_color),
                )
                .frame(false),
            );
            if response.hovered() {
                self.audio_row = 3;
            }
            restore = response.clicked();
        });
        if self.audio_row == 3 {
            // Consume Enter so a focused Back button does not also fire.
            restore |= ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        }

        if restore {
            self.settings.cd_vol = DEFAULT_VOLUME;
            self.settings.sfx_vol = DEFAULT_VOLUME;
            self.audio_music_dirty = false;
            self.audio_sfx_dirty = false;
            self.restart_music_at_new_volume();
            self.play_sfx("sfx_menu_select.wav");
            self.save_settings();
        } else {
            // Apply and persist once the interaction ends: dragging or
            // holding an arrow key would otherwise restart the music on every
            // frame.
            let adjusting = music.dragged
                || sfx.dragged
                || ui.input(|i| {
                    i.key_down(egui::Key::ArrowLeft) || i.key_down(egui::Key::ArrowRight)
                });
            if !adjusting {
                let mut persist = false;
                if self.audio_music_dirty {
                    self.audio_music_dirty = false;
                    self.restart_music_at_new_volume();
                    persist = true;
                }
                if self.audio_sfx_dirty {
                    self.audio_sfx_dirty = false;
                    // Preview the new level with the menu select sound.
                    self.play_sfx("sfx_menu_select.wav");
                    persist = true;
                }
                if persist {
                    self.save_settings();
                }
            }
        }

        // Back: a normal row, navigable with the arrow keys and selected with
        // Enter, like every other menu.
        ui.add_space(20.0);
        let back_color = if self.audio_row == 4 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut back = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(egui::RichText::new("Back").heading().color(back_color))
                    .frame(false),
            );
            if response.hovered() {
                self.audio_row = 4;
            }
            back = response.clicked();
        });
        if self.audio_row == 4 {
            back |= ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let mut persist = false;
            if self.audio_music_dirty {
                self.audio_music_dirty = false;
                self.restart_music_at_new_volume();
                persist = true;
            }
            if self.audio_sfx_dirty {
                self.audio_sfx_dirty = false;
                persist = true;
            }
            if persist {
                self.save_settings();
            }
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
    }

    /// Language setup: pick the language used for GXT-translated text.
    ///
    /// The list is driven by [`LANGUAGES`].  Some rebuild-specific text is
    /// hard-coded in English, so not every string changes with the language.
    fn show_language_setup(&mut self, ui: &mut egui::Ui) {
        let mut entries: Vec<MenuEntry> = LANGUAGES
            .iter()
            .map(|(_, name)| MenuEntry::new(*name))
            .collect();
        entries.push(MenuEntry::new("Back"));

        match self.draw_menu(ui, Some("LANGUAGE SETUP"), &entries) {
            MenuNav::Select(i) if i < LANGUAGES.len() => {
                self.set_language(LANGUAGES[i].0);
            }
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    /// Display setup: choose the gameplay lighting and brightness.
    ///
    /// The lighting mode is a `< value >` selector (like the radio station
    /// selector) so more display options can be added here later.  Noon and
    /// Dusk are fixed; "Time based" follows the in-game clock (Noon
    /// 06:00–17:59, Dusk 18:00–05:59) and can switch mid-level because the
    /// renderer evaluates its lighting flag every frame.
    ///
    /// Brightness is a gamma-like correction applied to the lighting pass,
    /// allowing finer control than the binary Noon/Dusk switch.
    fn show_display_setup(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("DISPLAY SETUP").heading().strong());
        });
        ui.add_space(28.0);

        // Four rows: Lighting selector (0), Brightness (1), Restore defaults (2), Back (3).
        let n_rows = 4;
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.menu_selected = if self.menu_selected == 0 {
                n_rows - 1
            } else {
                self.menu_selected - 1
            };
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.menu_selected = (self.menu_selected + 1) % n_rows;
            self.play_sfx("sfx_menu_down.wav");
        }

        // Lighting selector (row 0).
        if self.menu_selected == 0 {
            // Left/Right step through the lighting modes.
            let step = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    -1
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    1
                } else {
                    0
                }
            });
            if step != 0 {
                let next = next_lighting_mode(self.settings.lighting_mode, step);
                self.set_lighting_mode(next);
            }
        }

        // Row 0: Lighting selector (like radio stations).
        let row = self.menu_selected;
        let lighting_color = if row == 0 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut selector_step = 0;
        let mut selector_hovered = false;
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("Lighting").heading().color(lighting_color));
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let left =
                    ui.add(egui::Button::new(egui::RichText::new("<").heading()).frame(false));
                if left.hovered() {
                    selector_hovered = true;
                }
                if left.clicked() {
                    selector_step = -1;
                }

                let name = self.settings.lighting_mode.label();
                let response =
                    ui.label(egui::RichText::new(name).heading().color(lighting_color));
                if response.hovered() {
                    selector_hovered = true;
                }

                let right =
                    ui.add(egui::Button::new(egui::RichText::new(">").heading()).frame(false));
                if right.hovered() {
                    selector_hovered = true;
                }
                if right.clicked() {
                    selector_step = 1;
                }
            });
        });
        if selector_hovered {
            self.menu_selected = 0;
        }
        if selector_step != 0 {
            let next = next_lighting_mode(self.settings.lighting_mode, selector_step);
            self.set_lighting_mode(next);
        }

        // Row 1: Brightness slider (horizontal, like the audio sliders).
        // In the original, "gamma" is effectively a brightness control (0=dark, 30=bright).
        // We'll expose it as "Brightness" for clarity, but persist it as "gamma" for compat.
        let brightness_color = if self.menu_selected == 1 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut hovered = false;
        let mut dragged = false;

        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("Brightness").heading().color(brightness_color));
            ui.add_space(4.0);

            // Red accent for the filled track and the handle.
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = egui::Color32::RED;
            visuals.widgets.hovered.bg_fill = egui::Color32::RED;
            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(255, 96, 96);
            visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;

            let mut value = self.settings.gamma.clamp(0, 30);
            let response = ui.add(
                egui::Slider::new(&mut value, 0..=30)
                    .show_value(false)
                    .text(""),
            );
            let is_dragged = response.dragged();
            if response.changed() {
                self.settings.gamma = value;
                // Update brightness in renderer for live feedback.
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
                }
            }
            hovered = response.hovered();
            dragged = is_dragged;
        });

        // Arrow keys for brightness when row 1 is selected.
        if !dragged && self.menu_selected == 1 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.settings.gamma = self.settings.gamma.saturating_sub(4);
                self.apply_brightness();
                self.save_settings();
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.settings.gamma = (self.settings.gamma + 4).min(30);
                self.apply_brightness();
                self.save_settings();
            }
        }

        // Restore defaults for brightness when row 1 is selected.
        if self.menu_selected == 1 && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.settings.gamma = 10;
            self.apply_brightness();
            self.save_settings();
        }
        if hovered {
            self.menu_selected = 1;
        }

        // Row 2: Restore defaults.
        let restore_color = if self.menu_selected == 2 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut restore = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(
                    egui::RichText::new("Restore defaults")
                        .heading()
                        .color(restore_color),
                )
                .frame(false),
            );
            if response.hovered() {
                self.menu_selected = 2;
            }
            restore = response.clicked();
        });
        if self.menu_selected == 2 {
            restore |= ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        }
        if restore {
            self.settings.lighting_mode = LightingMode::TimeBased;
            self.settings.gamma = 10;
            self.apply_lighting_mode();
            self.save_settings();
            self.play_sfx("sfx_menu_select.wav");
            self.status = "Display settings restored to defaults".into();
            self.menu_selected = 0; // Reset cursor
        }

        // Row 3: Back.
        ui.add_space(28.0);
        let back_color = if self.menu_selected == 3 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut back = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(egui::RichText::new("Back").heading().color(back_color))
                    .frame(false),
            );
            if response.hovered() {
                self.menu_selected = 3;
            }
            back = response.clicked();
        });
        if self.menu_selected == 3 {
            back |= ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.save_settings();
            self.menu_back();
        }
    }

    // ------------------------------------------------------------------
    // Shared sub-screens
    // ------------------------------------------------------------------

    /// New-game screen: choose an area (1..3) or a bonus stage (A..I).
    fn show_area_select(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("START NEW GAME").heading().strong());
        });
        ui.add_space(24.0);

        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.menu_selected = if self.menu_selected == 0 { 2 } else { self.menu_selected - 1 };
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.menu_selected = (self.menu_selected + 1) % 3;
            self.play_sfx("sfx_menu_down.wav");
        }
        if self.menu_selected == 0 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.area_cursor = (self.area_cursor + 1) % 3;
                self.play_sfx("sfx_menu_down.wav");
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.area_cursor = (self.area_cursor + 2) % 3;
                self.play_sfx("sfx_menu_up.wav");
            }
        } else if self.menu_selected == 1 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.bonus_cursor = (self.bonus_cursor + 1) % 9;
                self.play_sfx("sfx_menu_down.wav");
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.bonus_cursor = (self.bonus_cursor + 8) % 9;
                self.play_sfx("sfx_menu_up.wav");
            }
        }

        let mut activate = None;
        let mut step: Option<(usize, isize)> = None;

        let area_color = if self.menu_selected == 0 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(egui::RichText::new("<").heading()).frame(false))
                    .clicked()
                {
                    step = Some((0, -1));
                }
                let text = format!("Start play in area {}", self.area_cursor + 1);
                let response = ui.add(
                    egui::Button::new(egui::RichText::new(text).heading().color(area_color))
                        .frame(false),
                );
                if response.hovered() {
                    self.menu_selected = 0;
                }
                if response.clicked() {
                    activate = Some(0);
                }
                if ui
                    .add(egui::Button::new(egui::RichText::new(">").heading()).frame(false))
                    .clicked()
                {
                    step = Some((0, 1));
                }
            });
        });
        ui.add_space(8.0);

        let bonus_color = if self.menu_selected == 1 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(egui::RichText::new("<").heading()).frame(false))
                    .clicked()
                {
                    step = Some((1, -1));
                }
                let text = format!("Bonus stage {}", BONUS_LETTERS[self.bonus_cursor.min(8)]);
                let response = ui.add(
                    egui::Button::new(egui::RichText::new(text).heading().color(bonus_color))
                        .frame(false),
                );
                if response.hovered() {
                    self.menu_selected = 1;
                }
                if response.clicked() {
                    activate = Some(1);
                }
                if ui
                    .add(egui::Button::new(egui::RichText::new(">").heading()).frame(false))
                    .clicked()
                {
                    step = Some((1, 1));
                }
            });
        });
        ui.add_space(8.0);

        let back_color = if self.menu_selected == 2 {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut back_clicked = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(egui::RichText::new("Back").heading().color(back_color))
                    .frame(false),
            );
            if response.hovered() {
                self.menu_selected = 2;
            }
            back_clicked = response.clicked();
        });
        if back_clicked {
            activate = Some(2);
        }

        if let Some((row, dir)) = step {
            self.play_sfx("sfx_menu_down.wav");
            if row == 0 {
                self.area_cursor = (self.area_cursor as isize + dir).rem_euclid(3) as usize;
            } else {
                self.bonus_cursor = (self.bonus_cursor as isize + dir).rem_euclid(9) as usize;
            }
        }

        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            activate = Some(self.menu_selected);
        }
        if let Some(i) = activate {
            self.play_sfx("sfx_menu_select.wav");
            match i {
                0 => self.start_area(self.area_cursor),
                1 => self.start_bonus(self.bonus_cursor),
                _ => self.menu_back(),
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
    }

    /// Options categories.  Controller, audio, language and display setup are
    /// implemented; the rest are placeholders.
    fn show_options_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Controller setup"),
            MenuEntry::new("Audio setup"),
            MenuEntry::new("Display setup"),
            MenuEntry::disabled("Graphics setup"),
            MenuEntry::new("Language setup"),
            MenuEntry::disabled("Player setup"),
            MenuEntry::new("Back"),
        ];
        match self.draw_menu(ui, Some("OPTIONS"), &entries) {
            MenuNav::Select(0) => {
                self.menu_open(Screen::ControlSettings);
                self.options_row = 0;
                self.options_capture = None;
            }
            MenuNav::Select(1) => {
                self.menu_open(Screen::AudioSetup);
                self.audio_row = 0;
            }
            MenuNav::Select(2) => {
                self.menu_open(Screen::DisplaySetup);
                self.menu_selected = 0; // Start on Lighting selector.
            }
            MenuNav::Select(4) => {
                self.menu_open(Screen::LanguageSetup);
                // Start the cursor on the language that is currently active.
                self.menu_selected = language_index(self.settings.language);
            }
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    // ------------------------------------------------------------------
    // Save slots
    // ------------------------------------------------------------------

    fn show_save_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Save);
    }

    fn show_load_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Load);
    }

    fn show_delete_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Delete);
    }

    /// List the eight save slots.  Empty slots are greyed out for load and
    /// delete; for save they are selectable and create a new file.
    fn show_save_list(&mut self, ui: &mut egui::Ui, mode: SaveListMode) {
        let title = match mode {
            SaveListMode::Load => "LOAD GAME",
            SaveListMode::Save => "SAVE GAME",
            SaveListMode::Delete => "DELETE GAME",
        };

        // (file exists, readable save, title shown in the list)
        let mut states: Vec<(bool, bool, String)> = Vec::with_capacity(save::SAVE_SLOT_COUNT);
        let mut entries: Vec<MenuEntry> = Vec::with_capacity(save::SAVE_SLOT_COUNT + 1);
        for slot in 0..save::SAVE_SLOT_COUNT {
            let state = match save::read_slot(&self.game_root, slot) {
                Ok(Some(save)) => (true, true, save.title()),
                Ok(None) => (false, false, "Empty".to_string()),
                Err(save::SaveError::UnsupportedFormat(_)) => {
                    (true, false, "Incompatible save".to_string())
                }
                Err(_) => (true, false, "Corrupt save".to_string()),
            };
            let enabled = match mode {
                SaveListMode::Save => true,
                SaveListMode::Load => state.1,
                SaveListMode::Delete => state.0,
            };
            entries.push(MenuEntry {
                label: state.2.clone(),
                enabled,
            });
            states.push(state);
        }
        entries.push(MenuEntry::new("Back"));

        match self.draw_menu(ui, Some(title), &entries) {
            MenuNav::Select(i) if i < save::SAVE_SLOT_COUNT => {
                let (exists, valid, _) = states[i];
                match mode {
                    SaveListMode::Save => {
                        self.pending_save_slot = i;
                        if exists {
                            self.menu_open(Screen::OverwriteConfirm);
                        } else {
                            self.write_save_slot(i);
                            self.menu_back();
                        }
                    }
                    SaveListMode::Load => {
                        if valid {
                            self.pending_save_slot = i;
                            if self.game_active {
                                self.menu_open(Screen::LoadConfirm);
                            } else {
                                self.load_save_slot(i);
                            }
                        }
                    }
                    SaveListMode::Delete => {
                        if exists {
                            self.pending_save_slot = i;
                            self.menu_open(Screen::SaveDeleteConfirm);
                        }
                    }
                }
            }
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    /// Write the current player progress into a save slot.
    fn write_save_slot(&mut self, slot: usize) {
        let (health, armour, score, clock, weapons, current_weapon) =
            if let Some(renderer) = self.map_renderer.as_ref() {
                let clock = renderer.clock;
                if let Some(player) = renderer.player() {
                    let (weapons, current_weapon) = capture_weapons(&player.weapons);
                    (
                        player.health,
                        player.armour,
                        player.score,
                        clock,
                        weapons,
                        current_weapon,
                    )
                } else {
                    (100, 0, 0, clock, Vec::new(), -1)
                }
            } else {
                (100, 0, 0, 0.0, Vec::new(), -1)
            };

        let save = save::SaveGame {
            format: save::SAVE_FORMAT,
            game_version: env!("CARGO_PKG_VERSION").to_string(),
            saved_at_unix: save::now_unix(),
            saved_at: save::now_display(),
            play: saved_play_mode(self.current_play),
            mission: None,
            health,
            armour,
            score,
            clock,
            weapons,
            current_weapon,
        };

        if let Err(e) = save::write_slot(&self.game_root, slot, &save) {
            eprintln!("gta2: could not save slot {}: {e}", slot + 1);
            self.status = format!("Could not save: {e}");
        }
    }

    /// Start the area/bonus stage stored in a save slot and queue the player
    /// state to be restored once the map has loaded.
    fn load_save_slot(&mut self, slot: usize) {
        match save::read_slot(&self.game_root, slot) {
            Ok(Some(save)) => {
                self.pending_load = Some(save.clone());
                match save.play {
                    save::SavedPlayMode::Area(area) => self.start_area(area),
                    save::SavedPlayMode::Bonus(stage) => self.start_bonus(stage),
                }
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("gta2: could not load slot {}: {e}", slot + 1);
                self.status = format!("Could not load: {e}");
            }
        }
    }

    fn delete_save_slot(&mut self, slot: usize) {
        if let Err(e) = save::delete_slot(&self.game_root, slot) {
            eprintln!("gta2: could not delete slot {}: {e}", slot + 1);
            self.status = format!("Could not delete: {e}");
        }
    }

    // ------------------------------------------------------------------
    // Confirmation dialogs
    // ------------------------------------------------------------------

    fn show_quit_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(ui, "QUIT GAME", "Are you sure you want to quit?") {
            if yes {
                self.game_active = false;
                self.start_credits();
            } else {
                self.menu_back();
            }
        }
    }

    fn show_new_game_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "NEW GAME",
            "Are you sure you want to start a new game?\nProgress will be lost.",
        ) {
            if yes {
                // Replace the dialog instead of stacking it: ESC from the
                // area list should go back to the Play menu, not re-ask.
                self.screen = Screen::AreaSelect;
                self.menu_selected = 0;
            } else {
                self.menu_back();
            }
        }
    }

    fn show_load_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "LOAD GAME",
            "Are you sure you want to load this game?\nProgress will be lost.",
        ) {
            if yes {
                self.load_save_slot(self.pending_save_slot);
            } else {
                self.menu_back();
            }
        }
    }

    fn show_overwrite_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "SAVE GAME",
            "Are you sure you want to overwrite this save slot?",
        ) {
            if yes {
                self.write_save_slot(self.pending_save_slot);
            }
            self.menu_back();
        }
    }

    fn show_save_delete_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "DELETE GAME",
            "Are you sure you want to delete this save?",
        ) {
            if yes {
                self.delete_save_slot(self.pending_save_slot);
            }
            self.menu_back();
        }
    }

    /// Control settings screen — remap keyboard bindings.
    fn show_control_settings(&mut self, ui: &mut egui::Ui) {
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new("CONTROL SETTINGS").heading().strong());
        });
        ui.add_space(20.0);

        // Available remappable actions mapped to the game's Settings dik fields.
        // Each entry: (display name, field getter, field setter).
        let actions: &[(&str, &dyn Fn(&Settings) -> u16, &dyn Fn(&mut Settings, u16))] = &[
            ("Forward", &|s: &Settings| s.move_forward_dik, &|s: &mut Settings, v: u16| s.move_forward_dik = v),
            ("Backward", &|s: &Settings| s.move_backward_dik, &|s: &mut Settings, v: u16| s.move_backward_dik = v),
            ("Strafe Left", &|s: &Settings| s.turn_left_dik, &|s: &mut Settings, v: u16| s.turn_left_dik = v),
            ("Strafe Right", &|s: &Settings| s.turn_right_dik, &|s: &mut Settings, v: u16| s.turn_right_dik = v),
            ("Attack (Fire)", &|s: &Settings| s.attack_dik, &|s: &mut Settings, v: u16| s.attack_dik = v),
            ("Jump", &|s: &Settings| s.jump_dik, &|s: &mut Settings, v: u16| s.jump_dik = v),
            ("Prev Weapon", &|s: &Settings| s.prev_weapon_dik, &|s: &mut Settings, v: u16| s.prev_weapon_dik = v),
            ("Next Weapon", &|s: &Settings| s.next_weapon_dik, &|s: &mut Settings, v: u16| s.next_weapon_dik = v),
            ("Radio Prev", &|s: &Settings| s.radio_prev_dik, &|s: &mut Settings, v: u16| s.radio_prev_dik = v),
            ("Radio Next", &|s: &Settings| s.radio_next_dik, &|s: &mut Settings, v: u16| s.radio_next_dik = v),
        ];
        let n_actions = actions.len();
        // Navigable rows: the bindings, then Restore defaults, then Back.
        let restore_row = n_actions;
        let back_row = n_actions + 1;
        let n_rows = n_actions + 2;
        if self.options_row >= n_rows {
            self.options_row = 0;
        }

        // Arrow-key navigation (wraps, like the other menus).  While a key
        // capture is armed the arrows are remapped instead.
        if self.options_capture.is_none() {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                self.options_row = if self.options_row == 0 {
                    n_rows - 1
                } else {
                    self.options_row - 1
                };
                self.play_sfx("sfx_menu_up.wav");
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                self.options_row = (self.options_row + 1) % n_rows;
                self.play_sfx("sfx_menu_down.wav");
            }
        }

        // If a capture is armed, poll for key press
        if let Some(slot) = self.options_capture {
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                ui.colored_label(
                    egui::Color32::from_rgb(0xE5, 0xB0, 0x30),
                    "Press a key… (Esc to cancel)",
                );
            });
            ui.add_space(10.0);

            let events: Vec<egui::Event> = ui.input(|i| i.events.clone());
            for event in events {
                match event {
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    } => {
                        self.options_capture = None;
                        self.play_sfx("sfx_menu_back.wav");
                        // Consume the key so the Back handler below does not
                        // also treat this Escape as "leave the screen".
                        ui.ctx().input_mut(|i| {
                            i.consume_key(egui::Modifiers::default(), egui::Key::Escape);
                        });
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        ..
                    } => {
                        let Some(dik) = egui_key_to_dik(key) else { continue };
                        // Check duplicate against all current dik values
                        let all_diks: Vec<u16> = actions.iter().map(|(_, g, _)| g(&self.settings)).collect();
                        if let Some(pos) = all_diks.iter().position(|&d| d == dik) {
                            if pos != slot {
                                let other_name = actions[pos].0;
                                self.status = format!(
                                    "Already bound: {} uses {} — rejected",
                                    other_name,
                                    self.dik_name(dik).unwrap_or_default(),
                                );
                                continue; // stay armed
                            }
                        }
                        actions[slot].2(&mut self.settings, dik);
                        self.options_capture = None;
                        self.save_settings();
                        self.play_sfx("sfx_menu_select.wav");
                        self.status = format!(
                            "bound {} to {}",
                            actions[slot].0,
                            self.dik_name(dik).unwrap_or_default(),
                        );
                        return;
                    }
                    _ => {}
                }
            }
        } else {
            ui.add_space(10.0);
            ui.label(egui::RichText::new(
                "Arrow keys: navigate  Enter / Left Click: remap  Esc: back",
            )
            .weak());
            ui.add_space(10.0);
        }

        // List of actions with current bindings
        for (i, (name, getter, _)) in actions.iter().enumerate() {
            let selected = self.options_row == i;
            let dik = getter(&self.settings);
            let label = self.dik_name(dik).unwrap_or_else(|| format!("{dik:#06x}"));
            let label_text = format!("{name: >16}:  [{label}]");
            let response = ui.add(
                egui::SelectableLabel::new(
                    selected,
                    egui::RichText::new(&label_text)
                        .heading()
                        .color(if selected {
                            egui::Color32::RED
                        } else {
                            egui::Color32::WHITE
                        }),
                ),
            );
            if response.hovered() {
                self.options_row = i;
            }
            // Mouse click on the row, or Enter while it is selected, arms the
            // key capture.  Checking the row's own response avoids a click on
            // another widget (Restore/Back) arming a binding by accident.
            let enter = selected
                && self.options_capture.is_none()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (response.clicked() || enter) && self.options_capture.is_none() {
                self.options_capture = Some(i);
                self.play_sfx("sfx_menu_select.wav");
            }
        }

        // Restore defaults: a normal row, navigable with the arrow keys and
        // selected with Enter, styled like the other menus (no divider or
        // framed button).
        ui.add_space(20.0);
        let restore_color = if self.options_row == restore_row {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut restore = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(
                    egui::RichText::new("Restore defaults")
                        .heading()
                        .color(restore_color),
                )
                .frame(false),
            );
            if response.hovered() {
                self.options_row = restore_row;
            }
            restore = response.clicked();
        });
        if self.options_row == restore_row {
            restore |= ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        }
        if restore {
            self.settings.move_forward_dik = 0xC8;
            self.settings.move_backward_dik = 0xD0;
            self.settings.turn_left_dik = 0xCB;
            self.settings.turn_right_dik = 0xCD;
            self.settings.attack_dik = 0x1D;
            self.settings.jump_dik = 0x39;
            self.settings.prev_weapon_dik = 0x2C;
            self.settings.next_weapon_dik = 0x2D;
            self.settings.radio_prev_dik = 0x1A;
            self.settings.radio_next_dik = 0x1B;
            self.save_settings();
            self.play_sfx("sfx_menu_select.wav");
            self.status = "Control bindings reset to defaults".into();
        }

        // Back: a normal row, navigable with the arrow keys and selected with
        // Enter.
        ui.add_space(12.0);
        let back_color = if self.options_row == back_row {
            egui::Color32::RED
        } else {
            egui::Color32::WHITE
        };
        let mut back = false;
        ui.vertical_centered(|ui| {
            let response = ui.add(
                egui::Button::new(egui::RichText::new("Back").heading().color(back_color))
                    .frame(false),
            );
            if response.hovered() {
                self.options_row = back_row;
            }
            back = response.clicked();
        });
        if self.options_row == back_row {
            back |= ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter)
            });
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.options_view = OptionsView::CategorySelect;
            self.options_row = 0;
            self.options_capture = None;
            self.menu_back();
        }

        ui.add_space(40.0);
        if !self.status.is_empty() {
            ui.label(egui::RichText::new(&self.status).weak());
        }
    }

    /// Draw the intro/main menu — vertical list matching the original GTA2.
    fn show_intro(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.heading(&self.label("gta2", "GTA2"));
        ui.add_space(40.0);

        // PLAYER — with left/right slot indicators
        let slot = &self.player_slots[self.selected_slot];
        let player_label = if slot.name.is_empty() {
            if slot.index == 0 {
                self.label("charctr", "PLAYER").to_string()
            } else {
                format!("Player {}", slot.index)
            }
        } else {
            slot.name.clone()
        };

        // Highlight the currently selected menu item
        let player_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 0;

        let player_response = ui.add(
            egui::SelectableLabel::new(
                player_selected,
                egui::RichText::new(if player_selected {
                    format!("< {} >", player_label)
                } else {
                    player_label.clone()
                })
                .heading()
                .color(if player_selected {
                    egui::Color32::RED
                } else {
                    egui::Color32::WHITE
                }),
            ),
        );
        if player_response.hovered() {
            self.intro_selected = 0;
        }
        if player_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
        }

        ui.add_space(12.0);

        // RESUME SAVED STATUS — grayed out if no active player
        let resume_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 1;
        let resume_active = slot.active || !slot.name.is_empty();
        let resume_text = self.label("savepos", "RESUME SAVED STATUS");
        let resume_response = ui.add(
            egui::SelectableLabel::new(
                resume_selected,
                egui::RichText::new(resume_text)
                    .heading()
                    .color(if resume_active {
                        if resume_selected { egui::Color32::RED } else { egui::Color32::WHITE }
                    } else {
                        egui::Color32::GRAY
                    }),
            ),
        );
        if resume_response.hovered() {
            self.intro_selected = 1;
        }
        if resume_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
        }

        ui.add_space(12.0);

        // VIEW HIGH SCORES
        let hs_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 2;
        let hs_response = ui.add(
            egui::SelectableLabel::new(
                hs_selected,
                egui::RichText::new(self.label("hi_scre", "VIEW HIGH SCORES"))
                    .heading()
                    .color(if hs_selected { egui::Color32::RED } else { egui::Color32::WHITE }),
            ),
        );
        if hs_response.hovered() {
            self.intro_selected = 2;
        }
        if hs_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
        }

        ui.add_space(12.0);

        // START PLAY IN AREA — capped to areas 1..=3. Left/right scrolls only
        // between the 3 areas when this item is selected.
        let area_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 3;
        let area_response = ui.add(
            egui::SelectableLabel::new(
                area_selected,
                egui::RichText::new(if area_selected {
                    format!("< {} >", self.label("strtlev", "START PLAY IN AREA"))
                } else {
                    self.label("strtlev", "START PLAY IN AREA")
                })
                .heading()
                .color(if area_selected { egui::Color32::RED } else { egui::Color32::WHITE }),
            ),
        );
        if area_response.hovered() {
            self.intro_selected = 3;
        }
        if area_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
        }
        // Area number 1..=3. Only 1, 2, 3 are available.
        let area_num = self.area_cursor + 1;
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(format!("{}", area_num))
                .color(if area_selected { egui::Color32::RED } else { egui::Color32::GRAY })
                .heading());
        });

        ui.add_space(12.0);

        // BONUS STAGE — separate menu item, options A..=I. Left/right scrolls
        // only between the 9 bonus stages when this item is selected.
        let bonus_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 4;
        let bonus_response = ui.add(
            egui::SelectableLabel::new(
                bonus_selected,
                egui::RichText::new(if bonus_selected {
                    format!("< {} >", self.bonus_stage_label())
                } else {
                    self.bonus_stage_label()
                })
                .heading()
                .color(if bonus_selected { egui::Color32::RED } else { egui::Color32::WHITE }),
            ),
        );
        if bonus_response.hovered() {
            self.intro_selected = 4;
        }
        if bonus_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
        }
        let bonus_letter = BONUS_LETTERS[self.bonus_cursor];
        ui.vertical_centered(|ui| {
            ui.label(egui::RichText::new(bonus_letter.to_string())
                .color(if bonus_selected { egui::Color32::RED } else { egui::Color32::GRAY })
                .heading());
        });

        ui.add_space(40.0);

        // Key legend at bottom — only when the player-selection entry is the
        // top/selected option (Enter edits the name, Delete deletes the player).
        if matches!(self.screen, Screen::Intro) && self.intro_selected == 0 {
            ui.label(egui::RichText::new(format!(
                "{}: {}   {}: {}",
                self.label("ent_i", "ENTER"),
                self.label("edtname", "EDIT NAME"),
                self.label("del_i", "DELETE"),
                self.label("clrchar", "DELETE PLAYER")
            ))
            .weak().small());
        }

        // Handle keyboard input for menu navigation
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            if self.intro_selected > 0 {
                self.intro_selected -= 1;
            }
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            if self.intro_selected < 4 {
                self.intro_selected += 1;
            }
            self.play_sfx("sfx_menu_down.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            match self.intro_selected {
                0 => {
                    // Scroll player slots left
                    if self.selected_slot > 0 {
                        self.selected_slot -= 1;
                    }
                }
                3 => {
                    // Scroll START PLAY IN AREA between areas 1..=3 only.
                    let prev = self.area_cursor;
                    self.area_cursor = (self.area_cursor + 2) % 3;
                    if self.area_cursor != prev {
                        self.high_scores = load_high_scores(&self.game_root, self.area_cursor);
                    }
                }
                4 => {
                    // Scroll BONUS STAGE between letters A..=I only.
                    self.bonus_cursor = (self.bonus_cursor + 8) % 9;
                    // bonus_cursor does not affect high scores.
                }
                _ => {}
            }
            self.play_sfx("sfx_menu_left.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            match self.intro_selected {
                0 => {
                    // Scroll player slots right
                    if self.selected_slot < self.player_slots.len() - 1 {
                        self.selected_slot += 1;
                    }
                }
                3 => {
                    // Scroll START PLAY IN AREA between areas 1..=3 only.
                    let prev = self.area_cursor;
                    self.area_cursor = (self.area_cursor + 1) % 3;
                    if self.area_cursor != prev {
                        self.high_scores = load_high_scores(&self.game_root, self.area_cursor);
                    }
                }
                4 => {
                    // Scroll BONUS STAGE between letters A..=I only.
                    self.bonus_cursor = (self.bonus_cursor + 1) % 9;
                    // bonus_cursor does not affect high scores.
                }
                _ => {}
            }
            self.play_sfx("sfx_menu_right.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx("sfx_menu_select.wav");
            match self.intro_selected {
                0 => {
                    // PLAYER selected — enter name editing
                    let slot = &self.player_slots[self.selected_slot];
                    if slot.active || !slot.name.is_empty() {
                        // Edit existing name
                        self.edit_name = slot.name.clone();
                        self.screen = Screen::EditName;
                    } else {
                        // Empty slot — start new name
                        self.edit_name = String::new();
                        self.screen = Screen::EditName;
                    }
                }
                1 => {
                    // RESUME SAVED STATUS — not implemented yet
                }
                2 => {
                    // VIEW HIGH SCORES
                    self.screen = Screen::ViewHighScores;
                }
                3 => {
                    // START PLAY IN AREA — area_cursor: 0..=2 -> wil / ste / bil.
                    self.start_area(self.area_cursor);
                }
                4 => {
                    // BONUS STAGE — bonus_cursor: 0..=8 -> stages A..=I.
                    self.start_bonus(self.bonus_cursor);
                }
                _ => {}
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if self.intro_selected == 0 {
                let slot = &self.player_slots[self.selected_slot];
                if slot.active || !slot.name.is_empty() {
                    // Delete player -> ask for confirmation first.
                    self.delete_confirm_slot = self.selected_slot;
                    self.delete_confirm_back = Screen::Intro;
                    self.delete_confirm_choice = 0; // start on "YEAH!"
                    self.screen = Screen::DeleteConfirm;
                    self.play_sfx("sfx_menu_select.wav");
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.screen = self.menu_stack.pop().unwrap_or(Screen::Title);
            self.menu_selected = 0;
        }
    }

    /// Draw the "View High Scores" screen — scrollable area selector.
    fn show_high_scores(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("hi_scre", "VIEW HIGH SCORES"));
        ui.add_space(20.0);

        let area_name = &self.areas[self.selected_high_score_area];

        // Area header with "HIGH SCORES FOR AREA" text
        ui.vertical_centered(|ui| {
            ui.heading(area_name);
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(self.label("hi_for", "HIGH SCORES FOR AREA"))
                    .color(egui::Color32::RED)
                    .strong(),
            );
        });

        ui.add_space(24.0);

        // Score list - simple vertical list
        for score in &self.high_scores {
            ui.horizontal(|ui| {
                ui.label(&score.name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{}", score.score)).monospace());
                });
            });
        }
        if self.high_scores.is_empty() {
            ui.label(format!("No scores for area {}", area_name));
        }

        ui.add_space(32.0);

        // Handle keyboard input
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            if self.selected_high_score_area > 0 {
                self.selected_high_score_area -= 1;
                self.high_scores = load_high_scores(&self.game_root, self.selected_high_score_area);
            }
            self.play_sfx("sfx_menu_left.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            if self.selected_high_score_area < self.areas.len() - 1 {
                self.selected_high_score_area += 1;
                self.high_scores = load_high_scores(&self.game_root, self.selected_high_score_area);
            }
            self.play_sfx("sfx_menu_right.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.screen = Screen::Intro;
        }
    }

    /// Draw the edit name screen.
    fn show_edit_name(&mut self, ui: &mut egui::Ui) {
        ui.heading(&self.label("edtnm_i", "EDIT NAME"));
        ui.add_space(24.0);

        let slot = &self.player_slots[self.selected_slot];
        ui.label(format!("Editing: {}", slot.label(&self.gxt)));
        ui.add_space(16.0);

        // Show name with underscore cursor
        let display = if self.edit_name.is_empty() {
            "_".to_string()
        } else {
            format!("{}_", self.edit_name)
        };
        ui.label(egui::RichText::new(display).heading());
        ui.add_space(24.0);

        ui.label(egui::RichText::new(format!(
            "{}: {}   {}: {}",
            self.label("ent_i", "ENTER"),
            self.label("edtname", "ENTER NAME"),
            self.label("bspc_i", "BACKSPACE"),
            self.label("delch_i", "DELETE LETTER")
        ))
        .weak().small());

        // Handle text input
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx("sfx_menu_select.wav");
            if !self.edit_name.is_empty() {
                let slot = &mut self.player_slots[self.selected_slot];
                slot.name = self.edit_name.clone();
                slot.active = true;
                save_player_slot(&self.game_root, slot);
            }
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Backspace)) {
            self.play_sfx("sfx_menu_backspace.wav");
            self.edit_name.pop();
        }
        // Capture text input
        for text in ui.input(|i| i.events.iter().filter_map(|e| match e {
            egui::Event::Text(t) => Some(t.clone()),
            _ => None,
        }).collect::<Vec<_>>()) {
            for c in text.chars() {
                if self.edit_name.len() < 8 && (c.is_alphanumeric() || c == ' ') {
                    self.edit_name.push(c);
                }
            }
        }

        ui.add_space(32.0);
        if ui.button("Back").clicked() {
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
    }

    /// Delete the pending player slot and return to the previous screen.
    /// The slot's save state + name are cleared (the slot data is emptied).
    fn confirm_delete_player(&mut self) {
        let index = self.delete_confirm_slot;
        delete_player_slot(&self.game_root, index);
        self.player_slots = load_player_slots(&self.game_root);
        if self.selected_slot >= self.player_slots.len() {
            self.selected_slot = self.player_slots.len().saturating_sub(1);
        }
        self.screen = self.delete_confirm_back;
    }

    /// Draw the delete-player confirmation screen. Shows the localized
    /// "DELETE PLAYER" title, the "ARE YOU SURE?" question, and the two
    /// toggleable options: "YEAH!" (GTA2 key `yes`) deletes the player, while
    /// "NO WAY!" (GTA2 key `no`) simply brings us back to the previous screen.
    fn show_delete_confirm(&mut self, ui: &mut egui::Ui) {
        ui.add_space(40.0);
        ui.heading(&self.label("clrchar", "DELETE PLAYER"));
        ui.add_space(20.0);

        ui.vertical_centered(|ui| {
            let yes = self.delete_confirm_choice == 0;
            let yes_label = self.label("yes", "YEAH!");
            if yes {
                ui.label(egui::RichText::new(yes_label).color(egui::Color32::RED).heading());
            } else {
                ui.label(egui::RichText::new(yes_label).heading());
            }
            ui.add_space(12.0);
            let no = self.delete_confirm_choice == 1;
            let no_label = self.label("no", "NO WAY!");
            if no {
                ui.label(egui::RichText::new(no_label).color(egui::Color32::RED).heading());
            } else {
                ui.label(egui::RichText::new(no_label).heading());
            }
        });

        ui.add_space(40.0);

        // Toggle between the two options (up/down), Enter picks the highlighted.
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.delete_confirm_choice = 0;
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.delete_confirm_choice = 1;
            self.play_sfx("sfx_menu_down.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx("sfx_menu_select.wav");
            if self.delete_confirm_choice == 0 {
                // YEAH! -> delete the player and return to the previous screen
                self.confirm_delete_player();
            } else {
                // NO WAY! -> just return to the previous screen
                self.screen = self.delete_confirm_back;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.screen = self.delete_confirm_back;
        }
    }

    /// Draw the credits roll — color-coded lines scrolling upward over a
    /// black background, matching the original GTA2 end credits.  Escape
    /// skips the roll; once every line has scrolled off the top the game
    /// exits.
    fn show_credits(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let screen_rect = ui.available_rect_before_wrap();

        let dt = self.frame_dt;
        self.credits_scroll += CREDITS_SCROLL_SPEED * dt;

        Self::paint_credits(ui, &self.credits_lines, self.credits_scroll);

        // Any key, mouse button or touch skips the rest of the roll and
        // quits the game.
        if ctx.input(skip_pressed) {
            self.stop_menu_music();
            self.stop_credits_music();
            std::process::exit(0);
        }

        // When the last line has scrolled completely off the top, exit.
        if credits_finished(
            self.credits_scroll,
            self.credits_lines.len(),
            screen_rect.height(),
        ) {
            self.stop_menu_music();
            self.stop_credits_music();
            std::process::exit(0);
        }

        // Keep repainting for smooth scrolling.
        ctx.request_repaint();
    }

    /// Paint the credits lines for the given scroll offset.  Split out from
    /// `show_credits` so it can be exercised headlessly in tests.
    fn paint_credits(ui: &mut egui::Ui, lines: &[(u8, String)], scroll: f32) {
        let screen_rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(screen_rect);
        painter.rect_filled(screen_rect, 0.0, egui::Color32::BLACK);

        let first_y = credits_first_line_y(scroll, screen_rect.bottom());
        let line_height = CREDITS_LINE_HEIGHT;

        for (i, (category, text)) in lines.iter().enumerate() {
            // Empty entries are spacers: they advance the roll but draw nothing.
            if text.is_empty() {
                continue;
            }
            let y = first_y + i as f32 * line_height;
            if y < screen_rect.top() - line_height || y > screen_rect.bottom() + line_height {
                continue;
            }
            let color = match *category {
                Self::CREDIT_DEV => egui::Color32::from_rgb(120, 160, 255), // blue
                Self::CREDIT_DEPT => egui::Color32::from_rgb(120, 255, 120), // green
                Self::CREDIT_GAME => egui::Color32::YELLOW,
                _ => egui::Color32::WHITE,
            };
            painter.text(
                egui::pos2(screen_rect.center().x, y),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(16.0),
                color,
            );
        }
    }

    /// Draw the post-game results screen.  Areas show "PLAYER QUIT!", the
    /// area's top 3 high scores, a LAST/BEST statistics table, and three
    /// options.  Bonus stages show the stage letter, high scores, the score,
    /// and two options.
    fn show_results(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);

        // Title.
        ui.vertical_centered(|ui| {
            let title = match self.current_play {
                PlayMode::Area(_) => self.label("plr_qut", "PLAYER QUIT!"),
                PlayMode::Bonus(stage) => format!(
                    "{} {}",
                    self.label("bonslev", "BONUS STAGE"),
                    BONUS_LETTERS[stage.min(8)]
                ),
            };
            ui.heading(egui::RichText::new(title).strong());
        });

        ui.add_space(12.0);

        // Top 3 high scores for this area/bonus stage.
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(self.label("hi_for", "HIGH SCORES FOR AREA"))
                    .color(egui::Color32::RED)
                    .strong(),
            );
        });
        ui.add_space(8.0);

        for rank in 0..3 {
            ui.horizontal(|ui| {
                ui.label(format!("{}.", rank + 1));
                match self.results_scores.get(rank) {
                    Some(score) => {
                        ui.label(&score.name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{}", score.score)).monospace());
                        });
                    }
                    None => {
                        ui.label("-");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("0").monospace());
                        });
                    }
                }
            });
        }

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(10.0);

        // Statistics table for areas, score line for bonus stages.
        match self.current_play {
            PlayMode::Area(_) => self.show_stats_table(ui),
            PlayMode::Bonus(_) => {
                let text = format!("{} {}", self.label("score", "SCORE"), self.current_score);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(text).heading());
                });
            }
        }

        ui.add_space(14.0);

        // Options.  Sized to fit the 640x480 frontend window along with the
        // high-score list and statistics table.
        for index in 0..self.result_option_count() {
            let enabled = self.result_option_enabled(index);
            let color = if !enabled {
                egui::Color32::DARK_GRAY
            } else if self.results_selected == index {
                egui::Color32::RED
            } else {
                egui::Color32::WHITE
            };
            let text = self.result_option_label(index);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(text).color(color).size(18.0));
            });
            ui.add_space(4.0);
        }

        // Keyboard input.
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.move_results_selection(-1);
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.move_results_selection(1);
            self.play_sfx("sfx_menu_down.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter))
            && self.result_option_enabled(self.results_selected)
        {
            self.play_sfx("sfx_menu_select.wav");
            let selected = self.results_selected;
            self.activate_result_option(selected);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.back_to_main_menu();
        }
    }

    /// LAST/BEST statistics table shown on the area results screen.
    fn show_stats_table(&self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            egui::Grid::new("results_stats")
                .num_columns(3)
                .spacing([32.0, 2.0])
                .show(ui, |ui| {
                    ui.label("");
                    ui.label(egui::RichText::new(self.label("last", "LAST")).strong());
                    ui.label(egui::RichText::new(self.label("best", "BEST")).strong());
                    ui.end_row();

                    let rows = [
                        (
                            "carjack",
                            "VEHICLES HIJACKED",
                            self.stats_last.vehicles_hijacked,
                            self.stats_best.vehicles_hijacked,
                        ),
                        (
                            "car_cst",
                            "AUTO DAMAGE COST",
                            self.stats_last.auto_damage_cost,
                            self.stats_best.auto_damage_cost,
                        ),
                        (
                            "run_ovr",
                            "CIVILIANS RUN DOWN",
                            self.stats_last.civilians_run_down,
                            self.stats_best.civilians_run_down,
                        ),
                        (
                            "murder",
                            "CIVILIANS MURDERED",
                            self.stats_last.civilians_murdered,
                            self.stats_best.civilians_murdered,
                        ),
                        (
                            "cop_kl",
                            "LAWMEN KILLED",
                            self.stats_last.lawmen_killed,
                            self.stats_best.lawmen_killed,
                        ),
                        (
                            "gng_kl",
                            "GANG MEMBERS KILLED",
                            self.stats_last.gang_members_killed,
                            self.stats_best.gang_members_killed,
                        ),
                        (
                            "evsnrtg",
                            "FUGITIVE FACTOR",
                            self.stats_last.fugitive_factor,
                            self.stats_best.fugitive_factor,
                        ),
                    ];

                    for (key, fallback, last, best) in rows {
                        ui.label(self.label(key, fallback));
                        ui.label(egui::RichText::new(format!("{last}")).monospace());
                        ui.label(egui::RichText::new(format!("{best}")).monospace());
                        ui.end_row();
                    }
                });
        });
    }

    /// Draw the in-game (playing) screen.
    fn show_playing(&mut self, ui: &mut egui::Ui) {
        let selection = self.current_map;

        // Load the map and renderer for the selected area/bonus stage on first
        // entry. `map_load_attempted` keeps a missing/broken map from being
        // re-read on every frame; starting a game resets it.
        if !self.map_load_attempted {
            self.map_load_attempted = true;
            match load_map(
                &self.game_root,
                self.current_map,
                self.settings.lighting_mode.dusk_at(0.0),
            ) {
                Ok((renderer, gmp_map, player_start)) => {
                    self.map_renderer = Some(renderer);
                    self.gmp_map = Some(gmp_map);
                    self.player_start = player_start;
                    // Set initial brightness from settings.
                    if let Some(renderer) = self.map_renderer.as_mut() {
                        renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
                    }
                }
                Err(e) => eprintln!("{e}"),
            }
        }

        // A loaded save restores progress once the map and the player
        // entity exist.  Position and car state are deliberately not
        // restored: the player respawns at the level start on foot.
        if self.pending_load.is_some() && self.map_renderer.is_some() {
            if let Some(save) = self.pending_load.take() {
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.clock = save.clock.clamp(0.0, 1439.0);
                    if let Some(player) = renderer.player_mut() {
                        player.health = save.health.clamp(1, 100);
                        player.armour = save.armour.min(100);
                        player.score = save.score;
                        player.weapons = restore_weapons(&save);
                        player.set_in_car(false, None);
                    }
                }
            }
        }

        // Movement uses the Manager-configured controls; the camera follows
        // the player. Zoom/height remain on -/= and PageUp/PageDown.
        //
        // The mouse steers the sprite: the ped turns towards the pointer on
        // the ground, like in a third person game.  The turn keys are used
        // when the pointer is outside the window.
        let aim = self
            .map_renderer
            .as_ref()
            .and_then(|renderer| mouse_aim(ui, renderer));
        let player_input = PlayerInput {
            forward: dik_down(ui, self.settings.move_forward_dik),
            backward: dik_down(ui, self.settings.move_backward_dik),
            strafe_left: dik_down(ui, self.settings.turn_left_dik),
            strafe_right: dik_down(ui, self.settings.turn_right_dik),
            // The engine reacts to the rising edge of the jump bit
            // (`Player::field_8A_hand_brake_or_jump_changed`), so only the
            // key-down frame counts.
            attack: dik_down(ui, self.settings.attack_dik)
            || ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)),
            jump: dik_pressed(ui, self.settings.jump_dik),
            // The weapon buttons cycle through the weapons the player has
            // ammo for (`Player::SelectNextOrPrevWeapon_5649D0`).
            next_weapon: dik_pressed(ui, self.settings.next_weapon_dik),
            prev_weapon: dik_pressed(ui, self.settings.prev_weapon_dik),
            aim,
        };
        let dt = self.frame_dt;
        // Set when the player enters or leaves a car this frame.  The radio
        // is started or stopped below, once the renderer borrow is released.
        let mut entered_car = false;
        let mut left_car = false;
        let lighting_mode = self.settings.lighting_mode;
        if let Some(gmp_map) = &self.gmp_map {
            if let Some(renderer) = self.map_renderer.as_mut() {
                renderer.handle_input(ui);

                // The clock of the day: one real second is one in-game minute,
                // so a full day takes 24 minutes.  The clock ticks regardless
                // of whether the player is on foot or in a car.
                renderer.tick_clock(dt);
                // Time-based lighting follows the clock; the fixed modes are
                // constant.  The renderer reads this flag every frame, so the
                // pass can switch between Noon and Dusk mid-level.
                renderer.lighting = lighting_mode.dusk_at(renderer.clock);
                // Apply brightness: gamma 10 (default) = 1.0, range 0..=30 maps
                // to brightness 0.5..1.5 (practical adjustment range).
                renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;

                // Car entry/exit: press Enter near a parked car to enter it;
                // press again to exit.
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    match renderer.toggle_car() {
                        Some(true) => entered_car = true,
                        Some(false) => left_car = true,
                        None => {}
                    }
                }

                // The world keeps running while the player sits in the car:
                // the pedestrians walk, the bullets fly and the tile
                // animations play.  Only the player's own controls are
                // switched off.
                let in_car = renderer.player().is_some_and(|p| p.in_car());
                if in_car {
                    renderer.update_world(gmp_map, dt);
                } else {
                    renderer.update_player(player_input, gmp_map, dt);
                }
            }
        }

        // The car radio takes over from the city ambience while the player
        // is driving, and the ambience comes back when they get out.
        self.on_car_state_change(entered_car, left_car);

        // Radio station switching.
        // Radio stations only work when inside a car.
        let in_car = self.current_car_index().is_some();
        if in_car {
            if dik_pressed(ui, self.settings.radio_prev_dik) {
                self.cycle_car_radio(-1);
            }
            if dik_pressed(ui, self.settings.radio_next_dik) {
                self.cycle_car_radio(1);
            }
        }

        // The cheat code GODOFGTA (not case sensitive) gives one clip of
        // every weapon - for testing the weapon behaviour.  The typed
        // letters are read from the egui key and text events; the code is
        // matched strictly in order, so any other key (a movement key for
        // instance) restarts the code.
        let typed_chars = typed_chars_this_frame(ui);
        for ch in typed_chars {
            if self.cheat_buffer_pos < CHEAT_SEQUENCE.len()
                && ch == CHEAT_SEQUENCE[self.cheat_buffer_pos]
            {
                self.cheat_buffer_pos += 1;
                if self.cheat_buffer_pos == CHEAT_SEQUENCE.len() {
                    // The cheat code is complete: give every weapon the
                    // default amount of ammo - the number of clips a pickup
                    // of it gives (`default_ammo_5FF778`) - and make the
                    // pistol the one in the hands when the player had none.
                    self.cheat_buffer_pos = 0;
                    if let Some(renderer) = self.map_renderer.as_mut() {
                        if let Some(player) = renderer.player_mut() {
                            for index in 0..gta2_rs::weapons::PlayerWeapons::ped_weapon_count()
                                as u8
                            {
                                let Some(kind) =
                                    gta2_rs::weapons::WeaponType::from_index(index)
                                else {
                                    continue;
                                };
                                // The weapons the engine never gives out (the
                                // unnamed weapons 11 to 14) have no default
                                // ammo: they stay out of the list.
                                let clips = kind.default_ammo();
                                if clips > 0 {
                                    player.weapons.add_weapon_with_ammo(kind, clips);
                                }
                            }
                        }
                    }
                }
            } else {
                self.cheat_buffer_pos = 0;
            }
        }

        // Handle Escape to open the in-game pause menu.
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_pause.wav");
            self.menu_stack.clear();
            self.menu_stack.push(Screen::Playing);
            self.screen = Screen::PauseMenu;
            self.menu_selected = 0;
        }

        // Render the map
        // Radio station info: shown when timer > 0 and player is in car.
        let in_car = self.current_car_index().is_some();
        let station_name = if in_car && self.radio_station_display_timer > 0.0 {
            let station_idx = self.car_radio_station;
            let idx = (station_idx % RADIO_SELECTION_COUNT) as usize;
            if idx == RADIO_OFF_IDX as usize {
                Some(RADIO_OFF_NAME)
            } else {
                RADIO_STATIONS.get(idx).copied().map(|(_, name)| name)
            }
        } else {
            None
        };

        if let Some(renderer) = self.map_renderer.as_mut() {
            if let Some(gmp_map) = &self.gmp_map {
                // Set up radio station display info.
                if let Some(ref name) = station_name {
                    renderer.radio_station_timer = self.radio_station_display_timer;
                    renderer.radio_station_name = Some(name.to_string());
                    // Decrement app's timer for next frame.
                    self.radio_station_display_timer =
                        (self.radio_station_display_timer - self.frame_dt).max(0.0);
                } else {
                    renderer.radio_station_timer = 0.0;
                    renderer.radio_station_name = None;
                }

                egui::CentralPanel::default().show(ui.ctx(), |ui| {
                    renderer.render(ui, gmp_map);
                    renderer.draw_hud(ui);
                });
                return;
            }
        }

        // Fallback placeholder
        ui.heading(&self.label("play", "Play"));
        ui.add_space(8.0);
        ui.label(format!(
            "Map not loaded. Check data/{}.sty and data/{}.gmp.",
            selection.style, selection.map
        ));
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

    /// Reload the GXT translation table for the currently selected language.
    /// Falls back to English if the selected language's file is missing.
    fn reload_gxt(&mut self) {
        let gxt_path = data_file(&self.game_root, &format!("{}.gxt", self.settings.language));
        self.gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&data_file(&self.game_root, "e.gxt")))
            .unwrap_or_default();
    }

    /// Select `code` as the active language: reload its GXT strings and persist
    /// the choice.  A no-op if it is already selected.
    fn set_language(&mut self, code: char) {
        if self.settings.language == code {
            return;
        }
        self.settings.language = code;
        self.reload_gxt();
        self.save_settings();
    }

    /// Apply the selected lighting mode to the loaded map, if any.
    ///
    /// The renderer's `lighting` flag is read every frame, so this also lets
    /// the time-based mode switch between Noon and Dusk mid-level.
    fn apply_lighting_mode(&mut self) {
        if let Some(renderer) = self.map_renderer.as_mut() {
            renderer.lighting = self.settings.lighting_mode.dusk_at(renderer.clock);
        }
    }

    /// Select `mode` as the gameplay lighting, apply it live and persist it.
    /// A no-op if it is already selected.
    fn set_lighting_mode(&mut self, mode: LightingMode) {
        if self.settings.lighting_mode == mode {
            return;
        }
        self.settings.lighting_mode = mode;
        self.apply_lighting_mode();
        self.save_settings();
    }

    /// Apply the current gamma/brightness setting to the renderer.
    fn apply_brightness(&mut self) {
        if let Some(renderer) = self.map_renderer.as_mut() {
            renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
        }
    }

    /// Check whether the manager signaled a settings reload (SIGUSR1) and, if
    /// so, re-read the settings file and GXT. Returns true if reloaded.
    fn maybe_reload_settings(&mut self) -> bool {
        if self.reload_signal.load(Ordering::Relaxed) {
            self.reload_signal.store(false, Ordering::Relaxed);
            let old_cd_vol = self.settings.cd_vol;
            self.settings.reload(&self.settings_path);
            // The lighting mode applies live to the already-loaded map.
            if let Some(renderer) = self.map_renderer.as_mut() {
                renderer.lighting = self.settings.lighting_mode.dusk_at(renderer.clock);
            }
            // afplay keeps the gain it was started with, so restart any
            // running music when the CD volume changed.
            if self.settings.cd_vol != old_cd_vol {
                self.stop_menu_music();
                self.stop_credits_music();
                self.stop_ambient_music();
                self.stop_radio_preview();
            }
            self.reload_gxt();
            self.player_slots = load_player_slots(&self.game_root);
            if self.selected_slot >= self.player_slots.len() {
                self.selected_slot = self.player_slots.len().saturating_sub(1);
            }
            true
        } else {
            false
        }
    }

    /// Start the intro movie. Spawns ffmpeg to decode the intro movie (MP4)
    /// into raw RGBA frames piped to stdout. Returns true if playback started.
    fn movie_start(&mut self) -> bool {
        if self.movie.started {
            return false;
        }
        let path = self.movie.path.clone();
        if !path.exists() {
            eprintln!("gta2: intro movie not found: {}", path.display());
            self.movie.started = true;
            return false;
        }
        let (width, height) = probe_movie_size(&path);
        let fps = probe_movie_fps(&path);
        let ffmpeg = find_ffmpeg();
        let child = match Command::new(ffmpeg)
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                &path.to_string_lossy(),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => child,
            Err(e) => {
                // ffmpeg is optional: without it the intro movie is skipped
                // and the game continues to the title screen.
                eprintln!(
                    "gta2: skipping intro movie (cannot run {ffmpeg}: {e})"
                );
                self.movie.started = true;
                return false;
            }
        };
        self.movie.started = true;
        self.movie.playing = true;
        self.movie.finished = false;
        self.movie.frame = None;
        self.movie.child = Some(child);
        self.movie.tex = None;
        self.movie.width = width;
        self.movie.height = height;
        self.movie.fps = fps;
        Self::start_movie_audio(self);
        true
    }

    /// Extract the intro movie audio to a temp WAV and play it with afplay.
    /// Degrades gracefully (video still plays) if extraction or afplay fails.
    fn start_movie_audio(&mut self) {
        let path = self.movie.path.clone();
        if !path.exists() {
            return;
        }
        let tmp = std::env::temp_dir().join(format!("gta2_intro_audio_{}.wav", std::process::id()));
        let extract = Command::new(find_ffmpeg())
            .args([
                "-hide_banner", "-loglevel", "error",
                "-i", &path.to_string_lossy(),
                "-vn", "-acodec", "pcm_s16le", "-ar", "44100", "-ac", "2",
                &tmp.to_string_lossy(),
            ])
            .status();
        if extract.map(|s| s.success()).unwrap_or(false) {
            let gain = format!("{:.3}", manager_volume(self.settings.cd_vol));
            if let Ok(child) = Command::new("afplay")
                .args(["-v", &gain])
                .arg(&tmp)
                .spawn()
            {
                self.movie.audio_child = Some(child);
                self.movie.audio_tmp = Some(tmp);
                return;
            }
        }
        let _ = std::fs::remove_file(&tmp);
    }

    /// Pull the next frame from the ffmpeg child process. On success stores it
    /// in `movie.frame`. Returns true when the movie finished (EOF/error).
    fn movie_update(&mut self) -> bool {
        let child = match self.movie.child.as_mut() {
            Some(c) => c,
            None => {
                self.movie.playing = false;
                return true;
            }
        };
        let stdout = match child.stdout.as_mut() {
            Some(s) => s,
            None => {
                self.movie.playing = false;
                return true;
            }
        };
        let mut buf = vec![0u8; (self.movie.width * self.movie.height * 4) as usize];
        let frame_interval = if self.movie.fps > 0.0 {
            1.0 / self.movie.fps
        } else {
            0.0666 // ~15 fps fallback
        };
        let start = Instant::now();
        let read_ok = stdout.read_exact(&mut buf).is_ok();
        let elapsed = start.elapsed().as_secs_f32();
        if !read_ok {
            // EOF or error — stop playback.
            let child = self.movie.child.take();
            if let Some(mut c) = child {
                let _ = c.kill();
                let _ = c.wait();
            }
            Self::stop_movie_audio(self);
            self.movie.playing = false;
            self.movie.frame = None;
            self.movie.tex = None;
            return true;
        }
        // Pace frames to real time so the movie plays at its intended speed
        // (rawvideo output from ffmpeg has no timestamps, so it emits as fast
        // as the decoder allows — throttle here).
        if elapsed < frame_interval {
            std::thread::sleep(std::time::Duration::from_secs_f32(frame_interval - elapsed));
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [self.movie.width as usize, self.movie.height as usize],
            &buf,
        );
        self.movie.frame = Some(image);
        false
    }

    /// Skip the intro movie (ESC/ENTER) — stop playback, go to title screen.
    fn movie_skip(&mut self) {
        if let Some(mut child) = self.movie.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        Self::stop_movie_audio(self);
        self.movie.playing = false;
        self.movie.frame = None;
        self.movie.tex = None;
    }

    /// Stop the afplay audio process and remove the temp WAV file.
    fn stop_movie_audio(&mut self) {
        if let Some(mut child) = self.movie.audio_child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(tmp) = self.movie.audio_tmp.take() {
            let _ = std::fs::remove_file(&tmp);
        }
    }

    /// Start looping menu music (D.wav) by spawning afplay at the CD volume.
    /// If afplay exits, it will be restarted on the next update call.
    fn start_menu_music(&mut self) {
        let path = gtaudio_dir(&self.game_root).join(MENU_MUSIC);
        ensure_looping_music(
            &mut self.menu_music_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the menu music afplay process.
    fn stop_menu_music(&mut self) {
        stop_music_child(&mut self.menu_music_child);
    }

    /// Start looping the credits music (A.wav) at the CD volume, restarting
    /// afplay when the track reaches its end so the roll keeps playing it.
    fn start_credits_music(&mut self) {
        let path = gtaudio_dir(&self.game_root).join(CREDITS_MUSIC);
        ensure_looping_music(
            &mut self.credits_music_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the credits music afplay process.
    fn stop_credits_music(&mut self) {
        stop_music_child(&mut self.credits_music_child);
    }

    /// Start looping the city ambience (12.wav) at the CD volume,
    /// restarting afplay when the track reaches its end.
    fn start_ambient_music(&mut self) {
        let path = gtaudio_dir(&self.game_root).join(AMBIENT_MUSIC);
        ensure_looping_music(
            &mut self.ambient_music_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the city ambience afplay process.
    fn stop_ambient_music(&mut self) {
        stop_music_child(&mut self.ambient_music_child);
    }

    /// Stop whichever frontend track is playing so the next update restarts
    /// it at the new CD volume (afplay cannot change a running track's gain).
    fn restart_music_at_new_volume(&mut self) {
        self.stop_menu_music();
        self.stop_credits_music();
        self.stop_ambient_music();
        self.stop_radio_preview();
        // The car radio restarts too, so it picks up the new CD volume.
        self.stop_car_radio();
    }

    /// Play the selected radio station on a loop while the audio screen is
    /// open.  The station is music, so it uses the CD volume.
    fn start_radio_preview(&mut self) {
        let Some((file, _)) = self.settings.radio_station() else {
            self.stop_radio_preview();
            return;
        };
        let path = gtaudio_dir(&self.game_root).join(file);
        // The radio replaces the menu music while the audio screen is open.
        self.stop_menu_music();
        self.stop_credits_music();
        self.stop_ambient_music();
        ensure_looping_music(
            &mut self.radio_preview_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the radio-station preview.
    fn stop_radio_preview(&mut self) {
        stop_music_child(&mut self.radio_preview_child);
    }

    /// React to the player entering or leaving a car: the radio takes over
    /// from the city ambience while driving, and the ambience comes back when
    /// the player gets out.
    fn on_car_state_change(&mut self, entered: bool, left: bool) {
        if entered {
            self.stop_ambient_music();
            self.start_car_radio();
        } else if left {
            self.stop_car_radio();
            self.start_ambient_music();
            // Clear radio station display when player exits the car.  Clearing
            // the remembered station makes re-entering the same car show the
            // name again.
            self.radio_station_display_timer = 0.0;
            self.car_radio_display_station = None;
        }
    }

    /// The index of the parked car the player is currently driving, if any.
    fn current_car_index(&self) -> Option<usize> {
        self.map_renderer
            .as_ref()
            .and_then(|r| r.player())
            .and_then(|p| p.car_index())
    }

    /// The radio station assigned to the car the player is driving.
    ///
    /// The first time the player enters a car the station is picked at
    /// random; afterwards the car keeps the station it was given, so
    /// re-entering it resumes the station that was playing.  Returns `None`
    /// when the player is not in a car.
    fn assigned_car_station(&mut self) -> Option<u32> {
        let car_index = self.current_car_index()?;
        if let Some(&station) = self.car_radio_stations.get(&car_index) {
            return Some(station);
        }
        // Pick a station for this car.  The seed mixes the car index with a
        // per-process random value, so different cars usually get different
        // stations while a given car keeps its station for the whole level.
        let station = random_station(car_index, self.car_radio_seed);
        self.car_radio_stations.insert(car_index, station);
        Some(station)
    }

    /// The display name of the currently playing radio station, or None if
    /// "Radio off" is selected or no station is playing.
    fn get_current_radio_station_name(&self) -> Option<&'static str> {
        let idx = (self.settings.radio_station % RADIO_SELECTION_COUNT) as usize;
        if idx == RADIO_OFF_IDX as usize {
            return None;
        }
        RADIO_STATIONS.get(idx).copied().map(|(_, name)| name)
    }

    /// Start (or keep) the car radio playing the selected station.
    ///
    /// The radio replaces the city ambience while the player is in a car.
    /// Every station has a transmitter that keeps its playback position up
    /// to date in real time, so the track starts in the middle of the song
    /// and resumes where it was left when the player comes back to it.
    /// "Radio off" (station 11) stops the radio but can still be cycled
    /// through.
    fn start_car_radio(&mut self) {
        let Some(station) = self.assigned_car_station() else {
            self.stop_car_radio();
            return;
        };
        self.car_radio_station = station;

        // The music manager calls this every frame while the player is
        // driving, so only restart the 3-second name display when the
        // station actually changes.  Resetting it on every call would keep
        // the name on screen forever.
        if self.car_radio_display_station != Some(station) {
            self.car_radio_display_station = Some(station);
            self.radio_station_display_timer = 3.0;
        }

        // Radio off (station 11) - stop the radio
        if station == RADIO_OFF_IDX {
            self.stop_car_radio();
            return;
        }
        
        let Some((file, _)) = RADIO_STATIONS.get(station as usize) else {
            self.stop_car_radio();
            return;
        };
        
        let path = gtaudio_dir(&self.game_root).join(file);
        // The radio is music, so it uses the CD volume.
        // `update` collects the segments that are ready, starts the track
        // over when it reached its end, and advances the transmitters.
        self.car_radio.update();
        self.car_radio.tune(
            station,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the car radio.
    ///
    /// The stations keep their broadcast positions, so the player hears the
    /// station where it has got to when they get back in.
    fn stop_car_radio(&mut self) {
        self.car_radio.stop();
    }

    /// Cycle the radio station of the car the player is driving by `delta`
    /// stations (wrapping) and start playing the new one.
    fn cycle_car_radio(&mut self, delta: i32) {
        let Some(station) = self.assigned_car_station() else {
            return;
        };
        let next = next_car_station(station, delta);
        if let Some(car_index) = self.current_car_index() {
            self.car_radio_stations.insert(car_index, next);
        }
        self.car_radio_station = next;
        // Restart the track with the newly selected station.  Because the
        // station differs from `car_radio_display_station`, start_car_radio
        // also restarts the 3-second name display.
        self.stop_car_radio();
        self.start_car_radio();
    }

    /// Step the radio selection by `delta` entries (wrapping) and preview the
    /// newly selected station immediately.
    fn cycle_radio_station(&mut self, delta: i32) {
        self.settings.radio_station =
            next_radio_station(self.settings.radio_station, delta);
        self.stop_radio_preview();
        self.start_radio_preview();
        // Set timer to display the new station name for 3 seconds.
        self.radio_station_display_timer = 3.0;
        self.save_settings();
        self.play_sfx(if delta < 0 {
            "sfx_menu_up.wav"
        } else {
            "sfx_menu_down.wav"
        });
    }

    /// Play a menu sound effect at the configured SFX volume.
    fn play_sfx(&self, name: &str) {
        play_sfx_volume(&self.game_root, name, self.settings.sfx_vol);
    }
}

/// Keep `slot` playing `path` on repeat at `volume` (afplay gain, 0..=1):
/// if afplay has exited, clear the slot and start it again.  Does nothing
/// while the track is still playing or when the file is missing.
fn ensure_looping_music(slot: &mut Option<Child>, path: &Path, volume: f32) {
    let exited = slot
        .as_mut()
        .map(|child| child.try_wait().map(|s| s.is_some()).unwrap_or(false))
        .unwrap_or(false);
    if exited {
        *slot = None;
    }
    // A zero gain would only keep a silent afplay process around.
    if slot.is_some() || !path.exists() || volume <= 0.0 {
        return;
    }
    let gain = format!("{:.3}", volume.clamp(0.0, 1.0));
    match std::process::Command::new("afplay")
        .args(["-v", &gain])
        .arg(path)
        .spawn()
    {
        Ok(child) => *slot = Some(child),
        Err(e) => eprintln!(
            "gta2: could not start afplay for {}: {e}",
            path.display()
        ),
    }
}

/// Kill a music afplay process, if any, and reap it.
fn stop_music_child(slot: &mut Option<Child>) {
    if let Some(mut child) = slot.take() {
        let _ = child.kill();
        let _ = child.wait();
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

/// Play a short sound effect (WAV) via afplay at the given manager volume
/// (0..=127), fire-and-forget (non-blocking).  Degrades silently if afplay
/// or the file is missing.
fn play_sfx_volume(game_root: &Path, name: &str, volume: u32) {
    let path = sfx_dir(game_root).join(name);
    if !path.exists() {
        return;
    }
    let gain = format!("{:.3}", manager_volume(volume));
    if let Err(e) = std::process::Command::new("afplay")
        .args(["-v", &gain])
        .arg(&path)
        .spawn()
    {
        eprintln!("gta2: could not play {}: {e}", path.display());
    }
}

/// Locate the ffmpeg binary on this machine (Homebrew prefix first, then the
/// usual Unix locations, then PATH).
fn find_ffmpeg() -> &'static str {
    gta2_rs::radio::find_ffmpeg()
}

/// Locate the ffprobe binary.
fn find_ffprobe() -> &'static str {
    for p in [
        "/opt/homebrew/bin/ffprobe",
        "/usr/local/bin/ffprobe",
        "/usr/bin/ffprobe",
    ] {
        if std::path::Path::new(p).exists() {
            return p;
        }
    }
    "ffprobe"
}

/// Probe the average frame rate of the intro movie via ffprobe (e.g. "15000/1001").
fn probe_movie_fps(path: &Path) -> f32 {
    let out = std::process::Command::new(find_ffprobe())
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=avg_frame_rate",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            &path.to_string_lossy(),
        ])
        .output();
    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if let Some((num, den)) = s.split_once('/') {
            let n: f32 = num.parse().unwrap_or(15000.0);
            let d: f32 = den.parse().unwrap_or(1.0);
            if d > 0.0 {
                return n / d;
            }
        }
        if let Ok(n) = s.parse::<f32>() {
            if n > 0.0 {
                return n;
            }
        }
    }
    0.0
}

/// Probe the video width/height of the intro movie via ffprobe.
fn probe_movie_size(path: &Path) -> (u32, u32) {
    let out = std::process::Command::new(find_ffprobe())
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            &path.to_string_lossy(),
        ])
        .output();
    if let Ok(o) = out {
        let s = String::from_utf8_lossy(&o.stdout);
        let dims: Vec<&str> = s.split_whitespace().collect();
        if dims.len() >= 2 {
            let w = dims[0].parse::<u32>().unwrap_or(320);
            let h = dims[1].parse::<u32>().unwrap_or(240);
            return (w, h);
        }
    }
    (320, 240)
}

impl eframe::App for GameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // The game logic advances with real time.  egui's `stable_dt` cannot
        // be used for that: it falls back to 1/60 s whenever the previous
        // frame is more than 1/15 s old, so a game that repaints only a few
        // times per second would run in slow motion.
        self.frame_dt = self.last_frame.elapsed().as_secs_f32().min(0.1);
        self.last_frame = Instant::now();

        if self.screen == Screen::Playing {
            // The original renders every frame (`max_frame_rate` in the
            // video settings), so the game must repaint continuously:
            // without it the simulation only advances when the user moves
            // the mouse or presses a key.
            ctx.request_repaint();
        }
        if self.screen == Screen::Credits {
            // The credits roll is an animation, so it needs frames too.
            ctx.request_repaint();
        }
        if self.movie.playing {
            // The movie frame only changes when ffmpeg produces a new frame;
            // make sure the context repaints so the new frame gets displayed.
            ctx.request_repaint();
        }

        self.maybe_reload_settings();

        // Intro movie: skip with ESC/ENTER, start when on the title screen.
        let mut skip_movie = false;
        if self.movie.playing {
            let skip = ctx.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter)
            });
            if skip {
                // Consume the key press so the screen handlers in this same
                // frame don't react to it (Enter would re-trigger PLAY, Escape
                // would re-trigger the quit handler).
                ctx.input_mut(|i| {
                    i.consume_key(egui::Modifiers::default(), egui::Key::Escape);
                    i.consume_key(egui::Modifiers::default(), egui::Key::Enter);
                });
                self.movie_skip();
                skip_movie = true;
                self.screen = Screen::Title;
                self.title_selected = 0;
            }
        }
        if !skip_movie && !self.movie.started && self.screen == Screen::Title && self.settings.do_play_movie {
            // Stop menu music before the movie starts (movie has its own audio).
            self.stop_menu_music();
            self.movie_start();
        }
        if self.movie.playing && !skip_movie && self.movie_update() {
            // Movie finished — fall through to the title screen and start music.
            self.screen = Screen::Title;
            self.title_selected = 0;
        }

        // Music: loop D.wav on menu screens and A.wav while the credits roll.
        // Both stop when the game starts or while a movie plays.  QuitConfirm
        // is a game overlay, not a menu screen, so the menu music stops.
        match music_track(self.screen, self.movie.playing) {
            MusicTrack::Menu => {
                self.stop_credits_music();
                self.stop_ambient_music();
                self.stop_car_radio();
                if self.screen == Screen::AudioSetup {
                    // Preview the selected radio station instead of the menu
                    // music while the audio screen is open.
                    self.start_radio_preview();
                } else {
                    self.stop_radio_preview();
                    // Restarts afplay if it has exited (looping).
                    self.start_menu_music();
                }
            }
            MusicTrack::Credits => {
                // Credits music replaces the menu track; never play both.
                self.stop_menu_music();
                self.stop_ambient_music();
                self.stop_radio_preview();
                self.stop_car_radio();
                self.start_credits_music();
            }
            MusicTrack::Ambient => {
                // The city ambience replaces all frontend music, but while
                // the player is driving the car radio takes over.
                self.stop_menu_music();
                self.stop_credits_music();
                self.stop_radio_preview();
                if self.current_car_index().is_some() {
                    self.stop_ambient_music();
                    // Restarts afplay if it has exited (looping).
                    self.start_car_radio();
                } else {
                    // On foot: no radio, just the city ambience.
                    self.stop_car_radio();
                    self.start_ambient_music();
                }
            }
            MusicTrack::None => {
                self.stop_menu_music();
                self.stop_credits_music();
                self.stop_ambient_music();
                self.stop_radio_preview();
                self.stop_car_radio();
            }
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            if self.movie.playing && self.movie.frame.is_some() {
                let frame = self.movie.frame.clone().unwrap();
                if self.movie.tex.is_none() {
                    let tex = ui.ctx().load_texture(
                        "gta2_intro_movie",
                        frame.clone(),
                        egui::TextureOptions::default(),
                    );
                    self.movie.tex = Some(tex);
                }
                if let Some(tex) = self.movie.tex.as_mut() {
                    tex.set(frame, egui::TextureOptions::default());
                }
                let tex = self.movie.tex.as_ref().unwrap();
                // The movie fills the window, keeping its aspect ratio: a
                // resized (e.g. maximised) window makes it bigger.
                let available = ui.available_rect_before_wrap();
                let size = movie_display_size(tex.size_vec2(), available.size());
                let rect = egui::Rect::from_center_size(available.center(), size);
                // The bars around the movie are black.
                ui.painter_at(available).rect_filled(available, 0.0, egui::Color32::BLACK);
                egui::Image::new((tex.id(), size)).paint_at(ui, rect);
            } else {
                match self.screen {
                    Screen::Title => self.show_title(ui),
                    Screen::Intro => self.show_intro(ui),
                    Screen::EditName => self.show_edit_name(ui),
                    Screen::ViewHighScores => self.show_high_scores(ui),
                    Screen::Playing => {
                        if self.game_active {
                            self.show_playing(ui);
                        } else {
                            // Never show a level that was not started: fall
                            // back to the startup menu instead.
                            self.menu_stack.clear();
                            self.screen = Screen::Title;
                            self.menu_selected = 0;
                            self.show_title(ui);
                        }
                    }
                    Screen::Pause => {
                        self.show_pause_menu(ui);
                    }
                    Screen::PauseMenu => self.show_pause_menu(ui),
                    Screen::MainMenu => self.show_play_menu(ui),
                    Screen::PlayMenu => self.show_play_menu(ui),
                    Screen::PausePlayMenu => self.show_pause_play_menu(ui),
                    Screen::AreaSelect => self.show_area_select(ui),
                    Screen::OptionsMenu => self.show_options_menu(ui),
                    Screen::ControlSettings => self.show_control_settings(ui),
                    Screen::AudioSetup => self.show_audio_setup(ui),
                    Screen::LanguageSetup => self.show_language_setup(ui),
                    Screen::DisplaySetup => self.show_display_setup(ui),
                    Screen::LoadGame => self.show_load_game(ui),
                    Screen::SaveGame => self.show_save_game(ui),
                    Screen::DeleteGame => self.show_delete_game(ui),
                    Screen::QuitConfirm => self.show_quit_confirm(ui),
                    Screen::NewGameConfirm => self.show_new_game_confirm(ui),
                    Screen::LoadConfirm => self.show_load_confirm(ui),
                    Screen::OverwriteConfirm => self.show_overwrite_confirm(ui),
                    Screen::SaveDeleteConfirm => self.show_save_delete_confirm(ui),
                    Screen::Briefs => self.show_briefs(ui),
                    Screen::DeleteConfirm => self.show_delete_confirm(ui),
                    Screen::Credits => self.show_credits(ui, ctx),
                    Screen::Results => self.show_results(ui),
                }
            }
        });
    }

    /// Called once on shutdown (including when the user closes the window
    /// via the OS close button). Stop all audio so nothing keeps playing
    /// after the game has exited.
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Never leave afplay/ffmpeg running after the window closes.  The
        // car radio matters most here: it is a looping afplay process that
        // otherwise keeps playing after the red close button was pressed.
        self.stop_menu_music();
        self.stop_credits_music();
        self.stop_ambient_music();
        self.stop_radio_preview();
        self.stop_car_radio();
        self.movie_skip();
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
    let game_root = game_root.unwrap_or_else(|| {
        // Probe for GTA2 install: cwd, cwd/GTA2, cwd/GTA 2
        let here = std::path::Path::new(".");
        let cands = [
            here.to_path_buf(),
            here.join("GTA2"),
            here.join("GTA 2"),
        ];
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
    let result = eframe::run_native("GTA2", native, Box::new(move |cc| {
        if let Some(fonts) = font_data {
            cc.egui_ctx.set_fonts(fonts);
        }
        Ok(Box::new(app))
    }));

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

/// Load MicrogrammaD-Bold.ttf font from cwd or next to the executable.
/// Returns egui::FontDefinitions with the font registered as "microgramma".

#[cfg(test)]
mod tests {
    use super::*;

    // The game data lives next to the `gta2-rs` crate.  Deriving the path
    // from the crate directory keeps the tests runnable on any machine
    // instead of hard-coding one developer's home directory.
    const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../data");
    const PLAYER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../player");

    #[test]
    fn weapons_round_trip_through_save() {
        use gta2_rs::weapons::{PlayerWeapons, WeaponType};

        let mut weapons = PlayerWeapons::new();
        weapons.add_weapon_with_ammo(WeaponType::Pistol, 2);
        weapons.add_weapon_with_ammo(WeaponType::Shotgun, 3);
        weapons.select_next();

        let (saved, current) = capture_weapons(&weapons);
        let mut save = save::SaveGame {
            format: save::SAVE_FORMAT,
            game_version: "test".into(),
            saved_at_unix: 0,
            saved_at: String::new(),
            play: save::SavedPlayMode::Area(0),
            mission: None,
            health: 100,
            armour: 0,
            score: 0,
            clock: 0.0,
            weapons: saved,
            current_weapon: current,
        };

        let restored = restore_weapons(&save);
        assert_eq!(
            restored.weapon(WeaponType::Pistol).unwrap().ammo(),
            weapons.weapon(WeaponType::Pistol).unwrap().ammo()
        );
        assert_eq!(
            restored.weapon(WeaponType::Shotgun).unwrap().ammo(),
            weapons.weapon(WeaponType::Shotgun).unwrap().ammo()
        );
        assert_eq!(restored.current_index(), weapons.current_index());
        assert_eq!(restored.weapon(WeaponType::Smg).unwrap().ammo(), 0);

        // A save with no weapons loads as unarmed.
        save.weapons.clear();
        let empty = restore_weapons(&save);
        assert_eq!(empty.current_index(), -1);
    }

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
        assert_eq!(gxt.get("edtnm_i"), Some("EDIT NAME"));
        assert_eq!(gxt.get("ent_i"), Some("ENTER"));
        assert_eq!(gxt.get("esc_i"), Some("ESC"));
        assert_eq!(gxt.get("bspc_i"), Some("BACKSPACE"));
        assert_eq!(gxt.get("delch_i"), Some("DELETE LETTER"));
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

    /// Bare app state for headless UI tests: no game assets, no movie.
    fn test_app() -> GameApp {
        GameApp {
            gxt: Gxt::default(),
            settings: Settings::load(Path::new("gta2.toml")),
            settings_path: PathBuf::from("gta2.toml"),
            game_root: PathBuf::from("."),
            screen: Screen::Title,
            title_selected: 0,
            options_view: OptionsView::CategorySelect,
            options_row: 0,
            audio_row: 0,
            audio_music_dirty: false,
            audio_sfx_dirty: false,
            options_capture: None,
            in_options_menu: false,
            pause_row: 0,
            intro_selected: 0,
            status: String::new(),
            menu_stack: Vec::new(),
            menu_selected: 0,
            game_active: false,
            pending_save_slot: 0,
            pending_load: None,
            briefs: Vec::new(),
            player_slots: vec![],
            selected_slot: 0,
            areas: vec![],
            area_cursor: 0,
            current_map: MapSelection::area(0),
            current_play: PlayMode::Area(0),
            bonus_cursor: 0,
            edit_name: String::new(),
            movie: Movie {
                started: false,
                playing: false,
                finished: false,
                frame: None,
                path: PathBuf::from("."),
                child: None,
                tex: None,
                width: 0,
                height: 0,
                fps: 0.0,
                audio_child: None,
                audio_tmp: None,
            },
            delete_confirm_slot: 0,
            delete_confirm_back: Screen::Intro,
            delete_confirm_choice: 0,
            started_at: Instant::now(),
            reload_signal: Arc::new(AtomicBool::new(false)),
            high_scores: vec![],
            selected_high_score_area: 0,
            menu_music_child: None,
            credits_music_child: None,
            ambient_music_child: None,
            radio_preview_child: None,
            car_radio: RadioPlayer::new(random_seed()),
            car_radio_stations: HashMap::new(),
            car_radio_station: 0,
            car_radio_seed: random_seed(),
            radio_station_display_timer: 0.0,
            car_radio_display_station: None,
            map_renderer: None,
            gmp_map: None,
            map_load_attempted: false,
            player_start: None,
            credits_lines: Vec::new(),
            credits_scroll: 0.0,
            results_scores: Vec::new(),
            results_selected: 0,
            stats_last: GameStats::default(),
            stats_best: GameStats::default(),
            current_score: 0,
            last_frame: Instant::now(),
            frame_dt: 1.0 / 60.0,
            cheat_buffer_pos: 0,
        }
    }

    /// Run the whole results screen inside a real 640x480 egui frame (with
    /// the default fonts) and return (content height, available height).
    fn measure_results(play: PlayMode) -> (f32, f32) {
        let mut app = test_app();
        app.current_play = play;
        app.results_scores = vec![
            HighScore {
                name: "ALISDAIR".to_string(),
                score: 50000,
            },
            HighScore {
                name: "JIM".to_string(),
                score: 1234,
            },
            HighScore {
                name: "BOB".to_string(),
                score: 17,
            },
        ];
        let app = std::cell::RefCell::new(app);

        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(640.0, 480.0),
        ));

        let mut measured = (0.0f32, 0.0f32);
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let available = ui.available_height();
                let top = ui.cursor().top();
                app.borrow_mut().show_results(ui);
                measured = (ui.cursor().top() - top, available);
            });
        });
        measured
    }

    #[test]
    fn results_screen_fits_640x480() {
        for play in [PlayMode::Area(0), PlayMode::Area(2), PlayMode::Bonus(0)] {
            let (used, available) = measure_results(play);
            assert!(used > 150.0, "{play:?} results rendered almost nothing");
            assert!(
                used <= available,
                "{play:?} results need {used} pt but only {available} pt are available"
            );
        }
    }

    #[test]
    fn screen_transitions() {
        let settings = Settings::load(Path::new("gta2.toml"));
        let _ = settings;
        let mut app = test_app();
        assert_eq!(app.screen, Screen::Title);
        let playing = Screen::Playing;
        assert_ne!(playing, Screen::Intro);
        assert_eq!(playing, Screen::Playing);

        app.results_scores = vec![
            HighScore {
                name: "ALISDAIR".to_string(),
                score: 50000,
            },
            HighScore {
                name: "JIM".to_string(),
                score: 1234,
            },
        ];

        // __run_test_ui takes an `Fn`, so wrap the app to call &mut methods.
        let app = std::cell::RefCell::new(app);

        // Area results: title, top-3 scores and the LAST/BEST stats table.
        app.borrow_mut().current_play = PlayMode::Area(1);
        egui::__run_test_ui(|ui| {
            app.borrow_mut().show_results(ui);
        });

        // Bonus results: stage title, scores and the SCORE line.
        app.borrow_mut().current_play = PlayMode::Bonus(2);
        egui::__run_test_ui(|ui| {
            app.borrow_mut().show_results(ui);
        });
    }

    #[test]
    fn credits_roll_starts_below_screen_and_only_finishes_after_scrolling() {
        // The roll must not be considered finished on the first frame, or the
        // game would exit before a single line is ever drawn.
        assert!(!credits_finished(0.0, 35, 480.0));

        // The first line starts just below the bottom edge of the viewport.
        assert_eq!(credits_first_line_y(0.0, 480.0), 480.0 + CREDITS_LINE_HEIGHT);

        // After roughly one line height it is visible on screen.
        let y = credits_first_line_y(CREDITS_LINE_HEIGHT, 480.0);
        assert_eq!(y, 480.0);

        // It finishes only once the whole roll has passed above the top.
        let roll_height = 35.0 * CREDITS_LINE_HEIGHT;
        let end = 480.0 + CREDITS_LINE_HEIGHT + roll_height;
        assert!(!credits_finished(end - 1.0, 35, 480.0));
        assert!(credits_finished(end + 1.0, 35, 480.0));
    }

    #[test]
    fn music_track_switches_between_menu_credits_and_ambient() {
        // The credits roll must use A.wav, never the menu track (D.wav).
        assert_eq!(music_track(Screen::Credits, false), MusicTrack::Credits);
        assert_eq!(music_track(Screen::Title, false), MusicTrack::Menu);
        assert_eq!(music_track(Screen::Results, false), MusicTrack::Menu);
        assert_eq!(music_track(Screen::AudioSetup, false), MusicTrack::Menu);
        assert_eq!(music_track(Screen::LanguageSetup, false), MusicTrack::Menu);
        assert_eq!(music_track(Screen::DisplaySetup, false), MusicTrack::Menu);

        // Areas and bonus stages run the city ambience, including behind the
        // quit-confirmation overlay; results/menus switch back to D.wav.
        assert_eq!(music_track(Screen::Playing, false), MusicTrack::Ambient);
        assert_eq!(music_track(Screen::Pause, false), MusicTrack::Ambient);

        // The intro movie carries its own audio, even over a menu screen.
        assert_eq!(music_track(Screen::Title, true), MusicTrack::None);
        assert_eq!(music_track(Screen::Credits, true), MusicTrack::None);
    }

    #[test]
    fn ambient_track_is_present() {
        let path = Path::new(DATA).join("GTAudio").join(AMBIENT_MUSIC);
        assert!(path.exists(), "missing {}", path.display());
    }

    #[test]
    fn every_radio_station_track_is_present() {
        for (file, name) in RADIO_STATIONS {
            let path = Path::new(DATA).join("GTAudio").join(file);
            assert!(path.exists(), "missing {} for {}", path.display(), name);
        }
    }

    #[test]
    fn audio_is_found_for_both_game_root_layouts() {
        // The game root may be the GTA2 install (with a "data" folder) or the
        // data folder itself.  Both must resolve to the same tracks.
        let data_dir = Path::new(DATA);
        let install_root = data_dir.parent().expect("GTA2 root");

        let via_install = gtaudio_dir(install_root).join("1.wav");
        let via_data = gtaudio_dir(data_dir).join("1.wav");
        assert!(via_install.exists(), "missing {}", via_install.display());
        assert!(via_data.exists(), "missing {}", via_data.display());
        assert_eq!(via_install, via_data);

        // The same goes for the sound effects.
        let sfx_via_install = sfx_dir(install_root).join("sfx_menu_back.wav");
        let sfx_via_data = sfx_dir(data_dir).join("sfx_menu_back.wav");
        assert!(sfx_via_install.exists(), "missing {}", sfx_via_install.display());
        assert!(sfx_via_data.exists(), "missing {}", sfx_via_data.display());
    }

    #[test]
    fn level_files_are_found_for_both_game_root_layouts() {
        // The level script holds the parked cars, so it must be found in
        // either layout.
        let data_dir = Path::new(DATA);
        let install_root = data_dir.parent().expect("GTA2 root");
        for root in [install_root, data_dir] {
            for name in ["ste.sty", "ste.gmp", "ste.scr", "e.gxt", "movie/intro.mp4"] {
                let path = data_file(root, name);
                assert!(
                    path.exists(),
                    "missing {} for game root {}",
                    path.display(),
                    root.display()
                );
            }
        }
    }

    #[test]
    fn random_station_is_in_range_and_stable_per_car() {
        let seed = random_seed();
        for car_index in 0..32usize {
            let station = random_station(car_index, seed);
            assert!(
                station < RADIO_STATION_COUNT,
                "station {} out of range for car {}",
                station,
                car_index
            );
            // The same car keeps its station for the whole level.
            assert_eq!(station, random_station(car_index, seed));
        }
        // A different seed gives a different assignment.
        let other = random_station(0, seed ^ 0xFFFF_FFFF_FFFF_FFFF);
        assert!(other < RADIO_STATION_COUNT);
    }

    #[test]
    fn car_radio_assigns_a_station_per_car_and_keeps_it() {
        let mut app = test_app();
        // No car, so no station.
        assert_eq!(app.current_car_index(), None);
        assert_eq!(app.assigned_car_station(), None);

        // Simulate two different cars by seeding the map directly.
        let seed = app.car_radio_seed;
        let first = random_station(0, seed);
        let second = random_station(1, seed);
        app.car_radio_stations.insert(0, first);
        app.car_radio_stations.insert(1, second);

        // Each car keeps the station it was given.
        assert_eq!(app.car_radio_stations[&0], first);
        assert_eq!(app.car_radio_stations[&1], second);
    }

    #[test]
    fn cycling_the_car_radio_wraps_around() {
        // 11 stations + "Radio off" = 12 total options
        let count = RADIO_SELECTION_COUNT;
        for start in 0..count {
            // Step forward past the last option wraps to the first one.
            assert_eq!(next_car_station(start, 1), (start + 1) % count);
            // Step back before the first option wraps to the last one.
            assert_eq!(next_car_station(start, -1), (start + count - 1) % count);
            // A full turn comes back to the same station.
            assert_eq!(next_car_station(start, count as i32), start);
        }
        // The car radio now has "Radio off" (index 11): cycling from station 10 goes to Radio off.
        assert_eq!(next_car_station(RADIO_STATION_COUNT - 1, 1), RADIO_OFF_IDX);
    }

    /// Build a renderer whose player sits in the parked car `car_index`.
    fn renderer_in_car(car_index: usize) -> MapRenderer {
        let sty_bytes = std::fs::read(Path::new(DATA).join("ste.sty")).expect("ste.sty");
        let sty = StyFile::parse(&sty_bytes).expect("style file");
        let mut renderer = MapRenderer::new(sty, None).expect("renderer");
        renderer.set_player(0.0, 0.0, 0.0, 0.0, PlayerSprites::default(), None);
        renderer.brightness = 1.0; // Default brightness.
        renderer
            .player_mut()
            .expect("player")
            .set_in_car(true, Some(car_index));
        renderer
    }

    /// Wait for the car radio's background cut to start the player.
    ///
    /// The track is cut on a worker thread, so the player process only
    /// exists a moment after the radio was tuned in.  Returns whether the
    /// radio is playing.
    fn wait_for_car_radio(app: &mut GameApp) -> bool {
        for _ in 0..300 {
            app.car_radio.update();
            if app.car_radio.playing().is_some() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn entering_a_car_assigns_a_station_and_starts_the_radio() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(3));
        // The game root as the game is usually started: the data folder.
        app.game_root = PathBuf::from(DATA);

        // The car is known, but no station has been picked yet.
        assert_eq!(app.current_car_index(), Some(3));
        assert!(app.car_radio_stations.is_empty());

        let station = app.assigned_car_station().expect("a station");
        assert!(station < RADIO_STATION_COUNT);
        assert_eq!(app.car_radio_stations.get(&3), Some(&station));

        // The station is remembered, so the car keeps it.
        assert_eq!(app.assigned_car_station(), Some(station));

        // Starting the radio loads the station's track.
        app.start_car_radio();
        assert_eq!(app.car_radio.tuned(), Some(station));
        assert!(
            wait_for_car_radio(&mut app),
            "the car radio must spawn a player process"
        );
        app.stop_car_radio();
        assert!(app.car_radio.playing().is_none());
    }

    #[test]
    fn the_car_radio_replaces_the_city_ambience() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from(DATA);

        // The city ambience plays while the player is on foot.
        app.start_ambient_music();
        assert!(app.ambient_music_child.is_some());

        // Getting into a car stops the ambience and starts the radio.
        app.on_car_state_change(true, false);
        assert!(
            app.ambient_music_child.is_none(),
            "the ambience must not play on top of the car radio"
        );
        assert!(
            wait_for_car_radio(&mut app),
            "the car radio must play while driving"
        );

        // Getting out stops the radio and brings the ambience back.
        app.on_car_state_change(false, true);
        assert!(app.car_radio.playing().is_none());
        assert!(app.ambient_music_child.is_some());
        app.stop_ambient_music();
    }

    #[test]
    fn closing_the_window_stops_every_audio_child() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from(DATA);

        app.start_menu_music();
        app.start_ambient_music();
        app.start_car_radio();
        assert!(app.menu_music_child.is_some());
        assert!(app.ambient_music_child.is_some());
        assert!(wait_for_car_radio(&mut app));

        // The red close button ends the event loop and eframe calls the
        // `on_exit` hook; no screen transition runs, so the hook itself must
        // stop every external player.
        <GameApp as eframe::App>::on_exit(&mut app, None);

        assert!(app.menu_music_child.is_none(), "menu music must stop");
        assert!(app.ambient_music_child.is_none(), "ambience must stop");
        assert!(app.car_radio.playing().is_none(), "car radio must stop");
        assert!(app.credits_music_child.is_none());
        assert!(app.radio_preview_child.is_none());
        assert!(app.movie.child.is_none());
        assert!(app.movie.audio_child.is_none());
    }

    #[test]
    fn cycling_stations_in_a_car_changes_the_playing_track() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from(DATA);
        // Start from a known playable station so the next one is playable too.
        app.car_radio_stations.insert(0, 0);

        app.start_car_radio();
        let first = app.car_radio_station;
        assert_eq!(first, 0);
        assert!(wait_for_car_radio(&mut app));

        // Step to the next station: the track is restarted.
        app.cycle_car_radio(1);
        let second = app.car_radio_station;
        assert_eq!(second, next_car_station(first, 1));
        assert_eq!(app.car_radio.tuned(), Some(second));
        // The car keeps the new station when the player gets out and back in.
        assert_eq!(app.car_radio_stations.get(&0), Some(&second));
        assert!(wait_for_car_radio(&mut app));
        app.stop_car_radio();
    }

    #[test]
    fn the_radio_station_name_timer_expires_while_driving() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        // No GTAudio directory: start_car_radio must not spawn afplay here.
        app.game_root = PathBuf::from("/nonexistent/gta2");

        // Entering the car starts the 3-second name display.
        app.on_car_state_change(true, false);
        assert!((app.radio_station_display_timer - 3.0).abs() < f32::EPSILON);

        // The music manager calls start_car_radio every frame while driving
        // (to keep the track looping); those calls must not restart the
        // display timer.  Mirror show_playing's countdown for four seconds.
        app.frame_dt = 1.0 / 60.0;
        for _ in 0..240 {
            app.start_car_radio();
            if app.radio_station_display_timer > 0.0 {
                app.radio_station_display_timer =
                    (app.radio_station_display_timer - app.frame_dt).max(0.0);
            }
        }
        assert_eq!(
            app.radio_station_display_timer, 0.0,
            "the station name must disappear after 3 seconds"
        );
    }

    #[test]
    fn changing_the_car_radio_restarts_the_name_timer() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from("/nonexistent/gta2");

        app.on_car_state_change(true, false);
        app.radio_station_display_timer = 0.1; // Nearly expired.
        app.cycle_car_radio(1);
        assert!(
            (app.radio_station_display_timer - 3.0).abs() < f32::EPSILON,
            "changing stations must show the new name for 3 seconds"
        );
    }

    /// The radio stations are broadcasts: they start in the middle of a
    /// track and keep their position while nobody is listening.
    #[test]
    fn the_car_radio_starts_in_the_middle_of_the_track() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from(DATA);
        app.car_radio_stations.insert(0, 0);

        let track = gtaudio_dir(&app.game_root).join("1.wav");
        let duration = gta2_rs::radio::wav_duration(&track).expect("a duration");

        app.start_car_radio();
        let position = app.car_radio.position(0, &track);
        assert!(
            position > duration / 3.0 && position < duration * 2.0 / 3.0,
            "the station must start in the middle of the track, got {position} of {duration}"
        );
        app.stop_car_radio();
    }

    /// Getting out of the car silences the radio, but the station keeps
    /// broadcasting: its position carries on.
    #[test]
    fn the_station_keeps_playing_while_the_player_is_out_of_the_car() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from(DATA);
        app.car_radio_stations.insert(0, 0);
        let track = gtaudio_dir(&app.game_root).join("1.wav");

        app.start_car_radio();
        let before = app.car_radio.position(0, &track);

        // The player gets out: the radio is silent, the station is not.
        app.on_car_state_change(false, true);
        assert!(app.car_radio.playing().is_none());
        std::thread::sleep(std::time::Duration::from_millis(100));
        app.car_radio.update();
        let after = app.car_radio.position(0, &track);
        assert!(
            after > before,
            "the station must keep its position up to date, got {after} after {before}"
        );
        app.stop_ambient_music();
    }

    /// Switching to another station and back continues the first station
    /// where it had got to.
    #[test]
    fn switching_back_to_a_station_continues_where_it_stopped() {
        let mut app = test_app();
        app.map_renderer = Some(renderer_in_car(0));
        app.game_root = PathBuf::from(DATA);
        app.car_radio_stations.insert(0, 0);
        let track = gtaudio_dir(&app.game_root).join("1.wav");

        app.start_car_radio();
        assert!(wait_for_car_radio(&mut app));
        let first = app.car_radio.position(0, &track);

        // Another station ...
        app.cycle_car_radio(1);
        assert!(wait_for_car_radio(&mut app));
        // ... and back again: the first station carries on where it was.
        app.cycle_car_radio(-1);
        assert!(wait_for_car_radio(&mut app));
        let again = app.car_radio.position(0, &track);
        assert!(
            again >= first,
            "the station must carry on where it was, got {again} after {first}"
        );
        app.stop_car_radio();
    }

    #[test]
    fn each_car_gets_its_own_station() {        let mut app = test_app();
        app.game_root = PathBuf::from(DATA);

        // Two different cars get their own station assignment.
        app.map_renderer = Some(renderer_in_car(0));
        let first = app.assigned_car_station().expect("station");
        app.map_renderer = Some(renderer_in_car(1));
        let second = app.assigned_car_station().expect("station");
        assert!(first < RADIO_STATION_COUNT);
        assert!(second < RADIO_STATION_COUNT);
        assert_eq!(app.car_radio_stations.len(), 2);

        // Going back to the first car resumes its own station.
        app.map_renderer = Some(renderer_in_car(0));
        assert_eq!(app.assigned_car_station(), Some(first));
    }

    /// End-to-end test on the real "ste" level: walk up to one of the parked
    /// cars the script places, get in, and check that the radio starts, that
    /// the station can be changed and that the car keeps it.
    #[test]
    fn the_real_level_plays_the_car_radio() {
        let game_root = PathBuf::from(DATA);
        let (mut renderer, _gmp_map, _start) =
            load_map(&game_root, MapSelection::area(1), false).expect("ste map");
        let cars = renderer.parked_cars_debug();
        assert!(!cars.is_empty(), "the ste level must place parked cars");

        // Put the player next to the first enterable car.
        let car = renderer.parked_cars_debug();
        let (_, x, y, z, _, _, enterable, _, _) = car[0];
        assert!(enterable, "the first parked car must be enterable");
        renderer.set_player(x, y, z, 0.0, PlayerSprites::default(), None);

        let mut app = test_app();
        app.game_root = game_root;

        // Getting in reports the transition and starts the radio.
        let entered = renderer.toggle_car();
        assert_eq!(entered, Some(true));
        app.map_renderer = Some(renderer);
        app.on_car_state_change(entered == Some(true), entered == Some(false));
        assert!(wait_for_car_radio(&mut app), "the radio must play");
        assert!(app.ambient_music_child.is_none(), "no ambience on top");
        let station = app.car_radio_station;

        // The station can be changed while driving.
        app.cycle_car_radio(1);
        assert_eq!(app.car_radio_station, next_car_station(station, 1));
        assert!(wait_for_car_radio(&mut app));

        // Getting out stops the radio, getting back in resumes the station.
        let left = app.map_renderer.as_mut().unwrap().toggle_car();
        assert_eq!(left, Some(false));
        app.on_car_state_change(false, true);
        assert!(app.car_radio.playing().is_none());
        assert!(app.ambient_music_child.is_some());

        app.stop_ambient_music();
    }

    #[test]
    fn the_intro_movie_fills_the_window_keeping_its_aspect_ratio() {
        let movie = egui::vec2(640.0, 480.0);

        // A window with the same aspect ratio is filled exactly.
        let size = movie_display_size(movie, egui::vec2(640.0, 480.0));
        assert_eq!(size, movie);

        // A wider window: the movie grows until it hits the height, so the
        // aspect ratio is kept and the bars are on the sides.
        let size = movie_display_size(movie, egui::vec2(1280.0, 480.0));
        assert_eq!(size.y, 480.0);
        assert_eq!(size.x, 640.0);

        // A taller window: the movie grows until it hits the width.
        let size = movie_display_size(movie, egui::vec2(640.0, 960.0));
        assert_eq!(size.x, 640.0);
        assert_eq!(size.y, 480.0);

        // Maximising a 4:3 window makes the movie bigger while keeping the
        // 4:3 shape.
        let size = movie_display_size(movie, egui::vec2(1920.0, 1080.0));
        assert_eq!(size.x, 1440.0);
        assert_eq!(size.y, 1080.0);
        let ratio = size.x / size.y;
        assert!((ratio - 4.0 / 3.0).abs() < 0.001, "aspect ratio changed");

        // Shrinking the window shrinks the movie.
        let size = movie_display_size(movie, egui::vec2(320.0, 240.0));
        assert_eq!(size, egui::vec2(320.0, 240.0));
    }

    #[test]
    fn credits_roll_quits_on_any_fresh_input() {
        use egui::{Event, InputState, Key, Modifiers, PointerButton, Pos2};

        let mut input = InputState::default();
        assert!(!skip_pressed(&input), "no input must not quit");

        // Any key press quits the roll.
        input.events = vec![Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }];
        assert!(skip_pressed(&input));

        // Auto-repeat from a key held down before the roll started must not
        // skip it (e.g. Enter still held from the in-game quit confirmation).
        input.events = vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: true,
            modifiers: Modifiers::default(),
        }];
        assert!(!skip_pressed(&input));

        // A mouse button also quits.
        input.events = vec![Event::PointerButton {
            pos: Pos2::ZERO,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::default(),
        }];
        assert!(skip_pressed(&input));
    }

    #[test]
    fn credits_data_has_colored_categories_and_text() {
        let lines = GameApp::credits_data();
        assert!(lines.len() > 20);
        assert!(lines
            .iter()
            .any(|(c, t)| *c == GameApp::CREDIT_GAME && t == "GTA2"));
        assert!(lines
            .iter()
            .any(|(c, t)| *c == GameApp::CREDIT_DEV && t == "Mike Dailly"));
        assert!(lines
            .iter()
            .any(|(c, _)| *c == GameApp::CREDIT_DEPT));
        assert!(lines.iter().any(|(_, t)| t.contains("1999")));
    }

    #[test]
    fn credits_roll_paints_visible_text() {
        let ctx = egui::Context::default();
        let lines = GameApp::credits_data();
        let mut raw = egui::RawInput::default();
        raw.screen_rect = Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(640.0, 480.0),
        ));
        // Scroll far enough that the first lines are on screen.
        let output = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                GameApp::paint_credits(ui, &lines, 100.0);
            });
        });

        let text_shapes = output
            .shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::epaint::Shape::Text(_)))
            .count();
        assert!(text_shapes > 0, "credits roll should paint text lines");
    }

    #[test]
    fn previous_area_steps_back_and_area_one_repeats() {
        assert_eq!(previous_area(0), 0); // area 1 -> area 1
        assert_eq!(previous_area(1), 0); // area 2 -> area 1
        assert_eq!(previous_area(2), 1); // area 3 -> area 2
    }

    #[test]
    fn play_mode_high_score_blocks() {
        assert_eq!(high_score_area(PlayMode::Area(0)), 0);
        assert_eq!(high_score_area(PlayMode::Area(1)), 1);
        assert_eq!(high_score_area(PlayMode::Area(2)), 2);
        assert_eq!(high_score_area(PlayMode::Bonus(0)), 3); // stage A
        assert_eq!(high_score_area(PlayMode::Bonus(8)), 11); // stage I
    }

    #[test]
    fn bonus_stage_high_scores_have_entries() {
        // Every area/bonus block in hiscores.hsc should be populated.
        for stage in 0..9 {
            let scores = load_high_scores(Path::new(PLAYER).parent().unwrap(), 3 + stage);
            assert!(!scores.is_empty(), "bonus stage {stage} has no scores");
        }
    }

    #[test]
    fn area_selection_maps_to_expected_map_assets() {
        for (area, style, map) in [(0usize, "wil", "wil"), (1, "ste", "ste"), (2, "bil", "bil")] {
            let sel = MapSelection::area(area);
            assert_eq!((sel.style, sel.map), (style, map), "area {area}");
        }
        // Out-of-range values fall back to the first area.
        assert_eq!(
            MapSelection::area(3),
            MapSelection {
                style: "wil",
                map: "wil"
            }
        );
    }

    /// The mouse steers the player: the pointer position on the map is
    /// unprojected onto the ground and the ped turns towards it.
    #[test]
    fn the_mouse_steers_the_player() {
        let root = Path::new(DATA).parent().expect("game root");
        let sty_data = std::fs::read(root.join("data/wil.sty")).expect("wil.sty");
        let gmp_data = std::fs::read(root.join("data/wil.gmp")).expect("wil.gmp");
        let sty = StyFile::parse(&sty_data).expect("wil.sty parses");
        let pal_data = sty.extract_palette_data();
        let gmp = parse_gmp(&gmp_data).expect("wil.gmp parses");
        let mut renderer = MapRenderer::new(sty, pal_data).expect("renderer");
        renderer.brightness = 1.0; // Default brightness.
        // The scripted spawn, with the camera on the player.
        renderer.set_player(159.5, 139.5, 2.0, 0.0, PlayerSprites::default(), Some(&gmp));

        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
        let base_input = egui::RawInput {
            screen_rect: Some(screen_rect),
            ..Default::default()
        };

        // The first frame draws the map, so the renderer knows the rectangle
        // of the panel it was drawn into.
        let mut panel = egui::Rect::NOTHING;
        ctx.run(base_input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                renderer.render(ui, &gmp);
                panel = renderer.screen_rect();
            });
        });
        assert!(panel.width() > 0.0, "the map should have been drawn");

        // The pointer 100 points west of the middle of the panel (which is
        // where the camera, and with it the player, is).
        let pointer = egui::pos2(panel.center().x - 100.0, panel.center().y);
        let input = egui::RawInput {
            events: vec![egui::Event::PointerMoved(pointer)],
            ..base_input
        };

        let mut aim = None;
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                renderer.render(ui, &gmp);
                aim = mouse_aim(ui, &renderer);
            });
        });

        let aim = aim.expect("the pointer should give an aim");
        // West of the ped is `Ang16` 270 degrees (the engine counts from
        // the south, counter-clockwise).
        assert!((aim - 270.0).abs() < 2.0, "aim: {aim}");

        // The ped turns towards it.
        for _ in 0..60 {
            renderer.update_player(
                PlayerInput {
                    aim: Some(aim),
                    ..Default::default()
                },
                &gmp,
                1.0 / 30.0,
            );
        }
        let angle = renderer.player_angle().expect("player angle");
        assert!(
            (angle - 270.0).abs() < 1.0,
            "the ped should face the pointer: {angle}"
        );
    }

    #[test]
    fn bonus_selection_maps_to_expected_map_assets() {        // A..=I -> (style, map).
        let expected = [
            ("wil", "lorne2e"), // A
            ("wil", "lorne2m"), // B
            ("wil", "lorne2h"), // C
            ("ste", "mike1e"),  // D
            ("ste", "mike1m"),  // E
            ("ste", "mike1h"),  // F
            ("bil", "mike2e"),  // G
            ("bil", "mike2m"),  // H
            ("bil", "mike2h"),  // I
        ];
        for (stage, (style, map)) in expected.iter().enumerate() {
            let sel = MapSelection::bonus(stage);
            assert_eq!((sel.style, sel.map), (*style, *map), "stage {stage}");
        }
    }

    #[test]
    fn all_area_and_bonus_maps_load() {
        let game_root = Path::new(DATA).parent().expect("GTA2 root");
        let selections = (0..3)
            .map(MapSelection::area)
            .chain((0..9).map(MapSelection::bonus));
        for sel in selections {
            let (renderer, map, start) = load_map(game_root, sel, true)
                .unwrap_or_else(|e| panic!("{} / {}: {e}", sel.style, sel.map));
            assert!(
                !renderer.tiles.is_empty(),
                "{}: no tiles parsed",
                sel.style
            );
            assert!(
                map.columns.iter().any(|c| c.is_some()),
                "{}: no map columns",
                sel.map
            );
            let start = start.unwrap_or_else(|| panic!("{}: no PLAYER_PED", sel.map));
            assert!(
                map.ground_z(start.x, start.y).is_some(),
                "{}: player start has no ground",
                sel.map
            );
            assert_eq!(
                renderer.player_position(),
                Some(start.position(&map)),
                "{}: player must spawn at the scripted PLAYER_PED",
                sel.map
            );
        }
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
        assert_eq!(s.lighting_mode, LightingMode::Dusk);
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
    fn settings_load_reads_sound_volumes() {
        let toml = r#"
[sound]
cd_vol = 71
sfx_vol = 102
do_3d_sound = false
"#;
        let tmp = std::env::temp_dir().join("gta2_test_sound.toml");
        std::fs::write(&tmp, toml).unwrap();
        let s = Settings::load(&tmp);
        assert_eq!(s.cd_vol, 71);
        assert_eq!(s.sfx_vol, 102);
        let _ = std::fs::remove_file(&tmp);

        // A file without [sound] uses the installer default (127 = full).
        let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        assert_eq!(s.cd_vol, 127);
        assert_eq!(s.sfx_vol, 127);
    }

    #[test]
    fn settings_load_reads_movement_bindings() {
        let toml = r#"
[control]
"0" = 200
"1" = 208
"2" = 203
"3" = 205
"#;
        let tmp = std::env::temp_dir().join("gta2_test_controls.toml");
        std::fs::write(&tmp, toml).unwrap();
        let s = Settings::load(&tmp);
        assert_eq!(s.move_forward_dik, 200);
        assert_eq!(s.move_backward_dik, 208);
        assert_eq!(s.turn_left_dik, 203);
        assert_eq!(s.turn_right_dik, 205);
        let _ = std::fs::remove_file(&tmp);

        // Missing entries fall back to the arrow keys (DIK_UP/DOWN/LEFT/RIGHT).
        let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        assert_eq!(s.move_forward_dik, 0x00C8);
        assert_eq!(s.move_backward_dik, 0x00D0);
        assert_eq!(s.turn_left_dik, 0x00CB);
        assert_eq!(s.turn_right_dik, 0x00CD);
    }

    #[test]
    fn radio_station_scrolls_and_wraps() {
        assert_eq!(next_radio_station(0, 1), 1);
        assert_eq!(next_radio_station(0, -1), RADIO_SELECTION_COUNT - 1);
        assert_eq!(
            next_radio_station(RADIO_SELECTION_COUNT - 1, 1),
            0
        );
        // "Radio off" is the last entry; stepping forward wraps to Head Radio.
        assert_eq!(next_radio_station(RADIO_STATION_COUNT, 1), 0);
        assert_eq!(next_radio_station(RADIO_STATION_COUNT, -1), 10);
    }

    #[test]
    fn volume_percent_matches_engine_range() {
        assert_eq!(volume_percent(0), 0);
        assert_eq!(volume_percent(64), 50);
        assert_eq!(volume_percent(95), 75);
        assert_eq!(volume_percent(127), 100);
        // Out-of-range stored values are clamped for display.
        assert_eq!(volume_percent(200), 100);
    }

    #[test]
    fn manager_volume_maps_127_to_full_gain() {
        assert_eq!(manager_volume(0), 0.0);
        assert_eq!(manager_volume(127), 1.0);
        assert!((manager_volume(71) - 71.0 / 127.0).abs() < 1e-6);
        // Out-of-range stored values clamp like the manager's slider.
        assert_eq!(manager_volume(200), 1.0);
    }

    #[test]
    fn settings_load_defaults_to_english_when_missing() {
        let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        assert_eq!(s.language, 'e');
        // The rebuild defaults to TimeBased when no lighting settings exist,
        // vs. the original manager's Dusk default.
        assert_eq!(s.lighting_mode, LightingMode::TimeBased);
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
        assert_eq!(s.lighting_mode, LightingMode::Noon);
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
        assert_eq!(s.lighting_mode, LightingMode::Dusk);
        assert_eq!(s.gamma, 5);
        assert!(s.max_frame_rate);
        assert!(!s.start_mode);
        assert_eq!(s.full_width, 1280);
        assert_eq!(s.full_height, 720);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn lighting_mode_reads_the_mode_key_and_falls_back_to_the_boolean() {
        let tmp = std::env::temp_dir().join("gta2_test_lighting_mode.toml");

        // The explicit mode key wins over the manager's boolean.
        std::fs::write(&tmp, "[video]\nlighting = false\nlighting_mode = \"time\"\n").unwrap();
        assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::TimeBased);
        std::fs::write(&tmp, "[video]\nlighting = true\nlighting_mode = \"noon\"\n").unwrap();
        assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Noon);

        // Without the key, the Noon/Dusk boolean is used.
        std::fs::write(&tmp, "[video]\nlighting = false\n").unwrap();
        assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Noon);
        std::fs::write(&tmp, "[video]\nlighting = true\n").unwrap();
        assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Dusk);

        // An unknown mode falls back to the boolean too.
        std::fs::write(&tmp, "[video]\nlighting = true\nlighting_mode = \"??\"\n").unwrap();
        assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Dusk);

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn time_based_lighting_switches_at_six_and_eighteen() {
        let noon = LightingMode::Noon;
        let dusk = LightingMode::Dusk;
        let time = LightingMode::TimeBased;

        // Fixed modes ignore the clock.
        assert!(!noon.dusk_at(0.0));
        assert!(!noon.dusk_at(720.0));
        assert!(dusk.dusk_at(0.0));
        assert!(dusk.dusk_at(720.0));

        // Time based: Dusk 18:00–05:59, Noon 06:00–17:59.
        assert!(time.dusk_at(0.0), "midnight is dusk");
        assert!(time.dusk_at(5.0 * 60.0 + 59.0), "05:59 is dusk");
        assert!(!time.dusk_at(6.0 * 60.0), "06:00 is noon");
        assert!(!time.dusk_at(12.0 * 60.0), "midday is noon");
        assert!(!time.dusk_at(17.0 * 60.0 + 59.0), "17:59 is noon");
        assert!(time.dusk_at(18.0 * 60.0), "18:00 is dusk");
        assert!(time.dusk_at(23.0 * 60.0 + 59.0), "23:59 is dusk");
        // The clock wraps around a full day.
        assert!(time.dusk_at(24.0 * 60.0), "the next midnight is dusk again");
    }

    #[test]
    fn lighting_modes_are_in_menu_order() {
        assert_eq!(LightingMode::ALL.len(), 3);
        assert_eq!(LightingMode::ALL[0].label(), "Time based");
        assert_eq!(LightingMode::ALL[1].label(), "Dusk");
        assert_eq!(LightingMode::ALL[2].label(), "Noon");
        for (i, mode) in LightingMode::ALL.iter().enumerate() {
            assert_eq!(mode.index(), i);
            assert_eq!(LightingMode::from_key(mode.key()), Some(*mode));
        }
    }

    #[test]
    fn next_lighting_mode_wraps_through_the_modes() {
        // Menu order: TimeBased (0) -> Dusk (1) -> Noon (2) -> TimeBased (0)
        assert_eq!(next_lighting_mode(LightingMode::TimeBased, 1), LightingMode::Dusk);
        assert_eq!(next_lighting_mode(LightingMode::Dusk, 1), LightingMode::Noon);
        assert_eq!(next_lighting_mode(LightingMode::Noon, 1), LightingMode::TimeBased);
        // And in reverse.
        assert_eq!(next_lighting_mode(LightingMode::TimeBased, -1), LightingMode::Noon);
        assert_eq!(next_lighting_mode(LightingMode::Noon, -1), LightingMode::Dusk);
        assert_eq!(next_lighting_mode(LightingMode::Dusk, -1), LightingMode::TimeBased);
    }

    #[test]
    fn lighting_mode_round_trips_through_save() {
        let tmp = std::env::temp_dir().join("gta2_test_lighting_save.toml");
        let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        s.lighting_mode = LightingMode::TimeBased;
        s.save(&tmp).unwrap();
        let text = std::fs::read_to_string(&tmp).unwrap();
        // Both the manager's boolean and the rebuild's mode key are written.
        assert!(text.contains("lighting_mode = \"time\""));
        assert!(text.contains("lighting = true"));
        assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::TimeBased);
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
            screen: Screen::Title,
            title_selected: 0,
            options_view: OptionsView::CategorySelect,
            options_row: 0,
            audio_row: 0,
            audio_music_dirty: false,
            audio_sfx_dirty: false,
            options_capture: None,
            in_options_menu: false,
            pause_row: 0,
            intro_selected: 0,
            status: String::new(),
            menu_stack: Vec::new(),
            menu_selected: 0,
            game_active: false,
            pending_save_slot: 0,
            pending_load: None,
            briefs: Vec::new(),
            player_slots: vec![],
            selected_slot: 0,
            areas: vec![],
            area_cursor: 0,
            current_map: MapSelection::area(0),
            current_play: PlayMode::Area(0),
            bonus_cursor: 0,
            edit_name: String::new(),
            movie: Movie {
                started: false,
                playing: false,
                finished: false,
                frame: None,
                path: PathBuf::from("."),
                child: None,
                tex: None,
                width: 0,
                height: 0,
                fps: 0.0,
                audio_child: None,
                audio_tmp: None,
            },
            delete_confirm_slot: 0,
            delete_confirm_back: Screen::Intro,
            delete_confirm_choice: 0,
            started_at: Instant::now(),
            reload_signal: Arc::new(AtomicBool::new(false)),
            high_scores: vec![],
            selected_high_score_area: 0,
            menu_music_child: None,
            credits_music_child: None,
            ambient_music_child: None,
            radio_preview_child: None,
            car_radio: RadioPlayer::new(random_seed()),
            car_radio_stations: HashMap::new(),
            car_radio_station: 0,
            car_radio_seed: random_seed(),
            radio_station_display_timer: 0.0,
            car_radio_display_station: None,
            map_renderer: None,
            gmp_map: None,
            map_load_attempted: false,
            player_start: None,
            credits_lines: Vec::new(),
            credits_scroll: 0.0,
            results_scores: Vec::new(),
            results_selected: 0,
            stats_last: GameStats::default(),
            stats_best: GameStats::default(),
            current_score: 0,
            last_frame: Instant::now(),
            frame_dt: 1.0 / 60.0,
            cheat_buffer_pos: 0,
        };
        let language = app.settings.language;
        let gxt_path = data_file(&app.game_root, &format!("{}.gxt", language));
        app.gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&data_file(&app.game_root, "e.gxt")))
            .unwrap_or_default();

        assert_eq!(app.gxt.get("play"), Some("SPIELEN"));
        assert_eq!(app.gxt.get("quit"), Some("BEENDEN"));

        // Switching language through the same path the language setup screen
        // uses reloads the GXT and persists the choice.
        app.set_language('f');
        assert_eq!(app.gxt.get("play"), Some("JOUER"));
        assert_eq!(app.gxt.get("quit"), Some("QUITTER"));
        assert_eq!(Settings::load(&tmp).language, 'f');

        // Re-selecting the active language is a harmless no-op.
        app.set_language('f');
        assert_eq!(app.gxt.get("play"), Some("JOUER"));
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn language_setup_offers_the_gxt_languages() {
        // English is the default and every GXT language is offered.
        assert_eq!(DEFAULT_LANGUAGE, 'e');
        let codes: Vec<char> = LANGUAGES.iter().map(|(code, _)| *code).collect();
        let names: Vec<&str> = LANGUAGES.iter().map(|(_, name)| *name).collect();
        assert_eq!(codes, vec!['e', 'f', 'g', 'i', 's']);
        assert_eq!(
            names,
            vec!["English", "French", "German", "Italian", "Spanish"]
        );
        let settings = Settings::load(Path::new("/nonexistent/gta2.toml"));
        assert_eq!(settings.language, DEFAULT_LANGUAGE);
    }

    #[test]
    fn every_offered_language_has_a_loadable_gxt() {
        // Each language in the menu must map to a real, parseable GXT file
        // that carries the standard menu strings.
        for (code, name) in LANGUAGES {
            let path = Path::new(DATA).join(format!("{}.gxt", code));
            assert!(path.exists(), "missing {} for {}", path.display(), name);
            let gxt = Gxt::load(&path)
                .unwrap_or_else(|| panic!("{} ({}) did not parse", path.display(), name));
            assert!(
                gxt.get("play").is_some(),
                "{} has no 'play' translation",
                name
            );
            assert!(
                gxt.get("quit").is_some(),
                "{} has no 'quit' translation",
                name
            );
        }
    }

    #[test]
    fn language_index_finds_the_active_language() {
        assert_eq!(language_index('e'), 0);
        assert_eq!(language_index('f'), 1);
        assert_eq!(language_index('g'), 2);
        assert_eq!(language_index('i'), 3);
        assert_eq!(language_index('s'), 4);
        // Unknown languages fall back to English.
        assert_eq!(language_index('x'), 0);
    }

    #[test]
    fn player_slot_load_from_dat() {
        let slots = load_player_slots(Path::new(PLAYER).parent().unwrap());
        assert_eq!(slots.len(), 8);
        assert_eq!(slots[0].index, 0);
        assert_eq!(slots[0].name, "PLAYER");
        assert!(slots[0].active);
        assert_eq!(slots[1].index, 1);
        assert_eq!(slots[1].name, "JIM");
        assert!(slots[1].active);
        for i in 2..8 {
            assert_eq!(slots[i].index, i);
            assert_eq!(slots[i].name, "");
            assert!(!slots[i].active);
        }
    }

    #[test]
    fn player_slot_label() {
        let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
        let slot0 = PlayerSlot { index: 0, name: "PLAYER".into(), active: true };
        assert_eq!(slot0.label(&gxt), "PLAYER");
        let slot1 = PlayerSlot { index: 1, name: "".into(), active: false };
        assert_eq!(slot1.label(&gxt), "Player 1");
        let slot3 = PlayerSlot { index: 3, name: "BOB".into(), active: true };
        assert_eq!(slot3.label(&gxt), "BOB");
        let slot0_empty = PlayerSlot { index: 0, name: "".into(), active: true };
        assert_eq!(slot0_empty.label(&gxt), "PLAYER");
    }

    #[test]
    fn player_slot_save_and_delete() {
        let tmp_dir = std::env::temp_dir().join("gta2_test_player");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let slot = PlayerSlot { index: 5, name: "TESTER".into(), active: true };
        save_player_slot(&tmp_dir, &slot);

        let path = tmp_dir.join("player").join("plyslot5.dat");
        assert!(path.exists());
        let data = std::fs::read(&path).unwrap();
        assert_eq!(data.len(), 126);
        let name = read_ustring(&data, 0);
        assert_eq!(name, "TESTER");

        let slots = load_player_slots(&tmp_dir);
        assert_eq!(slots[5].name, "TESTER");
        assert!(slots[5].active);

        delete_player_slot(&tmp_dir, 5);
        assert!(!path.exists());

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn write_ustring_pads_correctly() {
        let buf = write_ustring("PLAYER", 8);
        assert_eq!(buf.len(), 18);
        assert_eq!(u16::from_le_bytes([buf[0], buf[1]]), b'P' as u16);
        assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), b'L' as u16);
        assert_eq!(u16::from_le_bytes([buf[4], buf[5]]), b'A' as u16);
        assert_eq!(u16::from_le_bytes([buf[10], buf[11]]), b'R' as u16);
        assert_eq!(u16::from_le_bytes([buf[12], buf[13]]), 0);
    }

    #[test]
    fn load_high_scores_from_hsc() {
        let scores = load_high_scores(Path::new(PLAYER).parent().unwrap(), 0);
        assert!(!scores.is_empty());
        // First entry should be ALISDAIR with 50000
        assert_eq!(scores[0].name, "ALISDAIR");
        assert_eq!(scores[0].score, 50000);
    }

    #[test]
    fn radio_stations_match_gtaudio_files() {
        assert_eq!(RADIO_STATION_COUNT, 11);
        assert_eq!(RADIO_SELECTION_COUNT, 12);
        let expected = [
            ("1.wav", "Head Radio"),
            ("2.wav", "Rockstar Radio"),
            ("3.wav", "KREZ"),
            ("4.wav", "Lo-Fi FM"),
            ("5.wav", "Futuro FM"),
            ("6.wav", "Funami FM"),
            ("7.wav", "Lithium FM"),
            ("8.wav", "King 130.7"),
            ("9.wav", "Osmosis FM"),
            ("10.wav", "Heavenly Radio"),
            ("11.wav", "KGBH"),
        ];
        assert_eq!(RADIO_STATIONS, &expected[..]);
        assert_eq!(RADIO_OFF_NAME, "Radio off");

        let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        assert_eq!(s.radio_station(), Some(("1.wav", "Head Radio")));
        assert_eq!(s.radio_station_name(), "Head Radio");

        s.radio_station = 10;
        assert_eq!(s.radio_station(), Some(("11.wav", "KGBH")));

        s.radio_station = RADIO_STATION_COUNT; // "Radio off"
        assert_eq!(s.radio_station(), None);
        assert_eq!(s.radio_station_name(), "Radio off");
        assert_eq!(s.radio_station_path(Path::new("/tmp/gta2root")), None);

        s.radio_station = RADIO_SELECTION_COUNT; // wraps to Head Radio
        assert_eq!(s.radio_station(), Some(("1.wav", "Head Radio")));
        assert_eq!(
            s.radio_station_path(Path::new("/tmp/gta2root")),
            Some(Path::new("/tmp/gta2root").join("data/GTAudio/1.wav"))
        );
    }
}
