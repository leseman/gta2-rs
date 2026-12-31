//! The ped at the door of a car: the walk to the door and the animation of
//! getting in and out of the car.
//!
//! The engine's ped does not jump into a car: it walks to the door, opens
//! the door and climbs in (`Char_Anim_state::Entering_Car_6`), and it
//! climbs out of the car again when it leaves it
//! (`Char_Anim_state::Exiting_Car_7`).  Both animations place the ped in
//! the world with `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`),
//! and both have their own art in the sprite set of the ped.
//!
//! The walk to the door comes before the animation: the engine's ped runs
//! to the car while the car is more than a tile away
//! (`Ped::EnterCarStateMachine_46BDC0`), and it climbs into the car when it
//! is at the door.
//!
//! This module holds the state of the walk and of the animation: the car,
//! the door of the car, the frame of the animation and the ticks it has
//! been shown.  The renderer moves the ped and draws it
//! (`MapRenderer::service_player_car_transition`).

use super::peds::{angle_between, PED_HALF_SIZE};
use super::*;

/// The kind of the animation of the ped at the door of a car.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum CarAnim {
    /// The ped climbs into the car (`Char_Anim_state::Entering_Car_6`).
    Entering,
    /// The ped climbs out of the car (`Char_Anim_state::Exiting_Car_7`).
    Exiting,
}

/// The state of the animation of the ped at the door of a car.
///
/// `Char::field_68_animation_frame` and `Char::field_70_frame_timer`: the
/// frame of the animation and the ticks it has been shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) struct CarAnimState {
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

/// The distance at which the ped is at the door of the car, in tiles.
///
/// `Ped::EnterCarStateMachine_46BDC0` (reG2 `Source/Ped.cpp:9831`): the
/// ped starts the animation of getting into the car when it is
/// `kFpFiveThirtySeconds` = 5/32 of a tile away from the middle of the
/// car.  The ped runs into the car - the collision with the car stops it
/// - so it is at the door of the car when it touches it.
pub(in crate::renderer) const CAR_ENTER_DISTANCE: f32 = 5.0 / 32.0;

/// The distance at which the ped gives up on the car, in tiles.
///
/// `Ped::EnterCarStateMachine_46BDC0`: the ped fails its objective when
/// the car is more than four tiles away (`kFpFour`).
pub(in crate::renderer) const CAR_ENTER_RANGE: f32 = 4.0;

/// The ticks the ped may stand still before it gives up on the car.
///
/// The engine's ped uses a pathfinder (`Ped::UpdateMovementTowardsTarget`)
/// and gives up when it finds no path.  The rebuild walks straight to the
/// car, so the ped gives up when it cannot move any more.
pub(in crate::renderer) const CAR_WALK_STUCK_TICKS: u32 = 30;

/// The distance of the ped to the car, in tiles.
///
/// `gDistanceToTarget`: the engine measures the distance to its target as
/// the bigger of the two distances on the axes (`Fix16::Max`), so the
/// distance is the one of a square and not the one of a circle.
pub(in crate::renderer) fn car_distance(px: f32, py: f32, car_x: f32, car_y: f32) -> f32 {
    (px - car_x).abs().max((py - car_y).abs())
}

/// Does the ped touch the car?
///
/// The engine's ped stops walking when it collides with a sprite
/// (`Ped::EnterCarStateMachine_46BDC0`: the ped only walks while it does
/// not collide with the car), so a ped that touches the car is at its
/// door.
fn ped_touches_car(px: f32, py: f32, pz: f32, car: &ParkedCarSprite) -> bool {
    (px - car.x).abs() < car.half_w + PED_HALF_SIZE
        && (py - car.y).abs() < car.half_h + PED_HALF_SIZE
        && pz >= car.z
        && pz < car.z + 1.0
}

/// The transition of the ped at the door of a car.
///
/// The engine's ped walks to the door of the car
/// (`Ped::EnterCarStateMachine_46BDC0`) and then climbs into the car
/// (`Char_Anim_state::Entering_Car_6`) or out of it
/// (`Char_Anim_state::Exiting_Car_7`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum CarTransition {
    /// The ped walks to the door of the car.
    Walking {
        /// The index of the car in the list of the parked cars.
        car_index: usize,
        /// The door of the car the ped uses (`mTargetCarDoor`).
        door_index: usize,
        /// The car has a driver that the ped takes away from it.
        hijack: bool,
        /// The ticks the ped walked without moving.
        stuck: u32,
    },
    /// The ped climbs into the car.
    Entering(CarAnimState),
    /// The ped climbs out of the car.
    Exiting(CarAnimState),
}

impl CarTransition {
    /// The transition of the animation of the ped at the door of a car.
    fn animation(anim: CarAnimState) -> Self {
        match anim.anim {
            CarAnim::Entering => CarTransition::Entering(anim),
            CarAnim::Exiting => CarTransition::Exiting(anim),
        }
    }

    /// The index of the car the ped walks to, climbs into or out of.
    pub(in crate::renderer) fn target_car(&self) -> usize {
        match self {
            CarTransition::Walking { car_index, .. } => *car_index,
            CarTransition::Entering(anim) | CarTransition::Exiting(anim) => anim.car_index,
        }
    }

    /// A car the ped walks to, climbs into or out of was removed from
    /// the world: the indices of the cars behind it shifted with it.
    /// Returns `false` when the ped's car is the one that is gone (the
    /// transition is over), `true` when the target shifted and stays.
    pub(in crate::renderer) fn shift_target_car(&mut self, removed: usize) -> bool {
        let target = self.target_car();
        if target == removed {
            return false;
        }
        if target > removed {
            let new_index = target - 1;
            match self {
                CarTransition::Walking { car_index, .. } => *car_index = new_index,
                CarTransition::Entering(anim) | CarTransition::Exiting(anim) => {
                    anim.car_index = new_index
                }
            }
        }
        true
    }
}

impl CarAnimState {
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

    /// The walk of the ped to the door of the car and the animation of the
    /// ped at the door.
    ///
    /// `Ped::EnterCarStateMachine_46BDC0` walks the ped to the car,
    /// `Char_Anim_state::Entering_Car_6` and `Char_Anim_state::Exiting_Car_7`
    /// with `CarDoorAlignmentSolver` put the ped at the door of the car:
    /// the door opens and the ped climbs in - or out of the car.
    ///
    /// The animation runs on the logic tick of the game, like every other
    /// animation of the ped.
    pub(in crate::renderer) fn service_player_car_transition(&mut self, map: &GmpMap) {
        let Some(transition) = self.player.as_ref().and_then(|p| p.car_transition) else {
            return;
        };
        // A ped that is paralyzed by the shock, knocked down, shoved, dead
        // or falling does not keep climbing in or out, and a transition
        // towards a train that started moving is given up: the ped at the
        // door is pinned to the door place every tick
        // (`service_player_car_anim`), so going on would drag the ped
        // behind the departing train - and a paralyzed ped in a car would
        // never be taken to the hospital, because the shock only ticks
        // on foot.  The ped stands where it is.
        let transition_car = match transition {
            CarTransition::Walking { car_index, .. } => car_index,
            CarTransition::Entering(anim) | CarTransition::Exiting(anim) => anim.car_index,
        };
        if self.player.as_ref().is_some_and(|player| {
            player.down.is_some()
                || player.shoved.is_some()
                || player.electrocuted > 0
                || player.is_dead()
                || player.is_falling()
        }) {
            self.cancel_player_car_transition();
            return;
        }
        if self.transport.is_train_car(transition_car)
            && !self.transport.train_doors_open(transition_car)
        {
            self.cancel_player_car_transition();
            return;
        }
        match transition {
            CarTransition::Walking {
                car_index,
                door_index,
                hijack,
                stuck,
            } => self.service_player_walk_to_car(car_index, door_index, hijack, stuck, map),
            CarTransition::Entering(anim) => self.service_player_car_anim(anim, map),
            CarTransition::Exiting(anim) => self.service_player_car_anim(anim, map),
        }
    }

    /// The ped walks to the door of the car.
    ///
    /// `Ped::EnterCarStateMachine_46BDC0`: the engine's ped walks towards
    /// the car while the car is more than a tile away, it runs into the car
    /// and it climbs into the car when it is at the door
    /// (`kFpFiveThirtySeconds`).  The ped gives up when the car is more than
    /// four tiles away (`kFpFour`).
    ///
    /// The walk of the rebuild is straight: the engine's ped uses a
    /// pathfinder (`Ped::UpdateMovementTowardsTarget`), the rebuild walks
    /// towards the car and lets the walls of the map stop it.  A ped that
    /// cannot move any more gives up as well - the engine's ped gives up
    /// when its pathfinder finds no path.
    fn service_player_walk_to_car(
        &mut self,
        car_index: usize,
        door_index: usize,
        hijack: bool,
        stuck: u32,
        map: &GmpMap,
    ) {
        let Some(car) = self.parked_cars.get(car_index) else {
            // The car is gone: the ped stands where it is.
            self.cancel_player_car_transition();
            return;
        };
        if self.car_door_info(car_index, door_index).is_none() {
            self.cancel_player_car_transition();
            return;
        }
        // `Ped::FindUsableCarDoor_467090`: the engine looks for the door
        // of the car again on every tick of the walk, and the ped gives up
        // when the door is not free any more.
        if !self.door_is_accessible(map, car_index, door_index) {
            self.cancel_player_car_transition();
            return;
        }
        let (car_x, car_y) = (car.x, car.y);
        // `Car::GetVelocity`: the speed of the car in tiles per logic tick.
        // A car of a train has no physics of its own: its speed is the
        // speed of its train.
        let car_speed = car.physics.as_ref().map_or_else(
            || self.transport.train_car_speed(car_index),
            |physics| physics.speed(),
        );
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py, pz) = (player.x, player.y, player.z);
        let distance = car_distance(px, py, car_x, car_y);
        // The ped gives up when the car is too far away.
        if distance > CAR_ENTER_RANGE {
            self.cancel_player_car_transition();
            return;
        }
        // The ped is at the door of the car.
        let at_the_door = distance <= CAR_ENTER_DISTANCE || ped_touches_car(px, py, pz, car);
        if at_the_door {
            // A train is boarded only while its doors are open - once the
            // doors are closed and the train starts to depart the ped does
            // not climb in (`Ped::FindUsableCarDoor_467090`).
            let can_board = if self.transport.is_train_car(car_index) {
                self.transport.train_doors_open(car_index)
            } else {
                car_speed < CAR_ENTER_SPEED
            };
            if can_board {
                // The car stands still: the ped climbs into the car.
                if let Some(player) = self.player.as_mut() {
                    player.anim = PlayerAnim::EnteringCar;
                    player.speed = 0.0;
                    player.car_transition = Some(CarTransition::Entering(CarAnimState::entering(
                        car_index, door_index, hijack,
                    )));
                }
                return;
            }
            // The car drives: the ped waits at the door of the car.  The
            // door of a car that drives cannot be used
            // (`Ped::FindUsableCarDoor_467090`: the car has to go slow
            // enough).
            //
            // `Char::UpdateEnteringCar_551A00` (reG2 `Source/char.cpp:5451`):
            // the ped that waits at the door of a car keeps the run speed
            // of the engine (`UseRunOrJumpSpeed`) and the run art, so it
            // runs on the spot while the car drives.  Its rotation is the
            // direction of the car (`Ped::UpdateFacingAngle`).
            if let Some(player) = self.player.as_mut() {
                player.speed = PLAYER_WALK_SPEED;
                player.angle = angle_between((px, py), (car_x, car_y));
                if !matches!(player.anim, PlayerAnim::Running(_)) {
                    player.anim = PlayerAnim::Running(FrameAnim::new());
                }
                player.car_transition = Some(CarTransition::Walking {
                    car_index,
                    door_index,
                    hijack,
                    stuck: 0,
                });
            }
            return;
        }
        // The ped faces the car and runs to it.
        //
        // `Char::UpdateFleeOrRunning_5504F0` (reG2 `Source/char.cpp:4835`):
        // a ped that is going to enter a car snaps its rotation to the
        // direction of its target (`IsPedGoingToEnterCar` -> `bSnapRotation`)
        // and walks along it in the same tick - the turn rate limiter of
        // `Char::GetNextRotationToward_550F60` is not used.  The target is
        // the middle of the car (`Ped::UpdateFacingAngle`, reG2
        // `Source/Ped.cpp:3690`).
        //
        // The engine's ped runs at the run speed (`UseRunOrJumpSpeed`: the
        // velocity is set to `gRunOrJumpSpeed_6FD7D0` at once, there is no
        // ramp), so the ped runs to the car in a straight line.
        let new_angle = angle_between((px, py), (car_x, car_y));
        let (sin, cos) = new_angle.to_radians().sin_cos();
        let step = PLAYER_WALK_SPEED * GAME_TICK;
        let (x, y) = try_move(map, &self.parked_cars, px, py, pz, sin * step, cos * step);
        // The feet follow the ground (`Char::ManageZCoordAndSlopes_548590`).
        let z = map.ground_z_near(x, y, pz).unwrap_or(pz);
        // The ped that cannot move any more gives up on the car.
        let stuck = if (x - px).abs() < 1e-6 && (y - py).abs() < 1e-6 {
            stuck + 1
        } else {
            0
        };
        if stuck > CAR_WALK_STUCK_TICKS {
            self.cancel_player_car_transition();
            return;
        }
        if let Some(player) = self.player.as_mut() {
            player.x = x;
            player.y = y;
            player.z = z;
            player.angle = new_angle;
            player.speed = PLAYER_WALK_SPEED;
            // The animation follows the velocity in the same tick: the
            // engine calls `Char::CheckCollisionsAndUpdateAnim_54DD70`
            // after the movement in `Char::Update_54DDA0`
            // (`char.cpp:614`), and the run speed is above the limit of the
            // walk art (`k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a
            // tile per tick), so the ped runs.
            if !matches!(player.anim, PlayerAnim::Running(_)) {
                player.anim = PlayerAnim::Running(FrameAnim::new());
            }
            player.car_transition = Some(CarTransition::Walking {
                car_index,
                door_index,
                hijack,
                stuck,
            });
        }
    }

    /// The animation of the ped at the door of a car.
    ///
    /// `Char_Anim_state::Entering_Car_6` and `Char_Anim_state::Exiting_Car_7`
    /// with `CarDoorAlignmentSolver`: the ped is placed at the door of the
    /// car, the door opens and the ped climbs in - or out of the car.
    fn service_player_car_anim(&mut self, mut anim: CarAnimState, map: &GmpMap) {
        let Some(car) = self.parked_cars.get(anim.car_index) else {
            // The car is gone: the ped stands where it is.
            self.cancel_player_car_transition();
            return;
        };
        let Some(door) = self.car_door_info(anim.car_index, anim.door_index) else {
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
        anim.begin_tick();
        // The frame 8 is the end of the animation: the ped is in the car or
        // it stands on the ground.
        if anim.is_finished() {
            self.finish_player_car_transition(
                anim,
                door_large,
                (car_x, car_y, car_z, car_rotation),
            );
            return;
        }
        let entering = anim.anim == CarAnim::Entering;
        let frame = anim.frame();
        let timer = anim.timer;
        // The door of the car.
        //
        // `Char_Anim_state::Entering_Car_6`: the door of a car with a door
        // in the middle of it opens at once, the door of an ordinary car
        // opens in the fifth tick of the first frame of the animation.
        // `Char_Anim_state::Exiting_Car_7`: only the door of a car with a
        // door in the middle of it opens while the ped climbs out of it.
        if door_large {
            if frame == 0 {
                self.open_car_door(anim.car_index, anim.door_index);
            }
        } else if entering && frame == 0 && timer == 5 {
            self.open_car_door(anim.car_index, anim.door_index);
        }
        // `Char_Anim_state::Entering_Car_6`: a ped that gets into a car
        // whose door is already open climbs into the car at once.
        if entering
            && !door_large
            && frame == 0
            && timer == 1
            && self.car_door_is_active(anim.car_index, anim.door_index)
        {
            anim.skip_to_climb();
        }
        // The place of the ped and the art it shows.
        let phase = anim.phase(door_large);
        let Some((x, y, angle)) = self.ped_at_car_door(anim.car_index, anim.door_index, phase)
        else {
            self.cancel_player_car_transition();
            return;
        };
        let sprite = anim.sprite(door_large);
        let draw = match anim.anim {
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
        anim.advance(door_large);
        if let Some(player) = self.player.as_mut() {
            player.car_transition = Some(CarTransition::animation(anim));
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
        anim: CarAnimState,
        door_large: bool,
        car: (f32, f32, f32, f32),
    ) {
        let (car_x, car_y, car_z, car_rotation) = car;
        match anim.anim {
            CarAnim::Entering => {
                // A ped that was paralyzed by the shock, knocked down,
                // shoved or dead while it climbed in does not get into the
                // car: the shock only ticks on foot (`tick_world` with
                // `player_active`), so a paralyzed ped in a car would lie
                // jolting forever and never be taken to the hospital.  The
                // ped stands where it is and the shock runs its course.
                if self.player.as_ref().is_some_and(|player| {
                    player.down.is_some()
                        || player.shoved.is_some()
                        || player.electrocuted > 0
                        || player.shock >= crate::renderer::electric::ELECTROCUTION_THRESHOLD
                        || player.is_dead()
                        || player.is_jumping()
                        || player.is_falling()
                }) {
                    self.cancel_player_car_transition();
                    return;
                }
                // A train that started moving while the ped climbed in is
                // not boarded either (`GetNearestFrontVehicle` returns a
                // wagon only when the lead car stands, and the door of the
                // moving coach is not usable).
                if self.transport.is_train_car(anim.car_index)
                    && self.transport.train_car_speed(anim.car_index) >= 0.005
                {
                    self.cancel_player_car_transition();
                    return;
                }
                if let Some(player) = self.player.as_mut() {
                    player.x = car_x;
                    player.y = car_y;
                    player.z = car_z;
                    player.angle = car_rotation;
                    player.set_in_car(true, Some(anim.car_index));
                    player.anim = PlayerAnim::Standing(FrameAnim::new());
                    player.car_transition = None;
                    // No stale fall survives getting into a car: it would
                    // resume, with its damage, when the ped gets out again.
                    player.fall = None;
                }
                // The player took the driver's seat: the name of the car
                // shows at the top centre (`Car::AssignDriver` →
                // `Hud::ShowCarName(GetCarStr())`, reG2
                // `Source/Car.cpp:4365`).
                self.show_car_name(anim.car_index);
            }
            CarAnim::Exiting => {
                // The door of the car is closed when the ped is out of it
                // (`Char_Anim_state::Exiting_Car_7`: the last frame closes
                // the door - but only when the door is not in the middle
                // of the car).
                if !door_large {
                    self.close_car_door(anim.car_index, anim.door_index);
                }
                if let Some(player) = self.player.as_mut() {
                    player.anim = PlayerAnim::Standing(FrameAnim::new());
                    player.car_transition = None;
                }
                // The driver left the car: its name hides at once
                // (`Car::ClearDriver` → `Hud::HideCarName`, reG2
                // `Source/Car.cpp:4397`).
                self.hide_car_name();
            }
        }
    }

    /// The camera while the ped is at the door of a car.
    ///
    /// `Camera::UpdateFollowPedCamera_436540` (reG2 `Source/Camera.cpp:664`):
    /// the camera follows the ped while it walks to the door of the car, and
    /// the car while the ped climbs in or out of it.
    pub(in crate::renderer) fn follow_the_car_transition(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        match player.car_transition {
            Some(CarTransition::Walking { .. }) => {
                let (x, y, z) = (player.x, player.y, player.z);
                self.camera.follow_subject(x, y, z);
            }
            Some(CarTransition::Entering(anim)) | Some(CarTransition::Exiting(anim)) => {
                let Some(car) = self.parked_cars.get(anim.car_index) else {
                    return;
                };
                let velocity = car
                    .physics
                    .as_ref()
                    .map_or((0.0, 0.0), |physics| physics.linvel);
                self.camera.follow_car(car.x, car.y, car.z, velocity);
            }
            None => {}
        }
    }

    /// The animation of the ped at the door of a car is over before it
    /// could finish: the ped stands where it is.
    pub(in crate::renderer) fn cancel_player_car_transition(&mut self) {
        if let Some(player) = self.player.as_mut() {
            player.anim = PlayerAnim::Standing(FrameAnim::new());
            player.speed = 0.0;
            player.car_transition = None;
        }
    }
}
