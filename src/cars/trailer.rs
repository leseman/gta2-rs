//! The trailer of a car: the place of the trailer and the way it follows
//! the cab.
//!
//! A trailer is **not** a special kind of car: the cab and the trailer are
//! two ordinary cars, and the engine keeps them together with a small
//! relationship object (`Trailer`, reG2 `Source/Car.hpp:346`).  The
//! relationship holds the two cars and the state of the hitch; the trailer
//! car has its own sprite, its own model and its own physics.
//!
//! The cab does the driving: only the physics of the cab runs
//! (`Trailer::ServicePhysics`, reG2 `Source/Car.cpp:6897`), and the pose of
//! the trailer is **derived** from the pose of the cab on every tick
//! (`Trailer::UpdateTrailerAlignment`, reG2 `Source/Car.cpp:6852`):
//!
//! 1. the rear wheel station of the trailer is the place the hitch pulls;
//! 2. the new heading of the trailer is the direction from that station to
//!    the hitch, clamped to a quarter circle around the heading of the cab
//!    (`ClampAngleAroundTarget`, reG2 `Source/fix16.cpp:269`);
//! 3. the centre of the trailer is the hitch minus the offset of the cab
//!    (`sTrailerCabOffset`), turned by the new heading;
//! 4. the trailer stands at the height of the cab.
//!
//! The units of the engine are `Fix16` (16.14 fixed point) and one pixel is
//! a 64th of a tile (`PixelsToFix16Table_4F79F0`); the rebuild counts in
//! tiles and in degrees.

use super::physics::{angle_delta, angle_of, rotate_vector};
/// `sTrailerHitchOffset` (reG2 `Source/Car.cpp:103`, address 0x66AAC8): the
/// hitch of the cab, 30/64 of a tile behind the centre of the cab.
pub const HITCH_OFFSET: (f32, f32) = (0.0, -30.0 / 64.0);

/// `sTrailerCabOffset` (reG2 `Source/Car.cpp:107`, address 0x66AAE0): the
/// centre of the cab is 47/64 of a tile in front of the hitch.
pub const CAB_OFFSET: (f32, f32) = (0.0, 47.0 / 64.0);

/// `kCabHitchOffset` (reG2 `Source/Car.cpp:192`, address 0x677358): the
/// hitch of a truck cab.
pub const CAB_HITCH_OFFSET: (f32, f32) = (0.0, -30.0 / 64.0);

/// `kTrailerHitchOffset` (reG2 `Source/Car.cpp:193`, address 0x677370): the
/// hitch of a trailer.
pub const TRAILER_HITCH_OFFSET: (f32, f32) = (0.0, 47.0 / 64.0);

/// `kHitchPullDist` (reG2 `Source/Car.cpp:225`, address 0x6772C0): a trailer
/// that is nearer than this is pulled to the cab (8/64 of a tile).
pub const HITCH_PULL_DIST: f32 = 8.0 / 64.0;

/// `kHitchAttachDist` (reG2 `Source/Car.cpp:226`, address 0x677900): a
/// trailer that is nearer than this is hitched to the cab at once (3/64 of
/// a tile).
pub const HITCH_ATTACH_DIST: f32 = 3.0 / 64.0;

/// `car_model_enum::TRUKCAB1` (reG2 `Source/Car.hpp`): the truck cab that
/// drives alone.
pub const TRUKCAB1: u16 = 63;

/// `car_model_enum::TRUKCAB2`: the truck cab that pulls a trailer.
pub const TRUKCAB2: u16 = 64;

/// `car_model_enum::TRUKTRNS`: the flatbed.  A flatbed does not pull a
/// trailer: it carries its cargo on its own picture.
pub const TRUKTRNS: u16 = 66;

/// `Car::GetCarModelForPhysics_43A850`: the model whose handling the
/// physics of a car uses.
///
/// The two truck cabs have the same picture but not the same handling: the
/// truck that pulls a trailer has the stronger engine of `TRUKCAB2` (it has
/// to pull the mass of the trailer), and the truck that drives alone has
/// the handling of `TRUKCAB1`.
///
/// The other rules of the engine (`HOTDOG_D1` for the cars of the traffic,
/// `HOTDOG_D3` for the small cars) belong to the traffic and to the small
/// cars and are not part of the trailer.
pub fn physics_model(model: u16, has_trailer: bool) -> u16 {
    match (model, has_trailer) {
        (TRUKCAB2, false) => TRUKCAB1,
        (TRUKCAB1, true) => TRUKCAB2,
        _ => model,
    }
}

/// The quarter circle around the heading of the cab that the heading of the
/// trailer may not leave (`kAngFix16QuarterCircle`).
const QUARTER_CIRCLE: f32 = 90.0;

/// The smallest difference between two headings that the rebuild treats as
/// a difference at all.
///
/// The engine compares the headings of the trailer with the `Fix16` equality
/// (`new_theta == trailer_theta`); the rebuild counts in degrees with
/// `f32`, so the two headings are the same when they are within a
/// hundredth of a degree.
const HEADING_EPSILON: f32 = 0.01;

/// The place of a car: its position in tiles and its heading in degrees.
///
/// The heading is the one of the engine's `Ang16`: 0 = south, growing
/// counter-clockwise.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pose {
    /// The position in tiles.
    pub x: f32,
    /// The position in tiles.
    pub y: f32,
    /// The heading in degrees (0 = south, growing counter-clockwise).
    pub rotation: f32,
}

impl Pose {
    /// A place at a position and a heading.
    pub fn new(x: f32, y: f32, rotation: f32) -> Pose {
        Pose { x, y, rotation }
    }

    /// The distance to another place, in tiles.
    pub fn distance_to(&self, other: &Pose) -> f32 {
        ((self.x - other.x).powi(2) + (self.y - other.y).powi(2)).sqrt()
    }
}

/// `CarManager::SpawnCabAndTrailerHelper` (reG2 `Source/Car.cpp:1516`,
/// address 0x408370): the place of the trailer of a cab.
///
/// The hitch of the cab is 30/64 of a tile behind the centre of the cab,
/// and the centre of the trailer is 47/64 of a tile in front of the hitch,
/// so the trailer stands 77/64 of a tile behind the centre of the cab.  The
/// heading of the trailer is the heading of the cab.
pub fn spawn_pose(cab: &Pose) -> Pose {
    let hitch = add(cab_hitch_point(cab), (0.0, 0.0));
    // The offset of the cab from the hitch, turned by the heading of the cab
    // and then turned around.
    let offset = rotate_vector(CAB_OFFSET, cab.rotation);
    let offset = (-offset.0, -offset.1);
    Pose {
        x: hitch.0 + offset.0,
        y: hitch.1 + offset.1,
        rotation: angle_of((-offset.0, -offset.1)),
    }
}

/// `Car::GetHitchPoint` (reG2 `Source/Car.cpp:1986`, address 0x439FB0) for a
/// truck cab: the hitch is behind the centre of the cab.
pub fn cab_hitch_point(cab: &Pose) -> (f32, f32) {
    let offset = rotate_vector(CAB_HITCH_OFFSET, cab.rotation);
    (cab.x + offset.0, cab.y + offset.1)
}

/// `Car::GetHitchPoint` for a trailer: the hitch is in front of the centre
/// of the trailer.
pub fn trailer_hitch_point(trailer: &Pose) -> (f32, f32) {
    let offset = rotate_vector(TRAILER_HITCH_OFFSET, trailer.rotation);
    (trailer.x + offset.0, trailer.y + offset.1)
}

/// What the trailer needs to know about the cab to follow it
/// (`Trailer::UpdateTrailerAlignment_407CE0`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CabMotion {
    /// The velocity of the cab, in tiles per logic tick.
    pub velocity: (f32, f32),
    /// The speed of the cab, in tiles per logic tick.
    pub speed: f32,
    /// The largest turn of the trailer in one tick, in degrees
    /// (`Car::GetMaxTurnRate_440510`).
    pub max_turn_rate: f32,
    /// Whether the driver of the cab presses the accelerator
    /// (`CarPhysics::IsGasPedalPressedEnough_5626A0`).
    pub gas_pressed: bool,
}

/// `Trailer::UpdateTrailerAlignment` (reG2 `Source/Car.cpp:6852`, address
/// 0x407CE0): the place of the trailer that follows the cab.
///
/// `rear_wheel_offset` is the offset of the rear wheels of the model of the
/// trailer (`Car::GetRearWheelOffset`, reG2 `Source/Car.cpp:2004`), in
/// tiles behind the centre of the trailer.
///
/// The second value of the result tells whether the heading of the trailer
/// was clamped (`mHitchAngleClamped`): the cab may not drive backwards and
/// may not steer while the hitch is bent (`CarPhysics::
/// EnforceTrailerControlLimits`, reG2 `Source/CarPhysics.cpp:398`).
pub fn align_trailer(
    cab: &Pose,
    trailer: &Pose,
    rear_wheel_offset: f32,
    motion: CabMotion,
) -> (Pose, bool) {
    // The rear wheel station of the trailer: the place the hitch pulls.
    let rear = rotate_vector((0.0, rear_wheel_offset), trailer.rotation);
    let rear = (trailer.x + rear.0, trailer.y + rear.1);
    // The hitch of the cab.
    let hitch = cab_hitch_point(cab);
    // The trailer turns towards the hitch.
    let delta = (hitch.0 - rear.0, hitch.1 - rear.1);
    let mut rotation = angle_of(delta);
    let clamped = clamp_around_cab(cab.rotation, &mut rotation);
    // The hitch does not pull the trailer sideways - the new heading is the
    // heading the trailer already has - and the cab drives along its own
    // heading: the trailer turns towards the heading of the cab, but at
    // most at the turn rate of the cab (`Car::GetMaxTurnRate_440510`).
    if angle_delta(cab.rotation, rotation).abs() > HEADING_EPSILON
        && angle_delta(trailer.rotation, rotation).abs() <= HEADING_EPSILON
        && motion.gas_pressed
        && velocity_aligned(cab.rotation, motion.velocity)
    {
        rotation = turn_angle_toward(rotation, cab.rotation, motion.max_turn_rate);
    }
    // The centre of the trailer is the hitch minus the offset of the cab.
    let offset = rotate_vector(CAB_OFFSET, rotation);
    (
        Pose {
            x: hitch.0 - offset.0,
            y: hitch.1 - offset.1,
            rotation,
        },
        clamped,
    )
}

/// `TurnAngleToward` (reG2 `Source/fix16.cpp:213`, address 0x405DA0): turn
/// the angle towards the target, the short way round, by at most the speed.
pub fn turn_angle_toward(current: f32, target: f32, speed: f32) -> f32 {
    let mut current = current;
    if target - current > 180.0 {
        current += 360.0;
    } else if target - current < -180.0 {
        current -= 360.0;
    }
    let mut diff = target - current;
    if diff > 0.0 {
        if diff > speed {
            diff = speed;
        }
    } else if diff < 0.0 && diff < -speed {
        diff = -speed;
    }
    (diff + current).rem_euclid(360.0)
}

/// `CarPhysics::IsVelocityAlignedWithHeading_40F840`: does the cab drive
/// along its own heading?
///
/// The engine compares the angle of the velocity with the heading of the
/// car: the car is aligned when the difference is less than 90 degrees in
/// either direction.
fn velocity_aligned(cab_rotation: f32, velocity: (f32, f32)) -> bool {
    if velocity == (0.0, 0.0) {
        return false;
    }
    angle_delta(cab_rotation, angle_of(velocity)).abs() <= 90.0
}

/// `ClampAngleAroundTarget` (reG2 `Source/fix16.cpp:273`, address 0x405E80):
/// the heading of the trailer may not leave the quarter circle around the
/// heading of the cab.
///
/// Returns whether the heading lies on the edge of the window.
pub fn clamp_around_cab(cab_rotation: f32, rotation: &mut f32) -> bool {
    let delta = angle_delta(cab_rotation, *rotation);
    if delta > QUARTER_CIRCLE {
        *rotation = cab_rotation + QUARTER_CIRCLE;
        true
    } else if delta < -QUARTER_CIRCLE {
        *rotation = cab_rotation - QUARTER_CIRCLE;
        true
    } else {
        delta.abs() >= QUARTER_CIRCLE
    }
}

/// The sum of two points.
fn add(a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    (a.0 + b.0, a.1 + b.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trailer of a cab that stands still stands behind the cab.
    ///
    /// `CarManager::SpawnCabAndTrailerHelper` puts the centre of the trailer
    /// 30/64 + 47/64 = 77/64 of a tile behind the centre of the cab.
    #[test]
    fn the_trailer_of_a_cab_stands_behind_the_cab() {
        let cab = Pose::new(10.0, 20.0, 0.0);
        let trailer = spawn_pose(&cab);
        assert!((trailer.x - 10.0).abs() < 1e-6, "x {}", trailer.x);
        assert!(
            (trailer.y - (20.0 - 77.0 / 64.0)).abs() < 1e-6,
            "y {}",
            trailer.y
        );
        assert!(trailer.rotation.abs() < 1e-6, "{}", trailer.rotation);
    }

    /// The trailer of a cab that faces east stands west of the cab.
    ///
    /// The heading of the engine grows counter-clockwise, so 90 degrees
    /// faces east; the hitch of the cab is behind it, so the trailer stands
    /// west of the cab.
    #[test]
    fn the_trailer_of_a_cab_stands_behind_it() {
        let cab = Pose::new(10.0, 20.0, 90.0);
        let trailer = spawn_pose(&cab);
        assert!(
            (trailer.x - (10.0 - 77.0 / 64.0)).abs() < 1e-6,
            "x {}",
            trailer.x
        );
        assert!((trailer.y - 20.0).abs() < 1e-6, "y {}", trailer.y);
        assert!(
            (trailer.rotation - 90.0).abs() < 1e-6,
            "{}",
            trailer.rotation
        );
    }

    /// The hitch of the cab is behind it and the hitch of the trailer is in
    /// front of it.
    #[test]
    fn the_hitches_are_at_the_two_ends_of_the_pair() {
        let cab = Pose::new(10.0, 20.0, 0.0);
        let trailer = spawn_pose(&cab);
        let cab_hitch = cab_hitch_point(&cab);
        let trailer_hitch = trailer_hitch_point(&trailer);
        assert!((cab_hitch.0 - trailer_hitch.0).abs() < 1e-6);
        assert!((cab_hitch.1 - trailer_hitch.1).abs() < 1e-6);
        // The hitch of the cab is 30/64 of a tile behind the centre of the
        // cab, the hitch of the trailer 47/64 of a tile in front of its
        // centre.
        assert!((cab_hitch.1 - (20.0 - 30.0 / 64.0)).abs() < 1e-6);
        assert!((trailer_hitch.1 - (20.0 - 30.0 / 64.0)).abs() < 1e-6);
    }

    /// A trailer that is behind its cab stays behind it.
    #[test]
    fn a_trailer_behind_its_cab_stays_behind_it() {
        let cab = Pose::new(10.0, 20.0, 0.0);
        let trailer = spawn_pose(&cab);
        // The rear wheels of the container are 32/64 of a tile behind its
        // centre.
        let (aligned, clamped) = align_trailer(&cab, &trailer, -32.0 / 64.0, CabMotion::default());
        assert!(!clamped, "the hitch is not bent");
        assert!(
            (aligned.rotation - 0.0).abs() < 1e-4,
            "{}",
            aligned.rotation
        );
        assert!((aligned.x - trailer.x).abs() < 1e-4, "x {}", aligned.x);
        assert!((aligned.y - trailer.y).abs() < 1e-4, "y {}", aligned.y);
    }

    /// A trailer that stands beside its cab turns towards it.
    #[test]
    fn a_trailer_beside_its_cab_turns_towards_it() {
        let cab = Pose::new(10.0, 20.0, 0.0);
        // The trailer stands east of the cab, with its heading south.
        let trailer = Pose::new(10.5, 20.0, 0.0);
        let (aligned, clamped) = align_trailer(&cab, &trailer, -32.0 / 64.0, CabMotion::default());
        // The hitch is west of the rear wheels of the trailer, so the
        // trailer turns west (around 270 degrees).
        assert!(
            (aligned.rotation - 270.0).abs() < 5.0,
            "the trailer turns to {}",
            aligned.rotation
        );
        assert!(!clamped, "the hitch is not bent yet");
    }

    /// The heading of the trailer may not leave the quarter circle around
    /// the heading of the cab.
    #[test]
    fn the_heading_of_the_trailer_is_clamped_to_the_cab() {
        let cab = Pose::new(10.0, 20.0, 0.0);
        // The trailer stands in front of the cab and faces north: its rear
        // wheels are south of the hitch, so it would have to turn around.
        let trailer = Pose::new(10.0, 20.0, 180.0);
        let (aligned, clamped) = align_trailer(&cab, &trailer, -32.0 / 64.0, CabMotion::default());
        assert!(clamped, "the hitch is bent");
        assert!(
            (aligned.rotation - 90.0).abs() < 1e-3,
            "the trailer turns to {}",
            aligned.rotation
        );
    }

    /// The trailer that is not pulled sideways turns towards the heading of
    /// the cab, but at most at the turn rate of the cab.
    ///
    /// `Trailer::UpdateTrailerAlignment_407CE0`: when the hitch does not
    /// pull the trailer sideways (the new heading is the heading the
    /// trailer already has) and the cab drives along its own heading, the
    /// trailer turns towards the heading of the cab, but at most at the
    /// turn rate of the cab (`Car::GetMaxTurnRate_440510`).
    #[test]
    fn the_trailer_turns_towards_the_cab_at_the_turn_rate_of_the_cab() {
        // The cab drives south at 0.1 tiles per tick and has turned a
        // little to the east (10 degrees).
        let cab = Pose::new(10.0, 20.0, 10.0);
        // The trailer points south and stands where the engine puts it, so
        // the line from its rear wheels to the hitch points south as well:
        // the hitch does not pull the trailer sideways.
        let hitch = cab_hitch_point(&cab);
        let trailer = Pose::new(hitch.0, hitch.1 - CAB_OFFSET.1, 0.0);
        let motion = CabMotion {
            // The cab drives along its own heading.
            velocity: (
                0.1 * 10f32.to_radians().sin(),
                0.1 * 10f32.to_radians().cos(),
            ),
            speed: 0.1,
            // 0.26 of the speed of the cab, in radians, turned into
            // degrees.
            max_turn_rate: (0.26 * 0.1f32).to_degrees(),
            gas_pressed: true,
        };
        let (aligned, _) = align_trailer(&cab, &trailer, -32.0 / 64.0, motion);
        // The trailer turns a little towards the heading of the cab, and
        // not further than the turn rate.
        assert!(
            aligned.rotation > 0.0 && aligned.rotation < 10.0,
            "the trailer turns to {}",
            aligned.rotation
        );
        assert!(
            (aligned.rotation - motion.max_turn_rate).abs() < 1e-3,
            "the trailer turns at the turn rate of the cab: {} against {}",
            aligned.rotation,
            motion.max_turn_rate
        );
    }

    /// A trailer that is not pulled sideways and whose cab does not drive
    /// along its own heading keeps its heading.
    #[test]
    fn a_trailer_keeps_its_heading_when_the_cab_drives_sideways() {
        let cab = Pose::new(10.0, 20.0, 10.0);
        let hitch = cab_hitch_point(&cab);
        let trailer = Pose::new(hitch.0, hitch.1 - CAB_OFFSET.1, 0.0);
        let motion = CabMotion {
            // The cab drives west while it points south.
            velocity: (-0.1, 0.0),
            speed: 0.1,
            max_turn_rate: (0.26 * 0.1f32).to_degrees(),
            gas_pressed: true,
        };
        let (aligned, _) = align_trailer(&cab, &trailer, -32.0 / 64.0, motion);
        assert!(
            (aligned.rotation - 0.0).abs() < 1e-4,
            "the trailer keeps its heading: {}",
            aligned.rotation
        );
    }

    /// `TurnAngleToward` (reG2 `Source/fix16.cpp:213`): the angle turns
    /// towards the target, the short way round, by at most the speed.
    #[test]
    fn an_angle_turns_towards_its_target_by_at_most_the_speed() {
        assert!((turn_angle_toward(0.0, 90.0, 10.0) - 10.0).abs() < 1e-6);
        assert!((turn_angle_toward(0.0, 90.0, 100.0) - 90.0).abs() < 1e-6);
        assert!((turn_angle_toward(0.0, -90.0, 10.0) - 350.0).abs() < 1e-6);
        assert!((turn_angle_toward(0.0, 180.0, 10.0) - 10.0).abs() < 1e-6);
        assert!((turn_angle_toward(350.0, 0.0, 10.0) - 0.0).abs() < 1e-6);
    }

    /// The truck cab that pulls a trailer drives with the handling of the
    /// other truck cab.
    ///
    /// `Car::GetCarModelForPhysics_43A850` (reG2 `Source/Car.cpp:2238`):
    /// `TRUKCAB1` with a trailer is `TRUKCAB2`, and `TRUKCAB2` without a
    /// trailer is `TRUKCAB1`.
    #[test]
    fn the_truck_cab_drives_with_the_handling_of_its_trailer() {
        assert_eq!(physics_model(TRUKCAB1, true), TRUKCAB2);
        assert_eq!(physics_model(TRUKCAB2, false), TRUKCAB1);
        // The other models keep their own handling.
        assert_eq!(physics_model(TRUKCAB1, false), TRUKCAB1);
        assert_eq!(physics_model(TRUKCAB2, true), TRUKCAB2);
        assert_eq!(physics_model(13, true), 13);
        assert_eq!(physics_model(65, false), 65);
    }
}
