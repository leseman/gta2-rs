//! The mixer of the sound effects: many sounds at the same time.
//!
//! The sounds of the game are short samples; this mixer plays any number
//! of them at once, through one audio device.  Every sound has a loudness
//! of its own and can be panned to the left or the right; the master
//! volume is applied when the sound is played (the volume of the sound
//! effects of the settings, `sfx_vol`).
//!
//! Music and radio are *not* in this mixer: they have a volume of their
//! own (`cd_vol`, not `sfx_vol`) and are played as they are, in a
//! separate way (see [`super::audio`]).
//!
//! When no audio device can be opened, [`SoundMixer::play_mono`] returns
//! `false`; the caller can fall back to another way of playing, or stay
//! silent.  Nothing panics when there is no sound.

use std::num::NonZero;
use std::sync::Mutex;

use rodio::buffer::SamplesBuffer;

/// The number of channels of a sound: stereo, left and right.
const CHANNELS: u16 = 2;

/// The full amplitude of a sample (the samples are signed 16 bit): 32768.
const FULL_SCALE: f32 = i16::MAX as f32 + 1.0;

/// The sound effects played at the same time.
pub(super) struct SoundMixer {
    /// The device of the mixer; opened when the first sound is played.
    state: Mutex<MixerState>,
}

/// What has become of opening the audio device.
enum MixerState {
    /// No sound has been played yet.
    Closed,
    /// No audio device could be opened; sounds are played another way.
    Failed,
    /// The mixer is playing; the device has to stay alive.
    Open(rodio::MixerDeviceSink),
}

impl SoundMixer {
    /// A mixer without a device yet; the device is opened when the first
    /// sound is played.
    pub(super) fn new() -> SoundMixer {
        SoundMixer {
            state: Mutex::new(MixerState::Closed),
        }
    }

    /// Play a mono sound at `gain` (0..=1 times the full volume; `gain`
    /// can be larger), panned `pan` (-1 = left, 0 = center, 1 = right).
    ///
    /// The samples are signed 16 bit PCM, `sample_rate` the rate of the
    /// sound in Hz.  Returns `true` when the sound was handed to the
    /// mixer, `false` when there is no audio device or nothing to play.
    pub(super) fn play_mono(&self, pcm: &[i16], sample_rate: u32, gain: f32, pan: f32) -> bool {
        if pcm.is_empty() {
            // An empty sound has nothing to play; nothing can come out.
            return true;
        }
        let Some(sample_rate) = NonZero::new(sample_rate) else {
            return false;
        };
        let Some(channels) = NonZero::new(CHANNELS) else {
            return false;
        };
        let (left_gain, right_gain) = pan_gains(gain, pan);
        let mut data = Vec::with_capacity(pcm.len() * usize::from(CHANNELS));
        for &value in pcm {
            let value = value as f32 / FULL_SCALE;
            data.push(value * left_gain);
            data.push(value * right_gain);
        }
        let source = SamplesBuffer::new(channels, sample_rate, data);

        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if matches!(*state, MixerState::Closed) {
            match rodio::DeviceSinkBuilder::open_default_sink() {
                Ok(mut sink) => {
                    sink.log_on_drop(false);
                    *state = MixerState::Open(sink);
                }
                Err(e) => {
                    eprintln!(
                        "gta2: no audio device for the sounds ({e}); playing them another way"
                    );
                    *state = MixerState::Failed;
                }
            }
        }
        let MixerState::Open(sink) = &mut *state else {
            return false;
        };
        sink.mixer().add(source);
        true
    }
}

/// The loudness of the left and the right channel for `gain` and `pan`.
///
/// `pan` -1 plays only left, `pan` 1 only right; in the center both are
/// played at `gain`.  `pan` is clamped to -1..=1, `gain` at 0 from
/// below.
fn pan_gains(gain: f32, pan: f32) -> (f32, f32) {
    let gain = gain.max(0.0);
    let pan = pan.clamp(-1.0, 1.0);
    let left = if pan > 0.0 { 1.0 - pan } else { 1.0 };
    let right = if pan < 0.0 { 1.0 + pan } else { 1.0 };
    (gain * left, gain * right)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pan in the center plays both channels at full volume; at the
    /// ends only one is played; the pan is clamped.
    #[test]
    fn the_pan_moves_the_sound_from_left_to_right() {
        assert_eq!(pan_gains(1.0, 0.0), (1.0, 1.0));
        assert_eq!(pan_gains(1.0, -1.0), (1.0, 0.0));
        assert_eq!(pan_gains(1.0, 1.0), (0.0, 1.0));
        assert_eq!(pan_gains(1.0, -2.0), (1.0, 0.0), "clamped");
        assert_eq!(pan_gains(1.0, 2.0), (0.0, 1.0), "clamped");
        let (left, right) = pan_gains(1.0, 0.5);
        assert_eq!(left, 0.5);
        assert_eq!(right, 1.0);
        assert_eq!(pan_gains(0.5, 0.5), (0.25, 0.5), "times the gain");
        assert_eq!(pan_gains(-1.0, 0.0), (0.0, 0.0), "no negative gain");
    }
}
