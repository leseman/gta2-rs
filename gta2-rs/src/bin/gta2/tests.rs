//! Tests for the game binary.
//!
//! Split out of `bin/gta2.rs` so the binary itself stays focused on the
//! implementation; the behaviour under test is unchanged.

use super::*;

// The game data lives next to the `gta2-rs` crate.  Deriving the path
// from the crate directory keeps the tests runnable on any machine
// instead of hard-coding one developer's home directory.
const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../data");
const PLAYER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../player");

#[test]
fn weapons_round_trip_through_save() {
    use gta2_rs::weapons::{PlayerWeapons, WeaponType};

    let mut weapons = PlayerWeapons::new();
    weapons.add_weapon_with_ammo(WeaponType::Pistol, 2);
    weapons.add_weapon_with_ammo(WeaponType::Shotgun, 3);
    weapons.select_next();

    let (saved, current) = capture_weapons(&weapons);
    let mut save = save::SaveGame {
        format: save::SAVE_FORMAT,
        game_version: "test".into(),
        saved_at_unix: 0,
        saved_at: String::new(),
        play: save::SavedPlayMode::Area(0),
        mission: None,
        health: 100,
        armour: 0,
        score: 0,
        clock: 0.0,
        weapons: saved,
        current_weapon: current,
    };

    let restored = restore_weapons(&save);
    assert_eq!(
        restored.weapon(WeaponType::Pistol).unwrap().ammo(),
        weapons.weapon(WeaponType::Pistol).unwrap().ammo()
    );
    assert_eq!(
        restored.weapon(WeaponType::Shotgun).unwrap().ammo(),
        weapons.weapon(WeaponType::Shotgun).unwrap().ammo()
    );
    assert_eq!(restored.current_index(), weapons.current_index());
    assert_eq!(restored.weapon(WeaponType::Smg).unwrap().ammo(), 0);

    // A save with no weapons loads as unarmed.
    save.weapons.clear();
    let empty = restore_weapons(&save);
    assert_eq!(empty.current_index(), -1);
}

#[test]
fn gxt_parses_english_menu_keys() {
    let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
    assert_eq!(gxt.get("play"), Some("PLAY"));
    assert_eq!(gxt.get("options"), Some("OPTIONS"));
    assert_eq!(gxt.get("quit"), Some("QUIT"));
}

#[test]
fn gxt_french_translations() {
    let fr = Gxt::load(Path::new(&format!("{DATA}/f.gxt"))).expect("f.gxt loads");
    assert_eq!(fr.get("play"), Some("JOUER"));
    assert_eq!(fr.get("options"), Some("OPTIONS"));
    assert_eq!(fr.get("quit"), Some("QUITTER"));
}

#[test]
fn gxt_player_menu_keys() {
    let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
    assert_eq!(gxt.get("charctr"), Some("PLAYER"));
    assert_eq!(gxt.get("clrchar"), Some("DELETE PLAYER"));
    assert_eq!(gxt.get("contnue"), Some("CONTINUE"));
    assert_eq!(gxt.get("edtname"), Some("EDIT NAME"));
    assert_eq!(gxt.get("hi_scre"), Some("VIEW HIGH SCORES"));
    assert_eq!(gxt.get("savepos"), Some("RESUME SAVED STATUS"));
    assert_eq!(gxt.get("strtlev"), Some("START PLAY IN AREA"));
    assert_eq!(gxt.get("edtnm_i"), Some("EDIT NAME"));
    assert_eq!(gxt.get("ent_i"), Some("ENTER"));
    assert_eq!(gxt.get("esc_i"), Some("ESC"));
    assert_eq!(gxt.get("bspc_i"), Some("BACKSPACE"));
    assert_eq!(gxt.get("delch_i"), Some("DELETE LETTER"));
}

#[test]
fn gxt_bob_e_frontend_keys() {
    let gxt = Gxt::load(Path::new(&format!("{DATA}/bob_e.gxt"))).expect("bob_e.gxt loads");
    assert_eq!(gxt.get("quit"), Some("Quit"));
    assert_eq!(gxt.get("welcome"), Some("Welcome"));
    assert_eq!(gxt.get("domovie"), Some("Play Movie"));
}

#[test]
fn gxt_missing_file_is_none() {
    let gxt = Gxt::load(Path::new("/nonexistent/data/nope.gxt"));
    assert!(gxt.is_none());
}

#[test]
fn gxt_unknown_magic_is_none() {
    let gxt = Gxt::load(Path::new(&format!("{DATA}/downtown-6p.mmp")));
    assert!(gxt.is_none());
}

/// Bare app state for headless UI tests: no game assets, no movie.
fn test_app() -> GameApp {
    GameApp {
        gxt: Gxt::default(),
        settings: Settings::load(Path::new("gta2.toml")),
        settings_path: PathBuf::from("gta2.toml"),
        game_root: PathBuf::from("."),
        screen: Screen::Title,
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
        player_slots: vec![],
        selected_slot: 0,
        areas: vec![],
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
            path: PathBuf::from("."),
            child: None,
            tex: None,
            width: 0,
            height: 0,
            fps: 0.0,
            audio_child: None,
            audio_tmp: None,
        },
        delete_confirm_slot: 0,
        delete_confirm_back: Screen::Intro,
        delete_confirm_choice: 0,
        started_at: Instant::now(),
        reload_signal: Arc::new(AtomicBool::new(false)),
        high_scores: vec![],
        selected_high_score_area: 0,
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
        map_load_attempted: false,
        player_start: None,
        credits_lines: Vec::new(),
        credits_scroll: 0.0,
        results_scores: Vec::new(),
        results_selected: 0,
        stats_last: GameStats::default(),
        stats_best: GameStats::default(),
        current_score: 0,
        last_frame: Instant::now(),
        frame_dt: 1.0 / 60.0,
        cheat_buffer_pos: 0,
    }
}

/// Run the whole results screen inside a real 640x480 egui frame (with
/// the default fonts) and return (content height, available height).
fn measure_results(play: PlayMode) -> (f32, f32) {
    let mut app = test_app();
    app.current_play = play;
    app.results_scores = vec![
        HighScore {
            name: "ALISDAIR".to_string(),
            score: 50000,
        },
        HighScore {
            name: "JIM".to_string(),
            score: 1234,
        },
        HighScore {
            name: "BOB".to_string(),
            score: 17,
        },
    ];
    let app = std::cell::RefCell::new(app);

    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.screen_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(640.0, 480.0),
    ));

    let mut measured = (0.0f32, 0.0f32);
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let available = ui.available_height();
            let top = ui.cursor().top();
            app.borrow_mut().show_results(ui);
            measured = (ui.cursor().top() - top, available);
        });
    });
    measured
}

#[test]
fn results_screen_fits_640x480() {
    for play in [PlayMode::Area(0), PlayMode::Area(2), PlayMode::Bonus(0)] {
        let (used, available) = measure_results(play);
        assert!(used > 150.0, "{play:?} results rendered almost nothing");
        assert!(
            used <= available,
            "{play:?} results need {used} pt but only {available} pt are available"
        );
    }
}

#[test]
fn screen_transitions() {
    let settings = Settings::load(Path::new("gta2.toml"));
    let _ = settings;
    let mut app = test_app();
    assert_eq!(app.screen, Screen::Title);
    let playing = Screen::Playing;
    assert_ne!(playing, Screen::Intro);
    assert_eq!(playing, Screen::Playing);

    app.results_scores = vec![
        HighScore {
            name: "ALISDAIR".to_string(),
            score: 50000,
        },
        HighScore {
            name: "JIM".to_string(),
            score: 1234,
        },
    ];

    // __run_test_ui takes an `Fn`, so wrap the app to call &mut methods.
    let app = std::cell::RefCell::new(app);

    // Area results: title, top-3 scores and the LAST/BEST stats table.
    app.borrow_mut().current_play = PlayMode::Area(1);
    egui::__run_test_ui(|ui| {
        app.borrow_mut().show_results(ui);
    });

    // Bonus results: stage title, scores and the SCORE line.
    app.borrow_mut().current_play = PlayMode::Bonus(2);
    egui::__run_test_ui(|ui| {
        app.borrow_mut().show_results(ui);
    });
}

#[test]
fn credits_roll_starts_below_screen_and_only_finishes_after_scrolling() {
    // The roll must not be considered finished on the first frame, or the
    // game would exit before a single line is ever drawn.
    assert!(!credits_finished(0.0, 35, 480.0));

    // The first line starts just below the bottom edge of the viewport.
    assert_eq!(
        credits_first_line_y(0.0, 480.0),
        480.0 + CREDITS_LINE_HEIGHT
    );

    // After roughly one line height it is visible on screen.
    let y = credits_first_line_y(CREDITS_LINE_HEIGHT, 480.0);
    assert_eq!(y, 480.0);

    // It finishes only once the whole roll has passed above the top.
    let roll_height = 35.0 * CREDITS_LINE_HEIGHT;
    let end = 480.0 + CREDITS_LINE_HEIGHT + roll_height;
    assert!(!credits_finished(end - 1.0, 35, 480.0));
    assert!(credits_finished(end + 1.0, 35, 480.0));
}

#[test]
fn music_track_switches_between_menu_credits_and_ambient() {
    // The credits roll must use A.wav, never the menu track (D.wav).
    assert_eq!(music_track(Screen::Credits, false), MusicTrack::Credits);
    assert_eq!(music_track(Screen::Title, false), MusicTrack::Menu);
    assert_eq!(music_track(Screen::Results, false), MusicTrack::Menu);
    assert_eq!(music_track(Screen::AudioSetup, false), MusicTrack::Menu);
    assert_eq!(music_track(Screen::LanguageSetup, false), MusicTrack::Menu);
    assert_eq!(music_track(Screen::DisplaySetup, false), MusicTrack::Menu);

    // Areas and bonus stages run the city ambience, including behind the
    // quit-confirmation overlay; results/menus switch back to D.wav.
    assert_eq!(music_track(Screen::Playing, false), MusicTrack::Ambient);
    assert_eq!(music_track(Screen::Pause, false), MusicTrack::Ambient);

    // The intro movie carries its own audio, even over a menu screen.
    assert_eq!(music_track(Screen::Title, true), MusicTrack::None);
    assert_eq!(music_track(Screen::Credits, true), MusicTrack::None);
}

#[test]
fn ambient_track_is_present() {
    let path = Path::new(DATA).join("GTAudio").join(AMBIENT_MUSIC);
    assert!(path.exists(), "missing {}", path.display());
}

#[test]
fn every_radio_station_track_is_present() {
    for (file, name) in RADIO_STATIONS {
        let path = Path::new(DATA).join("GTAudio").join(file);
        assert!(path.exists(), "missing {} for {}", path.display(), name);
    }
}

#[test]
fn audio_is_found_for_both_game_root_layouts() {
    // The game root may be the GTA2 install (with a "data" folder) or the
    // data folder itself.  Both must resolve to the same tracks.
    let data_dir = Path::new(DATA);
    let install_root = data_dir.parent().expect("GTA2 root");

    let via_install = gtaudio_dir(install_root).join("1.wav");
    let via_data = gtaudio_dir(data_dir).join("1.wav");
    assert!(via_install.exists(), "missing {}", via_install.display());
    assert!(via_data.exists(), "missing {}", via_data.display());
    assert_eq!(via_install, via_data);

    // The same goes for the sound effects.
    let sfx_via_install = sfx_dir(install_root).join("sfx_menu_back.wav");
    let sfx_via_data = sfx_dir(data_dir).join("sfx_menu_back.wav");
    assert!(
        sfx_via_install.exists(),
        "missing {}",
        sfx_via_install.display()
    );
    assert!(sfx_via_data.exists(), "missing {}", sfx_via_data.display());
}

#[test]
fn level_files_are_found_for_both_game_root_layouts() {
    // The level script holds the parked cars, so it must be found in
    // either layout.
    let data_dir = Path::new(DATA);
    let install_root = data_dir.parent().expect("GTA2 root");
    for root in [install_root, data_dir] {
        for name in ["ste.sty", "ste.gmp", "ste.scr", "e.gxt", "movie/intro.mp4"] {
            let path = data_file(root, name);
            assert!(
                path.exists(),
                "missing {} for game root {}",
                path.display(),
                root.display()
            );
        }
    }
}

#[test]
fn random_station_is_in_range_and_stable_per_car() {
    let seed = random_seed();
    for car_index in 0..32usize {
        let station = random_station(car_index, seed);
        assert!(
            station < RADIO_STATION_COUNT,
            "station {} out of range for car {}",
            station,
            car_index
        );
        // The same car keeps its station for the whole level.
        assert_eq!(station, random_station(car_index, seed));
    }
    // A different seed gives a different assignment.
    let other = random_station(0, seed ^ 0xFFFF_FFFF_FFFF_FFFF);
    assert!(other < RADIO_STATION_COUNT);
}

#[test]
fn car_radio_assigns_a_station_per_car_and_keeps_it() {
    let mut app = test_app();
    // No car, so no station.
    assert_eq!(app.current_car_index(), None);
    assert_eq!(app.assigned_car_station(), None);

    // Simulate two different cars by seeding the map directly.
    let seed = app.car_radio_seed;
    let first = random_station(0, seed);
    let second = random_station(1, seed);
    app.car_radio_stations.insert(0, first);
    app.car_radio_stations.insert(1, second);

    // Each car keeps the station it was given.
    assert_eq!(app.car_radio_stations[&0], first);
    assert_eq!(app.car_radio_stations[&1], second);
}

#[test]
fn cycling_the_car_radio_wraps_around() {
    // 11 stations + "Radio off" = 12 total options
    let count = RADIO_SELECTION_COUNT;
    for start in 0..count {
        // Step forward past the last option wraps to the first one.
        assert_eq!(next_car_station(start, 1), (start + 1) % count);
        // Step back before the first option wraps to the last one.
        assert_eq!(next_car_station(start, -1), (start + count - 1) % count);
        // A full turn comes back to the same station.
        assert_eq!(next_car_station(start, count as i32), start);
    }
    // The car radio now has "Radio off" (index 11): cycling from station 10 goes to Radio off.
    assert_eq!(next_car_station(RADIO_STATION_COUNT - 1, 1), RADIO_OFF_IDX);
}

/// Build a renderer whose player sits in the parked car `car_index`.
fn renderer_in_car(car_index: usize) -> MapRenderer {
    let sty_bytes = std::fs::read(Path::new(DATA).join("ste.sty")).expect("ste.sty");
    let sty = StyFile::parse(&sty_bytes).expect("style file");
    let mut renderer = MapRenderer::new(sty, None).expect("renderer");
    renderer.set_player(0.0, 0.0, 0.0, 0.0, PlayerSprites::default(), None);
    renderer.brightness = 1.0; // Default brightness.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(car_index));
    renderer
}

/// Wait for the car radio's background cut to start the player.
///
/// The track is cut on a worker thread, so the player process only
/// exists a moment after the radio was tuned in.  Returns whether the
/// radio is playing.
///
/// The deadline is generous: `afplay` has to start a real process, and
/// when the whole test suite runs at once the machine is busy enough for
/// that to take more than a couple of seconds.
fn wait_for_car_radio(app: &mut GameApp) -> bool {
    for _ in 0..500 {
        app.car_radio.update();
        if app.car_radio.playing().is_some() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

#[test]
fn entering_a_car_assigns_a_station_and_starts_the_radio() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(3));
    // The game root as the game is usually started: the data folder.
    app.game_root = PathBuf::from(DATA);

    // The car is known, but no station has been picked yet.
    assert_eq!(app.current_car_index(), Some(3));
    assert!(app.car_radio_stations.is_empty());

    let station = app.assigned_car_station().expect("a station");
    assert!(station < RADIO_STATION_COUNT);
    assert_eq!(app.car_radio_stations.get(&3), Some(&station));

    // The station is remembered, so the car keeps it.
    assert_eq!(app.assigned_car_station(), Some(station));

    // Starting the radio loads the station's track.
    app.start_car_radio();
    assert_eq!(app.car_radio.tuned(), Some(station));
    assert!(
        wait_for_car_radio(&mut app),
        "the car radio must spawn a player process"
    );
    app.stop_car_radio();
    assert!(app.car_radio.playing().is_none());
}

#[test]
fn the_car_radio_replaces_the_city_ambience() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from(DATA);

    // The city ambience plays while the player is on foot.
    app.start_ambient_music();
    assert!(app.ambient_music_child.is_some());

    // Getting into a car stops the ambience and starts the radio.
    app.on_car_state_change(true, false);
    assert!(
        app.ambient_music_child.is_none(),
        "the ambience must not play on top of the car radio"
    );
    assert!(
        wait_for_car_radio(&mut app),
        "the car radio must play while driving"
    );

    // Getting out stops the radio and brings the ambience back.
    app.on_car_state_change(false, true);
    assert!(app.car_radio.playing().is_none());
    assert!(app.ambient_music_child.is_some());
    app.stop_ambient_music();
}

#[test]
fn closing_the_window_stops_every_audio_child() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from(DATA);

    app.start_menu_music();
    app.start_ambient_music();
    app.start_car_radio();
    assert!(app.menu_music_child.is_some());
    assert!(app.ambient_music_child.is_some());
    assert!(wait_for_car_radio(&mut app));

    // The red close button ends the event loop and eframe calls the
    // `on_exit` hook; no screen transition runs, so the hook itself must
    // stop every external player.
    <GameApp as eframe::App>::on_exit(&mut app, None);

    assert!(app.menu_music_child.is_none(), "menu music must stop");
    assert!(app.ambient_music_child.is_none(), "ambience must stop");
    assert!(app.car_radio.playing().is_none(), "car radio must stop");
    assert!(app.credits_music_child.is_none());
    assert!(app.radio_preview_child.is_none());
    assert!(app.movie.child.is_none());
    assert!(app.movie.audio_child.is_none());
}

#[test]
fn cycling_stations_in_a_car_changes_the_playing_track() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from(DATA);
    // Start from a known playable station so the next one is playable too.
    app.car_radio_stations.insert(0, 0);

    app.start_car_radio();
    let first = app.car_radio_station;
    assert_eq!(first, 0);
    assert!(wait_for_car_radio(&mut app));

    // Step to the next station: the track is restarted.
    app.cycle_car_radio(1);
    let second = app.car_radio_station;
    assert_eq!(second, next_car_station(first, 1));
    assert_eq!(app.car_radio.tuned(), Some(second));
    // The car keeps the new station when the player gets out and back in.
    assert_eq!(app.car_radio_stations.get(&0), Some(&second));
    assert!(wait_for_car_radio(&mut app));
    app.stop_car_radio();
}

#[test]
fn the_radio_station_name_timer_expires_while_driving() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    // No GTAudio directory: start_car_radio must not spawn afplay here.
    app.game_root = PathBuf::from("/nonexistent/gta2");

    // Entering the car starts the 3-second name display.
    app.on_car_state_change(true, false);
    assert!((app.radio_station_display_timer - 3.0).abs() < f32::EPSILON);

    // The music manager calls start_car_radio every frame while driving
    // (to keep the track looping); those calls must not restart the
    // display timer.  Mirror show_playing's countdown for four seconds.
    app.frame_dt = 1.0 / 60.0;
    for _ in 0..240 {
        app.start_car_radio();
        if app.radio_station_display_timer > 0.0 {
            app.radio_station_display_timer =
                (app.radio_station_display_timer - app.frame_dt).max(0.0);
        }
    }
    assert_eq!(
        app.radio_station_display_timer, 0.0,
        "the station name must disappear after 3 seconds"
    );
}

#[test]
fn changing_the_car_radio_restarts_the_name_timer() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from("/nonexistent/gta2");

    app.on_car_state_change(true, false);
    app.radio_station_display_timer = 0.1; // Nearly expired.
    app.cycle_car_radio(1);
    assert!(
        (app.radio_station_display_timer - 3.0).abs() < f32::EPSILON,
        "changing stations must show the new name for 3 seconds"
    );
}

/// The radio stations are broadcasts: they start in the middle of a
/// track and keep their position while nobody is listening.
#[test]
fn the_car_radio_starts_in_the_middle_of_the_track() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from(DATA);
    app.car_radio_stations.insert(0, 0);

    let track = gtaudio_dir(&app.game_root).join("1.wav");
    let duration = gta2_rs::radio::wav_duration(&track).expect("a duration");

    app.start_car_radio();
    let position = app.car_radio.position(0, &track);
    assert!(
        position > duration / 3.0 && position < duration * 2.0 / 3.0,
        "the station must start in the middle of the track, got {position} of {duration}"
    );
    app.stop_car_radio();
}

/// Getting out of the car silences the radio, but the station keeps
/// broadcasting: its position carries on.
#[test]
fn the_station_keeps_playing_while_the_player_is_out_of_the_car() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from(DATA);
    app.car_radio_stations.insert(0, 0);
    let track = gtaudio_dir(&app.game_root).join("1.wav");

    app.start_car_radio();
    let before = app.car_radio.position(0, &track);

    // The player gets out: the radio is silent, the station is not.
    app.on_car_state_change(false, true);
    assert!(app.car_radio.playing().is_none());
    std::thread::sleep(std::time::Duration::from_millis(100));
    app.car_radio.update();
    let after = app.car_radio.position(0, &track);
    assert!(
        after > before,
        "the station must keep its position up to date, got {after} after {before}"
    );
    app.stop_ambient_music();
}

/// Switching to another station and back continues the first station
/// where it had got to.
#[test]
fn switching_back_to_a_station_continues_where_it_stopped() {
    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(0));
    app.game_root = PathBuf::from(DATA);
    app.car_radio_stations.insert(0, 0);
    let track = gtaudio_dir(&app.game_root).join("1.wav");

    app.start_car_radio();
    assert!(wait_for_car_radio(&mut app));
    let first = app.car_radio.position(0, &track);

    // Another station ...
    app.cycle_car_radio(1);
    assert!(wait_for_car_radio(&mut app));
    // ... and back again: the first station carries on where it was.
    app.cycle_car_radio(-1);
    assert!(wait_for_car_radio(&mut app));
    let again = app.car_radio.position(0, &track);
    assert!(
        again >= first,
        "the station must carry on where it was, got {again} after {first}"
    );
    app.stop_car_radio();
}

#[test]
fn each_car_gets_its_own_station() {
    let mut app = test_app();
    app.game_root = PathBuf::from(DATA);

    // Two different cars get their own station assignment.
    app.map_renderer = Some(renderer_in_car(0));
    let first = app.assigned_car_station().expect("station");
    app.map_renderer = Some(renderer_in_car(1));
    let second = app.assigned_car_station().expect("station");
    assert!(first < RADIO_STATION_COUNT);
    assert!(second < RADIO_STATION_COUNT);
    assert_eq!(app.car_radio_stations.len(), 2);

    // Going back to the first car resumes its own station.
    app.map_renderer = Some(renderer_in_car(0));
    assert_eq!(app.assigned_car_station(), Some(first));
}

/// End-to-end test on the real "ste" level: walk up to one of the parked
/// cars the script places, get in, and check that the radio starts, that
/// the station can be changed and that the car keeps it.
#[test]
fn the_real_level_plays_the_car_radio() {
    let game_root = PathBuf::from(DATA);
    let (mut renderer, _gmp_map, _start) =
        load_map(&game_root, MapSelection::area(1), false).expect("ste map");
    let cars = renderer.parked_cars_debug();
    assert!(!cars.is_empty(), "the ste level must place parked cars");

    // Put the player next to the first enterable car.
    let car = renderer.parked_cars_debug();
    let (_, x, y, z, _, _, enterable, _, _) = car[0];
    assert!(enterable, "the first parked car must be enterable");
    renderer.set_player(x, y, z, 0.0, PlayerSprites::default(), None);

    let mut app = test_app();
    app.game_root = game_root;

    // Getting in reports the transition and starts the radio.
    let entered = renderer.toggle_car();
    assert_eq!(entered, Some(true));
    app.map_renderer = Some(renderer);
    // Pin the station of the car to the last one before "Radio off", so the
    // cycle below always lands on "Radio off".  The station a car is given
    // is picked at random, so without this the test took that branch only
    // about one time in eleven - and failed when it did, because the radio
    // is silent on "Radio off" by design.
    let car_index = app.current_car_index().expect("the player is in a car");
    app.car_radio_stations
        .insert(car_index, RADIO_STATION_COUNT - 1);
    app.on_car_state_change(entered == Some(true), entered == Some(false));
    assert!(wait_for_car_radio(&mut app), "the radio must play");
    assert!(app.ambient_music_child.is_none(), "no ambience on top");
    let station = app.car_radio_station;
    assert_eq!(station, RADIO_STATION_COUNT - 1);

    // The station can be changed while driving.  "Radio off" is one of the
    // choices the cycle goes through, and the radio is silent on it - that
    // is what it is for.
    app.cycle_car_radio(1);
    assert_eq!(app.car_radio_station, next_car_station(station, 1));
    assert_eq!(app.car_radio_station, RADIO_OFF_IDX);
    assert!(
        app.car_radio.playing().is_none(),
        "radio off must be silent"
    );
    // Cycle on to a station that plays.
    app.cycle_car_radio(1);
    assert_eq!(app.car_radio_station, next_car_station(station, 2));
    assert!(wait_for_car_radio(&mut app));

    // Getting out stops the radio, getting back in resumes the station.
    let left = app.map_renderer.as_mut().unwrap().toggle_car();
    assert_eq!(left, Some(false));
    app.on_car_state_change(false, true);
    assert!(app.car_radio.playing().is_none());
    assert!(app.ambient_music_child.is_some());

    app.stop_ambient_music();
}

#[test]
fn the_intro_movie_fills_the_window_keeping_its_aspect_ratio() {
    let movie = egui::vec2(640.0, 480.0);

    // A window with the same aspect ratio is filled exactly.
    let size = movie_display_size(movie, egui::vec2(640.0, 480.0));
    assert_eq!(size, movie);

    // A wider window: the movie grows until it hits the height, so the
    // aspect ratio is kept and the bars are on the sides.
    let size = movie_display_size(movie, egui::vec2(1280.0, 480.0));
    assert_eq!(size.y, 480.0);
    assert_eq!(size.x, 640.0);

    // A taller window: the movie grows until it hits the width.
    let size = movie_display_size(movie, egui::vec2(640.0, 960.0));
    assert_eq!(size.x, 640.0);
    assert_eq!(size.y, 480.0);

    // Maximising a 4:3 window makes the movie bigger while keeping the
    // 4:3 shape.
    let size = movie_display_size(movie, egui::vec2(1920.0, 1080.0));
    assert_eq!(size.x, 1440.0);
    assert_eq!(size.y, 1080.0);
    let ratio = size.x / size.y;
    assert!((ratio - 4.0 / 3.0).abs() < 0.001, "aspect ratio changed");

    // Shrinking the window shrinks the movie.
    let size = movie_display_size(movie, egui::vec2(320.0, 240.0));
    assert_eq!(size, egui::vec2(320.0, 240.0));
}

#[test]
fn credits_roll_quits_on_any_fresh_input() {
    use egui::{Event, InputState, Key, Modifiers, PointerButton, Pos2};

    let mut input = InputState::default();
    assert!(!skip_pressed(&input), "no input must not quit");

    // Any key press quits the roll.
    input.events = vec![Event::Key {
        key: Key::Space,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
    }];
    assert!(skip_pressed(&input));

    // Auto-repeat from a key held down before the roll started must not
    // skip it (e.g. Enter still held from the in-game quit confirmation).
    input.events = vec![Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: true,
        modifiers: Modifiers::default(),
    }];
    assert!(!skip_pressed(&input));

    // A mouse button also quits.
    input.events = vec![Event::PointerButton {
        pos: Pos2::ZERO,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    }];
    assert!(skip_pressed(&input));
}

#[test]
fn credits_data_has_colored_categories_and_text() {
    let lines = GameApp::credits_data();
    assert!(lines.len() > 20);
    assert!(lines
        .iter()
        .any(|(c, t)| *c == GameApp::CREDIT_GAME && t == "GTA2"));
    assert!(lines
        .iter()
        .any(|(c, t)| *c == GameApp::CREDIT_DEV && t == "Mike Dailly"));
    assert!(lines.iter().any(|(c, _)| *c == GameApp::CREDIT_DEPT));
    assert!(lines.iter().any(|(_, t)| t.contains("1999")));
}

#[test]
fn credits_roll_paints_visible_text() {
    let ctx = egui::Context::default();
    let lines = GameApp::credits_data();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(640.0, 480.0),
    ));
    // Scroll far enough that the first lines are on screen.
    let output = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            GameApp::paint_credits(ui, &lines, 100.0);
        });
    });

    let text_shapes = output
        .shapes
        .iter()
        .filter(|s| matches!(s.shape, egui::epaint::Shape::Text(_)))
        .count();
    assert!(text_shapes > 0, "credits roll should paint text lines");
}

#[test]
fn previous_area_steps_back_and_area_one_repeats() {
    assert_eq!(previous_area(0), 0); // area 1 -> area 1
    assert_eq!(previous_area(1), 0); // area 2 -> area 1
    assert_eq!(previous_area(2), 1); // area 3 -> area 2
}

#[test]
fn play_mode_high_score_blocks() {
    assert_eq!(high_score_area(PlayMode::Area(0)), 0);
    assert_eq!(high_score_area(PlayMode::Area(1)), 1);
    assert_eq!(high_score_area(PlayMode::Area(2)), 2);
    assert_eq!(high_score_area(PlayMode::Bonus(0)), 3); // stage A
    assert_eq!(high_score_area(PlayMode::Bonus(8)), 11); // stage I
}

#[test]
fn bonus_stage_high_scores_have_entries() {
    // Every area/bonus block in hiscores.hsc should be populated.
    for stage in 0..9 {
        let scores = load_high_scores(Path::new(PLAYER).parent().unwrap(), 3 + stage);
        assert!(!scores.is_empty(), "bonus stage {stage} has no scores");
    }
}

#[test]
fn area_selection_maps_to_expected_map_assets() {
    for (area, style, map) in [(0usize, "wil", "wil"), (1, "ste", "ste"), (2, "bil", "bil")] {
        let sel = MapSelection::area(area);
        assert_eq!((sel.style, sel.map), (style, map), "area {area}");
    }
    // Out-of-range values fall back to the first area.
    assert_eq!(
        MapSelection::area(3),
        MapSelection {
            style: "wil",
            map: "wil"
        }
    );
}

/// The mouse steers the player: the pointer position on the map is
/// unprojected onto the ground and the ped turns towards it.
#[test]
fn the_mouse_steers_the_player() {
    let root = Path::new(DATA).parent().expect("game root");
    let sty_data = std::fs::read(root.join("data/wil.sty")).expect("wil.sty");
    let gmp_data = std::fs::read(root.join("data/wil.gmp")).expect("wil.gmp");
    let sty = StyFile::parse(&sty_data).expect("wil.sty parses");
    let pal_data = sty.extract_palette_data();
    let gmp = parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = MapRenderer::new(sty, pal_data).expect("renderer");
    renderer.brightness = 1.0; // Default brightness.
                               // The scripted spawn, with the camera on the player.
    renderer.set_player(159.5, 139.5, 2.0, 0.0, PlayerSprites::default(), Some(&gmp));

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
    let base_input = egui::RawInput {
        screen_rect: Some(screen_rect),
        ..Default::default()
    };

    // The first frame draws the map, so the renderer knows the rectangle
    // of the panel it was drawn into.
    let mut panel = egui::Rect::NOTHING;
    ctx.run(base_input.clone(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            renderer.render(ui, &gmp);
            panel = renderer.screen_rect();
        });
    });
    assert!(panel.width() > 0.0, "the map should have been drawn");

    // The pointer 100 points west of the middle of the panel (which is
    // where the camera, and with it the player, is).
    let pointer = egui::pos2(panel.center().x - 100.0, panel.center().y);
    let input = egui::RawInput {
        events: vec![egui::Event::PointerMoved(pointer)],
        ..base_input
    };

    let mut aim = None;
    ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            renderer.render(ui, &gmp);
            aim = mouse_aim(ui, &renderer);
        });
    });

    let aim = aim.expect("the pointer should give an aim");
    // West of the ped is `Ang16` 270 degrees (the engine counts from
    // the south, counter-clockwise).
    assert!((aim - 270.0).abs() < 2.0, "aim: {aim}");

    // The ped turns towards it.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                aim: Some(aim),
                ..Default::default()
            },
            &gmp,
            1.0 / 30.0,
        );
    }
    let angle = renderer.player_angle().expect("player angle");
    assert!(
        (angle - 270.0).abs() < 1.0,
        "the ped should face the pointer: {angle}"
    );
}

#[test]
fn bonus_selection_maps_to_expected_map_assets() {
    // A..=I -> (style, map).
    let expected = [
        ("wil", "lorne2e"), // A
        ("wil", "lorne2m"), // B
        ("wil", "lorne2h"), // C
        ("ste", "mike1e"),  // D
        ("ste", "mike1m"),  // E
        ("ste", "mike1h"),  // F
        ("bil", "mike2e"),  // G
        ("bil", "mike2m"),  // H
        ("bil", "mike2h"),  // I
    ];
    for (stage, (style, map)) in expected.iter().enumerate() {
        let sel = MapSelection::bonus(stage);
        assert_eq!((sel.style, sel.map), (*style, *map), "stage {stage}");
    }
}

#[test]
fn all_area_and_bonus_maps_load() {
    let game_root = Path::new(DATA).parent().expect("GTA2 root");
    let selections = (0..3)
        .map(MapSelection::area)
        .chain((0..9).map(MapSelection::bonus));
    for sel in selections {
        let (renderer, map, start) = load_map(game_root, sel, true)
            .unwrap_or_else(|e| panic!("{} / {}: {e}", sel.style, sel.map));
        assert!(!renderer.tiles.is_empty(), "{}: no tiles parsed", sel.style);
        assert!(
            map.columns.iter().any(|c| c.is_some()),
            "{}: no map columns",
            sel.map
        );
        let start = start.unwrap_or_else(|| panic!("{}: no PLAYER_PED", sel.map));
        assert!(
            map.ground_z(start.x, start.y).is_some(),
            "{}: player start has no ground",
            sel.map
        );
        assert_eq!(
            renderer.player_position(),
            Some(start.position(&map)),
            "{}: player must spawn at the scripted PLAYER_PED",
            sel.map
        );
    }
}

#[test]
fn settings_load_reads_language_from_toml() {
    let toml = r#"
[option]
language = "f"
text_speed = 3

[video]
lighting = true
gamma = 14
max_frame_rate = true
start_mode = false
full_width = 800
full_height = 600
window_width = 1024
window_height = 768
"#;
    let tmp = std::env::temp_dir().join("gta2_test_french.toml");
    std::fs::write(&tmp, toml).unwrap();
    let s = Settings::load(&tmp);
    assert_eq!(s.language, 'f');
    assert_eq!(s.lighting_mode, LightingMode::Dusk);
    assert_eq!(s.gamma, 14);
    assert!(s.max_frame_rate);
    assert!(!s.start_mode);
    assert_eq!(s.full_width, 800);
    assert_eq!(s.full_height, 600);
    assert_eq!(s.window_width, 1024);
    assert_eq!(s.window_height, 768);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn settings_load_reads_sound_volumes() {
    let toml = r#"
[sound]
cd_vol = 71
sfx_vol = 102
do_3d_sound = false
"#;
    let tmp = std::env::temp_dir().join("gta2_test_sound.toml");
    std::fs::write(&tmp, toml).unwrap();
    let s = Settings::load(&tmp);
    assert_eq!(s.cd_vol, 71);
    assert_eq!(s.sfx_vol, 102);
    let _ = std::fs::remove_file(&tmp);

    // A file without [sound] uses the installer default (127 = full).
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.cd_vol, 127);
    assert_eq!(s.sfx_vol, 127);
}

#[test]
fn settings_load_reads_movement_bindings() {
    let toml = r#"
[control]
"0" = 200
"1" = 208
"2" = 203
"3" = 205
"#;
    let tmp = std::env::temp_dir().join("gta2_test_controls.toml");
    std::fs::write(&tmp, toml).unwrap();
    let s = Settings::load(&tmp);
    assert_eq!(s.move_forward_dik, 200);
    assert_eq!(s.move_backward_dik, 208);
    assert_eq!(s.turn_left_dik, 203);
    assert_eq!(s.turn_right_dik, 205);
    let _ = std::fs::remove_file(&tmp);

    // Missing entries fall back to the arrow keys (DIK_UP/DOWN/LEFT/RIGHT).
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.move_forward_dik, 0x00C8);
    assert_eq!(s.move_backward_dik, 0x00D0);
    assert_eq!(s.turn_left_dik, 0x00CB);
    assert_eq!(s.turn_right_dik, 0x00CD);
}

#[test]
fn radio_station_scrolls_and_wraps() {
    assert_eq!(next_radio_station(0, 1), 1);
    assert_eq!(next_radio_station(0, -1), RADIO_SELECTION_COUNT - 1);
    assert_eq!(next_radio_station(RADIO_SELECTION_COUNT - 1, 1), 0);
    // "Radio off" is the last entry; stepping forward wraps to Head Radio.
    assert_eq!(next_radio_station(RADIO_STATION_COUNT, 1), 0);
    assert_eq!(next_radio_station(RADIO_STATION_COUNT, -1), 10);
}

#[test]
fn volume_percent_matches_engine_range() {
    assert_eq!(volume_percent(0), 0);
    assert_eq!(volume_percent(64), 50);
    assert_eq!(volume_percent(95), 75);
    assert_eq!(volume_percent(127), 100);
    // Out-of-range stored values are clamped for display.
    assert_eq!(volume_percent(200), 100);
}

#[test]
fn manager_volume_maps_127_to_full_gain() {
    assert_eq!(manager_volume(0), 0.0);
    assert_eq!(manager_volume(127), 1.0);
    assert!((manager_volume(71) - 71.0 / 127.0).abs() < 1e-6);
    // Out-of-range stored values clamp like the manager's slider.
    assert_eq!(manager_volume(200), 1.0);
}

#[test]
fn settings_load_defaults_to_english_when_missing() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.language, 'e');
    // The rebuild defaults to TimeBased when no lighting settings exist,
    // vs. the original manager's Dusk default.
    assert_eq!(s.lighting_mode, LightingMode::TimeBased);
    assert_eq!(s.gamma, 10);
}

#[test]
fn settings_reload_applies_new_values() {
    let toml = r#"
[option]
language = "e"
text_speed = 3

[video]
lighting = false
gamma = 20
max_frame_rate = false
start_mode = true
full_width = 1024
full_height = 768
window_width = 640
window_height = 480
"#;
    let tmp = std::env::temp_dir().join("gta2_test_reload.toml");
    std::fs::write(&tmp, toml).unwrap();
    let mut s = Settings::load(&tmp);
    assert_eq!(s.lighting_mode, LightingMode::Noon);
    assert_eq!(s.gamma, 20);

    let toml2 = r#"
[option]
language = "e"
text_speed = 3

[video]
lighting = true
gamma = 5
max_frame_rate = true
start_mode = false
full_width = 1280
full_height = 720
window_width = 640
window_height = 480
"#;
    std::fs::write(&tmp, toml2).unwrap();
    s.reload(&tmp);
    assert_eq!(s.lighting_mode, LightingMode::Dusk);
    assert_eq!(s.gamma, 5);
    assert!(s.max_frame_rate);
    assert!(!s.start_mode);
    assert_eq!(s.full_width, 1280);
    assert_eq!(s.full_height, 720);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn lighting_mode_reads_the_mode_key_and_falls_back_to_the_boolean() {
    let tmp = std::env::temp_dir().join("gta2_test_lighting_mode.toml");

    // The explicit mode key wins over the manager's boolean.
    std::fs::write(
        &tmp,
        "[video]\nlighting = false\nlighting_mode = \"time\"\n",
    )
    .unwrap();
    assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::TimeBased);
    std::fs::write(&tmp, "[video]\nlighting = true\nlighting_mode = \"noon\"\n").unwrap();
    assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Noon);

    // Without the key, the Noon/Dusk boolean is used.
    std::fs::write(&tmp, "[video]\nlighting = false\n").unwrap();
    assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Noon);
    std::fs::write(&tmp, "[video]\nlighting = true\n").unwrap();
    assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Dusk);

    // An unknown mode falls back to the boolean too.
    std::fs::write(&tmp, "[video]\nlighting = true\nlighting_mode = \"??\"\n").unwrap();
    assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::Dusk);

    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn time_based_lighting_switches_at_six_and_eighteen() {
    let noon = LightingMode::Noon;
    let dusk = LightingMode::Dusk;
    let time = LightingMode::TimeBased;

    // Fixed modes ignore the clock.
    assert!(!noon.dusk_at(0.0));
    assert!(!noon.dusk_at(720.0));
    assert!(dusk.dusk_at(0.0));
    assert!(dusk.dusk_at(720.0));

    // Time based: Dusk 18:00–05:59, Noon 06:00–17:59.
    assert!(time.dusk_at(0.0), "midnight is dusk");
    assert!(time.dusk_at(5.0 * 60.0 + 59.0), "05:59 is dusk");
    assert!(!time.dusk_at(6.0 * 60.0), "06:00 is noon");
    assert!(!time.dusk_at(12.0 * 60.0), "midday is noon");
    assert!(!time.dusk_at(17.0 * 60.0 + 59.0), "17:59 is noon");
    assert!(time.dusk_at(18.0 * 60.0), "18:00 is dusk");
    assert!(time.dusk_at(23.0 * 60.0 + 59.0), "23:59 is dusk");
    // The clock wraps around a full day.
    assert!(time.dusk_at(24.0 * 60.0), "the next midnight is dusk again");
}

#[test]
fn lighting_modes_are_in_menu_order() {
    assert_eq!(LightingMode::ALL.len(), 3);
    assert_eq!(LightingMode::ALL[0].label(), "Time based");
    assert_eq!(LightingMode::ALL[1].label(), "Dusk");
    assert_eq!(LightingMode::ALL[2].label(), "Noon");
    for (i, mode) in LightingMode::ALL.iter().enumerate() {
        assert_eq!(mode.index(), i);
        assert_eq!(LightingMode::from_key(mode.key()), Some(*mode));
    }
}

#[test]
fn next_lighting_mode_wraps_through_the_modes() {
    // Menu order: TimeBased (0) -> Dusk (1) -> Noon (2) -> TimeBased (0)
    assert_eq!(
        next_lighting_mode(LightingMode::TimeBased, 1),
        LightingMode::Dusk
    );
    assert_eq!(
        next_lighting_mode(LightingMode::Dusk, 1),
        LightingMode::Noon
    );
    assert_eq!(
        next_lighting_mode(LightingMode::Noon, 1),
        LightingMode::TimeBased
    );
    // And in reverse.
    assert_eq!(
        next_lighting_mode(LightingMode::TimeBased, -1),
        LightingMode::Noon
    );
    assert_eq!(
        next_lighting_mode(LightingMode::Noon, -1),
        LightingMode::Dusk
    );
    assert_eq!(
        next_lighting_mode(LightingMode::Dusk, -1),
        LightingMode::TimeBased
    );
}

#[test]
fn lighting_mode_round_trips_through_save() {
    let tmp = std::env::temp_dir().join("gta2_test_lighting_save.toml");
    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    s.lighting_mode = LightingMode::TimeBased;
    s.save(&tmp).unwrap();
    let text = std::fs::read_to_string(&tmp).unwrap();
    // Both the manager's boolean and the rebuild's mode key are written.
    assert!(text.contains("lighting_mode = \"time\""));
    assert!(text.contains("lighting = true"));
    assert_eq!(Settings::load(&tmp).lighting_mode, LightingMode::TimeBased);
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn gxt_reload_switches_language() {
    let tmp = std::env::temp_dir().join("gta2_test_gxt.toml");
    std::fs::write(
        &tmp,
        r#"
[option]
language = "g"
text_speed = 3
"#,
    )
    .unwrap();

    let mut app = GameApp {
        gxt: Gxt::default(),
        settings: Settings::load(&tmp),
        settings_path: tmp.clone(),
        game_root: PathBuf::from(DATA).parent().unwrap().to_path_buf(),
        screen: Screen::Title,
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
        player_slots: vec![],
        selected_slot: 0,
        areas: vec![],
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
            path: PathBuf::from("."),
            child: None,
            tex: None,
            width: 0,
            height: 0,
            fps: 0.0,
            audio_child: None,
            audio_tmp: None,
        },
        delete_confirm_slot: 0,
        delete_confirm_back: Screen::Intro,
        delete_confirm_choice: 0,
        started_at: Instant::now(),
        reload_signal: Arc::new(AtomicBool::new(false)),
        high_scores: vec![],
        selected_high_score_area: 0,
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
        map_load_attempted: false,
        player_start: None,
        credits_lines: Vec::new(),
        credits_scroll: 0.0,
        results_scores: Vec::new(),
        results_selected: 0,
        stats_last: GameStats::default(),
        stats_best: GameStats::default(),
        current_score: 0,
        last_frame: Instant::now(),
        frame_dt: 1.0 / 60.0,
        cheat_buffer_pos: 0,
    };
    let language = app.settings.language;
    let gxt_path = data_file(&app.game_root, &format!("{}.gxt", language));
    app.gxt = Gxt::load(&gxt_path)
        .or_else(|| Gxt::load(&data_file(&app.game_root, "e.gxt")))
        .unwrap_or_default();

    assert_eq!(app.gxt.get("play"), Some("SPIELEN"));
    assert_eq!(app.gxt.get("quit"), Some("BEENDEN"));

    // Switching language through the same path the language setup screen
    // uses reloads the GXT and persists the choice.
    app.set_language('f');
    assert_eq!(app.gxt.get("play"), Some("JOUER"));
    assert_eq!(app.gxt.get("quit"), Some("QUITTER"));
    assert_eq!(Settings::load(&tmp).language, 'f');

    // Re-selecting the active language is a harmless no-op.
    app.set_language('f');
    assert_eq!(app.gxt.get("play"), Some("JOUER"));
    let _ = std::fs::remove_file(&tmp);
}

#[test]
fn language_setup_offers_the_gxt_languages() {
    // English is the default and every GXT language is offered.
    assert_eq!(DEFAULT_LANGUAGE, 'e');
    let codes: Vec<char> = LANGUAGES.iter().map(|(code, _)| *code).collect();
    let names: Vec<&str> = LANGUAGES.iter().map(|(_, name)| *name).collect();
    assert_eq!(codes, vec!['e', 'f', 'g', 'i', 's']);
    assert_eq!(
        names,
        vec!["English", "French", "German", "Italian", "Spanish"]
    );
    let settings = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(settings.language, DEFAULT_LANGUAGE);
}

#[test]
fn every_offered_language_has_a_loadable_gxt() {
    // Each language in the menu must map to a real, parseable GXT file
    // that carries the standard menu strings.
    for (code, name) in LANGUAGES {
        let path = Path::new(DATA).join(format!("{}.gxt", code));
        assert!(path.exists(), "missing {} for {}", path.display(), name);
        let gxt = Gxt::load(&path)
            .unwrap_or_else(|| panic!("{} ({}) did not parse", path.display(), name));
        assert!(
            gxt.get("play").is_some(),
            "{} has no 'play' translation",
            name
        );
        assert!(
            gxt.get("quit").is_some(),
            "{} has no 'quit' translation",
            name
        );
    }
}

#[test]
fn language_index_finds_the_active_language() {
    assert_eq!(language_index('e'), 0);
    assert_eq!(language_index('f'), 1);
    assert_eq!(language_index('g'), 2);
    assert_eq!(language_index('i'), 3);
    assert_eq!(language_index('s'), 4);
    // Unknown languages fall back to English.
    assert_eq!(language_index('x'), 0);
}

#[test]
fn player_slot_load_from_dat() {
    let slots = load_player_slots(Path::new(PLAYER).parent().unwrap());
    assert_eq!(slots.len(), 8);
    assert_eq!(slots[0].index, 0);
    assert_eq!(slots[0].name, "PLAYER");
    assert!(slots[0].active);
    assert_eq!(slots[1].index, 1);
    assert_eq!(slots[1].name, "JIM");
    assert!(slots[1].active);
    for i in 2..8 {
        assert_eq!(slots[i].index, i);
        assert_eq!(slots[i].name, "");
        assert!(!slots[i].active);
    }
}

#[test]
fn player_slot_label() {
    let gxt = Gxt::load(Path::new(&format!("{DATA}/e.gxt"))).expect("e.gxt loads");
    let slot0 = PlayerSlot {
        index: 0,
        name: "PLAYER".into(),
        active: true,
    };
    assert_eq!(slot0.label(&gxt), "PLAYER");
    let slot1 = PlayerSlot {
        index: 1,
        name: "".into(),
        active: false,
    };
    assert_eq!(slot1.label(&gxt), "Player 1");
    let slot3 = PlayerSlot {
        index: 3,
        name: "BOB".into(),
        active: true,
    };
    assert_eq!(slot3.label(&gxt), "BOB");
    let slot0_empty = PlayerSlot {
        index: 0,
        name: "".into(),
        active: true,
    };
    assert_eq!(slot0_empty.label(&gxt), "PLAYER");
}

#[test]
fn player_slot_save_and_delete() {
    let tmp_dir = std::env::temp_dir().join("gta2_test_player");
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).unwrap();

    let slot = PlayerSlot {
        index: 5,
        name: "TESTER".into(),
        active: true,
    };
    save_player_slot(&tmp_dir, &slot);

    let path = tmp_dir.join("player").join("plyslot5.dat");
    assert!(path.exists());
    let data = std::fs::read(&path).unwrap();
    assert_eq!(data.len(), 126);
    let name = read_ustring(&data, 0);
    assert_eq!(name, "TESTER");

    let slots = load_player_slots(&tmp_dir);
    assert_eq!(slots[5].name, "TESTER");
    assert!(slots[5].active);

    delete_player_slot(&tmp_dir, 5);
    assert!(!path.exists());

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn write_ustring_pads_correctly() {
    let buf = write_ustring("PLAYER", 8);
    assert_eq!(buf.len(), 18);
    assert_eq!(u16::from_le_bytes([buf[0], buf[1]]), b'P' as u16);
    assert_eq!(u16::from_le_bytes([buf[2], buf[3]]), b'L' as u16);
    assert_eq!(u16::from_le_bytes([buf[4], buf[5]]), b'A' as u16);
    assert_eq!(u16::from_le_bytes([buf[10], buf[11]]), b'R' as u16);
    assert_eq!(u16::from_le_bytes([buf[12], buf[13]]), 0);
}

#[test]
fn load_high_scores_from_hsc() {
    let scores = load_high_scores(Path::new(PLAYER).parent().unwrap(), 0);
    assert!(!scores.is_empty());
    // First entry should be ALISDAIR with 50000
    assert_eq!(scores[0].name, "ALISDAIR");
    assert_eq!(scores[0].score, 50000);
}

#[test]
fn radio_stations_match_gtaudio_files() {
    assert_eq!(RADIO_STATION_COUNT, 11);
    assert_eq!(RADIO_SELECTION_COUNT, 12);
    let expected = [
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
    assert_eq!(RADIO_STATIONS, &expected[..]);
    assert_eq!(RADIO_OFF_NAME, "Radio off");

    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.radio_station(), Some(("1.wav", "Head Radio")));
    assert_eq!(s.radio_station_name(), "Head Radio");

    s.radio_station = 10;
    assert_eq!(s.radio_station(), Some(("11.wav", "KGBH")));

    s.radio_station = RADIO_STATION_COUNT; // "Radio off"
    assert_eq!(s.radio_station(), None);
    assert_eq!(s.radio_station_name(), "Radio off");
    assert_eq!(s.radio_station_path(Path::new("/tmp/gta2root")), None);

    s.radio_station = RADIO_SELECTION_COUNT; // wraps to Head Radio
    assert_eq!(s.radio_station(), Some(("1.wav", "Head Radio")));
    assert_eq!(
        s.radio_station_path(Path::new("/tmp/gta2root")),
        Some(Path::new("/tmp/gta2root").join("data/GTAudio/1.wav"))
    );
}
