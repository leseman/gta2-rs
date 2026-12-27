//! The cars that nobody drives.
//!
//! The engine services the physics of every car of the pool
//! (`CarManager::CarsService_446790` ->
//! `gCar_BC_Pool->mPool.UpdatePool()` -> `Car::Service_442190` ->
//! `Car::ServicePhysics_442190` -> `CarPhysics::
//! ProcessCarPhysicsStateMachine_562FE0`), also the cars of the level
//! script that nobody drives.
//!
//! A car of the level script gets its physics when it is hit
//! (`CarPhysics::HandleCarCollision_55FF20` -> `Car::
//! SetupCarPhysicsAndSpriteBindingWithTrailer_43BCA0`, reG2
//! `Source/Car.cpp:3101`) or when somebody drives it
//! (`Car::InitCarAIControl_440590`).  A car without a driver is in the state
//! 1 of the state machine of the engine (reG2
//! `Source/CarPhysics.cpp:3743`): the car has no gas and no steering, but
//! it keeps its speed, it rolls down a slope and a crash pushes it away.
//!
//! That is what lets the cars of the world drive apart after a crash:
//! without it, the car of the player would bump into the same parked car
//! again and again, and the damage of the crash would grow until the car
//! caught fire and exploded.
//!
//! The rebuild therefore simulates the cars that nobody drives as well
//! (`MapRenderer::move_standing_cars`).

use crate::map::GmpMap;

use super::car::{
    car_roof_z, crash_damage_area, process_ground_collision_and_surface_type, update_z_after_move,
    Blocked, CarBox,
};
use super::car_response::CRASH_DAMAGE_COOLDOWN_TICKS;
use super::car_sweep::move_and_collide;
use super::MapRenderer;

/// The speed under which a car on the water drowns
/// (`CarPhysics::IsDrowning`, reG2 `Source/CarPhysics.hpp:313`:
/// `kDrowningMaxSpeed` is 0.05).
const DROWNING_MAX_SPEED: f32 = 0.05;
/// How far a drowning car sinks and shrinks per logic tick: a sixty-fourth
/// of a tile, the step of the crane hook and the conveyor.
const SINK_STEP: f32 = 1.0 / 64.0;

impl MapRenderer {
    /// The cars that nobody drives are simulated (`Car::ServicePhysics_442190`).
    ///
    /// The car of the player and the cars of the traffic drive themselves,
    /// so they are left alone here.
    pub(in crate::renderer) fn move_standing_cars(&mut self, map: &GmpMap) {
        let player_car = self.player.as_ref().and_then(|player| player.car_index());
        // The crashes of the tick: the car, the impulse of the crash and the
        // place of the car that was hit.
        let mut crashes: Vec<(usize, f32, Option<crate::cars::DamageArea>)> = Vec::new();
        // The cars crushed in a crash of this tick
        // (`Car::ProcessCarToCarImpact` crush_damage).
        let mut crushes: Vec<usize> = Vec::new();
        for index in 0..self.parked_cars.len() {
            if Some(index) == player_car {
                // The player drives this car.
                continue;
            }
            if self.parked_cars[index].traffic.is_some() {
                // The AI of the traffic drives this car.
                continue;
            }
            // The crash damage cooldown of the car counts down with the
            // tick (`CRASH_DAMAGE_COOLDOWN_TICKS`); the car of the player
            // and the cars of the traffic count theirs down in their own
            // services.
            self.parked_cars[index].crash_cooldown =
                self.parked_cars[index].crash_cooldown.saturating_sub(1);
            if self.parked_cars[index].on_crane_hook.is_some() {
                // The crane carries this car: its place is the place of the
                // hook (`Crane::UpdateCraneSprites`), not the ground.
                continue;
            }
            if self.is_trailer_car(index) {
                // The place of a trailer is the place of its cab
                // (`Trailer::UpdateTrailerAlignment_407CE0`), so the
                // trailer is not simulated on its own: the cab moves it.
                continue;
            }
            if self.transport.is_train_car(index) {
                // A train is driven by `move_train` alone, following the
                // rails (`Car::TrainUpdate` services its carriages on the
                // track, reG2 `Source/Car.cpp:5870`).  A crash has to leave
                // the traffic car stopped at the crossing - the train car
                // is an obstacle for it - but a physics body a crash
                // attached to a carriage must never move the train off its
                // track: simulated as a free car it rolls away from the
                // impact and `move_train` then snaps it (and any passenger)
                // onto whatever track it has wandered onto.
                continue;
            }
            // A car that stands in the water drowns (`Car::ManageDrowning`:
            // `CarPhysics::IsDrowning` - on the water and barely moving -
            // then `Car::DestroyWhileSinking`: the car stops, its picture
            // shrinks away and it is gone).  The rebuild checks the centre
            // of the car for the water and sinks it while it shrinks; a car
            // under water neither collides nor is drawn.  The cars of the
            // player and of the traffic are serviced elsewhere (the player
            // car in `drive_player_car`, the traffic cars by their AI) and
            // are not sunk here.
            {
                let (cx, cy, cz, speed, has_trailer) = {
                    let car = &self.parked_cars[index];
                    (
                        car.x,
                        car.y,
                        car.z,
                        car.physics.as_ref().map_or(0.0, |p| p.speed()),
                        car.trailer_link.is_some(),
                    )
                };
                // The water probe at the surface starts the sinking; while
                // the car sinks below the surface the probe one level up
                // keeps it identified as a car in the water.
                if !has_trailer
                    && speed <= DROWNING_MAX_SPEED
                    && (self.is_water(map, cx, cy, cz) || self.is_water(map, cx, cy, cz + 1.0))
                {
                    let car = &mut self.parked_cars[index];
                    car.z -= SINK_STEP;
                    car.scale = (car.scale - SINK_STEP).max(0.0);
                    if let Some(physics) = car.physics.as_mut() {
                        physics.z = car.z;
                    }
                    if car.scale <= 0.0 {
                        // Gone under: no physics, no picture, far below the
                        // collision of every other car.
                        car.z = -100.0;
                        car.physics = None;
                    }
                    continue;
                }
            }
            let Some(mut physics) = self.parked_cars[index].physics.take() else {
                // The car has no physics: the game has no handling for its
                // model.
                continue;
            };
            let (half_w, half_h, z) = {
                let car = &self.parked_cars[index];
                (car.half_w, car.half_h, car.z)
            };
            let old = CarBox {
                x: physics.x,
                y: physics.y,
                angle: physics.theta,
                z,
                half_w,
                half_h,
            };

            // Nobody drives the car: the pedals are free and the steering
            // wheel stands still (`CarPhysics::UpdateSteeringAngle_562560`).
            physics.player_driven = false;
            // The car is in the state 1 of the state machine of the engine,
            // so it does not lock its drive wheels
            // (`CarPhysics::ApplyDriveForce_5615D0`).
            physics.has_driver = false;
            physics.forward_gas = false;
            physics.backward_gas = false;
            physics.foot_brake = false;
            physics.hand_brake = false;
            physics.turn_direction = 0;

            // The trailer of the cab is a part of the pair: it adds its mass
            // to the cab and moves its centre of mass
            // (`CarPhysics::CalculateMass_559FF0`).
            physics.trailer = self.trailer_load(index);

            // What the car stands on (`ProcessGroundCollisionAndSurfaceType`).
            process_ground_collision_and_surface_type(
                map,
                &self.sty_file,
                &mut physics,
                half_w,
                half_h,
            );

            // The engine moves the car after the forces are integrated, in
            // `CarPhysics::ProcessCollisionAndClampVelocity_55F280`, so
            // that the crash of the car can use the rest of the tick.
            physics.step_forces();
            physics.apply_movement_step();

            // The height of the car follows the slopes of the map.
            let roof_z = car_roof_z(&self.parked_cars, index, &physics, half_w, half_h);
            update_z_after_move(map, &mut physics, half_w, half_h, roof_z);

            // The collision with the map and with the other cars.  A car
            // that stands still does not move into anything, so the sweep
            // of the movement has nothing to test.
            let mut hits = Vec::new();
            if physics.linvel != (0.0, 0.0) || physics.ang_vel != 0.0 {
                move_and_collide(
                    &mut self.parked_cars,
                    &self.sty_file,
                    &self.model_physics,
                    map,
                    index,
                    &mut physics,
                    old,
                    &mut hits,
                );
                for crash in &hits {
                    // The damage of a landing on the other car counts as
                    // well (`Crash::landing_impulse`).
                    let impulse = crash.intensity() + crash.landing_impulse;
                    if impulse <= 0.0 {
                        continue;
                    }
                    // The crash damage cooldown throttles the damage of
                    // a sustained contact (`CRASH_DAMAGE_COOLDOWN_TICKS`):
                    // the first crash of the contact damages the car, the
                    // crashes that follow while it stays in contact do not.
                    if self.parked_cars[index].crash_cooldown > 0 {
                        continue;
                    }
                    self.parked_cars[index].crash_cooldown = CRASH_DAMAGE_COOLDOWN_TICKS;
                    // The place of the car that the crash hit.
                    let area = crash_damage_area(&physics, crash);
                    crashes.push((index, impulse, area));
                    // The other car of the crash takes the same damage
                    // (`CarPhysics::HandleCarCollision_55FF20`), under its
                    // own cooldown.  A crush damages every place of it.
                    if let Blocked::Car(other) = crash.blocked {
                        if self.parked_cars[other].crash_cooldown == 0 {
                            crashes.push((other, impulse, None));
                            self.parked_cars[other].crash_cooldown = CRASH_DAMAGE_COOLDOWN_TICKS;
                            if crash.crush {
                                crushes.push(other);
                            }
                        }
                    }
                }
            }

            // The trailer of the cab follows the cab
            // (`Trailer::UpdateTrailerAlignment_407CE0`).
            self.update_trailer(index, &physics);

            // The skid marks of the car (`CarPhysics::DoSkidmarks_55E260`).
            let view = self.view_bounds(physics.z);
            let marks =
                super::skid::skid_marks_for_car(&mut physics, map, &self.sty_file, half_w, view);
            for mark in marks {
                self.spawn_skid_mark(mark);
            }

            // The sprite of the car is taken from the physics
            // (`CarPhysics::UpdateCarAndTrailerSpriteFromPhysics_5636C0`).
            let car = &mut self.parked_cars[index];
            car.x = physics.x;
            car.y = physics.y;
            car.z = physics.z;
            car.rotation = physics.theta;
            // `Car::ServicePhysics_442190` (reG2 `Source/Car.cpp:5439`): a
            // car without a driver that stands still for 20 ticks loses its
            // physics.  The car keeps its place and it gets a new physics
            // when it is hit again
            // (`Car::SetupOwnCarPhysicsAndSpriteBinding`).
            if hits.is_empty() && physics.update_last_movement_timer() {
                continue;
            }
            car.physics = Some(physics);
        }

        // The crushed cars: every place of them is damaged
        // (`Car::ProcessCarToCarImpact` crush_damage).
        for victim in crushes {
            self.crush_car(victim);
        }

        // The cars take the damage of their crashes.  A car that explodes
        // stays in the world as a wreck, so the indices do not shift.
        crashes.sort_by_key(|(index, _, _)| std::cmp::Reverse(*index));
        for (index, impulse, area) in crashes {
            self.impact_damage_car(index, impulse, area);
        }
    }

    /// Is the car the trailer of a cab?
    ///
    /// The place of a trailer is the place of its cab
    /// (`Trailer::UpdateTrailerAlignment_407CE0`, reG2
    /// `Source/Car.cpp:6852`), so a trailer is never simulated on its own.
    pub(in crate::renderer) fn is_trailer_car(&self, index: usize) -> bool {
        let Some(link) = self.parked_cars.get(index).and_then(|car| car.trailer_link) else {
            return false;
        };
        self.trailers
            .get(link)
            .is_some_and(|link| link.trailer == index)
    }
}
