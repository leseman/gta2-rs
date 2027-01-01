//! The catalogue of the sounds of the world.
//!
//! The three banks of the cities share their numbers; which sound a
//! gameplay event plays is mapped here.  The names of the sounds are in
//! [`super::sfx_names`]; the records are read from the bank of the
//! city.  See [`super`] for the banks of the original game.

use super::*;

/// A sound of the world: of the city, of the cars and of the peds.
///
/// The three banks of the cities share their numbers: the number of a sound
/// is its place in the bank, and the same number is the same sound in `wil`,
/// `ste` and `bil` - only the samples of the sounds that belong to a city
/// are different in each of them.
///
/// Which of the sounds the game plays, and when, is the business of the
/// gameplay code; this enum is the catalogue of the sounds that are known.
/// The names of the sounds are in [`super::sfx_names`].
///
/// The sounds played so far: the steps of the feet (`footstep_sound`),
/// the sounds of the weapons (`weapon_sound`) and the sound of a punch
/// that hits.  What else the original game plays still has to be
/// mapped.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(in crate::game) enum WorldSfx {
    /// The shot of a pistol.
    PistolShot,
    /// The shot of a machine gun.
    MachineGun,
    /// The shot of a machine gun that is silenced.
    SilencedMachineGun,
    /// The shot of a shotgun.
    Shotgun,
    /// The shot of a rocket launcher.
    RocketLauncher,
    /// The shot of a flame thrower.
    FlameThrower,
    /// The shot of a water cannon.
    WaterCannon,
    /// A person that is electrocuted.
    Electrocuted,
    /// The shot of a tazer.
    Tazer,
    /// The sound of an arm bomb.
    ArmBomb,
    /// A rocket launcher that does not fire.
    RocketLaunchFail,
    /// A small explosion.
    SmallExplosion,
    /// A medium explosion.
    MediumExplosion,
    /// A large explosion.
    LargeExplosion,
    /// A step of a foot on metal; the four sounds are the same step.
    FootstepMetalSolid(u8),
    /// A step of a foot on concrete; the four sounds are the same step.
    FootstepConcrete(u8),
    /// A step of a foot on gravel or grass; the four sounds are the same
    /// step.
    FootstepGravelGrass(u8),
    /// A step of a foot on wood; the four sounds are the same step.
    FootstepWood(u8),
    /// The fall of a person that dies.
    FallingDeath,
    /// The scream of a person that dies.
    DeathScream,
    /// A person that burns.
    PedBurning,
    /// A car that burns.
    CarBurning,
    /// A bullet that hits a person.
    BulletPed,
    /// A bullet that hits a car.
    BulletCar(u8),
    /// A bullet that hits the wall.
    BulletWall(u8),
    /// A punch that hits.
    PunchHit,
    /// The engine of a saloon.
    EngineSaloon,
    /// The engine of a compact car.
    EngineCompact,
    /// The engine of a sports saloon.
    EngineSportsSaloon,
    /// The engine of a supercar.
    EngineSupercar,
    /// The engine of a van.
    EngineVan,
    /// The engine of a truck.
    EngineTruck,
    /// The engine of a model car.
    EngineModelCar,
    /// The alarm of a car.
    CarAlarm(u8),
    /// The siren of the police.
    PoliceSirenNormal,
    /// The siren of the police that hurries.
    PoliceSirenFast,
    /// The horn of a car.
    StandardHorn,
    /// The horn of a small car.
    WeedyHorn,
    /// The horn of a big car.
    MeatyHorn,
    /// The horn of a truck.
    TruckHorn,
    /// The horn of a train.
    TrainHorn,
    /// The engine of a train (`SFX_TRAIN_ENGINE`; the engine plays the
    /// sound 10 of the bank for it, `sound_obj::
    /// Type_16_InitTrainEngineSound_414320`).
    TrainEngine,
    /// The rolling friction of the cab of a train (`SFX_TRACK_RUMBLE` in
    /// the name tables; the engine plays the sound 11,
    /// `sound_obj::Type_17_InitTrainRollingFrictionSound_414690`).
    TrainRolling,
    /// The voice that announces the train arriving at the station (the
    /// sound 139, `sound_obj::HandleTrainStationSound_414710`).
    TrainArriving,
    /// The voice that announces the train departing from the station
    /// (the sound 140, the same handler).
    TrainDeparting,
    /// The damage of a car.
    CarDamage,
    /// A car that skids.
    SkiddingRoad,
    /// The beep of a car that reverses.
    ReverseBeep,
    /// The door of a car that opens.
    CarDoorOpen,
    /// The door of a car that closes.
    CarDoorClose,
    /// The door of a truck that opens.
    TruckDoorOpen,
    /// The door of a truck that closes.
    TruckDoorClose,
    /// The brakes of a car that squeal.
    AirBrakes,
    /// The sound of a car that is crushed.
    CarCrush,
    /// The tracks of a tank that drives (`SFX_TANK_TRACKS`).
    ///
    /// The engine plays it for the tanks that drive, while their engine
    /// runs (`sound_obj::HandleTankMovementSound_414C50`).
    TankTracks,
    /// A soft collision of two cars.
    CollisionCarCarSoft,
    /// A medium collision of two cars.
    CollisionCarCarMedium,
    /// A hard collision of two cars.
    CollisionCarCarHard,
    /// A car that bounces over a person.
    CollisionCarPedBounce,
    /// A car that runs over a person.
    CollisionCarPedSquash,
    /// The telephone of the city that rings.
    PhoneRing,
    /// A sliding door that opens or closes.
    SlidingDoor,
    /// Something that falls into the water.
    Splash,
    /// A machine of the industrial area.
    IndustrialMachine,
    /// The belt of a conveyor.
    ConveyorBelt,
    /// The fan of the industrial area.
    Fan,
    /// The hum of the electricity.
    ElectricHum,
    /// The water that runs.
    WaterStream,
    /// The noise of a car that is near (`SFX_NEAR_CAR_NOISE_1`).
    ///
    /// The engine plays it for the cars of the traffic that drive by
    /// themselves (`sound_obj::HandleAICarEngineSound_418190`).
    NearCarNoise,
    /// The motor that starts the engine of a car (`SFX_STARTER_MOTOR_1`).
    StarterMotor(u8),
    /// The jingle of the ice cream van (`SFX_ICE_CREAM_VAN_TUNE_1`).
    IceCreamVanTune,
    /// The sound of a ped that burps (`SFX_BURP`).
    Burp,
    /// The sound of a ped that farts (`SFX_FART`).
    Fart,
    /// The sound of a mine bought in a car shop (`SFX_CAR_SHOP_MINE`).
    ShopMine,
    /// The sound of an oil stain bought in a car shop
    /// (`SFX_CAR_SHOP_OIL`).
    ShopOil,
    /// The sound of a car machine gun bought in a car shop
    /// (`SFX_CAR_SHOP_MACHINE_GUN`).
    ShopMachineGun,
    /// The sound of a car bomb bought in a car shop
    /// (`SFX_CAR_SHOP_BOMB`).
    ShopBomb,
    /// The sound of clean plates in a car shop (`SFX_CAR_SHOP_PLATES`).
    ShopPlates,
    /// The sound of a respray in a car shop (`SFX_CAR_SHOP_RESPRAY`).
    ShopRespray,
    /// The jingle of a GTA2 token that is collected (`secret_token_266`).
    ///
    /// The engine plays the sample 34 of the bank - the general power-up
    /// jingle (`SFX_GENERAL_POWERUP` in the name tables) - as a 2D sound
    /// when the token is collected
    /// (`sound_obj::SelectObjectImpactSound`, `sound_obj.cpp:1106-1110`).
    SecretToken,
}

impl WorldSfx {
    /// Every sound of the catalogue.
    #[allow(dead_code)]
    pub(in crate::game) const ALL: &'static [WorldSfx] = &[
        WorldSfx::PistolShot,
        WorldSfx::MachineGun,
        WorldSfx::SilencedMachineGun,
        WorldSfx::Shotgun,
        WorldSfx::RocketLauncher,
        WorldSfx::FlameThrower,
        WorldSfx::WaterCannon,
        WorldSfx::Electrocuted,
        WorldSfx::Tazer,
        WorldSfx::ArmBomb,
        WorldSfx::RocketLaunchFail,
        WorldSfx::SmallExplosion,
        WorldSfx::MediumExplosion,
        WorldSfx::LargeExplosion,
        WorldSfx::FootstepMetalSolid(1),
        WorldSfx::FootstepMetalSolid(2),
        WorldSfx::FootstepMetalSolid(3),
        WorldSfx::FootstepMetalSolid(4),
        WorldSfx::FootstepConcrete(1),
        WorldSfx::FootstepConcrete(2),
        WorldSfx::FootstepConcrete(3),
        WorldSfx::FootstepConcrete(4),
        WorldSfx::FootstepGravelGrass(1),
        WorldSfx::FootstepGravelGrass(2),
        WorldSfx::FootstepGravelGrass(3),
        WorldSfx::FootstepGravelGrass(4),
        WorldSfx::FootstepWood(1),
        WorldSfx::FootstepWood(2),
        WorldSfx::FootstepWood(3),
        WorldSfx::FootstepWood(4),
        WorldSfx::FallingDeath,
        WorldSfx::DeathScream,
        WorldSfx::PedBurning,
        WorldSfx::CarBurning,
        WorldSfx::BulletPed,
        WorldSfx::BulletCar(1),
        WorldSfx::BulletCar(2),
        WorldSfx::BulletCar(3),
        WorldSfx::BulletWall(1),
        WorldSfx::BulletWall(2),
        WorldSfx::BulletWall(3),
        WorldSfx::PunchHit,
        WorldSfx::EngineSaloon,
        WorldSfx::EngineCompact,
        WorldSfx::EngineSportsSaloon,
        WorldSfx::EngineSupercar,
        WorldSfx::EngineVan,
        WorldSfx::EngineTruck,
        WorldSfx::EngineModelCar,
        WorldSfx::CarAlarm(1),
        WorldSfx::CarAlarm(2),
        WorldSfx::PoliceSirenNormal,
        WorldSfx::PoliceSirenFast,
        WorldSfx::StandardHorn,
        WorldSfx::WeedyHorn,
        WorldSfx::MeatyHorn,
        WorldSfx::TruckHorn,
        WorldSfx::TrainHorn,
        WorldSfx::TrainEngine,
        WorldSfx::TrainRolling,
        WorldSfx::TrainArriving,
        WorldSfx::TrainDeparting,
        WorldSfx::CarDamage,
        WorldSfx::SkiddingRoad,
        WorldSfx::ReverseBeep,
        WorldSfx::CarDoorOpen,
        WorldSfx::CarDoorClose,
        WorldSfx::TruckDoorOpen,
        WorldSfx::TruckDoorClose,
        WorldSfx::AirBrakes,
        WorldSfx::CarCrush,
        WorldSfx::TankTracks,
        WorldSfx::CollisionCarCarSoft,
        WorldSfx::CollisionCarCarMedium,
        WorldSfx::CollisionCarCarHard,
        WorldSfx::CollisionCarPedBounce,
        WorldSfx::CollisionCarPedSquash,
        WorldSfx::PhoneRing,
        WorldSfx::SlidingDoor,
        WorldSfx::Splash,
        WorldSfx::IndustrialMachine,
        WorldSfx::ConveyorBelt,
        WorldSfx::Fan,
        WorldSfx::ElectricHum,
        WorldSfx::WaterStream,
        WorldSfx::NearCarNoise,
        WorldSfx::StarterMotor(1),
        WorldSfx::StarterMotor(2),
        WorldSfx::IceCreamVanTune,
        WorldSfx::Burp,
        WorldSfx::Fart,
        WorldSfx::ShopMine,
        WorldSfx::ShopOil,
        WorldSfx::ShopMachineGun,
        WorldSfx::ShopBomb,
        WorldSfx::ShopPlates,
        WorldSfx::ShopRespray,
        WorldSfx::SecretToken,
    ];

    /// The number of the sound in the bank of the city.
    ///
    /// The number is the place of the sound in the bank; the three banks of
    /// the cities use the same numbers.
    pub(in crate::game) fn entry(self) -> usize {
        match self {
            WorldSfx::PistolShot => 311,
            WorldSfx::MachineGun => 312,
            WorldSfx::SilencedMachineGun => 313,
            WorldSfx::Shotgun => 314,
            WorldSfx::RocketLauncher => 315,
            WorldSfx::FlameThrower => 316,
            WorldSfx::WaterCannon => 317,
            WorldSfx::Tazer => 318,
            WorldSfx::ArmBomb => 319,
            WorldSfx::Electrocuted => 58,
            WorldSfx::ShopMine => 62,
            WorldSfx::ShopOil => 63,
            WorldSfx::ShopMachineGun => 64,
            WorldSfx::ShopBomb => 65,
            WorldSfx::ShopPlates => 66,
            WorldSfx::ShopRespray => 67,
            WorldSfx::RocketLaunchFail => 171,
            WorldSfx::SmallExplosion => 186,
            WorldSfx::MediumExplosion => 187,
            WorldSfx::LargeExplosion => 188,
            // The four steps of a surface follow each other in the bank.
            WorldSfx::FootstepMetalSolid(step) => 193 + step.clamp(1, 4) as usize,
            WorldSfx::FootstepConcrete(step) => 197 + step.clamp(1, 4) as usize,
            WorldSfx::FootstepGravelGrass(step) => 201 + step.clamp(1, 4) as usize,
            WorldSfx::FootstepWood(step) => 205 + step.clamp(1, 4) as usize,
            WorldSfx::FallingDeath => 193,
            WorldSfx::DeathScream => 232,
            WorldSfx::PedBurning => 189,
            WorldSfx::CarBurning => 190,
            WorldSfx::BulletPed => 42,
            WorldSfx::BulletCar(step) => 42 + step.clamp(1, 3) as usize,
            WorldSfx::BulletWall(step) => 48 + step.clamp(1, 3) as usize,
            WorldSfx::PunchHit => 59,
            WorldSfx::EngineSaloon => 3,
            WorldSfx::EngineCompact => 4,
            WorldSfx::EngineSportsSaloon => 5,
            WorldSfx::EngineSupercar => 6,
            WorldSfx::EngineVan => 7,
            WorldSfx::EngineTruck => 8,
            WorldSfx::EngineModelCar => 9,
            WorldSfx::CarAlarm(step) => 11 + step.clamp(1, 2) as usize,
            WorldSfx::PoliceSirenNormal => 14,
            WorldSfx::PoliceSirenFast => 15,
            WorldSfx::StandardHorn => 16,
            WorldSfx::WeedyHorn => 17,
            WorldSfx::MeatyHorn => 18,
            WorldSfx::TruckHorn => 19,
            WorldSfx::TrainHorn => 20,
            WorldSfx::TrainEngine => 10,
            WorldSfx::TrainRolling => 11,
            WorldSfx::TrainArriving => 139,
            WorldSfx::TrainDeparting => 140,
            WorldSfx::CarDamage => 21,
            WorldSfx::SkiddingRoad => 22,
            WorldSfx::ReverseBeep => 24,
            WorldSfx::CarDoorOpen => 25,
            WorldSfx::CarDoorClose => 26,
            WorldSfx::TruckDoorOpen => 27,
            WorldSfx::TruckDoorClose => 28,
            WorldSfx::AirBrakes => 29,
            WorldSfx::CarCrush => 36,
            WorldSfx::TankTracks => 35,
            WorldSfx::CollisionCarCarSoft => 37,
            WorldSfx::CollisionCarCarMedium => 38,
            WorldSfx::CollisionCarCarHard => 39,
            WorldSfx::CollisionCarPedBounce => 40,
            WorldSfx::CollisionCarPedSquash => 41,
            WorldSfx::PhoneRing => 30,
            WorldSfx::SlidingDoor => 31,
            WorldSfx::Splash => 68,
            WorldSfx::IndustrialMachine => 149,
            WorldSfx::ConveyorBelt => 150,
            WorldSfx::Fan => 166,
            WorldSfx::ElectricHum => 192,
            WorldSfx::WaterStream => 185,
            WorldSfx::NearCarNoise => 0,
            // The two sounds of the starter follow each other in the bank.
            WorldSfx::StarterMotor(starter) => starter.clamp(1, 2) as usize,
            WorldSfx::IceCreamVanTune => 23,
            WorldSfx::Burp => 309,
            WorldSfx::Fart => 310,
            // The jingle of the GTA2 token: the sample 34 of the bank, the
            // general power-up sound (`sound_obj.cpp:1106-1110`).
            WorldSfx::SecretToken => 34,
        }
    }

    /// The name of the sound in the original game.
    #[allow(dead_code)]
    pub(in crate::game) fn name(self) -> &'static str {
        sound_name(Bank::Downtown.name(), self.entry()).unwrap_or("SFX_UNKNOWN")
    }
}

/// The sound a weapon makes when it is fired.
///
/// The original names are `SFX_`...; which weapon makes which sound
/// (`Weapon::pistol_5DD860`, `Weapon::smg_5DDD20`, `Weapon::shotgun_5DD290`,
/// `Weapon::dual_pistol_5DDA70`, `Weapon::rocket_5E3850`,
/// `Weapon::flamethrower_5DD0F0`, `Weapon::silence_smg`,
/// `Weapon::shocker_5E06B0`...).  Weapons that are not guns or whose
/// sound is not in the bank (`Molotov`, `Grenade`, the vehicle weapons)
/// have no sound; `RocketLaunchFail`, `WaterCannon`, `ArmBomb` are
/// known sounds in the bank but their event is not mapped here.  What
/// happens when a grenade explodes or a molotov burns is not a
/// `weapon_sound`, it is `WeaponSound::Explosion`.
pub(in crate::game) fn weapon_sound(kind: crate::weapons::WeaponType) -> Option<WorldSfx> {
    use crate::weapons::WeaponType as Weapon;
    Some(match kind {
        // The pistol; the dual pistol has two pistols.
        Weapon::Pistol | Weapon::DualPistol => WorldSfx::PistolShot,
        // The machine gun.
        Weapon::Smg => WorldSfx::MachineGun,
        // The silenced machine gun.
        Weapon::SilencedSmg => WorldSfx::SilencedMachineGun,
        // The shotgun.
        Weapon::Shotgun => WorldSfx::Shotgun,
        // The rocket launcher.
        Weapon::Rocket => WorldSfx::RocketLauncher,
        // The flame thrower.
        Weapon::Flamethrower => WorldSfx::FlameThrower,
        // The electro gun (shocker): `SFX_TAZER`.
        Weapon::ElectroGun => WorldSfx::Tazer,
        // The car machine gun: the machine gun of the ped.
        Weapon::CarSmg => WorldSfx::MachineGun,
        // Arming the car bomb (`Weapon::car_bomb_5E...`).
        Weapon::CarBomb => WorldSfx::ArmBomb,
        // The thrown weapons make no sound when they are thrown; a
        // thrown grenade's explosion and a thrown molotov landing are
        // `WeaponSound::Explosion`, not `weapon_sound`.  `RocketLaunchFail`,
        // `WaterCannon` exist in the bank but no event plays them.
        _ => return None,
    })
}

/// The sound of the steps of a foot on a tile of a surface group.
///
/// The `SPEC` section of a style file gives every tile a *surface
/// group* (1 to 10; 0 = the tile is in no group; the group 4 is the
/// water).  The ped plays a sound when a step is taken
/// (`FUN_0041b0d0`); `variant` picks one of the four sounds of a step,
/// 1..=4.
///
/// The groups (community names in the style viewers): the groups 1 and
/// 3 are concrete (a tile in no list counts as 1; group 3 is the
/// special roads); the groups 2 and 10 are grass and dirt and gravel;
/// the groups 5, 6, 8 and 9 are metal (electrified, metal walls); the
/// group 7 is wood.  The water (group 4) has no sound of the steps; no
/// other groups exist.
pub(in crate::game) fn footstep_sound(group: u8, variant: u8) -> Option<WorldSfx> {
    let variant = variant.clamp(1, 4);
    match group {
        // A tile in no list counts as group 1.  Group 3 is the special
        // roads.
        0 | 1 | 3 => Some(WorldSfx::FootstepConcrete(variant)),
        // Grass, dirt, gravel; the walls of grass and dirt.
        2 | 10 => Some(WorldSfx::FootstepGravelGrass(variant)),
        // Metal; electrified; electrified platforms; metal walls.
        5 | 6 | 8 | 9 => Some(WorldSfx::FootstepMetalSolid(variant)),
        // Wood.
        7 => Some(WorldSfx::FootstepWood(variant)),
        // The water; no other groups.
        _ => None,
    }
}
