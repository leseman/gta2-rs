//! The sound banks of the original game.
//!
//! The sounds of GTA2 are not loose WAV files: they live in banks of two
//! files - an index file (`fstyle.sdt`, `bil.sdt`, ...) and a data file
//! (`fstyle.raw`, ...) that holds the samples of the sounds.  The front end
//! sounds are in the bank `fstyle`, the sounds of the city in the banks
//! `bil`, `wil` and `ste`.
//!
//! The index file holds one record of 24 bytes per sound, six little endian
//! 32 bit numbers:
//!
//! 1. the offset of the sound in the data file (bytes),
//! 2. the length of the sound (bytes),
//! 3. the sample rate (Hz),
//! 4. the distance the start of the sound is moved by at random (bytes),
//! 5. the start of the loop of the sound (bytes from its beginning,
//!    0 = the beginning of the sound),
//! 6. the end of the loop of the sound (bytes from its beginning,
//!    always `0xffffffff` = the end of the sound).
//!
//! The record is the engine's `cSampleManager::SdtEntry` (reG2
//! `Source/cSampleManager.hpp:6`).
//!
//! The data file holds the samples back to back, without any headers.  They
//! are mono: almost all of them are signed 16 bit little endian PCM, while
//! the cop radio sounds of the district banks are unsigned 8 bit PCM
//! (silence at 128).  The encoding is therefore decided by the sample rate:
//! 5500 Hz is 8 bit, everything else is 16 bit.
//!
//! The sounds of the `fstyle` bank come in pairs: one ending in `L` and one
//! in `R`.  The original game plays both of them at the same time, through
//! the left and the right speaker.  The rebuild plays the `R` one of each
//! pair, which is the sound that was extracted to the WAV files of the front
//! end, so the menus sound as they did before.
//!
//! The banks of the cities share their numbers: the number of a sound is its
//! place in the bank, and the same number is the same sound in `wil`, `ste`
//! and `bil` - only the samples of the sounds that belong to a city are
//! different in each of them.  The names of the sounds are in
//! [`super::sfx_names`].
//!
//! A bank is read into the memory when the first sound of it is played;
//! the samples of a sound are read into the memory once.  The sound
//! itself is handed to the mixer ([`super::mixer`]); when there is no
//! audio device, it is written to a WAV file in the temporary folder of
//! the system instead.  The playback itself is in [`crate::game::audio`].

use super::sfx_names::sound_name;
use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

mod bank;
mod world;

pub(in crate::game) use self::bank::*;
pub(in crate::game) use self::world::*;

/// A bank of the sounds of the original game.
///
/// A bank is the pair of files `<name>.sdt` and `<name>.raw` in the folder
/// `audio` of the install: `fstyle` holds the sounds of the front end, the
/// three others the sounds of the cities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Bank {
    /// The sounds of the front end (`fstyle`).
    FrontEnd,
    /// The sounds of the city of Downtown (`wil`).
    Downtown,
    /// The sounds of the city of Residential (`ste`).
    Residential,
    /// The sounds of the city of Industrial (`bil`).
    Industrial,
}

impl Bank {
    /// The name of the bank; it is the name of its files without the
    /// extension.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Bank::FrontEnd => "fstyle",
            Bank::Downtown => "wil",
            Bank::Residential => "ste",
            Bank::Industrial => "bil",
        }
    }

    /// The bank with the given name.
    ///
    /// The names of the banks of the original game are also the names of the
    /// styles of the areas (`wil.sty`, `ste.sty` and `bil.sty`), so the
    /// style of an area says which bank of sounds belongs to it.
    pub(super) fn from_name(name: &str) -> Option<Bank> {
        match name {
            "fstyle" => Some(Bank::FrontEnd),
            "wil" => Some(Bank::Downtown),
            "ste" => Some(Bank::Residential),
            "bil" => Some(Bank::Industrial),
            _ => None,
        }
    }

    /// The banks of the cities.
    #[allow(dead_code)]
    pub(super) const CITIES: &'static [Bank] =
        &[Bank::Downtown, Bank::Residential, Bank::Industrial];
}

/// The sounds of the game.
///
/// The sounds of the front end come from the `fstyle` bank of the original
/// game; the names are the ones the front end uses for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SfxId {
    /// The cursor moved up.
    MenuUp,
    /// The cursor moved down.
    MenuDown,
    /// The cursor moved left.
    MenuLeft,
    /// The cursor moved right.
    MenuRight,
    /// A menu entry was chosen.
    MenuSelect,
    /// The menu was left.
    MenuBack,
    /// A letter was typed.
    MenuType,
    /// A letter was deleted.
    MenuBackspace,
    /// A cheat code was recognised.
    Cheat,
}

impl SfxId {
    /// Every sound of the game.
    pub(super) const ALL: &'static [SfxId] = &[
        SfxId::MenuUp,
        SfxId::MenuDown,
        SfxId::MenuLeft,
        SfxId::MenuRight,
        SfxId::MenuSelect,
        SfxId::MenuBack,
        SfxId::MenuType,
        SfxId::MenuBackspace,
        SfxId::Cheat,
    ];

    /// The sound of the `fstyle` bank.
    ///
    /// The bank holds every sound twice, once for the left and once for the
    /// right speaker; the `R` one of the pair is played.
    pub(super) fn fstyle_entry(self) -> usize {
        match self {
            SfxId::MenuUp => 1,
            SfxId::MenuDown => 3,
            SfxId::MenuLeft => 5,
            SfxId::MenuRight => 7,
            SfxId::MenuSelect => 9,
            SfxId::MenuBack => 11,
            SfxId::MenuType => 13,
            SfxId::MenuBackspace => 15,
            SfxId::Cheat => 17,
        }
    }

    /// The name of the sound in the original game.
    pub(super) fn original_name(self) -> &'static str {
        match self {
            SfxId::MenuUp => "SFX_FE_UP_R",
            SfxId::MenuDown => "SFX_FE_DOWN_R",
            SfxId::MenuLeft => "SFX_FE_LEFT_R",
            SfxId::MenuRight => "SFX_FE_RIGHT_R",
            SfxId::MenuSelect => "SFX_FE_RETURN_R",
            SfxId::MenuBack => "SFX_FE_ESCAPE_R",
            SfxId::MenuType => "SFX_FE_TYPE_R",
            SfxId::MenuBackspace => "SFX_FE_BACKSPACE_R",
            SfxId::Cheat => "SFX_FE_CHEAT_R",
        }
    }

    /// The name of the WAV file the sound was extracted to.
    ///
    /// The file is only used when the bank of the original game is not
    /// there; the sound itself comes from the bank.
    pub(super) fn legacy_name(self) -> &'static str {
        match self {
            SfxId::MenuUp => "sfx_menu_up.wav",
            SfxId::MenuDown => "sfx_menu_down.wav",
            SfxId::MenuLeft => "sfx_menu_left.wav",
            SfxId::MenuRight => "sfx_menu_right.wav",
            SfxId::MenuSelect => "sfx_menu_select.wav",
            SfxId::MenuBack => "sfx_menu_back.wav",
            SfxId::MenuType => "sfx_menu_type.wav",
            SfxId::MenuBackspace => "sfx_menu_backspace.wav",
            SfxId::Cheat => "SFX_FE_CHEAT_R.wav",
        }
    }
}

/// A sound that was played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlayedSound {
    /// A sound of the front end (`fstyle`).
    FrontEnd(SfxId),
    /// A sound of a city.
    City {
        /// The bank the sound came from.
        bank: Bank,
        /// The number of the sound in the bank.
        entry: usize,
    },
}

impl PlayedSound {
    /// The name of the sound in the original game.
    pub(super) fn name(&self) -> &'static str {
        match self {
            PlayedSound::FrontEnd(id) => id.original_name(),
            PlayedSound::City { bank, entry } => {
                sound_name(bank.name(), *entry).unwrap_or("SFX_UNKNOWN")
            }
        }
    }

    /// The bank the sound comes from.
    fn bank(&self) -> Bank {
        match self {
            PlayedSound::FrontEnd(_) => Bank::FrontEnd,
            PlayedSound::City { bank, .. } => *bank,
        }
    }

    /// The number of the sound in its bank.
    fn entry(&self) -> usize {
        match self {
            PlayedSound::FrontEnd(id) => id.fstyle_entry(),
            PlayedSound::City { entry, .. } => *entry,
        }
    }
}

/// The state of the sound player.
#[derive(Default)]
struct SfxState {
    /// The install the banks were read from.
    root: Option<PathBuf>,
    /// The banks that were read, by their name.
    banks: HashMap<Bank, SoundBank>,
    /// The banks that were already looked for.
    ///
    /// A bank that is not there is not looked for again and again.
    tried: HashSet<Bank>,
    /// The samples of the sounds that were read, by bank and number.
    samples: HashMap<(Bank, usize), Sample>,
    /// The WAV files of the sounds that were played already.
    files: HashMap<(Bank, usize), PathBuf>,
    /// The sounds that were played, in order.
    ///
    /// The list is short - the sounds of the front end are not played that
    /// often - and it says which sound was played when one of them does not
    /// come out.
    #[allow(dead_code)]
    played: Vec<PlayedSound>,
}

/// The sounds of the game, played from the banks of the original game.
///
/// The banks are read when the first sound of a bank is played.  The
/// sounds are handed to the mixer; when there is no audio device, they
/// are written to WAV files in the temporary folder of the system and
/// played another way.  The files are written once and are removed when
/// the game ends.
pub(super) struct SfxPlayer {
    state: Mutex<SfxState>,
    folder: PathBuf,
}

impl SfxPlayer {
    /// A player without a bank; the banks are read when they are needed.
    pub(super) fn new() -> SfxPlayer {
        let folder = std::env::temp_dir().join(format!("gta2-sfx-{}", std::process::id()));
        SfxPlayer {
            state: Mutex::new(SfxState::default()),
            folder,
        }
    }

    /// The samples of a sound, ready to play; `None` when the bank of
    /// the original game or the sound is not there.
    pub(super) fn sample_of(&self, game_root: &Path, sound: PlayedSound) -> Option<Sample> {
        let mut state = self.state.lock().ok()?;
        state.play(sound);
        sample(&mut state, game_root, sound)
    }

    /// The WAV file of a sound of the front end; it is written when it is
    /// not there yet.
    ///
    /// The file of a sound is written once and is then played again and
    /// again.
    ///
    /// Returns `None` when the bank of the original game is not there, so
    /// that the caller can fall back to the extracted WAV files.
    #[allow(dead_code)]
    pub(super) fn wav_file(&self, game_root: &Path, id: SfxId) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        let sound = PlayedSound::FrontEnd(id);
        state.play(sound);
        self.wav_path_in(&mut state, game_root, sound)
    }

    /// The WAV file of a sound; it is written when it is not there yet.
    ///
    /// Returns `None` when the bank of the original game is not there.
    pub(super) fn wav_path(&self, game_root: &Path, sound: PlayedSound) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        self.wav_path_in(&mut state, game_root, sound)
    }

    /// The WAV file of a sound of a city.
    ///
    /// The number of the sound is its place in the bank of the city; the
    /// name of the sound is looked up in the table of the names.
    ///
    /// Returns `None` when the bank of the city is not there.
    #[allow(dead_code)]
    pub(super) fn city_wav_file(
        &self,
        game_root: &Path,
        bank: Bank,
        entry: usize,
    ) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        let sound = PlayedSound::City { bank, entry };
        state.play(sound);
        self.wav_path_in(&mut state, game_root, sound)
    }

    /// The WAV file of a sound of the world.
    ///
    /// The sound comes from the bank of the city it is asked for.
    #[allow(dead_code)]
    pub(super) fn world_wav_file(
        &self,
        game_root: &Path,
        bank: Bank,
        sound: WorldSfx,
    ) -> Option<PathBuf> {
        self.city_wav_file(game_root, bank, sound.entry())
    }

    /// The WAV file of a sound of a bank; it is written when it is not there
    /// yet.
    fn wav_path_in(
        &self,
        state: &mut SfxState,
        game_root: &Path,
        sound: PlayedSound,
    ) -> Option<PathBuf> {
        let key = (sound.bank(), sound.entry());
        check_root(state, game_root);
        if let Some(cached) = state.files.get(&key) {
            if cached.exists() {
                return Some(cached.clone());
            }
        }
        let sample = sample(state, game_root, sound)?;
        let name = sound.name();
        let path = self
            .folder
            .join(format!("{}_{}_{}.wav", key.0.name(), key.1, name));
        if std::fs::create_dir_all(&self.folder).is_err() {
            return None;
        }
        // The file is written when the sound is resolved for the first time.
        // The folder has the number of the process in its name, so a file of
        // an earlier run of the game cannot be used by mistake.
        if std::fs::write(&path, wav_bytes(&sample)).is_err() {
            return None;
        }
        state.files.insert(key, path.clone());
        Some(path)
    }

    /// The sounds that were played, in order.
    ///
    /// The list helps when a sound does not come out; it is also what the
    /// tests look at.
    #[allow(dead_code)]
    pub(super) fn played(&self) -> Vec<PlayedSound> {
        self.state
            .lock()
            .map(|state| state.played.clone())
            .unwrap_or_default()
    }
}

/// Point the player at `game_root`, throwing away what was read from
/// another install.
fn check_root(state: &mut SfxState, game_root: &Path) {
    if state.root.as_deref() != Some(game_root) {
        // The game points at another install now; the banks and the WAV
        // files of the old one are of no use any more.
        state.root = Some(game_root.to_path_buf());
        state.banks.clear();
        state.tried.clear();
        state.samples.clear();
        state.files.clear();
    }
}

/// The samples of a sound, read from its bank; `None` when the bank or
/// the sound is not there.
fn sample(state: &mut SfxState, game_root: &Path, sound: PlayedSound) -> Option<Sample> {
    let bank = sound.bank();
    let entry = sound.entry();
    let key = (bank, entry);
    check_root(state, game_root);
    if let Some(sample) = state.samples.get(&key) {
        return Some(sample.clone());
    }
    if !state.tried.contains(&bank) {
        state.tried.insert(bank);
        let index = sound_bank_dir(game_root).join(format!("{}.sdt", bank.name()));
        match SoundBank::load(&index) {
            Ok(loaded) => {
                state.banks.insert(bank, loaded);
            }
            Err(e) => eprintln!(
                "gta2: no sounds of the original game ({}): {e}",
                bank.name()
            ),
        }
    }
    let data = state.banks.get(&bank)?;
    if entry >= data.len() {
        eprintln!(
            "gta2: the bank {} has {} sounds, but the sound {} is needed",
            bank.name(),
            data.len(),
            sound.name()
        );
        return None;
    }
    let name = sound.name();
    let sample = match data.sample(entry) {
        Ok(sample) => sample,
        Err(e) => {
            eprintln!("gta2: the sound {name} is broken: {e}");
            return None;
        }
    };
    state.samples.insert(key, sample.clone());
    Some(sample)
}

impl SfxState {
    /// Remember that a sound was played.
    fn play(&mut self, sound: PlayedSound) {
        self.played.push(sound);
        // Only the last sounds are kept; the list is a help when a sound
        // does not come out.
        if self.played.len() > 32 {
            self.played.remove(0);
        }
    }
}

impl Drop for SfxPlayer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The records of a small index file.
    fn sdt_bytes(entries: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut data = Vec::new();
        for (offset, size, rate) in entries {
            data.extend_from_slice(&offset.to_le_bytes());
            data.extend_from_slice(&size.to_le_bytes());
            data.extend_from_slice(&rate.to_le_bytes());
            data.extend_from_slice(&0u32.to_le_bytes()); // random displacement
            data.extend_from_slice(&0u32.to_le_bytes()); // loop start
            data.extend_from_slice(&LOOP_END_SENTINEL.to_le_bytes());
        }
        data
    }

    /// The records of an index file are read the way the original game
    /// writes them.
    #[test]
    fn the_records_of_an_index_file_are_read() {
        let data = sdt_bytes(&[(0, 100, 22050), (100, 200, 5500)]);
        let entries = parse_sdt(&data).expect("the index file is read");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].offset, 0);
        assert_eq!(entries[0].size, 100);
        assert_eq!(entries[0].sample_rate, 22050);
        assert_eq!(entries[0].loop_end, LOOP_END_SENTINEL);
        assert!(!entries[0].has_loop());
        assert_eq!(entries[1].offset, 100);
        assert_eq!(entries[1].size, 200);
        assert_eq!(entries[1].sample_rate, 5500);
    }

    /// The records of the index file are the records of the engine
    /// (`cSampleManager::SdtEntry`): the fourth field is the distance the
    /// start of the sound is moved by at random and the fifth field is the
    /// start of the loop of the sound.
    #[test]
    fn the_fields_of_a_record_are_the_ones_of_the_engine() {
        let mut data = Vec::new();
        for field in [0u32, 100, 22050, 700, 5378, LOOP_END_SENTINEL] {
            data.extend_from_slice(&field.to_le_bytes());
        }
        let entries = parse_sdt(&data).expect("the index file is read");
        let entry = entries[0];
        assert_eq!(entry.offset, 0);
        assert_eq!(entry.size, 100);
        assert_eq!(entry.sample_rate, 22050);
        assert_eq!(entry.random_displacement, 700);
        assert_eq!(entry.loop_start, 5378);
        assert_eq!(entry.loop_end, LOOP_END_SENTINEL);
        assert!(entry.has_loop());
    }

    /// An index file that is not a whole number of records is refused.
    #[test]
    fn a_broken_index_file_is_refused() {
        assert!(parse_sdt(&[]).is_err(), "an empty index file");
        assert!(parse_sdt(&[0u8; 23]).is_err(), "a partial record");
        assert!(parse_sdt(&[0u8; 25]).is_err(), "a partial record");
    }

    /// A sound of a bank is decoded to the samples of the data file.
    #[test]
    fn the_samples_of_a_sound_are_decoded() {
        let data = sdt_bytes(&[(0, 4, 22050)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![0x00, 0x01, 0xff, 0xff],
        };
        let sample = bank.sample(0).expect("the sound is decoded");
        assert_eq!(sample.sample_rate, 22050);
        assert_eq!(sample.pcm, vec![256, -1]);
    }

    /// The 8 bit samples of the cop radio are widened to 16 bit.
    #[test]
    fn the_eight_bit_samples_are_widened() {
        let data = sdt_bytes(&[(0, 3, 5500)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![128, 129, 127],
        };
        let sample = bank.sample(0).expect("the sound is decoded");
        assert_eq!(sample.pcm, vec![0, 256, -256]);
    }

    /// A sound that lies outside of the data file is refused.
    #[test]
    fn a_sound_outside_of_the_data_file_is_refused() {
        let data = sdt_bytes(&[(0, 4, 22050), (100, 4, 22050)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![0u8; 8],
        };
        assert!(bank.sample(1).is_err(), "the sound is outside of the data");
        assert!(bank.sample(2).is_err(), "the bank has no such sound");
    }

    /// Every sound of the front end has its own record of the bank.
    #[test]
    fn every_sound_has_a_record_of_its_own() {
        let mut entries = Vec::new();
        for sound in SfxId::ALL {
            assert!(
                !entries.contains(&sound.fstyle_entry()),
                "{sound:?} uses the record of another sound"
            );
            entries.push(sound.fstyle_entry());
        }
        // The bank holds the sounds in pairs, one for the left and one for
        // the right speaker; the `R` one of the pair is played.
        for sound in SfxId::ALL {
            assert_eq!(
                sound.fstyle_entry() % 2,
                1,
                "{sound:?} does not use the right channel of its pair"
            );
        }
    }

    /// The name of a sound of the original game tells which one it is.
    #[test]
    fn the_names_of_the_sounds_are_the_ones_of_the_original_game() {
        assert_eq!(SfxId::MenuUp.original_name(), "SFX_FE_UP_R");
        assert_eq!(SfxId::MenuDown.original_name(), "SFX_FE_DOWN_R");
        assert_eq!(SfxId::MenuLeft.original_name(), "SFX_FE_LEFT_R");
        assert_eq!(SfxId::MenuRight.original_name(), "SFX_FE_RIGHT_R");
        assert_eq!(SfxId::MenuSelect.original_name(), "SFX_FE_RETURN_R");
        assert_eq!(SfxId::MenuBack.original_name(), "SFX_FE_ESCAPE_R");
        assert_eq!(SfxId::MenuType.original_name(), "SFX_FE_TYPE_R");
        assert_eq!(SfxId::MenuBackspace.original_name(), "SFX_FE_BACKSPACE_R");
        assert_eq!(SfxId::Cheat.original_name(), "SFX_FE_CHEAT_R");
    }

    /// Every sound of the front end has its own name of the original game
    /// and its own name of the extracted WAV file.
    #[test]
    fn every_sound_has_a_name_of_its_own() {
        let mut originals = Vec::new();
        let mut legacy = Vec::new();
        for sound in SfxId::ALL {
            assert!(
                !originals.contains(&sound.original_name()),
                "{sound:?} uses the name of another sound"
            );
            originals.push(sound.original_name());
            assert!(
                !legacy.contains(&sound.legacy_name()),
                "{sound:?} uses the file name of another sound"
            );
            legacy.push(sound.legacy_name());
        }
    }

    /// The banks of the cities are found by their names.
    #[test]
    fn the_banks_of_the_cities_are_found_by_their_names() {
        assert_eq!(Bank::from_name("fstyle"), Some(Bank::FrontEnd));
        assert_eq!(Bank::from_name("wil"), Some(Bank::Downtown));
        assert_eq!(Bank::from_name("ste"), Some(Bank::Residential));
        assert_eq!(Bank::from_name("bil"), Some(Bank::Industrial));
        assert_eq!(Bank::from_name("mystery"), None);
        for bank in [
            Bank::FrontEnd,
            Bank::Downtown,
            Bank::Residential,
            Bank::Industrial,
        ] {
            assert_eq!(Bank::from_name(bank.name()), Some(bank));
        }
        // The three cities have a bank of their own.
        assert_eq!(Bank::CITIES.len(), 3);
        assert!(!Bank::CITIES.contains(&Bank::FrontEnd));
    }

    /// The sounds of the front end have the names of the original game in
    /// the table of the names.
    #[test]
    fn the_sounds_of_the_front_end_are_in_the_table_of_the_names() {
        for sound in SfxId::ALL {
            assert_eq!(
                sound_name(Bank::FrontEnd.name(), sound.fstyle_entry()),
                Some(sound.original_name()),
                "{} does not have the name of the original game",
                sound.original_name()
            );
        }
    }

    /// Every sound of the world has its own record in the bank.
    #[test]
    fn every_sound_of_the_world_has_a_record_of_its_own() {
        let mut entries = Vec::new();
        for sound in WorldSfx::ALL {
            assert!(
                !entries.contains(&sound.entry()),
                "{sound:?} uses the record of another sound"
            );
            entries.push(sound.entry());
        }
    }

    /// The sounds of the world have the names of the original game.
    ///
    /// The names are the ones of the table of the names of the developer, so
    /// this says that the records of the catalogue are the right ones.
    #[test]
    fn the_sounds_of_the_world_have_the_names_of_the_original_game() {
        let expected: &[(WorldSfx, &str)] = &[
            (WorldSfx::PistolShot, "SFX_PISTOL_SHOT"),
            (WorldSfx::MachineGun, "SFX_MACHINE_GUN"),
            (WorldSfx::SilencedMachineGun, "SFX_SILENCED_MGUN"),
            (WorldSfx::Shotgun, "SFX_SHOTGUN"),
            (WorldSfx::RocketLauncher, "SFX_ROCKET_LAUNCHER"),
            (WorldSfx::FlameThrower, "SFX_FLAME_THROWER"),
            (WorldSfx::WaterCannon, "SFX_WATER_CANNON"),
            (WorldSfx::Electrocuted, "SFX_ELECTROCUTED"),
            (WorldSfx::Tazer, "SFX_TAZER"),
            (WorldSfx::ArmBomb, "SFX_ARM_BOMB"),
            (WorldSfx::ShopMine, "SFX_CAR_SHOP_MINE"),
            (WorldSfx::ShopOil, "SFX_CAR_SHOP_OIL"),
            (WorldSfx::ShopMachineGun, "SFX_CAR_SHOP_MACHINE_GUN"),
            (WorldSfx::ShopBomb, "SFX_CAR_SHOP_BOMB"),
            (WorldSfx::ShopPlates, "SFX_CAR_SHOP_PLATES"),
            (WorldSfx::ShopRespray, "SFX_CAR_SHOP_RESPRAY"),
            (WorldSfx::RocketLaunchFail, "SFX_ROCKET_LAUNCH_FAIL"),
            (WorldSfx::SmallExplosion, "SFX_SML_EXPLOSION"),
            (WorldSfx::MediumExplosion, "SFX_MED_EXPLOSION"),
            (WorldSfx::LargeExplosion, "SFX_LRG_EXPLOSION"),
            (
                WorldSfx::FootstepMetalSolid(1),
                "SFX_FOOTSTEP_METAL_SOLID_1",
            ),
            (
                WorldSfx::FootstepMetalSolid(4),
                "SFX_FOOTSTEP_METAL_SOLID_4",
            ),
            (WorldSfx::FootstepConcrete(1), "SFX_FOOTSTEP_CONCRETE_1"),
            (WorldSfx::FootstepConcrete(4), "SFX_FOOTSTEP_CONCRETE_4"),
            (
                WorldSfx::FootstepGravelGrass(1),
                "SFX_FOOTSTEP_GRAVEL_GRASS_1",
            ),
            (
                WorldSfx::FootstepGravelGrass(4),
                "SFX_FOOTSTEP_GRAVEL_GRASS_4",
            ),
            (WorldSfx::FootstepWood(1), "SFX_FOOTSTEP_WOOD_1"),
            (WorldSfx::FootstepWood(4), "SFX_FOOTSTEP_WOOD_4"),
            (WorldSfx::FallingDeath, "SFX_FALLING_DEATH"),
            (WorldSfx::DeathScream, "SFX_SPEECH_DEATH_SCREAM"),
            (WorldSfx::PedBurning, "SFX_PED_BURNING"),
            (WorldSfx::CarBurning, "SFX_CAR_BURNING"),
            (WorldSfx::BulletPed, "SFX_BULLET_PED"),
            (WorldSfx::BulletCar(1), "SFX_BULLET_CAR_1"),
            (WorldSfx::BulletCar(3), "SFX_BULLET_CAR_3"),
            (WorldSfx::BulletWall(1), "SFX_BULLET_WALL_1"),
            (WorldSfx::BulletWall(3), "SFX_BULLET_WALL_3"),
            (WorldSfx::PunchHit, "SFX_PUNCH_HIT"),
            (WorldSfx::EngineSaloon, "SFX_STANDARD_SALOON_ENGINE"),
            (WorldSfx::EngineCompact, "SFX_COMPACT_ENGINE"),
            (WorldSfx::EngineSportsSaloon, "SFX_SPORTS_SALOON_ENGINE"),
            (WorldSfx::EngineSupercar, "SFX_SUPERCAR_ENGINE"),
            (WorldSfx::EngineVan, "SFX_VAN_ENGINE"),
            (WorldSfx::EngineTruck, "SFX_TRUCK_ENGINE"),
            (WorldSfx::EngineModelCar, "SFX_MODEL_CAR_ENGINE"),
            (WorldSfx::CarAlarm(1), "SFX_CAR_ALARM_1"),
            (WorldSfx::CarAlarm(2), "SFX_CAR_ALARM_2"),
            (WorldSfx::PoliceSirenNormal, "SFX_POLICE_SIREN_NORMAL"),
            (WorldSfx::PoliceSirenFast, "SFX_POLICE_SIREN_FAST"),
            (WorldSfx::StandardHorn, "SFX_STANDARD_HORN"),
            (WorldSfx::WeedyHorn, "SFX_WEEDY_HORN"),
            (WorldSfx::MeatyHorn, "SFX_MEATY_HORN"),
            (WorldSfx::TruckHorn, "SFX_TRUCK_HORN"),
            (WorldSfx::TrainHorn, "SFX_TRAIN_HORN"),
            (WorldSfx::CarDamage, "SFX_CAR_DAMAGE_1"),
            (WorldSfx::SkiddingRoad, "SFX_SKIDDING_ROAD_1"),
            (WorldSfx::ReverseBeep, "SFX_REVERSE_BEEP_1"),
            (WorldSfx::CarDoorOpen, "SFX_CAR_DOOR_OPEN_1"),
            (WorldSfx::CarDoorClose, "SFX_CAR_DOOR_CLOSE_1"),
            (WorldSfx::TruckDoorOpen, "SFX_TRUCK_DOOR_OPEN_1"),
            (WorldSfx::TruckDoorClose, "SFX_TRUCK_DOOR_CLOSE_1"),
            (WorldSfx::AirBrakes, "SFX_AIR_BRAKES"),
            (WorldSfx::CarCrush, "SFX_CAR_CRUSH"),
            (WorldSfx::TankTracks, "SFX_TANK_TRACKS"),
            (WorldSfx::CollisionCarCarSoft, "SFX_COLLISION_CAR_CAR_SOFT"),
            (WorldSfx::CollisionCarCarMedium, "SFX_COLLISION_CAR_CAR_MED"),
            (WorldSfx::CollisionCarCarHard, "SFX_COLLISION_CAR_CAR_HARD"),
            (
                WorldSfx::CollisionCarPedBounce,
                "SFX_COLLISION_CAR_PED_BOUNCE",
            ),
            (
                WorldSfx::CollisionCarPedSquash,
                "SFX_COLLISION_CAR_PED_SQUASH",
            ),
            (WorldSfx::PhoneRing, "SFX_PHONE_RING"),
            (WorldSfx::SlidingDoor, "SFX_SLIDING_DOOR_OPEN_CLOSE_1"),
            (WorldSfx::Splash, "SFX_SPLASH"),
            (WorldSfx::IndustrialMachine, "SFX_INDUSTRIAL_MACH"),
            (WorldSfx::ConveyorBelt, "SFX_CONVEYOR_BELT"),
            (WorldSfx::Fan, "SFX_FAN"),
            (WorldSfx::ElectricHum, "SFX_ELECTRIC_HUM"),
            (WorldSfx::WaterStream, "SFX_WATER_STREAM"),
            (WorldSfx::NearCarNoise, "SFX_NEAR_CAR_NOISE_1"),
            (WorldSfx::StarterMotor(1), "SFX_STARTER_MOTOR_1"),
            (WorldSfx::StarterMotor(2), "SFX_STARTER_MOTOR_2"),
            (WorldSfx::IceCreamVanTune, "SFX_ICE_CREAM_VAN_TUNE_1"),
            (WorldSfx::Burp, "SFX_BURP"),
            (WorldSfx::Fart, "SFX_FART"),
        ];
        for (sound, name) in expected {
            assert_eq!(
                sound.name(),
                *name,
                "{sound:?} does not have the name of the original game"
            );
            assert_eq!(
                sound_name(Bank::Downtown.name(), sound.entry()),
                Some(*name),
                "{sound:?} is not the record of {name}"
            );
        }
        // Every sound of the catalogue has a name in the table of the names.
        for sound in WorldSfx::ALL {
            assert_ne!(sound.name(), "SFX_UNKNOWN", "{sound:?} has no name");
        }
    }

    /// The WAV file of a sound has the header the original game expects.
    #[test]
    fn the_wav_file_of_a_sound_has_a_header() {
        let sample = Sample {
            pcm: vec![0, 256, -256],
            sample_rate: 22050,
            loop_start: None,
            loop_end: None,
        };
        let wav = wav_bytes(&sample);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[20..22], &1u16.to_le_bytes(), "PCM");
        assert_eq!(&wav[22..24], &1u16.to_le_bytes(), "mono");
        assert_eq!(&wav[24..28], &22050u32.to_le_bytes());
        assert_eq!(&wav[28..32], &44100u32.to_le_bytes(), "bytes per second");
        assert_eq!(&wav[32..34], &2u16.to_le_bytes(), "bytes per frame");
        assert_eq!(&wav[34..36], &16u16.to_le_bytes(), "bits per sample");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[40..44], &6u32.to_le_bytes());
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(&wav[44..46], &0i16.to_le_bytes());
        assert_eq!(&wav[46..48], &256i16.to_le_bytes());
        assert_eq!(&wav[48..50], &(-256i16).to_le_bytes());
    }

    /// The bank of the original game is read from the install.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn the_bank_of_the_original_game_is_read() {
        let root = crate::game::tests::game_root();
        let index = sound_bank_dir(&root).join(format!("{}.sdt", Bank::FrontEnd.name()));
        let bank = SoundBank::load(&index).expect("the bank of the front end is read");
        assert_eq!(bank.len(), 18, "the bank holds nine sounds in pairs");
        for sound in SfxId::ALL {
            let sample = bank
                .sample(sound.fstyle_entry())
                .unwrap_or_else(|e| panic!("the sound {} is broken: {e}", sound.original_name()));
            assert_eq!(sample.sample_rate, 22050);
            assert!(
                !sample.pcm.is_empty(),
                "{} has no samples",
                sound.original_name()
            );
        }
    }

    /// The loop points of a sound are the loop points of the engine.
    ///
    /// The loop start of 0 is the beginning of the sound and the loop end of
    /// `-1` is its end, so a sound without loop points of its own loops over
    /// its whole length.
    #[test]
    fn the_loop_points_of_a_sound_are_read() {
        let mut data = Vec::new();
        for field in [0u32, 400, 22050, 0, 100, LOOP_END_SENTINEL] {
            data.extend_from_slice(&field.to_le_bytes());
        }
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![0u8; 400],
        };
        let sample = bank.sample(0).expect("the sound is decoded");
        // The loop start of 100 bytes is the 50th sample of the sound.
        assert_eq!(sample.loop_start, Some(50));
        assert_eq!(sample.loop_end, None, "the loop reaches to the end");
        // A sound without loop points of its own loops over its whole length.
        let data = sdt_bytes(&[(0, 4, 22050)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![0u8; 4],
        };
        let sample = bank.sample(0).expect("the sound is decoded");
        assert_eq!(sample.loop_start, None);
        assert_eq!(sample.loop_end, None);
    }

    /// The sound of the bank is the sound that was extracted to a WAV file.
    ///
    /// The extracted files are not part of the original game, so the test
    /// only says something when they are there.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn the_sound_of_the_bank_is_the_extracted_sound() {
        let root = crate::game::tests::game_root();
        let player = SfxPlayer::new();
        for sound in SfxId::ALL {
            let extracted = sfx_dir(&root).join(sound.legacy_name());
            if !extracted.exists() {
                continue;
            }
            let path = player
                .wav_file(&root, *sound)
                .unwrap_or_else(|| panic!("{} is read from the bank", sound.original_name()));
            let from_bank = std::fs::read(&path).expect("the sound of the bank is read");
            let from_file = std::fs::read(&extracted).expect("the extracted sound is read");
            assert_eq!(
                from_bank,
                from_file,
                "{} is not the sound that was extracted",
                sound.original_name()
            );
        }
    }

    /// The banks of the cities are read from the install.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn the_banks_of_the_cities_are_read() {
        let root = crate::game::tests::game_root();
        for bank in Bank::CITIES {
            let index = sound_bank_dir(&root).join(format!("{}.sdt", bank.name()));
            let data = SoundBank::load(&index)
                .unwrap_or_else(|e| panic!("the bank {} is read: {e}", bank.name()));
            assert_eq!(data.len(), 320, "the bank {} holds 320 sounds", bank.name());
            // Every sound of the catalogue is in the bank and has samples.
            for sound in WorldSfx::ALL {
                let sample = data
                    .sample(sound.entry())
                    .unwrap_or_else(|e| panic!("the sound {} is broken: {e}", sound.name()));
                assert!(!sample.pcm.is_empty(), "{} has no samples", sound.name());
                assert!(
                    sample.sample_rate > 0,
                    "{} has no sample rate",
                    sound.name()
                );
            }
        }
    }

    /// A sound of a city is written to a WAV file of its own.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn a_sound_of_a_city_is_written_to_a_wav_file() {
        let root = crate::game::tests::game_root();
        let player = SfxPlayer::new();
        let path = player
            .world_wav_file(&root, Bank::Downtown, WorldSfx::PistolShot)
            .expect("the sound of the pistol is read from the bank");
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("wil_311_SFX_PISTOL_SHOT"),
            "the file of the sound is named after it: {}",
            path.display()
        );
        let wav = std::fs::read(&path).expect("the sound is read");
        assert_eq!(&wav[0..4], b"RIFF", "the file is a WAV file");
        assert!(wav.len() > 44, "the file has samples");
        // The sound is remembered, so the tests can see what was played.
        assert_eq!(
            player.played(),
            vec![PlayedSound::City {
                bank: Bank::Downtown,
                entry: WorldSfx::PistolShot.entry(),
            }]
        );
    }

    /// The sound of the steps follows the surface group.
    #[test]
    fn the_sound_of_the_steps_follows_the_surface() {
        // A tile in no list counts as group 1; concrete on 1 and 3.
        assert_eq!(
            footstep_sound(0, 1),
            Some(WorldSfx::FootstepConcrete(1)),
            "a tile in no group"
        );
        assert_eq!(footstep_sound(1, 4), Some(WorldSfx::FootstepConcrete(4)));
        assert_eq!(footstep_sound(3, 2), Some(WorldSfx::FootstepConcrete(2)));
        // Grass, dirt, gravel on 2 and 10.
        assert_eq!(footstep_sound(2, 1), Some(WorldSfx::FootstepGravelGrass(1)));
        assert_eq!(
            footstep_sound(10, 3),
            Some(WorldSfx::FootstepGravelGrass(3))
        );
        // Metal on 5, 6, 8, 9.
        assert_eq!(footstep_sound(5, 1), Some(WorldSfx::FootstepMetalSolid(1)));
        assert_eq!(footstep_sound(6, 1), Some(WorldSfx::FootstepMetalSolid(1)));
        assert_eq!(
            footstep_sound(8, 1),
            Some(WorldSfx::FootstepMetalSolid(1)),
            "metal"
        );
        assert_eq!(
            footstep_sound(9, 1),
            Some(WorldSfx::FootstepMetalSolid(1)),
            "metal walls"
        );
        // Wood on 7.
        assert_eq!(footstep_sound(7, 4), Some(WorldSfx::FootstepWood(4)));
        // The water has no sound of the steps; no other groups.
        assert_eq!(footstep_sound(4, 1), None, "water");
        assert_eq!(footstep_sound(11, 1), None);
        // The variant picks one of the four sounds of a step.
        assert_eq!(footstep_sound(1, 0), Some(WorldSfx::FootstepConcrete(1)));
        assert_eq!(footstep_sound(1, 5), Some(WorldSfx::FootstepConcrete(4)));
    }

    /// The weapons make their sounds when they are fired.
    #[test]
    fn the_weapons_make_their_sounds() {
        use crate::weapons::WeaponType as Weapon;
        assert_eq!(weapon_sound(Weapon::Pistol), Some(WorldSfx::PistolShot));
        assert_eq!(weapon_sound(Weapon::DualPistol), Some(WorldSfx::PistolShot));
        assert_eq!(weapon_sound(Weapon::Smg), Some(WorldSfx::MachineGun));
        assert_eq!(
            weapon_sound(Weapon::SilencedSmg),
            Some(WorldSfx::SilencedMachineGun)
        );
        assert_eq!(weapon_sound(Weapon::Shotgun), Some(WorldSfx::Shotgun));
        assert_eq!(weapon_sound(Weapon::Rocket), Some(WorldSfx::RocketLauncher));
        assert_eq!(
            weapon_sound(Weapon::Flamethrower),
            Some(WorldSfx::FlameThrower)
        );
        assert_eq!(weapon_sound(Weapon::ElectroGun), Some(WorldSfx::Tazer));
        assert_eq!(weapon_sound(Weapon::Grenade), None, "no sound mapped");
        assert_eq!(weapon_sound(Weapon::Molotov), None, "no sound mapped");
        assert_eq!(weapon_sound(Weapon::CarBomb), Some(WorldSfx::ArmBomb));
        assert_eq!(
            weapon_sound(Weapon::CarSmg),
            Some(WorldSfx::MachineGun),
            "the car machine gun sounds like the machine gun"
        );
    }
}
