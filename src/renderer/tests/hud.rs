//! The tests of the head up display and of the look of the player.

use super::common::*;
use crate::renderer::powerups::PowerUp;
use crate::renderer::*;
use crate::sty_font::TextStyle;

/// The HUD shows the infinity sign for a weapon with infinite ammo.
#[test]
fn the_hud_shows_the_infinity_sign_for_infinite_ammo() {
    use crate::weapons::WeaponType;

    let mut weapon = crate::weapons::Weapon::new(WeaponType::Pistol);
    weapon.set_ammo_clips(3);
    assert_eq!(
        crate::renderer::hud::ammo_text(&weapon),
        "3",
        "the clips are shown"
    );

    weapon.set_infinite_ammo();
    assert_eq!(
        crate::renderer::hud::ammo_text(&weapon),
        "∞",
        "the infinite ammo is shown as the infinity sign"
    );
    assert_eq!(crate::renderer::hud::INFINITE_AMMO_TEXT, "\u{221e}");
}

/// The parts of the HUD do not overlap.
///
/// The weapon and its ammo are at the top of the column next to the clock
/// and the bars and the money below them; the money stays in the column of
/// the bars, so it cannot reach the weapon.
#[test]
fn the_parts_of_the_hud_do_not_overlap() {
    use crate::renderer::hud::{hud_layout, AMMO_HEIGHT, BAR_WIDTH, MONEY_HEIGHT};

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));

    // The biggest icon the game has (the rocket launcher is 89x47).
    let layout = hud_layout(screen, [120, 100]);
    assert!(
        layout.icon.bottom() <= layout.ammo_top,
        "the ammo is under the icon"
    );
    assert!(
        layout.column_top >= layout.ammo_top + AMMO_HEIGHT,
        "the bars and the money are below the ammo"
    );
    assert!(
        layout.weapon_right < layout.right - BAR_WIDTH,
        "the weapon has a column of its own"
    );

    // Without a weapon the column still starts under the clock.
    let layout = hud_layout(screen, [0, 0]);
    assert!(
        layout.column_top >= screen.top() + 12.0 + crate::renderer::hud::CLOCK_HEIGHT,
        "the bars and the money are below the clock"
    );

    // The money is in the column of the bars, so it cannot reach the weapon.
    // The money is drawn with the font of the game, so the maximum score has
    // to fit into the column.
    let mut font = wil_fonts();
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    // The pictures of a frame are applied by the renderer; this frame is
    // only run to build the fonts, so its pictures are dropped with it.
    output.textures_delta.clear();
    let line = font
        .line_height(crate::renderer::hud::HUD_FONT)
        .expect("the line height of the font");
    let style = TextStyle::new(
        crate::renderer::hud::HUD_FONT,
        MONEY_HEIGHT / line,
        egui::Color32::WHITE,
        MONEY_HEIGHT,
    );
    let size = font.measure_text(&ctx, "$9,999,999", &style);
    assert!(
        size.x <= BAR_WIDTH,
        "the money fits in its column: {} px",
        size.x
    );
}

/// The HUD is drawn with the font of the style file of the city.
///
/// The text of the HUD is drawn with **font 1** of the style file, so the
/// glyphs of the game are uploaded when the HUD is drawn.
#[test]
fn the_hud_is_drawn_with_the_font_of_the_style_file() {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    let sty = StyFile::parse(&data).expect("wil.sty parses");
    let pal = sty.extract_palette_data();
    let mut renderer = MapRenderer::new(sty, pal).expect("renderer");
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.clock = 12.0 * 60.0;
    renderer.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));

    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| renderer.draw_hud(ui));
    });
    let names: Vec<String> = {
        let pictures = frame_pictures(&output);
        let manager = ctx.tex_manager();
        let manager = manager.read();
        pictures
            .keys()
            .filter_map(|id| manager.meta(*id).map(|meta| meta.name.clone()))
            .collect()
    };
    // The pictures of a frame are applied by the renderer; the tests only
    // look at the names of the pictures, so they are dropped with the frame.
    output.textures_delta.clear();

    assert!(
        names
            .iter()
            .any(|name| name.starts_with(&format!("sty_font_{}_", crate::renderer::hud::HUD_FONT))),
        "the glyphs of font 1 are uploaded: {names:?}"
    );
}

/// The wanted level is drawn as cop heads at the top of the HUD.
///
/// `Hud_CopHead_C_Array::DrawWantedLevel` (`Hud.cpp:552`) draws as many cop
/// heads as the wanted level is, from the user sprites 14 and 15 of the
/// style file (`user_6`, `Hud.cpp:561`).  The heads are the `cop_head`
/// texture of the frame.
#[test]
fn the_wanted_level_draws_cop_heads() {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    let sty = StyFile::parse(&data).expect("wil.sty parses");
    let pal = sty.extract_palette_data();
    let mut renderer = MapRenderer::new(sty, pal).expect("renderer");
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));

    // No wanted level: no cop heads.
    let names = draw_hud_texture_names(&mut renderer);
    assert!(
        !names.iter().any(|n| n.starts_with("cop_head")),
        "no cop head at wanted level 0: {names:?}"
    );

    // The wanted level: the cop heads are drawn.
    renderer.set_wanted_level(3);
    let names = draw_hud_texture_names(&mut renderer);
    assert!(
        names.iter().any(|n| n.starts_with("cop_head")),
        "the cop heads are drawn for the wanted level: {names:?}"
    );
}

/// The wanted level (the star count) follows the wanted points, and the
/// points are clamped to `[0, 12000]`.
///
/// `Ped::get_wanted_star_count` (`Ped.cpp:11048`): 600 points are the first
/// star, 1600 the second, 3000 the third, 5000 the SWAT, 8000 the FBI and
/// 12000 the army.
#[test]
fn the_wanted_level_follows_the_points() {
    let mut renderer = test_renderer();
    assert_eq!(renderer.wanted_star_count(), 0);
    let steps = [
        (600i32, 1u8),
        (1000, 2),
        (1400, 3),
        (2000, 4),
        (3000, 5),
        (4000, 6),
    ];
    for (amount, stars) in steps {
        renderer.add_wanted_points(amount);
        assert_eq!(renderer.wanted_star_count(), stars, "after +{amount}");
        assert_eq!(renderer.wanted_level, stars, "the level follows the points");
    }
    // The points are clamped at 12000 (the army).
    renderer.add_wanted_points(5000);
    assert_eq!(renderer.wanted_points, 12000);
    assert_eq!(renderer.wanted_star_count(), 6);
    // And at 0.
    let mut renderer = test_renderer();
    renderer.add_wanted_points(-500);
    assert_eq!(renderer.wanted_points, 0);
    assert_eq!(renderer.wanted_star_count(), 0);
}

/// The wanted level cools down: 900 ticks (30 s) without a new crime clear
/// it again (`Police.cpp:584`, the engine's `mWantedTimer >= 900`).
#[test]
fn the_wanted_level_cools_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.add_wanted_points(3000);
    assert_eq!(renderer.wanted_level, 3);
    // 899 ticks: still wanted.
    for _ in 0..899 {
        renderer.tick_world(&map, 1.0 / 30.0, false);
    }
    assert_eq!(
        renderer.wanted_level, 3,
        "still wanted before the cool-down is over"
    );
    // The 900th tick clears it.
    renderer.tick_world(&map, 1.0 / 30.0, false);
    assert_eq!(renderer.wanted_level, 0, "the wanted level cools down");
    assert_eq!(renderer.wanted_points, 0);
}

/// A new crime restarts the cool-down: the wanted level does not fall while
/// the player keeps committing crimes.
#[test]
fn a_new_crime_restarts_the_cool_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.add_wanted_points(3000);
    for _ in 0..800 {
        renderer.tick_world(&map, 1.0 / 30.0, false);
    }
    assert_eq!(renderer.wanted_level, 3);
    // A new crime restarts the count.
    renderer.add_wanted_points(100);
    for _ in 0..800 {
        renderer.tick_world(&map, 1.0 / 30.0, false);
    }
    assert_eq!(
        renderer.wanted_level, 3,
        "the cool-down restarted, so the level is still there"
    );
}

/// Draw the HUD of the renderer once and return the names of the pictures
/// of the frame.
fn draw_hud_texture_names(renderer: &mut MapRenderer) -> Vec<String> {
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| renderer.draw_hud(ui));
    });
    let names: Vec<String> = {
        let pictures = frame_pictures(&output);
        let manager = ctx.tex_manager();
        let manager = manager.read();
        pictures
            .keys()
            .filter_map(|id| manager.meta(*id).map(|meta| meta.name.clone()))
            .collect()
    };
    output.textures_delta.clear();
    names
}

/// The invisible player is drawn grey.
///
/// The invisibility power-up makes the player invisible: the sprite of the
/// player is drawn in grey instead of its own colours.
#[test]
fn the_invisible_player_is_drawn_grey() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // A red player.
    let mut sprites = jumping_player_sprites();
    for frame in sprites.standing.iter_mut() {
        for pixel in frame.pixels.chunks_exact_mut(4) {
            pixel[0] = 255;
            pixel[1] = 0;
            pixel[2] = 0;
            pixel[3] = 255;
        }
    }
    renderer.set_player(128.5, 128.5, 2.0, 0.0, sprites, None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::Invisibility);

    let ctx = egui::Context::default();
    // The tests do not need the fonts of the egui.
    ctx.set_fonts(egui::FontDefinitions::empty());
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render(ui, &map);
        });
    });

    // The texture of the standing frame of the player is the only picture
    // of the frame that is 18x16 pixels big.
    let texture = {
        let pictures = frame_pictures(&output);
        pictures
            .values()
            .find(|image| image.resolution() == [18, 16])
            .cloned()
            .expect("the texture of the player")
    };
    // The pictures of a frame are applied by the renderer; the tests only
    // look at the shapes, so the pictures are dropped with the frame.
    let mut output = output;
    output.textures_delta.clear();

    for pixel in texture.pixels().iter() {
        assert_eq!(pixel[0], pixel[1], "the pixel is grey: {pixel:?}");
        assert_eq!(pixel[1], pixel[2], "the pixel is grey: {pixel:?}");
    }
}

/// The grey pixels of a sprite keep the transparency of the sprite.
#[test]
fn the_grey_pixels_keep_the_transparency() {
    let sprite = StySprite {
        width: 2,
        height: 1,
        pixels: vec![
            255, 0, 0, 255, // red
            0, 0, 255, 0, // blue and transparent
        ],
    };

    let grey = crate::renderer::player::grey_pixels(&sprite);

    assert_eq!(grey[0], grey[1], "the red pixel is grey");
    assert_eq!(grey[1], grey[2], "the red pixel is grey");
    assert_eq!(grey[3], 255, "the red pixel is still opaque");
    assert_eq!(grey[4], grey[5], "the blue pixel is grey");
    assert_eq!(grey[5], grey[6], "the blue pixel is grey");
    assert_eq!(grey[7], 0, "the transparent pixel is still transparent");
}

/// The car name shows when the player gets into a car (`Hud::
/// ShowCarName`, reG2 `Source/Hud.cpp:2658`): upper case (`StrToUpper`),
/// at the top centre of the screen, for 4 seconds (`mDisplayTime` = 120
/// logic ticks).  A car without a GXT entry shows no name, and the name
/// hides at once when the player leaves the car (`Hud::HideCarName`).
#[test]
fn the_car_name_shows_and_fades() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The GXT names of the game: the model 13 is the "Minx".
    renderer.car_names = vec![None; 256];
    renderer.car_names[13] = Some("Minx".to_string());
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));

    // The name shows upper case and the display counts down.
    renderer.show_car_name(0);
    assert_eq!(renderer.car_name.as_deref(), Some("MINX"));
    assert!(renderer.car_name_timer > 0.0);

    // A car without a GXT entry (the container) shows no name.
    renderer.car_names[13] = None;
    renderer.hide_car_name();
    renderer.show_car_name(0);
    assert!(
        renderer.car_name.is_none(),
        "the nameless car shows nothing"
    );
    assert_eq!(renderer.car_name_timer, 0.0);

    // The display counts down with the frames (tick_world) and hides at
    // zero - like the radio station name.
    renderer.car_names[13] = Some("Minx".to_string());
    renderer.show_car_name(0);
    for _ in 0..90 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert_eq!(renderer.car_name_timer, 0.0, "the display expired");

    // Leaving the car hides the name at once (`Hud::HideCarName`).
    renderer.show_car_name(0);
    renderer.hide_car_name();
    assert!(renderer.car_name.is_none());
    assert_eq!(renderer.car_name_timer, 0.0);
}
