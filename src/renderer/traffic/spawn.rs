//! The traffic spawner (`TrafficSpawner`).
//!
//! The engine's spawner puts a traffic car on a road that lies a few tiles
//! outside the view: `SpawnTrafficCar_582480` walks along the edge of the
//! view, five tiles outside it, and looks for a road whose tiles all carry
//! the green arrow of the direction the car will drive.  The car then
//! appears on one of the lanes of that road.
//!
//! How often a car appears is decided by the size of the view and by the
//! car density of the zone (`MakeTrafficForCurrCamera_5832C0` and
//! `SelectTrafficCarModel_444AB0`).

use super::arrows::*;
use super::*;

/// The spawn types of `SpawnTrafficCar_582480`: the edge of the view the
/// car comes from.
pub(in crate::renderer) const SPAWN_TOP: u8 = 1;

pub(in crate::renderer) const SPAWN_BOTTOM: u8 = 2;

pub(in crate::renderer) const SPAWN_RIGHT: u8 = 3;

pub(in crate::renderer) const SPAWN_LEFT: u8 = 4;

/// How far outside the view the traffic appears (`kFpFive_6FF6D4`).
pub(in crate::renderer) const TRAFFIC_SPAWN_DISTANCE: f32 = 5.0;

/// The lane slots of the engine's `GetLaneOffset_5838E0`: the slot 0 is
/// two tiles to the left of the road's middle, slot 4 two tiles to the
/// right.
pub(in crate::renderer) const TRAFFIC_LANE_OFFSETS: [f32; 5] = [-2.0, -1.0, 0.0, 1.0, 2.0];

/// The speed bands of the traffic (`GetRandomTrafficSpeed_583750`), in
/// tiles per logic tick.
pub(in crate::renderer) const TRAFFIC_SPEED_SLOW: (f32, f32) = (0.03, 0.2);

pub(in crate::renderer) const TRAFFIC_SPEED_MEDIUM: (f32, f32) = (0.2, 0.3);

pub(in crate::renderer) const TRAFFIC_SPEED_FAST: (f32, f32) = (0.3, 0.4);

/// The divisor of the traffic density (`MakeTrafficForCurrCamera_5832C0`).
const TRAFFIC_DENSITY_DIVISOR: f32 = 86.0;

/// The traffic density scale by the wanted level of the player.
///
/// `MakeTrafficForCurrCamera_5832C0`: no wanted level or police 1 keeps
/// the traffic, police 3 lowers it to 0.6, police 2 / FBI to 0.8 and
/// SWAT / army to 0.4.
pub(in crate::renderer) fn wanted_traffic_scale(wanted_level: u8) -> f32 {
    match wanted_level {
        0 | 1 => 1.0,
        2 | 5 => 0.8,
        3 => 0.6,
        4 | 6 => 0.4,
        _ => 1.0,
    }
}

/// The top speed of a traffic car, in tiles per logic tick.
///
/// `GetRandomTrafficSpeed_583750`: a top speed of 0.3 or more drives
/// fast, one of 0.2 or more at medium speed and the rest slowly.  The
/// speeds come from the `.gci` file of the original game (`nyc.gci`,
/// `ModelPhysics::mMaxSpeed`); a car without a record uses a placeholder.
const TRAFFIC_FALLBACK_MAX_SPEED: f32 = 0.25;

/// The top speed of a car that stands on a road of a single tile.
///
/// `SpawnTrafficCar_582480`: such a car gets the speed of a slow car
/// (`GetRandomTrafficSpeed(0.03)`).
const TRAFFIC_SLOW_MAX_SPEED: f32 = 0.03;

/// The speed band of a traffic car (`GetRandomTrafficSpeed_583750`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum TrafficSpeedBand {
    Slow,
    Medium,
    Fast,
}

impl TrafficSpeedBand {
    /// The range of the band (tiles per logic tick).
    pub(in crate::renderer) fn range(self) -> (f32, f32) {
        match self {
            TrafficSpeedBand::Slow => TRAFFIC_SPEED_SLOW,
            TrafficSpeedBand::Medium => TRAFFIC_SPEED_MEDIUM,
            TrafficSpeedBand::Fast => TRAFFIC_SPEED_FAST,
        }
    }
}

/// The speed band of a car with the given top speed.
///
/// `GetRandomTrafficSpeed_583750`: a top speed of 0.3 or more is fast, one
/// of 0.2 or more is medium and everything below is slow.
pub(in crate::renderer) fn speed_band(max_speed: f32) -> TrafficSpeedBand {
    if max_speed >= 0.3 {
        TrafficSpeedBand::Fast
    } else if max_speed >= 0.2 {
        TrafficSpeedBand::Medium
    } else {
        TrafficSpeedBand::Slow
    }
}

/// The traffic density scale of the view (`MakeTrafficForCurrCamera_5832C0`).
///
/// The engine multiplies the size of the view with the wanted level of the
/// player and divides it by 86.  It measures the *padded* view bounds
/// (`Camera::UpdateBoundaries_435B90`): the view bounds plus three quarters
/// of a tile on every side.
pub(in crate::renderer) fn traffic_density_scale(view: (f32, f32, f32, f32)) -> f32 {
    let (min_x, min_y, max_x, max_y) = view;
    let w = max_x - min_x + 1.5;
    let h = max_y - min_y + 1.5;
    (w * h) / TRAFFIC_DENSITY_DIVISOR
}

/// The number of ticks between two traffic cars (`SelectTrafficCarModel_444AB0`).
///
/// The car density of the zone (0..1000) and the size of the view decide
/// how many cars there are: the density of the zone is a per mille of the
/// maximum, the engine turns it into a number from 0 to 99 and uses the
/// rest as the number of ticks between two cars.
pub(in crate::renderer) fn traffic_spawn_threshold(zone: &ZoneInfo, density_scale: f32) -> u16 {
    let density_calc = zone.car_density as f32 / 1000.0;
    let density = ((100.0 * density_scale * density_calc) as i32).clamp(0, 99);
    (100 - density) as u16
}

/// The spawn case of `MakeTrafficForCurrCamera_5832C0`.
///
/// Every case starts on one side of the view (`field_8_spawn_side`) and
/// walks the four edges in its own order.  The pairs are the spawn type
/// (the edge of the view) and the arrow direction (the way the car
/// drives).
///
/// The cases differ in more than the order: the fallback that spawns a car
/// in the direction the camera looks (`SpawnTrafficCarFacing_583260`) sits
/// between the edges in every case, and the police at wanted level 3 skip
/// it.
struct SpawnCase {
    /// `field_8_spawn_side`: the corner the walk along the edge starts at.
    side: u8,
    /// The edges the engine tries first.
    leading: &'static [(u8, u8)],
    /// The edges the engine tries after the "facing" spawn.
    trailing: &'static [(u8, u8)],
}

/// The five cases of `MakeTrafficForCurrCamera_5832C0`.
///
/// The engine's switch (`Car.cpp:7144-7198`):
///
/// ```text
/// case 0: side 1; (1,2) (2,1) (4,3) (3,4); then the facing spawn
/// case 1: side 0; (2,1) (4,3) (3,4); facing; (1,2)
/// case 2: side 1; (4,3) (3,4); facing; (1,2) (2,1)
/// case 3: side 0; (3,4); facing; (1,2) (2,1) (4,3)
/// case 4: side 1; facing; (1,2) (2,1) (4,3) (3,4)
/// ```
fn spawn_case(case: u32) -> SpawnCase {
    match case {
        0 => SpawnCase {
            side: 1,
            leading: &[
                (SPAWN_TOP, ROAD_DOWN),
                (SPAWN_BOTTOM, ROAD_UP),
                (SPAWN_LEFT, ROAD_RIGHT),
                (SPAWN_RIGHT, ROAD_LEFT),
            ],
            trailing: &[],
        },
        1 => SpawnCase {
            side: 0,
            leading: &[
                (SPAWN_BOTTOM, ROAD_UP),
                (SPAWN_LEFT, ROAD_RIGHT),
                (SPAWN_RIGHT, ROAD_LEFT),
            ],
            trailing: &[(SPAWN_TOP, ROAD_DOWN)],
        },
        2 => SpawnCase {
            side: 1,
            leading: &[(SPAWN_LEFT, ROAD_RIGHT), (SPAWN_RIGHT, ROAD_LEFT)],
            trailing: &[(SPAWN_TOP, ROAD_DOWN), (SPAWN_BOTTOM, ROAD_UP)],
        },
        3 => SpawnCase {
            side: 0,
            leading: &[(SPAWN_RIGHT, ROAD_LEFT)],
            trailing: &[
                (SPAWN_TOP, ROAD_DOWN),
                (SPAWN_BOTTOM, ROAD_UP),
                (SPAWN_LEFT, ROAD_RIGHT),
            ],
        },
        _ => SpawnCase {
            side: 1,
            leading: &[],
            trailing: &[
                (SPAWN_TOP, ROAD_DOWN),
                (SPAWN_BOTTOM, ROAD_UP),
                (SPAWN_LEFT, ROAD_RIGHT),
                (SPAWN_RIGHT, ROAD_LEFT),
            ],
        },
    }
}

/// The start position of the scan along an edge of the view.
///
/// `SpawnTrafficCar_582480` starts five tiles outside the edge of the
/// view and one tile before its first corner; the side of the view tells
/// it from which corner the walk starts.
fn spawn_start(view: (f32, f32, f32, f32), spawn_type: u8, side: u8) -> (f32, f32, f32, f32) {
    let (min_x, min_y, max_x, max_y) = view;
    let (first_x, step_x) = if side == 0 {
        (min_x - 1.0, 1.0)
    } else {
        (max_x + 1.0, -1.0)
    };
    let (first_y, step_y) = if side == 0 {
        (min_y - 1.0, 1.0)
    } else {
        (max_y + 1.0, -1.0)
    };
    match spawn_type {
        SPAWN_TOP => (first_x, min_y - TRAFFIC_SPAWN_DISTANCE, step_x, 0.0),
        SPAWN_BOTTOM => (first_x, max_y + TRAFFIC_SPAWN_DISTANCE, step_x, 0.0),
        SPAWN_LEFT => (min_x - TRAFFIC_SPAWN_DISTANCE, first_y, 0.0, step_y),
        _ => (max_x + TRAFFIC_SPAWN_DISTANCE, first_y, 0.0, step_y),
    }
}

/// Is the position still on the edge of the view?
///
/// `TrafficSpawner::IsInsideCameraEdge_582360` bounds the walk along the
/// edge: on the first side the walk stops one tile before the far corner
/// of the view, on the second side one tile after it.
fn inside_camera_edge(
    spawn_type: u8,
    x: f32,
    y: f32,
    side: u8,
    view: (f32, f32, f32, f32),
) -> bool {
    let (min_x, min_y, max_x, max_y) = view;
    match spawn_type {
        SPAWN_TOP | SPAWN_BOTTOM => {
            if side == 0 {
                x < max_x - 1.0
            } else {
                x > min_x + 1.0
            }
        }
        _ => {
            if side == 0 {
                y < max_y - 1.0
            } else {
                y > min_y + 1.0
            }
        }
    }
}

/// The axis-aligned rectangle checked before a car is placed
/// (`Fix16_Rect`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::renderer) struct SpawnRect {
    pub(in crate::renderer) left: f32,
    pub(in crate::renderer) right: f32,
    pub(in crate::renderer) top: f32,
    pub(in crate::renderer) bottom: f32,
}

impl SpawnRect {
    /// A rectangle `half_w`/`half_h` around (x, y).
    pub(in crate::renderer) fn centered(x: f32, y: f32, half_w: f32, half_h: f32) -> Self {
        Self {
            left: x - half_w,
            right: x + half_w,
            top: y - half_h,
            bottom: y + half_h,
        }
    }
}

/// Do two horizontal rectangles overlap?  (`Fix16_Rect::AABB_Intersects`.)
pub(in crate::renderer) fn rects_overlap(a: SpawnRect, b: SpawnRect) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

/// The tiles of a rectangle, inclusive on both ends
/// (`EveryTileMatchesArrowType_59DFB0`).
fn rect_tiles(rect: SpawnRect) -> (i32, i32, i32, i32) {
    (
        rect.left.floor() as i32,
        rect.right.floor() as i32,
        rect.top.floor() as i32,
        rect.bottom.floor() as i32,
    )
}

/// Does a spawn rectangle overlap any of these cars?  (`CheckRectForCollisions`.)
pub(in crate::renderer) fn rect_overlaps_cars(
    rect: SpawnRect,
    z: f32,
    cars: &[ParkedCarSprite],
) -> bool {
    cars.iter().any(|car| {
        rects_overlap(
            rect,
            SpawnRect::centered(car.x, car.y, car.half_w, car.half_h),
        ) && z >= car.z - 1.0
            && z < car.z + 1.0
    })
}

/// Does a spawn rectangle overlap any pedestrian?  (`CheckRectForCollisions`.)
pub(in crate::renderer) fn rect_overlaps_peds(
    rect: SpawnRect,
    z: f32,
    peds: &[Ped],
    player: Option<(f32, f32, f32)>,
) -> bool {
    let ped_half = PED_HALF_SIZE;
    peds.iter().any(|ped| {
        rects_overlap(rect, SpawnRect::centered(ped.x, ped.y, ped_half, ped_half))
            && z >= ped.z
            && z < ped.z + 1.0
    }) || player.is_some_and(|(x, y, pz)| {
        rects_overlap(rect, SpawnRect::centered(x, y, ped_half, ped_half))
            && z >= pz
            && z < pz + 1.0
    })
}

/// The zone type `RectOverlapsZone(2)` checks (`traffic_light`).
pub(in crate::renderer) const SPAWN_BLOCKED_ZONE_TYPE: u8 = 2;

/// Does a rectangle overlap a zone of `zone_type`?  (`RectOverlapsZone`.)
pub(in crate::renderer) fn rect_overlaps_zone(
    map: &GmpMap,
    rect: SpawnRect,
    zone_type: u8,
) -> bool {
    let (left, right, top, bottom) = rect_tiles(rect);
    for tile_y in top.clamp(0, 255)..=bottom.clamp(0, 255) {
        for tile_x in left.clamp(0, 255)..=right.clamp(0, 255) {
            if map.zone_of_type_at(tile_x, tile_y, zone_type).is_some() {
                return true;
            }
        }
    }
    false
}

/// The padded view bounds (`Camera::UpdateBoundaries_435B90`): the view
/// plus three quarters of a tile on every side.
pub(in crate::renderer) fn padded_view_bounds(view: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (min_x, min_y, max_x, max_y) = view;
    (min_x - 0.75, min_y - 0.75, max_x + 0.75, max_y + 0.75)
}

/// `Game::IsRectVisibleToAnyPlayer` / `Camera::IsRectInBounds`.
pub(in crate::renderer) fn rect_visible_to_view(
    rect: SpawnRect,
    view: (f32, f32, f32, f32),
) -> bool {
    let (min_x, min_y, max_x, max_y) = padded_view_bounds(view);
    rect.top <= max_y && rect.bottom >= min_y && rect.left <= max_x && rect.right >= min_x
}

/// `Fix16_Rect::IsRectBlockedByMap`.
///
/// The arrow check has already proved that every rect tile is matching
/// road; this checks walls on the rectangle's boundary.  Gradient slope
/// rejection is done by `spawn_at`.  Conservative on purpose: any boundary
/// wall that stops peds/cars rejects the spawn.
pub(in crate::renderer) fn rect_blocked_by_map(map: &GmpMap, rect: SpawnRect, level: i32) -> bool {
    use crate::map::{face_wall, FaceSide};
    let (left, right, top, bottom) = rect_tiles(rect);
    let left = left.clamp(0, 255);
    let right = right.clamp(0, 255);
    let top = top.clamp(0, 255);
    let bottom = bottom.clamp(0, 255);
    for tile_y in top..=bottom {
        for tile_x in left..=right {
            let Some(block) = map.block_at(tile_x, tile_y, level) else {
                return true;
            };
            if (tile_x == left && face_wall(block.face(FaceSide::Left)))
                || (tile_x == right && face_wall(block.face(FaceSide::Right)))
                || (tile_y == top && face_wall(block.face(FaceSide::Top)))
                || (tile_y == bottom && face_wall(block.face(FaceSide::Bottom)))
                || map.diagonal_solid_at(tile_x as f32 + 0.5, tile_y as f32 + 0.5, level)
            {
                return true;
            }
        }
    }
    false
}

/// Do all the tiles of the rectangle around the position carry the arrow?
///
/// `Fix16_Rect::EveryTileMatchesArrowType_59DFB0`: every tile of the
/// rectangle has to be a road whose green arrow is exactly the wanted
/// one.
fn every_tile_matches_arrow(
    map: &GmpMap,
    level: i32,
    center_x: f32,
    center_y: f32,
    half_w: f32,
    half_h: f32,
    dir: u8,
) -> bool {
    let left = (center_x - half_w).floor() as i32;
    let right = (center_x + half_w).floor() as i32;
    let top = (center_y - half_h).floor() as i32;
    let bottom = (center_y + half_h).floor() as i32;
    for tile_y in top..=bottom {
        for tile_x in left..=right {
            let Some(block) = map.block_at(tile_x, tile_y, level) else {
                return false;
            };
            if !block_matches_arrow(block.arrows, dir) {
                return false;
            }
        }
    }
    true
}

/// Is the lane at the given tile a road with the wanted arrow?
///
/// The engine checks the lanes next to the spawn tile with
/// `IsFlatRoadAt_583870` (a flat road) and with
/// `EveryTileMatchesArrowType_59DFB0` (the arrow of the direction).
fn lane_matches(map: &GmpMap, tile_x: i32, tile_y: i32, dir: u8, half_w: f32, half_h: f32) -> bool {
    let Some((level, block)) = map.highest_block_at(tile_x, tile_y) else {
        return false;
    };
    if block.block_type() != BlockType::Road || slope_gradient(block.slope_type).is_some() {
        return false;
    }
    every_tile_matches_arrow(
        map,
        level,
        tile_x as f32 + 0.5,
        tile_y as f32 + 0.5,
        half_w,
        half_h,
        dir,
    )
}

impl MapRenderer {
    /// Spawn a traffic car for the zone of the player.
    ///
    /// `TrafficSpawner::MakeTrafficForCurrCamera_5832C0`: the size of the
    /// view and the car density of the zone decide how often a car
    /// appears, the RNG picks one of five cases, and every case has its
    /// own order of the edges of the view.
    ///
    /// The fallback that spawns a car in the direction the camera looks
    /// (`SpawnTrafficCarFacing_583260`) is only used when the owner of the
    /// camera moves and the wanted level is below police 3.
    pub(in crate::renderer) fn spawn_traffic(&mut self, map: &GmpMap, zone: &ZoneInfo) -> bool {
        // The engine refuses to have more than 16 recycled cars: the cars
        // the player took away from their driver count as well
        // (`CarManager::mRecycledCars` + `CarManager::mProtoRecycledCars`).
        if self.recycled_car_count() + self.proto_recycled_car_count() >= MAX_TRAFFIC_CARS {
            return false;
        }
        // `CarManager::mSpawnBlock`: no new car while spawning is blocked.
        if self.spawn_block > 0 {
            return false;
        }
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        // `CarManager::SpawnCarOnRoadNetwork_444A70`: the car of the gang at
        // the player's place (`mPlayer->get_gang_curr_location()`), so the
        // gang of a car is decided once per spawn and not at the place the
        // car appears.
        let gang = self
            .gang_at(map, player.x.floor() as i32, player.y.floor() as i32)
            .cloned();
        let gang = gang.as_ref();
        let view = self.view_bounds(player.z);
        let density_scale = traffic_density_scale(view) * wanted_traffic_scale(self.wanted_level);
        let threshold = traffic_spawn_threshold(zone, density_scale);
        // The counter of the engine's player
        // (`field_680_traffic_spawn_counter`) has to reach the threshold
        // before a car appears.
        if self.traffic_counter < threshold {
            return false;
        }
        // `Car.cpp:7483`: the spawner rolls the roadblock of the police on
        // every spawn attempt (`Police::TryBeginRoadblock_577320`); a
        // begun roadblock takes the place of the car that would appear
        // (`Car.cpp:7718`).
        if self.try_begin_roadblock() {
            self.try_create_roadblock(map);
            self.reset_traffic_counter(threshold);
            return true;
        }
        // The engine picks one of five cases with the RNG; every case has
        // its own order of the edges of the view and its own side to
        // start on.
        let case = spawn_case(self.traffic_rng.int(5));
        let blocked_direction = 0u8; // `MakeTrafficForCurrCamera_5832C0`
        for &(spawn_type, arrow_direction) in case.leading {
            if self.try_spawn_traffic(
                map,
                zone,
                spawn_type,
                arrow_direction,
                blocked_direction,
                case.side,
                view,
                gang,
            ) {
                self.reset_traffic_counter(threshold);
                return true;
            }
        }
        // `MakeTrafficForCurrCamera_5832C0`: the car that drives in the
        // direction the camera looks is only spawned when the owner of the
        // camera moves and the police are not after the player.
        if self.wanted_level < POLICE_WANTED_LEVEL_3 && self.camera_owner_is_moving() {
            let (spawn_type, arrow_direction) = self.camera_facing_spawn();
            if self.try_spawn_traffic(
                map,
                zone,
                spawn_type,
                arrow_direction,
                blocked_direction,
                case.side,
                view,
                gang,
            ) {
                self.reset_traffic_counter(threshold);
                return true;
            }
        }
        for &(spawn_type, arrow_direction) in case.trailing {
            if self.try_spawn_traffic(
                map,
                zone,
                spawn_type,
                arrow_direction,
                blocked_direction,
                case.side,
                view,
                gang,
            ) {
                self.reset_traffic_counter(threshold);
                return true;
            }
        }
        false
    }

    /// The counter of the player waits for the next car
    /// (`Player::field_680_traffic_spawn_counter`).
    fn reset_traffic_counter(&mut self, threshold: u16) {
        if self.traffic_counter > threshold {
            self.traffic_counter -= threshold;
        } else {
            self.traffic_counter = 0;
        }
    }

    /// The spawn of the car that drives in the direction the camera looks
    /// (`TrafficSpawner::SpawnTrafficCarFacing_583260`).
    ///
    /// The engine spawns the car on the edge of the view that is in the
    /// direction the camera looks, and the car drives that way.  The spawn
    /// type and the arrow have the same number: 1 is the top edge and the
    /// arrow up, 2 the bottom edge and the arrow down, 3 the right edge and
    /// the arrow right, 4 the left edge and the arrow left.
    pub(in crate::renderer) fn camera_facing_spawn(&self) -> (u8, u8) {
        let face = ai::angle_face(self.camera_target_facing_angle());
        (face, face)
    }

    /// Try to spawn a traffic car on the given edge of the view.
    ///
    /// `SpawnTrafficCar_582480(spawn_type, arrow_direction,
    /// blocked_direction)` walks along the edge of the view, five tiles
    /// outside it, and looks for a road whose tiles all carry the green
    /// arrow of the direction the car drives.
    pub(in crate::renderer) fn try_spawn_traffic(
        &mut self,
        map: &GmpMap,
        zone: &ZoneInfo,
        spawn_type: u8,
        arrow_direction: u8,
        blocked_direction: u8,
        side: u8,
        view: (f32, f32, f32, f32),
        gang: Option<&crate::gangs::Gang>,
    ) -> bool {
        // `SpawnTrafficCar_582480`: this direction may not come in.
        if arrow_direction == blocked_direction {
            return false;
        }
        // The engine draws the roll that picks the lane once, before it
        // walks along the edge of the view (`DAT_006FF8C4`).
        let lane_roll = self.traffic_rng.int(100);
        let (mut x, mut y, step_x, step_y) = spawn_start(view, spawn_type, side);
        loop {
            if !(0.0..255.0).contains(&x) || !(0.0..255.0).contains(&y) {
                return false;
            }
            if self.spawn_at(map, zone, x, y, arrow_direction, view, lane_roll, gang) {
                return true;
            }
            x += step_x;
            y += step_y;
            if !inside_camera_edge(spawn_type, x, y, side, view) {
                return false;
            }
        }
    }

    /// Try to spawn a traffic car at the given world position.
    ///
    /// The engine's spawner looks at the tiles of the car's rectangle: they
    /// have to be flat road with the green arrow of the direction the car
    /// drives.  The car then takes one of the lanes of the road
    /// (`GetLaneOffset_5838E0`).
    ///
    /// `lane_roll` is the roll of the engine that picks the lane
    /// (`DAT_006FF8C4`): the engine draws it once, before it walks along the
    /// edge of the view.
    #[allow(clippy::too_many_arguments)]
    fn spawn_at(
        &mut self,
        map: &GmpMap,
        zone: &ZoneInfo,
        x: f32,
        y: f32,
        arrow_direction: u8,
        view: (f32, f32, f32, f32),
        lane_roll: u32,
        gang: Option<&crate::gangs::Gang>,
    ) -> bool {
        let tile_x = x.floor() as i32;
        let tile_y = y.floor() as i32;
        let Some((level, block)) = map.highest_block_at(tile_x, tile_y) else {
            return false;
        };
        // The traffic only drives on flat roads (`IsFlatRoadAt_583870`).
        if block.block_type() != BlockType::Road || slope_gradient(block.slope_type).is_some() {
            return false;
        }
        let nav_x = tile_x as f32 + 0.5;
        let nav_y = tile_y as f32 + 0.5;

        // The model of the car decides how big it is; the engine swaps the
        // width and the height of a car that drives sideways
        // (`SwapIf3or4_41FE40`) and makes its rectangle a half longer
        // along the way it drives.
        let Some(model) = self.pick_traffic_model(zone, gang) else {
            return false;
        };
        let car_info = self.car_info_of(model);
        let (mut half_w, mut half_h) = car_info
            .as_ref()
            .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        if matches!(arrow_direction, ROAD_RIGHT | ROAD_LEFT) {
            std::mem::swap(&mut half_w, &mut half_h);
            half_w *= 1.5;
        } else {
            half_h *= 1.5;
        }

        // The tiles of the car's rectangle have to carry the arrow of the
        // direction the car drives.
        if !every_tile_matches_arrow(map, level, nav_x, nav_y, half_w, half_h, arrow_direction) {
            return false;
        }

        // The zone of the spawn position decides whether there is any
        // traffic there at all.
        let spawn_zone = map.zone_info_at(nav_x as i32, nav_y as i32);
        if spawn_zone.car_density == 0 {
            return false;
        }

        // The speed of the car comes from its top speed (the `.gci` file
        // of the original game).
        let (mut band, mut speed) = self.traffic_speed(model);

        // The lanes next to the tile: the engine counts the road tiles
        // around the spawn tile and picks the lane the car drives on.
        let (step_x, step_y) = lane_step(arrow_direction);
        let mut first_idx = 2usize;
        let mut last_idx = 2usize;
        let mut road_len = 1usize;
        if lane_matches(
            map,
            tile_x - step_x as i32,
            tile_y - step_y as i32,
            arrow_direction,
            half_w,
            half_h,
        ) {
            first_idx = 1;
            road_len += 1;
        }
        if lane_matches(
            map,
            tile_x - 2 * step_x as i32,
            tile_y - 2 * step_y as i32,
            arrow_direction,
            half_w,
            half_h,
        ) {
            first_idx = 0;
            road_len += 1;
        }
        if lane_matches(
            map,
            tile_x + step_x as i32,
            tile_y + step_y as i32,
            arrow_direction,
            half_w,
            half_h,
        ) {
            last_idx = 3;
            road_len += 1;
        }
        if lane_matches(
            map,
            tile_x + 2 * step_x as i32,
            tile_y + 2 * step_y as i32,
            arrow_direction,
            half_w,
            half_h,
        ) {
            last_idx = 4;
            road_len += 1;
        }

        // A car on a road of a single tile drives slowly
        // (`SpawnTrafficCar_582480`: `GetRandomTrafficSpeed(0.03)`).
        if road_len == 1 {
            let (slow_band, slow_speed) = self.traffic_speed_of(TRAFFIC_SLOW_MAX_SPEED);
            band = slow_band;
            speed = slow_speed;
        }

        // The engine picks the lane by the speed band and a roll from 0 to
        // 99 (`SpawnTrafficCar_582480`, the global `DAT_006FF8C4`): a fast
        // car takes the outer lane, a slow one the inner.
        let front = TRAFFIC_LANE_OFFSETS[last_idx];
        let back = TRAFFIC_LANE_OFFSETS[first_idx];
        let middle = (back + front) / 2.0;
        let lane_offset = match band {
            TrafficSpeedBand::Fast => match lane_roll {
                0 => front,
                1 | 2 => middle,
                _ => back,
            },
            TrafficSpeedBand::Medium => {
                if lane_roll > 1 {
                    middle
                } else {
                    front
                }
            }
            TrafficSpeedBand::Slow => front,
        };

        // The car appears in the middle of the tile of its lane.
        let (offset_x, offset_y) = perpendicular_offset(arrow_direction, lane_offset);
        let spawn_x = (tile_x as f32 + offset_x).floor() + 0.5;
        let spawn_y = (tile_y as f32 + offset_y).floor() + 0.5;

        // The final rectangle at the place the car really appears:
        // matching road, no blocking walls, no sprite, no zone and not
        // visible to any player (`CheckRectForCollisions_477F60`,
        // `IsRectBlockedByMap_59DE80`, `RectOverlapsZone_59DF20`,
        // `IsRectVisibleToAnyPlayer_4B9B10`).
        let rect = SpawnRect::centered(spawn_x, spawn_y, half_w, half_h);
        let z = level as f32 + 1.0;
        if !every_tile_matches_arrow(
            map,
            level,
            spawn_x,
            spawn_y,
            half_w,
            half_h,
            arrow_direction,
        ) {
            return false;
        }
        if rect_blocked_by_map(map, rect, level) {
            return false;
        }
        if rect_overlaps_cars(rect, z, &self.parked_cars)
            || rect_overlaps_peds(
                rect,
                z,
                &self.peds,
                self.player
                    .as_ref()
                    .map(|player| (player.x, player.y, player.z)),
            )
            || rect_overlaps_zone(map, rect, SPAWN_BLOCKED_ZONE_TYPE)
            || rect_visible_to_view(rect, view)
        {
            return false;
        }

        // A car of the gang wears the remap of its gang
        // (`NewCar->mCarSprite->SetRemap(gang_car_remap)`; 255 gives the car
        // its own palette, `SetPaletteSprites_420700`), and every other car
        // takes one of its own (`AssignRandomRemap_43A7D0`: with `num_remaps`
        // remaps, roll `num_remaps + 1`; the last choice restores the car's
        // own palette).
        let gang_car = gang.filter(|gang| model == gang.car_model as u8);
        let remap_choice = match gang_car {
            Some(gang) if gang.car_remap != 0xFF => Some(gang.car_remap as u8),
            // A gang remap of 255 keeps the car's own palette
            // (`Sprite::SetPaletteSprites_420700`).
            Some(_) => None,
            _ => pick_remap(
                &mut self.traffic_rng,
                car_info
                    .as_ref()
                    .map(|c| c.remaps.as_slice())
                    .unwrap_or(&[]),
            ),
        };

        // The driver of the car of a gang is a member of the gang
        // (`Car::AddGangDriver_4304A0` -> `PedManager::
        // SpawnGangDriver_50AF90`): not an ordinary civilian.  When the
        // player takes the car (or the driver is shot out of it), the
        // member of the gang steps out, wearing the remap and the weapon
        // of his gang (`spawn_robbed_driver`).
        let driver = gang_car
            .map(|gang| DriverPed::gang_driver(gang.name.clone()))
            .unwrap_or_else(DriverPed::dummy_driver);

        // The gang icon on the roof of the car of the gang
        // (`Car::AttachGangIcon_440660`): the picture of the object
        // `arrow_colour + 286` (`objects::kill_frenzy_icon_286` to
        // `objects::russian_mafia_icon_293`), attached to the centre of the
        // car and turned with it.
        let gang_icon = gang_car
            .map(|gang| gang.arrow_colour as u16 + 286)
            .filter(|icon| (286..=293).contains(icon))
            .and_then(|icon| self.code_object_sprites(icon).into_iter().next())
            .map(|sprite| AttachedSprite {
                sprite,
                texture: None,
            });

        // Decode the sprite of the car.
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite_index = car_info
            .as_ref()
            .map(|c| c.sprite as usize + bases[0] as usize)
            .unwrap_or(0);
        let sprite_palette = match remap_choice {
            Some(remap) => crate::sty::SpritePalette::CarRemap(remap),
            None => crate::sty::SpritePalette::Own,
        };
        let sprite = match self
            .sty_file
            .parse_sprite(&self.pal_data, sprite_index, sprite_palette)
        {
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

        let angle = angle_of_direction(arrow_direction);
        let half_w = car_info.as_ref().map(|c| c.w as f32 / 128.0).unwrap_or(0.4);
        let half_h = car_info.as_ref().map(|c| c.h as f32 / 128.0).unwrap_or(0.4);
        // The traffic drives with the physics of its model, but the player
        // does not drive it: the steering of the AI does not get weaker
        // with the speed (`CarPhysics::UpdateSteeringAngle_562560`).
        let mut physics = self.new_traffic_physics(model as u16, half_w, half_h);
        physics.place(spawn_x, spawn_y, angle);
        physics.z = z;
        self.parked_cars.push(ParkedCarSprite {
            model: model as u16,
            x: spawn_x,
            y: spawn_y,
            z,
            rotation: angle,
            // 255 is the own palette (`ParkedCarSprite::remap`).
            remap: remap_choice.unwrap_or(255),
            half_w,
            half_h,
            enterable: true,
            sprite,
            texture: None,
            damage_sprite: None,
            damage_texture: None,
            traffic: Some(TrafficState::new(arrow_direction, speed, lane_offset)),
            hijacked: false,
            // The traffic car is a recycled car (`car_kind::recycled_1`).
            kind: CarKind::Recycled,
            // `SpawnDriverPed` + `InitCarAIControl` + `StartEngine`.
            driver: Some(driver),
            damage: crate::cars::CarDamage::new(),
            flags: 0,
            // A car of the traffic has no alarm: the level script gives the
            // alarm to the cars of the level (`GIVE_CAR_ALARM`).
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            // `Car::InitDoors_441A70`: the doors of the car are closed.
            doors: crate::cars::doors::CarDoors::new(
                car_info.as_ref().map(|c| c.num_doors as usize).unwrap_or(0),
            ),
            physics: Some(physics),
            // `StartEngine_426E00`: the engine of a car of the traffic runs
            // from the start.
            engine_status: crate::cars::engine::EngineStatus::On,
            horn: crate::cars::horn::Horn::new(),
            emergency_lights: false,
            trailer_link: None,
            scale: 1.0,
            cargo: None,
            car_weapons: [None; 5],
            bomb_armed: false,
            bomb_timer: 0,
            on_crane_hook: None,
            gang_icon,
            turret: None,
            turret_offset: 0.0,
            crash_cooldown: 0,
            var_index: usize::MAX,
            // The car stands still when it appears: it has no speed yet.
            last_speed: 0.0,
        });
        true
    }

    /// The speed of a traffic car (`GetRandomTrafficSpeed_583750`).
    ///
    /// The band of the speed comes from the top speed of the car model; the
    /// speed itself is a random value inside the band.
    fn traffic_speed(&mut self, model: u8) -> (TrafficSpeedBand, f32) {
        let max_speed = self
            .model_physics
            .max_speed(model)
            .unwrap_or(TRAFFIC_FALLBACK_MAX_SPEED);
        self.traffic_speed_of(max_speed)
    }

    /// The speed of a traffic car with the given top speed
    /// (`GetRandomTrafficSpeed_583750`).
    pub(in crate::renderer) fn traffic_speed_of(
        &mut self,
        max_speed: f32,
    ) -> (TrafficSpeedBand, f32) {
        let band = speed_band(max_speed);
        let (lo, hi) = band.range();
        let roll = self.traffic_rng.int(100) as f32 / 100.0;
        (band, lo + roll * (hi - lo))
    }

    /// The model of the next traffic car (`SelectTrafficCarModel_444AB0`).
    ///
    /// The zone's ratios pick good, bad, police, gang or average cars;
    /// among the lists a model is drawn at random.  The police cars are
    /// `COPCAR` (model 12); the gang cars come from the gangs of the
    /// player's current location, which are not implemented yet, so the
    /// gang share can leave a roll unfilled.  The wanted-level scaling of
    /// the density is applied in [`MapRenderer::spawn_traffic`].
    pub(in crate::renderer) fn pick_traffic_model(
        &mut self,
        zone: &ZoneInfo,
        gang: Option<&crate::gangs::Gang>,
    ) -> Option<u8> {
        let value = self.traffic_rng.int(1000);
        let good_ratio = zone.good_car_ratio.max(0) as u32;
        let bad_ratio = zone.bad_car_ratio.max(0) as u32;
        let police_ratio = zone.police_car_ratio.max(0) as u32;
        let gang_ratio = zone.gang_car_ratio.max(0) as u32;
        if value < good_ratio {
            pick_from_list(&mut self.traffic_rng, &self.traffic_models.good)
        } else if value < good_ratio + bad_ratio {
            pick_from_list(&mut self.traffic_rng, &self.traffic_models.bad)
        } else if value < good_ratio + bad_ratio + police_ratio {
            Some(POLICE_CAR_MODEL)
        } else if value < good_ratio + bad_ratio + police_ratio + gang_ratio {
            // The car of the gang at the player's place
            // (`CarManager::SpawnCarOnRoadNetwork_444A70`); a gang without a
            // respect change gives no car at all.
            match gang {
                Some(gang) if gang.kill_respect != 0 => Some(gang.car_model as u8),
                _ => None,
            }
        } else {
            pick_from_list(&mut self.traffic_rng, &self.traffic_models.average)
        }
    }
}

/// The police car model (`car_model_enum::COPCAR`, `SelectTrafficCarModel_444AB0`).
pub(in crate::renderer) const POLICE_CAR_MODEL: u8 = 12;

/// The wanted level of the police at which the traffic changes
/// (`cop_level_enum::police_3`).
///
/// `MakeTrafficForCurrCamera_5832C0` only spawns the car that drives in the
/// direction the camera looks when the police are below this level.
pub(in crate::renderer) const POLICE_WANTED_LEVEL_3: u8 = 3;

/// `AssignRandomRemap_43A7D0`.
///
/// With `num_remaps`, roll `num_remaps + 1`.  Values below `num_remaps`
/// pick `remaps[value]`; the last value resets the sprite to its own
/// palette (`SetPaletteSprites_420700`).  Returns `None` for that last
/// choice and when the model has no remaps; `Some(remap)` otherwise.
pub(in crate::renderer) fn pick_remap(rng: &mut PedRng, remaps: &[u8]) -> Option<u8> {
    if remaps.is_empty() {
        return None;
    }
    let index = rng.int(remaps.len() as u32 + 1) as usize;
    if index == remaps.len() {
        None
    } else {
        Some(remaps[index])
    }
}

/// Pick a random model from a list, `None` when the list is empty.
fn pick_from_list(rng: &mut PedRng, list: &[u8]) -> Option<u8> {
    if list.is_empty() {
        return None;
    }
    let index = rng.int(list.len() as u32) as usize;
    Some(list[index])
}
