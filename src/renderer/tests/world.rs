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
