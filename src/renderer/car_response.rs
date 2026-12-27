//! The response of a car to a collision.
//!
//! The engine does not stop a car that hits something: it gives the car the
//! impulse of the crash (`CarPhysics::ComputeCollisionImpulse_55F3B0`) and
//! the car drives on with the rest of the tick.  A car that hits a wall at
//! an angle keeps its speed along the wall, and two cars that hit each
//! other push each other away.
//!
//! * `CarPhysics::HandleWorldCollision_55FD00` (reG2
//!   `Source/CarPhysics.cpp:2485`) - the crash into a wall;
//! * `CarPhysics::HandleCarCollision_55FF20` (`:2530`) - the crash into
//!   another car;
//! * `CarPhysics::ApplyImpactForcesAndDamage_55FA60` (`:2399`) - the
//!   impulse of the crash and the damage of it;
//! * `CarPhysics::ApplyHorizontalEdgeNudge_55EF20` (`:2051`) and
//!   `CarPhysics::ApplyVerticalEdgeNudge_55EC30` (`:2003`) - the nudge of a
//!   car that cannot move at all;
//! * `CarPhysics::ApplyTurningForce_55F020` (`:2094`) - the turn of a car
//!   that hit another car.

use crate::cars::physics::rotate_vector;
use crate::cars::CarPhysics;

use super::car::{Blocked, CarBox};
use super::car_collision::Face;

/// The bounce of a crash into a wall (`kFP16Quarter_6FE1A8`).
const WALL_RESTITUTION: f32 = 0.25;

/// The bounce of a crash between two cars (`kFP16Half_6FE0D0`).
const CAR_RESTITUTION: f32 = 0.5;

/// The mass of a wall: the wall does not move (`kFP16MinusOne`).
const INFINITE_MASS: f32 = -1.0;

/// The smallest impulse that moves a car (`kFpPoint01_6FE37C`).
pub(in crate::renderer) const MIN_IMPULSE: f32 = 0.01;

/// How many ticks a car ignores crash damage after a crash damaged it.
///
/// **A rebuild fix**: a car that stays in contact with another car - held
/// against it with the gas on, or creeping into it - rebuilds its closing
/// speed every few ticks and every bounce passes the force threshold of
/// the creep contact (`MIN_IMPULSE`), so the damage of the crashes piles
/// up until the car catches fire.  The cooldown lets the car take the
/// damage of one crash per cooldown instead of one per bounce, until the
/// contact ends.  The engine has no such cooldown because its cars drive
/// apart after a crash (`CarPhysics::HandleCarCollision_55FF20` gives
/// both cars the impulse and the traffic AI reacts to the collision,
/// `CarAI::ManageCollisions_452A20`); the rebuild applies the cooldown on
/// every path that damages a car from a crash - the car of the player,
/// the traffic and the cars nobody drives.
pub(in crate::renderer) const CRASH_DAMAGE_COOLDOWN_TICKS: u32 = 30;

/// One tenth (`kFpPoint1_6FDFD0`: `Fix16(0x666, 0)`).
const ONE_TENTH: f32 = 0x666 as f32 / 16384.0;

/// One degree in radians (`kAngFix16OneDegree`: `Fix16(0x11C, 0)`).
const ONE_DEGREE: f32 = 0x11C as f32 / 16384.0;

/// One sixty fourth (`kFpOne64th`).
const ONE_64TH: f32 = 1.0 / 64.0;

/// The force of the nudge of the traffic (`kAiWallTurnForce`).
const AI_WALL_TURN_FORCE: f32 = ONE_64TH * (ONE_TENTH + 1.0);

/// The turn of the nudge of the traffic (`kAiWallTurnTorque`).
const AI_WALL_TURN_TORQUE: f32 = ONE_DEGREE * (ONE_TENTH + 1.0);

/// The force of the nudge of the car of the player (`kPlayerWallTurnForce`).
const PLAYER_WALL_TURN_FORCE: f32 = ONE_64TH * (1.0 - ONE_TENTH);

/// The turn of the nudge of the car of the player (`kPlayerWallTurnTorque`).
const PLAYER_WALL_TURN_TORQUE: f32 = ONE_DEGREE * (1.0 - ONE_TENTH);

/// The response of a car to a collision.
///
/// The engine gives the car the impulse of the crash and the damage of it
/// (`CarPhysics::ApplyImpactForcesAndDamage_55FA60`).
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct Crash {
    /// What the car hit.
    pub blocked: Blocked,
    /// The normal of the crash, from the obstacle to the car.
    pub normal: (f32, f32),
    /// The point of the crash.
    pub point: (f32, f32),
    /// The impulse of the crash on the car that hit.
    pub impulse: (f32, f32),
    /// The impulse of the crash on the other car of the crash.
    pub other_impulse: (f32, f32),
    /// The damage of a landing on the other car, as an impulse
    /// (`CarPhysics::HandleCarCollision_55FF20`: a car that falls at
    /// another car takes the damage `mass * |z velocity| * 50` on top of
    /// the impulse of the crash; 0 for a crash that is not a landing).
    pub landing_impulse: f32,
    /// A heavy car driven by the player (or a tank) crushed the other car
    /// (`Car::SetCrushFlag`): every place of the other car is damaged and
    /// its velocity is zeroed.
    pub crush: bool,
}

impl Crash {
    /// The strength of the crash: the length of the impulse.
    ///
    /// The engine calls it the intensity of the impulse
    /// (`CarPhysics::ApplyImpactForcesAndDamage_55FA60`) and uses it as the
    /// damage of the crash (`Car::ApplyImpactDamage_43D5D0`).
    pub fn intensity(&self) -> f32 {
        (self.impulse.0 * self.impulse.0 + self.impulse.1 * self.impulse.1).sqrt()
    }

    /// The crash of the other car of the crash: the same crash with the
    /// impulse the other way round.
    ///
    /// `CarPhysics::HandleCarCollision_55FF20` gives the other car the
    /// negated impulse (`ImpulseForce.Negated()`).
    pub fn of_other_car(&self) -> Crash {
        Crash {
            blocked: self.blocked,
            normal: (-self.normal.0, -self.normal.1),
            point: self.point,
            impulse: self.other_impulse,
            other_impulse: self.impulse,
            landing_impulse: self.landing_impulse,
            crush: self.crush,
        }
    }
}

/// `CarPhysics::HandleWorldCollision_55FD00`: the crash of a car into a
/// wall.
///
/// The wall has an infinite mass, so the car is the only one that moves:
/// the impulse of the crash gives the car the bounce of the wall (0.25).
pub(in crate::renderer) fn wall_crash(physics: &CarPhysics, car: &CarBox, face: &Face) -> Crash {
    let (normal, point) = super::car_collision::wall_contact(car, face);
    // The wall does not move: the relative velocity is the velocity of the
    // point of the car that hit the wall.
    let relative_velocity = physics.point_velocity(point);
    let impulse = compute_impulse(
        physics.model.mass,
        INFINITE_MASS,
        relative_velocity,
        normal,
        point,
        (physics.x, physics.y),
        (0.0, 0.0),
        physics.info.moment_of_inertia,
        physics.info.moment_of_inertia,
        WALL_RESTITUTION,
    );
    Crash {
        blocked: Blocked::Wall(*face),
        normal,
        point,
        impulse,
        other_impulse: (0.0, 0.0),
        landing_impulse: 0.0,
        crush: false,
    }
}

/// `CarPhysics::HandleCarCollision_55FF20`: the crash of two cars.
///
/// Both cars get the impulse of the crash: the car that hit gets it, the
/// other car gets it the other way round, so the cars push each other away.
pub(in crate::renderer) fn car_crash(
    other: usize,
    physics: &CarPhysics,
    other_physics: Option<&CarPhysics>,
    car: &CarBox,
    other_car: &CarBox,
) -> Crash {
    // `Sprite::FindCollisionIntersectionPoint_5A2710`: the point of the
    // crash.
    let point = super::car_collision::car_contact(car, other_car);
    let this_com = (physics.x, physics.y);
    let other_com = (other_car.x, other_car.y);
    // The velocity of the point of the crash, seen from the other car.
    let this_velocity = physics.point_velocity(point);
    let other_velocity = other_physics
        .map(|other| other.point_velocity(point))
        .unwrap_or((0.0, 0.0));
    let relative_velocity = (
        this_velocity.0 - other_velocity.0,
        this_velocity.1 - other_velocity.1,
    );
    // The normal of the crash: from the point of the crash to the centre
    // of the car.
    let normal = (this_com.0 - point.0, this_com.1 - point.1);
    // A car without physics stands still; its mass is the mass of the car
    // that hit it.
    let other_mass = other_physics
        .map(|other| other.model.mass)
        .unwrap_or(physics.model.mass);
    let other_inertia = other_physics
        .map(|other| other.info.moment_of_inertia)
        .unwrap_or(physics.info.moment_of_inertia);
    let impulse = compute_impulse(
        physics.model.mass,
        other_mass,
        relative_velocity,
        normal,
        point,
        this_com,
        other_com,
        physics.info.moment_of_inertia,
        other_inertia,
        CAR_RESTITUTION,
    );
    Crash {
        blocked: Blocked::Car(other),
        normal,
        point,
        impulse,
        other_impulse: (-impulse.0, -impulse.1),
        landing_impulse: 0.0,
        crush: false,
    }
}

/// `CarPhysics::ComputeCollisionImpulse_55F3B0` (reG2
/// `Source/CarPhysics.cpp:2229`).
///
/// The impulse of the crash: the change of the velocity of the car along
/// the normal of the crash, with the bounce of the crash (`restitution`)
/// and the turn of the car around its centre of mass.
///
/// `target_mass` is negative for a wall: the wall has an infinite mass and
/// does not move.
#[allow(clippy::too_many_arguments)]
pub(in crate::renderer) fn compute_impulse(
    owner_mass: f32,
    target_mass: f32,
    relative_velocity: (f32, f32),
    dist_to_collision: (f32, f32),
    collision_point: (f32, f32),
    owner_com: (f32, f32),
    target_com: (f32, f32),
    owner_inertia: f32,
    target_inertia: f32,
    restitution: f32,
) -> (f32, f32) {
    if relative_velocity == (0.0, 0.0) || dist_to_collision == (0.0, 0.0) {
        // The engine returns the zero point.
        return (0.0, 0.0);
    }
    let owner_mass_factor = 1.0 / owner_mass;
    // `DistOrthogonalToCollision`: the distance from the centre of mass to
    // the point of the crash, turned by 90 degrees.
    let dist_orthogonal = rotate_90_ccw((
        collision_point.0 - owner_com.0,
        collision_point.1 - owner_com.1,
    ));
    // `DirectionFromCoM_to_Collision`: the direction of the crash.
    let direction = normalize(dist_to_collision);
    // `VelocityFactor`: the speed of the crash towards the obstacle.
    let velocity_factor = -(1.0 + restitution) * dot(relative_velocity, direction);
    let mass_factor = if target_mass < 0.0 {
        // A wall: an infinite mass that does not move.
        dot(direction, direction) * owner_mass_factor
            + dot(dist_orthogonal, direction).powi(2) / owner_inertia
    } else {
        let target_mass_factor = 1.0 / target_mass;
        let target_orthogonal = rotate_90_ccw((
            collision_point.0 - target_com.0,
            collision_point.1 - target_com.1,
        ));
        dot(direction, direction) * (owner_mass_factor + target_mass_factor)
            + dot(dist_orthogonal, direction).powi(2) / owner_inertia
            + dot(target_orthogonal, direction).powi(2) / target_inertia
    };
    if mass_factor == 0.0 {
        return (0.0, 0.0);
    }
    // `ImpulseScale`: the impulse keeps the direction of the crash.
    let scale = velocity_factor / mass_factor;
    (direction.0 * scale, direction.1 * scale)
}

/// `CarPhysics::ApplyImpactForcesAndDamage_55FA60`: the impulse of the
/// crash is given to the car.
///
/// A crash that is too weak does not move the car.  The handbrake of a car
/// of the traffic is released by a crash (`ClearHandBrake_421260`).
pub(in crate::renderer) fn apply_impact(physics: &mut CarPhysics, crash: &Crash) {
    if crash.intensity() / physics.model.mass <= MIN_IMPULSE {
        return;
    }
    physics.apply_impulse_at(crash.point, crash.impulse);
    if !physics.player_driven {
        physics.hand_brake = false;
    }
}

/// `CarPhysics::ApplyMovementCommand_55F240`: the command that moves a car
/// that cannot move at all.
///
/// A car that hit a wall is nudged away from the wall, and the engine tries
/// the movement again; a car that hit another car is turned away from it,
/// but the engine does not try again.
pub(in crate::renderer) fn apply_movement_command(physics: &mut CarPhysics, crash: &Crash) -> bool {
    match crash.blocked {
        Blocked::Wall(face) => {
            match face {
                Face::Horizontal { .. } => horizontal_edge_nudge(physics, crash),
                Face::Vertical { .. } => vertical_edge_nudge(physics, crash),
            }
            true
        }
        Blocked::Car(_) => {
            turning_force(physics, crash);
            false
        }
    }
}

/// `CarPhysics::ApplyVerticalEdgeNudge_55EC30`: the nudge of a car that hit
/// a vertical wall.
///
/// The car is pushed away from the wall and turned away from it by one
/// degree.
fn vertical_edge_nudge(physics: &mut CarPhysics, crash: &Crash) {
    let theta = heading_of(physics);
    let turn = if crash.normal.0 > 0.0 {
        // The wall is to the west of the car.
        if theta > 270.0 {
            ONE_DEGREE
        } else if theta > 180.0 {
            -ONE_DEGREE
        } else {
            0.0
        }
    } else {
        // The wall is to the east of the car.
        if theta < 90.0 {
            -ONE_DEGREE
        } else if theta < 180.0 {
            ONE_DEGREE
        } else {
            0.0
        }
    };
    physics.apply_nudge(normalize(crash.normal), ONE_64TH, turn);
}

/// `CarPhysics::ApplyHorizontalEdgeNudge_55EF20`: the nudge of a car that
/// hit a horizontal wall.
///
/// The car is pushed away from the wall and turned away from it by one
/// degree.
fn horizontal_edge_nudge(physics: &mut CarPhysics, crash: &Crash) {
    let theta = heading_of(physics);
    let turn = if crash.normal.1 > 0.0 {
        // The wall is to the south of the car.
        if theta > 90.0 && theta < 180.0 {
            -ONE_DEGREE
        } else if theta > 180.0 && theta < 270.0 {
            ONE_DEGREE
        } else {
            0.0
        }
    } else {
        // The wall is to the north of the car.
        if theta < 90.0 {
            ONE_DEGREE
        } else if theta > 270.0 {
            -ONE_DEGREE
        } else {
            0.0
        }
    };
    physics.apply_nudge(normalize(crash.normal), ONE_64TH, turn);
}

/// `CarPhysics::ApplyTurningForce_55F020`: the turn of a car that hit
/// another car.
///
/// The car is pushed away from the other car and turned away from it.
fn turning_force(physics: &mut CarPhysics, crash: &Crash) {
    let (torque, force) = if physics.player_driven {
        (PLAYER_WALL_TURN_TORQUE, PLAYER_WALL_TURN_FORCE)
    } else {
        (AI_WALL_TURN_TORQUE, AI_WALL_TURN_FORCE)
    };
    // The place of the crash in the frame of the car.
    let local = rotate_vector(
        (physics.x - crash.point.0, physics.y - crash.point.1),
        -physics.theta,
    );
    let torque = if local.0 >= 0.0 { -torque } else { torque };
    physics.apply_nudge(normalize(crash.normal), force, torque);
}

/// The heading of the car for the nudge of the engine.
///
/// `CarPhysics::ApplyVerticalEdgeNudge_55EC30`: a car that drives
/// backwards is nudged as if it drove forwards.
fn heading_of(physics: &CarPhysics) -> f32 {
    if physics.backward_gas {
        (physics.theta + 180.0).rem_euclid(360.0)
    } else {
        physics.theta
    }
}

/// The dot product of two vectors (`Fix16_Point::DotProduct`).
fn dot(a: (f32, f32), b: (f32, f32)) -> f32 {
    a.0 * b.0 + a.1 * b.1
}

/// The vector turned by 90 degrees counter-clockwise
/// (`Fix16_Point::Rotate90CCW`).
fn rotate_90_ccw(vector: (f32, f32)) -> (f32, f32) {
    (-vector.1, vector.0)
}

/// The unit vector of a vector (`Fix16_Point::NormalizeSafe`).
///
/// A vector without a length stays without a length: the engine does not
/// divide by zero.
fn normalize(vector: (f32, f32)) -> (f32, f32) {
    let length = (vector.0 * vector.0 + vector.1 * vector.1).sqrt();
    if length == 0.0 {
        (0.0, 0.0)
    } else {
        (vector.0 / length, vector.1 / length)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The impulse of a crash into a wall is the bounce of the wall.
    ///
    /// `CarPhysics::ComputeCollisionImpulse_55F3B0`: a car that drives
    /// into a wall with the speed `v` gets the impulse `(1 + 0.25) * v *
    /// mass` back, when the crash is in the middle of the car and the turn
    /// of the car around its centre of mass does not count.
    ///
    /// The car drives to the south (the y axis grows to the south) into a
    /// wall that is to the south of it.
    #[test]
    fn the_impulse_of_a_crash_into_a_wall_is_the_bounce() {
        let mass = 10.0;
        let inertia = 100.0;
        let speed = 0.2;
        let impulse = compute_impulse(
            mass,
            INFINITE_MASS,
            (0.0, speed),
            (0.0, -0.5),
            (0.0, 0.5),
            (0.0, 0.0),
            (0.0, 0.0),
            inertia,
            inertia,
            WALL_RESTITUTION,
        );
        // The impulse points away from the wall, to the north.
        assert!(impulse.1 < 0.0, "the car is pushed away: {impulse:?}");
        // The change of the velocity is the bounce of the wall.
        let change = -impulse.1 / mass;
        assert!(
            (change - 1.25 * speed).abs() < 1e-4,
            "the car bounces with {change}, not with {}",
            1.25 * speed
        );
    }

    /// Two cars that drive into each other push each other away.
    ///
    /// The impulse of the crash is the same for both cars, the other way
    /// round: the car that hit is pushed away from the other car and the
    /// other car is pushed away from it.
    #[test]
    fn two_cars_push_each_other_away() {
        let mass = 10.0;
        let inertia = 100.0;
        let speed = 0.2;
        // The first car is at (0, 0), the second one to the south of it at
        // (0, 1); they meet at (0, 0.5).
        let impulse = compute_impulse(
            mass,
            mass,
            (0.0, speed),
            (0.0, -0.5),
            (0.0, 0.5),
            (0.0, 0.0),
            (0.0, 1.0),
            inertia,
            inertia,
            CAR_RESTITUTION,
        );
        // The car that hit is pushed to the north, away from the other car.
        assert!(impulse.1 < 0.0, "the car is pushed away: {impulse:?}");
        // The change of the velocity is the bounce of the crash (0.5) of
        // the speed of the crash, shared by the two cars.
        let change = -impulse.1 / mass;
        assert!(
            (change - 0.75 * speed).abs() < 1e-4,
            "the car bounces with {change}, not with {}",
            0.75 * speed
        );
    }
}
