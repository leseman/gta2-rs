//! The sound banks of the original game.
//!
//! The sounds of GTA2 are not loose WAV files: they live in banks of two
//! files - an index file (`fstyle.sdt`, `bil.sdt`, ...) and a data file
//! (`fstyle.raw`, ...) that holds the samples of the sounds.  The front end
//! sounds are in the bank `fstyle`, the sounds of the city in the banks
//! `bil`, `wil` and `ste`.
//!
//! The index file holds one record of 24 bytes per sound, six little endian
//! 32 bit numbers:
//!
//! 1. the offset of the sound in the data file (bytes),
//! 2. the length of the sound (bytes),
//! 3. the sample rate (Hz),
//! 4. the loop start (bytes from the beginning of the sound, 0 = none),
//! 5. the loop end (bytes, 0 = the end of the sound),
//! 6. always `0xffffffff`.
//!
//! The data file holds the samples back to back, without any headers.  They
//! are mono: almost all of them are signed 16 bit little endian PCM, while
//! the cop radio sounds of the district banks are unsigned 8 bit PCM
//! (silence at 128).  The encoding is therefore decided by the sample rate:
//! 5500 Hz is 8 bit, everything else is 16 bit.
//!
//! The sounds of the `fstyle` bank come in pairs: one ending in `L` and one
//! in `R`.  The original game plays both of them at the same time, through
//! the left and the right speaker.  The rebuild plays the `R` one of each
//! pair, which is the sound that was extracted to the WAV files of the front
//! end, so the menus sound as they did before.
//!
//! The banks of the cities share their numbers: the number of a sound is its
//! place in the bank, and the same number is the same sound in `wil`, `ste`
//! and `bil` - only the samples of the sounds that belong to a city are
//! different in each of them.  The names of the sounds are in
//! [`super::sfx_names`].
//!
//! A bank is read into the memory when the first sound of it is played;
//! the samples of a sound are read into the memory once.  The sound
//! itself is handed to the mixer ([`super::mixer`]); when there is no
//! audio device, it is written to a WAV file in the temporary folder of
//! the system instead.  The playback itself is in [`crate::game::audio`].

use super::sfx_names::sound_name;
use super::*;
use std::collections::HashSet;
use std::sync::Mutex;

/// The size of one record of the index file.
const SDT_RECORD_SIZE: usize = 24;

/// The value the sixth field of every record of the banks of GTA2 has.
const TRAILING_SENTINEL: u32 = 0xFFFF_FFFF;

/// The sample rate of the 8 bit unsigned samples of GTA2 (the cop radio).
const U8_SAMPLE_RATE: u32 = 5500;

/// A bank of the sounds of the original game.
///
/// A bank is the pair of files `<name>.sdt` and `<name>.raw` in the folder
/// `audio` of the install: `fstyle` holds the sounds of the front end, the
/// three others the sounds of the cities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Bank {
    /// The sounds of the front end (`fstyle`).
    FrontEnd,
    /// The sounds of the city of Downtown (`wil`).
    Downtown,
    /// The sounds of the city of Residential (`ste`).
    Residential,
    /// The sounds of the city of Industrial (`bil`).
    Industrial,
}

impl Bank {
    /// The name of the bank; it is the name of its files without the
    /// extension.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Bank::FrontEnd => "fstyle",
            Bank::Downtown => "wil",
            Bank::Residential => "ste",
            Bank::Industrial => "bil",
        }
    }

    /// The bank with the given name.
    ///
    /// The names of the banks of the original game are also the names of the
    /// styles of the areas (`wil.sty`, `ste.sty` and `bil.sty`), so the
    /// style of an area says which bank of sounds belongs to it.
    pub(super) fn from_name(name: &str) -> Option<Bank> {
        match name {
            "fstyle" => Some(Bank::FrontEnd),
            "wil" => Some(Bank::Downtown),
            "ste" => Some(Bank::Residential),
            "bil" => Some(Bank::Industrial),
            _ => None,
        }
    }

    /// The banks of the cities.
    #[allow(dead_code)]
    pub(super) const CITIES: &'static [Bank] =
        &[Bank::Downtown, Bank::Residential, Bank::Industrial];
}

/// One record of the index file of a bank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SampleEntry {
    /// The offset of the sound in the data file (bytes).
    pub(super) offset: u32,
    /// The length of the sound (bytes).
    pub(super) size: u32,
    /// The sample rate of the sound (Hz).
    pub(super) sample_rate: u32,
    /// The loop start of the sound (bytes from its beginning, 0 = none).
    pub(super) loop_start: u32,
    /// The loop end of the sound (bytes, 0 = the end of the sound).
    pub(super) loop_end: u32,
    /// The sixth field of the record; `0xffffffff` in the banks of GTA2.
    pub(super) trailing: u32,
}

impl SampleEntry {
    /// Whether the sound is a looped one.
    ///
    /// The sounds of the city are looped; the rebuild does not play them
    /// yet, so the loop points are only read for now.
    #[allow(dead_code)]
    pub(super) fn has_loop(&self) -> bool {
        self.loop_start != 0 || self.loop_end != 0
    }
}

/// The samples of one sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sample {
    /// The samples as signed 16 bit little endian PCM.
    pub(super) pcm: Vec<i16>,
    /// The sample rate (Hz).
    pub(super) sample_rate: u32,
}

/// A sound bank of the original game: the index file and the samples.
#[derive(Clone, Debug)]
pub(super) struct SoundBank {
    /// The records of the index file.
    pub(super) entries: Vec<SampleEntry>,
    /// The samples of the data file.
    raw: Vec<u8>,
}

impl SoundBank {
    /// Read a bank: the index file and the data file next to it.
    ///
    /// The data file has the name of the index file with the extension
    /// `raw`, so `fstyle.sdt` is read together with `fstyle.raw`.
    pub(super) fn load(index_path: &Path) -> Result<SoundBank, String> {
        let index = std::fs::read(index_path)
            .map_err(|e| format!("cannot read {}: {e}", index_path.display()))?;
        let entries = parse_sdt(&index)?;
        // The sixth field of every record of the banks of the original game
        // is `0xffffffff`; a file without it is not one of them.
        if entries.is_empty() || entries.iter().any(|e| e.trailing != TRAILING_SENTINEL) {
            return Err(format!(
                "{} is not a sound bank of the original game",
                index_path.display()
            ));
        }
        let data_path = index_path.with_extension("raw");
        let raw = std::fs::read(&data_path)
            .map_err(|e| format!("cannot read {}: {e}", data_path.display()))?;
        Ok(SoundBank { entries, raw })
    }

    /// The number of sounds in the bank.
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    /// The samples of a sound, decoded.
    ///
    /// The 8 bit unsigned samples (the cop radio) are widened to 16 bit, so
    /// every sound of a bank comes out the same way.
    pub(super) fn sample(&self, index: usize) -> Result<Sample, String> {
        let entry = self
            .entries
            .get(index)
            .ok_or_else(|| format!("the bank has no sound {index}"))?;
        let start = entry.offset as usize;
        let end = start
            .checked_add(entry.size as usize)
            .ok_or_else(|| format!("the sound {index} is too big"))?;
        if end > self.raw.len() {
            return Err(format!(
                "the sound {index} lies outside of the data file ({}..{end} of {})",
                start,
                self.raw.len()
            ));
        }
        let bytes = &self.raw[start..end];
        let pcm = if entry.sample_rate == U8_SAMPLE_RATE {
            // Unsigned 8 bit PCM, silence at 128.
            bytes.iter().map(|&b| ((b as i16) - 128) << 8).collect()
        } else {
            if bytes.len() % 2 != 0 {
                return Err(format!("the sound {index} has an odd length"));
            }
            bytes
                .chunks_exact(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
                .collect()
        };
        Ok(Sample {
            pcm,
            sample_rate: entry.sample_rate,
        })
    }
}

/// Read the records of an index file.
///
/// The file has to be a non-empty multiple of 24 bytes; every record is six
/// little endian 32 bit numbers.
pub(super) fn parse_sdt(data: &[u8]) -> Result<Vec<SampleEntry>, String> {
    if data.is_empty() {
        return Err("the sound index is empty".to_string());
    }
    if data.len() % SDT_RECORD_SIZE != 0 {
        return Err(format!(
            "the sound index has {} bytes, which is not a multiple of {SDT_RECORD_SIZE}",
            data.len()
        ));
    }
    let mut entries = Vec::with_capacity(data.len() / SDT_RECORD_SIZE);
    for record in data.chunks_exact(SDT_RECORD_SIZE) {
        let field = |n: usize| u32::from_le_bytes(record[n * 4..n * 4 + 4].try_into().unwrap());
        entries.push(SampleEntry {
            offset: field(0),
            size: field(1),
            sample_rate: field(2),
            loop_start: field(3),
            loop_end: field(4),
            trailing: field(5),
        });
    }
    Ok(entries)
}

/// The sounds of the game.
///
/// The sounds of the front end come from the `fstyle` bank of the original
/// game; the names are the ones the front end uses for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum SfxId {
    /// The cursor moved up.
    MenuUp,
    /// The cursor moved down.
    MenuDown,
    /// The cursor moved left.
    MenuLeft,
    /// The cursor moved right.
    MenuRight,
    /// A menu entry was chosen.
    MenuSelect,
    /// The menu was left.
    MenuBack,
    /// A letter was typed.
    MenuType,
    /// A letter was deleted.
    MenuBackspace,
    /// A cheat code was recognised.
    Cheat,
}

impl SfxId {
    /// Every sound of the game.
    pub(super) const ALL: &'static [SfxId] = &[
        SfxId::MenuUp,
        SfxId::MenuDown,
        SfxId::MenuLeft,
        SfxId::MenuRight,
        SfxId::MenuSelect,
        SfxId::MenuBack,
        SfxId::MenuType,
        SfxId::MenuBackspace,
        SfxId::Cheat,
    ];

    /// The sound of the `fstyle` bank.
    ///
    /// The bank holds every sound twice, once for the left and once for the
    /// right speaker; the `R` one of the pair is played.
    pub(super) fn fstyle_entry(self) -> usize {
        match self {
            SfxId::MenuUp => 1,
            SfxId::MenuDown => 3,
            SfxId::MenuLeft => 5,
            SfxId::MenuRight => 7,
            SfxId::MenuSelect => 9,
            SfxId::MenuBack => 11,
            SfxId::MenuType => 13,
            SfxId::MenuBackspace => 15,
            SfxId::Cheat => 17,
        }
    }

    /// The name of the sound in the original game.
    pub(super) fn original_name(self) -> &'static str {
        match self {
            SfxId::MenuUp => "SFX_FE_UP_R",
            SfxId::MenuDown => "SFX_FE_DOWN_R",
            SfxId::MenuLeft => "SFX_FE_LEFT_R",
            SfxId::MenuRight => "SFX_FE_RIGHT_R",
            SfxId::MenuSelect => "SFX_FE_RETURN_R",
            SfxId::MenuBack => "SFX_FE_ESCAPE_R",
            SfxId::MenuType => "SFX_FE_TYPE_R",
            SfxId::MenuBackspace => "SFX_FE_BACKSPACE_R",
            SfxId::Cheat => "SFX_FE_CHEAT_R",
        }
    }

    /// The name of the WAV file the sound was extracted to.
    ///
    /// The file is only used when the bank of the original game is not
    /// there; the sound itself comes from the bank.
    pub(super) fn legacy_name(self) -> &'static str {
        match self {
            SfxId::MenuUp => "sfx_menu_up.wav",
            SfxId::MenuDown => "sfx_menu_down.wav",
            SfxId::MenuLeft => "sfx_menu_left.wav",
            SfxId::MenuRight => "sfx_menu_right.wav",
            SfxId::MenuSelect => "sfx_menu_select.wav",
            SfxId::MenuBack => "sfx_menu_back.wav",
            SfxId::MenuType => "sfx_menu_type.wav",
            SfxId::MenuBackspace => "sfx_menu_backspace.wav",
            SfxId::Cheat => "SFX_FE_CHEAT_R.wav",
        }
    }
}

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
/// The sounds are not played yet; the gameplay code of the world sounds will
/// use them.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum WorldSfx {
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
    /// A car that is crushed.
    CarCrush,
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
}

impl WorldSfx {
    /// Every sound of the catalogue.
    #[allow(dead_code)]
    pub(super) const ALL: &'static [WorldSfx] = &[
        WorldSfx::PistolShot,
        WorldSfx::MachineGun,
        WorldSfx::SilencedMachineGun,
        WorldSfx::Shotgun,
        WorldSfx::RocketLauncher,
        WorldSfx::FlameThrower,
        WorldSfx::WaterCannon,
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
        WorldSfx::CarDamage,
        WorldSfx::SkiddingRoad,
        WorldSfx::ReverseBeep,
        WorldSfx::CarDoorOpen,
        WorldSfx::CarDoorClose,
        WorldSfx::TruckDoorOpen,
        WorldSfx::TruckDoorClose,
        WorldSfx::AirBrakes,
        WorldSfx::CarCrush,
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
    ];

    /// The number of the sound in the bank of the city.
    ///
    /// The number is the place of the sound in the bank; the three banks of
    /// the cities use the same numbers.
    pub(super) fn entry(self) -> usize {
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
            WorldSfx::CarDamage => 21,
            WorldSfx::SkiddingRoad => 22,
            WorldSfx::ReverseBeep => 24,
            WorldSfx::CarDoorOpen => 25,
            WorldSfx::CarDoorClose => 26,
            WorldSfx::TruckDoorOpen => 27,
            WorldSfx::TruckDoorClose => 28,
            WorldSfx::AirBrakes => 29,
            WorldSfx::CarCrush => 36,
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
        }
    }

    /// The name of the sound in the original game.
    #[allow(dead_code)]
    pub(super) fn name(self) -> &'static str {
        sound_name(Bank::Downtown.name(), self.entry()).unwrap_or("SFX_UNKNOWN")
    }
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
pub(super) fn footstep_sound(group: u8, variant: u8) -> Option<WorldSfx> {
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

/// A sound that was played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PlayedSound {
    /// A sound of the front end (`fstyle`).
    FrontEnd(SfxId),
    /// A sound of a city.
    City {
        /// The bank the sound came from.
        bank: Bank,
        /// The number of the sound in the bank.
        entry: usize,
    },
}

impl PlayedSound {
    /// The name of the sound in the original game.
    pub(super) fn name(&self) -> &'static str {
        match self {
            PlayedSound::FrontEnd(id) => id.original_name(),
            PlayedSound::City { bank, entry } => {
                sound_name(bank.name(), *entry).unwrap_or("SFX_UNKNOWN")
            }
        }
    }

    /// The bank the sound comes from.
    fn bank(&self) -> Bank {
        match self {
            PlayedSound::FrontEnd(_) => Bank::FrontEnd,
            PlayedSound::City { bank, .. } => *bank,
        }
    }

    /// The number of the sound in its bank.
    fn entry(&self) -> usize {
        match self {
            PlayedSound::FrontEnd(id) => id.fstyle_entry(),
            PlayedSound::City { entry, .. } => *entry,
        }
    }
}

/// The state of the sound player.
#[derive(Default)]
struct SfxState {
    /// The install the banks were read from.
    root: Option<PathBuf>,
    /// The banks that were read, by their name.
    banks: HashMap<Bank, SoundBank>,
    /// The banks that were already looked for.
    ///
    /// A bank that is not there is not looked for again and again.
    tried: HashSet<Bank>,
    /// The samples of the sounds that were read, by bank and number.
    samples: HashMap<(Bank, usize), Sample>,
    /// The WAV files of the sounds that were played already.
    files: HashMap<(Bank, usize), PathBuf>,
    /// The sounds that were played, in order.
    ///
    /// The list is short - the sounds of the front end are not played that
    /// often - and it says which sound was played when one of them does not
    /// come out.
    #[allow(dead_code)]
    played: Vec<PlayedSound>,
}

/// The sounds of the game, played from the banks of the original game.
///
/// The banks are read when the first sound of a bank is played.  The
/// sounds are handed to the mixer; when there is no audio device, they
/// are written to WAV files in the temporary folder of the system and
/// played another way.  The files are written once and are removed when
/// the game ends.
pub(super) struct SfxPlayer {
    state: Mutex<SfxState>,
    folder: PathBuf,
}

impl SfxPlayer {
    /// A player without a bank; the banks are read when they are needed.
    pub(super) fn new() -> SfxPlayer {
        let folder = std::env::temp_dir().join(format!("gta2-sfx-{}", std::process::id()));
        SfxPlayer {
            state: Mutex::new(SfxState::default()),
            folder,
        }
    }

    /// The samples of a sound, ready to play; `None` when the bank of
    /// the original game or the sound is not there.
    pub(super) fn sample_of(&self, game_root: &Path, sound: PlayedSound) -> Option<Sample> {
        let mut state = self.state.lock().ok()?;
        state.play(sound);
        sample(&mut state, game_root, sound)
    }

    /// The WAV file of a sound of the front end; it is written when it is
    /// not there yet.
    ///
    /// The file of a sound is written once and is then played again and
    /// again.
    ///
    /// Returns `None` when the bank of the original game is not there, so
    /// that the caller can fall back to the extracted WAV files.
    #[allow(dead_code)]
    pub(super) fn wav_file(&self, game_root: &Path, id: SfxId) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        let sound = PlayedSound::FrontEnd(id);
        state.play(sound);
        self.wav_path_in(&mut state, game_root, sound)
    }

    /// The WAV file of a sound; it is written when it is not there yet.
    ///
    /// Returns `None` when the bank of the original game is not there.
    pub(super) fn wav_path(&self, game_root: &Path, sound: PlayedSound) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        self.wav_path_in(&mut state, game_root, sound)
    }

    /// The WAV file of a sound of a city.
    ///
    /// The number of the sound is its place in the bank of the city; the
    /// name of the sound is looked up in the table of the names.
    ///
    /// Returns `None` when the bank of the city is not there.
    #[allow(dead_code)]
    pub(super) fn city_wav_file(
        &self,
        game_root: &Path,
        bank: Bank,
        entry: usize,
    ) -> Option<PathBuf> {
        let mut state = self.state.lock().ok()?;
        let sound = PlayedSound::City { bank, entry };
        state.play(sound);
        self.wav_path_in(&mut state, game_root, sound)
    }

    /// The WAV file of a sound of the world.
    ///
    /// The sound comes from the bank of the city it is asked for.
    #[allow(dead_code)]
    pub(super) fn world_wav_file(
        &self,
        game_root: &Path,
        bank: Bank,
        sound: WorldSfx,
    ) -> Option<PathBuf> {
        self.city_wav_file(game_root, bank, sound.entry())
    }

    /// The WAV file of a sound of a bank; it is written when it is not there
    /// yet.
    fn wav_path_in(
        &self,
        state: &mut SfxState,
        game_root: &Path,
        sound: PlayedSound,
    ) -> Option<PathBuf> {
        let key = (sound.bank(), sound.entry());
        check_root(state, game_root);
        if let Some(cached) = state.files.get(&key) {
            if cached.exists() {
                return Some(cached.clone());
            }
        }
        let sample = sample(state, game_root, sound)?;
        let name = sound.name();
        let path = self
            .folder
            .join(format!("{}_{}_{}.wav", key.0.name(), key.1, name));
        if std::fs::create_dir_all(&self.folder).is_err() {
            return None;
        }
        // The file is written when the sound is resolved for the first time.
        // The folder has the number of the process in its name, so a file of
        // an earlier run of the game cannot be used by mistake.
        if std::fs::write(&path, wav_bytes(&sample)).is_err() {
            return None;
        }
        state.files.insert(key, path.clone());
        Some(path)
    }

    /// The sounds that were played, in order.
    ///
    /// The list helps when a sound does not come out; it is also what the
    /// tests look at.
    #[allow(dead_code)]
    pub(super) fn played(&self) -> Vec<PlayedSound> {
        self.state
            .lock()
            .map(|state| state.played.clone())
            .unwrap_or_default()
    }
}

/// Point the player at `game_root`, throwing away what was read from
/// another install.
fn check_root(state: &mut SfxState, game_root: &Path) {
    if state.root.as_deref() != Some(game_root) {
        // The game points at another install now; the banks and the WAV
        // files of the old one are of no use any more.
        state.root = Some(game_root.to_path_buf());
        state.banks.clear();
        state.tried.clear();
        state.samples.clear();
        state.files.clear();
    }
}

/// The samples of a sound, read from its bank; `None` when the bank or
/// the sound is not there.
fn sample(state: &mut SfxState, game_root: &Path, sound: PlayedSound) -> Option<Sample> {
    let bank = sound.bank();
    let entry = sound.entry();
    let key = (bank, entry);
    check_root(state, game_root);
    if let Some(sample) = state.samples.get(&key) {
        return Some(sample.clone());
    }
    if !state.tried.contains(&bank) {
        state.tried.insert(bank);
        let index = sound_bank_dir(game_root).join(format!("{}.sdt", bank.name()));
        match SoundBank::load(&index) {
            Ok(loaded) => {
                state.banks.insert(bank, loaded);
            }
            Err(e) => eprintln!(
                "gta2: no sounds of the original game ({}): {e}",
                bank.name()
            ),
        }
    }
    let data = state.banks.get(&bank)?;
    if entry >= data.len() {
        eprintln!(
            "gta2: the bank {} has {} sounds, but the sound {} is needed",
            bank.name(),
            data.len(),
            sound.name()
        );
        return None;
    }
    let name = sound.name();
    let sample = match data.sample(entry) {
        Ok(sample) => sample,
        Err(e) => {
            eprintln!("gta2: the sound {name} is broken: {e}");
            return None;
        }
    };
    state.samples.insert(key, sample.clone());
    Some(sample)
}

impl SfxState {
    /// Remember that a sound was played.
    fn play(&mut self, sound: PlayedSound) {
        self.played.push(sound);
        // Only the last sounds are kept; the list is a help when a sound
        // does not come out.
        if self.played.len() > 32 {
            self.played.remove(0);
        }
    }
}

impl Drop for SfxPlayer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// A WAV file with the samples of a sound.
///
/// The file is a mono 16 bit PCM file, which is what the sounds of the
/// banks of GTA2 are.
pub(super) fn wav_bytes(sample: &Sample) -> Vec<u8> {
    let data_len = sample.pcm.len() * 2;
    let mut wav = Vec::with_capacity(44 + data_len);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + data_len) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample.sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample.sample_rate * 2).to_le_bytes()); // bytes per second
    wav.extend_from_slice(&2u16.to_le_bytes()); // bytes per frame
    wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_len as u32).to_le_bytes());
    for value in &sample.pcm {
        wav.extend_from_slice(&value.to_le_bytes());
    }
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The records of a small index file.
    fn sdt_bytes(entries: &[(u32, u32, u32)]) -> Vec<u8> {
        let mut data = Vec::new();
        for (offset, size, rate) in entries {
            data.extend_from_slice(&offset.to_le_bytes());
            data.extend_from_slice(&size.to_le_bytes());
            data.extend_from_slice(&rate.to_le_bytes());
            data.extend_from_slice(&0u32.to_le_bytes()); // loop start
            data.extend_from_slice(&0u32.to_le_bytes()); // loop end
            data.extend_from_slice(&TRAILING_SENTINEL.to_le_bytes());
        }
        data
    }

    /// The records of an index file are read the way the original game
    /// writes them.
    #[test]
    fn the_records_of_an_index_file_are_read() {
        let data = sdt_bytes(&[(0, 100, 22050), (100, 200, 5500)]);
        let entries = parse_sdt(&data).expect("the index file is read");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].offset, 0);
        assert_eq!(entries[0].size, 100);
        assert_eq!(entries[0].sample_rate, 22050);
        assert_eq!(entries[0].trailing, TRAILING_SENTINEL);
        assert!(!entries[0].has_loop());
        assert_eq!(entries[1].offset, 100);
        assert_eq!(entries[1].size, 200);
        assert_eq!(entries[1].sample_rate, 5500);
    }

    /// An index file that is not a whole number of records is refused.
    #[test]
    fn a_broken_index_file_is_refused() {
        assert!(parse_sdt(&[]).is_err(), "an empty index file");
        assert!(parse_sdt(&[0u8; 23]).is_err(), "a partial record");
        assert!(parse_sdt(&[0u8; 25]).is_err(), "a partial record");
    }

    /// A sound of a bank is decoded to the samples of the data file.
    #[test]
    fn the_samples_of_a_sound_are_decoded() {
        let data = sdt_bytes(&[(0, 4, 22050)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![0x00, 0x01, 0xff, 0xff],
        };
        let sample = bank.sample(0).expect("the sound is decoded");
        assert_eq!(sample.sample_rate, 22050);
        assert_eq!(sample.pcm, vec![256, -1]);
    }

    /// The 8 bit samples of the cop radio are widened to 16 bit.
    #[test]
    fn the_eight_bit_samples_are_widened() {
        let data = sdt_bytes(&[(0, 3, 5500)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![128, 129, 127],
        };
        let sample = bank.sample(0).expect("the sound is decoded");
        assert_eq!(sample.pcm, vec![0, 256, -256]);
    }

    /// A sound that lies outside of the data file is refused.
    #[test]
    fn a_sound_outside_of_the_data_file_is_refused() {
        let data = sdt_bytes(&[(0, 4, 22050), (100, 4, 22050)]);
        let bank = SoundBank {
            entries: parse_sdt(&data).expect("the index file is read"),
            raw: vec![0u8; 8],
        };
        assert!(bank.sample(1).is_err(), "the sound is outside of the data");
        assert!(bank.sample(2).is_err(), "the bank has no such sound");
    }

    /// Every sound of the front end has its own record of the bank.
    #[test]
    fn every_sound_has_a_record_of_its_own() {
        let mut entries = Vec::new();
        for sound in SfxId::ALL {
            assert!(
                !entries.contains(&sound.fstyle_entry()),
                "{sound:?} uses the record of another sound"
            );
            entries.push(sound.fstyle_entry());
        }
        // The bank holds the sounds in pairs, one for the left and one for
        // the right speaker; the `R` one of the pair is played.
        for sound in SfxId::ALL {
            assert_eq!(
                sound.fstyle_entry() % 2,
                1,
                "{sound:?} does not use the right channel of its pair"
            );
        }
    }

    /// The name of a sound of the original game tells which one it is.
    #[test]
    fn the_names_of_the_sounds_are_the_ones_of_the_original_game() {
        assert_eq!(SfxId::MenuUp.original_name(), "SFX_FE_UP_R");
        assert_eq!(SfxId::MenuDown.original_name(), "SFX_FE_DOWN_R");
        assert_eq!(SfxId::MenuLeft.original_name(), "SFX_FE_LEFT_R");
        assert_eq!(SfxId::MenuRight.original_name(), "SFX_FE_RIGHT_R");
        assert_eq!(SfxId::MenuSelect.original_name(), "SFX_FE_RETURN_R");
        assert_eq!(SfxId::MenuBack.original_name(), "SFX_FE_ESCAPE_R");
        assert_eq!(SfxId::MenuType.original_name(), "SFX_FE_TYPE_R");
        assert_eq!(SfxId::MenuBackspace.original_name(), "SFX_FE_BACKSPACE_R");
        assert_eq!(SfxId::Cheat.original_name(), "SFX_FE_CHEAT_R");
    }

    /// Every sound of the front end has its own name of the original game
    /// and its own name of the extracted WAV file.
    #[test]
    fn every_sound_has_a_name_of_its_own() {
        let mut originals = Vec::new();
        let mut legacy = Vec::new();
        for sound in SfxId::ALL {
            assert!(
                !originals.contains(&sound.original_name()),
                "{sound:?} uses the name of another sound"
            );
            originals.push(sound.original_name());
            assert!(
                !legacy.contains(&sound.legacy_name()),
                "{sound:?} uses the file name of another sound"
            );
            legacy.push(sound.legacy_name());
        }
    }

    /// The banks of the cities are found by their names.
    #[test]
    fn the_banks_of_the_cities_are_found_by_their_names() {
        assert_eq!(Bank::from_name("fstyle"), Some(Bank::FrontEnd));
        assert_eq!(Bank::from_name("wil"), Some(Bank::Downtown));
        assert_eq!(Bank::from_name("ste"), Some(Bank::Residential));
        assert_eq!(Bank::from_name("bil"), Some(Bank::Industrial));
        assert_eq!(Bank::from_name("mystery"), None);
        for bank in [
            Bank::FrontEnd,
            Bank::Downtown,
            Bank::Residential,
            Bank::Industrial,
        ] {
            assert_eq!(Bank::from_name(bank.name()), Some(bank));
        }
        // The three cities have a bank of their own.
        assert_eq!(Bank::CITIES.len(), 3);
        assert!(!Bank::CITIES.contains(&Bank::FrontEnd));
    }

    /// The sounds of the front end have the names of the original game in
    /// the table of the names.
    #[test]
    fn the_sounds_of_the_front_end_are_in_the_table_of_the_names() {
        for sound in SfxId::ALL {
            assert_eq!(
                sound_name(Bank::FrontEnd.name(), sound.fstyle_entry()),
                Some(sound.original_name()),
                "{} does not have the name of the original game",
                sound.original_name()
            );
        }
    }

    /// Every sound of the world has its own record in the bank.
    #[test]
    fn every_sound_of_the_world_has_a_record_of_its_own() {
        let mut entries = Vec::new();
        for sound in WorldSfx::ALL {
            assert!(
                !entries.contains(&sound.entry()),
                "{sound:?} uses the record of another sound"
            );
            entries.push(sound.entry());
        }
    }

    /// The sounds of the world have the names of the original game.
    ///
    /// The names are the ones of the table of the names of the developer, so
    /// this says that the records of the catalogue are the right ones.
    #[test]
    fn the_sounds_of_the_world_have_the_names_of_the_original_game() {
        let expected: &[(WorldSfx, &str)] = &[
            (WorldSfx::PistolShot, "SFX_PISTOL_SHOT"),
            (WorldSfx::MachineGun, "SFX_MACHINE_GUN"),
            (WorldSfx::SilencedMachineGun, "SFX_SILENCED_MGUN"),
            (WorldSfx::Shotgun, "SFX_SHOTGUN"),
            (WorldSfx::RocketLauncher, "SFX_ROCKET_LAUNCHER"),
            (WorldSfx::FlameThrower, "SFX_FLAME_THROWER"),
            (WorldSfx::WaterCannon, "SFX_WATER_CANNON"),
            (WorldSfx::Tazer, "SFX_TAZER"),
            (WorldSfx::ArmBomb, "SFX_ARM_BOMB"),
            (WorldSfx::RocketLaunchFail, "SFX_ROCKET_LAUNCH_FAIL"),
            (WorldSfx::SmallExplosion, "SFX_SML_EXPLOSION"),
            (WorldSfx::MediumExplosion, "SFX_MED_EXPLOSION"),
            (WorldSfx::LargeExplosion, "SFX_LRG_EXPLOSION"),
            (
                WorldSfx::FootstepMetalSolid(1),
                "SFX_FOOTSTEP_METAL_SOLID_1",
            ),
            (
                WorldSfx::FootstepMetalSolid(4),
                "SFX_FOOTSTEP_METAL_SOLID_4",
            ),
            (WorldSfx::FootstepConcrete(1), "SFX_FOOTSTEP_CONCRETE_1"),
            (WorldSfx::FootstepConcrete(4), "SFX_FOOTSTEP_CONCRETE_4"),
            (
                WorldSfx::FootstepGravelGrass(1),
                "SFX_FOOTSTEP_GRAVEL_GRASS_1",
            ),
            (
                WorldSfx::FootstepGravelGrass(4),
                "SFX_FOOTSTEP_GRAVEL_GRASS_4",
            ),
            (WorldSfx::FootstepWood(1), "SFX_FOOTSTEP_WOOD_1"),
            (WorldSfx::FootstepWood(4), "SFX_FOOTSTEP_WOOD_4"),
            (WorldSfx::FallingDeath, "SFX_FALLING_DEATH"),
            (WorldSfx::DeathScream, "SFX_SPEECH_DEATH_SCREAM"),
            (WorldSfx::PedBurning, "SFX_PED_BURNING"),
            (WorldSfx::CarBurning, "SFX_CAR_BURNING"),
            (WorldSfx::BulletPed, "SFX_BULLET_PED"),
            (WorldSfx::BulletCar(1), "SFX_BULLET_CAR_1"),
            (WorldSfx::BulletCar(3), "SFX_BULLET_CAR_3"),
            (WorldSfx::BulletWall(1), "SFX_BULLET_WALL_1"),
            (WorldSfx::BulletWall(3), "SFX_BULLET_WALL_3"),
            (WorldSfx::PunchHit, "SFX_PUNCH_HIT"),
            (WorldSfx::EngineSaloon, "SFX_STANDARD_SALOON_ENGINE"),
            (WorldSfx::EngineCompact, "SFX_COMPACT_ENGINE"),
            (WorldSfx::EngineSportsSaloon, "SFX_SPORTS_SALOON_ENGINE"),
            (WorldSfx::EngineSupercar, "SFX_SUPERCAR_ENGINE"),
            (WorldSfx::EngineVan, "SFX_VAN_ENGINE"),
            (WorldSfx::EngineTruck, "SFX_TRUCK_ENGINE"),
            (WorldSfx::EngineModelCar, "SFX_MODEL_CAR_ENGINE"),
            (WorldSfx::CarAlarm(1), "SFX_CAR_ALARM_1"),
            (WorldSfx::CarAlarm(2), "SFX_CAR_ALARM_2"),
            (WorldSfx::PoliceSirenNormal, "SFX_POLICE_SIREN_NORMAL"),
            (WorldSfx::PoliceSirenFast, "SFX_POLICE_SIREN_FAST"),
            (WorldSfx::StandardHorn, "SFX_STANDARD_HORN"),
            (WorldSfx::WeedyHorn, "SFX_WEEDY_HORN"),
            (WorldSfx::MeatyHorn, "SFX_MEATY_HORN"),
            (WorldSfx::TruckHorn, "SFX_TRUCK_HORN"),
            (WorldSfx::TrainHorn, "SFX_TRAIN_HORN"),
            (WorldSfx::CarDamage, "SFX_CAR_DAMAGE_1"),
            (WorldSfx::SkiddingRoad, "SFX_SKIDDING_ROAD_1"),
            (WorldSfx::ReverseBeep, "SFX_REVERSE_BEEP_1"),
            (WorldSfx::CarDoorOpen, "SFX_CAR_DOOR_OPEN_1"),
            (WorldSfx::CarDoorClose, "SFX_CAR_DOOR_CLOSE_1"),
            (WorldSfx::TruckDoorOpen, "SFX_TRUCK_DOOR_OPEN_1"),
            (WorldSfx::TruckDoorClose, "SFX_TRUCK_DOOR_CLOSE_1"),
            (WorldSfx::AirBrakes, "SFX_AIR_BRAKES"),
            (WorldSfx::CarCrush, "SFX_CAR_CRUSH"),
            (WorldSfx::CollisionCarCarSoft, "SFX_COLLISION_CAR_CAR_SOFT"),
            (WorldSfx::CollisionCarCarMedium, "SFX_COLLISION_CAR_CAR_MED"),
            (WorldSfx::CollisionCarCarHard, "SFX_COLLISION_CAR_CAR_HARD"),
            (
                WorldSfx::CollisionCarPedBounce,
                "SFX_COLLISION_CAR_PED_BOUNCE",
            ),
            (
                WorldSfx::CollisionCarPedSquash,
                "SFX_COLLISION_CAR_PED_SQUASH",
            ),
            (WorldSfx::PhoneRing, "SFX_PHONE_RING"),
            (WorldSfx::SlidingDoor, "SFX_SLIDING_DOOR_OPEN_CLOSE_1"),
            (WorldSfx::Splash, "SFX_SPLASH"),
            (WorldSfx::IndustrialMachine, "SFX_INDUSTRIAL_MACH"),
            (WorldSfx::ConveyorBelt, "SFX_CONVEYOR_BELT"),
            (WorldSfx::Fan, "SFX_FAN"),
            (WorldSfx::ElectricHum, "SFX_ELECTRIC_HUM"),
            (WorldSfx::WaterStream, "SFX_WATER_STREAM"),
        ];
        for (sound, name) in expected {
            assert_eq!(
                sound.name(),
                *name,
                "{sound:?} does not have the name of the original game"
            );
            assert_eq!(
                sound_name(Bank::Downtown.name(), sound.entry()),
                Some(*name),
                "{sound:?} is not the record of {name}"
            );
        }
        // Every sound of the catalogue has a name in the table of the names.
        for sound in WorldSfx::ALL {
            assert_ne!(sound.name(), "SFX_UNKNOWN", "{sound:?} has no name");
        }
    }

    /// The WAV file of a sound has the header the original game expects.
    #[test]
    fn the_wav_file_of_a_sound_has_a_header() {
        let sample = Sample {
            pcm: vec![0, 256, -256],
            sample_rate: 22050,
        };
        let wav = wav_bytes(&sample);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[12..16], b"fmt ");
        assert_eq!(&wav[20..22], &1u16.to_le_bytes(), "PCM");
        assert_eq!(&wav[22..24], &1u16.to_le_bytes(), "mono");
        assert_eq!(&wav[24..28], &22050u32.to_le_bytes());
        assert_eq!(&wav[28..32], &44100u32.to_le_bytes(), "bytes per second");
        assert_eq!(&wav[32..34], &2u16.to_le_bytes(), "bytes per frame");
        assert_eq!(&wav[34..36], &16u16.to_le_bytes(), "bits per sample");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[40..44], &6u32.to_le_bytes());
        assert_eq!(wav.len(), 44 + 6);
        assert_eq!(&wav[44..46], &0i16.to_le_bytes());
        assert_eq!(&wav[46..48], &256i16.to_le_bytes());
        assert_eq!(&wav[48..50], &(-256i16).to_le_bytes());
    }

    /// The bank of the original game is read from the install.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn the_bank_of_the_original_game_is_read() {
        let root = crate::game::tests::game_root();
        let index = sound_bank_dir(&root).join(format!("{}.sdt", Bank::FrontEnd.name()));
        let bank = SoundBank::load(&index).expect("the bank of the front end is read");
        assert_eq!(bank.len(), 18, "the bank holds nine sounds in pairs");
        for sound in SfxId::ALL {
            let sample = bank
                .sample(sound.fstyle_entry())
                .unwrap_or_else(|e| panic!("the sound {} is broken: {e}", sound.original_name()));
            assert_eq!(sample.sample_rate, 22050);
            assert!(
                !sample.pcm.is_empty(),
                "{} has no samples",
                sound.original_name()
            );
        }
    }

    /// The sound of the bank is the sound that was extracted to a WAV file.
    ///
    /// The extracted files are not part of the original game, so the test
    /// only says something when they are there.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn the_sound_of_the_bank_is_the_extracted_sound() {
        let root = crate::game::tests::game_root();
        let player = SfxPlayer::new();
        for sound in SfxId::ALL {
            let extracted = sfx_dir(&root).join(sound.legacy_name());
            if !extracted.exists() {
                continue;
            }
            let path = player
                .wav_file(&root, *sound)
                .unwrap_or_else(|| panic!("{} is read from the bank", sound.original_name()));
            let from_bank = std::fs::read(&path).expect("the sound of the bank is read");
            let from_file = std::fs::read(&extracted).expect("the extracted sound is read");
            assert_eq!(
                from_bank,
                from_file,
                "{} is not the sound that was extracted",
                sound.original_name()
            );
        }
    }

    /// The banks of the cities are read from the install.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn the_banks_of_the_cities_are_read() {
        let root = crate::game::tests::game_root();
        for bank in Bank::CITIES {
            let index = sound_bank_dir(&root).join(format!("{}.sdt", bank.name()));
            let data = SoundBank::load(&index)
                .unwrap_or_else(|e| panic!("the bank {} is read: {e}", bank.name()));
            assert_eq!(data.len(), 320, "the bank {} holds 320 sounds", bank.name());
            // Every sound of the catalogue is in the bank and has samples.
            for sound in WorldSfx::ALL {
                let sample = data
                    .sample(sound.entry())
                    .unwrap_or_else(|e| panic!("the sound {} is broken: {e}", sound.name()));
                assert!(!sample.pcm.is_empty(), "{} has no samples", sound.name());
                assert!(
                    sample.sample_rate > 0,
                    "{} has no sample rate",
                    sound.name()
                );
            }
        }
    }

    /// A sound of a city is written to a WAV file of its own.
    ///
    /// The test needs the data of the game, so it is ignored by default.
    #[test]
    #[ignore = "needs the install of the original game"]
    fn a_sound_of_a_city_is_written_to_a_wav_file() {
        let root = crate::game::tests::game_root();
        let player = SfxPlayer::new();
        let path = player
            .world_wav_file(&root, Bank::Downtown, WorldSfx::PistolShot)
            .expect("the sound of the pistol is read from the bank");
        assert!(
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("wil_311_SFX_PISTOL_SHOT"),
            "the file of the sound is named after it: {}",
            path.display()
        );
        let wav = std::fs::read(&path).expect("the sound is read");
        assert_eq!(&wav[0..4], b"RIFF", "the file is a WAV file");
        assert!(wav.len() > 44, "the file has samples");
        // The sound is remembered, so the tests can see what was played.
        assert_eq!(
            player.played(),
            vec![PlayedSound::City {
                bank: Bank::Downtown,
                entry: WorldSfx::PistolShot.entry(),
            }]
        );
    }

    /// The sound of the steps follows the surface group.
    #[test]
    fn the_sound_of_the_steps_follows_the_surface() {
        // A tile in no list counts as group 1; concrete on 1 and 3.
        assert_eq!(
            footstep_sound(0, 1),
            Some(WorldSfx::FootstepConcrete(1)),
            "a tile in no group"
        );
        assert_eq!(footstep_sound(1, 4), Some(WorldSfx::FootstepConcrete(4)));
        assert_eq!(footstep_sound(3, 2), Some(WorldSfx::FootstepConcrete(2)));
        // Grass, dirt, gravel on 2 and 10.
        assert_eq!(footstep_sound(2, 1), Some(WorldSfx::FootstepGravelGrass(1)));
        assert_eq!(
            footstep_sound(10, 3),
            Some(WorldSfx::FootstepGravelGrass(3))
        );
        // Metal on 5, 6, 8, 9.
        assert_eq!(footstep_sound(5, 1), Some(WorldSfx::FootstepMetalSolid(1)));
        assert_eq!(footstep_sound(6, 1), Some(WorldSfx::FootstepMetalSolid(1)));
        assert_eq!(
            footstep_sound(8, 1),
            Some(WorldSfx::FootstepMetalSolid(1)),
            "metal"
        );
        assert_eq!(
            footstep_sound(9, 1),
            Some(WorldSfx::FootstepMetalSolid(1)),
            "metal walls"
        );
        // Wood on 7.
        assert_eq!(footstep_sound(7, 4), Some(WorldSfx::FootstepWood(4)));
        // The water has no sound of the steps; no other groups.
        assert_eq!(footstep_sound(4, 1), None, "water");
        assert_eq!(footstep_sound(11, 1), None);
        // The variant picks one of the four sounds of a step.
        assert_eq!(footstep_sound(1, 0), Some(WorldSfx::FootstepConcrete(1)));
        assert_eq!(footstep_sound(1, 5), Some(WorldSfx::FootstepConcrete(4)));
    }
}
