//! The helpers the test files of the game share.

use crate::game::*;

pub(in crate::game) fn game_root() -> PathBuf {
    resolve_game_root(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        Path::new("gta2.toml"),
    )
}

/// The `data` directory of the game.
pub(super) fn data_dir() -> PathBuf {
    game_root().join("data")
}

/// The intro movie of the install: the last of the movies that are played.
pub(super) fn intro_movie_of_the_install() -> PathBuf {
    intro_movie_paths(&game_root())
        .last()
        .cloned()
        .unwrap_or_default()
}

/// Bare app state for headless UI tests: no game assets, no movie.
pub(super) fn test_app() -> GameApp {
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
    }
}

/// An app with the translation file of the game loaded.
///
/// The roll of the credits is read from the GXT file, so the tests of the
/// roll need it.
pub(super) fn test_app_with_gxt() -> GameApp {
    let mut app = test_app();
    app.gxt = Gxt::load(data_dir().join("e.gxt").as_path()).expect("e.gxt loads");
    app
}

/// An app whose player drives a car of the given model.
///
/// The radio of the car depends on the model: the police and the service
/// vehicles listen to the emergency radio
/// (`sound_obj::IsPoliceOrServiceVehicle_57F090`).
pub(super) fn test_app_in_car(model: u16) -> GameApp {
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

/// The size of the window of the original game.
pub(super) const VIEWPORT: egui::Vec2 = egui::vec2(640.0, 480.0);

/// The output of a frame, with the pictures of the frame kept aside.
///
/// The pictures of a frame are applied by the renderer.  The tests only
/// look at them, so they are kept here and the delta of the textures is
/// emptied, like the renderer does when it applies them.
pub(in crate::game) struct Frame {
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
    pub(in crate::game) fn new(mut output: egui::FullOutput) -> Self {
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
    pub(in crate::game) fn pictures(&self) -> HashMap<egui::TextureId, &egui::ColorImage> {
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
pub(super) fn render_screen(
    app: &mut GameApp,
    draw: fn(&mut GameApp, &mut egui::Ui),
) -> (egui::Context, Frame) {
    render_screen_in(app, game_root(), draw)
}

/// The same, but with a game root of our own.
pub(super) fn render_screen_in(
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
pub(super) fn render_frontend(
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
pub(super) fn frontend_pictures(ctx: &egui::Context, output: &Frame) -> Vec<String> {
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
pub(super) fn shape_order(ctx: &egui::Context, output: &Frame, name: &str) -> Option<usize> {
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
pub(super) fn frame_textures(output: &Frame) -> HashMap<egui::TextureId, &egui::ColorImage> {
    output.pictures()
}

/// The names of the textures of the frame.
///
/// The bitmap glyphs are uploaded under the name `sty_font_<font>_<glyph>`,
/// with the colour of the glyph appended when it was recoloured.
pub(super) fn texture_names(
    ctx: &egui::Context,
    output: &Frame,
) -> HashMap<egui::TextureId, String> {
    let manager = ctx.tex_manager();
    let manager = manager.read();
    frame_textures(output)
        .keys()
        .filter_map(|id| manager.meta(*id).map(|meta| (*id, meta.name.clone())))
        .collect()
}

/// The brightest pixel of a texture, ignoring the transparent ones.
pub(super) fn brightest_pixel(image: &egui::ColorImage) -> Option<[u8; 4]> {
    image
        .pixels()
        .iter()
        .filter(|pixel| pixel[3] != 0)
        .max_by_key(|pixel| pixel[0].max(pixel[1]).max(pixel[2]))
        .map(|pixel| pixel.to_array())
}

/// The rectangle the glyphs of the frame cover.
pub(super) fn painted_bounds(output: &egui::FullOutput) -> Option<egui::Rect> {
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

/// Build a renderer whose player sits in the parked car `car_index`.
pub(super) fn renderer_in_car(car_index: usize) -> MapRenderer {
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
pub(super) fn wait_for_car_radio(app: &mut GameApp) -> bool {
    for _ in 0..500 {
        app.car_radio.update();
        if app.car_radio.playing().is_some() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    false
}

/// Load the settings from a TOML snippet written to a temporary file.
pub(super) fn settings_from_toml(name: &str, text: &str) -> Settings {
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
pub(super) fn settings_tmp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "gta2_test_settings_{name}_{:x}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A player for the cheat tests.
pub(super) fn test_player() -> crate::renderer::Player {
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
pub(super) fn apply_cheat(cheat: Cheat, player: &mut crate::renderer::Player) {
    CheatState::default().apply(cheat, player);
}

/// Type a word into a cheat buffer; returns the code that completed.
pub(super) fn type_cheat(buffer: &mut CheatBuffer, word: &str) -> Option<Cheat> {
    let mut cheat = None;
    for ch in word.chars() {
        if let Some(completed) = buffer.push(ch) {
            assert!(cheat.is_none(), "only one code completes at a time");
            cheat = Some(completed);
        }
    }
    cheat
}

/// The level scripts below a directory.
pub(super) fn collect_scripts(dir: &Path, out: &mut Vec<PathBuf>) {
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

/// Write the HUD as a picture, so it can be looked at.
///
/// The picture is written into `target/hud-preview`; the folder can be
/// changed with the environment variable `GTA2_PREVIEW_DIR`.
#[test]
#[ignore]
pub(super) fn write_the_preview_of_the_hud() {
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
pub(super) fn write_the_previews_of_the_front_end() {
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

/// Run a frame with a key pressed and return what the app did.
pub(super) fn run_with_key(
    app: &mut GameApp,
    key: egui::Key,
    draw: fn(&mut GameApp, &mut egui::Ui),
) {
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
