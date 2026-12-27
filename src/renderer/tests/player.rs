//! The tests of the player: the movement, the mouse and the punch.

use super::common::*;
use crate::renderer::mesh::{atlas_uv, sprite_layer};
use crate::renderer::player::{
    PlayerDraw, GAME_TICK, PLAYER_SPEED_ACCEL, PLAYER_STRAFE_SPEED, PLAYER_STRAFE_STEP,
    PLAYER_WALK_SPEED,
};
use crate::renderer::*;

#[test]
fn player_spawns_at_scripted_position_and_camera_follows() {
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 90.0, PlayerSprites::default(), None);

    assert_eq!(renderer.player_position(), Some([10.0, 20.0, 2.0]));
    assert_eq!(
        (renderer.camera.center_x, renderer.camera.center_y),
        (10.0, 20.0),
        "camera must start on the player"
    );
}

/// `Sprite::ComputeZLayer_5A1BD0`: `z - 1` truncated, plus one layer when
/// standing on a fractional-height gradient slope.
#[test]
fn sprite_layer_follows_the_engine_z_order() {
    let map = tunnel_map();
    // Flat street level.
    assert_eq!(sprite_layer(&map, 128.5, 128.5, 2.0), 1);
    assert_eq!(sprite_layer(&map, 128.5, 128.5, 3.0), 2);
    assert_eq!(sprite_layer(&map, 128.5, 128.5, 1.5), 0);

    // A gradient slope at z=1.5 lifts the sprite one layer so the slope's
    // own lid cannot paint over it.
    let mut sloped = map.clone();
    sloped.blocks[1].slope_type = 0x05;
    assert_eq!(sprite_layer(&sloped, 128.5, 128.5, 1.5), 1);

    // `IS_SLOPE_IN_BLOCK_ABOVE` (slope index 63) lifts it two layers.
    let mut above = map.clone();
    above.blocks[1].slope_type = 0xFC;
    assert_eq!(sprite_layer(&above, 128.5, 128.5, 1.5), 2);
}

/// The player is a sprite in block layer 1, so it must be painted after
/// the level-1 pavement and before the level-3 roof.  The old renderer
/// drew the whole map first, which made the player visible through the
/// tunnel roof.
#[test]
fn player_sprite_is_drawn_between_its_layer_and_the_layer_above() {
    let map = tunnel_map();
    let mut renderer = test_renderer();
    renderer.set_player(
        128.5,
        128.5,
        2.0,
        0.0,
        PlayerSprites {
            standing: vec![StySprite {
                width: 18,
                height: 16,
                pixels: vec![255; 18 * 16 * 4],
            }],
            walk: Vec::new(),
            run: Vec::new(),
            walk_weapon: Vec::new(),
            run_weapon: Vec::new(),
            fire: Vec::new(),
            punch: Vec::new(),
            punch_move: Vec::new(),
            jump: Vec::new(),
            fall: Vec::new(),
            car_door: Vec::new(),
            knockdown_front: Vec::new(),
            knockdown_behind: Vec::new(),
            corpses: Vec::new(),
            electrocuted: Vec::new(),
        },
        None,
    );

    let ctx = egui::Context::default();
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
    let mut output = output;
    // The pictures of a frame are applied by the renderer; the tests only
    // look at the shapes, so the pictures are dropped with the frame.
    output.textures_delta.clear();

    // Map meshes carry atlas UVs, so the pavement (tile 1) and roof
    // (tile 2) can be told apart; the player quad's sprite UVs span the
    // whole texture while atlas UVs span only one 64px tile slot.
    let in_tile = |mesh: &egui::Mesh, tile: u16| {
        let lo = atlas_uv(tile, 0.0, 0.0);
        let hi = atlas_uv(tile, 1.0, 1.0);
        mesh.vertices.iter().any(|v| {
            v.uv.x >= lo.x - 1e-4
                && v.uv.x <= hi.x + 1e-4
                && v.uv.y >= lo.y - 1e-4
                && v.uv.y <= hi.y + 1e-4
        })
    };
    let meshes: Vec<&egui::Mesh> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::Shape::Mesh(mesh) if !mesh.vertices.is_empty() => Some(mesh.as_ref()),
            _ => None,
        })
        .collect();

    let player = meshes
        .iter()
        .position(|mesh| {
            let mut lo = f32::MAX;
            let mut hi = f32::MIN;
            for v in &mesh.vertices {
                lo = lo.min(v.uv.x);
                hi = hi.max(v.uv.x);
            }
            hi - lo > 0.5
        })
        .expect("player quad should be drawn");
    let pavement = meshes
        .iter()
        .position(|mesh| in_tile(mesh, 1))
        .expect("level-1 pavement should be drawn");
    let roof = meshes
        .iter()
        .position(|mesh| in_tile(mesh, 2))
        .expect("level-3 roof should be drawn");
    assert!(
        pavement < player && player < roof,
        "expected pavement < player < roof, got {pavement} / {player} / {roof}"
    );
}

/// The ped walks along its facing and the camera follows.
///
/// `Char::state_0_54DDF0` ramps the walking speed up by 1/256 of a tile
/// per logic tick, so the first step only covers a fraction of a tile;
/// after 16 ticks (0.53 s) the ped is at the engine's full speed of
/// 4/64 of a tile per tick (1.875 tiles/s).
#[test]
fn player_moves_forward_along_facing() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // Angle 180 = north (-y).
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

    renderer.update_player(
        PlayerInput {
            forward: true,
            ..Default::default()
        },
        &map,
        0.1,
    );

    // The engine raises the velocity first and moves with it afterwards.
    let first_step = PLAYER_SPEED_ACCEL * 0.1 * 0.1;
    let p = renderer.player_position().expect("player");
    assert!((p[0] - 10.0).abs() < 1e-5, "x should not change: {p:?}");
    assert!(
        (p[1] - (20.0 - first_step)).abs() < 1e-5,
        "forward at angle 180 (north) should decrease y: {p:?}"
    );
    assert_eq!(
        (renderer.camera.center_x, renderer.camera.center_y),
        (p[0], p[1]),
        "camera must follow the player"
    );

    // 16 logic ticks later the ped is at the engine's top speed.
    for _ in 0..16 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let player = renderer.player.as_ref().unwrap();
    assert!(
        (player.speed - PLAYER_WALK_SPEED).abs() < 1e-4,
        "top walking speed: {}",
        player.speed
    );
    assert!(
        (PLAYER_WALK_SPEED - 1.875).abs() < 1e-3,
        "the engine walks 4/64 of a tile per 33 ms tick"
    );
}

/// The left and right buttons step the ped sideways without turning it.
///
/// This is a rebuild extension (the notes §25): the original game turns
/// the ped with them, the rebuild steers with the mouse instead.  The
/// step is 90° to the side of the facing: the engine's `Ang16` grows
/// counter-clockwise, so the left step is the facing plus 90°.
#[test]
fn the_left_and_right_buttons_strafe() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();

    // Facing north (angle 180): a tap of the left button makes exactly
    // one step to the west (-x).
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);
    let start = renderer.player_position().expect("player");
    renderer.update_player(
        PlayerInput {
            strafe_left: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    // The button is released right away, but the step is finished.
    for _ in 0..20 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let end = renderer.player_position().expect("player");
    assert!(
        (end[0] - (start[0] - PLAYER_STRAFE_STEP)).abs() < 1e-3,
        "one step to the west: {start:?} -> {end:?}"
    );
    assert!(
        (end[1] - start[1]).abs() < 1e-3,
        "the ped must not move north: {start:?} -> {end:?}"
    );
    // The facing is untouched.
    let player = renderer.player.as_ref().unwrap();
    assert!(
        (player.angle - 180.0).abs() < 1e-3,
        "the ped must keep facing north: {}",
        player.angle
    );

    // Facing north: the right step goes east (+x).
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);
    let start = renderer.player_position().expect("player");
    renderer.update_player(
        PlayerInput {
            strafe_right: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    for _ in 0..20 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let end = renderer.player_position().expect("player");
    assert!(
        (end[0] - (start[0] + PLAYER_STRAFE_STEP)).abs() < 1e-3,
        "one step to the east: {start:?} -> {end:?}"
    );
    assert!(
        (end[1] - start[1]).abs() < 1e-3,
        "the ped must not move north: {start:?} -> {end:?}"
    );

    // Facing east (angle 90): the left step goes north (-y).
    renderer.set_player(10.0, 20.0, 2.0, 90.0, PlayerSprites::default(), None);
    let start = renderer.player_position().expect("player");
    renderer.update_player(
        PlayerInput {
            strafe_left: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    for _ in 0..20 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let end = renderer.player_position().expect("player");
    assert!(
        (end[1] - (start[1] - PLAYER_STRAFE_STEP)).abs() < 1e-3,
        "one step to the north: {start:?} -> {end:?}"
    );
    assert!(
        (end[0] - start[0]).abs() < 1e-3,
        "the ped must not move east: {start:?} -> {end:?}"
    );
}

/// Holding the left or right button keeps the ped side-stepping.
#[test]
fn holding_the_strafe_button_keeps_stepping() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

    let start = renderer.player_position().expect("player");
    for _ in 0..30 {
        renderer.update_player(
            PlayerInput {
                strafe_left: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let end = renderer.player_position().expect("player");
    // One second of side-stepping at the walk speed.
    let expected = PLAYER_STRAFE_SPEED;
    assert!(
        (start[0] - end[0] - expected).abs() < 1e-2,
        "one second of stepping: {} instead of {expected}",
        start[0] - end[0]
    );
    assert!(
        (end[1] - start[1]).abs() < 1e-3,
        "the ped must not move north: {start:?} -> {end:?}"
    );
}

/// Forward and a strafe together move the ped diagonally, at the same
/// speed as walking straight (the eight-way movement of the original).
#[test]
fn forward_and_a_strafe_move_diagonally() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

    // Run the speed up to the engine's top speed.
    for _ in 0..16 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let speed = renderer.player.as_ref().unwrap().speed;
    let start = renderer.player_position().expect("player");
    renderer.update_player(
        PlayerInput {
            forward: true,
            strafe_left: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    let end = renderer.player_position().expect("player");

    let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
    let length = (dx * dx + dy * dy).sqrt();
    // The step is as long as a straight one, not longer.
    assert!(
        (length - speed * GAME_TICK).abs() < 1e-4,
        "the diagonal step must not be faster: {length} vs {}",
        speed * GAME_TICK
    );
    // And it is at 45° between north and west.
    assert!((dx - dy).abs() < 1e-5, "north-west: {dx}, {dy}");
    assert!(dx < 0.0 && dy < 0.0, "north-west: {dx}, {dy}");
}

/// Every press of the button makes another step.
#[test]
fn every_press_makes_another_step() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

    let start = renderer.player_position().expect("player");
    for press in 0..2 {
        // Press the button.
        renderer.update_player(
            PlayerInput {
                strafe_left: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        // Release it again, otherwise the step would not start, and
        // let the step finish.
        for _ in 0..20 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        let end = renderer.player_position().expect("player");
        let expected = start[0] - PLAYER_STRAFE_STEP * (press as f32 + 1.0);
        assert!(
            (end[0] - expected).abs() < 1e-3,
            "step {press}: expected x {expected}, got {end:?}"
        );
    }
}

/// The attack button makes the ped punch.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70`: an attack without a
/// weapon switches the animation to `Char_Anim_state::Punching_4` and
/// the frame counter back to zero.
#[test]
fn the_attack_button_makes_the_ped_punch() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    // Without the attack button the ped stands still.
    renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    let player = renderer.player.as_ref().unwrap();
    assert!(
        matches!(player.draw, PlayerDraw::Standing { .. }),
        "the ped must stand: {:?}",
        player.draw
    );

    // The attack button starts the punch.
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    let player = renderer.player.as_ref().unwrap();
    assert!(
        matches!(
            player.draw,
            PlayerDraw::Punch { frame: 0 } | PlayerDraw::PunchMove { frame: 0 }
        ),
        "the ped must punch: {:?}",
        player.draw
    );
    assert!(player.attacking, "the ped is attacking");
}

/// The punch has eight frames, three ticks each, and it plays out even
/// when the attack button is released (the engine only leaves the
/// punch when the frame reaches 6).
#[test]
fn the_punch_plays_out_after_the_button_is_released() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    // One tick of attack: the punch starts at frame 0.
    renderer.tick_accum = 0.0;
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    // Release the button, but the punch plays out.
    let mut frames = Vec::new();
    for _ in 0..40 {
        // One logic tick per call.
        renderer.tick_accum = 0.0;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player.as_ref().unwrap();
        frames.push(match player.draw {
            PlayerDraw::Punch { frame } | PlayerDraw::PunchMove { frame } => Some(frame),
            _ => None,
        });
    }

    // The punch shows the frames 0..6: the frame timer is bumped at the
    // top of `Char::UpdateAnimState_546360` and the frame advances when
    // it passes the delay, so the first frame is shown for two ticks and
    // the others for three.
    let punch: Vec<usize> = frames.iter().filter_map(|f| *f).collect();
    assert!(!punch.is_empty(), "the ped must punch");
    assert_eq!(punch[0], 0, "the punch starts at frame 0");
    assert_eq!(punch[1], 1, "a frame is shown for three ticks: {punch:?}");
    assert_eq!(punch[2], 1);
    assert_eq!(punch[3], 1);
    assert_eq!(punch[4], 2);
    // The punch ends when the frame reaches 6 and the ped stands again.
    assert!(
        punch.contains(&6),
        "the punch must reach the frame 6: {punch:?}"
    );
    assert!(
        frames.last().unwrap().is_none(),
        "the punch must end: {frames:?}"
    );
}

/// A moving ped punches with the other sprite set.
#[test]
fn a_moving_ped_uses_the_moving_punch_sprites() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    // Walk and attack at the same time.
    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let player = renderer.player.as_ref().unwrap();
    assert!(
        matches!(player.draw, PlayerDraw::PunchMove { .. }),
        "a moving ped uses the moving punch: {:?}",
        player.draw
    );
}

/// The mouse steers the ped: the turn rate is limited by the engine's
/// maximum turn rate (`kMaxTurnSpeed_6FE700`).
#[test]
fn the_mouse_turns_the_ped() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

    // The pointer is to the west (angle 270).
    for _ in 0..120 {
        renderer.update_player(
            PlayerInput {
                aim: Some(270.0),
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let player = renderer.player.as_ref().unwrap();
    assert!(
        (player.angle - 270.0).abs() < 1.0,
        "the ped should face the pointer: {}",
        player.angle
    );
}

/// Walking backwards moves along the facing in the opposite direction.
#[test]
fn player_walks_backwards_along_facing() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

    // Run the walking speed up to the engine's top speed.
    for _ in 0..16 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let y = renderer.player_position().expect("player")[1];

    // Backwards at angle 180 (north) moves south (+y).
    renderer.update_player(
        PlayerInput {
            backward: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    let p = renderer.player_position().expect("player");
    let expected = y + PLAYER_WALK_SPEED * GAME_TICK;
    assert!((p[1] - expected).abs() < 1e-4, "backwards y: {p:?}");
}

/// Walking into a full block must not lift the player onto its roof.  The
/// old code used the raw `ground_z`, which returned the highest block top
/// in the column and teleported the ped up a whole storey.
#[test]
fn player_does_not_climb_a_full_block() {
    let mut map = walkable_flat_map();
    map.columns[20 * 256 + 11] = Some(crate::map::Column {
        height: 3,
        offset: 1,
        block_ids: vec![1, 2],
    });
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 0x03, // field block, top at z = 3
    });

    let mut renderer = test_renderer();
    // Angle 270 faces east (+x).
    renderer.set_player(10.5, 20.5, 2.0, 270.0, PlayerSprites::default(), None);
    for _ in 0..10 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            0.1,
        );
    }

    let p = renderer.player_position().expect("player");
    assert!(
        p[2] < 2.5,
        "player must stay on the pavement, not climb the block: {p:?}"
    );
}

/// A wall bit on the boundary stops the move instead of letting the ped
/// step through (and then up) the block.
#[test]
fn player_stops_at_a_walled_block() {
    let mut map = walkable_flat_map();
    map.columns[20 * 256 + 11] = Some(crate::map::Column {
        height: 3,
        offset: 1,
        block_ids: vec![1, 2],
    });
    map.blocks.push(BlockInfo {
        left: 0x0400, // wall on the west face
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 0x03,
    });

    let mut renderer = test_renderer();
    renderer.set_player(10.5, 20.5, 2.0, 270.0, PlayerSprites::default(), None);
    for _ in 0..10 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            0.1,
        );
    }

    let p = renderer.player_position().expect("player");
    assert!(p[0] < 11.0, "wall at x=11 should stop the ped, got {p:?}");
    assert!((p[2] - 2.0).abs() < 1e-4, "z must not change: {p:?}");
}

/// The ped turns towards the mouse pointer.
///
/// The wanted turn speed is proportional to the angle that is still
/// missing and limited by the engine's maximum turn rate
/// (`kMaxTurnSpeed_6FE700`), so the sprite turns smoothly towards the
/// pointer and stops there.
#[test]
fn the_player_turns_towards_the_mouse() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, PlayerSprites::default(), None);

    // `Ang16` 90 degrees is west (the angle grows from north towards
    // west).
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                aim: Some(90.0),
                ..Default::default()
            },
            &map,
            1.0 / 30.0,
        );
    }
    let angle = renderer.player.as_ref().unwrap().angle;
    assert!(
        (angle - 90.0).abs() < 1.0,
        "the ped should face the pointer: {angle}"
    );

    // The left button steps the ped sideways, it does not turn it.
    renderer.update_player(
        PlayerInput {
            aim: Some(90.0),
            strafe_left: true,
            ..Default::default()
        },
        &map,
        1.0 / 30.0,
    );
    let angle = renderer.player.as_ref().unwrap().angle;
    assert!(
        (angle - 90.0).abs() < 1.0,
        "the mouse steering wins over the strafe: {angle}"
    );
}

/// The mouse position is unprojected onto the ground plane, so the ped
/// faces the way the pointer is.
#[test]
fn the_mouse_aim_follows_the_pointer() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, PlayerSprites::default(), None);
    renderer.camera.center_x = 10.0;
    renderer.camera.center_y = 20.0;
    let screen = screen_rect();
    let centre = screen.center();

    // North of the ped (the screen y axis points down, the world y axis
    // points south).  The engine's `Ang16` counts from the south.
    let north = egui::pos2(centre.x, centre.y - 100.0);
    assert_eq!(renderer.aim_angle(screen, north), Some(180.0));

    // West of the ped.
    let west = egui::pos2(centre.x - 100.0, centre.y);
    let angle = renderer.aim_angle(screen, west).expect("aim");
    assert!((angle - 270.0).abs() < 0.01, "west: {angle}");

    // South of the ped.
    let south = egui::pos2(centre.x, centre.y + 100.0);
    let angle = renderer.aim_angle(screen, south).expect("aim");
    assert!(angle.abs() < 0.01, "south: {angle}");

    // East of the ped.
    let east = egui::pos2(centre.x + 100.0, centre.y);
    let angle = renderer.aim_angle(screen, east).expect("aim");
    assert!((angle - 90.0).abs() < 0.01, "east: {angle}");

    // The pointer on the ped itself: no aim, the facing is kept.
    assert_eq!(renderer.aim_angle(screen, centre), None);
}

/// The player pushes the ped it walks into to the side.
///
/// The engine pushes the ped directly away from the player
/// (`Char::HandlePedCollision_548BD0`); the rebuild pushes it to the
/// side of the player's path, so the player's front is cleared.
#[test]
fn the_player_pushes_a_ped_to_the_side() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped directly east of the player, walking south.
    renderer.peds.push(test_ped(120.9, 120.5, 2.0, 0.0));
    renderer.peds[0].state = 7; // standing still

    // The player walks east into the ped.
    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }

    // The ped was pushed to the side, not along the player's path.
    assert!(
        renderer.peds[0].y > 120.5,
        "the ped was pushed to the side: y = {}",
        renderer.peds[0].y
    );
    assert!(
        (renderer.peds[0].x - 120.9).abs() < 0.05,
        "the ped was not pushed forward: x = {}",
        renderer.peds[0].x
    );
    // The player is not blocked by the ped.
    assert!(
        renderer.player.as_ref().unwrap().x > 121.0,
        "the player walked past the ped: x = {}",
        renderer.player.as_ref().unwrap().x
    );
}

/// The player can jump over a ped.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` skips the collision
/// check while the ped is jumping, so it flies over the pedestrians.
#[test]
fn the_player_can_jump_over_a_ped() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped right in front of the player.
    renderer.peds.push(test_ped(121.0, 120.5, 2.0, 0.0));
    renderer.peds[0].state = 7; // standing still

    renderer.update_player(
        PlayerInput {
            jump: true,
            forward: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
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

    let player = renderer.player.as_ref().unwrap();
    assert!(
        player.x > 121.0,
        "the player flew over the ped: x = {}",
        player.x
    );
    assert!(
        (renderer.peds[0].x - 121.0).abs() < 0.01,
        "the ped was not pushed by the jump: x = {}",
        renderer.peds[0].x
    );
}

/// The player can jump over a parked car.
///
/// The jump ignores the parked cars, so the player flies over them.
#[test]
fn the_player_can_jump_over_a_parked_car() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A car right in front of the player.
    renderer.parked_cars.push(test_car(121.5, 120.5, 0.2, 0.2));

    renderer.update_player(
        PlayerInput {
            jump: true,
            forward: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }

    let player = renderer.player.as_ref().unwrap();
    assert!(
        player.x > 121.7,
        "the player flew over the car: x = {}",
        player.x
    );
}

/// The jump is extended until the player comes down on an open spot.
#[test]
fn the_jump_is_extended_over_a_blocked_spot() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A long car in front of the player: the jump has to fly over it.
    renderer.parked_cars.push(test_car(122.0, 120.5, 0.5, 0.2));

    renderer.update_player(
        PlayerInput {
            jump: true,
            forward: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
    // The jump would end after about 26 ticks, but the player is still
    // over the car.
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
        "the jump is extended while the spot is blocked"
    );

    // The player flies on until it is clear of the car.
    for _ in 0..30 {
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
        "the player landed after the car"
    );
    let player = renderer.player.as_ref().unwrap();
    assert!(
        player.x > 122.5,
        "the player is clear of the car: x = {}",
        player.x
    );
}

/// Landing on a ped pushes that ped to the side.
#[test]
fn landing_on_a_ped_pushes_it_aside() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];

    // First find out where the player comes down.
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let landing = jump_landing_point(&mut renderer, &map);

    // The same jump, with a ped on the landing spot.
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(landing.0, landing.1, 2.0, 0.0));
    renderer.peds[0].state = 7; // standing still

    jump_landing_point(&mut renderer, &map);

    // The repulsion moves the ped to the side over the next ticks.
    for _ in 0..4 {
        renderer.tick_peds(&map);
    }

    assert!(
        (renderer.peds[0].y - landing.1).abs() > 0.001,
        "the ped was pushed to the side: y = {}",
        renderer.peds[0].y
    );
    assert!(
        (renderer.peds[0].x - landing.0).abs() < 0.05,
        "the ped was not pushed forward: x = {}",
        renderer.peds[0].x
    );
}

/// Steps of a walking ped are reported with the floor they are taken on.
#[test]
fn the_steps_of_the_player_are_reported() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);

    let mut steps = Vec::new();
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        steps.extend(renderer.take_footsteps());
    }
    assert!(!steps.is_empty(), "a walking ped takes steps");
    for step in &steps {
        assert!((1..=4).contains(&step.variant), "variant {step:?}");
    }
    // The variants cycle through the four sounds of a step.
    let variants: Vec<u8> = steps.iter().map(|step| step.variant).take(4).collect();
    assert_eq!(variants, vec![1, 2, 3, 4]);
}

/// A fired weapon reports which weapon fired; it is one sound per
/// pull, not per pellet.
#[test]
fn a_weapon_shot_is_reported() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::Shotgun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::Shotgun.index() as i16);
    }
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    let sounds = renderer.take_weapon_sounds();
    assert!(
        sounds.contains(&WeaponSound::Fire(crate::weapons::WeaponType::Shotgun)),
        "a shotgun shot was reported: {sounds:?}"
    );
    // A shotgun fires five pellets but makes one sound.
    assert_eq!(
        sounds
            .iter()
            .filter(|sound| matches!(sound, WeaponSound::Fire(_)))
            .count(),
        1,
        "{sounds:?}"
    );
}

/// A punch that hits a ped reports it; a punch that hits nothing does
/// not.
#[test]
fn a_punch_that_hits_is_reported() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);

    // A punch that hits nothing.
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        !renderer
            .take_weapon_sounds()
            .contains(&WeaponSound::PunchHit),
        "a punch that hits nothing makes no sound"
    );

    // A punch that hits a ped: the hit lands when the animation reaches
    // its contact frame, a few ticks after the button goes down.
    renderer.spawn_pedestrian(&map, 10.55, 10.5, 2.0, 0.0);
    let mut heard = false;
    for _ in 0..40 {
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer
            .take_weapon_sounds()
            .contains(&WeaponSound::PunchHit)
        {
            heard = true;
            break;
        }
        // Keep the ped in range: put it back when it was pushed out.
        if let Some(ped) = renderer.peds.first_mut() {
            ped.x = 10.55;
            ped.y = 10.5;
            ped.dead_timer = 0;
        }
    }
    assert!(heard, "a punch that hits a ped makes a sound");
}

/// A held punch hits once per punch cycle on the logic tick - not on
/// every tick of the contact window, and not per rendered frame.
///
/// The ped is kept in range (cornered): with a check that lands on
/// every tick a held punch would kill it within a third of a second.
/// The punch cycle is eight frames of three ticks (24 ticks), so a held
/// punch lands twice in the first second: once per cycle.
#[test]
fn a_held_punch_hits_once_per_cycle() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.65, 128.5, 2.0, 0.0));

    // Hold the attack for one second of logic ticks (30 ticks).
    for _ in 0..30 {
        renderer.peds[0].x = 128.65;
        renderer.peds[0].y = 128.5;
        renderer.peds[0].dead_timer = 0;
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        renderer.take_weapon_sounds();
    }
    let ped = &renderer.peds[0];
    assert_eq!(
        ped.health, 60,
        "one punch of 20 damage per 24-tick cycle: two in the first second, not a death"
    );
    assert_eq!(ped.dead_timer, 0, "the ped is alive");
}

/// Holding punch and walking through peds punches again per punch,
/// not only on the rising edge of the button.
#[test]
fn holding_punch_punches_again() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);
    renderer.spawn_pedestrian(&map, 10.55, 10.5, 2.0, 0.0);

    let mut hits = 0;
    // A punch cycle is eight frames of three ticks; the hit lands at the
    // contact frame of each cycle.
    for _ in 0..64 {
        // The ped stays in range: put it back when it was pushed out.
        if let Some(ped) = renderer.peds.first_mut() {
            ped.x = 10.55;
            ped.y = 10.5;
            ped.dead_timer = 0;
        }
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        hits += renderer
            .take_weapon_sounds()
            .iter()
            .filter(|sound| **sound == WeaponSound::PunchHit)
            .count();
    }
    assert!(hits >= 2, "more than the first punch: {hits}");
}

/// The punch checks for its hit on every tick of the contact window,
/// not only on the entering tick of the contact frame: the engine runs
/// the close-ped interaction every tick while punching
/// (`Char::CheckCollisionsAndUpdateAnim_54DD70`).  The hit lands once
/// per punch cycle, and a held attack button re-arms it when the
/// animation wraps.
#[test]
fn a_punch_checks_through_its_contact_window_once_per_cycle() {
    use crate::renderer::player::{FrameAnim, PlayerAnim};
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("the player");

    // Frame 2 of the punch: inside the window, and still true on the
    // next tick while no hit has landed yet (the ped may walk in).
    player.anim = PlayerAnim::Punching(FrameAnim { frame: 2, timer: 1 });
    assert!(player.punch_contact_now(), "frame 2 checks for a hit");
    assert!(
        player.punch_contact_now(),
        "frame 2 still checks on the next tick"
    );

    // Once the hit landed, the rest of the cycle does not hit again.
    player.punch_hit_done = true;
    assert!(!player.punch_contact_now(), "a landed hit is not repeated");
    player.anim = PlayerAnim::Punching(FrameAnim { frame: 3, timer: 2 });
    assert!(
        !player.punch_contact_now(),
        "the rest of the cycle stays quiet"
    );

    // The animation wraps (button held): the next cycle checks again.
    player.anim = PlayerAnim::Punching(FrameAnim { frame: 7, timer: 0 });
    assert!(!player.punch_contact_now(), "frame 7 is past the window");
    player.anim = PlayerAnim::Punching(FrameAnim { frame: 0, timer: 0 });
    assert!(player.punch_contact_now(), "the wrapped cycle checks again");
}
