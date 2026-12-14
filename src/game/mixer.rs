//! The mixer of the sound effects: many sounds at the same time.
//!
//! The sounds of the game are short samples; this mixer plays any number
//! of them at once, through one audio device.  Every sound has a loudness
//! of its own and can be panned to the left or the right; the master
//! volume is applied when the sound is played (the volume of the sound
//! effects of the settings, `sfx_vol`).
//!
//! A sound that keeps playing - the engine of the car of the player - is a
//! **loop**: it is started once and it plays until it is stopped, while its
//! pitch and its loudness follow the speed of the car
//! ([`LoopVoice`]).
//!
//! Music and radio are *not* in this mixer: they have a volume of their
//! own (`cd_vol`, not `sfx_vol`) and are played as they are, in a
//! separate way (see [`super::audio`]).
//!
//! When no audio device can be opened, [`SoundMixer::play_mono`] returns
//! `false`; the caller can fall back to another way of playing, or stay
//! silent.  Nothing panics when there is no sound.

use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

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
        let data = stereo(pcm, left_gain, right_gain);
        let source = SamplesBuffer::new(channels, sample_rate, data);

        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !Self::open_device(&mut state) {
            return false;
        }
        let MixerState::Open(sink) = &mut *state else {
            return false;
        };
        sink.mixer().add(source);
        true
    }

    /// Start a mono sound that loops between its loop points.
    ///
    /// The sound plays until it is stopped; its pitch and its loudness can
    /// be changed while it plays (see [`LoopVoice`]).  The loop points are
    /// the ones of the sound bank (`mLoopStart`, `mLoopEnd` of the engine's
    /// `cSampleManager::SdtEntry`): `None` means the beginning or the end
    /// of the sound.
    ///
    /// Returns the voice of the sound, or `None` when there is no audio
    /// device or nothing to play.
    pub(super) fn start_loop_mono(
        &self,
        pcm: &[i16],
        sample_rate: u32,
        gain: f32,
        pan: f32,
        loop_start: Option<usize>,
        loop_end: Option<usize>,
    ) -> Option<LoopVoice> {
        if pcm.is_empty() {
            return None;
        }
        let sample_rate = NonZero::new(sample_rate)?;
        let channels = NonZero::new(CHANNELS)?;
        let (left, right) = pan_weights(pan);
        let data = stereo(pcm, left, right);

        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !Self::open_device(&mut state) {
            return None;
        }
        let MixerState::Open(sink) = &mut *state else {
            return None;
        };
        // The source reads the samples at the rate of the device, so the
        // mixer does not have to resample them again.
        let device_rate = sink.config().sample_rate().get();
        let controls = Arc::new(LoopControls::new(gain));
        let source = LoopedSamples::new(
            data,
            channels,
            sample_rate,
            device_rate,
            loop_start,
            loop_end,
            controls.clone(),
        );
        sink.mixer().add(source);
        Some(LoopVoice {
            controls,
            sample_rate: sample_rate.get(),
        })
    }

    /// Open the device of the mixer, if it is not open yet.
    ///
    /// Returns `true` when the mixer has a device to play through.
    fn open_device(state: &mut MixerState) -> bool {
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
        matches!(*state, MixerState::Open(_))
    }
}

/// A sound that keeps playing: the engine of a car.
///
/// The engine of the car of the player is a loop: it starts when the engine
/// of the car starts and it plays until the player leaves the car.  Its
/// pitch and its loudness follow the speed of the car
/// (`sound_obj::HandleCarEngineSound_4157C0`).
pub(super) struct LoopVoice {
    /// The controls of the sound.
    controls: Arc<LoopControls>,
    /// The rate of the samples of the sound (Hz).
    sample_rate: u32,
}

impl LoopVoice {
    /// The rate of the playback of the sound (Hz).
    ///
    /// The engine plays the sound of the engine of a car at a rate that
    /// follows the speed of the car (`sound_obj::
    /// Type_1_6_InitCarEngineOrDamageSound_416260`).  The rate of the
    /// samples of the sound is the rate it is played at when the rate of
    /// the playback is the rate of the samples.
    pub(super) fn set_rate(&self, rate: u32) {
        let speed = rate as f32 / self.sample_rate as f32;
        self.controls.set_speed(speed.clamp(0.01, 4.0));
    }

    /// The loudness of the sound (0..=1).
    pub(super) fn set_gain(&self, gain: f32) {
        self.controls.set_gain(gain.max(0.0));
    }

    /// Stop the sound.
    pub(super) fn stop(&self) {
        self.controls.stop();
    }
}

/// The controls of a sound that loops.
///
/// The sound is read by the thread of the audio device, so the controls are
/// read without a lock.
struct LoopControls {
    /// The pitch of the sound, as a factor of the rate of the samples.
    speed: AtomicU32,
    /// The loudness of the sound (0..=1).
    gain: AtomicU32,
    /// The sound stops when this is set.
    stopped: AtomicBool,
}

impl LoopControls {
    /// The controls of a sound that plays at `gain`.
    fn new(gain: f32) -> LoopControls {
        LoopControls {
            speed: AtomicU32::new(1.0f32.to_bits()),
            gain: AtomicU32::new(gain.max(0.0).to_bits()),
            stopped: AtomicBool::new(false),
        }
    }

    /// The pitch of the sound, as a factor of the rate of the samples.
    fn speed(&self) -> f32 {
        f32::from_bits(self.speed.load(Ordering::Relaxed))
    }

    /// Set the pitch of the sound.
    fn set_speed(&self, speed: f32) {
        self.speed.store(speed.to_bits(), Ordering::Relaxed);
    }

    /// The loudness of the sound.
    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }

    /// Set the loudness of the sound.
    fn set_gain(&self, gain: f32) {
        self.gain.store(gain.to_bits(), Ordering::Relaxed);
    }

    /// Stop the sound.
    fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    /// Whether the sound was stopped.
    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }
}

/// A sound that loops between its loop points.
///
/// The engine plays the sound of the engine of a car in a loop
/// (`cSampleManager::SetChannelLoopPoints`): the part of the sound before
/// the loop start is played once and the loop itself repeats.  The source
/// reads the samples at the rate of the device and resamples them itself,
/// so the pitch of the sound can be changed while it plays.
struct LoopedSamples {
    /// The samples of the sound, the channels of a frame next to each other.
    data: Vec<f32>,
    /// The number of the channels of a frame.
    channels: usize,
    /// The rate of the samples of the sound (Hz).
    sample_rate: u32,
    /// The rate of the device the sound is played on (Hz).
    device_rate: u32,
    /// The frame of the sound the next sample is read from.
    position: f64,
    /// The first frame of the loop of the sound.
    loop_start: f64,
    /// The frame the loop of the sound ends at.
    loop_end: f64,
    /// The channel of the next sample; the channels of a frame follow each
    /// other.
    channel: usize,
    /// The controls of the sound: the pitch, the loudness and the stop.
    controls: Arc<LoopControls>,
}

impl LoopedSamples {
    /// A sound that loops between its loop points.
    ///
    /// The loop points are the frames of the sound; `None` means the
    /// beginning or the end of the sound.
    #[allow(clippy::too_many_arguments)]
    fn new(
        data: Vec<f32>,
        channels: NonZero<u16>,
        sample_rate: NonZero<u32>,
        device_rate: u32,
        loop_start: Option<usize>,
        loop_end: Option<usize>,
        controls: Arc<LoopControls>,
    ) -> LoopedSamples {
        let channels = channels.get() as usize;
        let frames = data.len() / channels;
        // The loop of the sound: the whole sound when it has no loop points
        // of its own.
        let start = loop_start.unwrap_or(0).min(frames.saturating_sub(1));
        let end = loop_end
            .unwrap_or(frames)
            .clamp(start + 1, frames.max(start + 1));
        LoopedSamples {
            data,
            channels,
            sample_rate: sample_rate.get(),
            device_rate,
            // The sound starts at its beginning; the part before the loop
            // plays once, like the loop block of the sound driver of the
            // original game (`AIL_set_sample_loop_block`).
            position: 0.0,
            loop_start: start as f64,
            loop_end: end as f64,
            channel: 0,
            controls,
        }
    }

    /// The sample of a frame of the sound, in one of its channels.
    fn frame_value(&self, frame: usize, channel: usize) -> f32 {
        self.data
            .get(frame * self.channels + channel)
            .copied()
            .unwrap_or(0.0)
    }

    /// The number of the frames of the sound that are read for one frame
    /// that is played.
    ///
    /// The sound is read faster when its pitch is higher, so the pitch of
    /// the sound follows the speed of the car.
    ///
    /// The position is counted in frames of the *source* (the samples of the
    /// bank), while one frame that is played lasts `1 / device_rate` of a
    /// second.  So the source is read at `speed * sample_rate` frames per
    /// second, and the number of the frames of the source that are read for
    /// one frame that is played is `speed * sample_rate / device_rate`.
    ///
    /// The rate of the engine is an absolute rate in Hz
    /// (`sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`) and the
    /// samples of the bank are 22050 Hz, so the pitch of the sound of the
    /// engine is `rate / 22050` times its own pitch.
    fn step(&self) -> f64 {
        let speed = self.controls.speed().max(0.0) as f64;
        speed * self.sample_rate as f64 / self.device_rate as f64
    }
}

impl Iterator for LoopedSamples {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.controls.is_stopped() {
            return None;
        }
        let frame = self.position.floor() as usize;
        let fraction = self.position - frame as f64;
        // The frame after the last one of the loop is the first one of the
        // loop again.
        let next_frame = if frame + 1 >= self.loop_end as usize {
            self.loop_start as usize
        } else {
            frame + 1
        };
        let value = self.frame_value(frame, self.channel);
        let next = self.frame_value(next_frame, self.channel);
        let value = value + (next - value) * fraction as f32;
        self.channel += 1;
        if self.channel >= self.channels {
            self.channel = 0;
            // The frame is played: the next one is read.
            self.position += self.step();
            if self.position >= self.loop_end {
                self.position = self.loop_start;
            }
        }
        Some(value * self.controls.gain())
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, None)
    }
}

impl rodio::Source for LoopedSamples {
    fn current_span_len(&self) -> Option<usize> {
        // The sound never ends on its own.
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        NonZero::new(self.channels as u16).expect("the sound has channels")
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        NonZero::new(self.device_rate).expect("the device has a rate")
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// The samples of a sound as they are played: the channels of every frame
/// next to each other.
fn stereo(pcm: &[i16], left: f32, right: f32) -> Vec<f32> {
    let mut data = Vec::with_capacity(pcm.len() * usize::from(CHANNELS));
    for &value in pcm {
        let value = value as f32 / FULL_SCALE;
        data.push(value * left);
        data.push(value * right);
    }
    data
}

/// The share of the sound that goes to the left and to the right speaker.
///
/// `pan` -1 plays only left, pan 1 only right; in the center both are
/// played at the same loudness.  `pan` is clamped to -1..=1.
fn pan_weights(pan: f32) -> (f32, f32) {
    let pan = pan.clamp(-1.0, 1.0);
    let left = if pan > 0.0 { 1.0 - pan } else { 1.0 };
    let right = if pan < 0.0 { 1.0 + pan } else { 1.0 };
    (left, right)
}

/// The loudness of the left and the right channel for `gain` and `pan`.
///
/// `pan` -1 plays only left, pan 1 only right; in the center both are
/// played at `gain`.  `pan` is clamped to -1..=1, `gain` at 0 from
/// below.
fn pan_gains(gain: f32, pan: f32) -> (f32, f32) {
    let gain = gain.max(0.0);
    let (left, right) = pan_weights(pan);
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

    /// A sound that loops plays the same samples again and again.
    #[test]
    fn a_looped_sound_plays_its_samples_again() {
        let controls = Arc::new(LoopControls::new(1.0));
        let mut source = LoopedSamples::new(
            vec![0.0, 10.0, 1.0, 11.0, 2.0, 12.0, 3.0, 13.0],
            NonZero::new(CHANNELS).unwrap(),
            NonZero::new(22050).unwrap(),
            22050,
            None,
            None,
            controls,
        );
        let played: Vec<f32> = (0..8).map(|_| source.next().unwrap()).collect();
        assert_eq!(played, vec![0.0, 10.0, 1.0, 11.0, 2.0, 12.0, 3.0, 13.0]);
    }

    /// The loop of a sound starts at its loop point; the part of the sound
    /// before it is played once.
    #[test]
    fn the_loop_of_a_sound_starts_at_its_loop_point() {
        let controls = Arc::new(LoopControls::new(1.0));
        let mut source = LoopedSamples::new(
            vec![0.0, 10.0, 1.0, 11.0, 2.0, 12.0, 3.0, 13.0],
            NonZero::new(CHANNELS).unwrap(),
            NonZero::new(22050).unwrap(),
            22050,
            Some(2),
            Some(4),
            controls,
        );
        let played: Vec<f32> = (0..12).map(|_| source.next().unwrap()).collect();
        assert_eq!(
            played,
            vec![0.0, 10.0, 1.0, 11.0, 2.0, 12.0, 3.0, 13.0, 2.0, 12.0, 3.0, 13.0]
        );
    }

    /// A stopped sound ends.
    #[test]
    fn a_stopped_sound_ends() {
        let controls = Arc::new(LoopControls::new(1.0));
        let voice_controls = controls.clone();
        let mut source = LoopedSamples::new(
            vec![0.0, 1.0],
            NonZero::new(CHANNELS).unwrap(),
            NonZero::new(22050).unwrap(),
            22050,
            None,
            None,
            controls,
        );
        assert!(source.next().is_some());
        voice_controls.stop();
        assert!(source.next().is_none(), "the sound stopped");
    }

    /// The pitch of a sound is the factor the samples are read at.
    #[test]
    fn the_pitch_of_a_sound_is_the_factor_it_is_read_at() {
        let controls = Arc::new(LoopControls::new(1.0));
        let source = LoopedSamples::new(
            vec![0.0, 0.0],
            NonZero::new(CHANNELS).unwrap(),
            NonZero::new(22050).unwrap(),
            22050,
            None,
            None,
            controls.clone(),
        );
        // The sound is played at the rate of its samples: one frame of the
        // sound is read for every frame that is played.
        assert!((source.step() - 1.0).abs() < 1e-6);
        // Twice as fast: two frames of the sound are read for every frame
        // that is played.
        controls.set_speed(2.0);
        assert!((source.step() - 2.0).abs() < 1e-6);
    }

    /// The sound is read at the rate of its samples, whatever the rate of
    /// the device is.
    ///
    /// The position of the source is counted in frames of the source, and
    /// one frame that is played lasts `1 / device_rate` of a second.  So the
    /// source is read at `speed * sample_rate` frames per second and the
    /// number of the frames of the source that are read for one frame that
    /// is played is `speed * sample_rate / device_rate`.
    ///
    /// With the ratio the other way round the sound is played
    /// `(device_rate / sample_rate)²` times too fast: on a device at 48000
    /// Hz and with the samples of the bank at 22050 Hz that is 4.74 times
    /// too fast, so the sound of the engine of a car has a much too high
    /// pitch.
    #[test]
    fn the_sound_is_read_at_the_rate_of_its_samples_on_any_device() {
        let controls = Arc::new(LoopControls::new(1.0));
        let source = LoopedSamples::new(
            vec![0.0, 0.0],
            NonZero::new(CHANNELS).unwrap(),
            NonZero::new(22050).unwrap(),
            48000,
            None,
            None,
            controls.clone(),
        );
        // The sound is played at the rate of its samples: 22050 frames of
        // the source per second, and 48000 frames are played per second.
        assert!(
            (source.step() - 22050.0 / 48000.0).abs() < 1e-9,
            "the sound is read at {} frames per played frame",
            source.step()
        );
        // The source is read at `step * device_rate` frames per second, and
        // that has to be the rate of the samples of the source.
        assert!(
            (source.step() * 48000.0 - 22050.0).abs() < 1e-6,
            "the sound is read at {} frames per second",
            source.step() * 48000.0
        );
        // A higher pitch reads the source faster.
        controls.set_speed(2.0);
        assert!(
            (source.step() * 48000.0 - 44100.0).abs() < 1e-6,
            "the sound is read at {} frames per second",
            source.step() * 48000.0
        );
    }

    /// The pitch of a sound is the pitch that was asked for.
    ///
    /// The device pulls the frames of the source at the rate of the device,
    /// one sample at a time (the channels of a frame follow each other),
    /// and the source resamples itself: it reads the samples of the bank at
    /// the rate that was asked for.
    ///
    /// The sound of the engine of a car is played at an absolute rate in Hz
    /// (`sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`), and the
    /// samples of the bank are 22050 Hz.  So a tone of 100 Hz in the bank
    /// has to be heard as a tone of 100 Hz when the engine asks for 22050 Hz,
    /// as a tone of 200 Hz when it asks for 44100 Hz, and so on.
    ///
    /// With the ratio the other way round the tone is heard
    /// `(device_rate / sample_rate)²` times too high: on a device at 48000
    /// Hz and with the samples of the bank at 22050 Hz that is 4.74 times
    /// too high, so the sound of the engine of a car has a much too high
    /// pitch.
    #[test]
    fn the_pitch_of_a_looped_sound_is_the_pitch_that_was_asked_for() {
        // The rate of the samples of the bank.
        let sample_rate: u32 = 22050;
        // The tone in the samples of the bank: 100 Hz.
        let tone: f64 = 100.0;
        // One second of the sound of the bank.
        let frames = sample_rate as usize;
        let mut data = Vec::with_capacity(frames * usize::from(CHANNELS));
        for frame in 0..frames {
            let value = (2.0 * std::f32::consts::PI * tone as f32 * frame as f32
                / sample_rate as f32)
                .sin();
            data.push(value);
            data.push(value);
        }
        for device_rate in [22050u32, 44100, 48000] {
            let controls = Arc::new(LoopControls::new(1.0));
            let mut source = LoopedSamples::new(
                data.clone(),
                NonZero::new(CHANNELS).unwrap(),
                NonZero::new(sample_rate).unwrap(),
                device_rate,
                None,
                None,
                controls.clone(),
            );
            // The engine asks for a rate in Hz; the speed is the factor of
            // the rate of the samples of the sound
            // (`LoopVoice::set_rate`).
            for rate in [sample_rate, 2 * sample_rate, sample_rate / 2] {
                controls.set_speed(rate as f32 / sample_rate as f32);
                // The device pulls the samples at the rate of the device:
                // the channels of a frame follow each other, so a frame is
                // pulled as two samples.
                let mut played = Vec::with_capacity(device_rate as usize);
                for _ in 0..device_rate {
                    let left = source.next().expect("the sound plays");
                    let _right = source.next().expect("the sound plays");
                    played.push(left);
                }
                let heard = tone_of(&played, device_rate);
                let wanted = tone * rate as f64 / sample_rate as f64;
                assert!(
                    (heard - wanted).abs() < 2.0,
                    "a tone of {tone} Hz asked at {rate} Hz is heard as {heard} Hz \
                     instead of {wanted} Hz on a device at {device_rate} Hz"
                );
            }
        }
    }

    /// The pitch of a tone (Hz), measured by its zero crossings.
    ///
    /// The tone is a sine, so it has one upward zero crossing per period;
    /// the crossings are counted between the first and the last one, so the
    /// measure does not depend on where the tone starts.
    fn tone_of(frames: &[f32], rate: u32) -> f64 {
        let mut crossings = Vec::new();
        let mut previous = frames[0] as f64;
        for (index, &value) in frames.iter().enumerate().skip(1) {
            let value = value as f64;
            if previous < 0.0 && value >= 0.0 {
                // The crossing lies between the two samples.
                let at = index as f64 - 1.0 - previous / (value - previous);
                crossings.push(at);
            }
            previous = value;
        }
        assert!(
            crossings.len() > 2,
            "the tone has to cross zero more than twice"
        );
        let first = crossings[0];
        let last = crossings[crossings.len() - 1];
        (crossings.len() - 1) as f64 * rate as f64 / (last - first)
    }
}
