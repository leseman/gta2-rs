//! The sweep of the movement of a car.
//!
//! The engine does not move a car in one go and ask afterwards whether it
//! hit something: it moves the car in small steps and asks after every
//! step, so a car that drives fast does not drive through a thin obstacle.
//! When a step hits something, the engine looks for the exact moment of
//! the collision (three steps of bisection) and leaves the car just before
//! it (`CarPhysics::StepMovementAndCollisions_55E470`).
//!
//! * `CarPhysics::ComputeRequiredSweepSteps_55A6A0` - how many steps the
//!   sweep needs: the car moves at most its own smallest dimension in one
//!   step and turns at most 45 degrees;
//! * `CarPhysics::SweepTestMovementForCollision_55C3B0` - the sweep;
//! * `CarPhysics::BinarySearchCollisionTime_55C560` - the three steps of
//!   bisection that find the moment of the collision;
//! * `CarPhysics::ReplayAndDispatchCollision_55D290` - the car is left at
//!   the last free step of the movement.
//!
//! The movement of a car is linear - the velocity of the car and its
//! rotation - so the rebuild does not move the car again and again: it puts
//! the car at the part of the movement it is asked about.

use crate::cars::physics::angle_delta;
use crate::cars::CarPhysics;
use crate::map::GmpMap;

use super::car::{car_collision_blocks, Blocked, CarBox};
use super::traffic::ParkedCarSprite;

/// `CarPhysics::ComputeRequiredSweepSteps_55A6A0`: how many steps the
/// sweep of the movement needs.
///
/// The car moves at most its own smallest dimension in one step
/// (`Car::GetMinDimension_43A5B0`) and turns at most 45 degrees
/// (`kAng45_6FE058`, `Ang16::NormalizeAngleDeltaScaled_405B60`).  The
/// engine takes the larger of the two.
pub(in crate::renderer) fn required_sweep_steps(
    distance: f32,
    turn: f32,
    min_dimension: f32,
) -> f32 {
    let by_distance = distance / min_dimension;
    let by_turn = turn.abs() / 45.0;
    by_distance.max(by_turn)
}

/// `Car::GetMinDimension_43A5B0`: the smallest dimension of the car, in
/// tiles.
///
/// The engine asks the style file for the width and the length of the
/// footprint of the car (`CARI`) and takes the smaller of them.  The
/// rebuild keeps the half extents of the footprint, so the smallest
/// dimension is twice the smaller half extent.
pub(in crate::renderer) fn min_dimension(half_w: f32, half_h: f32) -> f32 {
    2.0 * half_w.min(half_h)
}

/// `CarPhysics::SweepTestMovementForCollision_55C3B0` with
/// `CarPhysics::BinarySearchCollisionTime_55C560`.
///
/// `physics` is the car after its step - the movement of the tick is done -
/// and `old` is the place of the car before the movement.  When the car
/// hits something, it is left at the part of the movement just before the
/// collision and the collision is returned; when it hits nothing, the car
/// stays at the end of its movement and `None` is returned.
pub(in crate::renderer) fn sweep_movement(
    cars: &[ParkedCarSprite],
    map: &GmpMap,
    index: usize,
    physics: &mut CarPhysics,
    old: CarBox,
) -> Option<Blocked> {
    let dx = physics.x - old.x;
    let dy = physics.y - old.y;
    let turn = angle_delta(old.angle, physics.theta);
    let steps = required_sweep_steps(
        dx.abs().max(dy.abs()),
        turn,
        min_dimension(old.half_w, old.half_h),
    );

    // The last part of the movement that was free and the first part that
    // hit something.
    let mut free = 0.0;
    let mut hit: Option<(f32, Blocked)> = None;

    if steps > 1.0 {
        let step_size = 1.0 / steps;
        // `movement.ToInt()`: the engine does the whole steps of the sweep
        // and tests the whole movement after them.
        for step in 1..=steps as i32 {
            let fraction = step_size * step as f32;
            place_at(physics, &old, dx, dy, turn, fraction);
            if let Some(blocked) = collision_at(cars, map, index, &old, physics) {
                hit = Some((fraction, blocked));
                break;
            }
            free = fraction;
        }
    }

    if hit.is_none() {
        // The engine always tests the whole movement.
        place_at(physics, &old, dx, dy, turn, 1.0);
        if let Some(blocked) = collision_at(cars, map, index, &old, physics) {
            hit = Some((1.0, blocked));
        } else {
            free = 1.0;
        }
    }

    let (mut hit_fraction, blocked) = hit?;

    // `CarPhysics::BinarySearchCollisionTime_55C560`: three steps of
    // bisection between the last free part of the movement and the first
    // part that hit something.
    for _ in 0..3 {
        let middle = (free + hit_fraction) / 2.0;
        place_at(physics, &old, dx, dy, turn, middle);
        if collision_at(cars, map, index, &old, physics).is_some() {
            hit_fraction = middle;
        } else {
            free = middle;
        }
    }

    // The car stops just before the collision
    // (`CarPhysics::ReplayAndDispatchCollision_55D290`: the car is left at
    // the last free part of the movement).
    place_at(physics, &old, dx, dy, turn, free);
    Some(blocked)
}

/// Put the car at a part of its movement.
///
/// The engine restores the saved state of the car and moves it again for
/// every step of the sweep (`save_physics_state`,
/// `CarPhysics::ApplyMovementStep_560F20`).
fn place_at(physics: &mut CarPhysics, old: &CarBox, dx: f32, dy: f32, turn: f32, fraction: f32) {
    physics.x = old.x + dx * fraction;
    physics.y = old.y + dy * fraction;
    physics.theta = (old.angle + turn * fraction).rem_euclid(360.0);
}

/// What does the car hit at its place?
///
/// `CarPhysics::TestCollision_55C150`: the walls of the map
/// (`Sprite::CheckSpriteMovementRegion_5A2500`) and the other sprites of
/// the world (`Sprite::QuerySpriteCollision`).
fn collision_at(
    cars: &[ParkedCarSprite],
    map: &GmpMap,
    index: usize,
    old: &CarBox,
    physics: &CarPhysics,
) -> Option<Blocked> {
    let new = CarBox {
        x: physics.x,
        y: physics.y,
        angle: physics.theta,
        z: physics.z,
        half_w: old.half_w,
        half_h: old.half_h,
    };
    match car_collision_blocks(cars, map, index, *old, new) {
        Blocked::Nothing => None,
        blocked => Some(blocked),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The sweep needs a step for every part of the smallest dimension of
    /// the car and a step for every 45 degrees of the turn.
    #[test]
    fn the_number_of_steps_follows_the_car_and_its_turn() {
        // A car of 1 tile moves 2 tiles: two steps.
        assert_eq!(required_sweep_steps(2.0, 0.0, 1.0), 2.0);
        // A car that turns 90 degrees needs two steps, even when it does
        // not move at all.
        assert_eq!(required_sweep_steps(0.0, 90.0, 1.0), 2.0);
        // The larger of the two wins.
        assert_eq!(required_sweep_steps(3.0, 90.0, 1.0), 3.0);
        // A car that moves less than its smallest dimension needs no step.
        assert_eq!(required_sweep_steps(0.5, 10.0, 1.0), 0.5);
    }

    /// The smallest dimension of a car is the smaller of its width and its
    /// length.
    #[test]
    fn the_smallest_dimension_of_a_car_is_the_smaller_one() {
        assert_eq!(min_dimension(0.25, 0.5), 0.5);
        assert_eq!(min_dimension(0.5, 0.25), 0.5);
    }
}
