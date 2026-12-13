//! The car models of the game (`car_model_enum`).
//!
//! The number of a model is the index of its entry in the `CARI` section of
//! the style file; the engine calls them `car_model_enum`
//! (`reG2` `Source/enums.hpp`).

/// `car_model_enum::apc` - the armoured personnel carrier.
pub const APC: u16 = 3;

/// `car_model_enum::COPCAR` - the police car.
pub const COPCAR: u16 = 12;

/// `car_model_enum::FIRETRUK` - the fire engine.
pub const FIRETRUK: u16 = 17;

/// `car_model_enum::GUNJEEP` - the jeep with the machine gun.
pub const GUNJEEP: u16 = 22;

/// `car_model_enum::JEEP` - the army jeep.
pub const JEEP: u16 = 30;

/// `car_model_enum::MEDICAR` - the ambulance.
pub const MEDICAR: u16 = 34;

/// `car_model_enum::SWATVAN` - the van of the special forces.
pub const SWATVAN: u16 = 52;

/// `car_model_enum::TANK` - the tank.
pub const TANK: u16 = 54;

/// `car_model_enum::EDSELFBI` - the car of the FBI.
pub const EDSELFBI: u16 = 84;

/// `car_model_enum::WRECK0` - the first wreck model.
///
/// The wreck of a car is the number of the wreck in the `CARI` section plus
/// this number (`Car::TurnToWreck`: `pCarInfo->wreck +
/// car_model_enum::WRECK0`).
pub const WRECK0: u16 = 72;

/// Whether the car is a police or a service vehicle.
///
/// `sound_obj::IsPoliceOrServiceVehicle_57F090` (`reG2`
/// `Source/sound_obj.cpp:7917`): the cars of the police, the fire brigade
/// and the ambulance service - and the military vehicles - listen to the
/// emergency radio channel instead of the music stations, and their driver
/// cannot change the station.
pub fn is_police_or_service_vehicle(model: u16) -> bool {
    matches!(
        model,
        APC | COPCAR | FIRETRUK | GUNJEEP | JEEP | MEDICAR | SWATVAN | TANK | EDSELFBI
    )
}
