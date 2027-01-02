//! The tests of the world around the player: the water, the sea and the ramps.

use super::common::*;
use crate::renderer::player::GAME_TICK;
use crate::renderer::*;

/// The sea is not an attack: it kills the player even while the grace
/// period protects them.
#[test]
fn the_water_kills_the_player_during_the_grace_period() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);
    assert!(
        renderer.player().expect("player").is_invulnerable(),
        "the player is protected after the respawn"
    );

    renderer.player_mut().expect("player").drown();
    assert!(
        renderer.player().expect("player").is_dead(),
        "the sea kills the player"
    );
}

/// The player drowns when they walk into the sea.
#[test]
fn the_player_drowns_in_the_water() {
    let map = sea_map(&[(11, 10), (12, 10), (13, 10), (14, 10)], &[]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    // The player walks into the sea and drowns.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned"
    );
}

/// The water of the bonus stage `lorne2h` is on the level 1, and the ped
/// drowns in it as well.
#[test]
fn the_player_drowns_in_the_water_on_the_level_one() {
    let map = pool_map(&[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the pool"
    );
}

/// The water of the bonus stage `lorne2h` drowns the player.
///
/// The water of the stage is on the level 1, so the rebuild missed it as long
/// as it only knew the sea on the level 0.  The stage uses the style of the
/// first city (`test1.seq`), so the tile 608 is the water there as well.
#[test]
fn the_player_drowns_in_the_water_of_the_bonus_stage() {
    let data = std::fs::read(crate::test_data::data_file("lorne2h.gmp")).expect("lorne2h.gmp");
    let map = crate::map::parse_gmp(&data).expect("lorne2h.gmp should parse");
    let mut renderer = test_renderer_with_sty();
    // The water of the stage is animated by the map (`ANIM` chunk), so the
    // engine drowns the ped in it.
    renderer.set_tile_animations(&map.tile_animations);

    // The tile (123, 132) is the ground at the shore - the player stands on
    // the level 2 there - and the tile (124, 132) is the water of the stage
    // on the level 1, so the player falls one block into it.
    renderer.set_player(
        123.5,
        132.5,
        3.0,
        90.0,
        jumping_player_sprites(),
        Some(&map),
    );

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the water of the stage"
    );
}

/// The sea of `wil` is on the level 0, and the player drowns in it.
///
/// The player walks off the shore and falls one block into the sea.
#[test]
fn the_player_drowns_in_the_sea_of_the_first_city() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let mut renderer = test_renderer_with_sty();
    // The sea of the map is animated by the map (`ANIM` chunk), so the
    // engine drowns the ped in it.
    renderer.set_tile_animations(&map.tile_animations);

    // The tile (162, 2) is the ground at the shore, the tile (161, 2) is
    // the sea on the level 0.
    renderer.set_player(162.5, 2.5, 2.0, 270.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the sea"
    );
}

/// The ramp of the bonus stage `lorne2h` leads up to the pavement of the
/// joint block.
///
/// The tile (118,126) is the top step of a north slope (0x0A) with a wall on
/// its north face, and the tile (118,125) is the pavement at the level 3 -
/// its column has no level above it.  The engine's slope rule lets the ped
/// step up onto the pavement anyway; the rebuild used to stop it at the wall
/// of the ramp.
#[test]
fn the_player_walks_up_the_ramp_of_the_bonus_stage() {
    let data = std::fs::read(crate::test_data::data_file("lorne2h.gmp")).expect("lorne2h.gmp");
    let map = crate::map::parse_gmp(&data).expect("lorne2h.gmp should parse");
    let mut renderer = test_renderer_with_sty();

    // The player stands on the ramp (its surface is at z = 3.75 in the middle
    // of the tile) and walks north.
    renderer.set_player(
        118.5,
        126.5,
        3.75,
        180.0,
        jumping_player_sprites(),
        Some(&map),
    );

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let player = renderer.player().expect("player");
        if player.y < 126.0 {
            break;
        }
    }

    let player = renderer.player().expect("player");
    assert!(
        player.y < 126.0,
        "the player should have walked north over the ramp, y = {}",
        player.y
    );
    assert!(
        (player.z - 4.0).abs() < 0.01,
        "the player should stand on the pavement at z = 4, z = {}",
        player.z
    );
}

/// The jump into the water kills the player as well.
#[test]
fn the_player_drowns_when_they_jump_into_the_water() {
    let map = pool_map(&[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    // The player jumps into the pool and drowns.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                jump: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the pool"
    );
}

/// A block on the floor of the map that is not water is not water.
///
/// The engine gives every tile a surface group and the group 4 is the
/// water, so the level of the block does not matter - only the tile of its
/// lid does.
#[test]
fn a_block_that_is_not_water_is_not_water() {
    // The floor of the map is the block of the city: its lid is the tile 5,
    // and the tile 5 is not in the water group.
    let map = sea_map(&[], &[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(
            !renderer.player().expect("player").is_dead(),
            "the player walks on the floor of the map"
        );
    }
}

/// A ped on a bridge over the sea does not drown.
#[test]
fn the_player_does_not_drown_on_a_bridge() {
    // The bridge is at the level 1, the sea is on the floor below it.
    let map = sea_map(&[], &[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(
            !renderer.player().expect("player").is_dead(),
            "the player is on a bridge"
        );
    }
    assert!(
        !renderer.player().expect("player").is_falling(),
        "the bridge holds the player"
    );
}

/// The GTA2 token is collected when the player walks over it: it
/// disappears, the counter of the level goes up, the token is recorded
/// and the jingle is queued.  The token plays no pickup vocal and shows
/// no pickup text - those are the weapons and the power-ups
/// (`Ped::HandlePickupCollision_45DE80`, `Ped.cpp:2364-2371`).
#[test]
fn the_gta2_token_is_collected() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    let mut token = test_script_object(266, 50.2, 50.0);
    token.var_index = 7;
    renderer.script_objects.push(token);

    renderer.collect_pickups();

    assert!(renderer.script_objects.is_empty(), "the token disappears");
    assert_eq!(renderer.secret_token_count(), 1, "the counter goes up");
    assert_eq!(renderer.collected_tokens, vec![7], "the token is recorded");
    assert!(renderer.take_token_sound(), "the jingle is queued");
    assert!(!renderer.take_token_sound(), "the jingle is consumed once");
    assert!(
        renderer.take_pickup_text_key().is_none(),
        "the token shows no pickup text"
    );
    assert!(
        renderer.take_pickup_vocal().is_none(),
        "the token plays no pickup vocal"
    );
}

/// A weapon pickup next to a token is still collected with its vocal and
/// its pickup text: the token does not disturb the other pickups.
#[test]
fn the_token_leaves_the_other_pickups_alone() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    let mut token = test_script_object(266, 50.1, 50.0);
    token.var_index = 7;
    let mut pistol = test_script_object(200, 50.2, 50.0);
    pistol.param = 1;
    renderer.script_objects.extend([token, pistol]);

    renderer.collect_pickups();

    assert!(renderer.script_objects.is_empty(), "both pickups are gone");
    assert_eq!(renderer.secret_token_count(), 1, "the token is counted");
    assert!(renderer.take_token_sound(), "the token jingles");
    assert!(
        renderer.take_pickup_text_key().is_some(),
        "the pistol shows its pickup text"
    );
    assert!(
        renderer.take_pickup_vocal().is_some(),
        "the pistol plays its vocal"
    );
}

/// The saved token state reads back: the count stands and the tokens
/// whose variables are collected do not respawn; the others stay
/// (`restore_secret_tokens`, the engine's `mUncollectedTokens`).
#[test]
fn the_saved_tokens_do_not_respawn() {
    let mut renderer = test_renderer();
    let mut collected_token = test_script_object(266, 50.0, 50.0);
    collected_token.var_index = 3;
    let mut fresh_token = test_script_object(266, 60.0, 60.0);
    fresh_token.var_index = 4;
    let mut health = test_script_object(230, 70.0, 70.0);
    health.var_index = 5;
    renderer
        .script_objects
        .extend([collected_token, fresh_token, health]);

    renderer.restore_secret_tokens(2, &[3]);

    assert_eq!(renderer.secret_token_count(), 2, "the count reads back");
    let models: Vec<u16> = renderer.script_objects.iter().map(|o| o.model).collect();
    assert_eq!(
        models,
        vec![266, 230],
        "only the collected token is removed"
    );
}

/// The GTA2 token of the real level: the token the level script places
/// is collected through the real path - the player stands on it, the
/// token disappears, the counter goes up and the jingle is queued.
#[test]
fn the_gta2_token_of_the_real_level_is_collected() {
    // The first level that places a token.
    let level = ["wil", "ste", "bil"]
        .iter()
        .find(|level| {
            let Ok(data) = std::fs::read(crate::test_data::data_file(&format!("{level}.scr")))
            else {
                return false;
            };
            crate::scr::ScrFile::parse(&data)
                .is_some_and(|scr| scr.objects().iter().any(|o| o.model == 266))
        })
        .expect("a level places a GTA2 token")
        .to_string();
    let scr_data =
        std::fs::read(crate::test_data::data_file(&format!("{level}.scr"))).expect("the script");
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("the script parses");
    let gmp_data =
        std::fs::read(crate::test_data::data_file(&format!("{level}.gmp"))).expect("the map");
    let map = crate::map::parse_gmp(&gmp_data).expect("the map parses");
    let mut renderer = test_renderer();
    let sty_data = std::fs::read(crate::test_data::data_file(&format!("{level}.sty")))
        .expect("the style file");
    let sty =
        std::sync::Arc::new(crate::sty::StyFile::parse(&sty_data).expect("the style file parses"));
    renderer.sty_file = sty.clone();
    renderer.pal_data = sty.extract_palette_data();
    renderer.hud_font = StyFont::from_shared(sty);
    // The level places its objects, the GTA2 token among them.
    renderer.set_script_objects(&scr.objects(), &map);
    let (tx, ty, tvar) = renderer
        .script_objects
        .iter()
        .find(|o| o.model == 266)
        .map(|o| (o.x, o.y, o.var_index))
        .expect("the level places its token");

    renderer.set_player(tx, ty, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.collect_pickups();

    assert_eq!(renderer.secret_token_count(), 1, "the token is counted");
    assert!(renderer.take_token_sound(), "the token jingles");
    assert!(
        !renderer
            .script_objects
            .iter()
            .any(|o| o.var_index == tvar && o.model == 266),
        "the token of the level disappears"
    );
}

/// The mission cleanup does not take a script object out of the world at
/// once: the engine's `MissionCleanUp` schedules the removal when the object
/// is off the screen (`RequestRemovalWhenOffScreen`, reG2
/// `Source/ScriptManager.cpp:75`), so the object stays - drawn and still
/// collectable - while it is on the screen, and is freed once it leaves the
/// view (`Object::PoolUpdate`, `Object_5C.cpp:1975`).  A forced cleanup
/// (`FORCE_CLEANUP`) removes it at once.
#[test]
fn the_mission_cleanup_keeps_the_object_until_off_screen() {
    use crate::script::{CleanupEntry, CleanupKind};
    let mut renderer = test_renderer();
    // The camera of the test renderer looks at (128, 128).
    let mut token = test_script_object(266, 128.0, 128.0);
    token.var_index = 7;
    let mut forced = test_script_object(130, 128.0, 130.0);
    forced.var_index = 8;
    renderer.script_objects.extend([token, forced]);

    renderer.apply_mission_cleanup(&[
        CleanupEntry {
            var: 7,
            kind: CleanupKind::Object,
            forced: false,
        },
        CleanupEntry {
            var: 8,
            kind: CleanupKind::Object,
            forced: true,
        },
    ]);

    assert!(
        renderer
            .script_objects
            .iter()
            .any(|o| o.var_index == 7 && o.model == 266),
        "the token stays while it is on the screen"
    );
    assert!(
        !renderer.script_objects.iter().any(|o| o.var_index == 8),
        "the forced object is removed at once"
    );

    // The cleanup moved the camera away: the token leaves the view and is
    // freed.
    renderer.set_camera_center(400.0, 400.0);
    renderer.remove_offscreen_script_objects();
    assert!(
        !renderer.script_objects.iter().any(|o| o.var_index == 7),
        "the token is freed once it is off the screen"
    );
}

/// The in-game brief clears the minimap: the engine draws the brief's face
/// at x = 32 and the text at x = 64 of the 640-wide frame, but the port's
/// minimap sits in the same bottom-left corner, so when the minimap draws
/// the brief shifts right of its frame - the scanner frame is 100 wide at
/// a margin of 6, so the face lands at 114 - and the text keeps the
/// engine's 32 px behind it.  Without the minimap the engine's positions
/// stand (`Hud_Brief::DrawBrief`, reG2 `Source/Hud.cpp:2366`).
#[test]
fn the_brief_shifts_right_of_the_minimap() {
    let mut renderer = test_renderer();
    // No screen: nothing draws, the engine's x stands.
    assert_eq!(renderer.brief_left(), 32.0, "no screen, no minimap");
    renderer.screen_rect =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    assert_eq!(
        renderer.brief_left(),
        32.0,
        "no minimap drawn, the engine's x"
    );

    // The minimap draws (enabled, a player, the map image there): the
    // brief clears it.
    renderer.set_player(128.0, 128.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.minimap_image = Some(egui::ColorImage::from_rgba_unmultiplied(
        [8, 8],
        &[0u8; 8 * 8 * 4],
    ));
    assert_eq!(renderer.brief_left(), 114.0, "the brief clears the scanner");
    // The radar skin is 88 wide: its right edge is at 94, the face at 102.
    renderer.minimap_skin = minimap::MinimapSkin::Radar;
    assert_eq!(renderer.brief_left(), 102.0, "the brief clears the radar");
    // The minimap off: the engine's x stands again.
    renderer.minimap_enabled = false;
    assert_eq!(
        renderer.brief_left(),
        32.0,
        "the minimap off, the engine's x"
    );
}
