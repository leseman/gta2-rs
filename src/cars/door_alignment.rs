//! The place of a pedestrian at the door of a car.
//!
//! `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`) is the function
//! that places a pedestrian in the animation of getting into a car and in
//! the animation of getting out of one: the ped walks to the door, climbs
//! into the car (`Char_Anim_state::Entering_Car_6`) and steps out of it
//! again (`Char_Anim_state::Exiting_Car_7`), and every frame of those
//! animations has its own place in the world.
//!
//! The function works in the frame of the car: it takes the offset of the
//! door out of the `CARI` section, moves it to the side of the car (the
//! same way `Car::GetDoorWorldPosition_43b5a0` does) and then shifts it by
//! the amount the animation phase needs.  At the end the vector is turned
//! with the heading of the car and the place of the car is added to it.
//!
//! The engine's angles are `Ang16` (a full turn is 65536); the rebuild
//! counts them in degrees, like the rest of the game.

use crate::cars::physics::rotate_vector;
use crate::sty::door_info;

/// One sprite pixel in tiles (`gPixelsToFix16`).
const PIXELS_TO_TILES: f32 = 1.0 / 64.0;

/// The distance of a ped from its centre (`gCharB4_WorldCollisionOffset`).
const WORLD_COLLISION_OFFSET: f32 = 0.2;

/// The phase of the animation of the ped at the door.
///
/// The phases are the animation frames of `Char_Anim_state::Entering_Car_6`
/// and `Char_Anim_state::Exiting_Car_7`; the phase 99 is the ped that is
/// pulled out of a car (`Char_Anim_state::Getting_pulled_out_of_car_8`).
pub const PHASE_PULLED_OUT: u8 = 99;

/// The place of the ped at the door of a car and the way it looks there.
///
/// `CarDoorAlignmentSolver`: the place of the ped in the world and the
/// angle it faces while it is there.  The angle is the heading of the car,
/// turned by 90 or 180 degrees, depending on the side of the car the door
/// is on and on the phase of the animation.
pub fn door_alignment(
    phase: u8,
    car_x: f32,
    car_y: f32,
    car_rotation: f32,
    door_index: usize,
    door: &door_info,
) -> (f32, f32, f32) {
    let mut x = door.rx as f32 * PIXELS_TO_TILES;
    let mut y = door.ry as f32 * PIXELS_TO_TILES;
    let mut angle = car_rotation;

    // A door whose offset is a whole tile to the side is a door in the
    // middle of the car: the engine brings it back to the middle of the car
    // and remembers that the offset was past the tile.
    let mut past_tile = false;
    if x >= 1.0 {
        x -= 1.0;
        past_tile = true;
    } else if x <= -1.0 {
        x += 1.0;
        past_tile = true;
    }

    match door_index {
        // The doors 0 and 2 are on the left side of the car, the doors 1
        // and 3 on its right side.
        0 | 2 => {
            // A door in the middle of the car is at its back: the ped
            // stands behind the car.
            let mut front = false;
            if x == 0.0 {
                y -= WORLD_COLLISION_OFFSET;
                front = true;
            } else {
                if x < 0.0 {
                    x -= WORLD_COLLISION_OFFSET;
                } else {
                    x += WORLD_COLLISION_OFFSET;
                }
                if past_tile {
                    y -= 0.1;
                    match phase {
                        0 => x -= 0.2,
                        1 => x -= 0.1 + 0.06,
                        2 => x -= 0.1 + 0.02,
                        3 => x -= 0.08,
                        4 => x -= 0.04,
                        6 => x += 0.04,
                        7 => x += 0.08,
                        _ => {}
                    }
                }
            }
            if front {
                // The ped stands behind the car and reaches for the door.
                match phase {
                    0 => y += 0.2,
                    1 => y += 0.1 + 0.06,
                    2 => y += 0.1 + 0.02,
                    3 => y += 0.08,
                    4 => y += 0.04,
                    6 => y -= 0.04,
                    7 => y -= 0.06,
                    _ => {}
                }
            } else if !past_tile {
                // The ped walks along the side of the car to the door.
                match phase {
                    0 => {
                        y -= 0.1;
                        x -= 0.1;
                    }
                    1 => {
                        y -= 0.1;
                        x -= 0.05;
                    }
                    2 => y -= 0.1,
                    3 => {
                        y -= 0.1;
                        x += 0.05;
                    }
                    4 => {
                        y -= 0.05;
                        x -= 0.1;
                    }
                    5 => {
                        y -= 0.05;
                        x -= 0.1 + 0.05;
                    }
                    6 => {
                        y -= 0.05;
                        x -= 0.2;
                    }
                    7 => {
                        y -= 0.05;
                        x -= 0.2 + 0.05;
                    }
                    8 => {
                        y -= 0.05;
                        x -= 0.3;
                    }
                    9..=12 => {
                        y -= 0.02 + 0.1;
                        x -= 0.04;
                    }
                    PHASE_PULLED_OUT => x += 0.1,
                    _ => {}
                }
            }
            // The ped looks at the car while it is at the door.
            angle = if front {
                car_rotation + 180.0
            } else {
                car_rotation + 90.0
            };
        }
        1 | 3 => {
            x -= WORLD_COLLISION_OFFSET;
            if past_tile {
                y -= 0.1;
                match phase {
                    0 => x += 0.2,
                    1 => x += 0.1 + 0.06,
                    2 => x += 0.1 + 0.02,
                    3 => x += 0.08,
                    4 => x += 0.04,
                    6 => x -= 0.04,
                    7 => x -= 0.08,
                    _ => {}
                }
                angle = car_rotation - 90.0;
            } else {
                match phase {
                    0 => {
                        y -= 0.1;
                        x += 0.1;
                        angle = car_rotation + 180.0;
                    }
                    1 => {
                        y -= 0.1;
                        x += 0.05;
                        angle = car_rotation + 180.0;
                    }
                    2 => {
                        y -= 0.1;
                        angle = car_rotation + 180.0;
                    }
                    3 => {
                        y -= 0.1;
                        x -= 0.05;
                        angle = car_rotation + 180.0;
                    }
                    5 => {
                        y -= 0.05;
                        x += 0.1 + 0.05;
                        angle = car_rotation;
                    }
                    6 => {
                        y -= 0.05;
                        x += 0.2;
                        angle = car_rotation;
                    }
                    7 => {
                        y -= 0.05;
                        x += 0.2 + 0.05;
                        angle = car_rotation;
                    }
                    4 | 8 => {
                        y -= 0.05;
                        x += 0.1;
                        angle = car_rotation;
                    }
                    9..=12 => {
                        y -= 0.1;
                        x += 0.04;
                        angle = car_rotation + 90.0;
                    }
                    PHASE_PULLED_OUT => {
                        x -= 0.1;
                        angle = car_rotation;
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    // `Ang16::RotateVector`: the offset of the door is turned with the
    // heading of the car, and the place of the car is added to it.
    let (dx, dy) = rotate_vector((x, y), car_rotation);
    (car_x + dx, car_y + dy, angle.rem_euclid(360.0))
}

/// The offset of the door is a whole tile to the side.
///
/// `Car::IsDoorOffsetLarge_43B540`: the ped that gets into a car with such
/// a door uses a different animation - it climbs into the car through the
/// door in the middle of the car.
pub fn door_offset_is_large(door: &door_info) -> bool {
    (door.rx as f32 * PIXELS_TO_TILES).abs() >= 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The door of a car of the shipped style file: the model 0 of
    /// `wil.sty` has two doors, 16 pixels to the left and to the right of
    /// the middle of the car and 3 pixels behind it.
    fn door(rx: i8, ry: i8) -> door_info {
        door_info { rx, ry }
    }

    /// The place of the ped at the door, with the car at the origin and
    /// driving to the south (the angle 0).
    fn at_origin(phase: u8, door_index: usize, door: &door_info) -> (f32, f32, f32) {
        door_alignment(phase, 0.0, 0.0, 0.0, door_index, door)
    }

    #[test]
    fn the_ped_stands_at_the_door_of_the_car() {
        // The first door of a car is on its left side: the local x axis
        // points to the left of the car, the local y axis to its front.
        let (x, y, angle) = at_origin(0, 0, &door(16, 3));
        // The door itself is at 0.375 to the left of the middle of the car
        // (`Car::GetDoorWorldPosition_43b5a0`); the ped stands a little
        // behind it.
        assert!((x - 0.35).abs() < 1e-6, "x = {x}");
        assert!((y - (3.0 / 64.0 - 0.1)).abs() < 1e-6, "y = {y}");
        // The ped looks at the car: the car drives to the south, the ped
        // stands to its east and faces the west.
        assert!((angle - 90.0).abs() < 1e-6, "angle = {angle}");
    }

    #[test]
    fn the_ped_walks_along_the_car_to_the_door() {
        // The first frames of `Char_Anim_state::Entering_Car_6` move the
        // ped towards the door.
        let (x0, _, _) = at_origin(0, 0, &door(16, 3));
        let (x1, _, _) = at_origin(1, 0, &door(16, 3));
        let (x2, _, _) = at_origin(2, 0, &door(16, 3));
        let (x3, _, _) = at_origin(3, 0, &door(16, 3));
        assert!(x1 > x0, "the ped comes closer to the door: {x0} -> {x1}");
        assert!(x2 > x1, "the ped comes closer to the door: {x1} -> {x2}");
        assert!(x3 > x2, "the ped comes closer to the door: {x2} -> {x3}");
        // The ped of the phase 8 is pulled out of the car and stands
        // further away from it.
        let (x8, _, _) = at_origin(8, 0, &door(16, 3));
        assert!(x8 < x3, "the ped that is pulled out stands away: {x8}");
    }

    #[test]
    fn the_ped_at_the_door_in_the_middle_of_the_car_stands_behind_it() {
        // A door whose offset is a whole tile to the side is a door in the
        // middle of the car: the ped stands behind the car and faces it.
        let (x, y, angle) = at_origin(0, 2, &door(64, -43));
        assert!(x.abs() < 1e-6, "x = {x}");
        assert!((y - (-43.0 / 64.0)).abs() < 1e-6, "y = {y}");
        assert!((angle - 180.0).abs() < 1e-6, "angle = {angle}");
    }

    #[test]
    fn the_place_of_the_ped_turns_with_the_car() {
        // A car that drives to the east (the angle 90) has its left door
        // to the north: the ped is north of the car and faces the south.
        let (x, y, angle) = door_alignment(0, 10.0, 20.0, 90.0, 0, &door(16, 3));
        assert!((x - (10.0 + 3.0 / 64.0 - 0.1)).abs() < 1e-6, "x = {x}");
        assert!((y - (20.0 - 0.35)).abs() < 1e-6, "y = {y}");
        assert!((angle - 180.0).abs() < 1e-6, "angle = {angle}");
    }

    #[test]
    fn the_door_in_the_middle_of_the_car_has_a_large_offset() {
        assert!(door_offset_is_large(&door(64, -43)));
        assert!(door_offset_is_large(&door(-64, 0)));
        assert!(!door_offset_is_large(&door(16, 3)));
    }
}
