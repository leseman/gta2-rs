//! The tests of the jump and the fall of the player.

use super::common::*;
use crate::renderer::peds::{ShoveOutcome, Shoved};
use crate::renderer::player::{
    jump_scale, JumpAnim, PlayerAnim, PlayerDraw, GAME_TICK, JUMP_SCALE_PEAK, PLAYER_WALK_SPEED,
};
use crate::renderer::*;

/// The jump is edge triggered: `Player::DoPedControlInputs_566C80` only
/// jumps on the rising edge of the jump bit, and
/// `Char::DoJump_5454D0` ignores a second press while airborne.
#[test]
fn jump_starts_on_the_press_edge_and_is_ignored_in_mid_air() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    assert!(!renderer.player_is_jumping());

    // The press edge starts the jump.
    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
    assert!(renderer.player_is_jumping());

    // Holding the button down must not restart the jump.
    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
    assert!(renderer.player_is_jumping());
}

/// The jump animation runs on the engine's 30 Hz logic tick
/// (`Game::GetFrameDurationMs_4B8BB0` returns 33 ms), not on every
/// rendered frame.
#[test]
fn jump_animation_advances_on_the_30hz_logic_tick() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        0.016,
    );
    assert_eq!(
        renderer.player.as_ref().unwrap().anim,
        PlayerAnim::Jumping(JumpAnim {
            frame: 0,
            timer: 0,
            scale_counter: 0,
            scale: 1.0,
            extend: 0,
        }),
        "the jump starts on frame 0"
    );

    // A frame that is shorter than the logic tick does not advance it.
    renderer.tick_accum = 0.0;
    renderer.update_player(PlayerInput::default(), &map, 0.01);
    assert!(
        matches!(
            renderer.player.as_ref().unwrap().anim,
            PlayerAnim::Jumping(_)
        ),
        "the animation must not advance between logic ticks"
    );

    // One full logic tick advances the frame timer.
    renderer.tick_accum = 0.0;
    renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    assert_eq!(
        renderer.player.as_ref().unwrap().anim,
        PlayerAnim::Jumping(JumpAnim {
            frame: 0,
            timer: 1,
            scale_counter: 1,
            scale: jump_scale(1),
            extend: 0,
        }),
        "one logic tick bumps the frame timer"
    );
}

/// The whole jump: eight animation frames plus the landing, after which
/// the ped stands again.
#[test]
fn jump_runs_through_its_frames_and_lands() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        0.016,
    );

    // Step the game in 30 Hz logic ticks and record the drawn frame.
    let mut frames = Vec::new();
    for _ in 0..40 {
        renderer.tick_accum = 0.0;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player.as_ref().expect("player");
        frames.push(match player.draw {
            PlayerDraw::Standing { .. } => None,
            PlayerDraw::Walk { frame } => Some(frame),
            PlayerDraw::Run { frame } => Some(frame),
            PlayerDraw::WalkWeapon { frame } => Some(frame),
            PlayerDraw::RunWeapon { frame } => Some(frame),
            PlayerDraw::Fire { frame } => Some(frame),
            PlayerDraw::Jump { frame, .. } => Some(frame),
            PlayerDraw::Fall { frame } => Some(frame),
            PlayerDraw::Punch { frame } => Some(frame),
            PlayerDraw::PunchMove { frame } => Some(frame),
            PlayerDraw::EnterCar { frame } => Some(frame),
            PlayerDraw::ExitCar { frame } => Some(frame),
            PlayerDraw::Knockdown { frame, .. } => Some(frame),
            PlayerDraw::Corpse { .. } => None,
            PlayerDraw::Electrocuted { frame } => Some(frame),
        });
    }

    // The jump frames run 0..7 and are followed by the landing, which
    // reuses the last jump frame's art (`baseId + 23`).  The engine
    // draws a frame for `frame_delay + 1` ticks.
    assert_eq!(
        frames[0..9],
        [
            Some(0),
            Some(0),
            Some(0),
            Some(1),
            Some(1),
            Some(1),
            Some(2),
            Some(2),
            Some(2),
        ],
        "each frame is shown for `frame_delay + 1` ticks"
    );
    // Frame 5 is shown for four ticks (its delay is 3).
    assert_eq!(
        frames[15..19],
        [Some(5), Some(5), Some(5), Some(5)],
        "the apex frame is shown for `frame_delay + 1` ticks"
    );
    // The landing shows the last jump frame's art.
    assert_eq!(frames[25], Some(7));
    // And then the ped stands again.
    assert_eq!(frames[26], None, "the ped stands after landing");
    assert!(!renderer.player_is_jumping());
}

/// `Sprite::ApplyScaleToDimensions_59E4C0`: the ped grows while it rises
/// and shrinks again on the way down, which is what makes the flat
/// top-down jump readable.
#[test]
fn jump_scales_the_ped_up_and_back_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        0.016,
    );

    let mut scales = Vec::new();
    for _ in 0..30 {
        renderer.tick_accum = 0.0;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player.as_ref().expect("player");
        scales.push(match player.draw {
            PlayerDraw::Standing { .. } => 1.0,
            PlayerDraw::Walk { .. } => 1.0,
            PlayerDraw::Run { .. } => 1.0,
            PlayerDraw::WalkWeapon { .. } => 1.0,
            PlayerDraw::RunWeapon { .. } => 1.0,
            PlayerDraw::Fire { .. } => 1.0,
            PlayerDraw::Jump { scale, .. } => scale,
            PlayerDraw::Fall { .. } => 1.0,
            PlayerDraw::Punch { .. } => 1.0,
            PlayerDraw::PunchMove { .. } => 1.0,
            PlayerDraw::EnterCar { .. } => 1.0,
            PlayerDraw::ExitCar { .. } => 1.0,
            PlayerDraw::Knockdown { .. } => 1.0,
            PlayerDraw::Corpse { .. } => 1.0,
            PlayerDraw::Electrocuted { .. } => 1.0,
        });
    }

    // The scale counter is reset on frame 0 and pinned to 12 on frame 5.
    assert!((scales[0] - jump_scale(1)).abs() < 1e-6, "{scales:?}");
    assert!((scales[15] - jump_scale(13)).abs() < 1e-6, "{scales:?}");
    // The apex is the biggest scale of the jump.
    let peak = scales.iter().cloned().fold(0.0f32, f32::max);
    assert!(
        (peak - jump_scale(JUMP_SCALE_PEAK)).abs() < 0.02,
        "the jump peaks around the apex scale: {scales:?}"
    );
    // And it shrinks again towards the landing.
    assert!(
        scales[24] < scales[15],
        "the ped shrinks again on the way down: {scales:?}"
    );
}

/// `Char::DoJump_5454D0` gives the ped the jump speed
/// (`gRunOrJumpSpeed_6FD7D0` = 4/64 of a tile per logic tick), so a
/// jump carries the player forward along its facing.
#[test]
fn jump_carries_the_player_forward() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 180.0, jumping_player_sprites(), None);

    let start = renderer.player_position().expect("player");
    renderer.update_player(
        PlayerInput {
            jump: true,
            ..Default::default()
        },
        &map,
        0.01,
    );
    let end = renderer.player_position().expect("player");

    // Angle 180 faces north (-y).
    assert!(
        end[1] < start[1],
        "a jumping ped moves along its facing: {start:?} -> {end:?}"
    );
    let moved = (start[1] - end[1]).abs();
    assert!(
        (moved - PLAYER_WALK_SPEED * 0.01).abs() < 1e-4,
        "the jump uses the engine's jump speed: moved {moved}"
    );
}

/// Walking off a ledge makes the ped fall (`Char::state_0_54DDF0`).
///
/// The engine looks 3/16 of a tile ahead of the ped: when there is no
/// ground there the ped starts to fall.
#[test]
fn the_ped_falls_when_it_walks_off_a_ledge() {
    let map = platform_map(2, &[(11, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, PlayerSprites::default(), None);

    // `Ang16` 90 faces east (+x), towards the hole.
    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player_is_falling() {
            break;
        }
    }
    assert!(
        renderer.player_is_falling(),
        "the ped should fall into the hole"
    );
    let z_before = renderer.player_position().unwrap()[2];

    // The fall: the ped drops and lands on the ground below.
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let p = renderer.player_position().expect("player");
    assert!(!renderer.player_is_falling(), "the ped should have landed");
    assert!(p[2] < z_before, "the ped should have dropped: {p:?}");
    assert!(p[0] > 10.5, "the ped keeps drifting forward: {p:?}");
}

/// A jump only ends in a fall when the other side is not reached
/// (`Char::state_0_54DDF0`: "A jumping ped only starts falling once the
/// jump is over").
#[test]
fn a_jump_only_falls_when_the_other_side_is_not_reached() {
    // One tile wide: the jump carries the ped 1.6 tiles, so it lands.
    let map = platform_map(2, &[(11, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, PlayerSprites::default(), None);
    renderer.update_player(
        PlayerInput {
            forward: true,
            jump: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(renderer.player_is_jumping(), "the ped should jump");
    for _ in 0..40 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let p = renderer.player_position().expect("player");
    assert!(
        !renderer.player_is_falling(),
        "the jump reached the other side: {p:?}"
    );
    assert!(p[0] > 11.0, "the ped should have crossed the hole: {p:?}");

    // Three tiles wide: the jump does not reach the other side.
    let map = platform_map(2, &[(11, 10), (12, 10), (13, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, PlayerSprites::default(), None);
    renderer.update_player(
        PlayerInput {
            forward: true,
            jump: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    for _ in 0..40 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    assert!(
        renderer.player_is_falling(),
        "the jump did not reach the other side"
    );
}

/// The damage of a fall grows with the height of the drop.
#[test]
fn the_fall_damage_grows_with_the_height() {
    use crate::renderer::player::fall_damage;

    // A jump and a kerb do not hurt.
    assert_eq!(fall_damage(0.0), 0);
    assert_eq!(fall_damage(0.5), 0);
    assert_eq!(fall_damage(1.0), 0);
    // Every tile over the safe height costs 25 health.
    assert_eq!(fall_damage(2.0), 25);
    assert_eq!(fall_damage(3.0), 50);
    assert_eq!(fall_damage(4.0), 75);
    // The highest fall of the map - from the roof of the tallest building
    // to the street - is five tiles, and it is fatal.
    assert_eq!(fall_damage(5.0), 100);
    assert_eq!(fall_damage(20.0), 475);
}

/// The launch of a blast hurts the landing (**a rebuild extension**,
/// `Player::tick_shove`): the drop from the highest point of the flight
/// goes through the same `fall_damage` as a fall off a ledge.  The high
/// launch of the blast (the inner force, 0.3) rises about 4.35 tiles and
/// costs the player its drop; the low launch (the mid force, 0.1) rises
/// 0.45 tiles - less than the safe height - and hurts nothing.
#[test]
fn the_launch_of_a_blast_hurts_the_landing() {
    let map = walkable_flat_map();
    let ground = map.ground_z(128.5, 128.5).expect("the ground");

    // The high launch: the player flies up and lands on the street.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, ground, 0.0, jumping_player_sprites(), None);
    renderer.player_mut().expect("player").shoved =
        Some(Shoved::new(0.0, 0.0, 0.3, ShoveOutcome::Down, false));
    for _ in 0..100 {
        renderer.player_mut().expect("player").tick_shove(&map);
        if renderer.player().expect("player").shoved.is_none() {
            break;
        }
    }
    let player = renderer.player().expect("player");
    assert!(player.shoved.is_none(), "the player landed");
    assert!(player.health() < 100, "the drop from the launch hurt");
    assert!(player.health() > 0, "the player survived the drop");

    // The low launch: the flight stays under the safe height.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, ground, 0.0, jumping_player_sprites(), None);
    renderer.player_mut().expect("player").shoved =
        Some(Shoved::new(0.0, 0.0, 0.1, ShoveOutcome::Down, false));
    for _ in 0..100 {
        renderer.player_mut().expect("player").tick_shove(&map);
        if renderer.player().expect("player").shoved.is_none() {
            break;
        }
    }
    let player = renderer.player().expect("player");
    assert!(player.shoved.is_none(), "the player landed");
    assert_eq!(player.health(), 100, "the low launch hurts nothing");
}

/// A fall from a height hurts the player.
#[test]
fn a_fall_hurts_the_player() {
    // The platform is at level 4 (z = 5.0) and the street below it is at
    // level 1 (z = 2.0), so the drop is three tiles.
    let map = platform_map(4, &[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 5.0, 90.0, jumping_player_sprites(), Some(&map));
    assert_eq!(renderer.player().expect("player").health(), 100);

    // The ped walks off the ledge and falls.
    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player_is_falling() {
            break;
        }
    }
    assert!(renderer.player_is_falling(), "the ped should fall");
    for _ in 0..120 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player_is_falling() {
            break;
        }
    }
    assert!(!renderer.player_is_falling(), "the ped should have landed");
    assert_eq!(
        renderer.player().expect("player").health(),
        50,
        "a drop of three tiles costs 50 health"
    );
}

/// A small fall does not hurt the player.
#[test]
fn a_small_fall_does_not_hurt_the_player() {
    // The platform is at level 2 (z = 3.0) and the street below it is at
    // level 1 (z = 2.0), so the drop is one tile.
    let map = platform_map(2, &[(11, 10), (12, 10), (13, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player_is_falling() {
            break;
        }
    }
    assert!(renderer.player_is_falling(), "the ped should fall");
    for _ in 0..120 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player_is_falling() {
            break;
        }
    }
    assert!(!renderer.player_is_falling(), "the ped should have landed");
    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "a drop of one tile does not hurt"
    );
}

/// A fall from a great height kills the player.
///
/// The platform is at level 6 (z = 7.0) - the highest level the map
/// allows - and the street below it is at level 1 (z = 2.0), so the drop
/// is five tiles: the biggest fall of a map, and it is fatal.
#[test]
fn a_fatal_fall_kills_the_player() {
    let map = platform_map(
        6,
        &[(11, 10), (12, 10), (13, 10), (14, 10), (15, 10), (16, 10)],
    );
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 7.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player_is_falling() {
            break;
        }
    }
    assert!(renderer.player_is_falling(), "the ped should fall");
    for _ in 0..200 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player_is_falling() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the drop of five tiles is fatal"
    );
}

/// The fall animation runs through the engine's seventeen frames.
#[test]
fn the_fall_animation_runs_through_its_frames() {
    let map = platform_map(2, &[(11, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, jumping_player_sprites(), None);
    for _ in 0..20 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player_is_falling() {
            break;
        }
    }
    assert!(renderer.player_is_falling());

    let mut frames = Vec::new();
    for _ in 0..40 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player.as_ref().expect("player");
        frames.push(match player.draw {
            PlayerDraw::Fall { frame } => Some(frame),
            _ => None,
        });
    }
    // The first frames of the fall animation, one every two ticks.
    assert_eq!(
        &frames[..6],
        &[Some(0), Some(0), Some(1), Some(1), Some(2), Some(2)]
    );
    // The animation never runs past the last frame.
    assert!(frames.iter().flatten().all(|f| *f <= 16), "{frames:?}");
}
