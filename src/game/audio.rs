//! The music, the radio and the intro movie.
//!
//! The radio stations are broadcasts: every station has a transmitter that
//! keeps its playback position up to date, so tuning in picks the track up
//! where the station has got to.

use super::*;

/// Which looping music track the frontend should play, if any.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MusicTrack {
    /// No music at all.
    None,
    /// The music of the front end (`D.wav`).
    Menu,
    /// The music of the credits (`A.wav`).
    Credits,
    /// The sounds of the running game: the city ambience (`12.wav`) or the
    /// radio of the car.
    Ambient,
    /// The game is paused behind a menu: the world is silent.
    Paused,
}

/// The loop of the engine of the car of the player.
///
/// The sound of the engine of a car is a loop: it plays while the engine of
/// the car runs (`sound_obj::HandleCarEngineSound_4157C0`, reG2
/// `Source/sound_obj.cpp:2050`).
pub(super) struct EngineVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// The loop of the horn of the car of the player.
///
/// The horn of a car is a loop: it plays while the driver holds the special
/// key (`sound_obj::HandleCarHornSound_415570`, reG2
/// `Source/sound_obj.cpp:1971`).
pub(super) struct HornVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// The loop of the siren of the emergency vehicle of the player.
///
/// The siren is a loop: it plays while the emergency lights of the car are
/// on (`sound_obj::HandleSirenActivationSound_4178C0`, reG2
/// `Source/sound_obj.cpp:2377`).
pub(super) struct SirenVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
    /// The rate of the samples of the sound (Hz).
    sample_rate: u32,
}

/// The loop of the tyres of the car of the player that slip.
///
/// The sound is a loop: it plays while the tyres slip
/// (`sound_obj::HandleCarTireScrubSound_418720`).
pub(super) struct SkidVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// The loop of a truck of the player that corners.
///
/// The sound is a loop: it plays while the truck slides
/// (`sound_obj::HandleTruckCorneringAudio_417FD0`).
pub(super) struct TruckCorneringVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// The loop of the tracks of the tank of the player.
///
/// The tracks are a loop: they sound while the tank drives
/// (`sound_obj::HandleTankMovementSound_414C50`).
pub(super) struct TankVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// The loop of the damage of the car of the player.
///
/// The engine of a car that takes damage rattles (`sound_obj::
/// HandleCarDamageSound_4174B0`): the sound is a loop, and it plays while
/// the engine of the car runs and the car takes more damage than the 16000.
pub(super) struct DamageVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// The loop of the alarm of the car of the player.
///
/// The alarm is a loop: it plays while the lights of the car flash
/// (`sound_obj::HandleCarAlarmSound_417680`).
pub(super) struct AlarmVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
    /// The rate of the sample of the sound (Hz).
    sample_rate: u32,
}

/// The loop of one sound object of the level script.
///
/// A sound object of the level plays its sound for as long as the level
/// (`objects::sound_object_type_1_278`), and `sound_obj::
/// ProcessEffectOnlyObject_41E850` queues it on every tick.
impl ScriptSoundVoice {
    /// The sound stops.
    pub(super) fn stop(&self) {
        if let Some(voice) = &self.voice {
            voice.stop();
        }
    }
}

pub(super) struct ScriptSoundVoice {
    /// The voice that plays the sound; `None` when there is no audio device.
    voice: Option<LoopVoice>,
    /// The number of the sound of the bank that it plays.
    entry: u8,
}

/// In-game radio stations (GTAudio 1.wav–11.wav). Switchable with [ and ].
/// Includes a "Radio off" option (no music). Playback is not active yet
/// (requires car radio implementation); these are definitions and selection.
pub(super) const RADIO_STATIONS: &[(&str, &str)] = &[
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
pub(super) const RADIO_OFF_NAME: &str = "Radio off";

/// The channel of the emergency radio (`sound_obj::mActiveEmitterIdx[0]`).
///
/// The police and the service vehicles of the engine do not listen to the
/// music stations: they listen to the emergency radio
/// (`sound_obj::ChooseRadioEmitterForVehicle_57E6C0`:
/// `mMainVariant = 0; mActiveEmitterIdx[0] = 101;`).
pub(super) const EMERGENCY_RADIO_CHANNEL: u32 = 101;

/// The file of the emergency radio (`GTAudio\101A.WAV`).
///
/// The engine builds the name of the file from the channel and the variant
/// of the radio (`cSampleManager::PlayVocal_58E510`): the channel 101 is
/// not the main variant of the radio, so the "A" is added to the name.
pub(super) const EMERGENCY_RADIO_FILE: &str = "101A.wav";

/// Index of "Radio off" in the radio selection (last option).
pub(super) const RADIO_OFF_IDX: u32 = RADIO_STATION_COUNT;

/// Number of radio stations (excludes "Radio off").
pub(super) const RADIO_STATION_COUNT: u32 = RADIO_STATIONS.len() as u32;

/// Total selectable options: all stations plus "Radio off".
pub(super) const RADIO_SELECTION_COUNT: u32 = RADIO_STATION_COUNT + 1;

/// Step the radio selection by `delta`, wrapping through all stations and
/// "Radio off".
pub(super) fn next_radio_station(current: u32, delta: i32) -> u32 {
    let count = RADIO_SELECTION_COUNT as i32;
    let current = (current % RADIO_SELECTION_COUNT) as i32;
    (current + delta).rem_euclid(count) as u32
}

/// Step the car radio station by `delta`, wrapping through the stations and "Radio off".
pub(super) fn next_car_station(current: u32, delta: i32) -> u32 {
    // 12 options: 11 stations (0-10) + "Radio off" (11)
    let count = RADIO_SELECTION_COUNT as u32;
    // Use wrapping_add to handle negative delta correctly
    let next = (current as i64 + delta as i64).rem_euclid(count as i64) as u32;
    next
}

/// A per-process random seed, used to pick a radio station for each car.
pub(super) fn random_seed() -> u64 {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u64(0);
    hasher.finish()
}

/// A pseudo-random bit.
///
/// The engine uses it to pick a sound at random - the burp or the fart of
/// the ped (`sound_obj::HandlePedVoiceEvent`: `manRandomTable[0] % 2`).
///
/// A SplitMix64 step over the per-process seed ([`random_seed`]): the
/// parity of the system clock is no coin - on macOS the clock ticks in
/// whole microseconds, so the nanoseconds are always even and the ped
/// only ever farted, never burped.
pub(super) fn random_bit() -> bool {
    use std::sync::atomic::{AtomicU64, Ordering};
    static STATE: AtomicU64 = AtomicU64::new(0);
    let mut z = STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    if z == 0 {
        // The first caller seeds the sequence; the counter keeps every
        // caller on its own step of it either way.
        z = random_seed();
        STATE.store(z, Ordering::Relaxed);
        z = STATE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    }
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)) & 1 == 1
}

/// Pick a pseudo-random radio station (0-based into `RADIO_STATIONS`) for a
/// car.
///
/// The station is derived from the car's index and the per-process seed, so
/// the same car keeps its station for the whole level while different cars
/// usually get different ones.
pub(super) fn random_station(car_index: usize, seed: u64) -> u32 {
    // SplitMix64: a small, fast mixer with good avalanche behaviour.
    let mut z = seed.wrapping_add((car_index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z % RADIO_STATION_COUNT as u64) as u32
}

/// Music track (under `data/GTAudio`) looped on the frontend menus.
pub(super) const MENU_MUSIC: &str = "D.wav";

/// Music track looped while the end credits roll.
pub(super) const CREDITS_MUSIC: &str = "A.wav";

/// Background city ambience looped during areas and bonus stages.
pub(super) const AMBIENT_MUSIC: &str = "12.wav";

/// Find a data file in the game's data folder.
///
/// The files live in `<game_root>/data`, but the game root may also point
/// straight at the data folder, so try both and use whichever has the file.
pub(super) fn data_file(game_root: &Path, name: &str) -> PathBuf {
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
pub(super) fn gtaudio_dir(game_root: &Path) -> PathBuf {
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
pub(super) fn sfx_dir(game_root: &Path) -> PathBuf {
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

/// The directory holding the voice snippets of the game (`audio/Vocals`).
///
/// The snippets are the words the peds of the city say - "freeze", "help",
/// the names of the pickups.  Like [`sfx_dir`], both the
/// `<game_root>/data/audio/Vocals` and the `<game_root>/audio/Vocals`
/// layouts are accepted.
pub(super) fn vocals_dir(game_root: &Path) -> PathBuf {
    let candidates = [
        game_root.join("data").join("audio").join("Vocals"),
        game_root.join("audio").join("Vocals"),
    ];
    candidates
        .iter()
        .find(|path| path.is_dir())
        .cloned()
        .unwrap_or_else(|| candidates[0].clone())
}

/// The directory holding the sound banks of the original game (`audio`).
///
/// The banks of the sounds - `fstyle.sdt`/`fstyle.raw` of the front end and
/// `bil`, `wil` and `ste` of the city - are in this folder.  Like
/// [`sfx_dir`], both the `<game_root>/data/audio` and the
/// `<game_root>/audio` layouts are accepted.
pub(super) fn sound_bank_dir(game_root: &Path) -> PathBuf {
    let candidates = [
        game_root.join("data").join("audio"),
        game_root.join("audio"),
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
pub(super) fn manager_volume(volume: u32) -> f32 {
    volume.min(127) as f32 / 127.0
}

/// The volume of the sound effects, 0..=1, from `settings.sfx_vol`
/// (0..=127).  This is *not* `cd_vol`: music and radio have a volume of
/// their own.
pub(super) fn sfx_volume(settings: &Settings) -> f32 {
    manager_volume(settings.sfx_vol)
}

/// Installer default for both volume sliders (`0x7f` = full volume).
pub(super) const DEFAULT_VOLUME: u32 = 0x7f;

/// Which music track the frontend should loop on a given screen.  The intro
/// movie has its own audio, so no frontend music plays while it runs.
///
/// The sounds of the running game - the city ambience and the radio of the
/// car - play while the game is running.  A menu over the running game
/// pauses the game, so the world is silent there; the sounds come back when
/// the player resumes the game.
///
/// The menus of the front end play the music of the front end.  `game_active`
/// tells whether a game is running behind the menu.
pub(super) fn music_track(screen: Screen, movie_playing: bool, game_active: bool) -> MusicTrack {
    if movie_playing {
        return MusicTrack::None;
    }
    match screen {
        Screen::Credits => MusicTrack::Credits,
        // Without the data of the game there is no music to play.
        Screen::FindGame => MusicTrack::None,
        // The sounds of the world, while the game is running.
        Screen::Playing => MusicTrack::Ambient,
        // A menu over the running game pauses the game: the city is silent
        // until the player resumes it.
        _ if game_active => MusicTrack::Paused,
        // The front end plays its own music.
        Screen::Title
        | Screen::Intro
        | Screen::EditName
        | Screen::ViewHighScores
        | Screen::DeleteConfirm
        | Screen::Pause
        | Screen::PauseMenu
        | Screen::MainMenu
        | Screen::OptionsMenu
        | Screen::ControlSettings
        | Screen::AudioSetup
        | Screen::LanguageSetup
        | Screen::DisplaySetup
        | Screen::LoadGame
        | Screen::SaveGame
        | Screen::DeleteGame
        | Screen::QuitConfirm
        | Screen::NewGameConfirm
        | Screen::LoadConfirm
        | Screen::PlayMenu
        | Screen::PausePlayMenu
        | Screen::AreaSelect
        | Screen::OverwriteConfirm
        | Screen::SaveDeleteConfirm
        | Screen::Briefs
        | Screen::Stats
        | Screen::AreaMap => MusicTrack::Menu,
    }
}

/// Keep `slot` playing `path` on repeat at `volume` (afplay gain, 0..=1):
/// if afplay has exited, clear the slot and start it again.  Does nothing
/// while the track is still playing or when the file is missing.
pub(super) fn ensure_looping_music(slot: &mut Option<Child>, path: &Path, volume: f32) {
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
        Err(e) => eprintln!("gta2: could not start afplay for {}: {e}", path.display()),
    }
}

/// Kill a music afplay process, if any, and reap it.
pub(super) fn stop_music_child(slot: &mut Option<Child>) {
    if let Some(mut child) = slot.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Returns true if a process with the given PID is currently alive.
pub(super) fn is_process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Bring a macOS process to the front via AppleScript / System Events.
pub(super) fn bring_to_front(pid: u32) {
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
pub(super) fn play_sfx_volume(game_root: &Path, name: &str, volume: u32) {
    let path = sfx_dir(game_root).join(name);
    play_wav(&path, volume);
}

/// Play a sound file (WAV) via afplay at the given manager volume
/// (0..=127), fire-and-forget (non-blocking).  Degrades silently if afplay
/// or the file is missing.
pub(super) fn play_wav(path: &Path, volume: u32) {
    if !path.exists() {
        return;
    }
    let gain = format!("{:.3}", manager_volume(volume));
    if let Err(e) = std::process::Command::new("afplay")
        .args(["-v", &gain])
        .arg(path)
        .spawn()
    {
        eprintln!("gta2: could not play {}: {e}", path.display());
    }
}

/// Locate the ffmpeg binary on this machine (Homebrew prefix first, then the
/// usual Unix locations, then PATH).
pub(super) fn find_ffmpeg() -> &'static str {
    crate::radio::find_ffmpeg()
}

/// Locate the ffprobe binary.
pub(super) fn find_ffprobe() -> &'static str {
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
pub(super) fn probe_movie_fps(path: &Path) -> f32 {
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
pub(super) fn probe_movie_size(path: &Path) -> (u32, u32) {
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

/// The movies of the original game, in the order they are played.
///
/// The original game plays `data\movie\preintro.bik` before the intro movie
/// `data\movie\intro.bik` with the Bink decoder of Windows (`binkw32.dll`).
/// The rebuild decodes them with ffmpeg, which knows the Bink video and the
/// Bink audio (RDFT) as well.
///
/// The converted copy of the intro (`intro.mp4`) is only used when the
/// original is not there, so an install without the Bink movie still shows
/// something.
pub(super) fn intro_movie_paths(game_root: &Path) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for name in ["movie/preintro.bik", "movie/intro.bik"] {
        let path = data_file(game_root, name);
        if path.exists() {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        let converted = data_file(game_root, "movie/intro.mp4");
        if converted.exists() {
            paths.push(converted);
        }
    }
    paths
}

/// The time the frame with the given number of the movie is due at.
///
/// The frames of the movie are shown at its own frame rate, measured from
/// the moment the movie started.  The raw video of ffmpeg has no
/// timestamps, so this is what keeps the picture and the sound of the movie
/// in step.
pub(super) fn movie_frame_time(started_at: Instant, frame: u64, fps: f32) -> Instant {
    let interval = if fps > 0.0 {
        1.0 / fps
    } else {
        0.0666 // ~15 fps fallback
    };
    started_at + std::time::Duration::from_secs_f64(frame as f64 * interval as f64)
}

impl GameApp {
    /// Start the intro movie.
    ///
    /// The original game plays the movies of the `movie` folder in order:
    /// `preintro.bik` (when the install has it) and then `intro.bik`.
    /// Returns true if playback started.
    pub(super) fn movie_start(&mut self) -> bool {
        if self.movie.started {
            return false;
        }
        self.movie.paths = intro_movie_paths(&self.game_root);
        if self.movie.paths.is_empty() {
            eprintln!("gta2: no intro movie found");
            self.movie.started = true;
            return false;
        }
        self.movie.started = true;
        self.movie.movie_index = 0;
        self.movie_start_current()
    }

    /// Start the movie that is played now.
    ///
    /// Spawns ffmpeg to decode the movie (the Bink movie of the original
    /// game) into raw RGBA frames piped to stdout.  Returns true if
    /// playback started.
    fn movie_start_current(&mut self) -> bool {
        let path = self
            .movie
            .paths
            .get(self.movie.movie_index)
            .cloned()
            .unwrap_or_default();
        if !path.exists() {
            eprintln!("gta2: intro movie not found: {}", path.display());
            return false;
        }
        self.movie.path = path.clone();
        let (width, height) = probe_movie_size(&path);
        let fps = probe_movie_fps(&path);
        let ffmpeg = find_ffmpeg();
        // The sound of the movie is extracted first, so the picture and the
        // sound start at the same moment: the extraction takes a moment, and
        // the sound would otherwise be ahead of the picture.
        self.start_movie_audio();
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
                eprintln!("gta2: skipping intro movie (cannot run {ffmpeg}: {e})");
                Self::stop_movie_audio(self);
                return false;
            }
        };
        self.movie.playing = true;
        self.movie.finished = false;
        self.movie.frame = None;
        self.movie.child = Some(child);
        // The picture of the last movie stays on the screen until the first
        // frame of this one arrives.
        self.movie.width = width;
        self.movie.height = height;
        self.movie.fps = fps;
        self.movie.frame_index = 0;
        // The first frame is shown at this moment, so the frames keep the
        // frame rate of the movie.
        self.movie.started_at = Instant::now();
        true
    }

    /// Extract the intro movie audio to a temp WAV and play it with afplay.
    /// Degrades gracefully (video still plays) if extraction or afplay fails.
    pub(super) fn start_movie_audio(&mut self) {
        let path = self.movie.path.clone();
        if !path.exists() {
            return;
        }
        // The name has the number of the movie in it, so the movies of a
        // sequence do not use the same file.
        let tmp = std::env::temp_dir().join(format!(
            "gta2_intro_audio_{}_{}.wav",
            std::process::id(),
            self.movie.movie_index
        ));
        let extract = Command::new(find_ffmpeg())
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                &path.to_string_lossy(),
                "-vn",
                "-acodec",
                "pcm_s16le",
                "-ar",
                "44100",
                "-ac",
                "2",
                &tmp.to_string_lossy(),
            ])
            // A movie without a sound is not an error: the picture is played
            // anyway, so the messages of ffmpeg are not interesting.
            .stderr(Stdio::null())
            .status();
        if extract.map(|s| s.success()).unwrap_or(false) {
            let gain = format!("{:.3}", manager_volume(self.settings.cd_vol));
            if let Ok(child) = Command::new("afplay").args(["-v", &gain]).arg(&tmp).spawn() {
                self.movie.audio_child = Some(child);
                self.movie.audio_tmp = Some(tmp);
                return;
            }
        }
        let _ = std::fs::remove_file(&tmp);
    }

    /// Pull the next frame from the ffmpeg child process. On success stores it
    /// in `movie.frame`. Returns true when the movie finished (EOF/error).
    ///
    /// The frames are read at the frame rate of the movie: the raw video of
    /// ffmpeg has no timestamps, so the time of the frame is measured from
    /// the moment the movie started.  A frame that is not due yet is not read
    /// at all - the picture on the screen stays as it is until the next frame
    /// is due.  That keeps the picture and the sound of the movie in step,
    /// even when the game runs at a different frame rate.
    pub(super) fn movie_update(&mut self) -> bool {
        // The time the next frame is due at.
        let due = movie_frame_time(
            self.movie.started_at,
            self.movie.frame_index,
            self.movie.fps,
        );
        if Instant::now() < due {
            // The frame is not due yet: keep the picture on the screen.
            return false;
        }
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
        let read_ok = stdout.read_exact(&mut buf).is_ok();
        if !read_ok {
            // EOF or error — the movie is over.
            let child = self.movie.child.take();
            if let Some(mut c) = child {
                let _ = c.kill();
                let _ = c.wait();
            }
            Self::stop_movie_audio(self);
            self.movie.frame = None;
            // The next movie follows, when there is one: the original game
            // plays `preintro.bik` before the intro.
            self.movie.movie_index += 1;
            if self.movie.movie_index < self.movie.paths.len() && self.movie_start_current() {
                return false;
            }
            self.movie.playing = false;
            self.movie.tex = None;
            return true;
        }
        self.movie.frame_index += 1;
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [self.movie.width as usize, self.movie.height as usize],
            &buf,
        );
        self.movie.frame = Some(image);
        false
    }

    /// Skip the intro movie (ESC/ENTER) — stop playback, go to title screen.
    pub(super) fn movie_skip(&mut self) {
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
    pub(super) fn stop_movie_audio(&mut self) {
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
    pub(super) fn start_menu_music(&mut self) {
        let path = gtaudio_dir(&self.game_root).join(MENU_MUSIC);
        ensure_looping_music(
            &mut self.menu_music_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the menu music afplay process.
    pub(super) fn stop_menu_music(&mut self) {
        stop_music_child(&mut self.menu_music_child);
    }

    /// Start looping the credits music (A.wav) at the CD volume, restarting
    /// afplay when the track reaches its end so the roll keeps playing it.
    pub(super) fn start_credits_music(&mut self) {
        let path = gtaudio_dir(&self.game_root).join(CREDITS_MUSIC);
        ensure_looping_music(
            &mut self.credits_music_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the credits music afplay process.
    pub(super) fn stop_credits_music(&mut self) {
        stop_music_child(&mut self.credits_music_child);
    }

    /// Start looping the city ambience (12.wav) at the CD volume,
    /// restarting afplay when the track reaches its end.
    pub(super) fn start_ambient_music(&mut self) {
        let path = gtaudio_dir(&self.game_root).join(AMBIENT_MUSIC);
        ensure_looping_music(
            &mut self.ambient_music_child,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the city ambience afplay process.
    pub(super) fn stop_ambient_music(&mut self) {
        stop_music_child(&mut self.ambient_music_child);
    }

    /// Stop whichever frontend track is playing so the next update restarts
    /// it at the new CD volume (afplay cannot change a running track's gain).
    pub(super) fn restart_music_at_new_volume(&mut self) {
        self.stop_menu_music();
        self.stop_credits_music();
        self.stop_ambient_music();
        self.stop_radio_preview();
        // The car radio restarts too, so it picks up the new CD volume.
        self.stop_car_radio();
    }

    /// Play the selected radio station on a loop while the audio screen is
    /// open.  The station is music, so it uses the CD volume.
    pub(super) fn start_radio_preview(&mut self) {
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
    pub(super) fn stop_radio_preview(&mut self) {
        stop_music_child(&mut self.radio_preview_child);
    }

    /// React to the player entering or leaving a car: the radio takes over
    /// from the city ambience while driving, and the ambience comes back when
    /// the player gets out.
    pub(super) fn on_car_state_change(&mut self, entered: bool, left: bool) {
        // A train is no car for the radio: climbing into one leaves the city
        // ambience playing and shows no station name, and leaving one has
        // nothing to stop or restart.
        if entered && !self.player_in_train() {
            self.stop_ambient_music();
            self.start_car_radio();
        } else if left && !self.player_in_train() {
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
    pub(super) fn current_car_index(&self) -> Option<usize> {
        self.map_renderer
            .as_ref()
            .and_then(|r| r.player())
            .and_then(|p| p.car_index())
    }

    /// Whether the player rides a train.
    ///
    /// A train is no car for the radio: it has no radio of its own (its
    /// sounds are the engine, the rolling friction, the horn and the
    /// announcer - `sound_obj::ProcessTrainCab_413B90`), so the city
    /// ambience goes on while the player rides and no station name shows.
    pub(super) fn player_in_train(&self) -> bool {
        self.map_renderer
            .as_ref()
            .is_some_and(|r| r.player_in_train())
    }

    /// The radio stations of the cars behind a car that was removed.
    ///
    /// The cars are remembered by their index, so a car that is taken off
    /// the road shifts the indices of all the cars behind it.  The station
    /// of the removed car is gone, the stations of the others move one
    /// place to the front.
    pub(super) fn move_car_radio_stations(&mut self, removed: usize) {
        // The stations of the cars behind the removed one.
        let behind: Vec<(usize, u32)> = self
            .car_radio_stations
            .iter()
            .filter(|(&index, _)| index > removed)
            .map(|(&index, &station)| (index - 1, station))
            .collect();
        // The cars in front keep their station, the station of the removed
        // car is gone and the ones behind move one place to the front.
        self.car_radio_stations.retain(|&index, _| index < removed);
        for (index, station) in behind {
            self.car_radio_stations.insert(index, station);
        }
    }

    /// The radio station assigned to the car the player is driving.
    ///
    /// The first time the player enters a car the station is picked at
    /// random; afterwards the car keeps the station it was given, so
    /// re-entering it resumes the station that was playing.  Returns `None`
    /// when the player is not in a car.
    pub(super) fn assigned_car_station(&mut self) -> Option<u32> {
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
    pub(super) fn get_current_radio_station_name(&self) -> Option<&'static str> {
        let idx = (self.settings.radio_station % RADIO_SELECTION_COUNT) as usize;
        if idx == RADIO_OFF_IDX as usize {
            return None;
        }
        RADIO_STATIONS.get(idx).copied().map(|(_, name)| name)
    }

    /// Whether the car the player is driving is a police or a service
    /// vehicle.
    ///
    /// `sound_obj::IsPoliceOrServiceVehicle_57F090` (`reG2`
    /// `Source/sound_obj.cpp:7917`): the police car, the fire engine, the
    /// ambulance, the SWAT van, the FBI car and the military vehicles.
    pub(super) fn player_car_is_emergency(&self) -> bool {
        self.map_renderer
            .as_ref()
            .and_then(|r| r.player_car_model())
            .is_some_and(crate::cars::models::is_police_or_service_vehicle)
    }

    /// The file of the emergency radio.
    ///
    /// The engine names the file `GTAudio\101A.WAV`; the file of the game is
    /// named `101a.wav`, and a file system that knows the difference
    /// between upper and lower case gets the name of the game.
    fn emergency_radio_path(&self) -> PathBuf {
        let dir = gtaudio_dir(&self.game_root);
        let path = dir.join(EMERGENCY_RADIO_FILE);
        if path.exists() {
            return path;
        }
        dir.join("101a.wav")
    }

    /// Start (or keep) the car radio playing the selected station.
    ///
    /// The radio replaces the city ambience while the player is in a car.
    /// Every station has a transmitter that keeps its playback position up
    /// to date in real time, so the track starts in the middle of the song
    /// and resumes where it was left when the player comes back to it.
    /// "Radio off" (station 11) stops the radio but can still be cycled
    /// through.
    ///
    /// The police and the service vehicles listen to the emergency radio
    /// instead of the music stations
    /// (`sound_obj::ChooseRadioEmitterForVehicle_57E6C0`).
    pub(super) fn start_car_radio(&mut self) {
        // A train has no radio of its own: the city ambience goes on while
        // the player rides one, and no station name shows.
        if self.player_in_train() {
            self.stop_car_radio();
            return;
        }
        if self.player_car_is_emergency() {
            self.start_emergency_radio();
            return;
        }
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
        self.car_radio
            .tune(station, &path, manager_volume(self.settings.cd_vol));
    }

    /// Start the emergency radio of a police or a service vehicle.
    ///
    /// The engine plays the channel 101 (`GTAudio\101A.WAV`) in the cars of
    /// the police and of the services; the station cannot be changed there
    /// (`sound_obj::CycleRadioStation_57EEE0`: "can't change their sucky
    /// radio station ;)").
    fn start_emergency_radio(&mut self) {
        self.car_radio_station = EMERGENCY_RADIO_CHANNEL;
        if self.car_radio_display_station != Some(EMERGENCY_RADIO_CHANNEL) {
            self.car_radio_display_station = Some(EMERGENCY_RADIO_CHANNEL);
            self.radio_station_display_timer = 3.0;
        }
        let path = self.emergency_radio_path();
        self.car_radio.update();
        self.car_radio.tune(
            EMERGENCY_RADIO_CHANNEL,
            &path,
            manager_volume(self.settings.cd_vol),
        );
    }

    /// Stop the car radio.
    ///
    /// The stations keep their broadcast positions, so the player hears the
    /// station where it has got to when they get back in.
    pub(super) fn stop_car_radio(&mut self) {
        self.car_radio.stop();
    }

    /// Cycle the radio station of the car the player is driving by `delta`
    /// stations (wrapping) and start playing the new one.
    ///
    /// The police and the service vehicles listen to the emergency radio
    /// and their station cannot be changed
    /// (`sound_obj::CycleRadioStation_57EEE0`).
    pub(super) fn cycle_car_radio(&mut self, delta: i32) {
        // A train has no radio: there is no station to cycle through.
        if self.player_in_train() {
            return;
        }
        if self.player_car_is_emergency() {
            return;
        }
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
    pub(super) fn cycle_radio_station(&mut self, delta: i32) {
        self.settings.radio_station = next_radio_station(self.settings.radio_station, delta);
        self.stop_radio_preview();
        self.start_radio_preview();
        // Set timer to display the new station name for 3 seconds.
        self.radio_station_display_timer = 3.0;
        self.save_settings();
        self.play_sfx_id(if delta < 0 {
            SfxId::MenuUp
        } else {
            SfxId::MenuDown
        });
    }

    /// Play a sound of the front end at the configured SFX volume.
    ///
    /// The sound comes from the bank of the original game (`fstyle`); when
    /// the bank is not there - an install without the sound banks - the WAV
    /// file the sound was extracted to is played instead.
    ///
    /// The sound is handed to the mixer, so it plays at the same time as
    /// any other; when there is no audio device it is played another
    /// way.  The volume is `settings.sfx_vol`; music and radio have
    /// `settings.cd_vol`.
    pub(super) fn play_sfx_id(&self, id: SfxId) {
        let sound = PlayedSound::FrontEnd(id);
        if let Some(sample) = self.sfx.sample_of(&self.game_root, sound) {
            let gain = sfx_volume(&self.settings);
            if self
                .mixer
                .play_mono(&sample.pcm, sample.sample_rate, gain, 0.0)
            {
                return;
            }
            // No mixer: the sound that was written to a WAV file is the
            // next best thing.
            if let Some(path) = self.sfx.wav_path(&self.game_root, sound) {
                play_wav(&path, self.settings.sfx_vol);
                return;
            }
        }
        // The bank of the original game is not there: the sound that was
        // extracted to a WAV file is the next best thing.
        play_sfx_volume(&self.game_root, id.legacy_name(), self.settings.sfx_vol);
    }

    /// Play a sound of the world: of the city, of the cars or of the peds.
    ///
    /// The sound comes from the bank of the city the player is in (`wil`,
    /// `ste` or `bil`); the banks of the cities share their numbers, so the
    /// same sound is the same sound in every city - only the samples of the
    /// sounds that belong to a city are different in each of them.
    ///
    /// The volume is `settings.sfx_vol`.
    pub(super) fn play_world_sfx(&self, sound: WorldSfx) {
        self.play_world_sfx_volume(sound, 63);
    }

    /// Play a sound of the world with the loudness of the engine.
    ///
    /// The engine plays the sounds of the cars with a loudness of their own
    /// (`sound_obj::HandleCarDoorSounds_4182E0`: the sound of a door has the
    /// volume 50; `sound_obj::HandleHeavyVehicleStopSound_417E30`: the air
    /// brakes have the volume 40).  The loudness of the engine is a number
    /// from 0 to 63; the sound of the world is played with the volume of the
    /// settings (`settings.sfx_vol`) and the loudness of the engine scales
    /// it.
    pub(super) fn play_world_sfx_volume(&self, sound: WorldSfx, volume: u8) {
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        self.play_city_sound(bank, sound.entry(), volume);
    }

    /// Play a sample of the bank of the city by its entry number, with
    /// the loudness of the engine: the ped voices
    /// (`sound_obj::HandlePedVoiceEvent` resolves its events to bank
    /// entries directly).
    pub(super) fn play_city_entry(&self, entry: usize, volume: u8) {
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        self.play_city_sound(bank, entry, volume);
    }

    /// Play a sound of the bank of the city with the loudness of the engine.
    ///
    /// The loudness of the engine is a number from 0 to 63; the sound of the
    /// world is played with the volume of the settings (`settings.sfx_vol`)
    /// and the loudness of the engine scales it.  When there is no audio
    /// device, the sound is written to a WAV file and played another way.
    pub(super) fn play_city_sound(&self, bank: Bank, entry: usize, volume: u8) {
        let played = PlayedSound::City { bank, entry };
        if let Some(sample) = self.sfx.sample_of(&self.game_root, played) {
            let gain = sfx_volume(&self.settings) * (volume.min(63) as f32 / 63.0);
            if self
                .mixer
                .play_mono(&sample.pcm, sample.sample_rate, gain, 0.0)
            {
                return;
            }
            // No mixer: a WAV file is played another way.
            if let Some(path) = self.sfx.wav_path(&self.game_root, played) {
                play_wav(&path, self.settings.sfx_vol);
            }
        }
    }

    /// The sound of the engine of the car of the player.
    ///
    /// The sound of the engine is a loop: it plays while the engine of the
    /// car runs, and its pitch and its loudness follow the speed of the car
    /// (`sound_obj::HandleCarEngineSound_4157C0` and
    /// `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`).
    ///
    /// The sound comes from the bank of the city the player is in (`wil`,
    /// `ste` or `bil`); the banks of the cities share their numbers, so the
    /// same sound is the same sound in every city.  The volume is
    /// `settings.sfx_vol` - music and radio have `settings.cd_vol`.
    ///
    /// `None` means that the engine of the car does not run: the sound
    /// stops then.
    pub(super) fn update_engine_sound(&mut self, sound: Option<crate::cars::engine::EngineSound>) {
        let Some(sound) = sound else {
            // The engine of the car does not run: the sound stops.
            if let Some(engine) = self.engine_voice.take() {
                if let Some(voice) = engine.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = sound.sample.entry();
        // The sound of the engine of the model of the car: when the player
        // takes another car, the sound of the new car plays.  The sample is
        // only read when the sound changes, so a game without an audio
        // device does not read it again and again.
        let restart = self
            .engine_voice
            .as_ref()
            .is_none_or(|engine| engine.entry != entry);
        if restart {
            if let Some(engine) = self.engine_voice.take() {
                if let Some(voice) = engine.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let gain = self.engine_gain(sound.volume);
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.engine_voice = Some(EngineVoice { voice, entry });
        }
        // The pitch and the loudness of the sound follow the speed of the
        // car (`sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`).
        if let Some(engine) = &self.engine_voice {
            if let Some(voice) = &engine.voice {
                voice.set_rate(sound.rate);
                voice.set_gain(self.engine_gain(sound.volume));
            }
        }
    }

    /// The sound of the engine of the car of the player stops while the game
    /// is paused.
    ///
    /// The world is silent behind a menu: the city ambience and the radio of
    /// the car stop there too (`MusicTrack::Paused`), so the engine of the
    /// car stops as well.  The loop starts again when the player resumes the
    /// game.
    pub(super) fn silence_engine_sound(&mut self) {
        if let Some(engine) = self.engine_voice.take() {
            if let Some(voice) = engine.voice {
                voice.stop();
            }
        }
    }

    /// Every sound of the world stops while the game is paused.
    ///
    /// The world is silent behind a menu, and the loops of the world do not
    /// go on: the engine of the car, the horn, the siren, the tyres, the
    /// noise of the cars of the traffic, the cars that burn, the alarms and
    /// the sound objects of the level script.  They come back when the player
    /// resumes the game: the loops are started again from the sounds of the
    /// next tick of the world.
    pub(super) fn silence_world_sounds(&mut self) {
        self.silence_engine_sound();
        if let Some(voice) = self.horn_voice.take().and_then(|horn| horn.voice) {
            voice.stop();
        }
        if let Some(voice) = self.siren_voice.take().and_then(|siren| siren.voice) {
            voice.stop();
        }
        if let Some(voice) = self.skid_voice.take().and_then(|skid| skid.voice) {
            voice.stop();
        }
        if let Some(voice) = self
            .truck_cornering_voice
            .take()
            .and_then(|truck| truck.voice)
        {
            voice.stop();
        }
        if let Some(voice) = self.tank_voice.take().and_then(|tank| tank.voice) {
            voice.stop();
        }
        if let Some(voice) = self.damage_voice.take().and_then(|damage| damage.voice) {
            voice.stop();
        }
        if let Some(voice) = self.alarm_voice.take().and_then(|alarm| alarm.voice) {
            voice.stop();
        }
        for (_, voice) in self.ai_car_voices.drain(..) {
            if let Some(voice) = voice {
                voice.stop();
            }
        }
        for (_, voice) in self.train_voices.drain(..) {
            if let Some(voice) = voice {
                voice.stop();
            }
        }
        for (_, voice) in self.tank_voices.drain(..) {
            if let Some(voice) = voice {
                voice.stop();
            }
        }
        for (_, voice) in self.car_damage_voices.drain(..) {
            if let Some(voice) = voice {
                voice.stop();
            }
        }
        for (_, voice) in self.car_alarm_voices.drain(..) {
            if let Some(voice) = voice {
                voice.stop();
            }
        }
        for (_, voice) in self.car_burning_voices.drain(..) {
            if let Some(voice) = voice {
                voice.stop();
            }
        }
        for (_, voice) in self.script_sound_voices.drain(..) {
            voice.stop();
        }
    }

    /// The horn of the car of the player.
    ///
    /// The horn is a loop: it plays while the driver holds the special key
    /// and it stops when the key comes up (`Car::HandleSpecialInput_441800`,
    /// reG2 `Source/Car.cpp:5030`).  Which horn it is follows the model of
    /// the car (`sound_obj::GetVehicleAudioClass_417BA0`).
    ///
    /// `None` means that the horn is silent: the sound stops then.
    pub(super) fn update_horn_sound(&mut self, sound: Option<crate::cars::horn::HornSound>) {
        let Some(sound) = sound else {
            // The horn is silent: the sound stops.
            if let Some(horn) = self.horn_voice.take() {
                if let Some(voice) = horn.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = sound.sample.entry();
        // The horn of another car is another sound: the voice is started
        // again when the player takes another car.
        let restart = self
            .horn_voice
            .as_ref()
            .is_none_or(|horn| horn.entry != entry);
        if restart {
            if let Some(horn) = self.horn_voice.take() {
                if let Some(voice) = horn.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let gain = self.horn_gain(sound.volume);
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.horn_voice = Some(HornVoice { voice, entry });
        }
    }

    /// The loudness of the horn of a car (0..=1).
    ///
    /// `sound_obj::HandleCarHornSound_415570` (reG2
    /// `Source/sound_obj.cpp:2000`): the horn of a car is quiet (20 of 63),
    /// only the horn of the train cab is loud (127, which the engine clamps
    /// to 63).
    fn horn_gain(&self, volume: u8) -> f32 {
        (volume.min(63) as f32 / 63.0) * sfx_volume(&self.settings)
    }

    /// The sound of the tyres of the car of the player that slip.
    ///
    /// The sound is a loop: it plays while the tyres of the car slip
    /// (`sound_obj::HandleCarTireScrubSound_418720`, reG2
    /// `Source/sound_obj.cpp:3020`).  Its pitch follows the slip and the
    /// surface the car stands on (`sound_obj::
    /// Type_10_HandleCarSkidSound_418940`), its loudness follows the slip of
    /// the wheels.
    ///
    /// `None` means that the tyres do not slip: the sound stops then.
    pub(super) fn update_skid_sound(&mut self, sound: Option<crate::cars::car_sounds::SkidSound>) {
        let Some(sound) = sound else {
            // The tyres do not slip: the sound stops.
            if let Some(skid) = self.skid_voice.take() {
                if let Some(voice) = skid.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::SkiddingRoad.entry() as u8;
        if self
            .skid_voice
            .as_ref()
            .is_none_or(|skid| skid.entry != entry)
        {
            if let Some(skid) = self.skid_voice.take() {
                if let Some(voice) = skid.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                0.0,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.skid_voice = Some(SkidVoice { voice, entry });
        }
        // The pitch and the loudness of the sound follow the slip.
        if let Some(skid) = &self.skid_voice {
            if let Some(voice) = &skid.voice {
                voice.set_rate(sound.rate);
                voice.set_gain(self.car_sound_gain(sound.volume));
            }
        }
    }

    /// The sound of a truck of the player that corners.
    ///
    /// The sound is a loop: it plays while the truck slides
    /// (`sound_obj::HandleTruckCorneringAudio_417FD0`, reG2
    /// `Source/sound_obj.cpp:2765`).
    ///
    /// `None` means that the truck does not slide: the sound stops then.
    pub(super) fn update_truck_cornering_sound(
        &mut self,
        sound: Option<crate::cars::car_sounds::TruckCorneringSound>,
    ) {
        let Some(sound) = sound else {
            // The truck does not slide: the sound stops.
            if let Some(truck) = self.truck_cornering_voice.take() {
                if let Some(voice) = truck.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::ReverseBeep.entry() as u8;
        if self
            .truck_cornering_voice
            .as_ref()
            .is_none_or(|truck| truck.entry != entry)
        {
            if let Some(truck) = self.truck_cornering_voice.take() {
                if let Some(voice) = truck.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                0.0,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.truck_cornering_voice = Some(TruckCorneringVoice { voice, entry });
        }
        if let Some(truck) = &self.truck_cornering_voice {
            if let Some(voice) = &truck.voice {
                voice.set_gain(self.car_sound_gain(sound.volume));
            }
        }
    }

    /// The noise of the cars of the traffic.
    ///
    /// The noise is a loop for every car that drives by itself
    /// (`sound_obj::HandleAICarEngineSound_418190`, reG2
    /// `Source/sound_obj.cpp:2818`): its loudness follows the speed of the
    /// car.  The cars are remembered by their index, so a car that is taken
    /// off the road shifts the indices of the cars behind it.
    pub(super) fn update_ai_car_sounds(
        &mut self,
        sounds: &[(usize, crate::cars::car_sounds::AiCarSound)],
    ) {
        // The cars that are gone: their noise stops.
        self.ai_car_voices.retain(|(index, voice)| {
            if sounds.iter().any(|(car, _)| car == index) {
                true
            } else {
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::NearCarNoise.entry() as u8;
        for (index, sound) in sounds {
            let gain = self.car_sound_gain(sound.volume);
            if let Some((_, voice)) = self.ai_car_voices.iter_mut().find(|(car, _)| car == index) {
                // The car is already heard: only the loudness changes.
                if let Some(voice) = voice {
                    voice.set_gain(gain);
                }
                continue;
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.ai_car_voices.push((*index, voice));
        }
    }

    /// The loops of the trains: the engine and the rolling friction of
    /// every train that drives
    /// (`sound_obj::HandleTrainEngineSound_4140C0`,
    /// `HandleTrainCabRollingFrictionSound_4143A0`).
    ///
    /// The trains are remembered by their index and the sound, like the
    /// cars of the traffic by their index; a train that stands still
    /// (or drives out of hearing) stops its loops.
    pub(super) fn update_train_sounds(
        &mut self,
        sounds: &[crate::renderer::transport::TrainSound],
    ) {
        self.train_voices.retain(|(key, voice)| {
            if sounds
                .iter()
                .any(|sound| (sound.train, sound.entry) == *key)
            {
                true
            } else {
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        for sound in sounds {
            let gain = self.car_sound_gain(sound.volume);
            let key = (sound.train, sound.entry);
            if let Some((_, voice)) = self.train_voices.iter_mut().find(|(k, _)| *k == key) {
                if let Some(voice) = voice {
                    voice.set_gain(gain);
                }
                continue;
            }
            let played = PlayedSound::City {
                bank,
                entry: sound.entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.train_voices.push((key, voice));
        }
    }

    /// The noise of a car of the traffic that was taken off the road.
    ///
    /// The cars are remembered by their index, so a car that is taken off
    /// the road shifts the indices of the cars behind it.
    pub(super) fn move_ai_car_voices(&mut self, removed: usize) {
        let mut voices = std::mem::take(&mut self.ai_car_voices);
        voices.retain_mut(|(index, voice)| {
            if *index == removed {
                // The car is gone: its noise stops.
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            } else {
                if *index > removed {
                    *index -= 1;
                }
                true
            }
        });
        self.ai_car_voices = voices;
        // The tracks of the tanks follow the cars as well.
        let mut voices = std::mem::take(&mut self.tank_voices);
        voices.retain_mut(|(index, voice)| {
            if *index == removed {
                // The car is gone: its tracks stop.
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            } else {
                if *index > removed {
                    *index -= 1;
                }
                true
            }
        });
        self.tank_voices = voices;
        // The sound of the damage of the cars follows the cars as well.
        let mut voices = std::mem::take(&mut self.car_damage_voices);
        voices.retain_mut(|(index, voice)| {
            if *index == removed {
                // The car is gone: its engine stops rattling.
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            } else {
                if *index > removed {
                    *index -= 1;
                }
                true
            }
        });
        self.car_damage_voices = voices;
        // The alarm of the cars follows the cars as well.
        let mut voices = std::mem::take(&mut self.car_alarm_voices);
        voices.retain_mut(|(index, voice)| {
            if *index == removed {
                // The car is gone: its alarm stops.
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            } else {
                if *index > removed {
                    *index -= 1;
                }
                true
            }
        });
        self.car_alarm_voices = voices;
        // The sound of the cars that burn follows the cars as well.
        let mut voices = std::mem::take(&mut self.car_burning_voices);
        voices.retain_mut(|(index, voice)| {
            if *index == removed {
                // The car is gone: its fire is gone too.
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            } else {
                if *index > removed {
                    *index -= 1;
                }
                true
            }
        });
        self.car_burning_voices = voices;
    }

    /// The tracks of the tank of the player.
    ///
    /// The tracks are a loop: they sound while the tank drives
    /// (`sound_obj::HandleTankMovementSound_414C50`, reG2
    /// `Source/sound_obj.cpp:1744`): the loudness of the sound follows the
    /// speed of the tank.
    ///
    /// `None` means that the tank stands still: the sound stops then.
    pub(super) fn update_tank_tracks_sound(
        &mut self,
        sound: Option<crate::cars::car_sounds::TankTracksSound>,
    ) {
        let Some(sound) = sound else {
            // The tank stands still: the sound stops.
            if let Some(tank) = self.tank_voice.take() {
                if let Some(voice) = tank.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::TankTracks.entry() as u8;
        if self
            .tank_voice
            .as_ref()
            .is_none_or(|tank| tank.entry != entry)
        {
            if let Some(tank) = self.tank_voice.take() {
                if let Some(voice) = tank.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                0.0,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.tank_voice = Some(TankVoice { voice, entry });
        }
        if let Some(tank) = &self.tank_voice {
            if let Some(voice) = &tank.voice {
                voice.set_gain(self.car_sound_gain(sound.volume));
            }
        }
    }

    /// The tracks of the tanks of the traffic.
    ///
    /// The tracks are a loop for every tank that drives by itself
    /// (`sound_obj::HandleTankMovementSound_414C50`): the loudness of the
    /// sound follows the speed of the tank.  The tanks are remembered by
    /// their index, so a tank that is taken off the road shifts the indices
    /// of the cars behind it.
    pub(super) fn update_tank_sounds(
        &mut self,
        sounds: &[(usize, crate::cars::car_sounds::TankTracksSound)],
    ) {
        // The tanks that are gone: their tracks stop.
        self.tank_voices.retain(|(index, voice)| {
            if sounds.iter().any(|(car, _)| car == index) {
                true
            } else {
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::TankTracks.entry() as u8;
        for (index, sound) in sounds {
            let gain = self.car_sound_gain(sound.volume);
            if let Some((_, voice)) = self.tank_voices.iter_mut().find(|(car, _)| car == index) {
                // The tank is already heard: only the loudness changes.
                if let Some(voice) = voice {
                    voice.set_gain(gain);
                }
                continue;
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.tank_voices.push((*index, voice));
        }
    }

    /// The loudness of a sound of a car (0..=1).
    ///
    /// The engine plays the sounds of the cars with a loudness from 0 to 63
    /// (`sound_obj::HandleCarTireScrubSound_418720`); the sound of the world
    /// is played with the volume of the settings (`settings.sfx_vol`) and the
    /// loudness of the engine scales it.
    pub(super) fn car_sound_gain(&self, volume: u8) -> f32 {
        sfx_volume(&self.settings) * (volume.min(63) as f32 / 63.0)
    }

    /// The sound of the damage of the car of the player.
    ///
    /// The engine of a car that takes damage rattles (`sound_obj::
    /// HandleCarDamageSound_4174B0`): the sound is a loop, and it plays
    /// while the engine of the car runs and the car takes more damage than
    /// the 16000 - the damage at which the car catches fire.  Its pitch
    /// follows the speed of the car (`sound_obj::
    /// Type_1_6_InitCarEngineOrDamageSound_416260`).
    ///
    /// `None` means that the engine of the car does not rattle: the sound
    /// stops then.
    pub(super) fn update_damage_sound(
        &mut self,
        sound: Option<crate::cars::car_sounds::CarDamageSound>,
    ) {
        let Some(sound) = sound else {
            // The car does not rattle: the sound stops.
            if let Some(damage) = self.damage_voice.take() {
                if let Some(voice) = damage.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::CarDamage.entry() as u8;
        if self
            .damage_voice
            .as_ref()
            .is_none_or(|damage| damage.entry != entry)
        {
            if let Some(damage) = self.damage_voice.take() {
                if let Some(voice) = damage.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                0.0,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.damage_voice = Some(DamageVoice { voice, entry });
        }
        // The pitch and the loudness of the sound follow the speed and the
        // damage of the car.
        if let Some(damage) = &self.damage_voice {
            if let Some(voice) = &damage.voice {
                voice.set_rate(sound.rate);
                voice.set_gain(self.car_sound_gain(sound.volume));
            }
        }
    }

    /// The sound of the alarm of the car of the player.
    ///
    /// The alarm is a loop: it plays while the lights of the car flash
    /// (`sound_obj::HandleCarAlarmSound_417680`).  The model of the car
    /// picks one of the two alarm tones and shifts its pitch
    /// (`sound_obj::Type_3_InitCarAlarmSound_4174C0`).
    ///
    /// `None` means that the alarm is silent: the sound stops then.
    pub(super) fn update_alarm_sound(
        &mut self,
        sound: Option<crate::cars::car_sounds::CarAlarmSound>,
    ) {
        let Some(sound) = sound else {
            // The alarm is silent: the sound stops.
            if let Some(alarm) = self.alarm_voice.take() {
                if let Some(voice) = alarm.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = sound.entry;
        let restart = self
            .alarm_voice
            .as_ref()
            .is_none_or(|alarm| alarm.entry != entry);
        if restart {
            if let Some(alarm) = self.alarm_voice.take() {
                if let Some(voice) = alarm.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let gain = self.car_sound_gain(sound.volume);
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.alarm_voice = Some(AlarmVoice {
                voice,
                entry,
                sample_rate: sample.sample_rate,
            });
        }
        // The pitch of the alarm follows the model of the car, and its
        // loudness falls off with the distance to the player.
        if let Some(alarm) = &self.alarm_voice {
            if let Some(voice) = &alarm.voice {
                voice.set_rate(sound.rate(alarm.sample_rate));
                voice.set_gain(self.car_sound_gain(sound.volume));
            }
        }
    }

    /// The sound of the damage of the other cars.
    ///
    /// The engine plays the sound of the damage of every car of the world
    /// (`sound_obj::HandleCarDamageSound_4174B0`): every car has its own
    /// loop.  The cars are remembered by their index, so a car that is taken
    /// off the road shifts the indices of the cars behind it.
    pub(super) fn update_car_damage_sounds(
        &mut self,
        sounds: &[(usize, crate::cars::car_sounds::CarDamageSound)],
    ) {
        // The cars that are gone: their sound stops.
        self.car_damage_voices.retain(|(index, voice)| {
            if sounds.iter().any(|(car, _)| car == index) {
                true
            } else {
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::CarDamage.entry() as u8;
        for (index, sound) in sounds {
            let gain = self.car_sound_gain(sound.volume);
            if let Some((_, voice)) = self
                .car_damage_voices
                .iter_mut()
                .find(|(car, _)| car == index)
            {
                // The car is already heard: only the pitch and the loudness
                // change.
                if let Some(voice) = voice {
                    voice.set_rate(sound.rate);
                    voice.set_gain(gain);
                }
                continue;
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.car_damage_voices.push((*index, voice));
        }
    }

    /// The sound of the alarm of the other cars.
    ///
    /// The engine plays the alarm of every car of the world whose lights
    /// flash (`sound_obj::HandleCarAlarmSound_417680`): every car has its
    /// own loop.  The cars are remembered by their index, so a car that is
    /// taken off the road shifts the indices of the cars behind it.
    pub(super) fn update_car_alarm_sounds(
        &mut self,
        sounds: &[(usize, crate::cars::car_sounds::CarAlarmSound)],
    ) {
        // The cars that are gone: their alarm stops.
        self.car_alarm_voices.retain(|(index, voice)| {
            if sounds.iter().any(|(car, _)| car == index) {
                true
            } else {
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        for (index, sound) in sounds {
            let gain = self.car_sound_gain(sound.volume);
            let entry = sound.entry;
            if let Some((_, voice)) = self
                .car_alarm_voices
                .iter_mut()
                .find(|(car, _)| car == index)
            {
                // The car is already heard: only the loudness changes.
                if let Some(voice) = voice {
                    voice.set_gain(gain);
                }
                continue;
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            // The pitch of the alarm follows the model of the car, and the
            // model of a car does not change.
            let rate = sound.rate(sample.sample_rate);
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            if let Some(voice) = &voice {
                voice.set_rate(rate);
            }
            self.car_alarm_voices.push((*index, voice));
        }
    }

    /// The sound of the cars that burn.
    ///
    /// The fire of a car is an explosion of the world (`Car::
    /// SpawnDamageFireEffect_43B870`), and the explosion makes the sound of a
    /// burning car (`sound_obj::ProcessOtherObjects`, reG2
    /// `Source/sound_obj.cpp:5606`).  The fire of the engine lives as long
    /// as the car (`explosion_timer::forever_9999`), so the sound of the
    /// burning car does not stop while the car burns: the engine queues it
    /// again and again, and the sound starts over when it is over.  The
    /// rebuild plays it as a loop.
    ///
    /// The cars are remembered by their index, so a car that is taken off
    /// the road shifts the indices of the cars behind it.
    pub(super) fn update_car_burning_sounds(
        &mut self,
        sounds: &[(usize, crate::cars::car_sounds::CarFireSound)],
    ) {
        // The cars that do not burn any more: their sound stops.
        self.car_burning_voices.retain(|(index, voice)| {
            if sounds.iter().any(|(car, _)| car == index) {
                true
            } else {
                if let Some(voice) = voice {
                    voice.stop();
                }
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = WorldSfx::CarBurning.entry() as u8;
        for (index, sound) in sounds {
            let gain = self.car_sound_gain(sound.volume);
            if let Some((_, voice)) = self
                .car_burning_voices
                .iter_mut()
                .find(|(car, _)| car == index)
            {
                // The car is already heard: only the loudness changes.
                if let Some(voice) = voice {
                    voice.set_gain(gain);
                }
                continue;
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.car_burning_voices.push((*index, voice));
        }
    }

    /// The sounds of the sound objects of the level script.
    ///
    /// A sound object of the level lives as long as the level
    /// (`objects::sound_object_type_1_278`), so its sound plays on and on:
    /// `sound_obj::ProcessEffectOnlyObject_41E850` queues it on every tick,
    /// and a one-shot starts over when it is over (`mLoopCount` is 0).  The
    /// rebuild plays it as a loop for as long as the object stands near
    /// enough to the player.
    ///
    /// The objects are remembered by their index, the place the script gives
    /// them, so the loops follow the objects of the level.
    pub(super) fn update_script_sounds(
        &mut self,
        sounds: &[(usize, crate::renderer::ScriptSoundOfTick)],
    ) {
        // The objects that are gone: their sound stops.
        self.script_sound_voices.retain(|(index, voice)| {
            if sounds.iter().any(|(object, _)| object == index) {
                true
            } else {
                voice.stop();
                false
            }
        });
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        for (index, sound) in sounds {
            let gain = self.car_sound_gain(sound.volume);
            let known = self
                .script_sound_voices
                .iter()
                .find(|(object, _)| object == index);
            match known {
                // The object is already heard with the same sound: only the
                // loudness changes.
                Some((_, voice)) if voice.entry == sound.entry => {
                    if let Some(loop_voice) = &voice.voice {
                        loop_voice.set_gain(gain);
                    }
                }
                // The sound of the object changed: the voice starts again.
                Some((_, voice)) => {
                    voice.stop();
                    self.script_sound_voices
                        .retain(|(object, _)| object != index);
                    if self.start_script_sound(bank, *index, sound, gain).is_none() {
                        continue;
                    }
                }
                // The object is heard for the first time.
                None => {
                    if self.start_script_sound(bank, *index, sound, gain).is_none() {
                        continue;
                    }
                }
            }
        }
    }

    /// Start the loop of one sound object of the level script.
    ///
    /// Returns `None` when the bank or the sample of the sound is not there.
    fn start_script_sound(
        &mut self,
        bank: Bank,
        index: usize,
        sound: &crate::renderer::ScriptSoundOfTick,
        gain: f32,
    ) -> Option<()> {
        let played = PlayedSound::City {
            bank,
            entry: sound.entry as usize,
        };
        let sample = self.sfx.sample_of(&self.game_root, played)?;
        let voice = self.mixer.start_loop_mono(
            &sample.pcm,
            sample.sample_rate,
            gain,
            0.0,
            sample.loop_start,
            sample.loop_end,
        );
        // The electric hum of the kind 45 sounds an octave higher
        // (`if (kind == 45) msQueueSample.mRate += msQueueSample.mRate`).
        let rate = if sound.double_rate {
            2 * sample.sample_rate
        } else {
            sample.sample_rate
        };
        if let Some(voice) = &voice {
            voice.set_rate(rate);
        }
        self.script_sound_voices.push((
            index,
            ScriptSoundVoice {
                voice,
                entry: sound.entry,
            },
        ));
        Some(())
    }

    /// The sounds of the objects of the script that play now and then.
    ///
    /// The kinds that play now and then (`gObjSoundDelayKind*`) start their
    /// sound when their delay runs out; the engine keeps its loop going until
    /// the delay runs out again, the rebuild plays the sound once.
    pub(super) fn play_script_sound_events(
        &self,
        events: &[(f32, f32, crate::renderer::ScriptSoundOfTick)],
    ) {
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        for (_, _, sound) in events {
            self.play_city_sound(bank, sound.entry as usize, sound.volume);
        }
    }

    /// The siren of the emergency vehicle of the player.
    ///
    /// The siren is a loop: it plays while the emergency lights of the car
    /// are on (`sound_obj::HandleSirenActivationSound_4178C0`, reG2
    /// `Source/sound_obj.cpp:2377`).  The fire engine and the ambulance play
    /// their siren at nine tenths of the rate of the sound
    /// (`sound_obj::Type_4_InitSirenSound_417A00`).
    ///
    /// `None` means that the siren is silent: the sound stops then.
    pub(super) fn update_siren_sound(&mut self, sound: Option<crate::cars::horn::SirenSound>) {
        let Some(sound) = sound else {
            // The siren is silent: the sound stops.
            if let Some(siren) = self.siren_voice.take() {
                if let Some(voice) = siren.voice {
                    voice.stop();
                }
            }
            return;
        };
        let Some(bank) = self.current_map.sound_bank() else {
            return;
        };
        let entry = sound.sample.entry();
        let restart = self
            .siren_voice
            .as_ref()
            .is_none_or(|siren| siren.entry != entry);
        if restart {
            if let Some(siren) = self.siren_voice.take() {
                if let Some(voice) = siren.voice {
                    voice.stop();
                }
            }
            let played = PlayedSound::City {
                bank,
                entry: entry as usize,
            };
            let Some(sample) = self.sfx.sample_of(&self.game_root, played) else {
                return;
            };
            let gain = self.siren_gain();
            let voice = self.mixer.start_loop_mono(
                &sample.pcm,
                sample.sample_rate,
                gain,
                0.0,
                sample.loop_start,
                sample.loop_end,
            );
            self.siren_voice = Some(SirenVoice {
                voice,
                entry,
                sample_rate: sample.sample_rate,
            });
        }
        // The rate of the siren: the fire engine and the ambulance play it
        // at nine tenths of the rate of the sound.
        if let Some(siren) = &self.siren_voice {
            if let Some(voice) = &siren.voice {
                let rate = if sound.slow {
                    siren.sample_rate * 9 / 10
                } else {
                    siren.sample_rate
                };
                voice.set_rate(rate);
            }
        }
    }

    /// The loudness of the siren (0..=1).
    ///
    /// `sound_obj::HandleSirenActivationSound_4178C0` (reG2
    /// `Source/sound_obj.cpp:2390`): the siren is loud (70, which the engine
    /// clamps to 63), so it is as loud as the loudest sound of the world.
    pub(super) fn siren_gain(&self) -> f32 {
        self.car_sound_gain(63)
    }

    /// The loudness of the sound of the engine (0..=1).
    ///
    /// The engine of the original game plays the sound of the engine at the
    /// volume of the sound (`mnEmittingVolume`, 0..63) and the volume of
    /// the sound effects of the settings (`mSfxVol`, 0..127) - the sound
    /// manager doubles the volume of the sound and hands it to the sound
    /// driver (`sound_obj.cpp:4656`).
    fn engine_gain(&self, volume: u8) -> f32 {
        (volume.min(63) as f32 / 63.0) * sfx_volume(&self.settings)
    }

    /// Play a sound effect by the name of its WAV file.
    ///
    /// The names of the front end lead to the sounds of the bank of the
    /// original game, so the sounds come from there; a name that is not one
    /// of them is played from the file it names.
    ///
    /// The call sites of the game name their sounds already; this is kept
    /// for the call sites that still use the old file names.
    #[allow(dead_code)]
    pub(super) fn play_sfx(&self, name: &str) {
        if let Some(id) = SfxId::ALL
            .iter()
            .copied()
            .find(|sound| sound.legacy_name() == name)
        {
            self.play_sfx_id(id);
            return;
        }
        play_sfx_volume(&self.game_root, name, self.settings.sfx_vol);
    }

    /// Play a voice snippet of the game (`audio/Vocals`) at the configured
    /// SFX volume.
    ///
    /// The snippets are the words the peds of the city say; the pause menu
    /// says "freeze" when it opens.
    pub(super) fn play_vocal(&self, name: &str) {
        let path = vocals_dir(&self.game_root).join(name);
        play_wav(&path, self.settings.sfx_vol);
    }
}
