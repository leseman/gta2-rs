//! The sounds of the cars: the starter motor, the doors, the air brakes,
//! the tyres that slip, the trucks that corner and the noise of the cars of
//! the traffic.
//!
//! The rules are the ones of the engine of the original game (`sound_obj`,
//! reG2 `Source/sound_obj.cpp`): every sound has its own trigger, its own
//! loudness and its own place in the bank of the city.
//!
//! * the **starter motor** sounds while the engine of a car starts
//!   (`sound_obj::HandleCarEngineStartSound_418610`);
//! * the **doors** sound when a door of a car opens or closes
//!   (`sound_obj::HandleCarDoorSounds_4182E0`);
//! * the **air brakes** sound when a heavy truck or a bus stops
//!   (`sound_obj::HandleHeavyVehicleStopSound_417E30`);
//! * the **tyres** sound while they slip (`sound_obj::
//!   HandleCarTireScrubSound_418720`);
//! * a **truck** that corners screeches (`sound_obj::
//!   HandleTruckCorneringAudio_417FD0`);
//! * the **cars of the traffic** make a noise that follows their speed
//!   (`sound_obj::HandleAICarEngineSound_418190`).
//!
//! The rules of the damage of a car and of its alarm are here as well: the
//! engine of a damaged car rattles
//! (`sound_obj::HandleCarDamageSound_4174B0`) and the alarm of a car rings
//! while its lights flash (`sound_obj::HandleCarAlarmSound_417680`).
//!
//! The rules of the crashes of the cars are here as well: the sound of a
//! crash follows the strength of the crash
//! (`sound_obj::SelectCarCarCollisionSound_412D40`).

use super::engine::EngineStatus;
use super::models;
use super::physics::{angle_of, CarPhysics};

/// The smallest speed of a truck that makes the sound of its cornering
/// (`kMinCorneringSpeed`, reG2 `Source/sound_obj.cpp:77`).
///
/// The engine counts the speed in tiles per tick; the value is the raw
/// fixed point number 0x40, which is 0.0039 tiles.
const MIN_CORNERING_SPEED: f32 = 0.00390625;

/// The smallest angle between the direction of the velocity of a truck and
/// its heading (`kMinCorneringAngle`, reG2 `Source/sound_obj.cpp:75`).
///
/// The engine counts the angles in `Ang16`, where a full circle is 1440
/// units: 360 units are 90 degrees.
const MIN_CORNERING_ANGLE: f32 = 90.0;

/// The biggest angle between the direction of the velocity of a truck and
/// its heading (`kMaxCorneringAngle`, reG2 `Source/sound_obj.cpp:76`).
const MAX_CORNERING_ANGLE: f32 = 270.0;

/// The sound of the starter motor of a car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StarterSound {
    /// The sound of the bank of the city (1 or 2).
    pub entry: u8,
    /// The loudness of the sound.
    ///
    /// The engine plays the sound with the volume 70 (`sound_obj::
    /// HandleCarEngineStartSound_418610`), which its mixer clamps to 63.
    pub volume: u8,
}

/// The sound of the starter motor of a car, while its engine starts.
///
/// `sound_obj::HandleCarEngineStartSound_418610` (reG2
/// `Source/sound_obj.cpp:2955`): the motor of the car sounds while the
/// engine starts (`car_engine_status::starting_4`).  The model of the car
/// picks the sound: the odd models have the first motor, the even ones the
/// second.
pub fn starter_sound(model: u16, status: EngineStatus) -> Option<StarterSound> {
    if status != EngineStatus::Starting {
        return None;
    }
    Some(StarterSound {
        entry: if model.is_multiple_of(2) { 2 } else { 1 },
        volume: 70,
    })
}

/// The sound of a door of a car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoorSound {
    /// The sound of the bank of the city.
    pub entry: u8,
    /// The loudness of the sound.
    ///
    /// The engine plays the sound of a door with the volume 50
    /// (`sound_obj::HandleCarDoorSounds_4182E0`).
    pub volume: u8,
}

/// The sound of a door of a car that opens or closes.
///
/// `sound_obj::get_samp_idx_for_car_417D70` (reG2
/// `Source/sound_obj.cpp:2663`) picks the sound of the door:
///
/// * the trucks and the vans that have a door of their own have the sound 27
///   (the door opens) and the sound 28 (the door closes);
/// * the buses and the cars of the train have the sound 29 (the sound of the
///   air brakes);
/// * every other car has the sound 25 (the door opens) and the sound 26 (the
///   door closes);
/// * a door whose offset is a large one has the sound 31 (the sliding door),
///   for the opening and for the closing.
pub fn door_sound(model: u16, opening: bool, large_door_offset: bool) -> DoorSound {
    DoorSound {
        entry: door_entry(model, opening, large_door_offset),
        volume: 50,
    }
}

/// The sound of the bank of the city of a door of a car.
fn door_entry(model: u16, opening: bool, large_door_offset: bool) -> u8 {
    if large_door_offset {
        // The sliding door: one sound for the opening and for the closing.
        return 31;
    }
    match model {
        models::APC
        | models::BOXTRUCK
        | models::FIRETRUK
        | models::GTRUCK
        | models::SWATVAN
        | models::TANK
        | models::TOWTRUCK
        | models::TRUKCAB1
        | models::TRUKCAB2
        | models::KRSNABUS => {
            if opening {
                27
            } else {
                28
            }
        }
        models::BOXCAR | models::BUS | models::TRAIN | models::TRAINCAB | models::TRAINFB => 29,
        _ => {
            if opening {
                25
            } else {
                26
            }
        }
    }
}

/// The sound of the air brakes of a heavy vehicle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AirBrakeSound {
    /// The sound of the bank of the city (29).
    pub entry: u8,
    /// The loudness of the sound.
    ///
    /// The engine plays the sound of the air brakes with the volume 40
    /// (`sound_obj::HandleHeavyVehicleStopSound_417E30`).
    pub volume: u8,
}

/// The sound of the air brakes of a heavy truck or a bus that stops.
///
/// `sound_obj::HandleHeavyVehicleStopSound_417E30` (reG2
/// `Source/sound_obj.cpp:2703`): the brakes of a heavy vehicle hiss when
/// the vehicle comes to a full stop - the speed was more than zero in the
/// tick before and it is zero now.  The sound is the sound 29 of the bank
/// of the city.
pub fn air_brake_sound(model: u16, last_speed: f32, speed: f32) -> Option<AirBrakeSound> {
    if !(last_speed > 0.0 && speed == 0.0) {
        // The vehicle did not come to a full stop.
        return None;
    }
    if !is_heavy_truck_or_bus(model) {
        return None;
    }
    Some(AirBrakeSound {
        entry: 29,
        volume: 40,
    })
}

/// Whether a model is a heavy truck or a bus.
///
/// `sound_obj::IsHeavyTruckOrBus_417F40` (reG2
/// `Source/sound_obj.cpp:2745`).
pub fn is_heavy_truck_or_bus(model: u16) -> bool {
    matches!(
        model,
        models::APC
            | models::BOXTRUCK
            | models::BUS
            | models::FIRETRUK
            | models::GTRUCK
            | models::TOWTRUCK
            | models::TRUKCAB1
            | models::TRUKCAB2
            | models::KRSNABUS
    )
}

/// The sound of a truck that corners.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TruckCorneringSound {
    /// The loudness of the sound.
    ///
    /// The engine plays the sound of a truck that corners with the volume 25
    /// (`sound_obj::HandleTruckCorneringAudio_417FD0`).
    pub volume: u8,
}

/// The sound of a truck that corners.
///
/// `sound_obj::HandleTruckCorneringAudio_417FD0` (reG2
/// `Source/sound_obj.cpp:2765`): the trucks and the buses screech when they
/// slide - the angle between the direction of their velocity and their
/// heading is between 90 and 270 degrees and they drive faster than
/// `kMinCorneringSpeed`.
///
/// The sound is a loop: it plays while the truck slides (the sound 24 of
/// the bank of the city, the sound that the developer called
/// `SFX_REVERSE_BEEP_1`).
pub fn truck_cornering_sound(model: u16, physics: &CarPhysics) -> Option<TruckCorneringSound> {
    if !is_cornering_truck(model) {
        return None;
    }
    let speed = physics.speed();
    if speed <= MIN_CORNERING_SPEED {
        return None;
    }
    // `mLinvel1.GetAngle().SubtractNormalized(mTheta)`: the engine takes the
    // difference of the two angles without normalising it, so the difference
    // is between -360 and 360 degrees.
    let heading = physics.theta.rem_euclid(360.0);
    let slide = angle_of(physics.linvel) - heading;
    if !(slide > MIN_CORNERING_ANGLE && slide < MAX_CORNERING_ANGLE) {
        return None;
    }
    Some(TruckCorneringSound { volume: 25 })
}

/// Whether a model is a truck that screeches when it corners.
///
/// `sound_obj::HandleTruckCorneringAudio_417FD0` (reG2
/// `Source/sound_obj.cpp:2780`).
pub fn is_cornering_truck(model: u16) -> bool {
    matches!(
        model,
        models::BOXTRUCK
            | models::BUS
            | models::FIRETRUK
            | models::GTRUCK
            | models::TOWTRUCK
            | models::TRUKCAB1
            | models::TRUKCAB2
            | models::KRSNABUS
    )
}

/// The sound of the tyres of a car that slip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkidSound {
    /// The rate of the playback of the sound (Hz).
    pub rate: u32,
    /// The loudness of the sound.
    pub volume: u8,
}

/// The sound of the tyres of a car that slip.
///
/// `sound_obj::HandleCarTireScrubSound_418720` (reG2
/// `Source/sound_obj.cpp:3020`): the tyres of a car that slides make a
/// sound whose loudness follows the slip of the wheels.  A car whose drive
/// wheels are locked (the handbrake, or the wheels that spin without grip)
/// makes the sound of the locked wheels, and the loudness follows the speed
/// of the car.
///
/// The car must stand on a surface: a car in the water (the group 4) and a
/// car that stands on nothing (the group 0) make no sound.
pub fn skid_sound(physics: &CarPhysics) -> Option<SkidSound> {
    let spec = physics.block_spec;
    if spec == 0 || spec == 4 {
        // No surface, or the water.
        return None;
    }
    let (volume, amount) = if physics.drive_wheels_locked > 0 {
        // The drive wheels are locked: the loudness follows the speed.
        let max_speed = physics.model.max_speed;
        if max_speed > 0.0 {
            let amount = physics.speed() / max_speed;
            (((60.0 * amount).round() as u8).saturating_add(10), amount)
        } else {
            (10, 0.0)
        }
    } else {
        let mut volume = 0u8;
        let mut amount = 0.0f32;
        // The front wheels and the rear wheels slip on their own.
        for (skid, threshold) in [
            (physics.front_skid, physics.info.skid_threshold1),
            (physics.rear_skid, physics.info.skid_threshold2),
        ] {
            if skid > threshold {
                let scrub = if threshold > 0.0 {
                    ((skid - threshold) / threshold).min(1.0)
                } else {
                    1.0
                };
                let wheel_volume = (70.0 * scrub).round() as u8;
                if wheel_volume > volume {
                    volume = wheel_volume;
                }
                if scrub > amount {
                    amount = scrub;
                }
            }
        }
        (volume, amount)
    };
    if volume == 0 {
        // The tyres do not slip: no sound.
        return None;
    }
    // `sound_obj::Type_10_HandleCarSkidSound_418940`: the pitch of the sound
    // follows the slip and the surface the car stands on.
    let rate = skid_base_rate(spec) + (6000.0 * amount).round() as u32;
    Some(SkidSound { rate, volume })
}

/// The rate of the sound of the tyres on a surface (Hz).
///
/// `sound_obj::Type_10_HandleCarSkidSound_418940` (reG2
/// `Source/sound_obj.cpp:3095`): the metal sounds higher than the road, the
/// grass and the dirt lower.
fn skid_base_rate(spec: u8) -> u32 {
    match spec {
        // The metal.
        5 | 6 | 8 | 9 => 18000,
        // The grass and the dirt.
        2 => 13000,
        // The wood.
        7 => 17000,
        // The wall of grass and dirt.
        10 => 12600,
        // Every other surface.
        _ => 16000,
    }
}

/// The sound of the tracks of a tank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TankTracksSound {
    /// The loudness of the sound.
    ///
    /// The engine plays the sound of the tracks with the volume that follows
    /// the speed of the tank (`sound_obj::HandleTankMovementSound_414C50`).
    pub volume: u8,
}

/// The sound of the tracks of a tank that drives.
///
/// `sound_obj::HandleTankMovementSound_414C50` (reG2
/// `Source/sound_obj.cpp:1744`): the tracks of a tank sound while its
/// engine runs; the loudness of the sound follows the speed of the tank -
/// a tank that stands still is silent.
///
/// The sound is a loop: it plays while the tank drives (the sound 35 of the
/// bank of the city, `SFX_TANK_TRACKS`).
pub fn tank_tracks_sound(
    model: u16,
    engine_on: bool,
    physics: &CarPhysics,
) -> Option<TankTracksSound> {
    if model != models::TANK {
        // Only the tank has tracks that sound.
        return None;
    }
    if !engine_on {
        // `pCar->mEngineStatus == car_engine_status::on_3`: the tracks
        // sound only while the engine of the tank runs.
        return None;
    }
    let max_speed = physics.model.max_speed;
    if max_speed <= 0.0 {
        return None;
    }
    // The speed of the tank is at most its top speed.
    let speed = physics.speed().min(max_speed);
    let volume = ((speed / max_speed) * 90.0).round() as u8;
    if volume == 0 {
        // `sound_obj::VolCalc`: a sound without loudness is not played.
        return None;
    }
    Some(TankTracksSound { volume })
}

/// The sound of a crash of a car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CrashSound {
    /// The sound of the bank of the city.
    ///
    /// The sound of a crash is one of the three sounds of the collisions of
    /// the cars: 37 (soft), 38 (medium) and 39 (hard).
    pub entry: u8,
    /// The loudness of the sound.
    ///
    /// The engine counts the loudness of the crashes from 0 to 127
    /// (`sound_obj::GetCollisionVolume_413A10`); the mixer of the engine
    /// plays it as it is.
    pub volume: u8,
}

/// The sound of the crash of two cars.
///
/// `sound_obj::GetCollisionVolume_413A10` (reG2
/// `Source/sound_obj.cpp:1340`) and `sound_obj::
/// SelectCarCarCollisionSound_412D40` (reG2 `Source/sound_obj.cpp:672`):
/// the loudness of the sound follows the strength of the crash, and the
/// strength of the crash picks the sound:
///
/// * a crash that is weaker than 0.01 makes no sound at all;
/// * a loudness under 15 makes no sound at all;
/// * a loudness under 40 is the soft sound (37);
/// * a loudness under 90 is the medium sound (38);
/// * every other crash is the hard sound (39).
///
/// The strength of the crash is the impulse of the crash
/// (`CarPhysics::ApplyImpactForcesAndDamage_55FA60`), the same number that
/// is the damage of the crash.
pub fn car_crash_sound(strength: f32) -> Option<CrashSound> {
    crash_sound(strength, 2.0, true)
}

/// The sound of the crash of a car into a wall.
///
/// `sound_obj::SelectCarWallCollisionSound_413090` (reG2
/// `Source/sound_obj.cpp:869`): the wall uses the same three sounds as the
/// crash of two cars, but the loudness of the crash of a wall grows slower:
/// the strength of the crash is counted against 3 instead of 2, and a
/// crash that is softer than the soft sound still makes a sound.
pub fn wall_crash_sound(strength: f32) -> Option<CrashSound> {
    crash_sound(strength, 3.0, false)
}

/// The sound of a crash, with the loudness that the engine counts.
fn crash_sound(strength: f32, max_strength: f32, car_car: bool) -> Option<CrashSound> {
    // `sound_obj::GetCollisionVolume_413A10`: a crash that is too weak
    // makes no sound at all.
    if strength < 0.01 {
        return None;
    }
    // The strength of the crash is at most the strength that fills the
    // loudness of the sound.
    let strength = strength.min(max_strength);
    let volume = ((strength / max_strength) * 127.0).round() as u8;
    // `sound_obj::SelectCarCarCollisionSound_412D40`: the crash of two cars
    // that is too weak makes no sound at all.
    if car_car && volume < 15 {
        return None;
    }
    let entry = if volume < 40 {
        // The soft crash.
        37
    } else if volume < 90 {
        // The medium crash.
        38
    } else {
        // The hard crash.
        39
    };
    Some(CrashSound { entry, volume })
}

/// The sound of a car that catches fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarFireSound {
    /// The loudness of the sound.
    ///
    /// The engine plays the sound of a burning car with the volume 50 for
    /// the small flame and with the volume 85 for the big fire
    /// (`sound_obj::HandleExplosionSound`).
    pub volume: u8,
}

/// The sound of a car that catches fire.
///
/// The fire of a car is an explosion of the world (`Car::
/// SpawnDamageFireEffect_43B870`), and the explosion makes the sound of a
/// burning car (`SFX_CAR_BURNING`).
///
/// The level of the fire is the level of the flame: 1 = the small flame, 2 =
/// the big fire, 3 = the fire of the wreck (`Car::SpawnFire_43BBC0`).
///
/// The sound is not an event but a state: the fire of the engine lives as
/// long as the car (`explosion_timer::forever_9999`), so the engine queues
/// the sound again and again, and the sound (a one-shot) starts over when it
/// is over.  The rebuild plays it as a loop while the car burns.
pub fn car_fire_sound(fire: u8) -> CarFireSound {
    CarFireSound {
        // `explosion_type::car_fire_4` and `car_fire_level1_12` have the
        // volume 50, `car_fire_level2_13` and `car_fire_level3_14` the
        // volume 85.
        volume: match fire {
            2 => 85,
            _ => 50,
        },
    }
}

/// The sound of a car that takes damage.
///
/// The engine of a car that is damaged rattles
/// (`sound_obj::HandleCarDamageSound_4174B0`, reG2
/// `Source/sound_obj.cpp:2350`): the sound is the 21 of the bank
/// (`SFX_CAR_DAMAGE_1`) and it is a loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarDamageSound {
    /// The sound of the bank of the city (21).
    pub entry: u8,
    /// The rate of the playback of the sound (Hz).
    pub rate: u32,
    /// The loudness of the sound.
    pub volume: u8,
}

/// The sound of a car that takes damage.
///
/// `sound_obj::HandleCarDamageSound_4174B0` (reG2
/// `Source/sound_obj.cpp:2350`): the sound of the damage of a car plays
/// while the engine of the car runs and the car takes more damage than the
/// 16000 - the damage at which the car catches fire:
///
/// ```cpp
/// if (pCar->IsEngineOn() && pCar->mDamage > 16000)
/// {
///     ...
///     u8 vol = 60 * (pCar->mDamage - 16000) / 16000;
/// ```
///
/// The loudness of the engine counts in whole numbers, so the sound is
/// silent until the car takes 267 damage more than the fire damage.
///
/// The pitch of the sound follows the speed of the car (and the accelerator
/// while the car stands still), like the pitch of the engine
/// (`sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`, reG2
/// `Source/sound_obj.cpp:2186`).
pub fn car_damage_sound(
    physics: &CarPhysics,
    status: EngineStatus,
    damage: u32,
) -> Option<CarDamageSound> {
    if !status.is_on() {
        // The engine of the car does not run: the sound is silent.
        return None;
    }
    if damage <= crate::cars::damage::FIRE_DAMAGE {
        // The car is not damaged enough (`pCar->mDamage > 16000`).
        return None;
    }
    // `u8 vol = 60 * (mDamage - 16000) / 16000`: the engine counts in whole
    // numbers.
    let volume =
        (60 * (damage - crate::cars::damage::FIRE_DAMAGE)) / crate::cars::damage::FIRE_DAMAGE;
    let volume = volume.min(255) as u8;
    if volume == 0 {
        // The car is too little damaged: the sound is silent.
        return None;
    }
    Some(CarDamageSound {
        entry: 21,
        rate: damage_rate(physics),
        volume,
    })
}

/// The rate of the playback of the sound of the damage of a car (Hz).
///
/// `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260` (reG2
/// `Source/sound_obj.cpp:2186`): the pitch of the sound of the damage of a
/// car follows the speed of the car, and the accelerator while the car
/// stands still:
///
/// ```cpp
/// pSound->mRate = Fix16::Round_To_Int(Fix16(33075) * (speed / max_speed)) + 11025;
/// ```
fn damage_rate(physics: &CarPhysics) -> u32 {
    let max_speed = physics.model.max_speed;
    let speed = physics.speed();
    if max_speed <= 0.0 {
        // A car without a top speed keeps the rate of the engine
        // (`pSound->mRate = 8000`).
        return 8000;
    }
    let ratio = if speed == 0.0 {
        // The car stands still: the pitch follows the accelerator.  The
        // engine counts the accelerator against 5 (`kFpFive`).
        let gas = physics.gas_pedal.min(5.0);
        gas / 5.0
    } else {
        // The car drives: the pitch follows the speed.
        speed.min(max_speed) / max_speed
    };
    11025 + (33075.0 * ratio).round() as u32
}

/// The sound of the alarm of a car.
///
/// The engine gives every car of the world one of two alarm tones, and the
/// model of the car shifts the pitch of the tone
/// (`sound_obj::Type_3_InitCarAlarmSound_4174C0`, reG2
/// `Source/sound_obj.cpp:2310`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CarAlarmSound {
    /// The sound of the bank of the city (12 or 13).
    ///
    /// The sound 12 is `SFX_CAR_ALARM_1` and the sound 13 is
    /// `SFX_CAR_ALARM_2`.
    pub entry: u8,
    /// The loudness of the sound.
    ///
    /// The engine plays the sound of the alarm with the volume 50
    /// (`sound_obj::HandleCarAlarmSound_417680`).
    pub volume: u8,
    /// The multiplier of the rate of the sample.
    ///
    /// The engine doubles the rate of the sample for the models 0 and 1
    /// (the number of the model and 3) and keeps it for the models 2 and 3.
    pub rate_multiplier: u32,
    /// The shift of the rate of the sample (Hz).
    ///
    /// The engine shifts the rate of the sample with the number of the
    /// model of the car.
    pub rate_offset: i32,
}

impl CarAlarmSound {
    /// The rate of the playback of the sound (Hz).
    ///
    /// The engine plays the sound of the alarm at the rate of the sample
    /// of the bank, shifted by the number of the model of the car.
    pub fn rate(&self, sample_rate: u32) -> u32 {
        let rate = sample_rate as i64 * self.rate_multiplier as i64 + self.rate_offset as i64;
        rate.clamp(1, u32::MAX as i64) as u32
    }
}

/// The sound of the alarm of a car.
///
/// `sound_obj::HandleCarAlarmSound_417680` (reG2
/// `Source/sound_obj.cpp:2280`): the alarm of a car rings while the lights
/// of the car flash.  The engine plays the sound with the volume 50.
pub fn car_alarm_sound(model: u16, ringing: bool) -> Option<CarAlarmSound> {
    if !ringing {
        return None;
    }
    // `sound_obj::Type_3_InitCarAlarmSound_4174C0`: the model of the car
    // picks one of the two alarm tones and shifts its pitch.
    let (entry, rate_multiplier, rate_offset) = match model & 3 {
        0 => (12, 2, -50 * model as i32),
        1 => (13, 2, -58 * model as i32),
        2 => (12, 1, 29 * model as i32),
        _ => (13, 1, 30 * model as i32),
    };
    Some(CarAlarmSound {
        entry,
        volume: 50,
        rate_multiplier,
        rate_offset,
    })
}

/// The noise that a car of the traffic makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AiCarSound {
    /// The loudness of the sound.
    ///
    /// The engine plays the noise of the cars of the traffic with the volume
    /// that follows their speed (`sound_obj::HandleAICarEngineSound_418190`).
    pub volume: u8,
}
/// The noise that a car of the traffic makes.
///
/// `sound_obj::HandleAICarEngineSound_418190` (reG2
/// `Source/sound_obj.cpp:2818`): the cars that drive by themselves make a
/// noise whose loudness follows their speed - a car that stands still makes
/// no sound at all.
///
/// The sound is a loop: it plays while the car drives (the sound 0 of the
/// bank of the city, `SFX_NEAR_CAR_NOISE_1`).
pub fn ai_car_sound(speed: f32, max_speed: f32) -> Option<AiCarSound> {
    if max_speed <= 0.0 || speed <= 0.0 {
        return None;
    }
    let volume = ((speed / max_speed) * 11.0).round() as u8;
    if volume == 0 {
        return None;
    }
    Some(AiCarSound { volume })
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

    /// The starter motor sounds while the engine of the car starts
    /// (`sound_obj::HandleCarEngineStartSound_418610`).
    #[test]
    fn the_starter_motor_sounds_while_the_engine_starts() {
        assert!(starter_sound(models::COPCAR, EngineStatus::Off).is_none());
        let sound = starter_sound(models::COPCAR, EngineStatus::Starting)
            .expect("the starter motor sounds while the engine starts");
        assert_eq!(sound.entry, 2, "the even models have the second motor");
        assert_eq!(sound.volume, 70);
        // The odd models have the first motor.
        let sound = starter_sound(models::DART, EngineStatus::Starting).expect("the motor");
        assert_eq!(sound.entry, 1);
        // The engine that runs makes no sound of the starter.
        assert!(starter_sound(models::COPCAR, EngineStatus::On).is_none());
    }

    /// The sound of a door follows the model of the car
    /// (`sound_obj::get_samp_idx_for_car_417D70`).
    #[test]
    fn the_sound_of_a_door_follows_the_model_of_the_car() {
        // An ordinary car.
        assert_eq!(door_sound(models::COPCAR, true, false).entry, 25);
        assert_eq!(door_sound(models::COPCAR, false, false).entry, 26);
        // A truck.
        assert_eq!(door_sound(models::TRUKCAB1, true, false).entry, 27);
        assert_eq!(door_sound(models::TRUKCAB1, false, false).entry, 28);
        // A bus: the sound of the air brakes.
        assert_eq!(door_sound(models::BUS, true, false).entry, 29);
        assert_eq!(door_sound(models::BUS, false, false).entry, 29);
        // A door with a large offset: the sliding door.
        assert_eq!(door_sound(models::COPCAR, true, true).entry, 31);
        assert_eq!(door_sound(models::COPCAR, false, true).entry, 31);
        // The loudness of a door.
        assert_eq!(door_sound(models::COPCAR, true, false).volume, 50);
    }

    /// The air brakes sound when a heavy vehicle stops
    /// (`sound_obj::HandleHeavyVehicleStopSound_417E30`).
    #[test]
    fn the_air_brakes_sound_when_a_heavy_vehicle_stops() {
        // A truck that stops: the brakes hiss.
        let sound = air_brake_sound(models::TRUKCAB1, 0.1, 0.0).expect("the air brakes");
        assert_eq!(sound.entry, 29);
        assert_eq!(sound.volume, 40);
        // A truck that keeps driving: no sound.
        assert!(air_brake_sound(models::TRUKCAB1, 0.1, 0.05).is_none());
        // A truck that stands still: no sound.
        assert!(air_brake_sound(models::TRUKCAB1, 0.0, 0.0).is_none());
        // An ordinary car: no sound.
        assert!(air_brake_sound(models::COPCAR, 0.1, 0.0).is_none());
    }

    /// The tyres of a car that slides make a sound
    /// (`sound_obj::HandleCarTireScrubSound_418720`).
    #[test]
    fn the_tyres_of_a_car_that_slides_make_a_sound() {
        let mut physics = physics();
        physics.block_spec = 1;
        // The car drives straight: the tyres do not slip.
        assert!(skid_sound(&physics).is_none());
        // The front wheels slip: the sound follows the slip.
        physics.info.skid_threshold1 = 0.1;
        physics.front_skid = 0.2;
        let sound = skid_sound(&physics).expect("the tyres slip");
        assert_eq!(sound.volume, 70, "the slip of the wheels is the loudness");
        assert_eq!(sound.rate, 16000 + 6000, "the pitch follows the slip");
        // A car in the water makes no sound.
        physics.block_spec = 4;
        assert!(skid_sound(&physics).is_none());
    }

    /// The locked drive wheels make the sound of the tyres, and its loudness
    /// follows the speed of the car (`sound_obj::
    /// HandleCarTireScrubSound_418720`).
    #[test]
    fn the_locked_wheels_make_the_sound_of_the_tyres() {
        let mut physics = physics();
        physics.block_spec = 1;
        physics.drive_wheels_locked = 2;
        physics.linvel = (0.0, 0.2);
        let sound = skid_sound(&physics).expect("the wheels are locked");
        // The car drives at half of its top speed: 30 + 10.
        assert_eq!(sound.volume, 40);
    }

    /// The sound of the tyres follows the surface the car stands on
    /// (`sound_obj::Type_10_HandleCarSkidSound_418940`).
    #[test]
    fn the_sound_of_the_tyres_follows_the_surface() {
        let mut physics = physics();
        physics.drive_wheels_locked = 2;
        physics.linvel = (0.0, 0.2);
        // The road.
        physics.block_spec = 1;
        assert_eq!(skid_sound(&physics).expect("the sound").rate, 16000 + 3000);
        // The metal.
        physics.block_spec = 8;
        assert_eq!(skid_sound(&physics).expect("the sound").rate, 18000 + 3000);
        // The grass and the dirt.
        physics.block_spec = 2;
        assert_eq!(skid_sound(&physics).expect("the sound").rate, 13000 + 3000);
    }

    /// A truck that slides screeches (`sound_obj::
    /// HandleTruckCorneringAudio_417FD0`).
    #[test]
    fn a_truck_that_slides_screeches() {
        let mut physics = physics();
        // The truck drives to the south: no slide.
        physics.linvel = (0.0, 0.1);
        assert!(truck_cornering_sound(models::TRUKCAB1, &physics).is_none());
        // The truck slides to its left: the sound.  The angle of the
        // velocity is 135 degrees (the north west), the heading of the
        // truck is 0 (the south).
        physics.linvel = (0.0707, -0.0707);
        let sound = truck_cornering_sound(models::TRUKCAB1, &physics).expect("the truck screeches");
        assert_eq!(sound.volume, 25);
        // An ordinary car makes no such sound.
        assert!(truck_cornering_sound(models::COPCAR, &physics).is_none());
        // A truck that stands still makes no such sound.
        physics.linvel = (0.0, 0.0);
        assert!(truck_cornering_sound(models::TRUKCAB1, &physics).is_none());
    }

    /// The noise of the cars of the traffic follows their speed
    /// (`sound_obj::HandleAICarEngineSound_418190`).
    #[test]
    fn the_noise_of_the_cars_of_the_traffic_follows_their_speed() {
        // A car that stands still makes no noise.
        assert!(ai_car_sound(0.0, 0.4).is_none());
        // A car that drives at half of its top speed: 5 of 11.
        let sound = ai_car_sound(0.2, 0.4).expect("the car makes a noise");
        assert_eq!(sound.volume, 6);
        // A car at its top speed: 11.
        let sound = ai_car_sound(0.4, 0.4).expect("the car makes a noise");
        assert_eq!(sound.volume, 11);
        // A car without a top speed makes no noise.
        assert!(ai_car_sound(0.2, 0.0).is_none());
    }

    /// The tracks of a tank sound while it drives
    /// (`sound_obj::HandleTankMovementSound_414C50`).
    #[test]
    fn the_tracks_of_a_tank_sound_while_it_drives() {
        let mut physics = physics();
        physics.model.max_speed = 0.4;
        // Only the tank has tracks that sound.
        assert!(
            tank_tracks_sound(models::COPCAR, true, &physics).is_none(),
            "an ordinary car has no tracks that sound"
        );
        // The tracks of a tank that stands still are silent.
        assert!(
            tank_tracks_sound(models::TANK, true, &physics).is_none(),
            "the tank stands still: its tracks are silent"
        );
        // The tracks of a tank whose engine does not run are silent.
        physics.linvel = (0.0, 0.2);
        assert!(
            tank_tracks_sound(models::TANK, false, &physics).is_none(),
            "the engine of the tank does not run: its tracks are silent"
        );
        // The tank drives at half of its top speed: 45 of 90.
        let sound = tank_tracks_sound(models::TANK, true, &physics).expect("the tracks sound");
        assert_eq!(sound.volume, 45);
        // The tank drives at its top speed: 90.
        physics.linvel = (0.0, 0.4);
        let sound = tank_tracks_sound(models::TANK, true, &physics).expect("the tracks sound");
        assert_eq!(sound.volume, 90);
    }

    /// The sound of a crash follows the strength of the crash
    /// (`sound_obj::SelectCarCarCollisionSound_412D40`).
    #[test]
    fn the_sound_of_a_crash_follows_the_strength_of_the_crash() {
        // A crash that is too weak makes no sound at all.
        assert!(car_crash_sound(0.005).is_none());
        // A soft crash: the loudness is under 40.
        let sound = car_crash_sound(0.5).expect("the crash makes a sound");
        assert_eq!(sound.entry, 37, "the soft crash");
        assert_eq!(sound.volume, 32);
        // A medium crash: the loudness is under 90.
        let sound = car_crash_sound(1.0).expect("the crash makes a sound");
        assert_eq!(sound.entry, 38, "the medium crash");
        assert_eq!(sound.volume, 64);
        // A hard crash.
        let sound = car_crash_sound(2.0).expect("the crash makes a sound");
        assert_eq!(sound.entry, 39, "the hard crash");
        assert_eq!(sound.volume, 127);
        // A crash that is harder than the loudest one is as loud as it.
        let sound = car_crash_sound(4.0).expect("the crash makes a sound");
        assert_eq!(sound.entry, 39);
        assert_eq!(sound.volume, 127);
    }

    /// The crash of a car into a wall grows slower than the crash of two
    /// cars (`sound_obj::SelectCarWallCollisionSound_413090`).
    #[test]
    fn the_crash_of_a_car_into_a_wall_is_softer() {
        // The same strength is a softer crash against a wall: the wall
        // counts the strength against 3 instead of 2.
        let sound = wall_crash_sound(1.0).expect("the crash makes a sound");
        assert_eq!(sound.entry, 38, "the medium crash");
        assert_eq!(sound.volume, 42);
        // A weak crash against a wall still makes a sound.
        let sound = wall_crash_sound(0.1).expect("the crash makes a sound");
        assert_eq!(sound.entry, 37, "the soft crash");
        // A crash that is too weak makes no sound at all.
        assert!(wall_crash_sound(0.005).is_none());
    }

    /// The sound of a car that catches fire (`sound_obj::
    /// HandleExplosionSound`).
    #[test]
    fn the_sound_of_a_burning_car_follows_the_fire() {
        // The small flame.
        assert_eq!(car_fire_sound(1).volume, 50);
        // The big fire.
        assert_eq!(car_fire_sound(2).volume, 85);
        // The fire of the wreck.
        assert_eq!(car_fire_sound(3).volume, 50);
    }

    /// The sound of the damage of a car follows the damage of the car
    /// (`sound_obj::HandleCarDamageSound_4174B0`).
    #[test]
    fn the_sound_of_the_damage_follows_the_damage_of_the_car() {
        let physics = physics();
        // A car that is not damaged makes no sound.
        assert!(
            car_damage_sound(&physics, EngineStatus::On, 0).is_none(),
            "the car is whole"
        );
        // A car that is damaged but whose engine does not run makes no
        // sound.
        assert!(
            car_damage_sound(&physics, EngineStatus::Off, 20000).is_none(),
            "the engine does not run"
        );
        // A car that takes damage makes the sound of the damage.
        let sound =
            car_damage_sound(&physics, EngineStatus::On, 20000).expect("the sound of the damage");
        assert_eq!(sound.entry, 21, "the sound of the damage of a car");
        // `60 * (20000 - 16000) / 16000` = 15.
        assert_eq!(sound.volume, 15, "the loudness follows the damage");
        // The car is destroyed: the loudness is the biggest one.
        let sound =
            car_damage_sound(&physics, EngineStatus::On, 32000).expect("the sound of the damage");
        assert_eq!(sound.volume, 60, "the loudness follows the damage");
        // The engine counts in whole numbers: a car that takes a little
        // damage makes no sound.
        assert!(
            car_damage_sound(&physics, EngineStatus::On, 16100).is_none(),
            "the car is too little damaged"
        );
    }

    /// The pitch of the sound of the damage follows the speed of the car
    /// (`sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`).
    #[test]
    fn the_pitch_of_the_damage_follows_the_speed() {
        let mut standing = physics();
        // The car stands still: the pitch follows the accelerator.
        assert_eq!(damage_rate(&standing), 11025);
        standing.gas_pedal = 5.0;
        assert_eq!(damage_rate(&standing), 11025 + 33075);
        // The car drives at half of its top speed.
        let mut moving = physics();
        moving.linvel = (0.0, 0.2);
        assert_eq!(damage_rate(&moving), 11025 + 16538);
    }

    /// The alarm of a car has one of two tones, and the model of the car
    /// shifts its pitch (`sound_obj::Type_3_InitCarAlarmSound_4174C0`).
    #[test]
    fn the_alarm_of_a_car_follows_the_model_of_the_car() {
        // A car whose alarm does not ring makes no sound.
        assert!(car_alarm_sound(models::COPCAR, false).is_none());
        // The model 12 (12 and 3 = 0): the second tone, at twice the rate.
        let sound = car_alarm_sound(12, true).expect("the alarm");
        assert_eq!(sound.entry, 12, "the first tone of the alarm");
        assert_eq!(sound.rate_multiplier, 2);
        assert_eq!(sound.rate_offset, -600);
        // The model 13 (13 and 3 = 1): the other tone, at twice the rate.
        let sound = car_alarm_sound(13, true).expect("the alarm");
        assert_eq!(sound.entry, 13, "the second tone of the alarm");
        assert_eq!(sound.rate_multiplier, 2);
        assert_eq!(sound.rate_offset, -754);
        // The model 14 (14 and 3 = 2): the first tone, at its own rate.
        let sound = car_alarm_sound(14, true).expect("the alarm");
        assert_eq!(sound.entry, 12);
        assert_eq!(sound.rate_multiplier, 1);
        assert_eq!(sound.rate_offset, 406);
        // The model 15 (15 and 3 = 3): the second tone, at its own rate.
        let sound = car_alarm_sound(15, true).expect("the alarm");
        assert_eq!(sound.entry, 13);
        assert_eq!(sound.rate_multiplier, 1);
        assert_eq!(sound.rate_offset, 450);
        // The loudness of the alarm.
        assert_eq!(sound.volume, 50);
        // The rate of the sound: the rate of the sample, shifted.
        assert_eq!(
            car_alarm_sound(15, true).expect("the alarm").rate(22050),
            22500
        );
    }
}
