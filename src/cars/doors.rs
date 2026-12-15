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
//!
//! The door itself is a small state machine (`Car_Door`, reG2
//! `Source/Car_10.cpp`): the door opens and closes in four animation
//! frames, and every frame is a **delta sprite** of the style file (the
//! `DELX`/`DELS` chunks) that is drawn over the picture of the car.  The
//! bits of the deltas live in the same mask as the damage of the car
//! (`Car::mDamagedAreas`), so the door of a car and the dents of a car are
//! drawn the same way.

use super::physics::rotate_vector;
use crate::sty::door_info;

/// One sprite pixel in tiles (`gPixelsToFix16`).
const PIXELS_TO_TILES: f32 = 1.0 / 64.0;

/// The distance of a door from the side of the car (`kFpPoint2_6772BC`).
const DOOR_SIDE_OFFSET: f32 = 0.125;

/// The number of doors a car has at most (`Car::mDoors[4]`).
pub const DOORS_PER_CAR: usize = 4;

/// The delta of the first animation frame of every door.
///
/// `kDoorFirstDeltaIdx_61A808` (reG2 `Source/Car_10.cpp:5`): the door 0
/// uses the deltas 7 to 10 (`CarDeltaBitsEnum::BottomRightDoor1_7` to
/// `BottomRightDoor4_10`), the door 1 the deltas 24 to 27
/// (`BottomLeftDoor1_24` to `BottomLeftDoor4_27`), the door 2 the deltas 11
/// to 14 (`TopRightDoor1_11` to `TopRightDoor4_14`) and the door 3 the
/// deltas 28 to 31 (`TopLeftDoor1_28` to `TopLeftDoor4_31`).
const FIRST_DELTA_INDEX: [i8; DOORS_PER_CAR] = [7, 24, 11, 28];

/// The number of animation frames of a door.
const DOOR_FRAMES: i8 = 4;

/// Ticks a frame of the opening animation is shown (`mFrameDelay` = 2).
const OPEN_FRAME_DELAY: i8 = 2;

/// Ticks the opening animation waits before its first frame (`mFrameDelay`
/// = 4 in `Car_Door::Open_439E60`).
const OPEN_START_DELAY: i8 = 4;

/// Ticks a door that is open stays open (`mStayOpenTimer` = 50).
const STAY_OPEN_TICKS: u8 = 50;

/// The state of a door of a car (`car_door_state`, reG2
/// `Source/car_door_state.hpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorState {
    /// `inactive_0`: the car has no such door.
    Inactive,
    /// `open_1`: the door is open.
    Open,
    /// `opening_2`: the door is opening.
    Opening,
    /// `closing_3`: the door is closing.
    Closing,
    /// `about_to_close_4`: the door is about to close.
    AboutToClose,
    /// `close_requested_5`: the door was asked to close.
    CloseRequested,
    /// `closed_6`: the door is closed.
    Closed,
}

/// One door of a car (`Car_Door`, reG2 `Source/Car_10.hpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarDoor {
    /// The state of the door (`mState`).
    state: DoorState,
    /// The animation frame of the door (`mAnimationFrame`): 0 to 4.
    animation_frame: i8,
    /// The ticks the door waits before the next frame (`mFrameDelay`).
    frame_delay: i8,
    /// The delta of the first animation frame (`mFirstDeltaIdx`).
    first_delta_index: i8,
    /// The ticks the door stays open (`mStayOpenTimer`).
    stay_open_timer: u8,
}

impl CarDoor {
    /// `Car_Door::Init_439E40`: the door is closed and its first animation
    /// frame is the delta of the door.
    fn new(door_index: usize) -> Self {
        Self {
            state: DoorState::Closed,
            animation_frame: 0,
            frame_delay: 0,
            first_delta_index: FIRST_DELTA_INDEX[door_index],
            stay_open_timer: 0,
        }
    }

    /// A door the car does not have (`Car::InitDoors_441A70` calls
    /// `Car_Door::ResetState` for those).
    fn inactive() -> Self {
        Self {
            state: DoorState::Inactive,
            animation_frame: 0,
            frame_delay: 0,
            first_delta_index: 0,
            stay_open_timer: 0,
        }
    }

    /// The state of the door.
    pub fn state(&self) -> DoorState {
        self.state
    }

    /// `Car_Door::IsStateActive`: the door is neither inactive nor closed.
    ///
    /// The engine uses this to know whether the door of a car is in the
    /// way: a ped that gets into a car whose door is already open climbs
    /// into the car at once (`Char_Anim_state::Entering_Car_6`).
    pub fn is_active(&self) -> bool {
        !matches!(self.state, DoorState::Inactive | DoorState::Closed)
    }

    /// `Car_Door::IsStartingToOpen`: the door starts to open.
    ///
    /// The engine plays the sound of the door when it starts to open (reG2
    /// `Source/Car_10.hpp:38`): the door is opening, its animation frame is
    /// the first one and it does not wait any more.
    pub fn is_starting_to_open(&self) -> bool {
        self.state == DoorState::Opening && self.animation_frame == 0 && self.frame_delay == 0
    }

    /// `Car_Door::IsStartingToClose`: the door starts to close.
    ///
    /// The engine plays the sound of the door when it starts to close (reG2
    /// `Source/Car_10.hpp:44`): the door is closing and its animation frame
    /// is the second one.
    pub fn is_starting_to_close(&self) -> bool {
        self.state == DoorState::Closing && self.animation_frame == 1
    }

    /// `Car_Door::Open_439E60`: the door opens.
    ///
    /// A door that is open already stays open for another
    /// [`STAY_OPEN_TICKS`] ticks.
    pub fn open(&mut self) {
        match self.state {
            DoorState::Open | DoorState::Opening => {
                self.stay_open_timer = STAY_OPEN_TICKS;
            }
            DoorState::Closing
            | DoorState::AboutToClose
            | DoorState::CloseRequested
            | DoorState::Closed => {
                self.frame_delay = OPEN_START_DELAY;
                self.state = DoorState::Opening;
            }
            DoorState::Inactive => {}
        }
    }

    /// `Car_Door::Close_439EA0`: the door is asked to close.
    ///
    /// The door waits two ticks before it closes (`close_requested_5` ->
    /// `about_to_close_4` -> `closing_3`).  A door that is closed already
    /// stays closed.
    pub fn close(&mut self) {
        if matches!(self.state, DoorState::Open | DoorState::Opening) {
            self.state = DoorState::CloseRequested;
        }
    }

    /// `Car_Door::Service_439DA0`: one tick of the door.
    ///
    /// The door writes its animation frame into the delta mask of the car
    /// (`Car::mDamagedAreas`), so the picture of the car shows the door.
    pub fn service(&mut self, delta_mask: &mut u32) {
        match self.state {
            DoorState::Opening => self.animate_opening(delta_mask),
            DoorState::Closing => self.animate_closing(delta_mask),
            DoorState::CloseRequested => self.state = DoorState::AboutToClose,
            DoorState::AboutToClose => self.state = DoorState::Closing,
            DoorState::Open => {
                if self.stay_open_timer > 0 {
                    self.stay_open_timer -= 1;
                } else {
                    self.close();
                }
            }
            DoorState::Inactive | DoorState::Closed => {}
        }
    }

    /// `Car_Door::AnimateOpening_439CD0`: the door opens in four frames.
    fn animate_opening(&mut self, delta_mask: &mut u32) {
        if self.animation_frame != DOOR_FRAMES {
            if self.frame_delay == 0 {
                if self.animation_frame != 0 {
                    // The frame before is not shown any more.
                    *delta_mask &= !(1 << (self.first_delta_index + self.animation_frame - 1));
                }
                *delta_mask |= 1 << (self.first_delta_index + self.animation_frame);
                self.frame_delay = OPEN_FRAME_DELAY;
                self.animation_frame += 1;
            } else {
                self.frame_delay -= 1;
            }
        }
        if self.animation_frame == DOOR_FRAMES {
            self.state = DoorState::Open;
        }
    }

    /// `Car_Door::AnimateClosing_439D40`: the door closes in four frames.
    fn animate_closing(&mut self, delta_mask: &mut u32) {
        if self.animation_frame != 0 {
            *delta_mask &= !(1 << (self.first_delta_index + self.animation_frame - 1));
            self.animation_frame -= 1;
        }
        if self.animation_frame == 0 {
            self.state = DoorState::Closed;
        } else {
            *delta_mask |= 1 << (self.first_delta_index + self.animation_frame - 1);
        }
    }
}

/// The doors of a car (`Car::mDoors`).
///
/// A car has at most four doors (`Car::mDoors[4]`); the `CARI` section of
/// the style file says how many doors the car really has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CarDoors {
    doors: [CarDoor; DOORS_PER_CAR],
}

impl CarDoors {
    /// `Car::InitDoors_441A70`: the doors of the car are closed, the doors
    /// the car does not have are inactive.
    pub fn new(num_doors: usize) -> Self {
        let mut doors = [CarDoor::inactive(); DOORS_PER_CAR];
        for (index, door) in doors.iter_mut().enumerate() {
            if index < num_doors {
                *door = CarDoor::new(index);
            }
        }
        Self { doors }
    }

    /// The state of a door.
    pub fn state(&self, index: usize) -> DoorState {
        self.doors
            .get(index)
            .map(CarDoor::state)
            .unwrap_or(DoorState::Inactive)
    }

    /// `Car_Door::IsStateActive`: the door is neither inactive nor closed.
    pub fn is_active(&self, index: usize) -> bool {
        self.doors.get(index).is_some_and(CarDoor::is_active)
    }

    /// `Car_Door::IsStartingToOpen`: the door starts to open.
    pub fn is_starting_to_open(&self, index: usize) -> bool {
        self.doors
            .get(index)
            .is_some_and(CarDoor::is_starting_to_open)
    }

    /// `Car_Door::IsStartingToClose`: the door starts to close.
    pub fn is_starting_to_close(&self, index: usize) -> bool {
        self.doors
            .get(index)
            .is_some_and(CarDoor::is_starting_to_close)
    }

    /// `Car_Door::Open_439E60`: the door opens.
    pub fn open(&mut self, index: usize) {
        if let Some(door) = self.doors.get_mut(index) {
            door.open();
        }
    }

    /// `Car_Door::Close_439EA0`: the door is asked to close.
    pub fn close(&mut self, index: usize) {
        if let Some(door) = self.doors.get_mut(index) {
            door.close();
        }
    }

    /// `Car::OpenAllDoors_43B380`: every door of the car opens.
    pub fn open_all(&mut self) {
        for door in &mut self.doors {
            door.open();
        }
    }

    /// `Car::CloseAllDoors_43B3D0`: every door of the car is asked to close.
    pub fn close_all(&mut self) {
        for door in &mut self.doors {
            door.close();
        }
    }

    /// `Car::ServiceDoors_441B00`: one tick of every door of the car.
    ///
    /// The doors write their animation frames into the delta mask of the
    /// car, so the picture of the car shows the open door.
    pub fn service(&mut self, delta_mask: &mut u32) {
        for door in &mut self.doors {
            door.service(delta_mask);
        }
    }
}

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

    /// The bit of the first frame of the door 0 (`CarDeltaBitsEnum::
    /// BottomRightDoor1_7`).
    const DOOR_0_FIRST_FRAME: u32 = 1 << 7;

    #[test]
    fn a_car_has_only_the_doors_of_its_model() {
        // `Car::InitDoors_441A70`: the doors of the car are closed, the
        // doors the car does not have are inactive.
        let doors = CarDoors::new(2);
        assert_eq!(doors.state(0), DoorState::Closed);
        assert_eq!(doors.state(1), DoorState::Closed);
        assert_eq!(doors.state(2), DoorState::Inactive);
        // A door that the car does not have does not open.
        let mut doors = doors;
        doors.open(2);
        assert_eq!(doors.state(2), DoorState::Inactive);
    }

    #[test]
    fn the_door_of_a_car_opens_in_four_frames() {
        // `Car_Door::AnimateOpening_439CD0`: the door waits four ticks and
        // then shows its four frames, every frame for three ticks.
        let mut doors = CarDoors::new(1);
        let mut mask = 0u32;
        doors.open(0);
        assert_eq!(doors.state(0), DoorState::Opening);
        // The first four ticks are the delay of the first frame.
        for _ in 0..4 {
            doors.service(&mut mask);
            assert_eq!(mask, 0, "the door is still closed");
        }
        // The fifth tick shows the first frame of the door.
        doors.service(&mut mask);
        assert_eq!(
            mask, DOOR_0_FIRST_FRAME,
            "the first frame of the door is shown"
        );
        // The door shows every frame for three ticks.  Only the frame of
        // the door is in the mask: the frame before is taken away again.
        for frame in [8, 9, 10] {
            for _ in 0..3 {
                doors.service(&mut mask);
            }
            assert_eq!(mask, 1 << frame, "the frame {frame} is shown");
        }
        // The last frame brings the door into the state "open".
        assert_eq!(doors.state(0), DoorState::Open);
    }

    #[test]
    fn the_door_of_a_car_closes_again() {
        // `Car_Door::Service_439DA0`: a door that is open and whose timer is
        // over asks to close; the door waits two ticks and then closes in
        // four frames, one frame per tick.
        let mut doors = CarDoors::new(1);
        let mut mask = 0u32;
        doors.open(0);
        for _ in 0..14 {
            doors.service(&mut mask);
        }
        assert_eq!(doors.state(0), DoorState::Open);
        // The tick after the door is open: the door asks to close.
        doors.service(&mut mask);
        assert_eq!(doors.state(0), DoorState::CloseRequested);
        // Two ticks later the door closes.
        doors.service(&mut mask);
        assert_eq!(doors.state(0), DoorState::AboutToClose);
        doors.service(&mut mask);
        assert_eq!(doors.state(0), DoorState::Closing);
        for frame in [9, 8, 7] {
            doors.service(&mut mask);
            assert_eq!(mask, 1 << frame, "the frame {frame} is shown");
        }
        doors.service(&mut mask);
        assert_eq!(doors.state(0), DoorState::Closed);
        assert_eq!(mask, 0, "the door is closed");
    }

    #[test]
    fn a_door_that_is_opened_again_stays_open() {
        // `Car_Door::Open_439E60`: a door that is open already stays open
        // for another 50 ticks.
        let mut doors = CarDoors::new(1);
        let mut mask = 0u32;
        doors.open(0);
        for _ in 0..14 {
            doors.service(&mut mask);
        }
        assert_eq!(doors.state(0), DoorState::Open);
        // The door is opened again while it is open.
        doors.open(0);
        for _ in 0..50 {
            doors.service(&mut mask);
            assert_eq!(doors.state(0), DoorState::Open, "the door stays open");
        }
        // Now the door closes on its own.
        doors.service(&mut mask);
        assert_eq!(doors.state(0), DoorState::CloseRequested);
    }
}
