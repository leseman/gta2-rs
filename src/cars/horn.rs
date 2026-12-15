//! The horn of a car, the siren of the emergency vehicles and the jingle of
//! the ice cream van.
//!
//! The sound of the horn is a loop: it plays while the driver holds the
//! special key (the tab key of the original game) and it stops when the key
//! comes up (`Car::HandleSpecialInput_441800`, reG2 `Source/Car.cpp:5030`).
//! Which horn a car has follows its model
//! (`sound_obj::GetVehicleAudioClass_417BA0`, reG2
//! `Source/sound_obj.cpp:2531`): the small cars have the thin horn, the big
//! cars the deep one, the trucks their own and the ice cream van a jingle
//! instead of a horn.
//!
//! The emergency vehicles do not have a horn: the special key switches their
//! emergency lights on and off, and the siren belongs to the lights
//! (`Car::ToggleEmergencyLights_43CA80`, reG2 `Source/Car.cpp:3383`).

use super::models;

/// The sound of the horn of a car (`sound_obj::GetVehicleAudioClass_417BA0`).
///
/// The number of the sound is its place in the bank of the city; the names of
/// the sounds are the names of the developer (`SFX_STANDARD_HORN` and so on).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HornSample {
    /// The horn of an ordinary car (the sound 16 of the bank).
    Standard,
    /// The thin horn of a small car (the sound 17 of the bank).
    Weedy,
    /// The deep horn of a big car (the sound 18 of the bank).
    Meaty,
    /// The horn of a truck or a bus (the sound 19 of the bank).
    Truck,
    /// The horn of a train (the sound 20 of the bank).
    Train,
    /// The jingle of the ice cream van (the sound 23 of the bank).
    ///
    /// The van has no horn: the special key plays its tune, and the tune
    /// loops like a horn (`sound_obj::HandleCarHornSound_415570`).
    IceCream,
}

impl HornSample {
    /// The sound of the horn of a car of the given model.
    ///
    /// `sound_obj::GetVehicleAudioClass_417BA0` (reG2
    /// `Source/sound_obj.cpp:2531`): the small cars have the thin horn, the
    /// saloons and the police cars the deep one, the trucks and the buses
    /// their own, the train cab the horn of the train and the ice cream van
    /// its jingle.  Every other car has the horn of an ordinary car.
    pub fn of_model(model: u16) -> HornSample {
        match model {
            // The small cars.
            models::BUG
            | models::DART
            | models::FIAT
            | models::ISETTA
            | models::MESSER
            | models::MORRIS => HornSample::Weedy,
            // The big cars.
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
            | models::EDSELFBI => HornSample::Meaty,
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
            | models::KRSNABUS => HornSample::Truck,
            // The train.
            models::TRAINCAB => HornSample::Train,
            // The ice cream van.
            models::ICECREAM => HornSample::IceCream,
            _ => HornSample::Standard,
        }
    }

    /// The number of the sound in the bank of the city.
    pub fn entry(self) -> u8 {
        match self {
            HornSample::Standard => 16,
            HornSample::Weedy => 17,
            HornSample::Meaty => 18,
            HornSample::Truck => 19,
            HornSample::Train => 20,
            HornSample::IceCream => 23,
        }
    }
}

/// The sound of the horn of a car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HornSound {
    /// The sound of the horn.
    pub sample: HornSample,
    /// The loudness of the sound (0..=63).
    ///
    /// `sound_obj::HandleCarHornSound_415570` (reG2
    /// `Source/sound_obj.cpp:2000`): the horn of a car is quiet (20), only
    /// the horn of the train cab is loud (127).
    pub volume: u8,
}

impl HornSound {
    /// The sound of the horn of a car of the given model.
    pub fn of_model(model: u16) -> HornSound {
        HornSound {
            sample: HornSample::of_model(model),
            volume: if model == models::TRAINCAB { 127 } else { 20 },
        }
    }
}

/// The siren of an emergency vehicle (`sound_obj::GetSirenSampleIdx_417B80`).
///
/// The siren is a loop: it plays while the emergency lights of the car are
/// on (`sound_obj::HandleSirenActivationSound_4178C0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SirenSample {
    /// The siren of the police (the sound 14 of the bank).
    Normal,
    /// The siren that hurries (the sound 15 of the bank).
    Fast,
}

impl SirenSample {
    /// The siren of a car of the given model.
    ///
    /// `sound_obj::GetSirenSampleIdx_417B80` (reG2
    /// `Source/sound_obj.cpp:2521`): the siren hurries when the horn of the
    /// car sounds while it starts; the fire engine never has the siren that
    /// hurries.
    pub fn of_car(model: u16, horn_on: bool) -> SirenSample {
        if horn_on && model != models::FIRETRUK {
            SirenSample::Fast
        } else {
            SirenSample::Normal
        }
    }

    /// The number of the sound in the bank of the city.
    pub fn entry(self) -> u8 {
        match self {
            SirenSample::Normal => 14,
            SirenSample::Fast => 15,
        }
    }
}

/// The sound of the siren of an emergency vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SirenSound {
    /// The sound of the siren.
    pub sample: SirenSample,
    /// Whether the siren sounds at nine tenths of its rate.
    ///
    /// `sound_obj::Type_4_InitSirenSound_417A00` (reG2
    /// `Source/sound_obj.cpp:2415`): the fire engine and the ambulance play
    /// their siren at nine tenths of the rate of the sound.
    pub slow: bool,
}

impl SirenSound {
    /// The siren of a car of the given model.
    pub fn of_car(model: u16, horn_on: bool) -> SirenSound {
        SirenSound {
            sample: SirenSample::of_car(model, horn_on),
            slow: model == models::FIRETRUK || model == models::MEDICAR,
        }
    }
}

/// What the special key does in a car (`Car::HandleSpecialInput_441800`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpecialAction {
    /// Nothing happens.
    None,
    /// The emergency lights of the car are switched on or off.
    ///
    /// The engine toggles them when the key comes up
    /// (`Car::ToggleEmergencyLights_43CA80`, reG2 `Source/Car.cpp:3383`).
    ToggleEmergencyLights,
}

/// The horn of a car (`Car::mHorn`, reG2 `Source/Car.hpp:1449`).
///
/// The counter of the horn says what the horn does:
///
/// * 0 - the horn is silent;
/// * 248 (`-8` as a byte) - the driver holds the special key, the horn
///   sounds;
/// * 255 (`-1` as a byte) - the car is an emergency vehicle and the key is
///   held: the horn stays silent and the emergency lights are toggled when
///   the key comes up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Horn {
    /// `mHorn`: the state of the horn.
    timer: u8,
    /// The state of the special key in the previous frame.
    ///
    /// The engine only looks at the special key when it was down in the
    /// frame before (`Car::HandleUserInput_4418D0` calls
    /// `Car::HandleSpecialInput_441800` only when `was_special_pressed`).
    was_pressed: bool,
}

impl Horn {
    /// The horn of a car that is silent.
    pub fn new() -> Horn {
        Horn::default()
    }

    /// The state of the special key of the driver.
    ///
    /// `now_special_pressed` is the key in this frame, `emergency` says
    /// whether the car is an emergency vehicle and `wrecked` whether the car
    /// is destroyed.
    pub fn handle_special_input(
        &mut self,
        now_special_pressed: bool,
        emergency: bool,
        wrecked: bool,
    ) -> SpecialAction {
        let mut action = SpecialAction::None;
        if self.was_pressed {
            action = self.handle_special_key(now_special_pressed, emergency, wrecked);
        }
        self.was_pressed = now_special_pressed;
        action
    }

    /// `Car::HandleSpecialInput_441800` (reG2 `Source/Car.cpp:5030`).
    fn handle_special_key(
        &mut self,
        now_special_pressed: bool,
        emergency: bool,
        wrecked: bool,
    ) -> SpecialAction {
        let mut action = SpecialAction::None;
        if emergency && !now_special_pressed && self.timer > 248 {
            // The key came up in an emergency vehicle: the lights are
            // switched on or off.
            action = SpecialAction::ToggleEmergencyLights;
        }
        if !now_special_pressed || wrecked {
            // `Car::ClearHorn`: the horn is silent.
            self.timer = 0;
            return action;
        }
        // The key is held: the horn of the car sounds.  An emergency vehicle
        // has no horn - its lights are toggled when the key comes up.
        self.timer = if emergency { 255 } else { 248 };
        action
    }

    /// `Car::IsEmittingHorn_411990` (reG2 `Source/Car.hpp:1312`): the horn of
    /// the car sounds.
    pub fn is_emitting(&self) -> bool {
        self.timer > 0 && self.timer <= 248
    }

    /// The sound of the horn of a car of the given model, while the horn
    /// sounds.
    pub fn sound(&self, model: u16) -> Option<HornSound> {
        if self.is_emitting() {
            Some(HornSound::of_model(model))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The horn of a car follows the model of the car
    /// (`sound_obj::GetVehicleAudioClass_417BA0`).
    #[test]
    fn the_horn_of_a_car_follows_its_model() {
        assert_eq!(HornSample::of_model(models::DART), HornSample::Weedy);
        assert_eq!(HornSample::of_model(models::BUG), HornSample::Weedy);
        assert_eq!(HornSample::of_model(models::MORRIS), HornSample::Weedy);
        assert_eq!(HornSample::of_model(models::COPCAR), HornSample::Meaty);
        assert_eq!(HornSample::of_model(models::BMW), HornSample::Meaty);
        assert_eq!(HornSample::of_model(models::EDSELFBI), HornSample::Meaty);
        assert_eq!(HornSample::of_model(models::TRUKCAB1), HornSample::Truck);
        assert_eq!(HornSample::of_model(models::FIRETRUK), HornSample::Truck);
        assert_eq!(HornSample::of_model(models::BUS), HornSample::Truck);
        assert_eq!(HornSample::of_model(models::TRAINCAB), HornSample::Train);
        assert_eq!(HornSample::of_model(models::ICECREAM), HornSample::IceCream);
        // Every other car has the horn of an ordinary car.
        assert_eq!(HornSample::of_model(models::MEDICAR), HornSample::Standard);
        assert_eq!(HornSample::of_model(models::SPIDER), HornSample::Standard);
        // The numbers of the sounds are the ones of the bank of the city.
        assert_eq!(HornSample::Standard.entry(), 16);
        assert_eq!(HornSample::Weedy.entry(), 17);
        assert_eq!(HornSample::Meaty.entry(), 18);
        assert_eq!(HornSample::Truck.entry(), 19);
        assert_eq!(HornSample::Train.entry(), 20);
        assert_eq!(HornSample::IceCream.entry(), 23);
    }

    /// The horn sounds while the driver holds the special key and it stops
    /// when the key comes up (`Car::HandleSpecialInput_441800`).
    #[test]
    fn the_horn_sounds_while_the_key_is_held() {
        let mut horn = Horn::new();
        // The key comes down: the engine does not look at it yet.
        assert_eq!(
            horn.handle_special_input(true, false, false),
            SpecialAction::None
        );
        assert!(!horn.is_emitting());
        // The key is still down: the horn sounds.
        horn.handle_special_input(true, false, false);
        assert!(horn.is_emitting());
        assert!(horn.sound(models::COPCAR).is_some());
        // The key comes up: the horn is silent.
        horn.handle_special_input(false, false, false);
        assert!(!horn.is_emitting());
        assert!(horn.sound(models::COPCAR).is_none());
    }

    /// A key that is tapped between two frames does not sound the horn: the
    /// engine only looks at the key when it was down in the frame before.
    #[test]
    fn a_tap_of_the_key_does_not_sound_the_horn() {
        let mut horn = Horn::new();
        horn.handle_special_input(true, false, false);
        horn.handle_special_input(false, false, false);
        assert!(!horn.is_emitting());
    }

    /// The horn of a car that is destroyed does not sound
    /// (`Car::IsMaxDamage`).
    #[test]
    fn a_destroyed_car_has_no_horn() {
        let mut horn = Horn::new();
        horn.handle_special_input(true, true, true);
        horn.handle_special_input(true, true, true);
        assert!(!horn.is_emitting());
    }

    /// The emergency vehicles have no horn: the special key switches their
    /// emergency lights on and off (`Car::HandleSpecialInput_441800`).
    #[test]
    fn the_special_key_switches_the_lights_of_an_emergency_vehicle() {
        let mut horn = Horn::new();
        // The key comes down.
        horn.handle_special_input(true, true, false);
        // The key is still down: the lights are not touched yet.
        assert_eq!(
            horn.handle_special_input(true, true, false),
            SpecialAction::None
        );
        assert!(!horn.is_emitting(), "an emergency vehicle has no horn");
        // The key comes up: the lights are switched on.
        assert_eq!(
            horn.handle_special_input(false, true, false),
            SpecialAction::ToggleEmergencyLights
        );
        // The key comes down and is held: the lights are switched off when
        // the key comes up again.  The engine only looks at the key when it
        // was down in the frame before, so the key has to be down for two
        // frames.
        horn.handle_special_input(true, true, false);
        horn.handle_special_input(true, true, false);
        assert_eq!(
            horn.handle_special_input(false, true, false),
            SpecialAction::ToggleEmergencyLights
        );
    }
}
