//! The sounds of the cars: the starter motor, the doors, the air brakes,
//! the tyres that slip, the trucks that corner and the noise of the cars of
//! the traffic.
//!
//! The rules are the ones of the engine of the original game (`sound_obj`,
//! reG2 `Source/sound_obj.cpp`).

use super::common::*;
use crate::cars::car_sounds;
use crate::renderer::traffic::arrows::ROAD_LEFT;
use crate::renderer::PlayerInput;
/// The length of a logic tick (`Game::GetFrameDurationMs_4B8BB0`).
const TICK: f32 = 1.0 / 30.0;

/// The starter motor of the engine of the car sounds while the engine
/// starts.
///
/// `sound_obj::HandleCarEngineStartSound_418610` (reG2
/// `Source/sound_obj.cpp:2955`): the motor of the car sounds while its
/// engine starts (`car_engine_status::starting_4`).
#[test]
fn the_starter_motor_sounds_while_the_engine_starts() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The engine of the car is off: no sound of the starter.
    renderer.update_world(&map, TICK);
    assert!(
        renderer.take_starter_sounds().is_empty(),
        "the engine is off: the motor does not sound"
    );

    // The driver presses the accelerator: the engine starts.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    renderer.update_world(&map, TICK);
    let sounds = renderer.take_starter_sounds();
    assert_eq!(sounds.len(), 1, "the motor of the car sounds");
    // The car of the test is the DART (13), an odd model: it has the first
    // motor of the bank.
    assert_eq!(sounds[0].entry, 1);

    // The engine runs now: the motor does not sound any more.
    renderer.update_world(&map, TICK);
    assert!(
        renderer.take_starter_sounds().is_empty(),
        "the engine runs: the motor does not sound"
    );
}

/// The air brakes of a heavy truck hiss when the truck stops.
///
/// `sound_obj::HandleHeavyVehicleStopSound_417E30` (reG2
/// `Source/sound_obj.cpp:2703`): the brakes of a heavy vehicle hiss when
/// the vehicle comes to a full stop.
#[test]
fn the_air_brakes_sound_when_a_truck_stops() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_car(63);
    // The truck drives.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, TICK);
    }
    assert!(
        renderer.take_air_brake_sounds().is_empty(),
        "the truck drives: the brakes do not hiss"
    );

    // The truck is stopped (a crash stops it).
    let physics = renderer.parked_cars[0]
        .physics
        .as_mut()
        .expect("the physics of the truck");
    physics.linvel = (0.0, 0.0);
    renderer.set_car_input(crate::cars::CarInput::none());
    renderer.update_world(&map, TICK);
    let sounds = renderer.take_air_brake_sounds();
    assert_eq!(sounds.len(), 1, "the brakes of the truck hiss");
    assert_eq!(sounds[0].entry, 29, "the sound of the air brakes");
}

/// The tyres of the car of the player make a sound while they slip.
///
/// `sound_obj::HandleCarTireScrubSound_418720` (reG2
/// `Source/sound_obj.cpp:3020`): the tyres of a car that slides make a
/// sound whose loudness follows the slip of the wheels.
#[test]
fn the_tyres_of_the_car_make_a_sound_while_they_slip() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The car drives straight: the tyres do not slip.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..40 {
        renderer.update_world(&map, TICK);
    }
    assert!(
        renderer.skid_sound().is_none(),
        "the car drives straight: the tyres do not slip"
    );

    // The driver pulls the handbrake: the drive wheels lock and the car
    // slides (`CarPhysics::ApplyDriveForce_5615D0`).
    renderer.set_car_input(crate::cars::CarInput {
        hand_brake: true,
        ..Default::default()
    });
    for _ in 0..10 {
        renderer.update_world(&map, TICK);
    }
    let sound = renderer
        .skid_sound()
        .expect("the tyres of the car that slides make a sound");
    assert!(sound.volume > 0, "the sound of the tyres has a loudness");
    assert!(sound.rate > 0, "the sound of the tyres has a pitch");
}

/// A truck that slides screeches.
///
/// `sound_obj::HandleTruckCorneringAudio_417FD0` (reG2
/// `Source/sound_obj.cpp:2765`): the trucks and the buses screech when they
/// slide.
#[test]
fn a_truck_that_slides_screeches() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_car(63);
    // The first tick gives the truck its physics.
    renderer.update_world(&map, TICK);
    assert!(
        renderer.truck_cornering_sound().is_none(),
        "the truck drives straight: it does not screech"
    );

    // The truck slides to its left: its velocity points to the north west
    // while its heading is the south.
    let physics = renderer.parked_cars[0]
        .physics
        .as_mut()
        .expect("the physics of the truck");
    physics.linvel = (0.0707, -0.0707);
    renderer.update_world(&map, TICK);
    let sound = renderer
        .truck_cornering_sound()
        .expect("the truck that slides screeches");
    assert_eq!(sound.volume, 25);

    // The truck drives straight again: the sound stops.
    let physics = renderer.parked_cars[0]
        .physics
        .as_mut()
        .expect("the physics of the truck");
    physics.linvel = (0.0, 0.1);
    renderer.update_world(&map, TICK);
    assert!(
        renderer.truck_cornering_sound().is_none(),
        "the truck drives straight: it does not screech"
    );
}

/// The door of a car makes a sound when it opens.
///
/// `sound_obj::HandleCarDoorSounds_4182E0` (reG2
/// `Source/sound_obj.cpp:2872`): the engine plays the sound of a door when
/// the door starts to open and when it starts to close.
#[test]
fn the_door_of_the_car_makes_a_sound_when_it_opens() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car with two doors: 16 pixels to the left and to the right of the
    // middle of the car and 3 pixels behind it (the model 0 of `wil.sty`).
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player gets into the car: the door of the ped opens in the fifth
    // tick of the animation of getting in (`Char::UpdateAnimState_546360`).
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    for _ in 0..5 {
        renderer.service_player_car_transition(&map);
    }
    assert!(
        renderer.take_door_sounds().is_empty(),
        "the door waits for the ped"
    );

    // The door waits four ticks and then starts to open: the sound comes
    // then (`Car_Door::IsStartingToOpen`).
    for _ in 0..4 {
        renderer.service_all_car_doors();
    }
    let sounds = renderer.take_door_sounds();
    assert_eq!(sounds.len(), 1, "the door of the car makes a sound");
    assert_eq!(
        sounds[0].entry, 25,
        "the sound of the door of an ordinary car"
    );
    // The loudness of the sound falls off with the distance to the player
    // (`sound_obj::CalcVolume_41A3F0`), so the door that is a few tiles
    // away is quieter than the door of the engine (the volume 50).
    assert!(sounds[0].volume > 0, "the door makes a sound");
    assert!(
        sounds[0].volume < 50,
        "the door is not next to the player: it is quieter"
    );

    // The sound comes only once: the door is open now.
    renderer.service_all_car_doors();
    assert!(
        renderer.take_door_sounds().is_empty(),
        "the door is open: it does not make a sound any more"
    );
}

/// The cars of the traffic make a noise whose loudness follows their speed.
///
/// `sound_obj::HandleAICarEngineSound_418190` (reG2
/// `Source/sound_obj.cpp:2818`): the cars that drive by themselves make a
/// noise whose loudness follows their speed.
#[test]
fn the_cars_of_the_traffic_make_a_noise() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car of the traffic that drives near the player.
    renderer
        .parked_cars
        .push(traffic_car(102.0, 120.5, 0.25, 0.5, ROAD_LEFT));
    // The engine of the car needs a few ticks before it moves (the gas
    // pedal of the physics grows step by step).
    for _ in 0..20 {
        renderer.update_world(&map, TICK);
    }
    let sounds = renderer.ai_car_sounds();
    assert_eq!(sounds.len(), 1, "the car of the traffic makes a noise");
    assert_eq!(sounds[0].0, 0, "the noise belongs to the car");
    assert!(
        sounds[0].1.volume > 0,
        "the noise of a car that drives has a loudness"
    );

    // A car that stands far away is not heard.
    renderer.parked_cars[0].x = 200.0;
    renderer.update_world(&map, TICK);
    assert!(
        renderer.ai_car_sounds().is_empty(),
        "the car is far away: it is not heard"
    );
}

/// The loudness of a sound falls off with the distance to the player.
///
/// `sound_obj::CalcVolume_41A3F0` (reG2 `Source/sound_obj.cpp:4001`): the
/// loudness of a sound of the world falls off with the square of the
/// distance to the player, and the sound is gone at the distance that is
/// heard.
#[test]
fn the_loudness_of_a_sound_falls_off_with_the_distance() {
    // The sound is as loud as it is at the place of the sound.
    assert_eq!(
        crate::renderer::sound_volume(50, 0.0, 5.0),
        Some(50),
        "the sound is as loud as it is at its place"
    );
    // At half of the distance, the loudness is a quarter.
    assert_eq!(
        crate::renderer::sound_volume(50, 2.5, 5.0),
        Some(13),
        "the loudness falls off with the square of the distance"
    );
    // At the edge of the distance, the sound is gone.
    assert_eq!(
        crate::renderer::sound_volume(50, 5.0, 5.0),
        None,
        "the sound is gone at the edge of the distance"
    );
    assert_eq!(
        crate::renderer::sound_volume(50, 6.0, 5.0),
        None,
        "the sound is gone beyond the distance"
    );
}

/// The rules of the sounds of the cars are the rules of the engine.
///
/// The tests of the module itself (`src/cars/car_sounds.rs`) hold the rules;
/// this test says that the sounds of the cars are the ones of the engine.
#[test]
fn the_sounds_of_the_cars_are_the_ones_of_the_engine() {
    // The starter motor: the odd models have the first motor, the even ones
    // the second (`sound_obj::HandleCarEngineStartSound_418610`).
    assert_eq!(
        car_sounds::starter_sound(13, crate::cars::engine::EngineStatus::Starting)
            .expect("the motor")
            .entry,
        1
    );
    assert_eq!(
        car_sounds::starter_sound(12, crate::cars::engine::EngineStatus::Starting)
            .expect("the motor")
            .entry,
        2
    );
}

/// A car that catches fire makes the sound of a burning car.
///
/// The fire of a car is an explosion of the world (`Car::
/// SpawnDamageFireEffect_43B870`), and the explosion makes the sound of a
/// burning car (`sound_obj::ProcessOtherObjects`).  The fire of the engine
/// lives as long as the car (`explosion_timer::forever_9999`), so the sound
/// of the burning car does not stop while the car burns.
#[test]
fn the_car_that_catches_fire_makes_a_sound() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer
        .parked_cars
        .push(test_car(128.5, 128.5, 0.45, 0.45));
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // A whole car does not burn.
    renderer.update_world(&map, TICK);
    renderer.damage_car(0, 100);
    renderer.update_world(&map, TICK);
    assert!(
        renderer.car_burning_sounds().is_empty(),
        "the car is whole: it does not burn"
    );

    // The damage of 16000 makes the car catch fire: the small flame.
    renderer.damage_car(0, 16000);
    renderer.update_world(&map, TICK);
    let sounds = renderer.car_burning_sounds();
    assert_eq!(sounds.len(), 1, "the car that catches fire makes a sound");
    assert_eq!(sounds[0].0, 0, "the sound belongs to the car");
    assert_eq!(sounds[0].1.volume, 50, "the small flame is quiet");

    // The sound goes on while the car burns.
    renderer.update_world(&map, TICK);
    assert_eq!(
        renderer.car_burning_sounds().len(),
        1,
        "the car that burns keeps on making the sound"
    );

    // The damage of 25000 makes the fire bigger: the big fire.
    renderer.damage_car(0, 25000 - 16000);
    renderer.update_world(&map, TICK);
    let sounds = renderer.car_burning_sounds();
    assert_eq!(sounds.len(), 1, "the fire that grows makes a sound");
    assert_eq!(sounds[0].1.volume, 85, "the big fire is loud");
}

/// The sound of a burning car is gone when the car is too far away.
///
/// `sound_obj::ProcessOtherObjects` (reG2 `Source/sound_obj.cpp:5606`): the
/// sound of a burning car is heard up to seven tiles
/// (`CalculateDistance(Fix16(49))` and `VolCalc(volume, Fix16(7), ...)`).
#[test]
fn the_sound_of_a_burning_car_falls_off_with_the_distance() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer
        .parked_cars
        .push(test_car(140.5, 128.5, 0.45, 0.45));
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.damage_car(0, 16000);
    renderer.update_world(&map, TICK);
    // The car is twelve tiles away: too far to be heard.
    assert!(
        renderer.car_burning_sounds().is_empty(),
        "the car that is too far away is not heard"
    );

    // The car comes close: the sound is heard.
    renderer.parked_cars[0].x = 132.5;
    renderer.update_world(&map, TICK);
    let sounds = renderer.car_burning_sounds();
    assert_eq!(sounds.len(), 1, "the car that is near is heard");
    // The loudness falls off with the square of the distance: four tiles of
    // seven leave a fifth of the loudness.
    assert_eq!(sounds[0].1.volume, 9, "the sound is quieter when it is far");
}

/// The crash of a car makes the sound of the collision.
///
/// `sound_obj::SelectCarCarCollisionSound_412D40` and `sound_obj::
/// SelectCarWallCollisionSound_413090`: the sound of a crash follows the
/// strength of the crash.
#[test]
fn the_crash_of_the_cars_makes_a_sound() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // A parked car in front of the car of the player: the car of the player
    // drives into it.
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    let mut crash = None;
    for _ in 0..60 {
        renderer.update_world(&map, TICK);
        if let Some(sound) = renderer.take_crash_sound() {
            crash = Some(sound);
            break;
        }
    }
    let crash = crash.expect("the crash of the car makes a sound");
    assert!(
        (37..=39).contains(&crash.entry),
        "the sound of a crash is one of the three sounds of the collisions"
    );
    assert!(crash.volume > 0, "the sound of the crash has a loudness");
}

/// The tracks of a tank sound while it drives.
///
/// `sound_obj::HandleTankMovementSound_414C50` (reG2
/// `Source/sound_obj.cpp:1744`): the tracks of a tank sound while its
/// engine runs; the loudness of the sound follows the speed of the tank.
#[test]
fn the_tracks_of_a_tank_sound_while_it_drives() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_car(54);
    // The tank stands still: its tracks are silent.
    renderer.update_world(&map, TICK);
    assert!(
        renderer.tank_tracks_sound().is_none(),
        "the tank stands still: its tracks are silent"
    );

    // The tank drives: its tracks sound.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..10 {
        renderer.update_world(&map, TICK);
    }
    let sound = renderer
        .tank_tracks_sound()
        .expect("the tracks of the tank that drives sound");
    assert!(sound.volume > 0, "the tracks have a loudness");
}

/// The player that falls into the water makes the sound of the splash.
///
/// `Char::DrownPed` (reG2 `Source/char.cpp:651`): the ped that drowns
/// makes the sound of the splash.
#[test]
fn the_player_that_falls_into_the_water_makes_the_splash() {
    let map = sea_map(&[(11, 10), (12, 10), (13, 10), (14, 10)], &[]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    // The player walks into the sea and drowns.
    let mut splash = false;
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            TICK,
        );
        if renderer.take_splash() {
            splash = true;
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned"
    );
    assert!(
        splash,
        "the player that drowns makes the sound of the splash"
    );
}

/// The engine of a car that takes damage rattles.
///
/// `sound_obj::HandleCarDamageSound_4174B0` (reG2
/// `Source/sound_obj.cpp:2350`): the sound of the damage of a car plays
/// while the engine of the car runs and the car takes more damage than the
/// 16000 - the damage at which the car catches fire.
#[test]
fn the_engine_of_a_damaged_car_rattles() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The engine of the car runs.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..4 {
        renderer.update_world(&map, TICK);
    }
    // A whole car does not rattle.
    assert!(
        renderer.damage_sound().is_none(),
        "the car is whole: its engine does not rattle"
    );

    // The car takes damage: its engine rattles.
    renderer.damage_car(0, 20000);
    renderer.update_world(&map, TICK);
    let sound = renderer
        .damage_sound()
        .expect("the engine of the damaged car rattles");
    assert_eq!(sound.entry, 21, "the sound of the damage of a car");
    // `60 * (20000 - 16000) / 16000` = 15.
    assert_eq!(sound.volume, 15, "the loudness follows the damage");
    assert!(sound.rate > 0, "the sound has a pitch");
}

/// The alarm of a car rings while the lights of the car flash.
///
/// `sound_obj::HandleCarAlarmSound_417680` (reG2
/// `Source/sound_obj.cpp:2280`): the alarm rings while the lights of the
/// car flash, and it rings for twenty seconds (`mFlashCount` counts down
/// every twelfth tick).
#[test]
fn the_alarm_of_a_stolen_car_rings() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // A parked car of the level script that has an alarm.
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.parked_cars[0].model = 13;
    renderer.parked_cars[0].flags |= crate::cars::damage::car_flag::CAR_ALARM;
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The car stands still: its alarm does not ring.
    renderer.update_world(&map, TICK);
    assert!(
        renderer.car_alarm_sounds().is_empty(),
        "the alarm of the car does not ring"
    );

    // The car is stolen: the alarm rings.
    renderer.trigger_car_alarm(0);
    renderer.update_world(&map, TICK);
    let sounds = renderer.car_alarm_sounds();
    assert_eq!(sounds.len(), 1, "the alarm of the stolen car rings");
    assert_eq!(sounds[0].0, 0, "the alarm belongs to the car");
    assert!(
        sounds[0].1.entry == 12 || sounds[0].1.entry == 13,
        "the alarm is one of the two alarm tones"
    );
    assert_eq!(
        sounds[0].1.volume, 50,
        "the alarm of the engine is loudness 50"
    );

    // The alarm rings for twenty seconds and then it stops.
    for _ in 0..(50 * 12) {
        renderer.update_world(&map, TICK);
    }
    assert!(
        renderer.car_alarm_sounds().is_empty(),
        "the alarm is over after twenty seconds"
    );
}

/// The player who steals a car with an alarm sets it off.
///
/// `Ped::EnterCarStateMachine_46BDC0` (reG2 `Source/Ped.cpp:9847`): the
/// alarm of the car rings when the player gets into it.
#[test]
fn the_player_sets_off_the_alarm_of_the_car_they_steal() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.parked_cars[0].model = 13;
    renderer.parked_cars[0].flags |= crate::cars::damage::car_flag::CAR_ALARM;
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The player gets into the car: the alarm rings.
    assert_eq!(renderer.toggle_car(&map), Some(true));
    renderer.update_world(&map, TICK);
    assert!(
        !renderer.car_alarm_sounds().is_empty(),
        "the alarm of the stolen car rings"
    );
}

/// The alarm of a car only sounds on the first theft: when the player
/// steps out and back in again after the alarm has run its course, it
/// stays quiet.
#[test]
fn the_alarm_does_not_ring_again_when_the_player_reenters_the_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.parked_cars[0].model = 13;
    renderer.parked_cars[0].flags |= crate::cars::damage::car_flag::CAR_ALARM;
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The first entry sets the alarm off.
    assert_eq!(renderer.toggle_car(&map), Some(true));
    renderer.update_world(&map, TICK);
    assert!(
        !renderer.car_alarm_sounds().is_empty(),
        "the alarm rings on the first entry"
    );

    // The player finishes climbing in.
    run_car_transition(&mut renderer, &map);
    assert_eq!(
        renderer.player().and_then(|p| p.car_index()),
        Some(0),
        "the player sits in the car"
    );

    // The alarm runs its twenty seconds while the player sits in the car.
    for _ in 0..(50 * 12) {
        renderer.update_world(&map, TICK);
    }
    assert!(
        renderer.car_alarm_sounds().is_empty(),
        "the alarm is over after twenty seconds"
    );

    // The player steps out and gets back in: no alarm this time.
    assert_eq!(renderer.toggle_car(&map), Some(false));
    run_car_transition(&mut renderer, &map);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    renderer.update_world(&map, TICK);
    assert!(
        renderer.car_alarm_sounds().is_empty(),
        "the alarm does not ring again when the player reenters the car"
    );
}

/// The alarm of the cars of the script.
///
/// The level script gives a car an alarm (`GIVE_CAR_ALARM`, reG2
/// `Source/ScriptThread.cpp:5658`): the flag `car_flag::CarAlarm` (0x80)
/// is set on the car.
#[test]
fn the_script_can_give_a_car_an_alarm() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let cars = vec![crate::scr::ScrCar {
        index: 0,
        model: 13,
        x: 128.0,
        y: 128.0,
        z: 2.0,
        rotation_deg: 0.0,
        remap: 0,
        trailer_id: -1,
        alarm: true,
    }];
    renderer.set_parked_cars(&cars, &map);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the car of the script is there"
    );
    assert_ne!(
        renderer.parked_cars[0].flags & crate::cars::damage::car_flag::CAR_ALARM,
        0,
        "the car of the script has the alarm"
    );
}

/// The parked police cars of `ste` keep their own (white) palette.
///
/// The level script asks for remap 0 for them, but `Car::SetCarRemap(0)`
/// is a no-op in the engine (`IsNotCurrentRemap` compares against the
/// fresh sprite remap 0), so they keep `sprites_2` - the car's own
/// palette (remap 255 in the rebuild).  Applying the shared remap
/// palette 0 painted them dark blue.
#[test]
fn the_parked_police_cars_keep_their_own_palette() {
    let Ok(scr_data) = std::fs::read(crate::test_data::data_file("ste.scr")) else {
        return;
    };
    let Ok(gmp_data) = std::fs::read(crate::test_data::data_file("ste.gmp")) else {
        return;
    };
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("ste.scr parses");
    let map = crate::map::parse_gmp(&gmp_data).expect("ste.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_parked_cars(&scr.cars(), &map);

    let copcars: Vec<_> = renderer
        .parked_cars
        .iter()
        .filter(|car| car.model == crate::cars::models::COPCAR)
        .collect();
    assert!(
        copcars.len() >= 4,
        "the parked police cars of ste are placed"
    );
    assert!(
        copcars.iter().all(|car| car.remap == 255),
        "the police cars keep their own palette"
    );
}
