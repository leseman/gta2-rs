//! The tests of the floors that kill: the electrified floors of the maps
//! and the water that drowns the pedestrians.

use super::common::*;
use crate::renderer::electric::SPEC_ELECTRIFIED_GROUP;
use crate::renderer::{PlayerInput, GAME_TICK};

/// A character that stands on the railway tracks is electrocuted.
///
/// `Char::Update_54C1A0` gives three shocks a tick on a floor of the
/// electrified group (the group 5 of the `SPEC` section), and
/// `Ped::mElectrocutionThreshold` is 100, so a character that stays on the
/// tracks is electrocuted after thirty-three ticks.
#[test]
fn a_character_on_the_tracks_is_electrocuted() {
    let map = track_map(&[(128, 128), (129, 128), (130, 128)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The player stands on the tracks: the counter grows by three a tick
    // and drains one a tick (`Ped::ManageShocking_45BC70`), so the hundred
    // (`Ped::mElectrocutionThreshold`) are reached after fifty ticks - and
    // the player is paralyzed, jolting in place, not dead yet
    // (`ped_state_2::electrocuted_27`).
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let player = renderer.player().expect("player");
    assert!(
        player.electrocuted > 0,
        "the player is paralyzed by the shock ({})",
        player.shock
    );
    assert!(player.health > 0, "the paralyzed player is not dead yet");
    // The sound of the electrocution was played.
    assert_eq!(
        renderer.take_electrocutions().len(),
        1,
        "the electrocution makes a sound"
    );
    // After the paralysis ticks the player dies as the charred corpse.
    for _ in 0..150 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer.player().expect("player").health == 0 {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").health == 0,
        "the paralyzed player dies"
    );
}

/// The player that stays on the tracks is electrocuted, dies as the
/// charred corpse and the hospital takes them
/// (`Player::Wasted`: `mDeathCountdown = 70`).
#[test]
fn the_electrocuted_player_is_taken_to_the_hospital() {
    let map = track_map(&[(128, 128), (129, 128), (130, 128)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The player stands on the tracks: the shock charges, the paralysis
    // runs its ticks, the death begins and the countdown runs.  The
    // hospital takes the player once the countdown is over.
    let mut died_at = None;
    let mut respawned_at = None;
    for tick in 0..400 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player().expect("player");
        if died_at.is_none() && player.health == 0 {
            died_at = Some(tick);
        }
        if let Some(dead) = died_at {
            if player.health > 0 {
                respawned_at = Some(tick);
                break;
            }
        }
    }
    let died_at = died_at.expect("the player on the tracks dies");
    assert!(
        respawned_at.is_some(),
        "the hospital takes the electrocuted player (died at {died_at})"
    );
    let player = renderer.player().expect("player");
    assert!(player.health > 0, "the player is back on their feet");
    assert_eq!(player.electrocuted, 0, "the paralysis is over");
}

/// A character that only crosses the tracks in a hurry comes away with
/// nothing: the shock goes away again, one a tick.
#[test]
fn a_character_that_crosses_the_tracks_comes_away() {
    let map = track_map(&[(128, 128), (129, 128)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // Ten ticks on the tracks: thirty shocks, and the threshold is a hundred.
    for _ in 0..10 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    // The player walks away from the tracks.
    let mut map = map;
    map.columns[128 * 256 + 131] = Some(crate::map::Column {
        height: 2,
        offset: 1,
        block_ids: vec![1],
    });
    renderer.player_mut().expect("player").x = 131.5;
    for _ in 0..40 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let player = renderer.player().expect("player");
    assert_eq!(player.shock, 0, "the shock goes away again");
    assert!(player.health > 0, "the player survives the crossing");
}

/// A pedestrian that stands on the tracks is electrocuted as well.
#[test]
fn a_ped_on_the_tracks_is_electrocuted() {
    let map = track_map(&[(128, 128)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 130.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.screen_rect = ped_screen();
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

    // Fifty ticks to charge, a hundred paralyzed: by two hundred ticks
    // the ped is dead.  The ped stands on the tracks.
    for _ in 0..200 {
        renderer.peds[0].state = 7;
        renderer.peds[0].timer = 400;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let ped = renderer.peds.first().expect("the ped");
    assert_eq!(ped.health, 0, "the ped on the tracks is electrocuted");
    assert!(ped.dead_timer > 0, "the body is left behind");
}

/// The jump that clears the trains does not come down on the electrified
/// tracks: the jump is extended over the electrified floor, like it is
/// over the parked cars (a rebuild extension, see the notes §36), and the
/// player lands on the platform clear of the tracks.
///
/// The engine's shock only reaches a ped that is not jumping
/// (`Char::Update_54C1A0`: `mCharState != Char_B4_state::Jumping_15`), so
/// the landing on the electrified floor is the only way the tracks touch a
/// jumping ped - the smoke test: the jump over the two lined-up trains
/// ended on the electrified strip between the second train and the
/// platform, and the shock took the player.
#[test]
fn the_jump_does_not_come_down_on_the_electrified_tracks() {
    let map = track_map(&[(121, 120), (122, 120), (123, 120)]);
    let mut renderer = test_renderer_with_sty();
    // The player stands west of the tracks and jumps east (the angle 90).
    renderer.set_player(
        120.5,
        120.5,
        2.0,
        90.0,
        jumping_player_sprites(),
        Some(&map),
    );
    renderer.screen_rect = ped_screen();

    // The jump flies east and would end after about 26 ticks - over the
    // tracks, at x ≈ 122.  The jump is extended while the floor under it
    // is electrified.
    renderer.update_player(
        PlayerInput {
            jump: true,
            forward: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
    for _ in 0..26 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    assert!(
        renderer.player_is_jumping(),
        "the jump is extended over the electrified tracks"
    );

    // The player flies on until it is clear of the tracks.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if !renderer.player_is_jumping() {
            break;
        }
    }
    assert!(
        !renderer.player_is_jumping(),
        "the player landed after the tracks"
    );
    let player = renderer.player.as_ref().expect("player");
    assert!(
        player.x > 124.0,
        "the player is clear of the electrified tracks: x = {}",
        player.x
    );

    // The landing is on the platform: the shock never charges.
    for _ in 0..10 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let player = renderer.player().expect("player");
    assert_eq!(
        player.shock, 0,
        "the landing on the platform gives no shock"
    );
    assert_eq!(player.electrocuted, 0, "the player is not paralyzed");
    assert!(player.health > 0, "the player survives the jump");
}

/// The tiles of the tracks are in the electrified group of the style.
#[test]
fn the_tiles_of_the_tracks_are_in_the_electrified_group() {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    let sty = crate::sty::StyFile::parse(&data).expect("the style file");
    let group = sty.tile_groups.group(ELECTRIFIED_TILE);
    assert_eq!(
        group, SPEC_ELECTRIFIED_GROUP,
        "the tile {ELECTRIFIED_TILE} is in the group {SPEC_ELECTRIFIED_GROUP}"
    );
}

/// A pedestrian that stands in the water drowns.
///
/// The pedestrians are not supposed to walk into the water - the movement is
/// blocked by it - but `Char::DrownPed` kills a ped that ends up there, and
/// the body is left behind like after every other death.
#[test]
fn a_ped_in_the_water_drowns() {
    let map = pool_map(&[(128, 128)]);
    let mut renderer = test_renderer_with_sty();
    // `gtx_0x106C::IsRemappedWaterTile`: the engine only drowns a ped in
    // water that the map animates.
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(128.5, 130.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

    renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    let ped = renderer.peds.first().expect("the ped");
    assert_eq!(ped.health, 0, "the ped in the water drowns");
    assert!(ped.dead_timer > 0, "the body is left behind");
}
