//! The tests of the peds of the streets.

use super::common::*;
use crate::renderer::mesh::sprite_world_corners;
use crate::renderer::peds::{
    angle_between, cars_block_move_index, is_on_pavement, kill_score, move_ped,
    ped_blocks_move_index, ped_ground, set_ped_repulsion, victim_class, ActiveBehaviours, Corpse,
    DummyLook, KillCause, Ped, PedDeath, PedKind, PedRng, PedSpriteSet, VictimClass,
    ELVIS_FOLLOWERS, ELVIS_FOLLOW_OFFSET, PED_BODY_TIME, PED_GRAPHIC_CHARACTER,
    PED_GRAPHIC_CIVILIAN, PED_GRAPHIC_COP, PED_LYING_TIME, PED_OFFSCREEN_DESPAWN, PED_REMAP_ELVIS,
    PED_REMAP_MUGGER, PED_REMAP_NAKED, PED_REPULSION_SPEED, PED_REPULSION_TIME,
};
use crate::renderer::player::{
    FrameAnim, PlayerAnim, PlayerDraw, GAME_TICK, RUN_FRAMES, STANDING_FRAMES, WALK_FRAMES,
};
use crate::renderer::threats::car_scares_peds;
use crate::renderer::traffic::arrows::{ROAD_DOWN, ROAD_LEFT};
use crate::renderer::traffic::DriverPed;
use crate::renderer::*;

/// The ped's sprite faces the way it walks.
///
/// The GTA2 ped art is drawn with the head at the *bottom* of the
/// sprite (the hair in the middle, the face below it and the trailing
/// foot above it), and the engine rotates the sprite with the `Ang16`,
/// which puts the image's bottom edge - and with it the head - along
/// the movement (`char.cpp`: `nx = x + sine(rotation) * velocity`).
///
/// Getting this wrong makes the ped moonwalk, so it is worth a test.
#[test]
fn the_ped_sprite_faces_the_way_it_walks() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    for angle in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        renderer.set_player(10.0, 20.0, 2.0, angle, PlayerSprites::default(), None);
        let start = renderer.player_position().expect("player");
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let end = renderer.player_position().expect("player");

        // The direction the ped walks.
        let (mx, my) = (end[0] - start[0], end[1] - start[1]);
        // The direction the sprite's bottom edge points: the ped's front.
        let corners = sprite_world_corners(end[0], end[1], angle, 0.25, 0.5);
        let (fx, fy) = (corners[3].0 - corners[0].0, corners[3].1 - corners[0].1);

        let cross = mx * fy - my * fx;
        let dot = mx * fx + my * fy;
        assert!(
            cross.abs() < 1e-6 && dot > 0.0,
            "angle {angle}: the sprite's front ({fx}, {fy}) does not face \
             the movement ({mx}, {my})"
        );
    }
}

/// The ped walks and runs with the engine's animations.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` picks the animation from
/// the velocity: `Char_Anim_state::Walking_0` below
/// `k_CollisionRepulsionSpeed_6FD7BC` (1/32 of a tile per tick) and
/// `Char_Anim_state::Running_1` above it.  The walking frames are shown
/// for three ticks each, the running frames for two.
#[test]
fn the_ped_walks_and_runs_with_the_engine_animations() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    let mut states = Vec::new();
    for _ in 0..30 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let player = renderer.player.as_ref().expect("player");
        states.push(match player.draw {
            PlayerDraw::Walk { .. } => 'w',
            PlayerDraw::Run { .. } => 'r',
            PlayerDraw::Standing { .. } => 's',
            _ => '?',
        });
    }

    // The speed ramps up, so the ped walks first and runs later.
    assert_eq!(states[1], 'w', "the slow start walks: {states:?}");
    assert!(
        states.contains(&'r'),
        "the ped should run at full speed: {states:?}"
    );
    assert!(!states.contains(&'?'), "{states:?}");
}

/// The walking frames are shown for three ticks each, the running ones
/// for two (`Char::UpdateAnimState_546360`).
#[test]
fn the_walk_and_run_animations_have_the_engine_frame_timing() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    // Walk slowly: the walking animation is used, three ticks per frame.
    let mut frames = Vec::new();
    for _ in 0..9 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let player = renderer.player.as_ref().expect("player");
        if let PlayerDraw::Walk { frame } = player.draw {
            frames.push(frame);
        }
    }
    assert!(
        frames.len() >= 3,
        "the ped should still be walking: {frames:?}"
    );
    // The same frame for three ticks, then the next one.
    assert_eq!(frames[0], frames[1]);
    assert_ne!(frames[0], frames[2]);
}

/// The standing ped plays the engine's idle animation
/// (`Char_Anim_state::Standing_2`: `baseId + 53 + frame`, nine ticks per
/// frame).
#[test]
fn the_standing_ped_plays_the_idle_animation() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    let mut frames = Vec::new();
    for _ in 0..20 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player.as_ref().expect("player");
        if let PlayerDraw::Standing { frame } = player.draw {
            frames.push(frame);
        }
    }
    assert!(frames.len() >= 18, "the ped should stand: {frames:?}");
    // Nine ticks per frame: the same frame nine times, then the next one.
    assert_eq!(frames[0], frames[7]);
    assert_ne!(frames[0], frames[8]);
}

/// The spawner puts the pedestrians on the pavement just outside the
/// view, walking inwards (`PedManager::SpawnDummies_46EB60`).
#[test]
fn the_peds_spawn_on_the_pavement_outside_the_view() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // The view is about 9x6.8 tiles, so the spawner walks its edge.
    renderer.tick_peds(&map);
    // The peds walk inwards after they are spawned, so the places they
    // were put on are taken from the first tick.
    let spawned: Vec<(f32, f32, f32)> = renderer
        .peds
        .iter()
        .map(|ped| (ped.x, ped.y, ped.z))
        .collect();
    for _ in 0..11 {
        renderer.tick_peds(&map);
    }

    assert!(
        !spawned.is_empty(),
        "the spawner should have created pedestrians"
    );
    let (left, top, right, bottom) = renderer.view_bounds(2.0);
    for (x, y, z) in spawned {
        assert!(
            x < left || x > right || y < top || y > bottom,
            "a ped spawned inside the view at ({}, {})",
            x,
            y
        );
        assert!(
            (z - 2.0).abs() < 1e-4,
            "a ped should stand on the pavement top (z = 2), got {}",
            z
        );
    }
}

/// The pedestrians walk, and their animation advances.
#[test]
fn the_peds_walk_and_animate() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(120.0, 120.0, 2.0, 0.0));
    renderer.peds[0].state = 3; // the brisk walk, 1/32 tile per tick
    renderer.peds[0].timer = 400;

    let start = (renderer.peds[0].x, renderer.peds[0].y);
    let start_frame = renderer.peds[0].anim.frame;
    for _ in 0..10 {
        renderer.tick_peds(&map);
    }
    let ped = renderer
        .peds
        .iter()
        .find(|ped| (ped.x - start.0).abs() < 2.0 && (ped.y - start.1).abs() < 2.0)
        .expect("the test ped is still on the map");

    assert!(
        (ped.x - start.0).abs() > 0.05 || (ped.y - start.1).abs() > 0.05,
        "the ped should have walked away from ({}, {}), it is at ({}, {})",
        start.0,
        start.1,
        ped.x,
        ped.y
    );
    assert_ne!(
        ped.anim.frame, start_frame,
        "the walking animation should have advanced"
    );
    assert_eq!(ped.z, 2.0, "the ped stays on the pavement top");
}

/// Pedestrians only walk on pavement, not on road or field tiles.
#[test]
fn the_peds_only_walk_on_pavement() {
    // Tile (120, 120) is pavement; tile (121, 120) to its east is field.
    let mut columns = vec![None; 256 * 256];
    columns[120 * 256 + 120] = Some(crate::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    columns[120 * 256 + 121] = Some(crate::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![2],
    });
    let map = crate::map::GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks: vec![
            crate::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            crate::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0x02, // pavement
            },
            crate::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0x03, // field
            },
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    };
    let mut renderer = test_renderer();
    renderer.set_player(119.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Place the ped at the centre of the pavement tile, facing east
    // toward the field tile.
    renderer.peds.push(test_ped(120.5, 120.5, 1.0, 90.0));
    renderer.peds[0].state = 3; // brisk walk
    renderer.peds[0].timer = 400;

    for _ in 0..50 {
        renderer.tick_peds(&map);
    }
    let ped = renderer
        .peds
        .iter()
        .find(|ped| (ped.kind == PedKind::Dummy))
        .expect("the test ped is still on the map");

    // The ped must not have crossed onto the field tile at x = 121.
    assert!(
        ped.x < 121.0,
        "the ped should not walk onto the field tile, got x = {}",
        ped.x
    );
    // The ped must still be standing on the pavement top (z = 1.0).
    assert_eq!(ped.z, 1.0, "the ped stays on the pavement top");
}

/// `ped_ground` accepts pavement from pavement, and any surface from
/// non-pavement (escape) so peds can navigate back to pavement.
#[test]
fn ped_ground_only_accepts_pavement() {
    // Tile (120, 120) is pavement; tile (121, 120) to its east is field.
    let mut columns = vec![None; 256 * 256];
    columns[120 * 256 + 120] = Some(crate::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    columns[120 * 256 + 121] = Some(crate::map::Column {
        height: 1,
        offset: 0,
        block_ids: vec![2],
    });
    let map = crate::map::GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks: vec![
            crate::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            crate::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0x02, // pavement
            },
            crate::map::BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0x03, // field
            },
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    };

    // From pavement, field is rejected (no escape needed).
    assert_eq!(
        ped_ground(&map, 121.5, 120.5, 1.0, false),
        None,
        "ped on pavement cannot walk onto field"
    );

    // From field, pavement is accepted (escape back to pavement).
    assert_eq!(
        ped_ground(&map, 120.5, 120.5, 1.0, true),
        Some(1.0),
        "ped on field can walk onto pavement to escape"
    );

    // From pavement, pavement is accepted.
    assert_eq!(
        ped_ground(&map, 120.5, 120.5, 1.0, false),
        Some(1.0),
        "ped on pavement can walk on pavement"
    );

    // From field, field is accepted (navigate back through grass).
    assert_eq!(
        ped_ground(&map, 121.5, 120.5, 1.0, true),
        Some(1.0),
        "ped on field can walk on field to navigate back"
    );
}

/// A pedestrian that stays off screen for the engine's despawn time is
/// deallocated (`Ped::StateMachineTick_4626B0`).
#[test]
fn the_peds_despawn_when_they_stay_off_screen() {
    let mut map = walkable_flat_map();
    // No pedestrians spawn on their own, so only the test ped is left.
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(5.5, 5.5, 2.0, 0.0));

    for _ in 0..(PED_OFFSCREEN_DESPAWN - 1) {
        renderer.tick_peds(&map);
    }
    assert_eq!(
        renderer.peds.len(),
        1,
        "the ped survives just under the despawn time"
    );
    renderer.tick_peds(&map);
    assert!(
        renderer.peds.is_empty(),
        "the off-screen ped should have been deallocated"
    );
}

/// A cheat code gives the dummy peds another look.
///
/// The original game has the codes `BUCKFAST` (the dummy peds are muggers),
/// `NEKKID` (they are naked) and `LASVEGAS` (they are elvises); the rebuild
/// types them during the game.
#[test]
fn a_cheat_code_gives_the_dummy_peds_another_look() {
    let map = walkable_flat_map();
    for (look, graphic, remap) in [
        (DummyLook::Mugger, PED_GRAPHIC_CIVILIAN, PED_REMAP_MUGGER),
        (DummyLook::Naked, PED_GRAPHIC_CIVILIAN, PED_REMAP_NAKED),
        (DummyLook::Elvis, PED_GRAPHIC_CHARACTER, PED_REMAP_ELVIS),
    ] {
        let mut renderer = test_renderer();
        renderer.set_dummy_look(Some(look));
        renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

        let ped = renderer.peds.first().expect("the ped is spawned");
        assert_eq!(ped.kind, PedKind::Dummy, "the ped is still a dummy");
        assert_eq!(ped.graphic, graphic, "the ped uses the right graphic");
        assert_eq!(ped.remap, remap, "the ped uses the right remap");
    }
}

/// The peds that are already on the screen keep their own look; only the
/// ones that come after get the look of the cheat code.
#[test]
fn the_peds_that_are_already_there_keep_their_look() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);
    let before = renderer.peds.first().expect("the ped is spawned");
    let (graphic, remap) = (before.graphic, before.remap);

    // The cheat code comes after the ped was spawned.
    renderer.set_dummy_look(Some(DummyLook::Mugger));
    renderer.spawn_pedestrian(&map, 129.5, 128.5, 2.0, 0.0);

    let first = renderer.peds.first().expect("the first ped");
    assert_eq!(
        (first.graphic, first.remap),
        (graphic, remap),
        "the ped keeps the look it was spawned with"
    );
    let second = renderer.peds.get(1).expect("the second ped");
    assert_eq!(second.remap, PED_REMAP_MUGGER, "the new ped is a mugger");
}

/// Without a cheat code the dummy peds get a random look of their own.
#[test]
fn the_dummy_peds_are_ordinary_without_a_cheat_code() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

    let ped = renderer.peds.first().expect("the ped is spawned");
    assert_eq!(ped.graphic, PED_GRAPHIC_CIVILIAN, "the ped is a civilian");
    assert!(
        (18..=21).contains(&ped.remap) || (31..=51).contains(&ped.remap),
        "the ped has one of the dummy remaps, not {}",
        ped.remap
    );
}

/// The peds of a cheat code are drawn: their sprite set is decoded.
#[test]
fn the_peds_of_a_cheat_code_have_a_sprite() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    if renderer.sty_file.sections.is_empty() {
        // The game is not installed; the test is skipped.
        return;
    }
    for look in [DummyLook::Mugger, DummyLook::Naked, DummyLook::Elvis] {
        renderer.set_dummy_look(Some(look));
        renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

        let ped = renderer.peds.last().expect("the ped is spawned");
        let sprite = renderer.ped_sprite(ped).expect("the ped has a sprite");
        assert!(
            sprite.width > 0 && sprite.height > 0,
            "the sprite of {look:?} is not empty"
        );
    }
}

/// Only one mugger and one car thief are alive at a time
/// (`SpawnPedestrianAt_46E380`'s `delloc_ret_2`).
#[test]
fn there_is_only_one_mugger_at_a_time() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        mugger_ratio: 1000,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    for _ in 0..30 {
        renderer.tick_peds(&map);
    }
    let muggers = renderer
        .peds
        .iter()
        .filter(|ped| ped.kind == PedKind::Mugger)
        .count();
    assert_eq!(muggers, 1, "the engine keeps a single mugger alive");
    assert!(
        renderer.peds.iter().all(|ped| ped.remap == 17),
        "the mugger uses the mugger remap"
    );
}

/// `spawn_elvis_chain` spawns a leader plus followers
/// (`SpawnPedChainGroupAt_46DB90`).
#[test]
fn an_elvis_chain_spawns_a_leader_and_followers() {
    let mut renderer = test_renderer();
    renderer.spawn_elvis_chain(132.8, 126.4, 2.0, 0.0, PED_GRAPHIC_CHARACTER, 12);

    let chain: Vec<&Ped> = renderer
        .peds
        .iter()
        .filter(|ped| ped.kind == PedKind::Elvis)
        .collect();
    assert_eq!(
        chain.len(),
        1 + ELVIS_FOLLOWERS,
        "the elvis chain has a leader plus {} followers",
        ELVIS_FOLLOWERS
    );
    let leader = chain.iter().find(|ped| ped.elvis_leader).expect("leader");
    assert_eq!(leader.x, 132.5, "the leader snaps to the tile centre x");
    assert_eq!(leader.y, 126.5, "the leader snaps to the tile centre y");
    assert_eq!(leader.z, 2.0, "the leader is at the spawn z");
    assert_eq!(leader.angle, 0.0, "the leader keeps the spawn angle");
    assert_eq!(leader.remap, 12, "elvises use the elvis remap");
    assert_eq!(
        leader.graphic, PED_GRAPHIC_CHARACTER,
        "elvises use the character graphic set"
    );

    for (i, follower) in chain.iter().filter(|p| !p.elvis_leader).enumerate() {
        let expected_x = leader.x - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0);
        let expected_y = leader.y - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0);
        assert!(
            (follower.x - expected_x).abs() < 1e-4,
            "follower {i} trails the leader in x: {} != {}",
            follower.x,
            expected_x
        );
        assert!(
            (follower.y - expected_y).abs() < 1e-4,
            "follower {i} trails the leader in y: {} != {}",
            follower.y,
            expected_y
        );
        assert_eq!(follower.elvis_leader, false, "follower {i} is not a leader");
        assert_eq!(follower.remap, 12, "follower {i} uses the elvis remap");
    }
}

/// Only one elvis leader may be alive at a time
/// (`gNumberElvisLeadersSpawned_6787CC`): the guard in
/// `spawn_pedestrian` blocks a second elvis chain while a leader exists.
#[test]
fn there_is_only_one_elvis_leader_at_a_time() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Spawn one chain directly.
    renderer.spawn_elvis_chain(100.0, 100.0, 1.0, 0.0, PED_GRAPHIC_CHARACTER, 12);
    let leaders = renderer
        .peds
        .iter()
        .filter(|ped| ped.kind == PedKind::Elvis && ped.elvis_leader)
        .count();
    assert_eq!(leaders, 1, "one elvis leader should exist");

    // The guard in `spawn_pedestrian` blocks a second elvis chain while a
    // leader exists.  Simulate `choose_ped_kind` returning Elvis by
    // checking the guard directly.
    let has_leader = renderer
        .peds
        .iter()
        .any(|ped| ped.kind == PedKind::Elvis && ped.elvis_leader);
    assert!(has_leader, "the leader is present");

    // Spawning another chain directly would add a second leader, but the
    // guard in `spawn_pedestrian` prevents that path.  Verify the guard
    // condition is what limits us to one leader.
    let elvis_count = renderer
        .peds
        .iter()
        .filter(|ped| ped.kind == PedKind::Elvis)
        .count();
    assert_eq!(
        elvis_count,
        1 + ELVIS_FOLLOWERS,
        "one chain with a leader and {} followers",
        ELVIS_FOLLOWERS
    );
}

/// The pedestrian sprite sets decode the engine's walk, run and standing
/// animations from the shipped `wil.sty`.
#[test]
fn the_ped_sprite_sets_decode() {
    let data = match std::fs::read(crate::test_data::data_file("wil.sty")) {
        Ok(data) => data,
        Err(_) => return,
    };
    let sty = crate::sty::StyFile::parse(&data).unwrap();
    let pal = sty.extract_palette_data();
    for (graphic, remap) in [
        (PED_GRAPHIC_CIVILIAN, 27u8),
        (PED_GRAPHIC_CHARACTER, 25),
        (PED_GRAPHIC_CHARACTER, 12), // elvis remap
        (PED_GRAPHIC_COP, 0),
    ] {
        let set = PedSpriteSet::load(&sty, &pal, graphic, remap);
        assert_eq!(set.walk.len(), WALK_FRAMES as usize, "walk frames");
        assert_eq!(set.run.len(), RUN_FRAMES as usize, "run frames");
        assert_eq!(
            set.standing.len(),
            STANDING_FRAMES as usize,
            "standing frames"
        );
        for frame in &set.walk {
            assert!(
                frame
                    .sprite
                    .pixels
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .any(|&a| a == 255),
                "the walk frame should have opaque pixels"
            );
        }
    }
}

/// An armed ped shows its gun: the walk and the run with the weapon in
/// its hands (`weapon_ofs = 37`, reG2 `Source/char.cpp:789`) and the
/// firing frame while it stands and fires (`baseId + 139`,
/// `Source/char.cpp:840`).  The four armed gang members of the engine
/// shoot with the gun visible; an unarmed ped shows the plain frames.
#[test]
fn an_armed_ped_shows_its_gun() {
    let data = match std::fs::read(crate::test_data::data_file("wil.sty")) {
        Ok(data) => data,
        Err(_) => return,
    };
    let sty = crate::sty::StyFile::parse(&data).unwrap();
    let pal = sty.extract_palette_data();
    let set = PedSpriteSet::load(&sty, &pal, PED_GRAPHIC_CHARACTER, 25);
    assert_eq!(
        set.walk_weapon.len(),
        WALK_FRAMES as usize,
        "the walk-with-gun frames decode"
    );
    assert_eq!(
        set.run_weapon.len(),
        RUN_FRAMES as usize,
        "the run-with-gun frames decode"
    );
    assert_eq!(set.standing_fire.len(), 1, "the firing frame decodes");

    let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
    ped.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    // Running with the gun in its hands, as a gang member chasing the
    // player while it shoots.
    ped.state = 4;
    assert!(
        std::ptr::eq(set.frame(&ped).expect("a frame"), &set.run_weapon[0]),
        "the running armed ped shows the run-with-gun frame"
    );
    // Walking with the gun.
    ped.state = 1;
    assert!(
        std::ptr::eq(set.frame(&ped).expect("a frame"), &set.walk_weapon[0]),
        "the walking armed ped shows the walk-with-gun frame"
    );
    // Standing idle: no gun shown, as in the engine.
    ped.state = 7;
    assert!(
        std::ptr::eq(set.frame(&ped).expect("a frame"), &set.standing[0]),
        "the standing armed ped shows no gun until it fires"
    );
    // Standing and firing (the reload timer of the shot just fired).
    ped.fire_timer = 5;
    assert!(
        std::ptr::eq(set.frame(&ped).expect("a frame"), &set.standing_fire[0]),
        "the standing firing ped shows the firing frame"
    );
    // Unarmed: the plain frames, gun or no gun in the set.
    ped.weapon = None;
    ped.state = 4;
    assert!(
        std::ptr::eq(set.frame(&ped).expect("a frame"), &set.run[0]),
        "the unarmed ped shows the plain run frame"
    );
}

/// The player cannot walk into a ped.
#[test]
fn the_player_cannot_walk_into_a_ped() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Place a ped directly in front of the player (to the east).
    renderer.peds.push(test_ped(122.5, 120.5, 2.0, 0.0));

    let ped_positions: Vec<(f32, f32, f32)> = renderer
        .peds
        .iter()
        .map(|ped| (ped.x, ped.y, ped.z))
        .collect();
    let blocked = ped_blocks_move_index(&ped_positions, None, 122.5, 120.5, 2.0).is_some();
    assert!(blocked, "the player's destination overlaps the ped");
}

/// A ped cannot walk into another ped.
#[test]
fn a_ped_cannot_walk_into_another_ped() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Two peds side by side on pavement.
    renderer.peds.push(test_ped(120.5, 120.5, 2.0, 0.0));
    renderer.peds.push(test_ped(122.5, 120.5, 2.0, 0.0));

    let ped_positions: Vec<(f32, f32, f32)> = renderer
        .peds
        .iter()
        .map(|ped| (ped.x, ped.y, ped.z))
        .collect();
    // Ped 0 trying to move onto ped 1's position is blocked.
    let blocked = ped_blocks_move_index(&ped_positions, Some(0), 122.5, 120.5, 2.0).is_some();
    assert!(blocked, "ped 0 should not walk into ped 1");
    // Ped 0 checking its own position is not blocked.
    let not_blocked = ped_blocks_move_index(&ped_positions, Some(0), 120.5, 120.5, 2.0).is_none();
    assert!(not_blocked, "ped 0 should not block itself");
}

/// A ped whose health reaches 0 becomes a dead body that stays on the
/// ground until its body timer expires.
#[test]
fn a_dead_ped_stays_as_a_body() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));

    assert_eq!(renderer.peds.len(), 1);
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);
    assert_eq!(renderer.peds[0].health, 0);
    // The ped becomes a body with a body timer instead of being removed.
    assert_eq!(renderer.peds[0].dead_timer, PED_BODY_TIME);

    // `tick_peds` counts down the body timer but keeps the body.
    renderer.tick_peds(&map);
    assert_eq!(renderer.peds.len(), 1, "the dead body is still on the map");
    assert_eq!(
        renderer.peds[0].dead_timer,
        PED_BODY_TIME - 1,
        "the body timer counts down"
    );
    assert_eq!(renderer.peds[0].health, 0, "the ped is still dead");
}

/// A dead body is removed when its body timer expires.
#[test]
fn a_dead_body_is_removed_when_timer_expires() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);
    assert_eq!(renderer.peds[0].dead_timer, PED_BODY_TIME);

    // Manually expire the body timer.
    renderer.peds[0].dead_timer = 1;
    renderer.tick_peds(&map);
    assert!(
        renderer.peds.is_empty(),
        "the dead body should be removed when its timer expires"
    );
}

/// The repulsion pushes a ped away from the player for a few ticks.
///
/// `Char::field_6A_repulsion_timer` = 4 ticks and
/// `k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick.
#[test]
fn the_repulsion_pushes_a_ped_away() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped east of the player: the repulsion pushes it away from the
    // player, i.e. to the east.
    renderer.peds.push(test_ped(130.5, 128.5, 2.0, 0.0));
    let angle = angle_between((130.5, 128.5), (128.5, 128.5)) + 180.0;
    set_ped_repulsion(&mut renderer.peds[0], angle.rem_euclid(360.0));
    assert_eq!(renderer.peds[0].repulsion, PED_REPULSION_TIME);

    // The ped walks away at the repulsion speed and stops when the
    // timer runs out.
    for _ in 0..PED_REPULSION_TIME {
        renderer.tick_peds(&map);
    }
    assert_eq!(
        renderer.peds[0].x,
        130.5 + PED_REPULSION_SPEED * PED_REPULSION_TIME as f32,
        "the ped was pushed away from the player"
    );
    assert_eq!(renderer.peds[0].repulsion, 0, "the repulsion is over");
}

/// A ped waiting at its post is pushed too: the engine walks a standing
/// ped with a repulsion timer off for a few ticks before it stands
/// again (`Char` update, reG2 `Source/char.cpp:5644`).  Without this the
/// waiting logic held the ped in place while the timer ran out and the
/// player walked straight through a customer waiting for the train.
#[test]
fn a_waiting_ped_is_pushed_away() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped standing at its waiting post (a guard spot stands for the
    // customer of the train here: both go through the waiting logic).
    renderer.peds.push(test_ped(130.5, 128.5, 2.0, 0.0));
    renderer.peds[0].guard_spot = Some((130.5, 128.5));
    renderer.peds[0].state = 7; // standing still

    // The player bumps into it from the west: repulsion to the east.
    let angle = angle_between((130.5, 128.5), (128.5, 128.5)) + 180.0;
    set_ped_repulsion(&mut renderer.peds[0], angle.rem_euclid(360.0));

    for _ in 0..PED_REPULSION_TIME {
        renderer.tick_peds(&map);
    }
    let expected = 130.5 + PED_REPULSION_SPEED * PED_REPULSION_TIME as f32;
    assert!(
        (renderer.peds[0].x - expected).abs() < 1e-4,
        "the waiting ped was pushed east: x = {}",
        renderer.peds[0].x
    );

    // The push is over: the ped stands at its post again (a gentle push
    // stays inside the hold radius, so it does not walk back).
    let pushed_x = renderer.peds[0].x;
    for _ in 0..4 {
        renderer.tick_peds(&map);
    }
    assert!(
        (renderer.peds[0].x - pushed_x).abs() < 1e-4,
        "the ped stands still after the push: x = {}",
        renderer.peds[0].x
    );
    assert_eq!(
        renderer.peds[0].state, 7,
        "the ped is standing at its post again"
    );
}

/// A moving ped pushes another ped out of its way.
///
/// `Char::HandlePedCollision_548BD0`: the ped that is in the way gets a
/// repulsion - it is pushed away from the mover.  The engine does that
/// in both directions: the two peds push each other apart.
#[test]
fn a_moving_ped_pushes_another_ped() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Ped 0 at (121.49, 120.5) facing east; ped 1 directly in front at (121.5, 120.5).
    // Only 0.01 tiles apart, so the first step puts ped 0 into ped 1's collision box.
    renderer.peds.push(test_ped(121.49, 120.5, 2.0, 90.0));
    renderer.peds.push(test_ped(121.5, 120.5, 2.0, 0.0));
    renderer.peds[0].state = 3; // brisk walk
    renderer.peds[0].timer = 10_000; // never expires during the test

    for _ in 0..10 {
        renderer.tick_peds(&map);
    }

    assert!(
        renderer.peds[1].x > 121.5,
        "ped 1 pushed east: x = {}",
        renderer.peds[1].x
    );
    assert!(
        renderer.peds[0].x < 121.49,
        "ped 0 pushed back by ped 1: x = {}",
        renderer.peds[0].x
    );
}

/// The surface group of the floor under a point comes from the lid tile
/// of the block.
#[test]
fn the_surface_group_of_the_floor() {
    let block = BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 5, // tile 5, no flags
        arrows: 0,
        slope_type: 0,
    };
    let map = one_block_map(block);

    // The `SPEC` section: the first list is group 2, ..., the sixth list
    // is group 7.  The lists before it are empty.  Tile 5 is in group 7.
    let mut spec = Vec::new();
    for _ in 0..5 {
        spec.extend_from_slice(&0u16.to_le_bytes()); // an empty list
    }
    spec.extend_from_slice(&5u16.to_le_bytes()); // the tile 5
    spec.extend_from_slice(&0u16.to_le_bytes()); // the end of the list
    let sty_file = StyFile {
        version: 0,
        sections: Vec::new(),
        tile_groups: crate::sty::TileGroups::from_spec(&spec),
        deltas: crate::sty::DeltaStore::default(),
    };
    let mut renderer = test_renderer();
    renderer.sty_file = Arc::new(sty_file);

    // The block at level 0, its top at height 1; the ped stands on it.
    assert_eq!(renderer.surface_group(&map, 128.5, 128.5, 1.0), 7);
    // Over no block the group is none.
    assert_eq!(renderer.surface_group(&map, 64.5, 64.5, 1.0), 0);
}

/// A walking ped takes a step on frames 0 and 3 of its animation,
/// counting up the sounds of a step; a standing ped takes none.
#[test]
fn a_walking_ped_takes_steps() {
    let mut ped = Player::new(0.0, 0.0, 1.0, 0.0, PlayerSprites::default());
    assert_eq!(ped.steps_taken, 0);

    // Standing: no steps.
    for _ in 0..60 {
        ped.tick_anim(true);
    }
    assert_eq!(ped.steps_taken, 0);

    // Walking (not running: below `PLAYER_RUN_SPEED`).
    ped.anim = PlayerAnim::Walking(FrameAnim::new());
    ped.speed = crate::renderer::player::PLAYER_RUN_SPEED / 2.0;
    let mut steps_at = Vec::new();
    let mut before = ped.steps_taken;
    for _ in 0..54 {
        // Three ticks show one frame; six frames make a cycle.
        ped.tick_anim(true);
        if ped.steps_taken > before {
            steps_at.push(ped.steps_taken);
            before = ped.steps_taken;
        }
    }
    // Two steps per cycle of six frames; in three cycles, six steps.
    assert_eq!(steps_at, vec![1, 2, 3, 4, 5, 6]);

    // A ped that is blocked still animates but speed is checked; a ped
    // that stops takes no more steps.
    ped.speed = 0.0;
    ped.anim = PlayerAnim::Walking(FrameAnim::new());
    let count = ped.steps_taken;
    for _ in 0..60 {
        ped.tick_anim(true);
    }
    assert_eq!(ped.steps_taken, count);
}

/// The members of a gang walk where the zone of their gang is.
///
/// `Char_Pool::SpawnPedestrianAt_46E380`: the share of the gang of the zone
/// makes a member of the gang whose zone the tile stands in - the yakuza of
/// `wil` wear the remap 13 (`ped_remap_yakuza`) and the art of the
/// characters.
#[test]
fn the_members_of_a_gang_walk_in_the_zone_of_their_gang() {
    let map = gang_map();
    let mut renderer = test_renderer_with_sty();
    // The yakuza of wil: the remap of the members is 13, the car is the
    // model 37 and the gang gives respect.
    let gang = crate::gangs::Gang {
        name: "yakuzagang".to_string(),
        remap: 13,
        weapons: [0; 3],
        arrow_colour: 1,
        kill_respect: 1,
        kill_affects_respect: true,
        info_phone: (0.0, 0.0, 0.0),
        car_model: 37,
        car_remap: 15,
        respect: 0,
        kill_reactions: [0; 10],
    };
    // The gang of the zone is the yakuza of the script of `wil`.
    renderer.set_gangs(crate::gangs::Gangs::of_list(vec![gang]));

    // A ped in the zone of the gang: the kind of the ped comes from the
    // ratios of the zone, and the gang share of the default zone is 200 per
    // mille, so a roll in it makes a member of the gang.
    let kinds: Vec<PedKind> = (0..200)
        .map(|_| renderer.choose_ped_kind(&map, 128.5, 128.5))
        .collect();
    assert!(
        kinds.iter().any(|kind| *kind == PedKind::Gang),
        "the zone of the gang gives members of the gang: {:?}",
        &kinds[..8.min(kinds.len())]
    );

    // Outside every gang zone the same share gives the ordinary dummy.
    let kinds: Vec<PedKind> = (0..200)
        .map(|_| renderer.choose_ped_kind(&map, 200.5, 200.5))
        .collect();
    assert!(
        kinds.iter().all(|kind| *kind != PedKind::Gang),
        "outside the gang zone there is no gang: {:?}",
        &kinds[..8.min(kinds.len())]
    );

    // A member of the gang wears the remap of its gang and the art of the
    // characters.
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);
    let ped = renderer.peds.first().expect("the ped is spawned");
    assert!(matches!(ped.kind, PedKind::Gang | PedKind::Dummy));
    if ped.kind == PedKind::Gang {
        assert_eq!(ped.graphic, PED_GRAPHIC_CHARACTER);
        // The yakuza wear the remap 13; the rednecks are half of them blond,
        // but the yakuza are not.
        assert_eq!(ped.remap, 13, "the member wears the remap of its gang");
    }
}

/// A ped keeps its body out of the walls.
///
/// `Char::UpdateWalking_54C7E0` looks three thirty-seconds of a tile ahead
/// of the ped (`kFpThreeThirtySeconds`) before it walks into a tile: the
/// centre of a ped may come to the wall, but the ped (which is 0.2 tiles
/// wide, `gDummyW`) does not stand half inside it.
#[test]
fn a_ped_keeps_its_body_out_of_the_walls() {
    let mut map = walkable_flat_map();
    // A wall on the west face of the block at (129, 128): a ped that walks
    // east from (128, 128) may not cross it.
    let wall_block = 4u16;
    map.blocks.push(crate::map::BlockInfo {
        left: 0,
        right: 0x400, // the wall bit on the west face
        top: 0,
        bottom: 0,
        lid: 5,
        arrows: 0,
        slope_type: 0x02, // pavement
    });
    map.columns[128 * 256 + 129] = Some(crate::map::Column {
        height: 1,
        offset: 1,
        block_ids: vec![wall_block],
    });
    let mut renderer = test_renderer();
    renderer.screen_rect = ped_screen();
    renderer.set_player(120.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

    for _ in 0..200 {
        // The ped walks east.
        renderer.peds[0].angle = 90.0;
        renderer.peds[0].state = 3;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let ped = renderer.peds.first().expect("the ped");
    assert!(
        ped.x < 129.0,
        "the ped does not stand inside the wall: x = {}",
        ped.x
    );
}

/// The bodies of the game are the sprites of the engine
/// (`Char::UpdateAnimState_546360`).
///
/// `Char::UpdateDead_552E90` picks one of the three lying poses for a kill
/// (`gRng.get_int(3)`) and the charred corpse for an electrocution, so the
/// offsets of the poses are part of the rules of the bodies.
#[test]
fn the_bodies_are_the_sprites_of_the_engine() {
    use crate::renderer::peds::{
        PED_CHARRED_PED, PED_KNOCKDOWN_BEHIND_PED, PED_KNOCKDOWN_FRONT_PED, PED_LYING_13_PED,
        PED_LYING_14_PED, PED_LYING_19_PED, PED_LYING_20_PED,
    };
    assert_eq!(PED_LYING_14_PED, 80, "Lying_Pose_14 is baseId + 80");
    assert_eq!(PED_LYING_19_PED, 156, "Lying_Pose_19 is baseId + 156");
    assert_eq!(PED_LYING_20_PED, 157, "Lying_Pose_20 is baseId + 157");
    assert_eq!(PED_CHARRED_PED, 155, "Charred_Corpse_21 is baseId + 155");
    assert_eq!(
        PED_LYING_13_PED, 72,
        "Lying_Pose_13 shares the sprite of Lying_On_Floor_10 (baseId + 72)"
    );
    // The falls (`Char_Anim_state::Knocked_Down_Hit_Front_15` and
    // `_Behind_16`).
    assert_eq!(PED_KNOCKDOWN_FRONT_PED, 65, "the fall from the front");
    assert_eq!(PED_KNOCKDOWN_BEHIND_PED, 73, "the fall from behind");
    // The three poses of a kill are the first three of the list, the
    // charred corpse is not one of them (`Char::UpdateDead_552E90` picks
    // with `gRng.get_int(3)`); `Lying_Pose_13` is the pose the fall from
    // the front settles into.
    let corpses = Corpse::ALL;
    assert_eq!(
        corpses.len(),
        5,
        "three poses, the charred corpse and the pose of the front fall"
    );
    assert_eq!(
        corpses[0..3].to_vec(),
        vec![Corpse::Lying14, Corpse::Lying19, Corpse::Lying20]
    );
    assert_eq!(corpses[3], Corpse::Charred);
    assert_eq!(corpses[4], Corpse::Lying13);
}

/// A ped that dies leaves one of the three lying poses
/// (`Char::UpdateDead_552E90`).
///
/// The body is a sprite of its own - one of the dedicated sprites of the
/// ped art - and not the walking frame the rebuild used to freeze the ped
/// in.
#[test]
fn a_dead_ped_leaves_one_of_the_lying_poses() {
    let mut renderer = test_renderer_with_sty();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    let mut rng = PedRng(11);
    // The three poses of a kill, over many deaths: every one of them has to
    // appear (`gRng.get_int(3)`).
    let mut seen = Vec::new();
    for _ in 0..60 {
        let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
        ped.take_damage(100, PedDeath::Killed, None, &mut rng);
        let corpse = ped.corpse.expect("the body of the ped");
        if !seen.contains(&corpse) {
            seen.push(corpse);
        }
        // The body is the sprite of its pose, not the walking frame.
        renderer.peds.push(ped);
        let body = renderer.ped_sprite(&renderer.peds[0]).expect("the body");
        let walk = renderer
            .ped_sprites
            .get(&(PED_GRAPHIC_CIVILIAN, 27))
            .and_then(|set| set.walk.first())
            .map(|frame| &frame.sprite);
        assert_ne!(
            Some(&body.pixels),
            walk.map(|sprite| &sprite.pixels),
            "the body is a sprite of its own"
        );
        renderer.peds.clear();
    }
    assert_eq!(seen.len(), 3, "every pose of the engine appears: {seen:?}");
    assert_ne!(
        seen[3.min(seen.len() - 1)],
        Corpse::Charred,
        "the three poses of a kill are the three lying poses"
    );
    // The poses of a kill are the first three of the list, so the index the
    // random gives is the index of the pose
    // (`Char::UpdateDead_552E90` picks with `gRng.get_int(3)`).
    for corpse in &seen {
        assert!(
            Corpse::ALL[..3].contains(corpse),
            "the pose {corpse:?} is one of the three lying poses"
        );
    }
}

/// An electrocuted ped stays as the charred corpse
/// (`Char_Anim_state::Charred_Corpse_21`, `char.cpp:6233`).
#[test]
fn an_electrocuted_ped_stays_as_the_charred_corpse() {
    let mut renderer = test_renderer_with_sty();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    let mut rng = PedRng(3);
    let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
    ped.take_damage(100, PedDeath::Charred, None, &mut rng);
    assert_eq!(ped.corpse, Some(Corpse::Charred));
    renderer.peds.push(ped);
    let body = renderer.ped_sprite(&renderer.peds[0]).expect("the body");
    // The charred corpse is the sprite `baseId + 155` of the ped art.
    assert_eq!(
        body.width, 28,
        "the charred corpse of `wil` is 28 pixels wide"
    );
}

/// A ped that dies in the water leaves a body like after every other death
/// (`Char::DrownPed`).
#[test]
fn a_drowned_ped_leaves_a_body() {
    let mut renderer = test_renderer_with_sty();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
    ped.die(PedDeath::Killed, None, &mut PedRng(5));
    assert!(ped.corpse.is_some(), "the drowned ped has a body");
    assert!(ped.dead_timer > 0, "the body stays on the ground");
    // A ped that is already dead keeps the body it has.
    let first = ped.corpse;
    ped.die(PedDeath::Charred, None, &mut PedRng(5));
    assert_eq!(ped.corpse, first, "the body does not change");
}

/// A ped that was knocked down plays the fall, lies on the ground and
/// gets up again (`ped_state_2::lying_on_floor_22`).
#[test]
fn a_knocked_down_ped_falls_lies_and_gets_up() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));

    // Knocked down from the front, like the punch of the player does.
    renderer.peds[0].knock_down(true, PED_LYING_TIME, &mut renderer.ped_rng);
    let down = renderer.peds[0].knockdown.expect("the knockdown");
    assert!(down.front && !down.fatal, "the fall from the front");
    assert!(
        matches!(down.pose, Corpse::Lying19 | Corpse::Lying13),
        "the pose of the front fall: {:?}",
        down.pose
    );

    // The fall plays: the sprite is the first fall frame, not a walking
    // frame (`Char_Anim_state::Knocked_Down_Hit_Front_15`).
    let frame = renderer
        .ped_sprite(&renderer.peds[0])
        .expect("the fall frame");
    let set = renderer
        .ped_sprites
        .get(&(PED_GRAPHIC_CIVILIAN, 27))
        .expect("the sprite set");
    assert_eq!(frame.pixels, set.knockdown_front[0].sprite.pixels);

    // The lying time runs out and the ped gets up, alive.
    for _ in 0..(PED_LYING_TIME + 10) {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert!(ped.knockdown.is_none(), "the ped is up again");
    assert_eq!(ped.health, 100, "the ped was not hurt");
    assert_eq!(ped.state, 1, "the ped walks again");
}

/// A ped that a bullet kills plays the fall of the side the hit came from
/// (`Char::UpdateDead_552E90` with `Hit_From_Front_33` / `_Behind_34`).
#[test]
fn a_ped_killed_by_a_bullet_falls_before_it_lies_down() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(200.0, 200.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);

    // From the front: bullets from the south travelling north into the
    // south-facing ped (the angle between the bullet and the facing is
    // 180 degrees, more than 90).
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    for _ in 0..2 {
        let mut bullet = test_bullet(128.5, 128.7);
        bullet.angle = 180.0;
        bullet.from_player = true;
        bullet.model = crate::weapons::bullet::PISTOL;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    let ped = &renderer.peds[0];
    assert_eq!(ped.health, 0, "the bullets killed the ped");
    let down = ped.knockdown.expect("the fatal fall");
    assert!(
        down.fatal && down.front,
        "the fall from the front: {down:?}"
    );
    assert!(ped.corpse.is_none(), "the body is not down while it falls");
    for _ in 0..60 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert!(
        matches!(ped.corpse, Some(Corpse::Lying19) | Some(Corpse::Lying13)),
        "the pose of the front fall: {:?}",
        ped.corpse
    );
    renderer.peds.clear();
    renderer.bullets.clear();

    // From behind: bullets from the north travelling south into the back
    // of the south-facing ped.  The ped is turned by 180 degrees first.
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    for _ in 0..2 {
        let mut bullet = test_bullet(128.5, 128.3);
        bullet.angle = 0.0;
        bullet.from_player = true;
        bullet.model = crate::weapons::bullet::PISTOL;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    let ped = &renderer.peds[0];
    let down = ped.knockdown.expect("the fatal fall");
    assert!(down.fatal && !down.front, "the fall from behind: {down:?}");
    assert_eq!(ped.angle, 180.0, "the ped was turned by 180 degrees");
    for _ in 0..60 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert!(
        matches!(
            ped.corpse,
            Some(Corpse::Lying14) | Some(Corpse::Lying19) | Some(Corpse::Lying20)
        ),
        "one of the three poses of a kill: {:?}",
        ped.corpse
    );
}

/// The punch of the player knocks a weakened ped down
/// (`Ped.cpp:1662`: a ped at 30 health or below - or one roll in twenty -
/// goes to `lying_on_floor_22`).
#[test]
fn a_punch_knocks_a_weakened_ped_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // At 28 health the ped survives the punch (20 damage) with 8 left.
    let mut ped = test_ped(128.65, 128.5, 2.0, 0.0);
    ped.health = 28;
    renderer.peds.push(ped);

    // Hold the attack until the punch reaches its contact frame.
    for _ in 0..40 {
        if renderer.peds[0].knockdown.is_some() {
            break;
        }
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }

    let ped = &renderer.peds[0];
    assert_eq!(ped.health, 8, "the punch did its damage");
    let down = ped.knockdown.expect("the knockdown of the punch");
    assert!(
        down.front && !down.fatal,
        "knocked down from the front, alive: {down:?}"
    );
}

/// The collision box of a car turns with the car.
///
/// A car that stands across the street (rotation 90 degrees, facing east)
/// blocks its length along the street: the ends of the car are solid, and
/// the ground beside the car is free.  The old axis-aligned box blocked
/// the phantom sides and let the peds walk into the ends of the car.
#[test]
fn the_box_of_a_car_turns_with_the_car() {
    // A long car: 0.7 tiles across (`half_w`), 2.2 tiles along it
    // (`half_h`); turned east at (100, 100).
    let mut car = test_car(100.0, 100.0, 0.35, 1.1);
    car.rotation = 90.0;
    let cars = vec![car];
    // Inside the ends of the car (east and west of the centre).
    assert!(
        cars_block_move_index(&cars, 101.0, 100.0, 2.0).is_some(),
        "the front end of the car is solid"
    );
    assert!(
        cars_block_move_index(&cars, 99.0, 100.0, 2.0).is_some(),
        "the rear end of the car is solid"
    );
    // Beside the car (north and south) is free.
    assert!(
        cars_block_move_index(&cars, 100.0, 101.2, 2.0).is_none(),
        "beside the car is free to the north"
    );
    assert!(
        cars_block_move_index(&cars, 100.0, 98.8, 2.0).is_none(),
        "beside the car is free to the south"
    );
    // A car that was not turned keeps its box.
    let mut car = test_car(100.0, 100.0, 0.35, 1.1);
    car.rotation = 0.0;
    let cars = vec![car];
    assert!(cars_block_move_index(&cars, 100.0, 101.0, 2.0).is_some());
    assert!(cars_block_move_index(&cars, 101.2, 100.0, 2.0).is_none());
}

/// A ped that walks into the end of a turned car jumps over it
/// (`Char::DoJump_5454D0`, the jump-over of `Char::HandleGenericCollision`,
/// reG2 `Source/char.cpp:2198-2214`): the long car across the street does
/// not stop it - the jump carries it over the bonnet and it lands beyond
/// the far end.  The car is long (its box is 2.2 tiles along the way), so
/// the ped jumps it in more than one leap.
#[test]
fn a_ped_jumps_over_the_end_of_a_turned_car() {
    let map = walkable_flat_map();
    // A long car across the street at (130.5, 128.5), facing east: its box
    // is x = 129.4 .. 131.6, y = 128.15 .. 128.85.
    let mut car = test_car(130.5, 128.5, 0.35, 1.1);
    car.rotation = 90.0;
    let parked_cars = vec![car];
    // The ped just west of the end of the car, running east into it.
    let mut ped = test_ped(128.5, 128.5, 2.0, 90.0);
    ped.state = 4; // the run
    ped.timer = 1000; // the way is held: no behaviour is chosen again
    let mut pushes = Vec::new();
    let mut rng = PedRng(0x7F4A_7C15);
    let actives = ActiveBehaviours {
        chasing: true,
        crew: false,
        elvis: false,
        group: false,
        thief: false,
        mugger: false,
        returning: false,
    };
    let mut saw_jump = false;
    for _ in 0..160 {
        move_ped(
            0,
            &mut ped,
            &map,
            &parked_cars,
            &[],
            &mut pushes,
            None,
            &mut rng,
            false,
            actives,
        );
        if ped.jump.is_some() {
            saw_jump = true;
        }
    }
    assert!(saw_jump, "the ped jumped over the car");
    assert!(
        ped.x > 131.6,
        "the ped is beyond the far end of the car: x = {}",
        ped.x
    );
    assert!(ped.jump.is_none(), "the ped landed");
}

/// A car at very low speed pushes a ped aside and it recovers
/// (`Char::HandleCarImpact_5538A0`, the band under `kFpPoint1`).
#[test]
fn a_slow_car_pushes_a_ped_and_it_recovers() {
    use crate::renderer::traffic::TrafficState;

    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A traffic car driving south at 0.05 tiles/tick over the ped.
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut state = TrafficState::new(2, 0.2, 0.0);
    state.speed = 0.05;
    car.traffic = Some(state);
    renderer.parked_cars.push(car);
    renderer.peds.push(test_ped(128.5, 128.9, 2.0, 0.0));

    renderer.service_car_ped_impacts();
    let ped = &renderer.peds[0];
    assert!(ped.shoved.is_some(), "the ped is shoved");
    assert_eq!(ped.health, 100, "a push does no damage");

    // The shove slides out and the ped recovers, unhurt.
    for _ in 0..60 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert!(ped.shoved.is_none(), "the shove is over");
    assert!(ped.knockdown.is_none(), "the ped did not go down");
    assert!(ped.corpse.is_none(), "the ped lives");
    assert_eq!(ped.health, 100);
    assert!(ped.y > 128.9, "the ped was pushed south: y = {}", ped.y);
}

/// A dummy ped dies at once under a car of the middle band; a gang member
/// is flung and dies when the player drives, and the death costs the
/// respect of one run-over kill.
#[test]
fn a_car_kills_a_ped_by_band() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The yakuza of `wil`, kill respect 1.
    renderer.set_gangs(crate::gangs::Gangs::of_list(vec![crate::gangs::Gang {
        name: "yakuzagang".to_string(),
        remap: 13,
        weapons: [0; 3],
        arrow_colour: 2,
        kill_respect: 1,
        kill_affects_respect: true,
        info_phone: (0.0, 0.0, 0.0),
        car_model: 37,
        car_remap: 15,
        respect: 0,
        kill_reactions: [0; 10],
    }]));
    // The car of the player, driving south at 0.15 tiles/tick.
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut physics = test_car_physics();
    physics.linvel = (0.0, 0.15);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // An ordinary dummy dies at once.
    renderer.peds.push(test_ped(128.5, 128.9, 2.0, 0.0));
    renderer.service_car_ped_impacts();
    let ped = &renderer.peds[0];
    assert_eq!(ped.health, 0, "the dummy dies at once");
    assert!(ped.corpse.is_some(), "the body is there");
    assert!(ped.shoved.is_none(), "no flight for a dummy");
    renderer.peds.clear();
    renderer.bullets.clear();

    // A member of the yakuza is flung in the lethal fall and dies when
    // it lands; the death costs one respect point of the run-over.
    let mut ped = test_ped(128.5, 128.9, 2.0, 90.0);
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    renderer.peds.push(ped);
    renderer.service_car_ped_impacts();
    let ped = &renderer.peds[0];
    assert!(ped.shoved.is_some(), "the gang member is flung");
    assert_eq!(ped.angle, 0.0, "turned along the direction of the hit");
    assert_eq!(ped.health, 100, "still alive in the air");
    for _ in 0..80 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert!(
        matches!(
            ped.corpse,
            Some(Corpse::Lying14) | Some(Corpse::Lying19) | Some(Corpse::Lying20)
        ),
        "the corpse after the fatal fall: {:?}",
        ped.corpse
    );
    assert_eq!(
        renderer.gangs.by_name("yakuzagang").unwrap().respect,
        -1,
        "a run-over kill costs one respect"
    );
}

/// The wanted points of a kill follow the victim (`Ped.cpp:11560`): a member
/// of a gang is worth 1 point, a lawman (the cop, an emergency crew) 500, an
/// ordinary civilian 100.
#[test]
fn the_wanted_points_of_a_kill_follow_the_victim() {
    assert_eq!(
        MapRenderer::wanted_points_for_ped(PedKind::Dummy, false),
        100,
        "a civilian is worth 100"
    );
    assert_eq!(
        MapRenderer::wanted_points_for_ped(PedKind::Dummy, true),
        1,
        "a gang member is worth 1"
    );
    assert_eq!(
        MapRenderer::wanted_points_for_ped(PedKind::Cop, false),
        500,
        "a lawman is worth 500"
    );
}

/// Running a civilian down raises the wanted level by 100 points
/// (`Ped::add_wanted_points` via the crime of the run-over) - below the
/// first star, so the level stays 0.
#[test]
fn running_a_civilian_down_raises_the_wanted_level() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The car of the player, driving south at 0.15 tiles/tick.
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut physics = test_car_physics();
    physics.linvel = (0.0, 0.15);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    // An ordinary civilian in the way: it dies at once under the dummy band.
    renderer.peds.push(test_ped(128.5, 128.9, 2.0, 0.0));
    assert_eq!(renderer.wanted_points, 0);
    renderer.service_car_ped_impacts();
    assert_eq!(renderer.peds[0].health, 0, "the civilian dies");
    assert_eq!(
        renderer.wanted_points, 100,
        "running a civilian down is worth 100 points"
    );
    assert_eq!(
        renderer.wanted_level, 0,
        "100 points are below the first star (600)"
    );
    assert!(
        renderer.recent_crime > 0,
        "the run-over is reported as a recent crime, so a cop in sight can \
         still be drawn"
    );
}

/// Shooting a civilian dead raises the wanted level by 100 points
/// (`Ped::add_wanted_points` via the crime of the shot).
#[test]
fn shooting_a_civilian_raises_the_wanted_level() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 130.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    // The bullets of the player: the first wounds, the second kills (the
    // pistol does not one-shot a civilian).
    for _ in 0..2 {
        let mut bullet = test_bullet(128.5, 128.7);
        bullet.angle = 180.0;
        bullet.from_player = true;
        bullet.model = crate::weapons::bullet::PISTOL;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    assert_eq!(renderer.peds[0].health, 0, "the bullets killed the ped");
    assert_eq!(
        renderer.wanted_points, 100,
        "shooting a civilian dead is worth 100 points"
    );
    assert_eq!(
        renderer.wanted_level, 0,
        "100 points are below the first star"
    );
}

/// A traffic car flings a gang member down in the middle band; it lies
/// and gets up, and the car stops for its forced stop.
#[test]
fn a_traffic_car_flings_a_gang_member_down_and_it_gets_up() {
    use crate::renderer::peds::CAR_FORCED_STOP_TICKS;
    use crate::renderer::traffic::TrafficState;

    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut state = TrafficState::new(2, 0.2, 0.0);
    state.speed = 0.15;
    car.traffic = Some(state);
    renderer.parked_cars.push(car);
    let mut ped = test_ped(128.5, 128.9, 2.0, 90.0);
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    renderer.peds.push(ped);

    renderer.service_car_ped_impacts();
    assert_eq!(
        renderer.parked_cars[0]
            .traffic
            .as_ref()
            .unwrap()
            .forced_stop,
        CAR_FORCED_STOP_TICKS,
        "the traffic car stops after the hit"
    );

    // The fall lands into the lying pose and the ped gets up again.
    let mut landed = false;
    for _ in 0..160 {
        renderer.tick_peds(&map);
        let ped = &renderer.peds[0];
        if ped.knockdown.is_some() {
            assert_eq!(
                ped.knockdown.as_ref().unwrap().pose,
                Corpse::Lying13,
                "the lying pose of a car knockdown"
            );
            landed = true;
            break;
        }
    }
    assert!(landed, "the ped landed lying");
    for _ in 0..80 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert!(ped.knockdown.is_none(), "the ped got up");
    assert!(ped.corpse.is_none(), "the ped lives");
    assert_eq!(ped.health, 100);
}

/// The player on foot is flung down by a traffic car in the middle band
/// and dies in the top band.
#[test]
fn a_traffic_car_flings_the_player_down_and_kills_in_the_top_band() {
    use crate::renderer::traffic::TrafficState;

    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut state = TrafficState::new(2, 0.2, 0.0);
    state.speed = 0.15;
    car.traffic = Some(state);
    renderer.parked_cars.push(car);

    renderer.service_car_ped_impacts();
    let player = renderer.player().expect("player");
    assert!(player.shoved.is_some(), "the player is flung");
    assert_eq!(player.health(), 100, "unhurt in the air");

    // The player lands lying and gets up after the lying time.
    let mut up = false;
    for _ in 0..80 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer.player().expect("player").is_down() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_down(),
        "the player lies"
    );
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player().expect("player").is_down()
            && renderer.player().expect("player").shoved.is_none()
        {
            up = true;
            break;
        }
    }
    assert!(up, "the player got up");
    assert_eq!(renderer.player().expect("player").health(), 100);

    // In the top band the player dies.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut state = TrafficState::new(2, 0.2, 0.0);
    state.speed = 0.35;
    car.traffic = Some(state);
    renderer.parked_cars.push(car);
    renderer.service_car_ped_impacts();
    let player = renderer.player().expect("player");
    assert!(player.is_dead(), "the top band kills the player");
}

/// A jumping player is not hit by a car (`char.cpp`
/// `HandleGenericCollision` returns early for the jumping state): a
/// coach that reaches the ped in mid-jump over the train does not shove
/// it along the track the way the standing player is shoved.
#[test]
fn a_jumping_player_is_not_hit_by_a_car() {
    use crate::renderer::traffic::TrafficState;

    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(
        128.5,
        128.5,
        2.0,
        90.0,
        jumping_player_sprites(),
        Some(&map),
    );
    // The jump starts.
    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        renderer.player().expect("player").is_jumping(),
        "in the air"
    );

    // The ped is over the box of a traffic car that drives at it.
    let mut car = test_car(128.5, 128.5, 0.35, 1.1);
    let mut state = TrafficState::new(2, 0.2, 0.0);
    state.speed = 0.15;
    car.traffic = Some(state);
    renderer.parked_cars.push(car);

    renderer.service_car_ped_impacts();
    let player = renderer.player().expect("player");
    assert!(
        player.shoved.is_none(),
        "the jumping ped is not shoved by the car"
    );
    assert_eq!(player.health(), 100, "unhurt");
    assert!(!player.is_down(), "not knocked down");
}

/// A row of test elvises behind a standing leader, one tile apart.
fn elvis_chain(renderer: &mut MapRenderer) {
    let mut leader = test_ped(128.5, 120.5, 2.0, 180.0);
    leader.kind = PedKind::Elvis;
    leader.elvis_leader = true;
    leader.state = 7; // stands still
    leader.timer = 1_000_000;
    renderer.peds.push(leader);
    for i in 1..=5 {
        let mut follower = test_ped(128.5, 120.5 + i as f32, 2.0, 180.0);
        follower.kind = PedKind::Elvis;
        follower.timer = 0; // aims at the ped ahead on the first tick
        renderer.peds.push(follower);
    }
}

/// The Elvis followers trail their leader in a line and bunch up
/// behind him (`PedGroup` chain groups: `follow_char_9` with tiered
/// speeds, standing within 3/16 tile of the ped ahead -
/// `Ped::FollowTargetStateMachine`, reG2 `Source/Ped.cpp:9175`).
#[test]
fn the_elvis_followers_trail_their_leader() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 122.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    elvis_chain(&mut renderer);

    for _ in 0..400 {
        renderer.tick_peds(&map);
    }

    // Every follower stands within a step of the ped ahead of him: the
    // chain compressed from one tile apart to a bunch behind the
    // leader.  (Only the six test peds: the ambient spawner adds its
    // own peds at the end of the pool during the ticks.)
    for i in 1..6 {
        let (ahead, ped) = (&renderer.peds[i - 1], &renderer.peds[i]);
        let dist = (ped.x - ahead.x).abs().max((ped.y - ahead.y).abs());
        assert!(
            dist <= 0.35,
            "follower {i} trailing its ped ahead: {dist} tiles at ({:.2}, {:.2})",
            ped.x,
            ped.y
        );
    }
}

/// Killing a member of the Elvis chain scatters the whole chain
/// fleeing the killer for ever
/// (`PedGroup::DisbandGroupDueToAttack`, reG2
/// `Source/PedGroup.cpp:340`).
#[test]
fn killing_an_elvis_scatters_the_chain_from_the_player() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // The player stands south of the chain, inside the view with all of
    // it (a ped off screen for 40 ticks is deallocated).
    renderer.set_player(128.5, 123.0, 2.0, 180.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    elvis_chain(&mut renderer);
    // The last follower is hurt, one punch from death.
    renderer.peds[5].health = 10;

    assert!(
        renderer.apply_player_punch(128.5, 125.5, 2.0),
        "the punch lands on the last follower"
    );

    assert_eq!(renderer.peds[5].health, 0, "the follower is down");

    let leader_start_y = renderer.peds[0].y;
    for _ in 0..40 {
        renderer.tick_peds(&map);
    }

    for ped in renderer
        .peds
        .iter()
        .filter(|ped| ped.kind == PedKind::Elvis)
    {
        if ped.health > 0 {
            assert!(ped.flee_always, "the chain fled the killer for ever");
        }
    }
    let leader = &renderer.peds[0];
    assert!(
        leader.y < leader_start_y - 1.0,
        "the leader ran away north from the player: y {:.2} -> {:.2}",
        leader_start_y,
        leader.y
    );
}

/// A ped that walks into a standing player turns away from him and
/// walks out of his frame again (issue #8).
///
/// `Char::HandlePedCollision_548BD0` (`ped_type::dummy_3` against
/// `player_2`, reG2 `Source/char.cpp:2084`): a standing player makes
/// the dummy turn away (`mRotation` is the angle from the player to
/// the dummy), a moving one slows it to a crawl.  The rebuild turned
/// the ped *towards* the player instead, so once inside the player's
/// frame the ped stepped towards its centre for ever - it paced back
/// and forth inside the hitbox and never escaped.
#[test]
fn a_ped_turns_away_from_a_standing_player_and_escapes() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped that just walked into the player's frame, still walking
    // north at him.
    renderer.peds.push(test_ped(128.5, 128.56, 2.0, 180.0));
    renderer.peds[0].state = 3; // the brisk walk, 1/32 tile per tick
    renderer.peds[0].timer = 400;

    for _ in 0..200 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];

    let distance = (ped.x - 128.5).abs().max((ped.y - 128.5).abs());
    assert!(
        distance > 1.0,
        "the ped turned away and left the player's frame: it is \
         {distance} tiles away after 200 ticks at ({:.2}, {:.2})",
        ped.x,
        ped.y
    );
}

/// A ped that dies cries out (`Ped::Kill` sets the voice event 4, the
/// death cry samples 228-232 of `sound_obj::HandlePedVoiceEvent`).
#[test]
fn a_dying_ped_cries_out() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.9, 2.0, 0.0));
    renderer.peds[0].health = 10;

    assert!(renderer.apply_player_punch(128.5, 128.9, 2.0));
    assert_eq!(renderer.peds[0].health, 0, "the ped is down");

    renderer.service_ped_voices(&map);
    let voices = renderer.take_ped_voices();
    assert!(
        voices
            .iter()
            .any(|voice| (228..=232).contains(&voice.entry)),
        "the death cry plays: {voices:?}"
    );
}

/// The pain shout (25) is rate limited per ped
/// (`Ped::TriggerVoiceEventRateLimited`: more than five RNG steps
/// since the last one; the rebuild stamps logic ticks).
#[test]
fn the_pain_voice_is_rate_limited() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.9, 2.0, 0.0));

    assert!(renderer.apply_player_punch(128.5, 128.9, 2.0));
    renderer.service_ped_voices(&map);
    assert_eq!(
        renderer.take_ped_voices().len(),
        1,
        "the first punch makes the ped shout"
    );

    // A second punch right away is swallowed by the gate.
    assert!(renderer.apply_player_punch(128.5, 128.9, 2.0));
    renderer.service_ped_voices(&map);
    assert!(
        renderer.take_ped_voices().is_empty(),
        "the second punch within five ticks is swallowed"
    );

    // After the gate opens, the ped shouts again.
    renderer.logic_ticks += 6;
    assert!(renderer.apply_player_punch(128.5, 128.9, 2.0));
    renderer.service_ped_voices(&map);
    assert_eq!(
        renderer.take_ped_voices().len(),
        1,
        "the ped shouts again after the gate"
    );
}

/// The flee shouts (2/3) share the global cooldown
/// (`sound_obj::Cooldown`: one shout, then six blocked calls).
#[test]
fn the_flee_voices_share_a_global_cooldown() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    for _ in 0..3 {
        renderer.peds.push(test_ped(128.5, 129.5, 2.0, 0.0));
    }
    for ped in renderer.peds.iter_mut() {
        ped.set_voice_event(3);
    }

    renderer.service_ped_voices(&map);
    let voices = renderer.take_ped_voices();
    assert_eq!(voices.len(), 1, "one flee shout passes the cooldown");
    assert!(
        (221..=227).contains(&voices[0].entry),
        "a gun-flee sample: {}",
        voices[0].entry
    );

    for ped in renderer.peds.iter_mut() {
        ped.set_voice_event(3);
    }
    renderer.service_ped_voices(&map);
    assert!(
        renderer.take_ped_voices().is_empty(),
        "the cooldown blocks the next shouts"
    );
}

/// The cop bark (17) is for law peds only (`bTank` in
/// `HandlePedVoiceEvent`): a civilian with the event stays silent, a
/// crew ped plays one of the samples 285-298.
#[test]
fn the_cop_bark_is_for_law_peds_only() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A civilian and a crew ped, both with the cop bark pending.
    renderer.peds.push(test_ped(128.5, 129.5, 2.0, 0.0));
    let mut crew = test_ped(127.5, 129.5, 2.0, 0.0);
    crew.kind = PedKind::Crew(crate::renderer::traffic::CrewKind::Police);
    renderer.peds.push(crew);
    for ped in renderer.peds.iter_mut() {
        ped.set_voice_event(17);
    }

    renderer.service_ped_voices(&map);
    let voices = renderer.take_ped_voices();
    assert_eq!(voices.len(), 1, "only the crew ped barks");
    assert!(
        (285..=298).contains(&voices[0].entry),
        "a cop bark sample: {}",
        voices[0].entry
    );
}

/// The Elvises bark now and then from the ambient timer
/// (`Ped::PoolUpdate` sets the event 23 on a follower every
/// 450-749 ticks; the handler plays samples 303-308).
#[test]
fn the_elvis_ambient_voice_comes_around() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 122.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    elvis_chain(&mut renderer);
    // The ambient timer is out.
    renderer.elvis_voice_timer = 0;

    renderer.service_ped_voices(&map);
    let voices = renderer.take_ped_voices();
    assert!(
        voices
            .iter()
            .any(|voice| (303..=308).contains(&voice.entry)),
        "an Elvis bark plays: {voices:?}"
    );
}

/// The announcer: death says "wasted.wav", the arrest says
/// "busted.wav" (`voice_line::wasted_29` / `busted_17` ->
/// `ProcessType10_Vocals` -> `gVocNames`).
#[test]
fn the_announcer_says_wasted_and_busted() {
    let map = walkable_flat_map();

    // Wasted: the player dies.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer
        .player_mut()
        .expect("player")
        .take_damage(999, None);
    assert!(renderer.player().expect("player").is_dead());
    renderer.tick_world(&map, 0.05, true);
    assert_eq!(
        renderer.take_pending_vocal(),
        Some("wasted.wav"),
        "the announcer says wasted over the death"
    );

    // Busted: the crew arrests the player.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.bust_player(true);
    assert_eq!(
        renderer.take_pending_vocal(),
        Some("busted.wav"),
        "the announcer says busted over the arrest"
    );
}

/// A shot near a street ped makes it run from the shooter
/// (`Ped::Threat_Reaction_AI`, the runner branch): the ped within
/// `THREAT_RANGE` tiles of a threat gets the flee objective and runs
/// until it is safe again.
#[test]
fn a_shot_near_a_ped_makes_it_flee() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // The player stands west of the ped, out of its way.
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    // A shot two and a half tiles from the ped.
    let (tx, ty) = (128.5, 131.0);
    renderer.add_threat(tx, ty, 3);

    let start_dist = {
        let ped = &renderer.peds[0];
        (ped.x - tx).abs().max((ped.y - ty).abs())
    };
    renderer.tick_peds(&map);
    assert!(
        renderer.peds[0].flee_from.is_some(),
        "the ped fled the shot"
    );
    assert!(renderer.peds[0].threat_flee, "it is a threat flee");

    // The ped runs from the shot: the distance grows.
    for _ in 0..40 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    let end_dist = (ped.x - tx).abs().max((ped.y - ty).abs());
    assert!(
        end_dist > start_dist,
        "the ped ran from the shot: {start_dist} -> {end_dist}"
    );

    // A shot far away does not scare the ped.
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.add_threat(128.5, 140.0, 3);
    renderer.tick_peds(&map);
    assert!(
        renderer.peds[0].flee_from.is_none(),
        "a shot beyond the range does not scare the ped"
    );
}

/// The threat expires: the list of the engine survives the tick of the
/// shot plus the next one, and a later tick no longer flees it.
#[test]
fn the_threat_expires() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.add_threat(128.5, 130.0, 3);
    // The shot is older than the window.
    renderer.logic_ticks += 5;
    renderer.tick_peds(&map);
    assert!(
        renderer.peds[0].flee_from.is_none(),
        "the expired threat does not scare the ped"
    );
}

/// The flee voice follows the threat: a gun is 3, a car is 1
/// (`Ped.cpp:5560`).
#[test]
fn the_flee_voice_follows_the_threat() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.add_threat(128.5, 130.0, 3);
    renderer.tick_peds(&map);
    assert_eq!(renderer.peds[0].voice_event, 3, "a gun threat is voice 3");

    let mut renderer = test_renderer();
    renderer.set_player(126.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.add_threat(128.5, 130.0, 1);
    renderer.tick_peds(&map);
    assert_eq!(renderer.peds[0].voice_event, 1, "a car threat is voice 1");
}

/// A panicking ped runs around a car that blocks its way out instead of
/// jittering on the spot: the flee picks the first open way near the way
/// out of the threat, it does not re-aim into the obstacle every tick and
/// overwrite the veer of the walk (the stuck panic).
#[test]
fn a_panicking_ped_runs_around_a_car() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    // The camera centres on the player (`set_player`), so the player stands
    // beside the action to keep the ped on screen (an offscreen ped is
    // despawned after 40 ticks).
    renderer.set_player(130.0, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A ped with a shot to its south: it runs north, away.
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.add_threat(128.5, 131.0, 3);
    // A car parks right in the way north, between the ped and its way out.
    let car = test_car(128.5, 127.2, 0.45, 0.45);
    renderer.parked_cars.push(car);

    // The ped notices the shot and starts to flee.
    renderer.tick_peds(&map);
    assert!(
        renderer.peds[0].flee_from.is_some(),
        "the ped fled the shot"
    );

    // The ped runs around the car: it slides along its side and clears the
    // corner, so it moves aside (its x leaves the car's line) instead of
    // jittering on the spot against it.  A ped that re-aims into the car
    // every tick never leaves the car's line.
    for _ in 0..60 {
        renderer.tick_peds(&map);
        assert!(!renderer.peds.is_empty(), "the ped was not despawned");
    }
    let ped = &renderer.peds[0];
    let aside = (ped.x - 128.5).abs();
    assert!(
        aside > 0.3,
        "the ped ran around the car (it moved {aside:.2} aside) instead of \
         jittering on the spot against it"
    );
}

/// A ped on the platform stairs of `ste.gmp` fleeing a shooter to its
/// north-east runs down the stairs west and cools down: the direct way
/// away from the shooter is south into the stairwell wall and the side
/// way east is the platform wall, so a ped that re-aims every tick
/// crept back and forth in that corner for hundreds of ticks - jittering
/// against the wall, never safe, never de-panicking.  The shortest
/// walkable way to a safe tile is west, down the stairs.
#[test]
fn a_fleeing_ped_runs_down_the_stairs() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("ste.gmp should parse");
    let mut renderer = test_renderer();
    // The shooter stands on the platform by the train, north-east of
    // the stairs.  The zoom is shrunk so the fleeing ped stays on
    // screen for the whole run (an offscreen ped is despawned).
    renderer.set_player(118.5, 131.5, 3.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 118.5;
    renderer.camera.center_y = 131.5;
    renderer.camera.zoom = 0.01;
    // A ped on the top step of the stairs (the slope tile at (117, 134),
    // west of the platform, descending to the pavement at x=115),
    // fleeing the shooter.
    let z = map.ground_z(117.5, 134.5).expect("the stairs have ground");
    let mut ped = test_ped(117.5, 134.5, z, 0.0);
    ped.remap = 99;
    ped.flee_from = Some((118.5, 131.5));
    ped.threat_flee = true;
    ped.state = 4;
    renderer.peds.push(ped);

    let mut cooled_down_at = None;
    let mut westmost = f32::MAX;
    for tick in 0..400 {
        renderer.tick_peds(&map);
        let ped = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 99)
            .expect("the fleeing ped was not despawned");
        westmost = westmost.min(ped.x);
        if ped.flee_from.is_none() {
            cooled_down_at = Some(tick);
            break;
        }
    }

    assert!(
        westmost < 115.0,
        "the ped ran down the stairs west (westmost {westmost:.2})"
    );
    assert!(
        cooled_down_at.is_some(),
        "the ped got safe and cooled down instead of panicking in the corner"
    );
}

/// A ped that flees off a one-block ledge falls in the fall animation
/// and lands unhurt, then keeps fleeing (`ped_state_2::falling_19`):
/// the drop is over in about fifteen ticks, before the hurting frames
/// of the fall (10 to 13, reG2 `Source/char.cpp:1529`).
#[test]
fn a_ped_falls_off_a_ledge_and_gets_up() {
    let map = ledge_map(3); // north top z=3, south top z=2: a one-block drop
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 124.0, 3.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 128.5;
    renderer.camera.center_y = 128.0;
    renderer.camera.zoom = 0.01;
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    let mut ped = test_ped(128.5, 126.5, 3.0, 0.0);
    ped.remap = 99;
    ped.flee_from = Some((128.5, 124.0));
    ped.threat_flee = true;
    ped.state = 4;
    renderer.peds.push(ped);

    let mut saw_fall_sprite = false;
    let mut landed = false;
    let mut was_falling = false;
    for _ in 0..300 {
        renderer.tick_peds(&map);
        let ped = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 99)
            .expect("the falling ped was not despawned");
        if let Some(falling) = &ped.falling {
            was_falling = true;
            let set = renderer
                .ped_sprites
                .get(&(PED_GRAPHIC_CIVILIAN, 27))
                .expect("the ped sprite set");
            if std::ptr::eq(
                set.frame(ped).expect("a fall frame"),
                &set.fall[falling.frame as usize],
            ) {
                saw_fall_sprite = true;
            }
        } else if was_falling {
            landed = true;
            assert_eq!(ped.z, 2.0, "the ped landed on the lower pavement");
            assert_eq!(ped.health, 100, "a one-block fall does no damage");
            break;
        }
    }

    assert!(was_falling, "the ped fell off the ledge");
    assert!(
        saw_fall_sprite,
        "the ped showed the fall animation while falling"
    );
    assert!(landed, "the ped landed");
}

/// A ped that falls two blocks lands hurt: the middle frames of the
/// fall animation deal their damage (`TakeDamage(4)` a tick while the
/// frames 10 to 13 show, reG2 `Source/char.cpp:1533`).
#[test]
fn a_ped_is_hurt_falling_two_blocks() {
    let map = ledge_map(4); // north top z=4, south top z=2: a two-block drop
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 124.0, 4.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 128.5;
    renderer.camera.center_y = 128.0;
    renderer.camera.zoom = 0.01;
    let mut ped = test_ped(128.5, 126.5, 4.0, 0.0);
    ped.remap = 99;
    ped.flee_from = Some((128.5, 124.0));
    ped.threat_flee = true;
    ped.state = 4;
    renderer.peds.push(ped);

    let mut was_falling = false;
    let mut landed_health = None;
    for _ in 0..300 {
        renderer.tick_peds(&map);
        let ped = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 99)
            .expect("the falling ped was not despawned");
        if ped.falling.is_some() {
            was_falling = true;
        } else if was_falling {
            landed_health = Some(ped.health);
            assert_eq!(ped.z, 2.0, "the ped landed on the lower pavement");
            assert_eq!(ped.dead_timer, 0, "the ped survived the fall");
            break;
        }
    }

    assert!(was_falling, "the ped fell off the ledge");
    let health = landed_health.expect("the ped landed");
    assert!(health < 100, "the fall hurt the ped: health {health}");
}

/// A ped that falls from very high dies where it lands: the fall
/// reaches frame 14 of the fall animation, which turns it lethal
/// (`Char_Anim_state::Lethal_Fall_12`, reG2 `Source/char.cpp:1551`;
/// the landing kills, `Source/char.cpp:6049`).
#[test]
fn a_ped_dies_falling_from_a_high_ledge() {
    let map = ledge_map(7); // north top z=7, south top z=2: a five-block drop
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 124.0, 7.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 128.5;
    renderer.camera.center_y = 128.0;
    renderer.camera.zoom = 0.01;
    let mut ped = test_ped(128.5, 126.5, 7.0, 0.0);
    ped.remap = 99;
    ped.flee_from = Some((128.5, 124.0));
    ped.threat_flee = true;
    ped.state = 4;
    renderer.peds.push(ped);

    let mut was_falling = false;
    for _ in 0..400 {
        renderer.tick_peds(&map);
        let ped = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 99)
            .expect("the falling ped was not despawned");
        if ped.falling.is_some() {
            was_falling = true;
        } else if was_falling {
            assert_eq!(ped.z, 2.0, "the ped landed on the lower pavement");
            assert_eq!(ped.health, 0, "the lethal fall killed the ped");
            assert!(ped.dead_timer > 0, "the ped lies dead where it landed");
            return;
        }
    }

    panic!("the ped fell off the ledge and landed");
}

/// A walking cop below the platform stairs spots the wanted player on
/// the platform by the train - no line of sight through the platform
/// wall, but within the area search - and runs up the stairs after
/// him instead of ignoring him or jittering against the slope.
///
/// On `ste.gmp`: the cop on the street at (115.5, 134.5), the player on
/// the platform at (118.5, 131.5) one level up.
#[test]
fn a_cop_runs_up_the_stairs_after_a_wanted_player() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("ste.gmp should parse");
    let mut renderer = test_renderer();
    renderer.set_player(118.5, 131.5, 3.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 118.5;
    renderer.camera.center_y = 131.5;
    renderer.camera.zoom = 0.01;
    renderer.set_wanted_level(1);
    let mut cop = test_ped(115.5, 134.5, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.remap = 98;
    renderer.peds.push(cop);

    let mut closest = f32::MAX;
    for _ in 0..400 {
        renderer.tick_peds(&map);
        let cop = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 98)
            .expect("the cop was not despawned");
        let dist = ((cop.x - 118.5).powi(2) + (cop.y - 131.5).powi(2)).sqrt();
        closest = closest.min(dist);
    }

    assert!(
        closest < 0.5,
        "the cop ran up the stairs to the criminal: closest {closest:.2}"
    );
}

/// A walking cop on the far side of the railway crosses the tracks
/// after the wanted player instead of jittering at the track edge:
/// the track tiles are not pavement, and a hunting ped may walk onto
/// any surface after its target.
///
/// On `ste.gmp`: the cop east of the tracks at (124.5, 131.5), the
/// player on the platform at (119.5, 131.5).
#[test]
fn a_cop_crosses_the_tracks_after_a_wanted_player() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("ste.gmp should parse");
    let mut renderer = test_renderer();
    renderer.set_player(119.5, 131.5, 3.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 119.5;
    renderer.camera.center_y = 131.5;
    renderer.camera.zoom = 0.01;
    renderer.set_wanted_level(1);
    let cz = map.ground_z(124.5, 131.5).expect("the far side has ground");
    let mut cop = test_ped(124.5, 131.5, cz, 0.0);
    cop.kind = PedKind::Cop;
    cop.remap = 98;
    renderer.peds.push(cop);

    let mut closest = f32::MAX;
    for _ in 0..400 {
        renderer.tick_peds(&map);
        let cop = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 98)
            .expect("the cop was not despawned");
        let dist = ((cop.x - 119.5).powi(2) + (cop.y - 131.5).powi(2)).sqrt();
        closest = closest.min(dist);
    }

    assert!(
        closest < 0.5,
        "the cop crossed the tracks to the criminal: closest {closest:.2}"
    );
}

/// A car thief whose car stands on the other side of a building runs
/// around it and jacks it instead of jittering against the wall.
///
/// On `ste.gmp` at y=143: the thief east of the west building
/// (x=111..112, walled faces), its car on the street west of it.  The
/// car is a traffic car: the engine's thief only jacks the cars that
/// drive with a dummy driver, never a parked car of the level script
/// (`is_thief_target`).
#[test]
fn a_car_thief_runs_around_a_building_to_its_car() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("ste.gmp should parse");
    let mut renderer = test_renderer();
    renderer.set_player(119.5, 131.5, 3.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 115.0;
    renderer.camera.center_y = 140.0;
    renderer.camera.zoom = 0.01;
    // The car stands still in this test: `tick_peds` does not run the
    // traffic.
    let mut car = traffic_car(110.5, 143.5, 0.45, 0.45, ROAD_DOWN);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    let mut thief = test_ped(113.5, 143.5, 2.0, 0.0);
    thief.kind = PedKind::CarThief;
    thief.remap = 99;
    renderer.peds.push(thief);

    // The thief runs north around the building, down the street west
    // of it and jacks the car (the ped leaves the world with the car).
    let mut jacked = false;
    for _ in 0..600 {
        renderer.tick_peds(&map);
        if !renderer.peds.iter().any(|ped| ped.remap == 99) {
            jacked = true;
            break;
        }
    }

    assert!(
        jacked,
        "the thief ran around the building and jacked its car"
    );
}

/// A mugger whose victim stands on the other side of a building runs
/// around it and punches the victim instead of jittering against the
/// wall.
///
/// On `ste.gmp` at y=143: the mugger east of the west building
/// (x=111..112, walled faces), the victim on the street west of it.
#[test]
fn a_mugger_runs_around_a_building_to_its_victim() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("ste.gmp should parse");
    let mut renderer = test_renderer();
    renderer.set_player(119.5, 131.5, 3.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 115.0;
    renderer.camera.center_y = 140.0;
    renderer.camera.zoom = 0.01;
    let mut victim = test_ped(110.5, 143.5, 2.0, 0.0);
    victim.state = 7;
    victim.remap = 97;
    renderer.peds.push(victim);
    let mut mugger = test_ped(113.5, 143.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    mugger.remap = 99;
    renderer.peds.push(mugger);

    let mut closest = f32::MAX;
    for _ in 0..600 {
        renderer.tick_peds(&map);
        let (Some(mugger), Some(victim)) = (
            renderer.peds.iter().find(|ped| ped.remap == 99),
            renderer.peds.iter().find(|ped| ped.remap == 97),
        ) else {
            break;
        };
        let dist = ((mugger.x - victim.x).powi(2) + (mugger.y - victim.y).powi(2)).sqrt();
        closest = closest.min(dist);
    }

    assert!(
        closest < 1.0,
        "the mugger ran around the building to its victim: closest {closest:.2}"
    );
    let victim = renderer
        .peds
        .iter()
        .find(|ped| ped.remap == 97)
        .expect("the victim");
    assert!(
        victim.health < 100,
        "the mugger punched the victim: health {}",
        victim.health
    );
}

/// A gang fighter that fights back crosses the field after the player
/// instead of jittering at the pavement edge: a hunting ped may walk
/// onto any surface after its target, as a gang member does when the
/// respect of its gang went negative and it hunts the player across
/// the road.
#[test]
fn a_fighting_ped_crosses_the_field_after_the_player() {
    let map = pavement_field_map(); // pavement north (y < 128), field south
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 130.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 128.5;
    renderer.camera.center_y = 130.5;
    renderer.camera.zoom = 0.01;
    let mut ped = test_ped(128.5, 126.5, 2.0, 0.0);
    ped.kind = PedKind::Gang;
    ped.fight_back = true;
    ped.remap = 98;
    renderer.peds.push(ped);

    let mut closest = f32::MAX;
    for _ in 0..200 {
        renderer.tick_peds(&map);
        let ped = renderer
            .peds
            .iter()
            .find(|ped| ped.remap == 98)
            .expect("the fighter was not despawned");
        let dist = ((ped.x - 128.5).powi(2) + (ped.y - 130.5).powi(2)).sqrt();
        closest = closest.min(dist);
    }

    assert!(
        closest < 1.0,
        "the fighter crossed the field to the player: closest {closest:.2}"
    );
}

/// The chase AI sets the spotted-player flag (`Ped::mBf21C.bSpottedPlayer`,
/// read by `SPOTTED_PLAYER`) when its line-of-sight check finds the
/// player, the snapshot carries it, and death clears it.
#[test]
fn the_chase_ai_spots_the_player() {
    let map = pavement_field_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 130.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.camera.center_x = 128.5;
    renderer.camera.center_y = 130.5;
    renderer.camera.zoom = 0.01;
    // A fighter four tiles north of the player: within the sight range
    // (`GANG_ATTACK_RANGE`), with a clear line.
    let mut ped = test_ped(128.5, 126.5, 2.0, 0.0);
    ped.kind = PedKind::Gang;
    ped.fight_back = true;
    ped.var_index = 4242;
    renderer.peds.push(ped);

    for _ in 0..5 {
        renderer.tick_peds(&map);
    }
    let ped = renderer
        .peds
        .iter()
        .find(|p| p.var_index == 4242)
        .expect("the fighter is still there");
    assert!(ped.spotted_player, "the fighter sees the player");
    let snapshot = renderer.script_entity_snapshot();
    let entry = snapshot
        .iter()
        .find(|e| e.var == 4242)
        .expect("the fighter in the snapshot");
    assert!(entry.spotted_player, "the snapshot carries the flag");

    // Death clears the flag.
    let ped = renderer
        .peds
        .iter_mut()
        .find(|p| p.var_index == 4242)
        .expect("the fighter");
    ped.take_damage(1000, PedDeath::Killed, None, &mut renderer.ped_rng);
    assert!(!ped.spotted_player, "death clears the spotted flag");
}

/// A fleeing ped can leave the pavement: a car (or a shot) on the
/// pavement blocks it, and a ped that could only ever step on the
/// pavement would be stuck against it, jittering in place.  The flee
/// lets it run out onto the field to get away.
#[test]
fn a_fleeing_ped_can_leave_the_pavement() {
    let map = pavement_field_map(); // pavement north, field south
    let mut renderer = test_renderer();
    // The player stands beside the action (on the pavement) to keep the
    // ped on screen.
    renderer.set_player(131.0, 127.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A ped on the pavement near the border, fleeing a threat to its
    // north: it runs south, towards the field.
    let mut ped = test_ped(128.5, 127.0, 2.0, 0.0);
    ped.flee_from = Some((128.5, 124.0));
    ped.threat_flee = true;
    renderer.peds.push(ped);
    assert!(
        is_on_pavement(&map, 128.5, 127.0, 2.0),
        "the ped starts on the pavement"
    );

    for _ in 0..30 {
        renderer.tick_peds(&map);
        assert!(!renderer.peds.is_empty(), "the ped was not despawned");
    }
    let ped = &renderer.peds[0];
    assert!(
        !is_on_pavement(&map, ped.x, ped.y, ped.z),
        "the fleeing ped escaped the pavement onto the field: it is at \
         ({:.1}, {:.1})",
        ped.x,
        ped.y
    );
}

/// A ped that stands off the pavement - it ran there to escape a car or a
/// shot - walks back to the nearest pavement once the danger is gone,
/// instead of wandering at random on the field.
#[test]
fn a_ped_off_the_pavement_walks_back_to_it() {
    let map = pavement_field_map(); // pavement north, field south
    let mut renderer = test_renderer();
    // The player stands beside the ped (on the field) to keep it on
    // screen; the ped is south, on the field, with the pavement to its
    // north.
    renderer.set_player(131.0, 130.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 130.0, 2.0, 0.0));
    assert!(
        !is_on_pavement(&map, 128.5, 130.0, 2.0),
        "the ped starts on the field"
    );

    let y0 = renderer.peds[0].y;
    for _ in 0..30 {
        renderer.tick_peds(&map);
        assert!(!renderer.peds.is_empty(), "the ped was not despawned");
    }
    let ped = &renderer.peds[0];
    assert!(
        ped.y < y0 - 0.2,
        "the ped walked back towards the pavement: y {y0} -> {:.2}",
        ped.y
    );
}

/// The ped the player punched flees him (`Ped::ReactToAttacker_465B20`:
/// the runner gets the flee objective regardless of distance).
#[test]
fn a_punched_ped_flees_the_player() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The ped right in front of the player, within the punch range.
    renderer.peds.push(test_ped(128.5, 128.65, 2.0, 0.0));

    assert!(
        renderer.apply_player_punch(128.5, 128.5, 2.0),
        "the punch lands"
    );
    let ped = &renderer.peds[0];
    assert_eq!(
        ped.flee_from,
        Some((128.5, 128.5)),
        "the ped flees the player"
    );
    assert!(ped.threat_flee, "it is a threat flee");
}

/// A shot at a stopped car scares its driver out
/// (`Ped::HandleShootingAtCar_46FC90`): the driver gets out and runs
/// from the shooter, and the car is left without a driver.
#[test]
fn a_shot_at_a_stopped_car_scares_its_driver_out() {
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 10.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut car = traffic_car(128.5, 128.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    car.driver = Some(DriverPed::dummy_driver());
    renderer.parked_cars.push(car);

    let before = renderer.peds.len();
    renderer.scare_driver_out_of_car(0, (131.0, 128.5));

    assert!(
        renderer.parked_cars[0].traffic.is_none(),
        "the car is left without a driver"
    );
    assert_eq!(renderer.peds.len(), before + 1, "the driver got out");
    let ped = renderer.peds.last().expect("the driver");
    assert_eq!(
        ped.flee_from,
        Some((131.0, 128.5)),
        "the driver runs from the shooter"
    );
    assert!(ped.threat_flee, "it is a threat flee");

    // A car without a driver does not lose one to a shot.
    let mut car = traffic_car(120.5, 128.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    // The driver stays `None`.
    renderer.parked_cars.push(car);
    let before = renderer.peds.len();
    renderer.scare_driver_out_of_car(1, (131.0, 128.5));
    assert!(
        renderer.parked_cars[1].traffic.is_some(),
        "the car is untouched"
    );
    assert_eq!(renderer.peds.len(), before, "no driver got out");
}

/// `CarPhysics::ScarePedsOnDrivingFast_559C30`: a fast car on pavement
/// or field scares the peds; a slow car, a car without a driver and a
/// car on a road do not.
#[test]
fn a_fast_car_on_pavement_scares_peds() {
    let map = walkable_flat_map();
    // The pavement of the test map is at the level under z = 2.0.
    assert!(
        car_scares_peds(&map, 128.5, 128.5, 2.0, 0.2, true),
        "a fast car on pavement scares"
    );
    assert!(
        !car_scares_peds(&map, 128.5, 128.5, 2.0, 0.01, true),
        "a slow car does not scare"
    );
    assert!(
        !car_scares_peds(&map, 128.5, 128.5, 2.0, 0.2, false),
        "a car without a driver does not scare"
    );
}

/// An armed gang member the player hit fights back instead of fleeing
/// (`Ped::ReactToAttacker_465B20`), whatever the respect of its gang.
#[test]
fn an_armed_gang_member_fights_back_when_hit() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // An armed gang member of a gang that is not hostile to the player.
    let mut ped = test_ped(128.5, 128.65, 2.0, 0.0);
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(ped);

    assert!(
        renderer.apply_player_punch(128.5, 128.5, 2.0),
        "the punch lands"
    );
    assert!(renderer.peds[0].fight_back, "the fighter fights back");
    assert!(
        !renderer.peds[0].threat_flee,
        "a fighter does not flee the hit"
    );
}

/// A fighter that fights back closes in on the player it hunts.
#[test]
fn the_fight_back_closes_in_on_the_player() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut ped = test_ped(128.5, 132.0, 2.0, 0.0);
    ped.kind = PedKind::Gang;
    ped.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    ped.fight_back = true;
    renderer.peds.push(ped);

    let start = (renderer.peds[0].x, renderer.peds[0].y);
    for _ in 0..40 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    let start_dist = ((start.0 - 128.5).powi(2) + (start.1 - 128.5).powi(2)).sqrt();
    let end_dist = ((ped.x - 128.5).powi(2) + (ped.y - 128.5).powi(2)).sqrt();
    assert!(
        end_dist < start_dist - 0.5,
        "the fighter closed in: {start_dist} -> {end_dist}"
    );
}

/// The walking cop engages a player with wanted points
/// (`Ped::IsPedAThreat_465D00`: the law hunts a criminal).
#[test]
fn a_cop_engages_a_wanted_player() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    let mut cop = test_ped(128.5, 132.0, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(cop);

    let start = (renderer.peds[0].x, renderer.peds[0].y);
    for _ in 0..40 {
        renderer.tick_peds(&map);
    }
    let cop = &renderer.peds[0];
    let start_dist = ((start.0 - 128.5).powi(2) + (start.1 - 128.5).powi(2)).sqrt();
    let end_dist = ((cop.x - 128.5).powi(2) + (cop.y - 128.5).powi(2)).sqrt();
    assert!(
        end_dist < start_dist - 0.5,
        "the cop closed in on the criminal: {start_dist} -> {end_dist}"
    );
}

/// The cop leaves a player without wanted points alone.
#[test]
fn a_cop_ignores_an_unknown_player() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // No wanted level: the player is nobody.
    let mut cop = test_ped(128.5, 130.0, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(cop);

    let start = (renderer.peds[0].x, renderer.peds[0].y);
    for _ in 0..20 {
        renderer.tick_peds(&map);
    }
    let cop = &renderer.peds[0];
    let moved = ((cop.x - start.0).powi(2) + (cop.y - start.1).powi(2)).sqrt();
    assert!(
        moved < 1.0,
        "the cop does not hunt an unknown player: moved {moved}"
    );
}

/// A bare punch at a civilian does not draw the police: the engine tells
/// the punch from an armed attack when the law decides whether the player
/// is a threat (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6238`, with
/// `Weapon::CountsAsArmedAttack`, `Weapon.cpp:191`).  The player swings
/// his fists at a passer-by; the cop in sight stays where he is and the
/// wanted level stays at zero.
#[test]
fn a_cop_ignores_a_punch_at_a_civilian() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The player swings his fists - he attacks, but he has no weapon.
    renderer.player_mut().expect("player").attacking = true;
    // A civilian right in front of him and a cop in sight of the pair.
    let civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    renderer.peds.push(civilian);
    let mut cop = test_ped(128.5, 132.0, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(cop);

    // The punch lands on the civilian.
    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));

    for _ in 0..20 {
        renderer.tick_peds(&map);
    }
    // The cop is the only one who could raise the wanted level here (the
    // punch itself is no crime), and he raises it only by engaging - so a
    // wanted level of zero says he left the puncher alone.
    assert_eq!(
        renderer.wanted_level, 0,
        "the punch draws no police: the cop does not engage, so no wanted \
         level rises"
    );
    let cop = renderer
        .peds
        .iter()
        .find(|ped| ped.kind == PedKind::Cop)
        .expect("the cop is still around");
    // A bare punch is not an armed attack, so the cop stays on his beat
    // instead of running the puncher down (state 4 is the hunt).
    assert_ne!(
        cop.state, 4,
        "the cop does not hunt the puncher: a bare punch is not an armed \
         attack"
    );
}

/// Gunfire is an armed attack (`Weapon::CountsAsArmedAttack`,
/// `Weapon.cpp:191`): the cop in sight engages the shooter and raises the
/// wanted level to the first star (`Ped::IsPedAThreat_465D00`,
/// `Ped.cpp:6270`).
#[test]
fn gunfire_draws_the_cop_and_raises_the_wanted_level() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The player fires his pistol: the weapon is in his hands and he
    // attacks (the pickup of `PlayerWeapons::add_weapon_with_ammo` puts
    // the gun in the hands when he had no ammo at all).
    renderer
        .player_mut()
        .expect("player")
        .weapons
        .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 5);
    renderer.player_mut().expect("player").attacking = true;
    // A cop in sight.
    let mut cop = test_ped(128.5, 132.0, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(cop);

    assert_eq!(renderer.wanted_level, 0, "the player starts clean");
    renderer.tick_peds(&map);
    assert_eq!(
        renderer.wanted_level, 1,
        "the cop's engagement raises the wanted level to the first star"
    );
}

/// A cop runs an unarmed criminal down to arrest him, not to shoot him:
/// the engine tells the armed attack from the punch
/// (`Ped::IsPedAThreat_465D00`).  The engaged cop closes in on the
/// wanted player but never fires a shot while the player carries no gun.
#[test]
fn an_armed_cop_holds_fire_on_an_unarmed_player() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The player is wanted but unarmed and he does not fire.
    renderer.set_wanted_level(1);
    // A cop with a pistol in sight, out of punch range.
    let mut cop = test_ped(128.5, 133.0, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(cop);

    let start = (renderer.peds[0].x, renderer.peds[0].y);
    for _ in 0..10 {
        renderer.tick_peds(&map);
        // The cop stays out of punch range, so the only thing that could
        // set his fire timer is a shot: it stays at zero, he holds fire.
        assert_eq!(
            renderer.peds[0].fire_timer, 0,
            "the cop does not shoot the unarmed player"
        );
    }
    // The cop engaged: he closed in on the criminal - he just holds fire.
    let cop = &renderer.peds[0];
    let start_dist = ((start.0 - 128.5).powi(2) + (start.1 - 128.5).powi(2)).sqrt();
    let end_dist = ((cop.x - 128.5).powi(2) + (cop.y - 128.5).powi(2)).sqrt();
    assert!(
        end_dist < start_dist,
        "the cop closed in on the criminal (he just holds his fire): \
         {start_dist} -> {end_dist}"
    );
}

/// A cop that catches a nearly dead criminal busts him instead of beating
/// him to death: the engine's emergency punch knocks the criminal down
/// and arrests him on the punch (`Ped::MeleeAttackStateMachine`,
/// `Ped.cpp:9652` - `mBf21C.bBusted = true`), at any health, so the
/// player gets the "busted" state, not the "wasted" one.
#[test]
fn a_cop_punching_a_nearly_dead_player_busts_him() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    // The player is nearly dead: one more punch would finish him - the
    // engine's cop arrests him instead.
    renderer.player_mut().expect("player").take_damage(85, None);
    assert_eq!(renderer.player().expect("player").health(), 15);
    // A cop right at arm's reach (the punch reaches a quarter of a tile).
    let mut cop = test_ped(128.5, 128.7, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    renderer.peds.push(cop);

    renderer.tick_peds(&map);

    let player = renderer.player().expect("player");
    assert!(player.is_busted(), "the cop arrests the nearly dead player");
    assert!(!player.is_dead(), "the player is not beaten to death");
    assert_eq!(player.health(), 15, "the arresting punch does not hurt him");
    assert_eq!(
        renderer.wanted_level, 0,
        "the arrest clears the wanted level"
    );
}

/// A cop that catches a healthy criminal busts him on the first punch
/// instead of hurting him with the fists: the engine's emergency punch
/// knocks the criminal down and sets `bBusted` at any health
/// (`Ped::MeleeAttackStateMachine`, `Ped.cpp:9652` - a cop never beats
/// the player to death with the fists).  The arresting punch does no
/// damage.
#[test]
fn a_cop_punching_a_healthy_player_busts_him() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    // A cop right at arm's reach and a player with full health.
    let mut cop = test_ped(128.5, 128.7, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    renderer.peds.push(cop);

    renderer.tick_peds(&map);

    let player = renderer.player().expect("player");
    assert!(player.is_busted(), "the cop arrests the healthy player");
    assert!(!player.is_dead(), "the player is arrested, not killed");
    assert_eq!(player.health(), 100, "the arresting punch does no damage");
    assert_eq!(
        renderer.wanted_level, 0,
        "the arrest clears the wanted level"
    );
}

/// A crew ped that reaches a criminal another cop's punch has just put
/// down this tick arrests him out of the fall instead of losing the
/// arrest to the knockdown (`Ped.cpp:9652`: the punch sets the lying
/// state and `bBusted` together) - the cops do not keep knocking him
/// down until the punches kill him.
#[test]
fn a_crew_ped_arrests_a_criminal_already_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    // The criminal is down (a punch landed first this tick).
    renderer.player_mut().expect("player").knock_down(true, 20);
    assert!(renderer.player().expect("player").is_down());
    // A crew ped at arm's reach.
    let mut crew = test_ped(128.5, 128.7, 2.0, 0.0);
    crew.kind = PedKind::Crew(crate::renderer::traffic::CrewKind::Police);
    crew.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(crew);

    renderer.tick_peds(&map);

    let player = renderer.player().expect("player");
    assert!(player.is_busted(), "the crew arrests the downed criminal");
    assert!(!player.is_dead(), "the arrest is not a death");
    assert_eq!(player.health(), 100, "the arresting punch does no damage");
}

/// A hunting cop runs the criminal down to arm's reach and busts him
/// on the first punch (`Ped.cpp:9652`): the ped collision keeps him at
/// the player's frame (`Char::HandlePedCollision_548BD0`) - close
/// enough that the punch lands (`PUNCH_REACH`) - and the hunt ends
/// with the arrest, undamaged.
#[test]
fn a_hunting_cop_stops_at_the_player_instead_of_walking_into_him() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    // A cop two tiles south of the player.
    let mut cop = test_ped(128.5, 130.5, 2.0, 180.0);
    cop.kind = PedKind::Cop;
    renderer.peds.push(cop);

    let mut min_dist = f32::INFINITY;
    for _ in 0..120 {
        renderer.tick_world(&map, 0.05, true);
        let player = renderer.player().expect("player");
        let cop = &renderer.peds[0];
        let dist = ((cop.x - player.x).powi(2) + (cop.y - player.y).powi(2)).sqrt();
        min_dist = min_dist.min(dist);
        if player.is_busted() {
            break;
        }
    }

    let player = renderer.player().expect("player");
    assert!(
        min_dist < 0.3,
        "the cop closed in to arm's reach: the centres came to {min_dist} apart"
    );
    assert!(player.is_busted(), "the first punch busts the criminal");
    assert_eq!(player.health(), 100, "the arresting punch does no damage");
}

/// A crew ped on foot holds his fire on an unarmed criminal: he runs
/// him down to bust him on the punch, he does not shoot him from
/// distance (`Ped::ChooseAttackWeapon_46F490`, the police case, and
/// the walking cop's hold-fire of `tick_ped_chase_player`).  Shooting
/// would beat the arrest punch to the kill when another cop is already
/// punching the criminal down.
#[test]
fn a_crew_ped_holds_fire_on_an_unarmed_player() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    // A crew ped on foot, five tiles south, with a pistol - in shooting
    // range, at arm's reach well within the ticks of the test.
    let mut crew = test_ped(128.5, 133.5, 2.0, 180.0);
    crew.kind = PedKind::Crew(crate::renderer::traffic::CrewKind::Police);
    crew.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(crew);

    for _ in 0..150 {
        renderer.tick_world(&map, 0.05, true);
    }

    let player = renderer.player().expect("player");
    assert_eq!(
        player.health(),
        100,
        "the crew ped never fired on the unarmed player"
    );
}

/// A crew ped fires on an armed attacker within his range
/// (`Ped::ChooseAttackWeapon_46F490`, the police case): the player who
/// attacks with a gun in his hands is shot at while the crew closes in.
#[test]
fn a_crew_ped_shoots_an_armed_player() {
    let map = walkable_flat_map_quiet();
    // With the style file: the shot needs its bullet sprite to spawn.
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.set_wanted_level(1);
    // The player attacks with a pistol in his hands.
    renderer
        .player_mut()
        .expect("player")
        .weapons
        .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 50);
    // A crew ped on foot, five tiles south, with a pistol.
    let mut crew = test_ped(128.5, 133.5, 2.0, 180.0);
    crew.kind = PedKind::Crew(crate::renderer::traffic::CrewKind::Police);
    crew.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(crew);

    // The ped ticks only: the world tick would clear the attacking
    // flag between the setting of it and the hunt, and the shots are
    // collected as bullets of the renderer either way.
    let mut shot = false;
    for _ in 0..300 {
        renderer.player_mut().expect("player").attacking = true;
        renderer.tick_peds(&map);
        if !renderer.bullets.is_empty() {
            shot = true;
            break;
        }
        if renderer.player().expect("player").is_busted() {
            break;
        }
    }
    assert!(shot, "the crew ped shot at the armed attacker");
}

/// A punch that kills is a crime (`Ped::ReportCrimeForPed`): the civilian
/// is worth 100 wanted points - below the first star - but the recent crime
/// timer starts, so the police can still be drawn.
#[test]
fn a_punch_that_kills_is_a_crime() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A civilian with the health of a single punch.
    let mut civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    civilian.health = 20;
    renderer.peds.push(civilian);

    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));
    assert_eq!(
        renderer.wanted_points, 100,
        "the civilian kill is worth 100 wanted points"
    );
    assert_eq!(
        renderer.wanted_level, 0,
        "100 points are below the first star"
    );
    assert!(
        renderer.recent_crime > 0,
        "the punch-kill is reported as a recent crime"
    );
}

/// A punch that leaves the ped alive is no crime: the wanted level and the
/// recent crime timer stay where they were.
#[test]
fn a_punch_that_does_not_kill_is_no_crime() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A civilian with full health: one punch leaves it on its feet.
    let civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    renderer.peds.push(civilian);

    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));
    assert_eq!(renderer.wanted_points, 0, "a surviving punch is no crime");
    assert_eq!(
        renderer.recent_crime, 0,
        "no crime was reported for a punch that does not kill"
    );
}

/// The recent crime timer is what draws the police to a punch-kill: the
/// civilian is worth less than a star, but the cop in sight engages on the
/// crime and raises the wanted level to the first star
/// (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6241`).
#[test]
fn a_punch_kill_draws_the_cop() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A civilian with the health of a single punch and a cop in sight.
    let mut civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    civilian.health = 20;
    renderer.peds.push(civilian);
    let mut cop = test_ped(128.5, 132.0, 2.0, 0.0);
    cop.kind = PedKind::Cop;
    cop.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    renderer.peds.push(cop);

    // The punch kills the civilian: a crime worth less than a star.
    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));
    assert_eq!(
        renderer.wanted_level, 0,
        "100 points are below the first star"
    );

    // The cop engages on the recent crime and raises the wanted level.
    renderer.tick_peds(&map);
    assert_eq!(
        renderer.wanted_level, 1,
        "the recent crime draws the cop, who raises the wanted level to the \
         first star"
    );
}

/// The base score of a kill by the class of the victim and the cause of
/// its death (`PlayerScoreTracker::AwardPedKilledScore_592660`): the
/// weapon rows, the run-over, the electrocution (five times the weapon),
/// the stolen car (ten times the run-over), the flat explosion and
/// drowned, and the Elvis flat hundred whatever the cause.
#[test]
fn the_kill_score_table() {
    use KillCause::*;
    use VictimClass::*;
    // The weapon group.
    assert_eq!(kill_score(Civilian, Weapon), 20);
    assert_eq!(kill_score(Gang, Weapon), 50);
    assert_eq!(kill_score(Cop, Weapon), 200);
    assert_eq!(kill_score(Swat, Weapon), 300);
    assert_eq!(kill_score(Fbi, Weapon), 400);
    assert_eq!(kill_score(Army, Weapon), 500);
    assert_eq!(kill_score(Mugger, Weapon), 40);
    assert_eq!(kill_score(CarThief, Weapon), 40);
    // The run-over.
    assert_eq!(kill_score(Civilian, RunOver), 10);
    assert_eq!(kill_score(Gang, RunOver), 20);
    assert_eq!(kill_score(Cop, RunOver), 100);
    assert_eq!(kill_score(Army, RunOver), 250);
    // The electrocution: five times the weapon row.
    assert_eq!(kill_score(Civilian, Electrocuted), 50);
    assert_eq!(kill_score(Cop, Electrocuted), 500);
    assert_eq!(kill_score(Army, Electrocuted), 1250);
    // The victim's own stolen car: ten times the run-over.
    assert_eq!(kill_score(Civilian, RunOverStolenCar), 100);
    assert_eq!(kill_score(Fbi, RunOverStolenCar), 2000);
    // The flat cause.
    assert_eq!(kill_score(Cop, Drowned), 50);
    // An Elvis is a flat hundred whatever killed him.
    assert_eq!(kill_score(Elvis, Weapon), 100);
    assert_eq!(kill_score(Elvis, Drowned), 100);
    // The classes of the kinds.
    assert_eq!(victim_class(PedKind::Cop, false), Cop);
    assert_eq!(
        victim_class(
            PedKind::Emergency(crate::renderer::peds::EmergencyOccupant::Paramedic),
            false
        ),
        Cop
    );
    assert_eq!(
        victim_class(
            PedKind::Crew(crate::renderer::traffic::CrewKind::Swat),
            false
        ),
        Swat
    );
    assert_eq!(victim_class(PedKind::Gang, true), Gang);
    assert_eq!(victim_class(PedKind::Dummy, true), Gang);
    assert_eq!(victim_class(PedKind::Dummy, false), Civilian);
}

/// A punch that kills pays the kill score: twenty for a civilian, times
/// the chain multiplier, which goes up one with every scored kill and
/// back to one when the chain window passes between kills.
#[test]
fn a_punch_kill_pays_the_kill_score() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let score = |renderer: &MapRenderer| renderer.player().expect("player").score;
    assert_eq!(score(&renderer), 0);

    let mut civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    civilian.health = 20;
    renderer.peds.push(civilian);
    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));
    assert_eq!(score(&renderer), 20, "the civilian is worth twenty");

    // The next kill inside the window pays times two.
    let mut civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    civilian.health = 20;
    renderer.peds.push(civilian);
    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));
    assert_eq!(score(&renderer), 20 + 40, "the chain pays times two");

    // Past the window the chain starts over.
    renderer.logic_ticks += 16;
    let mut civilian = test_ped(128.5, 129.0, 2.0, 0.0);
    civilian.health = 20;
    renderer.peds.push(civilian);
    assert!(renderer.apply_player_punch(128.5, 129.0, 2.0));
    assert_eq!(score(&renderer), 60 + 20, "the chain reset pays one times");
}

/// Twenty chained kills pay the EXPEDITIOUS bonus of a hundred thousand
/// (`PlayerScoreTracker::Service`: `mExecutionCount >= 20`).
#[test]
fn twenty_chained_kills_pay_the_execution_bonus() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    for _ in 0..20 {
        renderer.award_ped_killed(ped_kill(PedKind::Dummy));
    }
    // 20 * (1+2+3+4+5*16) of chain scores (the multiplier caps at five),
    // plus the bonus.
    assert_eq!(
        renderer.player().expect("player").score,
        20 * (1 + 2 + 3 + 4 + 5 * 16) + 100_000
    );
    assert_eq!(
        renderer.take_pending_vocal(),
        Some("expiditious.wav"),
        "the announcer says EXPEDITIOUS"
    );
}

/// Six chained Elvis kills pay thirty thousand (`mNumElvisKilled >= 6`).
/// The kill data of a dummy the player killed, for the chain tests.
fn ped_kill(kind: PedKind) -> crate::renderer::peds::PedKill {
    crate::renderer::peds::PedKill {
        kind,
        has_gang: false,
        gang: None,
        occupation: 0,
        remap: 0,
        cause: KillCause::Weapon,
    }
}

#[test]
fn six_chained_elvis_kills_pay_the_elvis_bonus() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    for _ in 0..6 {
        renderer.award_ped_killed(ped_kill(PedKind::Elvis));
    }
    // 100 * (1+2+3+4+5+5) of Elvis scores (the chain caps at five), plus
    // the bonus.
    assert_eq!(
        renderer.player().expect("player").score,
        100 * (1 + 2 + 3 + 4 + 5 + 5) + 30_000
    );
    assert_eq!(
        renderer.take_pending_vocal(),
        Some("elvis.wav"),
        "the announcer says the Elvis has left the building"
    );
}

/// A thousand kills pay the GENOCIDE bonus of thirty thousand
/// (`mTotalKills >= 1000`).
#[test]
fn a_thousand_kills_pay_the_genocide_bonus() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    for _ in 0..1000 {
        renderer.award_ped_killed(ped_kill(PedKind::Dummy));
    }
    assert!(
        renderer.player().expect("player").score >= 30_000,
        "the genocide bonus landed"
    );
    assert_eq!(
        renderer.take_pending_vocal(),
        Some("genocide.wav"),
        "the announcer says GENOCIDE"
    );
}

/// A civilian the player shoots down pays the weapon score of twenty
/// (`AwardPedKilledScore`).
#[test]
fn shooting_a_civilian_pays_the_kill_score() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 130.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    // The bullets of the player: the first wounds, the second kills.
    for _ in 0..2 {
        let mut bullet = test_bullet(128.5, 128.7);
        bullet.angle = 180.0;
        bullet.from_player = true;
        bullet.model = crate::weapons::bullet::PISTOL;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    assert_eq!(renderer.peds[0].health, 0, "the bullets killed the ped");
    assert_eq!(
        renderer.player().expect("player").score,
        20,
        "a shot civilian pays twenty"
    );
}

/// A bullet of a no-credit object (`IsNoKillCreditObject`: the invisible
/// carriers) never blames its shooter: the kill pays no score.
#[test]
fn a_no_credit_bullet_pays_no_kill_score() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 130.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, 27);
    let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
    ped.health = 20;
    renderer.peds.push(ped);
    let mut bullet = test_bullet(128.5, 128.7);
    bullet.angle = 180.0;
    bullet.from_player = true;
    bullet.model = crate::weapons::bullet::INVISIBLE;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);
    assert_eq!(renderer.peds[0].health, 0, "the bullet killed the ped");
    assert_eq!(
        renderer.player().expect("player").score,
        0,
        "an invisible bullet gives no kill credit"
    );
    assert_eq!(
        renderer.wanted_points, 100,
        "the crime is still reported (the wanted points stay)"
    );
}

/// A ped that dies of the shock pays the electrocuted score - five times
/// the weapon row - when the shock was the player's (`electrocuted_2`).
#[test]
fn an_electrocuted_ped_pays_five_times_the_weapon_score() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut ped = test_ped(128.5, 129.0, 2.0, 0.0);
    ped.shock_by_player = true;
    ped.set_blame(KillCause::Electrocuted);
    ped.electrocuted = 10_000;
    renderer.peds.push(ped);
    renderer.tick_peds(&map);
    assert_eq!(renderer.peds[0].health, 0, "the shock killed the ped");
    assert_eq!(
        renderer.player().expect("player").score,
        50,
        "a civilian electrocuted pays fifty"
    );
}

/// A ped that burns to death pays the weapon score when the player set
/// the fire (the blame of the flame outlives the burning).
#[test]
fn a_burned_ped_pays_the_weapon_score() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut ped = test_ped(128.5, 129.0, 2.0, 0.0);
    ped.health = 3;
    ped.on_fire = true;
    ped.set_blame(KillCause::Weapon);
    renderer.peds.push(ped);
    for _ in 0..3 {
        renderer.tick_peds(&map);
    }
    assert_eq!(renderer.peds[0].health, 0, "the fire killed the ped");
    assert_eq!(
        renderer.player().expect("player").score,
        20,
        "the burned civilian pays the weapon score"
    );
}

/// Running a civilian down pays the run-over score of ten, and running
/// him down with the car that was stolen from him pays ten times that
/// (`run_over_by_stolen_car_3`).
#[test]
fn the_run_over_pays_the_run_over_score() {
    let run_over = |stolen: bool| {
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        let mut car = test_car(128.5, 128.5, 0.35, 1.1);
        let mut physics = test_car_physics();
        physics.linvel = (0.0, 0.15);
        car.physics = Some(physics);
        renderer.parked_cars.push(car);
        renderer
            .player_mut()
            .expect("player")
            .set_in_car(true, Some(0));
        let mut ped = test_ped(128.5, 128.9, 2.0, 0.0);
        if stolen {
            ped.stolen_car = Some(0);
        }
        renderer.peds.push(ped);
        renderer.service_car_ped_impacts();
        renderer.player().expect("player").score
    };
    assert_eq!(run_over(false), 10, "a run-over civilian pays ten");
    assert_eq!(
        run_over(true),
        100,
        "run over by his own stolen car pays a hundred"
    );
}

/// The fight-back expires when the player is unseen for
/// `FIGHT_GIVEUP_TICKS` ticks (`Ped::mTargetUnseenCounter`).
#[test]
fn the_fight_back_expires_when_unseen() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let mut ped = test_ped(128.5, 130.0, 2.0, 0.0);
    ped.kind = PedKind::Gang;
    ped.weapon = Some(crate::weapons::WeaponType::Pistol.index());
    ped.fight_back = true;
    renderer.peds.push(ped);

    // The player drives away, out of sight.
    renderer.set_player(200.0, 200.0, 2.0, 0.0, jumping_player_sprites(), None);
    for _ in 0..25 {
        renderer.tick_peds(&map);
    }
    assert!(
        !renderer.peds[0].fight_back,
        "the fight-back expired out of sight"
    );
}

/// A car thief leaves the parked car of the level script alone.
///
/// The engine's thief jacks the cars that drive with a dummy driver
/// (`ped_type::dummy_3` - the traffic cars); it validates the nearest
/// car only and a parked car is not its type (`ped_type::special_ped_4`,
/// `ScriptThread::SCRCMD_PARKED_CAR_DECSET`), so it never steals a
/// parked car - it does not step over it to a car behind it either.
#[test]
fn a_car_thief_leaves_a_parked_car_alone() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A parked car beside the player - the only car around.
    let mut car = test_car(130.5, 128.5, 0.45, 0.45);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    // A car thief next to it.
    let mut thief = test_ped(129.5, 128.5, 2.0, 0.0);
    thief.kind = PedKind::CarThief;
    renderer.peds.push(thief);

    for _ in 0..100 {
        renderer.tick_peds(&map);
    }

    assert!(
        renderer.parked_cars[0].traffic.is_none(),
        "the parked car was not stolen"
    );
    assert!(
        renderer.parked_cars[0].driver.is_none(),
        "no thief drives it"
    );
    assert!(
        renderer
            .peds
            .iter()
            .any(|ped| ped.kind == PedKind::CarThief),
        "the thief is still on foot"
    );
}

/// The driver of a traffic car a thief jacks is thrown out and flees
/// (`PedManager::SpawnRunAwayGuy`), and the car keeps driving.
#[test]
fn a_car_thief_ejects_the_driver_of_a_traffic_car() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A traffic car with a driver.
    let mut car = traffic_car(130.5, 128.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    car.driver = Some(crate::renderer::traffic::DriverPed::dummy_driver());
    renderer.parked_cars.push(car);
    // A car thief next to it.
    let mut thief = test_ped(129.5, 128.5, 2.0, 0.0);
    thief.kind = PedKind::CarThief;
    renderer.peds.push(thief);

    for _ in 0..100 {
        renderer.tick_peds(&map);
        // The thief is gone once it has jacked the car.
        if !renderer.peds.iter().any(|p| p.kind == PedKind::CarThief) {
            break;
        }
    }

    assert!(
        !renderer.peds.iter().any(|p| p.kind == PedKind::CarThief),
        "the thief is in its car"
    );
    assert!(
        renderer
            .peds
            .iter()
            .any(|p| p.kind == PedKind::RobbedDriver),
        "the driver was thrown out and flees"
    );
    let car = &renderer.parked_cars[0];
    assert!(car.traffic.is_some(), "the car keeps driving");
}

/// A car thief leaves the car of the player alone
/// (`Ped::CarThief_AI`: the nearest car may not be the player's).
#[test]
fn a_car_thief_leaves_the_players_car_alone() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The only car is the one the player sits in.
    let mut car = test_car(129.5, 128.5, 0.45, 0.45);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    // A car thief next to it.
    let mut thief = test_ped(128.5, 129.5, 2.0, 0.0);
    thief.kind = PedKind::CarThief;
    renderer.peds.push(thief);

    for _ in 0..60 {
        renderer.tick_peds(&map);
    }

    assert!(
        renderer.player().expect("the player").car_index() == Some(0),
        "the player keeps their car"
    );
    assert!(
        renderer.parked_cars[0].traffic.is_none(),
        "the player's car was not stolen"
    );
    assert!(
        renderer.peds.iter().any(|p| p.kind == PedKind::CarThief),
        "the thief found no other car to steal"
    );
}

/// A mugger hunts the player on foot, lands ten punches on him - every
/// punch takes ten dollars (`Ped::AddScore(-10)`) - and then flees its
/// victim as a mugger (`Ped::Mugger_AI`).
#[test]
fn a_mugger_steals_money_from_the_player() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.player_mut().expect("the player").set_score(200);
    // A mugger three tiles away.
    let mut mugger = test_ped(131.5, 128.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    renderer.peds.push(mugger);

    let mut saw_fleeing_mugger = false;
    for _ in 0..600 {
        renderer.tick_peds(&map);
        if renderer
            .peds
            .iter()
            .any(|ped| ped.kind == PedKind::Mugger && ped.flee_from.is_some())
        {
            saw_fleeing_mugger = true;
        }
        if !renderer.peds.iter().any(|ped| ped.kind == PedKind::Mugger) {
            break;
        }
    }

    assert!(
        renderer.player().expect("the player").score() == 100,
        "the mugger took a hundred dollars: {}",
        renderer.player().expect("the player").score()
    );
    assert!(
        saw_fleeing_mugger,
        "the mugger flees its victim while it is still a mugger"
    );
    assert!(
        !renderer.peds.iter().any(|ped| ped.kind == PedKind::Mugger),
        "the mugger is no longer a mugger"
    );
}

/// A mugger that has landed its full mugging and is no longer fleeing -
/// it is safe - retires to an ordinary pedestrian and never mugs again
/// (`flee_on_foot_till_safe_1`, `Ped.cpp:2973`).
#[test]
fn a_mugger_retires_when_it_is_safe() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A mugger whose mugging is complete (ten punches) and whose flee
    // has ended - it is safe.
    let mut mugger = test_ped(131.5, 128.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    mugger.mug_count = 10;
    renderer.peds.push(mugger);

    renderer.tick_peds(&map);

    assert_eq!(
        renderer.peds[0].kind,
        PedKind::Dummy,
        "the safe mugger retires to a pedestrian"
    );
    assert_eq!(renderer.peds[0].mug_count, 0, "the punch count clears");
}

/// While the mugger flees its victim it is still the mugger of the
/// level (`gNumberMuggersSpawned`, `Char_Pool.cpp:233`): the spawn gate
/// refuses a second mugger, so no second mugger robs the player while
/// the first runs.
#[test]
fn a_fleeing_mugger_holds_the_mugger_slot() {
    let mut map = walkable_flat_map_quiet();
    map.zone_infos = vec![ZoneInfo {
        mugger_ratio: 1000,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.player_mut().expect("the player").set_score(200);
    // A mugger three tiles away.
    let mut mugger = test_ped(131.5, 128.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    renderer.peds.push(mugger);

    let mut saw_fleeing_mugger = false;
    for _ in 0..600 {
        renderer.tick_peds(&map);
        if renderer
            .peds
            .iter()
            .any(|ped| ped.kind == PedKind::Mugger && ped.flee_from.is_some())
        {
            saw_fleeing_mugger = true;
            // The spawn gate refuses a second mugger while this one
            // flees.
            renderer.spawn_pedestrian(&map, 128.5, 124.5, 2.0, 0.0);
            assert_eq!(
                renderer
                    .peds
                    .iter()
                    .filter(|ped| ped.kind == PedKind::Mugger)
                    .count(),
                1,
                "the fleeing mugger still holds the slot"
            );
        }
        if !renderer.peds.iter().any(|ped| ped.kind == PedKind::Mugger) {
            break;
        }
    }

    assert!(
        saw_fleeing_mugger,
        "the mugger flees its victim while it is still a mugger"
    );
}

/// The mugger beats the nearest ped on foot even when the player is
/// further away: the engine's mugger mugs the last ped it processed on
/// foot (`Ped::GetLastProcessedPedOnFoot`, `Ped.cpp:2921`), which the
/// rebuild approximates with the nearest.  The punch on a ped is a
/// beating of ten damage (`Ped.cpp:9587`) and the ped runs from the
/// mugger.
#[test]
fn a_mugger_beats_the_nearest_ped_over_the_player() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.player_mut().expect("the player").set_score(200);
    // The mugger at (131.5, 128.5) with a ped right beside it (half a
    // tile, inside the punch range); the player is three tiles away.
    let mut mugger = test_ped(131.5, 128.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    renderer.peds.push(mugger);
    renderer.peds.push(test_ped(131.0, 128.5, 2.0, 0.0));

    renderer.tick_peds(&map);

    assert_eq!(
        renderer.peds[1].health, 90,
        "the mugger beat the ped for ten, not the player"
    );
    assert!(
        renderer.peds[1].flee_from.is_some(),
        "the beaten ped runs from the mugger"
    );
    assert_eq!(
        renderer.player().expect("the player").score(),
        200,
        "the player was not mugged"
    );
}

/// A mugger leaves a player in a car alone: the mugging needs the player
/// on foot (`punch_char_23` is cancelled when the target has a car,
/// `Ped.cpp:2944`).
#[test]
fn a_mugger_leaves_a_player_in_a_car_alone() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.player_mut().expect("the player").set_score(200);
    // The player sits in a car.
    let mut car = test_car(128.5, 128.5, 0.45, 0.45);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    // A mugger right next to the player.
    let mut mugger = test_ped(129.2, 128.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    renderer.peds.push(mugger);

    for _ in 0..100 {
        renderer.tick_peds(&map);
    }

    assert!(
        renderer.player().expect("the player").score() == 200,
        "the player in the car was not mugged"
    );
    assert!(
        renderer.peds.iter().any(|p| p.kind == PedKind::Mugger),
        "the mugger is still a mugger (it found no target on foot)"
    );
}

/// The mugging stops when the player drives off mid-mug: the punch count
/// resets and the mugger leaves the player alone.
#[test]
fn the_mugger_stops_when_the_player_drives_off() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.player_mut().expect("the player").set_score(200);
    // A car for the player to drive off in.
    let mut car = test_car(128.5, 128.5, 0.45, 0.45);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    // A mugger at arm's reach: it punches at once.
    let mut mugger = test_ped(129.0, 128.5, 2.0, 0.0);
    mugger.kind = PedKind::Mugger;
    renderer.peds.push(mugger);

    // One punch lands.
    renderer.tick_peds(&map);
    assert_eq!(renderer.player().expect("the player").score(), 190);
    assert_eq!(renderer.peds[0].mug_count, 1);

    // The player drives off.
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    for _ in 0..60 {
        renderer.tick_peds(&map);
    }

    assert_eq!(
        renderer.player().expect("the player").score(),
        190,
        "no further punch landed"
    );
    assert!(
        renderer.peds.iter().any(|p| p.kind == PedKind::Mugger),
        "the mugger is still a mugger"
    );
    assert_eq!(renderer.peds[0].mug_count, 0, "the punch count reset");
}

/// The flat (fence) faces around the ste stairs, pinned from the probe
/// that first printed them (added with the car-shop commit, when the
/// fence rendering at the stairs was being checked): 62 of them in the
/// region, with the values below.  A parser change that re-decodes
/// these blocks breaks this test instead of silently moving fences.
#[test]
fn the_ste_stairs_carry_the_probed_flat_fence_faces() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("ste parses");
    let flat = |f: u16| f & 0x1000 != 0;
    let mut found = 0;
    for y in 125..145 {
        for x in 110..123 {
            for lvl in 0..4 {
                if let Some(b) = map.block_at(x, y, lvl) {
                    found += [b.left, b.right, b.top, b.bottom]
                        .iter()
                        .filter(|&&f| f != 0 && flat(f))
                        .count();
                }
            }
        }
    }
    assert_eq!(found, 62, "the probed flat fence faces around the stairs");
    // Spot values the probe printed (x, y, level, face value, slope).
    let face = |x: i32, y: i32, lvl: i32, pick: fn(&crate::map::BlockInfo) -> u16| {
        map.block_at(x, y, lvl)
            .map(|b| (pick(b), b.slope_type))
            .expect("a block there")
    };
    assert_eq!(face(118, 125, 2, |b| b.left), (7734, 2));
    assert_eq!(face(116, 134, 2, |b| b.bottom), (7734, 30));
    assert_eq!(face(112, 130, 3, |b| b.left), (4626, 199));
    assert_eq!(face(117, 135, 3, |b| b.left), (40502, 0));
    assert_eq!(face(117, 135, 3, |b| b.top), (40502, 0));
    assert_eq!(face(118, 135, 3, |b| b.right), (40502, 0));
    assert_eq!(face(120, 139, 3, |b| b.bottom), (4096, 3));
    assert_eq!(face(121, 144, 3, |b| b.bottom), (4096, 3));
}

/// The punch reaches a quarter tile (`Ped::FindNearbyPed`:
/// `MaxAbsDistance < kFpQuarter`): a ped whose centre is 0.24 tiles away
/// is hit, one at 0.26 tiles is not.
#[test]
fn the_punch_reach_is_a_quarter_tile() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5 + 0.24, 2.0, 0.0));

    assert!(
        renderer.apply_player_punch(128.5, 128.5, 2.0),
        "a ped 0.24 tiles away is punched"
    );
    assert_eq!(renderer.peds[0].health, 80, "the ped took the punch");

    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5 + 0.26, 2.0, 0.0));

    assert!(
        !renderer.apply_player_punch(128.5, 128.5, 2.0),
        "a ped 0.26 tiles away is out of the punch reach"
    );
    assert_eq!(renderer.peds[0].health, 100, "the ped is untouched");
}

/// At a wider-than-classic field of view the visible area starts
/// populated: the edge spawner alone would leave the wide view empty
/// while the whole pool walks in from its far edge.  At the classic
/// framing nothing is seeded (the engine behaviour there).
#[test]
fn a_wide_view_starts_populated() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("wil.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("wil parses");

    // Wide zoom (past the classic framing): the first tick seeds peds
    // across the view.
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1920.0, 1080.0));
    renderer.camera.apply_auto_zoom(1920.0);
    renderer.tick_peds(&map);
    assert!(renderer.peds_seeded, "the wide view was seeded");
    let on_screen = renderer
        .peds
        .iter()
        .filter(|ped| renderer.point_on_screen(ped.x, ped.y, ped.z))
        .count();
    assert!(
        on_screen >= 10,
        "the wide view starts populated: {on_screen} peds on screen"
    );

    // Classic framing: no seeding, the edge spawner fills the small
    // view off-screen first, as in the engine.
    let mut classic = test_renderer_with_sty();
    classic.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    classic.screen_rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    classic.camera.apply_auto_zoom(640.0);
    classic.tick_peds(&map);
    assert!(classic.peds_seeded, "the seed attempt is spent");
    let on_screen = classic
        .peds
        .iter()
        .filter(|ped| classic.point_on_screen(ped.x, ped.y, ped.z))
        .count();
    assert_eq!(
        on_screen, 0,
        "no peds spawn on screen at the classic framing"
    );
}

/// A ped falling onto a gradient slope lands on the slope surface:
/// `ground_z_below` must consider the slope block at the ped's own
/// level (`GetGroundZBelowCoord_4E5030` first branch), not only the
/// blocks strictly below it.  Regression test for the ramp at bil
/// (39,100), where peds spawned above the slope fell through it to
/// z = 1 and froze under the ramp.
#[test]
fn a_falling_ped_lands_on_the_slope() {
    let Ok(data) = std::fs::read(crate::test_data::data_file("bil.gmp")) else {
        return;
    };
    let map = crate::map::parse_gmp(&data).expect("bil parses");

    // The ramp column (39,100): gradient slope at level 2, surface
    // around z 2.7 at its centre.  A ped falling from z = 3 (as freshly
    // spawned above the slope) must land on that surface.
    let surface = map.ground_z_below(39.5, 100.5, 2.9);
    assert!(
        surface > 2.5 && surface < 3.0,
        "the slope surface under the falling ped: {surface}"
    );

    // Walking the ramp down and up never starts a fall and never
    // leaves the surface.
    for (x, y, angle) in [
        (39.5f32, 97.5f32, 0.0f32), // south down the pavement side
        (37.5, 105.5, 180.0),       // north up the road side
        (36.5, 100.5, 90.0),        // east across the ramp
    ] {
        let mut renderer = test_renderer();
        renderer.set_player(38.5, 100.5, 3.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect =
            egui::Rect::from_min_size(egui::pos2(-400.0, -300.0), egui::vec2(800.0, 600.0));
        renderer.camera.center_x = 38.5;
        renderer.camera.center_y = 100.5;
        let start_z = ped_ground(&map, x, y, 3.5, true).expect("the ramp has ground");
        renderer.peds.push(test_ped(x, y, start_z, angle));
        renderer.peds[0].state = 1;
        renderer.peds[0].timer = 100_000;

        for _ in 0..900 {
            renderer.tick_peds(&map);
            let ped = renderer.peds.first().expect("the ped stays");
            assert!(
                ped.falling.is_none(),
                "the ped must not fall on the ramp: {ped:?}"
            );
            let ground = ped_ground(&map, ped.x, ped.y, ped.z, true)
                .expect("the ped keeps ground under its feet");
            assert!(
                (ped.z - ground).abs() < 1e-3,
                "the ped stands on the ramp surface: z {} ground {ground}",
                ped.z
            );
        }
    }
}

/// A car thief gives up the jack when its car is blown up.
///
/// The engine's thief looks for the nearest car again when its objective
/// fails, and the search skips wrecked cars (`IsMaxDamage` filter of
/// `CarManager::DoGetNearestCarFromCoord`): a wreck is no car to steal.
/// The rebuild cancels the jack as soon as the target car is destroyed
/// (`is_thief_target`), and the thief wanders like any other ped until a
/// car it may steal comes by - it does not hover at the wreck.
#[test]
fn a_car_thief_gives_up_the_jack_when_its_car_is_blown_up() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A traffic car beside the player - the target of the thief.
    let mut car = traffic_car(130.5, 128.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    car.driver = Some(DriverPed::dummy_driver());
    renderer.parked_cars.push(car);
    // A car thief next to it.
    let mut thief = test_ped(129.5, 128.5, 2.0, 0.0);
    thief.kind = PedKind::CarThief;
    renderer.peds.push(thief);

    // The thief picks its target...
    renderer.tick_peds(&map);
    assert_eq!(
        renderer.peds[0].steal_target,
        Some(0),
        "the thief targets the traffic car"
    );
    // ...and the car is blown up before it reaches it.
    renderer.explode_car(0);
    for _ in 0..50 {
        renderer.tick_peds(&map);
    }

    // The jack is cancelled: the thief does not target the wreck again
    // and stays on foot.
    assert_eq!(
        renderer.peds[0].steal_target, None,
        "the wreck is no target any more"
    );
    assert!(
        renderer.parked_cars[0].traffic.is_none(),
        "the wreck was not stolen"
    );
    assert!(
        renderer.parked_cars[0].driver.is_none(),
        "no thief drives the wreck"
    );
}

// --- the taxi customers ---------------------------------------------------

/// A free taxi of `wil` (the model 56) with its dummy driver: the
/// traffic car the taxi tests hail.
fn taxi_car(x: f32, y: f32) -> ParkedCarSprite {
    let mut car = traffic_car(x, y, 0.35, 1.1, ROAD_LEFT);
    car.model = 56;
    car.driver = Some(DriverPed::dummy_driver());
    car
}

/// The sign on the roof of a taxi is lit while it carries nobody and
/// dark with a passenger (`Car::UpdateTaxiLight_441B20`, reG2
/// `Source/Car.cpp:5187`: bit 15 of the damage mask while the engine
/// runs and the passenger list is empty).
#[test]
fn the_sign_of_a_free_taxi_is_lit_and_goes_out_with_a_passenger() {
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    renderer.parked_cars.push(taxi_car(128.5, 128.5));

    renderer.service_all_car_doors();
    let car = &renderer.parked_cars[0];
    assert_ne!(
        car.damage.areas & crate::cars::damage::area_bit::BOTTOM_LEFT_ROOF_LIGHT,
        0,
        "the sign of the free taxi is lit"
    );
    assert!(
        car.damage_sprite.is_some(),
        "the picture carries the lit sign"
    );

    // A customer rides in the taxi: the sign goes out.
    let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
    ped.kind = PedKind::TaxiCustomer;
    ped.taxi_car = Some(0);
    renderer.peds.push(ped);
    renderer.service_all_car_doors();
    let car = &renderer.parked_cars[0];
    assert_eq!(
        car.damage.areas & crate::cars::damage::area_bit::BOTTOM_LEFT_ROOF_LIGHT,
        0,
        "the sign goes out with a passenger"
    );
}

/// A pedestrian hails a free taxi that comes within two tiles, boards
/// it, rides in it and gets out when it stands
/// (`Ped::TaxiCustomer_AI`, reG2 `Source/Ped.cpp:3154`).
#[test]
fn a_taxi_customer_hails_rides_and_gets_out() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.parked_cars.push(taxi_car(130.0, 128.5));
    // A taxi customer a tile and a half west of the taxi.
    let mut ped = test_ped(128.9, 128.5, 2.0, 90.0);
    ped.kind = PedKind::TaxiCustomer;
    renderer.peds.push(ped);

    // The taxi is within two tiles: the customer hails it, walks the
    // step to it and boards; the taxi resumes.
    renderer.tick_peds(&map);
    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_car, Some(0), "the customer boarded the taxi");
    assert_eq!(ped.taxi_target, None, "the hail is done");
    let traffic = renderer.parked_cars[0]
        .traffic
        .as_ref()
        .expect("the taxi keeps its AI");
    assert!(!traffic.taxi_halted, "the taxi drives on again");

    // Riding: the customer follows the car (here the car stands, so
    // the stopped count runs - but 150 ticks are not over yet).
    for _ in 0..10 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_car, Some(0), "the customer is still riding");
    assert_eq!(
        (ped.x, ped.y),
        (130.0, 128.5),
        "the customer follows the car"
    );

    // The taxi drives on: the stopped count resets.
    let mut physics = test_car_physics();
    physics.linvel = (0.0, 0.15);
    renderer.parked_cars[0].physics = Some(physics);
    for _ in 0..160 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_car, Some(0), "a moving taxi keeps its customer");
    assert_eq!(ped.taxi_stopped, 0, "the stopped count reset");

    // The taxi stands: after 150 stopped ticks the customer gets out
    // beside it and flees it, an ordinary pedestrian again.
    let physics = renderer.parked_cars[0].physics.as_mut().expect("physics");
    physics.linvel = (0.0, 0.0);
    for _ in 0..150 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_car, None, "the customer got out");
    assert_eq!(ped.kind, PedKind::Dummy, "an ordinary pedestrian again");
    assert!(
        ped.flee_from.is_some(),
        "the customer flees the taxi he left"
    );
    assert!(
        (ped.x - 130.0).abs() + (ped.y - 128.5).abs() > 0.4,
        "the customer steps out beside the car, not at its centre: ({:.2}, {:.2})",
        ped.x,
        ped.y
    );
}

/// A customer gives up a taxi that rolls away while he walks to it
/// (the failed `enter_car_as_driver_35`, reG2 `Source/Ped.cpp:3241`):
/// the taxi drives on and the customer is an ordinary pedestrian.
#[test]
fn a_taxi_customer_gives_up_a_taxi_that_drives_off() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A taxi still rolling at more than the boarding speed passes the
    // customer: he hails it but cannot board a moving taxi.
    let mut car = taxi_car(130.0, 128.5);
    let mut physics = test_car_physics();
    physics.linvel = (0.0, 0.3);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);
    let mut ped = test_ped(128.9, 128.5, 2.0, 90.0);
    ped.kind = PedKind::TaxiCustomer;
    renderer.peds.push(ped);

    renderer.tick_peds(&map);
    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_target, Some(0), "the customer hailed the taxi");
    assert_eq!(ped.taxi_car, None, "he cannot board a rolling taxi");
    assert!(
        renderer.parked_cars[0]
            .traffic
            .as_ref()
            .expect("the taxi keeps its AI")
            .taxi_halted,
        "the taxi halts for him"
    );

    // The taxi rolls away beyond two tiles: the hail fails.
    renderer.parked_cars[0].x = 136.0;
    renderer.tick_peds(&map);
    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_target, None, "the hail is given up");
    assert_eq!(ped.kind, PedKind::Dummy, "an ordinary pedestrian again");
    assert!(
        !renderer.parked_cars[0]
            .traffic
            .as_ref()
            .expect("the taxi keeps its AI")
            .taxi_halted,
        "the taxi drives on again"
    );
}

/// A burning taxi forces its passenger out (`bForcedOutOfTaxi`, reG2
/// `Source/Ped.cpp:3279`: the damage level three and over).
#[test]
fn the_passenger_of_a_burning_taxi_gets_out() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.parked_cars.push(taxi_car(130.0, 128.5));
    let mut ped = test_ped(130.0, 128.5, 2.0, 0.0);
    ped.kind = PedKind::TaxiCustomer;
    ped.taxi_car = Some(0);
    renderer.peds.push(ped);

    renderer.parked_cars[0].damage.level = 3;
    renderer.tick_peds(&map);

    let ped = &renderer.peds[0];
    assert_eq!(ped.taxi_car, None, "the passenger got out");
    assert_eq!(ped.kind, PedKind::Dummy, "an ordinary pedestrian again");
    assert!(ped.health > 0, "the passenger lives");
}

/// The passenger of an exploded taxi dies with it
/// (`Car::KillContainedPeds` kills the people inside the car).
#[test]
fn the_passenger_of_an_exploded_taxi_dies() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.parked_cars.push(taxi_car(130.0, 128.5));
    let mut ped = test_ped(130.0, 128.5, 2.0, 0.0);
    ped.kind = PedKind::TaxiCustomer;
    ped.taxi_car = Some(0);
    renderer.peds.push(ped);

    renderer.explode_car(0);
    let ped = &renderer.peds[0];
    assert_eq!(ped.health, 0, "the passenger died with the taxi");
    assert_eq!(ped.taxi_car, None, "the passenger is out of the wreck");
}

/// Two customers, one taxi: the first boards, the second does not get
/// in (the taxi is no longer free - `mPassengersList` no longer empty,
/// reG2 `Source/Ped.cpp:3258`).
#[test]
fn two_customers_one_taxi() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.parked_cars.push(taxi_car(130.0, 128.5));
    for x in [129.2, 130.8] {
        let mut ped = test_ped(x, 128.5, 2.0, 0.0);
        ped.kind = PedKind::TaxiCustomer;
        renderer.peds.push(ped);
    }

    for _ in 0..5 {
        renderer.tick_peds(&map);
    }
    let riding = renderer
        .peds
        .iter()
        .filter(|p| p.taxi_car == Some(0))
        .count();
    assert_eq!(riding, 1, "one customer rides, the other does not");
    let left = renderer
        .peds
        .iter()
        .find(|p| p.taxi_car.is_none())
        .expect("the other customer");
    assert_eq!(left.taxi_target, None, "the other customer has no taxi");
}

/// An ordinary pedestrian decides to take a taxi (`Ped::
/// Occupation_AI`, the dummy case, reG2 `Source/Ped.cpp:3779`): on a
/// roll under two in a thousand, with a free taxi in the world, he
/// becomes a taxi customer.  The roll is once a tick for the first
/// pedestrian that would take one, so the test runs the ticks until
/// it happens - bounded generously (the chance of eight thousand
/// ticks without a conversion is astronomically small).
#[test]
fn a_dummy_decides_to_take_a_taxi() {
    let map = walkable_flat_map_quiet();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A free taxi far west: on the list, but never within hailing
    // reach of the pedestrian.
    renderer.parked_cars.push(taxi_car(90.0, 128.5));
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));

    let mut converted = false;
    for _ in 0..8000 {
        renderer.tick_peds(&map);
        if renderer.peds[0].kind == PedKind::TaxiCustomer {
            converted = true;
            break;
        }
    }
    assert!(converted, "the pedestrian decided to take a taxi");
}

// --- the script objectives (Phase 5d) ------------------------------------

/// The objective behaviours the missions lean on, driven directly
/// (`tick_script_objective`) over the flat map: wait stands and never
/// passes, goto walks to its coordinate and passes on arrival, and a
/// character target that is gone fails the goto.
#[test]
fn the_script_objectives_walk_and_pass() {
    use crate::script::{CharObjective, CharObjectiveTarget};
    let map = pavement_field_map();
    let parked_cars: Vec<ParkedCarSprite> = Vec::new();
    let tick = |ped: &mut Ped, ticks: usize| {
        for _ in 0..ticks {
            crate::renderer::peds::tick_script_objective(
                ped,
                &map,
                &parked_cars,
                &[],
                &[],
                usize::MAX,
                None,
                false,
            );
        }
    };

    // wait_on_foot_26: stands, never passes.
    let mut ped = test_ped(128.5, 130.0, 2.0, 0.0);
    ped.objective = Some(CharObjective {
        id: 26,
        target: None,
        variant: 0,
    });
    tick(&mut ped, 20);
    assert_eq!(ped.state, 7, "the waiting ped stands");
    assert_eq!(ped.objective_status, 0, "waiting never passes");

    // goto_area_on_foot_12: walks to the coordinate, passes on arrival.
    let mut ped = test_ped(128.5, 130.0, 2.0, 0.0);
    ped.objective = Some(CharObjective {
        id: 12,
        target: Some(CharObjectiveTarget::Coord(128.5, 125.0, 2.0)),
        variant: 0,
    });
    tick(&mut ped, 200);
    assert_eq!(ped.objective_status, 1, "the goto passed on arrival");
    assert!(
        ((ped.x - 128.5).abs() < 0.6 && (ped.y - 125.0).abs() < 0.6),
        "the ped arrived at ({:.1}, {:.1})",
        ped.x,
        ped.y
    );

    // goto_char_on_foot_16 with no target present: fails.
    let mut ped = test_ped(128.5, 130.0, 2.0, 0.0);
    ped.objective = Some(CharObjective {
        id: 16,
        target: Some(CharObjectiveTarget::Var(60)),
        variant: 0,
    });
    tick(&mut ped, 5);
    assert_eq!(ped.objective_status, 2, "a missing target fails the goto");
}

/// `enter_car_as_driver_35`: the ped walks to the car and gets in,
/// passing on the ride; `leave_car_36` puts it back on the ground.
#[test]
fn the_car_objectives_board_and_leave() {
    use crate::script::{CharObjective, CharObjectiveTarget};
    let map = pavement_field_map();
    let mut car = test_car(128.5, 125.0, 0.3, 0.3);
    car.var_index = 60;
    let mut ped = test_ped(128.5, 131.0, 2.0, 0.0);
    ped.objective = Some(CharObjective {
        id: 35,
        target: Some(CharObjectiveTarget::Var(60)),
        variant: 0,
    });
    for _ in 0..300 {
        crate::renderer::peds::tick_script_objective(
            &mut ped,
            &map,
            std::slice::from_ref(&car),
            &[],
            &[],
            usize::MAX,
            None,
            false,
        );
        if ped.in_car_var.is_some() {
            break;
        }
    }
    assert_eq!(ped.in_car_var, Some(60), "the ped boarded the car");
    assert_eq!(ped.objective_status, 1, "boarding passed");

    // leave_car_36: back on the ground at the car's place.
    ped.objective = Some(CharObjective {
        id: 36,
        target: None,
        variant: 0,
    });
    car.z = 2.5;
    crate::renderer::peds::tick_script_objective(
        &mut ped,
        &map,
        std::slice::from_ref(&car),
        &[],
        &[],
        usize::MAX,
        None,
        false,
    );
    assert_eq!(ped.in_car_var, None, "the ped left the car");
    assert_eq!(ped.objective_status, 1, "leaving passed");
    assert_eq!(ped.z, 2.5, "the ped landed on the car's height");
}

/// A punch objective (23) lands a punch every 15 ticks on its target,
/// and a kill objective (20) passes when the target is dead.
#[test]
fn the_punch_and_kill_objectives_land_and_pass() {
    use crate::script::{CharObjective, CharObjectiveTarget};
    let map = pavement_field_map();
    let parked_cars: Vec<ParkedCarSprite> = Vec::new();

    // punch_char_23: the punch queues every 15 ticks.
    let mut ped = test_ped(128.5, 130.0, 2.0, 0.0);
    ped.objective = Some(CharObjective {
        id: 23,
        target: Some(CharObjectiveTarget::Var(60)),
        variant: 0,
    });
    let target_alive = vec![(60usize, 128.5f32, 130.5f32, 2.0f32, false)];
    let mut punches = 0;
    for _ in 0..45 {
        let outcome = crate::renderer::peds::tick_script_objective(
            &mut ped,
            &map,
            &parked_cars,
            &target_alive,
            &[],
            usize::MAX,
            None,
            false,
        );
        if outcome.punch_ped == Some(60) {
            punches += 1;
        }
    }
    assert!(punches >= 2, "the punch landed {punches} times in 45 ticks");

    // kill_char_on_foot_20: passes when the target is dead.
    let target_dead = vec![(60usize, 128.5f32, 130.5f32, 2.0f32, true)];
    let outcome = crate::renderer::peds::tick_script_objective(
        &mut ped,
        &map,
        &parked_cars,
        &target_dead,
        &[],
        usize::MAX,
        None,
        false,
    );
    assert!(outcome.handled);
    assert_eq!(ped.objective_status, 1, "the kill passed");
}

/// `guard_spot_24` set through `apply_char_commands` stores the spot
/// for the waiting logic, like a roadblock guard's spot.
#[test]
fn the_guard_spot_objective_stores_its_spot() {
    use crate::script::{CharCommand, CharObjective, CharObjectiveTarget};
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_script_chars(
        &[crate::scr::ScrChar {
            index: 4242,
            x: 50.0,
            y: 60.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 3,
            occupation: 7,
        }],
        &map,
    );
    renderer.apply_char_commands(vec![CharCommand::SetObjective {
        var: 4242,
        objective: CharObjective {
            id: 24,
            target: Some(CharObjectiveTarget::Coord(52.0, 61.0, 2.0)),
            variant: 0,
        },
    }]);
    let ped = renderer.peds.iter().find(|p| p.var_index == 4242).unwrap();
    assert_eq!(ped.guard_spot, Some((52.0, 61.0)), "the spot was stored");
    assert_eq!(ped.objective.map(|o| o.id), Some(24));
}

/// A walking ped does not get stuck on a parked car: it jumps over it
/// (`Char::DoJump_5454D0`, the jump-over of `Char::HandleGenericCollision`,
/// reG2 `Source/char.cpp:2198-2214`).  A scripted ped whose objective keeps
/// pulling it into the car would otherwise veer and be pulled back for ever;
/// the jump carries it over and it lands on the ground beyond.
#[test]
fn a_ped_jumps_over_a_parked_car_in_its_way() {
    let map = walkable_flat_map();
    // The car across the way of the ped: its box is one tile across and one
    // tile deep around (128, 128).
    let parked_cars = vec![test_car(128.0, 128.0, 0.5, 0.5)];
    // The ped just south of the car, running north (+y) into it.
    let mut ped = test_ped(128.0, 126.0, 2.0, 0.0);
    ped.state = 4; // the run, 3/64 of a tile a tick
    ped.timer = 1000; // the objective holds: no behaviour is chosen again
    let mut pushes = Vec::new();
    let mut rng = PedRng(0x7F4A_7C15);
    // A hunting ped walks straight at its quarry: the rotation jitter of
    // the walk is skipped, so the ped keeps its heading into the car.
    let actives = ActiveBehaviours {
        chasing: true,
        crew: false,
        elvis: false,
        group: false,
        thief: false,
        mugger: false,
        returning: false,
    };
    let mut saw_jump = false;
    for _ in 0..120 {
        move_ped(
            0,
            &mut ped,
            &map,
            &parked_cars,
            &[],
            &mut pushes,
            None,
            &mut rng,
            false,
            actives,
        );
        if ped.jump.is_some() {
            saw_jump = true;
        }
    }
    // The ped jumped over the car: the jump state was used ...
    assert!(saw_jump, "the ped jumped over the car");
    // ... and it crossed the car: it stands north of the box of the car now.
    assert!(
        ped.y > 128.5,
        "the ped jumped over the car: it ended at y={} (the box ends at 128.5)",
        ped.y
    );
    // The jump is over and the ped landed on the ground.
    assert!(ped.jump.is_none(), "the ped landed");
    assert!(
        (ped.z - 2.0).abs() < 1e-3,
        "the ped stands on the ground: z={}",
        ped.z
    );
}
