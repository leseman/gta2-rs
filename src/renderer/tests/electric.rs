//! The tests of the floors that kill: the electrified floors of the maps
//! and the water that drowns the pedestrians.

use super::common::*;
use crate::renderer::electric::{ELECTROCUTION_THRESHOLD, SPEC_ELECTRIFIED_GROUP};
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

    // The player stands on the tracks: the counter grows by three a tick, so
    // the hundred (`Ped::mElectrocutionThreshold`) are reached after
    // thirty-four ticks.
    for _ in 0..ELECTROCUTION_THRESHOLD.div_ceil(3) {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let player = renderer.player().expect("player");
    assert!(
        player.health == 0,
        "the player that stays on the tracks is electrocuted ({})",
        player.shock
    );
    // The sound of the electrocution was played.
    assert_eq!(
        renderer.take_electrocutions().len(),
        1,
        "the electrocution makes a sound"
    );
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
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

    for _ in 0..ELECTROCUTION_THRESHOLD {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let ped = renderer.peds.first().expect("the ped");
    assert_eq!(ped.health, 0, "the ped on the tracks is electrocuted");
    assert!(ped.dead_timer > 0, "the body is left behind");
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
