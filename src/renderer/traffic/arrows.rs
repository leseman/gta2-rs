//! The road arrows of the map blocks.
//!
//! A road block carries four arrow bits (`gmp_block_info::field_A_arrows`):
//! the low nibble holds the green arrows, the high nibble the red ones.
//! The green arrow of a tile is the way a car may drive on it, the red
//! arrow the way it must not.
//!
//! The engine's `block_arrow` enum (see `map_0x370.hpp` of the
//! `CriminalRETeam/gta2_re` project):
//!
//! ```text
//! green_left_1 = 0x1   green_right_2 = 0x2   green_up_4 = 0x4   green_down_8 = 0x8
//! red_left_10  = 0x10  red_right_20  = 0x20  red_up_40   = 0x40  red_down_80  = 0x80
//! ```
//!
//! The `road_direction` of the engine (1 = up, 2 = down, 3 = right,
//! 4 = left) is the direction a car drives when it follows such an arrow.
//! `ReturnAngleFromRoadDirection_4F7940` turns it into an angle: up is
//! 180 degrees (north), right 90 (east), down 0 (south) and left 270
//! (west).

/// The green arrow bits of a road block (`block_arrow`, the low nibble of
/// `gmp_block_info::field_A_arrows`).
///
/// A green arrow shows the way a car may drive, a red one (the high nibble)
/// the way it may not.  See the notes §37.
pub(in crate::renderer) const BLOCK_ARROW_LEFT: u8 = 0x01;

pub(in crate::renderer) const BLOCK_ARROW_RIGHT: u8 = 0x02;

pub(in crate::renderer) const BLOCK_ARROW_UP: u8 = 0x04;

pub(in crate::renderer) const BLOCK_ARROW_DOWN: u8 = 0x08;

/// The mask of the green arrows (the low nibble of the arrow byte).
pub(in crate::renderer) const BLOCK_ARROW_GREEN_MASK: u8 = 0x0f;

/// The red arrow bit for the way a car must *not* drive left (`red_left_10`).
pub(in crate::renderer) const BLOCK_ARROW_RED_LEFT: u8 = 0x10;

/// The red arrow bit for the way a car must *not* drive right (`red_right_20`).
pub(in crate::renderer) const BLOCK_ARROW_RED_RIGHT: u8 = 0x20;

/// The red arrow bit for the way a car must *not* drive up (`red_up_40`).
pub(in crate::renderer) const BLOCK_ARROW_RED_UP: u8 = 0x40;

/// The red arrow bit for the way a car must *not* drive down (`red_down_80`).
pub(in crate::renderer) const BLOCK_ARROW_RED_DOWN: u8 = 0x80;

/// The mask of the red arrows (the high nibble of the arrow byte).
pub(in crate::renderer) const BLOCK_ARROW_RED_MASK: u8 = 0xf0;

/// The green arrows of a block: the ways a car may drive.
pub(in crate::renderer) fn green_arrows(arrows: u8) -> u8 {
    arrows & BLOCK_ARROW_GREEN_MASK
}

/// The red arrows of a block: the ways a car must not drive.
pub(in crate::renderer) fn red_arrows(arrows: u8) -> u8 {
    arrows & BLOCK_ARROW_RED_MASK
}

/// The engine's `road_direction` values.
pub(in crate::renderer) const ROAD_UP: u8 = 1;

pub(in crate::renderer) const ROAD_DOWN: u8 = 2;

pub(in crate::renderer) const ROAD_RIGHT: u8 = 3;

pub(in crate::renderer) const ROAD_LEFT: u8 = 4;

/// The green arrow bit of a road direction.
///
/// `Fix16_Rect::EveryTileMatchesArrowType_59DFB0` compares the green
/// nibble of a block with the arrow of the direction: "up" is `green_up_4`,
/// "down" is `green_down_8`, "right" is `green_right_2` and "left" is
/// `green_left_1`.
pub(in crate::renderer) fn arrow_bit_for_direction(dir: u8) -> u8 {
    match dir {
        ROAD_UP => BLOCK_ARROW_UP,
        ROAD_DOWN => BLOCK_ARROW_DOWN,
        ROAD_RIGHT => BLOCK_ARROW_RIGHT,
        ROAD_LEFT => BLOCK_ARROW_LEFT,
        _ => 0,
    }
}

/// Does the green arrow of a block match the wanted direction exactly?
///
/// The engine's `EveryTileMatchesArrowType_59DFB0` compares the *whole*
/// green nibble with the wanted arrow, so a tile with the green arrows
/// "up and down" does not match "up".
pub(in crate::renderer) fn block_matches_arrow(arrows: u8, dir: u8) -> bool {
    let bit = arrow_bit_for_direction(dir);
    bit != 0 && green_arrows(arrows) == bit
}

/// Does the block carry the arrow of a direction?
///
/// `RouteFinder::HasBlockDesiredArrow_588CA0` with the arrow type
/// `green_or_red_3`: the green bit and the red bit of the direction count
/// together.
fn has_arrow(arrows: u8, allow_red: bool, green: u8, red: u8) -> bool {
    arrows & green != 0 || (allow_red && arrows & red != 0)
}

/// The road direction of a block (`Map_0x370::GetArrowDirectionFromBlock_4E5FC0`).
///
/// The engine looks at the arrows in the order right, down, left, up and
/// takes the first one it finds.
///
/// With `allow_red` the red arrows count as well.  The traffic AI reads
/// them (`FollowRoadDirection_44A1F0` calls the engine's function with
/// `bDontFlip = true`), the spawner does not: a red arrow is the way a car
/// must *not* drive, and only 616 of the 16 460 road blocks of `wil.gmp`
/// carry one.
pub(in crate::renderer) fn arrow_direction_of_block(arrows: u8, allow_red: bool) -> Option<u8> {
    if has_arrow(arrows, allow_red, BLOCK_ARROW_RIGHT, BLOCK_ARROW_RED_RIGHT) {
        Some(ROAD_RIGHT)
    } else if has_arrow(arrows, allow_red, BLOCK_ARROW_DOWN, BLOCK_ARROW_RED_DOWN) {
        Some(ROAD_DOWN)
    } else if has_arrow(arrows, allow_red, BLOCK_ARROW_LEFT, BLOCK_ARROW_RED_LEFT) {
        Some(ROAD_LEFT)
    } else if has_arrow(arrows, allow_red, BLOCK_ARROW_UP, BLOCK_ARROW_RED_UP) {
        Some(ROAD_UP)
    } else {
        None
    }
}

/// The road direction of a block, from its green arrows only.
pub(in crate::renderer) fn arrow_direction_of(arrows: u8) -> Option<u8> {
    arrow_direction_of_block(arrows, false)
}

/// The angle of a `road_direction` (degrees, the §24 convention).
///
/// `ReturnAngleFromRoadDirection_4F7940`: up = 180 (north), right = 90
/// (east), down = 0 (south), left = 270 (west).
pub(in crate::renderer) fn angle_of_direction(dir: u8) -> f32 {
    match dir {
        ROAD_UP => 180.0,
        ROAD_DOWN => 0.0,
        ROAD_RIGHT => 90.0,
        ROAD_LEFT => 270.0,
        _ => 0.0,
    }
}

/// The lane step of a `road_direction`: the direction of the lanes that
/// lie side by side across the road.
///
/// `SpawnTrafficCar_582480` walks the lanes of the road: for a car that
/// drives north or south the lanes are side by side along the x axis, for
/// a car that drives east or west along the y axis.  The step points to
/// the right hand of the car, so a lane offset of `+1` is always the lane
/// to the right of the driver.
pub(in crate::renderer) fn lane_step(dir: u8) -> (f32, f32) {
    match dir {
        ROAD_UP => (1.0, 0.0),
        ROAD_DOWN => (-1.0, 0.0),
        ROAD_RIGHT => (0.0, 1.0),
        ROAD_LEFT => (0.0, -1.0),
        _ => (0.0, 0.0),
    }
}

/// The lateral offset of a lane slot (tiles to the right of the driver).
pub(in crate::renderer) fn perpendicular_offset(dir: u8, lane_offset: f32) -> (f32, f32) {
    let (step_x, step_y) = lane_step(dir);
    (step_x * lane_offset, step_y * lane_offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Green arrows (the ways a car may drive) and red arrows (the ways it
    /// must not) are separate nibbles of the arrow byte; the spawner only
    /// reads the green ones.
    #[test]
    fn green_and_red_arrows_are_separate() {
        let arrows =
            BLOCK_ARROW_LEFT | BLOCK_ARROW_DOWN | BLOCK_ARROW_RED_LEFT | BLOCK_ARROW_RED_UP;
        assert_eq!(green_arrows(arrows), BLOCK_ARROW_LEFT | BLOCK_ARROW_DOWN);
        assert_eq!(
            red_arrows(arrows),
            BLOCK_ARROW_RED_LEFT | BLOCK_ARROW_RED_UP
        );
        // `EveryTileMatchesArrowType_59DFB0` requires the whole green
        // nibble to be exactly the wanted arrow; the red ones don't matter.
        let left_only = BLOCK_ARROW_LEFT | BLOCK_ARROW_RED_LEFT | BLOCK_ARROW_RED_UP;
        assert!(block_matches_arrow(left_only, ROAD_LEFT));
        assert!(!block_matches_arrow(left_only, ROAD_UP)); // red up is not green up
    }
}
