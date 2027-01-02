//! The AI of the traffic cars (`CarAI`).
//!
//! The engine's traffic AI is not a kinematic follower: it is a driver that
//! reads the map, probes ahead and writes the pedals and the steering wheel
//! of the car.  The chain is `Car::PoolUpdate_443170` ->
//! `CarAI::AI_Service_453BB0` -> `CarAI::UpdateDriving_453470` ->
//! `CarAI::UpdateDrivingAI_452DF0`, and the result goes into the physics
//! of the car (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`).
//!
//! **The traffic AI does not use the input path of the player**: it writes
//! the fields of the physics itself (`CarPhysics::mIsForwardGasOn`,
//! `mIsFootBrakeOn`, `mIsBackwardGasOn`, `mIsCoasting`, `mIsHandBrakeOn`
//! and `mTurnDirection`), because `CarPhysics::HandleUserInputs_55A860`
//! turns the brake into the reverse gear and the accelerator into the brake
//! of a car that drives backwards.  The rebuild does the same.
//!
//! The steps of the rebuild:
//!
//! 1. the direction the car drives in is the cardinal direction of its
//!    heading (`Ang16::GetAngleFace`);
//! 2. the car looks for the obstacles in its way
//!    (`ScanAheadForObstacles_452060`, `ReactToNearbyCar_451980`,
//!    `ReactToNearbyPed_451FF0`) and brakes for them;
//! 3. the arrows of the road in front of the car say where it drives to
//!    (`CheckRoadAhead_448770`, `TrySetTargetDirectionFromArrows_447D40`);
//! 4. the car keeps to the middle of its lane
//!    (`ManageTrafficCarDirection_448CE0`, `FollowRoadDirection_44A1F0`);
//! 5. the pedals follow the wanted speed of the car
//!    (`ScanAheadForObstacles_452060`).
//!
//! The route of the car (`CarAI::mRouteIdx`, `CarAI::mRoutePos`) comes from
//! the junction graph of the map (`traffic/route.rs`); it tells the car
//! which way the next junction goes (`CarAI::PlanTurnAtNextJunction_447710`).
//!
//! The parts of the engine's AI that the rebuild does not have yet are the
//! chase state machine (`UpdateStateMachine_44E560`), the lane change
//! (`DetectCarAhead_44D1D0`, `AlignToLaneCenter_44AF00`) and the traffic
//! lights.  The pursuit of the police has its own branch in
//! [`traffic_inputs`] (`CarAI::UpdateChase_44E0C0`, `traffic/police.rs`),
//! and the roadblocks of the police are parked cars with barriers and
//! guards (`traffic/police.rs`).

use super::arrows::*;
use super::route::{RouteFinder, ARROW_GREEN};
use super::*;
use crate::cars::physics::{angle_delta, rotate_vector};
use crate::cars::CarPhysics;
use crate::map::{BlockInfo, BlockType, GmpMap, RouteGraph, RouteJunction};
use crate::renderer::car::{boxes_overlap, CarBox};

/// The lane centre: the part of the tile between 0.4 and 0.6.
///
/// `ManageTrafficCarDirection_448CE0` keeps the car in the middle of the
/// tile it drives through.
pub(in crate::renderer) const AI_LANE_MIN: f32 = 0.4;

/// The upper end of the lane centre.
pub(in crate::renderer) const AI_LANE_MAX: f32 = 0.6;

/// The outer gate of the lane keeping for a car that drives north
/// (`kAng10`).
pub(in crate::renderer) const AI_GATE_NORTH: f32 = 10.0;

/// The outer gate of the lane keeping for the other directions.
///
/// The engine writes the gate of the south, the east and the west as two
/// `kAng4` (`CarAI.cpp:1325`, `:1433`, `:1543`), so it is eight degrees and
/// not ten.
pub(in crate::renderer) const AI_GATE: f32 = 8.0;

/// The inner dead zone of the lane keeping (`kAng4`).
pub(in crate::renderer) const AI_INNER_DEAD_ZONE: f32 = 4.0;

/// The speed limit of a car that is not exactly in the middle of its lane
/// (`ScanAheadForObstacles_452060`, `kFpPoint06`).
pub(in crate::renderer) const AI_SLOW_SPEED: f32 = 0.06;

/// The speed above which the car brakes with the handbrake as well
/// (`kFpPoint1`).
pub(in crate::renderer) const AI_HAND_BRAKE_SPEED: f32 = 0.1;

/// The speed above which the car brakes (`kFpPoint09`).
pub(in crate::renderer) const AI_BRAKE_SPEED: f32 = 0.09;

/// The speed above which the car brakes and pulls the handbrake when the
/// road is blocked (`kFpPoint4`).
pub(in crate::renderer) const AI_BLOCKED_SPEED: f32 = 0.4;

/// The distance of the first obstacle probe (`ScanAheadForObstacles_452060`:
/// one tile plus three quarters of a tile).
pub(in crate::renderer) const AI_PROBE_FAR: f32 = 1.75;

/// The distance of the second obstacle probe.
pub(in crate::renderer) const AI_PROBE_NEAR: f32 = 1.0;

/// The distance of the arrow probe of `CheckRoadAhead_448770`.
pub(in crate::renderer) const AI_ARROW_PROBE: f32 = 0.8;

/// The distance of the arrow probe while the car turns clockwise.
pub(in crate::renderer) const AI_ARROW_PROBE_TURNING: f32 = 0.4;

/// The distance of the arrow probe while the car drives slowly.
pub(in crate::renderer) const AI_ARROW_PROBE_SLOW: f32 = 0.2;

/// The speed below which the arrow probe comes closer (`kFpPoint04`).
pub(in crate::renderer) const AI_SLOW_CAR_SPEED: f32 = 0.04;

/// The distance of the far arrow probe of `CheckRoadAhead_448770`.
pub(in crate::renderer) const AI_FAR_PROBE: f32 = 3.0;

/// The greatest distance of the probe that starts the turn of the rebuild.
///
/// The engine starts the turn when the block 0.8 tiles ahead of the car
/// asks for it (`CheckRoadAhead_448770`, `CarAI.cpp:1035`).  The turn of
/// the physics of the rebuild needs about the radius of the turn of the
/// car, which is between half a tile and two and a half tiles: a car that
/// starts its turn at the corner drives over the pavement next to it and
/// ends up in the lane of the oncoming traffic.
///
/// The rebuild starts the turn when the block about the radius of the turn
/// of the car ahead of it asks for it: the car then ends up in the middle
/// of the lane it drives to.
pub(in crate::renderer) const AI_TURN_PROBE: f32 = 2.5;

/// The distance of the half-ahead probe of `CheckRoadAhead_448770`.
pub(in crate::renderer) const AI_HALF_PROBE: f32 = 0.5;

/// The angle between the heading of the car and the direction of the road
/// that a turn needs (`kAng45`).
pub(in crate::renderer) const AI_TURN_ANGLE: f32 = 45.0;

/// The angle of the heading of the car that ends its turn.
///
/// The engine ends the turn when the cardinal direction of the heading of
/// the car is the direction it drives to, so the car can be up to 45
/// degrees off.  The rebuild ends the turn when the heading is within this
/// angle of the direction it drives to: the turn of the physics lasts
/// longer than the turn of the engine, so the car has to finish it before
/// it leaves the junction.
pub(in crate::renderer) const AI_TURN_END_ANGLE: f32 = 8.0;

/// `CarAI::mSeekRoadTurn`: the car looks for the road straight ahead.
pub(in crate::renderer) const AI_SEEK_AHEAD: u8 = 0;

/// `CarAI::mSeekRoadTurn`: the car looks for the road to its left.
pub(in crate::renderer) const AI_SEEK_LEFT: u8 = 1;

/// `CarAI::mSeekRoadTurn`: the car looks for the road to its right.
pub(in crate::renderer) const AI_SEEK_RIGHT: u8 = 2;

/// `CarAI::mSeekRoadTurn`: the car looks for the road behind it.
pub(in crate::renderer) const AI_SEEK_BACK: u8 = 3;

/// How long a car looks for the road before it is given up
/// (`CarAI::UpdateDrivingAI_452DF0`, `mOffRoadTimer`).
pub(in crate::renderer) const AI_OFF_ROAD_TICKS: u32 = 200;

/// The distance a car may stay from the place its stuck timer measures
/// from before the timer counts it as making progress.
///
/// A car that is wedged against a wall holds the gas and bounces in
/// place: the wall is not an obstacle of the scan, so the car never
/// brakes, and its speed spikes above the stuck speed on the bounce
/// ticks - a check of the speed alone never counts the ticks of the
/// wedge (the pursuit of `traffic/police.rs` checks the speed; its car
/// drives straight at its target and bounces cleanly).  The rebuild
/// measures the progress of the car instead: the distance from
/// `TrafficState::stuck_from`.  A quarter of a tile is more than the
/// bounce of a wedge and less than the step of a car that drives on, so
/// the ticks of the wedge count and the ticks of the drive do not; the
/// car that stays within this distance for `AI_OFF_ROAD_TICKS` ticks is
/// given up.
pub(in crate::renderer) const AI_STUCK_PROGRESS: f32 = 0.25;

/// The inputs the traffic AI writes into the physics of the car.
///
/// The fields are the ones of `CarPhysics` that the engine's traffic AI
/// writes: the pedals, the handbrake and the steering.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(in crate::renderer) struct TrafficInputs {
    /// `CarPhysics::mIsForwardGasOn`: the accelerator is pressed.
    pub(in crate::renderer) forward_gas: bool,
    /// `CarPhysics::mIsFootBrakeOn`: the brake is pressed.
    pub(in crate::renderer) foot_brake: bool,
    /// `CarPhysics::mIsHandBrakeOn`: the handbrake is pulled.
    pub(in crate::renderer) hand_brake: bool,
    /// `CarPhysics::mIsCoasting`: the car coasts.
    pub(in crate::renderer) coasting: bool,
    /// `CarPhysics::mIsBackwardGasOn`: the car drives backwards.
    pub(in crate::renderer) backward_gas: bool,
    /// `CarPhysics::mTurnDirection`: -1 = clockwise, 0 = straight,
    /// 1 = anticlockwise.
    pub(in crate::renderer) turn_direction: i32,
}

impl TrafficInputs {
    /// The inputs of a driver who does not touch anything.
    pub(in crate::renderer) fn none() -> Self {
        TrafficInputs::default()
    }
}

/// Something in the way of a traffic car.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct Obstacle {
    /// The centre of the obstacle.
    pub(in crate::renderer) x: f32,
    /// The centre of the obstacle.
    pub(in crate::renderer) y: f32,
    /// The height of the obstacle.
    pub(in crate::renderer) z: f32,
    /// Half the width of the obstacle.
    pub(in crate::renderer) half_w: f32,
    /// Half the length of the obstacle.
    pub(in crate::renderer) half_h: f32,
    /// Is the obstacle a car?  (`sprite_types_enum::car_2`.)
    ///
    /// The traffic reacts to a pedestrian only when it is not turning
    /// (`ScanAheadForObstacles_452060`).
    pub(in crate::renderer) is_car: bool,
    /// The index of the car in the world.
    ///
    /// The engine moves the sprite of the car to the probe point before it
    /// looks for a colliding sprite, so the car does not find itself.
    pub(in crate::renderer) car_index: Option<usize>,
    /// The heading of the obstacle.
    ///
    /// The engine compares the rotated shapes of the sprites, so the
    /// rebuild compares the rotated boxes.
    pub(in crate::renderer) angle: f32,
}

/// `Ang16::GetAngleFace`: the cardinal direction of a heading.
///
/// The angles of the engine grow counter-clockwise: 0 is south, 90 is
/// east, 180 is north and 270 is west.  The result is the engine's
/// `road_direction`: 1 = up (north), 2 = down (south), 3 = right (east),
/// 4 = left (west).
pub(in crate::renderer) fn angle_face(theta: f32) -> u8 {
    let angle = theta.rem_euclid(360.0);
    if angle <= 45.0 {
        ROAD_DOWN
    } else if angle < 135.0 {
        ROAD_RIGHT
    } else if angle < 225.0 {
        ROAD_UP
    } else if angle <= 315.0 {
        ROAD_LEFT
    } else {
        ROAD_DOWN
    }
}

/// The block under the car (`CarAI::UpdateDrivingAI_452DF0`).
///
/// The engine looks at the block at the height of the car and, when that
/// block is not a gradient slope, at the one below it: the car stands on
/// the top of the road block.
fn block_under(map: &GmpMap, x: i32, y: i32, z: f32) -> Option<&BlockInfo> {
    let level = z.floor() as i32;
    match map.block_at(x, y, level) {
        Some(block) if slope_gradient(block.slope_type).is_some() => Some(block),
        _ => map.block_at(x, y, level - 1),
    }
}

/// The block at a point of the map (`CarAI::CheckRoadAhead_448770`).
fn block_at_point(map: &GmpMap, x: f32, y: f32, z: f32) -> Option<&BlockInfo> {
    if !(0.0..255.0).contains(&x) || !(0.0..255.0).contains(&y) {
        return None;
    }
    block_under(map, x.floor() as i32, y.floor() as i32, z)
}

/// A point in front of the car (`Ang16::PolarToCartesian_41FC20`).
fn probe_point(physics: &CarPhysics, distance: f32) -> (f32, f32) {
    let radians = physics.theta.to_radians();
    let (sin, cos) = radians.sin_cos();
    (physics.x + sin * distance, physics.y + cos * distance)
}

/// `CarAI::IsClockwiseTurning_448270`.
///
/// The turn is clockwise for north to east, east to south, south to west
/// and west to north.
fn is_clockwise_turning(state: &TrafficState) -> bool {
    matches!(
        (state.direction, state.target_direction),
        (ROAD_UP, ROAD_RIGHT)
            | (ROAD_RIGHT, ROAD_DOWN)
            | (ROAD_DOWN, ROAD_LEFT)
            | (ROAD_LEFT, ROAD_UP)
    )
}

/// `CarAI::ChooseRandomTurn_4537D0`.
///
/// The engine plans a turn at random at every road; the turn is used when
/// the arrows of the road allow it.
fn choose_random_turn(state: &mut TrafficState, rng: &mut PedRng) {
    if state.turn_left || state.turn_right {
        return;
    }
    if rng.int(2) > 0 {
        state.turn_left = true;
    } else {
        state.turn_right = true;
    }
}

/// `CarAI::TrySetTargetDirectionFromArrows_447D40`.
///
/// The arrows of the block in front of the car say where it drives to.
///
/// The test of the engine compares the *whole* green nibble of the block
/// with a single arrow, so a block with two green arrows does not ask for
/// a turn - the turn planned at the junction does.
fn try_set_target_direction_from_arrows(state: &mut TrafficState, arrows: u8, theta: f32) -> bool {
    let green = green_arrows(arrows);
    let red = red_arrows(arrows);
    // The turn planned at the junction comes first: the engine tests the
    // single bit of the arrow here and not the whole nibble.
    if state.turn_left || state.turn_right {
        let (bit, target, angle) = match (state.direction, state.turn_left) {
            (ROAD_UP, true) => (BLOCK_ARROW_RIGHT, ROAD_RIGHT, 90.0),
            (ROAD_UP, false) => (BLOCK_ARROW_LEFT, ROAD_LEFT, 270.0),
            (ROAD_DOWN, true) => (BLOCK_ARROW_LEFT, ROAD_LEFT, 270.0),
            (ROAD_DOWN, false) => (BLOCK_ARROW_RIGHT, ROAD_RIGHT, 90.0),
            (ROAD_LEFT, true) => (BLOCK_ARROW_UP, ROAD_UP, 180.0),
            (ROAD_LEFT, false) => (BLOCK_ARROW_DOWN, ROAD_DOWN, 0.0),
            (ROAD_RIGHT, true) => (BLOCK_ARROW_DOWN, ROAD_DOWN, 0.0),
            (ROAD_RIGHT, false) => (BLOCK_ARROW_UP, ROAD_UP, 180.0),
            _ => return false,
        };
        if arrows & bit != 0 && angle_delta(theta, angle).abs() > AI_TURN_ANGLE {
            state.target_direction = target;
            return true;
        }
    }
    // The ordinary case: the green nibble of the block is exactly the
    // arrow of the turn.
    let (bit, target, angle) = match state.direction {
        ROAD_UP => {
            if green == BLOCK_ARROW_LEFT {
                (BLOCK_ARROW_LEFT, ROAD_LEFT, 270.0)
            } else if green == BLOCK_ARROW_RIGHT {
                (BLOCK_ARROW_RIGHT, ROAD_RIGHT, 90.0)
            } else {
                return false;
            }
        }
        ROAD_DOWN => {
            // The south refuses every block with a red arrow.
            if green == 0 || red != 0 {
                return false;
            }
            if green == BLOCK_ARROW_LEFT {
                (BLOCK_ARROW_LEFT, ROAD_LEFT, 270.0)
            } else if green == BLOCK_ARROW_RIGHT {
                (BLOCK_ARROW_RIGHT, ROAD_RIGHT, 90.0)
            } else {
                return false;
            }
        }
        ROAD_LEFT => {
            if green == BLOCK_ARROW_DOWN {
                (BLOCK_ARROW_DOWN, ROAD_DOWN, 0.0)
            } else if green == BLOCK_ARROW_UP {
                (BLOCK_ARROW_UP, ROAD_UP, 180.0)
            } else {
                return false;
            }
        }
        _ => {
            if green == BLOCK_ARROW_DOWN {
                (BLOCK_ARROW_DOWN, ROAD_DOWN, 0.0)
            } else if green == BLOCK_ARROW_UP {
                (BLOCK_ARROW_UP, ROAD_UP, 180.0)
            } else {
                return false;
            }
        }
    };
    let _ = bit;
    // `ComputeShortestAngleDelta` returns the size of the difference, so
    // the car has to be more than 45 degrees away from the direction of the
    // arrow to take the turn.
    if angle_delta(theta, angle).abs() <= AI_TURN_ANGLE {
        return false;
    }
    state.target_direction = target;
    true
}

/// The junction of the road network that covers the tile.
///
/// The junction 0 of the graph is the empty one the engine uses as the "no
/// junction" answer, and a junction of the type 2 is not usable with the
/// green arrows (`RouteFinder::Junction::IsUsableWithArrowType_588580`).
fn junction_at(graph: &RouteGraph, x: u8, y: u8) -> Option<(u16, &RouteJunction)> {
    graph
        .junctions
        .iter()
        .enumerate()
        .find(|(index, junction)| {
            *index != 0
                && junction.is_usable_with_arrow_type(ARROW_GREEN)
                && junction.contains_point(x, y)
        })
        .map(|(index, junction)| (index as u16, junction))
}

/// The direction that is the opposite of a direction.
fn opposite_direction(direction: u8) -> u8 {
    match direction {
        ROAD_UP => ROAD_DOWN,
        ROAD_DOWN => ROAD_UP,
        ROAD_RIGHT => ROAD_LEFT,
        ROAD_LEFT => ROAD_RIGHT,
        _ => 0,
    }
}

/// The junction the car drives into.
///
/// The rebuild remembers the junction and the direction the car drives in,
/// so that it can refuse the turn that leads the car back through the arm
/// of the junction it came from.
fn update_junction_entry(state: &mut TrafficState, graph: &RouteGraph, physics: &CarPhysics) {
    let x = physics.x.floor().clamp(0.0, 255.0) as u8;
    let y = physics.y.floor().clamp(0.0, 255.0) as u8;
    match junction_at(graph, x, y) {
        Some((index, _)) => {
            if state.junction_entry.map(|(junction, _)| junction) != Some(index) {
                // The car has entered a new junction.
                state.junction_entry = Some((index, state.direction));
            }
        }
        None => {
            // The car is between the junctions.  The junction it drives into
            // is kept while it turns: the turn is planned before the car
            // reaches the junction.
            if !state.turning {
                state.junction_entry = None;
            }
        }
    }
}

/// Is the turn a u-turn in the junction?
///
/// The engine can make the traffic turn back the way it came: a car that
/// drives north turns west in the junction 102 of `ste.gmp` and then south
/// in the same junction, so that it ends up in the lane of the oncoming
/// traffic.  The rebuild refuses the turn that leaves the junction through
/// the arm the car came from.
fn turn_is_a_u_turn(
    state: &TrafficState,
    graph: &RouteGraph,
    x: i32,
    y: i32,
    direction: u8,
) -> bool {
    let Some((entry_junction, entry_direction)) = state.junction_entry else {
        return false;
    };
    if !(0..=255).contains(&x) || !(0..=255).contains(&y) {
        return false;
    }
    // The check only applies while the car is in the junction it entered.
    let Some((index, _)) = junction_at(graph, x as u8, y as u8) else {
        return false;
    };
    index == entry_junction && opposite_direction(direction) == entry_direction
}

/// The junction the car drives into when it plans its turn.
///
/// The turn is planned before the car reaches the junction, so the
/// direction the car drives in is the direction it enters the junction
/// with.
fn remember_junction(state: &mut TrafficState, graph: &RouteGraph, x: i32, y: i32) {
    if !(0..=255).contains(&x) || !(0..=255).contains(&y) {
        return;
    }
    let Some((index, _)) = junction_at(graph, x as u8, y as u8) else {
        return;
    };
    if state.junction_entry.map(|(junction, _)| junction) != Some(index) {
        state.junction_entry = Some((index, state.direction));
    }
}

/// Is there a road in the direction the car wants to drive to?
///
/// The arrows of the map are not enough to tell whether a turn is possible:
/// the tiles (107,119) and (108,119) of `ste.gmp` carry the arrow "up and
/// left", but the road does not go to the west there.  A car that follows
/// the arrow alone crosses the lane of the oncoming traffic and turns back
/// on it: it looks like a u-turn.
///
/// The rebuild asks the road network:
///
/// * at a junction of the `RGEN` graph the car may only take the roads of
///   the junction - the links of the junction are the roads that leave it;
/// * outside a junction the lane in the direction of the turn has to be
///   there: the next tile *and* the one behind it have to be roads that
///   carry the green arrow of the turn.  One tile is not enough: the tile
///   (107,119) of `ste.gmp` carries the stray arrow "left" too, but the
///   tile behind it - (106,119) - is the lane of the traffic that drives
///   south.
///
/// This is a **deviation from the engine**: `TrySetTargetDirectionFromArrows_447D40`
/// only looks at the arrow of the block, and the traffic of the engine
/// drives over the pavement at the tiles with a stray arrow.
fn turn_is_possible(
    graph: &RouteGraph,
    map: &GmpMap,
    z: f32,
    x: i32,
    y: i32,
    direction: u8,
) -> bool {
    if !(0..=255).contains(&x) || !(0..=255).contains(&y) {
        return false;
    }
    if let Some((_, junction)) = junction_at(graph, x as u8, y as u8) {
        let link = match direction {
            ROAD_UP => junction.north,
            ROAD_DOWN => junction.south,
            ROAD_RIGHT => junction.east,
            _ => junction.west,
        };
        return link.enabled;
    }
    let (dx, dy) = match direction {
        ROAD_UP => (0, -1),
        ROAD_DOWN => (0, 1),
        ROAD_RIGHT => (1, 0),
        _ => (-1, 0),
    };
    let bit = arrow_bit_for_direction(direction);
    for step in 1..=2 {
        let nx = x + dx * step;
        let ny = y + dy * step;
        if !(0..=255).contains(&nx) || !(0..=255).contains(&ny) {
            return false;
        }
        let Some(block) = block_at_point(map, nx as f32, ny as f32, z) else {
            return false;
        };
        if block.block_type() != BlockType::Road || block.arrows & bit == 0 {
            return false;
        }
    }
    true
}

/// The arrows of a block ask for a turn - but does the road allow it?
///
/// The engine reads the arrows of the block and drives the turn
/// (`TrySetTargetDirectionFromArrows_447D40`); the rebuild asks the road
/// network first (see [`turn_is_possible`]), so that the car does not turn
/// into a direction the road does not go to, and it refuses the turn that
/// leads the car back the way it came (see [`turn_is_a_u_turn`]).
fn turn_from_arrows(
    state: &mut TrafficState,
    graph: &RouteGraph,
    map: &GmpMap,
    z: f32,
    block: &BlockInfo,
    tile: (i32, i32),
    physics: &CarPhysics,
) -> bool {
    if !try_set_target_direction_from_arrows(state, block.arrows, physics.theta) {
        return false;
    }
    if !turn_is_possible(graph, map, z, tile.0, tile.1, state.target_direction) {
        // The road does not go that way: the car drives on.
        state.target_direction = 0;
        return false;
    }
    let car_tile = (physics.x.floor() as i32, physics.y.floor() as i32);
    if turn_is_a_u_turn(state, graph, car_tile.0, car_tile.1, state.target_direction) {
        // The car would drive back the way it came: it drives on.
        state.target_direction = 0;
        return false;
    }
    true
}

/// `CarAI::CheckRoadAhead_448770`.
///
/// The arrows of the block in front of the car decide where it drives to.
/// The engine reads the block half a tile ahead (where it plans a random
/// turn), the block 0.8 tiles ahead (0.4 while the car turns clockwise,
/// 0.2 while it drives slowly) and the block three tiles ahead.
fn check_road_ahead(
    state: &mut TrafficState,
    physics: &CarPhysics,
    z: f32,
    map: &GmpMap,
    graph: &RouteGraph,
    rng: &mut PedRng,
) {
    // The distance of the arrow probe.
    let probe_distance = if is_clockwise_turning(state) {
        AI_ARROW_PROBE_TURNING
    } else {
        AI_ARROW_PROBE
    };
    let probe_distance = if physics.speed() < AI_SLOW_CAR_SPEED {
        AI_ARROW_PROBE_SLOW
    } else {
        probe_distance
    };

    // The junction the car drives into.
    update_junction_entry(state, graph, physics);

    // The half-ahead block: the engine plans a random turn on a road.
    let (half_x, half_y) = probe_point(physics, AI_HALF_PROBE);
    if let Some(block) = block_at_point(map, half_x, half_y, z) {
        if block.block_type() == BlockType::Road {
            choose_random_turn(state, rng);
        }
    }

    if state.maneuver_active != 0 {
        // The engine never counts the manoeuvre down, so the arrows of the
        // road are only read again when the manoeuvre ends.
        return;
    }

    let (near_x, near_y) = probe_point(physics, probe_distance);
    let near = block_at_point(map, near_x, near_y, z);
    // The probe that starts the turn of the rebuild: it is as far ahead of
    // the car as the radius of the turn of the car, less the half tile of
    // the lane the car turns into.
    let turn_distance = (physics.turn_radius() - 0.5).clamp(0.3, AI_TURN_PROBE);
    let (turn_x, turn_y) = probe_point(physics, turn_distance);
    let turn = block_at_point(map, turn_x, turn_y, z);
    let (far_x, far_y) = probe_point(physics, AI_FAR_PROBE);
    let far = block_at_point(map, far_x, far_y, z);

    // The rebuild reads its own probe first: it is farther ahead than the
    // probe of the engine, so it sees the corner of the junction before
    // the probe of the engine does.  The turn of the physics of the
    // rebuild is wider than the turn of the engine, so the car has to
    // start it earlier to end up in the lane it drives to.
    if let Some(turn) = turn {
        let tile = (turn_x.floor() as i32, turn_y.floor() as i32);
        if turn_from_arrows(state, graph, map, z, turn, tile, physics) {
            state.maneuver_active = 20;
            state.target_from_arrows = false;
            state.turning = true;
            state.target_lane = Some(lane_of_turn(tile.0, tile.1, state.target_direction));
            remember_junction(state, graph, tile.0, tile.1);
            return;
        }
    }
    // The engine reads the near block first and the far block only when the
    // near block does not ask for a turn (`CarAI.cpp:1029`).
    if let Some(near) = near {
        let tile = (near_x.floor() as i32, near_y.floor() as i32);
        if turn_from_arrows(state, graph, map, z, near, tile, physics) {
            state.maneuver_active = 20;
            state.target_from_arrows = false;
            state.turning = true;
            state.target_lane = Some(lane_of_turn(tile.0, tile.1, state.target_direction));
            remember_junction(state, graph, tile.0, tile.1);
            return;
        }
    } else {
        state.target_direction = 0;
        return;
    }
    if let Some(far) = far {
        let tile = (far_x.floor() as i32, far_y.floor() as i32);
        if turn_from_arrows(state, graph, map, z, far, tile, physics) {
            // The engine only notes the turn of the far block
            // (`bTargetSetFromArrows`); the turn itself starts at the near
            // block.
            state.target_from_arrows = true;
            return;
        }
    }
    state.target_direction = 0;
}

/// The lane keeping of the arrow assist (`ManageTrafficCarDirection_448CE0`).
///
/// The car keeps to the middle of the tile it drives through: the lane
/// centre is the part of the tile between 0.4 and 0.6.  The heading of the
/// car has to be close to the road before the lane wins.
fn lane_correction(direction: u8, theta: f32, coordinate: f32) -> i32 {
    let (target, gate) = match direction {
        ROAD_UP => (180.0, AI_GATE_NORTH),
        ROAD_DOWN => (0.0, AI_GATE),
        ROAD_RIGHT => (90.0, AI_GATE),
        ROAD_LEFT => (270.0, AI_GATE),
        _ => return 0,
    };
    let delta = angle_delta(theta, target);
    if delta.abs() >= gate {
        // The heading of the car is not along the road: turn towards it.
        return if delta > 0.0 { 1 } else { -1 };
    }
    let off = coordinate - coordinate.floor();
    if off > AI_LANE_MIN && off < AI_LANE_MAX {
        // The car is in the middle of its lane.
        return 0;
    }
    // The lane correction.  The coordinate grows to the right of the driver
    // for a car that drives north or east, so a car that is too low has to
    // steer to the left for those and to the right for the others.
    let low = off <= AI_LANE_MIN;
    let lane_turn = match (direction, low) {
        (ROAD_UP | ROAD_RIGHT, true) | (ROAD_DOWN | ROAD_LEFT, false) => -1,
        _ => 1,
    };
    // The heading has to be close to the road before the lane wins.
    if (lane_turn as f32) * delta > -AI_INNER_DEAD_ZONE {
        lane_turn
    } else {
        0
    }
}

/// The coordinate across the road of the car (`ManageTrafficCarDirection_448CE0`).
///
/// A car that drives north or south looks at the x coordinate, a car that
/// drives east or west at the y coordinate.
fn lane_coordinate(direction: u8, physics: &CarPhysics) -> f32 {
    match direction {
        ROAD_UP | ROAD_DOWN => physics.x,
        _ => physics.y,
    }
}

/// `ManageTrafficCarDirection_448CE0`: the direction assist is over.
///
/// The engine clears `bFlag10` only when the car points **exactly** along
/// the road (`mAngle == kAng180`) and it is in the middle of its lane (the
/// part of the tile between 0.4 and 0.6), and in
/// `FollowRoadDirection_44A1F0`, when the car is not on an arrowed road.
/// While the flag is set, the speed of the car is limited to 0.06 tiles
/// per tick.
///
/// The rebuild does **not** clear the flag in the first case: its heading
/// is a float that keeps the cardinal value exactly, so the flag would be
/// cleared for the whole drive and the car would drive at the top speed of
/// its model - too fast for the weak lane keeping of the engine, and the
/// car would leave its lane and crash into the map.  In the engine the
/// heading is a fixed point `Ang16` that is almost never exactly cardinal
/// after the first correction of the lane keeping, so the flag is set
/// while the car drives on an arrowed road - and that is what the rebuild
/// does.
#[allow(dead_code)]
fn direction_assist_is_over(direction: u8, theta: f32, coordinate: f32) -> bool {
    let target = match direction {
        ROAD_UP => 180.0,
        ROAD_DOWN => 0.0,
        ROAD_RIGHT => 90.0,
        ROAD_LEFT => 270.0,
        _ => return false,
    };
    if theta != target {
        // The engine compares the angles with `==`, so only a car that
        // points exactly along the road ends its direction assist.
        return false;
    }
    let off = coordinate - coordinate.floor();
    off > AI_LANE_MIN && off < AI_LANE_MAX
}

/// The turn of a car that is already turning (`ManageTrafficCarDirection_448CE0`).
///
/// The engine ends the turn when the cardinal direction of the heading of
/// the car is the direction it drives to (`mTargetDirection`), so the car
/// can be up to 45 degrees off when the turn ends.  The rebuild ends the
/// turn when the car is in the middle of the lane it drives to: the turn
/// of the physics needs more room than the turn of the engine, so the car
/// has to finish it before it leaves the junction.
fn turn_for_target(state: &mut TrafficState, physics: &CarPhysics) -> i32 {
    let target_angle = angle_of_direction(state.target_direction);
    let delta = angle_delta(physics.theta, target_angle);
    if delta.abs() <= AI_TURN_END_ANGLE {
        // The car points roughly in the direction it drives to: it steers
        // into the middle of the lane it drives to.
        let Some(lane) = state.target_lane else {
            // The engine ends the turn when the cardinal direction of the
            // heading is the direction the car drives to.
            end_turn(state);
            return 0;
        };
        let coordinate = lane_coordinate(state.target_direction, physics);
        let turn = lane_turn_to(state.target_direction, coordinate, lane);
        if turn == 0 {
            // The car is in the middle of the lane: the turn is over.
            end_turn(state);
        }
        return turn;
    }
    // The heading has to grow towards the target: a growing angle is a
    // turn to the left (`TurnAntiClockwise`).
    if delta > 0.0 {
        1
    } else {
        -1
    }
}

/// The turn of a car is over.
fn end_turn(state: &mut TrafficState) {
    state.turning = false;
    state.turn_left = false;
    state.turn_right = false;
    state.maneuver_active = 0;
    state.target_lane = None;
}

/// The lane the car drives to when it turns.
///
/// The lane is the tile of the block that asks for the turn: the lane to
/// the east is the row of the tile, the lane to the north its column.
fn lane_of_turn(x: i32, y: i32, target: u8) -> f32 {
    match target {
        ROAD_UP | ROAD_DOWN => x as f32 + 0.5,
        _ => y as f32 + 0.5,
    }
}

/// The steering that puts the car in the middle of a lane.
///
/// The lane is a line across the road: the coordinate of the car has to
/// grow to the coordinate of the lane.  The coordinate grows to the right of
/// the driver for a car that drives north or east, so a car that has to go
/// to the right steers to the right.
fn lane_turn_to(direction: u8, coordinate: f32, lane: f32) -> i32 {
    let error = coordinate - lane;
    if error.abs() <= (AI_LANE_MAX - AI_LANE_MIN) / 2.0 {
        // The car is in the middle of the lane.
        return 0;
    }
    match (direction, error > 0.0) {
        // The coordinate has to shrink: steer to the left.
        (ROAD_UP | ROAD_RIGHT, true) => 1,
        // The coordinate has to grow: steer to the right.
        (ROAD_UP | ROAD_RIGHT, false) => -1,
        (ROAD_DOWN | ROAD_LEFT, true) => -1,
        (ROAD_DOWN | ROAD_LEFT, false) => 1,
        _ => 0,
    }
}

/// `CarAI::ManageTrafficCarDirection_448CE0`.
///
/// The arrow assist keeps the car in its lane, the road direction follows
/// the arrow of the road in front of the car.
///
/// The result is `None` when the engine leaves the steering wheel as it is:
/// the steering of a traffic car is a field of the physics that keeps its
/// value until the AI turns the wheel again.
fn manage_traffic_car_direction(
    state: &mut TrafficState,
    physics: &CarPhysics,
    z: f32,
    map: &GmpMap,
    half_h: f32,
) -> Option<i32> {
    state.direction_assist = true;
    let x = physics.x.floor() as i32;
    let y = physics.y.floor() as i32;
    let block = block_under(map, x, y, z);
    // `bFlag4`: the block under the car carries the arrow of the way the
    // car drives.  The west of the engine tests the red arrow up and not
    // the red arrow left (`CarAI.cpp:1157`).
    state.arrow_ahead = match block {
        Some(block) => match state.direction {
            ROAD_UP => block.arrows & (BLOCK_ARROW_UP | BLOCK_ARROW_RED_UP) != 0,
            ROAD_DOWN => block.arrows & (BLOCK_ARROW_DOWN | BLOCK_ARROW_RED_DOWN) != 0,
            ROAD_RIGHT => block.arrows & (BLOCK_ARROW_RIGHT | BLOCK_ARROW_RED_RIGHT) != 0,
            _ => block.arrows & (BLOCK_ARROW_LEFT | BLOCK_ARROW_RED_UP) != 0,
        },
        None => state.arrow_ahead,
    };

    if state.turning {
        // The car is in the middle of a turn: it keeps turning towards the
        // direction it drives to.
        //
        // The engine does this in the arrow assist of
        // `ManageTrafficCarDirection_448CE0`; the rebuild does it even
        // when the block under the car has no arrow, because the turn of
        // the physics lasts longer than the turn of the engine and the car
        // is over the junction while it turns.
        return Some(turn_for_target(state, physics));
    }
    if state.arrow_ahead {
        // The arrow assist: the lane keeping of the engine, the car is
        // kept in the middle of the tile it drives through.
        //
        // The engine clears its direction assist (`bFlag10`) here when the
        // car points exactly along the road and it is in the middle of its
        // lane; the rebuild keeps the assist, so the car drives at the
        // slow speed of the engine (0.06 tiles per tick) and stays in its
        // lane (see [`direction_assist_is_over`]).
        return Some(lane_correction(
            state.direction,
            physics.theta,
            lane_coordinate(state.direction, physics),
        ));
    }

    // `FollowRoadDirection_44A1F0`: the arrow of the road in front of the
    // car says where the car drives to.
    follow_road_direction(state, physics, z, map, half_h)
}

/// `CarAI::FollowRoadDirection_44A1F0`.
///
/// The road in front of the car says where the car drives to.  The probe of
/// the engine is half the height of the sprite of the car in front of it
/// (`CarAI.cpp:1178`), so the rebuild probes `half_h` tiles ahead.
fn follow_road_direction(
    state: &mut TrafficState,
    physics: &CarPhysics,
    z: f32,
    map: &GmpMap,
    half_h: f32,
) -> Option<i32> {
    let (probe_x, probe_y) = probe_point(physics, half_h);
    let road = block_at_point(map, probe_x, probe_y, z)
        .and_then(|block| arrow_direction_of_block(block.arrows, true));
    if road.is_some() && state.seeking_road {
        // The car found the road again (`CarAI.cpp:1657`): the flags
        // `0xC0` (`bReversing` and `bTurning`) are cleared.
        state.seeking_road = false;
        state.reversing = false;
        state.turning = false;
        state.target_lane = None;
    }
    // `mBf24.bFlag10 = false` (`CarAI.cpp:1667`): the car is not in the
    // direction assist any more, so it may drive at the speed it wants.
    state.direction_assist = false;
    match road {
        Some(ROAD_UP) => follow_road_up(state, physics),
        Some(ROAD_DOWN) => follow_road_down(state, physics),
        Some(ROAD_RIGHT) => follow_road_right(state, physics),
        Some(ROAD_LEFT) => follow_road_left(state, physics),
        _ => seek_road(state, physics, z, map, half_h),
    }
}

/// `FollowRoadDirection_44A1F0`: the road ahead goes north.
///
/// The case of the north (`CarAI.cpp:1671`): a car that drives north keeps
/// to the middle of its lane, a car that drives in another direction turns
/// towards the north.
fn follow_road_up(state: &TrafficState, physics: &CarPhysics) -> Option<i32> {
    match state.direction {
        ROAD_UP => {
            // The lane keeping: the car is kept in the middle of the tile
            // it drives through (`CarAI.cpp:1676`).
            let lane_dx = physics.x - physics.x.floor();
            if lane_dx <= AI_LANE_MIN {
                // The car is left of the middle of its lane: it steers to
                // the right (`TurnClockwise`).
                Some(-1)
            } else if lane_dx >= AI_LANE_MAX {
                // The car is right of the middle: it steers to the left
                // (`TurnAntiClockwise`).
                Some(1)
            } else {
                None
            }
        }
        ROAD_DOWN => Some(-1),
        ROAD_RIGHT => {
            if state.turning && state.target_direction == ROAD_UP {
                Some(1)
            } else if physics.theta > AI_TURN_ANGLE {
                if state.reversing {
                    Some(-1)
                } else {
                    Some(1)
                }
            } else if state.reversing {
                Some(1)
            } else {
                Some(-1)
            }
        }
        ROAD_LEFT => Some(-1),
        _ => None,
    }
}

/// `FollowRoadDirection_44A1F0`: the road ahead goes south.
fn follow_road_down(state: &TrafficState, physics: &CarPhysics) -> Option<i32> {
    match state.direction {
        ROAD_LEFT => {
            if physics.theta > 270.0 {
                if state.reversing {
                    Some(-1)
                } else {
                    Some(1)
                }
            } else if state.reversing {
                Some(1)
            } else {
                Some(-1)
            }
        }
        ROAD_RIGHT => Some(-1),
        ROAD_DOWN => Some(0),
        ROAD_UP => {
            if state.turning && state.target_direction == ROAD_LEFT {
                Some(1)
            } else {
                Some(-1)
            }
        }
        _ => None,
    }
}

/// `FollowRoadDirection_44A1F0`: the road ahead goes east.
fn follow_road_right(state: &TrafficState, physics: &CarPhysics) -> Option<i32> {
    match state.direction {
        ROAD_UP => {
            if state.reversing {
                Some(1)
            } else {
                None
            }
        }
        ROAD_DOWN => {
            if physics.theta > 270.0 {
                Some(-1)
            } else {
                Some(1)
            }
        }
        ROAD_RIGHT => {
            // The lane keeping along the y axis (`CarAI.cpp:1831`).
            let lane_dy = physics.y - physics.y.floor();
            if lane_dy <= AI_LANE_MIN {
                Some(-1)
            } else if lane_dy >= AI_LANE_MAX {
                Some(1)
            } else {
                Some(0)
            }
        }
        ROAD_LEFT => {
            if state.turning && state.target_direction == ROAD_DOWN {
                Some(1)
            } else {
                Some(-1)
            }
        }
        _ => None,
    }
}

/// `FollowRoadDirection_44A1F0`: the road ahead goes west.
fn follow_road_left(state: &TrafficState, physics: &CarPhysics) -> Option<i32> {
    match state.direction {
        ROAD_UP => {
            if physics.theta > 180.0 {
                Some(1)
            } else {
                Some(-1)
            }
        }
        ROAD_DOWN => {
            if state.turning && state.target_direction == ROAD_LEFT {
                Some(-1)
            } else {
                Some(1)
            }
        }
        ROAD_RIGHT => {
            if state.turning && state.target_direction == ROAD_UP {
                Some(1)
            } else {
                Some(-1)
            }
        }
        _ => None,
    }
}

/// `FollowRoadDirection_44A1F0`: the car looks for the road.
///
/// The road in front of the car has no arrow: the car looks around itself
/// for a road that has one (`CarAI.cpp:1940`).  The engine looks at the
/// four blocks around its probe - straight ahead, to the left, to the right
/// and behind it - and keeps the first one that carries an arrow.
fn seek_road(
    state: &mut TrafficState,
    physics: &CarPhysics,
    z: f32,
    map: &GmpMap,
    half_h: f32,
) -> Option<i32> {
    if state.seeking_road {
        // The car looks already for the road: it keeps the direction it
        // found.  Only the car that has to reverse drives straight on.
        if state.seek_road_turn == AI_SEEK_BACK {
            return Some(0);
        }
        return None;
    }
    state.seeking_road = true;
    let (probe_x, probe_y) = probe_point(physics, half_h);
    let theta = physics.theta.to_radians();
    let (sin, cos) = theta.sin_cos();
    // The four directions of the engine: ahead, left, right and behind the
    // car (`Ang16::PolarToCartesian_41FC20` with the angle of the car, the
    // angle plus 90 degrees, the angle minus 90 degrees and the angle plus
    // 180 degrees).  The engine looks one tile away from the probe of the
    // car (`gF16fOne`, `CarAI.cpp:1955`).
    let places = [
        (AI_SEEK_AHEAD, probe_x + sin, probe_y + cos),
        (AI_SEEK_LEFT, probe_x + cos, probe_y - sin),
        (AI_SEEK_RIGHT, probe_x - cos, probe_y + sin),
        (AI_SEEK_BACK, probe_x - sin, probe_y - cos),
    ];
    for (turn, x, y) in places {
        let block = block_at_point(map, x, y, z);
        let Some(block) = block else {
            continue;
        };
        if arrow_direction_of_block(block.arrows, true).is_none() {
            continue;
        }
        // The flags `0xC0` (`bReversing` and `bTurning`) are cleared.
        state.seek_road_turn = turn;
        state.reversing = false;
        state.turning = false;
        return None;
    }
    None
}

/// `CarAI::ScanAheadForObstacles_452060`.
///
/// The car looks 1.75 tiles ahead and, when nothing is there, one tile
/// ahead.  A car in the way stops the traffic; a pedestrian stops it too,
/// but only when the car is not turning.
///
/// The engine moves the sprite of the car to the probe point and asks the
/// sprite grid for the sprites that collide with it
/// (`FindCollidingSpritePreferType`), so the rebuild compares the rotated
/// box of the car at the probe point with the rotated boxes of the
/// obstacles.  A car in the next lane is no obstacle.
fn scan_ahead_for_obstacles(
    state: &TrafficState,
    physics: &CarPhysics,
    z: f32,
    half_w: f32,
    half_h: f32,
    obstacles: &[Obstacle],
    index: usize,
) -> bool {
    // The probes of the engine: 1.75 tiles ahead, and one tile ahead when
    // nothing is there.  A car that turns looks in the direction of its
    // turn (`CarAI.cpp:4419`).
    let mut reaches = Vec::new();
    if state.turning {
        let angle = physics.theta + 32.0 * state.turn_direction as f32;
        let radians = angle.to_radians();
        let (sin, cos) = radians.sin_cos();
        reaches.push((physics.x + sin, physics.y + cos));
    } else {
        reaches.push(probe_point(physics, AI_PROBE_FAR));
        reaches.push(probe_point(physics, AI_PROBE_NEAR));
    }
    for (px, py) in reaches {
        let probe = CarBox {
            x: px,
            y: py,
            angle: physics.theta,
            z,
            half_w,
            half_h,
        };
        let hit = obstacles.iter().any(|obstacle| {
            if obstacle.car_index == Some(index) {
                // The car does not find itself.
                return false;
            }
            if !obstacle.is_car && state.turning {
                // The engine does not react to a pedestrian while it turns.
                return false;
            }
            // The probe sprite sits at the car's own height: an obstacle
            // whose height differs by a whole level or more cannot touch
            // it - the cars on the road under an elevated railway do not
            // brake for the train above them.  (Delta exactly 1.0 in
            // either direction is a different level: the sprite boxes of
            // the engine only meet within a level.)
            if (z - obstacle.z).abs() >= 1.0 {
                return false;
            }
            let other = CarBox {
                x: obstacle.x,
                y: obstacle.y,
                angle: obstacle.angle,
                z: obstacle.z,
                half_w: obstacle.half_w,
                half_h: obstacle.half_h,
            };
            boxes_overlap(&probe, &other)
        });
        if hit {
            return true;
        }
    }
    false
}

/// The pedals of the car (`ScanAheadForObstacles_452060`).
///
/// The car drives at the speed it wants, but a car that turns, changes its
/// lane or is not exactly in the middle of its lane is limited to 0.06
/// tiles per tick.
///
/// **The rebuild does not coast.**  The engine coasts the car when it is
/// faster than it wants to be (`CarAI.cpp:4651` and `:4685`), but the coast
/// of the engine takes the force of the tyres away from the physics
/// (`CarPhysics::ApplyDriveForce_5615D0`: `mIsCoasting` sets the force of
/// the wheel to zero), so a car that coasts cannot steer: it keeps its
/// speed and its direction and slides out of its lane in every turn.
///
/// The rebuild releases the accelerator instead and lets the drag of the car
/// (`CarPhysics::StabilizeVelocityAtSpeed_562910`) slow it down.  The car
/// keeps the grip of its tyres, so it can follow the lane of the road and
/// turn into the lane it drives to.  The physics itself is not changed, so
/// the car of the player coasts like it does in the engine.
fn speed_control(state: &TrafficState, speed: f32) -> TrafficInputs {
    let restricted =
        state.turning || state.direction_assist || state.target_from_arrows || state.changing_lane;
    if !restricted {
        if speed < state.max_speed {
            return TrafficInputs {
                forward_gas: true,
                ..TrafficInputs::none()
            };
        }
        return TrafficInputs::none();
    }
    let target = AI_SLOW_SPEED.min(state.max_speed);
    if speed < target {
        return TrafficInputs {
            forward_gas: true,
            ..TrafficInputs::none()
        };
    }
    if speed > AI_HAND_BRAKE_SPEED {
        return TrafficInputs {
            foot_brake: true,
            hand_brake: true,
            ..TrafficInputs::none()
        };
    }
    if speed > AI_BRAKE_SPEED {
        return TrafficInputs {
            foot_brake: true,
            ..TrafficInputs::none()
        };
    }
    TrafficInputs::none()
}

/// The route of the car (`CarAI::GoToBlock_447CA0`).
///
/// The engine asks the route finder for a route that leaves the screen
/// (`FindOffScreenRoute_58A130`); the rebuild does the same, so that the
/// car knows which way the next junction goes.
fn new_route(
    state: &mut TrafficState,
    finder: &mut RouteFinder,
    physics: &CarPhysics,
    z: f32,
    view: (f32, f32, f32, f32),
) -> bool {
    if finder.is_empty() {
        return false;
    }
    let x = physics.x.floor().clamp(0.0, 255.0) as u8;
    let y = physics.y.floor().clamp(0.0, 255.0) as u8;
    let level = z.floor() as i32 - 1;
    let direction = match state.direction {
        ROAD_UP => super::route::arrow_direction::UP,
        ROAD_DOWN => super::route::arrow_direction::DOWN,
        ROAD_RIGHT => super::route::arrow_direction::RIGHT,
        _ => super::route::arrow_direction::LEFT,
    };
    let Some(route) = finder.find_off_screen_route(x, y, level, ARROW_GREEN, direction, view)
    else {
        return false;
    };
    state.route = route;
    state.route_idx = 0;
    state.route_pos = 0;
    true
}

/// The car drives through the junctions of its route.
///
/// The engine never counts the position in the route up
/// (`CarAI::mRoutePos`), so its cars always look at the first two
/// junctions of their route; the rebuild counts the position up, so that
/// the car plans the turn at the junction it is in.
///
/// The route of the rebuild starts at the junction *ahead* of the car (the
/// search of the engine starts at the junction of the segment the car is
/// on), so the car has not passed the first junction of its route while it
/// is still on the side it came from.  The rebuild compares the position
/// of the car with the box of the junction to tell the two apart.
fn advance_route(state: &mut TrafficState, finder: &RouteFinder, physics: &CarPhysics) {
    if state.route_idx < 0 {
        return;
    }
    let x = physics.x.floor().clamp(0.0, 255.0) as u8;
    let y = physics.y.floor().clamp(0.0, 255.0) as u8;
    while state.route_pos + 1 < state.route.len() {
        let current = state.route[state.route_pos];
        let Some(junction) = finder.junction(current) else {
            break;
        };
        if junction.contains_point(x, y) {
            // The car is in the junction.
            break;
        }
        // The car is between two junctions: the current one is the last
        // junction the car has passed.
        let next = state.route[state.route_pos + 1];
        let direction = super::route::road_direction_of_arrow_direction(
            finder.direction_to_junction(current, next),
        );
        let passed = match direction {
            ROAD_UP => y < junction.min_y,
            ROAD_DOWN => y > junction.max_y,
            ROAD_RIGHT => x > junction.max_x,
            ROAD_LEFT => x < junction.min_x,
            _ => false,
        };
        if !passed {
            break;
        }
        state.route_pos += 1;
    }
}

/// `CarAI::PlanTurnAtNextJunction_447710`.
///
/// The route tells the car which way the next junction goes.  The engine
/// uses it for the cars that follow a route (the police); the rebuild
/// uses it for the ordinary traffic as well, so that the cars do not pick
/// their turn at random.
fn plan_turn_at_next_junction(state: &mut TrafficState, finder: &RouteFinder) {
    if state.route_idx < 0 {
        return;
    }
    let Some(&current) = state.route.get(state.route_pos) else {
        return;
    };
    let Some(&next) = state.route.get(state.route_pos + 1) else {
        return;
    };
    if next == 0 {
        return;
    }
    let turn = finder.direction_to_junction(current, next);
    // The switch of the engine (`CarAI::PlanTurnAtNextJunction_447710`).
    //
    // The engine keeps the route in the order of
    // `StoreRouteReversed_589F70`: the first junction of the route is the
    // one that is off the screen and the route leads back to the car.  The
    // rebuild keeps the route in the order of the drive (from the car to
    // the off-screen junction), so the direction of the next junction is
    // the way the car drives to and not the way it comes from.
    let next_direction = super::route::road_direction_of_arrow_direction(turn);
    if next_direction == 0 || next_direction == state.direction {
        // The route leads straight on.
        //
        // The engine clears the turn flags before the switch, but the
        // ordinary traffic of the engine has no route at all: its turn is
        // the random one of `ChooseRandomTurn_4537D0`, and the engine keeps
        // it until a turn is over (`ClearSteeringIfTurning_4538B0`).  The
        // rebuild keeps the random turn when the route leads straight on,
        // so that the car may still turn where the road allows it.
        return;
    }
    state.turn_left = false;
    state.turn_right = false;
    // The direction to the right hand of the driver.
    let right = match state.direction {
        ROAD_UP => ROAD_RIGHT,
        ROAD_RIGHT => ROAD_DOWN,
        ROAD_DOWN => ROAD_LEFT,
        _ => ROAD_UP,
    };
    // The engine's `SetTurnLeft` is the flag of a turn to the *right* of
    // the driver: `PlanTurnAtNextJunction_447710` sets it for a car that
    // drives north and turns east (`CarAI.cpp:186`), and
    // `TrySetTargetDirectionFromArrows_447D40` reads the arrow on the
    // right hand of the driver for it (`CarAI.cpp:425`).
    if next_direction == right {
        state.turn_left = true;
    } else {
        state.turn_right = true;
    }
}

/// The reaction of the traffic AI to a collision with another car
/// (`CarAI::ManageCollisions_452A20`).
///
/// `CarPhysics::HandleCarCollision_55FF20` remembers the other car of the
/// crash on the AI of both cars (`mBf24.bCollidedWithCar`,
/// `mCarInCollision`); before the car drives on, the AI reacts:
///
/// * against the car of the player (while the car does not drive
///   aggressively) it takes its foot off the pedals and leaves the
///   steering wheel alone - the car coasts to a stop instead of pressing
///   into the car of the player;
/// * against another car it steers away from it and accelerates: to the
///   side away from the other car while `mStoppedTimer` is below twenty
///   ticks, to the other side above twenty - after waiting that long it
///   tries to get around the other car the other way - and neither while
///   the timer stands at zero or twenty.
///
/// Without the reaction a traffic car that clips another car keeps its
/// route and presses into it: the probes ahead see nothing on the side,
/// so the two cars wedge together and grind.  The reaction is consumed
/// once; a crash while the cars stay in contact sets it again.
pub(in crate::renderer) fn manage_collisions(
    state: &mut TrafficState,
    physics: &CarPhysics,
    obstacles: &[Obstacle],
    player_car: Option<usize>,
    input: &mut TrafficInputs,
) {
    let Some(other) = state.collided_with_car.take() else {
        return;
    };
    let Some(obstacle) = obstacles.iter().find(|o| o.car_index == Some(other)) else {
        return;
    };
    // The engine clears the road-seeking of the car (`mSeekingRoad = 0`,
    // `bReversing` and `bTurning` off).
    state.seeking_road = false;
    state.reversing = false;
    state.turning = false;
    // A car of a pursuit drives aggressively (`mBf24.bDriveAggressively`):
    // it does not give way to the car of the player.
    let aggressive = state.pursuit.is_some();
    if !aggressive && player_car == Some(other) {
        // `CarPhysics::NeutralGear_42AC00` and no steering
        // (`sCurrCarAIAllowTrafficSteering = false`): the pedals off, the
        // handbrake as it is.
        input.forward_gas = false;
        input.backward_gas = false;
        input.foot_brake = false;
        input.coasting = false;
        input.turn_direction = 0;
        return;
    }
    // The side the other car is on, in the frame of this car: the local
    // +x is the left side of the car.  To steer away from it is a turn to
    // the right (-1, clockwise) when the other car is on the left.
    let local = rotate_vector(
        (obstacle.x - physics.x, obstacle.y - physics.y),
        -physics.theta,
    );
    let away = if local.0 >= 0.0 { -1 } else { 1 };
    let turn = if aggressive || (state.stopped_ticks > 0 && state.stopped_ticks < 20) {
        away
    } else if state.stopped_ticks > 20 {
        -away
    } else {
        // `CarPhysics::NeutralGear_42AC00`: the car stands and waits.
        input.forward_gas = false;
        input.backward_gas = false;
        input.foot_brake = false;
        input.coasting = false;
        input.turn_direction = 0;
        return;
    };
    state.turn_direction = turn;
    input.turn_direction = turn;
    // Get around the other car.
    input.forward_gas = true;
    input.backward_gas = false;
    input.foot_brake = false;
    input.hand_brake = false;
    input.coasting = false;
}

/// How close a chasing car comes to its target before it leaves the
/// route and chases the place itself, in tiles (Chebyshev).
const ROUTED_HANDOVER_TILES: f32 = 4.0;

/// The place a chasing car drives to this tick
/// (`CarAI::GoToBlock_447CA0`): far from the target it follows the route
/// of the junction graph to the target's block - the next junction of
/// the route is the steering target - and close by (or without a route
/// graph) it chases the target itself.
///
/// The engine's crew cars drive their route to the criminal's junction
/// and only then steer at the ped (`CarAI::UpdateChase_44E0C0` over
/// `GoToBlock_447CA0`); steering straight at the criminal through the
/// city wedges the car against the buildings between it and him, and
/// the crew is given up (abandoned) without ever arriving.  The route
/// is recomputed when the target's tile changes (`route_dest` records
/// the tile it was computed for).
fn routed_drive_target(
    state: &mut TrafficState,
    physics: &CarPhysics,
    z: f32,
    map: &GmpMap,
    graph: &RouteGraph,
    target: (f32, f32, f32),
    route_dest: &mut Option<(u8, u8, i32)>,
) -> (f32, f32, f32) {
    let distance = (physics.x - target.0)
        .abs()
        .max((physics.y - target.1).abs());
    if distance < ROUTED_HANDOVER_TILES || graph.junctions.is_empty() {
        return target;
    }
    let target_tile = (
        target.0.floor().clamp(0.0, 255.0) as u8,
        target.1.floor().clamp(0.0, 255.0) as u8,
        target.2.floor() as i32 - 1,
    );
    let mut finder = RouteFinder::new(graph, map);
    if *route_dest != Some(target_tile) {
        *route_dest = Some(target_tile);
        let start = (
            physics.x.floor().clamp(0.0, 255.0) as u8,
            physics.y.floor().clamp(0.0, 255.0) as u8,
            z.floor() as i32 - 1,
        );
        match finder.start_route(start, target_tile, ARROW_GREEN) {
            Some(route) if !route.is_empty() => {
                state.route = route;
                state.route_idx = 0;
                state.route_pos = 0;
            }
            _ => state.route.clear(),
        }
    }
    advance_route(state, &finder, physics);
    // The next junction of the route is the steering target; with the
    // route spent (or none found) the car chases the target itself.
    if let Some(&next) = state.route.get(state.route_pos + 1) {
        if let Some(junction) = finder.junction(next) {
            return (
                (junction.min_x as f32 + junction.max_x as f32) / 2.0 + 0.5,
                (junction.min_y as f32 + junction.max_y as f32) / 2.0 + 0.5,
                target.2,
            );
        }
    }
    target
}

/// The inputs of a car that chases a place (`CarAI::UpdateChase_44E0C0`):
/// the obstacle scan, the stuck count and the steering straight at the
/// target.
///
/// The engine follows the road to the block of the target
/// (`GoToBlock_447CA0`); the rebuild steers the car straight at the target
/// and keeps the obstacle scan and the physics of the traffic, so the car
/// brakes for the cars and the peds in its way and crashes into the walls
/// like every other car.  Shared by the pursuit of the police
/// ([`PursuitTask`]) and the ambulance ([`AmbulanceDrive`],
/// `renderer/ambulance.rs`).
#[allow(clippy::too_many_arguments)]
fn chase_inputs(
    state: &mut TrafficState,
    physics: &mut CarPhysics,
    target: (f32, f32, f32),
    z: f32,
    obstacles: &[Obstacle],
    index: usize,
    half_w: f32,
    half_h: f32,
) -> TrafficInputs {
    let speed = physics.speed();
    // The obstacles in the way (`ScanAheadForObstacles_452060`).
    let blocked = scan_ahead_for_obstacles(state, physics, z, half_w, half_h, obstacles, index);
    // A car that is stuck is given up (`Car::mAbandoned`: the engine
    // gives up a car that looks for the road for 200 ticks,
    // `CarAI::UpdateDrivingAI_452DF0`).  A car that waits for an
    // obstacle in its way is not stuck: it drives on when the way is
    // free again.
    if !blocked && speed < super::police::PURSUIT_STUCK_SPEED {
        state.off_road_timer += 1;
        if state.off_road_timer > AI_OFF_ROAD_TICKS {
            state.abandoned = true;
        }
    } else {
        state.off_road_timer = 0;
    }
    let mut input = if blocked {
        // The engine stops the speed control while it brakes for an
        // obstacle (`sCurrCarAIPedalsFree`).
        TrafficInputs {
            foot_brake: true,
            ..TrafficInputs::none()
        }
    } else if speed < state.max_speed {
        // The chase drives at the run speed of the driver
        // (`CarAI::UpdateChase_44E0C0`: `mMaxSpeed = mDriver->
        // mRunSpeed`); the service that dispatched the car set its max
        // speed.
        TrafficInputs {
            forward_gas: true,
            ..TrafficInputs::none()
        }
    } else {
        TrafficInputs::none()
    };
    // The steering: the car turns towards its target.  The heading of
    // the car points to (sin, cos) of its angle
    // (`Ang16::PolarToCartesian_41FC20`, the probe of
    // `scan_ahead_for_obstacles`), so the angle of the target is
    // atan2(dx, dy); a growing angle is a turn to the left
    // (`TurnAntiClockwise`).
    let dx = target.0 - physics.x;
    let dy = target.1 - physics.y;
    let want = dx.atan2(dy).to_degrees().rem_euclid(360.0);
    let delta = angle_delta(physics.theta, want);
    if delta > AI_INNER_DEAD_ZONE {
        state.turn_direction = 1;
    } else if delta < -AI_INNER_DEAD_ZONE {
        state.turn_direction = -1;
    }
    input.turn_direction = state.turn_direction;
    input
}

/// The inputs of the traffic AI for one car (`CarAI::UpdateDriving_453470`).
///
/// The result is what the driver of the car does with the pedals and the
/// steering wheel; the physics of the car turns it into a movement.
#[allow(clippy::too_many_arguments)]
pub(in crate::renderer) fn traffic_inputs(
    state: &mut TrafficState,
    physics: &mut CarPhysics,
    z: f32,
    map: &GmpMap,
    graph: &RouteGraph,
    obstacles: &[Obstacle],
    rng: &mut PedRng,
    view: (f32, f32, f32, f32),
    half_w: f32,
    half_h: f32,
    index: usize,
) -> TrafficInputs {
    // 0. The forced stop after a ped was hit (`CarAI::mForcedStopTimer`):
    //    the car stands still while it runs down.
    if state.forced_stop > 0 {
        state.forced_stop -= 1;
        return TrafficInputs {
            foot_brake: true,
            ..TrafficInputs::none()
        };
    }

    // 0b. The taxi halted for a taxi customer that hailed it
    //     (`Car::HaltAIDriving`, reG2 `Source/Car.cpp:2622`): the car
    //     brakes to a stop and stands until the customer boards or gives
    //     up (`Car::ResumeAIDriving`).
    if state.taxi_halted {
        return TrafficInputs {
            foot_brake: true,
            turn_direction: state.turn_direction,
            ..TrafficInputs::none()
        };
    }

    // 1. The direction the car drives in: the cardinal direction of its
    //    heading (`CarAI::AI_Service_453BB0`).
    state.direction = angle_face(physics.theta);
    state.target_angle = angle_of_direction(state.direction);

    // 1b. The pursuit of the police (`CarAI::UpdateChase_44E0C0`): a car
    //     with a chase task drives to the place of its task instead of
    //     following the road.  Far from the criminal it follows the route
    //     of the junction graph to his block (`CarAI::GoToBlock_447CA0`),
    //     steered at the next junction of the route; close by it chases
    //     the criminal himself.
    if let Some(pursuit) = state.pursuit {
        // The crew is on foot (`crew_phase::on_foot_0`): the car stands
        // still until the crew is back in it (`leave_car_36` /
        // `enter_car_as_driver_35`); its driver is not at the wheel.
        if pursuit.crew_out {
            return TrafficInputs {
                foot_brake: true,
                turn_direction: state.turn_direction,
                ..TrafficInputs::none()
            };
        }
        let mut pursuit = pursuit;
        let drive_target = routed_drive_target(
            state,
            physics,
            z,
            map,
            graph,
            pursuit.target,
            &mut pursuit.route_dest,
        );
        state.pursuit = Some(pursuit);
        return chase_inputs(
            state,
            physics,
            drive_target,
            z,
            obstacles,
            index,
            half_w,
            half_h,
        );
    }

    // 1c. The ambulance drives to its patient (`AmbulanceTask`, reG2
    //     `Source/AmbulanceService.cpp`): the engine's crew car drives
    //     with a chase task (`CarAI::UpdateChase_44E0C0`) like the police
    //     car; the rebuild marks the car with an `AmbulanceDrive` and
    //     steers it with the same chase
    //     (`renderer/ambulance.rs`).
    if let Some(ambulance) = state.ambulance {
        // The ambulance halted at its target (`Car::HaltAIDriving`,
        // `AmbulanceTask::HandleObjectiveState`): the paramedics are on
        // foot reviving the patients; the car stands still until the task
        // ends (`Car::ResumeAIDriving`).
        if ambulance.halted {
            return TrafficInputs {
                foot_brake: true,
                turn_direction: state.turn_direction,
                ..TrafficInputs::none()
            };
        }
        let mut ambulance = ambulance;
        let drive_target = routed_drive_target(
            state,
            physics,
            z,
            map,
            graph,
            ambulance.target,
            &mut ambulance.route_dest,
        );
        state.ambulance = Some(ambulance);
        return chase_inputs(
            state,
            physics,
            drive_target,
            z,
            obstacles,
            index,
            half_w,
            half_h,
        );
    }

    // 1d. The police car of the arrest (`call_police_car_54`): the crew
    //     car drives to the restart point with the arrested player as
    //     its passenger, by the route of the junction graph like every
    //     crew car (`GoToBlock_447CA0`).
    if let Some(pickup) = state.police_pickup {
        let mut pickup = pickup;
        let drive_target = routed_drive_target(
            state,
            physics,
            z,
            map,
            graph,
            pickup.target,
            &mut pickup.route_dest,
        );
        state.police_pickup = Some(pickup);
        return chase_inputs(
            state,
            physics,
            drive_target,
            z,
            obstacles,
            index,
            half_w,
            half_h,
        );
    }

    // 2. The route of the car and the turn it plans at the next junction.
    let mut finder = RouteFinder::new(graph, map);
    if state.route_idx < 0 {
        new_route(state, &mut finder, physics, z, view);
    }
    advance_route(state, &finder, physics);
    plan_turn_at_next_junction(state, &finder);

    // 3. The steering of a car that looks for the road
    //    (`CarAI::UpdateDrivingAI_452DF0`).  The engine does this before
    //    the speed control, so the road has the last word and a car that
    //    looks for the road behind it reverses instead of driving.
    let mut turn = None;
    let mut reversing = false;
    if state.seeking_road {
        state.off_road_timer += 1;
        if state.off_road_timer > AI_OFF_ROAD_TICKS {
            // The engine gives the car up (`mCar->mAbandoned`).
            state.abandoned = true;
        }
        // A car that reverses looks for the road behind it
        // (`CarAI.cpp:4932`).
        if state.reversing {
            state.seek_road_turn = AI_SEEK_BACK;
        }
        turn = match state.seek_road_turn {
            AI_SEEK_AHEAD => {
                // The flags `0x20C0` are cleared (`CarAI.cpp:4940`).
                state.turning = false;
                Some(0)
            }
            AI_SEEK_LEFT => {
                // The flags `0x2040` are cleared (`CarAI.cpp:4945`).
                state.reversing = false;
                state.turning = true;
                Some(1)
            }
            AI_SEEK_RIGHT => {
                state.reversing = false;
                state.turning = true;
                Some(-1)
            }
            _ => {
                // The road is behind the car: the engine backs away
                // (`mBf24.bReversing`, `CarAI.cpp:4957`).
                state.reversing = true;
                state.turning = false;
                reversing = true;
                None
            }
        };
    }

    // 4. The obstacles in the way (`ScanAheadForObstacles_452060`).  The
    //    speed control of the engine is at the end of that function, so it
    //    uses the flags of the last tick.
    let blocked = scan_ahead_for_obstacles(state, physics, z, half_w, half_h, obstacles, index);
    let speed = physics.speed();
    // A car that is wedged against a wall makes no progress: the wall is
    // not an obstacle of the scan, so the car holds the gas and grinds
    // against the wall for ever.  The rebuild gives such a car up like
    // the pursuing car above (the same `off_road_timer` and the same
    // limit): a car that waits for an obstacle in its way is not stuck -
    // it drives on when the way is free again - but a car that holds the
    // gas and stays in the same place has lost its way.  The progress of
    // the car is the distance from `stuck_from`: a car that drives on
    // leaves the radius behind and the timer starts again; a car that
    // bounces against the wall stays within it and the timer counts
    // (`AI_STUCK_PROGRESS`).  The car that looks for the road counts its
    // own ticks above.
    if !state.seeking_road {
        let progress = state.stuck_from.map_or(f32::MAX, |(from_x, from_y)| {
            ((physics.x - from_x).powi(2) + (physics.y - from_y).powi(2)).sqrt()
        });
        if !blocked && progress < AI_STUCK_PROGRESS {
            state.off_road_timer += 1;
            if state.off_road_timer > AI_OFF_ROAD_TICKS {
                state.abandoned = true;
            }
        } else {
            state.off_road_timer = 0;
            state.stuck_from = Some((physics.x, physics.y));
        }
    }
    let mut input = if reversing {
        // The engine stops the speed control for a car that reverses
        // (`sCurrCarAIDoSpeedControl = 0`, `CarAI.cpp:4514`) and calls
        // `ReverseOrNeutral_453C00`, which presses the reverse pedal.
        TrafficInputs {
            backward_gas: true,
            ..TrafficInputs::none()
        }
    } else if blocked {
        // The engine stops the speed control while it brakes for an
        // obstacle (`sCurrCarAIPedalsFree`).
        TrafficInputs {
            foot_brake: true,
            hand_brake: speed > AI_BLOCKED_SPEED,
            ..TrafficInputs::none()
        }
    } else {
        speed_control(state, speed)
    };

    // 5. The arrows of the road (`CheckRoadAhead_448770`).
    check_road_ahead(state, physics, z, map, graph, rng);

    // 6. The steering (`ManageTrafficCarDirection_448CE0`).
    if let Some(steering) = manage_traffic_car_direction(state, physics, z, map, half_h) {
        turn = Some(steering);
    }
    if let Some(steering) = turn {
        state.turn_direction = steering;
    }
    input.turn_direction = state.turn_direction;
    input
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::physics::CarInfo;
    use crate::cars::ModelPhysics;

    /// A car that stands still on a road.
    fn physics() -> CarPhysics {
        let model = ModelPhysics {
            model: 13,
            mass: 16.5,
            thrust: 0.152,
            max_speed: 0.245,
            turn_ratio: 0.45,
            ..Default::default()
        };
        let info = CarInfo::calculate(&model, 32, 64, 20, -14);
        let mut physics = CarPhysics::new(&model, info, false);
        physics.place(5.5, 5.5, 0.0);
        physics
    }

    /// The state of a traffic car.
    fn state() -> TrafficState {
        TrafficState::new(ROAD_DOWN, 0.2, 0.0)
    }

    /// A map with a road to the south.
    fn map() -> GmpMap {
        super::super::test_road_map(&[
            (5, 5, BLOCK_ARROW_DOWN),
            (5, 6, BLOCK_ARROW_DOWN),
            (5, 7, BLOCK_ARROW_DOWN),
        ])
    }

    /// The car drives on: the gas is pressed when the road leads on.
    #[test]
    fn the_ai_drives_on_the_road() {
        let map = map();
        let mut state = state();
        let mut physics = physics();
        let input = traffic_inputs(
            &mut state,
            &mut physics,
            2.0,
            &map,
            &RouteGraph::default(),
            &[],
            &mut PedRng(1),
            (0.0, 0.0, 32.0, 32.0),
            0.25,
            0.5,
            0,
        );
        assert!(input.forward_gas, "the car accelerates");
        assert!(!input.foot_brake, "the car does not brake");
    }

    /// The car brakes for the obstacle in its way.
    #[test]
    fn the_ai_brakes_for_an_obstacle() {
        let map = map();
        let mut state = state();
        let mut physics = physics();
        // The obstacle is one and a half tiles in front of the car: the
        // probe of the engine reaches 1.75 tiles.
        let obstacle = Obstacle {
            x: 5.5,
            y: 7.0,
            z: 2.0,
            half_w: 0.25,
            half_h: 0.5,
            is_car: true,
            car_index: None,
            angle: 0.0,
        };
        let input = traffic_inputs(
            &mut state,
            &mut physics,
            2.0,
            &map,
            &RouteGraph::default(),
            &[obstacle],
            &mut PedRng(1),
            (0.0, 0.0, 32.0, 32.0),
            0.25,
            0.5,
            0,
        );
        assert!(input.foot_brake, "the car brakes");
        assert!(!input.forward_gas, "the car does not accelerate");
    }

    /// An obstacle a whole level above or below the car is no obstacle:
    /// the cars on the road under the elevated railway of `ste` drive
    /// on while the train passes over them.
    #[test]
    fn the_ai_ignores_an_obstacle_a_level_apart() {
        let map = map();
        for obstacle_z in [3.0f32, 1.0] {
            let mut state = state();
            let mut physics = physics();
            // The same obstacle as above, one level above (the train on
            // the elevated track) and one level below (the road under
            // the overpass).
            let obstacle = Obstacle {
                x: 5.5,
                y: 7.0,
                z: obstacle_z,
                half_w: 0.25,
                half_h: 0.5,
                is_car: true,
                car_index: None,
                angle: 0.0,
            };
            let input = traffic_inputs(
                &mut state,
                &mut physics,
                2.0,
                &map,
                &RouteGraph::default(),
                &[obstacle],
                &mut PedRng(1),
                (0.0, 0.0, 32.0, 32.0),
                0.25,
                0.5,
                0,
            );
            assert!(
                !input.foot_brake,
                "the car does not brake for the obstacle at z {obstacle_z}"
            );
            assert!(
                input.forward_gas,
                "the car drives on past the obstacle at z {obstacle_z}"
            );
        }
    }

    /// A car that is wedged against a wall holds the gas and makes no
    /// progress: the wall is not an obstacle of the scan, so the car
    /// never brakes.  The rebuild gives such a car up like a pursuing
    /// car that is stuck (`Car::mAbandoned`).
    #[test]
    fn the_ai_gives_up_a_car_that_is_wedged_against_a_wall() {
        let map = map();
        let mut state = state();
        let mut physics = physics();
        // The car stands against the wall: it makes no progress and no
        // obstacle is in its way.  The car stands on the level 0 road of
        // the test map, so its height is 1.0 - at 2.0 it looks for the
        // road instead of driving.
        for tick in 1..=AI_OFF_ROAD_TICKS + 1 {
            let input = traffic_inputs(
                &mut state,
                &mut physics,
                1.0,
                &map,
                &RouteGraph::default(),
                &[],
                &mut PedRng(1),
                (0.0, 0.0, 32.0, 32.0),
                0.25,
                0.5,
                0,
            );
            assert!(input.forward_gas, "the car holds the gas at tick {tick}");
            assert!(!state.abandoned, "the car is not given up at tick {tick}");
        }
        // The tick past the limit: the car is given up.  The first tick
        // only measures the place of the car; the ticks of the wedge
        // count from the second one on.
        traffic_inputs(
            &mut state,
            &mut physics,
            1.0,
            &map,
            &RouteGraph::default(),
            &[],
            &mut PedRng(1),
            (0.0, 0.0, 32.0, 32.0),
            0.25,
            0.5,
            0,
        );
        assert!(
            state.abandoned,
            "the car is given up after {AI_OFF_ROAD_TICKS} ticks without progress"
        );
    }

    /// A car that waits for an obstacle in its way is not stuck: it
    /// drives on when the way is free again, so the rebuild does not
    /// give it up.
    #[test]
    fn the_ai_does_not_give_up_a_car_that_waits_for_an_obstacle() {
        let map = map();
        let mut state = state();
        let mut physics = physics();
        // The car has almost been given up already: only the obstacle in
        // its way keeps it from being given up.
        state.off_road_timer = AI_OFF_ROAD_TICKS;
        // The car stands on the level 0 road of the test map (z = 1.0)
        // and the obstacle stands with it.
        let obstacle = Obstacle {
            x: 5.5,
            y: 7.0,
            z: 1.0,
            half_w: 0.25,
            half_h: 0.5,
            is_car: true,
            car_index: None,
            angle: 0.0,
        };
        for tick in 1..=2 * AI_OFF_ROAD_TICKS {
            let input = traffic_inputs(
                &mut state,
                &mut physics,
                1.0,
                &map,
                &RouteGraph::default(),
                &[obstacle],
                &mut PedRng(1),
                (0.0, 0.0, 32.0, 32.0),
                0.25,
                0.5,
                0,
            );
            assert!(
                input.foot_brake,
                "the car brakes for the obstacle at tick {tick}"
            );
            assert!(!state.abandoned, "the car is not given up at tick {tick}");
            assert_eq!(state.off_road_timer, 0, "the wait resets the timer");
        }
    }

    /// A car that drives on is not given up: its progress resets the
    /// timer of the stuck cars, even when it was close to the limit.
    #[test]
    fn the_ai_does_not_give_up_a_car_that_makes_progress() {
        let map = map();
        let mut state = state();
        let mut physics = physics();
        // The car has almost been given up already, and it has driven on:
        // it has left the place of the stuck timer a whole tile behind.
        // The car stands on the level 0 road of the test map (z = 1.0).
        state.off_road_timer = AI_OFF_ROAD_TICKS;
        state.stuck_from = Some((physics.x, physics.y - 1.0));
        traffic_inputs(
            &mut state,
            &mut physics,
            1.0,
            &map,
            &RouteGraph::default(),
            &[],
            &mut PedRng(1),
            (0.0, 0.0, 32.0, 32.0),
            0.25,
            0.5,
            0,
        );
        assert!(!state.abandoned, "the car that drives on is not given up");
        assert_eq!(state.off_road_timer, 0, "the progress resets the timer");
        assert_eq!(
            state.stuck_from,
            Some((physics.x, physics.y)),
            "the timer measures from the place of the car now"
        );
    }

    /// The cardinal direction of a heading (`Ang16::GetAngleFace`).
    #[test]
    fn the_cardinal_direction_of_a_heading() {
        assert_eq!(angle_face(0.0), ROAD_DOWN);
        assert_eq!(angle_face(90.0), ROAD_RIGHT);
        assert_eq!(angle_face(180.0), ROAD_UP);
        assert_eq!(angle_face(270.0), ROAD_LEFT);
        assert_eq!(angle_face(350.0), ROAD_DOWN);
    }

    /// The car turns into the lane it drives to.
    ///
    /// The test drives a car over the junction of `wil` at x 13 and 14: the
    /// car drives north in the lane x = 14.5 and the arrow of the junction
    /// asks for the east, so the car has to turn east and to end up in the
    /// lane y = 6.5 of the road to the east.
    ///
    /// The turn of the physics of the rebuild is wider than the turn of the
    /// engine, so the car starts its turn before the corner and cuts it:
    /// it drives over the pavement of the corner for a few ticks.  The
    /// test asks for a car that ends in its lane and that drives on the
    /// road after the turn.
    #[test]
    fn the_car_turns_into_the_lane_it_drives_to() {
        let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
        let map = crate::map::parse_gmp(&data).expect("wil.gmp");
        let graph = crate::map::parse_route_graph(&data).expect("RGEN");
        let gci = std::fs::read(crate::test_data::data_file("nyc.gci")).expect("nyc.gci");
        let mut models = crate::cars::parse_gci(&gci).expect("nyc.gci");
        crate::cars::convert_mass(&mut models);
        let sty_data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
        let sty = crate::sty::StyFile::parse(&sty_data).expect("wil.sty");
        let car_infos = sty.car_info().expect("the CARI section");
        let mut off_road = 0;
        let mut ticks = 0;
        let mut turns = 0;
        for model in models.iter() {
            let Some(info) = car_infos.iter().find(|c| c.model == model.model) else {
                continue;
            };
            let half_w = info.w as f32 / 128.0;
            let half_h = info.h as f32 / 128.0;
            let mut physics = crate::cars::car_physics(model, info, false);
            let mut state = TrafficState::new(ROAD_UP, 0.3, 0.0);
            physics.place(14.5, 12.0, 180.0);
            let mut rng = PedRng(1);
            for _ in 0..200 {
                let input = traffic_inputs(
                    &mut state,
                    &mut physics,
                    2.0,
                    &map,
                    &graph,
                    &[],
                    &mut rng,
                    (0.0, 0.0, 30.0, 30.0),
                    half_w,
                    half_h,
                    0,
                );
                physics.forward_gas = input.forward_gas;
                physics.foot_brake = input.foot_brake;
                physics.backward_gas = false;
                physics.coasting = input.coasting;
                physics.hand_brake = input.hand_brake;
                physics.turn_direction = input.turn_direction;
                physics.step();
                ticks += 1;
                // The block under the car: the road it drives on.
                let bx = physics.x.floor() as i32;
                let by = physics.y.floor() as i32;
                let on_road = map
                    .block_at(bx, by, 1)
                    .is_some_and(|b| b.block_type() == crate::map::BlockType::Road);
                if !on_road {
                    off_road += 1;
                }
            }
            if state.direction == ROAD_RIGHT {
                turns += 1;
                // The lane to the east is the row 6 of the map: the middle
                // of the lane is at y = 6.5.
                assert!(
                    (physics.y - 6.5).abs() < 0.5,
                    "the model {} ends at y {:.2}, the lane is at 6.5",
                    model.model,
                    physics.y
                );
            }
        }
        assert!(turns > 20, "most of the cars turn: {turns}");
        // The cars cut the corner of the junction, but they do not drive
        // on the pavement for long.
        assert!(
            off_road * 20 < ticks,
            "the cars stay on the road: {off_road} of {ticks} car ticks are off the road"
        );
    }

    /// The map of the bonus stage `ste` and its road network.
    fn ste_map() -> Option<(crate::map::GmpMap, crate::map::RouteGraph)> {
        let data = std::fs::read(crate::test_data::data_file("ste.gmp")).ok()?;
        let map = crate::map::parse_gmp(&data).ok()?;
        let graph = crate::map::parse_route_graph(&data)?;
        Some((map, graph))
    }

    /// The car of the traffic of the bonus stage (`ste.sty`, `nyc.gci`).
    fn ste_car() -> Option<(crate::cars::ModelPhysics, crate::sty::StyCarInfo)> {
        let sty_data = std::fs::read(crate::test_data::data_file("ste.sty")).ok()?;
        let sty = crate::sty::StyFile::parse(&sty_data).ok()?;
        let car_infos = sty.car_info()?;
        let gci = std::fs::read(crate::test_data::data_file("nyc.gci")).ok()?;
        let mut models = crate::cars::parse_gci(&gci).ok()?;
        crate::cars::convert_mass(&mut models);
        let model = models.iter().find(|m| m.model == 13)?.clone();
        let info = car_infos.iter().find(|c| c.model == 13)?.clone();
        Some((model, info))
    }

    /// The road of the bonus stage decides whether a turn is possible.
    ///
    /// The tiles (107,119) and (108,119) of `ste.gmp` carry the green
    /// arrows "up and left", but the road does not go to the west there:
    /// the tile (106,119) is the lane of the traffic that drives south and
    /// the tile (105,119) is the second one.  A car that follows the arrow
    /// alone crosses the lane of the oncoming traffic and turns back on it
    /// at (105,119): it looks like a u-turn.
    ///
    /// The road to the east of the junction 112 at (107,113) is a real one:
    /// the car may turn there.
    #[test]
    fn the_road_decides_if_a_turn_is_possible() {
        let Some((map, graph)) = ste_map() else {
            return; // The game data is not there.
        };
        // The stray arrow of (108,119): the road does not go to the west.
        assert!(
            !turn_is_possible(&graph, &map, 2.0, 108, 119, ROAD_LEFT),
            "there is no road to the west at (108,119)"
        );
        assert!(
            !turn_is_possible(&graph, &map, 2.0, 107, 119, ROAD_LEFT),
            "there is no road to the west at (107,119)"
        );
        // The road to the north of the junction: the car may drive on.
        assert!(
            turn_is_possible(&graph, &map, 2.0, 108, 120, ROAD_UP),
            "the road to the north continues"
        );
        // The junction 112 has a road to the east and none to the west.
        assert!(
            turn_is_possible(&graph, &map, 2.0, 107, 113, ROAD_RIGHT),
            "the junction has a road to the east"
        );
        assert!(
            !turn_is_possible(&graph, &map, 2.0, 107, 111, ROAD_LEFT),
            "the junction has no road to the west"
        );
    }

    /// The traffic of the bonus stage drives on at the stray arrow of
    /// (107,119).
    ///
    /// The car has to drive north to the junction at (105,111)..(108,114)
    /// and it may not drive back the way it came: the engine turns the car
    /// west at the stray arrow and then south, so that it ends up in the
    /// lane of the oncoming traffic.
    #[test]
    fn the_traffic_drives_on_at_the_stray_arrow_of_ste() {
        let Some((map, graph)) = ste_map() else {
            return; // The game data is not there.
        };
        let Some((model, info)) = ste_car() else {
            return; // The game data is not there.
        };
        let half_w = info.w as f32 / 128.0;
        let half_h = info.h as f32 / 128.0;
        let mut physics = crate::cars::car_physics(&model, &info, false);
        // The lane to the north of the road at x = 107..108.
        physics.place(108.5, 122.0, 180.0);
        physics.z = 2.0;
        let mut state = TrafficState::new(ROAD_UP, 0.3, 0.0);
        // The seed 2 makes the car plan the turn to the west that the
        // stray arrow asks for.
        let mut rng = PedRng(2);
        let mut min_y = physics.y;
        let mut min_x = physics.x;
        for _ in 0..200 {
            let input = traffic_inputs(
                &mut state,
                &mut physics,
                2.0,
                &map,
                &graph,
                &[],
                &mut rng,
                (95.0, 100.0, 120.0, 125.0),
                half_w,
                half_h,
                0,
            );
            physics.forward_gas = input.forward_gas;
            physics.foot_brake = input.foot_brake;
            physics.backward_gas = false;
            physics.coasting = input.coasting;
            physics.hand_brake = input.hand_brake;
            physics.turn_direction = input.turn_direction;
            physics.step();
            min_y = min_y.min(physics.y);
            min_x = min_x.min(physics.x);
        }
        assert!(
            min_y < 115.0,
            "the car drives north to the junction: it stopped at y {:.2}",
            min_y
        );
        assert!(
            min_x > 107.0,
            "the car does not cross the lane of the oncoming traffic: it drove to x {:.2}",
            min_x
        );
    }

    /// The arrows of the road in front of the car say where it drives to
    /// (`TrySetTargetDirectionFromArrows_447D40`).
    #[test]
    fn the_arrows_of_the_road_ask_for_a_turn() {
        let mut state = TrafficState::new(ROAD_UP, 0.2, 0.0);
        // A car that drives north and a road that asks for the right: the
        // car turns east.
        assert!(try_set_target_direction_from_arrows(
            &mut state,
            BLOCK_ARROW_RIGHT,
            180.0
        ));
        assert_eq!(state.target_direction, ROAD_RIGHT);
        // A car that already drives east does not turn again.
        let mut state = TrafficState::new(ROAD_UP, 0.2, 0.0);
        assert!(!try_set_target_direction_from_arrows(
            &mut state,
            BLOCK_ARROW_RIGHT,
            80.0
        ));
        // A road with two arrows asks for no turn at all.
        let mut state = TrafficState::new(ROAD_UP, 0.2, 0.0);
        assert!(!try_set_target_direction_from_arrows(
            &mut state,
            BLOCK_ARROW_RIGHT | BLOCK_ARROW_DOWN,
            180.0
        ));
        // A road that leads on asks for no turn.
        let mut state = TrafficState::new(ROAD_UP, 0.2, 0.0);
        assert!(!try_set_target_direction_from_arrows(
            &mut state,
            BLOCK_ARROW_UP,
            180.0
        ));
    }

    /// The lane keeping: a car that is too far to the left steers to the
    /// right, a car that is too far to the right steers to the left.
    #[test]
    fn the_lane_keeping_centres_the_car() {
        // A car that drives north (180 degrees) at x = 5.5 is in the
        // middle of its lane.
        assert_eq!(lane_correction(ROAD_UP, 180.0, 5.5), 0);
        // A car at x = 5.1 is too far to the left: it steers to the right.
        assert_eq!(lane_correction(ROAD_UP, 180.0, 5.1), -1);
        // A car at x = 5.9 is too far to the right: it steers to the left.
        assert_eq!(lane_correction(ROAD_UP, 180.0, 5.9), 1);
        // A car that drives south (0 degrees) has its lane the other way
        // round: the x coordinate grows to its left.
        assert_eq!(lane_correction(ROAD_DOWN, 0.0, 5.1), 1);
        assert_eq!(lane_correction(ROAD_DOWN, 0.0, 5.9), -1);
        // A car whose heading is more than four degrees against the lane
        // drives straight (`ManageTrafficCarDirection_448CE0`).
        assert_eq!(lane_correction(ROAD_UP, 172.0, 5.1), 0);
        // A car that is not on the road at all turns back to it.
        assert_eq!(lane_correction(ROAD_UP, 150.0, 5.5), 1);
    }

    /// The speed control of the engine (`ScanAheadForObstacles_452060`).
    ///
    /// The engine accelerates below the speed it wants and coasts above it.
    /// While one of the flags `0x80` (the car turns), `0x0100` (the car
    /// changes its lane), `0x0400` (the direction assist) or `0x4000` (the
    /// arrows of the road ask for a turn) is set, the car is limited to the
    /// slow speed of 0.06 tiles per tick.
    ///
    /// The rebuild does not coast (see [`speed_control`]): it releases the
    /// accelerator, so the car keeps the grip of its tyres.
    #[test]
    fn the_speed_control_follows_the_flags_of_the_engine() {
        // A car that drives on: it accelerates until it has its speed.
        let mut state = state();
        let input = speed_control(&state, 0.1);
        assert!(input.forward_gas, "the car accelerates");
        assert!(!input.coasting, "the car does not coast");

        // A car that has its speed lets the accelerator go.
        let input = speed_control(&state, 0.2);
        assert!(!input.forward_gas, "the car does not accelerate");
        assert!(!input.coasting, "the car does not coast");
        assert!(!input.foot_brake, "the car does not brake");

        // A car with the direction assist is slow.
        state.direction_assist = true;
        let input = speed_control(&state, 0.05);
        assert!(input.forward_gas, "the slow car accelerates");
        // Above the slow speed and below 0.09 the car slows down.
        let input = speed_control(&state, 0.07);
        assert!(!input.forward_gas, "the slow car does not accelerate");
        assert!(!input.coasting, "the slow car does not coast");
        assert!(!input.foot_brake, "the slow car does not brake");
        // Above 0.09 it brakes, above 0.1 it brakes with the handbrake.
        let input = speed_control(&state, 0.095);
        assert!(input.foot_brake, "the slow car brakes");
        assert!(!input.hand_brake, "the slow car does not use the handbrake");
        let input = speed_control(&state, 0.12);
        assert!(input.foot_brake, "the fast slow car brakes");
        assert!(input.hand_brake, "the fast slow car uses the handbrake");
    }

    /// The direction assist of the engine (`ManageTrafficCarDirection_448CE0`).
    ///
    /// The engine clears the flag only when the car points exactly along
    /// the road and it is in the middle of its lane.
    #[test]
    fn the_direction_assist_ends_in_the_middle_of_the_lane() {
        assert!(direction_assist_is_over(ROAD_UP, 180.0, 5.5));
        assert!(direction_assist_is_over(ROAD_DOWN, 0.0, 5.5));
        assert!(direction_assist_is_over(ROAD_RIGHT, 90.0, 5.5));
        assert!(direction_assist_is_over(ROAD_LEFT, 270.0, 5.5));
        // A car that is not exactly along the road keeps its assist.
        assert!(!direction_assist_is_over(ROAD_UP, 179.0, 5.5));
        // A car that is not in the middle of its lane keeps its assist.
        assert!(!direction_assist_is_over(ROAD_UP, 180.0, 5.2));
        assert!(!direction_assist_is_over(ROAD_UP, 180.0, 5.8));
    }
}
