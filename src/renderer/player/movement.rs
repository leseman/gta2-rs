//! The movement of the player: the speeds, the collision and the fall.

use super::anim::{FallAnim, FrameAnim, PlayerAnim, PlayerDraw};
use super::peds::{ped_blocks_move_index, ped_repulsion_angle, set_ped_repulsion};
use super::*;

/// The player's forward speed in tiles per second.
///
/// The player's ped is moved by `Char::state_0_54DDF0`, which ramps
/// `Char::field_38_velocity` up to `field_3C_run_or_jump_speed` =
/// `gRunOrJumpSpeed_6FD7D0` = `Fix16(4) * Fix16(1/64)`, i.e. 4/64 of a tile
/// per logic tick: 1.875 tiles/s at 30 Hz.  The same constant drives the
/// jump - `Char::DoJump_5454D0` sets the very same velocity.
pub(in crate::renderer) const PLAYER_WALK_SPEED: f32 = (4.0 / 64.0) / GAME_TICK;

/// Acceleration of the walking speed, in tiles per second squared.
///
/// `Char::state_0_54DDF0` raises the velocity by `kFpOne256th_6FD99C`
/// (1/256 of a tile) per logic tick.  The velocity itself is a distance per
/// tick, so the per-second acceleration is 1/256 tile per tick per tick,
/// i.e. 1/256 / tick^2: the ped needs 16 ticks (0.53 s) to reach the full
/// walking speed.
pub(in crate::renderer) const PLAYER_SPEED_ACCEL: f32 = (1.0 / 256.0) / (GAME_TICK * GAME_TICK);

/// Maximum turn rate in degrees per second.
///
/// `Player::HandleControls_5668D0` clamps `field_8_turn_speed` to
/// `kMaxTurnSpeed_6FE700` = 48 `Ang16` per logic tick.  `Ang16` counts 1440
/// units per full circle, so 48 `Ang16` are 12 degrees per tick.
pub(in crate::renderer) const PLAYER_TURN_SPEED: f32 = 48.0 * 0.25 / GAME_TICK;

/// How fast the mouse steering turns towards the pointer, in degrees per
/// second and degree of angle.
///
/// The wanted turn speed is the missing angle times this factor, limited by
/// [`PLAYER_TURN_SPEED`]: a 90 degree error turns at the engine's maximum
/// rate.
pub(in crate::renderer) const PLAYER_AIM_GAIN: f32 = 4.0;

/// The angle the mouse steering ignores, in degrees.
///
/// A dead zone keeps a jittery mouse from making the sprite twitch.
pub(in crate::renderer) const PLAYER_AIM_DEAD_ZONE: f32 = 0.5;

/// The speed above which the ped runs instead of walking, in tiles per
/// second.
///
/// `k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per logic tick;
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` picks
/// `Char_Anim_state::Running_1` above it and `Char_Anim_state::Walking_0`
/// below it.
pub(in crate::renderer) const PLAYER_RUN_SPEED: f32 = (1.0 / 32.0) / GAME_TICK;

/// How far one sideways step goes, in tiles.
///
/// The step is a rebuild extension (the notes §25): the original game has
/// no such move.  A quarter of a tile is about the width of the ped.
pub(in crate::renderer) const PLAYER_STRAFE_STEP: f32 = 0.25;

/// How fast the ped side-steps, in tiles per second.
///
/// The engine's walking speed is the threshold between
/// `Char_Anim_state::Walking_0` and `Char_Anim_state::Running_1`
/// (`k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick), so the
/// ped plays its *walk* animation while it steps.
pub(in crate::renderer) const PLAYER_STRAFE_SPEED: f32 = PLAYER_RUN_SPEED;

/// How much the vertical speed grows per logic tick while falling.
///
/// `kFpPoint01_6FD9A0` (1/100 of a tile) - the engine's fall acceleration.
pub(in crate::renderer) const FALL_Z_ACCEL: f32 = 0.01;

/// The maximum vertical speed while falling, in tiles per logic tick.
///
/// `kFpPoint1_6FD824` (a tenth of a tile).
pub(in crate::renderer) const FALL_Z_SPEED_MAX: f32 = 0.1;

/// How close to the ground the ped has to be to land, in tiles.
///
/// The engine lands the ped when its height is within
/// `kFP16Eighth_6FDB04` (an eighth) above the ground.
pub(in crate::renderer) const FALL_LANDING_HEIGHT: f32 = 0.125;

/// The drop of a fall that does no damage, in tiles.
///
/// A step down and the jump are free: the jump is about a tile high, so
/// the jump and the kerbs never hurt.  The engine's own numbers for the
/// fall damage are not known (the fall animation has the frames 10 to 13
/// for the "took damage" art and the frames 14 to 16 for the "lethal
/// fall" art, but the damage itself is not in the notes), so the rebuild
/// picks its own values here.
pub(in crate::renderer) const FALL_SAFE_HEIGHT: f32 = 1.0;

/// The damage of a fall per tile over [`FALL_SAFE_HEIGHT`].
///
/// The lowest ground of a map is the street on the level 1 (the level 0 is
/// the sea, see the notes §28.6) and the highest is the roof on the level
/// 6, so the biggest fall of a map is five tiles - and it is fatal: the
/// damage reaches the maximum health of 100.
pub(in crate::renderer) const FALL_DAMAGE_PER_TILE: u32 = 25;

/// The damage of a fall of the given height.
///
/// The height is the drop in tiles - the distance between the place the
/// ped fell from and the place they land on.
pub(in crate::renderer) fn fall_damage(height: f32) -> u32 {
    if height <= FALL_SAFE_HEIGHT {
        return 0;
    }
    ((height - FALL_SAFE_HEIGHT) * FALL_DAMAGE_PER_TILE as f32).round() as u32
}

/// A sideways step (rebuild extension, the notes §25).
///
/// The left and right buttons make the ped step to the side of its
/// facing.  A press always covers a full step, even when the button is
/// released right away; holding it keeps the ped side-stepping.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct StepState {
    /// The direction of the step.
    pub(in crate::renderer) direction: (f32, f32),
    /// The distance the step still has to cover, in tiles.
    pub(in crate::renderer) remaining: f32,
}

/// Moves the player out of the parked car it landed on.
///
/// The jump ignores the parked cars, so the player can come down on top of
/// one.  The engine slides the ped along the obstacle it collided with
/// (`Char::ContinueMovementAfterCollision_54B8F0`); the rebuild moves the
/// player to the closest spot next to the car.
pub(in crate::renderer) fn push_player_out_of_car(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    peds: &[Ped],
    player: &mut Player,
) -> bool {
    let Some(car) = cars.iter().find(|car| {
        (player.x - car.x).abs() < car.half_w
            && (player.y - car.y).abs() < car.half_h
            && player.z >= car.z
            && player.z < car.z + 1.0
    }) else {
        return false;
    };
    // The closest way out of the box: the side the player is nearest to.
    let dx = (player.x - car.x) / car.half_w;
    let dy = (player.y - car.y) / car.half_h;
    let (mut nx, mut ny) = (player.x, player.y);
    if dx.abs() > dy.abs() {
        nx = if player.x >= car.x {
            car.x + car.half_w
        } else {
            car.x - car.half_w
        };
    } else {
        ny = if player.y >= car.y {
            car.y + car.half_h
        } else {
            car.y - car.half_h
        };
    }
    // A small margin, so the player is really outside the box.
    nx += if nx > player.x { 0.05 } else { -0.05 };
    ny += if ny > player.y { 0.05 } else { -0.05 };
    if map.wall_blocks_move(player.x, player.y, nx, ny, player.z) {
        return false;
    }
    if cars_block_move_index(cars, nx, ny, player.z).is_some() {
        return false;
    }
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    if ped_blocks_move_index(&positions, None, nx, ny, player.z).is_some() {
        return false;
    }
    player.x = nx;
    player.y = ny;
    true
}

/// Handles the player's landing.
///
/// `Char::HandlePedCollision_548BD0`: the ped that is in the way when the
/// player lands is pushed aside.  The rebuild pushes it to the side (see
/// [`ped_repulsion_angle`]), so the player's front is clear.
pub(in crate::renderer) fn land_player(
    map: &GmpMap,
    peds: &mut [Ped],
    cars: &[ParkedCarSprite],
    player: &mut Player,
) {
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    if let Some(index) = ped_blocks_move_index(&positions, None, player.x, player.y, player.z) {
        let (sin, cos) = player.angle.to_radians().sin_cos();
        let angle = ped_repulsion_angle(map, peds, index, (sin, cos), cars, (player.x, player.y));
        set_ped_repulsion(&mut peds[index], angle);
    }
    push_player_out_of_car(map, cars, peds, player);
}

/// Whether the player may occupy the destination at its current feet height.
///
/// Wall and diagonal checks come first, then the ground query: the
/// destination must have a walkable surface within the step-up limit.
///
/// `need_ground` is false for a jump: the engine's jump is a leap over
/// gaps, so the ped moves on even when there is nothing below it (and
/// falls afterwards if it does not reach the other side).
///
/// `cars` are the parked cars: a car blocks the way, like the walls do
/// (`Char::HandleGenericCollision_54A530` restores the position of a ped
/// that walks into a car).  The jump passes the cars, so it calls this
/// function with an empty list.
pub(in crate::renderer) fn can_move(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    from_x: f32,
    from_y: f32,
    to_x: f32,
    to_y: f32,
    z: f32,
    need_ground: bool,
) -> bool {
    if map.wall_blocks_move(from_x, from_y, to_x, to_y, z) {
        return false;
    }
    if cars_block_move_index(cars, to_x, to_y, z).is_some() {
        return false;
    }
    if !need_ground {
        return true;
    }
    // Check if there's ground at the target position within step-up range.
    // The original engine allows stepping up onto ground that is up to
    // MAX_STEP_UP above the current z.
    if let Some(target_z) = map.ground_z_near(to_x, to_y, z) {
        // Target ground is within step-down range (always allowed)
        // or within step-up range (MAX_STEP_UP above current z)
        return target_z <= z + crate::map::MAX_STEP_UP + 1e-4;
    }
    // No ground at target within step-up range
    false
}

/// Try a full move, then each axis on its own, so the player slides along a
/// wall instead of stopping dead when walking diagonally into it.
pub(in crate::renderer) fn try_move(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
) -> (f32, f32) {
    try_move_with_ground(map, cars, x, y, z, dx, dy, true)
}

/// [`try_move`] without the ground check (the jump).
#[allow(clippy::too_many_arguments)]
pub(in crate::renderer) fn try_move_with_ground(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
    need_ground: bool,
) -> (f32, f32) {
    let clamp = |v: f32| v.clamp(0.0, 255.999);
    let nx = clamp(x + dx);
    let ny = clamp(y + dy);
    if can_move(map, cars, x, y, nx, ny, z, need_ground) {
        return (nx, ny);
    }
    if dx != 0.0 {
        let sx = clamp(x + dx);
        if can_move(map, cars, x, y, sx, y, z, need_ground) {
            return (sx, y);
        }
    }
    if dy != 0.0 {
        let sy = clamp(y + dy);
        if can_move(map, cars, x, y, x, sy, z, need_ground) {
            return (x, sy);
        }
    }
    (x, y)
}

/// Whether the ped has nothing to stand on and starts to fall.
///
/// `Char::state_0_54DDF0` looks at the block under the ped and 3/16 of a
/// tile ahead of it (in the direction it faces): when both are air the ped
/// is over a hole and falls.  The level checked is the one below the ped
/// when its height is integral, otherwise the one it is in (a ped on a
/// slope).
pub(in crate::renderer) fn falls_ahead(
    map: &GmpMap,
    x: f32,
    y: f32,
    z: f32,
    direction: (f32, f32),
) -> bool {
    let level = if (z - z.floor()).abs() < 1e-4 {
        z.floor() as i32 - 1
    } else {
        z.floor() as i32
    };
    // The ground under the ped: without it the ped is over a hole.
    if map.has_ground_at(x.floor() as i32, y.floor() as i32, level) {
        return false;
    }
    // And 3/16 of a tile ahead of it, in the direction the ped walks.
    let ahead_x = (x + direction.0 * 3.0 / 16.0).floor() as i32;
    let ahead_y = (y + direction.1 * 3.0 / 16.0).floor() as i32;
    !map.has_ground_at(ahead_x, ahead_y, level)
}

/// One logic tick of the fall (`Char::state_8_5520A0`).
///
/// The ped keeps drifting forward with the speed it was walking with, its
/// vertical speed grows by 1/100 of a tile per tick (up to a tenth) and the
/// ped lands when it is within an eighth of a tile above the ground.
pub(in crate::renderer) fn fall_step(map: &GmpMap, cars: &[ParkedCarSprite], player: &mut Player) {
    let Some(fall) = player.fall else {
        return;
    };
    // The ped keeps drifting forward with the speed it was walking with.
    let nx = player.x + fall.direction.0 * fall.speed;
    let ny = player.y + fall.direction.1 * fall.speed;
    if !map.wall_blocks_move(player.x, player.y, nx, ny, player.z)
        && cars_block_move_index(cars, nx, ny, player.z).is_none()
    {
        player.x = nx;
        player.y = ny;
    }
    let ground_z = map.ground_z_below(player.x, player.y, player.z);
    if player.z < ground_z || player.z >= ground_z + FALL_LANDING_HEIGHT {
        // Still falling: speed up.
        let z_speed = (fall.z_speed + FALL_Z_ACCEL).min(FALL_Z_SPEED_MAX);
        player.z -= z_speed;
        player.fall = Some(FallState { z_speed, ..fall });
    } else {
        // Landed.
        player.z = ground_z;
        player.fall = None;
        player.anim = PlayerAnim::Standing(FrameAnim::new());
        player.draw = PlayerDraw::Standing { frame: 0 };
        // The fall hurts: the damage depends on the height of the drop.
        // The armour does not help against a fall (the notes §28.5).
        let drop = player.fall_start_z - ground_z;
        let damage = fall_damage(drop);
        if damage > 0 {
            player.take_fall_damage(damage);
        }
    }
}

impl Player {
    /// Start falling (`Char::state_0_54DDF0`).
    ///
    /// The engine switches to `Char_Anim_state::Normal_Fall_11` and keeps
    /// the horizontal speed the ped was walking with.
    pub(in crate::renderer) fn start_fall(&mut self, direction: (f32, f32)) {
        if self.is_falling() {
            return;
        }
        self.anim = PlayerAnim::Falling(FallAnim { frame: 0, timer: 0 });
        // The height the ped fell from: the damage of the fall depends on
        // the drop to the ground it lands on.
        self.fall_start_z = self.z;
        self.fall = Some(FallState {
            z_speed: 0.0,
            // The engine's velocities are distances per logic tick, so the
            // walking speed (tiles per second) is scaled down.
            speed: self.speed * GAME_TICK,
            direction,
        });
    }
}
