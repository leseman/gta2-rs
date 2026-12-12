//! The traffic cars.
//!
//! Traffic cars are spawned from the edges of the view according to the
//! zone's traffic density and good/bad car ratios, then drive along the
//! road arrows of the blocks.  A traffic car is a `ParkedCarSprite` with a
//! `TrafficState`.
//!
//! The module is split into three files, so that no file grows too large:
//!
//! * `traffic.rs` - the types (`ParkedCarSprite`, `TrafficState`,
//!   `TrafficModels`), the damage of the cars and the tick that runs the
//!   whole traffic system.
//! * `traffic/arrows.rs` - the road arrows of the map blocks and the
//!   directions they stand for.
//! * `traffic/spawn.rs` - the spawner: the density of the traffic, the
//!   edges of the view, the lanes of the road and the car models.
//! * `traffic/drive.rs` - the driving: the arrow of the road, the speed,
//!   the collisions and the cars that leave the view.

pub(in crate::renderer) mod ai;
pub(in crate::renderer) mod arrows;
pub(in crate::renderer) mod drive;
pub(in crate::renderer) mod route;
pub(in crate::renderer) mod spawn;

use super::*;
use arrows::angle_of_direction;

/// The most traffic cars on screen at once.
///
/// The engine caps the recycled traffic at 16 cars
/// (`MakeTrafficForCurrCamera_5832C0` refuses to spend more).
pub(super) const MAX_TRAFFIC_CARS: usize = 16;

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
    /// The cars of the gangs of the player's current location
    /// (`Gang::mGangCarModel`); empty until gangs are implemented.
    pub(super) gang: Vec<u8>,
}

impl TrafficModels {
    /// Build the lists from the style file's `CARI` section.
    pub(super) fn new(sty_file: &StyFile) -> Self {
        let mut lists = Self::default();
        let Some(infos) = sty_file.car_info() else {
            return lists;
        };
        for info in infos {
            let list = match info.rating {
                0..=9 => &mut lists.bad,
                10..=19 => &mut lists.average,
                20..=29 => &mut lists.good,
                _ => continue,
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
    /// It is the cardinal direction of the heading of the car
    /// (`CarAI::mCurrDirection`, `Ang16::GetAngleFace`).
    pub(super) direction: u8,
    /// The angle the car wants to point at (degrees, the §24 convention).
    ///
    /// It is the angle of the road direction of the block the car is on.
    pub(super) target_angle: f32,
    /// The current speed in tiles per logic tick.
    pub(super) speed: f32,
    /// The fastest speed this car may reach (`CarAI::field_74_max_speed`).
    pub(super) max_speed: f32,
    /// The lane of the road the car drives in: the distance from the
    /// middle of the road, in tiles, to the right of the driver.
    ///
    /// The engine picks the lane with `GetLaneOffset_5838E0`: the five
    /// lanes of a road are two tiles to the left of its middle, one tile
    /// to the left, the middle itself, one tile to the right and two
    /// tiles to the right.
    pub(super) lane_offset: f32,
    /// `InitCarAIControl_440590`: the car's AI controls it.
    ///
    /// A `TrafficState` means AI control; this makes the engine's split
    /// explicit.  Ordinary traffic has it, parked cars do not.
    pub(super) ai_control: bool,
    /// `StartEngine_426E00`: the engine of the car is running.
    pub(super) engine_started: bool,
    /// `CarAI::mTargetDirection`: the direction the car drives to.
    ///
    /// 0 = straight on, 1 = north, 2 = south, 3 = east, 4 = west.  The
    /// arrows of the road in front of the car set it
    /// (`TrySetTargetDirectionFromArrows_447D40`).
    pub(super) target_direction: u8,
    /// The lane the car drives to when it turns.
    ///
    /// The coordinate of the lane across the road: the x coordinate of the
    /// lane for a car that drives north or south, its y coordinate for a car
    /// that drives east or west.  The lane is the tile of the block that
    /// asks for the turn.
    ///
    /// The engine does not know the lane: it ends the turn when the
    /// cardinal direction of the heading of the car is the direction it
    /// drives to, so the car can be up to 45 degrees off and a whole tile
    /// away from the lane it drives to.  The rebuild keeps the lane, so that
    /// the car steers into it while it turns.
    pub(super) target_lane: Option<f32>,
    /// `CarAI::mFlags` bit 7 (`bTurning`): the car is in a turn.
    pub(super) turning: bool,
    /// `CarAI::mFlags` bit 6 (`bReversing`): the car backs away from an
    /// obstacle.
    pub(super) reversing: bool,
    /// `CarAI::mFlags` bit 4 (`bFlag4`): the block under the car carries
    /// the arrow of the way the car drives.
    pub(super) arrow_ahead: bool,
    /// `CarAI::mFlags` bit 10 (`bFlag10`): the direction assist of the car
    /// is at work.  While it is, the car drives slowly
    /// (`ScanAheadForObstacles_452060`).
    pub(super) direction_assist: bool,
    /// `CarAI::mFlags` bit 14 (`bTargetSetFromArrows`): the arrows of the
    /// road three tiles ahead ask for a turn.
    pub(super) target_from_arrows: bool,
    /// `CarAI::mFlags` bit 8 (`bChangingLane`): the car changes its lane.
    ///
    /// The engine's lane change (`DetectCarAhead_44D1D0`) is not part of
    /// the rebuild yet; the flag is here for the speed control.
    pub(super) changing_lane: bool,
    /// `CarAI::mManeuverActive`: the car is in a manoeuvre of the arrows.
    ///
    /// The engine sets it to 20 when the arrows ask for a turn and never
    /// counts it down.
    pub(super) maneuver_active: u8,
    /// `CarAI::mSeekingRoad`: the car looks for the road.
    ///
    /// The engine sets the flag when the road in front of the car has no
    /// arrow (`FollowRoadDirection_44A1F0`, the `default:` case) and clears
    /// it when the car is on an arrowed road again.  A car that looks for
    /// the road for 200 ticks is abandoned (`CarAI::UpdateDrivingAI_452DF0`).
    pub(super) seeking_road: bool,
    /// `CarAI::mSeekRoadTurn`: where the car looks for the road.
    ///
    /// 0 = straight ahead, 1 = to the left, 2 = to the right, 3 = behind
    /// the car.  The engine looks at the four blocks around the probe of the
    /// car and keeps the first one that carries an arrow.
    pub(super) seek_road_turn: u8,
    /// `CarAI::mOffRoadTimer`: how long the car looks for the road.
    ///
    /// The engine gives the car up after 200 ticks.
    pub(super) off_road_timer: u32,
    /// `CarPhysics::mTurnDirection`: the steering wheel of the car.
    ///
    /// -1 = clockwise, 0 = straight, 1 = anticlockwise.  The engine only
    /// writes the field when it turns the wheel, so the car keeps its
    /// steering when the AI leaves the wheel alone.
    pub(super) turn_direction: i32,
    /// `Car::mAbandoned`: the car is given up.
    ///
    /// The engine abandons a car that looks for the road for 200 ticks; the
    /// rebuild removes the car from the world.
    pub(super) abandoned: bool,
    /// `Car::mBfA6.bTurnLeft`: the turn the car plans at the next
    /// junction.
    pub(super) turn_left: bool,
    /// `Car::mBfA6.bTurnRight`: the turn the car plans at the next
    /// junction.
    pub(super) turn_right: bool,
    /// The junctions of the route the car drives (`CarAI::mRouteIdx`).
    ///
    /// The route comes from the junction graph of the map
    /// (`traffic/route.rs`); the engine reads it from the `RGEN` chunk of
    /// the map file (`RouteFinder::Load_RGEN_588B30`).
    pub(super) route: Vec<u16>,
    /// The index of the route (-1 = no route) (`CarAI::mRouteIdx`).
    pub(super) route_idx: i32,
    /// The position in the route (`CarAI::mRoutePos`).
    pub(super) route_pos: usize,
}

impl TrafficState {
    /// The state of a traffic car that drives in a direction.
    pub(super) fn new(direction: u8, max_speed: f32, lane_offset: f32) -> Self {
        TrafficState {
            direction,
            target_angle: angle_of_direction(direction),
            speed: 0.0,
            max_speed,
            lane_offset,
            ai_control: true,
            engine_started: true,
            target_direction: 0,
            target_lane: None,
            turning: false,
            reversing: false,
            arrow_ahead: false,
            direction_assist: false,
            target_from_arrows: false,
            changing_lane: false,
            maneuver_active: 0,
            seeking_road: false,
            seek_road_turn: 0,
            off_road_timer: 0,
            turn_direction: 0,
            abandoned: false,
            turn_left: false,
            turn_right: false,
            route: Vec::new(),
            route_idx: -1,
            route_pos: 0,
        }
    }
}

/// `threat_reaction_enum::react_as_emergency_1`.
pub(super) const REACT_AS_EMERGENCY_1: u8 = 1;
/// `threat_reaction_enum::run_away_3`.
pub(super) const RUN_AWAY_3: u8 = 3;

/// A dummy driver inside a traffic car (`PedManager::CreateDummyDriver`).
///
/// The original creates a real ped in `ped_state_1::in_car_10` /
/// `ped_state_2::ped2_driving_10`, with occupation `dummy_driver_4`, health
/// 100 and a target door 0.  The rebuild keeps the driver state with the
/// car; it does not render or schedule this ped separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DriverPed {
    /// `ped_ocupation_enum::dummy_driver_4`.
    pub(super) occupation: u8,
    /// `ped_state_1::in_car_10`.
    pub(super) in_car: bool,
    /// `ped_state_2::ped2_driving_10`.
    pub(super) driving: bool,
    /// `set_target_car_door(0)`.
    pub(super) target_car_door: u8,
    /// `set_health(100)`.
    pub(super) health: u32,
    /// `mThreatReaction` (`threat_reaction_enum`): no reaction, emergency,
    /// normal, run away.  `react_as_emergency_1` keeps the player out
    /// (`Car::CanBeEnteredByPed`, `Car::IsDoorLockedForPed`).
    pub(super) threat_reaction: u8,
}

impl DriverPed {
    /// `PedManager::CreateDummyDriver` + `Car::SpawnDriverPed`.
    pub(super) fn dummy_driver() -> Self {
        Self {
            occupation: 4,
            in_car: true,
            driving: true,
            target_car_door: 0,
            health: 100,
            threat_reaction: RUN_AWAY_3,
        }
    }
}

/// The kind of a car (`car_kind`).
///
/// The engine counts the traffic cars in two counters
/// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`).
/// A car that the player takes away from its driver moves from the first
/// counter to the second one (`Car::MarkProtoRecycled`), but both counters
/// count against the limit of the traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CarKind {
    /// `car_kind::parked_car_9`: a car of the level script.  It does not
    /// count against the traffic.
    Parked,
    /// `car_kind::recycled_1`: a traffic car.
    Recycled,
    /// `car_kind::proto_recycled_2`: a traffic car the player took away
    /// from its driver.
    ProtoRecycled,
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
    /// Whether the player has taken the car away from its driver.
    ///
    /// The engine gives the car to the player and the AI of the car is gone
    /// (`Car::AssignDriver` calls `Car::DeAllocateAI` when the new driver
    /// is the player).  The car keeps its physics and its speed, but the
    /// traffic does not drive it any more.
    pub(super) hijacked: bool,
    /// The kind of the car (`car_kind`).
    ///
    /// The engine counts the traffic cars in two counters
    /// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`);
    /// a car the player took away from its driver is a "proto recycled"
    /// car (`Car::MarkProtoRecycled`).
    pub(super) kind: CarKind,
    /// The physics of the car (`CarPhysics`).
    ///
    /// `None` while nobody drives the car: a parked car of the level script
    /// stands still, like in the engine.  The physics is built when the
    /// player gets into the car (or when the traffic starts to drive it).
    pub(super) physics: Option<crate::cars::CarPhysics>,
    /// The dummy driver of a traffic car (`Car::SpawnDriverPed`).
    pub(super) driver: Option<DriverPed>,
    /// The health of the car (0..=[`CAR_MAX_HEALTH`]).
    ///
    /// The bullets that hit the car take its health away, and a car without
    /// health explodes (the notes §28.8).
    pub(super) health: u32,
}

impl ParkedCarSprite {
    /// A car with a dummy driver, AI control and a started engine.
    pub(super) fn is_driven_ai_car(&self) -> bool {
        self.driver.is_some()
            && self
                .traffic
                .as_ref()
                .is_some_and(|traffic| traffic.ai_control && traffic.engine_started)
    }
}

/// The health of a car.
///
/// The engine's cars have a damage value and burn when it is full, but
/// the numbers are not in the notes, so the rebuild picks its own: the
/// health is the same scale as the health of a pedestrian.
pub(super) const CAR_MAX_HEALTH: u32 = 100;

/// A map with a road at the level 0 for the given tiles and arrows.
///
/// The tests of the traffic and of the route finder need a map with a road
/// whose arrows they know; every other tile of the map is empty.
#[cfg(test)]
pub(in crate::renderer) fn test_road_map(roads: &[(i32, i32, u8)]) -> GmpMap {
    let mut blocks = vec![crate::map::BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 1, // a road
    }];
    let mut columns = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            let id = roads
                .iter()
                .find(|(rx, ry, _)| *rx == x && *ry == y)
                .map(|(_, _, arrows)| {
                    let id = blocks.len() as u16;
                    blocks.push(crate::map::BlockInfo {
                        left: 0,
                        right: 0,
                        top: 0,
                        bottom: 0,
                        lid: 0,
                        arrows: *arrows,
                        slope_type: 1,
                    });
                    id
                })
                .unwrap_or(0);
            columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
                height: 1,
                offset: 0,
                block_ids: vec![id],
            });
        }
    }
    GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: Vec::new(),
    }
}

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
        // ones.  A car that the player took from its driver is a traffic
        // car as well: the traffic brings a new one.
        let car = self.parked_cars.remove(index);
        if car.traffic.is_none() && !car.hijacked {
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
        self.removed_car_indices.push(index);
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

    /// Remove a car from the world.
    ///
    /// The indices of the cars shift when one of them is gone, so the
    /// player that sits in a car behind it has to move with it (the
    /// damage of a car does the same).  The index of the removed car is
    /// remembered, so the game can move the radio stations of the cars
    /// behind it as well.
    pub(super) fn remove_car(&mut self, index: usize) {
        if index >= self.parked_cars.len() {
            return;
        }
        self.parked_cars.remove(index);
        if let Some(player) = self.player.as_mut() {
            if let Some(car_index) = player.car_index() {
                if car_index == index {
                    // The player sat in the car that is gone.
                    player.set_in_car(false, None);
                } else if car_index > index {
                    player.set_in_car(true, Some(car_index - 1));
                }
            }
        }
        self.removed_car_indices.push(index);
    }

    /// The indices of the cars that were removed since the last call.
    ///
    /// The radio station of a car is remembered by its index, so the game
    /// has to move the stations of the cars behind a removed car.
    pub fn take_removed_car_indices(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.removed_car_indices)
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

    /// The number of traffic cars on the map.
    ///
    /// The engine has two counters for the traffic
    /// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`);
    /// both of them count against the limit of 16 cars.
    pub(super) fn traffic_car_count(&self) -> usize {
        self.recycled_car_count() + self.proto_recycled_car_count()
    }

    /// The traffic cars that drive by themselves
    /// (`CarManager::mRecycledCars`).
    pub(super) fn recycled_car_count(&self) -> usize {
        self.parked_cars
            .iter()
            .filter(|c| c.kind == CarKind::Recycled)
            .count()
    }

    /// The traffic cars the player took away from their driver
    /// (`CarManager::mProtoRecycledCars`).
    pub(super) fn proto_recycled_car_count(&self) -> usize {
        self.parked_cars
            .iter()
            .filter(|c| c.kind == CarKind::ProtoRecycled)
            .count()
    }

    /// One logic tick of the traffic cars (`TrafficSpawner` + `CarAI`).
    ///
    /// The spawning and the movement are two separate steps: the cars
    /// always move, no matter whether a new car appears or the cap of the
    /// traffic is reached.  See `docs/cars-traffic-plan.md`, Phase 0.
    pub(super) fn tick_traffic(&mut self, map: &GmpMap) {
        // `CarManager::mSpawnBlock` counts down independently of whether a
        // car can be placed.
        self.spawn_block = self.spawn_block.saturating_sub(1);
        // The movement always runs first: a successful spawn or a full cap
        // never keeps the cars that are already there from moving.
        self.move_traffic(map);

        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (cx, cy) = (player.x, player.y);

        // The engine's `TrafficSpawner::GenerateTraffic_583670` iterates all
        // the player cameras and calls `MakeTrafficForCurrCamera_5832C0` for
        // each one.  The rebuild has one camera and one player, so it tries
        // once.
        //
        // The counter of the engine's player grows every tick
        // (`Player::Service_5687F0`).
        self.traffic_counter = self.traffic_counter.saturating_add(1).min(100);

        // The zone of the player decides how much traffic there is and
        // which car models it uses.
        let zone = map.zone_info_at(cx as i32, cy as i32);
        if zone.car_density == 0 {
            return;
        }
        self.spawn_traffic(map, &zone);
    }
}
