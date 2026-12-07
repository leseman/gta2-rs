//! The sound bank of the original game.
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
//! 4. the loop start (bytes from the beginning of the sound, 0 = none),
//! 5. the loop end (bytes, 0 = the end of the sound),
//! 6. always `0xffffffff`.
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
//! The bank is read into the memory and the sounds are written to WAV files
//! in the temporary folder of the system, one file per sound; the files are
//! written once and then played again and again.  The playback itself is in
//! [`crate::game::audio`].

use super::*;
use std::sync::Mutex;

/// The size of one record of the index file.
const SDT_RECORD_SIZE: usize = 24;

/// The value the sixth field of every record of the banks of GTA2 has.
const TRAILING_SENTINEL: u32 = 0xFFFF_FFFF;

/// The sample rate of the 8 bit unsigned samples of GTA2 (the cop radio).
const U8_SAMPLE_RATE: u32 = 5500;

/// The name of the bank with the sounds of the front end.
pub(super) const FSTYLE_BANK: &str = "fstyle";

/// One record of the index file of a bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SampleEntry {
    /// The offset of the sound in the data file (bytes).
    pub(super) offset: u32,
    /// The length of the sound (bytes).
    pub(super) size: u32,
    /// The sample rate of the sound (Hz).
    pub(super) sample_rate: u32,
    /// The loop start of the sound (bytes from its beginning, 0 = none).
    pub(super) loop_start: u32,
    /// The loop end of the sound (bytes, 0 = the end of the sound).
    pub(super) loop_end: u32,
    /// The sixth field of the record; `0xffffffff` in the banks of GTA2.
    pub(super) trailing: u32,
}

impl SampleEntry {
    /// Whether the sound is a looped one.
    ///
    /// The sounds of the city are looped; the rebuild does not play them
    /// yet, so the loop points are only read for now.
    #[allow(dead_code)]
    pub(super) fn has_loop(&self) -> bool {
        self.loop_start != 0 || self.loop_end != 0
    }
}

/// The samples of one sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    /// The samples as signed 16 bit little endian PCM.
    pub(super) pcm: Vec<i16>,
    /// The sample rate (Hz).
    pub(super) sample_rate: u32,
}

/// A sound bank of the original game: the index file and the samples.
#[derive(Clone, Debug)]
pub(super) struct SoundBank {
    /// The records of the index file.
    pub(super) entries: Vec<SampleEntry>,
    /// The samples of the data file.
    raw: Vec<u8>,
}

impl SoundBank {
    /// Read a bank: the index file and the data file next to it.
    ///
    /// The data file has the name of the index file with the extension
    /// `raw`, so `fstyle.sdt` is read together with `fstyle.raw`.
    pub(super) fn load(index_path: &Path) -> Result<SoundBank, String> {
        let index = std::fs::read(index_path)
            .map_err(|e| format!("cannot read {}: {e}", index_path.display()))?;
        let entries = parse_sdt(&index)?;
        // The sixth field of every record of the banks of the original game
        // is `0xffffffff`; a file without it is not one of them.
        if entries.is_empty() || entries.iter().any(|e| e.trailing != TRAILING_SENTINEL) {
            return Err(format!(
                "{} is not a sound bank of the original game",
                index_path.display()
            ));
        }
        let data_path = index_path.with_extension("raw");
        let raw = std::fs::read(&data_path)
            .map_err(|e| format!("cannot read {}: {e}", data_path.display()))?;
        Ok(SoundBank { entries, raw })
    }

    /// The number of sounds in the bank.
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The samples of a sound, decoded.
    ///
    /// The 8 bit unsigned samples (the cop radio) are widened to 16 bit, so
    /// every sound of a bank comes out the same way.
    pub(super) fn sample(&self, index: usize) -> Result<Sample, String> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| format!("the bank has no sound {index}"))?;
        let start = entry.offset as usize;
        let end = start
            .checked_add(entry.size as usize)
            .ok_or_else(|| format!("the sound {index} is too big"))?;
        if end > self.raw.len() {
            return Err(format!(
                "the sound {index} lies outside of the data file ({}..{end} of {})",
                start,
                self.raw.len()
            ));
        }
        let bytes = &self.raw[start..end];
        let pcm = if entry.sample_rate == U8_SAMPLE_RATE {
            // Unsigned 8 bit PCM, silence at 128.
            bytes.iter().map(|&b| ((b as i16) - 128) << 8).collect()
        } else {
            if bytes.len() % 2 != 0 {
                return Err(format!("the sound {index} has an odd length"));
            }
            bytes
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect()
        };
        Ok(Sample {
            pcm,
            sample_rate: entry.sample_rate,
        })
    }
}

/// Read the records of an index file.
///
/// The file has to be a non-empty multiple of 24 bytes; every record is six
/// little endian 32 bit numbers.
pub(super) fn parse_sdt(data: &[u8]) -> Result<Vec<SampleEntry>, String> {
    if data.is_empty() {
        return Err("the sound index is empty".to_string());
    }
    if data.len() % SDT_RECORD_SIZE != 0 {
        return Err(format!(
            "the sound index has {} bytes, which is not a multiple of {SDT_RECORD_SIZE}",
            data.len()
        ));
    }
    let mut entries = Vec::with_capacity(data.len() / SDT_RECORD_SIZE);
    for record in data.chunks_exact(SDT_RECORD_SIZE) {
        let field = |n: usize| u32::from_le_bytes(record[n * 4..n * 4 + 4].try_into().unwrap());
        entries.push(SampleEntry {
            offset: field(0),
            size: field(1),
            sample_rate: field(2),
            loop_start: field(3),
            loop_end: field(4),
            trailing: field(5),
        });
    }
    Ok(entries)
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

/// The state of the sound player.
#[derive(Default)]
struct SfxState {
    /// The install the bank was read from.
    root: Option<PathBuf>,
    /// The bank of the front end.
    bank: Option<SoundBank>,
    /// Whether the bank was already looked for.
    tried: bool,
    /// The WAV files of the sounds that were played already.
    files: HashMap<SfxId, PathBuf>,
    /// The sounds that were played, in order.
    ///
    /// The list is short - the sounds of the front end are not played that
    /// often - and it says which sound was played when one of them does not
    /// come out.
    #[allow(dead_code)]
    played: Vec<SfxId>,
}

/// The sounds of the game, played from the bank of the original game.
///
/// The bank is read when the first sound is played and the sounds are
/// written to WAV files in the temporary folder of the system; the files are
/// written once and then played again and again.
pub(super) struct SfxPlayer {
    state: Mutex<SfxState>,
    folder: PathBuf,
}

impl SfxPlayer {
    /// A player without a bank; the bank is read when it is needed.
    pub(super) fn new() -> SfxPlayer {
        let folder = std::env::temp_dir().join(format!("gta2-sfx-{}", std::process::id()));
        SfxPlayer {
            state: Mutex::new(SfxState::default()),
            folder,
        }
    }

    /// The WAV file of a sound; it is written when it is not there yet.
    ///
    /// The file of a sound is written once and is then played again and
    /// again.
    ///
    /// Returns `None` when the bank of the original game is not there, so
    /// that the caller can fall back to the extracted WAV files.
    pub(super) fn wav_file(&self, game_root: &Path, id: SfxId) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        state.played.push(id);
        // Only the last sounds are kept; the list is a help when a sound
        // does not come out.
        if state.played.len() > 32 {
            state.played.remove(0);
        }
        if state.root.as_deref() != Some(game_root) {
            // The game points at another install now; the bank and the WAV
            // files of the old one are of no use any more.
            state.root = Some(game_root.to_path_buf());
            state.bank = None;
            state.tried = false;
            state.files.clear();
        }
        if !state.tried {
            state.tried = true;
            let index = sound_bank_dir(game_root).join(format!("{FSTYLE_BANK}.sdt"));
            match SoundBank::load(&index) {
                Ok(bank) => state.bank = Some(bank),
                Err(e) => eprintln!("gta2: no sounds of the original game: {e}"),
            }
        }
        let bank = state.bank.as_ref()?;
        let entry = id.fstyle_entry();
        if entry >= bank.len() {
            eprintln!(
                "gta2: the bank of the front end has {} sounds, but {} needs the sound {}",
                bank.len(),
                id.original_name(),
                entry
            );
            return None;
        }
        let path = self.folder.join(format!("{}.wav", id.original_name()));
        if let Some(cached) = state.files.get(&id) {
            if cached.exists() {
                return Some(cached.clone());
            }
        }
        let sample = bank
            .sample(entry)
            .map_err(|e| eprintln!("gta2: the sound {} is broken: {e}", id.original_name()))
            .ok()?;
        if std::fs::create_dir_all(&self.folder).is_err() {
            return None;
        }
        // The file is written every time the sound is resolved, so a file
        // of an earlier run of the game (the folder has the number of the
        // process in its name) cannot be used by mistake.
        if std::fs::write(&path, wav_bytes(&sample)).is_err() {
            return None;
        }
        state.files.insert(id, path.clone());
        Some(path)
    }

    /// The sounds that were played, in order.
    ///
    /// The list helps when a sound does not come out; it is also what the
    /// tests look at.
    #[allow(dead_code)]
    pub(super) fn played(&self) -> Vec<SfxId> {
        self.state
            .lock()
            .map(|state| state.played.clone())
            .unwrap_or_default()
    }
}

impl Drop for SfxPlayer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A WAV file with the samples of a sound.
///
/// The file is a mono 16 bit PCM file, which is what the sounds of the
/// banks of GTA2 are.
pub(super) fn wav_bytes(sample: &Sample) -> Vec<u8> {
    let data_len = sample.pcm.len() * 2;
    let mut wav = Vec::with_capacity(44 + data_len);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample.sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample.sample_rate * 2).to_le_bytes()); // bytes per second
    wav.extend_from_slice(&2u16.to_le_bytes()); // bytes per frame
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_len as u32).to_le_bytes());
    for value in &sample.pcm {
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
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
            data.extend_from_slice(&0u32.to_le_bytes()); // loop start
            data.extend_from_slice(&0u32.to_le_bytes()); // loop end
            data.extend_from_slice(&TRAILING_SENTINEL.to_le_bytes());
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
        assert_eq!(entries[0].trailing, TRAILING_SENTINEL);
        assert!(!entries[0].has_loop());
        assert_eq!(entries[1].offset, 100);
        assert_eq!(entries[1].size, 200);
        assert_eq!(entries[1].sample_rate, 5500);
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

    /// The WAV file of a sound has the header the original game expects.
    #[test]
    fn the_wav_file_of_a_sound_has_a_header() {
        let sample = Sample {
            pcm: vec![0, 256, -256],
            sample_rate: 22050,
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
        let index = sound_bank_dir(&root).join(format!("{FSTYLE_BANK}.sdt"));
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
}
