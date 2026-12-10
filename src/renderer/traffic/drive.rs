//! The traffic cars on the road.
//!
//! The engine's `CarAI` reads the arrow of the block the car is on, turns
//! towards it, accelerates to its speed and keeps to its lane.  A car that
//! no player can see any more is recycled (`DespawnSoon_421490`); the
//! rebuild removes it from the world.

use super::super::peds::ped_blocks_move_index;
use super::arrows::*;
use super::*;

/// The turn rate of a car, relative to its speed.
///
/// `Car::GetMaxTurnRate_440510` returns `0.26 * speed` for a car whose
/// collision height is at most 64 pixels and `0.13 * speed` for a longer
/// one.  The result is a radian per logic tick; the rebuild converts it to
/// degrees.
pub(in crate::renderer) const TURN_RATE_SHORT: f32 = 0.26 * 180.0 / std::f32::consts::PI;

pub(in crate::renderer) const TURN_RATE_LONG: f32 = 0.13 * 180.0 / std::f32::consts::PI;

/// How fast a traffic car reaches its wanted speed, in tiles per tick².
pub(in crate::renderer) const TRAFFIC_ACCEL: f32 = 0.02;

/// How fast a traffic car slows down without gas, in tiles per tick².
pub(in crate::renderer) const TRAFFIC_BRAKE: f32 = 0.04;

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

    /// Move the traffic cars (`CarAI::AI_Service_453BB0`).
    ///
    /// Every car reads the arrow of its block, turns towards it,
    /// accelerates to its speed, drives along its lane and brakes for the
    /// cars and the pedestrians in its way.
    pub(in crate::renderer) fn move_traffic(&mut self, map: &GmpMap) {
        // The positions of the cars, for the collision checks.
        let car_positions: Vec<(usize, f32, f32, f32, f32, f32)> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter_map(|(i, car)| {
                car.traffic
                    .as_ref()
                    .map(|_| (i, car.x, car.y, car.z, car.half_w, car.half_h))
            })
            .collect();
        // The pedestrians are in the way of the traffic: the engine pushes
        // them aside (`HandlePedCollision_548BD0`), the rebuild brakes.
        let ped_positions: Vec<(f32, f32, f32)> =
            self.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();

        // The arrows of the blocks the cars are on.  They are read before
        // the cars are changed, because the map and the cars cannot be
        // borrowed at the same time.
        let arrows: Vec<(usize, Option<u8>)> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter(|(_, car)| car.traffic.is_some())
            .map(|(idx, car)| {
                let tile_x = car.x.floor() as i32;
                let tile_y = car.y.floor() as i32;
                (idx, self.road_arrow_at(map, tile_x, tile_y, car.z))
            })
            .collect();

        // The cars that left the view.
        let mut gone: Vec<usize> = Vec::new();
        for (idx, arrow) in arrows {
            let Some(car) = self.parked_cars.get_mut(idx) else {
                continue;
            };
            let Some(traffic) = car.traffic.as_mut() else {
                continue;
            };

            // 1. The arrow of the block is the direction the car follows.
            if let Some(arrow) = arrow {
                traffic.direction = arrow;
                traffic.target_angle = angle_of_direction(arrow);
            }

            // 2. Turn towards the target angle at the turn rate.
            let angle_diff = (traffic.target_angle - car.rotation).rem_euclid(360.0);
            let signed_diff = if angle_diff > 180.0 {
                angle_diff - 360.0
            } else {
                angle_diff
            };
            let turn_rate = if car.half_h > 0.5 {
                TURN_RATE_LONG
            } else {
                TURN_RATE_SHORT
            };
            let max_turn = turn_rate * traffic.speed;
            let turn = signed_diff.clamp(-max_turn, max_turn);
            car.rotation = (car.rotation + turn).rem_euclid(360.0);

            // 3. Accelerate or brake towards the target speed.
            if traffic.speed < traffic.max_speed {
                traffic.speed = (traffic.speed + TRAFFIC_ACCEL).min(traffic.max_speed);
            } else if traffic.speed > traffic.max_speed {
                traffic.speed = (traffic.speed - TRAFFIC_BRAKE).max(traffic.max_speed);
            }

            // 4. Drive along the heading of the car.  The car follows the
            // road it turns onto, so it does not drive along the direction
            // it had when the tick began.
            let radians = car.rotation.to_radians();
            let nx = car.x + radians.sin() * traffic.speed;
            let ny = car.y + radians.cos() * traffic.speed;

            // 5. Collision: the other cars, the pedestrians and the walls.
            let mut blocked = false;
            for (other, cx, cy, cz, half_w, half_h) in &car_positions {
                if *other == idx {
                    continue;
                }
                if (nx - cx).abs() < car.half_w + half_w
                    && (ny - cy).abs() < car.half_h + half_h
                    && car.z >= *cz
                    && car.z < *cz + 1.0
                {
                    blocked = true;
                    break;
                }
            }
            if ped_blocks_move_index(&ped_positions, None, nx, ny, car.z).is_some() {
                blocked = true;
            }
            if map.wall_blocks_move(car.x, car.y, nx, ny, car.z) {
                blocked = true;
            }

            if !blocked {
                car.x = nx;
                car.y = ny;
            } else {
                // Brake when blocked.
                traffic.speed = (traffic.speed * 0.5).max(0.0);
            }

            // 6. A car that is too far away is gone.
            if let Some(player) = self.player.as_ref() {
                let dist = ((car.x - player.x).powi(2) + (car.y - player.y).powi(2)).sqrt();
                if dist > TRAFFIC_DESPAWN_DISTANCE
                    || car.x < 0.0
                    || car.x > 255.0
                    || car.y < 0.0
                    || car.y > 255.0
                {
                    gone.push(idx);
                }
            }
        }

        // The cars that left the view are removed from the world.  They
        // are removed from the back, so the indices of the cars that are
        // still there do not change while they are taken out.
        for idx in gone.into_iter().rev() {
            self.remove_car(idx);
        }
    }
}
