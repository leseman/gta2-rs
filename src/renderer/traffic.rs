//! The traffic cars.
//!
//! Traffic cars are spawned from the edges of the view according to the
//! zone's traffic density and good/bad car ratios, then drive along the
//! road arrows of the blocks.  A traffic car is a `ParkedCarSprite` with a
//! `TrafficState`.

use super::peds::ped_blocks_move_index;
use super::*;

/// The green arrow bits of a road block (`block_arrow`, the low nibble of
/// `gmp_block_info::field_A_arrows`).
///
/// A green arrow shows the way a car may drive, a red one (the high nibble)
/// the way it may not.  See the notes §37.
pub(super) const BLOCK_ARROW_LEFT: u8 = 0x01;

pub(super) const BLOCK_ARROW_RIGHT: u8 = 0x02;

pub(super) const BLOCK_ARROW_UP: u8 = 0x04;

pub(super) const BLOCK_ARROW_DOWN: u8 = 0x08;

/// The angle of the engine's `road_direction` (degrees, the §24 convention).
///
/// `ReturnAngleFromRoadDirection_4F7940`: up = 180 (north), right = 90 (east),
/// down = 0 (south), left = 270 (west).
pub(super) const ROAD_UP: u8 = 1;

pub(super) const ROAD_DOWN: u8 = 2;

pub(super) const ROAD_RIGHT: u8 = 3;

pub(super) const ROAD_LEFT: u8 = 4;

/// The turn rate of a car, relative to its speed.
///
/// `Car::GetMaxTurnRate_440510` returns `0.26 * speed` for a car whose
/// collision height is at most 64 pixels and `0.13 * speed` for a longer
/// one.  The result is a radian per logic tick; the rebuild converts it to
/// degrees.
pub(super) const TURN_RATE_SHORT: f32 = 0.26 * 180.0 / std::f32::consts::PI;

pub(super) const TURN_RATE_LONG: f32 = 0.13 * 180.0 / std::f32::consts::PI;

/// The speed bands of the traffic (`TrafficSpawner::
/// GetRandomTrafficSpeed_583750`), in tiles per logic tick.
pub(super) const TRAFFIC_SPEED_SLOW: (f32, f32) = (0.03, 0.2);

pub(super) const TRAFFIC_SPEED_MEDIUM: (f32, f32) = (0.2, 0.3);

pub(super) const TRAFFIC_SPEED_FAST: (f32, f32) = (0.3, 0.4);

/// The most traffic cars on screen at once.
///
/// The engine caps the recycled traffic at 16 cars
/// (`MakeTrafficForCurrCamera_5832C0` refuses to spend more).
pub(super) const MAX_TRAFFIC_CARS: usize = 12;

/// How fast a traffic car reaches its wanted speed, in tiles per tick².
pub(super) const TRAFFIC_ACCEL: f32 = 0.02;

/// How fast a traffic car slows down without gas, in tiles per tick².
pub(super) const TRAFFIC_BRAKE: f32 = 0.04;

/// The car models the traffic may use, grouped by their `CARI` rating.
///
/// `CarManager::DistributeCarsByRating_444980` walks every car model of the
/// style file and adds it `rating % 10` times to the list of its rating
/// group: a rating below 10 is "bad", 10..19 "average" and 20..29 "good".
/// A rating of 99 keeps the model out of the traffic completely (the
/// special vehicles).
#[derive(Debug, Clone, Default)]
pub(super) struct TrafficModels {
    pub(super) bad: Vec<u8>,
    pub(super) average: Vec<u8>,
    pub(super) good: Vec<u8>,
}

impl TrafficModels {
    /// Build the lists from the style file's `CARI` section.
    pub(super) fn new(sty_file: &StyFile) -> Self {
        let mut lists = Self::default();
        let Some(infos) = sty_file.car_info() else {
            return lists;
        };
        for info in infos {
            if info.rating == 99 {
                continue;
            }
            let list = match info.rating / 10 {
                0 => &mut lists.bad,
                1 => &mut lists.average,
                _ => &mut lists.good,
            };
            for _ in 0..(info.rating % 10) {
                list.push(info.model);
            }
        }
        lists
    }
}

/// The driving state of a traffic car (`CarAI`).
///
/// A car that came from the level script's `PARKED_CAR` command has no
/// traffic state and stands still, exactly like in the engine, where a
/// parked car is a car without a driver and without AI.
#[derive(Debug, Clone)]
pub(super) struct TrafficState {
    /// The engine's `road_direction` the car drives in: 1 = up (north),
    /// 2 = down (south), 3 = right (east), 4 = left (west).
    ///
    /// The green arrows of the road blocks say which directions are allowed;
    /// the car picks the one closest to its heading and turns onto it.
    pub(super) direction: u8,
    /// The angle the car wants to point at (degrees, the §24 convention).
    ///
    /// It is the angle of the road direction of the block the car is on.
    pub(super) target_angle: f32,
    /// The current speed in tiles per logic tick.
    pub(super) speed: f32,
    /// The fastest speed this car may reach (`CarAI::field_74_max_speed`).
    pub(super) max_speed: f32,
    /// Where in its lane the car wants to be: the lateral distance from the
    /// centre of the road tile it drives on, in tiles
    /// (`CarAI::AlignToLaneCenter_44AF00`).
    pub(super) lane_offset: f32,
}

/// A parked car placed by the level script.
pub(super) struct ParkedCarSprite {
    /// The car model ID.
    pub(super) model: u16,
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The height in tiles.
    pub(super) z: f32,
    /// The rotation in degrees.
    pub(super) rotation: f32,
    /// The car remap palette (`car_remap_enum`).
    pub(super) remap: u8,
    /// Half-width of the car collision box in tiles (from CARI `w` pixels / 128).
    pub(super) half_w: f32,
    /// Half-height of the car collision box in tiles (from CARI `h` pixels / 128).
    pub(super) half_h: f32,
    /// Whether the player may enter the car.
    ///
    /// The engine's `Car::IsEnterable_445360` refuses a car whose
    /// `info_flags` have the `trailer` bit (`Car::IsTrailerInfo_421640`),
    /// so the container (the car model 65) is not enterable.
    pub(super) enterable: bool,
    /// The car's graphic.
    pub(super) sprite: StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
    /// The traffic state, when the car drives by itself.
    ///
    /// `None` for a parked car of the level script: it stands still, like
    /// the engine's parked cars do.  A traffic car has a state and drives
    /// along the road arrows (see the notes §37).
    pub(super) traffic: Option<TrafficState>,
    /// The health of the car (0..=[`CAR_MAX_HEALTH`]).
    ///
    /// The bullets that hit the car take its health away, and a car without
    /// health explodes (the notes §28.8).
    pub(super) health: u32,
}

/// The health of a car.
///
/// The engine's cars have a damage value and burn when it is full, but
/// the numbers are not in the notes, so the rebuild picks its own: the
/// health is the same scale as the health of a pedestrian.
pub(super) const CAR_MAX_HEALTH: u32 = 100;

impl MapRenderer {
    /// Damage the car: a car without health explodes.
    ///
    /// The explosion kills the player that is inside the car - the car is
    /// the worst place to be when it goes up.  The car itself is gone
    /// afterwards: the engine leaves a burning wreck, but the rebuild has
    /// no wreck art yet, so the car is removed from the world.
    ///
    /// The car's health is restored when the player comes back from the
    /// hospital (see [`MapRenderer::restore_destroyed_cars`]), so the
    /// parked cars of the level are there again.
    ///
    /// The car index of the player shifts when a car in front of it is
    /// removed.
    pub(super) fn damage_car(&mut self, index: usize, damage: u32) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        if car.health == 0 {
            return;
        }
        let health = car.health.saturating_sub(damage);
        if health > 0 {
            self.parked_cars[index].health = health;
            return;
        }
        // The car explodes.
        let (x, y, z) = (car.x, car.y, car.z);
        // The player that is inside the car dies with it.  The
        // invulnerability power-up and the grace period after the respawn
        // are the two things that save the player from it: the scripting
        // guide says the invincible character is safe from the bullets,
        // the flames, the rockets and the explosions.
        let player_inside = self
            .player
            .as_ref()
            .is_some_and(|player| player.car_index() == Some(index));
        if player_inside {
            if let Some(player) = self.player.as_mut() {
                player.kill();
            }
        }
        // The car is gone.  The parked cars of the level script are kept,
        // so they can come back when the player comes back from the
        // hospital; the traffic cars are not kept - the traffic brings new
        // ones.
        let car = self.parked_cars.remove(index);
        if car.traffic.is_none() {
            self.destroyed_cars.push(car);
        }
        // The player comes out of the car, and the cars behind it move one
        // place to the front.
        if let Some(player) = self.player.as_mut() {
            if let Some(car_index) = player.car_index() {
                if car_index == index {
                    player.set_in_car(false, None);
                } else if car_index > index {
                    player.set_in_car(true, Some(car_index - 1));
                }
            }
        }
        self.spawn_explosion(x, y, z);
    }

    /// Put the destroyed cars back into the world.
    ///
    /// The player comes back from the hospital and the level's parked cars
    /// are there again - with their health (the notes §28.9).  The traffic
    /// cars are not restored: the traffic brings new ones.
    pub(super) fn restore_destroyed_cars(&mut self) {
        for mut car in self.destroyed_cars.drain(..) {
            car.health = CAR_MAX_HEALTH;
            self.parked_cars.push(car);
        }
    }

    /// Traffic cars (cars with AI): (model, x, y, rotation, direction, speed, max_speed, lane_offset)
    pub fn traffic_cars_debug(&self) -> Vec<(u16, f32, f32, f32, u8, f32, f32, f32)> {
        self.parked_cars
            .iter()
            .filter_map(|car| {
                car.traffic.as_ref().map(|t| {
                    (
                        car.model,
                        car.x,
                        car.y,
                        car.rotation,
                        t.direction,
                        t.speed,
                        t.max_speed,
                        t.lane_offset,
                    )
                })
            })
            .collect()
    }

    /// Return the green arrow direction of the block at (x, y, z), if any.
    ///
    /// The engine's `Map_0x370::GetArrowDirectionFromBlock_4E5FC0` returns
    /// the first green arrow it finds (up, right, down, left).  We do the
    /// same so a traffic car can always tell which way the road runs.
    pub(super) fn road_arrow_at(&self, map: &GmpMap, x: i32, y: i32, z: i32) -> Option<u8> {
        let block = map.block_at(x, y, z)?;
        if block.block_type() != crate::map::BlockType::Road {
            return None;
        }
        if block.arrows & BLOCK_ARROW_UP != 0 {
            Some(ROAD_UP)
        } else if block.arrows & BLOCK_ARROW_RIGHT != 0 {
            Some(ROAD_RIGHT)
        } else if block.arrows & BLOCK_ARROW_DOWN != 0 {
            Some(ROAD_DOWN)
        } else if block.arrows & BLOCK_ARROW_LEFT != 0 {
            Some(ROAD_LEFT)
        } else {
            None
        }
    }

    /// Angle of a `road_direction` (degrees, the §24 convention).
    pub(super) fn angle_of_direction(dir: u8) -> f32 {
        match dir {
            ROAD_UP => 180.0,
            ROAD_DOWN => 0.0,
            ROAD_RIGHT => 90.0,
            ROAD_LEFT => 270.0,
            _ => 0.0,
        }
    }

    /// One logic tick of the traffic cars (`TrafficSpawner` + `CarAI`).
    ///
    /// Mirrors the engine's `TrafficSpawner::GenerateTraffic_583670` and
    /// `CarAI::AI_Service_453BB0`:
    /// - if the player exists, try to spawn a new traffic car from the edge
    ///   of the view (camera) until we hit MAX_TRAFFIC_CARS;
    /// - move every traffic car: read the block's green arrow, turn towards
    ///   it, accelerate/decelerate to the target speed, keep to the lane
    ///   centre, brake for a car/ped ahead, despawn off-screen.
    pub(super) fn tick_traffic(&mut self, map: &GmpMap) {
        let traffic_car_count = self
            .parked_cars
            .iter()
            .filter(|c| c.traffic.is_some())
            .count();
        if traffic_car_count >= MAX_TRAFFIC_CARS {
            return;
        }

        let Some(player) = self.player.as_ref() else {
            return;
        };

        // The engine's `TrafficSpawner::GenerateTraffic_583670` iterates all
        // player cameras and calls `MakeTrafficForCurrCamera_5832C0` for
        // each.  We have one camera and one player, so we just try once.
        //
        // `MakeTrafficForCurrCamera` computes a density scale from the view
        // bounds and spends one car when the zone's counter reaches it.
        let zone = map.zone_info_at(player.x as i32, player.y as i32);
        if zone.car_density == 0 {
            return;
        }

        // Increment the per-zone counter (the engine uses the player's
        // `field_680_traffic_spawn_counter` and `field_682_traffic_spawn_threshold`).
        let threshold = ((100 - zone.car_density / 5).max(1)) as u16;
        self.traffic_counter = self.traffic_counter.saturating_add(1);
        if self.traffic_counter < threshold {
            return;
        }
        self.traffic_counter = 0;

        // Try to spawn from one of the four screen edges.
        let (cx, cy) = (player.x, player.y);
        let spawn_edge = self.ped_rng.int(4);
        if self
            .try_spawn_traffic(map, spawn_edge, cx, cy, &zone)
            .unwrap_or(false)
        {
            return;
        }

        // Move existing traffic cars.
        self.move_traffic(map);
    }

    /// Try to spawn a traffic car from the given screen edge.
    ///
    /// `spawn_edge`: 0 = left, 1 = top, 2 = right, 3 = bottom.
    /// The engine's `SpawnTrafficCar_582480` scans along the camera edge
    /// and walks inwards from each position until it finds a road column
    /// whose tiles all match the wanted arrow.
    pub(super) fn try_spawn_traffic(
        &mut self,
        map: &GmpMap,
        spawn_edge: u32,
        cx: f32,
        cy: f32,
        zone: &ZoneInfo,
    ) -> Option<bool> {
        // Camera bounds in tiles (approximately the screen width/height).
        let _view_half_w = 16.0; // ~32 tiles wide at zoom 1
        let _view_half_h = 12.0; // ~24 tiles tall

        // The driving direction and required arrow for this spawn edge.
        let dir = match spawn_edge {
            // Top edge: drives down, needs DOWN arrows
            1 => ROAD_DOWN,
            // Bottom edge: drives up, needs UP arrows
            3 => ROAD_UP,
            // Left edge: drives right, needs RIGHT arrows
            0 => ROAD_RIGHT,
            // Right edge: drives left, needs LEFT arrows
            2 => ROAD_LEFT,
            _ => return Some(false),
        };

        // Pick a model weighted by the zone's good/bad ratios.
        let model = self.pick_traffic_model(zone)?;
        let car_info = self
            .sty_file
            .car_info()
            .map(|infos| infos.iter().find(|c| c.model == model).cloned())
            .flatten();
        // Fallback for tests where StyFile has no CARI section.
        let half_w = car_info.as_ref().map(|c| c.w as f32 / 128.0).unwrap_or(0.4);
        let half_h = car_info.as_ref().map(|c| c.h as f32 / 128.0).unwrap_or(0.4);

        // Scan along the camera edge for a valid spawn position.
        // The engine scans a range of positions along the edge.
        let scan_range = if spawn_edge == 1 || spawn_edge == 3 {
            32 // scan 32 tiles along x
        } else {
            24 // scan 24 tiles along y
        };
        let start_scan = match spawn_edge {
            1 | 3 => cx - 16.0, // x start (left edge of camera view)
            _ => cy - 12.0,     // y start (top edge of camera view)
        };
        // The engine scans in the positive direction along the edge
        let scan_step = 1.0f32;

        for scan_offset in 0..scan_range {
            let scan_pos = start_scan + scan_offset as f32 * scan_step;
            let (start_x, start_y) = match spawn_edge {
                1 => (scan_pos, cy - 12.0), // top edge: y = cy - 12, x varies
                3 => (scan_pos, cy + 12.0), // bottom edge: y = cy + 12, x varies
                0 => (cx - 16.0, scan_pos), // left edge: x = cx - 16, y varies
                _ => (cx + 16.0, scan_pos), // right edge: x = cx + 16, y varies
            };

            // Walk inwards from this edge position, looking for a road column
            // that matches the driving direction and has a clear lane.
            let (x, y) = (start_x, start_y);
            // The scan looks at the tile the edge position points to; it
            // gives up as soon as the tile is not a road of the right
            // direction, so the loop body always leaves it.
            #[allow(clippy::never_loop)]
            for _ in 0..64 {
                let xi = x.round() as i32;
                let yi = y.round() as i32;
                if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
                    break;
                }

                // Check the block at this position.
                let Some(block) = map.block_at(xi, yi, 1) else {
                    break;
                };
                if block.block_type() != crate::map::BlockType::Road {
                    break;
                }
                // The block must have the green arrow in the direction we drive.
                let arrow_bit = Self::arrow_bit_for_direction(dir);
                if block.arrows & arrow_bit == 0 {
                    break;
                }

                // Check a few tiles ahead - the road must be continuous.
                let mut road_len = 0;
                for step in 0..5 {
                    let ax = (x + Self::dir_dx(dir) * step as f32).round() as i32;
                    let ay = (y + Self::dir_dy(dir) * step as f32).round() as i32;
                    let Some(ablock) = map.block_at(ax, ay, 1) else {
                        break;
                    };
                    if ablock.block_type() != crate::map::BlockType::Road {
                        break;
                    }
                    if ablock.arrows & Self::arrow_bit_for_direction(dir) == 0 {
                        break;
                    }
                    road_len += 1;
                }
                if road_len < 2 {
                    break;
                }

                // Found a valid spawn spot at the tile centre.
                let spawn_x = xi as f32 + 0.5;
                let spawn_y = yi as f32 + 0.5;

                // Pick a lane offset: -2, -1, +1, or +2 tiles (like the engine's
                // `GetLaneOffset_5838E0`), but prefer the centre.
                let lane_offset = match self.ped_rng.int(4) {
                    0 => 0.0,
                    1 => 1.0,
                    2 => -1.0,
                    _ => 2.0,
                };
                // Apply lateral offset perpendicular to the driving direction.
                let (px, py) = Self::perpendicular_offset(dir, lane_offset);
                let final_x = spawn_x + px;
                let final_y = spawn_y + py;

                if map.wall_blocks_move(final_x, final_y, final_x, final_y, 1.0) {
                    break;
                }

                // Pick a remap: either from the CARI remap list, or no remap.
                let remap = car_info
                    .as_ref()
                    .and_then(|c| {
                        if c.remaps.is_empty() {
                            None
                        } else {
                            Some(c.remaps[self.ped_rng.int(c.remaps.len() as u32) as usize])
                        }
                    })
                    .unwrap_or(0);

                // Decode the sprite.
                let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
                let sprite_index = car_info
                    .as_ref()
                    .map(|c| c.sprite as usize + bases[0] as usize)
                    .unwrap_or(0);
                let sprite = match self.sty_file.parse_sprite(
                    &self.pal_data,
                    sprite_index,
                    crate::sty::SpritePalette::CarRemap(remap),
                ) {
                    Some(s) => s,
                    None => {
                        // Fallback dummy sprite for tests
                        StySprite {
                            width: 32,
                            height: 32,
                            pixels: vec![255; 32 * 32 * 4],
                        }
                    }
                };

                // Speed band like the engine's `GetRandomTrafficSpeed_583750`.
                let max_speed = match self.ped_rng.int(3) {
                    0 => TRAFFIC_SPEED_SLOW,
                    1 => TRAFFIC_SPEED_MEDIUM,
                    _ => TRAFFIC_SPEED_FAST,
                };
                let speed = self.ped_rng.int(1000) as f32 / 1000.0 * (max_speed.1 - max_speed.0)
                    + max_speed.0;

                self.parked_cars.push(ParkedCarSprite {
                    model: model as u16,
                    x: final_x,
                    y: final_y,
                    // The car stands on the road: the road block is on the
                    // level 1, so the top of it is at z = 2.0.  The cars
                    // used to spawn at z = 1.0, a tile under the street -
                    // they were drawn under the road blocks and the player
                    // walked through them.
                    z: 2.0,
                    rotation: Self::angle_of_direction(dir),
                    remap,
                    half_w,
                    half_h,
                    enterable: true,
                    sprite,
                    texture: None,
                    traffic: Some(TrafficState {
                        direction: dir,
                        target_angle: Self::angle_of_direction(dir),
                        speed,
                        max_speed: speed,
                        lane_offset,
                    }),
                    health: CAR_MAX_HEALTH,
                });
                return Some(true);
            }
        }
        Some(false)
    }

    pub(super) fn arrow_bit_for_direction(dir: u8) -> u8 {
        match dir {
            ROAD_UP => BLOCK_ARROW_UP,
            ROAD_DOWN => BLOCK_ARROW_DOWN,
            ROAD_RIGHT => BLOCK_ARROW_RIGHT,
            ROAD_LEFT => BLOCK_ARROW_LEFT,
            _ => 0,
        }
    }

    pub(super) fn dir_dx(dir: u8) -> f32 {
        match dir {
            ROAD_RIGHT => 1.0,
            ROAD_LEFT => -1.0,
            _ => 0.0,
        }
    }

    pub(super) fn dir_dy(dir: u8) -> f32 {
        match dir {
            ROAD_UP => -1.0,
            ROAD_DOWN => 1.0,
            _ => 0.0,
        }
    }

    pub(super) fn perpendicular_offset(dir: u8, lane_offset: f32) -> (f32, f32) {
        match dir {
            ROAD_UP | ROAD_DOWN => (lane_offset, 0.0),
            ROAD_LEFT | ROAD_RIGHT => (0.0, lane_offset),
            _ => (0.0, 0.0),
        }
    }

    pub(super) fn pick_traffic_model(&mut self, zone: &ZoneInfo) -> Option<u8> {
        let total_good = self.traffic_models.good.len() as i16 * zone.good_car_ratio;
        let total_bad = self.traffic_models.bad.len() as i16 * zone.bad_car_ratio;
        let total = total_good + total_bad;
        if total == 0 {
            return None;
        }
        let roll = self.ped_rng.int(total as u32);
        if roll < total_good as u32 && !self.traffic_models.good.is_empty() {
            let idx = self.ped_rng.int(self.traffic_models.good.len() as u32) as usize;
            Some(self.traffic_models.good[idx])
        } else if !self.traffic_models.bad.is_empty() {
            let idx = self.ped_rng.int(self.traffic_models.bad.len() as u32) as usize;
            Some(self.traffic_models.bad[idx])
        } else {
            None
        }
    }

    pub(super) fn move_traffic(&mut self, map: &GmpMap) {
        // Collect positions for collision checks.
        let car_positions: Vec<(usize, f32, f32, f32)> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter_map(|(i, car)| car.traffic.as_ref().map(|_| (i, car.x, car.y, car.z)))
            .collect();

        // First pass: read road arrows for all traffic cars (immutable borrow).
        let mut arrows: Vec<(usize, u8)> = Vec::new();
        for (idx, car) in self.parked_cars.iter().enumerate() {
            let Some(traffic) = car.traffic.as_ref() else {
                continue;
            };
            let xi = car.x.round() as i32;
            let yi = car.y.round() as i32;
            if let Some(arrow) = self.road_arrow_at(map, xi, yi, 1) {
                arrows.push((idx, arrow));
            }
        }

        // Second pass: update traffic cars mutably.
        for (idx, arrow) in arrows {
            let Some(car) = self.parked_cars.get_mut(idx) else {
                continue;
            };
            let Some(traffic) = car.traffic.as_mut() else {
                continue;
            };

            // 1. Update target angle from the road arrow.
            traffic.target_angle = Self::angle_of_direction(arrow);

            // 2. Turn towards the target angle at the max turn rate.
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

            // 4. Lateral correction towards the lane centre.
            let lateral_error = traffic.lane_offset;
            if lateral_error.abs() > 0.05 {
                let lateral_correction = -lateral_error.signum() * 0.02;
                let (px, py) = Self::perpendicular_offset(traffic.direction, lateral_correction);
                car.x += px;
                car.y += py;
            }

            // 5. Move forward.
            let (dx, dy) = Self::dir_dx_dy(traffic.direction);
            let nx = car.x + dx * traffic.speed;
            let ny = car.y + dy * traffic.speed;

            // 6. Collision: check other traffic cars and peds.
            let mut blocked = false;
            for (jdx, cx, cy, cz) in &car_positions {
                if *jdx == idx {
                    continue;
                }
                if (nx - cx).abs() < car.half_w
                    && (ny - cy).abs() < car.half_h
                    && 1.0 >= *cz
                    && 1.0 < cz + 1.0
                {
                    blocked = true;
                    break;
                }
            }
            // Peds block traffic (the engine's `HandlePedCollision_548BD0` repulses them).
            let ped_positions: Vec<(f32, f32, f32)> =
                self.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
            if ped_blocks_move_index(&ped_positions, None, nx, ny, 1.0).is_some() {
                blocked = true;
            }
            // Walls block traffic.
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

            // 7. Despawn if off-screen or too far.
            if let Some(player) = self.player.as_ref() {
                let dist = ((car.x - player.x).powi(2) + (car.y - player.y).powi(2)).sqrt();
                if dist > 64.0 || car.x < 0.0 || car.x > 255.0 || car.y < 0.0 || car.y > 255.0 {
                    car.traffic = None;
                }
            }
        }
    }

    pub(super) fn dir_dx_dy(dir: u8) -> (f32, f32) {
        match dir {
            ROAD_UP => (0.0, -1.0),
            ROAD_DOWN => (0.0, 1.0),
            ROAD_RIGHT => (1.0, 0.0),
            ROAD_LEFT => (-1.0, 0.0),
            _ => (0.0, 0.0),
        }
    }
}
