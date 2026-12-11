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
//! (`DetectCarAhead_44D1D0`, `AlignToLaneCenter_44AF00`), the traffic
//! lights and the objects of the map (the roadblocks and the pedestrian
//! crossing markers).

use super::arrows::*;
use super::route::{RouteFinder, ARROW_GREEN};
use super::*;
use crate::cars::physics::angle_delta;
use crate::cars::CarPhysics;
use crate::map::{BlockInfo, GmpMap, RouteGraph};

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

/// The distance of the half-ahead probe of `CheckRoadAhead_448770`.
pub(in crate::renderer) const AI_HALF_PROBE: f32 = 0.5;

/// The angle between the heading of the car and the direction of the road
/// that a turn needs (`kAng45`).
pub(in crate::renderer) const AI_TURN_ANGLE: f32 = 45.0;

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
    let (far_x, far_y) = probe_point(physics, AI_FAR_PROBE);
    let far = block_at_point(map, far_x, far_y, z);

    let Some(near) = near else {
        state.target_direction = 0;
        return;
    };
    if try_set_target_direction_from_arrows(state, near.arrows, physics.theta) {
        state.maneuver_active = 20;
        state.target_from_arrows = false;
        state.turning = true;
        return;
    }
    let Some(far) = far else {
        state.target_direction = 0;
        return;
    };
    if try_set_target_direction_from_arrows(state, far.arrows, physics.theta) {
        state.target_from_arrows = true;
    } else {
        state.target_direction = 0;
    }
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
/// The engine sets `bFlag10` at the start of every
/// `ManageTrafficCarDirection` and clears it only in two places: when the
/// car points **exactly** along the road (`mAngle == kAng180`) and it is in
/// the middle of its lane (the part of the tile between 0.4 and 0.6), and
/// in `FollowRoadDirection_44A1F0`, when the car is not on an arrowed
/// road.  While the flag is set, the speed of the car is limited to 0.06
/// tiles per tick.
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
/// The engine leaves the steering wheel as it is when the target of the
/// turn is "straight on"; the rebuild drives straight, so that the car
/// does not turn in circles.
fn turn_for_target(state: &mut TrafficState) -> i32 {
    match (state.direction, state.target_direction) {
        (ROAD_UP, ROAD_UP)
        | (ROAD_DOWN, ROAD_DOWN)
        | (ROAD_RIGHT, ROAD_RIGHT)
        | (ROAD_LEFT, ROAD_LEFT) => {
            // The car has reached the direction it drives to.
            state.turning = false;
            state.turn_left = false;
            state.turn_right = false;
            state.maneuver_active = 0;
            0
        }
        // North to east and south to west are clockwise.
        (ROAD_UP, ROAD_RIGHT) | (ROAD_DOWN, ROAD_LEFT) => -1,
        // East to north and west to south are anticlockwise.
        (ROAD_RIGHT, ROAD_UP) | (ROAD_LEFT, ROAD_DOWN) => 1,
        // North to west and south to east are anticlockwise.
        (ROAD_UP, ROAD_LEFT) | (ROAD_DOWN, ROAD_RIGHT) => 1,
        // East to south and west to north are clockwise.
        (ROAD_RIGHT, ROAD_DOWN) | (ROAD_LEFT, ROAD_UP) => -1,
        _ => 0,
    }
}

/// `CarAI::ManageTrafficCarDirection_448CE0`.
///
/// The arrow assist keeps the car in its lane, the road direction follows
/// the arrow of the road in front of the car.
fn manage_traffic_car_direction(
    state: &mut TrafficState,
    physics: &CarPhysics,
    z: f32,
    map: &GmpMap,
) -> i32 {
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

    if state.arrow_ahead {
        // The arrow assist.
        if state.turning {
            return turn_for_target(state);
        }
        let coordinate = lane_coordinate(state.direction, physics);
        let correction = lane_correction(state.direction, physics.theta, coordinate);
        if direction_assist_is_over(state.direction, physics.theta, coordinate) {
            // The car points exactly along the road and it is in the
            // middle of its lane: the direction assist is over.
            state.direction_assist = false;
        }
        return correction;
    }

    // `FollowRoadDirection_44A1F0`: the arrow of the road in front of the
    // car says where the car drives to.
    state.direction_assist = false;
    let ahead = probe_point(physics, AI_PROBE_NEAR / 2.0);
    let road = block_at_point(map, ahead.0, ahead.1, z)
        .and_then(|block| arrow_direction_of_block(block.arrows, true));
    match road {
        Some(direction) if direction == state.direction => lane_correction(
            state.direction,
            physics.theta,
            lane_coordinate(state.direction, physics),
        ),
        Some(direction) => {
            // The road turns: drive towards the new direction.
            let delta = angle_delta(physics.theta, angle_of_direction(direction));
            if delta.abs() < AI_TURN_ANGLE {
                0
            } else if delta > 0.0 {
                1
            } else {
                -1
            }
        }
        None => 0,
    }
}

/// `CarAI::ScanAheadForObstacles_452060`.
///
/// The car looks 1.75 tiles ahead and, when nothing is there, one tile
/// ahead.  A car in the way stops the traffic; a pedestrian stops it too,
/// but only when the car is not turning.
fn scan_ahead_for_obstacles(
    state: &TrafficState,
    physics: &CarPhysics,
    z: f32,
    half_w: f32,
    half_h: f32,
    obstacles: &[Obstacle],
    index: usize,
) -> bool {
    for reach in [AI_PROBE_FAR, AI_PROBE_NEAR] {
        let (px, py) = probe_point(physics, reach);
        let hit = obstacles.iter().any(|obstacle| {
            if obstacle.car_index == Some(index) {
                // The car does not find itself.
                return false;
            }
            if !obstacle.is_car && state.turning {
                // The engine does not react to a pedestrian while it turns.
                return false;
            }
            (px - obstacle.x).abs() < half_w + obstacle.half_w
                && (py - obstacle.y).abs() < half_h + obstacle.half_h
                && z >= obstacle.z - 1.0
                && z < obstacle.z + 1.0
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
        return TrafficInputs {
            coasting: true,
            ..TrafficInputs::none()
        };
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
    if speed > target {
        return TrafficInputs {
            coasting: true,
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
fn advance_route(state: &mut TrafficState, finder: &RouteFinder, physics: &CarPhysics) {
    if state.route_idx < 0 {
        return;
    }
    let x = physics.x.floor().clamp(0.0, 255.0) as u8;
    let y = physics.y.floor().clamp(0.0, 255.0) as u8;
    while state.route_pos + 1 < state.route.len() {
        let current = state.route[state.route_pos];
        let inside = finder
            .junction(current)
            .is_some_and(|junction| junction.contains_point(x, y));
        if inside {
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
    state.turn_left = false;
    state.turn_right = false;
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
        return;
    }
    // The direction to the right hand of the driver.
    let right = match state.direction {
        ROAD_UP => ROAD_RIGHT,
        ROAD_RIGHT => ROAD_DOWN,
        ROAD_DOWN => ROAD_LEFT,
        _ => ROAD_UP,
    };
    if next_direction == right {
        state.turn_right = true;
    } else {
        state.turn_left = true;
    }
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
    // 1. The direction the car drives in: the cardinal direction of its
    //    heading (`CarAI::AI_Service_453BB0`).
    state.direction = angle_face(physics.theta);
    state.target_angle = angle_of_direction(state.direction);

    // 2. The route of the car and the turn it plans at the next junction.
    let mut finder = RouteFinder::new(graph, map);
    if state.route_idx < 0 {
        new_route(state, &mut finder, physics, z, view);
    }
    advance_route(state, &finder, physics);
    plan_turn_at_next_junction(state, &finder);

    // 3. The obstacles in the way (`ScanAheadForObstacles_452060`).  The
    //    speed control of the engine is at the end of that function, so it
    //    uses the flags of the last tick.
    let blocked = scan_ahead_for_obstacles(state, physics, z, half_w, half_h, obstacles, index);
    let speed = physics.speed();
    let mut input = if blocked {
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

    // 4. The arrows of the road (`CheckRoadAhead_448770`).
    check_road_ahead(state, physics, z, map, rng);

    // 5. The steering (`ManageTrafficCarDirection_448CE0`).
    input.turn_direction = manage_traffic_car_direction(state, physics, z, map);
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

    /// The cardinal direction of a heading (`Ang16::GetAngleFace`).
    #[test]
    fn the_cardinal_direction_of_a_heading() {
        assert_eq!(angle_face(0.0), ROAD_DOWN);
        assert_eq!(angle_face(90.0), ROAD_RIGHT);
        assert_eq!(angle_face(180.0), ROAD_UP);
        assert_eq!(angle_face(270.0), ROAD_LEFT);
        assert_eq!(angle_face(350.0), ROAD_DOWN);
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
    #[test]
    fn the_speed_control_follows_the_flags_of_the_engine() {
        // A car that drives on: it accelerates until it has its speed.
        let mut state = state();
        let input = speed_control(&state, 0.1);
        assert!(input.forward_gas, "the car accelerates");
        assert!(!input.coasting, "the car does not coast");

        // A car that has its speed coasts.
        let input = speed_control(&state, 0.2);
        assert!(!input.forward_gas, "the car does not accelerate");
        assert!(input.coasting, "the car coasts");

        // A car with the direction assist is slow.
        state.direction_assist = true;
        let input = speed_control(&state, 0.05);
        assert!(input.forward_gas, "the slow car accelerates");
        // Above the slow speed and below 0.09 the car coasts.
        let input = speed_control(&state, 0.07);
        assert!(input.coasting, "the slow car coasts");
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
