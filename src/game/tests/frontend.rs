//! The tests of the front end: the menus, the screens and the pictures of the original.

use super::common::*;
use crate::game::*;

#[test]
fn gxt_parses_english_menu_keys() {
    let gxt = Gxt::load(data_dir().join("e.gxt").as_path()).expect("e.gxt loads");
    assert_eq!(gxt.get("play"), Some("PLAY"));
    assert_eq!(gxt.get("options"), Some("OPTIONS"));
    assert_eq!(gxt.get("quit"), Some("QUIT"));
}

#[test]
fn gxt_french_translations() {
    let fr = Gxt::load(data_dir().join("f.gxt").as_path()).expect("f.gxt loads");
    assert_eq!(fr.get("play"), Some("JOUER"));
    assert_eq!(fr.get("options"), Some("OPTIONS"));
    assert_eq!(fr.get("quit"), Some("QUITTER"));
}

#[test]
fn gxt_player_menu_keys() {
    let gxt = Gxt::load(data_dir().join("e.gxt").as_path()).expect("e.gxt loads");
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

/// The briefs gather under their heading - the mission they belong to, or
/// the area's name for the briefs of the level script itself - in the
/// order they came, and a line that is recorded already is not recorded
/// twice.
#[test]
fn briefs_gather_under_their_heading() {
    let mut app = test_app();
    assert!(app.briefs.is_empty(), "no briefs to start with");

    app.record_brief("wil_tra", "Hey there, stranger!");
    app.record_brief("wil_tra", "Apart from the neutral...");
    // The same line again is not recorded twice.
    app.record_brief("wil_tra", "Hey there, stranger!");
    app.record_brief("wil_lh1", "Kill frenzy!");

    assert_eq!(app.briefs.len(), 2, "one heading per mission");
    assert_eq!(app.briefs[0].mission, "wil_tra");
    assert_eq!(
        app.briefs[0].lines,
        vec![
            "Hey there, stranger!".to_string(),
            "Apart from the neutral...".to_string()
        ],
        "the distinct lines in the order they came"
    );
    assert_eq!(app.briefs[1].mission, "wil_lh1");
}

/// The recorded briefs lose their mission markup: the leading gang/`D`
/// codes and the `#` highlight toggles the HUD interprets live are not
/// shown on the Briefs screen.
#[test]
fn recorded_briefs_lose_their_markup() {
    let mut app = test_app();
    // U+216E (the neutral gang code the texts actually start with), the
    // `#` toggles around the highlighted Downtown, and an ASCII-D line.
    app.record_brief(
        "wil_tra",
        "\u{216e}#Hey there, stranger! Welcome to the #Downtown District#.#",
    );
    app.record_brief("wil_tra", "DRespect# is #everything#.");
    assert_eq!(
        app.briefs[0].lines,
        vec![
            "Hey there, stranger! Welcome to the Downtown District.".to_string(),
            "Respect is everything.".to_string(),
        ]
    );
}

/// The Briefs screen shows the recorded briefs: the heading and the lines
/// are painted, so the screen carries more than the empty placeholder
/// (title, "No briefs yet.", BACK).
#[test]
fn the_briefs_screen_shows_the_recorded_briefs() {
    fn painted_shapes(app: &mut GameApp) -> usize {
        let (_ctx, output) = render_frontend(app, |app, ui| app.show_briefs(ui));
        output.shapes.len()
    }

    let mut empty = test_app();
    let empty_shapes = painted_shapes(&mut empty);

    let mut filled = test_app();
    filled.record_brief("wil_tra", "Hey there, stranger!");
    filled.record_brief("wil_tra", "Welcome to the Downtown District.");
    let filled_shapes = painted_shapes(&mut filled);

    assert!(
        filled_shapes > empty_shapes,
        "the recorded briefs add to the screen: {empty_shapes} -> {filled_shapes}"
    );
    let bounds = {
        let (_ctx, output) = render_frontend(&mut filled, |app, ui| app.show_briefs(ui));
        painted_bounds(&output).expect("the briefs screen painted something")
    };
    assert!(
        bounds.height() > 20.0,
        "the recorded briefs are on the screen: {bounds:?}"
    );
}

#[test]
fn gxt_bob_e_frontend_keys() {
    let gxt = Gxt::load(data_dir().join("bob_e.gxt").as_path()).expect("bob_e.gxt loads");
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
    let gxt = Gxt::load(data_dir().join("downtown-6p.mmp").as_path());
    assert!(gxt.is_none());
}

/// The menus of the game are drawn with the bitmap font of the style file,
/// not with the egui font.
#[test]
fn the_menu_is_drawn_with_the_bitmap_font() {
    let mut app = test_app();
    let (ctx, output) = render_screen(&mut app, |app, ui| app.show_title(ui));
    let textures = frame_textures(&output);
    let names = texture_names(&ctx, &output);

    // The glyphs of the font are uploaded as textures of their own, under
    // the name of the font and the glyph.
    let glyphs: Vec<&egui::ColorImage> = names
        .iter()
        .filter(|(_, name)| name.starts_with("sty_font_"))
        .filter_map(|(id, _)| textures.get(id).copied())
        .collect();
    assert!(
        !glyphs.is_empty(),
        "the title menu painted no bitmap glyphs at all"
    );

    // The body of a glyph is white in the original font...
    assert!(
        glyphs
            .iter()
            .any(|image| brightest_pixel(image) == Some([255, 255, 255, 255])),
        "no glyph with the white body of the original font was drawn"
    );
    // ... and the selected entry is drawn with the red font of the style
    // file, which holds the same glyphs in red.  The engine switches the
    // font for the selected entry; it does not recolour the white one.
    assert!(
        names.values().any(|name| name.starts_with("sty_font_5_")),
        "the selected entry was not drawn with the red font of the style file"
    );
    assert!(
        glyphs
            .iter()
            .any(|image| brightest_pixel(image) == Some([255, 16, 0, 255])),
        "the red glyph is not the red of the font of the game"
    );
}

/// Without the style file the menu falls back to the egui font, so the game
/// still starts when the data files are missing.
#[test]
fn the_menu_falls_back_to_egui_without_the_style_file() {
    let mut app = test_app();
    let (ctx, output) = render_screen_in(
        &mut app,
        PathBuf::from("/nonexistent/game/root"),
        |app, ui| app.show_title(ui),
    );
    let names = texture_names(&ctx, &output);
    assert!(
        !names.values().any(|name| name.starts_with("sty_font_")),
        "the menu drew bitmap glyphs although there is no style file"
    );
    // The menu is still there: it is drawn with the egui font, which paints
    // text instead of textured glyphs.
    let text_shapes = output
        .shapes
        .iter()
        .filter(|shape| matches!(shape.shape, egui::epaint::Shape::Text(_)))
        .count();
    assert!(text_shapes > 0, "the menu painted no text at all");
}

/// The menu of the save slots has nine entries, which do not fit into the
/// window at the original size of the font.
#[test]
fn the_menu_fits_into_the_window() {
    let mut app = test_app();
    let (_ctx, output) = render_screen(&mut app, |app, ui| {
        app.screen = Screen::LoadGame;
        app.show_load_game(ui)
    });
    let bounds = painted_bounds(&output).expect("the menu painted something");
    assert!(
        bounds.min.x >= -0.5 && bounds.min.y >= -0.5,
        "the menu starts outside of the window: {bounds:?}"
    );
    assert!(
        bounds.max.x <= VIEWPORT.x + 0.5 && bounds.max.y <= VIEWPORT.y + 0.5,
        "the menu does not fit into {VIEWPORT:?}: {bounds:?}"
    );
}

/// The screens of the front end that have a layout of their own are drawn
/// with the bitmap font as well.
#[test]
fn the_front_end_screens_use_the_bitmap_font() {
    let mut app = test_app();
    app.player_slots = vec![PlayerSlot {
        index: 0,
        name: "JIM".to_string(),
        active: true,
    }];
    app.areas = vec!["DOWNTOWN".to_string(), "PORTLAND".to_string()];

    let screens: Vec<(&str, fn(&mut GameApp, &mut egui::Ui))> = vec![
        ("area_select", |app, ui| app.show_area_select(ui)),
        ("intro", |app, ui| app.show_intro(ui)),
        ("edit_name", |app, ui| app.show_edit_name(ui)),
        ("high_scores", |app, ui| app.show_high_scores(ui)),
        ("delete_confirm", |app, ui| app.show_delete_confirm(ui)),
        ("audio_setup", |app, ui| app.show_audio_setup(ui)),
        ("display_setup", |app, ui| app.show_display_setup(ui)),
        ("control_settings", |app, ui| app.show_control_settings(ui)),
    ];

    for (name, draw) in screens {
        let mut app = test_app();
        app.player_slots = vec![PlayerSlot {
            index: 0,
            name: "JIM".to_string(),
            active: true,
        }];
        app.areas = vec!["DOWNTOWN".to_string(), "PORTLAND".to_string()];
        let (ctx, output) = render_screen(&mut app, draw);
        let names = texture_names(&ctx, &output);
        assert!(
            names.values().any(|name| name.starts_with("sty_font_")),
            "the {name} screen is not drawn with the bitmap font"
        );
        let bounds = painted_bounds(&output).expect("the screen painted something");
        assert!(
            bounds.min.x >= -0.5
                && bounds.min.y >= -0.5
                && bounds.max.x <= VIEWPORT.x + 0.5
                && bounds.max.y <= VIEWPORT.y + 0.5,
            "the {name} screen does not fit into {VIEWPORT:?}: {bounds:?}"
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
}

/// The game asks for the install of the original game when it cannot find
/// the data, and starts normally when it can.
#[test]
fn the_game_asks_for_the_folder_when_the_data_is_missing() {
    let base = std::env::temp_dir().join(format!("gta2-ask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("the base directory");
    let settings_path = base.join("gta2.toml");

    // Without the data the game asks where the game is.
    let app = GameApp::new(&settings_path, &base);
    assert_eq!(app.screen, Screen::FindGame);

    // With the data it starts at the title screen.
    let install = base.join("GTA2");
    std::fs::create_dir_all(install.join("data")).expect("the install");
    let app = GameApp::new(&settings_path, &install);
    assert_eq!(app.screen, Screen::Title);

    let _ = std::fs::remove_dir_all(&base);
}

/// The folder the player picks is remembered in the settings file, so the
/// game does not ask for it again.
#[test]
fn the_chosen_folder_is_remembered() {
    let base = std::env::temp_dir().join(format!("gta2-remember-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let install = base.join("GTA2");
    std::fs::create_dir_all(install.join("data")).expect("the install");
    let settings_path = base.join("gta2.toml");

    let mut app = test_app();
    app.settings_path = settings_path.clone();
    app.save_root = base.clone();
    app.game_root = PathBuf::from("/nowhere");
    app.screen = Screen::FindGame;
    app.apply_game_root(install.clone());

    // The game uses the folder and goes on with the title screen.
    assert_eq!(app.game_root, install);
    assert_eq!(app.screen, Screen::Title);

    // The folder is in the settings file and is read again.
    let text = std::fs::read_to_string(&settings_path).expect("the settings");
    assert!(
        text.contains(&format!("game_root = \"{}\"", install.display())),
        "{text}"
    );
    let settings = Settings::load(&settings_path);
    assert_eq!(
        settings.game_root,
        Some(install.display().to_string()),
        "the folder is not remembered"
    );

    let _ = std::fs::remove_dir_all(&base);
}

/// The menus of a running game pause the world.
///
/// The game is only paused while a menu is open, so the city ambience and
/// the radio of the car are silent there; they come back when the player
/// resumes the game.
#[test]
fn the_menus_of_a_running_game_pause_the_world() {
    for screen in [
        Screen::PauseMenu,
        Screen::PausePlayMenu,
        Screen::AreaMap,
        Screen::Briefs,
        Screen::OptionsMenu,
        Screen::ControlSettings,
        Screen::AudioSetup,
        Screen::LanguageSetup,
        Screen::DisplaySetup,
        Screen::SaveGame,
        Screen::LoadGame,
        Screen::DeleteGame,
        Screen::QuitConfirm,
    ] {
        assert_eq!(
            music_track(screen, false, true),
            MusicTrack::Paused,
            "the {screen:?} screen does not pause the world while a game is running"
        );
        assert_eq!(
            music_track(screen, false, false),
            MusicTrack::Menu,
            "the {screen:?} screen does not play the menu music in the front end"
        );
    }
}

#[test]
fn bonus_stage_high_scores_have_entries() {
    // Every area/bonus block in hiscores.hsc should be populated.
    for stage in 0..9 {
        let scores = load_high_scores(game_root().as_path(), 3 + stage);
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

/// The game fills the window, like the original game.
///
/// The panel of the game screen has no margin, so the panel of the map
/// inside it gets the whole window - less the margin of the panel of egui,
/// which is the frame around the game.
#[test]
fn the_game_fills_the_window() {
    let root = game_root();
    let (renderer, gmp_map, _start) =
        load_map(&root, MapSelection::area(1), false).expect("the map of the first area");

    let mut app = test_app();
    app.map_renderer = Some(renderer);
    app.gmp_map = Some(gmp_map);
    app.screen = Screen::Playing;
    app.game_active = true;
    // The game is not found in this folder, so no music is played and no
    // pictures are read while the frame is drawn.
    app.game_root = PathBuf::from("/nonexistent");

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    let mut output = ctx.run_ui(raw, |ui| {
        let mut frame = eframe::Frame::_new_kittest();
        <GameApp as eframe::App>::ui(&mut app, ui, &mut frame);
    });
    output.textures_delta.clear();

    // The map is drawn in the whole window, less the margin of the panel of
    // egui around it.
    let screen = app
        .map_renderer
        .as_ref()
        .expect("the map is still there")
        .screen_rect();
    assert_eq!(screen.width(), VIEWPORT.x - 16.0, "{screen:?}");
    assert_eq!(screen.height(), VIEWPORT.y - 16.0, "{screen:?}");
}

/// The mouse steers the player: the pointer position on the map is
/// unprojected onto the ground and the ped turns towards it.
#[test]
fn the_mouse_steers_the_player() {
    let root = game_root();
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
    let mut output = ctx.run_ui(base_input.clone(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render(ui, &gmp);
            panel = renderer.screen_rect();
        });
    });
    output.textures_delta.clear();
    assert!(panel.width() > 0.0, "the map should have been drawn");

    // The pointer 100 points west of the middle of the panel (which is
    // where the camera, and with it the player, is).
    let pointer = egui::pos2(panel.center().x - 100.0, panel.center().y);
    let input = egui::RawInput {
        events: vec![egui::Event::PointerMoved(pointer)],
        ..base_input
    };

    let mut aim = None;
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render(ui, &gmp);
            aim = mouse_aim(ui, &renderer);
        });
    });
    output.textures_delta.clear();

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
    let game_root = game_root();
    let selections = (0..3)
        .map(MapSelection::area)
        .chain((0..9).map(MapSelection::bonus));
    for sel in selections {
        let (renderer, map, start) = load_map(&game_root, sel, true)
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

/// Every screen of the rebuild and the pictures of the original it uses.
///
/// The rebuild has more screens than the original had; the ones the
/// original did not have wear the picture of the screen they belong to.
#[test]
fn every_screen_paints_the_picture_of_the_original() {
    let cases: Vec<(Screen, &[&str])> = vec![
        // The start menu: the right background and the panel of the row
        // that is selected.
        (Screen::Title, &["1.tga", "1_play.tga"]),
        // The play page.
        (Screen::Intro, &["2.tga", "2_name.tga"]),
        (Screen::PlayMenu, &["2.tga", "2_name.tga"]),
        (Screen::MainMenu, &["2.tga", "2_name.tga"]),
        (Screen::PausePlayMenu, &["2.tga", "2_restart.tga"]),
        (Screen::PauseMenu, &["2.tga", "2_restart.tga"]),
        (Screen::Briefs, &["2.tga", "2_league.tga"]),
        (Screen::AreaSelect, &["2.tga", "2_level1.tga"]),
        (Screen::EditName, &["2.tga", "2_name.tga"]),
        // The list of the saved games.
        (Screen::LoadGame, &["2.tga", "2_restart.tga"]),
        (Screen::SaveGame, &["2.tga", "2_restart.tga"]),
        (Screen::DeleteGame, &["2.tga", "2_restart.tga"]),
        // The options, which the original left to the manager of the game.
        (Screen::OptionsMenu, &["1.tga", "1_options.tga"]),
        (Screen::ControlSettings, &["1.tga", "1_options.tga"]),
        (Screen::AudioSetup, &["1.tga", "1_options.tga"]),
        (Screen::LanguageSetup, &["1.tga", "1_options.tga"]),
        (Screen::DisplaySetup, &["1.tga", "1_options.tga"]),
        // The screens with one picture over the whole window.
        (Screen::ViewHighScores, &["3_tables.tga"]),
        (Screen::Credits, &["credits.tga"]),
    ];

    for (screen, expected) in cases {
        let mut app = test_app();
        app.screen = screen;
        let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
        let pictures = frontend_pictures(&ctx, &output);
        for name in expected {
            assert!(
                pictures.contains(&format!("frontend/{name}")),
                "the {screen:?} screen does not paint {name}, it paints {pictures:?}"
            );
        }
    }
}

/// The game and the pause screen keep the frame of the game.
#[test]
fn the_game_keeps_the_frame_of_the_game() {
    for screen in [Screen::Playing, Screen::Pause] {
        let mut app = test_app();
        app.screen = screen;
        let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.is_empty(),
            "the {screen:?} screen paints {pictures:?}"
        );
    }
}

/// The map of the area is drawn on a black background.
///
/// The original game has no map screen, so there is no picture of the front
/// end behind it.
#[test]
fn the_map_of_the_area_has_no_picture_of_the_front_end() {
    let mut app = test_app();
    app.screen = Screen::AreaMap;
    let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
    let pictures = frontend_pictures(&ctx, &output);
    assert!(pictures.is_empty(), "the map screen paints {pictures:?}");
}

/// Moving the cursor swaps the picture of the left panel.
#[test]
fn moving_the_cursor_swaps_the_left_panel() {
    let panels = ["1_play.tga", "1_options.tga", "1_quit.tga"];
    for (row, panel) in panels.iter().enumerate() {
        let mut app = test_app();
        app.menu_selected = row;
        let (ctx, output) = render_frontend(&mut app, |app, ui| app.show_title(ui));
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.contains(&format!("frontend/{panel}")),
            "row {row} does not paint {panel}, it paints {pictures:?}"
        );
        // The right background stays the same.
        assert!(
            pictures.contains(&"frontend/1.tga".to_string()),
            "row {row} does not paint the right background"
        );
        // Only one panel is painted.
        let painted_panels = pictures
            .iter()
            .filter(|name| name.ends_with(".tga") && name.contains("1_"))
            .count();
        assert_eq!(painted_panels, 1, "row {row} paints more than one panel");
    }
}

/// The five rows of the play page have their own pictures.
#[test]
fn the_rows_of_the_play_page_have_their_own_pictures() {
    let panels = [
        "2_name.tga",
        "2_restart.tga",
        "2_league.tga",
        "2_level1.tga",
        "2_bonus1.tga",
    ];
    for (row, panel) in panels.iter().enumerate() {
        let mut app = test_app();
        app.screen = Screen::Intro;
        app.player_slots = vec![PlayerSlot {
            index: 0,
            name: "JIM".to_string(),
            active: true,
        }];
        app.areas = vec!["DOWNTOWN".to_string(), "PORTLAND".to_string()];
        app.intro_selected = row;
        let (ctx, output) = render_frontend(&mut app, |app, ui| app.show_intro(ui));
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.contains(&format!("frontend/{panel}")),
            "row {row} does not paint {panel}, it paints {pictures:?}"
        );
    }
}

/// The three areas have their own pictures.
#[test]
fn the_areas_have_their_own_pictures() {
    for (area, panel) in ["2_level1.tga", "2_level2.tga", "2_level3.tga"]
        .iter()
        .enumerate()
    {
        let mut app = test_app();
        app.screen = Screen::AreaSelect;
        app.area_cursor = area;
        let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.contains(&format!("frontend/{panel}")),
            "area {area} does not paint {panel}, it paints {pictures:?}"
        );
    }
}

/// The nine bonus stages share three pictures.
#[test]
fn the_bonus_stages_share_three_pictures() {
    for (stage, panel) in [
        "2_bonus1.tga",
        "2_bonus1.tga",
        "2_bonus1.tga",
        "2_bonus2.tga",
        "2_bonus2.tga",
        "2_bonus2.tga",
        "2_bonus3.tga",
        "2_bonus3.tga",
        "2_bonus3.tga",
    ]
    .iter()
    .enumerate()
    {
        let mut app = test_app();
        app.screen = Screen::Intro;
        app.intro_selected = 4;
        app.bonus_cursor = stage;
        let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.contains(&format!("frontend/{panel}")),
            "bonus stage {stage} does not paint {panel}, it paints {pictures:?}"
        );
    }
}

/// The screen that starts a new game wears the picture of the row that is
/// selected: the area, the bonus stage or the way back.
#[test]
fn the_area_select_screen_wears_the_picture_of_its_row() {
    // The area row wears the picture of the area.
    for (area, panel) in ["2_level1.tga", "2_level2.tga", "2_level3.tga"]
        .iter()
        .enumerate()
    {
        let mut app = test_app();
        app.screen = Screen::AreaSelect;
        app.menu_selected = 0;
        app.area_cursor = area;
        let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.contains(&format!("frontend/{panel}")),
            "area {area} does not paint {panel}, it paints {pictures:?}"
        );
    }

    // The bonus row wears the picture of the group of the stage: the stages
    // A to C share the first one, D to F the second and G to I the third.
    for (stage, panel) in [
        "2_bonus1.tga",
        "2_bonus1.tga",
        "2_bonus1.tga",
        "2_bonus2.tga",
        "2_bonus2.tga",
        "2_bonus2.tga",
        "2_bonus3.tga",
        "2_bonus3.tga",
        "2_bonus3.tga",
    ]
    .iter()
    .enumerate()
    {
        let mut app = test_app();
        app.screen = Screen::AreaSelect;
        app.menu_selected = 1;
        app.bonus_cursor = stage;
        let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
        let pictures = frontend_pictures(&ctx, &output);
        assert!(
            pictures.contains(&format!("frontend/{panel}")),
            "bonus stage {stage} does not paint {panel}, it paints {pictures:?}"
        );
    }

    // The way back wears the picture of the restart of the game.
    let mut app = test_app();
    app.screen = Screen::AreaSelect;
    app.menu_selected = 2;
    let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
    let pictures = frontend_pictures(&ctx, &output);
    assert!(
        pictures.contains(&"frontend/2_restart.tga".to_string()),
        "the way back does not paint the picture of the restart: {pictures:?}"
    );
}

/// A dialog is drawn on the picture of the screen it was opened from.
#[test]
fn a_dialog_keeps_the_picture_of_its_screen() {
    let mut app = test_app();
    app.screen = Screen::QuitConfirm;
    app.menu_stack = vec![Screen::PauseMenu];
    let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
    let pictures = frontend_pictures(&ctx, &output);
    assert!(
        pictures.contains(&"frontend/2.tga".to_string()),
        "the dialog does not keep the picture of the pause menu: {pictures:?}"
    );

    // The delete dialog remembers its screen, because it does not go
    // through the menu stack.
    let mut app = test_app();
    app.screen = Screen::DeleteConfirm;
    app.delete_confirm_back = Screen::Intro;
    let (ctx, output) = render_frontend(&mut app, |_app, _ui| {});
    let pictures = frontend_pictures(&ctx, &output);
    assert!(
        pictures.contains(&"frontend/2.tga".to_string()),
        "the delete dialog does not keep the picture of the play page: {pictures:?}"
    );
}

/// The credits are drawn on their picture, and the header of the roll is
/// drawn on top of the text.
#[test]
fn the_header_of_the_credits_is_drawn_on_top_of_the_roll() {
    let mut app = test_app();
    app.screen = Screen::Credits;
    app.credits_lines = app.credits_data();
    let (ctx, output) = render_frontend(&mut app, |app, ui| {
        app.paint_credits(ui, 400.0);
        app.paint_credits_mask(ui);
    });

    let pictures = frontend_pictures(&ctx, &output);
    assert!(
        pictures.contains(&"frontend/credits.tga".to_string()),
        "the credits have no picture: {pictures:?}"
    );
    assert!(
        pictures.contains(&"frontend/mask3.tga".to_string()),
        "the header of the credits is missing: {pictures:?}"
    );

    // The picture of the credits is behind the header.
    let background = shape_order(&ctx, &output, "frontend/credits.tga")
        .expect("the picture of the credits was painted");
    let mask = shape_order(&ctx, &output, "frontend/mask3.tga").expect("the header was painted");
    assert!(
        background < mask,
        "the header of the credits is not on top of the roll"
    );
}

/// Without the pictures of the front end the menus still work.
#[test]
fn the_menus_work_without_the_pictures() {
    let mut app = test_app();
    app.game_root = PathBuf::from("/nonexistent");
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    let output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            app.paint_frontend_background(ui);
            app.show_title(ui);
        });
    });
    let output = Frame::new(output);
    let names = texture_names(&ctx, &output);
    assert!(
        !names.values().any(|name| name.starts_with("frontend/")),
        "a picture was painted although there is none"
    );
}

/// The texts of a menu are drawn on the black right half of the picture
/// behind them, not on the artwork on the left.
#[test]
fn the_texts_of_a_menu_are_on_the_black_half() {
    let mut app = test_app();
    let (_ctx, output) = render_frontend(&mut app, |app, ui| app.show_title(ui));
    let bounds = painted_bounds(&output).expect("the menu painted something");
    assert!(
        bounds.min.x >= MENU_TEXT_X - 0.5,
        "the texts of the menu start on the picture on the left: {bounds:?}"
    );
    assert!(
        bounds.max.x <= VIEWPORT.x + 0.5,
        "the texts of the menu do not fit into the window: {bounds:?}"
    );
    // The logo of the game is at the top of the picture, so the texts
    // start below it.
    assert!(
        bounds.min.y >= MENU_TEXT_TOP - 0.5,
        "the texts of the menu are on the logo: {bounds:?}"
    );
}

/// The texts of the high scores are drawn on the black half of the
/// picture too, not on the logo of the game.
#[test]
fn the_texts_of_the_high_scores_are_on_the_black_half() {
    let mut app = test_app();
    app.screen = Screen::ViewHighScores;
    app.areas = vec!["DOWNTOWN".to_string(), "PORTLAND".to_string()];
    app.selected_high_score_area = 0;
    let (_ctx, output) = render_frontend(&mut app, |app, ui| app.show_high_scores(ui));
    let bounds = painted_bounds(&output).expect("the screen painted something");
    assert!(
        bounds.min.x >= MENU_TEXT_X - 0.5,
        "the texts of the high scores start on the picture on the left: {bounds:?}"
    );
    assert!(
        bounds.min.y >= MENU_TEXT_TOP - 0.5,
        "the texts of the high scores are on the logo: {bounds:?}"
    );
    assert!(
        bounds.max.x <= VIEWPORT.x + 0.5 && bounds.max.y <= VIEWPORT.y + 0.5,
        "the texts of the high scores do not fit into the window: {bounds:?}"
    );
}

/// Every screen of the front end still fits into the window when it is
/// drawn on the picture of the original.
#[test]
fn the_screens_fit_into_the_window_with_the_picture() {
    let screens: Vec<(&str, Screen, fn(&mut GameApp, &mut egui::Ui))> = vec![
        ("title", Screen::Title, |app, ui| app.show_title(ui)),
        ("play_menu", Screen::PlayMenu, |app, ui| {
            app.show_play_menu(ui)
        }),
        ("pause_menu", Screen::PauseMenu, |app, ui| {
            app.show_pause_menu(ui)
        }),
        ("pause_play_menu", Screen::PausePlayMenu, |app, ui| {
            app.show_pause_play_menu(ui)
        }),
        ("intro", Screen::Intro, |app, ui| app.show_intro(ui)),
        ("area_select", Screen::AreaSelect, |app, ui| {
            app.show_area_select(ui)
        }),
        ("options", Screen::OptionsMenu, |app, ui| {
            app.show_options_menu(ui)
        }),
        ("audio_setup", Screen::AudioSetup, |app, ui| {
            app.show_audio_setup(ui)
        }),
        ("display_setup", Screen::DisplaySetup, |app, ui| {
            app.show_display_setup(ui)
        }),
        ("control_settings", Screen::ControlSettings, |app, ui| {
            app.show_control_settings(ui)
        }),
        ("language_setup", Screen::LanguageSetup, |app, ui| {
            app.show_language_setup(ui)
        }),
        ("load_game", Screen::LoadGame, |app, ui| {
            app.show_load_game(ui)
        }),
        ("save_game", Screen::SaveGame, |app, ui| {
            app.show_save_game(ui)
        }),
        ("delete_game", Screen::DeleteGame, |app, ui| {
            app.show_delete_game(ui)
        }),
        ("briefs", Screen::Briefs, |app, ui| app.show_briefs(ui)),
        ("edit_name", Screen::EditName, |app, ui| {
            app.show_edit_name(ui)
        }),
        ("high_scores", Screen::ViewHighScores, |app, ui| {
            app.show_high_scores(ui)
        }),
        ("quit_confirm", Screen::QuitConfirm, |app, ui| {
            app.show_quit_confirm(ui)
        }),
    ];

    for (name, screen, draw) in screens {
        let mut app = test_app();
        app.screen = screen;
        app.player_slots = vec![PlayerSlot {
            index: 0,
            name: "JIM".to_string(),
            active: true,
        }];
        app.areas = vec![
            "DOWNTOWN".to_string(),
            "PORTLAND".to_string(),
            "FINALE".to_string(),
        ];
        let (_ctx, output) = render_frontend(&mut app, draw);
        let bounds = painted_bounds(&output).expect("the screen painted something");
        assert!(
            bounds.min.x >= -0.5
                && bounds.min.y >= -0.5
                && bounds.max.x <= VIEWPORT.x + 0.5
                && bounds.max.y <= VIEWPORT.y + 0.5,
            "the {name} screen does not fit into {VIEWPORT:?}: {bounds:?}"
        );
    }
}

/// The pause menu offers the map of the area.
///
/// The original game greys the entry out; the rebuild shows the map.
#[test]
fn the_pause_menu_offers_the_map_of_the_area() {
    let mut app = test_app();
    app.screen = Screen::PauseMenu;
    app.menu_selected = PAUSE_MAP_ROW;
    run_with_key(&mut app, egui::Key::Enter, |app, ui| {
        app.show_pause_menu(ui)
    });
    assert_eq!(
        app.screen,
        Screen::AreaMap,
        "the map entry does not open the map"
    );
    assert_eq!(
        app.menu_stack,
        vec![Screen::PauseMenu],
        "the map does not go back to the pause menu"
    );
}

/// The map of the area goes back to the pause menu.
#[test]
fn the_map_of_the_area_goes_back_to_the_pause_menu() {
    let mut app = test_app();
    app.screen = Screen::AreaMap;
    app.menu_stack = vec![Screen::PauseMenu];
    run_with_key(&mut app, egui::Key::Escape, |app, ui| app.show_area_map(ui));
    assert_eq!(
        app.screen,
        Screen::PauseMenu,
        "the map does not go back to the pause menu"
    );
}

/// The names of the areas are the names of the districts of the city.
#[test]
fn the_areas_have_the_names_of_the_districts() {
    assert_eq!(MapSelection::area(0).area_name(), Some("Downtown"));
    assert_eq!(MapSelection::area(1).area_name(), Some("Residential"));
    assert_eq!(MapSelection::area(2).area_name(), Some("Industrial"));
    // The bonus stages have no name of their own.
    assert_eq!(MapSelection::bonus(0).area_name(), None);
}

/// The map of an area is built when the area is loaded.
///
/// The test needs the data of the original game, so it is ignored like the
/// other tests that need it.
#[test]
#[ignore]
fn loading_an_area_builds_its_map() {
    let mut app = test_app();
    app.current_map = MapSelection::area(0);
    app.map_load_attempted = false;
    let root = game_root();
    app.game_root = root.clone();

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    let mut output = ctx.run_ui(raw, |ui| app.show_playing(ui));
    output.textures_delta.clear();

    let area_map = app.area_map.as_ref().expect("the area has a map");
    assert_eq!(area_map.image().width(), 256);
    assert_eq!(area_map.image().height(), 256);
    // The map of Downtown has water in it.
    let water = area_map
        .image()
        .pixels()
        .iter()
        .filter(|pixel| **pixel == egui::Color32::from_rgb(24, 52, 120))
        .count();
    assert!(water > 0, "the map of Downtown has no water in it");
}

/// The car names of the GXT text file (`Car::GetCarStr`, reG2
/// `Source/Car.cpp:1978`: the key `car<N>` of the model): the HUD shows
/// the name of the car the player gets into (`Hud::ShowCarName`).
#[test]
fn gxt_car_names() {
    let gxt = Gxt::load(data_dir().join("e.gxt").as_path()).expect("e.gxt loads");
    let names = gxt.car_names();
    assert_eq!(names[0].as_deref(), Some("Romero"));
    assert_eq!(names[13].as_deref(), Some("Minx"));
    assert_eq!(names[34].as_deref(), Some("Medicar"));
    assert_eq!(names[54].as_deref(), Some("Tank"));
    // The table covers every CARI model byte; the gaps are `None`.
    assert_eq!(names.len(), 256);
}
/// The briefs list scrolls: with more briefs than fit on the screen a wheel
/// event over the list moves it - the scroll offset of the list grows - the
/// way the original's brief list does when there are more briefs than the
/// screen holds.  The wheel delta is smoothed over frames, so the frames run
/// in a row with the pointer over the list.
#[test]
fn the_briefs_list_scrolls() {
    let mut app = test_app();
    // Enough briefs to outgrow the 640x480 screen: the list must scroll.
    for i in 0..60 {
        app.record_brief("wil_tra", &format!("Brief line number {i} with some text."));
    }
    app.game_root = game_root();
    app.gxt = Gxt::load(data_dir().join("e.gxt").as_path()).unwrap_or_default();
    app.screen = Screen::Briefs;

    let ctx = egui::Context::default();
    let mut clock = 0.0f64;
    // The scroll offset of the briefs list after the last frame.
    let last_offset = std::cell::Cell::new(0.0f32);
    // Run the briefs screen with the wheel over the list for `wheel_frames`
    // frames, then let the smoothing play out.
    let mut run = |wheel_frames: usize, settle_frames: usize| {
        let mut menu_scope: Option<egui::Id> = None;
        for frame in 0..(wheel_frames + settle_frames) {
            clock += 0.016;
            let mut raw = egui::RawInput::default();
            raw.screen_rect = Some(egui::Rect::from_min_max(
                egui::Pos2::ZERO,
                egui::pos2(VIEWPORT.x, VIEWPORT.y),
            ));
            raw.time = Some(clock);
            raw.events
                .push(egui::Event::PointerMoved(egui::pos2(400.0, 300.0)));
            if frame < wheel_frames {
                raw.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Line,
                    delta: egui::vec2(0.0, -3.0),
                    phase: egui::TouchPhase::Move,
                    source: egui::MouseWheelSource::Wheel,
                    modifiers: egui::Modifiers::default(),
                });
            }
            let mut output = ctx.run_ui(raw, |ui| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
                    .show(ui, |ui| {
                        app.paint_frontend_background(ui);
                        app.with_menu_ui(ui, |app, ui| {
                            // The briefs scroll area keeps its state under
                            // this ui's id; remember it for the test.
                            menu_scope = Some(ui.id());
                            app.show_briefs(ui);
                        });
                    });
            });
            output.textures_delta.clear();
            // The frame's output holds the memory lock, so it is dropped
            // before the scroll state is read.
            drop(output);
            let sid = menu_scope.unwrap().with(egui::IdSalt::new("briefs"));
            last_offset.set(
                egui::containers::scroll_area::State::load(&ctx, sid)
                    .map(|state| state.clamped_offset().y)
                    .unwrap_or(0.0),
            );
        }
    };

    run(0, 3);
    let before = last_offset.get();
    run(10, 30);
    let after = last_offset.get();
    assert_eq!(before, 0.0, "the list starts at the top");
    assert!(
        after > 0.0,
        "the briefs list did not scroll on the wheel: offset stayed {after}"
    );
}
