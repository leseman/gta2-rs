//! The skid marks of the cars.
//!
//! The engine lays a skid mark under every wheel of a car that slides
//! (`CarPhysics::UpdateWheelSkidEffects_55DC00`, reG2
//! `Source/CarPhysics.cpp:1842`).  A mark is an object of the engine: it
//! lies flat on the ground, it is drawn in the layer of the block it lies
//! on and it lives six seconds (`Object::UpdateAnimation_5257D0`: the
//! object has four pictures and it changes to the next one every 45
//! ticks, so it is gone after 180 ticks).
//!
//! The pictures of the marks are the code objects 118 (small), 121
//! (medium), 253 (big) and 144 (huge) of the style file.  The brown, the
//! grey and the white marks are the same pictures with another palette
//! (`ObjectDefinitions::CloneRemappedDefinitions_533C90`, reG2
//! `Source/ObjectDefinitions.cpp:877`): the remap 3 is the brown, the
//! remap 4 the grey and the remap 5 the white.
//!
//! A car lays a mark when the wheels of an axle slip more than the skid
//! threshold of its model (`CarInfo_2C::mSkidThreshhold1` and
//! `mSkidThreshhold2`), or when the drive wheels are locked
//! (`mDriveWheelsLockedQ`: the handbrake of the driver or the wheels that
//! spin without grip).

use super::physics::{angle_of, rotate_vector, CarPhysics};
use super::slope::CarSurfaceType;

/// `kFP16One16th` (`Fix16(0x400, 0)`): 0.0625.
const ONE_SIXTEENTH: f32 = 0x400 as f32 / 16384.0;

/// `kFP16Quarter_6FDFD4` (`Fix16(0x1000, 0)`): 0.25.
const QUARTER: f32 = 0x1000 as f32 / 16384.0;

/// `kFpThreeEighths` (`kFpOne64th * 24`): 0.375.
const THREE_EIGHTHS: f32 = 24.0 / 64.0;

/// The colour of a skid mark: the surface the wheel slides on.
///
/// The engine passes the surface as a number to `get_skid_obj_type_55D490`:
/// 0 is the grey of the road, 1 the red, 2 the brown of the dirt and 3 the
/// white of the water.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkidColour {
    /// The grey marks of the road.
    Grey,
    /// The red marks.
    Red,
    /// The brown marks of the dirt.
    Brown,
    /// The white marks of the water.
    White,
}

impl SkidColour {
    /// The number of the surface in the engine (`get_skid_obj_type_55D490`).
    pub fn as_surface(self) -> u8 {
        match self {
            SkidColour::Grey => 0,
            SkidColour::Red => 1,
            SkidColour::Brown => 2,
            SkidColour::White => 3,
        }
    }

    /// The palette of the picture of the mark.
    ///
    /// The marks of the road have their own palette, the other colours are
    /// the pictures of the red marks with the palette of a code object
    /// remap (`ObjectDefinition::SetRemap_533110`, reG2
    /// `Source/ObjectDefinitions.cpp:367`).
    pub fn palette(self) -> crate::sty::SpritePalette {
        use crate::sty::SpritePalette;
        match self {
            SkidColour::Red => SpritePalette::Own,
            SkidColour::Brown => SpritePalette::CodeObjRemap(3),
            SkidColour::Grey => SpritePalette::CodeObjRemap(4),
            SkidColour::White => SpritePalette::CodeObjRemap(5),
        }
    }

    /// The ticks between two pictures of a mark of this colour
    /// (`mNextFrameMax`).
    ///
    /// The white marks are the clones of the red marks with the remap 5,
    /// and the engine gives them another frame time
    /// (`ObjectDefinitions::CloneRemappedDefinitions_533C90`, reG2
    /// `Source/ObjectDefinitions.cpp:897`).
    pub fn frame_max(self) -> u8 {
        match self {
            SkidColour::White => SKID_FRAME_MAX_WHITE,
            _ => SKID_FRAME_MAX,
        }
    }

    /// The ticks a mark of this colour lives.
    ///
    /// The mark has four pictures and it is gone when the animation has
    /// run through all of them (`Object::UpdateAnimation_5257D0`).
    pub fn lifetime(self) -> u8 {
        self.frame_max() * SKID_FRAMES
    }
}

/// The size of a skid mark: how long the wheel slid.
///
/// The engine has a picture of every size (`get_skid_obj_type_55D490`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkidSize {
    /// The small mark: the wheel slid less than a 16th of a tile.
    Small,
    /// The medium mark: the wheel slid less than a quarter of a tile.
    Medium,
    /// The big mark: the wheel slid less than three eighths of a tile.
    Big,
    /// The huge mark: the wheel slid more than three eighths of a tile.
    Huge,
}

/// The pictures of the marks: the code object of every size.
///
/// The engine uses the code objects 118 (small), 121 (medium), 253 (big)
/// and 144 (huge); the other colours are the same pictures with another
/// palette.
impl SkidSize {
    /// The code object of the pictures of this size.
    pub fn model(self) -> u16 {
        match self {
            SkidSize::Small => 118,
            SkidSize::Medium => 121,
            SkidSize::Big => 253,
            SkidSize::Huge => 144,
        }
    }

    /// The number of the pictures of the mark (`mNumFrames`).
    pub fn frames(self) -> usize {
        SKID_FRAMES as usize
    }
}

/// A skid mark on the ground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkidMark {
    /// The place of the mark, in tiles.
    pub x: f32,
    /// The place of the mark, in tiles.
    pub y: f32,
    /// The height of the mark, in tiles.
    pub z: f32,
    /// The angle of the mark: the direction the wheel slid to, in the
    /// convention of the engine (0 = south, growing counter-clockwise).
    pub rotation: f32,
    /// The size of the mark.
    pub size: SkidSize,
    /// The colour of the mark.
    pub colour: SkidColour,
    /// The ticks the mark is old.
    ///
    /// The engine changes the picture of the mark every 45 ticks and takes
    /// it away after 180 ticks (`Object::UpdateAnimation_5257D0`).
    pub age: u8,
}

/// The ticks between two pictures of a mark (`mNextFrameMax`).
///
/// The engine changes the picture of the marks every 45 ticks.
pub const SKID_FRAME_MAX: u8 = 45;

/// The ticks between two pictures of a white mark.
///
/// The white marks are the clones of the red marks with the remap 5, and
/// the engine gives them another frame time (`ObjectDefinitions::
/// CloneRemappedDefinitions_533C90`, reG2 `Source/ObjectDefinitions.cpp:897`).
pub const SKID_FRAME_MAX_WHITE: u8 = 3;

/// The number of the pictures of a mark (`mNumFrames`).
pub const SKID_FRAMES: u8 = 4;

/// The ticks a mark of the road lives (`mNumFrames * mNextFrameMax`).
pub const SKID_LIFETIME: u8 = SKID_FRAME_MAX * SKID_FRAMES;

/// The most marks the world can have at the same time.
///
/// The skid marks are the objects with the limit `instance_limit_kind::
/// limited_count_2` (`Object_5C::CreateObject_529C00`, reG2
/// `Source/Object_5C.cpp:3423`): the engine stops making marks when there
/// are 360 of them.
pub const SKID_MARK_LIMIT: usize = 360;

/// `get_skid_obj_type_55D490`: the size of the mark of a skid of `len`
/// tiles.
///
/// The engine measures the skid of the wheel in tiles: a skid of up to a
/// 16th of a tile is small, up to a quarter of a tile medium, up to three
/// eighths of a tile big and everything else huge.
pub fn skid_size(len: f32) -> SkidSize {
    if len <= ONE_SIXTEENTH {
        SkidSize::Small
    } else if len <= QUARTER {
        SkidSize::Medium
    } else if len <= THREE_EIGHTHS {
        SkidSize::Big
    } else {
        SkidSize::Huge
    }
}

/// `CarPhysics::UpdateWheelSkidEffects_55DC00`: the colour of the marks
/// of a car.
///
/// The engine reads the surface group of the block under the car
/// (`mBlockSpec`): the grass and the dirt (the groups 2 and 10) give the
/// brown marks, every other surface the grey ones.  The marks of the water
/// are white, but the engine does not ask for them here: it lays them when
/// the car drives into the water.
pub fn skid_colour(block_spec: u8) -> SkidColour {
    if block_spec == 2 || block_spec == 10 {
        SkidColour::Brown
    } else {
        SkidColour::Grey
    }
}

/// `CarPhysics::UpdateWheelSkidEffects_55DC00`: the skid marks of a car on
/// one tick.
///
/// `surface_below` answers what the map has under a point of the ground
/// (`Map_0x370::GetSurfaceTypeBelowCoord_4E52A0`): the water, a block or
/// nothing at all.
///
/// The engine lays the marks only of the cars that a player can see
/// (`Car::IsOnScreenForAnyPlayer`); the places of the marks of a car that
/// nobody can see are forgotten.
///
/// The function changes the state of the physics: the place of the last
/// mark of every wheel (`mLastSkidPos`) and the counter of the locked drive
/// wheels (`mDriveWheelsLockedQ`).
pub fn update_wheel_skid_effects(
    physics: &mut CarPhysics,
    half_width: f32,
    on_screen: bool,
    surface_below: &mut dyn FnMut(f32, f32) -> CarSurfaceType,
) -> Vec<SkidMark> {
    let mut marks = Vec::new();
    let colour = skid_colour(physics.block_spec);
    let rear_offset = physics.info.rear_wheel_offset;
    let front_offset = physics.info.front_wheel_offset;
    let on_water = physics.surface == CarSurfaceType::Water;

    if !on_screen {
        // The car is off screen: the engine forgets where the wheels laid
        // their last mark.
        physics.last_skid_pos = [None; 4];
    } else {
        // The rear wheels: the drive wheels of a car with rear drive.
        //
        // `mRearSkid >= gCarInfo_2C->mSkidThreshhold2` or the drive wheels
        // are locked and the drive is at the rear.
        if on_water {
            spawn_skid_segment(
                physics,
                0,
                (-half_width, rear_offset),
                SkidColour::White,
                surface_below,
                &mut marks,
            );
            spawn_skid_segment(
                physics,
                1,
                (half_width, rear_offset),
                SkidColour::White,
                surface_below,
                &mut marks,
            );
        } else if (physics.rear_skid >= physics.info.skid_threshold2
            || (physics.drive_wheels_locked > 0 && physics.info.rear_drive_bias > 0.0))
            && physics.surface != CarSurfaceType::Air
        {
            spawn_skid_segment(
                physics,
                0,
                (-half_width, rear_offset),
                colour,
                surface_below,
                &mut marks,
            );
            spawn_skid_segment(
                physics,
                1,
                (half_width, rear_offset),
                colour,
                surface_below,
                &mut marks,
            );
        } else {
            // The wheels do not slip: the next mark starts where the wheel
            // stands now.
            physics.last_skid_pos[0] = None;
            physics.last_skid_pos[1] = None;
        }

        // The front wheels: the drive wheels of a car with front drive.
        //
        // `mFrontSkid >= gCarInfo_2C->mSkidThreshhold1` or the drive wheels
        // are locked and the drive is at the front.
        if on_water {
            spawn_skid_segment(
                physics,
                3,
                (-half_width, front_offset),
                SkidColour::White,
                surface_below,
                &mut marks,
            );
            spawn_skid_segment(
                physics,
                2,
                (half_width, front_offset),
                SkidColour::White,
                surface_below,
                &mut marks,
            );
        } else if (physics.front_skid >= physics.info.skid_threshold1
            || (physics.drive_wheels_locked > 0 && physics.model.front_drive_bias > 0.0))
            && physics.surface != CarSurfaceType::Air
        {
            spawn_skid_segment(
                physics,
                3,
                (-half_width, front_offset),
                colour,
                surface_below,
                &mut marks,
            );
            spawn_skid_segment(
                physics,
                2,
                (half_width, front_offset),
                colour,
                surface_below,
                &mut marks,
            );
        } else {
            physics.last_skid_pos[3] = None;
            physics.last_skid_pos[2] = None;
        }
    }

    // The counter of the locked drive wheels runs down with every tick
    // (`CarPhysics::UpdateWheelSkidEffects_55DC00`).
    if physics.drive_wheels_locked > 0 {
        physics.drive_wheels_locked -= 1;
    }

    marks
}

/// `CarPhysics::SpawnSkidSegment_55D200`: the mark of one wheel.
///
/// The wheel leaves a mark between the place where it laid its last mark
/// and the place where it stands now.  The mark lies in the middle of the
/// two places and it points in the direction of the skid.
fn spawn_skid_segment(
    physics: &mut CarPhysics,
    wheel: usize,
    wheel_offset: (f32, f32),
    colour: SkidColour,
    surface_below: &mut dyn FnMut(f32, f32) -> CarSurfaceType,
    marks: &mut Vec<SkidMark>,
) {
    // The place of the wheel: the offset in the frame of the car, turned
    // with the heading of the car, plus the place of the car.
    let offset = rotate_vector(wheel_offset, physics.theta);
    let position = (offset.0 + physics.x, offset.1 + physics.y);
    let below = surface_below(position.0, position.1);
    if below == CarSurfaceType::NoBlock
        || (colour == SkidColour::White && below != CarSurfaceType::Water)
    {
        // There is nothing to lay the mark on: the next mark starts where
        // the wheel stands now.
        physics.last_skid_pos[wheel] = None;
        return;
    }
    if let Some(last) = physics.last_skid_pos[wheel] {
        let skid = (position.0 - last.0, position.1 - last.1);
        let len = (skid.0 * skid.0 + skid.1 * skid.1).sqrt();
        if len > 0.0 {
            marks.push(SkidMark {
                x: (last.0 + position.0) / 2.0,
                y: (last.1 + position.1) / 2.0,
                z: physics.z,
                rotation: angle_of(skid),
                size: skid_size(len),
                colour,
                age: 0,
            });
        }
    }
    physics.last_skid_pos[wheel] = Some(position);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_of_a_mark_follows_the_length_of_the_skid() {
        assert_eq!(skid_size(0.0), SkidSize::Small);
        assert_eq!(skid_size(1.0 / 16.0), SkidSize::Small);
        assert_eq!(skid_size(0.0626), SkidSize::Medium);
        assert_eq!(skid_size(0.25), SkidSize::Medium);
        assert_eq!(skid_size(0.2501), SkidSize::Big);
        assert_eq!(skid_size(0.375), SkidSize::Big);
        assert_eq!(skid_size(0.3751), SkidSize::Huge);
        assert_eq!(skid_size(1.0), SkidSize::Huge);
    }

    #[test]
    fn the_dirt_gets_the_brown_marks_and_the_road_the_grey_ones() {
        // The groups of the `SPEC` section: 2 is the grass and the dirt,
        // 10 the wall of grass and dirt.
        assert_eq!(skid_colour(2), SkidColour::Brown);
        assert_eq!(skid_colour(10), SkidColour::Brown);
        assert_eq!(skid_colour(1), SkidColour::Grey);
        assert_eq!(skid_colour(3), SkidColour::Grey);
        assert_eq!(skid_colour(4), SkidColour::Grey);
        assert_eq!(skid_colour(0), SkidColour::Grey);
    }

    #[test]
    fn the_colours_of_the_marks_are_the_surfaces_of_the_engine() {
        assert_eq!(SkidColour::Grey.as_surface(), 0);
        assert_eq!(SkidColour::Red.as_surface(), 1);
        assert_eq!(SkidColour::Brown.as_surface(), 2);
        assert_eq!(SkidColour::White.as_surface(), 3);
    }
}
