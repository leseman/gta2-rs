//! The tests of the cars: the driving, the damage, the fire and the wreck.

use super::common::*;
use crate::renderer::car::CarBox;
use crate::renderer::peds::PedKind;
use crate::renderer::player::{CarTransition, PlayerAnim, PlayerDraw, GAME_TICK};
use crate::renderer::powerups::{PowerUp, POWERUP_DURATION};
use crate::renderer::traffic::arrows::{BLOCK_ARROW_DOWN, ROAD_DOWN, ROAD_LEFT};
use crate::renderer::traffic::CarKind;
use crate::renderer::*;

/// The parked cars that were destroyed are back after the death.
///
/// The engine leaves a burning wreck behind (`Car::TurnToWreck_4436A0`),
/// but the level's parked cars are whole again when the player comes back
/// from the hospital (`Car::RepairDamage_43D400`).
#[test]
fn the_destroyed_parked_cars_are_back_after_the_death() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The car is destroyed.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the car stays in the world as a wreck"
    );
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car is destroyed"
    );

    // The accident and the hospital.
    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the parked car is there again"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.damage, 0,
        "the car has no damage again"
    );
    assert!(!renderer.parked_cars[0].is_wreck, "the car is not a wreck");
}

/// The traffic cars are not restored: the traffic brings new ones.
#[test]
fn the_destroyed_traffic_cars_are_not_restored() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.traffic = Some(crate::renderer::traffic::TrafficState::new(
        ROAD_DOWN, 2.0, 0.0,
    ));
    car.traffic.as_mut().expect("the traffic state").speed = 1.0;
    car.kind = CarKind::Recycled;
    renderer.parked_cars.push(car);

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the traffic car stays in the world as a wreck"
    );
    assert!(
        renderer.parked_cars[0].traffic.is_none(),
        "the wreck does not drive any more"
    );
    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    assert!(
        renderer.parked_cars.is_empty(),
        "the traffic car stays gone"
    );
}

/// The grace period after the respawn saves the player from the explosion
/// of the car they get into.
#[test]
fn the_grace_period_after_the_respawn_saves_the_player_from_the_car_explosion() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    // The player gets into a car and it explodes.
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player survives the explosion");
    assert!(!player.in_car(), "the player is not in the car any more");
}

/// The world keeps running while the player sits in a car: the
/// pedestrians walk and the tile animations play.
///
/// The engine updates the whole world on its 30 Hz logic tick, no matter
/// what the player does.
#[test]
fn the_world_keeps_running_while_the_player_is_in_a_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(120.0, 120.0, 2.0, 0.0));
    renderer.peds[0].state = 3; // the brisk walk, 1/32 tile per tick
    renderer.peds[0].timer = 400;

    // The player sits in a car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    let start = (renderer.peds[0].x, renderer.peds[0].y);
    for _ in 0..10 {
        renderer.update_world(&map, 1.0 / 30.0);
    }

    let ped = &renderer.peds[0];
    assert!(
        (ped.x - start.0).abs() > 0.05 || (ped.y - start.1).abs() > 0.05,
        "the ped should keep walking while the player is in the car, it is at ({}, {})",
        ped.x,
        ped.y
    );
    assert!(
        renderer.player().expect("player").in_car(),
        "the player is still in the car"
    );
}

/// The player drives the car: the car moves, the ped sits in it and the
/// camera follows it.
#[test]
fn the_player_drives_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The heading of the car is 0 (south), so it drives to the south.
    assert!(car.y > 128.5, "the car drives to the south: {}", car.y);
    let player = renderer.player_position().expect("player");
    assert!(
        (player[1] - car.y).abs() < 1e-4 && (player[0] - car.x).abs() < 1e-4,
        "the player sits in the car: {player:?} vs ({}, {})",
        car.x,
        car.y
    );
    assert!(
        (renderer.camera().center_y - car.y).abs() < 1e-4,
        "the camera follows the car"
    );
}

/// The engine of the car of the player starts with the accelerator and its
/// sound follows the speed of the car.
///
/// `Car::UpdateEngineStatus_441520` (reG2 `Source/Car.cpp:4885`): the
/// engine of a car that stands still is off, the accelerator starts it and
/// it runs on the next tick.  `sound_obj::HandleCarEngineSound_4157C0` (reG2
/// `Source/sound_obj.cpp:2050`): the sound of the engine is a loop whose
/// pitch and loudness follow the speed of the car.
#[test]
fn the_sound_of_the_engine_follows_the_speed_of_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The engine of the car is off: it makes no sound.
    renderer.set_car_input(crate::cars::CarInput::none());
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.engine_sound().is_none(),
        "the engine of a car that stands still is off"
    );

    // The accelerator starts the engine; it runs on the next tick.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.engine_sound().is_none(),
        "the engine is starting, it does not run yet"
    );
    renderer.update_world(&map, 1.0 / 30.0);
    let sound = renderer
        .engine_sound()
        .expect("the engine of the car runs and makes a sound");
    // The sound of the engine of the model of the car: the model 13 is the
    // DART, a compact car (`sound_obj::samp_idx_for_model_417AC0`).
    assert_eq!(
        sound.sample,
        crate::cars::engine::EngineSample::Compact,
        "the sound of the engine follows the model of the car"
    );

    // The car drives: the engine gets louder and its pitch goes up.
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let driving = renderer
        .engine_sound()
        .expect("the engine of the car runs and makes a sound");
    assert!(
        driving.rate > sound.rate,
        "the pitch of the engine goes up: {} vs {}",
        driving.rate,
        sound.rate
    );
    assert!(
        driving.volume > sound.volume,
        "the engine gets louder: {} vs {}",
        driving.volume,
        sound.volume
    );
}

/// The sound of the engine stops when the player leaves the car.
///
/// The engine of the original game keeps running when the player leaves the
/// car, but the rebuild does not play the sound of a car that nobody drives
/// yet (the sound of the cars of the traffic is a separate item).
#[test]
fn the_sound_of_the_engine_stops_when_the_player_leaves_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..5 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    assert!(
        renderer.engine_sound().is_some(),
        "the engine of the car of the player makes a sound"
    );
    // The player leaves the car.
    renderer.set_car_input(crate::cars::CarInput::none());
    renderer.toggle_car(&map);
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.engine_sound().is_none(),
        "the engine of the car makes no sound when nobody drives it"
    );
}

/// A renderer with a cab that pulls a trailer.
///
/// The cab is the truck of the player (`TRUKCAB1`, 63); the trailer is an
/// ordinary car that stands behind it (`CarManager::SpawnCabAndTrailer`,
/// reG2 `Source/Car.cpp:1552`).
fn renderer_with_cab_and_trailer() -> MapRenderer {
    let mut renderer = renderer_with_drivable_car();
    // The cab and the trailer have their own model data.
    renderer.sty_file = Arc::new(style_with_cab_and_trailer());
    renderer.set_model_physics(vec![
        handling_of(13),
        truck_handling_of(63),
        truck_handling_of(64),
        truck_handling_of(65),
    ]);
    // The cab is the truck of the player.
    renderer.parked_cars[0].model = 63;
    // The trailer of the cab: the container behind it.
    let mut trailer = test_car(128.5, 128.5 - 77.0 / 64.0, 0.25, 0.5);
    trailer.model = 65;
    trailer.enterable = false;
    renderer.parked_cars.push(trailer);
    let link = renderer.trailers.len();
    renderer.trailers.push(crate::renderer::TrailerLink {
        cab: 0,
        trailer: 1,
        hitch_clamped: false,
    });
    renderer.parked_cars[0].trailer_link = Some(link);
    renderer.parked_cars[1].trailer_link = Some(link);
    renderer
}

/// The trailer of the cab follows the cab.
///
/// `Trailer::UpdateTrailerAlignment_407CE0` (reG2 `Source/Car.cpp:6852`):
/// the place of the trailer is derived from the place of the cab and of the
/// hitch on every tick.
///
/// The truck that pulls a trailer needs a while to start: the mass of the
/// pair is the sum of the two masses, so the acceleration of the truck is
/// small and the dead zone of the engine (`Fix16_Point::ApplyDeadZone`)
/// holds the pair still until the accelerator is pressed for a while.
#[test]
fn the_trailer_of_the_cab_follows_the_cab() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_cab_and_trailer();
    let before = (renderer.parked_cars[0].x, renderer.parked_cars[0].y);
    let trailer_before = (renderer.parked_cars[1].x, renderer.parked_cars[1].y);

    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..60 {
        renderer.update_world(&map, 1.0 / 30.0);
    }

    let cab = (renderer.parked_cars[0].x, renderer.parked_cars[0].y);
    let trailer = (renderer.parked_cars[1].x, renderer.parked_cars[1].y);
    assert!(
        (cab.0 - before.0).abs() > 0.01 || (cab.1 - before.1).abs() > 0.01,
        "the cab drives"
    );
    assert!(
        (trailer.0 - trailer_before.0).abs() > 0.01 || (trailer.1 - trailer_before.1).abs() > 0.01,
        "the trailer follows the cab"
    );
    // The trailer stays behind the cab: the distance between the two is
    // about the length of the pair (the hitch is 30/64 of a tile behind the
    // cab and the centre of the trailer is 47/64 of a tile in front of the
    // hitch).
    let distance = ((cab.0 - trailer.0).powi(2) + (cab.1 - trailer.1).powi(2)).sqrt();
    assert!(
        (distance - 77.0 / 64.0).abs() < 0.2,
        "the trailer is {distance} tiles behind the cab"
    );
    // The trailer stands at the height of the cab.
    assert!(
        (renderer.parked_cars[1].z - renderer.parked_cars[0].z).abs() < 1e-6,
        "the trailer stands at the height of the cab"
    );
}

/// The truck that pulls a trailer drives with the handling of the other
/// truck cab.
///
/// `Car::GetCarModelForPhysics_43A850` (reG2 `Source/Car.cpp:2238`): a
/// `TRUKCAB1` that pulls a trailer is a `TRUKCAB2` and a `TRUKCAB2` that
/// drives alone is a `TRUKCAB1`.  The two cabs have a different top speed
/// (0.175 and 0.165 tiles per tick), so the top speed of the truck tells
/// which one drives it.
#[test]
fn the_truck_that_pulls_a_trailer_drives_with_the_handling_of_the_other_cab() {
    let map = walkable_flat_map();

    // The truck alone: it is a `TRUKCAB1`.
    let mut alone = renderer_with_drivable_car();
    alone.sty_file = Arc::new(style_with_cab_and_trailer());
    alone.set_model_physics(vec![
        handling_of(13),
        truck_handling_of(63),
        truck_handling_of(64),
        truck_handling_of(65),
    ]);
    alone.parked_cars[0].model = 63;
    alone.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..300 {
        alone.update_world(&map, 1.0 / 30.0);
    }
    let alone_speed = alone.parked_cars[0]
        .physics
        .as_ref()
        .map(|physics| physics.speed())
        .unwrap_or(0.0);

    // The same truck with the container behind it: it is a `TRUKCAB2`.
    let mut with_trailer = renderer_with_cab_and_trailer();
    with_trailer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..300 {
        with_trailer.update_world(&map, 1.0 / 30.0);
    }
    let trailer_speed = with_trailer.parked_cars[0]
        .physics
        .as_ref()
        .map(|physics| physics.speed())
        .unwrap_or(0.0);

    assert!(
        (alone_speed - 0.175).abs() < 0.01,
        "the truck alone drives at the top speed of the `TRUKCAB1`: {alone_speed}"
    );
    assert!(
        (trailer_speed - 0.165).abs() < 0.01,
        "the truck with the trailer drives at the top speed of the `TRUKCAB2`: {trailer_speed}"
    );
}

/// The car of the script pulls the trailer of the script.
///
/// `ScriptThread::SCRCMD_CAR_DECSET_503BC0` (reG2
/// `Source/ScriptThread.cpp:490`) reads the model of the trailer from
/// `mTrailerId` of `SCR_CAR_DATA_DEC` and calls `CarManager::
/// SpawnCabAndTrailer`.
#[test]
fn a_car_of_the_script_pulls_its_trailer() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let cars = vec![crate::scr::ScrCar {
        index: 0,
        // The truck cab (`TRUKCAB1`, 63) with the container (`TRUKCONT`,
        // 65) behind it.
        model: 63,
        x: 128.0,
        y: 128.0,
        z: 2.0,
        rotation_deg: 0.0,
        remap: 0,
        trailer_id: 65,
        alarm: false,
    }];
    renderer.set_parked_cars(&cars, &map);
    assert_eq!(
        renderer.parked_cars.len(),
        2,
        "the cab and its trailer are in the world"
    );
    assert_eq!(renderer.trailers.len(), 1, "the pair is kept together");
    assert_eq!(renderer.parked_cars[0].model, 63, "the cab comes first");
    assert_eq!(
        renderer.parked_cars[1].model, 65,
        "the trailer comes second"
    );
    // The trailer stands behind the cab: 77/64 of a tile.
    assert!(
        (renderer.parked_cars[1].y - (128.0 - 77.0 / 64.0)).abs() < 1e-4,
        "the trailer is at {}",
        renderer.parked_cars[1].y
    );
    // A trailer cannot be entered (`Car::IsEnterable_445360`).
    assert!(
        !renderer.parked_cars[1].enterable,
        "the trailer cannot be entered"
    );
}

/// A car of the script is named by its variable: `build_parked_car` binds
/// `var_index` to `ScrCar::index` (`SCR_CAR_DATA_DEC::mCarIdx`), so the
/// entity snapshot and the car-by-variable opcodes (`IS_CAR_WRECKED`,
/// `CHANGE_CAR_LOCK`, the cleanup) resolve it.  It used to stay
/// `usize::MAX`, the snapshot skipped the car and `IS_CAR_WRECKED` fell
/// through to its missing-car default - the tutorial's "Pyromaniac" brief
/// fired on an intact starting car.
#[test]
fn a_script_car_is_named_by_its_variable_in_the_snapshot() {
    use crate::script::EntityKind;
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_parked_cars(
        &[crate::scr::ScrCar {
            index: 1373,
            model: crate::cars::models::MEDICAR,
            x: 128.0,
            y: 128.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 0,
            trailer_id: -1,
            alarm: false,
        }],
        &map,
    );
    assert_eq!(
        renderer.parked_cars[0].var_index, 1373,
        "the car carries its script variable"
    );
    let snapshot = renderer.script_entity_snapshot();
    let car = snapshot
        .iter()
        .find(|e| e.var == 1373)
        .expect("the car is in the entity snapshot");
    assert_eq!(car.kind, EntityKind::Car);
    assert!(!car.wrecked, "an intact car is not wrecked");
}

/// A parked car of the script keeps its own palette when it has no
/// remaps - the ambulance and the tank (`Car::SetCarRemap_43A780` does
/// nothing without `has_remaps`, and a script remap of -1 keeps the own
/// palette too).
#[test]
fn a_parked_ambulance_keeps_its_own_palette() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let cars = vec![
        crate::scr::ScrCar {
            index: 0,
            model: crate::cars::models::MEDICAR,
            x: 128.0,
            y: 128.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 0,
            trailer_id: -1,
            alarm: false,
        },
        crate::scr::ScrCar {
            index: 0,
            model: crate::cars::models::TANK,
            x: 130.0,
            y: 128.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 255,
            trailer_id: -1,
            alarm: false,
        },
        crate::scr::ScrCar {
            index: 0,
            model: 13,
            x: 132.0,
            y: 128.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 3,
            trailer_id: -1,
            alarm: false,
        },
    ];
    renderer.set_parked_cars(&cars, &map);
    assert_eq!(renderer.parked_cars.len(), 3, "the three cars are placed");

    let bases = renderer.sty_file.sprite_graphic_bases().expect("SPRB");
    let decoded = |model: u8, palette| {
        let info = renderer.car_info_of(model).expect("the model");
        let index = info.sprite as usize + bases[0] as usize;
        renderer
            .sty_file
            .parse_sprite(&renderer.pal_data, index, palette)
            .expect("the picture")
    };
    // The ambulance with a script remap of 0: it has no remaps, so it
    // keeps its own palette (stored as 255).
    let own = decoded(
        crate::cars::models::MEDICAR as u8,
        crate::sty::SpritePalette::Own,
    );
    assert_eq!(
        renderer.parked_cars[0].sprite.pixels, own.pixels,
        "the ambulance keeps its own palette"
    );
    assert_eq!(renderer.parked_cars[0].remap, 255);
    // The tank with a script remap of 255 (-1): its own palette.
    let own_tank = decoded(
        crate::cars::models::TANK as u8,
        crate::sty::SpritePalette::Own,
    );
    assert_eq!(renderer.parked_cars[1].sprite.pixels, own_tank.pixels);
    assert_eq!(renderer.parked_cars[1].remap, 255);
    // An ordinary car with remap 3: the shared palette 3.
    let remapped = decoded(13, crate::sty::SpritePalette::CarRemap(3));
    assert_eq!(renderer.parked_cars[2].sprite.pixels, remapped.pixels);
    assert_eq!(renderer.parked_cars[2].remap, 3);
}

/// A car of the script with a trailer id of -2 is a small car.
///
/// `ScriptThread::SCRCMD_CAR_DECSET_503BC0` (reG2
/// `Source/ScriptThread.cpp:509`): a trailer id of -2 is a mini car, not a
/// trailer: `CarManager::SpawnCar_426AC0` spawns the car with the scale
/// 0.5, so it is half as big as the other cars.
#[test]
fn a_car_of_the_script_with_a_trailer_id_of_minus_two_is_a_small_car() {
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
        trailer_id: -2,
        alarm: false,
    }];
    renderer.set_parked_cars(&cars, &map);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the small car is in the world"
    );
    assert!(renderer.trailers.is_empty(), "a small car pulls no trailer");
    // The car is half as big as the other cars: the model 13 is 30 by 58
    // pixels in the `CARI` section of the style file.
    assert_eq!(renderer.parked_cars[0].scale, 0.5, "the car is half as big");
    assert!(
        (renderer.parked_cars[0].half_w - 30.0 / 256.0).abs() < 1e-6,
        "the footprint of the car is halved: {}",
        renderer.parked_cars[0].half_w
    );
    assert!(
        (renderer.parked_cars[0].half_h - 58.0 / 256.0).abs() < 1e-6,
        "the footprint of the car is halved: {}",
        renderer.parked_cars[0].half_h
    );
}

/// The flatbed carries its cargo on its own picture.
///
/// `ScriptThread::SCRCMD_CAR_DECSET_503BC0` (reG2
/// `Source/ScriptThread.cpp:528`): a flatbed (`TRUKTRNS`) with a trailer
/// id is not a cab with a trailer: the picture of the cargo is attached to
/// the picture of the flatbed and turned by 180 degrees.
#[test]
fn the_flatbed_carries_its_cargo_on_its_own_picture() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let cars = vec![crate::scr::ScrCar {
        index: 0,
        // The flatbed (`TRUKTRNS`, 66) with the container (`TRUKCONT`, 65).
        model: 66,
        x: 128.0,
        y: 128.0,
        z: 2.0,
        rotation_deg: 0.0,
        remap: 0,
        trailer_id: 65,
        alarm: false,
    }];
    renderer.set_parked_cars(&cars, &map);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the flatbed is the only car of the world"
    );
    assert!(renderer.trailers.is_empty(), "the flatbed pulls no trailer");
    let cargo = renderer.parked_cars[0]
        .cargo
        .as_ref()
        .expect("the cargo of the flatbed");
    assert!(
        cargo.sprite.width > 0 && cargo.sprite.height > 0,
        "the cargo has a picture"
    );
}

/// A car of the script without a trailer pulls nothing.
#[test]
fn a_car_of_the_script_without_a_trailer_pulls_nothing() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let cars = vec![crate::scr::ScrCar {
        index: 0,
        model: 63,
        x: 128.0,
        y: 128.0,
        z: 2.0,
        rotation_deg: 0.0,
        remap: 0,
        trailer_id: -1,
        alarm: false,
    }];
    renderer.set_parked_cars(&cars, &map);
    assert_eq!(renderer.parked_cars.len(), 1, "the cab is in the world");
    assert!(renderer.trailers.is_empty(), "the cab pulls nothing");
}

/// A renderer with the truck of the player and a trailer that stands near
/// its hitch.
///
/// The trailer is a container (`TRUKCONT`, 65) that stands at the place the
/// engine puts it when the truck picks it up.
fn renderer_with_truck_and_free_trailer() -> MapRenderer {
    let mut renderer = renderer_with_drivable_car();
    renderer.sty_file = Arc::new(style_with_cab_and_trailer());
    renderer.set_model_physics(vec![
        handling_of(13),
        truck_handling_of(63),
        truck_handling_of(64),
        truck_handling_of(65),
    ]);
    // The truck of the player.
    renderer.parked_cars[0].model = 63;
    // The container that stands behind the truck.
    let mut trailer = test_car(128.5, 128.5 - 77.0 / 64.0, 0.25, 0.5);
    trailer.model = 65;
    trailer.enterable = false;
    renderer.parked_cars.push(trailer);
    renderer
}

/// The truck of the player picks up the trailer that stands near its
/// hitch.
///
/// `Car::TryHitchTrailer_442810` (reG2 `Source/Car.cpp:5764`): a trailer
/// whose hitch is nearer than `kHitchAttachDist` (3/64 of a tile) is
/// hitched at once.
#[test]
fn the_truck_of_the_player_picks_up_the_trailer_near_its_hitch() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_truck_and_free_trailer();
    assert!(
        renderer.trailers.is_empty(),
        "the trailer is not hitched yet"
    );
    renderer.update_world(&map, 1.0 / 30.0);
    assert_eq!(
        renderer.trailers.len(),
        1,
        "the trailer is hitched to the truck"
    );
    assert_eq!(renderer.parked_cars[0].trailer_link, Some(0));
    assert_eq!(renderer.parked_cars[1].trailer_link, Some(0));
}

/// A trailer that stands too far away is not hitched.
#[test]
fn a_trailer_that_stands_too_far_away_is_not_hitched() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_truck_and_free_trailer();
    // The trailer stands a tile behind the truck: too far away.
    renderer.parked_cars[1].y = 128.5 - 1.0;
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.trailers.is_empty(),
        "the trailer is too far away to be hitched"
    );
}

/// A trailer that stands near the hitch of the truck is pulled towards it.
///
/// `Car::TryHitchTrailer_442810`: a trailer that is nearer than
/// `kHitchPullDist` (8/64 of a tile) but farther than `kHitchAttachDist`
/// (3/64 of a tile) is pulled towards the cab: the engine moves it 1/64 of
/// a tile towards the hitch of the cab (`SetVelocityTowardTarget`).
#[test]
fn a_trailer_near_the_hitch_of_the_truck_is_pulled_towards_it() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_truck_and_free_trailer();
    // The trailer stands a little too far behind the truck: its hitch is
    // 6/64 of a tile away from the hitch of the truck.
    renderer.parked_cars[1].y = 128.5 - 77.0 / 64.0 + 6.0 / 64.0;
    let before = renderer.parked_cars[1].y;
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.trailers.is_empty(),
        "the trailer is not hitched yet"
    );
    assert!(
        (renderer.parked_cars[1].y - before).abs() > 0.001,
        "the trailer is pulled towards the truck"
    );
    assert!(
        (renderer.parked_cars[1].y - before).abs() <= 1.0 / 64.0 + 1e-6,
        "the trailer moves a 64th of a tile: {} against {}",
        renderer.parked_cars[1].y,
        before
    );
    // A few ticks later the trailer is close enough and is hitched.
    for _ in 0..10 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    assert_eq!(renderer.trailers.len(), 1, "the trailer is hitched");
}

/// A trailer that was detached is not picked up again.
///
/// `car_flag::TrailerDetached` (reG2 `Source/car_flags.hpp:11`): the cab
/// does not take the trailer again until it stands farther away.
#[test]
fn a_detached_trailer_is_not_picked_up_again() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_truck_and_free_trailer();
    renderer.parked_cars[0].flags |= crate::cars::damage::car_flag::TRAILER_DETACHED;
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.trailers.is_empty(),
        "the detached trailer is not hitched"
    );
    // The trailer stands far away: the cab may take it again.
    renderer.parked_cars[1].y = 128.5 - 1.0;
    renderer.update_world(&map, 1.0 / 30.0);
    assert_eq!(
        renderer.parked_cars[0].flags & crate::cars::damage::car_flag::TRAILER_DETACHED,
        0,
        "the flag is cleared when the trailer is far away"
    );
}

/// The car stops at a wall of the map.
#[test]
fn the_car_stops_at_a_wall() {
    let mut map = walkable_flat_map();
    // A wall on the south face of the tile (128, 129).
    map.columns[129 * 256 + 128] = Some(crate::map::Column {
        height: 3,
        offset: 1,
        block_ids: vec![1, 2],
    });
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0x0400,
        lid: 0,
        arrows: 0,
        slope_type: 0x03,
    });
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    assert!(car.y < 130.0, "the car stops at the wall: {}", car.y);
}

/// The car drives up to the wall and stops in front of it.
///
/// The engine sweeps the movement of the car
/// (`CarPhysics::SweepTestMovementForCollision_55C3B0`,
/// `CarPhysics::BinarySearchCollisionTime_55C560`): the car stops just
/// before the collision and does not jump back to the place it came from.
#[test]
fn the_car_drives_up_to_the_wall() {
    let mut map = walkable_flat_map();
    // A wall on the south face of the tile (128, 129).
    map.columns[129 * 256 + 128] = Some(crate::map::Column {
        height: 3,
        offset: 1,
        block_ids: vec![1, 2],
    });
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0x0400,
        lid: 0,
        arrows: 0,
        slope_type: 0x03,
    });
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The nose of the car (half a tile in front of its centre) stops at the
    // line of the wall, at y = 130.
    assert!(car.y > 129.4, "the car drives up to the wall: {}", car.y);
    assert!(
        car.y < 130.0,
        "the car stops in front of the wall: {}",
        car.y
    );
}

/// The car stops at another car.
#[test]
fn the_car_stops_at_another_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // A car two tiles in front of the player's car.
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    assert!(
        car.y < 130.0,
        "the car stops in front of the other car: {}",
        car.y
    );
}

/// The car drives up to the other car and stops in front of it.
///
/// The sweep of the engine (`CarPhysics::SweepTestMovementForCollision_55C3B0`)
/// leaves the car just before the collision: the nose of the car stops at
/// the back of the other car.
#[test]
fn the_car_drives_up_to_the_other_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // A car two tiles in front of the player's car.
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The back of the other car is at y = 130.
    assert!(
        car.y > 129.4,
        "the car drives up to the other car: {}",
        car.y
    );
    assert!(
        car.y < 130.0,
        "the car stops in front of the other car: {}",
        car.y
    );
}

/// The car slides along a wall instead of stopping dead.
///
/// The engine gives the car the impulse of the crash
/// (`CarPhysics::HandleWorldCollision_55FD00`,
/// `CarPhysics::ComputeCollisionImpulse_55F3B0`): the impulse is
/// perpendicular to the wall, so the speed of the car along the wall is
/// kept and the car drives on along the wall.
#[test]
fn the_car_slides_along_the_wall() {
    let mut map = walkable_flat_map();
    // A wall on the south face of the tiles (x, 129), for every x, so that
    // the car can slide along it.
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0x0400,
        lid: 0,
        arrows: 0,
        slope_type: 0x03,
    });
    for x in 0..256 {
        map.columns[129 * 256 + x] = Some(crate::map::Column {
            height: 3,
            offset: 1,
            block_ids: vec![1, 2],
        });
    }
    let mut renderer = renderer_with_drivable_car();
    // The car drives to the south east, so it hits the wall at an angle.
    renderer.parked_cars[0].rotation = 30.0;
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..40 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The car slides along the wall to the east.
    assert!(car.x > 129.0, "the car slides along the wall: {}", car.x);
    // The car stays in front of the wall.
    assert!(
        car.y < 130.0,
        "the car stays in front of the wall: {}",
        car.y
    );
}

/// Two cars that hit each other push each other away.
///
/// `CarPhysics::HandleCarCollision_55FF20`: the crash gives both cars the
/// impulse of the crash, the other way round, so the cars push each other
/// away instead of stopping dead.
#[test]
fn two_cars_push_each_other_away() {
    // Two cars of the same mass, a tile apart, that drive towards each
    // other.
    let mut first = test_car_physics();
    first.place(128.5, 128.5, 0.0);
    first.linvel = (0.0, 0.2);
    let mut second = test_car_physics();
    second.place(128.5, 129.5, 0.0);
    second.linvel = (0.0, -0.2);
    let first_box = CarBox {
        x: 128.5,
        y: 128.5,
        angle: 0.0,
        z: 2.0,
        half_w: 0.25,
        half_h: 0.5,
    };
    let second_box = CarBox {
        x: 128.5,
        y: 129.5,
        angle: 0.0,
        z: 2.0,
        half_w: 0.25,
        half_h: 0.5,
    };
    let crash =
        crate::renderer::car_response::car_crash(1, &first, Some(&second), &first_box, &second_box);
    crate::renderer::car_response::apply_impact(&mut first, &crash);
    crate::renderer::car_response::apply_impact(&mut second, &crash.of_other_car());
    // The first car is pushed to the north, away from the second one.
    assert!(
        first.linvel.1 < 0.0,
        "the first car is pushed back: {:?}",
        first.linvel
    );
    // The second car is pushed to the south, away from the first one.
    assert!(
        second.linvel.1 > 0.0,
        "the second car is pushed away: {:?}",
        second.linvel
    );
}

/// The car of the player pushes the other car away.
///
/// The crash of two cars gives the other car the impulse of the crash
/// (`CarPhysics::HandleCarCollision_55FF20`), so the other car is pushed
/// away and does not stand still in the way of the player.
#[test]
fn the_car_pushes_the_other_car_away() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // A car in front of the player's car, with the physics of a car that
    // stands still.  The physics starts at z 0 and `place` sets only x, y
    // and the heading, so it is put at the height of the ground its sprite
    // stands on - the same level as the player's car, or the two would be a
    // level apart and not collide (the overpass rule).
    let mut other = test_car(128.5, 130.5, 0.25, 0.5);
    let mut other_physics = test_car_physics();
    other_physics.place(128.5, 130.5, 0.0);
    other_physics.z = other.z;
    other.physics = Some(other_physics);
    renderer.parked_cars.push(other);
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    // The other car is pushed to the south, away from the player's car.
    let other_velocity = renderer.parked_cars[1]
        .physics
        .as_ref()
        .expect("physics")
        .linvel
        .1;
    assert!(
        other_velocity > 0.0,
        "the other car is pushed away: {other_velocity}"
    );
    // The car of the player stops in front of the other car.
    let car = &renderer.parked_cars[0];
    assert!(
        car.y < 130.0,
        "the car stops in front of the other car: {}",
        car.y
    );
}

/// A car of the level script that is hit gets its physics and is pushed
/// away.
///
/// The engine gives every car a physics (`Car::Car_4395B0`), also the cars
/// of the level script that nobody drives: a car without a driver is in the
/// state 1 of the state machine of the engine (`CarPhysics::
/// ProcessCarPhysicsStateMachine_562FE0`, reG2
/// `Source/CarPhysics.cpp:3743`).  It has no gas and no steering, but a
/// crash pushes it away, so the cars of the world can drive apart.
#[test]
fn a_parked_car_is_pushed_away_and_takes_the_same_damage() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // A car of the level script in front of the player's car: it has no
    // physics until it is hit (`Car::SetupOwnCarPhysicsAndSpriteBinding`,
    // reG2 `Source/Car.cpp:3083`).
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    // The car that was hit has a physics now.
    assert!(
        renderer.parked_cars[1].physics.is_some(),
        "the car that was hit has a physics"
    );
    // The car is pushed to the south, away from the player's car.
    assert!(
        renderer.parked_cars[1].y > 130.5,
        "the car is pushed away: {}",
        renderer.parked_cars[1].y
    );
    // Both cars of the crash take the same damage
    // (`CarPhysics::HandleCarCollision_55FF20`).
    assert_eq!(
        renderer.parked_cars[0].damage.damage, renderer.parked_cars[1].damage.damage,
        "both cars of the crash take the same damage"
    );
}

/// A bump does not set the cars on fire.
///
/// The defect of the rebuild was that the car of the player pushed into the
/// same parked car on every tick: the damage of the crash grew until the
/// car caught fire and exploded.  The cars drive apart after the crash, so
/// the damage of a bump stays small.
#[test]
fn a_bump_does_not_set_the_cars_on_fire() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    // Four seconds of driving into the parked car.
    for _ in 0..120 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    for (index, car) in renderer.parked_cars.iter().enumerate() {
        assert!(
            car.damage.damage < crate::cars::damage::FIRE_DAMAGE,
            "the car {index} does not burn: {}",
            car.damage.damage
        );
        assert!(!car.damage.is_burning(), "the car {index} does not burn");
    }
}

/// The cars drive apart after a crash.
///
/// The parked car is pushed away and it coasts to a stop
/// (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`, the state 1 of the
/// engine), so the car of the player does not hit it again and again.
#[test]
fn the_cars_drive_apart_after_a_crash() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let distance = renderer.parked_cars[1].y - renderer.parked_cars[0].y;
    // The cars are further apart than the length of the two cars.
    assert!(
        distance > 1.0,
        "the cars drive apart: the distance is {distance}"
    );
}

/// Two cars that start overlapped still crash into each other and drive
/// apart, instead of ghosting through each other.
///
/// `CarPhysics::TestCollision_55C150` asks `Sprite::QuerySpriteCollision`
/// about the shape where the car is put, whether or not the car already
/// overlapped the other car where it came from.  A car that starts
/// overlapped - put there by a conveyor belt, a crane or the level -
/// therefore crashes into the other car and pushes it away; with the
/// entering test only, the two cars drove through each other without
/// ever crashing.
#[test]
fn two_overlapping_cars_crash_and_drive_apart() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The parked car stands overlapped with the player's car by three
    // hundredths of a tile - the overlap a conveyor belt leaves between
    // two cars it pushed together: centres 0.97 tiles apart where
    // touching is 1.0.
    renderer
        .parked_cars
        .push(test_car(128.5, 129.47, 0.25, 0.5));
    // The car of the player comes at the parked car with speed.
    let mut physics = test_car_physics();
    physics.place(128.5, 128.5, 0.0);
    physics.z = renderer.parked_cars[0].z;
    physics.linvel = (0.0, 0.15);
    renderer.parked_cars[0].physics = Some(physics);
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..120 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let (car, other) = (&renderer.parked_cars[0], &renderer.parked_cars[1]);
    // The other car is pushed away and takes its physics...
    assert!(
        other.physics.is_some(),
        "the car that was hit has a physics"
    );
    assert!(
        other.y > 129.47 + 0.3,
        "the overlapped car is pushed away: {}",
        other.y
    );
    // ...and the two cars end up apart, not interpenetrated: the car of
    // the player drove around the other car after the shove, it did not
    // pass through it.
    let car_box = CarBox {
        x: car.x,
        y: car.y,
        angle: car.rotation,
        z: car.z,
        half_w: car.half_w,
        half_h: car.half_h,
    };
    let other_box = CarBox {
        x: other.x,
        y: other.y,
        angle: other.rotation,
        z: other.z,
        half_w: other.half_w,
        half_h: other.half_h,
    };
    assert!(
        !crate::renderer::car::boxes_overlap(&car_box, &other_box),
        "the cars end up apart: ({:.2},{:.2}) against ({:.2},{:.2})",
        car.x,
        car.y,
        other.x,
        other.y
    );
    assert!(
        other.damage.damage > 0,
        "the crash damages the other car: {}",
        other.damage.damage
    );
}

/// A car that creeps into a parked car and holds the gas does not grind
/// itself to pieces on the sustained contact.
///
/// **A rebuild fix** (`car_response::CRASH_DAMAGE_COOLDOWN_TICKS`): the
/// closing speed is rebuilt every few ticks and every bounce passes the
/// force threshold of the creep contact, so without the cooldown the two
/// cars take the damage of every bounce until they catch fire.  The
/// cooldown is applied on the path of the car of the player as well, not
/// only on the traffic.
#[test]
fn creeping_into_a_parked_car_does_not_grind_it_to_pieces() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The parked car a bumper's width ahead of the player's car.
    renderer
        .parked_cars
        .push(test_car(128.5, 129.52, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    // Four seconds of creeping into the parked car.
    for _ in 0..240 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    for (index, car) in renderer.parked_cars.iter().enumerate() {
        assert!(
            car.damage.damage < 500,
            "the car {index} takes little damage from the creep contact: {}",
            car.damage.damage
        );
        assert!(!car.damage.is_burning(), "the car {index} does not burn");
    }
    // The car of the player still pushes the parked car along: the
    // contact creeps, it is not frozen.
    let car = &renderer.parked_cars[0];
    assert!(
        car.y > 128.5 + 4.0,
        "the cars creep forward together: {}",
        car.y
    );
}

/// The velocity of a point of a car that stands still is zero
/// (`CarPhysics::ComputeRelativePointVelocity_561130`: the engine adds
/// the centre of mass `mCm1`, not the centre of the sprite).
///
/// With the centre of the sprite every point of a standing car would
/// have the velocity of its centre of mass offset turned the other way,
/// and two cars that touch at rest would push each other with a crash
/// that never happened - a truck cab that stood touching a container
/// shoved itself backwards on every tick.
#[test]
fn a_standing_cars_points_have_no_velocity() {
    let mut physics = test_car_physics();
    physics.place(10.0, 10.0, 30.0);
    physics.linvel = (0.0, 0.0);
    physics.ang_vel = 0.0;
    let velocity = physics.point_velocity((10.3, 10.2));
    assert!(
        velocity.0.abs() < 1e-5 && velocity.1.abs() < 1e-5,
        "a point of a standing car does not move: {velocity:?}"
    );
    // Driving on, every point of the car has the velocity of the car.
    physics.linvel = (0.1, -0.05);
    let velocity = physics.point_velocity((10.3, 10.2));
    assert!(
        (velocity.0 - 0.1).abs() < 1e-5 && (velocity.1 + 0.05).abs() < 1e-5,
        "a point of a car that drives straight has its velocity: {velocity:?}"
    );
}

/// A car dropped on another car bounces off it and rests on its roof,
/// instead of falling through it to the ground inside it.
///
/// `CarPhysics::HandleCarCollision_55FF20`: a car that falls at another
/// car (in the air, at a different height) bounces (`mAirZVel` times
/// -0.7, zeroed below a thirty-second), both cars take the damage of the
/// landing and a shove along the line of their centres of mass.  When
/// the bounces decay the car rests on the roof, one level above the
/// other car, and drives off it.
#[test]
fn a_car_dropped_on_another_car_rests_on_its_roof_and_drives_off() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The parked car at ground level.
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    // The car of the player two and a half tiles above it, drifting south.
    let mut physics = test_car_physics();
    physics.place(128.5, 129.8, 0.0);
    physics.z = 4.5;
    physics.linvel = (0.0, 0.06);
    renderer.parked_cars[0].physics = Some(physics);
    renderer.parked_cars[0].z = 4.5;
    // No gas: the car falls, bounces on the parked car and settles.
    for _ in 0..80 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let (car, other) = (&renderer.parked_cars[0], &renderer.parked_cars[1]);
    // The car rests on the roof: one level above the other car, over it.
    assert!(
        (car.z - (other.z + 1.0)).abs() < 0.05,
        "the car rests on the roof: {} against {}",
        car.z,
        other.z
    );
    assert!(
        (car.y - other.y).abs() < 0.6,
        "the car is over the other car: {} against {}",
        car.y,
        other.y
    );
    // The landing damages both cars.
    assert!(
        car.damage.damage > 0 && other.damage.damage > 0,
        "the landing hurts both cars: {} and {}",
        car.damage.damage,
        other.damage.damage
    );
    // With gas the car drives off the roof and down to the ground.
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..120 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let (car, other) = (&renderer.parked_cars[0], &renderer.parked_cars[1]);
    assert!(
        (car.z - other.z).abs() < 0.05,
        "the car is back on the ground: {} against {}",
        car.z,
        other.z
    );
    assert!(
        car.y > other.y + 1.5,
        "the car drove off the roof past the other car: {} against {}",
        car.y,
        other.y
    );
}

/// A car that jumps a ramp onto another car lands on its roof, shoves it
/// and drives on past it.
///
/// `CarPhysics::HandleCarCollision_55FF20` falling branch: the landing
/// bounces the falling car, gives both cars the shove along the line of
/// their centres of mass and the damage of the landing.
#[test]
fn a_car_jumping_onto_another_car_lands_on_it_and_drives_on() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.parked_cars.push(test_car(128.5, 133.0, 0.25, 0.5));
    // The car of the player launched southward and upward, gas on.
    let mut physics = test_car_physics();
    physics.place(128.5, 128.5, 0.0);
    physics.z = 3.6;
    physics.linvel = (0.0, 0.3);
    physics.air_z_vel = 0.12;
    renderer.parked_cars[0].physics = Some(physics);
    renderer.parked_cars[0].z = 3.6;
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..100 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let (car, other) = (&renderer.parked_cars[0], &renderer.parked_cars[1]);
    // The jump lands the car past the other car, back on the ground...
    assert!(
        (car.z - other.z).abs() < 0.05,
        "the car landed back on the ground: {} against {}",
        car.z,
        other.z
    );
    assert!(
        car.y > 133.0 + 2.0,
        "the car jumped past the other car: {}",
        car.y
    );
    // ...the other car was shoved along and both took the landing damage.
    assert!(
        other.y > 133.0 + 0.3,
        "the other car was shoved by the landing: {}",
        other.y
    );
    assert!(
        car.damage.damage > 0 && other.damage.damage > 0,
        "the landing hurts both cars: {} and {}",
        car.damage.damage,
        other.damage.damage
    );
}

/// A tank that lands on a car crushes it: every place of the car is
/// damaged.
///
/// `CarPhysics::HandleCarCollision_55FF20`: a heavy car driven by the
/// player (or a tank) that falls at another car sets the crush flag;
/// `Car::ProcessCarToCarImpact` crush_damage damages the areas 3, 2, 0
/// and 1 of the crushed car and zeroes its velocity.
#[test]
fn a_tank_landing_on_a_car_crushes_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_model_physics(vec![handling_of(54), handling_of(13)]);
    // The tank (model 54, heavy in `wil.sty`), driven by the player, two
    // and a half tiles above the parked car, drifting south.
    let mut tank = test_car(128.5, 129.8, 0.3, 0.55);
    tank.model = 54;
    tank.z = 4.5;
    let mut physics = test_car_physics();
    physics.place(128.5, 129.8, 0.0);
    physics.z = 4.5;
    physics.linvel = (0.0, 0.06);
    tank.physics = Some(physics);
    renderer.parked_cars.push(tank);
    let mut victim = test_car(128.5, 130.5, 0.25, 0.5);
    victim.model = 13;
    renderer.parked_cars.push(victim);
    renderer.set_player(128.5, 129.8, 4.5, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    for _ in 0..80 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let (tank, victim) = (&renderer.parked_cars[0], &renderer.parked_cars[1]);
    // Every corner of the victim is damaged.
    let corners = crate::cars::damage::area_bit::TOP_LEFT
        | crate::cars::damage::area_bit::TOP_RIGHT
        | crate::cars::damage::area_bit::BOTTOM_RIGHT
        | crate::cars::damage::area_bit::BOTTOM_LEFT;
    assert_eq!(
        victim.damage.areas & corners,
        corners,
        "every place of the crushed car is damaged: {:#x}",
        victim.damage.areas
    );
    // The tank rests on the crushed car, one level above it.
    assert!(
        (tank.z - (victim.z + 1.0)).abs() < 0.05,
        "the tank rests on the crushed car: {} against {}",
        tank.z,
        victim.z
    );
}

/// The car of the player and a traffic car push each other away.
///
/// `CarPhysics::HandleCarCollision_55FF20`: the crash gives both cars the
/// impulse of the crash, the other way round, so the cars drive apart and
/// both of them take the damage of the crash.
#[test]
fn the_player_and_a_traffic_car_push_each_other_away() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = Arc::new(style_with_car_info(13, 32, 64, 20, -14));
    renderer.set_model_physics(vec![handling_of(13)]);
    // The car of the player drives to the west.
    let mut player_car = test_car(108.5, 121.5, 0.25, 0.5);
    player_car.rotation = 270.0;
    renderer.parked_cars.push(player_car);
    renderer.set_player(108.5, 121.5, 2.0, 270.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    // A traffic car that stands in front of the car of the player.
    renderer
        .parked_cars
        .push(traffic_car(106.5, 121.5, 0.25, 0.5, ROAD_LEFT));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    // The state of the cars in the tick of the crash.
    let mut crash: Option<(f32, f32)> = None;
    for _ in 0..60 {
        renderer.update_world(&map, 1.0 / 30.0);
        if crash.is_none() && renderer.parked_cars[0].damage.damage > 0 {
            let player = &renderer.parked_cars[0];
            let traffic = &renderer.parked_cars[1];
            crash = Some((
                player.physics.as_ref().expect("physics").linvel.0,
                traffic.physics.as_ref().expect("physics").linvel.0,
            ));
        }
    }
    let player = &renderer.parked_cars[0];
    let traffic = &renderer.parked_cars[1];
    // The traffic car is pushed to the west, away from the car of the
    // player: it drives faster than the car of the player after the crash.
    let (player_speed, traffic_speed) = crash.expect("the cars crashed");
    assert!(
        traffic_speed < player_speed,
        "the traffic car is pushed away: {traffic_speed} < {player_speed}"
    );
    // Both cars take the same damage.
    assert_eq!(
        player.damage.damage, traffic.damage.damage,
        "both cars of the crash take the same damage"
    );
    // A bump does not set the cars on fire.
    assert!(
        player.damage.damage < crate::cars::damage::FIRE_DAMAGE,
        "the cars do not burn: {}",
        player.damage.damage
    );
}

/// The down key is the reverse gear of a car that stands still.
///
/// `CarPhysics::HandleUserInputs_55A860`: while the car stands still, the
/// brake is the reverse gear, so the car drives backwards.
#[test]
fn the_down_key_reverses_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        foot_brake: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The heading of the car is 0 (south), so it reverses to the north.
    assert!(car.y < 128.5, "the car reverses to the north: {}", car.y);
}

/// The car steers: the left key turns the car to the east.
#[test]
fn the_player_steers_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        left: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The car drives to the south and turns to the east, so the angle grows
    // (the angles grow counter-clockwise).
    assert!(
        car.rotation > 0.0 && car.rotation < 90.0,
        "the car turns to the east: {}",
        car.rotation
    );
    assert!(car.x > 128.5, "the car drives to the east: {}", car.x);
}

/// The camera moves away from a car that drives fast.
///
/// `Camera::ApplyCarVelocityCameraOffset_436200`: above the speed of 1.5
/// (0.094 tiles per tick) the camera is raised by the speed of the car and
/// moves in front of it, along its velocity.
#[test]
fn the_camera_moves_away_from_a_fast_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    let camera_height = renderer.camera().depth;
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    // The car needs a while to reach its top speed.
    for _ in 0..60 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    let camera = renderer.camera();
    assert!(
        camera.depth > camera_height,
        "the camera is higher when the car drives fast: {} -> {}",
        camera_height,
        camera.depth
    );
    // The car drives to the south, so the camera moves in front of it, to
    // the south.
    assert!(
        camera.center_y > car.y,
        "the camera is in front of the car: {} vs {}",
        camera.center_y,
        car.y
    );
    assert_eq!(camera.center_x, car.x, "the camera stays on the road");
}

/// A bullet that hits a car damages it.
///
/// The car is a flat sprite in the ground plane, the same way the
/// pedestrians and the player are, so only the opaque pixels of its
/// picture are solid.
#[test]
fn a_bullet_that_hits_a_car_damages_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .parked_cars
        .push(test_car(120.5, 123.5, 0.45, 0.45));

    // The bullet flies south over the car.
    let mut bullet = test_ped_bullet(120.5, 123.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.parked_cars[0].damage.damage, 800,
        "the car took the hit"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The car catches fire at 16000 and burns bigger at 25000.
///
/// `Car::AccumulateDamage_43DA90` (reG2 `Source/Car.cpp:3689`).
#[test]
fn the_car_catches_fire_and_burns_bigger() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The damage of 15999 does not make the car burn.
    renderer.damage_car(0, 15999);
    assert_eq!(renderer.parked_cars[0].damage.level, 0, "the car is whole");
    assert!(
        renderer.parked_cars[0].fire.is_none(),
        "the car does not burn"
    );

    // One more point of damage and the car catches fire.
    renderer.damage_car(0, 1);
    assert_eq!(
        renderer.parked_cars[0].damage.level, 3,
        "the car catches fire"
    );
    assert!(renderer.parked_cars[0].fire.is_some(), "the car burns");

    // The damage of 25000 makes the car burn bigger.
    renderer.damage_car(0, 25000 - 16000);
    assert_eq!(
        renderer.parked_cars[0].damage.level, 4,
        "the car burns bigger"
    );
    assert!(
        !renderer.parked_cars[0].damage.is_destroyed(),
        "the car is not destroyed yet"
    );
}

/// The car explodes at 32000 and becomes a wreck after 50 ticks.
///
/// `Car::HandleCarExplosion_43D840`, `Car::StartWreckCountdown_441380`
/// and `Car::TurnToWreck_4436A0` (reG2 `Source/Car.cpp:3596`, `:4794` and
/// `:4780`).
#[test]
fn the_exploded_car_becomes_a_wreck_after_fifty_ticks() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert!(
        !renderer.parked_cars[0].is_wreck,
        "the car is still the car itself"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.wreck_countdown, 50,
        "the car counts down to the wreck"
    );

    for _ in 0..49 {
        renderer.count_down_wrecks();
    }
    assert!(
        !renderer.parked_cars[0].is_wreck,
        "the car is not a wreck yet"
    );

    renderer.count_down_wrecks();
    assert!(renderer.parked_cars[0].is_wreck, "the car is a wreck");
    assert!(renderer.parked_cars[0].fire.is_some(), "the wreck burns");
    assert!(
        !renderer.parked_cars[0].enterable,
        "nobody can get into the wreck"
    );
}

/// The anti strength of the model scales the damage of the car.
///
/// `Car::GetAntiStrength_43A1D0` (reG2 `Source/Car.cpp:2026`): the value
/// comes from the `.gci` file of the city.  Most cars of `nyc.gci` have
/// 1.0, the tank (the model 54) has 0.25.
#[test]
fn the_strong_car_takes_less_damage() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The rocket does 32000 (`Car::HandleCarHitByObject_43F130`).
    let damage = crate::cars::damage::weapon_damage(
        crate::weapons::bullet::ROCKET,
        renderer.parked_cars[0].flags,
        1,
    );
    assert_eq!(damage, 32000, "the rocket does 32000");

    // The tank takes a quarter of the damage: 8000.
    let mut tank = crate::cars::damage::CarDamage::new();
    assert_eq!(tank.accumulate(damage, 0.25), 8000, "the tank is strong");
    assert_eq!(tank.damage, 8000);
    assert!(!tank.is_destroyed(), "the tank survives the rocket");
}

/// A crash marks the place of the car, so that the picture of the car shows
/// the damage.
///
/// `Car::TryDamageArea_43D2C0` (reG2 `Source/Car.cpp:3520`) and
/// `DamageAreaFlags::ApplyDamageDeltas_48F820` (reG2
/// `Source/sprite.cpp:355`).
#[test]
fn a_crash_marks_the_place_of_the_car() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The crash into a wall: the impulse of 1 does 200 damage
    // (`Car::ApplyImpactDamage_43D5D0`).
    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));

    assert_eq!(
        renderer.parked_cars[0].damage.damage, 200,
        "the crash does 200 damage"
    );
    assert!(
        renderer.parked_cars[0].damage.areas & crate::cars::damage::area_bit::TOP_LEFT != 0,
        "the place of the crash is marked"
    );
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the damage"
    );
}

/// A car that has the flag of the script takes no damage from a crash.
///
/// `car_flag::NoCollisionDamage` (0x8): the level script sets it
/// (`ScriptThread.cpp:5679`).
#[test]
fn a_car_with_the_flag_takes_no_damage_from_a_crash() {
    let mut renderer = test_renderer_with_sty();
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.flags = crate::cars::damage::car_flag::NO_COLLISION_DAMAGE;
    renderer.parked_cars.push(car);

    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));

    assert_eq!(
        renderer.parked_cars[0].damage.damage, 0,
        "the car takes no damage"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.areas, 0,
        "the place of the crash is not marked"
    );
}

/// The wreck has its own picture: the picture of the damaged car is gone.
///
/// `Car::TurnToWreck_4436A0` (reG2 `Source/Car.cpp:4780`) clears the
/// damaged places of the car and swaps its sprite for the sprite of the
/// wreck.
#[test]
fn the_wreck_has_its_own_picture() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The crash marks the place of the car: the picture of the car shows
    // the damage.
    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the damage"
    );

    // The car explodes and becomes a wreck.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    for _ in 0..crate::cars::damage::WRECK_COUNTDOWN {
        renderer.count_down_wrecks();
    }
    assert!(renderer.parked_cars[0].is_wreck, "the car is a wreck");
    assert!(
        renderer.parked_cars[0].damage_sprite.is_none(),
        "the wreck has no picture of the damaged car"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.areas, 0,
        "the wreck has no damaged places"
    );
}

/// The picture of a repaired car is the picture of the whole car.
///
/// `Car::RepairDamage_43D400` (reG2 `Source/Car.cpp:3545`).  The engine
/// only repairs a car when the script asks for it
/// (`Car::RemoveAllDamage_43A600`) or when a police car rejoins the chase
/// (`CarAI.cpp:2865`), so a car that is only damaged keeps its damage when
/// the player comes back from the hospital.
#[test]
fn the_repaired_car_has_the_picture_of_the_whole_car() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the damage"
    );

    // The car is only damaged: it keeps the damage.
    renderer.restore_destroyed_cars();
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the damaged car keeps the picture of its damage"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.damage, 200,
        "the damaged car keeps its damage"
    );

    // The car explodes: the parked cars of the level script are whole
    // again when the player comes back from the hospital.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    renderer.restore_destroyed_cars();
    assert!(
        renderer.parked_cars[0].damage_sprite.is_none(),
        "the repaired car has no picture of the damaged car"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.damage, 0,
        "the repaired car is whole"
    );
}

/// The dent of a crash shows in the corner of the picture that it hit.
///
/// The picture of a car in the style file is a view from above with the
/// front of the car at the **bottom** of the picture and the right side of
/// the car on the left, so the corners of the picture are the corners of
/// the car upside down: a crash on the front left side of the car is the
/// "BottomRight" area of the engine and the dent shows in the bottom
/// right corner of the picture.
#[test]
fn the_dent_of_a_crash_is_in_the_corner_of_the_picture() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The car crashes into a wall on its front left side: the local x of
    // the crash is positive (the left side of the car) and the local y is
    // positive (its front).
    let area = crate::cars::DamageArea::of_local_hit(1.0, 1.0);
    renderer.impact_damage_car(0, 1.0, Some(area));
    assert_ne!(
        renderer.parked_cars[0].damage.areas & crate::cars::damage::area_bit::BOTTOM_RIGHT,
        0,
        "the corner of the picture is marked"
    );

    // The picture of the car shows the dent.
    let damaged = renderer.parked_cars[0]
        .damage_sprite
        .as_ref()
        .expect("the picture of the car shows the damage");
    let info = renderer.car_info_of(13).expect("the model of the car");
    let bases = renderer.sty_file.sprite_graphic_bases().expect("SPRB");
    let index = info.sprite as usize + bases[0] as usize;
    let whole = renderer
        .sty_file
        .parse_sprite(&renderer.pal_data, index, crate::sty::SpritePalette::Own)
        .expect("the picture of the car");
    let width = whole.width as usize;
    let height = whole.height as usize;
    let mut changed = 0;
    let mut columns = 0;
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            if damaged.pixels[at..at + 4] != whole.pixels[at..at + 4] {
                changed += 1;
                columns += x;
                assert!(
                    y * 2 >= height,
                    "the dent is in the bottom half of the picture (row {y})"
                );
            }
        }
    }
    assert!(changed > 0, "the picture of the car shows the dent");
    assert!(
        columns > changed * width / 2,
        "the dent is in the right half of the picture"
    );
}

/// The car of the player shows its damage.
///
/// The engine draws the deltas of the damaged places over the picture of
/// the car itself (`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2
/// `Source/sprite.cpp:355`), so the car of the player shows its dents
/// while it drives.  The rebuild keeps the picture of the whole car and
/// the picture of the damaged car apart, so the path that draws the car
/// of the player has to use the damaged one.
#[test]
fn the_car_of_the_player_shows_the_damage() {
    let map = hospital_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // The car crashes into a wall: the dent shows in the picture.
    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));
    let damaged = picture_colours(
        &renderer.parked_cars[0]
            .damage_sprite
            .as_ref()
            .expect("the picture of the damaged car")
            .pixels,
    );

    // The car of the player is drawn with the damaged picture.
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        renderer.render_player(ui, screen);
    });
    let pictures = uploaded_pictures(&mut output);
    assert!(
        pictures.contains(&damaged),
        "the car of the player is drawn with its damage"
    );
}

/// The fire of the car of the player is drawn over its picture.
///
/// The fire is a sprite of its own in the world
/// (`Car::SpawnDamageFireEffect_43B870`), so it is drawn over the picture
/// of the car - the car of the player as well.
#[test]
fn the_fire_of_the_car_of_the_player_is_drawn() {
    let map = hospital_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // The car burns.
    renderer.damage_car_hit(
        0,
        crate::cars::damage::FIRE_DAMAGE as i32,
        Some((50.0, 51.0)),
    );
    let fire = renderer.parked_cars[0]
        .fire
        .as_ref()
        .expect("the car burns");
    let flame = picture_colours(&fire.sprites[fire.frame].pixels);

    // The flame of the car of the player is drawn.
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        renderer.render_player(ui, screen);
    });
    let pictures = uploaded_pictures(&mut output);
    assert!(
        pictures.contains(&flame),
        "the fire of the car of the player is drawn"
    );
}

/// The fire of a car sits at the place of the hit.
///
/// `Car::SpawnDamageFireEffect_43B870` (reG2 `Source/Car.cpp:2970`): the
/// engine puts the fire at the middle between the place of the hit and the
/// centre of the car, and it attaches the fire to the sprite of the car, so
/// the place of the fire turns with the car.
#[test]
fn the_fire_of_the_car_sits_at_the_place_of_the_hit() {
    let mut renderer = test_renderer_with_sty();
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The bullet hits the front of the car: the fire sits half way between
    // the hit and the centre of the car.
    renderer.damage_car_hit(
        0,
        crate::cars::damage::FIRE_DAMAGE as i32,
        Some((40.0, 41.0)),
    );
    let fire = renderer.parked_cars[0]
        .fire
        .as_ref()
        .expect("the car burns");
    assert!(
        (fire.offset.0).abs() < 0.001,
        "the fire is on the middle line of the car"
    );
    assert!(
        (fire.offset.1 - 0.5).abs() < 0.001,
        "the fire is half way between the hit and the centre"
    );
}

/// The fire of a car that burns without a hit sits at the window of the car.
///
/// `Car::SpawnDamageFireEffect_43B870` (reG2 `Source/Car.cpp:2970`): the
/// small flame sits at the rear window of the car, the big fire at the front
/// window on the other side of the car.  Which side the fire is on depends
/// on the fire cycle of the car manager
/// (`gCarManager_6C->mFireEffectCycle`).
#[test]
fn the_fire_of_a_burning_car_sits_at_the_window() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The small flame: the rear window of the car.
    renderer.damage_car(0, crate::cars::damage::FIRE_DAMAGE as i32);
    let fire = renderer.parked_cars[0]
        .fire
        .as_ref()
        .expect("the car burns");
    assert_eq!(fire.level, 1, "the small flame");

    // The cycle moves on with every fire: the second fire of another car
    // sits in the middle of the car.
    renderer.parked_cars.push(test_car(60.0, 60.0, 0.45, 0.45));
    renderer.damage_car(1, crate::cars::damage::FIRE_DAMAGE as i32);
    let fire = renderer.parked_cars[1]
        .fire
        .as_ref()
        .expect("the car burns");
    assert_eq!(fire.level, 1, "the small flame");
    assert_eq!(
        fire.offset.0, 0.0,
        "the fire of the second car sits in the middle of the car"
    );
}

/// A car that takes too much damage explodes and becomes a wreck.
///
/// The engine leaves a burning wreck behind (`Car::HandleCarExplosion_43D840`
/// and `Car::TurnToWreck_4436A0`).
#[test]
fn a_destroyed_car_explodes_and_becomes_a_wreck() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(120.5, 120.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .parked_cars
        .push(test_car(120.5, 123.5, 0.45, 0.45));

    // Forty machine gun bullets destroy the car (800 damage each,
    // `Car::HandleCarHitByObject_43F130`).
    for _ in 0..40 {
        let mut bullet =
            test_ped_bullet(120.5, 123.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
        bullet.speed = 0.2;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }

    assert_eq!(renderer.parked_cars.len(), 1, "the wreck is still there");
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car is destroyed"
    );
    assert_eq!(renderer.explosion_count(), 1, "the car exploded");
    assert!(
        !renderer.parked_cars[0].enterable,
        "nobody can get into the wreck"
    );
}

/// The explosion of the car kills the player that is inside it.
///
/// The car is the worst place to be when it goes up.
#[test]
fn the_explosion_of_the_car_kills_the_player_inside() {
    let map = hospital_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // The car is destroyed.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert!(player.is_dead(), "the player died with the car");
    assert!(!player.in_car(), "the player is not in the car any more");
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the wreck of the car is still there"
    );

    // The corpse stays for the death countdown, then the hospital.
    renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    assert!(
        renderer.player().expect("player").is_dead(),
        "the corpse is still there after one tick"
    );
    for _ in 0..100 {
        if !renderer.player().expect("player").is_dead() {
            break;
        }
        renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    }
    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player is alive again");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    assert!(
        (122..130).contains(&(player.x.floor() as i32))
            && (91..100).contains(&(player.y.floor() as i32)),
        "the player is at {},{} - outside the hospital",
        player.x,
        player.y
    );
}

/// The invulnerability power-up saves the player from the explosion of the
/// car they are in.
///
/// The scripting guide says the invincible character is safe from the
/// bullets, the flames, the rockets and the explosions.
#[test]
fn the_invulnerability_powerup_saves_the_player_from_the_car_explosion() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    let player = renderer.player_mut().expect("player");
    player.set_in_car(true, Some(0));
    player
        .powerups
        .start(PowerUp::Invulnerability, POWERUP_DURATION);

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player survives the explosion");
    assert!(!player.in_car(), "the player is not in the car any more");
}

/// The car index of the player stays when a car in front of it explodes.
///
/// The explosion leaves a wreck behind (`Car::HandleCarExplosion_43D840`),
/// so the car does not leave the world and the index does not move.
#[test]
fn the_car_index_of_the_player_stays_when_a_car_in_front_explodes() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the second car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(1));

    // The first car is destroyed.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert_eq!(player.car_index(), Some(1), "the car index stayed");
    assert!(player.in_car(), "the player is still in the car");
    assert!(
        !player.is_dead(),
        "the player is not in the car that exploded"
    );
}

/// The car index of the player shifts when a car in front of it is gone.
#[test]
fn the_car_index_of_the_player_shifts_with_the_cars() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the second car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(1));

    // The first car leaves the world (a traffic car that goes out of the
    // view).
    renderer.remove_car(0);

    let player = renderer.player().expect("player");
    assert_eq!(player.car_index(), Some(0), "the car index moved");
    assert!(player.in_car(), "the player is still in the car");
}

/// The walk to the door of a car follows the car when a car in front of
/// it is taken off the road: the transition keeps targeting the car the
/// ped walks to, not the car that shifts into its place.  Otherwise the
/// ped would climb into a different car - one with an AI driver - and be
/// carried off as its passenger (`remove_car`).
#[test]
fn the_walk_to_the_door_follows_the_car_when_one_before_it_is_gone() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The ped walks to the door of the second car (index 1).
    renderer.player_mut().expect("player").car_transition = Some(CarTransition::Walking {
        car_index: 1,
        door_index: 0,
        hijack: false,
        stuck: 0,
    });

    // The first car leaves the world (a traffic car that goes out of the
    // view): the second car shifts from index 1 to index 0, and the walk
    // to its door follows.
    renderer.remove_car(0);

    let player = renderer.player().expect("player");
    let transition = player
        .car_transition
        .as_ref()
        .expect("the walk to the door goes on");
    assert_eq!(
        transition.target_car(),
        0,
        "the walk to the door follows its car"
    );
}

/// A car the ped walks to, climbs into or out of that is taken off the
/// road ends the transition: the ped stands where it is instead of
/// climbing into the car that shifted into its place.
#[test]
fn a_car_taken_off_the_road_ends_the_walk_to_its_door() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The ped walks to the door of the first car (index 0).
    renderer.player_mut().expect("player").car_transition = Some(CarTransition::Walking {
        car_index: 0,
        door_index: 0,
        hijack: false,
        stuck: 0,
    });

    // The car the ped walks to is gone: the walk is over.
    renderer.remove_car(0);

    let player = renderer.player().expect("player");
    assert!(
        player.car_transition.is_none(),
        "the walk to the door of the car that is gone is over"
    );
}

/// The player takes a car that drives away from its driver.
///
/// The engine gives the car to the player and the AI of the car is gone
/// (`Car::AssignDriver` calls `Car::DeAllocateAI` when the new driver is
/// the player, `Car.cpp:4345`), so the player has the full control of the
/// car: the car keeps its speed and follows the keys of the player.
#[test]
fn the_player_takes_a_driving_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The value of the model in the `.gci` file is the score of a stolen
    // car (`PlayerScoreTracker::AwardCarHijackedScore`).
    renderer.set_model_physics(vec![handling_of(13)]);
    // A traffic car that drives west in the middle of the lane.
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);

    // The traffic drives the car for a while.
    for _ in 0..30 {
        renderer.tick_traffic(&map);
    }
    let (x, y, speed, heading) = {
        let car = &renderer.parked_cars[0];
        let physics = car.physics.as_ref().expect("the physics of the car");
        (car.x, car.y, physics.speed(), physics.theta)
    };
    assert!(speed > 0.01, "the car drives: {speed}");

    // The player gets into the car.
    renderer.set_player(x, y, 2.0, heading, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    let car = &renderer.parked_cars[0];
    assert!(car.traffic.is_none(), "the AI of the car is gone");
    assert!(car.driver.is_none(), "the driver of the car is gone");
    assert!(car.hijacked, "the car was taken from its driver");
    let physics = car.physics.as_ref().expect("the physics of the car");
    assert!(physics.player_driven, "the player drives the car");
    assert!(
        (physics.speed() - speed).abs() < 1e-5,
        "the car keeps its speed: {} instead of {speed}",
        physics.speed()
    );
    // The player gets the score of the car.
    assert_eq!(
        renderer.player().expect("player").score(),
        50,
        "the player gets the score of the stolen car"
    );

    // The keys of the player steer the car: the car leaves the lane of the
    // road, because the lane keeping of the AI is gone.
    renderer.set_car_input(crate::cars::CarInput {
        right: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    assert!(car.traffic.is_none(), "the AI does not take the car back");
    // The angle of the engine grows to the left, so the heading of the car
    // falls when the driver turns to the right.
    assert!(
        car.rotation < heading - 5.0,
        "the car turns to the right: {} instead of {heading}",
        car.rotation
    );
}

/// The driver of a car that the player took gets out and runs away.
///
/// The engine spawns a "run away guy" (`PedManager::SpawnRunAwayGuy`) with
/// the occupation `ped_ocupation_enum::robbed_driver_10` and the threat
/// reaction `threat_reaction_enum::run_away_3`.
#[test]
fn the_driver_of_a_stolen_car_runs_away() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    let (x, y) = (renderer.parked_cars[0].x, renderer.parked_cars[0].y);
    renderer.set_player(x, y, 2.0, 270.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The driver is out of the car.
    assert_eq!(renderer.peds.len(), 1, "the driver gets out of the car");
    let ped = &renderer.peds[0];
    assert_eq!(ped.kind, PedKind::RobbedDriver);
    assert!(ped.flee_from.is_some(), "the driver runs away from the car");

    // The driver runs away from the car.
    for _ in 0..60 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    let distance = ((ped.x - x).powi(2) + (ped.y - y).powi(2)).sqrt();
    assert!(
        distance > 1.0,
        "the driver runs away from the car: {distance} tiles"
    );
}

/// Stealing an emergency vehicle makes the player wanted: the engine
/// registers the thief of a police car as a criminal and gives him the first
/// star (`char.cpp:1078`, `RegisterCriminal` + `cop_1_stars`).  An ordinary
/// car theft does not.
#[test]
fn stealing_a_police_car_makes_the_player_wanted() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    car.model = crate::cars::models::COPCAR;
    renderer.parked_cars.push(car);
    let (x, y) = (renderer.parked_cars[0].x, renderer.parked_cars[0].y);
    renderer.set_player(x, y, 2.0, 270.0, jumping_player_sprites(), None);
    assert_eq!(renderer.wanted_points, 0);
    assert_eq!(
        renderer.toggle_car(&map),
        Some(true),
        "the player takes the police car away from its driver"
    );
    assert_eq!(
        renderer.wanted_points, 600,
        "stealing a police car raises the wanted level to the first star"
    );
    assert_eq!(renderer.wanted_level, 1);
}

/// Stealing an ordinary car does not make the player wanted.
#[test]
fn stealing_an_ordinary_car_does_not_make_the_player_wanted() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    let (x, y) = (renderer.parked_cars[0].x, renderer.parked_cars[0].y);
    renderer.set_player(x, y, 2.0, 270.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    assert_eq!(
        renderer.wanted_points, 0,
        "an ordinary car theft is no crime against the state"
    );
}

/// The player steps out of the door of the car.
///
/// `Ped::ExitCarStateMachine_46C250`: the pedestrian steps out of the first
/// door it can reach and stands on the ground there.  The engine's ped
/// climbs out of the door (`Char_Anim_state::Exiting_Car_7`) and walks a
/// little away from the car; the place of the ped is the one of
/// `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`).
#[test]
fn the_player_steps_out_of_the_door_of_the_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car with two doors: 16 pixels to the left and to the right of the
    // middle of the car and 3 pixels behind it (the model 0 of `wil.sty`).
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player gets into the car and leaves it again.
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    run_car_transition(&mut renderer, &map);
    assert_eq!(renderer.toggle_car(&map), Some(false));
    run_car_transition(&mut renderer, &map);

    // The first door of the car is on its left side: the car drives to the
    // south, so the door is to the east of the middle of the car.  The ped
    // stands a little away from the door: the last frame of the animation
    // is the phase 3 of `CarDoorAlignmentSolver`, which is 0.05 further to
    // the side and 0.1 behind the door.
    let player = renderer.player().expect("the player");
    assert!(
        (player.x - (108.5 + 0.5)).abs() < 1e-4,
        "the player stands at the door: x = {}",
        player.x
    );
    assert!(
        (player.y - (121.5 + 3.0 / 64.0 - 0.1)).abs() < 1e-4,
        "the player stands at the door: y = {}",
        player.y
    );
    assert_eq!(player.z, 2.0, "the player stands on the road");
}

/// The door of the car opens when the player gets into it.
///
/// `Char::UpdateAnimState_546360` (reG2 `Source/char.cpp:1167`): the
/// `Entering_Car_6` animation opens the door of the ped that gets into the
/// car.  The door closes again when the ped is inside the car
/// (`Car_Door::Service_439DA0`).
#[test]
fn the_door_of_the_car_opens_when_the_player_gets_in() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car with two doors: 16 pixels to the left and to the right of the
    // middle of the car and 3 pixels behind it (the model 0 of `wil.sty`).
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player gets into the car.
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    // The ped climbs into the car (`Char_Anim_state::Entering_Car_6`): the
    // door of the ped opens in the fifth tick of the first frame of the
    // animation (`Char::UpdateAnimState_546360`).
    for _ in 0..4 {
        renderer.service_player_car_transition(&map);
    }
    assert_eq!(
        renderer.parked_cars[0].doors.state(0),
        crate::cars::doors::DoorState::Closed,
        "the door waits for the ped"
    );
    renderer.service_player_car_transition(&map);
    assert_eq!(
        renderer.parked_cars[0].doors.state(0),
        crate::cars::doors::DoorState::Opening,
        "the door of the car opens"
    );

    // The door waits four ticks and then shows its first frame: the frame
    // of the door is in the mask of the deltas of the car
    // (`Car::mDamagedAreas`).
    renderer.service_all_car_doors();
    assert_eq!(
        renderer.parked_cars[0].damage.areas, 0,
        "the door waits for its first frame"
    );
    for _ in 0..4 {
        renderer.service_all_car_doors();
    }
    assert_eq!(
        renderer.parked_cars[0].damage.areas,
        crate::cars::damage::area_bit::BOTTOM_RIGHT_DOOR1,
        "the first frame of the door is shown"
    );

    // The door closes again: the ped is inside the car.
    for _ in 0..20 {
        renderer.service_all_car_doors();
    }
    assert_eq!(
        renderer.parked_cars[0].doors.state(0),
        crate::cars::doors::DoorState::Closed,
        "the door closes again"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.areas, 0,
        "the closed door is not in the mask any more"
    );
}

/// The picture of the car shows the open door.
///
/// `Car_Door::AnimateOpening_439CD0` writes the frame of the door into the
/// mask of the deltas of the car, and `DamageAreaFlags::ApplyDamageDeltas_48F820`
/// (reG2 `Source/sprite.cpp:355`) draws the delta of the door over the
/// picture of the car.
#[test]
fn the_picture_of_the_car_shows_the_open_door() {
    let mut renderer = test_renderer_with_sty();
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.doors = crate::cars::doors::CarDoors::new(2);
    renderer.parked_cars.push(car);

    // The door of the car opens.
    renderer.open_car_door(0, 0);
    for _ in 0..5 {
        renderer.service_all_car_doors();
    }
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the open door"
    );
}

/// The ped climbs into the car.
///
/// `Char_Anim_state::Entering_Car_6` (reG2 `Source/char.cpp:923`): the ped
/// walks to the door of the car in the frames 0 to 3, climbs into the car
/// in the frames 4 to 7 and sits behind the wheel in the frame 8.  The art
/// of the ped is the art of the door: `baseId + 24 + frame` in the frames
/// 0 to 3 and `baseId + 28 + frame` in the frames 4 to 7.
#[test]
fn the_ped_climbs_into_the_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car with two doors: 16 pixels to the left and to the right of the
    // middle of the car and 3 pixels behind it (the model 0 of `wil.sty`).
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    // The ped is not in the car yet: it climbs in first.
    assert!(
        !renderer.player().expect("the player").in_car,
        "the ped climbs into the car"
    );

    // The art of the animation and the place of the ped.
    let mut art = Vec::new();
    let mut places = Vec::new();
    for _ in 0..26 {
        renderer.service_player_car_transition(&map);
        let player = renderer.player().expect("the player");
        match player.draw {
            PlayerDraw::EnterCar { frame } => art.push(frame),
            other => panic!("the ped shows the wrong art: {other:?}"),
        }
        places.push((player.x, player.y));
    }
    // The frames of the animation and how long they are shown: the frame
    // limit of the engine (`frame_limit` in `Char::UpdateAnimState_546360`)
    // plus one tick.
    assert_eq!(
        art,
        vec![
            24, 24, 24, 24, 24, 24, // the frame 0 (the limit is 5)
            25, 25, 25, 25, // the frame 1 (the limit is 3)
            26, 26, 26, 26, // the frame 2
            27, 27, 27, 27, // the frame 3
            32, 32, // the frame 4 (the limit is 1)
            33, 33, // the frame 5
            34, 34, // the frame 6
            35, 35, // the frame 7
        ],
        "the art of the ped at the door"
    );
    // The ped walks to the door of the car
    // (`CarDoorAlignmentSolver`, reG2 `Source/Ped.cpp:214`): the first
    // frames move it towards the door.
    assert!(
        places[6].0 > places[0].0 && places[10].0 > places[6].0,
        "the ped walks to the door: {places:?}"
    );

    // The next tick: the ped sits behind the wheel.
    renderer.service_player_car_transition(&map);
    let player = renderer.player().expect("the player");
    assert!(player.in_car, "the ped is in the car");
    assert_eq!(player.car_index(), Some(0), "the ped is in this car");
}

/// The ped walks to the door of the car before it climbs into it.
///
/// `Ped::EnterCarStateMachine_46BDC0`: the engine's ped walks towards the
/// car while the car is more than a tile away, and it climbs into the car
/// when it is at the door.  The ped runs to the car
/// (`Ped::UseRunOrJumpSpeed`: the run speed of the engine is 4/64 of a
/// tile per logic tick).
#[test]
fn the_ped_walks_to_the_door_of_the_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car with two doors: 16 pixels to the left and to the right of the
    // middle of the car and 3 pixels behind it (the model 0 of `wil.sty`).
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player is two tiles north of the car and faces it.
    renderer.set_player(108.5, 119.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    // The ped is not in the car yet: it walks to the door first.
    assert!(
        !renderer.player().expect("the player").in_car,
        "the ped walks to the door of the car"
    );

    // The ped walks towards the car.
    let start = renderer.player().expect("the player").y;
    for _ in 0..10 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let player = renderer.player().expect("the player");
    assert!(
        player.y > start,
        "the ped walks to the car: {start} instead of {}",
        player.y
    );
    // The ped runs to the car (`Ped::UseRunOrJumpSpeed`).
    assert!(
        matches!(player.draw, PlayerDraw::Run { .. }),
        "the ped runs to the car: {:?}",
        player.draw
    );
    assert!(!player.in_car, "the ped is not in the car yet");

    // The ped walks to the door and climbs into the car.
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer.player().expect("the player").in_car {
            break;
        }
    }
    let player = renderer.player().expect("the player");
    assert!(player.in_car, "the ped climbed into the car");
    assert_eq!(player.car_index(), Some(0), "the ped is in this car");
}

/// The ped runs up to the car before it climbs into it.
///
/// `Ped::EnterCarStateMachine_46BDC0` (reG2 `Source/Ped.cpp:9831`): the
/// ped starts the animation of getting into the car when it is at the
/// car (`kFpFiveThirtySeconds` = 5/32 of a tile away from the middle of
/// the car).  The ped runs into the car - the collision with the car
/// stops it - so it does not stop a tile away from the car and jump to
/// the door.
#[test]
fn the_ped_runs_up_to_the_car_before_it_climbs_in() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player is two tiles north of the car and faces it.
    renderer.set_player(108.5, 119.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The ped runs to the car.  The place of the ped is the one it has
    // when the animation of getting into the car starts.
    let mut at_the_door = renderer.player().expect("the player").y;
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player().expect("the player");
        if player.anim == PlayerAnim::EnteringCar {
            at_the_door = player.y;
            break;
        }
    }
    assert!(
        (at_the_door - 121.5).abs() < 0.75,
        "the ped is at the car when the animation starts: y = {at_the_door}"
    );
}

/// The ped faces the car at once when it walks to it.
///
/// `Char::UpdateFleeOrRunning_5504F0` (reG2 `Source/char.cpp:4835`): a
/// ped that is going to enter a car snaps its rotation to the direction
/// of its target (`IsPedGoingToEnterCar` -> `bSnapRotation`) and walks
/// along it in the same tick - the turn rate limiter of
/// `Char::GetNextRotationToward_550F60` is not used.  The target is the
/// middle of the car (`Ped::UpdateFacingAngle`, reG2 `Source/Ped.cpp:3690`).
#[test]
fn the_ped_faces_the_car_when_it_walks_to_it() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player is two tiles north of the car and faces north - away from
    // the car.
    renderer.set_player(108.5, 119.5, 2.0, 180.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The first tick: the ped faces the car (south) and runs to it.
    renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    let player = renderer.player().expect("the player");
    assert!(
        player.angle.abs() < 1.0,
        "the ped faces the car at once: angle = {}",
        player.angle
    );
    assert!(
        player.y > 119.5,
        "the ped runs to the car: y = {}",
        player.y
    );
}

/// The player can walk away while the ped walks to the door of the car.
///
/// `Player::DoPedControlInputs_566C80` (reG2 `Source/Player.cpp:1560`): a
/// movement key cancels the objective of the ped, so the player has the
/// control of the ped again.  `Ped::CancelEnterCarObjective_45C5C0` (reG2
/// `Source/Ped.cpp:1402`) leaves the animation of the ped alone.
#[test]
fn the_player_can_walk_away_while_the_ped_walks_to_the_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player is two tiles north of the car and faces it.
    renderer.set_player(108.5, 119.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    assert!(
        renderer
            .player()
            .expect("the player")
            .car_transition
            .is_some(),
        "the ped walks to the door of the car"
    );

    // The player walks away: the walk to the car is over.
    let input = PlayerInput {
        forward: true,
        ..Default::default()
    };
    renderer.update_player(input, &map, GAME_TICK);
    assert!(
        renderer
            .player()
            .expect("the player")
            .car_transition
            .is_none(),
        "the ped does not walk to the car any more"
    );
    assert!(
        !renderer.player().expect("the player").in_car,
        "the ped is not in the car"
    );
}

/// The ped waits at the door of a car that drives.
///
/// `Ped::FindUsableCarDoor_467090`: the door of a car can only be used
/// when the car drives slower than `kFpPoint2` (a fifth of a tile per
/// logic tick).  The ped waits at the door until the car stands still.
#[test]
fn the_ped_waits_at_the_door_of_a_car_that_drives() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    // The car drives: its door cannot be used.
    let mut physics = test_car_physics();
    physics.linvel = (0.0, 0.25);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);

    // The player is two tiles north of the car and faces it.
    renderer.set_player(108.5, 119.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The ped walks to the door of the car and waits there.
    //
    // A car that nobody drives keeps its speed and coasts away
    // (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`, the state 1 of
    // the engine), so the test puts the car back in place after every tick:
    // the test is about the door of a car that drives, not about a car that
    // drives away.
    for _ in 0..40 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let car = &mut renderer.parked_cars[0];
        car.x = 108.5;
        car.y = 121.5;
        if let Some(physics) = car.physics.as_mut() {
            physics.place(108.5, 121.5, 0.0);
            physics.linvel = (0.0, 0.25);
        }
    }
    let player = renderer.player().expect("the player");
    assert!(!player.in_car, "the ped waits at the door of the car");
    assert!(
        (player.y - 121.5).abs() <= 1.0,
        "the ped is at the door of the car: y = {}",
        player.y
    );

    // The car stands still: the ped climbs into it.
    renderer.parked_cars[0]
        .physics
        .as_mut()
        .expect("physics")
        .linvel = (0.0, 0.0);
    for _ in 0..60 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer.player().expect("the player").in_car {
            break;
        }
    }
    assert!(
        renderer.player().expect("the player").in_car,
        "the ped climbed into the car"
    );
}

/// The player cannot get into a car that is too far away.
///
/// `Ped::EnterCarStateMachine_46BDC0`: the ped gives up on a car that is
/// more than four tiles away (`kFpFour`).
#[test]
fn the_player_cannot_get_into_a_car_that_is_too_far_away() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 126.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player is five tiles north of the car.
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(
        renderer.toggle_car(&map),
        None,
        "the car is too far away for the player"
    );
    assert!(
        !renderer.player().expect("the player").in_car,
        "the player is not in the car"
    );
}

/// The ped gives up on a car that drives away.
///
/// `Ped::EnterCarStateMachine_46BDC0`: the ped fails its objective when
/// the car is more than four tiles away (`kFpFour`), so the player has the
/// control of the ped again.
#[test]
fn the_ped_gives_up_on_a_car_that_drives_away() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player is two tiles north of the car and faces it.
    renderer.set_player(108.5, 119.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The car drives away while the ped walks to it.
    for _ in 0..5 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    renderer.parked_cars[0].x = 113.0;
    renderer.update_player(PlayerInput::default(), &map, GAME_TICK);

    assert!(
        renderer
            .player()
            .expect("the player")
            .car_transition
            .is_none(),
        "the ped gives up on the car"
    );
    assert!(
        !renderer.player().expect("the player").in_car,
        "the ped is not in the car"
    );
}

/// The ped climbs out of the car.
///
/// `Char_Anim_state::Exiting_Car_7` (reG2 `Source/char.cpp:1211`): the ped
/// climbs out of the car in the frames 0 to 3 and walks away from it in the
/// frames 4 to 7; the art of the ped is `baseId + 36 - frame` and then
/// `baseId + 24 + frame`.  The door of the car closes at the end of the
/// animation.
#[test]
fn the_ped_climbs_out_of_the_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player gets into the car and leaves it again.
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    run_car_transition(&mut renderer, &map);
    assert_eq!(renderer.toggle_car(&map), Some(false));

    // The art of the animation.
    let mut art = Vec::new();
    for _ in 0..24 {
        renderer.service_player_car_transition(&map);
        let player = renderer.player().expect("the player");
        match player.draw {
            PlayerDraw::ExitCar { frame } => art.push(frame),
            other => panic!("the ped shows the wrong art: {other:?}"),
        }
    }
    assert_eq!(
        art,
        vec![
            36, 36, 36, 36, // the frame 0 (the limit is 3)
            35, 35, 35, 35, // the frame 1
            34, 34, 34, 34, // the frame 2
            33, 33, 33, 33, // the frame 3
            28, 28, // the frame 4 (the limit is 1)
            29, 29, // the frame 5
            30, 30, // the frame 6
            31, 31, // the frame 7
        ],
        "the art of the ped at the door"
    );

    // The next tick: the ped stands on the ground and the door of the car
    // is closed.
    renderer.service_player_car_transition(&map);
    let player = renderer.player().expect("the player");
    assert!(!player.in_car, "the ped is on the ground");
    assert_eq!(
        renderer.parked_cars[0].doors.state(0),
        crate::cars::doors::DoorState::CloseRequested,
        "the door of the car closes"
    );
}

/// The enter key does nothing while the ped climbs into the car.
///
/// The animation of the ped at the door of the car has the player until it
/// is over (`Char_Anim_state::Entering_Car_6`): the engine does not let the
/// ped get into a car while it is already getting into one.
#[test]
fn the_player_cannot_get_into_the_car_while_the_ped_climbs_in() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);

    assert_eq!(renderer.toggle_car(&map), Some(true));
    // The ped is at the door: the enter key does nothing.
    assert_eq!(renderer.toggle_car(&map), None);
    assert!(
        !renderer.player().expect("the player").in_car,
        "the ped is still climbing into the car"
    );

    // When the animation is over, the ped is in the car and the enter key
    // makes it climb out again.
    run_car_transition(&mut renderer, &map);
    assert!(renderer.player().expect("the player").in_car);
    assert_eq!(renderer.toggle_car(&map), Some(false));
}

/// A ped that gets into a car whose door is already open climbs in at once.
///
/// `Char_Anim_state::Entering_Car_6` (reG2 `Source/char.cpp:942`): a ped
/// that gets into a car whose door is open does not walk to the door - it
/// climbs into the car in the frame 4.
#[test]
fn the_ped_climbs_into_a_car_whose_door_is_open() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The door of the car is open already.
    renderer.open_car_door(0, 0);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The first tick: the ped climbs into the car at once.
    renderer.service_player_car_transition(&map);
    let player = renderer.player().expect("the player");
    assert!(
        matches!(player.draw, PlayerDraw::EnterCar { frame: 32 }),
        "the ped climbs into the car: {:?}",
        player.draw
    );
}

/// The player may not get into a car whose door is behind a wall.
///
/// `Car::IsDoorAccessible_43AFE0`: a wall between the car and its door
/// keeps the pedestrian away from the car.
#[test]
fn the_player_cannot_get_into_a_car_behind_a_wall() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    // The car stands at the east edge of its tile, so its left door is in
    // the next tile.
    let mut car = test_car(108.9, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);

    // Without a wall the player gets into the car.
    assert_eq!(renderer.toggle_car(&map), Some(true));
    run_car_transition(&mut renderer, &map);
    assert!(
        renderer.player().expect("the player").in_car,
        "the player is in the car"
    );

    // A wall on the east side of the tile of the car keeps the player out.
    let mut map = road_map();
    map.blocks[2].right = 0x0400;
    assert_eq!(renderer.toggle_car(&map), Some(false));
    let player = renderer.player().expect("the player");
    assert!(!player.in_car, "the player is not in the car");
}

/// The player may not leave a car that drives.
///
/// `Car::CanExitCar_43AF10`: the player may only leave a car that stands
/// still (`CarPhysics::IsNearlyStopped_5636E0`).
#[test]
fn the_player_cannot_leave_a_car_that_drives() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    run_car_transition(&mut renderer, &map);
    assert!(
        renderer.player().expect("the player").in_car,
        "the player is in the car"
    );

    // The car drives: the player stays in it.
    renderer.set_model_physics(vec![handling_of(13)]);
    let mut physics = renderer
        .new_car_physics(13, true, false)
        .expect("the physics of the car");
    physics.place(108.5, 121.5, 0.0);
    physics.linvel = (0.0, 0.2);
    renderer.parked_cars[0].physics = Some(physics);
    assert_eq!(renderer.toggle_car(&map), None);
    assert!(
        renderer.player().expect("the player").in_car,
        "the player stays in the car"
    );

    // The car stands still: the player leaves it.
    renderer.parked_cars[0]
        .physics
        .as_mut()
        .expect("physics")
        .linvel = (0.0, 0.0);
    assert_eq!(renderer.toggle_car(&map), Some(false));
    assert!(
        !renderer.player().expect("the player").in_car,
        "the player leaves the car"
    );
}

/// The car slides downhill on a slope without any key pressed.
#[test]
fn the_car_slides_downhill_on_a_slope() {
    let map = slope_map(SlopeDirection::North); // rises to the north
    let mut renderer = renderer_with_drivable_car();
    // The middle of a size-1 slope is half a tile up.
    let car = &mut renderer.parked_cars[0];
    car.x = 128.5;
    car.y = 128.5;
    car.z = 1.5; // lid at the middle of the slope
    renderer.set_car_input(crate::cars::CarInput::none());
    let start_y = renderer.parked_cars[0].y;
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // `slope_northwards_1`: the slope falls to the south; the car slides
    // south; it drives down the slope and its z follows the lid.
    assert!(
        car.y > start_y,
        "the car slides to the south (+y): {} -> {}",
        start_y,
        car.y
    );
    assert!(car.z.is_finite());
}

/// The car falls when the ground drops away.
#[test]
fn the_car_falls_in_the_air() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The car hangs one tile above the pavement at z=2.0.
    renderer.parked_cars[0].x = 128.5;
    renderer.parked_cars[0].y = 128.5;
    renderer.parked_cars[0].z = 3.0;
    renderer.set_car_input(crate::cars::CarInput::none());
    // The pavement at z=2.0; the car falls onto it.
    let mut landed = false;
    for _ in 0..120 {
        renderer.update_world(&map, 1.0 / 30.0);
        let z = renderer.parked_cars[0].z;
        if (z - 2.0).abs() < 1e-3 {
            landed = true;
            break;
        }
    }
    let z = renderer.parked_cars[0].z;
    assert!(landed, "the car lands on the pavement at z=2.0: z={z}");
}

/// `query_car_surface` reads the slope direction, size and level.
#[test]
fn query_car_surface_reads_the_slope() {
    let map = slope_map(SlopeDirection::South); // rises to the south
                                                // A car on the middle of the slope at z=1.5.
    let query = crate::renderer::car::query_car_surface(
        &map,
        128.5,
        128.5,
        1.5,
        &Default::default(),
        &[(128.5, 128.5); 4],
    );
    assert_eq!(query.kind, crate::cars::slope::CarSurfaceType::SlopeSouth);
    assert_eq!(query.gradient_size, 1);
    assert_eq!(query.gradient_level, 0);
}

/// The player drives freely: arrow-steer assist does not hold a car
/// the player drives to the roads or the arrow markers
/// (`CarPhysics::ApplyArrowSteerAssist_5626F0` is for traffic with
/// `mBf24::bArrowSteerAssist`, not the player-driven car).
#[test]
fn arrow_steer_assist_does_not_touch_a_car_the_player_drives() {
    let map = arrow_road_map(0x01);
    let mut renderer = renderer_with_drivable_car();
    renderer.parked_cars[0].x = 128.5;
    renderer.parked_cars[0].y = 128.5;
    renderer.parked_cars[0].z = 2.0;
    renderer.parked_cars[0].rotation = 80.0; // 10 degrees off east
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let rotation = renderer.parked_cars[0].rotation;
    assert!(
        (rotation - 90.0).abs() > 2.0,
        "no lane correction onto the arrow: {rotation}"
    );
}

/// No arrow-steer assist when the driver steers.
#[test]
fn arrow_steer_assist_leaves_a_car_the_driver_steers() {
    let map = arrow_road_map(0x01);
    let mut physics = test_car_physics();
    physics.x = 128.5;
    physics.y = 128.5;
    physics.z = 2.0;
    physics.theta = 80.0;
    physics.pointing_angle = 0.1; // `mPointingAngRad != kFP16Zero`
    physics.gas_pedal = 2.0;
    physics.linvel = (0.01, 0.0);
    let correction = crate::renderer::car::arrow_steer_ang_vel(&map, &physics, 64, true);
    assert_eq!(correction, 0.0);
}

/// No arrow-steer assist when the gas is not pressed enough
/// (`IsGasPedalPressedEnough`).
#[test]
fn arrow_steer_assist_needs_the_gas() {
    let map = arrow_road_map(0x01);
    let mut physics = test_car_physics();
    physics.x = 128.5;
    physics.y = 128.5;
    physics.z = 2.0;
    physics.theta = 80.0;
    physics.pointing_angle = 0.0;
    physics.gas_pedal = 1.0; // `mGasPedal < kFP16Two`
    physics.linvel = (0.01, 0.0);
    let correction = crate::renderer::car::arrow_steer_ang_vel(&map, &physics, 64, true);
    assert_eq!(correction, 0.0);
}

/// `Car::CanBeEnteredByPed_445280`: an emergency driver keeps the player
/// out; the medi-car is the exception; `mDoorLock` no car locked.
#[test]
fn can_be_entered_by_ped_emergency_driver_and_medi_car() {
    use crate::renderer::traffic::{DriverPed, REACT_AS_EMERGENCY_1};

    let mut car = test_car(0.0, 0.0, 0.4, 0.4);
    // A parked car has no driver.
    assert!(crate::renderer::car::can_be_entered_by_ped(&car));
    // A traffic car has a dummy driver; a normal reaction lets the player
    // in.
    car.driver = Some(DriverPed::dummy_driver());
    assert!(crate::renderer::car::can_be_entered_by_ped(&car));
    // `mThreatReaction == react_as_emergency_1` keeps the player out.
    car.driver.as_mut().expect("driver").threat_reaction = REACT_AS_EMERGENCY_1;
    assert!(!crate::renderer::car::can_be_entered_by_ped(&car));
    // `IsMediCar`: a medi-car is the exception.
    car.model = crate::renderer::car::MEDICAR;
    assert!(crate::renderer::car::can_be_entered_by_ped(&car));
}

/// `Car::IsEnterable_445360` `mIsMaxDamage`, `Car::IsCarInAir`.
#[test]
fn cannot_enter_a_wrecked_car_or_a_car_in_the_air() {
    use crate::renderer::traffic::DriverPed;

    let mut car = test_car(0.0, 0.0, 0.4, 0.4);
    car.driver = Some(DriverPed::dummy_driver());
    assert!(crate::renderer::car::can_be_entered_by_ped(&car));
    // `mIsMaxDamage`.
    car.damage.damage = crate::cars::damage::DESTROYED_DAMAGE;
    assert!(!crate::renderer::car::can_be_entered_by_ped(&car));
    // `mIsCarInAir`.
    let mut car = test_car(0.0, 0.0, 0.4, 0.4);
    car.driver = Some(DriverPed::dummy_driver());
    let mut physics = test_car_physics();
    physics.surface = crate::cars::slope::CarSurfaceType::Air;
    car.physics = Some(physics);
    assert!(!crate::renderer::car::can_be_entered_by_ped(&car));
}

/// A car a full level above another car does not collide with it: the two
/// are on different levels - the road of an overpass above the railway
/// below - and the engine's collision boxes are 3D prisms that only overlap
/// at the same level (`Fix16_Rect` carries `mLowZ`/`mHighZ` = z ±
/// `kCollisionPrismHalfHeight`, `AABB_Intersects` wants the z intervals to
/// overlap).  The overpass of `ste` at (63,197) has the road on level 1
/// (z 2.0) above the railway on level 0 (z 1.0); a traffic car used to
/// crash into the train below, catch fire and explode.
#[test]
fn a_car_a_full_level_above_does_not_collide_with_the_car_below() {
    let map = walkable_flat_map();
    // High in the air, where the flat map has no walls, so only the
    // car-to-car test matters.  The car below stands at z 9.0; the moving
    // car is a full level above it at z 10.0.
    let mut cars = vec![
        test_car(128.0, 128.0, 0.5, 1.0),
        test_car(128.0, 128.0, 0.5, 1.0),
    ];
    cars[1].z = 9.0;
    // The moving car (index 0) drives from clear of the car below (x 125)
    // into its footprint (x 128), a full level above it.
    let old = CarBox {
        x: 125.0,
        y: 128.0,
        angle: 0.0,
        z: 10.0,
        half_w: 0.5,
        half_h: 1.0,
    };
    let new = CarBox {
        x: 128.0,
        y: 128.0,
        angle: 0.0,
        z: 10.0,
        half_w: 0.5,
        half_h: 1.0,
    };
    assert_eq!(
        crate::renderer::car::collision_at(&cars, &map, 0, &old, &new),
        None,
        "a car a full level above does not collide with the car below"
    );

    // At the same level the car below does collide with it - a level
    // crossing still works.
    let old_same = CarBox {
        x: 125.0,
        y: 128.0,
        angle: 0.0,
        z: 9.0,
        half_w: 0.5,
        half_h: 1.0,
    };
    let new_same = CarBox {
        x: 128.0,
        y: 128.0,
        angle: 0.0,
        z: 9.0,
        half_w: 0.5,
        half_h: 1.0,
    };
    assert!(
        matches!(
            crate::renderer::car::collision_at(&cars, &map, 0, &old_same, &new_same),
            Some(crate::renderer::car::Blocked::Car(1))
        ),
        "a car at the same level drives into the car below"
    );
}

/// Two cars that stay in contact while one drives into the other do not
/// grind each other apart: the creep contacts between the bounces are
/// below the force threshold of the crash (`kFpPoint01_6FE37C`), so
/// they apply neither force nor damage.  Once the pushing car stops,
/// the damage stops with it instead of accumulating until the cars
/// explode where they stand.
#[test]
fn a_sustained_push_stops_dealing_damage_when_released() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });

    // Push the parked car ahead for ten seconds.
    for _ in 0..300 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let pushed_damage = renderer.parked_cars[0].damage.damage;

    // Let go: the cars coast to a stop in contact.  The damage of the
    // release coast must not keep growing tick after tick.
    renderer.set_car_input(crate::cars::CarInput::none());
    for _ in 0..180 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let released_damage = renderer.parked_cars[0].damage.damage;
    assert!(
        released_damage - pushed_damage < 50,
        "no grinding damage after release: {pushed_damage} -> {released_damage}"
    );
    for _ in 0..180 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    assert_eq!(
        renderer.parked_cars[0].damage.damage, released_damage,
        "standing in contact deals no damage"
    );
    assert!(
        !renderer.parked_cars[0].damage.is_burning()
            && !renderer.parked_cars[1].damage.is_burning(),
        "neither car catches fire from the push"
    );
}

#[test]
fn probe_wall_grind() {
    let scenarios: [(&str, bool, bool); 3] = [
        ("flat-forward", true, false),
        ("flat-forward-right", true, true),
        ("flat-forward-left", true, false),
    ];
    for (label, _fwd, right) in scenarios {
        let mut map = walkable_flat_map();
        map.columns[129 * 256 + 128] = Some(crate::map::Column {
            height: 3,
            offset: 1,
            block_ids: vec![1, 2],
        });
        map.blocks.push(BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0x0400,
            lid: 0,
            arrows: 0,
            slope_type: 0x03,
        });
        let mut renderer = renderer_with_drivable_car();
        renderer.set_car_input(crate::cars::CarInput {
            forward_gas: true,
            right,
            ..Default::default()
        });
        let mut last = 0i32;
        for tick in 1..=600 {
            renderer.update_world(&map, 1.0 / 30.0);
            if tick % 60 == 0 {
                let car = &renderer.parked_cars[0];
                eprintln!(
                    "WALL {label} t={tick} dmg={} (+{}) vel={:?} pos=({:.2},{:.2}) rot={:.0}",
                    car.damage.damage,
                    car.damage.damage as i32 - last,
                    car.physics.as_ref().map(|p| p.linvel),
                    car.x,
                    car.y,
                    car.rotation
                );
                last = car.damage.damage as i32;
            }
        }
    }
}

/// A traffic car that is wedged against a wall is given up before it
/// grinds itself to pieces.
///
/// The probe of `probe_wall_grind` shows the grind of a car that holds
/// the gas against a wall: the collision speed is rebuilt every few
/// ticks and every bounce above the force threshold of the creep
/// contact (`MIN_IMPULSE`) deals damage - about +12 damage per tick.
/// Two fixes keep a traffic car that is wedged the same way from
/// exploding where it stands: the crash damage cooldown
/// (`CRASH_DAMAGE_COOLDOWN_TICKS`, `traffic/drive.rs`) lets the car
/// take the damage of one crash per cooldown, and the AI gives up a car
/// that is wedged without progress (`traffic/ai.rs`).
///
/// The test places a traffic car on the arrowed road that ends at the
/// wall of the probe: the car drives into the wall, wedges against it -
/// the wall is no obstacle of the scan, so the AI holds the gas - and
/// the damage of the grind stays throttled until the AI gives the car
/// up.  The given-up car does not vanish: the engine halts the AI of an
/// abandoned car (`Car::SetAIHalted`) and the car brakes to a stop and
/// stands in the world until the despawn rules take it out of the view.
#[test]
fn a_traffic_car_wedged_against_a_wall_is_given_up() {
    let mut map = walkable_flat_map();
    // The arrowed pavement the traffic AI drives the car on: the same
    // pavement as everywhere else on the map, with the arrow to the
    // south.
    let arrow_pavement = map.blocks.len();
    map.blocks.push(BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: BLOCK_ARROW_DOWN,
        slope_type: 0x02,
    });
    // The wall of the probe: the same block as in `probe_wall_grind`.
    let wall = map.blocks.len();
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0x0400,
        lid: 0,
        arrows: 0,
        slope_type: 0x03,
    });
    // The tile of the car: the arrowed pavement instead of the plain
    // one, so the AI drives the car south into the wall.
    map.columns[128 * 256 + 128] = Some(crate::map::Column {
        height: 2,
        offset: 1,
        block_ids: vec![arrow_pavement as u16],
    });
    // The tile of the wall: the arrowed pavement at the ground - the
    // probe of the AI falls back to it, because the wall block above is
    // no gradient - and the wall itself.
    map.columns[129 * 256 + 128] = Some(crate::map::Column {
        height: 3,
        offset: 1,
        block_ids: vec![arrow_pavement as u16, wall as u16],
    });
    let mut renderer = test_renderer();
    renderer.sty_file = std::sync::Arc::new(style_with_car_info(13, 32, 64, 20, -14));
    renderer.set_model_physics(vec![handling_of(13)]);
    renderer
        .parked_cars
        .push(traffic_car(128.5, 128.5, 0.25, 0.5, ROAD_DOWN));

    let mut damage = 0;
    let mut abandoned_at = None;
    let mut final_speed = 0.0;
    for tick in 1..=400 {
        renderer.tick_traffic(&map);
        assert!(
            !renderer.parked_cars.is_empty(),
            "the given-up car stands in the world; it does not vanish (tick {tick})"
        );
        let car = &renderer.parked_cars[0];
        damage = car.damage.damage;
        final_speed = car.physics.as_ref().map_or(0.0, |physics| physics.speed());
        if abandoned_at.is_none()
            && car
                .traffic
                .as_ref()
                .is_some_and(|traffic| traffic.abandoned)
        {
            abandoned_at = Some(tick);
        }
    }
    assert!(
        abandoned_at.is_some(),
        "the car that is wedged without progress is given up"
    );
    assert!(
        final_speed < 0.01,
        "the given-up car brakes to a stop: it stands at the speed {final_speed}"
    );
    assert!(
        damage > 0,
        "the car ground against the wall: it took the damage of its crashes"
    );
    // The grind is throttled: without the crash damage cooldown the car
    // takes about +12 damage per tick of the grind - about 2600 by the
    // tick it is given up (the probe of `probe_wall_grind`).
    assert!(
        damage < 1000,
        "the crash damage cooldown throttles the grind: {damage} damage while wedged"
    );
}
