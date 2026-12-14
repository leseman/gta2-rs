//! The ped at the door of a car: the animation of getting in and out.
//!
//! The engine's ped does not jump into a car: it walks to the door, opens
//! the door and climbs in (`Char_Anim_state::Entering_Car_6`), and it
//! climbs out of the car again when it leaves it
//! (`Char_Anim_state::Exiting_Car_7`).  Both animations place the ped in
//! the world with `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`),
//! and both have their own art in the sprite set of the ped.
//!
//! This module holds the state of that animation: the car, the door of the
//! car, the frame of the animation and the ticks it has been shown.  The
//! renderer moves the ped and draws it
//! (`MapRenderer::service_player_car_transition`).

use super::*;

/// The kind of the animation of the ped at the door of a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum CarAnim {
    /// The ped climbs into the car (`Char_Anim_state::Entering_Car_6`).
    Entering,
    /// The ped climbs out of the car (`Char_Anim_state::Exiting_Car_7`).
    Exiting,
}

/// The frames of the animation of the ped that climbs into a car.
///
/// `Char::UpdateAnimState_546360`: the ped walks to the door (the frames
/// 0 to 3), climbs into the car (the frames 4 to 7) and is in the car in
/// the frame 8.
const ENTER_FRAMES: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7, 8];

/// The frames of the animation of the ped that takes the car away from its
/// driver.
///
/// The ped pulls the driver out of the car (`Char_Anim_state::Carjacking_9`,
/// the frames 9 to 12) before it climbs in itself.
const ENTER_FRAMES_HIJACK: &[u8] = &[0, 1, 2, 3, 9, 10, 11, 12, 4, 5, 6, 7, 8];

/// The frames of the animation of the ped that climbs out of a car.
///
/// `Char::UpdateAnimState_546360`: the ped climbs out of the car (the
/// frames 0 to 3), walks away from it (the frames 4 to 7) and stands on
/// the ground in the frame 8.
const EXIT_FRAMES: &[u8] = &[0, 1, 2, 3, 4, 5, 6, 7, 8];

/// The frame in which the ped is in the car or on the ground again.
const LAST_FRAME: u8 = 8;

/// The frame in which the ped climbs into the car.
///
/// `Char_Anim_state::Entering_Car_6`: the ped walks to the door in the
/// frames 0 to 3 and climbs into the car in the frames 4 to 7.
const ENTER_CLIMB_FRAME: u8 = 4;

/// The car the ped is getting into or out of.
///
/// `Char::mTargetCar` and `Ped::mTargetCarDoor` with the animation of the
/// ped at the door of the car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) struct CarTransition {
    /// The index of the car in the list of the parked cars.
    pub(in crate::renderer) car_index: usize,
    /// The door of the car the ped uses (`mTargetCarDoor`).
    pub(in crate::renderer) door_index: usize,
    /// The kind of the animation.
    pub(in crate::renderer) anim: CarAnim,
    /// The frames of the animation.
    frames: &'static [u8],
    /// The place in the list of the frames of the animation.
    pub(in crate::renderer) step: usize,
    /// The ticks spent in the current frame (`field_70_frame_timer`).
    pub(in crate::renderer) timer: u32,
}

impl CarTransition {
    /// The ped climbs into the car.
    ///
    /// A car that has a driver is taken away from it: the ped pulls the
    /// driver out of the car before it climbs in itself.
    pub(in crate::renderer) fn entering(car_index: usize, door_index: usize, hijack: bool) -> Self {
        Self {
            car_index,
            door_index,
            anim: CarAnim::Entering,
            frames: if hijack {
                ENTER_FRAMES_HIJACK
            } else {
                ENTER_FRAMES
            },
            step: 0,
            timer: 0,
        }
    }

    /// The ped climbs out of the car.
    pub(in crate::renderer) fn exiting(car_index: usize, door_index: usize) -> Self {
        Self {
            car_index,
            door_index,
            anim: CarAnim::Exiting,
            frames: EXIT_FRAMES,
            step: 0,
            timer: 0,
        }
    }

    /// The animation frame of the ped (`field_68_animation_frame`).
    pub(in crate::renderer) fn frame(&self) -> u8 {
        self.frames.get(self.step).copied().unwrap_or(LAST_FRAME)
    }

    /// The phase of the animation: the place of the ped at the door.
    ///
    /// `CarDoorAlignmentSolver` is called with the animation frame of the
    /// ped while it climbs in, and with the frame counted backwards while
    /// it climbs out.
    pub(in crate::renderer) fn phase(&self, door_large: bool) -> u8 {
        let frame = self.frame();
        if door_large {
            // The ped climbs through the door in the middle of the car: it
            // moves the other way.
            return match self.anim {
                CarAnim::Entering => 7u8.saturating_sub(frame),
                CarAnim::Exiting => frame,
            };
        }
        match self.anim {
            CarAnim::Entering => frame,
            CarAnim::Exiting => match frame {
                0 => 7,
                1 => 6,
                2 => 5,
                3 => 4,
                4..=7 => frame - 4,
                _ => 0,
            },
        }
    }

    /// The sprite of the ped at the door, as the offset from the base of
    /// the ped.
    ///
    /// `Char::UpdateAnimState_546360`: the ped that climbs into the car
    /// shows the sprites `baseId + 24 + frame` and `baseId + 28 + frame`,
    /// the ped that takes the car away from its driver shows the sprites
    /// `baseId + 19 + frame`, and the ped that climbs out of the car shows
    /// the sprites `baseId + 36 - frame` and then `baseId + 24 + frame`.
    ///
    /// The art of the whole range is loaded, so the offset is also the
    /// place of the sprite in the sprite set of the ped at the door.
    pub(in crate::renderer) fn sprite(&self, door_large: bool) -> usize {
        let frame = self.frame();
        if door_large {
            // The ped climbs through the door in the middle of the car: it
            // shows the walking art of the ped (`baseId + frame`).
            return frame as usize;
        }
        match self.anim {
            CarAnim::Entering => match frame {
                0..=3 => 24 + frame as usize,
                4..=7 => 28 + frame as usize,
                9..=12 => 19 + frame as usize,
                _ => 24,
            },
            CarAnim::Exiting => match frame {
                0 => 36,
                1 => 35,
                2 => 34,
                3 => 33,
                4..=7 => 24 + frame as usize,
                _ => 36,
            },
        }
    }

    /// The ticks the current frame is shown.
    ///
    /// The engine's animation advances the frame when the frame timer is
    /// past the delay of the frame, so a frame is shown for `delay + 1`
    /// ticks.
    pub(in crate::renderer) fn frame_delay(&self, door_large: bool) -> u32 {
        let frame = self.frame();
        if door_large {
            // The ped climbs through the door in the middle of the car.
            return match self.anim {
                CarAnim::Entering => 1,
                CarAnim::Exiting => 0,
            };
        }
        match self.anim {
            CarAnim::Entering => match frame {
                0 => 5,
                1..=3 => 3,
                4..=7 => 1,
                9..=12 => 2,
                _ => 1,
            },
            CarAnim::Exiting => match frame {
                0..=3 => 3,
                4..=7 => 1,
                _ => 1,
            },
        }
    }

    /// The tick of the animation: the frame timer is bumped, and the frame
    /// advances when the timer is past the delay of the frame.
    ///
    /// The engine bumps the timer at the top of
    /// `Char::UpdateAnimState_546360` and advances the frame at its end.
    pub(in crate::renderer) fn begin_tick(&mut self) {
        self.timer += 1;
    }

    /// The frame advances when the timer is past the delay of the frame.
    pub(in crate::renderer) fn advance(&mut self, door_large: bool) {
        if self.timer > self.frame_delay(door_large) {
            self.timer = 0;
            if self.step + 1 < self.frames.len() {
                self.step += 1;
            }
        }
    }

    /// The animation is over: the ped is in the car or on the ground.
    pub(in crate::renderer) fn is_finished(&self) -> bool {
        self.frame() == LAST_FRAME
    }

    /// The ped skips the walk to the door and climbs into the car at once.
    ///
    /// `Char_Anim_state::Entering_Car_6`: a ped that gets into a car whose
    /// door is already open does not walk to the door - it climbs into the
    /// car in the frame 4.
    pub(in crate::renderer) fn skip_to_climb(&mut self) {
        if let Some(step) = self
            .frames
            .iter()
            .position(|&frame| frame == ENTER_CLIMB_FRAME)
        {
            self.step = step;
        }
    }
}

impl MapRenderer {
    /// The offset of the door of a car (`CARI`).
    fn car_door_info(&self, car_index: usize, door_index: usize) -> Option<crate::sty::door_info> {
        let car = self.parked_cars.get(car_index)?;
        let doors = self.car_model_doors(car.model)?;
        doors.get(door_index).cloned()
    }

    /// The place of the ped at the door of a car and the way it looks there.
    ///
    /// `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`): the ped is
    /// placed next to the door of the car, turned towards it.
    pub(in crate::renderer) fn ped_at_car_door(
        &self,
        car_index: usize,
        door_index: usize,
        phase: u8,
    ) -> Option<(f32, f32, f32)> {
        let car = self.parked_cars.get(car_index)?;
        let door = self.car_door_info(car_index, door_index)?;
        Some(crate::cars::door_alignment::door_alignment(
            phase,
            car.x,
            car.y,
            car.rotation,
            door_index,
            &door,
        ))
    }

    /// The animation of the ped at the door of a car.
    ///
    /// `Char_Anim_state::Entering_Car_6` and `Char_Anim_state::Exiting_Car_7`
    /// with `CarDoorAlignmentSolver`: the ped is placed at the door of the
    /// car, the door opens and the ped climbs in - or out of the car.
    ///
    /// The animation runs on the logic tick of the game, like every other
    /// animation of the ped.
    pub(in crate::renderer) fn service_player_car_transition(&mut self, map: &GmpMap) {
        let Some(mut transition) = self.player.as_ref().and_then(|p| p.car_transition) else {
            return;
        };
        let Some(car) = self.parked_cars.get(transition.car_index) else {
            // The car is gone: the ped stands where it is.
            self.cancel_player_car_transition();
            return;
        };
        let Some(door) = self.car_door_info(transition.car_index, transition.door_index) else {
            self.cancel_player_car_transition();
            return;
        };
        let (car_x, car_y, car_rotation) = (car.x, car.y, car.rotation);
        // The height of the car: a car of the level script that stands on
        // the ground has the height 255 (`SCRCMD_PARKED_CAR_DECSET_3D`).
        let car_z = if car.z == 255.0 {
            map.ground_z(car_x, car_y).unwrap_or(car.z)
        } else {
            car.z
        };
        let door_large = crate::cars::door_alignment::door_offset_is_large(&door);
        // The frame timer is bumped at the top of the engine's animation
        // update (`Char::UpdateAnimState_546360`).
        transition.begin_tick();
        // The frame 8 is the end of the animation: the ped is in the car or
        // it stands on the ground.
        if transition.is_finished() {
            self.finish_player_car_transition(
                transition,
                door_large,
                (car_x, car_y, car_z, car_rotation),
            );
            return;
        }
        let entering = transition.anim == CarAnim::Entering;
        let frame = transition.frame();
        let timer = transition.timer;
        // The door of the car.
        //
        // `Char_Anim_state::Entering_Car_6`: the door of a car with a door
        // in the middle of it opens at once, the door of an ordinary car
        // opens in the fifth tick of the first frame of the animation.
        // `Char_Anim_state::Exiting_Car_7`: only the door of a car with a
        // door in the middle of it opens while the ped climbs out of it.
        if door_large {
            if frame == 0 {
                self.open_car_door(transition.car_index, transition.door_index);
            }
        } else if entering && frame == 0 && timer == 5 {
            self.open_car_door(transition.car_index, transition.door_index);
        }
        // `Char_Anim_state::Entering_Car_6`: a ped that gets into a car
        // whose door is already open climbs into the car at once.
        if entering
            && !door_large
            && frame == 0
            && timer == 1
            && self.car_door_is_active(transition.car_index, transition.door_index)
        {
            transition.skip_to_climb();
        }
        // The place of the ped and the art it shows.
        let phase = transition.phase(door_large);
        let Some((x, y, angle)) =
            self.ped_at_car_door(transition.car_index, transition.door_index, phase)
        else {
            self.cancel_player_car_transition();
            return;
        };
        let sprite = transition.sprite(door_large);
        let draw = match transition.anim {
            CarAnim::Entering => PlayerDraw::EnterCar { frame: sprite },
            CarAnim::Exiting => PlayerDraw::ExitCar { frame: sprite },
        };
        if let Some(player) = self.player.as_mut() {
            player.x = x;
            player.y = y;
            // The height of the ped at the door of the car.
            //
            // `Map_0x370::FindGroundZAboveCoord_4E4E50` (reG2
            // `Source/map_0x370.cpp:2661`): the ped is at the height of the
            // car - the ground above the height of the car is the height of
            // the car itself, when the ground below the ped is a block and
            // not a slope.
            player.z = car_z;
            player.angle = angle;
            player.draw = draw;
        }
        // The frame advances when the timer is past the delay of the frame.
        transition.advance(door_large);
        if let Some(player) = self.player.as_mut() {
            player.car_transition = Some(transition);
        }
    }

    /// Whether the door of a car is in the way (`Car_Door::IsStateActive`).
    fn car_door_is_active(&self, car_index: usize, door_index: usize) -> bool {
        self.parked_cars
            .get(car_index)
            .is_some_and(|car| car.doors.is_active(door_index))
    }

    /// The end of the animation of the ped at the door of a car.
    ///
    /// The frame 8 of `Char_Anim_state::Entering_Car_6` puts the ped
    /// behind the wheel (`ped_state_1::in_car_10`), the frame 8 of
    /// `Char_Anim_state::Exiting_Car_7` puts the ped back on the ground
    /// and closes the door of the car.
    fn finish_player_car_transition(
        &mut self,
        transition: CarTransition,
        door_large: bool,
        car: (f32, f32, f32, f32),
    ) {
        let (car_x, car_y, car_z, car_rotation) = car;
        match transition.anim {
            CarAnim::Entering => {
                if let Some(player) = self.player.as_mut() {
                    player.x = car_x;
                    player.y = car_y;
                    player.z = car_z;
                    player.angle = car_rotation;
                    player.set_in_car(true, Some(transition.car_index));
                    player.anim = PlayerAnim::Standing(FrameAnim::new());
                    player.car_transition = None;
                }
            }
            CarAnim::Exiting => {
                // The door of the car is closed when the ped is out of it
                // (`Char_Anim_state::Exiting_Car_7`: the last frame closes
                // the door - but only when the door is not in the middle
                // of the car).
                if !door_large {
                    self.close_car_door(transition.car_index, transition.door_index);
                }
                if let Some(player) = self.player.as_mut() {
                    player.anim = PlayerAnim::Standing(FrameAnim::new());
                    player.car_transition = None;
                }
            }
        }
    }

    /// The animation of the ped at the door of a car is over before it
    /// could finish: the ped stands where it is.
    fn cancel_player_car_transition(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.anim = PlayerAnim::Standing(FrameAnim::new());
            player.car_transition = None;
        }
    }
}
