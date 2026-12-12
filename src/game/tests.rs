//! Tests for the game binary.
//!
//! Split out of the game module so the game itself stays focused on the
//! implementation; the behaviour under test is unchanged.

use super::*;
use crate::game::credits::CreditsColor;

/// The directory with the game data.
///
/// The data of the original game is not part of this repository - it is
/// copyrighted and cannot be published - so the tests have to be pointed at
/// an install of the game.  The game finds it the same way the game itself
/// does: the `GTA2_GAME_ROOT` environment variable, the `game_root` key of
/// the settings file, the directory of the repository and the usual install
/// directories.
pub(super) fn game_root() -> PathBuf {
    resolve_game_root(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        Path::new("gta2.toml"),
    )
}

/// The `data` directory of the game.
fn data_dir() -> PathBuf {
    game_root().join("data")
}

/// The intro movie of the install: the last of the movies that are played.
fn intro_movie_of_the_install() -> PathBuf {
    intro_movie_paths(&game_root())
        .last()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn weapons_round_trip_through_save() {
    use crate::weapons::{PlayerWeapons, WeaponType};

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

/// Bare app state for headless UI tests: no game assets, no movie.
fn test_app() -> GameApp {
    GameApp {
        gxt: Gxt::default(),
        settings: Settings::load(Path::new("gta2.toml")),
        settings_path: PathBuf::from("gta2.toml"),
        game_root: PathBuf::from("."),
        save_root: PathBuf::from("."),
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
    }
}

/// An app with the translation file of the game loaded.
///
/// The roll of the credits is read from the GXT file, so the tests of the
/// roll need it.
fn test_app_with_gxt() -> GameApp {
    let mut app = test_app();
    app.gxt = Gxt::load(data_dir().join("e.gxt").as_path()).expect("e.gxt loads");
    app
}

/// An app whose player drives a car of the given model.
///
/// The radio of the car depends on the model: the police and the service
/// vehicles listen to the emergency radio
/// (`sound_obj::IsPoliceOrServiceVehicle_57F090`).
fn test_app_in_car(model: u16) -> GameApp {
    let mut app = test_app();
    let mut renderer = crate::renderer::test_map_renderer();
    renderer.test_car(model);
    renderer.set_player(
        128.5,
        128.5,
        2.0,
        0.0,
        crate::renderer::PlayerSprites::default(),
        None,
    );
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    app.map_renderer = Some(renderer);
    app
}

/// The police and the service vehicles listen to the emergency radio.
///
/// `sound_obj::ChooseRadioEmitterForVehicle_57E6C0` gives them the channel
/// 101 (`GTAudio\101A.WAV`) instead of the music stations.
#[test]
fn the_emergency_vehicles_listen_to_the_emergency_radio() {
    use crate::cars::models;

    let mut app = test_app_in_car(models::COPCAR);
    assert!(app.player_car_is_emergency());
    app.start_car_radio();
    assert_eq!(app.car_radio_station, EMERGENCY_RADIO_CHANNEL);
    assert_eq!(app.car_radio.tuned(), Some(EMERGENCY_RADIO_CHANNEL));

    // The station of an emergency vehicle cannot be changed
    // (`sound_obj::CycleRadioStation_57EEE0`: "can't change their sucky
    // radio station ;)").
    app.cycle_car_radio(1);
    assert_eq!(app.car_radio_station, EMERGENCY_RADIO_CHANNEL);
    assert_eq!(app.car_radio.tuned(), Some(EMERGENCY_RADIO_CHANNEL));
}

/// An ordinary car listens to a music station and its station can be
/// changed.
#[test]
fn an_ordinary_car_has_a_music_station() {
    let mut app = test_app_in_car(13);
    assert!(!app.player_car_is_emergency());
    app.start_car_radio();
    assert!(app.car_radio_station < RADIO_STATION_COUNT);
    let station = app.car_radio_station;
    app.cycle_car_radio(1);
    assert_ne!(app.car_radio_station, station);
    // The cycle goes through the stations and the "radio off" at the end of
    // the list, so the new station can be the last one.
    assert!(app.car_radio_station < RADIO_SELECTION_COUNT);
}

/// The cars of the police and of the services are the ones of
/// `sound_obj::IsPoliceOrServiceVehicle_57F090`.
#[test]
fn the_emergency_vehicles_of_the_engine_are_recognised() {
    use crate::cars::models;

    for model in [
        models::APC,
        models::COPCAR,
        models::FIRETRUK,
        models::GUNJEEP,
        models::JEEP,
        models::MEDICAR,
        models::SWATVAN,
        models::TANK,
        models::EDSELFBI,
    ] {
        assert!(
            models::is_police_or_service_vehicle(model),
            "the model {model} is an emergency vehicle"
        );
    }
    assert!(!models::is_police_or_service_vehicle(13));
}

/// The size of the window of the original game.
const VIEWPORT: egui::Vec2 = egui::vec2(640.0, 480.0);

/// The output of a frame, with the pictures of the frame kept aside.
///
/// The pictures of a frame are applied by the renderer.  The tests only
/// look at them, so they are kept here and the delta of the textures is
/// emptied, like the renderer does when it applies them.
pub(super) struct Frame {
    output: egui::FullOutput,
    pictures: HashMap<egui::TextureId, Arc<egui::ColorImage>>,
}

impl std::ops::Deref for Frame {
    type Target = egui::FullOutput;

    fn deref(&self) -> &egui::FullOutput {
        &self.output
    }
}

impl Frame {
    /// Keep the pictures of the frame and empty the delta of the textures.
    fn new(mut output: egui::FullOutput) -> Self {
        let mut pictures = HashMap::new();
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                match &delta.image {
                    egui::epaint::ImageData::Color(image) => {
                        // A patch is only a part of a picture, so it cannot
                        // be looked at as a whole.
                        if delta.pos.is_none() {
                            pictures.insert(*id, image.clone());
                        }
                    }
                }
            }
        }
        output.textures_delta.clear();
        Self { output, pictures }
    }

    /// The pictures of the frame, by their id.
    pub(super) fn pictures(&self) -> HashMap<egui::TextureId, &egui::ColorImage> {
        self.pictures
            .iter()
            .map(|(id, image)| (*id, image.as_ref()))
            .collect()
    }
}

/// Run a frame and throw the result away.
///
/// The pictures of a frame are applied by the renderer; the frames that are
/// only run to warm the fonts up are thrown away, so their pictures are
/// dropped with them.
pub(super) fn run_a_frame(ctx: &egui::Context, input: egui::RawInput) {
    let mut output = ctx.run_ui(input, |_ui| {});
    output.textures_delta.clear();
}

/// Run a screen inside a real 640x480 egui frame and return what it painted.
///
/// The app is pointed at the data directory of the repository, so the menus
/// find the style file with the bitmap font.
fn render_screen(
    app: &mut GameApp,
    draw: fn(&mut GameApp, &mut egui::Ui),
) -> (egui::Context, Frame) {
    render_screen_in(app, game_root(), draw)
}

/// The same, but with a game root of our own.
fn render_screen_in(
    app: &mut GameApp,
    game_root: PathBuf,
    draw: fn(&mut GameApp, &mut egui::Ui),
) -> (egui::Context, Frame) {
    app.game_root = game_root;
    app.gxt = Gxt::load(data_dir().join("e.gxt").as_path()).unwrap_or_default();

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    let output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| draw(app, ui));
    });
    (ctx, Frame::new(output))
}

/// Run a screen with the picture of the front end behind it, the way the
/// app does it.
fn render_frontend(
    app: &mut GameApp,
    draw: fn(&mut GameApp, &mut egui::Ui),
) -> (egui::Context, Frame) {
    app.game_root = game_root();
    app.gxt = Gxt::load(data_dir().join("e.gxt").as_path()).unwrap_or_default();

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    let output = ctx.run_ui(raw, |ui| {
        // The panel has no margin, like in the app, so the whole window is
        // the design space of the front end.
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(egui::Color32::BLACK))
            .show(ui, |ui| {
                app.paint_frontend_background(ui);
                app.with_menu_ui(ui, |app, ui| draw(app, ui));
            });
    });
    (ctx, Frame::new(output))
}

/// The names of the pictures of the front end that a frame painted.
fn frontend_pictures(ctx: &egui::Context, output: &Frame) -> Vec<String> {
    texture_names(ctx, output)
        .values()
        .filter(|name| name.starts_with("frontend/"))
        .cloned()
        .collect()
}

/// The place of a texture in the list of shapes of a frame.
///
/// The shapes are painted in the order they are in the list, so this says
/// what was drawn on top of what.
fn shape_order(ctx: &egui::Context, output: &Frame, name: &str) -> Option<usize> {
    let names = texture_names(ctx, output);
    let id = names
        .iter()
        .find(|(_, texture_name)| *texture_name == name)
        .map(|(id, _)| *id)?;
    output.shapes.iter().position(|shape| match &shape.shape {
        egui::epaint::Shape::Mesh(mesh) => mesh.texture_id == id,
        egui::epaint::Shape::Rect(rect) => rect
            .brush
            .as_ref()
            .is_some_and(|brush| brush.fill_texture_id == id),
        _ => false,
    })
}

/// The textures of a frame, by their id.
///
/// Only the textures the frame uploaded itself are in here; the atlas of the
/// egui fonts is in there as well, so the caller has to tell them apart.
fn frame_textures(output: &Frame) -> HashMap<egui::TextureId, &egui::ColorImage> {
    output.pictures()
}

/// The names of the textures of the frame.
///
/// The bitmap glyphs are uploaded under the name `sty_font_<font>_<glyph>`,
/// with the colour of the glyph appended when it was recoloured.
fn texture_names(ctx: &egui::Context, output: &Frame) -> HashMap<egui::TextureId, String> {
    let manager = ctx.tex_manager();
    let manager = manager.read();
    frame_textures(output)
        .keys()
        .filter_map(|id| manager.meta(*id).map(|meta| (*id, meta.name.clone())))
        .collect()
}

/// The brightest pixel of a texture, ignoring the transparent ones.
fn brightest_pixel(image: &egui::ColorImage) -> Option<[u8; 4]> {
    image
        .pixels
        .iter()
        .filter(|pixel| pixel[3] != 0)
        .max_by_key(|pixel| pixel[0].max(pixel[1]).max(pixel[2]))
        .map(|pixel| pixel.to_array())
}

/// The rectangle the glyphs of the frame cover.
fn painted_bounds(output: &egui::FullOutput) -> Option<egui::Rect> {
    let mut bounds: Option<egui::Rect> = None;
    for shape in &output.shapes {
        let egui::epaint::Shape::Mesh(mesh) = &shape.shape else {
            continue;
        };
        for vertex in &mesh.vertices {
            let point = egui::pos2(vertex.pos.x, vertex.pos.y);
            bounds = Some(match bounds {
                Some(rect) => rect.union(egui::Rect::from_min_max(point, point)),
                None => egui::Rect::from_min_max(point, point),
            });
        }
    }
    bounds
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

#[test]
fn credits_roll_starts_below_screen_and_only_finishes_after_scrolling() {
    // The roll must not be considered finished on the first frame, or the
    // game would exit before a single line is ever drawn.
    assert!(!credits_finished(0.0, 35.0 * CREDITS_LINE_HEIGHT, 480.0));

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
    assert!(!credits_finished(end - 1.0, roll_height, 480.0));
    assert!(credits_finished(end + 1.0, roll_height, 480.0));
}

#[test]
fn music_track_switches_between_menu_credits_and_ambient() {
    // The credits roll must use A.wav, never the menu track (D.wav).
    assert_eq!(
        music_track(Screen::Credits, false, false),
        MusicTrack::Credits
    );
    assert_eq!(music_track(Screen::Title, false, false), MusicTrack::Menu);
    assert_eq!(
        music_track(Screen::AudioSetup, false, false),
        MusicTrack::Menu
    );
    assert_eq!(
        music_track(Screen::LanguageSetup, false, false),
        MusicTrack::Menu
    );
    assert_eq!(
        music_track(Screen::DisplaySetup, false, false),
        MusicTrack::Menu
    );

    // Areas and bonus stages run the city ambience, including behind the
    // quit-confirmation overlay; the menus switch back to D.wav.
    assert_eq!(
        music_track(Screen::Playing, false, true),
        MusicTrack::Ambient
    );
    // The game is paused behind the pause menu: the world is silent.
    assert_eq!(music_track(Screen::Pause, false, true), MusicTrack::Paused);

    // The intro movie carries its own audio, even over a menu screen.
    assert_eq!(music_track(Screen::Title, true, false), MusicTrack::None);
    assert_eq!(music_track(Screen::Credits, true, false), MusicTrack::None);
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
fn ambient_track_is_present() {
    let path = data_dir().as_path().join("GTAudio").join(AMBIENT_MUSIC);
    assert!(path.exists(), "missing {}", path.display());
}

#[test]
fn every_radio_station_track_is_present() {
    for (file, name) in RADIO_STATIONS {
        let path = data_dir().as_path().join("GTAudio").join(file);
        assert!(path.exists(), "missing {} for {}", path.display(), name);
    }
}

#[test]
fn audio_is_found_for_both_game_root_layouts() {
    // The game root may be the GTA2 install (with a "data" folder) or the
    // data folder itself.  Both must resolve to the same tracks.
    let data = data_dir();
    let install_root = data.parent().expect("GTA2 root");

    let via_install = gtaudio_dir(install_root).join("1.wav");
    let via_data = gtaudio_dir(&data).join("1.wav");
    assert!(via_install.exists(), "missing {}", via_install.display());
    assert!(via_data.exists(), "missing {}", via_data.display());
    assert_eq!(via_install, via_data);

    // The same goes for the sound bank of the original game, which holds the
    // sounds of the front end.  The WAV files that were extracted from it
    // are not part of the original game and are not needed any more.
    let bank_via_install = sound_bank_dir(install_root).join("fstyle.sdt");
    let bank_via_data = sound_bank_dir(&data).join("fstyle.sdt");
    assert!(
        bank_via_install.exists(),
        "missing {}",
        bank_via_install.display()
    );
    assert!(
        bank_via_data.exists(),
        "missing {}",
        bank_via_data.display()
    );
    assert_eq!(bank_via_install, bank_via_data);
}

#[test]
fn level_files_are_found_for_both_game_root_layouts() {
    // The level script holds the parked cars, so it must be found in
    // either layout.
    let data = data_dir();
    let install_root = data.parent().expect("GTA2 root");
    for root in [install_root, data.as_path()] {
        for name in ["ste.sty", "ste.gmp", "ste.scr", "e.gxt", "movie/intro.bik"] {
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

/// The radio stations move with the cars when a car is removed.
///
/// The cars are remembered by their index, so a car that the traffic takes
/// off the road shifts the indices of all the cars behind it.
#[test]
fn the_car_radio_stations_move_with_the_cars() {
    let mut app = test_app();
    app.car_radio_stations.insert(0, 3);
    app.car_radio_stations.insert(1, 4);
    app.car_radio_stations.insert(2, 5);

    // The car with the index 1 is gone.
    app.move_car_radio_stations(1);

    assert_eq!(
        app.car_radio_stations.get(&0),
        Some(&3),
        "the first car keeps its station"
    );
    assert_eq!(
        app.car_radio_stations.get(&1),
        Some(&5),
        "the third car moved one place to the front"
    );
    assert_eq!(
        app.car_radio_stations.len(),
        2,
        "the station of the removed car is gone"
    );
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
    let sty_bytes = std::fs::read(data_dir().as_path().join("ste.sty")).expect("ste.sty");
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
    app.game_root = game_root();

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
    app.game_root = game_root();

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
    app.game_root = game_root();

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
    app.game_root = game_root();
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
    app.game_root = game_root();
    app.car_radio_stations.insert(0, 0);

    let track = gtaudio_dir(&app.game_root).join("1.wav");
    let duration = crate::radio::wav_duration(&track).expect("a duration");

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
    app.game_root = game_root();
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
    app.game_root = game_root();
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
    app.game_root = game_root();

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
    let game_root = game_root();
    let (mut renderer, gmp_map, _start) =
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
    let entered = renderer.toggle_car(&gmp_map);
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
    let left = app.map_renderer.as_mut().unwrap().toggle_car(&gmp_map);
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

/// The original movie of the game is the Bink movie, not the converted copy.
///
/// The original game plays `data\movie\intro.bik` with the Bink decoder of
/// Windows; ffmpeg decodes it as well, so the rebuild does not need the
/// converted MP4 copy.
#[test]
fn the_intro_movie_of_the_install_is_the_bink_movie() {
    let paths = intro_movie_paths(&game_root());
    assert!(!paths.is_empty(), "the install has a movie in data/movie");
    let path = &paths[paths.len() - 1];
    assert!(
        path.ends_with("movie/intro.bik"),
        "the original movie is used: {}",
        path.display()
    );
    assert!(path.exists(), "missing {}", path.display());
}

/// The movies of the original game are played in order.
///
/// The original game plays `preintro.bik` before the intro movie.  The
/// converted copy of the intro is only used when the original is not there.
#[test]
fn the_intro_movies_are_played_in_order() {
    let base = std::env::temp_dir().join(format!("gta2-movie-{}", std::process::id()));
    let folder = base.join("data/movie");
    std::fs::create_dir_all(&folder).expect("the movie folder");
    let preintro = folder.join("preintro.bik");
    let bik = folder.join("intro.bik");
    let mp4 = folder.join("intro.mp4");

    // Neither of them: there is no movie.
    assert!(intro_movie_paths(&base).is_empty());

    // Only the converted copy: it is used.
    std::fs::write(&mp4, b"not a movie").expect("the mp4");
    assert_eq!(intro_movie_paths(&base), vec![mp4.clone()]);

    // The original: it wins over the converted copy.
    std::fs::write(&bik, b"not a movie either").expect("the bik");
    assert_eq!(intro_movie_paths(&base), vec![bik.clone()]);

    // The pre-intro of the original game comes first.
    std::fs::write(&preintro, b"not a movie either").expect("the preintro");
    assert_eq!(
        intro_movie_paths(&base),
        vec![preintro.clone(), bik.clone()]
    );

    let _ = std::fs::remove_dir_all(&base);
}

/// The movies of the original game are played one after the other.
///
/// The original game plays `preintro.bik` before the intro movie.  The test
/// makes two short movies and plays them.
#[test]
fn the_intro_movies_are_played_one_after_the_other() {
    if Command::new(find_ffmpeg())
        .arg("-version")
        .output()
        .is_err()
    {
        // No ffmpeg: the game skips the movie as well.
        return;
    }
    let base = std::env::temp_dir().join(format!("gta2-movies-{}", std::process::id()));
    let folder = base.join("data/movie");
    std::fs::create_dir_all(&folder).expect("the movie folder");
    // A short movie: a black picture of half a second.
    let source = base.join("black.mp4");
    let made = Command::new(find_ffmpeg())
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=black:s=64x64:d=0.5",
            "-r",
            "15",
            "-pix_fmt",
            "yuv420p",
            "-y",
        ])
        .arg(&source)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !made {
        let _ = std::fs::remove_dir_all(&base);
        return;
    }
    std::fs::copy(&source, folder.join("preintro.bik")).expect("the preintro");
    std::fs::copy(&source, folder.join("intro.bik")).expect("the intro");

    let mut app = test_app();
    app.game_root = base.clone();
    assert!(app.movie_start(), "the movie starts");
    assert_eq!(app.movie.movie_index, 0, "the pre-intro is played first");
    // Play the movies.
    let deadline = Instant::now() + std::time::Duration::from_secs(30);
    while !app.movie_update() && Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(!app.movie.playing, "the movies are over");
    assert_eq!(app.movie.movie_index, 2, "both movies were played");
    let _ = std::fs::remove_dir_all(&base);
}

/// The frames of the movie keep the frame rate of the movie.
///
/// The picture and the sound of the movie have to stay in step, so the
/// frames are shown at the frame rate of the movie, measured from the
/// moment it started.
#[test]
fn the_frames_of_the_movie_keep_its_frame_rate() {
    let start = Instant::now();
    // The movie of the original game has 15 frames per second.
    let fps: f64 = 14.984;
    let first = movie_frame_time(start, 0, fps as f32);
    assert_eq!(first, start, "the first frame is shown at once");
    let step = (movie_frame_time(start, 1, fps as f32) - first).as_secs_f64();
    assert!(
        (step - 1.0 / fps).abs() < 0.0001,
        "the frames are 1/{fps} s apart: {step}"
    );
    // The tenth frame is ten steps after the first one.
    let tenth = (movie_frame_time(start, 10, fps as f32) - first).as_secs_f64();
    assert!(
        (tenth - 10.0 * step).abs() < 0.001,
        "the frames keep their distance: {tenth}"
    );
}

/// The Bink movie of the original game is decoded by ffmpeg.
///
/// The movie is 640x480 with 15 frames per second, like the original.  The
/// test needs ffmpeg and ffprobe; without them the game skips the movie, so
/// the test is skipped as well.
#[test]
fn the_intro_movie_of_the_game_is_decoded_by_ffmpeg() {
    if Command::new(find_ffprobe())
        .arg("-version")
        .output()
        .is_err()
    {
        // No ffprobe: the game cannot find the size of the movie either.
        return;
    }
    let path = intro_movie_of_the_install();
    if !path.exists() {
        return;
    }
    let (width, height) = probe_movie_size(&path);
    assert_eq!((width, height), (640, 480), "the original movie is 640x480");
    let fps = probe_movie_fps(&path);
    assert!(
        (fps - 14.984).abs() < 0.02,
        "the movie has 15 frames per second: {fps}"
    );

    // Decode the first frames of the movie.
    let mut child = match Command::new(find_ffmpeg())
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
        // Without ffmpeg the game skips the movie, so there is nothing to
        // test.
        Err(_) => return,
    };
    let mut buf = vec![0u8; (width * height * 4) as usize];
    let mut frames = 0;
    let mut lit = false;
    for _ in 0..20 {
        if child
            .stdout
            .as_mut()
            .expect("the pipe of ffmpeg")
            .read_exact(&mut buf)
            .is_err()
        {
            break;
        }
        frames += 1;
        // The movie fades in from black, so one of the frames has a pixel
        // that is not black.
        if buf
            .chunks(4)
            .any(|px| px[0] > 32 || px[1] > 32 || px[2] > 32)
        {
            lit = true;
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(frames, 20, "the frames are decoded");
    assert!(lit, "the movie has a picture");
}

/// The frames of the movie can be read in real time.
///
/// The frames have to be read faster than they are shown, or the picture
/// stutters.  The test reads the first second of the real movie the way the
/// game does.
#[test]
fn the_frames_of_the_movie_are_read_in_real_time() {
    if Command::new(find_ffprobe())
        .arg("-version")
        .output()
        .is_err()
    {
        return;
    }
    let path = intro_movie_of_the_install();
    if !path.exists() {
        return;
    }
    let (width, height) = probe_movie_size(&path);
    let fps = probe_movie_fps(&path);
    let mut child = match Command::new(find_ffmpeg())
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
        Err(_) => return,
    };
    let mut buf = vec![0u8; (width * height * 4) as usize];
    let started = Instant::now();
    // The frames of the first second of the movie.
    let count = fps.round() as u64;
    for frame in 0..count {
        // The game waits for the frame that is due.
        let due = movie_frame_time(started, frame, fps);
        while Instant::now() < due {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let read = child
            .stdout
            .as_mut()
            .expect("the pipe of ffmpeg")
            .read_exact(&mut buf);
        assert!(read.is_ok(), "the frame {frame} is decoded");
    }
    let elapsed = started.elapsed().as_secs_f64();
    let _ = child.kill();
    let _ = child.wait();
    // The last frame of the second is due at (count - 1) / fps.
    let expected = (count - 1) as f64 / fps as f64;
    assert!(
        elapsed < expected + 0.2,
        "the frames are read in time: {elapsed} s instead of {expected} s"
    );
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

/// The roll of the credits is read from the GXT file and has the colours
/// the original game gives it.
#[test]
fn credits_data_has_the_colors_and_the_text_of_the_original() {
    let app = test_app_with_gxt();
    let lines = app.credits_data();
    assert!(lines.len() > 20, "the roll is too short: {}", lines.len());
    // The name of the game is cyan in the original.
    assert!(lines
        .iter()
        .any(|line| line.color == CreditsColor::Cyan && line.text == "GTA2"));
    // The names of the team are blue.
    assert!(lines
        .iter()
        .any(|line| line.color == CreditsColor::Blue && line.text == "KEITH HAMILTON"));
    // The headings of the sections are white.
    assert!(lines
        .iter()
        .any(|line| line.color == CreditsColor::White && line.text == "LEAD PROGRAMMER"));
    assert!(lines.iter().any(|line| line.text.contains("1999")));
}

/// The roll of the credits starts right away.
///
/// The entry `credits` of the GXT file begins with twenty empty lines, but
/// the engine never uses the space that is stored above the first line of the
/// roll: the first line appears at the bottom of the screen at once.
#[test]
fn the_credits_roll_starts_without_a_leading_gap() {
    let app = test_app_with_gxt();
    let lines = app.credits_data();
    let first = lines.first().expect("the roll has a first line");
    assert_eq!(
        first.space_before, 0.0,
        "the roll waits for the empty lines at its start"
    );
    assert_eq!(
        first.text, "A",
        "the roll does not start with the first line"
    );
    // The empty lines inside of the roll still take their space.
    assert!(
        lines.iter().any(|line| line.space_before > 0.0),
        "the empty lines of the roll do not take any space"
    );
}

/// The first sentence of the roll is written on several lines.
///
/// The whole sentence is too wide for the black column of `credits.tga`, so
/// the GXT file breaks it up.
#[test]
fn the_first_sentence_of_the_credits_is_broken_into_several_lines() {
    let app = test_app_with_gxt();
    let lines = app.credits_data();
    let start = lines
        .iter()
        .position(|line| line.text == "A")
        .expect("the roll starts with the sentence of Rockstar");
    assert_eq!(
        lines[start..start + 6]
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        ["A", "ROCKSTAR", "PRODUCTION", "OF A", "DMA DESIGN", "GAME"],
        "the sentence is not written on several lines"
    );
}

/// Every line of the credits roll fits between the artwork.
///
/// The picture of the credits has its artwork on the left (up to `x = 120`)
/// and on the right (from `x = 520`); the lines are centred in the black
/// column between them, so a wider line runs over the artwork.
#[test]
fn the_credits_lines_fit_between_the_artwork() {
    use crate::sty_font::{ColorMode, TextStyle};

    let root = game_root();
    let mut font = load_menu_font(&root).expect("the font of the style file");
    let ctx = egui::Context::default();
    // The first frame loads the fonts of egui, which draw the characters
    // the fonts of the style file do not have.
    run_a_frame(&ctx, egui::RawInput::default());

    let app = test_app_with_gxt();
    for line in app.credits_data() {
        if line.text.is_empty() {
            continue;
        }
        // The roll has one font; the colour of a line is the palette the
        // font is drawn with.
        let mut style =
            TextStyle::new(CREDITS_FONT, 1.0, egui::Color32::WHITE, CREDITS_LINE_HEIGHT)
                .with_uppercase(true)
                .with_color_mode(ColorMode::Multiply)
                .with_palette(credits_palette(line.color));
        if let Some(advance) = font.space_advance(CREDITS_FONT) {
            style.space_advance = Some(advance);
        }
        let width = font.measure_text(&ctx, &line.text, &style).x;
        assert!(
            width <= CREDITS_TEXT_WIDTH,
            "the line {:?} is {width} pixels wide, the black column is {CREDITS_TEXT_WIDTH}",
            line.text
        );
    }
}

#[test]
fn credits_roll_paints_visible_text() {
    let mut app = test_app_with_gxt();
    app.credits_lines = app.credits_data();
    // Scroll far enough that the heading and the first names are on screen.
    let (ctx, output) = render_screen(&mut app, |app, ui| app.paint_credits(ui, 850.0));

    let names = texture_names(&ctx, &output);
    assert!(
        names.values().any(|name| name.starts_with("sty_font_")),
        "the credits roll is not drawn with the bitmap font"
    );
    // The roll is drawn with one font of the style file; the colour of a
    // line is the palette the font is drawn with.
    assert!(
        names
            .values()
            .any(|name| name.starts_with(&format!("sty_font_{CREDITS_FONT}_"))),
        "the credits roll does not use the font {CREDITS_FONT} of the style file"
    );
    // The white lines and the blue lines of the roll use two palettes.
    let prefix = format!("sty_font_{CREDITS_FONT}_");
    let palettes: Vec<&String> = names
        .values()
        .filter(|name| name.starts_with(&prefix))
        .collect();
    assert!(
        palettes
            .iter()
            .any(|name| name.ends_with(&format!("pal{}", CREDITS_PALETTE_WHITE))),
        "the white lines of the roll do not use their palette: {palettes:?}"
    );
    assert!(
        palettes
            .iter()
            .any(|name| name.ends_with(&format!("pal{}", CREDITS_PALETTE_BLUE))),
        "the blue lines of the roll do not use their palette: {palettes:?}"
    );
}

/// The red font of the style file belongs to the selected entry of a menu.
///
/// The roll of the credits must not use it: its letters have a blue shadow.
#[test]
fn the_red_font_is_only_used_for_the_selected_menu_entry() {
    let mut app = test_app_with_gxt();
    app.credits_lines = app.credits_data();
    let (ctx, output) = render_screen(&mut app, |app, ui| app.paint_credits(ui, 400.0));

    let names = texture_names(&ctx, &output);
    assert!(
        !names.values().any(|name| name.starts_with("sty_font_12_")),
        "the roll of the credits uses the red font of the style file"
    );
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

/// Every area has a bank of sounds, and the bank is the one of its city.
///
/// The style of an area has the same name as the bank of the sounds of its
/// city (`wil`, `ste` and `bil`), so the style says which bank belongs to
/// the area.  The bonus stages use the bank of the city they belong to.
#[test]
fn every_area_has_a_bank_of_sounds() {
    for (area, bank) in [
        (0usize, Bank::Downtown),
        (1, Bank::Residential),
        (2, Bank::Industrial),
    ] {
        assert_eq!(
            MapSelection::area(area).sound_bank(),
            Some(bank),
            "area {area}"
        );
    }
    // The bonus stages A..=I belong to the three cities in turn.
    for (stage, bank) in (0..9).zip([
        Bank::Downtown,
        Bank::Downtown,
        Bank::Downtown,
        Bank::Residential,
        Bank::Residential,
        Bank::Residential,
        Bank::Industrial,
        Bank::Industrial,
        Bank::Industrial,
    ]) {
        assert_eq!(
            MapSelection::bonus(stage).sound_bank(),
            Some(bank),
            "bonus stage {stage}"
        );
    }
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

// ---------------------------------------------------------------------------
// The settings file (`gta2.toml`)
// ---------------------------------------------------------------------------

/// Load the settings from a TOML snippet written to a temporary file.
fn settings_from_toml(name: &str, text: &str) -> Settings {
    let path = std::env::temp_dir().join(format!(
        "gta2_test_settings_{name}_{:x}.toml",
        std::process::id()
    ));
    std::fs::write(&path, text).unwrap();
    let settings = Settings::load(&path);
    let _ = std::fs::remove_file(&path);
    settings
}

/// A fresh temporary directory to save a settings file into.
fn settings_tmp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "gta2_test_settings_{name}_{:x}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn settings_roundtrip_through_toml() {
    let dir = settings_tmp_dir("roundtrip");
    let path = dir.join("gta2.toml");

    let mut s = Settings::load(Path::new("/nonexistent/gta2.toml"));
    s.language = 'f';
    s.gamma = 17;
    s.cd_vol = 40;
    s.sfx_vol = 90;
    s.lighting_mode = LightingMode::Dusk;
    s.move_forward_dik = 0x11;
    s.radio_station = 3;
    s.save(&path).unwrap();

    let loaded = Settings::load(&path);
    assert_eq!(loaded.language, 'f');
    assert_eq!(loaded.gamma, 17);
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

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn settings_malformed_file_falls_back_to_the_defaults() {
    let s = settings_from_toml("malformed", "this is not = = toml\n");
    assert_eq!(s.language, DEFAULT_LANGUAGE);
    assert_eq!(s.gamma, 10);
    assert_eq!(s.move_forward_dik, 0xC8);
}

// ---------------------------------------------------------------------------
// The input mapping and the game-root probe
// ---------------------------------------------------------------------------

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

/// A player for the cheat tests.
fn test_player() -> crate::renderer::Player {
    crate::renderer::Player::new(
        0.0,
        0.0,
        0.0,
        0.0,
        crate::renderer::PlayerSprites::default(),
    )
}

/// Apply a cheat code to a player.
///
/// The codes that change the world get a state of their own here; the tests
/// that care about them use the state directly.
fn apply_cheat(cheat: Cheat, player: &mut crate::renderer::Player) {
    CheatState::default().apply(cheat, player);
}

/// Type a word into a cheat buffer; returns the code that completed.
fn type_cheat(buffer: &mut CheatBuffer, word: &str) -> Option<Cheat> {
    let mut cheat = None;
    for ch in word.chars() {
        if let Some(completed) = buffer.push(ch) {
            assert!(cheat.is_none(), "only one code completes at a time");
            cheat = Some(completed);
        }
    }
    cheat
}

/// Every cheat code is matched by its letters.
#[test]
fn the_cheat_codes_are_matched_by_their_letters() {
    for (code, expected) in Cheat::ALL {
        let mut buffer = CheatBuffer::default();
        assert_eq!(
            type_cheat(&mut buffer, code),
            Some(*expected),
            "the code {code} does not fire"
        );
        // The buffer is empty again: the next letter starts a new code.
        assert_eq!(buffer.push('x'), None);
    }
}

/// The cheat codes are not case sensitive.
#[test]
fn the_cheat_codes_are_not_case_sensitive() {
    let mut buffer = CheatBuffer::default();
    assert_eq!(
        type_cheat(&mut buffer, "GoDoFgTa"),
        Some(Cheat::GodOfGta),
        "the code fires whatever case it is typed in"
    );
}

/// A letter that does not fit a code starts the code over.
#[test]
fn a_wrong_letter_starts_the_cheat_code_over() {
    let mut buffer = CheatBuffer::default();
    assert_eq!(type_cheat(&mut buffer, "godxofgta"), None);
    assert_eq!(type_cheat(&mut buffer, "godofgta"), Some(Cheat::GodOfGta));
}

/// A cheat code typed in the game fires.
#[test]
fn a_cheat_code_typed_in_the_game_fires() {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    for key in [
        egui::Key::G,
        egui::Key::O,
        egui::Key::D,
        egui::Key::O,
        egui::Key::F,
        egui::Key::G,
        egui::Key::T,
        egui::Key::A,
    ] {
        // The key is pressed and released again: egui marks the press of a
        // key that is still down as a repeat, and a repeat is not a letter.
        input.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        input.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
    }

    let mut buffer = CheatBuffer::default();
    let mut fired = None;
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            for ch in typed_chars_this_frame(ui) {
                if let Some(cheat) = buffer.push(ch) {
                    fired = Some(cheat);
                }
            }
        });
    });
    output.textures_delta.clear();
    assert_eq!(fired, Some(Cheat::GodOfGta));
}

/// A cheat code that is recognised plays the sound of the front end.
///
/// The cheats of the rebuild are entered while the game is running, so the
/// sound is played there and not in the menus.
#[test]
fn a_cheat_code_that_is_recognised_plays_the_cheat_sound() {
    let mut app = test_app();
    let chars: Vec<char> = "godofgta".chars().collect();
    let fired = app.apply_typed_cheats(&chars);
    assert_eq!(fired, vec![Cheat::GodOfGta]);
    assert!(
        app.sfx
            .played()
            .contains(&PlayedSound::FrontEnd(SfxId::Cheat)),
        "the sound of the cheat is played"
    );
}

/// Letters that do not complete a cheat code do not play a sound.
#[test]
fn letters_that_do_not_complete_a_cheat_code_play_no_sound() {
    let mut app = test_app();
    let chars: Vec<char> = "godxofgta".chars().collect();
    let fired = app.apply_typed_cheats(&chars);
    assert!(fired.is_empty(), "the code does not fire");
    assert!(
        app.sfx.played().is_empty(),
        "no sound is played for a code that does not fire"
    );
}

/// The old names of the sounds lead to the sounds of the bank.
#[test]
fn the_old_names_of_the_sounds_lead_to_the_sounds() {
    for sound in SfxId::ALL {
        let app = test_app();
        app.play_sfx(sound.legacy_name());
        assert_eq!(
            app.sfx.played(),
            vec![PlayedSound::FrontEnd(*sound)],
            "{} does not lead to its sound",
            sound.legacy_name()
        );
    }
}

/// `GODOFGTA` gives every weapon the maximum amount of ammo.
#[test]
fn godofgta_gives_every_weapon_the_maximum_ammo() {
    use crate::weapons::{PlayerWeapons, WeaponType};

    let mut player = test_player();
    apply_cheat(Cheat::GodOfGta, &mut player);

    for index in 0..PlayerWeapons::ped_weapon_count() as u8 {
        let Some(kind) = WeaponType::from_index(index) else {
            continue;
        };
        let Some(weapon) = player.weapons.weapon(kind) else {
            continue;
        };
        if kind.default_ammo() == 0 {
            // The weapons the engine never hands out stay out of the list.
            assert_eq!(weapon.clips(), 0, "{:?} has no ammo", kind);
            continue;
        }
        assert_eq!(
            weapon.clips(),
            crate::weapons::MAX_PED_AMMO_CLIPS,
            "{:?} has the maximum ammo",
            kind
        );
    }
}

/// `DANISGOD` adds $200,000 and `MUCHCASH` adds $500,000.
#[test]
fn the_money_cheats_add_money() {
    let mut player = test_player();
    apply_cheat(Cheat::DanisGod, &mut player);
    assert_eq!(player.score(), 200_000);
    apply_cheat(Cheat::MuchCash, &mut player);
    assert_eq!(player.score(), 700_000);
}

/// `IAMDAVEJ` sets the score to the maximum.
#[test]
fn iamdavej_sets_the_maximum_score() {
    let mut player = test_player();
    apply_cheat(Cheat::IamDaveJ, &mut player);
    assert_eq!(player.score(), crate::renderer::MAX_SCORE);
    assert_eq!(player.score(), 9_999_999);
}

/// The money never goes past the maximum.
#[test]
fn the_money_never_goes_past_the_maximum() {
    let mut player = test_player();
    apply_cheat(Cheat::IamDaveJ, &mut player);
    apply_cheat(Cheat::MuchCash, &mut player);
    assert_eq!(player.score(), crate::renderer::MAX_SCORE);
}

/// `DAVEMOON` gives the pistol, the dual pistol and the machine gun the
/// maximum amount of ammo.
#[test]
fn davemoon_gives_three_weapons_the_maximum_ammo() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    apply_cheat(Cheat::DaveMoon, &mut player);

    for kind in [WeaponType::Pistol, WeaponType::DualPistol, WeaponType::Smg] {
        let weapon = player.weapons.weapon(kind).expect("the weapon");
        assert_eq!(
            weapon.clips(),
            crate::weapons::MAX_PED_AMMO_CLIPS,
            "{:?} has the maximum ammo",
            kind
        );
    }
    // The other weapons stay empty.
    let shotgun = player
        .weapons
        .weapon(WeaponType::Shotgun)
        .expect("the weapon");
    assert_eq!(shotgun.clips(), 0, "the shotgun is not given");
}

/// `VOLTFEST` gives the electro gun infinite ammo and `FLAMEON` the
/// flamethrower.
#[test]
fn the_infinite_ammo_cheats_give_infinite_ammo() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    apply_cheat(Cheat::VoltFest, &mut player);
    let gun = player
        .weapons
        .weapon(WeaponType::ElectroGun)
        .expect("the weapon");
    assert!(gun.is_infinite_ammo());
    assert_eq!(gun.clips(), 0xFF);

    apply_cheat(Cheat::FlameOn, &mut player);
    let flamethrower = player
        .weapons
        .weapon(WeaponType::Flamethrower)
        .expect("the weapon");
    assert!(flamethrower.is_infinite_ammo());
}

/// A weapon with infinite ammo keeps it when the ammo is filled up.
#[test]
fn a_full_ammo_cheat_keeps_the_infinite_ammo() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    apply_cheat(Cheat::VoltFest, &mut player);
    apply_cheat(Cheat::GodOfGta, &mut player);
    let gun = player
        .weapons
        .weapon(WeaponType::ElectroGun)
        .expect("the weapon");
    assert!(gun.is_infinite_ammo(), "infinite is more than the maximum");
}

/// The codes that change the dummy peds.
///
/// `BUCKFAST` makes them muggers, `NEKKID` naked and `LASVEGAS` elvises.
#[test]
fn the_cheat_codes_change_the_look_of_the_dummy_peds() {
    use crate::renderer::DummyLook;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    assert_eq!(cheats.dummy_look(), None, "there is no cheat at the start");

    cheats.apply(Cheat::BuckFast, &mut player);
    assert_eq!(cheats.dummy_look(), Some(DummyLook::Mugger));

    cheats.apply(Cheat::Nekkid, &mut player);
    assert_eq!(
        cheats.dummy_look(),
        Some(DummyLook::Naked),
        "the last code wins"
    );

    cheats.apply(Cheat::LasVegas, &mut player);
    assert_eq!(cheats.dummy_look(), Some(DummyLook::Elvis));
}

/// `SCHURULZ` gives the double damage power-up that never wears off,
/// `RSJABBER` the invulnerability and `HUNSRUS` the invisibility.
#[test]
fn the_powerup_cheats_give_the_powerups_forever() {
    use crate::renderer::PowerUp;

    let mut player = test_player();
    let mut cheats = CheatState::default();

    cheats.apply(Cheat::Schurulz, &mut player);
    assert!(
        player.powerups.is_infinite(PowerUp::DoubleDamage),
        "the double damage never wears off"
    );
    assert!(player.powerups.is_active(PowerUp::DoubleDamage));

    cheats.apply(Cheat::Rsjabber, &mut player);
    assert!(
        player.powerups.is_infinite(PowerUp::Invulnerability),
        "the invulnerability never wears off"
    );
    assert!(player.is_invulnerable(), "the player cannot be hurt");

    cheats.apply(Cheat::Hunsrus, &mut player);
    assert!(
        player.powerups.is_infinite(PowerUp::Invisibility),
        "the invisibility never wears off"
    );
    assert!(player.is_invisible(), "the player is invisible");
}

/// The power-up cheats stay on when the player goes to another area.
///
/// The player entity is built again for the new area, so the power-ups of
/// the cheat codes are given to the new player.
#[test]
fn the_powerup_cheats_stay_on_when_the_area_changes() {
    use crate::renderer::PowerUp;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::Schurulz, &mut player);
    cheats.apply(Cheat::Hunsrus, &mut player);

    // The player of the next area.
    let mut new_player = test_player();
    cheats.apply_to_player(&mut new_player);

    assert!(new_player.powerups.is_infinite(PowerUp::DoubleDamage));
    assert!(new_player.powerups.is_infinite(PowerUp::Invisibility));
    assert!(new_player.is_invisible());
}

/// `NOMORECHEATING` takes the power-ups of the cheat codes away.
#[test]
fn nomorecheating_takes_the_powerups_away() {
    use crate::renderer::PowerUp;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::Schurulz, &mut player);
    cheats.apply(Cheat::Rsjabber, &mut player);
    cheats.apply(Cheat::Hunsrus, &mut player);

    cheats.apply(Cheat::NoMoreCheating, &mut player);

    assert!(!player.powerups.is_infinite(PowerUp::DoubleDamage));
    assert!(!player.powerups.is_infinite(PowerUp::Invulnerability));
    assert!(!player.powerups.is_infinite(PowerUp::Invisibility));
    assert!(!player.is_invulnerable(), "the player can be hurt again");
    assert!(!player.is_invisible(), "the player is visible again");
}

/// `NOMORECHEATING` undoes the codes that were entered before.
#[test]
fn nomorecheating_undoes_the_cheat_codes() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::BuckFast, &mut player);
    cheats.apply(Cheat::VoltFest, &mut player);

    {
        let gun = player
            .weapons
            .weapon(WeaponType::ElectroGun)
            .expect("the weapon");
        assert!(gun.is_infinite_ammo(), "the electro gun has infinite ammo");
    }

    cheats.apply(Cheat::NoMoreCheating, &mut player);

    assert_eq!(
        cheats.dummy_look(),
        None,
        "the dummy peds are ordinary again"
    );
    let gun = player
        .weapons
        .weapon(WeaponType::ElectroGun)
        .expect("the weapon");
    assert!(!gun.is_infinite_ammo(), "the infinite ammo is taken away");
    assert_eq!(
        gun.clips(),
        crate::weapons::MAX_PED_AMMO_CLIPS,
        "the weapon is full instead of infinite"
    );
}

/// The money the player has earned stays when the cheats are undone.
#[test]
fn the_money_stays_when_the_cheats_are_undone() {
    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::MuchCash, &mut player);
    cheats.apply(Cheat::NoMoreCheating, &mut player);
    assert_eq!(player.score(), 500_000);
}

/// A cheat code typed during the game reaches the peds.
///
/// The letters are typed as key events, the way a player types them.
#[test]
fn a_cheat_code_typed_in_the_game_changes_the_peds() {
    use crate::renderer::DummyLook;

    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(3));
    // The map is not loaded in the test, so the game does not try to load it.
    app.map_load_attempted = true;

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    for key in [
        egui::Key::B,
        egui::Key::U,
        egui::Key::C,
        egui::Key::K,
        egui::Key::F,
        egui::Key::A,
        egui::Key::S,
        egui::Key::T,
    ] {
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
    }

    let mut output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.show_playing(ui));
    });
    output.textures_delta.clear();

    assert_eq!(
        app.cheats.dummy_look(),
        Some(DummyLook::Mugger),
        "the code changes the look of the dummy peds"
    );
    let renderer = app.map_renderer.as_ref().expect("the renderer");
    assert_eq!(
        renderer.dummy_look(),
        Some(DummyLook::Mugger),
        "the renderer gives the new look to the peds that come after"
    );
}

/// A power-up cheat code typed in the game reaches the player.
///
/// The letters are typed as key events, the way a player types them.
#[test]
fn a_powerup_cheat_code_typed_in_the_game_reaches_the_player() {
    use crate::renderer::PowerUp;

    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(3));
    // The map is not loaded in the test, so the game does not try to load it.
    app.map_load_attempted = true;

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    for key in [
        egui::Key::S,
        egui::Key::C,
        egui::Key::H,
        egui::Key::U,
        egui::Key::R,
        egui::Key::U,
        egui::Key::L,
        egui::Key::Z,
    ] {
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
    }

    let mut output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.show_playing(ui));
    });
    output.textures_delta.clear();

    let renderer = app.map_renderer.as_ref().expect("the renderer");
    let player = renderer.player().expect("the player");
    assert!(
        player.powerups.is_infinite(PowerUp::DoubleDamage),
        "the double damage never wears off"
    );
}

/// The electro baton is a legacy weapon: no level places its pickup.
///
/// The weapon pickups are the models 200 to 227 (`Ped::HandlePickupCollision_45DE80`),
/// the weapon is the model minus 200.  The model 207 - the electro baton -
/// is in none of the levels, so the game never hands the weapon out.
#[test]
fn no_level_places_the_electro_baton() {
    let mut scripts = Vec::new();
    collect_scripts(data_dir().as_path(), &mut scripts);
    assert!(!scripts.is_empty(), "the levels are there");
    for path in scripts {
        let data = std::fs::read(&path).expect("the level script");
        let Some(script) = crate::scr::ScrFile::parse(&data) else {
            continue;
        };
        for object in script.objects() {
            assert_ne!(
                object.model,
                207,
                "{} places the electro baton",
                path.display()
            );
        }
    }
}

/// The level scripts below a directory.
fn collect_scripts(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_scripts(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "scr") {
            out.push(path);
        }
    }
}

/// The infinity sign of the infinite ammo is drawn with the standard font.
///
/// The bitmap font of the original game does not have the character, so
/// the characters it is missing are drawn with the standard font of egui.
#[test]
fn the_standard_font_has_the_infinity_sign() {
    let ctx = egui::Context::default();
    let font_id = egui::FontId::proportional(20.0);
    // The fonts are built in the first frame.
    let mut has_sign = false;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
        has_sign = ctx.fonts_mut(|f| f.has_glyph(&font_id, '\u{221e}'));
    });
    output.textures_delta.clear();
    assert!(
        has_sign,
        "the infinity sign can be drawn with the standard font"
    );

    // The bitmap font of the game does not have the sign itself - that is
    // why the standard font is needed behind it.  The style file of the
    // original game is not part of the repository, so the test is skipped
    // when the game is not installed.
    let root = game_root();
    let Some(mut font) = load_menu_font(&root) else {
        eprintln!("the game is not installed; the test is skipped");
        return;
    };
    assert!(
        !font.has_glyph(&ctx, 0, '\u{221e}'),
        "the bitmap font of the game has the infinity sign after all"
    );
}

// ---------------------------------------------------------------------------
// The pictures of the front end
// ---------------------------------------------------------------------------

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

/// Write the HUD as a picture, so it can be looked at.
///
/// The picture is written into `target/hud-preview`; the folder can be
/// changed with the environment variable `GTA2_PREVIEW_DIR`.
#[test]
#[ignore]
fn write_the_preview_of_the_hud() {
    let folder =
        std::env::var("GTA2_PREVIEW_DIR").unwrap_or_else(|_| "target/hud-preview".to_string());
    let folder = PathBuf::from(folder);

    let root = game_root();
    let sty_data = std::fs::read(root.join("data/wil.sty")).expect("wil.sty");
    let gmp_data = std::fs::read(root.join("data/wil.gmp")).expect("wil.gmp");
    let sty = StyFile::parse(&sty_data).expect("wil.sty parses");
    let pal_data = sty.extract_palette_data();
    let gmp = parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = MapRenderer::new(sty, pal_data).expect("renderer");
    renderer.brightness = 1.0; // Default brightness.
    renderer.set_player(159.5, 139.5, 2.0, 0.0, PlayerSprites::default(), Some(&gmp));
    // The clock of the day, the money, the armour and the weapon in the
    // hands - everything the HUD shows.
    renderer.clock = 12.0 * 60.0 + 34.0;
    renderer.radio_station_name = Some("Rise FM".to_string());
    renderer.radio_station_timer = 5.0;
    {
        let player = renderer.player_mut().expect("player");
        player.add_armour(60);
        player.set_score(9_999_999);
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 99);
    }

    let ctx = egui::Context::default();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(VIEWPORT.x, VIEWPORT.y),
        )),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render(ui, &gmp);
            renderer.draw_hud(ui);
        });
    });
    let frame = Frame::new(output);
    let pixels = preview::render_frame(&ctx, &frame, VIEWPORT.x as usize, VIEWPORT.y as usize);
    let path = folder.join("hud.png");
    preview::write_png(&path, VIEWPORT.x as usize, VIEWPORT.y as usize, &pixels);
    println!("wrote {}", path.display());

    // The corner with the HUD, three times as big.
    let (left, top, width, height) = (380usize, 0usize, 260usize, 160usize);
    let scale = 3;
    let mut zoom = vec![0u8; width * scale * height * scale * 4];
    for y in 0..height * scale {
        for x in 0..width * scale {
            let source = ((top + y / scale) * VIEWPORT.x as usize + left + x / scale) * 4;
            let target = (y * width * scale + x) * 4;
            zoom[target..target + 4].copy_from_slice(&pixels[source..source + 4]);
        }
    }
    let path = folder.join("hud_zoom.png");
    preview::write_png(&path, width * scale, height * scale, &zoom);
    println!("wrote {}", path.display());
}

/// Write the screens of the front end as pictures, so they can be looked
/// at.
///
/// The pictures are written into `target/frontend-preview`; the folder can
/// be changed with the environment variable `GTA2_PREVIEW_DIR`.
#[test]
#[ignore]
fn write_the_previews_of_the_front_end() {
    let folder =
        std::env::var("GTA2_PREVIEW_DIR").unwrap_or_else(|_| "target/frontend-preview".to_string());
    let folder = PathBuf::from(folder);

    let screens: Vec<(&str, Screen, fn(&mut GameApp, &mut egui::Ui))> = vec![
        ("title", Screen::Title, |app, ui| app.show_title(ui)),
        ("play_menu", Screen::PlayMenu, |app, ui| {
            app.show_play_menu(ui)
        }),
        ("pause_menu", Screen::PauseMenu, |app, ui| {
            app.show_pause_menu(ui)
        }),
        ("area_select", Screen::AreaSelect, |app, ui| {
            app.show_area_select(ui)
        }),
        ("options", Screen::OptionsMenu, |app, ui| {
            app.show_options_menu(ui)
        }),
        ("high_scores", Screen::ViewHighScores, |app, ui| {
            app.show_high_scores(ui)
        }),
        ("credits", Screen::Credits, |app, ui| {
            app.paint_credits(ui, 850.0);
            app.paint_credits_mask(ui);
        }),
        ("credits_start", Screen::Credits, |app, ui| {
            app.paint_credits(ui, 100.0);
            app.paint_credits_mask(ui);
        }),
        ("credits_green", Screen::Credits, |app, ui| {
            app.paint_credits(ui, 1600.0);
            app.paint_credits_mask(ui);
        }),
        ("find_game", Screen::FindGame, |app, ui| {
            app.show_find_game(ui)
        }),
    ];

    for (name, screen, draw) in screens {
        let mut app = test_app_with_gxt();
        app.screen = screen;
        app.find_game_path = "~/Documents/GTA2".to_string();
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
        app.credits_lines = app.credits_data();
        let (ctx, output) = render_frontend(&mut app, draw);
        let pixels = preview::render_frame(&ctx, &output, VIEWPORT.x as usize, VIEWPORT.y as usize);
        let path = folder.join(format!("{name}.png"));
        preview::write_png(&path, VIEWPORT.x as usize, VIEWPORT.y as usize, &pixels);
        println!("wrote {}", path.display());
    }

    // The row of the bonus stages of the screen that starts a new game wears
    // the picture of the group of the stage: the stages A to C share the
    // first one, D to F the second and G to I the third.
    for (stage, name) in [
        (0usize, "area_select_bonus_a"),
        (3, "area_select_bonus_d"),
        (6, "area_select_bonus_g"),
    ] {
        let mut app = test_app();
        app.screen = Screen::AreaSelect;
        app.menu_selected = 1;
        app.bonus_cursor = stage;
        app.areas = vec![
            "DOWNTOWN".to_string(),
            "PORTLAND".to_string(),
            "FINALE".to_string(),
        ];
        let (ctx, output) = render_frontend(&mut app, |app, ui| app.show_area_select(ui));
        let pixels = preview::render_frame(&ctx, &output, VIEWPORT.x as usize, VIEWPORT.y as usize);
        let path = folder.join(format!("{name}.png"));
        preview::write_png(&path, VIEWPORT.x as usize, VIEWPORT.y as usize, &pixels);
        println!("wrote {}", path.display());
    }

    // The screen of the map of the area, with the map of Downtown and the
    // player in it.
    for (style, name) in [
        (MapStyle::Surfaces, "area_map"),
        (MapStyle::Tiles, "area_map_tiles"),
    ] {
        let mut app = test_app_with_gxt();
        app.screen = Screen::AreaMap;
        app.current_map = MapSelection::area(0);
        app.map_style = style;
        let root = game_root();
        let (renderer, gmp_map, _) =
            load_map(&root, MapSelection::area(0), false).expect("the map of Downtown loads");
        app.area_map = Some(AreaMap::build(
            &gmp_map,
            &renderer.tiles,
            &renderer.sty_file.tile_groups,
            style,
        ));
        app.map_renderer = Some(renderer);
        app.gmp_map = Some(gmp_map);
        let (ctx, output) = render_frontend(&mut app, |app, ui| app.show_area_map(ui));
        let pixels = preview::render_frame(&ctx, &output, VIEWPORT.x as usize, VIEWPORT.y as usize);
        let path = folder.join(format!("{name}.png"));
        preview::write_png(&path, VIEWPORT.x as usize, VIEWPORT.y as usize, &pixels);
        println!("wrote {}", path.display());
    }

    // The pause menu with the cursor on the map entry: the left panel shows
    // the map of the area.
    {
        let mut app = test_app_with_gxt();
        app.screen = Screen::PauseMenu;
        app.menu_selected = PAUSE_MAP_ROW;
        let root = game_root();
        let (renderer, gmp_map, _) =
            load_map(&root, MapSelection::area(0), false).expect("the map of Downtown loads");
        app.area_map = Some(AreaMap::build(
            &gmp_map,
            &renderer.tiles,
            &renderer.sty_file.tile_groups,
            MapStyle::Surfaces,
        ));
        app.map_renderer = Some(renderer);
        app.gmp_map = Some(gmp_map);
        let (ctx, output) = render_frontend(&mut app, |app, ui| app.show_pause_menu(ui));
        let pixels = preview::render_frame(&ctx, &output, VIEWPORT.x as usize, VIEWPORT.y as usize);
        let path = folder.join("pause_menu_map.png");
        preview::write_png(&path, VIEWPORT.x as usize, VIEWPORT.y as usize, &pixels);
        println!("wrote {}", path.display());
    }
}

// ---------------------------------------------------------------------------
// The map of the area
// ---------------------------------------------------------------------------

/// Run a frame with a key pressed and return what the app did.
fn run_with_key(app: &mut GameApp, key: egui::Key, draw: fn(&mut GameApp, &mut egui::Ui)) {
    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    raw.events.push(egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    });
    let mut output = ctx.run_ui(raw, |ui| draw(app, ui));
    output.textures_delta.clear();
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
        .pixels
        .iter()
        .filter(|pixel| **pixel == egui::Color32::from_rgb(24, 52, 120))
        .count();
    assert!(water > 0, "the map of Downtown has no water in it");
}
