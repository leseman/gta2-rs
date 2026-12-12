//! The doors of a car.
//!
//! The `CARI` section of the style file holds the place of every door of
//! every car model: the number of the doors and, for every door, its offset
//! in the frame of the car (`gtx_0x106C::get_car_door_data`).
//!
//! `Car::GetDoorWorldPosition_43b5a0` turns the offset of a door into a
//! place in the world: the engine moves the offset to the side of the car,
//! rotates it with the heading of the car and adds the place of the car.
//! The player and the pedestrians of the game step out of a car through
//! such a door (`Ped::ExitCarStateMachine_46C250`), and they get in through
//! it as well (`Ped::FindUsableCarDoor_467090`).

use super::physics::rotate_vector;
use crate::sty::door_info;

/// One sprite pixel in tiles (`gPixelsToFix16`).
const PIXELS_TO_TILES: f32 = 1.0 / 64.0;

/// The distance of a door from the side of the car (`kFpPoint2_6772BC`).
const DOOR_SIDE_OFFSET: f32 = 0.125;

/// The place of a door in the frame of the car, in tiles.
///
/// `Car::GetDoorWorldPosition_43b5a0`: the offset of the door is a point in
/// the frame of the car, the engine moves it away from the middle of the
/// car.  A door whose offset is a whole tile to the side is a door in the
/// middle of the car (the boot of a car with three doors): the engine
/// brings it back to the middle and moves it to the back of the car.
pub fn door_offset(door_index: usize, door: &door_info) -> (f32, f32) {
    let mut x = door.rx as f32 * PIXELS_TO_TILES;
    let mut y = door.ry as f32 * PIXELS_TO_TILES;
    // A door whose offset is a whole tile to the side is a door in the
    // middle of the car.
    if x >= 1.0 {
        x -= 1.0;
    } else if x <= -1.0 {
        x += 1.0;
    }
    match door_index {
        // The doors 0 and 2 are on the left side of the car, the doors 1
        // and 3 on its right side (`Car::IsStoppedWithPavementAtDoor_43B140`
        // uses the same order).
        0 => x += DOOR_SIDE_OFFSET,
        1 | 3 => x -= DOOR_SIDE_OFFSET,
        2 => {
            if x == 0.0 {
                // The door in the middle of the car is at its back.
                y -= DOOR_SIDE_OFFSET;
            } else if x < 0.0 {
                x -= DOOR_SIDE_OFFSET;
            } else {
                x += DOOR_SIDE_OFFSET;
            }
        }
        _ => {}
    }
    (x, y)
}

/// The place of a door of a car in the world, in tiles.
///
/// `Car::GetDoorWorldPosition_43b5a0`: the offset of the door is rotated
/// with the heading of the car (`Ang16::RotateVector_41FC90`) and the place
/// of the car is added to it.
pub fn door_world_position(
    car_x: f32,
    car_y: f32,
    rotation_degrees: f32,
    door_index: usize,
    door: &door_info,
) -> (f32, f32) {
    let (x, y) = door_offset(door_index, door);
    let (dx, dy) = rotate_vector((x, y), rotation_degrees);
    (car_x + dx, car_y + dy)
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

    #[test]
    fn the_door_of_a_car_is_at_the_side_of_the_car() {
        // The first door of a car is on its left side: the local x axis
        // points to the left of the car, the local y axis to its front.
        let (x, y) = door_offset(0, &door(16, 3));
        assert!((x - (16.0 / 64.0 + 0.125)).abs() < 1e-6, "x = {x}");
        assert!((y - 3.0 / 64.0).abs() < 1e-6, "y = {y}");
        // The second door is on the right side.
        let (x, y) = door_offset(1, &door(-16, 3));
        assert!((x + 16.0 / 64.0 + 0.125).abs() < 1e-6, "x = {x}");
        assert!((y - 3.0 / 64.0).abs() < 1e-6, "y = {y}");
    }

    #[test]
    fn the_door_in_the_middle_of_the_car_is_at_its_back() {
        // A door whose offset is a whole tile to the side is a door in the
        // middle of the car: the engine brings it back to the middle and
        // moves it to the back of the car.
        let (x, y) = door_offset(2, &door(64, -43));
        assert!(x.abs() < 1e-6, "x = {x}");
        assert!((y - (-43.0 / 64.0 - 0.125)).abs() < 1e-6, "y = {y}");
    }

    #[test]
    fn the_door_of_a_car_turns_with_the_car() {
        // A car that drives to the south (the angle 0) has its left door
        // to the east.
        let (x, y) = door_world_position(10.0, 20.0, 0.0, 0, &door(16, 0));
        assert!((x - (10.0 + 0.375)).abs() < 1e-6, "x = {x}");
        assert!((y - 20.0).abs() < 1e-6, "y = {y}");
        // A car that drives to the east (the angle 90) has its left door
        // to the north.
        let (x, y) = door_world_position(10.0, 20.0, 90.0, 0, &door(16, 0));
        assert!((x - 10.0).abs() < 1e-6, "x = {x}");
        assert!((y - (20.0 - 0.375)).abs() < 1e-6, "y = {y}");
    }
}
