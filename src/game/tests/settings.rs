//! The tests of the settings of the game and of the options of the menus.

use super::common::*;
use crate::game::*;

/// The saves live in the folder of the game, not in the install of the
/// original game.
///
/// The saves belong to the player of the rebuild, so they are written next
/// to the settings file - in the folder of the game itself.
#[test]
fn the_saves_live_next_to_the_settings_file() {
    let base = std::env::temp_dir().join(format!("gta2-save-root-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("the folder");
    let settings_path = base.join("gta2.toml");

    // The install of the original game is somewhere else.
    let install = base.join("GTA2");
    std::fs::create_dir_all(install.join("data")).expect("the install");
    let app = GameApp::new(&settings_path, &install);
    assert_eq!(app.save_root, base);

    // The slot is in the folder of the game, not in the install.
    let path = save::slot_path(&app.save_root, 0);
    assert!(path.starts_with(&base), "{path:?}");
    assert!(!path.starts_with(&install), "{path:?}");

    let _ = std::fs::remove_dir_all(&base);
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
        game_root: game_root(),
        save_root: tmp.parent().unwrap_or(Path::new(".")).to_path_buf(),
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
        find_game_path: String::new(),
        find_game_status: String::new(),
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
        let path = data_dir().as_path().join(format!("{}.gxt", code));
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
    let slots = load_player_slots(game_root().as_path());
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
    let gxt = Gxt::load(data_dir().join("e.gxt").as_path()).expect("e.gxt loads");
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
    let scores = load_high_scores(game_root().as_path(), 0);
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

#[test]
fn settings_roundtrip_through_toml() {
    let dir = settings_tmp_dir("roundtrip");
    let path = dir.join("gta2.toml");

    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    s.language = 'f';
    s.gamma = 17;
    s.field_of_view = 30;
    s.cd_vol = 40;
    s.sfx_vol = 90;
    s.lighting_mode = LightingMode::Dusk;
    s.move_forward_dik = 0x11;
    s.radio_station = 3;
    s.save(&path).unwrap();

    let loaded = Settings::load(&path);
    assert_eq!(loaded.language, 'f');
    assert_eq!(loaded.gamma, 17);
    assert_eq!(loaded.field_of_view, 30);
    assert_eq!(loaded.cd_vol, 40);
    assert_eq!(loaded.sfx_vol, 90);
    assert_eq!(loaded.lighting_mode, LightingMode::Dusk);
    assert_eq!(loaded.move_forward_dik, 0x11);
    assert_eq!(loaded.radio_station, 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_control_defaults_match_gta2_install_reg() {
    // gta2_install.reg Control section, value order "0".."11" (original).
    // The game configures the slots it uses: 0..3 (movement), 4 (attack),
    // 6 (jump), 7/8 (weapons) and the rebuild's radio slots 12/13.
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.move_forward_dik, 0xC8); // Up
    assert_eq!(s.move_backward_dik, 0xD0); // Down
    assert_eq!(s.turn_left_dik, 0xCB); // Left
    assert_eq!(s.turn_right_dik, 0xCD); // Right
    assert_eq!(s.attack_dik, 0x1D); // L Ctrl
    assert_eq!(s.jump_dik, 0x39); // Space
    assert_eq!(s.prev_weapon_dik, 0x2C); // Z
    assert_eq!(s.next_weapon_dik, 0x2D); // X
    assert_eq!(s.radio_prev_dik, 0x1A); // '['
    assert_eq!(s.radio_next_dik, 0x1B); // ']'
}

#[test]
fn settings_partial_control_section_uses_defaults() {
    let s = settings_from_toml("partial_control", "[option]\nlanguage = 's'\n");
    assert_eq!(s.language, 's');
    // The missing [control] section falls back to the defaults.
    assert_eq!(s.move_forward_dik, 0xC8);
    assert_eq!(s.jump_dik, 0x39);
    assert_eq!(s.radio_next_dik, 0x1B);
}

#[test]
fn settings_sound_defaults_match_installer_seeding() {
    // reg_open_section create=1 seeds CDVol/SFXVol = 0x7f (notes §5.3).
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.cd_vol, 0x7f);
    assert_eq!(s.sfx_vol, 0x7f);
}

#[test]
fn settings_partial_sound_section_uses_installer_defaults() {
    let s = settings_from_toml("partial_sound", "[sound]\nsfx_vol = 40\n");
    assert_eq!(s.sfx_vol, 40);
    assert_eq!(s.cd_vol, 0x7f); // missing value -> installer default
}

#[test]
fn settings_legacy_lighting_boolean_is_honoured() {
    // The original's Noon/Dusk switch is the [video] lighting boolean.
    let s = settings_from_toml("lighting_false", "[video]\nlighting = false\n");
    assert_eq!(s.lighting_mode, LightingMode::Noon);
    let s = settings_from_toml("lighting_true", "[video]\nlighting = true\n");
    assert_eq!(s.lighting_mode, LightingMode::Dusk);
}

#[test]
fn settings_gamma_defaults_to_10_and_parses() {
    // absent [video] gamma key => default 10 (FUN_00409E63)
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.gamma, 10);
    let s = settings_from_toml("gamma", "[video]\ngamma = 5\n");
    assert_eq!(s.gamma, 5);
}

#[test]
fn settings_field_of_view_defaults_to_2_5x_and_clamps() {
    // absent [video] field_of_view key => the default 25 (2.5x)
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.field_of_view, 25);
    let s = settings_from_toml("fov", "[video]\nfield_of_view = 40\n");
    assert_eq!(s.field_of_view, 40);
    // The setting is stored in tenths and clamped to the 1.0x..4.0x range.
    let s = settings_from_toml("fov_low", "[video]\nfield_of_view = 1\n");
    assert_eq!(s.field_of_view, 10);
    let s = settings_from_toml("fov_high", "[video]\nfield_of_view = 99\n");
    assert_eq!(s.field_of_view, 40);
}

#[test]
fn settings_start_mode_defaults_to_windowed() {
    // absent [video] start_mode key => default 1 = Window; the mapping is
    // inverted (true = Window, false = Full Screen).
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert!(s.start_mode);
    let s = settings_from_toml("start_mode", "[video]\nstart_mode = false\n");
    assert!(!s.start_mode);
}

#[test]
fn settings_max_frame_rate_defaults_to_enabled() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert!(s.max_frame_rate);
    let s = settings_from_toml("max_frame_rate", "[video]\nmax_frame_rate = false\n");
    assert!(!s.max_frame_rate);
}

#[test]
fn settings_lighting_roundtrips_through_settings_file() {
    let dir = settings_tmp_dir("lighting_roundtrip");
    let path = dir.join("gta2.toml");

    for mode in [
        LightingMode::Dusk,
        LightingMode::Noon,
        LightingMode::TimeBased,
    ] {
        let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
        s.lighting_mode = mode;
        s.save(&path).unwrap();
        assert_eq!(Settings::load(&path).lighting_mode, mode);
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_defaults_when_the_file_is_missing() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.language, DEFAULT_LANGUAGE);
    assert_eq!(s.lighting_mode, LightingMode::TimeBased);
    assert_eq!(s.gamma, 10);
    assert_eq!(s.field_of_view, 25);
    assert!(s.max_frame_rate);
    assert!(s.start_mode);
    assert!(s.do_play_movie);
    assert_eq!(s.full_width, 640);
    assert_eq!(s.full_height, 480);
    assert_eq!(s.window_width, 640);
    assert_eq!(s.window_height, 480);
    assert_eq!(s.cd_vol, 127);
    assert_eq!(s.sfx_vol, 127);
    assert_eq!(s.radio_station, 0);
}

#[test]
fn settings_language_is_read_from_the_option_section() {
    let s = settings_from_toml("language", "[option]\nlanguage = \"f\"\n");
    assert_eq!(s.language, 'f');
    assert_eq!(language_index(s.language), 1); // French
                                               // Only the first character counts.
    let s = settings_from_toml("language_long", "[option]\nlanguage = \"german\"\n");
    assert_eq!(s.language, 'g');
}

#[test]
fn settings_lighting_mode_key_selects_the_mode() {
    let s = settings_from_toml("mode_noon", "[video]\nlighting_mode = \"noon\"\n");
    assert_eq!(s.lighting_mode, LightingMode::Noon);
    let s = settings_from_toml("mode_dusk", "[video]\nlighting_mode = \"dusk\"\n");
    assert_eq!(s.lighting_mode, LightingMode::Dusk);
    let s = settings_from_toml("mode_time", "[video]\nlighting_mode = \"time\"\n");
    assert_eq!(s.lighting_mode, LightingMode::TimeBased);
}

#[test]
fn settings_lighting_mode_defaults_to_time_based() {
    // A fresh install has neither key, and the rebuild defaults to the
    // clock-driven mode (the original manager defaulted to Dusk).
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.lighting_mode, LightingMode::TimeBased);
    // An unknown mode key falls back to the legacy boolean, and without
    // that key to the default.
    let s = settings_from_toml("mode_bogus", "[video]\nlighting_mode = \"bogus\"\n");
    assert_eq!(s.lighting_mode, LightingMode::TimeBased);
}

#[test]
fn settings_lighting_mode_key_accepts_the_time_based_aliases() {
    for key in ["time", "time_based", "time-based", "TIME"] {
        let s = settings_from_toml(
            "mode_alias",
            &format!("[video]\nlighting_mode = \"{key}\"\n"),
        );
        assert_eq!(s.lighting_mode, LightingMode::TimeBased, "key {key}");
    }
}

#[test]
fn settings_do_play_movie_defaults_on_and_parses() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert!(s.do_play_movie);
    let s = settings_from_toml("movie", "[video]\ndo_play_movie = false\n");
    assert!(!s.do_play_movie);
}

#[test]
fn settings_window_and_full_sizes_default_and_parse() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!((s.full_width, s.full_height), (640, 480));
    assert_eq!((s.window_width, s.window_height), (640, 480));

    let s = settings_from_toml(
        "sizes",
        "[video]\nfull_width = 800\nfull_height = 600\n\
         window_width = 1024\nwindow_height = 768\n",
    );
    assert_eq!((s.full_width, s.full_height), (800, 600));
    assert_eq!((s.window_width, s.window_height), (1024, 768));
}

#[test]
fn settings_radio_station_defaults_to_zero_and_wraps() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.radio_station, 0);

    // The selection includes "Radio off", so there are 12 choices.
    let s = settings_from_toml("radio", "[sound]\nradio_station = 13\n");
    assert_eq!(s.radio_station, 13 % RADIO_SELECTION_COUNT);

    // A negative value is clamped to zero.
    let s = settings_from_toml("radio_negative", "[sound]\nradio_station = -5\n");
    assert_eq!(s.radio_station, 0);
}

#[test]
fn settings_radio_control_keys_default_to_brackets() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.radio_prev_dik, 0x1A); // '['
    assert_eq!(s.radio_next_dik, 0x1B); // ']');

    let s = settings_from_toml("radio_keys", "[control]\n\"12\" = 44\n\"13\" = 45\n");
    assert_eq!(s.radio_prev_dik, 44);
    assert_eq!(s.radio_next_dik, 45);
}

#[test]
fn settings_movement_control_keys_default_to_the_arrows() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.move_forward_dik, 0xC8);
    assert_eq!(s.move_backward_dik, 0xD0);
    assert_eq!(s.turn_left_dik, 0xCB);
    assert_eq!(s.turn_right_dik, 0xCD);

    let s = settings_from_toml(
        "movement_keys",
        "[control]\n\"0\" = 17\n\"1\" = 18\n\"2\" = 19\n\"3\" = 20\n",
    );
    assert_eq!(s.move_forward_dik, 17);
    assert_eq!(s.move_backward_dik, 18);
    assert_eq!(s.turn_left_dik, 19);
    assert_eq!(s.turn_right_dik, 20);
}

#[test]
fn settings_weapon_control_keys_default_to_z_and_x() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.prev_weapon_dik, 0x2C); // Z
    assert_eq!(s.next_weapon_dik, 0x2D); // X

    let s = settings_from_toml("weapon_keys", "[control]\n\"7\" = 30\n\"8\" = 31\n");
    assert_eq!(s.prev_weapon_dik, 30);
    assert_eq!(s.next_weapon_dik, 31);
}

#[test]
fn settings_jump_and_attack_control_keys_have_defaults() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.attack_dik, 0x1D); // L Ctrl
    assert_eq!(s.jump_dik, 0x39); // Space

    let s = settings_from_toml("action_keys", "[control]\n\"4\" = 42\n\"6\" = 43\n");
    assert_eq!(s.attack_dik, 42);
    assert_eq!(s.jump_dik, 43);
}

#[test]
fn settings_volume_percent_rounds_to_the_nearest_percent() {
    assert_eq!(volume_percent(0), 0);
    assert_eq!(volume_percent(127), 100);
    assert_eq!(volume_percent(64), 50); // 50.4 %
    assert_eq!(volume_percent(63), 50); // 49.6 %
    assert_eq!(volume_percent(1), 1); // 0.8 %
}

#[test]
fn settings_volume_percent_clamps_above_127() {
    // The registry values are 0..=127; anything above is treated as full.
    assert_eq!(volume_percent(128), 100);
    assert_eq!(volume_percent(255), 100);
}

#[test]
fn settings_reload_replaces_the_values() {
    let dir = settings_tmp_dir("reload");
    let path = dir.join("gta2.toml");
    std::fs::write(&path, "[option]\nlanguage = \"i\"\n[video]\ngamma = 3\n").unwrap();

    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.language, DEFAULT_LANGUAGE);
    assert_eq!(s.gamma, 10);

    s.reload(&path);
    assert_eq!(s.language, 'i');
    assert_eq!(s.gamma, 3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_save_writes_every_section() {
    let dir = settings_tmp_dir("sections");
    let path = dir.join("gta2.toml");
    Settings::load(Path::new("/nonexistent/gta2.toml"))
        .save(&path)
        .unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    for section in ["[option]", "[video]", "[sound]", "[control]"] {
        assert!(text.contains(section), "missing {section} in:\n{text}");
    }

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_save_writes_the_control_bindings() {
    let dir = settings_tmp_dir("control_bindings");
    let path = dir.join("gta2.toml");
    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    s.move_forward_dik = 0x11;
    s.radio_next_dik = 0x2D;
    s.special_dik = 0x35;
    s.save(&path).unwrap();

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("\"0\" = 17"),
        "missing forward binding:\n{text}"
    );
    assert!(
        text.contains("\"13\" = 45"),
        "missing radio binding:\n{text}"
    );
    assert!(
        text.contains("\"9\" = 53"),
        "missing special binding:\n{text}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The special key is the tab key of the original game.
///
/// The manager writes the binding in the slot 9 of the control section
/// (`docs/manager-re.md` §4): the default of the game is `DIK_TAB` (0x0F).
#[test]
fn the_special_key_is_the_tab_key_by_default() {
    let s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert_eq!(s.special_dik, 0x0F, "the special key is the tab key");
}

#[test]
fn settings_malformed_file_falls_back_to_the_defaults() {
    let s = settings_from_toml("malformed", "this is not = = toml\n");
    assert_eq!(s.language, DEFAULT_LANGUAGE);
    assert_eq!(s.gamma, 10);
    assert_eq!(s.move_forward_dik, 0xC8);
}

#[test]
fn egui_key_mapping_spot_checks() {
    assert_eq!(egui_key_to_dik(egui::Key::A), Some(0x1E));
    assert_eq!(egui_key_to_dik(egui::Key::Num0), Some(0x0B));
    assert_eq!(egui_key_to_dik(egui::Key::ArrowUp), Some(0xC8));
    assert_eq!(egui_key_to_dik(egui::Key::Space), Some(0x39));
    assert_eq!(egui_key_to_dik(egui::Key::F1), None); // invalid as in original
}

#[test]
fn game_root_probe_prefers_cwd_then_link_names() {
    let base = std::env::temp_dir().join(format!("gta2_test_game_root_{:x}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    // The base directory itself is an install -> it wins immediately.
    std::fs::create_dir_all(base.join("a/data")).unwrap();
    assert_eq!(probe_game_root(&base.join("a")), base.join("a"));

    // Otherwise cwd/GTA2 (the symlink case) is the next candidate.
    std::fs::create_dir_all(base.join("b/GTA2/data")).unwrap();
    assert_eq!(probe_game_root(&base.join("b")), base.join("b/GTA2"));

    // `GTA 2` (with a space) is the third candidate.
    std::fs::create_dir_all(base.join("c/GTA 2/data")).unwrap();
    assert_eq!(probe_game_root(&base.join("c")), base.join("c/GTA 2"));

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn game_root_probe_falls_back_to_the_base_directory() {
    let base = std::env::temp_dir().join(format!(
        "gta2_test_game_root_fallback_{:x}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();

    // Nothing looks like an install -> the base directory is used.
    assert_eq!(probe_game_root(&base), base);

    let _ = std::fs::remove_dir_all(&base);
}

/// The minimap settings (DISPLAY > MINIMAP, MINIMAP ONLY, MINIMAP
/// STYLE): on by default in the rebuild (the port defaults it off),
/// the scanner skin, and they round-trip through the settings file.
#[test]
fn settings_minimap_defaults_and_roundtrip() {
    let defaults = Settings::load(Path::new("/nonexistent/gta2.toml"));
    assert!(defaults.minimap, "the minimap starts on");
    assert!(!defaults.minimap_only);
    assert_eq!(defaults.minimap_skin, 0, "the scanner is the first skin");

    let dir = settings_tmp_dir("minimap_roundtrip");
    let path = dir.join("gta2.toml");
    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    s.minimap = false;
    s.minimap_only = true;
    s.minimap_skin = 1;
    s.save(&path).unwrap();

    let loaded = Settings::load(&path);
    assert!(!loaded.minimap);
    assert!(loaded.minimap_only);
    assert_eq!(loaded.minimap_skin, 1);

    let _ = std::fs::remove_dir_all(&dir);
}
