//! The traffic cars on the road.
//!
//! The engine's `CarAI` reads the arrow of the block the car is on, turns
//! towards it, accelerates to its speed and keeps to its lane.  The traffic
//! of the rebuild drives with the same physics as the car of the player
//! (`CarPhysics`): the AI writes the pedals and the steering wheel
//! (`traffic/ai.rs`), the physics moves the car and the collision check
//! stops it when something is in the way.  A car that no player can see
//! any more is recycled (`DespawnSoon_421490`); the rebuild removes it
//! from the world.

use super::ai::{manage_collisions, traffic_inputs, Obstacle, TrafficInputs};
use super::arrows::*;
use super::*;
use crate::cars::CarPhysics;
use crate::renderer::car::{
    arrow_steer_ang_vel, car_roof_z, crash_damage_area, process_ground_collision_and_surface_type,
    update_z_after_move, CarBox,
};
use crate::renderer::car_response::CRASH_DAMAGE_COOLDOWN_TICKS;
use crate::renderer::car_sweep::move_and_collide;

/// How far a traffic car may be from the player before it is gone.
pub(in crate::renderer) const TRAFFIC_DESPAWN_DISTANCE: f32 = 32.0;

// The crash damage cooldown (`car_response::CRASH_DAMAGE_COOLDOWN_TICKS`)
// counts the ticks a car ignores further crash damage after a crash
// damaged it: a car wedged in a sustained contact would otherwise take
// the damage of every bounce until it catches fire.  The cooldown lives
// on the car (`ParkedCarSprite::crash_cooldown`) and is applied by every
// service that damages a car from a crash.

/// The speed above which a given-up car pulls its handbrake while it
/// brakes to a stop (`CarAI::UpdateDriving_453470`, `kFpPoint05`): the
/// engine brakes a car whose AI is halted (`Car::SetAIHalted`,
/// `Car.hpp`) with the handbrake while it still moves and with the foot
/// brake alone once it stands.
const AI_HALTED_HANDBRAKE_SPEED: f32 = 0.05;

/// How far the noise of a car of the traffic is heard (tiles).
///
/// `sound_obj::HandleAICarEngineSound_418190` (reG2
/// `Source/sound_obj.cpp:2833`): the loudness of the noise falls off with
/// the distance to the player
/// (`VolCalc(emitting_vol, Fix16(9), ...)`, reG2
/// `Source/sound_obj.cpp:2832`), so the noise is gone at nine tiles.
const AI_CAR_SOUND_DISTANCE: f32 = 9.0;

/// How far the tracks of a tank are heard (tiles).
///
/// `sound_obj::HandleTankMovementSound_414C50` (reG2
/// `Source/sound_obj.cpp:1753`): the loudness of the tracks falls off with
/// the distance to the player
/// (`VolCalc(vol, Fix16(20) / Fix16(2), ...)`, reG2
/// `Source/sound_obj.cpp:1763`), so the tracks are gone at ten tiles.
const TANK_SOUND_DISTANCE: f32 = 10.0;

/// How far the air brakes of a heavy vehicle are heard (tiles).
///
/// `sound_obj::HandleHeavyVehicleStopSound_417E30` (reG2
/// `Source/sound_obj.cpp:2714`): the loudness of the air brakes falls off
/// with the distance to the player (`VolCalc(40, Fix16(5), ...)`), so the
/// sound is gone at five tiles.
const AIR_BRAKE_SOUND_DISTANCE: f32 = 5.0;

impl MapRenderer {
    /// The road arrow of the block at (x, y) the car is on.
    ///
    /// The engine's `CarAI::UpdateDrivingAI_452DF0` looks at the block at
    /// the height of the car and, when that block is not a slope, at the
    /// one below it - the car stands on the top of the road block.
    pub(in crate::renderer) fn road_arrow_at(
        &self,
        map: &GmpMap,
        x: i32,
        y: i32,
        z: f32,
    ) -> Option<u8> {
        let level = z.floor() as i32;
        let block = map.block_at(x, y, level);
        let block = match block {
            Some(block) if slope_gradient(block.slope_type).is_some() => block,
            _ => map.block_at(x, y, level - 1)?,
        };
        if block.block_type() != BlockType::Road {
            return None;
        }
        arrow_direction_of(block.arrows)
    }

    /// The physics of a traffic car that has none yet.
    ///
    /// The traffic drives with the physics of its model, but the player
    /// does not drive it: the steering of the AI does not get weaker with
    /// the speed (`CarPhysics::UpdateSteeringAngle_562560`).
    fn traffic_physics(&self, index: usize) -> Option<CarPhysics> {
        let car = self.parked_cars.get(index)?;
        if car.traffic.is_none() || car.physics.is_some() {
            return None;
        }
        let mut physics = self.new_traffic_physics(car.model, car.half_w, car.half_h);
        physics.place(car.x, car.y, car.rotation);
        physics.z = car.z;
        Some(physics)
    }

    /// Move the traffic cars (`CarAI::AI_Service_453BB0`).
    ///
    /// Every car reads the arrows of its block, turns towards them,
    /// accelerates to its speed, drives along its lane and brakes for the
    /// cars and the pedestrians in its way.
    pub(in crate::renderer) fn move_traffic(&mut self, map: &GmpMap) {
        // The obstacles in the way of the traffic: the other cars and the
        // pedestrians.  The engine asks the sprite grid for them
        // (`CarAI::ScanAheadForObstacles_452060`, reG2 `Source/CarAI.cpp:4376`:
        // `FindCollidingSpritePreferType` for any sprite), so the rebuild
        // knows every car of the world: the cars of the traffic, the car
        // of the player, the parked cars of the level and the wrecks -
        // a wreck is still a car sprite, and the traffic brakes for it
        // instead of driving into it and pushing it along the road.
        let obstacles: Vec<Obstacle> = self
            .parked_cars
            .iter()
            .enumerate()
            .map(|(index, car)| Obstacle {
                x: car.x,
                y: car.y,
                z: car.z,
                half_w: car.half_w,
                half_h: car.half_h,
                is_car: true,
                car_index: Some(index),
                angle: car.rotation,
            })
            .chain(self.peds.iter().map(|ped| Obstacle {
                x: ped.x,
                y: ped.y,
                z: ped.z,
                half_w: PED_HALF_SIZE,
                half_h: PED_HALF_SIZE,
                is_car: false,
                car_index: None,
                angle: 0.0,
            }))
            .collect();

        // The view of the player: the route of a car leaves the screen
        // (`RouteFinder::FindOffScreenRoute_58A130`).
        let view = self
            .player
            .as_ref()
            .map(|player| self.view_bounds(player.z))
            .unwrap_or((0.0, 0.0, 255.0, 255.0));
        let player = self.player.as_ref().map(|player| (player.x, player.y));
        // The car the player drives, for the reaction to a collision
        // (`CarAI::ManageCollisions_452A20`).
        let player_car = self.player.as_ref().and_then(|player| player.car_index());

        // The cars that have no physics yet get one.
        let missing: Vec<(usize, CarPhysics)> = (0..self.parked_cars.len())
            .filter_map(|index| self.traffic_physics(index).map(|physics| (index, physics)))
            .collect();
        for (index, physics) in missing {
            self.parked_cars[index].physics = Some(physics);
        }

        let MapRenderer {
            parked_cars,
            ref sty_file,
            ref model_physics,
            route_graph,
            traffic_rng,
            ref transport,
            ..
        } = self;

        // The cars that left the view.
        let mut gone: Vec<usize> = Vec::new();
        // The crashes of this tick: the car, the impulse of the crash and
        // the place of the car that was hit.
        let mut crashes: Vec<(usize, f32, Option<crate::cars::DamageArea>)> = Vec::new();
        // The cars crushed in a crash of this tick
        // (`Car::ProcessCarToCarImpact` crush_damage).
        let mut crushes: Vec<usize> = Vec::new();
        // The skid marks of this tick (`CarPhysics::DoSkidmarks_55E260`).
        let mut skid_marks: Vec<crate::cars::skid::SkidMark> = Vec::new();
        // The air brakes of the heavy vehicles that stop in this tick.
        let mut air_brake_sounds: Vec<crate::cars::car_sounds::AirBrakeSound> = Vec::new();
        // The tracks of the tanks that drive in this tick.
        let mut tank_sounds: Vec<(usize, crate::cars::car_sounds::TankTracksSound)> = Vec::new();
        // The crashes of the cars in this tick.
        let mut crash_sounds: Vec<(f32, f32, crate::cars::car_sounds::CrashSound)> = Vec::new();
        // The fast cars on pavement or field that scare the street peds
        // (`CarPhysics::ScarePedsOnDrivingFast`): their places, for the
        // threats added after the loop (the loop borrows `self`).
        let mut scared: Vec<(f32, f32)> = Vec::new();
        for index in 0..parked_cars.len() {
            let Some(mut traffic) = parked_cars[index].traffic.take() else {
                continue;
            };
            // The crash damage cooldown of the car counts down with the
            // tick (`CRASH_DAMAGE_COOLDOWN_TICKS`).
            parked_cars[index].crash_cooldown = parked_cars[index].crash_cooldown.saturating_sub(1);
            let (half_w, half_h, z) = {
                let car = &parked_cars[index];
                (car.half_w, car.half_h, car.z)
            };

            // 1. A car that is too far away is gone
            //    (`Car::DespawnSoon_421490`).
            //
            // The bus of the level is **not** gone: it drives on and serves
            // the stops of the level, wherever the player is.  It is gone by
            // its own rule (`PublicTransport::BusesService_5793A0`, nobody
            // has seen it for two hundred ticks), and it is the bus of the
            // level while `PublicTransport::mBus` points at it.
            //
            // A pursuing police car is not gone either, however far behind
            // the criminal it falls: the crews of the engine despawn by
            // their own rules off the screen
            // (`PoliceCrew::TryDespawnOffscreenCrew`), not by the distance
            // of the traffic.  The same holds for the ambulance of an
            // `AmbulanceTask` (reG2 `Source/AmbulanceService.cpp`): its
            // crew drives to its patient wherever the player is.  **A
            // rebuild simplification**: the car is exempt while its
            // pursuit or ambulance task is set; a car that is stuck is
            // given up by the pursuit AI instead (see `traffic/ai.rs`).
            if let Some((px, py)) = player {
                let car = &parked_cars[index];
                let dist = ((car.x - px).powi(2) + (car.y - py).powi(2)).sqrt();
                let out_of_bounds =
                    !(0.0..=255.0).contains(&car.x) || !(0.0..=255.0).contains(&car.y);
                if transport.car_index() != Some(index)
                    && (out_of_bounds
                        || (traffic.pursuit.is_none()
                            && traffic.ambulance.is_none()
                            && traffic.police_pickup.is_none()
                            && dist > TRAFFIC_DESPAWN_DISTANCE))
                {
                    parked_cars[index].traffic = Some(traffic);
                    gone.push(index);
                    continue;
                }
            }

            let Some(mut physics) = parked_cars[index].physics.take() else {
                parked_cars[index].traffic = Some(traffic);
                continue;
            };

            // 1. The AI reads the map and writes the pedals and the
            //    steering wheel (`CarAI::UpdateDrivingAI_452DF0`).  A car
            //    that is given up (`Car::mAbandoned`) has no AI any more:
            //    the engine halts it (`Car::SetAIHalted`,
            //    `CarAI::UpdateDriving_453470`) and the halted car brakes
            //    to a stop - it stands in the world until the despawn
            //    rules take it out of the view of the player, it does not
            //    vanish (check 2 below).
            let mut input = if traffic.abandoned && traffic.pursuit.is_none() {
                TrafficInputs {
                    foot_brake: true,
                    // The engine pulls the handbrake while the car still
                    // moves and brakes with the foot brake alone once it
                    // stands (`AI_HALTED_HANDBRAKE_SPEED`).
                    hand_brake: physics.speed() > AI_HALTED_HANDBRAKE_SPEED,
                    // The engine does not touch the steering wheel of a
                    // halted car: it keeps the last steering.
                    turn_direction: traffic.turn_direction,
                    ..TrafficInputs::none()
                }
            } else {
                // `CarAI::mStoppedTimer` (`UpdateDrivingAI_452DF0`): the
                // ticks the car stands still - it did not move in the
                // tick before - until the reaction to a collision
                // (`CarAI::ManageCollisions_452A20`) turns it the other
                // way after twenty of them.
                if physics.speed() == 0.0 && physics.ang_vel == 0.0 {
                    traffic.stopped_ticks += 1;
                } else {
                    traffic.stopped_ticks = 0;
                }
                let mut input = traffic_inputs(
                    &mut traffic,
                    &mut physics,
                    z,
                    map,
                    route_graph,
                    &obstacles,
                    traffic_rng,
                    view,
                    half_w,
                    half_h,
                    index,
                );
                // The reaction to the collision of the tick before
                // (`CarAI::ManageCollisions_452A20`): against the car of
                // the player the car takes its foot off the pedals,
                // against another car it steers away from it instead of
                // pressing into it.
                manage_collisions(&mut traffic, &physics, &obstacles, player_car, &mut input);
                input
            };

            let halting = transport.car_index() == Some(index)
                && transport.phase() != crate::renderer::transport::phase::DRIVING;
            // 2. A given-up pursuing car leaves the world: the pursuit
            //    service counts the pursuing cars (`traffic/police.rs`),
            //    and a given-up car that stands with its task would keep
            //    the count up and stall the pursuit.  A given-up
            //    ambulance does **not** leave the world here: the
            //    ambulance service fails its task (its patients go back
            //    to the queue) and clears the chase, so the car halts
            //    above like every other abandoned car (`Car::mAbandoned`:
            //    the engine halts it and the last-seen rules take it out
            //    off-screen, `renderer/ambulance.rs`) - it never vanishes
            //    in front of the player.
            if traffic.abandoned && (traffic.pursuit.is_some() || traffic.police_pickup.is_some()) {
                parked_cars[index].traffic = Some(traffic);
                gone.push(index);
                continue;
            }

            // 3. The inputs go into the physics.  The traffic AI writes
            //    the fields of the physics itself and does not use the
            //    input path of the player
            //    (`CarPhysics::HandleUserInputs_55A860`).
            //
            // The bus halts while its doors are open: the engine calls
            // `HaltAIDriving` and keeps the pedals at zero
            // (`PublicTransport::BusesService_5793A0`, the phases 12 to 14).
            if halting {
                input.forward_gas = false;
                input.foot_brake = true;
                input.hand_brake = true;
            }
            apply_inputs(&mut physics, input);

            // What the car stands on (`ProcessGroundCollisionAndSurfaceType`).
            process_ground_collision_and_surface_type(map, sty_file, &mut physics, half_w, half_h);

            // `CarPhysics::ApplyArrowSteerAssist_5626F0`: on an arrowed
            // road a traffic car that is not steered finds its lane again
            // (`mBf24::bArrowSteerAssist`; the car of the player is not
            // restricted).  `arrow_steer_ang_vel`.
            let model = parked_cars[index].model;
            let car_height_px = sty_file
                .car_info()
                .into_iter()
                .flatten()
                .find(|info| info.model == model as u8)
                .map(|info| info.h as u32)
                .unwrap_or(0);

            // 4. The step of the simulation.
            let old = CarBox {
                x: physics.x,
                y: physics.y,
                angle: physics.theta,
                z,
                half_w,
                half_h,
            };
            // The engine moves the car after the forces are integrated, in
            // `CarPhysics::ProcessCollisionAndClampVelocity_55F280`, so
            // that the crash of the car can use the rest of the tick.
            physics.step_forces_with_arrow_steer_assist(|physics| {
                arrow_steer_ang_vel(map, physics, car_height_px, true)
            });
            physics.apply_movement_step();

            // 5. The height of the car follows the slopes of the map; in
            //    the air the car falls; on a slope the car slides downhill
            //    (`UpdateZPhysics`, `HandleGravityOnSlope`).  The engine
            //    updates the height before it tests the collision, so the
            //    walls are the walls of the level the car is in after the
            //    move.
            let roof_z = car_roof_z(parked_cars, index, &physics, half_w, half_h);
            update_z_after_move(map, &mut physics, half_w, half_h, roof_z);

            // 6. The collision with the map and with the other cars.
            //
            // The engine sweeps the movement of the car: it moves the car
            // in small steps and tests every step
            // (`CarPhysics::SweepTestMovementForCollision_55C3B0`), so a
            // car that drives fast does not drive through a thin obstacle.
            // The crash gives the car the impulse of the crash
            // (`CarPhysics::ReplayAndDispatchCollision_55D290`), so a car
            // that hits a wall at an angle drives on along the wall and two
            // cars that hit each other push each other away.
            let mut hits = Vec::new();
            move_and_collide(
                parked_cars,
                sty_file,
                model_physics,
                map,
                index,
                &mut physics,
                old,
                &mut hits,
            );
            for crash in &hits {
                // The impulse of the crash, with the velocity the car had
                // before it stopped (`CarPhysics::HandleWorldCollision_55FD00`,
                // `CarPhysics::HandleCarCollision_55FF20`).
                let impulse = crash.intensity();
                // The place of the car that the crash hit.
                let area = crash_damage_area(&physics, crash);
                // The crash does damage: the impulse times 200
                // (`Car::ApplyImpactDamage_43D5D0`).  The damage is given
                // to the cars after all of them have moved, because a car
                // that explodes leaves the world and the indices of the
                // cars shift.
                //
                // The car crashed into another car: the AI reacts to the
                // collision on the next tick
                // (`CarAI::ManageCollisions_452A20`) instead of pressing
                // into the other car.  The other car got the same flag in
                // the dispatch of the crash (`car_sweep::dispatch`).
                if let crate::renderer::car::Blocked::Car(other) = crash.blocked {
                    traffic.collided_with_car = Some(other);
                }
                // A car in sustained contact - wedged against a wall with
                // the gas on, or pinned between two cars - would damage
                // itself on every bounce: the speed is rebuilt every few
                // ticks and every bounce passes the force threshold of the
                // creep contact.  The crash damage cooldown lets the car
                // take the damage of the first crash of the contact and
                // ignores the crashes that follow while it stays in it
                // (`CRASH_DAMAGE_COOLDOWN_TICKS`).  A landing on the other
                // car adds its damage (`Crash::landing_impulse`).
                let damage_impulse = impulse + crash.landing_impulse;
                if damage_impulse > 0.0 && parked_cars[index].crash_cooldown == 0 {
                    crashes.push((index, damage_impulse, area));
                    parked_cars[index].crash_cooldown = CRASH_DAMAGE_COOLDOWN_TICKS;
                    // The other car of the crash takes the same damage
                    // (`CarPhysics::HandleCarCollision_55FF20`), under its
                    // own cooldown.
                    if let crate::renderer::car::Blocked::Car(other) = crash.blocked {
                        if parked_cars
                            .get(other)
                            .is_some_and(|car| car.crash_cooldown == 0)
                        {
                            crashes.push((other, damage_impulse, None));
                            parked_cars[other].crash_cooldown = CRASH_DAMAGE_COOLDOWN_TICKS;
                            if crash.crush {
                                crushes.push(other);
                            }
                        }
                    }
                }
                // The sound of the crash (`sound_obj::
                // SelectCarCarCollisionSound_412D40` and `sound_obj::
                // SelectCarWallCollisionSound_413090`).
                let sound = match crash.blocked {
                    crate::renderer::car::Blocked::Car(_) => {
                        crate::cars::car_sounds::car_crash_sound(damage_impulse)
                    }
                    crate::renderer::car::Blocked::Wall(_) => {
                        crate::cars::car_sounds::wall_crash_sound(impulse)
                    }
                };
                if let Some(sound) = sound {
                    crash_sounds.push((crash.point.0, crash.point.1, sound));
                }
            }

            // 7. The skid marks of the car (`CarPhysics::DoSkidmarks_55E260`).
            skid_marks.extend(crate::renderer::skid::skid_marks_for_car(
                &mut physics,
                map,
                sty_file,
                half_w,
                view,
            ));

            // 8. The sprite of the car is taken from the physics
            //    (`CarPhysics::UpdateCarAndTrailerSpriteFromPhysics_5636C0`).
            traffic.speed = physics.speed();

            // The air brakes of a heavy truck or a bus (`sound_obj::
            // HandleHeavyVehicleStopSound_417E30`): the brakes hiss when the
            // vehicle comes to a full stop.  The engine remembers the speed
            // of the car in the tick before (`SoundPosEntry::mLastSpeed`).
            let speed = physics.speed();
            let last_speed = parked_cars[index].last_speed;
            if let Some(brakes) = crate::cars::car_sounds::air_brake_sound(
                parked_cars[index].model,
                last_speed,
                speed,
            ) {
                // `VolCalc(40, Fix16(5), ...)`: the loudness of the air
                // brakes falls off with the distance to the player.
                let distance = player.map_or(0.0, |(px, py)| {
                    let dx = physics.x - px;
                    let dy = physics.y - py;
                    (dx * dx + dy * dy).sqrt()
                });
                if let Some(volume) =
                    crate::renderer::sound_volume(brakes.volume, distance, AIR_BRAKE_SOUND_DISTANCE)
                {
                    air_brake_sounds.push(crate::cars::car_sounds::AirBrakeSound {
                        entry: brakes.entry,
                        // The loudness that the player hears.
                        volume,
                    });
                }
            }

            let car = &mut parked_cars[index];
            car.x = physics.x;
            car.y = physics.y;
            car.z = physics.z;
            car.rotation = physics.theta;
            car.physics = Some(physics);
            car.traffic = Some(traffic);
            car.last_speed = speed;

            // A fast car on pavement or field scares the street peds
            // (`CarPhysics::ScarePedsOnDrivingFast_559C30`); the
            // threat is added after the loop.
            if !crate::cars::models::is_train_model(car.model)
                && crate::renderer::threats::car_scares_peds(map, car.x, car.y, car.z, speed, true)
            {
                scared.push((car.x, car.y));
            }

            // The tracks of a tank sound while it drives (`sound_obj::
            // HandleTankMovementSound_414C50`): the sound is a loop, and its
            // loudness follows the speed of the tank.  The loudness falls
            // off with the distance to the player
            // (`VolCalc(vol, Fix16(20) / Fix16(2), ...)`), so the tracks are
            // gone at ten tiles.
            let engine_on = car.engine_status.is_on();
            if let Some(sound) = crate::cars::car_sounds::tank_tracks_sound(
                car.model,
                engine_on,
                car.physics.as_ref().expect("the physics of the car"),
            ) {
                let distance = player.map_or(0.0, |(px, py)| {
                    let dx = car.x - px;
                    let dy = car.y - py;
                    (dx * dx + dy * dy).sqrt()
                });
                if let Some(volume) =
                    crate::renderer::sound_volume(sound.volume, distance, TANK_SOUND_DISTANCE)
                {
                    tank_sounds.push((
                        index,
                        crate::cars::car_sounds::TankTracksSound {
                            // The loudness that the player hears.
                            volume,
                        },
                    ));
                }
            }
        }

        // The fast cars put their drivers on the list of the
        // threatening peds (`CarPhysics::ScarePedsOnDrivingFast`).
        for (x, y) in scared {
            self.add_threat(x, y, 1);
        }

        // The air brakes of the cars of the traffic hiss when they stop.
        self.air_brake_sounds.extend(air_brake_sounds);

        // The sounds of the crashes of the cars of the traffic.
        self.crash_sounds.extend(crash_sounds);

        // The cars that left the view are removed from the world.  They
        // are removed from the back, so the indices of the cars that are
        // still there do not change while they are taken out.
        for idx in gone.into_iter().rev() {
            self.remove_car(idx);
        }

        // The skid marks of the tick join the marks of the world.
        for mark in skid_marks {
            self.spawn_skid_mark(mark);
        }

        // The crushed cars: every place of them is damaged
        // (`Car::ProcessCarToCarImpact` crush_damage).
        for victim in crushes {
            self.crush_car(victim);
        }

        // The cars take the damage of their crashes.  A car that explodes
        // leaves the world, so the crashes are handled from the last car
        // to the first one: the removal of a car shifts the cars behind it.
        crashes.sort_by_key(|(index, _, _)| std::cmp::Reverse(*index));
        for (index, impulse, area) in crashes {
            self.impact_damage_car(index, impulse, area);
        }

        // The noise of the cars of the traffic (`sound_obj::
        // HandleAICarEngineSound_418190`): the cars that drive by themselves
        // make a noise whose loudness follows their speed.  The noise is
        // only heard when the car stands near the player (nine tiles).
        self.ai_car_sounds = self.ai_car_sounds_of_tick();
        // The tracks of the tanks of the traffic (`sound_obj::
        // HandleTankMovementSound_414C50`).
        self.tank_sounds = tank_sounds;
    }

    /// The noise of the cars of the traffic that stand near the player.
    ///
    /// `sound_obj::HandleAICarEngineSound_418190` (reG2
    /// `Source/sound_obj.cpp:2818`): the cars that the player does not drive
    /// make a noise whose loudness follows their speed - a car that stands
    /// still makes no noise at all.  The engine takes the speed of the car
    /// (`Car::GetCarLinearSpeed`) and the top speed of the model of the car
    /// (`gCarInfo_48->mMaxSpeed`).
    fn ai_car_sounds_of_tick(&self) -> Vec<(usize, crate::cars::car_sounds::AiCarSound)> {
        let Some((px, py)) = self.player.as_ref().map(|player| (player.x, player.y)) else {
            return Vec::new();
        };
        let mut sounds = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            if car.traffic.is_none() {
                continue;
            }
            if car.model == crate::cars::models::TANK {
                // The tank has its own sounds (`sound_obj::ProcessTank`):
                // it does not make the noise of the cars of the traffic.
                continue;
            }
            // `VolCalc(emitting_vol, Fix16(9), ...)`: the loudness of the
            // noise falls off with the distance to the player, so the noise
            // is gone at nine tiles.
            let dx = car.x - px;
            let dy = car.y - py;
            let distance = (dx * dx + dy * dy).sqrt();
            let Some(physics) = &car.physics else {
                continue;
            };
            if let Some(sound) =
                crate::cars::car_sounds::ai_car_sound(physics.speed(), physics.model.max_speed)
            {
                let Some(volume) =
                    crate::renderer::sound_volume(sound.volume, distance, AI_CAR_SOUND_DISTANCE)
                else {
                    // The car is too far away to be heard.
                    continue;
                };
                sounds.push((
                    index,
                    crate::cars::car_sounds::AiCarSound {
                        // The loudness that the player hears.
                        volume,
                    },
                ));
            }
        }
        sounds
    }
}

/// The inputs of the AI go into the physics (`CarAI::UpdateDrivingAI_452DF0`).
///
/// The traffic AI writes the fields of the physics itself: the gas, the
/// brake, the handbrake, the coasting and the direction of the steering
/// wheel.
fn apply_inputs(physics: &mut CarPhysics, input: TrafficInputs) {
    physics.forward_gas = input.forward_gas;
    physics.foot_brake = input.foot_brake;
    physics.backward_gas = input.backward_gas;
    physics.coasting = input.coasting;
    physics.hand_brake = input.hand_brake;
    physics.turn_direction = input.turn_direction;
}
