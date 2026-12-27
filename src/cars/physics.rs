//! The physics of a car (`CarPhysics`).
//!
//! The engine simulates every car with a rigid body: the engine makes a
//! torque, the tyres turn it into a force, the force accelerates the car and
//! the map stops it again.  The numbers of the simulation are not in the
//! game files but in the `.gci` file of the city (`data/nyc.gci`), which the
//! [`super::ModelPhysics`] records hold, and in the `CARI` section of the
//! style file, which holds the footprint of the car and the places of its
//! wheels.
//!
//! This module is the port of the core of the engine's `CarPhysics` (reG2
//! `Source/CarPhysics.cpp`):
//!
//! * [`CarInfo`] is the engine's `CarInfo_2C`: the values it derives from
//!   the model physics and the footprint of the car
//!   (`CarInfo_2C::CalculateCarInfo_4542A0`);
//! * [`CarPhysics`] holds the state of the simulation and the step
//!   (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`, state 2).
//!
//! The differences to the engine are the following ones:
//!
//! * the engine computes in `Fix16`, a fixed point number with 14
//!   fractional bits; the rebuild computes in `f32`, like the rest of the
//!   game;
//! * the engine keeps the centre of mass (`mCm1`) and the contact point
//!   (`mCp1`) of the car apart; the rebuild uses the position of the car
//!   for both of them.  The difference is the centre of mass offset, a
//!   fraction of a tile;
//! * the engine's angles are `Ang16` (a full circle is 1440 units, so one
//!   unit is a quarter of a degree); the rebuild keeps the heading in
//!   degrees and the angles of the simulation in radians;
//! * the slopes and the height of the car are `car_slope::update_z_after_
//!   move` (`src/cars/slope.rs`, `CarPhysics::UpdateZPhysics_55AD90`),
//!   called after [`CarPhysics::step`]; `HandleGravityOnSlope` runs inside
//!   [`CarPhysics::step`];
//! * the collisions with the map and with the other sprites, the skid
//!   marks and the trailers are not part of this step yet.  The caller
//!   checks the walls and the other cars and stops the car when it is
//!   blocked.

use super::slope::{slope_gravity, CarSurfaceType};
use super::ModelPhysics;

/// One pixel of a sprite is a 64th of a tile
/// (`PixelsToFix16Table::PixelsToFix16Table_4F79F0`: `list[i] = Fix16(i) / 64`).
pub const PIXELS_TO_TILES: f32 = 1.0 / 64.0;

/// `kOneTenth` (`Fix16(0x666, 0)`): 0.0999756.
const ONE_TENTH: f32 = 0x666 as f32 / 16384.0;

/// `kFpPoint139` (`Fix16(0x8E5, 0)`): 0.1390381.
const POINT_139: f32 = 0x8E5 as f32 / 16384.0;

/// The values the engine derives from the model physics and the footprint
/// of a car (`CarInfo_2C`).
///
/// `CarInfo_2C::CalculateCarInfo_4542A0` computes them once per car model;
/// the physics of every car of that model then uses them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CarInfo {
    /// `mMomentOfInertia`: how hard the car is to turn around.
    pub moment_of_inertia: f32,
    /// `mFrontWheelOffset`: the front wheels, in tiles in front of the
    /// centre of the car.
    pub front_wheel_offset: f32,
    /// `mRearWheelOffset`: the rear wheels, in tiles behind the centre of
    /// the car.
    pub rear_wheel_offset: f32,
    /// `mCenterOfMassOffset`: the centre of mass, in tiles in the frame of
    /// the car (the x axis is the width, the y axis the length).
    pub center_of_mass_offset: (f32, f32),
    /// `mHalfThrust`: the thrust at half throttle.
    pub half_thrust: f32,
    /// `mFithThrust`: the thrust per throttle step.
    pub fith_thrust: f32,
    /// `mMaxThrustWithTurbo`: the thrust of a car with a turbo.
    pub max_thrust_with_turbo: f32,
    /// `mRearDriveBias`: the share of the drive that goes to the rear
    /// wheels (`1 - mFrontDriveBias`).
    pub rear_drive_bias: f32,
    /// `mSkidThreshhold1`: the skid threshold of the front wheels.
    pub skid_threshold1: f32,
    /// `mSkidThreshhold2`: the skid threshold of the rear wheels.
    pub skid_threshold2: f32,
}

impl CarInfo {
    /// `CarInfo_2C::CalculateCarInfo_4542A0`.
    ///
    /// The footprint of the car (its width and its height in pixels) and the
    /// positions of its wheels come from the `CARI` section of the style
    /// file, the rest comes from the `.gci` file of the city.
    pub fn calculate(
        model: &ModelPhysics,
        width_pixels: u8,
        height_pixels: u8,
        front_wheel_pixels: i8,
        rear_wheel_pixels: i8,
    ) -> CarInfo {
        let width = width_pixels as f32 * PIXELS_TO_TILES;
        let height = height_pixels as f32 * PIXELS_TO_TILES;
        let (moment_of_inertia, center_of_mass_height) =
            compute_mass_and_inertia(width, height, model.mass, model.front_mass_bias);
        let half_thrust = model.thrust / 2.0;
        let fith_thrust = model.thrust / 5.0;
        CarInfo {
            moment_of_inertia,
            front_wheel_offset: front_wheel_pixels as f32 * PIXELS_TO_TILES,
            rear_wheel_offset: rear_wheel_pixels as f32 * PIXELS_TO_TILES,
            center_of_mass_offset: (0.0, center_of_mass_height),
            half_thrust,
            fith_thrust,
            max_thrust_with_turbo: compute_thrust_with_turbo(half_thrust, fith_thrust, model.turbo),
            rear_drive_bias: 1.0 - model.front_drive_bias,
            skid_threshold1: model.sked_threshold * (1.0 - ONE_TENTH),
            skid_threshold2: model.sked_threshold * (1.0 + ONE_TENTH),
        }
    }
}

/// `ComputeCarMassAndInertia_454410`.
///
/// Returns the moment of inertia of the car and the place of its centre of
/// mass along its length.
fn compute_mass_and_inertia(
    width: f32,
    height: f32,
    mass: f32,
    front_mass_bias: f32,
) -> (f32, f32) {
    let inertia_base = ((height * height) * 0.25 + width * width) / 12.0;
    let height_x = height * 0.25;
    let front_mass = mass * front_mass_bias;
    let rear_mass = mass * (1.0 - front_mass_bias);
    let center_of_mass_height = (height_x * front_mass - height_x * rear_mass) / mass;
    let front_total =
        front_mass * inertia_base + front_mass * (center_of_mass_height - height_x).powi(2);
    let rear_total =
        rear_mass * inertia_base + rear_mass * (center_of_mass_height + height_x).powi(2);
    (front_total + rear_total, center_of_mass_height)
}

/// `ComputeThrustWithTurbo_5618F0`.
fn compute_thrust_with_turbo(half_thrust: f32, fith_thrust: f32, turbo: bool) -> f32 {
    let thrust = if turbo {
        1.5 * (fith_thrust * 5.0)
    } else {
        fith_thrust * 5.0
    };
    thrust + half_thrust
}

/// The direction of an angle: `(sin, cos)`, 0 = south, growing
/// counter-clockwise.
///
/// The same as `Ang16::PolarToCartesian_41FC20`.
pub fn direction(angle_degrees: f32) -> (f32, f32) {
    let radians = angle_degrees.to_radians();
    (radians.sin(), radians.cos())
}

/// Rotate a vector by an angle: `Fix16_Point::RotateByAngle`.
///
/// The rotation of the engine is counter-clockwise on the screen, like the
/// angles of the sprites.
pub fn rotate_vector(vector: (f32, f32), angle_degrees: f32) -> (f32, f32) {
    let radians = angle_degrees.to_radians();
    let (sin, cos) = (radians.sin(), radians.cos());
    let (x, y) = vector;
    (x * cos + y * sin, -x * sin + y * cos)
}

/// The angle of a vector, in degrees (`Fix16_Point::GetAngle`).
///
/// `Fix16::atan2_fixed_405320` measures the angle from the y axis, so the
/// angle of a vector is `atan2(x, y)`: 0 = south, 90 = east.
pub fn angle_of(vector: (f32, f32)) -> f32 {
    vector.0.atan2(vector.1).to_degrees().rem_euclid(360.0)
}

/// The difference between two angles, in degrees (-180..180).
///
/// The engine's `Ang16` subtraction normalises the difference to 0..1440,
/// so a difference of -30 degrees is 1410 there.
pub fn angle_delta(from: f32, to: f32) -> f32 {
    let mut delta = (to - from).rem_euclid(360.0);
    if delta > 180.0 {
        delta -= 360.0;
    }
    delta
}

/// The radius of the turn of a car, measured with its physics.
///
/// The car drives north and turns to the east with the wheels at full lock
/// and with the pedals of the traffic AI (the gas below 0.06 tiles per
/// tick); the radius is how far the car drove to the side while its
/// heading turned by 90 degrees.
///
/// The car drifts while it turns, so the turn is much wider than the circle
/// of the wheels of the car, and how wide it is depends on the model of the
/// car.  The traffic AI starts its turn as far ahead of the corner as the
/// radius of the turn of the car, so that the car ends up in the lane it
/// drives to (see `renderer/traffic/ai.rs`).
fn measure_turn_radius(physics: &CarPhysics) -> f32 {
    let mut car = physics.clone();
    // The car drives north and turns to the east.
    car.place(0.0, 0.0, 180.0);
    car.linvel = (0.0, -0.06);
    car.turn_direction = -1;
    let mut ticks = 0;
    while ticks < 240 && (car.theta - 180.0).abs() < 90.0 {
        // The pedals of the traffic AI: the gas below 0.06 tiles per tick
        // and nothing above.
        car.forward_gas = car.speed() < 0.06;
        car.coasting = false;
        car.foot_brake = false;
        car.step();
        ticks += 1;
    }
    let radius = car.y.abs();
    if radius < 0.1 {
        // The car did not turn at all: the circle of its wheels is the
        // best guess that is left.
        let wheelbase = (car.info.front_wheel_offset - car.info.rear_wheel_offset).abs();
        let ratio = car.model.turn_ratio;
        if ratio < 0.05 || wheelbase < 0.01 {
            return 3.0;
        }
        return (wheelbase / ratio.tan()).abs().clamp(0.5, 3.0);
    }
    radius.clamp(0.5, 3.0)
}

/// The trailer of a car: what it adds to the physics of the car.
///
/// `CarPhysics::CalculateMass` (reG2 `Source/CarPhysics.cpp:561`), `CarPhysics::
/// GetEffectiveMomentOfInertia` (`:575`) and `CarPhysics::
/// ComputeCombinedCenterOfMass` (`:539`) add the trailer to the cab that
/// pulls it: the mass and the moment of inertia of the pair are the sums of
/// the two, and the centre of mass of the pair is between the centre of
/// mass of the cab and the centre of mass of the trailer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TrailerLoad {
    /// The mass of the trailer (`Car::GetMass`, reG2 `Source/Car.cpp:2011`).
    pub mass: f32,
    /// The moment of inertia of the trailer (`Car::GetMomentOfInertia`, reG2
    /// `Source/Car.cpp:2143`).
    pub moment_of_inertia: f32,
    /// The centre of mass of the trailer, in tiles (in the world).
    pub center_of_mass: (f32, f32),
}

/// The simulation of one car (`CarPhysics`).
///
/// The velocities are in **tiles per logic tick** and the angular velocity
/// in **radians per logic tick**, like the engine: the step of the engine
/// is one logic tick (30 Hz).
#[derive(Debug, Clone, PartialEq)]
pub struct CarPhysics {
    /// `mCm1`: the position of the car, in tiles.
    pub x: f32,
    /// `mCm1`: the position of the car, in tiles.
    pub y: f32,
    /// `mCp3`: the height of the car, in tiles.
    pub z: f32,
    /// `mZVel`: the vertical velocity of the car, in tiles per logic tick.
    pub z_vel: f32,
    /// `mAirZVel`: the falling speed in the air; the slope correction on a
    /// slope, in tiles per logic tick.
    pub air_z_vel: f32,
    /// `mSurfaceType`: what the car stands on (`car_surface_type`).
    pub surface: CarSurfaceType,
    /// `mCurrentSlopeLength`: the number of steps of the slope (1, 2 or 8).
    pub slope_length: u8,
    /// `mCurrentSlopeLeftTiles`: which step of the slope this block is.
    pub slope_left_tiles: u8,
    /// `mCurrentTileZ`: the z level of the block under the car.
    pub current_tile_z: i32,
    /// `mTheta`: the heading of the car in degrees (0 = south, growing
    /// counter-clockwise).
    pub theta: f32,
    /// `mLinvel1`: the linear velocity, in tiles per logic tick.
    pub linvel: (f32, f32),
    /// `mAngVelRad`: the angular velocity, in radians per logic tick.
    pub ang_vel: f32,
    /// `mPointingAngRad`: the angle the wheels point at, in radians.
    pub pointing_angle: f32,
    /// `mGasPedal`: how far the accelerator is pressed (0..5).
    pub gas_pedal: f32,
    /// `mBrakePressure`: how far the brake is pressed (0..1).
    pub brake_pressure: f32,
    /// `mIsForwardGasOn`: the accelerator is pressed.
    pub forward_gas: bool,
    /// `mIsBackwardGasOn`: the car is in reverse.
    pub backward_gas: bool,
    /// `mIsFootBrakeOn`: the brake is pressed.
    pub foot_brake: bool,
    /// `mIsHandBrakeOn`: the handbrake is pulled.
    pub hand_brake: bool,
    /// `mIsCoasting`: the car coasts, without any force from the engine.
    pub coasting: bool,
    /// `mTurnDirection`: -1 = clockwise, 1 = anticlockwise, 0 = straight.
    pub turn_direction: i32,
    /// `mHandBrakeForce`: how long the handbrake has been pulled.
    pub hand_brake_force: u8,
    /// `mOilSpinTimer`: the ticks the car still spins on oil
    /// (`CarPhysics::SpinOutOnOil_559C30` sets it to 30).
    pub oil_spin_timer: u32,
    /// `mOilSpinDir`: 0 = no spin, 1 = clockwise, 2 = anticlockwise.
    pub oil_spin_dir: i32,
    /// `mFrontSkid`: how much the front wheels slip.
    pub front_skid: f32,
    /// `mRearSkid`: how much the rear wheels slip.
    pub rear_skid: f32,
    /// `mForceAccum`: the forces of the step, before the mass divides them.
    force_accum: (f32, f32),
    /// `mTorqueAccum`: the torque of the step.
    torque_accum: f32,
    /// `mLinearAccel`: the acceleration of the step.
    linear_accel: (f32, f32),
    /// `mAngularAccel`: the angular acceleration of the step.
    angular_accel: f32,
    /// The model physics of the car (`gCarInfo_48`).
    pub model: ModelPhysics,
    /// The derived values of the model (`gCarInfo_2C`).
    pub info: CarInfo,
    /// `ped_type::player_2`: the player drives this car.
    ///
    /// The steering of the player depends on the speed, the steering of the
    /// AI does not (`CarPhysics::UpdateSteeringAngle_562560`).
    pub player_driven: bool,
    /// `gDamageSpeedFactor`: a damaged car is slower.
    damage_speed_factor: f32,
    /// The radius of the turn of the car, in tiles.
    ///
    /// The value is measured with the physics of the car when it is built
    /// (see [`CarPhysics::turn_radius`]), because the turn of the physics
    /// is much wider than the circle of the wheels of the car and how wide
    /// it is depends on the model of the car.
    turn_radius: f32,
    /// The trailer of the car (`Car::mpTrailer`).
    ///
    /// `None` when the car drives alone.  A trailer changes the mass of the
    /// car, its moment of inertia, the place of its centre of mass and the
    /// way it turns (`CarPhysics::CalculateMass`,
    /// `CarPhysics::GetEffectiveMomentOfInertia`,
    /// `CarPhysics::ComputeCombinedCenterOfMass` and
    /// `CarPhysics::GetTrailerAwareTurnRatio`).
    pub trailer: Option<TrailerLoad>,
    /// `CarPhysics::mTimerSinceLastMove`: the ticks the car stands still.
    ///
    /// The engine frees the physics of a car without a driver that stands
    /// still for 20 ticks (`Car::ServicePhysics_442190`, reG2
    /// `Source/Car.cpp:5439`).
    pub timer_since_last_move: u8,
    /// `mDriveWheelsLockedQ`: how long the drive wheels are locked.
    ///
    /// The engine sets the counter to 2 when the driver pulls the handbrake
    /// while the car slides, and to the number of the spinning wheels when
    /// the wheels spin without grip (`CarPhysics::ApplyDriveForce_5615D0`).
    /// While the counter is above zero, the wheels of the driven axle lay
    /// skid marks (`CarPhysics::UpdateWheelSkidEffects_55DC00`).
    pub drive_wheels_locked: u8,
    /// `mLastSkidPos`: where every wheel of the car laid its last skid
    /// mark.
    ///
    /// The engine keeps the place of every wheel (`CarPhysics::
    /// SpawnSkidSegment_55D200`): the next mark of the wheel starts there.
    /// The slots are the rear left, the rear right, the front right and the
    /// front left wheel.
    pub last_skid_pos: [Option<(f32, f32)>; 4],
    /// `mBlockSpec`: the surface group of the block under the car.
    ///
    /// The engine reads the group of the tile of the block (`Map_0x370::
    /// GetBlockSpec_4E00A0`): the group 2 (grass and dirt) and the group 10
    /// (the wall of grass and dirt) give the brown skid marks, every other
    /// surface the grey ones (`CarPhysics::UpdateWheelSkidEffects_55DC00`).
    pub block_spec: u8,
    /// Does somebody drive the car?
    ///
    /// The engine drives the cars of the pool in the state 2 of its state
    /// machine and the cars that nobody drives in the state 1
    /// (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`, reG2
    /// `Source/CarPhysics.cpp:3723`).  Only the cars of the state 2 lock
    /// their drive wheels (`CarPhysics::ApplyDriveForce_5615D0`).
    pub has_driver: bool,
}

impl CarPhysics {
    /// A car that stands still, with the physics of its model.
    pub fn new(model: &ModelPhysics, info: CarInfo, player_driven: bool) -> Self {
        let mut physics = CarPhysics::without_turn_radius(model, info, player_driven, true);
        physics.turn_radius = measure_turn_radius(&physics);
        physics
    }

    /// The physics of a car that nobody drives.
    ///
    /// The engine simulates the cars of the level script that nobody drives:
    /// a car without a driver is in the state 1 of the state machine of the
    /// engine (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`, reG2
    /// `Source/CarPhysics.cpp:3743`), it rolls down a slope and a crash
    /// pushes it away.
    ///
    /// The radius of the turn is only needed by the traffic AI, so it is not
    /// measured for a car that nobody drives: the level has hundreds of
    /// parked cars and the measurement drives a car through a turn of 90
    /// degrees.
    pub fn new_without_driver(model: &ModelPhysics, info: CarInfo) -> Self {
        CarPhysics::without_turn_radius(model, info, false, false)
    }

    /// The physics of a car, without the measurement of the radius of its
    /// turn.
    fn without_turn_radius(
        model: &ModelPhysics,
        info: CarInfo,
        player_driven: bool,
        has_driver: bool,
    ) -> Self {
        CarPhysics {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            z_vel: 0.0,
            air_z_vel: 0.0,
            surface: CarSurfaceType::Flat,
            slope_length: 1,
            slope_left_tiles: 0,
            current_tile_z: 0,
            theta: 0.0,
            linvel: (0.0, 0.0),
            ang_vel: 0.0,
            pointing_angle: 0.0,
            gas_pedal: 0.0,
            brake_pressure: 0.0,
            forward_gas: false,
            backward_gas: false,
            foot_brake: false,
            hand_brake: false,
            coasting: false,
            turn_direction: 0,
            hand_brake_force: 0,
            oil_spin_timer: 0,
            oil_spin_dir: 0,
            front_skid: 0.0,
            rear_skid: 0.0,
            force_accum: (0.0, 0.0),
            torque_accum: 0.0,
            linear_accel: (0.0, 0.0),
            angular_accel: 0.0,
            model: model.clone(),
            info,
            player_driven,
            damage_speed_factor: 1.0,
            turn_radius: 0.0,
            trailer: None,
            timer_since_last_move: 0,
            drive_wheels_locked: 0,
            last_skid_pos: [None; 4],
            block_spec: 0,
            has_driver,
        }
    }

    /// Put the car at a position, with a heading (degrees).
    pub fn place(&mut self, x: f32, y: f32, theta: f32) {
        self.x = x;
        self.y = y;
        self.theta = theta.rem_euclid(360.0);
    }

    /// The speed of the car, in tiles per logic tick.
    pub fn speed(&self) -> f32 {
        (self.linvel.0 * self.linvel.0 + self.linvel.1 * self.linvel.1).sqrt()
    }

    /// `CarPhysics::UpdateLastMovementTimer_562FA0` (reG2
    /// `Source/CarPhysics.cpp:3687`).
    ///
    /// The timer counts the ticks the car stands still; it is reset when the
    /// car moves.  The engine frees the physics of a car without a driver
    /// that stands still for 20 ticks (`Car::ServicePhysics_442190`, reG2
    /// `Source/Car.cpp:5439`).
    pub fn update_last_movement_timer(&mut self) -> bool {
        // `CarPhysics::IsStationary_49EA60`: the car stands still when its
        // velocity and its turn are exactly zero.
        if self.linvel == (0.0, 0.0) && self.ang_vel == 0.0 {
            if self.timer_since_last_move < 255 {
                self.timer_since_last_move = self.timer_since_last_move.saturating_add(1);
            }
            self.timer_since_last_move >= 20
        } else {
            self.timer_since_last_move = 0;
            false
        }
    }

    /// `CarPhysics::IsVelocityAlignedWithHeading_40F840`: does the car
    /// drive along its own heading?
    ///
    /// The engine compares the angle of the velocity with the heading of the
    /// car: the car is aligned when the difference is less than 90 degrees
    /// in either direction.
    pub fn is_velocity_aligned_with_heading(&self) -> bool {
        let delta = angle_delta(self.theta, angle_of(self.linvel));
        delta.abs() <= 90.0
    }

    /// `Car::GetDamageFactorOnSpeed_439EE0`: a damaged car is slower.
    ///
    /// The damage of the car is the damage value of the engine (0 to
    /// 32000): at the damage of 16000 the car has lost half of its speed
    /// and at 32000 it cannot move at all.
    pub fn set_damage(&mut self, damage: u16) {
        self.damage_speed_factor = if damage >= 16000 {
            (32001.0 - damage as f32) / 16000.0
        } else {
            1.0
        };
    }

    /// `Car::GetMaxSpeed_439F30`: the top speed of the car, with the
    /// damage of the car.
    ///
    /// The engine's `EnforceGearSensitiveMaxSpeed_562D00` uses the speed of
    /// the model without the damage; the damage slows the car down where
    /// the engine asks for its top speed (the AI and the instruments).
    pub fn max_speed(&self) -> f32 {
        self.damage_speed_factor * self.model.max_speed
    }

    /// The radius of the turn of the car, in tiles.
    ///
    /// The wheels of the car turn by `mTurnRatio` radians
    /// (`CarPhysics::GetTrailerAwareTurnRatio_55A100`), so the car would
    /// drive on a circle whose radius is the wheelbase of the car divided
    /// by the tangent of the angle of the wheels.  The car drifts while it
    /// turns, so the turn of the physics is much wider than that circle,
    /// and how wide it is depends on the model of the car: the radius of
    /// the turn of the models of `nyc.gci` is between 0.6 and 2.9 tiles.
    ///
    /// The traffic AI needs the radius: it starts the turn as far ahead of
    /// the corner as the radius of the turn of the car, so that the car
    /// ends up in the lane it drives to (see `renderer/traffic/ai.rs`).
    ///
    /// The value is measured with the physics of the car when the car is
    /// built (see [`measure_turn_radius`]), because a formula is not close
    /// enough: the turn of a car with a big turn ratio is wider than the
    /// turn of a car with a small one, but not in the way the circle of
    /// the wheels says.
    pub fn turn_radius(&self) -> f32 {
        self.turn_radius
    }

    /// The radius of the turn of the car, measured with its physics.
    ///
    /// The car drifts while it turns, so the turn is wider than the circle
    /// of its wheels, and how wide it is depends on the model of the car:
    /// the radius of the turn of the models of `nyc.gci` is between 0.6 and
    /// 2.9 tiles.  The traffic AI starts its turn as far ahead of the
    /// corner as the radius of the turn of the car, so that the car ends up
    /// in the lane it drives to (see `renderer/traffic/ai.rs`).
    ///
    /// The measurement drives the car through a turn of 90 degrees at the
    /// speed of the traffic (0.06 tiles per tick) and returns how far the
    /// car drove to the side while it turned.
    pub fn measure_turn_radius(&self) -> f32 {
        measure_turn_radius(self)
    }

    /// `CarPhysics::HandleUserInputs_55A860`: the inputs of the driver.
    ///
    /// The brake of the car is the reverse gear while the car stands still
    /// and while it drives backwards, and the accelerator is the brake of a
    /// car that drives backwards.  This is the engine's behaviour, not a
    /// choice of the rebuild.
    pub fn handle_user_inputs(
        &mut self,
        forward_gas: bool,
        foot_brake: bool,
        left: bool,
        right: bool,
        hand_brake: bool,
    ) {
        if self.linvel == (0.0, 0.0) {
            // The car stands still: the brake is the reverse gear.
            self.forward_gas = forward_gas;
            self.backward_gas = foot_brake;
            self.foot_brake = false;
        } else if self.is_velocity_aligned_with_heading() {
            if self.backward_gas {
                // The car drives backwards and the driver presses the brake:
                // the car coasts.
                self.forward_gas = false;
                self.backward_gas = false;
                self.foot_brake = false;
            } else {
                self.forward_gas = forward_gas;
                self.foot_brake = foot_brake;
                self.backward_gas = false;
            }
        } else if self.forward_gas {
            // The car does not drive along its heading any more and the
            // driver presses the accelerator: the car coasts.
            self.forward_gas = false;
            self.backward_gas = false;
            self.foot_brake = false;
        } else {
            // The car drives backwards: the accelerator is the brake.
            self.foot_brake = forward_gas;
            self.backward_gas = foot_brake;
            self.forward_gas = false;
        }
        self.coasting = false;
        self.hand_brake = hand_brake;
        self.turn_direction = if right && !left {
            // `car_turn_direction::clockwise_m1`.
            -1
        } else if left {
            // `car_turn_direction::anticlockwise_1`.
            1
        } else {
            0
        };
    }

    /// One step of the simulation (`CarPhysics::
    /// ProcessCarPhysicsStateMachine_562FE0`, state 2).
    pub fn step(&mut self) {
        self.step_forces();
        self.apply_movement_step();
    }

    /// The forces of the step of the simulation, without the movement.
    ///
    /// The engine moves the car in `CarPhysics::
    /// ProcessCollisionAndClampVelocity_55F280`, after the forces are
    /// integrated, so that the response to a collision can use the rest of
    /// the tick.  These are the steps of the engine that come before the
    /// movement: `UpdateSteeringAngle_562560`,
    /// `ApplyInputsAndIntegratePhysics_562F30`,
    /// `StabilizeVelocityAtSpeed_562910` and
    /// `EnforceGearSensitiveMaxSpeed_562D00`.
    pub fn step_forces(&mut self) {
        self.update_steering_angle();
        self.apply_inputs_and_integrate_physics();
        self.stabilize_velocity_at_speed();
        self.enforce_gear_sensitive_max_speed();
    }

    /// The forces of the step of the simulation, without the movement, with
    /// the arrow-steer assist of the traffic.
    pub fn step_forces_with_arrow_steer_assist(
        &mut self,
        arrow_steer_ang_vel: impl FnOnce(&Self) -> f32,
    ) {
        self.step_forces();
        let correction = arrow_steer_ang_vel(self);
        if correction != 0.0 {
            self.ang_vel += correction;
        }
    }

    /// `CarPhysics::UpdateSteeringAngle_562560`.
    fn update_steering_angle(&mut self) {
        let turn_ratio = self.info_turn_ratio();
        if self.player_driven {
            // The steering of the player gets weaker with the speed.
            let mut speed_factor = 0.6 - self.speed();
            if speed_factor < 0.25 {
                speed_factor = 0.25;
            }
            self.pointing_angle = turn_ratio * self.turn_direction as f32 * (speed_factor / 0.48);
        } else {
            self.pointing_angle = turn_ratio * self.turn_direction as f32;
        }
    }

    /// `CarPhysics::GetTrailerAwareTurnRatio_55A100`: how far the wheels
    /// turn for a full turn of the steering wheel, in radians.
    ///
    /// A cab that pulls a trailer turns its wheels much further
    /// (`kFpTwoAndHalf`), because the trailer follows the cab.
    fn info_turn_ratio(&self) -> f32 {
        // `mTurnRatio` is an angle in the engine's `Fix16`, so it is a
        // number of radians.
        if self.trailer.is_some() {
            2.5 * self.model.turn_ratio
        } else {
            self.model.turn_ratio
        }
    }

    /// `CarPhysics::CalculateMass_559FF0`: the mass of the car with its
    /// trailer.
    fn mass(&self) -> f32 {
        self.model.mass + self.trailer.map_or(0.0, |trailer| trailer.mass)
    }

    /// `CarPhysics::GetEffectiveMomentOfInertia_55A050`: the moment of
    /// inertia of the car with its trailer.
    fn moment_of_inertia(&self) -> f32 {
        self.info.moment_of_inertia
            + self
                .trailer
                .map_or(0.0, |trailer| trailer.moment_of_inertia)
    }

    /// The centre of mass of the car in the world (`mCm1`).
    pub fn center_of_mass_world(&self) -> (f32, f32) {
        let offset = rotate_vector(self.center_of_mass_offset(), self.theta);
        (self.x + offset.0, self.y + offset.1)
    }

    /// `CarPhysics::ComputeCombinedCenterOfMass_559EC0`: the place of the
    /// centre of mass of the car, in the frame of the car.
    ///
    /// The centre of mass of a car with a trailer is between the centre of
    /// mass of the cab and the centre of mass of the trailer, so the pair
    /// turns around a point between them.
    fn center_of_mass_offset(&self) -> (f32, f32) {
        let Some(trailer) = self.trailer else {
            return self.info.center_of_mass_offset;
        };
        let total = self.model.mass + trailer.mass;
        if total <= 0.0 {
            return self.info.center_of_mass_offset;
        }
        // The centre of mass of the cab, in the world.
        let cab = add(
            rotate_vector(self.info.center_of_mass_offset, self.theta),
            (self.x, self.y),
        );
        // The share of the trailer in the mass of the pair.
        let share = trailer.mass / total;
        let combined = (
            cab.0 + (trailer.center_of_mass.0 - cab.0) * share,
            cab.1 + (trailer.center_of_mass.1 - cab.1) * share,
        );
        // The offset of the centre of mass of the pair in the frame of the
        // car.
        rotate_vector((combined.0 - self.x, combined.1 - self.y), -self.theta)
    }

    /// `CarPhysics::ApplyForcedSteering_559DD0`: while the car spins
    /// on oil, the driver holds the accelerator down and steers the
    /// fixed way of the spin.
    fn apply_forced_steering(&mut self) {
        if self.oil_spin_timer > 0 {
            self.oil_spin_timer -= 1;
            if self.oil_spin_timer == 0 {
                self.oil_spin_dir = 0;
            } else if self.has_driver {
                self.coasting = false;
                self.forward_gas = true;
                self.turn_direction = if self.oil_spin_dir == 1 { -1 } else { 1 };
            }
        }
    }

    /// `CarPhysics::ApplyInputsAndIntegratePhysics_562F30`.
    fn apply_inputs_and_integrate_physics(&mut self) {
        self.apply_forced_steering();
        self.apply_throttle_input();
        self.apply_brake_physics();
        self.front_skid = self.calculate_front_wheel_force();
        self.rear_skid = self.calculate_rear_wheel_force();
        self.handle_gravity_on_slope();
        self.update_linear_and_angular_accel();
        self.integrate_and_clamp_velocities();
    }

    /// `CarPhysics::EnforceTrailerControlLimits_559B50`: a cab with a bent
    /// hitch may not drive backwards and may not steer.
    ///
    /// The reverse gear becomes the foot brake and the steering is cancelled
    /// when the accelerator is not pressed.
    pub fn enforce_trailer_control_limits(&mut self, hitch_clamped: bool) {
        if !hitch_clamped {
            return;
        }
        if self.backward_gas {
            self.backward_gas = false;
            self.foot_brake = true;
        }
        if !self.forward_gas {
            self.turn_direction = 0;
        }
    }

    /// `CarPhysics::HandleGravityOnSlope_55AA00`: on a slope without
    /// braking, the car slides downhill.
    fn handle_gravity_on_slope(&mut self) {
        // `mCurrentSlopeLength != 1`, `mIsHandBrakeOn`, `mIsFootBrakeOn`
        // return early.
        if self.slope_length != 1 || self.hand_brake || self.foot_brake {
            return;
        }
        if let Some((force_x, force_y)) = slope_gravity(self.surface, self.slope_length) {
            // `ApplyForceScaledByMass`.
            let mass = self.mass();
            self.force_accum.0 += force_x * mass;
            self.force_accum.1 += force_y * mass;
        }
    }

    /// `CarPhysics::ApplyThrottleInput_562480`.
    fn apply_throttle_input(&mut self) {
        if self.forward_gas || self.backward_gas {
            self.gas_pedal += 0.25;
            if self.gas_pedal > 5.0 {
                self.gas_pedal = 5.0;
            }
        } else {
            self.gas_pedal -= 0.25;
            if self.gas_pedal < 0.0 {
                self.gas_pedal = 0.0;
            }
        }
    }

    /// `CarPhysics::ApplyBrakePhysics_5624F0`.
    fn apply_brake_physics(&mut self) {
        if !self.foot_brake {
            self.brake_pressure = 0.0;
        } else {
            self.brake_pressure += 0.25;
            if self.brake_pressure > 1.0 {
                self.brake_pressure = 1.0;
            }
        }
    }

    /// The force of the brakes, `sBrakeForce`.
    fn brake_force(&self) -> f32 {
        if !self.foot_brake {
            0.0
        } else {
            self.brake_pressure * self.model.brake_friction
        }
    }

    /// `CarPhysics::IsTurboActive_561940`.
    fn is_turbo_active(&self) -> bool {
        self.model.turbo && self.gas_pedal >= 3.0
    }

    /// `CarPhysics::ComputeUndamagedThrottleTorque_49E8E0`: the torque of
    /// the engine, without the damage of the car.
    ///
    /// The engine uses this torque in the state 2 of its state machine -
    /// the state a car with a driver is in - and the torque with the damage
    /// (`ComputeTorqueFromThrottle_561DD0`) only in the state 3.
    fn compute_undamaged_throttle_torque(&self) -> f32 {
        if self.is_turbo_active() {
            self.info.half_thrust + self.info.fith_thrust * self.gas_pedal * 2.0
        } else {
            self.info.half_thrust + self.info.fith_thrust * self.gas_pedal
        }
    }

    /// `CarPhysics::ComputeEngineTorque_561970`: the torque of the engine,
    /// with the gear of the car.
    ///
    /// The engine uses the torque without the damage of the car in the
    /// state 2 of its state machine - the state a car with a driver is in.
    /// The torque with the damage (`ComputeTorqueFromThrottle_561DD0`) is
    /// only used in the state 3, which the rebuild does not have yet.
    fn compute_engine_torque(&self) -> f32 {
        let velocity = self.speed();
        if self.backward_gas {
            if velocity == 0.0 && self.hand_brake {
                return 0.0;
            }
            -self.compute_undamaged_throttle_torque() * self.model.gear1_multiplier
        } else if self.forward_gas {
            if velocity == 0.0 && self.hand_brake {
                return 0.0;
            }
            if velocity > self.model.gear3_speed {
                self.compute_undamaged_throttle_torque() * self.model.gear3_multiplier
            } else if velocity > self.model.gear2_speed {
                self.compute_undamaged_throttle_torque() * self.model.gear2_multiplier
            } else {
                self.compute_undamaged_throttle_torque() * self.model.gear1_multiplier
            }
        } else {
            0.0
        }
    }

    /// `CarPhysics::CalculateFrontWheelForce_561E50`.
    fn calculate_front_wheel_force(&mut self) -> f32 {
        let front_torque = self.compute_engine_torque() * self.model.front_drive_bias;
        let grip_scale = if self.turn_direction != 0 {
            1.0 + self.model.turn_in
        } else {
            1.0
        };
        let wheel_point = (0.0, self.info.front_wheel_offset);
        let friction = (grip_scale, POINT_139 + self.brake_force() * 0.8);
        // The spin on oil turns the front wheels 30 degrees into the
        // spin (`CarPhysics::CalculateFrontWheelForce_561E50`).
        let oil_offset = match self.oil_spin_dir {
            1 => 30.0,
            2 => -30.0,
            _ => 0.0,
        };
        let angle = self.theta + self.pointing_angle.to_degrees() + oil_offset;
        self.apply_drive_force(wheel_point, angle, friction, front_torque)
    }

    /// `CarPhysics::CalculateRearWheelForce_5620D0`.
    fn calculate_rear_wheel_force(&mut self) -> f32 {
        let engine_torque = self.compute_engine_torque() * self.info.rear_drive_bias;
        let grip_scale = if self.turn_direction != 0 {
            1.0 - self.model.turn_in
        } else {
            1.0
        };
        let wheel_point = (0.0, self.info.rear_wheel_offset);
        let (force_x, force_y) = if self.hand_brake {
            if self.hand_brake_force != 0x80 {
                self.hand_brake_force += 1;
            }
            (
                grip_scale * self.model.handbrake_slide_value,
                POINT_139
                    + self.brake_force() * 0.2
                    + self.model.brake_friction * self.hand_brake_force as f32 / 128.0,
            )
        } else {
            self.hand_brake_force = 0;
            (grip_scale, POINT_139 + self.brake_force() * 0.2)
        };
        let friction = (
            force_x * self.model.rear_end_stability,
            force_y * self.model.rear_end_stability,
        );
        // The rear wheels point a little against the direction of the car,
        // and the more the car drives, the more they do.
        let slip = (0.6 - self.speed()) / (3.8 * 0.6);
        // The spin on oil turns the rear wheels 30 degrees against
        // the spin (`CarPhysics::CalculateRearWheelForce_5620D0`).
        let oil_offset = match self.oil_spin_dir {
            1 => -30.0,
            2 => 30.0,
            _ => 0.0,
        };
        let angle = self.theta - (self.pointing_angle * slip).to_degrees() + oil_offset;
        self.apply_drive_force(wheel_point, angle, friction, engine_torque)
    }

    /// `CarPhysics::ApplyDriveForce_5615D0`.
    fn apply_drive_force(
        &mut self,
        wheel_point: (f32, f32),
        angle: f32,
        friction: (f32, f32),
        slip_speed: f32,
    ) -> f32 {
        let local_velocity = rotate_vector(self.compute_point_velocity(wheel_point), -angle);
        let force = if self.coasting {
            (0.0, 0.0)
        } else {
            (
                local_velocity.0 * -friction.0,
                local_velocity.1 * -friction.1,
            )
        };
        let skid = force.0.abs();
        // `CarPhysics::ApplyDriveForce_5615D0`: the wheels of the car lock
        // when the driver pulls the handbrake while the car slides, and
        // when they spin without grip.
        self.update_drive_wheels_locked(local_velocity.1.abs(), slip_speed);
        let force = (force.0, force.1 + slip_speed);
        let force = rotate_vector(force, angle);
        self.apply_force_at_point(wheel_point, force);
        skid
    }

    /// `CarPhysics::ApplyDriveForce_5615D0`: the counter of the locked drive
    /// wheels (`mDriveWheelsLockedQ`).
    ///
    /// The counter is 2 when the driver pulls the handbrake while the car
    /// slides, and it counts the spinning wheels when the wheels spin
    /// without grip.  While the counter is above zero, the wheels of the
    /// driven axle lay skid marks (`CarPhysics::
    /// UpdateWheelSkidEffects_55DC00`).
    ///
    /// The engine only does this in the state 2 of its state machine: the
    /// car has a driver.  The tank of the engine (`Car::IsTank`) is not
    /// modelled.
    ///
    /// `forward_velocity` is the speed of the car in the frame of the car
    /// (`Abs(local_vel.y)` in the engine).
    fn update_drive_wheels_locked(&mut self, forward_velocity: f32, slip_speed: f32) {
        if !self.has_driver {
            return;
        }
        // `kFpPoint01_6FE15C`: 0.01, `kFpPoint05`: 0.05, `kFpPoint1`: 0.1.
        if forward_velocity > 0.01 || slip_speed.abs() < 0.05 {
            if self.hand_brake
                && ((self.drive_wheels_locked > 0 && forward_velocity > 0.0)
                    || forward_velocity >= 0.1)
                && self.drive_wheels_locked < 2
            {
                self.drive_wheels_locked = 2;
            }
        } else {
            // The wheels spin: `((Abs(slip_speed) / kFpPoint05) * 8).ToInt()`.
            self.drive_wheels_locked = ((slip_speed.abs() / 0.05) * 8.0) as u8;
        }
    }

    /// `CarPhysics::ComputePointVelocity_561380`: the velocity of a point of
    /// the car, in tiles per logic tick.
    fn compute_point_velocity(&self, point: (f32, f32)) -> (f32, f32) {
        let center_of_mass = self.center_of_mass_offset();
        let local = (point.0 - center_of_mass.0, point.1 - center_of_mass.1);
        let old = add(rotate_vector(local, self.theta), (self.x, self.y));
        let new = add(
            rotate_vector(local, self.theta + self.ang_vel.to_degrees()),
            (self.x + self.linvel.0, self.y + self.linvel.1),
        );
        (new.0 - old.0, new.1 - old.1)
    }

    /// `CarPhysics::ApplyForceAtPoint_55F930`: a force on a point of the
    /// car turns it as well.
    fn apply_force_at_point(&mut self, point: (f32, f32), force: (f32, f32)) {
        let point = add(rotate_vector(point, self.theta), (self.x, self.y));
        self.force_accum.0 += force.0;
        self.force_accum.1 += force.1;
        let cross_a = (point.1 - self.y) * force.0;
        let cross_b = (point.0 - self.x) * force.1;
        self.torque_accum += cross_b - cross_a;
    }

    /// `CarPhysics::UpdateLinearAndAngularAccel_560F20`.
    fn update_linear_and_angular_accel(&mut self) {
        let mass = self.mass();
        self.linear_accel = (self.force_accum.0 / mass, self.force_accum.1 / mass);
        self.angular_accel = -self.torque_accum / self.moment_of_inertia();
    }

    /// `CarPhysics::IntegrateAndClampVelocities_5610B0`.
    fn integrate_and_clamp_velocities(&mut self) {
        self.linvel.0 += self.linear_accel.0;
        self.linvel.1 += self.linear_accel.1;
        self.ang_vel += self.angular_accel;
        self.force_accum = (0.0, 0.0);
        self.torque_accum = 0.0;
        // The dead zone: a car that moves less than a 256th of a tile per
        // tick stands still.
        if self.linvel.0.abs() + self.linvel.1.abs() < 1.0 / 256.0 {
            self.linvel = (0.0, 0.0);
        }
        if self.ang_vel.abs() < 1.0 / 256.0 {
            self.ang_vel = 0.0;
        }
    }

    /// `CarPhysics::StabilizeVelocityAtSpeed_562910`: the car loses a little
    /// of its speed and of its turn every tick.
    fn stabilize_velocity_at_speed(&mut self) {
        if self.linvel.0.abs() <= 1.0 / 128.0 && self.linvel.1.abs() <= 1.0 / 128.0 {
            self.linvel.0 *= 0.9;
            self.linvel.1 *= 0.9;
        } else {
            let mut velocity = rotate_vector(self.linvel, -self.theta);
            velocity.0 *= 0.9;
            velocity.1 *= 0.97;
            self.linvel = rotate_vector(velocity, self.theta);
            self.ang_vel *= 0.88;
        }
    }

    /// `CarPhysics::EnforceGearSensitiveMaxSpeed_562D00`: the top speed of
    /// the car.
    ///
    /// A car that does not drive along its own heading is slower, because
    /// the drag of the sides of the car counts then.
    fn enforce_gear_sensitive_max_speed(&mut self) {
        let radius = if self.is_velocity_aligned_with_heading() {
            self.model.max_speed
        } else {
            self.model.gear2_speed
        };
        let speed = self.speed();
        if speed > radius {
            let scale = radius / speed;
            self.linvel.0 *= scale;
            self.linvel.1 *= scale;
        }
    }

    /// `CarPhysics::ApplyMovementStep_560F20`: the car moves.
    ///
    /// The engine moves the car in `CarPhysics::
    /// ProcessCollisionAndClampVelocity_55F280`, after the forces are
    /// integrated, so that the crash of the car can use the rest of the
    /// tick.  The caller moves the car here and lets the sweep of the
    /// movement (`renderer::car_sweep`) find the place where the car hits
    /// something.
    pub fn apply_movement_step(&mut self) {
        self.apply_movement_step_scaled(1.0);
    }

    /// `CarPhysics::ApplyMovementStep_560F20` with a time scale.
    ///
    /// The engine moves the car by a part of the step of the tick when it
    /// sweeps the movement for a collision
    /// (`CarPhysics::SweepTestMovementForCollision_55C3B0`): the time
    /// scale is the part of the step the car makes.  The movement of the
    /// car is linear - the velocity of the car and its rotation - so a
    /// part of the movement is the part of the distance and the part of
    /// the turn.
    pub fn apply_movement_step_scaled(&mut self, time_scale: f32) {
        self.theta = (self.theta + self.ang_vel.to_degrees() * time_scale).rem_euclid(360.0);
        self.x += self.linvel.0 * time_scale;
        self.y += self.linvel.1 * time_scale;
    }

    /// `CarPhysics::ComputeRelativePointVelocity_561130`: the velocity of a
    /// point of the car, in tiles per logic tick.
    ///
    /// The point is a point in the world.  The velocity of the point is the
    /// velocity of the car and the velocity of the turn of the car around
    /// its centre of mass.
    pub fn point_velocity(&self, point: (f32, f32)) -> (f32, f32) {
        // The point in the frame of the car, without the offset of the
        // centre of mass.
        let local = rotate_vector((point.0 - self.x, point.1 - self.y), -self.theta);
        let center_of_mass = self.center_of_mass_offset();
        let local = (local.0 - center_of_mass.0, local.1 - center_of_mass.1);
        // The place of the point after the turn of the car.
        let turned = rotate_vector(local, self.theta + self.ang_vel.to_degrees());
        // From the centre of mass in the world (`mCm1`): the engine adds
        // the centre of mass, not the centre of the sprite.  With the
        // centre of the sprite, a car that stands still would give every
        // point of it the velocity of its centre of mass offset turned
        // the other way, and two cars that touch at rest would push each
        // other with a crash that never happened.
        let com_world = rotate_vector(center_of_mass, self.theta);
        let moved = (
            turned.0 + self.x + com_world.0 + self.linvel.0,
            turned.1 + self.y + com_world.1 + self.linvel.1,
        );
        (moved.0 - point.0, moved.1 - point.1)
    }

    /// `CarPhysics::ApplyForceAndIntegrate_55F7A0`: the force of the crash
    /// on the point of the car that hit, integrated into the velocities.
    ///
    /// The point is a point in the world (`CarPhysics::ApplyForceAtPoint`
    /// with `bRotate == 0`): a force away from the centre of the car turns
    /// the car as well.
    pub fn apply_impulse_at(&mut self, point: (f32, f32), impulse: (f32, f32)) {
        self.force_accum.0 += impulse.0;
        self.force_accum.1 += impulse.1;
        let cross_a = (point.1 - self.y) * impulse.0;
        let cross_b = (point.0 - self.x) * impulse.1;
        self.torque_accum += cross_b - cross_a;
        self.update_linear_and_angular_accel();
        self.integrate_and_clamp_velocities();
    }

    /// `CarPhysics::ApplyForceScaledByMass_55F9A0` and
    /// `CarPhysics::ApplyAngularImpulse_55F970`: the nudge of the engine.
    ///
    /// The force is scaled with the mass of the car, so the change of the
    /// velocity of the car is the force itself; the angular impulse changes
    /// the turn of the car by the impulse.  The normal is the direction of
    /// the nudge (a unit vector).
    pub fn apply_nudge(&mut self, normal: (f32, f32), force: f32, turn: f32) {
        let mass = self.mass();
        self.force_accum.0 += normal.0 * force * mass;
        self.force_accum.1 += normal.1 * force * mass;
        // `mTorqueAccum -= (mMomentOfInertia * impulse)`: the angular
        // acceleration of the car is the impulse itself.
        self.torque_accum -= self.moment_of_inertia() * turn;
        self.update_linear_and_angular_accel();
        self.integrate_and_clamp_velocities();
    }
}

/// The sum of two points.
fn add(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 + b.0, a.1 + b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The handling of a car of the shipped `nyc.gci`: a strong car with a
    /// top speed of 0.4 tiles per tick.
    fn model() -> ModelPhysics {
        ModelPhysics {
            model: 0,
            turbo: false,
            value: 0,
            mass: 10.0,
            front_drive_bias: 0.0,
            front_mass_bias: 0.5,
            brake_friction: 0.5,
            turn_in: 0.1,
            turn_ratio: 0.5,
            rear_end_stability: 1.0,
            handbrake_slide_value: 0.5,
            thrust: 1.0,
            max_speed: 0.4,
            anti_strength: 1.0,
            sked_threshold: 1.0,
            gear1_multiplier: 1.0,
            gear2_multiplier: 0.8,
            gear3_multiplier: 0.6,
            gear2_speed: 0.2,
            gear3_speed: 0.3,
        }
    }

    fn physics() -> CarPhysics {
        let model = model();
        let info = CarInfo::calculate(&model, 64, 128, 32, -32);
        let mut physics = CarPhysics::new(&model, info, true);
        physics.place(10.0, 10.0, 0.0);
        physics
    }

    /// The radius of the turn of a car (`CarPhysics::turn_radius`).
    ///
    /// The traffic AI starts its turn as far ahead of the corner as the
    /// radius of the turn of the car, so that the car ends up in the lane
    /// it drives to (`renderer/traffic/ai.rs`).  The car drifts while it
    /// turns, so the turn is wider than the circle of its wheels.
    #[test]
    fn the_radius_of_the_turn_of_a_car() {
        // The handling of model 13 of `nyc.gci`.
        let m = ModelPhysics {
            model: 13,
            turbo: false,
            value: 0,
            mass: 15.950 * 1.0999756,
            front_drive_bias: 0.0,
            front_mass_bias: 0.5,
            brake_friction: 0.5,
            turn_in: 0.145,
            turn_ratio: 0.45,
            rear_end_stability: 1.0,
            handbrake_slide_value: 0.5,
            thrust: 0.140,
            max_speed: 0.240,
            anti_strength: 1.0,
            sked_threshold: 0.085,
            gear1_multiplier: 0.55,
            gear2_multiplier: 0.68,
            gear3_multiplier: 1.00,
            gear2_speed: 0.120,
            gear3_speed: 0.166,
        };
        let info = CarInfo::calculate(&m, 32, 64, 20, -14);
        let mut physics = CarPhysics::new(&m, info, false);
        physics.place(10.0, 10.0, 270.0);
        physics.linvel = (-0.06, 0.0);
        physics.turn_direction = 1;
        let mut ticks = 0;
        let start = physics.theta;
        while ticks < 200 && (physics.theta - start).abs() < 90.0 {
            // The pedals of the traffic AI: the gas below 0.06 tiles per
            // tick and nothing above.
            physics.forward_gas = physics.speed() < 0.06;
            physics.coasting = false;
            physics.step();
            ticks += 1;
        }
        // The chord of a turn of 90 degrees: the radius of the circle of
        // the turn is the chord divided by the square root of two.
        let chord = ((physics.x - 10.0).powi(2) + (physics.y - 10.0).powi(2)).sqrt();
        let radius = chord / std::f32::consts::SQRT_2;
        // The estimate of the AI has to be near the turn of the physics.
        assert!(
            (physics.turn_radius() - radius).abs() < 0.35,
            "the turn of the physics has a radius of {radius:.2}, the estimate is {:.2}",
            physics.turn_radius()
        );
    }

    #[test]
    fn the_derived_values_follow_the_engine() {
        let model = model();
        let info = CarInfo::calculate(&model, 64, 128, 32, -32);
        // The wheels are a half tile in front of and behind the centre.
        assert!((info.front_wheel_offset - 0.5).abs() < 1e-6);
        assert!((info.rear_wheel_offset + 0.5).abs() < 1e-6);
        // The thrust: half of it, a fifth of it and the turbo value.
        assert!((info.half_thrust - 0.5).abs() < 1e-6);
        assert!((info.fith_thrust - 0.2).abs() < 1e-6);
        // `ComputeThrustWithTurbo_5618F0`: without a turbo the thrust is
        // `thrust + thrust / 2`, with a turbo `1.5 * thrust + thrust / 2`.
        assert!((info.max_thrust_with_turbo - 1.5).abs() < 1e-6);
        // The drive goes to the rear wheels.
        assert!((info.rear_drive_bias - 1.0).abs() < 1e-6);
        // The skid thresholds are a tenth apart (`kOneTenth`).
        assert!((info.skid_threshold1 - 0.9000244).abs() < 1e-6);
        assert!((info.skid_threshold2 - 1.0999756).abs() < 1e-6);
        // The centre of mass is in the middle of the car.
        assert!((info.center_of_mass_offset.1 - 0.0).abs() < 1e-6);
        assert!(info.moment_of_inertia > 0.0);
    }

    #[test]
    fn a_car_with_a_turbo_has_more_thrust() {
        let mut model = model();
        model.turbo = true;
        let info = CarInfo::calculate(&model, 64, 128, 32, -32);
        assert!((info.max_thrust_with_turbo - 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_centre_of_mass_moves_with_the_front_mass() {
        let mut model = model();
        model.front_mass_bias = 0.75;
        let info = CarInfo::calculate(&model, 64, 128, 32, -32);
        // The centre of mass moves to the front of the car.
        assert!(info.center_of_mass_offset.1 > 0.0);
    }

    #[test]
    fn the_gas_pedal_grows_and_shrinks() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, false, false);
        physics.step();
        assert!(physics.gas_pedal > 0.0);
        let gas = physics.gas_pedal;
        physics.handle_user_inputs(false, false, false, false, false);
        physics.step();
        assert!(physics.gas_pedal < gas);
    }

    #[test]
    fn a_car_that_drives_forward_gets_faster() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, false, false);
        for _ in 0..20 {
            physics.step();
        }
        assert!(physics.speed() > 0.0, "the car drives away");
        // The car drives to the south: the heading is 0.
        assert!(physics.linvel.1 > 0.0, "the car drives south");
        assert!(physics.linvel.0.abs() < 1e-3, "the car drives straight");
    }

    #[test]
    fn the_brake_stops_the_car() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, false, false);
        for _ in 0..20 {
            physics.step();
        }
        let speed = physics.speed();
        assert!(speed > 0.0);
        // The car drives forward, so the brake is the brake.
        physics.handle_user_inputs(false, true, false, false, false);
        for _ in 0..20 {
            physics.step();
        }
        assert!(physics.speed() < speed, "the car slows down");
    }

    #[test]
    fn the_brake_is_the_reverse_gear_of_a_car_that_stands_still() {
        let mut physics = physics();
        physics.handle_user_inputs(false, true, false, false, false);
        assert!(physics.backward_gas, "the car is in reverse");
        assert!(!physics.foot_brake, "the brake is not the brake");
        for _ in 0..20 {
            physics.step();
        }
        assert!(physics.speed() > 0.0, "the car drives backwards");
        assert!(physics.linvel.1 < 0.0, "the car drives north");
    }

    #[test]
    fn the_car_turns_to_the_right() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, true, false);
        for _ in 0..10 {
            physics.step();
        }
        // The car drives to the south and turns to the west, so the angle
        // grows over 270 degrees (the angles grow counter-clockwise).
        assert!(
            physics.theta > 270.0,
            "the car turns west: {}",
            physics.theta
        );
    }

    #[test]
    fn the_car_turns_to_the_left() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, true, false, false);
        for _ in 0..10 {
            physics.step();
        }
        // The car drives to the south and turns to the east.
        assert!(
            physics.theta < 90.0,
            "the car turns east: {}",
            physics.theta
        );
    }

    #[test]
    fn the_car_does_not_go_faster_than_its_top_speed() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, false, false);
        for _ in 0..500 {
            physics.step();
        }
        assert!(
            physics.speed() <= physics.model.max_speed + 1e-3,
            "the car stays under its top speed: {} <= {}",
            physics.speed(),
            physics.model.max_speed
        );
    }

    #[test]
    fn the_handbrake_holds_the_car() {
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, false, false);
        for _ in 0..20 {
            physics.step();
        }
        assert!(physics.speed() > 0.0);
        physics.handle_user_inputs(false, false, false, false, true);
        for _ in 0..40 {
            physics.step();
        }
        assert!(physics.speed() < 0.1, "the car stands still");
    }

    #[test]
    fn the_angle_of_a_vector_follows_the_engine() {
        // The engine's angle: 0 = south, 90 = east, 180 = north.
        assert!((angle_of(direction(0.0)).abs() - 0.0).abs() < 1e-3);
        assert!((angle_of(direction(90.0)) - 90.0).abs() < 1e-3);
        assert!((angle_of(direction(180.0)) - 180.0).abs() < 1e-3);
        assert!((angle_of(direction(270.0)) - 270.0).abs() < 1e-3);
    }

    #[test]
    fn a_car_that_drives_sideways_is_slower() {
        // A car that drives along its heading may use its top speed, a car
        // that slides sideways is limited to the speed of the second gear
        // (`EnforceGearSensitiveMaxSpeed_562D00`).
        let mut physics = physics();
        physics.handle_user_inputs(true, false, false, false, false);
        for _ in 0..50 {
            physics.step();
        }
        let speed = physics.speed();
        assert!(speed > physics.model.gear2_speed);
        // Now the car slides to the north: the speed falls to the second
        // gear.
        physics.linvel = (0.0, -speed);
        assert!(!physics.is_velocity_aligned_with_heading());
        physics.enforce_gear_sensitive_max_speed();
        assert!(physics.speed() <= physics.model.gear2_speed + 1e-3);
        // A car that drives along its heading keeps its speed.
        physics.linvel = (0.0, speed);
        assert!(physics.is_velocity_aligned_with_heading());
        physics.enforce_gear_sensitive_max_speed();
        assert!((physics.speed() - speed).abs() < 1e-3);
    }

    /// The trailer of the cab: a container behind the cab.
    fn trailer_load() -> TrailerLoad {
        TrailerLoad {
            mass: 30.0,
            moment_of_inertia: 12.0,
            // The centre of mass of the container is 77/64 of a tile behind
            // the centre of the cab.
            center_of_mass: (10.0, 10.0 - 77.0 / 64.0),
        }
    }

    /// `CarPhysics::CalculateMass_559FF0`: the mass of the cab with its
    /// trailer is the sum of the two masses.
    #[test]
    fn the_mass_of_a_cab_with_a_trailer_is_the_sum_of_the_two_masses() {
        let mut physics = physics();
        let alone = physics.mass();
        physics.trailer = Some(trailer_load());
        assert!((physics.mass() - (alone + 30.0)).abs() < 1e-6);
    }

    /// `CarPhysics::GetEffectiveMomentOfInertia_55A050`: the moment of
    /// inertia of the cab with its trailer is the sum of the two.
    #[test]
    fn the_inertia_of_a_cab_with_a_trailer_is_the_sum_of_the_two_inertias() {
        let mut physics = physics();
        let alone = physics.moment_of_inertia();
        physics.trailer = Some(trailer_load());
        assert!((physics.moment_of_inertia() - (alone + 12.0)).abs() < 1e-6);
    }

    /// `CarPhysics::ComputeCombinedCenterOfMass_559EC0`: the centre of mass
    /// of the pair is between the centre of mass of the cab and the centre
    /// of mass of the trailer, weighted by the two masses.
    #[test]
    fn the_centre_of_mass_of_a_cab_with_a_trailer_is_between_the_two() {
        let mut physics = physics();
        let alone = physics.center_of_mass_offset();
        physics.trailer = Some(trailer_load());
        let combined = physics.center_of_mass_offset();
        // The centre of mass moves to the back of the cab.
        assert!(
            combined.1 < alone.1,
            "the centre of mass moves back: {} against {}",
            combined.1,
            alone.1
        );
        // It is between the centre of mass of the cab and the one of the
        // trailer: the cab weighs 10 and the trailer 30, so the centre of
        // mass is three quarters of the way to the trailer.
        let cab = physics.info.center_of_mass_offset;
        let trailer = (0.0, -77.0 / 64.0);
        let share = 30.0 / 40.0;
        assert!(
            (combined.1 - (cab.1 + (trailer.1 - cab.1) * share)).abs() < 1e-6,
            "the centre of mass is at {}",
            combined.1
        );
    }

    /// `CarPhysics::GetTrailerAwareTurnRatio_55A100`: the wheels of a cab
    /// that pulls a trailer turn much further.
    #[test]
    fn the_wheels_of_a_cab_with_a_trailer_turn_further() {
        let mut physics = physics();
        let alone = physics.info_turn_ratio();
        physics.trailer = Some(trailer_load());
        assert!(
            (physics.info_turn_ratio() - 2.5 * alone).abs() < 1e-6,
            "the wheels of the cab turn {} times further",
            physics.info_turn_ratio() / alone
        );
    }

    /// A cab with a trailer accelerates more slowly: the force of the
    /// engine is the same, but the mass of the pair is bigger.
    #[test]
    fn a_cab_with_a_trailer_accelerates_more_slowly() {
        let mut alone = physics();
        alone.handle_user_inputs(true, false, false, false, false);
        for _ in 0..20 {
            alone.step();
        }
        let mut with_trailer = physics();
        with_trailer.trailer = Some(trailer_load());
        with_trailer.handle_user_inputs(true, false, false, false, false);
        for _ in 0..20 {
            with_trailer.step();
        }
        assert!(
            with_trailer.speed() < alone.speed(),
            "the cab with the trailer is slower: {} against {}",
            with_trailer.speed(),
            alone.speed()
        );
    }

    /// `CarPhysics::EnforceTrailerControlLimits_559B50`: a cab with a bent
    /// hitch may not drive backwards and may not steer.
    #[test]
    fn a_cab_with_a_bent_hitch_may_not_drive_backwards_and_may_not_steer() {
        let mut bent = physics();
        // The reverse gear becomes the foot brake.
        bent.handle_user_inputs(false, true, false, false, false);
        assert!(bent.backward_gas);
        bent.enforce_trailer_control_limits(true);
        assert!(!bent.backward_gas, "the reverse gear is off");
        assert!(bent.foot_brake, "the brake holds the car");
        // The steering is cancelled when the accelerator is not pressed.
        bent.handle_user_inputs(false, false, true, false, false);
        assert_eq!(bent.turn_direction, 1);
        bent.enforce_trailer_control_limits(true);
        assert_eq!(bent.turn_direction, 0, "the car does not steer");
        // With the accelerator pressed the car may steer.
        bent.handle_user_inputs(true, false, true, false, false);
        bent.enforce_trailer_control_limits(true);
        assert_eq!(bent.turn_direction, 1, "the car steers");
        // A cab with a straight hitch may do all of it.
        let mut straight = physics();
        straight.handle_user_inputs(false, true, true, false, false);
        straight.enforce_trailer_control_limits(false);
        assert!(straight.backward_gas, "the reverse gear is on");
        assert_eq!(straight.turn_direction, 1, "the car steers");
    }

    /// A car cannot drive up the steepest slope (a one-step gradient
    /// slope) on engine power alone, but it can with the handbrake
    /// held while it moves.
    ///
    /// `CarPhysics::HandleGravityOnSlope_55AA00` pulls the car downhill
    /// with `kFpPoint04` on a slope of length 1 - unless a brake is on.
    /// The pull beats the thrust of a moving car at low speed, so the
    /// car stalls and slides back; with the handbrake held the pull is
    /// off (`mIsHandBrakeOn` returns early) and the thrust climbs.
    /// From a standstill the handbrake zeroes the engine torque
    /// (`ComputeEngineTorque_561970`), so the trick needs motion.
    #[test]
    fn the_handbrake_lets_a_moving_car_climb_a_steep_slope() {
        // The handling of model 13 of `nyc.gci`.
        let m = ModelPhysics {
            model: 13,
            turbo: false,
            value: 0,
            mass: 15.950 * 1.0999756,
            front_drive_bias: 0.0,
            front_mass_bias: 0.5,
            brake_friction: 0.5,
            turn_in: 0.145,
            turn_ratio: 0.45,
            rear_end_stability: 1.0,
            handbrake_slide_value: 0.5,
            thrust: 0.140,
            max_speed: 0.240,
            anti_strength: 1.0,
            sked_threshold: 0.085,
            gear1_multiplier: 0.55,
            gear2_multiplier: 0.68,
            gear3_multiplier: 1.00,
            gear2_speed: 0.120,
            gear3_speed: 0.166,
        };
        let climb = |hand_brake: bool| {
            let info = CarInfo::calculate(&m, 32, 64, 20, -14);
            let mut physics = CarPhysics::new(&m, info, true);
            physics.place(10.0, 10.0, 90.0); // east, up the slope
            physics.linvel = (0.05, 0.0); // moving slowly east
            physics.surface = CarSurfaceType::SlopeEast;
            physics.slope_length = 1;
            physics.handle_user_inputs(true, false, false, false, hand_brake);
            for _ in 0..60 {
                physics.step();
            }
            (physics.x, physics.linvel.0)
        };

        let (x_gas, vx_gas) = climb(false);
        assert!(
            vx_gas < 0.0 && x_gas < 10.0,
            "on engine power alone the car stalls and slides back down              the steep slope: x={x_gas} vx={vx_gas}"
        );
        let (x_hand, vx_hand) = climb(true);
        assert!(
            vx_hand > 0.05 && x_hand > 12.0,
            "with the handbrake held the moving car climbs the steep              slope: x={x_hand} vx={vx_hand}"
        );
    }

}
