//! The game's data: the settings, the player slots, the high scores,
//! the map selection and the other plain types the screens work with.
//!
//! Nothing in here draws anything - it is the state the menus read and
//! write.

use super::*;

/// A loaded GXT file: key -> translated string.
pub(super) struct Gxt {
    pub(super) strings: HashMap<String, String>,
}

/// Read a null-terminated UTF-16LE string starting at `at`.
///
/// The characters outside ASCII are the codes of the game's own character
/// set: the German GXT file writes `Ö` as 0x91 and `ü` as 0xac, the French
/// one writes `é` as 0x9e.  [`gxt_char`] turns them into the letters the
/// fonts have a glyph for.
pub(super) fn read_ustring(data: &[u8], mut at: usize) -> String {
    let mut chars: Vec<u16> = Vec::new();
    while at + 2 <= data.len() {
        let c = u16::from_le_bytes([data[at], data[at + 1]]);
        at += 2;
        if c == 0 {
            break;
        }
        chars.push(gxt_char(c) as u16);
    }
    String::from_utf16(&chars).unwrap_or_else(|_| String::new())
}

/// The character of a code point of a translation file.
///
/// The translation files store their text as UTF-16, but the characters
/// outside ASCII use the code points of the game's character set - the
/// same one the fonts use.  The codes are the same in every language.
pub(super) fn gxt_char(c: u16) -> char {
    crate::sty::font_charset_char(c)
        .unwrap_or_else(|| char::from_u32(c as u32).unwrap_or('\u{FFFD}'))
}

/// Write a UTF-16LE string into `buf`, null-terminated, max `max_chars` chars.
pub(super) fn write_ustring(s: &str, max_chars: usize) -> Vec<u8> {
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
pub(super) struct PlayerSlot {
    pub(super) index: usize,
    pub(super) name: String,
    pub(super) active: bool,
}

/// Load all 8 player slots from `game_root/player/plyslot<N>.dat`.
pub(super) fn load_player_slots(game_root: &Path) -> Vec<PlayerSlot> {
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
        slots.push(PlayerSlot {
            index: i,
            name,
            active,
        });
    }
    slots
}

/// Save a player slot to `game_root/player/plyslot<N>.dat`.
pub(super) fn save_player_slot(game_root: &Path, slot: &PlayerSlot) {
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
pub(super) fn delete_player_slot(game_root: &Path, index: usize) {
    let path = game_root
        .join("player")
        .join(format!("plyslot{}.dat", index));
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
pub(super) enum LightingMode {
    Noon,
    Dusk,
    TimeBased,
}

/// Persisted settings, read from `gta2.toml`.
pub(super) struct Settings {
    pub(super) language: char,
    pub(super) lighting_mode: LightingMode,
    pub(super) gamma: u32,
    /// `[video] field_of_view` — the cap of the automatic field of view, in
    /// tenths: 10 is the classic 640-wide framing (no zoom-out), 25 (the
    /// default) is 2.5x the city, up to 40.  See `camera::adaptive_zoom`.
    pub(super) field_of_view: u32,
    /// `[video] text_speed` — how long a brief stays on screen, 1 (slow)
    /// through 5 (fast), default 3.  A brief's show time is
    /// `BRIEF_TEXT_TICKS * 3 / text_speed`, with a short gap between
    /// briefs so they don't overwrite each other.
    pub(super) text_speed: u32,
    /// `[video] minimap` — the minimap in the bottom left corner of the
    /// HUD (the port's `port_minimap`, off by default there; the rebuild
    /// defaults it on - the feature the players asked the rebuild for).
    pub(super) minimap: bool,
    /// `[video] minimap_only` — with the minimap, the game's arrows
    /// round the player hidden; phones and targets on the minimap alone
    /// (the port's `port_minimap_only`, off by default).
    pub(super) minimap_only: bool,
    /// `[video] minimap_skin` — the skin of the minimap: 0 SCANNER (the
    /// police scanner), 1 RADAR (the round radar), like the port's
    /// `port_minimap_skin`.
    pub(super) minimap_skin: u32,
    pub(super) max_frame_rate: bool,
    pub(super) start_mode: bool,
    pub(super) do_play_movie: bool,
    pub(super) full_width: u32,
    pub(super) full_height: u32,
    pub(super) window_width: u32,
    pub(super) window_height: u32,
    /// `[sound] cd_vol` — CD music volume (0..=127, larger = louder).
    pub(super) cd_vol: u32,
    /// `[sound] sfx_vol` — sound-effect volume (0..=127, larger = louder).
    pub(super) sfx_vol: u32,
    /// Selected radio option: 0-based into `RADIO_STATIONS`, or
    /// `RADIO_STATION_COUNT` for "Radio off". Persisted; switchable via controls.
    pub(super) radio_station: u32,
    /// `[control] "12"` / `"13"` — DirectInput scancodes for radio prev/next
    /// (configured in the Manager Control tab). Defaults: [ and ].
    pub(super) radio_prev_dik: u16,
    pub(super) radio_next_dik: u16,
    /// `[control] "0".."3"` — movement bindings (forward, backward, strafe
    /// left, strafe right), configured in the Manager Control tab.
    ///
    /// The original's "Turn Left"/"Turn Right" are the strafe keys in the
    /// rebuild: the mouse steers the ped, the two buttons step it sideways
    /// (rebuild extension, see the notes §25).
    pub(super) move_forward_dik: u16,
    pub(super) move_backward_dik: u16,
    pub(super) turn_left_dik: u16,
    pub(super) turn_right_dik: u16,
    /// `[control] "4"` — DirectInput scancode for the attack button
    /// (configured in the Manager Control tab). Defaults: left control.
    pub(super) attack_dik: u16,
    /// `[control] "6"` — DirectInput scancode for the jump button
    /// (configured in the Manager Control tab). Defaults: space.
    pub(super) jump_dik: u16,
    /// `[control] "7"` — DirectInput scancode for the "previous weapon"
    /// button (configured in the Manager Control tab). Defaults: Z.
    pub(super) prev_weapon_dik: u16,
    /// `[control] "8"` — DirectInput scancode for the "next weapon" button
    /// (configured in the Manager Control tab). Defaults: X.
    pub(super) next_weapon_dik: u16,
    /// `[control] "9"` — DirectInput scancode for the "special" button
    /// (configured in the Manager Control tab). Defaults: tab.
    ///
    /// The special key is the horn of the car, the switch of the emergency
    /// lights of the emergency vehicles and the burp and the fart of the ped
    /// (`Player::SetInputs_5666F0`, reG2 `Source/Player.cpp:1349`).
    pub(super) special_dik: u16,
    /// `[game] game_root` — the directory with the data of the original game.
    ///
    /// The data is not part of this repository, so the install has to be
    /// named somewhere.  The game looks at this key, at the
    /// `GTA2_GAME_ROOT` environment variable and at the usual install
    /// directories; see `game::paths`.
    pub(super) game_root: Option<String>,
}

/// Which screen of the placeholder game is currently shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Screen {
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
    /// The job statistics of the pause menu (`Hud_PauseScreen`).
    Stats,
    /// The map of the area, opened from the pause menu.
    ///
    /// The original game has no map screen; this is an addition of the
    /// rebuild.
    AreaMap,
    Credits,
    /// The screen that asks for the install of the original game.
    ///
    /// It is shown when the data of the game cannot be found; the answer is
    /// remembered in the settings file.
    FindGame,
}

/// One briefing dialogue, shown on the Briefs screen: a heading (the
/// mission the briefs belong to, or the area's name for the briefs of the
/// level script itself) and its lines.
///
/// The briefs of the scripts are recorded here as the player meets them
/// (`GameApp::record_brief`); the car shop answers are not kept.
pub(super) struct Brief {
    pub(super) mission: String,
    pub(super) lines: Vec<String>,
}

/// What kind of stage is currently being played.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PlayMode {
    Area(usize),  // 0..=2
    Bonus(usize), // 0..=8
}

/// Convert the game's play mode into the on-disk representation.
pub(super) fn saved_play_mode(play: PlayMode) -> save::SavedPlayMode {
    match play {
        PlayMode::Area(area) => save::SavedPlayMode::Area(area.min(2)),
        PlayMode::Bonus(stage) => save::SavedPlayMode::Bonus(stage.min(8)),
    }
}

/// Collect the carried weapons (ammo > 0) and the selected weapon index.
/// The mission title of a save, cut to fit the save slot: a title longer
/// than [`SAVE_MISSION_TITLE_MAX`] characters is cut and an ellipsis is
/// added, so the long mission names do not overflow the list.
pub(super) fn truncate_mission_title(title: &str) -> String {
    const MAX: usize = SAVE_MISSION_TITLE_MAX;
    if title.chars().count() <= MAX {
        return title.to_string();
    }
    let mut cut: String = title.chars().take(MAX.saturating_sub(1)).collect();
    cut.push('…');
    cut
}

/// The most characters of a mission title a save slot shows before it is
/// cut with an ellipsis.
pub(super) const SAVE_MISSION_TITLE_MAX: usize = 24;

pub(super) fn capture_weapons(
    weapons: &crate::weapons::PlayerWeapons,
) -> (Vec<save::SavedWeapon>, i16) {
    let mut out = Vec::new();
    for index in 0..crate::weapons::PlayerWeapons::ped_weapon_count() {
        let Some(kind) = crate::weapons::WeaponType::from_index(index as u8) else {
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
pub(super) fn restore_weapons(save: &save::SaveGame) -> crate::weapons::PlayerWeapons {
    let mut weapons = crate::weapons::PlayerWeapons::new();
    for weapon in &save.weapons {
        if let Some(kind) = crate::weapons::WeaponType::from_index(weapon.kind) {
            weapons.set_ammo_rounds(kind, weapon.ammo);
        }
    }
    weapons.set_current_index(save.current_weapon);
    weapons
}

/// High score entry.
pub(super) struct HighScore {
    pub(super) name: String,
    pub(super) score: u32,
}

/// Intro movie playback state — frames are decoded from the intro movie
/// (the Bink movie of the original game, via ffmpeg -> rawvideo rgba) into
/// egui `ColorImage`s.
pub(super) struct Movie {
    pub(super) started: bool,
    pub(super) playing: bool,
    pub(super) finished: bool,
    /// The frame that is decoded next.
    ///
    /// It is taken away when it is uploaded to the texture, so the picture
    /// on the screen is not copied again in every frame of the game.
    pub(super) frame: Option<egui::ColorImage>,
    pub(super) path: PathBuf,
    /// The movies that are played, in order.
    ///
    /// The original game plays `preintro.bik` before the intro movie.
    pub(super) paths: Vec<PathBuf>,
    /// The number of the movie that is played now.
    pub(super) movie_index: usize,
    pub(super) child: Option<Child>,
    pub(super) tex: Option<egui::TextureHandle>,
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) fps: f32,
    /// The number of the frame that is read next.
    pub(super) frame_index: u64,
    /// The time the movie started at.
    ///
    /// The frames are shown at the frame rate of the movie, measured from
    /// this moment, so the picture and the sound stay in step.
    pub(super) started_at: Instant,
    pub(super) audio_child: Option<Child>,
    pub(super) audio_tmp: Option<PathBuf>,
}

/// Load high scores for a given area from `game_root/player/hiscores.hsc`.
/// Each record: 24 bytes fixed — 16 bytes UTF-16LE name + 4 bytes padding + u16 LE score at offset 20 + 2 bytes padding.
/// Records are grouped in blocks of 10 per area (area_index = record_index // 10).
/// Returns up to top 5 scores sorted by score descending.
pub(super) fn load_high_scores(game_root: &Path, area: usize) -> Vec<HighScore> {
    let path = game_root.join("player").join("hiscores.hsc");
    let data = match std::fs::read(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!(
                "gta2: could not read high scores file: {} ({})",
                path.display(),
                e
            );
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

/// Height of a single credits line, in points.
///
/// The font of the roll is 18 points high and the engine gives every empty
/// line of the roll the space of 20 points, so there is a gap of two points
/// between two lines of text.
pub(super) const CREDITS_LINE_HEIGHT: f32 = 20.0;

/// The width of the black column of `credits.tga`, in points.
///
/// The picture of the credits has its artwork on the left (up to `x = 120`)
/// and on the right (from `x = 520`); between them is a black column of 400
/// pixels the roll is drawn in.  The lines are centred in it, so a line that
/// is wider than this runs over the artwork.
pub(super) const CREDITS_TEXT_WIDTH: f32 = 400.0;

/// Scroll speed of the credits roll, in points per second.
pub(super) const CREDITS_SCROLL_SPEED: f32 = 50.0;

/// Which style/map pair to load when a game starts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct MapSelection {
    /// Style file stem (`wil`, `ste`, `bil`) → `data/<style>.sty`.
    pub(super) style: &'static str,
    /// Map file stem → `data/<map>.gmp`.
    pub(super) map: &'static str,
}

impl Gxt {
    /// Load a GXT file from `path`. Returns None if the file is missing or
    /// not a recognizable GXT container.
    pub(super) fn load(path: &Path) -> Option<Self> {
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

    pub(super) fn get(&self, key: &str) -> Option<&str> {
        self.strings.get(key).map(|s| s.as_str())
    }

    /// The names of the car models, by model index: the GXT key `car<N>`
    /// of every model (`Car::GetCarStr`, reG2 `Source/Car.cpp:1978`:
    /// `sprintf(key, "car%d", mCarInfoIdx)` → `TextTable::Find`).  The
    /// HUD shows the name of the car the player gets into
    /// (`Hud::ShowCarName`); a model without an entry (the train) has no
    /// name.  The `CARI` models are bytes, so the table covers 0..=255.
    pub(super) fn car_names(&self) -> Vec<Option<String>> {
        (0..=255u16)
            .map(|model| self.get(&format!("car{model}")).map(str::to_string))
            .collect()
    }
}

impl Default for Gxt {
    fn default() -> Self {
        Self {
            strings: HashMap::new(),
        }
    }
}

impl PlayerSlot {
    /// Display label for the slot: stored name from DAT file if present,
    /// otherwise "PLAYER" for slot 0, "Player N" for others.
    pub(super) fn label(&self, gxt: &Gxt) -> String {
        if !self.name.is_empty() {
            self.name.clone()
        } else if self.index == 0 {
            gxt.get("charctr").unwrap_or("PLAYER").to_string()
        } else {
            format!("Player {}", self.index)
        }
    }
}

impl LightingMode {
    /// The three modes in menu order.
    ///
    /// TimeBased is first so it defaults to that mode when no saved
    /// lighting_mode exists (vs. the original manager's Dusk default).
    pub(super) const ALL: [LightingMode; 3] = [
        LightingMode::TimeBased,
        LightingMode::Dusk,
        LightingMode::Noon,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            LightingMode::Noon => "Noon",
            LightingMode::Dusk => "Dusk",
            LightingMode::TimeBased => "Time based",
        }
    }

    /// The value stored under `[video] lighting_mode`.
    pub(super) fn key(self) -> &'static str {
        match self {
            LightingMode::Noon => "noon",
            LightingMode::Dusk => "dusk",
            LightingMode::TimeBased => "time",
        }
    }

    pub(super) fn from_key(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "noon" => Some(LightingMode::Noon),
            "dusk" => Some(LightingMode::Dusk),
            "time" | "time_based" | "time-based" => Some(LightingMode::TimeBased),
            _ => None,
        }
    }

    /// Index of this mode in [`LightingMode::ALL`].
    pub(super) fn index(self) -> usize {
        match self {
            LightingMode::TimeBased => 0,
            LightingMode::Dusk => 1,
            LightingMode::Noon => 2,
        }
    }

    /// Whether the Dusk lighting pass is active at `clock` (minutes since
    /// midnight).  Noon runs 06:00–17:59, Dusk 18:00–05:59; the fixed modes
    /// ignore the clock.
    pub(super) fn dusk_at(self, clock: f32) -> bool {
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

impl Settings {
    /// `(filename, display_name)` for the selected radio station, or `None`
    /// when "Radio off" is selected.
    pub(super) fn radio_station(&self) -> Option<(&'static str, &'static str)> {
        let idx = (self.radio_station % RADIO_SELECTION_COUNT) as usize;
        RADIO_STATIONS.get(idx).copied()
    }

    /// Display name for the current radio selection (station name or "Radio off").
    pub(super) fn radio_station_name(&self) -> &'static str {
        self.radio_station()
            .map(|(_, name)| name)
            .unwrap_or(RADIO_OFF_NAME)
    }

    /// Path to the selected radio station's audio file, or `None` for "Radio off".
    pub(super) fn radio_station_path(&self, game_root: &Path) -> Option<PathBuf> {
        self.radio_station()
            .map(|(file, _)| gtaudio_dir(game_root).join(file))
    }

    pub(super) fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        // `toml::from_str` reads a whole document; `Value::from_str` reads a
        // single value (since toml 1.0).
        let doc: toml::Value =
            toml::from_str(&text).unwrap_or_else(|_| toml::Value::Table(toml::map::Map::new()));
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
        let get_bool = |k: &str, d: bool| video.get(k).and_then(|v| v.as_bool()).unwrap_or(d);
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
            field_of_view: get_u32("field_of_view", 25).clamp(10, 40),
            text_speed: get_u32("text_speed", 3).clamp(1, 5),
            minimap: get_bool("minimap", true),
            minimap_only: get_bool("minimap_only", false),
            minimap_skin: get_u32("minimap_skin", 0).clamp(0, 1),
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
            jump_dik: get_dik("6", 0x0039),   // DIK_SPACE
            // GNU binding slots 7 and 8 (the weapon buttons).
            prev_weapon_dik: get_dik("7", 0x002C), // DIK_Z
            next_weapon_dik: get_dik("8", 0x002D), // DIK_X
            // GNU binding slot 9 (the special button), tab by default.
            special_dik: get_dik("9", 0x000F), // DIK_TAB
            // The install of the original game, when the settings name it.
            game_root: table
                .get("game")
                .and_then(|v| v.as_table())
                .and_then(|game| game.get("game_root"))
                .and_then(|v| v.as_str())
                .filter(|root| !root.is_empty())
                .map(|root| root.to_string()),
        }
    }

    pub(super) fn reload(&mut self, path: &Path) {
        *self = Self::load(path);
    }

    /// Persist all settings to gta2.toml.
    pub(super) fn save(&self, path: &Path) -> Result<(), std::io::Error> {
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
        wl!("field_of_view = {}", self.field_of_view);
        wl!("text_speed = {}", self.text_speed);
        wl!("minimap = {}", self.minimap);
        wl!("minimap_only = {}", self.minimap_only);
        wl!("minimap_skin = {}", self.minimap_skin);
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
        wl!("\"9\" = {}", self.special_dik);
        wl!("\"12\" = {}", self.radio_prev_dik);
        wl!("\"13\" = {}", self.radio_next_dik);
        // The install of the original game is kept, so the game finds its
        // data again after the settings were written.
        if let Some(root) = &self.game_root {
            wl!();
            wl!("[game]");
            wl!("game_root = \"{}\"", root);
        }
        result?;
        std::fs::write(path, out)
    }
}

impl MapSelection {
    /// The name of the area.
    ///
    /// The three areas of the original game are `Downtown`, `Residential`
    /// and `Industrial`; the bonus stages have no name of their own.
    pub(super) fn area_name(&self) -> Option<&'static str> {
        match self.map {
            "wil" => Some("Downtown"),
            "ste" => Some("Residential"),
            "bil" => Some("Industrial"),
            _ => None,
        }
    }

    /// The bank of the sounds of the city the area belongs to.
    ///
    /// The style of an area has the same name as the bank of the sounds of
    /// its city (`wil`, `ste` and `bil`), so the style says which bank
    /// belongs to it.  The bonus stages use the bank of the city they
    /// belong to.
    pub(super) fn sound_bank(&self) -> Option<Bank> {
        Bank::from_name(self.style)
    }

    /// A normal playable area: 0 = area 1 (wil), 1 = area 2 (ste), 2 = area 3 (bil).
    pub(super) const fn area(area: usize) -> Self {
        match area {
            1 => Self {
                style: "ste",
                map: "ste",
            },
            2 => Self {
                style: "bil",
                map: "bil",
            },
            _ => Self {
                style: "wil",
                map: "wil",
            },
        }
    }

    /// A bonus stage, indexed A..=I as 0..=8.  Each mission map uses the
    /// style of the area it belongs to.
    pub(super) const fn bonus(stage: usize) -> Self {
        match stage {
            0 => Self {
                style: "wil",
                map: "lorne2e",
            }, // A
            1 => Self {
                style: "wil",
                map: "lorne2m",
            }, // B
            2 => Self {
                style: "wil",
                map: "lorne2h",
            }, // C
            3 => Self {
                style: "ste",
                map: "mike1e",
            }, // D
            4 => Self {
                style: "ste",
                map: "mike1m",
            }, // E
            5 => Self {
                style: "ste",
                map: "mike1h",
            }, // F
            6 => Self {
                style: "bil",
                map: "mike2e",
            }, // G
            7 => Self {
                style: "bil",
                map: "mike2m",
            }, // H
            _ => Self {
                style: "bil",
                map: "mike2h",
            }, // I
        }
    }
}
