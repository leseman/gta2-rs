//! The horn of the cars and the siren of the emergency vehicles.

use super::common::*;
use crate::cars::horn::{HornSample, SirenSample};

/// The horn of the car of the player sounds while the driver holds the
/// special key.
///
/// `Car::HandleSpecialInput_441800` (reG2 `Source/Car.cpp:5030`): the key
/// that is held makes the horn sound, and the horn is silent when the key
/// comes up.
#[test]
fn the_horn_sounds_while_the_driver_holds_the_key() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The horn is silent while the key is up.
    renderer.set_car_input(crate::cars::CarInput::none());
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.horn_sound().is_none(),
        "the horn is silent when the driver does not hold the key"
    );

    // The key comes down: the engine does not look at it yet.
    renderer.set_car_input(crate::cars::CarInput {
        special: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.horn_sound().is_none(),
        "the engine only looks at the key when it was down in the frame before"
    );

    // The key is held: the horn sounds.
    renderer.update_world(&map, 1.0 / 30.0);
    let sound = renderer
        .horn_sound()
        .expect("the horn of the car sounds while the key is held");
    // The car of the test is the DART (13), a small car: it has the thin
    // horn (`sound_obj::GetVehicleAudioClass_417BA0`).
    assert_eq!(sound.sample, HornSample::Weedy);
    assert_eq!(sound.volume, 20, "the horn of a car is quiet");

    // The key comes up: the horn is silent again.
    renderer.set_car_input(crate::cars::CarInput::none());
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.horn_sound().is_none(),
        "the horn is silent when the key comes up"
    );
}

/// The horn of the car follows the model of the car.
///
/// `sound_obj::GetVehicleAudioClass_417BA0` (reG2
/// `Source/sound_obj.cpp:2531`): the police car has the deep horn and the
/// truck cab the horn of the trucks.
#[test]
fn the_horn_of_the_car_follows_the_model_of_the_car() {
    let map = walkable_flat_map();
    // The Edsel (14) is a big car: it has the deep horn.
    let mut renderer = renderer_with_car(14);
    renderer.set_car_input(crate::cars::CarInput {
        special: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    renderer.update_world(&map, 1.0 / 30.0);
    let sound = renderer
        .horn_sound()
        .expect("the horn of the car sounds while the key is held");
    assert_eq!(sound.sample, HornSample::Meaty);
}

/// The special key of an emergency vehicle switches its lights on and off,
/// and the siren belongs to the lights.
///
/// `Car::HandleSpecialInput_441800` (reG2 `Source/Car.cpp:5030`): the
/// emergency vehicles have no horn - the key switches their emergency
/// lights.  `sound_obj::HandleSirenActivationSound_4178C0` (reG2
/// `Source/sound_obj.cpp:2377`): the siren sounds while the lights are on.
#[test]
fn the_special_key_switches_the_lights_of_an_emergency_vehicle() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_emergency_car();

    // The key comes down and is held: the lights are not touched yet and the
    // emergency vehicle has no horn.
    renderer.set_car_input(crate::cars::CarInput {
        special: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.horn_sound().is_none(),
        "an emergency vehicle has no horn"
    );
    assert!(
        !renderer.parked_cars[0].emergency_lights,
        "the lights are not touched while the key is held"
    );

    // The key comes up: the lights come on, but the siren needs the engine
    // of the car.
    renderer.set_car_input(crate::cars::CarInput::none());
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.parked_cars[0].emergency_lights,
        "the key switches the emergency lights on"
    );
    assert!(
        renderer.siren_sound().is_none(),
        "the engine of the car is off: the siren is silent"
    );

    // The engine runs: the siren sounds.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    renderer.update_world(&map, 1.0 / 30.0);
    let siren = renderer
        .siren_sound()
        .expect("the siren of the emergency vehicle sounds");
    assert_eq!(siren.sample, SirenSample::Normal);
    assert!(
        !siren.slow,
        "only the fire engine and the ambulance are slow"
    );

    // The key switches the lights off: the siren is silent again.  The key
    // has to be held for two frames: the engine only looks at the key when
    // it was down in the frame before.
    renderer.set_car_input(crate::cars::CarInput {
        special: true,
        forward_gas: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    renderer.update_world(&map, 1.0 / 30.0);
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        !renderer.parked_cars[0].emergency_lights,
        "the key switches the emergency lights off"
    );
    assert!(
        renderer.siren_sound().is_none(),
        "the siren is silent when the lights are off"
    );
}
