//! The controls of the player behind the wheel.
//!
//! `Player::DoCarControlInputs_566C30` passes the keys of the player to
//! `Car::HandleUserInput_4418D0`, which passes them to
//! `CarPhysics::HandleUserInputs_55A860`.  This module holds the input
//! struct of a car and the physics of the car the player sits in.
//!
//! The defaults of the original (`InputRecorder_67F8B0`, the table of the
//! default controls): the arrow keys drive the car and the space key is the
//! handbrake.

use super::{CarInfo, CarPhysics, ModelPhysics};
use crate::sty::StyCarInfo;

/// The inputs of the driver of a car (`Car::HandleUserInput_4418D0`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CarInput {
    /// `forward_gas_on`: the accelerator (the up key).
    pub forward_gas: bool,
    /// `foot_brake_on`: the brake (the down key).
    ///
    /// It is the reverse gear while the car stands still, and the brake of
    /// a car that drives backwards.
    pub foot_brake: bool,
    /// `left_on`: the steering to the left.
    pub left: bool,
    /// `right_on`: the steering to the right.
    pub right: bool,
    /// `hand_brake_on`: the handbrake (the space key).
    pub hand_brake: bool,
    /// `now_special_pressed`: the special key (the tab key) is held down.
    ///
    /// The key is the horn of the car and the switch of the emergency lights
    /// of the emergency vehicles (`Car::HandleSpecialInput_441800`).
    pub special: bool,
}

impl CarInput {
    /// The inputs of a driver that does not touch anything.
    pub fn none() -> Self {
        CarInput::default()
    }
}

/// The physics of a car of a model (`CarInfo_2C::CalculateCarInfo_4542A0`).
///
/// The handling of the model comes from the `.gci` file of the city, the
/// footprint of the car and the places of its wheels from the `CARI`
/// section of the style file.
pub fn car_physics(model: &ModelPhysics, info: &StyCarInfo, player_driven: bool) -> CarPhysics {
    let derived = CarInfo::calculate(
        model,
        info.w,
        info.h,
        info.front_wheel_offset,
        info.rear_wheel_offset,
    );
    CarPhysics::new(model, derived, player_driven)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sty::door_info;

    /// A `CARI` entry of a car of the shipped style file.
    fn car_info() -> StyCarInfo {
        StyCarInfo {
            model: 0,
            sprite: 0,
            w: 32,
            h: 64,
            num_remaps: 0,
            num_doors: 2,
            passengers: 0,
            wreck: 2,
            rating: 1,
            front_wheel_offset: 20,
            rear_wheel_offset: -14,
            front_window_offset: 0,
            rear_window_offset: 0,
            info_flags: 0,
            info_flags_2: 0,
            remaps: Vec::new(),
            doors: vec![door_info { rx: 0, ry: 0 }; 2],
        }
    }

    #[test]
    fn the_physics_of_a_car_uses_the_footprint_of_the_style_file() {
        let model = ModelPhysics {
            model: 0,
            mass: 16.5,
            thrust: 0.152,
            max_speed: 0.245,
            turn_ratio: 0.45,
            ..Default::default()
        };
        let physics = car_physics(&model, &car_info(), true);
        // The wheels are 20 and -14 pixels from the centre of the car.
        assert!((physics.info.front_wheel_offset - 20.0 / 64.0).abs() < 1e-6);
        assert!((physics.info.rear_wheel_offset + 14.0 / 64.0).abs() < 1e-6);
        // The thrust of the model.
        assert!((physics.info.half_thrust - 0.076).abs() < 1e-6);
        assert!((physics.info.fith_thrust - 0.0304).abs() < 1e-6);
        assert!(physics.player_driven);
    }
}
