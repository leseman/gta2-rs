//! Native save games.
//!
//! Saves live in `<game_root>/saves/slot<N>.g2save`, one JSON document per
//! slot.  The legacy `player/plyslot*.dat` files belong to the original
//! engine's character profiles and are deliberately not used here.
//!
//! Only player progress is stored: the current map, health, armour, cash,
//! in-game time, weapons and the job progress - the last mission, the
//! missions and kill frenzies passed and the GTA2 tokens collected.  The
//! player always respawns at the level's starting point, so no position is
//! saved.
//!
//! The format is versioned.  New fields must use `#[serde(default)]` so old
//! saves keep loading; bump [`SAVE_FORMAT`] only when a field's meaning
//! changes, and refuse files from a newer format.

use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Current save-file version.
pub const SAVE_FORMAT: u32 = 1;

/// Number of save slots.
pub const SAVE_SLOT_COUNT: usize = 8;

/// The map a save was made in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedPlayMode {
    /// Normal area, 0 = Downtown, 1 = Residential, 2 = Industrial.
    Area(usize),
    /// Bonus stage, 0 = A .. 8 = I.
    Bonus(usize),
}

/// One carried weapon and its rounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWeapon {
    /// `WeaponType::index()`.
    pub kind: u8,
    /// Rounds left (0xFFFF = infinite).
    pub ammo: u16,
}

/// The contents of one save slot.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SaveGame {
    /// Save format version.
    pub format: u32,
    /// Version of the game that wrote the file.
    #[serde(default)]
    pub game_version: String,
    /// Seconds since the Unix epoch when the save was written.
    pub saved_at_unix: u64,
    /// Local, human-readable time ("23 Nov 2026 14:05").
    #[serde(default)]
    pub saved_at: String,

    /// Area or bonus stage the save belongs to.
    pub play: SavedPlayMode,
    /// The last mission the player launched, if any.  `None` is shown as
    /// "No mission".
    #[serde(default)]
    pub mission: Option<String>,

    pub health: u32,
    pub armour: u32,
    /// Cash (`Player::score`).
    pub score: u32,
    /// In-game time in minutes since midnight.
    pub clock: f32,

    /// Carried weapons with ammo.  Empty weapons are not stored.
    #[serde(default)]
    pub weapons: Vec<SavedWeapon>,
    /// Index of the weapon in the hands (-1 = unarmed).
    #[serde(default = "minus_one")]
    pub current_weapon: i16,

    /// The saved script counters (`COUNTER_SAVE` / `COUNTER_SET_SAVE` pairs
    /// of command index and value, `ScriptManager::SaveScriptCounters`).
    #[serde(default)]
    pub script_counters: Vec<(u16, i16)>,
    /// The variables of the phones killed for good (`SET_PHONE_DEAD` - the
    /// save bits of the engine, kept as the variable list).
    #[serde(default)]
    pub dead_phones: Vec<u16>,

    /// The passed missions of the level: `*mPassedFlag` of every slot -
    /// the total and the per-gang counters of the stats screen (`pmiss`
    /// and `pgmiss`, `Hud.cpp:3426-3437`).  The scripts pass them through
    /// their counters; the engine's `COUNTER_SAVE` pairs do not always
    /// carry them, so the save keeps them of its own.
    #[serde(default)]
    pub passed_flags: Vec<i32>,
    /// The kill frenzies passed (`*mSecretsPassed`, the `psec` section of
    /// the stats screen, `Hud.cpp:3441-3452`).
    #[serde(default)]
    pub kill_frenzies_passed: i32,
    /// The GTA2 tokens collected in the level (`GameSession::
    /// mSecretTokensCollected`, saved at `ScriptManager.cpp:378`).
    #[serde(default)]
    pub secret_tokens_collected: u32,
    /// The declaring variables of the tokens collected, so the saved
    /// level does not put them back.  The engine keeps a `mUncollectedTokens`
    /// array of 50 slots for this (`Object_5C.hpp:459`, saved at
    /// `ScriptManager.cpp:375-377`); the rebuild names the tokens of the
    /// level by their variables instead, which the level's own declaration
    /// order keeps stable.
    #[serde(default)]
    pub collected_tokens: Vec<usize>,
}

fn minus_one() -> i16 {
    -1
}

impl SaveGame {
    /// Friendly name of the map, e.g. "Downtown" or "Bonus C".
    pub fn map_name(&self) -> String {
        const AREAS: [&str; 3] = ["Downtown", "Residential", "Industrial"];
        const BONUS: [char; 9] = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I'];
        match self.play {
            SavedPlayMode::Area(area) => AREAS
                .get(area)
                .map(|name| (*name).to_string())
                .unwrap_or_else(|| format!("Area {}", area + 1)),
            SavedPlayMode::Bonus(stage) => {
                format!("Bonus {}", BONUS.get(stage).copied().unwrap_or('?'))
            }
        }
    }

    /// Slot title shown in the load/save/delete lists:
    /// `Downtown: No mission (23 Nov 2026 14:05)`.
    pub fn title(&self) -> String {
        let mission = self.mission.as_deref().unwrap_or("No mission");
        let time = if self.saved_at.is_empty() {
            "Unknown time".to_string()
        } else {
            self.saved_at.clone()
        };
        format!("{}: {} ({})", self.map_name(), mission, time)
    }
}

/// Why a save could not be read or written.
#[derive(Debug)]
pub enum SaveError {
    Io(std::io::Error),
    Parse(serde_json::Error),
    UnsupportedFormat(u32),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Io(e) => write!(f, "save file error: {e}"),
            SaveError::Parse(e) => write!(f, "save file is corrupt: {e}"),
            SaveError::UnsupportedFormat(v) => {
                write!(
                    f,
                    "save format {v} is newer than supported format {SAVE_FORMAT}"
                )
            }
        }
    }
}

impl std::error::Error for SaveError {}

impl From<std::io::Error> for SaveError {
    fn from(e: std::io::Error) -> Self {
        SaveError::Io(e)
    }
}

impl From<serde_json::Error> for SaveError {
    fn from(e: serde_json::Error) -> Self {
        SaveError::Parse(e)
    }
}

/// Path of one slot, e.g. `<root>/saves/slot3.g2save`.
///
/// The `root` is the folder of the rebuild, not the install of the original
/// game: the saves belong to the player of the rebuild.
pub fn slot_path(root: &Path, slot: usize) -> PathBuf {
    root.join("saves").join(format!("slot{}.g2save", slot + 1))
}

/// Read a slot.  `Ok(None)` means the slot is empty.
pub fn read_slot(root: &Path, slot: usize) -> Result<Option<SaveGame>, SaveError> {
    let path = slot_path(root, slot);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(SaveError::Io(e)),
    };
    let save: SaveGame = serde_json::from_str(&text)?;
    if save.format > SAVE_FORMAT {
        return Err(SaveError::UnsupportedFormat(save.format));
    }
    Ok(Some(save))
}

/// Write a slot atomically: the JSON goes to a temporary file in the same
/// directory first and is then renamed over the target, so a crash cannot
/// leave a half-written save behind.
pub fn write_slot(root: &Path, slot: usize, save: &SaveGame) -> Result<(), SaveError> {
    let dir = root.join("saves");
    std::fs::create_dir_all(&dir)?;
    let path = slot_path(root, slot);
    let tmp = path.with_extension("g2save.tmp");
    let text = serde_json::to_string_pretty(save)?;
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

/// Delete a slot.  Missing files are ignored.
pub fn delete_slot(root: &Path, slot: usize) -> Result<(), SaveError> {
    match std::fs::remove_file(slot_path(root, slot)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(SaveError::Io(e)),
    }
}

/// Seconds since the Unix epoch.
pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Local time for the slot title, e.g. "23 Nov 2026 14:05".
///
/// The game already relies on macOS command-line helpers (afplay, ffmpeg),
/// so `date` keeps this free of an extra date crate.  If it is unavailable,
/// the Unix timestamp is used instead.
pub fn now_display() -> String {
    std::process::Command::new("date")
        // Force English month abbreviations regardless of the user locale,
        // so the slot title matches the rest of the frontend.
        .env("LC_ALL", "C")
        .arg("+%d %b %Y %H:%M")
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("{}", now_unix()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SaveGame {
        SaveGame {
            format: SAVE_FORMAT,
            game_version: "test".into(),
            saved_at_unix: 1_764_000_000,
            saved_at: "23 Nov 2026 14:05".into(),
            play: SavedPlayMode::Area(0),
            mission: None,
            health: 87,
            armour: 40,
            score: 12_340,
            clock: 725.0,
            weapons: vec![
                SavedWeapon { kind: 0, ammo: 99 },
                SavedWeapon {
                    kind: 3,
                    ammo: 0xFFFF,
                },
            ],
            current_weapon: 3,
            script_counters: vec![(12, 7)],
            dead_phones: vec![101, 202],
            passed_flags: vec![2, 1, 1, 0],
            kill_frenzies_passed: 1,
            secret_tokens_collected: 3,
            collected_tokens: vec![4, 9, 11],
        }
    }

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gta2-save-test-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn title_uses_friendly_area_name() {
        let save = sample();
        assert_eq!(save.map_name(), "Downtown");
        assert_eq!(save.title(), "Downtown: No mission (23 Nov 2026 14:05)");
    }

    #[test]
    fn title_uses_mission_name_when_present() {
        let mut save = sample();
        save.play = SavedPlayMode::Area(2);
        save.mission = Some("Hot Dog Homicide".into());
        assert_eq!(
            save.title(),
            "Industrial: Hot Dog Homicide (23 Nov 2026 14:05)"
        );
    }

    #[test]
    fn bonus_title_uses_letter() {
        let mut save = sample();
        save.play = SavedPlayMode::Bonus(2);
        assert_eq!(save.map_name(), "Bonus C");
    }

    #[test]
    fn save_round_trips() {
        let root = temp_root("round-trip");
        let save = sample();
        write_slot(&root, 2, &save).unwrap();

        let read = read_slot(&root, 2).unwrap().expect("slot exists");
        assert_eq!(read.health, 87);
        assert_eq!(read.armour, 40);
        assert_eq!(read.score, 12_340);
        assert_eq!(read.clock, 725.0);
        assert_eq!(read.play, SavedPlayMode::Area(0));
        assert_eq!(read.weapons, save.weapons);
        assert_eq!(read.current_weapon, 3);
        assert_eq!(read.script_counters, save.script_counters);
        assert_eq!(read.dead_phones, save.dead_phones);
        assert_eq!(read.passed_flags, save.passed_flags);
        assert_eq!(read.kill_frenzies_passed, save.kill_frenzies_passed);
        assert_eq!(read.secret_tokens_collected, save.secret_tokens_collected);
        assert_eq!(read.collected_tokens, save.collected_tokens);
        assert_eq!(read.title(), save.title());

        // Empty slots read as None.
        assert!(read_slot(&root, 3).unwrap().is_none());

        delete_slot(&root, 2).unwrap();
        assert!(read_slot(&root, 2).unwrap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn corrupt_save_is_an_error() {
        let root = temp_root("corrupt");
        std::fs::create_dir_all(root.join("saves")).unwrap();
        std::fs::write(slot_path(&root, 0), "{ not json").unwrap();
        assert!(matches!(read_slot(&root, 0), Err(SaveError::Parse(_))));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn newer_format_is_rejected() {
        let root = temp_root("newer");
        let mut save = sample();
        save.format = SAVE_FORMAT + 1;
        write_slot(&root, 0, &save).unwrap();
        assert!(matches!(
            read_slot(&root, 0),
            Err(SaveError::UnsupportedFormat(_))
        ));
        let _ = std::fs::remove_dir_all(&root);
    }
}
