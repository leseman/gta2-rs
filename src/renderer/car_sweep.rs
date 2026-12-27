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
//!   the last free step of the movement and the crash is dispatched;
//! * `CarPhysics::ProcessCollisionAndClampVelocity_55F280` - the movement
//!   of the tick: the car drives on with the rest of the tick after a
//!   crash, and a car that cannot move at all is nudged away from the
//!   obstacle and the movement is tried again.
//!
//! The movement of a car is linear - the velocity of the car and its
//! rotation - so the rebuild does not move the car again and again: it puts
//! the car at the part of the movement it is asked about.

use crate::cars::CarPhysics;
use crate::map::GmpMap;

use super::car::{collision_at, standing_physics, Blocked, CarBox};
use super::car_response::{self, Crash};
use super::traffic::ParkedCarSprite;

/// The smallest part of the tick that the engine still moves
/// (`kFP16Eighth`).
const EIGHTH: f32 = 1.0 / 8.0;

/// The number of things a car may hit in one tick (`max_hits` in
/// `CarPhysics::StepMovementAndCollisions_55E470`).
const MAX_HITS: usize = 2;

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

/// `CarPhysics::ProcessCollisionAndClampVelocity_55F280` and
/// `CarPhysics::StepMovementAndCollisions_55E470`: the movement of a car
/// and the crashes of the tick.
///
/// The car is moved in small steps and every step is tested
/// (`CarPhysics::SweepTestMovementForCollision_55C3B0`).  When a step hits
/// something, the engine leaves the car just before the collision, gives
/// the car the impulse of the crash
/// (`CarPhysics::ReplayAndDispatchCollision_55D290`) and lets the car drive
/// on with the rest of the tick.
///
/// A car that cannot move at all is nudged away from the obstacle
/// (`CarPhysics::ApplyMovementCommand_55F240`) and the movement is tried
/// again.
///
/// `old` is the place of the car before the movement of the tick; the
/// crashes of the tick are added to `crashes`.
#[allow(clippy::too_many_arguments)]
pub(in crate::renderer) fn move_and_collide(
    cars: &mut [ParkedCarSprite],
    sty_file: &crate::sty::StyFile,
    model_physics: &crate::cars::CarInfoTable,
    map: &GmpMap,
    index: usize,
    physics: &mut CarPhysics,
    old: CarBox,
    crashes: &mut Vec<Crash>,
) {
    // The car is at the end of its movement; the sweep starts at the place
    // the car had before the movement (`restore_saved_physics_state`).
    physics.x = old.x;
    physics.y = old.y;
    physics.theta = old.angle;

    // `CarPhysics::ProcessCollisionAndClampVelocity_55F280`.
    let mut nudged = false;
    loop {
        // `sRemainingTimeStep = kFpOne`.
        let mut remaining = 1.0;
        let mut collided = false;
        let mut last: Option<Crash> = None;
        // The cars the car hit in this tick (`hit_sprites` in
        // `CarPhysics::StepMovementAndCollisions_55E470`).
        let mut hit_cars: Vec<usize> = Vec::new();
        // `CarPhysics::StepMovementAndCollisions_55E470`.
        let mut hits = 0;
        while remaining >= EIGHTH {
            // `save_physics_state()` and `ApplyMovementStep(kFpOne)`.
            let start = CarBox {
                x: physics.x,
                y: physics.y,
                angle: physics.theta,
                z: physics.z,
                half_w: old.half_w,
                half_h: old.half_h,
            };
            let dx = physics.linvel.0 * remaining;
            let dy = physics.linvel.1 * remaining;
            let turn = physics.ang_vel.to_degrees() * remaining;
            physics.x += dx;
            physics.y += dy;
            physics.theta = (physics.theta + turn).rem_euclid(360.0);

            // `SweepTestMovementForCollision` and
            // `BinarySearchCollisionTime`.
            let mut free = 1.0;
            if let Some((blocked, free_fraction, hit_fraction)) =
                sweep_test(cars, map, index, &start, dx, dy, turn)
            {
                collided = true;
                // `StepMovementAndCollisions`: a car that hits the same car
                // twice in one tick stops.  The car is put back to the place
                // it had before the movement
                // (`restore_saved_physics_state`) and the crash is not
                // dispatched a second time - the other car would take the
                // damage of the crash twice.
                if let Blocked::Car(other) = blocked {
                    if hit_cars.contains(&other) {
                        physics.x = start.x;
                        physics.y = start.y;
                        physics.theta = start.angle;
                        break;
                    }
                    hit_cars.push(other);
                }
                free = free_fraction;
                // `ReplayAndDispatchCollision`: the car is left just before
                // the collision and the crash is dispatched.
                place_at(physics, &start, dx, dy, turn, free);
                let crash = dispatch(
                    cars,
                    sty_file,
                    model_physics,
                    index,
                    physics,
                    &start,
                    dx,
                    dy,
                    turn,
                    hit_fraction,
                    blocked,
                );
                crashes.push(crash);
                last = Some(crash);
            }

            // `sRemainingTimeStep = sRemainingTimeStep * (1 - no_hit_step)`.
            remaining *= 1.0 - free;
            hits += 1;
            if hits >= MAX_HITS {
                break;
            }
        }

        if nudged {
            // The car was nudged away from the obstacle and the movement was
            // tried again: a car that still cannot move stops.
            if remaining == 1.0 {
                physics.linvel = (0.0, 0.0);
                physics.ang_vel = 0.0;
            }
            break;
        }

        // The car drove on, or it hit something and could still move: the
        // engine stops here.
        if remaining != 1.0 || !collided {
            break;
        }

        // `CarPhysics::IsAccelerationOrReverseOn_55A180`: only a car that
        // drives is nudged away from the obstacle.
        if !physics.forward_gas && !physics.backward_gas {
            break;
        }

        // `CarPhysics::ApplyMovementCommand_55F240`.
        let Some(crash) = last else {
            break;
        };
        if !car_response::apply_movement_command(physics, &crash) {
            break;
        }
        nudged = true;
    }
}

/// `CarPhysics::ReplayAndDispatchCollision_55D290` and
/// `CarPhysics::DispatchCollision_55CA70`: the crash of the car is
/// dispatched to the wall or to the other car, and the impulse of the crash
/// is given to the cars.
#[allow(clippy::too_many_arguments)]
fn dispatch(
    cars: &mut [ParkedCarSprite],
    sty_file: &crate::sty::StyFile,
    model_physics: &crate::cars::CarInfoTable,
    index: usize,
    physics: &mut CarPhysics,
    start: &CarBox,
    dx: f32,
    dy: f32,
    turn: f32,
    hit_fraction: f32,
    blocked: Blocked,
) -> Crash {
    match blocked {
        Blocked::Wall(face) => {
            // The car is left just before the collision: the shape of the
            // car at that place is the shape that hit the wall.
            let car = CarBox {
                x: physics.x,
                y: physics.y,
                angle: physics.theta,
                z: physics.z,
                half_w: start.half_w,
                half_h: start.half_h,
            };
            let crash = car_response::wall_crash(physics, &car, &face);
            car_response::apply_impact(physics, &crash);
            crash
        }
        Blocked::Car(other) => {
            // The point of the crash is the point where the shapes of the
            // two cars meet: the car is at the place of the collision.
            let at_hit = CarBox {
                x: start.x + dx * hit_fraction,
                y: start.y + dy * hit_fraction,
                angle: (start.angle + turn * hit_fraction).rem_euclid(360.0),
                z: physics.z,
                half_w: start.half_w,
                half_h: start.half_h,
            };
            let Some(other_car) = cars.get(other) else {
                // The other car is gone: the crash is over.
                return Crash {
                    blocked,
                    normal: (0.0, 0.0),
                    point: (physics.x, physics.y),
                    impulse: (0.0, 0.0),
                    other_impulse: (0.0, 0.0),
                    landing_impulse: 0.0,
                    crush: false,
                };
            };
            let (
                other_x,
                other_y,
                other_rotation,
                other_z,
                other_half_w,
                other_half_h,
                other_model,
                other_has_trailer,
            ) = (
                other_car.x,
                other_car.y,
                other_car.rotation,
                other_car.z,
                other_car.half_w,
                other_car.half_h,
                other_car.model,
                other_car.trailer_link.is_some(),
            );
            // `CarPhysics::HandleCarCollision_55FF20`: the other car gets
            // its physics before the crash is computed, so that the mass and
            // the speed of the other car are the ones of its model
            // (`Car::SetupOwnCarPhysicsAndSpriteBinding`, reG2
            // `Source/Car.cpp:3083`).  A car of the level script has no
            // physics until it is hit for the first time.
            if cars[other].physics.is_none() {
                if let Some(mut other_physics) =
                    standing_physics(sty_file, model_physics, other_model, other_has_trailer)
                {
                    other_physics.place(other_x, other_y, other_rotation);
                    other_physics.z = other_z;
                    cars[other].physics = Some(other_physics);
                }
            }
            let other_box = CarBox {
                x: other_x,
                y: other_y,
                angle: other_rotation,
                z: other_z,
                half_w: other_half_w,
                half_h: other_half_h,
            };
            let other_physics = cars[other].physics.as_ref();
            let mut crash =
                car_response::car_crash(other, physics, other_physics, &at_hit, &other_box);

            // `CarPhysics::HandleCarCollision_55FF20`: a car that falls at
            // another car - in the air, at a different height - bounces off
            // it and takes the damage of the landing
            // (`mass * |z velocity| * 50`); a heavy car driven by the
            // player (or a tank) crushes the other car instead.  A heavy
            // car that hits another car hard on the ground crushes it as
            // well (the great collision: the impulse over `kFpPoint2` at a
            // linear speed over `kFpPoint01`).
            let falling = physics.surface == crate::cars::slope::CarSurfaceType::Air
                && other_z != physics.z
                && cars[other].physics.is_some();
            // `car_info::IsHeavy`: the car crushes the other cars.
            let car_is_heavy = |model: u16| {
                sty_file
                    .car_info()
                    .into_iter()
                    .flatten()
                    .find(|info| info.model == model as u8)
                    .is_some_and(|info| info.is_heavy())
            };
            let mover_model = cars[index].model;
            let heavy_crusher = car_is_heavy(mover_model)
                && !car_is_heavy(other_model)
                && (mover_model == crate::cars::models::TANK
                    || physics.player_driven
                    || !physics.has_driver);
            let great_collision =
                heavy_crusher && crash.intensity() > 0.2 && physics.speed() > 0.01;
            if falling {
                // The bounce of the landing (`kFpPoint7`), zeroed below a
                // thirty-second: the bounces decay until the car rests on
                // the other car.
                physics.air_z_vel *= -0.7;
                if physics.air_z_vel.abs() < 1.0 / 32.0 {
                    physics.air_z_vel = 0.0;
                }
                crash.landing_impulse = physics.model.mass * physics.z_vel.abs() * 50.0;
                crash.crush = heavy_crusher;
                if !crash.crush {
                    // The shove along the line of the centres of mass
                    // (`DirectionBetweenCoMs_Scaled`, a tenth of the
                    // direction from the other car to this one), halved for
                    // a car with its handbrake on
                    // (`ApplyImpulseAndDamage_55FC30`).
                    let this_com = physics.center_of_mass_world();
                    let other_com = cars[other]
                        .physics
                        .as_ref()
                        .expect("the other car has a physics")
                        .center_of_mass_world();
                    let delta = (this_com.0 - other_com.0, this_com.1 - other_com.1);
                    let length = (delta.0 * delta.0 + delta.1 * delta.1).sqrt();
                    if length > 0.0 {
                        let mut impulse = (delta.0 / length * 0.1, delta.1 / length * 0.1);
                        if physics.hand_brake {
                            impulse = (impulse.0 / 2.0, impulse.1 / 2.0);
                        }
                        physics.apply_impulse_at((physics.x, physics.y), impulse);
                        let other_hand_brake = cars[other]
                            .physics
                            .as_ref()
                            .expect("the other car has a physics")
                            .hand_brake;
                        let mut other_impulse = (-impulse.0, -impulse.1);
                        if other_hand_brake {
                            other_impulse = (other_impulse.0 / 2.0, other_impulse.1 / 2.0);
                        }
                        if let Some(other_physics) = cars[other].physics.as_mut() {
                            other_physics.apply_impulse_at((other_x, other_y), other_impulse);
                        }
                    }
                }
            } else if great_collision {
                crash.crush = true;
            }
            // The impulse of the crash is given to both cars, unless the
            // great collision crushes the other car instead
            // (`bGreatCollision`: neither car takes the impulse).
            if !great_collision {
                car_response::apply_impact(physics, &crash);
                if let Some(other_physics) = cars[other].physics.as_mut() {
                    car_response::apply_impact(other_physics, &crash.of_other_car());
                }
            }
            if crash.crush {
                // `Car::ProcessCarToCarImpact` crush_damage: the crushed
                // car loses its velocity.  Its places are damaged by the
                // service that collects the crash.
                if let Some(other_physics) = cars[other].physics.as_mut() {
                    other_physics.linvel = (0.0, 0.0);
                    other_physics.ang_vel = 0.0;
                }
            }
            // The other car crashed into this one
            // (`CarPhysics::HandleCarCollision_55FF20` sets
            // `mBf24.bCollidedWithCar` on the AI of both cars): its AI
            // reacts on its next tick (`CarAI::ManageCollisions_452A20`)
            // instead of pressing into this car.  The car that hit
            // records the same flag in its own service, because its
            // traffic state is out of its sprite while it moves.
            if let Some(other_traffic) = cars[other].traffic.as_mut() {
                other_traffic.collided_with_car = Some(index);
            }
            crash
        }
    }
}

/// `CarPhysics::SweepTestMovementForCollision_55C3B0` with
/// `CarPhysics::BinarySearchCollisionTime_55C560`.
///
/// The thing the car hit, the last free part of the movement and the part
/// of the movement that hit something.
fn sweep_test(
    cars: &[ParkedCarSprite],
    map: &GmpMap,
    index: usize,
    start: &CarBox,
    dx: f32,
    dy: f32,
    turn: f32,
) -> Option<(Blocked, f32, f32)> {
    let steps = required_sweep_steps(
        dx.abs().max(dy.abs()),
        turn,
        min_dimension(start.half_w, start.half_h),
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
            let at = place(start, dx, dy, turn, fraction);
            if let Some(blocked) = collision_at(cars, map, index, start, &at) {
                hit = Some((fraction, blocked));
                break;
            }
            free = fraction;
        }
    }

    if hit.is_none() {
        // The engine always tests the whole movement.
        let at = place(start, dx, dy, turn, 1.0);
        if let Some(blocked) = collision_at(cars, map, index, start, &at) {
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
        let at = place(start, dx, dy, turn, middle);
        if collision_at(cars, map, index, start, &at).is_some() {
            hit_fraction = middle;
        } else {
            free = middle;
        }
    }

    Some((blocked, free, hit_fraction))
}

/// The place of the car at a part of its movement.
///
/// The engine restores the saved state of the car and moves it again for
/// every step of the sweep (`save_physics_state`,
/// `CarPhysics::ApplyMovementStep_560F20`).
fn place(start: &CarBox, dx: f32, dy: f32, turn: f32, fraction: f32) -> CarBox {
    CarBox {
        x: start.x + dx * fraction,
        y: start.y + dy * fraction,
        angle: (start.angle + turn * fraction).rem_euclid(360.0),
        z: start.z,
        half_w: start.half_w,
        half_h: start.half_h,
    }
}

/// Put the car at a part of its movement.
fn place_at(physics: &mut CarPhysics, start: &CarBox, dx: f32, dy: f32, turn: f32, fraction: f32) {
    physics.x = start.x + dx * fraction;
    physics.y = start.y + dy * fraction;
    physics.theta = (start.angle + turn * fraction).rem_euclid(360.0);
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
