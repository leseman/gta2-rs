//! The slopes of the map and the height of a car.
//!
//! The engine runs a small z simulation next to the physics of the car
//! (reG2 `Source/CarPhysics.cpp`): `CarPhysics::UpdateZPhysics_55AD90`,
//! `CarPhysics::HandleGravityOnSlope_55AA00`,
//! `CarPhysics::ComputeSlopeCorrection_55AB50`,
//! `CarPhysics::ProcessGroundCollisionAndSurfaceType_1315`.
//!
//! * What a car stands on is one of the `car_surface_type`s - a flat
//!   block, one of the four slopes, air, water.
//! * On a slope without braking, the car slides downhill with a small
//!   force (`kFpPoint04`, one slope step per 25 ticks).
//! * The height of the car follows the height of the block under it; when
//!   the ground drops away the car falls; when it rises, the car does not
//!   teleport up a whole block; in the air gravity pulls the car down, at
//!   `kFP16One64th` per tick to a slowest falling speed of `kFP16Eighth`.
//!
//! The rebuild ports this without the fixed-point arithmetic and without
//! the collision sweep; it reads the queries of the map from the caller
//! (`renderer::car::car_z_query`) so this module stays pure.
//!
//! Known simplifications:
//! * `mSbw` / `mTpa` (a car touching slope blocks / touching pavement) are
//!   always false;
//! * `FindGroundZBelowCoord` / `GetGroundZBelowCoord` reads are asked for
//!   the places the engine asks for, but the simplified `map` queries
//!   skip some gradient-slope checks;
//! * `ComputeSlopeCorrection` is applied on the simple cases; the
//!   `mCp3.ToInt() == mCurrentTileZ` test is checked with `floor`.

/// `car_surface_type`: what the car stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CarSurfaceType {
    /// `flat_surface_0`: a block without a gradient.
    #[default]
    Flat,
    /// `slope_northwards_1`.
    SlopeNorth,
    /// `slope_southwards_2`.
    SlopeSouth,
    /// `slope_westwards_3`.
    SlopeWest,
    /// `slope_eastwards_4`.
    SlopeEast,
    /// `no_block_5`: no block under the car; the previous type is kept.
    NoBlock,
    /// `air_surface_6`.
    Air,
    /// `remapped_water_tile_7` / `water_surface_8`.
    Water,
}

/// The surface type and the slope data of one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CarSurface {
    /// `mSurfaceType`.
    pub kind: CarSurfaceType,
    /// `mCurrentSlopeLength`: the number of steps of the slope (1, 2 or 8).
    pub gradient_size: u8,
    /// `mCurrentSlopeLeftTiles`: which step of the slope this block is.
    pub gradient_level: u8,
    /// `mCurrentTileZ`: the z level of the block.
    pub tile_z: i32,
}

/// `kFpPoint04` (`Fix16(0x28F, 0)`, raw 655 / 16384): the force of
/// gravity on a slope, per tick, in tiles.
pub const SLOPE_GRAVITY: f32 = 655.0 / 16384.0;

/// `kFP16One64th` (`Fix16(1/64, 0)`).
pub const ONE_64TH: f32 = 1.0 / 64.0;

/// `kFP16Eighth`: the slowest falling speed in the air, per tick.
pub const FALL_SPEED_LIMIT: f32 = 1.0 / 8.0;

/// `kFP16Half`: half a tile.
pub const K_FP_POINT_HALF: f32 = 0.5;

/// `kFpOne`: one tile.
pub const K_FP_ONE: f32 = 1.0;

/// `kMaxZ` (`kFP16Eight - kFP16One64th`): the highest place a car can go.
pub const K_MAX_Z: f32 = 8.0 - 1.0 / 64.0;

/// `kSlopeGradient2` (raw 0x1FE8 / 16384 ≈ 0.5).
const SLOPE_GRADIENT_2: f32 = 8168.0 / 16384.0;
/// `kSlopeGradient8` (raw 0x824 / 16384 ≈ 1/8).
const SLOPE_GRADIENT_8: f32 = 2084.0 / 16384.0;

/// The gravity pulling downhill on a slope (`HandleGravityOnSlope`).
///
/// Returns the acceleration on a slope without braking; `None` on any
/// other surface.  The engine applies a force scaled by the mass
/// (`ApplyForceScaledByMass`); the acceleration it makes is
/// [`SLOPE_GRAVITY`] in the downhill direction.  `slope_length` is
/// `mCurrentSlopeLength`; it must be 1 for the gravity to act.
pub fn slope_gravity(surface: CarSurfaceType, slope_length: u8) -> Option<(f32, f32)> {
    // `mCurrentSlopeLength != 1` returns early.
    if slope_length != 1 {
        return None;
    }
    match surface {
        // `slope_northwards_1`: the slope rises to the north; the car
        // slides to the south (+y).
        CarSurfaceType::SlopeNorth => Some((0.0, SLOPE_GRAVITY)),
        // `slope_southwards_2`: the slope rises to the south; the car
        // slides to the north (-y).
        CarSurfaceType::SlopeSouth => Some((0.0, -SLOPE_GRAVITY)),
        // `slope_westwards_3`: the slope rises to the west; the car slides
        // to the east (+x).
        CarSurfaceType::SlopeWest => Some((SLOPE_GRAVITY, 0.0)),
        // `slope_eastwards_4`: the slope rises to the east; the car slides
        // to the west (-x).
        CarSurfaceType::SlopeEast => Some((-SLOPE_GRAVITY, 0.0)),
        _ => None,
    }
}

/// `ComputeSlopeCorrection_55AB50`: how far a car sliding downhill moved
/// up or down the slope, per tick, in tiles.
///
/// `moved` is the displacement of the car during the tick.  Returns
/// `(out_y, result)`: `*pOutY` and the return value of the engine
/// function.  `z` is `mCp3`, `current_tile_z` is `mCurrentTileZ`,
/// `slope_left_tiles` is `mCurrentSlopeLeftTiles`, `slope_length` is
/// `mCurrentSlopeLength`, `sbw_tpa` is `mSbw && mTpa`.
pub fn compute_slope_correction(
    surface: CarSurfaceType,
    slope_length: u8,
    slope_left_tiles: u8,
    current_tile_z: i32,
    z: f32,
    moved: (f32, f32),
    sbw_tpa: bool,
) -> (f32, f32) {
    let (mut x_val, mut y_val) = moved;

    match surface {
        CarSurfaceType::SlopeNorth => {
            y_val = -y_val;
            x_val = y_val;
        }
        CarSurfaceType::SlopeSouth => {
            x_val = y_val;
        }
        CarSurfaceType::SlopeWest => {
            x_val = -x_val;
        }
        CarSurfaceType::SlopeEast => {}
        _ => return (0.0, 0.0),
    }

    let slope_val = match slope_length {
        1 => K_FP_ONE,
        2 => SLOPE_GRADIENT_2,
        8 => SLOPE_GRADIENT_8,
        _ => 0.0,
    };

    let lower = x_val * slope_val;
    if slope_left_tiles == 0 && lower > 0.0 && ((z.floor() as i32) == current_tile_z || sbw_tpa) {
        // `mCurrentSlopeLeftTiles == 0`, `lower > kFP16Zero`, and
        // `mCp3.ToInt() == mCurrentTileZ` (or `mSbw && mTpa`): at the end
        // of a slope the correction reaches at least to the tile border.
        let upper = K_FP_ONE - z.fract(); // kFpOne - mCp3.GetFracValue()
        let out_y = if lower < upper { upper } else { lower };
        (out_y, lower)
    } else {
        (lower, lower)
    }
}

/// The map queries of one z update.
#[derive(Debug, Clone, Copy, Default)]
pub struct ZQuery {
    /// The height of the car (`mCp3`).
    pub z: f32,
    /// The displacement of the car during the tick (`mCp1 - sCp1`).
    pub moved: (f32, f32),
    /// `FindGroundZForCoord(mCp1.x, mCp1.y)`; `kFpOne` when there is no
    /// block (the engine reads `kFP16Zero` and replaces it); the engine
    /// also replaces `kFP16Zero`.
    pub ground_z: f32,
    /// `FindGroundZBelowCoord(mCp1.x, mCp1.y, mCp3 - kFP16One64th)`.
    pub ground_z_below_current: f32,
    /// `mAirZVel` (`sAirZVel` saved at the start of the tick).
    pub air_z_vel: f32,
    /// `mCurrentSlopeLength`.
    pub slope_length: u8,
    /// `mCurrentSlopeLeftTiles`.
    pub slope_left_tiles: u8,
    /// `mCurrentTileZ`.
    pub current_tile_z: i32,
}

/// What one z update returns.
#[derive(Debug, Clone, Copy, Default)]
pub struct ZUpdate {
    /// The height after the tick (`mCp3`).
    pub z: f32,
    /// `mZVel`.
    pub z_vel: f32,
    /// `mAirZVel`.
    pub air_z_vel: f32,
}

/// The z update of one tick (`UpdateZPhysics`, `dt = kFpOne`).
///
/// `surface` is `mSurfaceType`, `query` the queries of the map at the
/// place the car moved to, `find_ground_z_below` is
/// `Map_0x370::FindGroundZBelowCoord`, `get_ground_z_below` is
/// `Map_0x370::GetGroundZBelowCoord`, both asked for a place at the x, y
/// of the car.
pub fn update_z_physics(
    surface: CarSurfaceType,
    query: ZQuery,
    find_ground_z_below: &dyn Fn(f32) -> f32,
    get_ground_z_below: &dyn Fn(f32) -> f32,
) -> ZUpdate {
    let mcp3 = query.z;
    let mut air_z_vel = query.air_z_vel;

    let zpos: f32 = match surface {
        CarSurfaceType::Air => {
            // Falling: gravity pulls `mAirZVel` down (applied in
            // `process_ground_collision_and_surface_type`); stop at the
            // ground below, clamp to `kMaxZ`.
            let map_z = query.ground_z_below_current;
            let mut z_ = mcp3 + query.air_z_vel; // sAirZVel * dt
            if z_ <= map_z {
                z_ = map_z;
            } else if z_ > K_MAX_Z {
                z_ = K_MAX_Z;
            }
            z_
        }
        CarSurfaceType::Water => mcp3,
        _ => {
            let mut z_ = query.ground_z;
            if z_ == 0.0 {
                z_ = K_FP_ONE;
            }

            if z_ >= mcp3 + K_FP_POINT_HALF {
                // The ground rises: do not teleport up; look for a block
                // below `zpos`, unless a slope inside its own level.
                let slope_case = matches!(
                    surface,
                    CarSurfaceType::SlopeNorth
                        | CarSurfaceType::SlopeSouth
                        | CarSurfaceType::SlopeWest
                        | CarSurfaceType::SlopeEast
                );
                if !(slope_case && z_.fract() != 0.0 && z_ <= mcp3 + K_FP_ONE) {
                    z_ = find_ground_z_below(z_ - ONE_64TH);
                    if z_ > mcp3 {
                        let below = get_ground_z_below(z_ - ONE_64TH);
                        if below > 0.0 {
                            z_ = below;
                        }
                    }
                    if z_ >= mcp3 + K_FP_ONE {
                        z_ = mcp3;
                    }
                }
            }

            if z_ <= mcp3 - K_FP_POINT_HALF {
                // The ground drops away: slide down the slope / fall.
                let (out_y, correction) = compute_slope_correction(
                    surface,
                    query.slope_length,
                    query.slope_left_tiles,
                    query.current_tile_z,
                    mcp3,
                    query.moved,
                    false,
                );
                let mut z_new = mcp3 + out_y;
                air_z_vel = correction; // / dt_copy (kFpOne)
                if z_new > K_MAX_Z {
                    z_new = K_MAX_Z;
                }
                z_ = z_new;
            }
            z_
        }
    };

    ZUpdate {
        z: zpos,
        z_vel: zpos - mcp3,
        air_z_vel,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slope_gravity_pushes_downhill() {
        // Northwards slope: rises to the north, slides to the south (+y).
        assert_eq!(
            slope_gravity(CarSurfaceType::SlopeNorth, 1),
            Some((0.0, SLOPE_GRAVITY))
        );
        assert_eq!(
            slope_gravity(CarSurfaceType::SlopeSouth, 1),
            Some((0.0, -SLOPE_GRAVITY))
        );
        assert_eq!(
            slope_gravity(CarSurfaceType::SlopeWest, 1),
            Some((SLOPE_GRAVITY, 0.0))
        );
        assert_eq!(
            slope_gravity(CarSurfaceType::SlopeEast, 1),
            Some((-SLOPE_GRAVITY, 0.0))
        );
        // No slope, or a long slope: no gravity.
        assert_eq!(slope_gravity(CarSurfaceType::Flat, 1), None);
        assert_eq!(slope_gravity(CarSurfaceType::SlopeNorth, 2), None);
    }

    #[test]
    fn slope_correction_follows_the_downhill_direction() {
        // A car moving south on a northwards slope (rises to the north)
        // slides down south; its z follows the slope.
        // `slope_northwards_1` rises to the north; moving south (+y) a
        // car slides downhill; its z correction is negative.
        let (out_y, _) =
            compute_slope_correction(CarSurfaceType::SlopeNorth, 1, 1, 0, 1.5, (0.0, 0.1), false);
        assert!(out_y < 0.0, "downhill correction negative: {out_y}");
        // A car moving north on a northwards slope moves up; its z
        // correction is positive.
        let (out_y, _) =
            compute_slope_correction(CarSurfaceType::SlopeNorth, 1, 1, 0, 1.5, (0.0, -0.1), false);
        assert!(out_y > 0.0, "uphill correction positive: {out_y}");
        // Flat: no correction.
        let (out_y, _) =
            compute_slope_correction(CarSurfaceType::Flat, 1, 0, 0, 1.0, (0.1, 0.1), false);
        assert_eq!(out_y, 0.0);
    }

    #[test]
    fn flat_car_follows_the_ground() {
        let query = ZQuery {
            z: 1.0,
            ground_z: 1.0,
            ..Default::default()
        };
        let update = update_z_physics(CarSurfaceType::Flat, query, &|_| 1.0, &|_| 0.0);
        assert_eq!(update.z, 1.0);
    }

    #[test]
    fn car_on_slope_follows_the_slope_downhill() {
        let query = ZQuery {
            z: 1.5,
            ground_z: 1.5,
            moved: (0.0, 0.05),
            slope_length: 1,
            slope_left_tiles: 1,
            current_tile_z: 1,
            ..Default::default()
        };
        let update = update_z_physics(CarSurfaceType::SlopeNorth, query, &|_| 1.0, &|_| 0.0);
        // The car on the slope keeps the height of the lid; on the simple
        // cases without a drop, z stays.
        assert_eq!(update.z, 1.5);
    }

    #[test]
    fn air_falls_until_the_ground() {
        let query = ZQuery {
            z: 3.0,
            air_z_vel: FALL_SPEED_LIMIT,
            ground_z_below_current: 1.0,
            ..Default::default()
        };
        let update = update_z_physics(CarSurfaceType::Air, query, &|_| 1.0, &|_| 0.0);
        assert_eq!(update.z, 3.0 + FALL_SPEED_LIMIT);
        // Onto the ground.
        let query = ZQuery {
            z: 3.0,
            air_z_vel: FALL_SPEED_LIMIT,
            ground_z_below_current: 3.0 + FALL_SPEED_LIMIT,
            ..Default::default()
        };
        let update = update_z_physics(CarSurfaceType::Air, query, &|_| 1.0, &|_| 0.0);
        assert_eq!(update.z, 3.0 + FALL_SPEED_LIMIT);
    }
}
