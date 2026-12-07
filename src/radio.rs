//! Radio stations as continuous broadcasts.
//!
//! A radio station is not a file that is played from the beginning every
//! time it is selected: it is a broadcast that never stops.  Every station
//! therefore owns a *transmitter* — an "emitter" — that keeps its playback
//! position up to date in real time, whether or not anybody is listening.
//!
//! Tuning in starts the track at the position the transmitter has reached:
//!
//! * the first time a station is used its transmitter starts at a random
//!   position in the middle of the track, so the radio never begins at the
//!   very start of a song;
//! * the position keeps advancing while the player is elsewhere, so a
//!   station that was left alone carries on where it was;
//! * when the track reaches its end the transmitter wraps back to the
//!   beginning and the track starts over.
//!
//! Playing a track from a given offset needs the file to be cut there, so
//! the cutting is done by `ffmpeg` on a worker thread while the game keeps
//! running.  The segment is played with `afplay`, like the rest of the
//! game's music.

use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Locate the ffmpeg binary on this machine (Homebrew prefix first, then the
/// usual Unix locations, then PATH).
pub fn find_ffmpeg() -> &'static str {
    for p in [
        "/opt/homebrew/bin/ffmpeg",
        "/usr/local/bin/ffmpeg",
        "/usr/bin/ffmpeg",
    ] {
        if Path::new(p).exists() {
            return p;
        }
    }
    "ffmpeg"
}

/// A small, fast pseudo-random generator (SplitMix64).
///
/// The crate has no external dependencies and the radio only needs a random
/// start position per station, so a tiny mixer is all that is needed.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    /// A generator seeded with `seed`.
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    /// The next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A random number in `0.0..1.0`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// A random number in `low..=high`.
    pub fn range(&mut self, low: f32, high: f32) -> f32 {
        low + self.next_f32() * (high - low)
    }
}

/// The playing time of a WAV file in seconds, read from its header.
///
/// The GTA2 radio tracks are IMA-ADPCM WAV files.  Their header carries the
/// average byte rate and the size of the data chunk, which is enough to
/// compute the playing time without decoding a single sample.
pub fn wav_duration(path: &Path) -> Option<f32> {
    let mut file = fs::File::open(path).ok()?;
    let mut riff = [0u8; 12];
    file.read_exact(&mut riff).ok()?;
    if &riff[0..4] != b"RIFF" || &riff[8..12] != b"WAVE" {
        return None;
    }

    let mut byte_rate = None;
    let mut data_size = None;
    loop {
        let mut header = [0u8; 8];
        if file.read_exact(&mut header).is_err() {
            break;
        }
        let size = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as u64;
        match &header[0..4] {
            b"fmt " => {
                // format tag (2), channels (2), sample rate (4), byte rate (4)
                let mut fmt = [0u8; 16];
                if file.read_exact(&mut fmt).is_err() {
                    break;
                }
                byte_rate = Some(u32::from_le_bytes([fmt[8], fmt[9], fmt[10], fmt[11]]) as f32);
                if size > 16 && file.seek(SeekFrom::Current((size - 16) as i64)).is_err() {
                    break;
                }
            }
            b"data" => {
                data_size = Some(size);
                break;
            }
            _ => {
                if file.seek(SeekFrom::Current(size as i64)).is_err() {
                    break;
                }
            }
        }
        // The chunks are word aligned: an odd size is followed by a pad byte.
        if size % 2 == 1 && file.seek(SeekFrom::Current(1)).is_err() {
            break;
        }
    }

    let byte_rate = byte_rate?;
    let mut data_size = data_size?;
    // Some writers leave the data size at 0xffffffff for a streamed file; the
    // file size is the best guess then.
    if data_size == u32::MAX as u64 || data_size > fs::metadata(path).ok()?.len() {
        data_size = fs::metadata(path).ok()?.len();
    }
    if byte_rate <= 0.0 || data_size == 0 {
        return None;
    }
    Some(data_size as f32 / byte_rate)
}

/// One station's transmitter: the position its broadcast has reached.
///
/// The position advances with the wall clock, not with the audio device, so
/// it stays correct while nobody is listening.
#[derive(Debug, Clone)]
struct Emitter {
    /// The length of the track in seconds (0 when it could not be read).
    duration: f32,
    /// The broadcast position in seconds at `last_update`.
    position: f32,
    /// When `position` was last brought up to date.
    last_update: Instant,
}

impl Emitter {
    /// A transmitter for a track of `duration` seconds that starts at a
    /// random position in the middle third of the track.
    fn new(duration: f32, rng: &mut Rng) -> Self {
        let position = if duration > 0.0 {
            rng.range(duration / 3.0, duration * 2.0 / 3.0)
        } else {
            0.0
        };
        Emitter {
            duration,
            position,
            last_update: Instant::now(),
        }
    }

    /// Bring the position up to date with the wall clock and return it.
    ///
    /// The position wraps around at the end of the track: a station that
    /// plays forever simply starts its track over.
    fn advance(&mut self, now: Instant) -> f32 {
        let elapsed = now
            .saturating_duration_since(self.last_update)
            .as_secs_f32();
        self.last_update = now;
        if self.duration > 0.0 && elapsed > 0.0 {
            self.position = (self.position + elapsed) % self.duration;
        }
        self.position
    }

    /// Stop the clock of the transmitter without moving the position.
    ///
    /// The station keeps the position it had, so tuning in again picks the
    /// track up where it had got to.
    fn pause(&mut self, now: Instant) {
        self.last_update = now;
    }
}

/// The `afplay` process of a segment.
///
/// The process is killed when the player is dropped, so no player can
/// outlive the radio that started it.
struct Player(Child);

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A segment of a track: the player process and the temporary file the
/// segment was cut into.
struct Segment {
    /// The process playing the segment.
    player: Player,
    /// The temporary file with the segment, when the track had to be cut.
    file: Option<PathBuf>,
}

impl Drop for Segment {
    fn drop(&mut self) {
        // The player is killed by its own Drop; the temporary file goes too.
        if let Some(file) = &self.file {
            let _ = fs::remove_file(file);
        }
    }
}

/// The segment of a track that is currently playing.
struct Playing {
    /// The station the segment belongs to.
    station: u32,
    /// The track the segment was cut from.
    track: PathBuf,
    /// The segment that is playing.
    segment: Segment,
    /// When the segment started playing.
    started: Instant,
}

/// A number that makes the temporary file names of different radios unique.
///
/// The radios of one process (the game and its tests) would otherwise cut
/// their segments into the same files.
static RADIO_ID: AtomicU64 = AtomicU64::new(0);

/// A request for the worker thread: cut a track and start playing it.
struct SegmentRequest {
    /// The generation of the request.  Results of older generations are
    /// discarded: the radio has moved on to another station.
    epoch: u64,
    /// The station the segment belongs to.
    station: u32,
    /// The track to cut.
    track: PathBuf,
    /// The position in the track to start at.
    offset: f32,
    /// The playback volume (0..=1).
    volume: f32,
    /// A number that makes this radio's temporary file names unique.
    radio_id: u64,
    /// A number that makes the temporary file name unique.
    segment_id: u64,
}

/// The segment a worker thread has finished.
struct SegmentResult {
    /// The generation of the request this belongs to.
    epoch: u64,
    /// The station the segment belongs to.
    station: u32,
    /// The segment, or the reason why there is none.
    outcome: Result<Playing, String>,
}

/// A radio that plays stations like real radio stations.
///
/// Every station owns a transmitter whose playback position advances in real
/// time, whether or not anybody is listening.  Tuning in to a station starts
/// its track at the position the transmitter has reached, so switching away
/// and back later resumes in the middle of the track.
pub struct RadioPlayer {
    /// The transmitter of every station that has been used.
    emitters: HashMap<u32, Emitter>,
    /// The random generator for the start positions of new transmitters.
    rng: Rng,
    /// The station the radio is tuned to.
    tuned: Option<u32>,
    /// The segment that is playing.
    current: Option<Playing>,
    /// The volume used for new segments (0..=1).
    volume: f32,
    /// The generation of the latest request.  Results of older generations
    /// are discarded.
    epoch: Arc<AtomicU64>,
    /// The requests sent to the worker thread.
    requests: Sender<SegmentRequest>,
    /// The finished segments sent back by the worker thread.
    results: Receiver<SegmentResult>,
    /// The number of segments cut so far (makes the file names unique).
    segments: u64,
    /// A number that makes this radio's file names unique.
    radio_id: u64,
}

impl RadioPlayer {
    /// A radio whose stations start at random positions taken from `seed`.
    pub fn new(seed: u64) -> Self {
        let (requests, request_rx) = channel();
        let (result_tx, results) = channel();
        let epoch = Arc::new(AtomicU64::new(0));
        let worker_epoch = Arc::clone(&epoch);
        thread::spawn(move || segment_worker(request_rx, result_tx, worker_epoch));
        RadioPlayer {
            emitters: HashMap::new(),
            rng: Rng::new(seed),
            tuned: None,
            current: None,
            volume: 0.0,
            epoch,
            requests,
            results,
            segments: 0,
            radio_id: RADIO_ID.fetch_add(1, Ordering::SeqCst),
        }
    }

    /// Tune to `station` and play `track` from the station's current
    /// broadcast position.
    ///
    /// Calling this again with the same station does nothing, so it is safe
    /// to call it every frame.  Use [`RadioPlayer::stop`] to silence the
    /// radio.
    pub fn tune(&mut self, station: u32, track: &Path, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        if self.tuned == Some(station) {
            // Already tuned in: only a volume change needs a new segment,
            // because afplay takes its gain when it is started.
            if (self.volume - volume).abs() > f32::EPSILON {
                self.volume = volume;
                self.restart_segment(station, track);
            }
            return;
        }
        self.tuned = Some(station);
        self.volume = volume;
        self.stop_current();
        let offset = self.emitter_position(station, track);
        self.request_segment(station, track, offset);
    }

    /// Stop the radio.
    ///
    /// The stations keep their broadcast positions, so tuning in again later
    /// continues where the station had got to.
    pub fn stop(&mut self) {
        self.tuned = None;
        self.stop_current();
        // Any segment that is still being cut is no longer wanted.
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }

    /// Pause the transmitters of the stations.
    ///
    /// The stations keep the position they had, so tuning in again picks the
    /// track up where it had got to - the radio is paused with the game
    /// instead of jumping ahead while the game is paused.
    pub fn pause(&mut self) {
        let now = Instant::now();
        for emitter in self.emitters.values_mut() {
            emitter.pause(now);
        }
    }

    /// The station the radio is tuned to.
    pub fn tuned(&self) -> Option<u32> {
        self.tuned
    }

    /// The station whose segment is playing.
    pub fn playing(&self) -> Option<u32> {
        self.current.as_ref().map(|playing| playing.station)
    }

    /// The temporary file the current segment was cut into, when the track
    /// had to be cut.
    pub fn segment(&self) -> Option<&Path> {
        self.current
            .as_ref()
            .and_then(|playing| playing.segment.file.as_deref())
    }

    /// The broadcast position of `station` in seconds.
    ///
    /// The transmitter of the station is created on first use.
    pub fn position(&mut self, station: u32, track: &Path) -> f32 {
        self.emitter_position(station, track)
    }

    /// Advance the transmitters, collect the segments the worker has
    /// finished, and start the track over when it reached its end.
    pub fn update(&mut self) {
        let now = Instant::now();
        for emitter in self.emitters.values_mut() {
            emitter.advance(now);
        }

        // Collect the segments the worker has finished.
        while let Ok(result) = self.results.try_recv() {
            if result.epoch != self.epoch.load(Ordering::SeqCst) {
                // The radio moved on to another station while the segment
                // was being cut: throw it away.  Dropping it kills the
                // player and removes the temporary file.
                continue;
            }
            match result.outcome {
                Ok(playing) => {
                    self.stop_current();
                    self.current = Some(playing);
                }
                Err(e) => {
                    eprintln!("gta2: radio station {}: {e}", result.station);
                }
            }
        }

        // The track reached its end: the transmitter has wrapped back to the
        // beginning, so the track starts over.
        let ended = self
            .current
            .as_mut()
            .map(|playing| playing.segment.player.0.try_wait().ok().flatten().is_some())
            .unwrap_or(false);
        if ended {
            let (station, track, played) = {
                let playing = self.current.as_ref().expect("a playing segment");
                (
                    playing.station,
                    playing.track.clone(),
                    playing.started.elapsed() >= Duration::from_millis(500),
                )
            };
            self.stop_current();
            // A segment that stopped right away is a failure, not the end of
            // the track: cutting it again would only loop forever.
            if played {
                self.restart_segment(station, &track);
            }
        }
    }

    /// The broadcast position of `station`, creating its transmitter on
    /// first use.
    fn emitter_position(&mut self, station: u32, track: &Path) -> f32 {
        let now = Instant::now();
        if !self.emitters.contains_key(&station) {
            let duration = wav_duration(track).unwrap_or(0.0);
            let emitter = Emitter::new(duration, &mut self.rng);
            self.emitters.insert(station, emitter);
        }
        self.emitters
            .get_mut(&station)
            .expect("the transmitter was just created")
            .advance(now)
    }

    /// Start the track of `station` again, at the position its transmitter
    /// has reached.
    fn restart_segment(&mut self, station: u32, track: &Path) {
        let offset = self.emitter_position(station, track);
        self.request_segment(station, track, offset);
    }

    /// Ask the worker to cut the track and start playing the segment.
    fn request_segment(&mut self, station: u32, track: &Path, offset: f32) {
        let epoch = self.epoch.fetch_add(1, Ordering::SeqCst) + 1;
        let segment_id = self.segments;
        self.segments += 1;
        let request = SegmentRequest {
            epoch,
            station,
            track: track.to_path_buf(),
            offset,
            volume: self.volume,
            radio_id: self.radio_id,
            segment_id,
        };
        let _ = self.requests.send(request);
    }
    /// Stop the segment that is playing and remove its temporary file.
    fn stop_current(&mut self) {
        // Dropping the segment kills the player and removes the file.
        self.current = None;
    }
}

impl Drop for RadioPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Cut the requested segments and start the player.
///
/// The cutting runs on a worker thread so the game does not stutter when the
/// player tunes in to another station.
fn segment_worker(
    requests: Receiver<SegmentRequest>,
    results: Sender<SegmentResult>,
    epoch: Arc<AtomicU64>,
) {
    while let Ok(request) = requests.recv() {
        // A newer request came in while this one was waiting: drop it.
        if epoch.load(Ordering::SeqCst) != request.epoch {
            continue;
        }
        let outcome = build_segment(&request, &epoch);
        let result = SegmentResult {
            epoch: request.epoch,
            station: request.station,
            outcome,
        };
        if results.send(result).is_err() {
            // The radio is gone.  The result is dropped, which kills the
            // player and removes the temporary file.
            break;
        }
    }
}

/// Cut the track from `offset` to its end and start playing the segment.
fn build_segment(request: &SegmentRequest, epoch: &Arc<AtomicU64>) -> Result<Playing, String> {
    let duration = wav_duration(&request.track).unwrap_or(0.0);
    // The cut must leave some audio to play.
    let offset = if duration > 1.0 {
        request.offset.clamp(0.0, duration - 1.0)
    } else {
        0.0
    };

    let segment = segment_path(request.radio_id, request.segment_id);
    let cut = Command::new(find_ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-ss",
            &format!("{offset:.3}"),
        ])
        .arg("-i")
        .arg(&request.track)
        .args(["-c", "copy", "-y"])
        .arg(&segment)
        .status();

    match cut {
        Ok(status) if status.success() => {
            // The radio may have moved on to another station while the track
            // was being cut: the segment is not wanted any more.
            if epoch.load(Ordering::SeqCst) != request.epoch {
                let _ = fs::remove_file(&segment);
                return Err("the station changed while the track was cut".to_string());
            }
            match spawn_player(&segment, request.volume) {
                Ok(player) => Ok(Playing {
                    station: request.station,
                    track: request.track.clone(),
                    segment: Segment {
                        player,
                        file: Some(segment),
                    },
                    started: Instant::now(),
                }),
                Err(e) => {
                    let _ = fs::remove_file(&segment);
                    Err(e)
                }
            }
        }
        Ok(status) => {
            let _ = fs::remove_file(&segment);
            fallback_to_whole_track(request, format!("ffmpeg failed with {status}"))
        }
        Err(e) => {
            let _ = fs::remove_file(&segment);
            fallback_to_whole_track(request, format!("could not run ffmpeg: {e}"))
        }
    }
}

/// Play the whole track when it could not be cut.
///
/// The radio still works, it just does not resume in the middle of a track.
fn fallback_to_whole_track(request: &SegmentRequest, reason: String) -> Result<Playing, String> {
    eprintln!(
        "gta2: radio station {}: {reason}; playing the track from the start",
        request.station
    );
    spawn_player(&request.track, request.volume).map(|player| Playing {
        station: request.station,
        track: request.track.clone(),
        segment: Segment { player, file: None },
        started: Instant::now(),
    })
}

/// Start `afplay` on `path` at the given volume.
fn spawn_player(path: &Path, volume: f32) -> Result<Player, String> {
    if !path.exists() {
        return Err(format!("{} does not exist", path.display()));
    }
    let gain = format!("{:.3}", volume.clamp(0.0, 1.0));
    Command::new("afplay")
        .args(["-v", &gain])
        .arg(path)
        .spawn()
        .map(Player)
        .map_err(|e| format!("could not start afplay: {e}"))
}

/// The temporary file a segment is cut into.
fn segment_path(radio_id: u64, segment_id: u64) -> PathBuf {
    std::env::temp_dir().join(format!(
        "gta2_radio_{}_{}_{}.wav",
        std::process::id(),
        radio_id,
        segment_id
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 16-bit mono PCM WAV file of `seconds` length, in a temporary
    /// directory.
    ///
    /// The file name is unique: the tests run in parallel and must not
    /// overwrite each other's file.
    fn test_wav(seconds: f32) -> (PathBuf, PathBuf) {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join("gta2_test_radio");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join(format!(
            "test_{seconds}_{}.wav",
            COUNTER.fetch_add(1, Ordering::SeqCst)
        ));
        let sample_rate = 22050u32;
        let byte_rate = sample_rate * 2;
        let data_size = (byte_rate as f32 * seconds) as u32;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data_size).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
        bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&byte_rate.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes()); // block align
        bytes.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.to_le_bytes());
        bytes.extend(std::iter::repeat_n(0u8, data_size as usize));
        fs::write(&path, &bytes).expect("the test wav is written");
        (dir, path)
    }

    #[test]
    fn wav_duration_reads_the_playing_time() {
        let (_dir, path) = test_wav(10.0);
        let duration = wav_duration(&path).expect("a duration");
        assert!(
            (duration - 10.0).abs() < 0.01,
            "the duration must be 10 seconds, got {duration}"
        );
    }

    #[test]
    fn wav_duration_rejects_a_file_that_is_not_a_wav() {
        let dir = std::env::temp_dir().join("gta2_test_radio");
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("not_a_wav.bin");
        fs::write(&path, b"this is not a wave file").expect("the file is written");
        assert_eq!(wav_duration(&path), None);
        assert_eq!(wav_duration(Path::new("/nonexistent/file.wav")), None);
    }

    #[test]
    fn wav_duration_reads_the_real_radio_track() {
        let root = crate::game::resolve_game_root(
            &PathBuf::from(env!("CARGO_MANIFEST_DIR")),
            Path::new("gta2.toml"),
        );
        let path = root.join("data").join("GTAudio").join("2.wav");
        if !path.exists() {
            return; // The game data is not there.
        }
        let duration = wav_duration(&path).expect("a duration");
        assert!(
            (duration - 720.0).abs() < 1.0,
            "2.wav is twelve minutes long, got {duration}"
        );
    }

    #[test]
    fn a_transmitter_starts_in_the_middle_of_the_track() {
        let mut rng = Rng::new(1234);
        for _ in 0..100 {
            let emitter = Emitter::new(600.0, &mut rng);
            assert!(
                emitter.position >= 200.0 && emitter.position <= 400.0,
                "the station must start in the middle third, got {}",
                emitter.position
            );
        }
    }

    #[test]
    fn a_transmitter_advances_with_the_wall_clock() {
        let mut rng = Rng::new(99);
        let mut emitter = Emitter::new(600.0, &mut rng);
        let start = emitter.advance(Instant::now());
        let later = emitter.advance(Instant::now() + Duration::from_secs(10));
        assert!(
            (later - start - 10.0).abs() < 0.01,
            "ten seconds must pass on the transmitter, got {}",
            later - start
        );
    }

    #[test]
    fn a_transmitter_wraps_at_the_end_of_the_track() {
        let mut rng = Rng::new(7);
        let mut emitter = Emitter::new(100.0, &mut rng);
        emitter.position = 95.0;
        let position = emitter.advance(Instant::now() + Duration::from_secs(10));
        assert!(
            position < 10.0,
            "the transmitter must wrap back to the start, got {position}"
        );
    }

    #[test]
    fn a_station_keeps_its_position_while_nobody_listens() {
        let (_dir, path) = test_wav(60.0);
        let mut radio = RadioPlayer::new(4242);

        // The first tune in starts the station somewhere in the middle.
        radio.tune(3, &path, 1.0);
        let first = radio.position(3, &path);
        assert!(first >= 20.0 && first <= 40.0);

        // Nobody is listening for a while, but the station keeps playing.
        std::thread::sleep(Duration::from_millis(50));
        radio.update();
        let later = radio.position(3, &path);
        assert!(
            later > first,
            "the station must keep its position up to date, got {later} after {first}"
        );

        // Tuning in again continues where the station had got to.
        radio.stop();
        radio.tune(3, &path, 1.0);
        let resumed = radio.position(3, &path);
        assert!(resumed >= later);
    }

    #[test]
    fn the_radio_stays_quiet_when_it_is_stopped() {
        let (_dir, path) = test_wav(60.0);
        let mut radio = RadioPlayer::new(11);
        radio.tune(0, &path, 1.0);
        assert_eq!(radio.tuned(), Some(0));
        radio.stop();
        assert_eq!(radio.tuned(), None);
    }

    /// A paused station keeps its position: the radio is paused with the
    /// game instead of jumping ahead while the game is paused.
    #[test]
    fn a_paused_station_keeps_its_position() {
        let (_dir, path) = test_wav(60.0);
        let mut radio = RadioPlayer::new(4243);

        radio.tune(3, &path, 1.0);
        let first = radio.position(3, &path);

        // The game is paused: the station does not move on.
        std::thread::sleep(Duration::from_millis(50));
        radio.pause();
        radio.update();
        let paused = radio.position(3, &path);
        assert!(
            (paused - first).abs() < 0.5,
            "the station must not move on while the game is paused, got {paused} after {first}"
        );

        // Tuning in again continues where the station had got to.
        radio.stop();
        radio.tune(3, &path, 1.0);
        let resumed = radio.position(3, &path);
        assert!(
            (resumed - paused).abs() < 0.5,
            "the station must pick up where it had got to, got {resumed} after {paused}"
        );
    }

    /// The segment that is played starts where the transmitter is: the rest
    /// of the track, not the whole track.
    #[test]
    fn the_segment_starts_where_the_transmitter_is() {
        let path = crate::test_data::data_file("GTAudio/2.wav");
        if !path.exists() {
            return; // The game data is not there.
        }
        let mut radio = RadioPlayer::new(5);
        radio.tune(2, &path, 0.5);

        // Wait for the track to be cut and the player to start.
        for _ in 0..300 {
            radio.update();
            if radio.playing().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(radio.playing(), Some(2), "the radio must play");

        let position = radio.position(2, &path);
        let duration = wav_duration(&path).expect("the track length");
        let segment = radio.segment().expect("a cut segment").to_path_buf();
        let segment_duration = wav_duration(&segment).expect("the segment length");
        assert!(
            (segment_duration - (duration - position)).abs() < 5.0,
            "the segment must be the rest of the track: {segment_duration} of {duration} at {position}"
        );
        radio.stop();
        assert!(
            !segment.exists(),
            "the temporary file must be removed with the segment"
        );
    }
}
