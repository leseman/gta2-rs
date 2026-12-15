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

use super::ai::{traffic_inputs, Obstacle, TrafficInputs};
use super::arrows::*;
use super::*;
use crate::cars::CarPhysics;
use crate::renderer::car::{
    arrow_steer_ang_vel, crash_damage_area, process_ground_collision_and_surface_type,
    update_z_after_move, CarBox,
};
use crate::renderer::car_sweep::move_and_collide;

/// How far a traffic car may be from the player before it is gone.
pub(in crate::renderer) const TRAFFIC_DESPAWN_DISTANCE: f32 = 32.0;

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
        // (`ScanAheadForObstacles_452060`); the rebuild knows them.
        //
        // The car of the player is an obstacle as well: it is a car in the
        // road, also when the player took it from its driver.
        let player_car = self.player.as_ref().and_then(|player| player.car_index());
        let obstacles: Vec<Obstacle> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter(|(index, car)| car.traffic.is_some() || Some(*index) == player_car)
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
            ..
        } = self;

        // The cars that left the view.
        let mut gone: Vec<usize> = Vec::new();
        // The crashes of this tick: the car, the impulse of the crash and
        // the place of the car that was hit.
        let mut crashes: Vec<(usize, f32, Option<crate::cars::DamageArea>)> = Vec::new();
        // The skid marks of this tick (`CarPhysics::DoSkidmarks_55E260`).
        let mut skid_marks: Vec<crate::cars::skid::SkidMark> = Vec::new();
        for index in 0..parked_cars.len() {
            let Some(mut traffic) = parked_cars[index].traffic.take() else {
                continue;
            };
            let (half_w, half_h, z) = {
                let car = &parked_cars[index];
                (car.half_w, car.half_h, car.z)
            };

            // 1. A car that is too far away is gone
            //    (`Car::DespawnSoon_421490`).
            if let Some((px, py)) = player {
                let car = &parked_cars[index];
                let dist = ((car.x - px).powi(2) + (car.y - py).powi(2)).sqrt();
                if dist > TRAFFIC_DESPAWN_DISTANCE
                    || car.x < 0.0
                    || car.x > 255.0
                    || car.y < 0.0
                    || car.y > 255.0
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
            //    steering wheel (`CarAI::UpdateDrivingAI_452DF0`).
            let input = traffic_inputs(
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

            // 2. A car that looked for the road for too long is given up
            //    (`Car::mAbandoned`).
            if traffic.abandoned {
                parked_cars[index].traffic = Some(traffic);
                gone.push(index);
                continue;
            }

            // 3. The inputs go into the physics.  The traffic AI writes
            //    the fields of the physics itself and does not use the
            //    input path of the player
            //    (`CarPhysics::HandleUserInputs_55A860`).
            apply_inputs(&mut physics, input);

            // What the car stands on (`ProcessGroundCollisionAndSurfaceType`).
            process_ground_collision_and_surface_type(map, sty_file, &mut physics);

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
            update_z_after_move(map, &mut physics);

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
                if impulse > 0.0 {
                    crashes.push((index, impulse, area));
                    // The other car of the crash takes the same damage
                    // (`CarPhysics::HandleCarCollision_55FF20`).
                    if let crate::renderer::car::Blocked::Car(other) = crash.blocked {
                        crashes.push((other, impulse, None));
                    }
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
            let car = &mut parked_cars[index];
            car.x = physics.x;
            car.y = physics.y;
            car.z = physics.z;
            car.rotation = physics.theta;
            car.physics = Some(physics);
            car.traffic = Some(traffic);
        }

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

        // The cars take the damage of their crashes.  A car that explodes
        // leaves the world, so the crashes are handled from the last car
        // to the first one: the removal of a car shifts the cars behind it.
        crashes.sort_by_key(|(index, _, _)| std::cmp::Reverse(*index));
        for (index, impulse, area) in crashes {
            self.impact_damage_car(index, impulse, area);
        }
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
