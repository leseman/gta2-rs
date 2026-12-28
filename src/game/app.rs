//! The game app: the state that the front end and the running game
//! share, the construction of it and the `eframe::App` implementation.
//!
//! The app owns the settings, the menus, the level that is loaded and the
//! music; the screens themselves live in the sibling modules.

use super::*;
use crate::game::credits::CreditsLine;

pub struct GameApp {
    pub(super) gxt: Gxt,
    pub(super) settings: Settings,
    pub(super) settings_path: PathBuf,
    pub(super) game_root: PathBuf,
    /// The folder where the rebuild keeps its own data: the saves of the
    /// player.
    ///
    /// The saves belong to the rebuild, not to the install of the original
    /// game, so they live next to the settings file - in the folder of the
    /// game itself.
    pub(super) save_root: PathBuf,
    pub(super) screen: Screen,
    pub(super) title_selected: usize, // 0=PLAY, 1=OPTIONS, 2=QUIT
    pub(super) options_view: OptionsView,
    pub(super) options_row: usize,
    pub(super) options_capture: Option<usize>,
    /// Selected row on the audio setup screen (0 = music, 1 = sound effects).
    pub(super) audio_row: usize,
    /// Volume changed but not applied yet (waiting for the interaction to end).
    pub(super) audio_music_dirty: bool,
    pub(super) audio_sfx_dirty: bool,
    pub(super) in_options_menu: bool,
    pub(super) pause_row: usize, // 0=Resume game, 1=Play, 2=Options, 3=Quit
    pub(super) intro_selected: usize, // 0=PLAYER, 1=RESUME, 2=HIGH SCORES, 3=START PLAY IN AREA, 4=BONUS STAGE
    pub(super) player_slots: Vec<PlayerSlot>,
    pub(super) selected_slot: usize,
    pub(super) areas: Vec<String>,
    pub(super) area_cursor: usize, // 0..=2 -> START PLAY IN AREA (area 1..3)
    pub(super) current_map: MapSelection, // style/map pair currently loaded
    pub(super) current_play: PlayMode, // area or bonus stage currently being played
    pub(super) bonus_cursor: usize, // 0..=8 -> BONUS STAGE (letter A..I)
    pub(super) edit_name: String,
    pub(super) movie: Movie,
    pub(super) delete_confirm_slot: usize, // player slot pending deletion
    pub(super) delete_confirm_back: Screen, // screen to return to (Intro)
    pub(super) delete_confirm_choice: usize, // 0 = "YEAH!" (delete), 1 = "NO WAY!" (cancel)
    pub(super) started_at: Instant,
    pub(super) reload_signal: Arc<AtomicBool>,
    pub(super) high_scores: Vec<HighScore>,
    pub(super) selected_high_score_area: usize,
    pub(super) menu_music_child: Option<Child>,
    /// afplay process for the credits music (A.wav), if it is running.
    pub(super) credits_music_child: Option<Child>,
    /// afplay process for the in-game city ambience (12.wav), if running.
    pub(super) ambient_music_child: Option<Child>,
    /// afplay process for the radio-station preview on the audio screen.
    pub(super) radio_preview_child: Option<Child>,
    /// The car radio.  Every station has a transmitter that keeps its
    /// playback position up to date in real time, so tuning in picks the
    /// track up where the station has got to.
    pub(super) car_radio: RadioPlayer,
    /// The radio station (0-based into `RADIO_STATIONS`) assigned to each car
    /// the player has entered, keyed by the car's index in the level's parked
    /// car list.  Each car keeps its station for as long as the level is
    /// loaded, so re-entering it resumes the station that was playing.
    pub(super) car_radio_stations: HashMap<usize, u32>,
    /// The radio station (0-based into `RADIO_STATIONS`) currently selected in
    /// the car the player is driving.  Cycled with [ and ].
    pub(super) car_radio_station: u32,
    /// Per-process seed used to pick a radio station for each car.
    pub(super) car_radio_seed: u64,
    /// Timer for displaying the radio station name (in seconds, 3.0 = show for 3 seconds).
    pub(super) radio_station_display_timer: f32,
    /// The station whose name the timer above is currently showing.  Used to
    /// restart the timer only when the station actually changes:
    /// `start_car_radio` is called every frame while driving (to keep the
    /// track looping) and must not restart the display every frame.
    pub(super) car_radio_display_station: Option<u32>,
    pub(super) map_renderer: Option<MapRenderer>,
    pub(super) gmp_map: Option<GmpMap>,
    /// The map of the area that is played, drawn in the pause menu.
    ///
    /// It is built when the area is loaded and is thrown away when the run
    /// ends.
    pub(super) area_map: Option<AreaMap>,
    /// The way the map of the area is drawn.
    pub(super) map_style: MapStyle,
    /// Whether the current area's map has already been loaded (or a load was
    /// attempted), so a missing/broken map does not get re-read every frame.
    pub(super) map_load_attempted: bool,
    /// Scripted player spawn for the loaded level (`PLAYER_PED`), if any.
    pub(super) player_start: Option<PlayerStart>,
    /// Credits roll state.
    pub(super) credits_lines: Vec<CreditsLine>,
    /// Distance the roll has scrolled upward, in points.
    pub(super) credits_scroll: f32,
    /// Wall-clock time of the previous frame.
    pub(super) last_frame: Instant,
    /// Seconds elapsed since the previous frame.
    ///
    /// The game logic must advance with real time, not with egui's
    /// `stable_dt`: that value falls back to 1/60 s whenever the last
    /// frame was more than 1/15 s old, so a game that only repaints a few
    /// times per second would run in slow motion.
    pub(super) frame_dt: f32,
    /// The letters of the cheat code that is being typed.
    pub(super) cheat_buffer: CheatBuffer,
    /// The cheat codes that are on.
    pub(super) cheats: CheatState,
    /// Status message shown at bottom of options screen.
    pub(super) status: String,
    /// Menu navigation stack - ESC pops back one level
    pub(super) menu_stack: Vec<Screen>,
    /// Currently selected item in the active menu
    pub(super) menu_selected: usize,
    /// Whether a game is actually running.  Only a real start/load sets this;
    /// it keeps the frontend from ever dropping into an empty `Playing` screen.
    pub(super) game_active: bool,
    /// Save slot currently being overwritten/loaded/deleted.
    pub(super) pending_save_slot: usize,
    /// A save whose player state is applied once the map has loaded.
    pub(super) pending_load: Option<save::SaveGame>,
    /// Mission dialogue available to read back (empty until missions exist).
    pub(super) briefs: Vec<Brief>,
    /// The bitmap font of the menus, loaded from the front end style file.
    pub(super) menu_font: Option<StyFont>,
    /// The sounds of the game, played from the bank of the original game.
    ///
    /// The bank is read when the first sound is played; the samples are
    /// handed to [`SoundMixer`]; WAV files in the temporary folder of
    /// the system are only a fallback when there is no audio device, and
    /// are removed when the game ends.
    pub(super) sfx: SfxPlayer,
    /// The mixer of the sound effects: many sounds at the same time.
    ///
    /// The sounds of the front end and of the world are played through
    /// it at `settings.sfx_vol`.  Music and radio are not; they have
    /// `settings.cd_vol`.  Without an audio device sounds are played
    /// another way or not at all.
    pub(super) mixer: SoundMixer,
    /// The voice of the engine of the car of the player.
    ///
    /// The sound of the engine is a loop: it plays while the engine of the
    /// car runs, and its pitch and its loudness follow the speed of the car
    /// (`sound_obj::HandleCarEngineSound_4157C0`).
    pub(super) engine_voice: Option<EngineVoice>,
    /// The voice of the horn of the car of the player.
    ///
    /// The horn is a loop: it plays while the driver holds the special key
    /// (`Car::HandleSpecialInput_441800`).
    pub(super) horn_voice: Option<HornVoice>,
    /// The voice of the siren of the emergency vehicle of the player.
    ///
    /// The siren is a loop: it plays while the emergency lights of the car
    /// are on (`sound_obj::HandleSirenActivationSound_4178C0`).
    pub(super) siren_voice: Option<SirenVoice>,
    /// The voice of the tyres of the car of the player that slip.
    ///
    /// The sound is a loop: it plays while the tyres slip
    /// (`sound_obj::HandleCarTireScrubSound_418720`).
    pub(super) skid_voice: Option<SkidVoice>,
    /// The voice of a truck of the player that corners.
    ///
    /// The sound is a loop: it plays while the truck slides
    /// (`sound_obj::HandleTruckCorneringAudio_417FD0`).
    pub(super) truck_cornering_voice: Option<TruckCorneringVoice>,
    /// The voice of the tracks of the tank of the player.
    ///
    /// The tracks are a loop: they sound while the tank drives
    /// (`sound_obj::HandleTankMovementSound_414C50`).
    pub(super) tank_voice: Option<TankVoice>,
    /// The voices of the tracks of the tanks of the traffic: the car and
    /// its voice.
    ///
    /// The tracks of every tank that drives by itself are a loop
    /// (`sound_obj::HandleTankMovementSound_414C50`).  The voice is `None`
    /// when there is no audio device.
    pub(super) tank_voices: Vec<(usize, Option<LoopVoice>)>,
    /// The voices of the cars of the traffic: the car and its voice.
    ///
    /// The noise of every car that drives by itself is a loop
    /// (`sound_obj::HandleAICarEngineSound_418190`).  The voice is `None`
    /// when there is no audio device.
    pub(super) ai_car_voices: Vec<(usize, Option<LoopVoice>)>,
    /// The voices of the trains: the train and the sound, and its voice.
    ///
    /// The engine and the rolling friction of every train are loops
    /// (`sound_obj::HandleTrainEngineSound_4140C0`,
    /// `HandleTrainCabRollingFrictionSound_4143A0`).  The voice is `None`
    /// when there is no audio device.
    pub(super) train_voices: Vec<((usize, u8), Option<LoopVoice>)>,
    /// The voice of the damage of the car of the player.
    ///
    /// The engine of a car that takes damage rattles (`sound_obj::
    /// HandleCarDamageSound_4174B0`): the sound is a loop.
    pub(super) damage_voice: Option<DamageVoice>,
    /// The voice of the alarm of the car of the player.
    ///
    /// The alarm is a loop: it plays while the lights of the car flash
    /// (`sound_obj::HandleCarAlarmSound_417680`).
    pub(super) alarm_voice: Option<AlarmVoice>,
    /// The voices of the damage of the other cars: the car and its voice.
    ///
    /// The engine plays the sound of the damage of every car of the world
    /// (`sound_obj::HandleCarDamageSound_4174B0`).  The voice is `None` when
    /// there is no audio device.
    pub(super) car_damage_voices: Vec<(usize, Option<LoopVoice>)>,
    /// The voices of the alarm of the other cars: the car and its voice.
    ///
    /// The engine plays the alarm of every car of the world whose lights
    /// flash (`sound_obj::HandleCarAlarmSound_417680`).  The voice is `None`
    /// when there is no audio device.
    pub(super) car_alarm_voices: Vec<(usize, Option<LoopVoice>)>,
    /// The voices of the cars that burn: the car and its voice.
    ///
    /// The fire of a car lives as long as the car
    /// (`explosion_timer::forever_9999`), so the sound of a burning car is a
    /// loop that plays while the car burns (`sound_obj::ProcessOtherObjects`).
    /// The voice is `None` when there is no audio device.
    pub(super) car_burning_voices: Vec<(usize, Option<LoopVoice>)>,
    /// The voices of the sound objects of the level script: the object and
    /// its voice.
    ///
    /// A sound object of the level plays its sound for as long as the level
    /// (`objects::sound_object_type_1_278`), and `sound_obj::
    /// ProcessEffectOnlyObject_41E850` queues it on every tick.  The voice is
    /// `None` when there is no audio device.
    pub(super) script_sound_voices: Vec<(usize, ScriptSoundVoice)>,
    /// The pictures of the front end, read once and then kept.
    pub(super) frontend_textures: FrontendTextures,
    /// The path that was typed on the "find the game" screen.
    pub(super) find_game_path: String,
    /// What the last attempt to use that path said.
    pub(super) find_game_status: String,
}

/// egui key → DirectInput scancode (mirrors manager `controls::egui_key_to_dik`).
pub(super) fn egui_key_to_dik(key: egui::Key) -> Option<u16> {
    use egui::Key as K;
    Some(match key {
        K::Escape => 0x01,
        K::Num1 => 0x02,
        K::Num2 => 0x03,
        K::Num3 => 0x04,
        K::Num4 => 0x05,
        K::Num5 => 0x06,
        K::Num6 => 0x07,
        K::Num7 => 0x08,
        K::Num8 => 0x09,
        K::Num9 => 0x0A,
        K::Num0 => 0x0B,
        K::Minus => 0x0C,
        K::Equals => 0x0D,
        K::Backspace => 0x0E,
        K::Tab => 0x0F,
        K::Q => 0x10,
        K::W => 0x11,
        K::E => 0x12,
        K::R => 0x13,
        K::T => 0x14,
        K::Y => 0x15,
        K::U => 0x16,
        K::I => 0x17,
        K::O => 0x18,
        K::P => 0x19,
        K::OpenBracket => 0x1A,
        K::CloseBracket => 0x1B,
        K::Enter => 0x1C,
        K::A => 0x1E,
        K::S => 0x1F,
        K::D => 0x20,
        K::F => 0x21,
        K::G => 0x22,
        K::H => 0x23,
        K::J => 0x24,
        K::K => 0x25,
        K::L => 0x26,
        K::M => 0x32,
        K::Semicolon => 0x27,
        K::Quote => 0x28,
        K::Backtick => 0x29,
        K::Backslash => 0x2B,
        K::Z => 0x2C,
        K::X => 0x2D,
        K::C => 0x2E,
        K::V => 0x2F,
        K::B => 0x30,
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
pub(super) fn dik_pressed(ui: &egui::Ui, dik: u16) -> bool {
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

/// True while a key mapped to `dik` is held down - or was pressed in this
/// frame.
///
/// A quick tap can be pressed *and* released between two frames, and then
/// egui's `keys_down` is empty again.  The original game polls the
/// keyboard, so such a tap still moves the ped; the press event is
/// therefore checked as well.
pub(super) fn dik_down(ui: &egui::Ui, dik: u16) -> bool {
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
                            key, pressed: true, ..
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
pub(super) fn mouse_aim(ui: &egui::Ui, renderer: &MapRenderer) -> Option<f32> {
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
pub(super) fn skip_pressed(input: &egui::InputState) -> bool {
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

impl GameApp {
    pub fn new(settings_path: &Path, game_root: &Path) -> Self {
        let settings = Settings::load(settings_path);
        let language = settings.language;

        // The data of the original game is not part of this repository: when
        // it cannot be found, the game asks where the game is installed.
        let data_found = has_game_data(game_root);
        let find_game_path = first_guess(game_root);

        let gxt_path = data_file(game_root, &format!("{}.gxt", language));
        let gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&data_file(game_root, "e.gxt")))
            .unwrap_or_default();

        let player_slots = load_player_slots(game_root);

        let areas: Vec<String> = vec![
            "1".to_string(),
            "2".to_string(),
            "3".to_string(),
            "A".to_string(),
            "B".to_string(),
            "C".to_string(),
            "D".to_string(),
            "E".to_string(),
            "F".to_string(),
            "G".to_string(),
            "H".to_string(),
            "I".to_string(),
        ];

        let reload_signal = Arc::new(AtomicBool::new(false));
        flag::register(
            signal_hook::consts::signal::SIGUSR1,
            Arc::clone(&reload_signal),
        )
        .expect("failed to register SIGUSR1 handler");

        // The saves of the rebuild live next to the settings file, so they
        // are in the folder of the game itself and not in the install of
        // the original game.
        let save_root = settings_path
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf();

        let selected_high_score_area = 0;
        let high_scores = load_high_scores(game_root, selected_high_score_area);

        GameApp {
            gxt,
            settings,
            settings_path: settings_path.to_path_buf(),
            game_root: game_root.to_path_buf(),
            save_root,
            screen: if data_found {
                Screen::Title
            } else {
                Screen::FindGame
            },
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
            menu_font: None,
            sfx: SfxPlayer::new(),
            mixer: SoundMixer::new(),
            engine_voice: None,
            horn_voice: None,
            siren_voice: None,
            skid_voice: None,
            truck_cornering_voice: None,
            tank_voice: None,
            tank_voices: Vec::new(),
            ai_car_voices: Vec::new(),
            train_voices: Vec::new(),
            damage_voice: None,
            alarm_voice: None,
            car_damage_voices: Vec::new(),
            car_alarm_voices: Vec::new(),
            car_burning_voices: Vec::new(),
            script_sound_voices: Vec::new(),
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
                path: PathBuf::new(),
                paths: Vec::new(),
                movie_index: 0,
                child: None,
                tex: None,
                width: 0,
                height: 0,
                fps: 0.0,
                frame_index: 0,
                started_at: Instant::now(),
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
            area_map: None,
            map_style: MapStyle::Surfaces,
            map_load_attempted: false,
            player_start: None,
            credits_lines: Vec::new(),
            credits_scroll: 0.0,
            last_frame: Instant::now(),
            frame_dt: 1.0 / 60.0,
            cheat_buffer: CheatBuffer::default(),
            cheats: CheatState::default(),
            frontend_textures: FrontendTextures::new(),
            find_game_path,
            find_game_status: String::new(),
        }
    }

    pub(super) fn label(&self, key: &str, fallback: &str) -> String {
        self.gxt.get(key).unwrap_or(fallback).to_string()
    }

    /// The bitmap font of the menus.
    ///
    /// The menu font is the font of the front end style file `fstyle.sty`:
    /// font 4 is white and font 5 holds the same glyphs in red, which the
    /// engine draws the selected entry of a menu with.  It is loaded the
    /// first time a menu draws a label.
    pub(super) fn menu_font(&mut self) -> Option<&mut StyFont> {
        if self.menu_font.is_none() {
            self.menu_font = load_menu_font(&self.game_root);
        }
        self.menu_font.as_mut()
    }

    /// Display name for a DIK scancode.
    pub(super) fn dik_name(&self, dik: u16) -> Option<String> {
        let k = dik & 0x7FFF;
        if k == 0 || k > 0xD3 {
            return None;
        }
        const TABLE: [&str; 0x3B] = [
            "",
            "Esc",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            "8",
            "9",
            "0",
            "-",
            "=",
            "Backspace",
            "Tab",
            "Q",
            "W",
            "E",
            "R",
            "T",
            "Y",
            "U",
            "I",
            "O",
            "P",
            "[",
            "]",
            "Enter",
            "L Ctrl",
            "A",
            "S",
            "D",
            "F",
            "G",
            "H",
            "J",
            "K",
            "L",
            ";",
            "'",
            "`",
            "L Shift",
            "\\",
            "Z",
            "X",
            "C",
            "V",
            "B",
            "N",
            "M",
            ",",
            ".",
            "/",
            "R Shift",
            "Num *",
            "L Alt",
            "Space",
            "Caps Lock",
        ];
        if k <= 0x3A {
            let n = TABLE[k as usize];
            return if n.is_empty() { None } else { Some(n.into()) };
        }
        if (0x3B..=0x45).contains(&k) {
            return None;
        }
        const SW1: [&str; 14] = [
            "Scroll Lock",
            "Num 7",
            "Num 8",
            "Num 9",
            "Num -",
            "Num 4",
            "Num 5",
            "Num 6",
            "Num +",
            "Num 1",
            "Num 2",
            "Num 3",
            "Num 0",
            "Num .",
        ];
        if (0x46..=0x53).contains(&k) {
            return Some(SW1[(k - 0x46) as usize].into());
        }
        if k == 0xC7 {
            return Some("Home".into());
        }
        if k == 0xC8 {
            return Some("Arrow Up".into());
        }
        if k == 0xC9 {
            return Some("Page Up".into());
        }
        if k == 0xCB {
            return Some("Arrow Left".into());
        }
        if k == 0xCD {
            return Some("Arrow Right".into());
        }
        if k == 0xCF {
            return Some("End".into());
        }
        if k == 0xD0 {
            return Some("Arrow Down".into());
        }
        if k == 0xD1 {
            return Some("Page Down".into());
        }
        if k == 0xD2 {
            return Some("Insert".into());
        }
        if k == 0xD3 {
            return Some("Delete".into());
        }
        None
    }

    /// Persist control bindings (and other settings) to gta2.toml.
    pub(super) fn save_settings(&mut self) {
        match self.settings.save(&self.settings_path) {
            Ok(()) => {}
            Err(e) => {
                self.status = format!("save FAILED: {e}");
            }
        }
    }

    pub(super) fn screen_mode_label(&self) -> &'static str {
        if self.settings.start_mode {
            "Window"
        } else {
            "Full Screen"
        }
    }

    /// Bring the Rust Manager to the front, or spawn it if it is not running.
    pub(super) fn open_manager(&self) {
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
    pub(super) fn reload_gxt(&mut self) {
        let gxt_path = data_file(&self.game_root, &format!("{}.gxt", self.settings.language));
        self.gxt = Gxt::load(&gxt_path)
            .or_else(|| Gxt::load(&data_file(&self.game_root, "e.gxt")))
            .unwrap_or_default();
    }

    /// Select `code` as the active language: reload its GXT strings and persist
    /// the choice.  A no-op if it is already selected.
    pub(super) fn set_language(&mut self, code: char) {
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
    pub(super) fn apply_lighting_mode(&mut self) {
        if let Some(renderer) = self.map_renderer.as_mut() {
            renderer.lighting = self.settings.lighting_mode.dusk_at(renderer.clock);
        }
    }

    /// Select `mode` as the gameplay lighting, apply it live and persist it.
    /// A no-op if it is already selected.
    pub(super) fn set_lighting_mode(&mut self, mode: LightingMode) {
        if self.settings.lighting_mode == mode {
            return;
        }
        self.settings.lighting_mode = mode;
        self.apply_lighting_mode();
        self.save_settings();
    }

    /// Apply the current gamma/brightness setting to the renderer.
    pub(super) fn apply_brightness(&mut self) {
        if let Some(renderer) = self.map_renderer.as_mut() {
            renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
        }
    }

    /// Apply the current field-of-view setting to the renderer: the cap of
    /// the automatic field of view, in multiples of the classic 640-wide
    /// view (the setting is stored in tenths).
    pub(super) fn apply_field_of_view(&mut self) {
        if let Some(renderer) = self.map_renderer.as_mut() {
            renderer.set_field_of_view(self.settings.field_of_view as f32 / 10.0);
        }
    }

    /// Apply the current text speed setting to the renderer: how long a
    /// brief stays on screen (1 slow … 5 fast).
    pub(super) fn apply_text_speed(&mut self) {
        if let Some(renderer) = self.map_renderer.as_mut() {
            renderer.text_speed = self.settings.text_speed;
        }
    }

    /// Check whether the manager signaled a settings reload (SIGUSR1) and, if
    /// so, re-read the settings file and GXT. Returns true if reloaded.
    pub(super) fn maybe_reload_settings(&mut self) -> bool {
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

    /// The music and the sounds of the game follow the screen and the state
    /// of the game.
    ///
    /// The city ambience and the radio of the car play while the game runs.
    /// A menu over the running game pauses the world: the ambience, the
    /// radio and the engine of the car of the player stop there, and they
    /// come back when the player resumes the game.
    pub(super) fn update_the_music(&mut self, track: MusicTrack) {
        match track {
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
                // The game is running: the city ambience replaces all
                // frontend music, but while the player is driving the car
                // radio takes over.  A train is no car for the radio: it has
                // none of its own, so riding one keeps the city ambience.
                self.stop_menu_music();
                self.stop_credits_music();
                self.stop_radio_preview();
                if self.current_car_index().is_some() && !self.player_in_train() {
                    self.stop_ambient_music();
                    // Restarts afplay if it has exited (looping).
                    self.start_car_radio();
                } else {
                    // On foot or on a train: no radio, just the city ambience.
                    self.stop_car_radio();
                    self.start_ambient_music();
                }
            }
            MusicTrack::Paused => {
                // The game is paused behind the menu: the world is silent.
                // The city ambience and the radio of the car come back when
                // the player resumes the game.
                self.stop_menu_music();
                self.stop_credits_music();
                self.stop_ambient_music();
                // Every sound of the world stops as well: the world is silent
                // while the game is paused, and the loops come back when
                // the player resumes the game.
                self.silence_world_sounds();
                // The transmitter of the station stops as well, so the radio
                // does not jump ahead while the game is paused.
                self.car_radio.pause();
                self.stop_car_radio();
                if self.screen == Screen::AudioSetup {
                    // The audio screen still previews the radio station.
                    self.start_radio_preview();
                } else {
                    self.stop_radio_preview();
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
    }
}

impl eframe::App for GameApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // The context is a handle that can be cloned, so the ui can be
        // borrowed while the screen is drawn.
        let ctx = ui.ctx().clone();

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
            let skip =
                ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter));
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
        if !skip_movie
            && !self.movie.started
            && self.screen == Screen::Title
            && self.settings.do_play_movie
        {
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
        // The menus of a running game keep the music of the game.
        self.update_the_music(music_track(
            self.screen,
            self.movie.playing,
            self.game_active,
        ));

        // The front end has no margin, so the whole window is the 640x480
        // design space of the front end and the pictures of the background
        // and the text of the menus line up.  The game and the movie keep
        // their own frame.
        let frame = self.panel_frame(&ctx);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            // A new frame of the movie is uploaded to its texture.
            self.upload_movie_frame(ui);
            if self.movie.playing {
                if let Some(tex) = self.movie.tex.as_ref() {
                    // The movie fills the window, keeping its aspect ratio: a
                    // resized (e.g. maximised) window makes it bigger.
                    let available = ui.available_rect_before_wrap();
                    let size = movie_display_size(tex.resolution_vec2(), available.size());
                    let rect = egui::Rect::from_center_size(available.center(), size);
                    // The bars around the movie are black.
                    ui.painter_at(available)
                        .rect_filled(available, 0.0, egui::Color32::BLACK);
                    egui::Image::new((tex.id(), size)).paint_at(ui, rect);
                }
            } else {
                // The picture of the front end is drawn first, so the menus
                // and the dialogs are on top of it.
                self.paint_frontend_background(ui);
                // The original draws the texts of a menu on the black
                // right half of the picture behind them.
                self.with_menu_ui(ui, |app, ui| app.show_screen(ui, &ctx));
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

impl GameApp {
    /// The frame of the panel the screen is drawn in.
    ///
    /// The front end has no margin, so the whole window is the 640x480
    /// design space of the front end and the pictures of the background and
    /// the text of the menus line up.  The game fills the window as well,
    /// so the panel of the map inside it gets the same room as the window.
    /// The movie keeps the frame of egui.
    pub(super) fn panel_frame(&self, ctx: &egui::Context) -> egui::Frame {
        let front_end = self.screen != Screen::Playing && !self.movie.playing;
        if front_end {
            egui::Frame::NONE.fill(egui::Color32::BLACK)
        } else if self.screen == Screen::Playing && !self.movie.playing {
            egui::Frame::NONE
        } else {
            egui::Frame::central_panel(&ctx.global_style())
        }
    }

    /// Upload the new frame of the movie to its texture.
    ///
    /// The frame is taken away from the state, so the picture is only
    /// uploaded when a new one has arrived - not in every frame of the game.
    fn upload_movie_frame(&mut self, ui: &egui::Ui) {
        let Some(frame) = self.movie.frame.take() else {
            return;
        };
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
    }

    /// Draw the screen that is shown.
    fn show_screen(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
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
            Screen::Stats => self.show_stats(ui),
            Screen::AreaMap => self.show_area_map(ui),
            Screen::DeleteConfirm => self.show_delete_confirm(ui),
            Screen::Credits => self.show_credits(ui, ctx),
            Screen::FindGame => self.show_find_game(ui),
        }
    }
}
