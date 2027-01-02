//! The car of the player.
//!
//! The player drives a car of the level script: the physics of the car
//! (`CarPhysics`) runs on the logic tick of the game, the keys of the player
//! are the inputs of the driver (`Car::HandleUserInput_4418D0`) and the
//! camera follows the car (`Camera::UpdateFollowCarCamera_4364A0`).
//!
//! The engine's collision of the car with the map and with the other cars
//! is a sweep of the collision shape of the sprite
//! (`Sprite::CheckSpriteMovementRegion_5A2500`,
//! `SpriteGrid::CheckRectForCollisions_477F60`).  The rebuild checks the
//! collision shape of the car against the walls of the map
//! (`renderer::car_collision`) and against the other cars, and stops the
//! car when it is blocked.

use super::traffic::{DriverPed, TrafficState};
use super::*;
use crate::cars::doors::door_world_position;
use crate::cars::physics::{rotate_vector, TrailerLoad};
use crate::cars::player::{car_physics, CarInput};
use crate::cars::slope::{
    CarSurface, CarSurfaceType, ZQuery, FALL_SPEED_LIMIT, K_FP_ONE, K_MAX_Z, ONE_64TH,
};
use crate::cars::CarPhysics;
use crate::renderer::car_collision::{car_wall_face, Face};
use crate::renderer::car_response::{Crash, CRASH_DAMAGE_COOLDOWN_TICKS};
use crate::renderer::car_sweep::move_and_collide;
use crate::renderer::peds::{emergency_occupant, ped_ground};
use crate::sty::door_info;

/// `car_model_enum::MEDICAR`.
pub(in crate::renderer) use crate::cars::models::MEDICAR;

/// The distance up to which the sound of a door is heard (tiles).
///
/// `sound_obj::HandleCarDoorSounds_4182E0` (reG2
/// `Source/sound_obj.cpp:2885`): the loudness of the sound of a door falls
/// off with the distance to the player
/// (`VolCalc(50, Fix16(0x1E000, 0), ...)`, reG2
/// `Source/sound_obj.cpp:4001`), so the sound is gone at seven and a half
/// tiles.
const DOOR_SOUND_DISTANCE: f32 = 7.5;

/// Whether the door of a car has a large offset.
///
/// `sound_obj::HandleCarDoorSounds_4182E0` (reG2
/// `Source/sound_obj.cpp:2876`): a door whose offset is more than 64 pixels
/// to the side of the car has its own sound (the sliding door).  The trains
/// and the buses keep the sound of their doors.
fn large_door_offset(model: u16, door: Option<&door_info>) -> bool {
    let Some(door) = door else {
        return false;
    };
    if door.rx <= 64 && door.rx >= -64 {
        return false;
    }
    !matches!(
        model,
        crate::cars::models::TRAIN
            | crate::cars::models::TRAINCAB
            | crate::cars::models::TRAINFB
            | crate::cars::models::BOXCAR
            | crate::cars::models::BUS
    )
}

/// `Car::CanBeEnteredByPed_445280`, simplified; `Car::IsEnterable_445360` checks.
///
/// The emergency-driver check: a car whose driver reacts as an emergency
/// driver (`mThreatReaction == react_as_emergency_1`) cannot be entered
/// unless it is a medi-car; `IsMediCar`.  The door lock
/// (`Car::IsDoorLockedForPed`: `mDoorLock` `locked_1` /
/// `locked_permanently_4` / `lockout_thief_2` / `lockout_player_5`,
/// scripted `mDoorLock`, a thief check, `Car_Door_Lock::no_lock_0`) -
/// the rebuild has no `mDoorLock`, so no car is locked.  The caller
/// checks `Car::IsEnterable` (trailer, `mIsMaxDamage`, air, ...).
pub(in crate::renderer) fn can_be_entered_by_ped(car: &ParkedCarSprite) -> bool {
    // `Car::IsEnterable_445360` additions, checked before `mDoorLock`.
    // `mIsMaxDamage`: a car that is destroyed cannot be entered.
    if car.damage.is_destroyed() {
        return false;
    }
    // `Car::IsCarInAir_421930`: a car in the air cannot be entered.
    if car
        .physics
        .as_ref()
        .is_some_and(|physics| physics.surface == CarSurfaceType::Air)
    {
        return false;
    }
    if let Some(driver) = &car.driver {
        if !is_medi_car(car.model)
            && driver.threat_reaction == crate::renderer::traffic::REACT_AS_EMERGENCY_1
        {
            return false;
        }
    }
    true
}

/// `Car::IsMediCar`.
pub(in crate::renderer) fn is_medi_car(model: u16) -> bool {
    model == MEDICAR
}

/// What the car stands on (`car_surface_type`, `gmp_map_slope`).
fn slope_kind(direction: SlopeDirection) -> CarSurfaceType {
    match direction {
        SlopeDirection::North => CarSurfaceType::SlopeNorth,
        SlopeDirection::South => CarSurfaceType::SlopeSouth,
        SlopeDirection::West => CarSurfaceType::SlopeWest,
        SlopeDirection::East => CarSurfaceType::SlopeEast,
    }
}

/// `Map_0x370::IsZOnGround_4E4DB0`.  Simplified faithful checks; the
/// corner cases around it (`CheckCornerZCollisions`,
/// `IsTouchingSlopeBlock`) live in [`query_car_surface`].
fn is_z_on_ground(map: &GmpMap, x: f32, y: f32, z: f32) -> bool {
    let tile_x = x.floor() as i32;
    let tile_y = y.floor() as i32;
    if z.fract() == 0.0 {
        // `z == kFpOne` (a car at z=1 at the start of a map).
        if z == K_FP_ONE {
            return true;
        }
        // `Map_0x370::GetBlock(x, y, (z - kFpOne).ToInt())`, not air.
        return match map.block_at(tile_x, tile_y, (z - K_FP_ONE).floor() as i32) {
            Some(block) => block.block_type() != BlockType::Air,
            None => false,
        };
    }
    // `IS_GRADIENT_SLOPE` at `z.ToInt()`, lid at this place `== z`.
    let level = z.floor() as i32;
    if let Some(block) = map.block_at(tile_x, tile_y, level) {
        if block.block_type() != BlockType::Air && slope_gradient(block.slope_type).is_some() {
            let x_off = x - tile_x as f32;
            let y_off = y - tile_y as f32;
            if let Some(lid) = walkable_top(block, level, x_off, y_off) {
                if (lid - z).abs() < 1e-4 {
                    return true;
                }
            }
        }
    }
    false
}

/// `Map_0x370::GetBlockSurfaceType_49EBE0` + `IsZOnGround`, with the
/// corner rescue of `CarPhysics::ProcessGroundCollisionAndSurfaceType_1315`:
/// a centre that is not exactly on the ground is not in the air while a
/// corner of the car still touches the ground, or while the car was on
/// a slope and a corner is over a gradient-slope block
/// (`Sprite::IsTouchingSlopeBlock_5A21F0`).  Without the rescue a car
/// creeping on a slope flips to `Air` on the first tick its height is a
/// hair off the surface at the centre and falls through the slope to
/// the block under it.  The corner impulses of the engine for the
/// corners that are not on the ground are skipped, as before.
pub(in crate::renderer) fn query_car_surface(
    map: &GmpMap,
    x: f32,
    y: f32,
    z: f32,
    prev: &CarSurface,
    corners: &[(f32, f32); 4],
) -> CarSurface {
    let tile_x = x.floor() as i32;
    let tile_y = y.floor() as i32;
    let mut query_z = z;
    if query_z.fract() == 0.0 {
        query_z -= K_FP_ONE; // `mCp3 -= kFpOne` when `mCp3.GetFracValue()==0`
    }
    let level = query_z.floor() as i32; // `cp3_int`
    let mut read = CarSurface {
        kind: CarSurfaceType::NoBlock,
        gradient_size: 1,
        gradient_level: 0,
        tile_z: level,
    };
    if let Some(block) = map.block_at(tile_x, tile_y, level) {
        if block.block_type() != BlockType::Air {
            if let Some(slope) = slope_gradient(block.slope_type) {
                read.kind = slope_kind(slope.direction);
                let (size, gradient_level) =
                    crate::map::slope_size_level(block.slope_type).unwrap_or((1, 0));
                read.gradient_size = size;
                read.gradient_level = gradient_level;
            } else {
                read.kind = CarSurfaceType::Flat;
            }
        }
    }
    if is_z_on_ground(map, x, y, z) {
        if read.kind == CarSurfaceType::NoBlock {
            read.kind = CarSurfaceType::Flat;
        }
        return read;
    }
    // The centre is not on the ground: the corners may still hold the
    // car (`CheckCornerZCollisions`, `IsTouchingSlopeBlock`).
    let corners_on_ground = corners
        .iter()
        .any(|&(cx, cy)| is_z_on_ground(map, cx, cy, z));
    let prev_is_slope = matches!(
        prev.kind,
        CarSurfaceType::SlopeNorth
            | CarSurfaceType::SlopeSouth
            | CarSurfaceType::SlopeWest
            | CarSurfaceType::SlopeEast
    );
    let touching_slope = prev_is_slope
        && corners.iter().any(|&(cx, cy)| {
            let (tx, ty) = (cx.floor() as i32, cy.floor() as i32);
            let z_int = z.floor() as i32;
            [z_int, z_int - 1].iter().any(|&lvl| {
                map.block_at(tx, ty, lvl).is_some_and(|block| {
                    block.block_type() != BlockType::Air
                        && slope_gradient(block.slope_type).is_some()
                })
            })
        });
    if corners_on_ground || touching_slope {
        if read.kind != CarSurfaceType::NoBlock {
            return read;
        }
        return *prev;
    }
    CarSurface {
        kind: CarSurfaceType::Air,
        ..Default::default()
    }
}

/// `CarPhysics::ProcessGroundCollisionAndSurfaceType_1315`, simplified
/// (the `IsZOnGround` + `GetBlockSurfaceType` reads with the corner
/// rescue of [`query_car_surface`]; the corner pushes and the water
/// remap are skipped, and the `no_block` fallback keeps `mSurfaceType`).
///
/// The engine reads the surface group of the block under the car here as
/// well (`mBlockSpec`, `Map_0x370::GetBlockSpec_4E00A0`): the group tells
/// the skid marks of the car if they are brown or grey.
pub(in crate::renderer) fn process_ground_collision_and_surface_type(
    map: &GmpMap,
    sty_file: &crate::sty::StyFile,
    physics: &mut CarPhysics,
    half_w: f32,
    half_h: f32,
) {
    if physics.surface == CarSurfaceType::Air && physics.air_z_vel > -FALL_SPEED_LIMIT {
        // `mAirZVel -= kFP16One64th` while `mAirZVel > -kFP16Eighth`.
        physics.air_z_vel -= ONE_64TH;
    }
    let prev = CarSurface {
        kind: physics.surface,
        gradient_size: physics.slope_length,
        gradient_level: physics.slope_left_tiles,
        tile_z: physics.current_tile_z,
    };
    let corners = CarBox {
        x: physics.x,
        y: physics.y,
        angle: physics.theta,
        z: physics.z,
        half_w,
        half_h,
    }
    .world_corners();
    let query = query_car_surface(map, physics.x, physics.y, physics.z, &prev, &corners);
    if query.kind != CarSurfaceType::NoBlock {
        physics.surface = query.kind;
        physics.slope_length = query.gradient_size;
        physics.slope_left_tiles = query.gradient_level;
        physics.current_tile_z = query.tile_z;
    }
    physics.block_spec =
        super::skid::block_spec(map, sty_file, physics.x, physics.y, physics.z - 1.0);
}

/// `CarPhysics::UpdateZPhysics_55AD90`, called after [`CarPhysics::step`]
/// moved the car; the z update of one logic tick.  The map queries are
/// `FindGroundZForCoord`, `FindGroundZBelowCoord`, `GetGroundZBelowCoord`
/// at the place the car moved to.
/// The height of the roof of a car below this one, when the car lands on
/// it - or `None`.
///
/// A car that falls onto another car bounces off it
/// (`CarPhysics::HandleCarCollision_55FF20` falling branch, in
/// `renderer::car_sweep::dispatch`): the prisms of the cars touch when
/// their heights are a level apart.  When the bounce has decayed below
/// the thirty-second of the engine, the car rests on the roof: the roof
/// is its ground (`other.z + 1.0`, one level - the height of a car)
/// until it drives off the side.  A car that is still arriving fast
/// (`air_z_vel` below minus a thirty-second, above the roof) is not
/// caught: it falls into the prisms and bounces first.
pub(in crate::renderer) fn car_roof_z(
    cars: &[ParkedCarSprite],
    index: usize,
    physics: &CarPhysics,
    half_w: f32,
    half_h: f32,
) -> Option<f32> {
    let car = CarBox {
        x: physics.x,
        y: physics.y,
        angle: physics.theta,
        z: physics.z,
        half_w,
        half_h,
    };
    let mut roof: Option<f32> = None;
    for (i, other) in cars.iter().enumerate() {
        if i == index || other.on_crane_hook.is_some() {
            continue;
        }
        // The other car below this one.
        if other.z >= physics.z {
            continue;
        }
        let top = other.z + 1.0;
        // This car essentially at the roof: at it, or dipped into it by a
        // decayed bounce.
        if physics.z > top + ONE_64TH {
            continue;
        }
        // Still arriving fast from above: the bounce comes first.
        if physics.z > top && physics.air_z_vel <= -1.0 / 32.0 {
            continue;
        }
        let other_box = CarBox {
            x: other.x,
            y: other.y,
            angle: other.rotation,
            z: other.z,
            half_w: other.half_w,
            half_h: other.half_h,
        };
        if !boxes_overlap(&car, &other_box) {
            continue;
        }
        roof = Some(roof.map_or(top, |current: f32| current.max(top)));
    }
    roof
}

pub(in crate::renderer) fn update_z_after_move(
    map: &GmpMap,
    physics: &mut CarPhysics,
    half_w: f32,
    half_h: f32,
    roof_z: Option<f32>,
) {
    let x = physics.x;
    let y = physics.y;
    let ground_z = match map.ground_z(x, y) {
        Some(ground) if ground != 0.0 => ground,
        _ => K_FP_ONE, // `kFP16Zero` / no block → `kFpOne`
    };
    // The roof of a car below, when the car rests on it: its ground until
    // it drives off the side (`car_roof_z`).
    let ground_z = roof_z.map_or(ground_z, |roof| ground_z.max(roof));
    // `mCp3` clamped for the air query.  The engine asks
    // `FindGroundZBelowCoord(mCp1, mCp3)` in the air branch - with
    // `mCp3` itself, not one 64th less: a car a hair above a slope
    // surface still finds that surface as its ground below, instead of
    // the block under the slope, through which it would fall.
    let mut cp3_for_query = physics.z;
    if physics.surface == CarSurfaceType::Air && cp3_for_query > K_MAX_Z {
        cp3_for_query = K_MAX_Z;
    }
    let ground_z_below_current = map.ground_z_below(x, y, cp3_for_query);
    let ground_z_below_current = roof_z.map_or(ground_z_below_current, |roof| {
        ground_z_below_current.max(roof)
    });
    let find_ground_z_below = |arg: f32| map.ground_z_below(x, y, arg);
    let get_ground_z_below = |arg: f32| map.ground_z_below_or_zero(x, y, arg);
    let query = ZQuery {
        z: physics.z,
        moved: physics.linvel,
        ground_z,
        ground_z_below_current,
        air_z_vel: physics.air_z_vel,
        slope_length: physics.slope_length,
        slope_left_tiles: physics.slope_left_tiles,
        current_tile_z: physics.current_tile_z,
    };
    let update = crate::cars::slope::update_z_physics(
        physics.surface,
        query,
        &find_ground_z_below,
        &get_ground_z_below,
    );
    // The guard of the engine at the end of `UpdateZPhysics_55AD90`: a
    // height below the current one is taken only when the sprite of
    // the car fits at the new height (`CheckSpriteMovementRegion`);
    // when it would collide there, the height stays.  Without it a car
    // that slides down a slope a hair past the surface drops through
    // the slope block and falls to the ground under it.
    let old_z = physics.z;
    let mut new_z = update.z;
    if physics.surface != CarSurfaceType::Air && new_z < old_z {
        let car = CarBox {
            x,
            y,
            angle: physics.theta,
            z: new_z,
            half_w,
            half_h,
        };
        let on_ground = is_z_on_ground(map, x, y, new_z);
        if car_wall_face(map, &car, new_z, on_ground).is_some() {
            new_z = old_z;
        }
    }
    physics.z = new_z;
    physics.z_vel = new_z - old_z;
    physics.air_z_vel = update.air_z_vel;
}

/// The speed under which a car counts as stopped (`kFpPoint3`).
///
/// `CarPhysics::IsNearlyStopped_5636E0`: the player may only leave a car
/// that stands still (`Car::CanExitCar_43AF10`).
pub(in crate::renderer) const CAR_NEARLY_STOPPED: f32 = 3.0 / 16.0;

/// The speed under which a pedestrian may get into a car (`kFpPoint2`).
///
/// `Ped::FindUsableCarDoor_467090`: the door of a car can only be used
/// when the car drives slower than `kFpPoint2` (a fifth of a tile per
/// logic tick).
pub(in crate::renderer) const CAR_ENTER_SPEED: f32 = 0.2;

/// The physics of a car that nobody drives.
///
/// The engine gives every car a physics, also the cars of the level script
/// that nobody has touched yet: the physics of a car is allocated when the
/// car is hit (`Car::SetupOwnCarPhysicsAndSpriteBinding`, reG2
/// `Source/Car.cpp:3083`) or when somebody drives it
/// (`Car::InitCarAIControl_440590`).  A car without a driver is in the state
/// 1 of the state machine of the engine (`CarPhysics::
/// ProcessCarPhysicsStateMachine_562FE0`, reG2
/// `Source/CarPhysics.cpp:3743`): it has no gas and no steering, but it
/// keeps its speed, it rolls down a slope and a crash pushes it away.
///
/// The radius of the turn is only needed by the traffic AI, so it is not
/// measured for these cars.
pub(in crate::renderer) fn standing_physics(
    sty_file: &crate::sty::StyFile,
    model_physics: &crate::cars::CarInfoTable,
    model: u16,
    has_trailer: bool,
) -> Option<CarPhysics> {
    // The truck cab that pulls a trailer drives with the handling of the
    // other truck cab (`Car::GetCarModelForPhysics_43A850`).
    let model = crate::cars::trailer::physics_model(model, has_trailer);
    let handling = model_physics.physics_of(model as u8)?;
    let info = sty_file
        .car_info()?
        .into_iter()
        .find(|c| c.model == model as u8)?;
    let derived = crate::cars::CarInfo::calculate(
        handling,
        info.w,
        info.h,
        info.front_wheel_offset,
        info.rear_wheel_offset,
    );
    Some(crate::cars::CarPhysics::new_without_driver(
        handling, derived,
    ))
}

impl MapRenderer {
    /// The inputs of the driver of the car of the player.
    ///
    /// The gameplay reads the keys of the player every frame and stores them
    /// here; the physics of the car uses them on the logic tick.
    pub fn set_car_input(&mut self, input: CarInput) {
        self.car_input = input;
    }

    /// The physics of a car of a model, if the city has the handling data.
    ///
    /// The handling comes from the `.gci` file of the city
    /// (`ModelPhysics`), the footprint of the car from the `CARI` section
    /// of the style file (`CarInfo_2C::CalculateCarInfo_4542A0`).
    ///
    /// `has_trailer` tells whether the car pulls a trailer: the truck cab
    /// that pulls a trailer drives with the handling of the other truck cab
    /// (`Car::GetCarModelForPhysics_43A850`).
    pub(in crate::renderer) fn new_car_physics(
        &self,
        model: u16,
        player_driven: bool,
        has_trailer: bool,
    ) -> Option<CarPhysics> {
        let model = crate::cars::trailer::physics_model(model, has_trailer);
        let handling = self.model_physics.physics_of(model as u8)?;
        let info = self
            .sty_file
            .car_info()?
            .into_iter()
            .find(|c| c.model == model as u8)?;
        Some(car_physics(handling, &info, player_driven))
    }

    /// The physics of a car that nobody drives.
    ///
    /// The engine simulates the cars of the level script that nobody drives
    /// (`Car::ServicePhysics_442190` -> `CarPhysics::
    /// ProcessCarPhysicsStateMachine_562FE0`, reG2
    /// `Source/CarPhysics.cpp:3743`): a car without a driver is in the state
    /// 1 of that state machine.  It has no gas and no steering, but it keeps
    /// its speed, it rolls down a slope and a crash pushes it away.
    ///
    /// The radius of the turn is only needed by the traffic AI, so it is not
    /// measured for these cars.
    pub(in crate::renderer) fn new_standing_physics(
        &self,
        model: u16,
        has_trailer: bool,
    ) -> Option<CarPhysics> {
        standing_physics(&self.sty_file, &self.model_physics, model, has_trailer)
    }

    /// The trailer of a car: what it adds to the physics of the car.
    ///
    /// `CarPhysics::CalculateMass_559FF0` and
    /// `CarPhysics::GetEffectiveMomentOfInertia_55A050` add the trailer to
    /// the cab that pulls it, and `CarPhysics::ComputeCombinedCenterOfMass_
    /// 559EC0` puts the centre of mass of the pair between the centre of
    /// mass of the cab and the centre of mass of the trailer.
    ///
    /// `None` when the car drives alone.
    pub(in crate::renderer) fn trailer_load(&self, cab: usize) -> Option<TrailerLoad> {
        let link = self.parked_cars.get(cab)?.trailer_link?;
        let trailer = self.trailers.get(link)?.trailer;
        let trailer_car = self.parked_cars.get(trailer)?;
        let physics = self.new_standing_physics(trailer_car.model, false)?;
        // The centre of mass of the trailer, in the world: the place of the
        // trailer plus the offset of its centre of mass in its own frame.
        let offset = rotate_vector(physics.info.center_of_mass_offset, trailer_car.rotation);
        let center = (offset.0 + trailer_car.x, offset.1 + trailer_car.y);
        Some(TrailerLoad {
            mass: physics.model.mass,
            moment_of_inertia: physics.info.moment_of_inertia,
            center_of_mass: center,
        })
    }

    /// `Trailer::UpdateTrailerAlignment_407CE0`: the trailer follows the
    /// cab.
    ///
    /// The trailer is an ordinary car, but its place is not its own: the
    /// engine derives it from the place of the cab and of the hitch on every
    /// tick.  The trailer stands at the height of the cab.
    pub(in crate::renderer) fn update_trailer(&mut self, cab: usize, physics: &CarPhysics) {
        let Some(link) = self.parked_cars.get(cab).and_then(|c| c.trailer_link) else {
            return;
        };
        let Some(trailer_index) = self.trailers.get(link).map(|l| l.trailer) else {
            return;
        };
        let Some(trailer) = self.parked_cars.get(trailer_index) else {
            return;
        };
        // The rear wheels of the model of the trailer: the place the hitch
        // pulls (`Car::GetRearWheelOffset`, reG2 `Source/Car.cpp:2004`).
        let Some(rear) = self.rear_wheel_offset_of(trailer.model) else {
            return;
        };
        // `Car::GetMaxTurnRate_440510` (reG2 `Source/Car.cpp:4246`): the
        // trailer turns at 0.26 of the speed of the cab when the cab is low
        // (64 pixels or less) and at 0.13 when it is high.  The rate of the
        // engine is an angle in radians; the rebuild counts in degrees.
        let cab_model = self.parked_cars[cab].model;
        let low = self
            .sty_file
            .car_info()
            .into_iter()
            .flatten()
            .find(|c| c.model == cab_model as u8)
            .is_some_and(|c| c.h <= 64);
        let rate = if low { 0.26 } else { 0.13 } * physics.speed();
        let max_turn_rate = rate.to_degrees();
        let cab_pose = crate::cars::trailer::Pose::new(physics.x, physics.y, physics.theta);
        let trailer_pose = crate::cars::trailer::Pose::new(trailer.x, trailer.y, trailer.rotation);
        let motion = crate::cars::trailer::CabMotion {
            velocity: physics.linvel,
            speed: physics.speed(),
            max_turn_rate,
            // `CarPhysics::IsGasPedalPressedEnough_5626A0`: the gas pedal of
            // the cab has to be pressed enough.  The minimum pressure of the
            // engine is 0 for every car but the one of the second player
            // (`MinGasPedalPressure_5626C0`) and the rebuild has only one
            // player, so the condition of the engine holds for every car.
            gas_pressed: true,
        };
        let (aligned, clamped) =
            crate::cars::trailer::align_trailer(&cab_pose, &trailer_pose, rear, motion);
        let trailer = &mut self.parked_cars[trailer_index];
        trailer.x = aligned.x;
        trailer.y = aligned.y;
        // The trailer stands at the height of the cab.
        trailer.z = physics.z;
        trailer.rotation = aligned.rotation;
        if let Some(link) = self.trailers.get_mut(link) {
            link.hitch_clamped = clamped;
        }
    }

    /// The offset of the rear wheels of a car model, in tiles behind the
    /// centre of the car (`Car::GetRearWheelOffset`, reG2
    /// `Source/Car.cpp:2004`).
    ///
    /// The offset comes from the `CARI` section of the style file
    /// (`CarInfo_2C::mRearWheelOffset`).
    pub(in crate::renderer) fn rear_wheel_offset_of(&self, model: u16) -> Option<f32> {
        let info = self
            .sty_file
            .car_info()?
            .into_iter()
            .find(|c| c.model == model as u8)?;
        Some(info.rear_wheel_offset as f32 * crate::cars::physics::PIXELS_TO_TILES)
    }

    /// Whether a model can pull a trailer (`car_info::IsTruckCab`,
    /// reG2 `Source/gtx_0x106C.hpp`).
    pub(in crate::renderer) fn is_truck_cab(&self, model: u16) -> bool {
        self.sty_file
            .car_info()
            .into_iter()
            .flatten()
            .find(|c| c.model == model as u8)
            .is_some_and(|c| c.is_truck_cab())
    }

    /// Whether a model is a trailer (`car_info::IsTrailer`, reG2
    /// `Source/gtx_0x106C.hpp`).
    pub(in crate::renderer) fn is_trailer_model(&self, model: u16) -> bool {
        self.sty_file
            .car_info()
            .into_iter()
            .flatten()
            .find(|c| c.model == model as u8)
            .is_some_and(|c| c.is_trailer())
    }

    /// Whether a model is an emergency vehicle (`Car::IsEmergency_421670`,
    /// reG2 `Source/Car.hpp:831`).
    ///
    /// The emergency vehicles have no horn: the special key switches their
    /// emergency lights on and off, and the siren belongs to the lights.
    pub(in crate::renderer) fn is_emergency_model(&self, model: u16) -> bool {
        self.sty_file
            .car_info()
            .into_iter()
            .flatten()
            .find(|c| c.model == model as u8)
            .is_some_and(|c| c.is_emergency())
    }

    /// `Car::TryHitchTrailer_442810`: a truck cab picks up the trailer that
    /// stands near its hitch.
    ///
    /// The engine looks for the trailer whose picture touches the picture
    /// of the cab (`gTrailerHitchCandidates`) and compares the two hitches:
    /// a trailer that is nearer than `kHitchAttachDist` (3/64 of a tile) is
    /// hitched at once, a trailer that is nearer than `kHitchPullDist`
    /// (8/64 of a tile) is pulled towards the cab, and a trailer that is
    /// farther away is left alone.
    ///
    /// The rebuild looks for the trailer with the nearest hitch instead of
    /// the one whose picture touches the picture of the cab: the sprite
    /// grid of the engine has no counterpart here.
    ///
    /// Only the truck of the player looks for a trailer: the cars of the
    /// traffic of the rebuild do not pull trailers yet.
    pub(in crate::renderer) fn try_hitch_trailers(&mut self) {
        use crate::cars::trailer::{cab_hitch_point, trailer_hitch_point, Pose};
        let Some(cab_index) = self.player.as_ref().and_then(|player| player.car_index()) else {
            return;
        };
        {
            let Some(cab) = self.parked_cars.get(cab_index) else {
                return;
            };
            if cab.trailer_link.is_some() || !self.is_truck_cab(cab.model) {
                return;
            }
        }
        // The hitch of the cab: the physics of the cab is the truth when it
        // has one.
        let cab_pose = match &self.parked_cars[cab_index].physics {
            Some(physics) => Pose::new(physics.x, physics.y, physics.theta),
            None => {
                let cab = &self.parked_cars[cab_index];
                Pose::new(cab.x, cab.y, cab.rotation)
            }
        };
        let cab_hitch = cab_hitch_point(&cab_pose);
        let cab_z = self.parked_cars[cab_index].z;
        // The trailer whose hitch is the nearest one.
        let mut nearest: Option<(usize, (f32, f32), f32, f32)> = None;
        for (index, car) in self.parked_cars.iter().enumerate() {
            if car.trailer_link.is_some() || !self.is_trailer_model(car.model) {
                continue;
            }
            let pose = Pose::new(car.x, car.y, car.rotation);
            let hitch = trailer_hitch_point(&pose);
            let distance = Self::distance_between(cab_hitch, hitch);
            if nearest.is_none_or(|(_, _, _, best)| distance < best) {
                nearest = Some((index, hitch, car.z, distance));
            }
        }
        let Some((trailer_index, trailer_hitch, trailer_z, distance)) = nearest else {
            // There is no trailer at all: the cab may take one again later
            // (`car_flag::TrailerDetached`).
            self.parked_cars[cab_index].flags &= !crate::cars::damage::car_flag::TRAILER_DETACHED;
            return;
        };
        if distance >= crate::cars::trailer::HITCH_PULL_DIST
            || (cab_z - trailer_z).abs() >= crate::cars::trailer::HITCH_PULL_DIST
        {
            // The trailer is too far away: the cab may take it again later
            // (`car_flag::TrailerDetached`).
            self.parked_cars[cab_index].flags &= !crate::cars::damage::car_flag::TRAILER_DETACHED;
            return;
        }
        if self.parked_cars[cab_index].flags & crate::cars::damage::car_flag::TRAILER_DETACHED != 0
        {
            // The trailer was detached: the cab does not take it again until
            // it is farther away.
            return;
        }
        if distance < crate::cars::trailer::HITCH_ATTACH_DIST {
            // The trailer is hitched to the cab.
            self.attach_trailer(cab_index, trailer_index);
        } else {
            // The trailer is pulled towards the cab: the engine moves it
            // 1/64 of a tile towards the hitch of the cab
            // (`SetVelocityTowardTarget`).
            self.pull_trailer(trailer_index, cab_hitch, trailer_hitch);
        }
    }

    /// `Car::AttachTrailer_4427A0`: the trailer and the cab are kept
    /// together in a `Trailer` object.
    fn attach_trailer(&mut self, cab: usize, trailer: usize) {
        let link = self.trailers.len();
        self.trailers.push(TrailerLink {
            cab,
            trailer,
            hitch_clamped: false,
        });
        self.parked_cars[cab].trailer_link = Some(link);
        self.parked_cars[trailer].trailer_link = Some(link);
        // The physics of the cab changes with the trailer: the truck cab
        // that pulls a trailer drives with the handling of the other truck
        // cab (`Car::GetCarModelForPhysics_43A850`) and the pair is heavier
        // (`CarPhysics::CalculateMass_559FF0`).
        self.rebuild_physics(cab);
    }

    /// The trailer moves 1/64 of a tile towards the hitch of the cab.
    ///
    /// `Car::TryHitchTrailer_442810` sets the velocity of the trailer
    /// towards the hitch of the cab (`SetVelocityTowardTarget`): the
    /// trailer slides towards the cab until it is close enough to be
    /// hitched.
    fn pull_trailer(&mut self, trailer: usize, cab_hitch: (f32, f32), trailer_hitch: (f32, f32)) {
        let (dx, dy) = (cab_hitch.0 - trailer_hitch.0, cab_hitch.1 - trailer_hitch.1);
        let distance = (dx * dx + dy * dy).sqrt();
        if distance <= 0.0 {
            return;
        }
        // `kFpOne64th_677888`: the trailer moves a 64th of a tile.
        let step = 1.0 / 64.0;
        let car = &mut self.parked_cars[trailer];
        car.x += dx / distance * step;
        car.y += dy / distance * step;
    }

    /// The distance between two points, in tiles.
    fn distance_between(a: (f32, f32), b: (f32, f32)) -> f32 {
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }

    /// Build the physics of a car again, keeping its place and its speed.
    ///
    /// The physics of a car depends on its model and on the trailer it
    /// pulls, so it has to be built again when the trailer changes.
    fn rebuild_physics(&mut self, index: usize) {
        let Some(old) = self.parked_cars[index].physics.take() else {
            return;
        };
        let model = self.parked_cars[index].model;
        let has_trailer = self.parked_cars[index].trailer_link.is_some();
        let player_driven = old.player_driven;
        let Some(mut physics) = self.new_car_physics(model, player_driven, has_trailer) else {
            self.parked_cars[index].physics = Some(old);
            return;
        };
        physics.place(old.x, old.y, old.theta);
        physics.z = old.z;
        physics.linvel = old.linvel;
        physics.ang_vel = old.ang_vel;
        // The trailer adds its mass to the cab (`CarPhysics::CalculateMass_
        // 559FF0`).
        physics.trailer = self.trailer_load(index);
        self.parked_cars[index].physics = Some(physics);
    }

    /// The physics of a traffic car.
    ///
    /// The traffic drives with the physics of its model, but the player
    /// does not drive it: the steering of the AI does not get weaker with
    /// the speed (`CarPhysics::UpdateSteeringAngle_562560`).
    ///
    /// The game always has the handling of the car models (`.gci`) and
    /// their footprint (`CARI`); when one of them is missing the rebuild
    /// falls back to the handling of a standard car of the game
    /// (`nyc.gci`, model 13), so that the traffic still drives.
    pub(in crate::renderer) fn new_traffic_physics(
        &self,
        model: u16,
        half_w: f32,
        half_h: f32,
    ) -> CarPhysics {
        if let Some(physics) = self.new_car_physics(model, false, false) {
            return physics;
        }
        let handling = crate::cars::ModelPhysics {
            model: model as u8,
            mass: 14.5,
            front_drive_bias: 0.75,
            front_mass_bias: 0.5,
            brake_friction: 1.75,
            turn_in: 0.145,
            turn_ratio: 0.45,
            rear_end_stability: 1.25,
            handbrake_slide_value: 0.18,
            thrust: 0.14,
            max_speed: 0.24,
            anti_strength: 1.0,
            sked_threshold: 0.085,
            gear1_multiplier: 0.55,
            gear2_multiplier: 1.0,
            gear3_multiplier: 0.68,
            gear2_speed: 2.0,
            gear3_speed: 1.0,
            ..Default::default()
        };
        // The footprint of the car in pixels (`CARI`).
        let w = (half_w * 128.0).round().clamp(1.0, 255.0) as u8;
        let h = (half_h * 128.0).round().clamp(1.0, 255.0) as u8;
        let info = crate::cars::physics::CarInfo::calculate(&handling, w, h, 20, -14);
        CarPhysics::new(&handling, info, false)
    }

    /// The car rolls to a stop when nobody drives it.
    ///
    /// The engine keeps the physics of a car without a driver: the car
    /// still simulates in the state 1 of its state machine
    /// (`Car::ServicePhysics_442190` -> `CarPhysics::
    /// ProcessCarPhysicsStateMachine_562FE0`, reG2
    /// `Source/CarPhysics.cpp:3743`) and it rolls down a slope.  The
    /// rebuild keeps the physics as well, so the car coasts to a stop.
    pub(in crate::renderer) fn stop_car(&mut self, index: usize) {
        let Some(physics) = self
            .parked_cars
            .get_mut(index)
            .and_then(|car| car.physics.as_mut())
        else {
            return;
        };
        // Nobody drives the car any more: the pedals are free and the
        // steering of the player does not hold it any more
        // (`CarPhysics::UpdateSteeringAngle_562560`).
        physics.player_driven = false;
        // The car is in the state 1 of the state machine of the engine now,
        // so it does not lock its drive wheels any more
        // (`CarPhysics::ApplyDriveForce_5615D0`).
        physics.has_driver = false;
        physics.forward_gas = false;
        physics.backward_gas = false;
        physics.foot_brake = false;
        physics.hand_brake = false;
        physics.turn_direction = 0;
    }

    /// Take the car away from the driver that drives it.
    ///
    /// The engine gives the car to the player and the AI of the car is
    /// gone: `Car::AssignDriver` calls `Car::DeAllocateAI` when the new
    /// driver is the player (`Car.cpp:4345`), and the driver of the car
    /// becomes a robbed driver (`char.cpp:1051`).
    ///
    /// The car keeps its place, its heading and its speed: the physics of
    /// the traffic becomes the physics of the player, so the steering of the
    /// player gets weaker with the speed
    /// (`CarPhysics::UpdateSteeringAngle_562560`).
    ///
    /// Returns `true` when the car was driving and the player took it.
    /// `Handle_MAKE_CAR_DUMMY` (`ScriptThread.cpp:2211-2224`): the car
    /// gets a dummy driver (`SpawnDriverPed`) when it has none and its AI
    /// control is initialised (`InitCarAIControl`), so it drives off by
    /// itself.  The rebuild converts the parked car the way the traffic
    /// spawn builds one (dummy driver, traffic physics placed at the
    /// car's heading, engine started), but the car keeps its script kind:
    /// it is not a recycled-pool car, so the traffic cap and recycling do
    /// not treat it as one.
    pub(in crate::renderer) fn make_car_dummy(&mut self, index: usize) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        if car.driver.is_some() && car.traffic.is_some() {
            return;
        }
        let (model, x, y, z, rotation, half_w, half_h) = (
            car.model,
            car.x,
            car.y,
            car.z,
            car.rotation,
            car.half_w,
            car.half_h,
        );
        // The road direction nearest the car's heading (the engine's
        // road_direction values: up 180, down 0, right 90, left 270).
        let direction = [(180.0f32, 1u8), (0.0, 2), (90.0, 3), (270.0, 4)]
            .into_iter()
            .min_by_key(|&(angle, _)| {
                let diff = (rotation - angle).abs().rem_euclid(360.0);
                (diff.min(360.0 - diff) * 10.0) as i32
            })
            .map_or(2, |(_, dir)| dir);
        let max_speed = self.model_physics.max_speed(model as u8).unwrap_or(0.25);
        let (_, speed) = self.traffic_speed_of(max_speed);
        let mut physics = self.new_traffic_physics(model, half_w, half_h);
        physics.place(x, y, rotation);
        physics.z = z;
        let car = self.parked_cars.get_mut(index).expect("the car");
        if car.driver.is_none() {
            car.driver = Some(DriverPed::dummy_driver());
        }
        if car.traffic.is_none() {
            car.traffic = Some(TrafficState::new(direction, speed, 0.0));
            if car.physics.is_none() {
                car.physics = Some(physics);
            }
            car.engine_status = crate::cars::engine::EngineStatus::On;
        }
    }

    pub(in crate::renderer) fn hijack_car(&mut self, index: usize, map: &GmpMap) -> bool {
        let Some(car) = self.parked_cars.get(index) else {
            return false;
        };
        if car.traffic.is_none() {
            // A parked car has no driver: there is nothing to take away.
            return false;
        }
        // The pursuit task of a crew car, if it has one: its crew gets
        // out and hunts the thief on foot (`Police::SpawnCrewInCar` - the
        // crew were in the car).
        let pursuit = car.traffic.as_ref().and_then(|traffic| traffic.pursuit);
        // The driver gets out of the car and runs away from the thief
        // (`char.cpp:1051`: `PedManager::SpawnRunAwayGuy`).  The engine
        // pulls the driver out through a door of the car
        // (`Ped::PullDriverOutOfCarStateMachine_46B2F0`).  The driver of
        // the car of a gang is a member of the gang
        // (`Car::AddGangDriver_4304A0`); he steps out as one.
        let (x, y, z, angle, half_w, half_h, car_model, driver_gang) = (
            car.x,
            car.y,
            car.z,
            car.rotation,
            car.half_w,
            car.half_h,
            car.model,
            car.driver.as_ref().and_then(|driver| driver.gang.clone()),
        );
        // The door nearest to the player (the crew of a pursuit car
        // steps out on his side; an ordinary driver is pulled out the
        // same way).
        let door = match self.player.as_ref() {
            Some(player) => self.closest_usable_car_door(map, index, player.x, player.y),
            None => self.usable_car_door(map, index),
        }
        .and_then(|door| self.car_door_position(index, door));
        let (px, py) = match door {
            Some((door_x, door_y)) => (door_x, door_y),
            None => {
                let (sin, cos) = angle.to_radians().sin_cos();
                // Just outside of the car's collision box, like the ped
                // that gets out of the car.
                let distance = half_w.max(half_h) + PED_HALF_SIZE;
                (x - cos * distance, y + sin * distance)
            }
        };
        // The AI of the car is deallocated (`Car::DeAllocateAI`) and the
        // dummy driver is gone (`Car::ClearDriver`).
        let car = self.parked_cars.get_mut(index).expect("the car");
        car.traffic = None;
        car.driver = None;
        car.hijacked = true;
        // `Car::MarkProtoRecycled`: the car counts as a car of the player
        // now, not as a traffic car (`CarManager::mProtoRecycledCars`).
        car.kind = CarKind::ProtoRecycled;
        // The physics of the traffic is the physics of the player now.
        if let Some(physics) = car.physics.as_mut() {
            physics.player_driven = true;
            // The player drives the car: the car is in the state 2 of the
            // state machine of the engine, so it locks its drive wheels
            // when the handbrake is pulled (`CarPhysics::ApplyDriveForce_5615D0`).
            physics.has_driver = true;
        }
        match pursuit {
            // A crew car whose crew is still inside: the whole crew gets
            // out and hunts the thief on foot.  A crew that is already out
            // (`crew_out`, hunting the criminal) stays out.
            Some(task) if !task.crew_out => {
                // No car to return to: the car is the thief's now, so the
                // crew hunts on foot and despawns off screen like every
                // other ped when it loses him.
                self.spawn_crew_peds(
                    map,
                    None,
                    task.crew,
                    px,
                    py,
                    z,
                    (angle - 90.0).rem_euclid(360.0),
                );
            }
            Some(_) => {}
            None => {
                // The driver stands on the ground next to the car: the
                // pavement beside the road is lower than the road the car
                // drives on.
                let ground = ped_ground(map, px, py, z, true).unwrap_or(z);
                // The driver of an emergency vehicle is the crew of that
                // vehicle: a cop, a firefighter, a paramedic, a soldier or
                // an FBI agent (`emergency_occupant`).
                let occupant = emergency_occupant(car_model);
                // The stolen car of the driver (`char.cpp:1064`): every
                // driver but the police crew keeps it (`char.cpp:1074`
                // sets none on the police driver).
                let stolen_car = if occupant == Some(crate::renderer::peds::EmergencyOccupant::Cop)
                {
                    None
                } else {
                    Some(index)
                };
                self.spawn_robbed_driver(
                    px,
                    py,
                    ground,
                    (angle - 90.0).rem_euclid(360.0),
                    (x, y),
                    occupant,
                    stolen_car,
                    driver_gang,
                );
            }
        }
        // The theft is a reported crime (`PlayerScoreTracker::
        // AwardCarHijackedScore` reports `vehicles_hijacked_5`,
        // `PlayerScoreTracker.cpp:975`): the recent crime timer starts
        // (`CrimeReportQueue::ReportCrimeForPed`) and a police crew that
        // sees it turns on the thief at once
        // (`Police::TryAssignCarCrewToCriminal_5706E0`).
        self.set_recent_crime();
        self.alert_patrol_crews(x, y, z);
        true
    }

    /// The car the player sits in.
    pub(in crate::renderer) fn player_car(&self) -> Option<(usize, &ParkedCarSprite)> {
        let player = self.player.as_ref()?;
        if !player.in_car {
            return None;
        }
        let index = player.car_index?;
        let car = self.parked_cars.get(index)?;
        Some((index, car))
    }

    /// The doors of a car model (`CARI`).
    ///
    /// The `CARI` entry of a car model holds the offset of every door of
    /// the car in the frame of the car
    /// (`gtx_0x106C::get_car_door_data`).
    pub(in crate::renderer) fn car_model_doors(&self, model: u16) -> Option<Vec<door_info>> {
        let infos = self.sty_file.car_info()?;
        let info = infos.iter().find(|c| c.model == model as u8)?;
        Some(info.doors.clone())
    }

    /// The places of the doors of a car in the world.
    ///
    /// `Car::GetDoorWorldPosition_43b5a0`: the offset of a door is rotated
    /// with the heading of the car and the place of the car is added to it.
    pub(in crate::renderer) fn car_door_positions(&self, index: usize) -> Vec<(f32, f32)> {
        let Some(car) = self.parked_cars.get(index) else {
            return Vec::new();
        };
        let Some(doors) = self.car_model_doors(car.model) else {
            return Vec::new();
        };
        doors
            .iter()
            .enumerate()
            .map(|(door_index, door)| {
                door_world_position(car.x, car.y, car.rotation, door_index, door)
            })
            .collect()
    }

    /// The place of a door of a car in the world.
    pub(in crate::renderer) fn car_door_position(
        &self,
        index: usize,
        door_index: usize,
    ) -> Option<(f32, f32)> {
        self.car_door_positions(index).get(door_index).copied()
    }

    /// The taxi light of a car (`Car::UpdateTaxiLight_441B20`, reG2
    /// `Source/Car.cpp:5187`): the sign on the roof is lit while the
    /// engine runs and the taxi carries nobody, and dark with a
    /// passenger aboard or a stopped engine.  The engine writes the
    /// state into bit 15 of the damage mask
    /// (`CarDeltaBitsEnum::BottomLeftRoofLight_15`), where the delta of
    /// the style file draws the lit sign over the picture of the car.
    /// `is_taxi` is the `taxi_light` flag of the car info
    /// (`Car::HasTaxiLight`); `None` for a car that is no taxi.
    fn taxi_light_on(&self, index: usize, is_taxi: bool) -> Option<bool> {
        if !is_taxi {
            return None;
        }
        let car = self.parked_cars.get(index)?;
        let player_driving = self
            .player
            .as_ref()
            .is_some_and(|player| player.car_index() == Some(index));
        let occupied = self.peds.iter().any(|ped| ped.taxi_car == Some(index));
        Some((car.is_driven_ai_car() || player_driving) && !occupied)
    }

    /// One tick of the doors of a car (`Car::ServiceDoors_441B00`).
    ///
    /// The doors of the car write their animation frame into the delta mask
    /// of the car (`Car::mDamagedAreas`): the frame of an open door is a
    /// delta sprite of the style file that is drawn over the picture of the
    /// car (`Car_Door::AnimateOpening_439CD0`).  The taxi light writes its
    /// bit the same way (`Car::UpdateTaxiLight_441B20`).  The picture of
    /// the car is rebuilt when the mask changes.
    pub(in crate::renderer) fn service_car_doors(&mut self, index: usize, is_taxi: bool) {
        let taxi_light = self.taxi_light_on(index, is_taxi);
        let Some(car) = self.parked_cars.get_mut(index) else {
            return;
        };
        let mut mask = car.damage.areas;
        car.doors.service(&mut mask);
        match taxi_light {
            Some(true) => mask |= crate::cars::damage::area_bit::BOTTOM_LEFT_ROOF_LIGHT,
            Some(false) => mask &= !crate::cars::damage::area_bit::BOTTOM_LEFT_ROOF_LIGHT,
            None => {}
        }
        if mask == car.damage.areas {
            return;
        }
        car.damage.areas = mask;
        self.rebuild_damage_sprite(index);
    }

    /// The doors of every car of the world (`Car::ServiceDoorsLightsAndHorn_4426D0`).
    ///
    /// The engine services the doors of every car of the world on the logic
    /// tick, so a door that opens closes again on its own.
    pub(in crate::renderer) fn service_all_car_doors(&mut self) {
        // The taxi models of the style (`Car::HasTaxiLight`): read once
        // for the service of every car.
        let taxi_models: std::collections::HashSet<u8> = self
            .sty_file
            .car_info()
            .unwrap_or_default()
            .into_iter()
            .filter(|info| info.is_taxi())
            .map(|info| info.model)
            .collect();
        for index in 0..self.parked_cars.len() {
            let is_taxi = taxi_models.contains(&(self.parked_cars[index].model as u8));
            self.service_car_doors(index, is_taxi);
        }
        self.door_sounds_of_tick();
    }

    /// The sounds of the doors of the cars (`sound_obj::
    /// HandleCarDoorSounds_4182E0`).
    ///
    /// The engine plays the sound of a door when the door starts to open and
    /// when it starts to close.  A car makes at most one sound of the opening
    /// and one sound of the closing in a tick, and the sound of a car is only
    /// heard when the car stands near the player (seven and a half tiles).
    pub(in crate::renderer) fn door_sounds_of_tick(&mut self) {
        if self.player.is_none() {
            return;
        }
        let mut sounds = Vec::new();
        for index in 0..self.parked_cars.len() {
            let car = &self.parked_cars[index];
            // `VolCalc(50, Fix16(0x1E000, 0), ...)`: the loudness of the
            // sound of a door falls off with the distance to the player, and
            // the sound is gone at seven and a half tiles.
            let distance = self.distance_to(car.x, car.y);
            let model = car.model;
            // The door that starts to open and the door that starts to
            // close.
            let mut opening = None;
            let mut closing = None;
            for door in 0..crate::cars::doors::DOORS_PER_CAR {
                if opening.is_none() && car.doors.is_starting_to_open(door) {
                    opening = Some(door);
                }
                if closing.is_none() && car.doors.is_starting_to_close(door) {
                    closing = Some(door);
                }
            }
            let doors = self.car_model_doors(model).unwrap_or_default();
            for (door, is_opening) in [(opening, true), (closing, false)] {
                let Some(door) = door else {
                    continue;
                };
                let large = large_door_offset(model, doors.get(door));
                let sound = crate::cars::car_sounds::door_sound(model, is_opening, large);
                let Some(volume) =
                    crate::renderer::sound_volume(sound.volume, distance, DOOR_SOUND_DISTANCE)
                else {
                    // The door is too far away to be heard.
                    continue;
                };
                sounds.push(crate::cars::car_sounds::DoorSound {
                    entry: sound.entry,
                    // The loudness that the player hears.
                    volume,
                });
            }
        }
        self.door_sounds.extend(sounds);
    }

    /// The door of a car opens (`Car_Door::Open_439E60`).
    ///
    /// The engine opens the door of the ped that gets into a car
    /// (`Char::UpdateAnimState_546360`, the `Entering_Car_6` animation) and
    /// closes it again when the ped is inside the car.
    pub(in crate::renderer) fn open_car_door(&mut self, index: usize, door_index: usize) {
        if let Some(car) = self.parked_cars.get_mut(index) {
            car.doors.open(door_index);
        }
    }

    /// The door of a car closes (`Car_Door::Close_439EA0`).
    ///
    /// The engine closes the door of the car when the ped that got out of
    /// it stands on the ground again (`Char::UpdateAnimState_546360`, the
    /// last frame of the `Exiting_Car_7` animation).
    pub(in crate::renderer) fn close_car_door(&mut self, index: usize, door_index: usize) {
        if let Some(car) = self.parked_cars.get_mut(index) {
            car.doors.close(door_index);
        }
    }

    /// Can a pedestrian reach the door of a car?
    ///
    /// `Car::IsDoorAccessible_43AFE0`: the door has to be in the tile of
    /// the car or in a tile next to it
    /// (`PathFinder::TestMoveToAdjacentTile_5540E0`), no wall may stand
    /// between the car and its door, the map must not block the way
    /// (`Fix16_Rect::IsRectBlockedByMap_59DE80`) and no other car may stand
    /// in the way of the door (`SpriteGrid::CheckRectForCollisions_477F60`).
    pub(in crate::renderer) fn door_is_accessible(
        &self,
        map: &GmpMap,
        index: usize,
        door_index: usize,
    ) -> bool {
        let Some(car) = self.parked_cars.get(index) else {
            return false;
        };
        let Some((door_x, door_y)) = self.car_door_position(index, door_index) else {
            return false;
        };
        // The door has to be in the tile of the car or next to it.
        let dx = door_x.floor() as i32 - car.x.floor() as i32;
        let dy = door_y.floor() as i32 - car.y.floor() as i32;
        if dx.abs() > 1 || dy.abs() > 1 {
            return false;
        }
        // A wall between the car and its door blocks the way.
        if map.wall_blocks_move(car.x, car.y, door_x, door_y, car.z) {
            return false;
        }
        // Another car may not stand in the way of the door.
        for (i, other) in self.parked_cars.iter().enumerate() {
            if i == index {
                continue;
            }
            // A car a full level apart (the road under an elevated
            // railway) is not in the way of the door.
            if other.z >= car.z + 1.0 || car.z >= other.z + 1.0 {
                continue;
            }
            if (door_x - other.x).abs() < other.half_w + PED_HALF_SIZE
                && (door_y - other.y).abs() < other.half_h + PED_HALF_SIZE
            {
                return false;
            }
        }
        true
    }

    /// The door a pedestrian uses to get in or out of a car.
    ///
    /// `Ped::FindUsableCarDoor_467090`: the doors are tried from the first
    /// one on and the first door that a pedestrian can reach is used.
    pub(in crate::renderer) fn usable_car_door(&self, map: &GmpMap, index: usize) -> Option<usize> {
        let doors = self.car_door_positions(index);
        (0..doors.len()).find(|door_index| self.door_is_accessible(map, index, *door_index))
    }

    /// The free door of a car nearest to a place in the world.
    ///
    /// `Ped::FindUsableCarDoor_467090` looks for the door of the car the
    /// ped stands by: a ped boarding from the east side of a coach uses
    /// the east door, not the west one across the tracks.  The train's
    /// platform is the place a ped steps out onto when it leaves a train
    /// at a stop.
    pub(in crate::renderer) fn closest_usable_car_door(
        &self,
        map: &GmpMap,
        index: usize,
        target_x: f32,
        target_y: f32,
    ) -> Option<usize> {
        let doors = self.car_door_positions(index);
        (0..doors.len())
            .filter(|door_index| self.door_is_accessible(map, index, *door_index))
            .min_by(|&a, &b| {
                let da = (doors[a].0 - target_x).powi(2) + (doors[a].1 - target_y).powi(2);
                let db = (doors[b].0 - target_x).powi(2) + (doors[b].1 - target_y).powi(2);
                da.total_cmp(&db)
            })
    }

    /// Has the car a door at all?
    ///
    /// The wrecks of the game have no doors (`CARI`) and the engine refuses
    /// to open them.  A car whose model is not in the `CARI` section at all
    /// (a style file without car models) has no doors either, and the
    /// rebuild lets the player get in and out of it as before.
    pub(in crate::renderer) fn car_has_doors(&self, index: usize) -> bool {
        self.parked_cars
            .get(index)
            .is_some_and(|car| self.car_model_doors(car.model).is_some())
    }

    /// The place where a pedestrian steps out of a car.
    ///
    /// `Ped::ExitCarStateMachine_46C250`: the pedestrian steps out of the
    /// first door it can reach and stands on the ground there; when no door
    /// is free it appears in the middle of the car.  A car without doors
    /// (the model is not in the `CARI` section) is left alone: the
    /// pedestrian steps out next to it.
    pub(in crate::renderer) fn car_exit_position(
        &self,
        map: &GmpMap,
        index: usize,
        target: Option<(f32, f32)>,
    ) -> Option<(f32, f32, f32)> {
        let car = self.parked_cars.get(index)?;
        if !self.car_has_doors(index) {
            let (sin, cos) = car.rotation.to_radians().sin_cos();
            // Just outside of the car's collision box.
            let distance = car.half_w.max(car.half_h) + PED_HALF_SIZE;
            return Some((car.x - cos * distance, car.y + sin * distance, car.z));
        }
        // The door the ped steps out of: the one nearest to `target` (a
        // train's platform), or the first free door.
        let door = match target {
            Some((tx, ty)) => self.closest_usable_car_door(map, index, tx, ty),
            None => self.usable_car_door(map, index),
        };
        match door {
            Some(door) => self.exit_position_at_door(map, index, door),
            // No door is free: the pedestrian appears in the middle of the
            // car.
            None => Some((car.x, car.y, car.z)),
        }
    }

    /// The place a pedestrian steps out of a particular door of a car:
    /// the door's place, on the ground beside it.
    pub(in crate::renderer) fn exit_position_at_door(
        &self,
        map: &GmpMap,
        index: usize,
        door: usize,
    ) -> Option<(f32, f32, f32)> {
        let car = self.parked_cars.get(index)?;
        let (door_x, door_y) = self.car_door_position(index, door)?;
        // The pavement beside the road is lower than the road the car
        // stands on.
        let ground = ped_ground(map, door_x, door_y, car.z, true).unwrap_or(car.z);
        Some((door_x, door_y, ground))
    }

    /// The angle the camera looks at (`Camera::ComputeTargetFacingAngle`).
    ///
    /// The camera follows the car of the player or the player itself.  A
    /// car that drives backwards is seen from the other side, so the angle
    /// of the camera is the angle of the car plus 180 degrees
    /// (`Camera.cpp:227-275`).
    pub(in crate::renderer) fn camera_target_facing_angle(&self) -> f32 {
        if let Some((_, car)) = self.player_car() {
            // `CarPhysics::mIsBackwardGasOn`: the car is in reverse.
            let reverse = car
                .physics
                .as_ref()
                .is_some_and(|physics| physics.backward_gas);
            if reverse {
                return (car.rotation + 180.0).rem_euclid(360.0);
            }
            return car.rotation;
        }
        self.player
            .as_ref()
            .map(|player| player.angle)
            .unwrap_or(0.0)
    }

    /// Does the owner of the camera move?  (`Camera::ReturnOwnerVelocity`.)
    ///
    /// The engine looks at the speed of the car of the player or at the
    /// speed of the player (`Camera.cpp:278-295`).  The traffic spawner
    /// uses it to decide whether a car may appear in the direction the
    /// camera looks (`MakeTrafficForCurrCamera_5832C0`).
    pub(in crate::renderer) fn camera_owner_is_moving(&self) -> bool {
        if let Some((_, car)) = self.player_car() {
            // `Car::GetCarLinearSpeed`: the speed of the car.
            return car
                .physics
                .as_ref()
                .is_some_and(|physics| physics.speed() > 0.0);
        }
        // `Char::field_38_velocity`: the walking speed of the player.
        self.player
            .as_ref()
            .is_some_and(|player| player.speed > 0.0)
    }

    /// Drive the car of the player (`Player::DoCarControlInputs_566C30`).
    ///
    /// The step of the physics is one logic tick, like the step of the
    /// engine (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`).
    pub(in crate::renderer) fn drive_player_car(&mut self, map: &GmpMap) {
        // A player in a coach of a train rides as a passenger
        // (`enter_train_37`): the train drives, not the player - a train
        // cannot be hijacked.  The player travels with the carriage
        // (`MapRenderer::service_trains` keeps him in it), and the camera
        // follows the carriage by the rule of the engine's train cars
        // (`Camera::ApplyCarVelocityCameraOffset_436200`: a fixed height
        // of eight over the carriage, no lead in front of it): while the
        // player sits in a car the game ticks the world without the ped
        // update, so this is the only place the camera is moved.
        if self
            .player_car()
            .is_some_and(|(index, _)| self.transport.is_train_car(index))
        {
            self.engine_sound = None;
            self.horn_sound = None;
            self.siren_sound = None;
            self.skid_sound = None;
            self.truck_cornering_sound = None;
            self.tank_tracks_sound = None;
            self.damage_sound = None;
            self.alarm_sound = None;
            let index = self.player_car().map(|(index, _)| index).unwrap_or(0);
            if let Some(car) = self.parked_cars.get(index) {
                self.camera.follow_train_car(car.x, car.y, car.z);
            }
            return;
        }
        // The arrested player rides the police car of the arrest
        // (`objectives_enum::call_police_car_54`) as a passenger: the
        // traffic AI of the car drives it (`move_traffic`), not the
        // player, and the camera follows the player the pickup service
        // keeps at the car (`service_police_pickup`).
        if self
            .player_car()
            .is_some_and(|(index, _)| self.police_pickup_car == Some(index))
        {
            self.engine_sound = None;
            self.horn_sound = None;
            self.siren_sound = None;
            self.skid_sound = None;
            self.truck_cornering_sound = None;
            self.tank_tracks_sound = None;
            self.damage_sound = None;
            self.alarm_sound = None;
            return;
        }
        let Some((index, _)) = self.player_car() else {
            // The player does not drive a car: the engine of a car makes no
            // sound then, and the horn of a car is silent.
            self.engine_sound = None;
            self.horn_sound = None;
            self.siren_sound = None;
            self.skid_sound = None;
            self.truck_cornering_sound = None;
            self.tank_tracks_sound = None;
            self.damage_sound = None;
            self.alarm_sound = None;
            return;
        };
        // The car gets its physics when the player gets into it.
        if self.parked_cars[index].physics.is_none() {
            let model = self.parked_cars[index].model;
            let (x, y, z, rotation) = {
                let car = &self.parked_cars[index];
                (car.x, car.y, car.z, car.rotation)
            };
            // The truck cab that pulls a trailer drives with the handling of
            // the other truck cab (`Car::GetCarModelForPhysics_43A850`).
            let has_trailer = self.parked_cars[index].trailer_link.is_some();
            let mut physics = self.new_car_physics(model, true, has_trailer);
            if let Some(physics) = physics.as_mut() {
                // The car starts where it stands.
                physics.place(x, y, rotation);
                physics.z = z;
            }
            self.parked_cars[index].physics = physics;
        }
        let Some(mut physics) = self.parked_cars[index].physics.take() else {
            return;
        };
        // The crash damage cooldown of the car counts down with the tick
        // (`CRASH_DAMAGE_COOLDOWN_TICKS`).
        self.parked_cars[index].crash_cooldown =
            self.parked_cars[index].crash_cooldown.saturating_sub(1);
        // The player drives the car: the steering of the player gets weaker
        // with the speed (`CarPhysics::UpdateSteeringAngle_562560`).  A car
        // that the player took from its driver keeps the physics of the
        // traffic, so the flag is set here as well.
        physics.player_driven = true;
        // The player drives the car: the car is in the state 2 of the state
        // machine of the engine, so it locks its drive wheels when the
        // handbrake is pulled (`CarPhysics::ApplyDriveForce_5615D0`).
        physics.has_driver = true;
        // A cab that pulls a trailer is heavier and turns differently
        // (`CarPhysics::CalculateMass_559FF0`,
        // `CarPhysics::GetTrailerAwareTurnRatio_55A100`).
        physics.trailer = self.trailer_load(index);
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

        // What the car stands on (`ProcessGroundCollisionAndSurfaceType`).
        process_ground_collision_and_surface_type(
            map,
            &self.sty_file,
            &mut physics,
            half_w,
            half_h,
        );

        // The inputs of the driver, then the step of the simulation.
        let input = self.car_input;
        physics.handle_user_inputs(
            input.forward_gas,
            input.foot_brake,
            input.left,
            input.right,
            input.hand_brake,
        );
        // A cab with a bent hitch may not drive backwards and may not steer
        // (`CarPhysics::EnforceTrailerControlLimits_559B50`).
        let hitch_clamped = self
            .parked_cars
            .get(index)
            .and_then(|car| car.trailer_link)
            .and_then(|link| self.trailers.get(link))
            .map(|link| link.hitch_clamped)
            .unwrap_or(false);
        physics.enforce_trailer_control_limits(hitch_clamped);
        // The player drives freely: no arrow-steer assist
        // (`CarPhysics::ApplyArrowSteerAssist_5626F0` is for traffic cars
        // whose `mBf24::bArrowSteerAssist` is set; the car of the player
        // keeps full control - `mPointingAngRad`, roads and markers do not
        // hold it).  The traffic (`renderer::traffic::drive`) uses
        // `CarPhysics::step`; `arrow_steer_ang_vel` is retained for
        // traffic-car arrow-steer, not applied to a car the player drives.
        //
        // The engine moves the car after the forces are integrated, in
        // `CarPhysics::ProcessCollisionAndClampVelocity_55F280`, so that
        // the crash of the car can use the rest of the tick.
        physics.step_forces();
        physics.apply_movement_step();

        // The collision with the map and with the other cars.
        //
        // The engine moves the car and updates its height before it
        // tests the collision (`CarPhysics::ApplyMovementStep_2895` ->
        // `UpdateZPhysics_55AD90` -> `SweepTestMovementForCollision_55C3B0`),
        // so the walls are the walls of the level the car is in **after**
        // the move.  The engine sweeps the movement: it moves the car in
        // small steps and tests every step, so a car that drives fast
        // does not drive through a thin obstacle.
        let roof_z = car_roof_z(&self.parked_cars, index, &physics, half_w, half_h);
        update_z_after_move(map, &mut physics, half_w, half_h, roof_z);
        let mut crashes = Vec::new();
        move_and_collide(
            &mut self.parked_cars,
            &self.sty_file,
            &self.model_physics,
            map,
            index,
            &mut physics,
            old,
            &mut crashes,
        );
        for crash in &crashes {
            // The impulse of the crash, with the velocity the car had
            // before it stopped (`CarPhysics::HandleWorldCollision_55FD00`,
            // `CarPhysics::HandleCarCollision_55FF20`).
            let impulse = crash.intensity();
            // The place of the car that the crash hit.
            let area = crash_damage_area(&physics, crash);
            // The crash does damage: the impulse times 200
            // (`Car::ApplyImpactDamage_43D5D0`), throttled by the crash
            // damage cooldown while the cars stay in contact
            // (`CRASH_DAMAGE_COOLDOWN_TICKS`).  A landing on the other car
            // adds its damage (`Crash::landing_impulse`).
            let damage_impulse = impulse + crash.landing_impulse;
            if self.parked_cars[index].crash_cooldown == 0 {
                self.impact_damage_car(index, damage_impulse, area);
                self.parked_cars[index].crash_cooldown = CRASH_DAMAGE_COOLDOWN_TICKS;
            }
            // The other car of the crash takes the same damage
            // (`CarPhysics::HandleCarCollision_55FF20`: the engine gives the
            // damage of the crash to both cars), under its own cooldown.
            // A crush damages every place of the other car as well.
            if let Blocked::Car(other) = crash.blocked {
                if self
                    .parked_cars
                    .get(other)
                    .is_some_and(|car| car.crash_cooldown == 0)
                {
                    self.impact_damage_car(other, damage_impulse, None);
                    self.parked_cars[other].crash_cooldown = CRASH_DAMAGE_COOLDOWN_TICKS;
                    if crash.crush {
                        self.crush_car(other);
                    }
                }
            }
            // The sound of the crash (`sound_obj::
            // SelectCarCarCollisionSound_412D40` and `sound_obj::
            // SelectCarWallCollisionSound_413090`): the sound of the crash
            // of two cars and the sound of the crash of a car into a wall
            // are the three sounds of the collisions of the cars.
            let sound = match crash.blocked {
                Blocked::Car(_) => crate::cars::car_sounds::car_crash_sound(damage_impulse),
                Blocked::Wall(_) => crate::cars::car_sounds::wall_crash_sound(impulse),
            };
            if let Some(sound) = sound {
                self.crash_sounds
                    .push((crash.point.0, crash.point.1, sound));
            }
            // The car may have exploded: it is gone then and the player is
            // out of it (`Car::HandleCarExplosion_43D840`).
            if self.player.as_ref().and_then(|player| player.car_index()) != Some(index) {
                self.engine_sound = None;
                self.damage_sound = None;
                self.alarm_sound = None;
                return;
            }
        }
        let height = physics.z;

        // The engine of the car: its state and its sound.
        //
        // `Car::UpdateEngineStatus_441520`: the engine of a car that stands
        // still is off; the accelerator (or the reverse gear) starts it and
        // it runs on the next tick.
        let model = self.parked_cars[index].model;
        let status = {
            let status = &mut self.parked_cars[index].engine_status;
            status.update(physics.forward_gas || physics.backward_gas);
            *status
        };
        // `sound_obj::HandleCarEngineSound_4157C0`: the sound of the engine
        // of the car is a loop; its pitch and its loudness follow the speed
        // of the car.
        self.engine_sound = crate::cars::engine::engine_sound(&physics, model, status);

        // The starter motor of the engine (`sound_obj::
        // HandleCarEngineStartSound_418610`): the motor sounds while the
        // engine of the car starts.
        if let Some(starter) = crate::cars::car_sounds::starter_sound(model, status) {
            self.starter_sounds.push(starter);
        }

        // The air brakes of a heavy truck or a bus (`sound_obj::
        // HandleHeavyVehicleStopSound_417E30`): the brakes hiss when the
        // vehicle comes to a full stop.  The engine remembers the speed of
        // the car in the tick before (`SoundPosEntry::mLastSpeed`), so the
        // brakes hiss when the car drove in the tick before and stands
        // still now.
        let speed = physics.speed();
        let last_speed = self.parked_cars[index].last_speed;
        if let Some(brakes) = crate::cars::car_sounds::air_brake_sound(model, last_speed, speed) {
            self.air_brake_sounds.push(brakes);
        }
        self.parked_cars[index].last_speed = speed;

        // The tyres of the car that slip (`sound_obj::
        // HandleCarTireScrubSound_418720`): the sound is a loop, and its
        // pitch and its loudness follow the slip of the wheels.
        self.skid_sound = crate::cars::car_sounds::skid_sound(&physics);

        // A truck that slides screeches (`sound_obj::
        // HandleTruckCorneringAudio_417FD0`): the sound is a loop.
        self.truck_cornering_sound =
            crate::cars::car_sounds::truck_cornering_sound(model, &physics);

        // The tracks of a tank sound while it drives (`sound_obj::
        // HandleTankMovementSound_414C50`): the sound is a loop, and its
        // loudness follows the speed of the tank.
        self.tank_tracks_sound =
            crate::cars::car_sounds::tank_tracks_sound(model, status.is_on(), &physics);

        // The engine of a car that takes damage rattles (`sound_obj::
        // HandleCarDamageSound_4174B0`): the sound is a loop, and it plays
        // while the engine of the car runs and the car takes more damage
        // than the 16000 - the damage at which the car catches fire.
        let damage = self.parked_cars[index].damage.damage;
        self.damage_sound = crate::cars::car_sounds::car_damage_sound(&physics, status, damage);

        // The alarm of the car rings while the lights of the car flash
        // (`sound_obj::HandleCarAlarmSound_417680`): the sound is a loop.
        let ringing = self.parked_cars[index].alarm.is_ringing();
        self.alarm_sound = crate::cars::car_sounds::car_alarm_sound(model, ringing);

        // The velocity of the car decides how far the camera moves away
        // from it (`Camera::ApplyCarVelocityCameraOffset_436200`).
        let velocity = physics.linvel;

        // The trailer of the cab follows the cab
        // (`Trailer::UpdateTrailerAlignment_407CE0`).
        self.update_trailer(index, &physics);

        // The skid marks of the car (`CarPhysics::DoSkidmarks_55E260`).
        let view = self.view_bounds(physics.z);
        let half_w = self.parked_cars[index].half_w;
        let marks =
            super::skid::skid_marks_for_car(&mut physics, map, &self.sty_file, half_w, view);
        for mark in marks {
            self.spawn_skid_mark(mark);
        }

        // The special key of the driver: the horn of the car and the
        // emergency lights of the emergency vehicles
        // (`Car::HandleSpecialInput_441800`, reG2 `Source/Car.cpp:5030`).
        let model = self.parked_cars[index].model;
        let emergency = self.is_emergency_model(model);
        let wrecked = self.parked_cars[index].damage.is_destroyed();
        let action =
            self.parked_cars[index]
                .horn
                .handle_special_input(input.special, emergency, wrecked);
        if action == crate::cars::horn::SpecialAction::ToggleEmergencyLights {
            // `Car::ToggleEmergencyLights_43CA80`: the lights of the car are
            // switched on or off, and the siren belongs to them.
            let lights = &mut self.parked_cars[index].emergency_lights;
            *lights = !*lights;
        }
        // The horn of the car sounds while the driver holds the key.
        self.horn_sound = self.parked_cars[index].horn.sound(model);

        // The siren of an emergency vehicle belongs to its emergency lights:
        // it sounds while they are on, the engine runs and the car has a
        // driver (`sound_obj::HandleSirenActivationSound_4178C0`).
        self.siren_sound = if self.parked_cars[index].emergency_lights
            && emergency
            && self.parked_cars[index].engine_status.is_on()
        {
            Some(crate::cars::horn::SirenSound::of_car(
                model,
                self.parked_cars[index].horn.is_emitting(),
            ))
        } else {
            None
        };

        // The sprite of the car is taken from the physics
        // (`CarPhysics::UpdateCarAndTrailerSpriteFromPhysics_5636C0`).
        let car = &mut self.parked_cars[index];
        car.x = physics.x;
        car.y = physics.y;
        car.z = height;
        car.rotation = physics.theta;
        car.physics = Some(physics);
        // The place for the fast-car scare below (the `car` borrow ends
        // with the player block, so the threat is added there).
        let (scare_x, scare_y, scare_z) = (car.x, car.y, car.z);

        // The player sits in the car, so the ped follows it, and so does
        // the camera (`Camera::UpdateFollowCarCamera_4364A0`).
        if let Some(player) = self.player.as_mut() {
            player.x = car.x;
            player.y = car.y;
            player.z = car.z;
            player.angle = car.rotation;
        }
        // The camera of a fast car is higher and in front of the car.
        self.camera.follow_car(car.x, car.y, car.z, velocity);
        // A fast car on pavement or field scares the street peds
        // (`CarPhysics::ScarePedsOnDrivingFast_559C30`): the car of the
        // player puts its driver on the list of the threatening peds.
        if crate::renderer::threats::car_scares_peds(map, scare_x, scare_y, scare_z, speed, true) {
            self.add_threat(scare_x, scare_y, 1);
        }
    }
}

/// `CarPhysics::ApplyArrowSteerAssist_5626F0`.
///
/// When no key steers, the gas is pressed enough, the car drives along its
/// heading, the block under it is a road with arrows, and its heading is
/// within 25 degrees of an arrow direction, the car is turned back onto
/// the arrow direction.  Returns `gArrowSteerAngVel`, added to
/// `mAngVelRad`, clamped by `Car::GetMaxTurnRate`.
///
/// `arrow_steer_assist` is `mBf24.bArrowSteerAssist`; the player has no
/// AI (`pAi == NULL`) and passes `true`.  `mOilSpinDir` is not modelled.
/// `car_height_px` is `CARI` `h`.
pub(in crate::renderer) fn arrow_steer_ang_vel(
    map: &GmpMap,
    physics: &CarPhysics,
    car_height_px: u32,
    arrow_steer_assist: bool,
) -> f32 {
    /// `kAngFix16TwentyFiveDegrees`.
    const TWENTY_FIVE_DEGREES: f32 = 25.0 * std::f32::consts::PI / 180.0;
    /// `kAngFix16QuarterCircle`.
    const QUARTER_CIRCLE: f32 = std::f32::consts::FRAC_PI_2;
    /// `kAngFix16HalfCircle`.
    const HALF_CIRCLE: f32 = std::f32::consts::PI;
    /// `kAngFix16ThreeQuarterCircle`.
    const THREE_QUARTER_CIRCLE: f32 = 3.0 * std::f32::consts::FRAC_PI_2;
    /// `kAngFix16FullCircle`.
    const FULL_CIRCLE: f32 = 2.0 * std::f32::consts::PI;
    /// `block_arrow::horizontal_mask`: left or right (green or red).
    const HORIZONTAL_MASK: u8 = 0x33;
    /// `block_arrow::vertical_mask`: up or down (green or red).
    const VERTICAL_MASK: u8 = 0xCC;
    /// `kFpPoint13`.
    const K_FP_POINT13: f32 = 2130.0 / 16384.0;
    /// `kFpPoint26`.
    const K_FP_POINT26: f32 = 4260.0 / 16384.0;

    let mut arrow_steer_ang_vel = 0.0f32;
    if !arrow_steer_assist || physics.pointing_angle != 0.0 {
        return arrow_steer_ang_vel;
    }
    // `IsGasPedalPressedEnough` for a player-driven car: `mGasPedal >= kFP16Two`.
    if physics.gas_pedal < K_FP_ONE + K_FP_ONE {
        return arrow_steer_ang_vel;
    }
    if !physics.is_velocity_aligned_with_heading() || physics.linvel == (0.0, 0.0) {
        return arrow_steer_ang_vel;
    }
    let tile_x = physics.x.floor() as i32;
    let tile_y = physics.y.floor() as i32;
    // `mCp1` + `mCp3 - kFpOne`, `ToInt`.
    let level = (physics.z - K_FP_ONE).floor() as i32;
    let Some(block) = map.block_at(tile_x, tile_y, level) else {
        return arrow_steer_ang_vel;
    };
    if block.block_type() != BlockType::Road {
        return arrow_steer_ang_vel;
    }
    let arrows = block.arrows;
    let theta_fp = physics.theta.to_radians().rem_euclid(FULL_CIRCLE);

    if (arrows & HORIZONTAL_MASK) != 0 {
        if theta_fp > QUARTER_CIRCLE - TWENTY_FIVE_DEGREES
            && theta_fp < TWENTY_FIVE_DEGREES + QUARTER_CIRCLE
        {
            arrow_steer_ang_vel = QUARTER_CIRCLE - theta_fp;
        } else if theta_fp > THREE_QUARTER_CIRCLE - TWENTY_FIVE_DEGREES
            && theta_fp < THREE_QUARTER_CIRCLE + TWENTY_FIVE_DEGREES
        {
            arrow_steer_ang_vel = THREE_QUARTER_CIRCLE - theta_fp;
        }
    } else if (arrows & VERTICAL_MASK) != 0 {
        if theta_fp > HALF_CIRCLE - TWENTY_FIVE_DEGREES
            && theta_fp < HALF_CIRCLE + TWENTY_FIVE_DEGREES
        {
            arrow_steer_ang_vel = HALF_CIRCLE - theta_fp;
        } else if theta_fp > FULL_CIRCLE - TWENTY_FIVE_DEGREES {
            arrow_steer_ang_vel = FULL_CIRCLE - theta_fp;
        } else if theta_fp < TWENTY_FIVE_DEGREES {
            arrow_steer_ang_vel = -theta_fp;
        }
    }

    if arrow_steer_ang_vel != 0.0 {
        // `Car::GetMaxTurnRate`.
        let max_turn_rate = if car_height_px <= 64 {
            K_FP_POINT26 * physics.speed()
        } else {
            K_FP_POINT13 * physics.speed()
        };
        if arrow_steer_ang_vel > 0.0 {
            if arrow_steer_ang_vel > max_turn_rate {
                arrow_steer_ang_vel = max_turn_rate;
            }
        } else if arrow_steer_ang_vel < -max_turn_rate {
            arrow_steer_ang_vel = -max_turn_rate;
        }
    }
    arrow_steer_ang_vel
}

/// What blocked the car.
///
/// The engine has two kinds of collisions for a car: the walls of the map
/// (`CarPhysics::HandleWorldCollision_55FD00`, reG2
/// `Source/CarPhysics.cpp:2485`) and the other cars
/// (`CarPhysics::HandleCarCollision_55FF20`, `CarPhysics.cpp:2530`).  Both
/// of them do damage: the impulse of the crash is the damage of the car
/// (`Car::ApplyImpactDamage_43D5D0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::renderer) enum Blocked {
    /// A wall of the map stopped the car.
    ///
    /// The face of the wall is the collision target of the engine
    /// (`gCollisionTarget`): the response of the car depends on it.
    Wall(Face),
    /// Another car stopped the car (the index of the car).
    Car(usize),
}

/// What does the car hit at its place?
///
/// `CarPhysics::TestCollision_55C150`: the walls of the map
/// (`Sprite::CheckSpriteMovementRegion_5A2500`) and the other sprites of
/// the world (`Sprite::QuerySpriteCollision`).
///
/// The traffic uses the same check (`CarPhysics::
/// ProcessCollisionAndClampVelocity_55F280`), so it lives here and not
/// in the module of the player's car.
///
/// The walls of the map are tested against the collision shape of the car
/// (`renderer::car_collision`: `Sprite::CheckSpriteMovementRegion_5A2500`),
/// the other cars against the boxes of their footprints.
pub(in crate::renderer) fn collision_at(
    cars: &[ParkedCarSprite],
    map: &GmpMap,
    index: usize,
    old: &CarBox,
    new: &CarBox,
) -> Option<Blocked> {
    // The walls of the map: the collision shape of the car against the
    // faces of the blocks (`Map_0x370::IsTileBlockedForSprite_4E1E00`).
    // The engine tests the car at its new place and at its new height.
    if let Some(face) = car_wall_face(map, new, new.z, is_z_on_ground(map, new.x, new.y, new.z)) {
        return Some(Blocked::Wall(face));
    }
    // The other cars: the box of the car against the box of the other
    // car.  The engine uses the rotated shapes of the sprites
    // (`Sprite::FindCollidingSpritePreferType`), so the rebuild uses the
    // rotated boxes of the `CARI` footprint.
    for (i, other) in cars.iter().enumerate() {
        if i == index {
            continue;
        }
        // A car on a crane hook is out of the world: the engine unlinks it
        // from the grid (`Crane::HookPickupCar_47EF80`), so it blocks
        // nothing.
        if other.on_crane_hook.is_some() {
            continue;
        }
        // Cars a full level apart are on different levels - the road of an
        // overpass above the railway below - and do not collide.  The
        // engine's collision boxes are 3D prisms: `Fix16_Rect` carries
        // `mLowZ`/`mHighZ` = z ± `kCollisionPrismHalfHeight`
        // (reG2 `Source/Fix16_Rect.hpp:120`, `Source/Fix16_Rect.cpp:7`) and
        // `AABB_Intersects` wants the z intervals to overlap as well
        // (`Source/Fix16_Rect.hpp:152`).  The overpass of `ste` at (63,197)
        // has the road on level 1 (z 2.0) above the railway on level 0
        // (z 1.0); a traffic car used to crash into the train below, catch
        // fire and explode, because the test below only skipped cars *more*
        // than a level apart and not cars exactly a level apart.
        if other.z >= old.z + 1.0 || old.z >= other.z + 1.0 {
            continue;
        }
        let other_box = CarBox {
            x: other.x,
            y: other.y,
            angle: other.rotation,
            z: other.z,
            half_w: other.half_w,
            half_h: other.half_h,
        };
        // The car is stopped when its shape at the new place overlaps the
        // other car, even when it already overlapped it at the place it
        // came from: the engine's `CarPhysics::TestCollision_55C150` asks
        // `Sprite::QuerySpriteCollision_59E7D0` about the shape where the
        // car is being put, with no memory of where it was.  A car that
        // starts the step overlapped - put there by a conveyor belt, a
        // crane or the level - therefore still crashes into the other car
        // and pushes it away, instead of driving through it: with the
        // "entering" test the two cars ghosted through each other and
        // stayed interpenetrated.
        if boxes_overlap(new, &other_box) {
            return Some(Blocked::Car(i));
        }
    }
    None
}

/// The speed a car needs to mark the place of a crash into a wall.
///
/// `CarPhysics::FastCarMinVelocity` (reG2 `Source/CarPhysics.cpp:91`):
/// 0x1EB / 16384 = 0.02997.
pub(in crate::renderer) const FAST_CAR_MIN_VELOCITY: f32 = 0.03;

/// The damage a crash into another car needs to mark the place.
///
/// `CarPhysics::kFpPoint3` (reG2 `Source/CarPhysics.cpp:62`):
/// 0x1333 / 16384 = 0.3.
pub(in crate::renderer) const CAR_COLLISION_MIN_DAMAGE: f32 = 0.3;

/// The place of the car that a crash hits.
///
/// `Car::TryDamageArea_43D2C0` (reG2 `Source/Car.cpp:3520`) marks the
/// place of the car that the crash hit, so that the picture of the car
/// shows the damage.  The engine asks for the place when the crash is hard
/// enough: a crash into a wall when the car is faster than
/// `FastCarMinVelocity` and a crash into another car when the damage of
/// the crash is bigger than 0.3.
pub(in crate::renderer) fn crash_damage_area(
    physics: &CarPhysics,
    crash: &Crash,
) -> Option<crate::cars::DamageArea> {
    match crash.blocked {
        Blocked::Wall(_) => {
            if physics.speed() <= FAST_CAR_MIN_VELOCITY {
                return None;
            }
            Some(area_of_velocity(physics))
        }
        Blocked::Car(_) => {
            // The damage of a landing on the other car counts towards the
            // threshold as well (`sCollisionDamage` in
            // `CarPhysics::HandleCarCollision_55FF20`).
            if crash.intensity() + crash.landing_impulse <= CAR_COLLISION_MIN_DAMAGE {
                return None;
            }
            Some(area_of_velocity(physics))
        }
    }
}

/// The place of the car that a crash at the given velocity hits.
///
/// The direction of the velocity in the frame of the car tells the place:
/// the local +x is the left side of the car and the local +y is its front.
fn area_of_velocity(physics: &CarPhysics) -> crate::cars::DamageArea {
    let (vx, vy) = physics.linvel;
    let (local_x, local_y) = crate::cars::physics::rotate_vector((vx, vy), -physics.theta);
    crate::cars::DamageArea::of_local_hit(local_x, local_y)
}

/// Do two boxes of the world overlap?
///
/// The boxes are the footprints of the cars (`CARI`): a rectangle in the
/// frame of the car.  The engine compares the rotated shapes of the
/// sprites (`Sprite::FindCollidingSpritePreferType`), so the rebuild uses
/// the separating axis theorem: the boxes do not overlap when one of the
/// four axes of the boxes separates them.
pub(in crate::renderer) fn boxes_overlap(a: &CarBox, b: &CarBox) -> bool {
    let (a_sin, a_cos) = a.angle.to_radians().sin_cos();
    let (b_sin, b_cos) = b.angle.to_radians().sin_cos();
    // The axes of the boxes: the width of the car and its length.
    let axes = [
        (a_cos, -a_sin),
        (a_sin, a_cos),
        (b_cos, -b_sin),
        (b_sin, b_cos),
    ];
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    for (nx, ny) in axes {
        let distance = (dx * nx + dy * ny).abs();
        let radius_a =
            a.half_w * (a_cos * nx - a_sin * ny).abs() + a.half_h * (a_sin * nx + a_cos * ny).abs();
        let radius_b =
            b.half_w * (b_cos * nx - b_sin * ny).abs() + b.half_h * (b_sin * nx + b_cos * ny).abs();
        if distance > radius_a + radius_b {
            // The axis separates the two boxes.
            return false;
        }
    }
    true
}

/// The place and the shape of a car, for the collision checks.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct CarBox {
    /// The centre of the car.
    pub(in crate::renderer) x: f32,
    /// The centre of the car.
    pub(in crate::renderer) y: f32,
    /// The heading of the car in degrees.
    pub(in crate::renderer) angle: f32,
    /// The height of the car.
    pub(in crate::renderer) z: f32,
    /// Half the width of the car.
    pub(in crate::renderer) half_w: f32,
    /// Half the length of the car.
    pub(in crate::renderer) half_h: f32,
}

impl CarBox {
    /// The four corners of the collision shape of the car, in the frame of
    /// the car.
    fn corners(&self) -> [(f32, f32); 4] {
        [
            (-self.half_w, -self.half_h),
            (self.half_w, -self.half_h),
            (self.half_w, self.half_h),
            (-self.half_w, self.half_h),
        ]
    }

    /// A corner of the collision shape of the car, in world coordinates.
    fn corner(&self, corner: (f32, f32)) -> (f32, f32) {
        let radians = self.angle.to_radians();
        let (sin, cos) = radians.sin_cos();
        (
            self.x + corner.0 * cos + corner.1 * sin,
            self.y - corner.0 * sin + corner.1 * cos,
        )
    }

    /// The four corners of the collision shape of the car, in world
    /// coordinates.
    ///
    /// The engine rotates the corners of the shape with the heading of the
    /// sprite (`SpriteShape::UpdateRotatedBoundingBox_5A4D90`,
    /// sprite.cpp:2500).
    pub(in crate::renderer) fn world_corners(&self) -> [(f32, f32); 4] {
        self.corners().map(|corner| self.corner(corner))
    }
}
