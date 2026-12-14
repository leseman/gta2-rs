//! The sound banks of the original game: the index file and the samples.
//!
//! A bank is the pair of files `<name>.sdt` and `<name>.raw`.  The
//! index file holds one record of 24 bytes per sound, six little endian
//! 32 bit numbers; the data file holds the samples.  See [`super`] for
//! the layout of the sounds.

use std::path::Path;

/// The size of one record of the index file.
const SDT_RECORD_SIZE: usize = 24;

/// The value the sixth field of every record of the banks of GTA2 has.
///
/// The sixth field is the **loop end** of the sound (`mLoopEnd` of the
/// engine's `cSampleManager::SdtEntry`, reG2 `Source/cSampleManager.hpp:6`);
/// it is `-1` in every record of the banks of the original game, which means
/// "the loop reaches to the end of the sound".
pub(in crate::game) const LOOP_END_SENTINEL: u32 = 0xFFFF_FFFF;

/// The sample rate of the 8 bit unsigned samples of GTA2 (the cop radio).
const U8_SAMPLE_RATE: u32 = 5500;

/// One record of the index file of a bank.
///
/// The record is the engine's `cSampleManager::SdtEntry` (reG2
/// `Source/cSampleManager.hpp:6`): the offset of the sound, its length, its
/// rate, the distance its start is moved by at random, the start of its loop
/// and the end of its loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::game) struct SampleEntry {
    /// `mOffset`: the offset of the sound in the data file (bytes).
    pub(in crate::game) offset: u32,
    /// `mSampleLength`: the length of the sound (bytes).
    pub(in crate::game) size: u32,
    /// `mPlayBackRate`: the sample rate of the sound (Hz).
    pub(in crate::game) sample_rate: u32,
    /// `mRandomDisplacement`: how far the start of the sound is moved at
    /// random (bytes).
    pub(in crate::game) random_displacement: u32,
    /// `mLoopStart`: the start of the loop of the sound (bytes from its
    /// beginning, 0 = the beginning of the sound).
    pub(in crate::game) loop_start: u32,
    /// `mLoopEnd`: the end of the loop of the sound (bytes from its
    /// beginning, `0xffffffff` = the end of the sound).
    pub(in crate::game) loop_end: u32,
}

impl SampleEntry {
    /// Whether the loop of the sound does not cover the whole sound.
    ///
    /// The sounds of the city are looped: the engine asks the sample
    /// manager for the loop points of the sound when it plays it in a loop
    /// (`cSampleManager::GetLoopStart`, `GetLoopEnd`).
    #[allow(dead_code)]
    pub(in crate::game) fn has_loop(&self) -> bool {
        self.loop_start != 0
    }
}

/// The samples of one sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::game) struct Sample {
    /// The samples as signed 16 bit little endian PCM.
    pub(in crate::game) pcm: Vec<i16>,
    /// The sample rate (Hz).
    pub(in crate::game) sample_rate: u32,
    /// The start of the loop of the sound, in samples; `None` = the
    /// beginning of the sound.
    pub(in crate::game) loop_start: Option<usize>,
    /// The end of the loop of the sound, in samples; `None` = the end of
    /// the sound.
    pub(in crate::game) loop_end: Option<usize>,
}

/// A sound bank of the original game: the index file and the samples.
#[derive(Clone, Debug)]
pub(in crate::game) struct SoundBank {
    /// The records of the index file.
    pub(in crate::game) entries: Vec<SampleEntry>,
    /// The samples of the data file.
    pub(in crate::game) raw: Vec<u8>,
}

impl SoundBank {
    /// Read a bank: the index file and the data file next to it.
    ///
    /// The data file has the name of the index file with the extension
    /// `raw`, so `fstyle.sdt` is read together with `fstyle.raw`.
    pub(in crate::game) fn load(index_path: &Path) -> Result<SoundBank, String> {
        let index = std::fs::read(index_path)
            .map_err(|e| format!("cannot read {}: {e}", index_path.display()))?;
        let entries = parse_sdt(&index)?;
        // The loop end of every record of the banks of the original game is
        // `-1` ("the loop reaches to the end of the sound"); a file without
        // it is not one of them.
        if entries.is_empty() || entries.iter().any(|e| e.loop_end != LOOP_END_SENTINEL) {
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
    pub(in crate::game) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The samples of a sound, decoded.
    ///
    /// The 8 bit unsigned samples (the cop radio) are widened to 16 bit, so
    /// every sound of a bank comes out the same way.
    ///
    /// The loop points of the sound are the loop points of the engine
    /// (`mLoopStart`, `mLoopEnd`); they are counted in bytes there and in
    /// samples here.
    pub(in crate::game) fn sample(&self, index: usize) -> Result<Sample, String> {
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
        let (pcm, bytes_per_sample) = if entry.sample_rate == U8_SAMPLE_RATE {
            // Unsigned 8 bit PCM, silence at 128.
            (bytes.iter().map(|&b| ((b as i16) - 128) << 8).collect(), 1)
        } else {
            if bytes.len() % 2 != 0 {
                return Err(format!("the sound {index} has an odd length"));
            }
            (
                bytes
                    .chunks_exact(2)
                    .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                    .collect(),
                2,
            )
        };
        // The loop points of the sound, in samples.  The loop start of 0 is
        // the beginning of the sound and the loop end of `-1` is its end.
        let loop_start = match entry.loop_start {
            0 => None,
            bytes => Some((bytes / bytes_per_sample) as usize),
        };
        let loop_end = match entry.loop_end {
            LOOP_END_SENTINEL => None,
            bytes => Some((bytes / bytes_per_sample) as usize),
        };
        Ok(Sample {
            pcm,
            sample_rate: entry.sample_rate,
            loop_start,
            loop_end,
        })
    }
}

/// Read the records of an index file.
///
/// The file has to be a non-empty multiple of 24 bytes; every record is six
/// little endian 32 bit numbers.
pub(in crate::game) fn parse_sdt(data: &[u8]) -> Result<Vec<SampleEntry>, String> {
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
            random_displacement: field(3),
            loop_start: field(4),
            loop_end: field(5),
        });
    }
    Ok(entries)
}

/// A WAV file with the samples of a sound.
///
/// The file is a mono 16 bit PCM file, which is what the sounds of the
/// banks of GTA2 are.
pub(in crate::game) fn wav_bytes(sample: &Sample) -> Vec<u8> {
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
