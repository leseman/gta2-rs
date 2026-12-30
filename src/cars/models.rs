//! The car models of the game (`car_model_enum`).
//!
//! The number of a model is the index of its entry in the `CARI` section of
//! the style file; the engine calls them `car_model_enum`
//! (`reG2` `Source/enums.hpp`).

/// `car_model_enum::allard` - the Allard.
pub const ALLARD: u16 = 1;

/// `car_model_enum::amdb4` - the AMDB4.
pub const AMDB4: u16 = 2;

/// `car_model_enum::apc` - the armoured personnel carrier.
pub const APC: u16 = 3;

/// `car_model_enum::bank_van` - the van of the bank.
pub const BANK_VAN: u16 = 4;

/// `car_model_enum::bmw` - the BMW.
pub const BMW: u16 = 5;

/// `car_model_enum::boxcar` - the box car of the train.
pub const BOXCAR: u16 = 6;

/// `car_model_enum::boxtruck` - the box truck.
pub const BOXTRUCK: u16 = 7;

/// `car_model_enum::bug` - the Volkswagen Bug.
pub const BUG: u16 = 8;

/// `car_model_enum::BUS` - the bus.
pub const BUS: u16 = 11;

/// `car_model_enum::COPCAR` - the police car.
pub const COPCAR: u16 = 12;

/// `car_model_enum::DART` - the Dart.
pub const DART: u16 = 13;

/// `car_model_enum::EDSEL` - the Edsel.
pub const EDSEL: u16 = 14;

/// `car_model_enum::FIAT` - the Fiat.
pub const FIAT: u16 = 16;

/// `car_model_enum::FIRETRUK` - the fire engine.
pub const FIRETRUK: u16 = 17;

/// `car_model_enum::GT24640` - the GT 24640.
pub const GT24640: u16 = 19;

/// `car_model_enum::GTRUCK` - the garbage truck.
pub const GTRUCK: u16 = 21;

/// `car_model_enum::GUNJEEP` - the jeep with the machine gun.
pub const GUNJEEP: u16 = 22;

/// `car_model_enum::HOTDOG` - the first hot dog van.
pub const HOTDOG: u16 = 23;

/// `car_model_enum::HOTDOG_D1` - the second hot dog van.
pub const HOTDOG_D1: u16 = 24;

/// `car_model_enum::HOTDOG_D2` - the third hot dog van.
pub const HOTDOG_D2: u16 = 25;

/// `car_model_enum::HOTDOG_D3` - the fourth hot dog van.
pub const HOTDOG_D3: u16 = 26;

/// `car_model_enum::ICECREAM` - the ice cream van.
pub const ICECREAM: u16 = 27;

/// `car_model_enum::ISETTA` - the Isetta.
pub const ISETTA: u16 = 29;

/// `car_model_enum::JEEP` - the army jeep.
pub const JEEP: u16 = 30;

/// `car_model_enum::JEFFREY` - the Jeffrey.
pub const JEFFREY: u16 = 31;

/// `car_model_enum::MEDICAR` - the ambulance.
pub const MEDICAR: u16 = 34;

/// `car_model_enum::MERC` - the Mercedes.
pub const MERC: u16 = 35;

/// `car_model_enum::MESSER` - the Messerschmitt.
pub const MESSER: u16 = 36;

/// `car_model_enum::MIURA` - the Miura.
pub const MIURA: u16 = 37;

/// `car_model_enum::MONSTER` - the monster truck.
pub const MONSTER: u16 = 38;

/// `car_model_enum::MORRIS` - the Morris.
pub const MORRIS: u16 = 40;

/// `car_model_enum::PICKUP` - the pickup.
pub const PICKUP: u16 = 41;

/// `car_model_enum::SPIDER` - the sports car.
pub const SPIDER: u16 = 44;

/// `car_model_enum::STINGRAY` - the Stingray.
pub const STINGRAY: u16 = 46;

/// `car_model_enum::STRATOS` - the Stratos.
pub const STRATOS: u16 = 47;

/// `car_model_enum::STRATOSB` - the second Stratos.
pub const STRATOSB: u16 = 48;

/// `car_model_enum::STRIPETB` - the striped roadster.
pub const STRIPETB: u16 = 49;

/// `car_model_enum::TAXI` - the taxi.
pub const TAXI: u16 = 56;

/// `car_model_enum::STYPECAB` - the style cab.
pub const STYPECAB: u16 = 51;

/// `car_model_enum::SWATVAN` - the van of the special forces.
pub const SWATVAN: u16 = 52;

/// `car_model_enum::T2000GT` - the T2000 GT.
pub const T2000GT: u16 = 53;

/// `car_model_enum::TANK` - the tank.
pub const TANK: u16 = 54;

/// `car_model_enum::TBIRD` - the Turbo Bird.
pub const TBIRD: u16 = 57;

/// `car_model_enum::TOWTRUCK` - the tow truck.
pub const TOWTRUCK: u16 = 58;

/// `car_model_enum::TRAIN` - the train.
pub const TRAIN: u16 = 59;

/// `car_model_enum::TRAINFB` - the flat bed of the train.
pub const TRAINFB: u16 = 61;

/// `car_model_enum::TRANCEAM` - the Trance Am.
pub const TRANCEAM: u16 = 62;

/// `car_model_enum::TRAINCAB` - the cab of the train.
pub const TRAINCAB: u16 = 60;

/// Whether the model is one of the cars of a train
/// (`Car::IsTrainModel`): the passenger coach, the cab, the flatbed or
/// the boxcar.  A train is drawn, lit and followed by the camera by its
/// own rules, without the slope adjustment of the ordinary cars.
pub const fn is_train_model(model: u16) -> bool {
    matches!(model, TRAIN | TRAINCAB | TRAINFB | BOXCAR)
}

/// `car_model_enum::TRUKCAB1` - the first truck cab.
pub const TRUKCAB1: u16 = 63;

/// `car_model_enum::TRUKCAB2` - the second truck cab.
pub const TRUKCAB2: u16 = 64;

/// `car_model_enum::TVVAN` - the television van.
pub const TVVAN: u16 = 67;

/// `car_model_enum::VAN` - the van.
pub const VAN: u16 = 68;

/// `car_model_enum::VESPA` - the scooter.
pub const VESPA: u16 = 69;

/// `car_model_enum::VTYPE` - the V-type.
pub const VTYPE: u16 = 70;

/// `car_model_enum::WBTWIN` - the twin.
pub const WBTWIN: u16 = 71;

/// `car_model_enum::WRECK0` - the first wreck model.
///
/// The wreck of a car is the number of the wreck in the `CARI` section plus
/// this number (`Car::TurnToWreck`: `pCarInfo->wreck +
/// car_model_enum::WRECK0`).
pub const WRECK0: u16 = 72;

/// `car_model_enum::XK120` - the XK120.
pub const XK120: u16 = 82;

/// `car_model_enum::ZCX5` - the ZCX5.
pub const ZCX5: u16 = 83;

/// `car_model_enum::EDSELFBI` - the car of the FBI.
pub const EDSELFBI: u16 = 84;

/// `car_model_enum::HOTDOG_D4` - the fifth hot dog van.
pub const HOTDOG_D4: u16 = 85;

/// `car_model_enum::KRSNABUS` - the bus of the company.
pub const KRSNABUS: u16 = 86;

/// Whether the car is a police or a service vehicle.
///
/// `sound_obj::IsPoliceOrServiceVehicle_57F090` (reG2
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
