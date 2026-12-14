//! The engine of a car: its state and its sound.
//!
//! The engine of a car of the original game has a state
//! (`car_engine_status`, reG2 `Source/Car.hpp:60`): the engine of a car that
//! stands still is off, the accelerator (or the reverse gear) starts it and
//! it runs on the next tick (`Car::UpdateEngineStatus_441520`, reG2
//! `Source/Car.cpp:4885`).
//!
//! The sound of the engine of the car that the player drives is a loop: it
//! plays while the engine runs, its pitch and its loudness follow the speed
//! of the car (`sound_obj::HandleCarEngineSound_4157C0` and
//! `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`, reG2
//! `Source/sound_obj.cpp:2050` and `:2140`).

use super::models;
use super::physics::CarPhysics;
use super::slope::CarSurfaceType;

/// The state of the engine of a car (`car_engine_status`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineStatus {
    /// `off_1`: the engine is off.
    Off,
    /// `stopping_2`: the engine is stopping.
    Stopping,
    /// `on_3`: the engine runs.
    On,
    /// `starting_4`: the engine is starting.
    Starting,
    /// `destroying_5`: the engine is being destroyed.
    Destroying,
    /// `destroyed_6`: the engine is destroyed.
    Destroyed,
    /// `crushed_7`: the car is crushed.
    Crushed,
}

impl Default for EngineStatus {
    /// The state of the engine of a car that stands still.
    fn default() -> EngineStatus {
        EngineStatus::new()
    }
}

impl EngineStatus {
    /// The state of the engine of a car that stands still.
    ///
    /// A new car of the original game has its engine off
    /// (`Car::Car_4395B0`, reG2 `Source/Car.cpp:6666`).
    pub const fn new() -> EngineStatus {
        EngineStatus::Off
    }

    /// `Car::UpdateEngineStatus_441520`.
    ///
    /// The engine of a car that stands still is off.  The accelerator or the
    /// reverse gear starts it (`CarPhysics::IsAccelerationOrReverseOn`), and
    /// the engine runs on the next tick - the headlights come on with it.
    pub fn update(&mut self, acceleration_or_reverse_on: bool) {
        *self = match *self {
            EngineStatus::Off => {
                if acceleration_or_reverse_on {
                    EngineStatus::Starting
                } else {
                    EngineStatus::Off
                }
            }
            EngineStatus::Starting => EngineStatus::On,
            EngineStatus::Stopping => EngineStatus::Off,
            EngineStatus::Destroying => EngineStatus::Destroyed,
            EngineStatus::Crushed => EngineStatus::Crushed,
            other => other,
        };
    }

    /// Whether the engine runs (`car_engine_status::on_3`).
    ///
    /// The engine of the original game makes no sound while it does not run.
    pub fn is_on(self) -> bool {
        self == EngineStatus::On
    }
}

/// The sound of the engine of a car model (`sound_obj::samp_idx_for_model_417AC0`).
///
/// The engine picks the sound of the engine of a car by its model: the
/// compact cars have their own engine, the sports cars another one, and so
/// on.  A car that is scaled (a toy car) has the engine of a model car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineSample {
    /// The engine of a standard saloon (the sound 3 of the bank).
    Saloon,
    /// The engine of a compact car (the sound 4 of the bank).
    Compact,
    /// The engine of a sports saloon (the sound 5 of the bank).
    SportsSaloon,
    /// The engine of a supercar (the sound 6 of the bank).
    Supercar,
    /// The engine of a van or a pickup (the sound 7 of the bank).
    Van,
    /// The engine of a truck or a bus (the sound 8 of the bank).
    Truck,
    /// The engine of a model car (the sound 9 of the bank); a car that is
    /// scaled has this one.
    ///
    /// The rebuild has no scaled cars, so no car gets this sound yet.
    ModelCar,
}

impl EngineSample {
    /// The number of the sound in the bank of the city.
    pub fn entry(self) -> u8 {
        match self {
            EngineSample::Saloon => 3,
            EngineSample::Compact => 4,
            EngineSample::SportsSaloon => 5,
            EngineSample::Supercar => 6,
            EngineSample::Van => 7,
            EngineSample::Truck => 8,
            EngineSample::ModelCar => 9,
        }
    }

    /// The sound of the engine of a car model.
    ///
    /// `sound_obj::samp_idx_for_model_417AC0` (reG2
    /// `Source/sound_obj.cpp:2439`): the compact cars have the sound 4,
    /// the sports cars the sound 5, the saloons the sound 6, the vans and
    /// the pickups the sound 7 and the trucks and the buses the sound 8.
    /// Every other car has the sound 3, the engine of a standard saloon.
    pub fn of_model(model: u16) -> EngineSample {
        match model {
            // The compact cars.
            models::BUG
            | models::DART
            | models::FIAT
            | models::ISETTA
            | models::MESSER
            | models::MORRIS
            | models::STYPECAB => EngineSample::Compact,
            // The sports cars.
            models::AMDB4
            | models::GT24640
            | models::GUNJEEP
            | models::JEEP
            | models::MERC
            | models::MIURA
            | models::SPIDER
            | models::STRATOS
            | models::STRATOSB
            | models::TRANCEAM
            | models::VTYPE
            | models::XK120 => EngineSample::SportsSaloon,
            // The saloons.
            models::ALLARD
            | models::BMW
            | models::COPCAR
            | models::EDSEL
            | models::JEFFREY
            | models::STINGRAY
            | models::STRIPETB
            | models::T2000GT
            | models::TBIRD
            | models::WBTWIN
            | models::ZCX5
            | models::EDSELFBI => EngineSample::Supercar,
            // The vans and the pickups.
            models::BANK_VAN
            | models::HOTDOG
            | models::HOTDOG_D1
            | models::HOTDOG_D2
            | models::HOTDOG_D3
            | models::ICECREAM
            | models::PICKUP
            | models::SWATVAN
            | models::TVVAN
            | models::VAN
            | models::VESPA
            | models::HOTDOG_D4 => EngineSample::Van,
            // The trucks and the buses.
            models::APC
            | models::BOXTRUCK
            | models::BUS
            | models::FIRETRUK
            | models::GTRUCK
            | models::MONSTER
            | models::TANK
            | models::TRUKCAB1
            | models::TRUKCAB2
            | models::KRSNABUS => EngineSample::Truck,
            _ => EngineSample::Saloon,
        }
    }
}

/// The sound of the engine of a car.
///
/// The engine of the car of the player is a loop: it starts when the engine
/// of the car starts and it plays until the player leaves the car.  Its
/// pitch and its loudness follow the speed of the car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineSound {
    /// The sound of the engine.
    pub sample: EngineSample,
    /// The rate of the playback of the sound (Hz).
    pub rate: u32,
    /// The loudness of the sound (0..=63).
    pub volume: u8,
}

/// The sound of the engine of a car.
///
/// `sound_obj::HandleCarEngineSound_4157C0` (the loudness) and
/// `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260` (the pitch).
///
/// The sound is `None` when the engine of the car does not run: the engine
/// of the original game makes no sound then.
pub fn engine_sound(physics: &CarPhysics, model: u16, status: EngineStatus) -> Option<EngineSound> {
    if !status.is_on() {
        return None;
    }
    Some(EngineSound {
        sample: EngineSample::of_model(model),
        rate: engine_rate(physics, model),
        volume: engine_volume(physics, model),
    })
}

/// The rate of the playback of the sound of the engine (Hz).
///
/// `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260` (reG2
/// `Source/sound_obj.cpp:2140`): the pitch of the engine follows the
/// accelerator while the car stands still and the gears of the car while it
/// drives.  A car in the air has its pitch doubled
/// (`Car::IsCarInAir_43A3C0`).
fn engine_rate(physics: &CarPhysics, model: u16) -> u32 {
    // The rate of the sound before the car moves.
    let mut rate = 8000;
    let max_speed = physics.model.max_speed;
    let speed = physics.speed();
    if max_speed > 0.0 {
        if speed == 0.0 {
            // The car stands still: the pitch follows the accelerator.
            // `kFpFive_66F1D0` is the top of the accelerator (5).
            let gas = physics.gas_pedal.min(5.0);
            rate = 8000 + (22000.0 * (gas / 5.0)).round() as u32;
        } else {
            let speed = speed.min(max_speed);
            if model == models::TANK || physics.backward_gas {
                // A tank and a car in reverse have a plain pitch.
                rate = 12000 + (16000.0 * (speed / max_speed)).round() as u32;
            } else {
                let gear2 = physics.model.gear2_speed;
                let gear3 = physics.model.gear3_speed;
                if speed < gear2 {
                    rate = 12000 + (16000.0 * (speed / gear2)).round() as u32;
                } else if speed < gear3 && gear3 > gear2 {
                    rate = 14600 + (16000.0 * ((speed - gear2) / (gear3 - gear2))).round() as u32;
                } else if max_speed > gear3 {
                    rate = 16000 + ((speed - gear3) / (max_speed - gear3) * 8000.0).round() as u32;
                } else {
                    rate = 16000;
                }
            }
        }
    }
    if physics.surface == CarSurfaceType::Air {
        // `pCar->IsCarInAir()`: the pitch of the engine of a car in the air
        // is doubled.
        rate *= 2;
    }
    rate
}

/// The loudness of the sound of the engine (0..=63).
///
/// `sound_obj::HandleCarEngineSound_4157C0` (reG2
/// `Source/sound_obj.cpp:2050`): the loudness of the engine follows the
/// accelerator while the car stands still and the gears of the car while it
/// drives.
fn engine_volume(physics: &CarPhysics, model: u16) -> u8 {
    let max_speed = physics.model.max_speed;
    if max_speed <= 0.0 {
        // A car without a top speed is quiet.
        return 20;
    }
    let speed = physics.speed();
    if speed == 0.0 {
        // The car stands still: the loudness follows the accelerator.
        let gas = physics.gas_pedal.min(5.0);
        return 25 + (35.0 * (gas / 5.0)).round() as u8;
    }
    let speed = speed.min(max_speed);
    if model == models::TANK || physics.backward_gas {
        // A tank and a car in reverse have a plain loudness.
        return 25 + (35.0 * (speed / max_speed)).round() as u8;
    }
    let gear2 = physics.model.gear2_speed;
    let gear3 = physics.model.gear3_speed;
    if speed < gear2 {
        25 + (35.0 * (speed / gear2)).round() as u8
    } else if speed < gear3 && gear3 > gear2 {
        25 + (35.0 * ((speed - gear2) / (gear3 - gear2))).round() as u8
    } else if max_speed > gear3 {
        25 + ((35.0 * 0.5) * ((speed - gear3) / (max_speed - gear3))).round() as u8
    } else {
        25
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cars::ModelPhysics;

    /// The handling of a car of the shipped `nyc.gci`.
    fn model() -> ModelPhysics {
        ModelPhysics {
            model: 13,
            turbo: false,
            value: 0,
            mass: 10.0,
            front_drive_bias: 0.0,
            front_mass_bias: 0.5,
            brake_friction: 0.5,
            turn_in: 0.1,
            turn_ratio: 0.5,
            rear_end_stability: 1.0,
            handbrake_slide_value: 0.5,
            thrust: 1.0,
            max_speed: 0.4,
            anti_strength: 1.0,
            sked_threshold: 1.0,
            gear1_multiplier: 1.0,
            gear2_multiplier: 0.8,
            gear3_multiplier: 0.6,
            gear2_speed: 0.2,
            gear3_speed: 0.3,
        }
    }

    /// The physics of a car with the handling of [`model`].
    fn physics() -> CarPhysics {
        let model = model();
        let info = crate::cars::CarInfo::calculate(&model, 64, 128, 32, -32);
        let mut physics = CarPhysics::new(&model, info, true);
        physics.place(10.0, 10.0, 0.0);
        physics
    }

    /// The engine of a car that stands still is off; the accelerator starts
    /// it and it runs on the next tick (`Car::UpdateEngineStatus_441520`).
    #[test]
    fn the_engine_of_a_car_starts_with_the_accelerator() {
        let mut status = EngineStatus::new();
        assert_eq!(status, EngineStatus::Off);
        assert!(!status.is_on());
        // The engine of a car that stands still does not run.
        status.update(false);
        assert_eq!(status, EngineStatus::Off);
        // The accelerator starts it.
        status.update(true);
        assert_eq!(status, EngineStatus::Starting);
        assert!(!status.is_on(), "the engine is not running yet");
        // On the next tick it runs.
        status.update(true);
        assert_eq!(status, EngineStatus::On);
        assert!(status.is_on());
        // And it keeps running.
        status.update(false);
        assert_eq!(status, EngineStatus::On);
    }

    /// The engine makes no sound while it does not run.
    #[test]
    fn the_engine_makes_no_sound_while_it_is_off() {
        let physics = physics();
        assert!(engine_sound(&physics, models::COPCAR, EngineStatus::Off).is_none());
        assert!(engine_sound(&physics, models::COPCAR, EngineStatus::Starting).is_none());
        assert!(engine_sound(&physics, models::COPCAR, EngineStatus::On).is_some());
    }

    /// The sound of the engine of a car follows the model of the car
    /// (`sound_obj::samp_idx_for_model_417AC0`).
    #[test]
    fn the_sound_of_the_engine_follows_the_model_of_the_car() {
        assert_eq!(EngineSample::of_model(models::DART), EngineSample::Compact);
        assert_eq!(EngineSample::of_model(models::BUG), EngineSample::Compact);
        assert_eq!(
            EngineSample::of_model(models::STRATOS),
            EngineSample::SportsSaloon
        );
        assert_eq!(
            EngineSample::of_model(models::COPCAR),
            EngineSample::Supercar
        );
        assert_eq!(EngineSample::of_model(models::VAN), EngineSample::Van);
        assert_eq!(EngineSample::of_model(models::PICKUP), EngineSample::Van);
        assert_eq!(
            EngineSample::of_model(models::FIRETRUK),
            EngineSample::Truck
        );
        assert_eq!(EngineSample::of_model(models::TANK), EngineSample::Truck);
        // Every other car has the engine of a standard saloon.
        assert_eq!(
            EngineSample::of_model(models::MEDICAR),
            EngineSample::Saloon
        );
        // The numbers of the sounds are the ones of the bank of the city.
        assert_eq!(EngineSample::Saloon.entry(), 3);
        assert_eq!(EngineSample::Compact.entry(), 4);
        assert_eq!(EngineSample::SportsSaloon.entry(), 5);
        assert_eq!(EngineSample::Supercar.entry(), 6);
        assert_eq!(EngineSample::Van.entry(), 7);
        assert_eq!(EngineSample::Truck.entry(), 8);
        assert_eq!(EngineSample::ModelCar.entry(), 9);
    }

    /// The pitch of the engine of a car that stands still follows the
    /// accelerator (`Type_1_6_InitCarEngineOrDamageSound_416260`).
    #[test]
    fn the_pitch_of_the_engine_follows_the_accelerator() {
        let mut physics = physics();
        // The accelerator is not pressed: the engine is quiet and low.
        assert_eq!(engine_rate(&physics, models::COPCAR), 8000);
        assert_eq!(engine_volume(&physics, models::COPCAR), 25);
        // The accelerator is pressed: the engine is higher and louder.
        physics.gas_pedal = 5.0;
        assert_eq!(engine_rate(&physics, models::COPCAR), 30000);
        assert_eq!(engine_volume(&physics, models::COPCAR), 60);
        // Half of the accelerator: half of the way.
        physics.gas_pedal = 2.5;
        assert_eq!(engine_rate(&physics, models::COPCAR), 19000);
        assert_eq!(engine_volume(&physics, models::COPCAR), 43);
    }

    /// The pitch of the engine of a car that drives follows the gears of the
    /// car (`Type_1_6_InitCarEngineOrDamageSound_416260`).
    #[test]
    fn the_pitch_of_the_engine_follows_the_gears() {
        let mut physics = physics();
        // The first gear: the pitch grows with the speed.
        physics.linvel = (0.0, 0.1);
        assert_eq!(engine_rate(&physics, models::COPCAR), 20000);
        // The second gear.
        physics.linvel = (0.0, 0.25);
        assert_eq!(engine_rate(&physics, models::COPCAR), 22600);
        // The third gear.
        physics.linvel = (0.0, 0.35);
        assert_eq!(engine_rate(&physics, models::COPCAR), 20000);
        // The top speed of the car.
        physics.linvel = (0.0, 0.4);
        assert_eq!(engine_rate(&physics, models::COPCAR), 24000);
        // The loudness follows the gears as well.  The engine computes the
        // volume in fixed point (`Fix16::Round_To_Int`), the rebuild in
        // floating point: the two can be one apart.
        physics.linvel = (0.0, 0.1);
        assert_eq!(engine_volume(&physics, models::COPCAR), 43);
        physics.linvel = (0.0, 0.25);
        assert_eq!(engine_volume(&physics, models::COPCAR), 42);
        physics.linvel = (0.0, 0.4);
        assert_eq!(engine_volume(&physics, models::COPCAR), 43);
    }

    /// A car in the air has its pitch doubled (`Car::IsCarInAir_43A3C0`).
    #[test]
    fn the_pitch_of_the_engine_of_a_car_in_the_air_is_doubled() {
        let mut physics = physics();
        physics.linvel = (0.0, 0.1);
        let rate = engine_rate(&physics, models::COPCAR);
        physics.surface = CarSurfaceType::Air;
        assert_eq!(engine_rate(&physics, models::COPCAR), rate * 2);
    }
}
