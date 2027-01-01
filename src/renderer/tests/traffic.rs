//! The tests of the traffic: the spawner, the driving and the cap of the cars.

use super::common::*;
use crate::renderer::peds::{
    ped_blocks_move_index, PedKind, PedRng, PED_GRAPHIC_CHARACTER, PED_GRAPHIC_CIVILIAN,
    PED_GRAPHIC_COP, PED_REMAP_ARMY, PED_REMAP_FIREMAN, PED_REMAP_MEDIC, PED_REMAP_ZAIBATSU,
};
use crate::renderer::traffic::arrows::{
    BLOCK_ARROW_DOWN, BLOCK_ARROW_LEFT, BLOCK_ARROW_RED_DOWN, BLOCK_ARROW_RED_LEFT,
    BLOCK_ARROW_RIGHT, BLOCK_ARROW_UP, ROAD_DOWN, ROAD_LEFT, ROAD_RIGHT, ROAD_UP,
};
use crate::renderer::traffic::spawn::TRAFFIC_LANE_OFFSETS;
use crate::renderer::traffic::MAX_TRAFFIC_CARS;
use crate::renderer::*;
use std::collections::HashMap;

/// Traffic cars spawn on roads and drive along them.
#[test]
fn traffic_cars_spawn_and_drive() {
    let map = road_map();
    let mut renderer = traffic_renderer();

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "a traffic car should spawn"
    );
    let car = &renderer.parked_cars[0];
    assert!(
        car.traffic.is_some(),
        "spawned car should have traffic state"
    );
    // The road has the green arrow to the left, so the car drives west.
    assert_eq!(
        car.traffic.as_ref().expect("the traffic state").direction,
        ROAD_LEFT,
        "the car follows the arrow of the road"
    );

    // Tick a few times: the car should drive west (decrease x).
    let initial_x = renderer.parked_cars[0].x;
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    let final_x = renderer.parked_cars[0].x;
    assert!(
        final_x < initial_x,
        "car should have driven west: {} -> {}",
        initial_x,
        final_x
    );
}

/// The traffic car stands on the road.
///
/// The road block is on the level 1, so the top of it is at z = 2.0: a car
/// at z = 1.0 would be drawn under the road blocks and the player would
/// walk through it.
#[test]
fn the_traffic_car_stands_on_the_road() {
    let map = road_map();
    let mut renderer = traffic_renderer();

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "one traffic car spawned"
    );
    let car = &renderer.parked_cars[0];
    assert_eq!(car.z, 2.0, "the car stands on the top of the road block");
    // The car blocks the player: the player is on the same level.
    let positions = vec![(car.x, car.y, car.z)];
    assert!(
        ped_blocks_move_index(&positions, None, car.x, car.y, 2.0).is_some(),
        "the car blocks the player"
    );
}

/// The car the player takes away from its driver is a "proto recycled" car.
///
/// The engine counts the traffic cars in two counters
/// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`).  The
/// car the player took moves to the second one (`Car::MarkProtoRecycled`),
/// but both of them count against the limit of the traffic.
#[test]
fn the_car_of_the_player_counts_against_the_traffic() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    assert_eq!(
        renderer.recycled_car_count(),
        1,
        "the traffic car is a recycled car"
    );
    assert_eq!(renderer.proto_recycled_car_count(), 0);

    // The player takes the car away from its driver.
    assert!(renderer.hijack_car(0, &map), "the car had a driver");

    assert_eq!(
        renderer.recycled_car_count(),
        0,
        "the car is not a traffic car any more"
    );
    assert_eq!(
        renderer.proto_recycled_car_count(),
        1,
        "the car belongs to the player now"
    );
    // Both counters count against the limit of 16 cars.
    assert_eq!(renderer.traffic_car_count(), 1);
}

/// The driver of an emergency vehicle that the player takes is the crew of
/// that vehicle.
///
/// The engine puts a police crew into the police cars
/// (`Police::SpawnCrewInCar`), a firefighter into the fire engine
/// (`Firefighter::Update`) and a paramedic into the ambulance
/// (`AmbulanceTask::SpawnParamedicCrew`); the stolen military vehicles get
/// a driver in the army colours (`char.cpp:1062`).
#[test]
fn the_driver_of_an_emergency_vehicle_is_its_crew() {
    use crate::cars::models;

    let map = road_map();
    // The graphic and the remap of the crew of every emergency vehicle.
    let crews = [
        (models::COPCAR, PED_GRAPHIC_COP, 0u8),
        (models::FIRETRUK, PED_GRAPHIC_CIVILIAN, PED_REMAP_FIREMAN),
        (models::MEDICAR, PED_GRAPHIC_CIVILIAN, PED_REMAP_MEDIC),
        (models::APC, PED_GRAPHIC_COP, PED_REMAP_ARMY),
        (models::EDSELFBI, PED_GRAPHIC_CHARACTER, PED_REMAP_ZAIBATSU),
    ];
    for (model, graphic, remap) in crews {
        let mut renderer = traffic_renderer();
        let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
        car.model = model;
        renderer.parked_cars.push(car);

        assert!(renderer.hijack_car(0, &map), "the car had a driver");

        let ped = renderer
            .peds
            .last()
            .expect("the driver of the car is on the street");
        assert_eq!(ped.graphic, graphic, "the graphic of the crew");
        assert_eq!(ped.remap, remap, "the remap of the crew");
        assert_eq!(
            ped.kind,
            PedKind::Emergency(crate::renderer::peds::emergency_occupant(model).expect("a crew")),
            "the driver is the crew of the vehicle"
        );
    }
}

/// A car appears in the direction the camera looks.
///
/// `TrafficSpawner::MakeTrafficForCurrCamera_5832C0`: when the edges of the
/// view have no road and the owner of the camera moves, the engine spawns a
/// car that drives in the direction the camera looks
/// (`SpawnTrafficCarFacing_583260`).
#[test]
fn a_car_appears_in_the_direction_the_camera_looks() {
    let mut renderer = traffic_renderer();
    // The camera looks to the east: the player faces the east.
    let map = facing_road_map(&renderer);
    // The owner of the camera moves (`Camera::ReturnOwnerVelocity`).
    if let Some(player) = renderer.player.as_mut() {
        player.speed = 0.1;
    }
    // The case 0 of the engine tries all the edges of the view before the
    // car of the camera.
    renderer.traffic_rng = traffic_rng_for_case(0);

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "a traffic car should spawn"
    );
    let car = &renderer.parked_cars[0];
    assert_eq!(
        car.traffic.as_ref().expect("the traffic state").direction,
        ROAD_RIGHT,
        "the car drives in the direction the camera looks"
    );
}

/// The police stop the car that appears in the direction the camera looks.
///
/// `MakeTrafficForCurrCamera_5832C0`: the car of the camera is only spawned
/// when the wanted level is below police 3.
#[test]
fn the_police_stop_the_car_in_the_direction_the_camera_looks() {
    let mut renderer = traffic_renderer();
    let map = facing_road_map(&renderer);
    if let Some(player) = renderer.player.as_mut() {
        player.speed = 0.1;
    }
    renderer.traffic_rng = traffic_rng_for_case(0);
    // The police are after the player (`cop_level_enum::police_3`).
    renderer.set_wanted_level(3);

    assert_eq!(
        tick_until_traffic(&mut renderer, &map, 300),
        0,
        "no car appears in the direction the camera looks"
    );
}

/// The traffic moves on every tick, even when no new car appears.
///
/// The engine's spawner and the driving AI are two separate steps: a car
/// that is already on the road keeps driving while the spawner looks for
/// a place for the next one.
#[test]
fn the_traffic_moves_on_every_tick() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    let initial_x = renderer.parked_cars[0].x;
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    assert!(
        renderer.parked_cars[0].x < initial_x,
        "the car drives west: {} -> {}",
        initial_x,
        renderer.parked_cars[0].x
    );
    assert_eq!(
        renderer.traffic_car_count(),
        1,
        "the traffic did not grow: the counter of the zone is not reached yet"
    );
}

/// The traffic never grows over the cap of the engine's 16 cars.
#[test]
fn the_traffic_never_grows_over_the_cap() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    for i in 0..MAX_TRAFFIC_CARS {
        renderer
            .parked_cars
            .push(traffic_car(108.5 + i as f32, 121.5, 0.45, 0.45, ROAD_LEFT));
    }
    let zone = map.zone_info_at(100, 120);
    assert!(
        !renderer.spawn_traffic(&map, &zone),
        "the spawner refuses to add a 17th car"
    );
    assert_eq!(renderer.traffic_car_count(), MAX_TRAFFIC_CARS);
}

/// The traffic car drives with the physics of its model.
///
/// The engine's traffic AI writes the pedals and the steering wheel of the
/// car and the physics of the car (`CarPhysics`) moves it.
#[test]
fn the_traffic_car_drives_with_the_physics() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    renderer.tick_traffic(&map);
    // The engine of the car needs a few ticks before it moves (the gas
    // pedal of the physics grows step by step).
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    let speed = renderer.parked_cars[0]
        .traffic
        .as_ref()
        .expect("the traffic state")
        .speed;
    assert!(speed > 0.0, "the car drives: the speed is {speed}");

    // The car drives on: the AI keeps it at the speed of the road and the
    // car does not stop.
    for _ in 0..30 {
        renderer.tick_traffic(&map);
        let speed = renderer.parked_cars[0]
            .traffic
            .as_ref()
            .expect("the traffic state")
            .speed;
        assert!(speed > 0.0, "the car keeps driving: the speed is {speed}");
        assert!(
            speed <= 0.2 + 0.001,
            "the car does not drive faster than its own speed: {speed}"
        );
    }
    assert!(
        last_speed(&renderer) > 0.01,
        "the car has a speed of its own"
    );
    assert!(
        renderer.parked_cars[0].x < 108.5,
        "the car drives west: {}",
        renderer.parked_cars[0].x
    );
}

/// The traffic car brakes for the car in front of it.
///
/// The engine's `ScanAheadForObstacles_452060` looks 1.75 and one tile
/// ahead and the car brakes when it finds a car there.
#[test]
fn the_traffic_car_brakes_for_the_car_in_front() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The car in front is one tile ahead of the other one.
    renderer
        .parked_cars
        .push(traffic_car(107.0, 121.5, 0.45, 0.45, ROAD_LEFT));
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    // The first car drives away and the second one brakes for it.
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    let speed = renderer.parked_cars[1]
        .traffic
        .as_ref()
        .expect("the traffic state")
        .speed;
    assert!(speed < 0.02, "the car in the back is slow: {speed}");
}

/// The traffic car brakes for a wreck in its lane instead of driving
/// into it: the engine's probe asks the sprite grid for any colliding
/// sprite (`CarAI::ScanAheadForObstacles_452060`), and a wreck is still
/// a car sprite in the world.
///
/// The style and handling are set so the wreck gets its physics when it
/// is hit, as in the live game - without them the hit alone would stop
/// the traffic car and the test would pass with the defect in place.
#[test]
fn the_traffic_car_brakes_for_a_wreck() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = std::sync::Arc::new(style_with_car_info(13, 32, 64, 20, -14));
    renderer.set_model_physics(vec![handling_of(13)]);
    renderer
        .parked_cars
        .push(traffic_car(107.0, 121.5, 0.45, 0.45, ROAD_LEFT));
    let mut wreck = test_car(104.0, 121.5, 0.45, 0.45);
    wreck.is_wreck = true;
    wreck.enterable = false;
    wreck.damage.damage = crate::cars::damage::DESTROYED_DAMAGE;
    renderer.parked_cars.push(wreck);

    for _ in 0..300 {
        renderer.tick_traffic(&map);
        renderer.move_standing_cars(&map);
    }

    let wreck = &renderer.parked_cars[1];
    assert_eq!(wreck.x, 104.0, "the wreck was not pushed: {}", wreck.x);
    let car = &renderer.parked_cars[0];
    assert!(
        car.x > wreck.x + 0.9,
        "the traffic car stopped behind the wreck: {}",
        car.x
    );
    let speed = car.traffic.as_ref().expect("the traffic state").speed;
    assert!(
        speed < 0.02,
        "the traffic car stands behind the wreck: {speed}"
    );
}

/// The traffic car turns where the road asks for it.
///
/// The arrows of the block in front of the car say where it drives to
/// (`CarAI::TrySetTargetDirectionFromArrows_447D40`).
///
/// The rebuild asks the road network before it turns: the lane the car
/// turns into has to be there (`traffic/ai.rs`, `turn_is_possible`).  The
/// road of the test therefore continues to the east.
#[test]
fn the_traffic_car_turns_where_the_road_asks_for_it() {
    // A road to the north that asks for the right at the tile (100, 118).
    let roads: Vec<(i32, i32, u8)> = (110..125)
        .map(|y| (100, y, BLOCK_ARROW_UP))
        .chain(std::iter::once((100, 118, BLOCK_ARROW_RIGHT)))
        // The road to the east the car turns into.
        .chain([(101, 118, BLOCK_ARROW_RIGHT), (102, 118, BLOCK_ARROW_RIGHT)])
        .collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(100.5, 120.5, 0.45, 0.45, ROAD_UP));

    let initial = renderer.parked_cars[0].rotation;
    for _ in 0..30 {
        renderer.tick_traffic(&map);
    }
    let rotation = renderer.parked_cars[0].rotation;
    assert!(
        rotation < initial - 1.0,
        "the car turns to the right: {initial} -> {rotation}"
    );
}

/// The traffic spawns on all four edges of the view.
///
/// The engine's `SpawnTrafficCar_582480` walks along the four edges of the
/// view, five tiles outside it: a car that comes from the top drives
/// south, one from the bottom north, one from the left east and one from
/// the right west.
#[test]
fn the_traffic_spawns_on_all_four_edges() {
    // The edges of the view of the test renderer: the roads have to lie
    // five tiles outside of them.
    let renderer = traffic_renderer();
    let (min_x, min_y, max_x, max_y) = renderer.view_bounds(2.0);
    let top = min_y.floor() as i32 - 5;
    let bottom = max_y.floor() as i32 + 5;
    let left = min_x.floor() as i32 - 5;
    let right = max_x.floor() as i32 + 5;

    // The roads: a strip of three tiles, so that the rectangle of the car
    // lies on the road.
    let mut roads: Vec<(i32, i32, u8)> = Vec::new();
    for x in 0..256 {
        for y in [top - 1, top, top + 1] {
            roads.push((x, y, BLOCK_ARROW_DOWN));
        }
        for y in [bottom - 1, bottom, bottom + 1] {
            roads.push((x, y, BLOCK_ARROW_UP));
        }
    }
    for y in 0..256 {
        for x in [left - 1, left, left + 1] {
            roads.push((x, y, BLOCK_ARROW_RIGHT));
        }
        for x in [right - 1, right, right + 1] {
            roads.push((x, y, BLOCK_ARROW_LEFT));
        }
    }
    // Every edge has its own map, so the traffic of one edge cannot hide
    // the spawn of another one.
    for (edge, arrows, direction) in [
        ("top", BLOCK_ARROW_DOWN, ROAD_DOWN),
        ("bottom", BLOCK_ARROW_UP, ROAD_UP),
        ("left", BLOCK_ARROW_RIGHT, ROAD_RIGHT),
        ("right", BLOCK_ARROW_LEFT, ROAD_LEFT),
    ] {
        // Only the road of the edge is on the map.
        let edge_roads: Vec<(i32, i32, u8)> = roads
            .iter()
            .copied()
            .filter(|(_, _, a)| *a == arrows)
            .collect();
        let map = traffic_map(&edge_roads);
        let mut renderer = traffic_renderer();
        assert!(
            tick_until_traffic(&mut renderer, &map, 300) > 0,
            "a traffic car spawns at the {} edge",
            edge
        );
        let car = &renderer.parked_cars[0];
        assert_eq!(
            car.traffic.as_ref().expect("the traffic state").direction,
            direction,
            "the car of the {} edge drives in the right direction",
            edge
        );
    }
}

/// The traffic drives in a lane of the road.
///
/// The engine's `GetLaneOffset_5838E0` knows five lanes: two tiles to the
/// left of the middle of the road, one tile to the left, the middle, one
/// tile to the right and two tiles to the right.  The car always stands on
/// a road tile with the arrow of its direction.
#[test]
fn the_traffic_drives_in_a_lane_of_the_road() {
    // A road that is five tiles wide, so that it has all the lanes.
    let mut roads: Vec<(i32, i32, u8)> = Vec::new();
    for x in 0..256 {
        for y in 119..=123 {
            roads.push((x, y, BLOCK_ARROW_LEFT));
        }
    }
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "a traffic car spawned"
    );
    let car = &renderer.parked_cars[0];
    let traffic = car.traffic.as_ref().expect("the traffic state");
    assert!(
        TRAFFIC_LANE_OFFSETS.contains(&traffic.lane_offset),
        "the lane of the car is one of the five lanes: {}",
        traffic.lane_offset
    );
    // The car stands on a road tile with the arrow of its direction.
    let block = map
        .block_at(car.x.floor() as i32, car.y.floor() as i32, 1)
        .expect("the road under the car");
    assert_eq!(
        block.arrows & 0x0f,
        BLOCK_ARROW_LEFT,
        "the car stands on the road it drives on"
    );
}

/// The traffic ignores the red arrows of a road.
///
/// A red arrow is the way a car must *not* drive: the spawner looks at the
/// green arrows only (`EveryTileMatchesArrowType_59DFB0`).
#[test]
fn the_traffic_ignores_the_red_arrows() {
    // A road with a red arrow only: no traffic at all.
    let roads: Vec<(i32, i32, u8)> = (0..256).map(|x| (x, 121, BLOCK_ARROW_RED_LEFT)).collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    assert_eq!(
        tick_until_traffic(&mut renderer, &map, 300),
        0,
        "a road with only red arrows has no traffic"
    );

    // A road with a green and a red arrow: the traffic drives along the
    // green one.
    let roads: Vec<(i32, i32, u8)> = (0..256)
        .map(|x| (x, 121, BLOCK_ARROW_LEFT | BLOCK_ARROW_RED_DOWN))
        .collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "the green arrow of the road is enough for the traffic"
    );
    assert_eq!(
        renderer.parked_cars[0]
            .traffic
            .as_ref()
            .expect("the traffic state")
            .direction,
        ROAD_LEFT,
        "the car follows the green arrow"
    );
}

/// A traffic car that is too far away from the player is gone.
///
/// The engine recycles the cars that no player can see any more; the
/// rebuild takes them out of the world, so they do not block the road and
/// cannot be entered.
#[test]
fn the_traffic_that_is_too_far_away_is_gone() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(200.0, 200.0, 0.45, 0.45, ROAD_LEFT));

    renderer.tick_traffic(&map);
    assert_eq!(
        renderer.parked_cars.len(),
        0,
        "the car that is too far away is gone"
    );
    assert_eq!(
        renderer.take_removed_car_indices(),
        vec![0],
        "the game is told which car was removed"
    );
}

/// The car index of the player shifts when a traffic car is gone.
///
/// The cars are remembered by their index, so the player that sits in a
/// car behind a removed car has to move with it.
#[test]
fn the_car_index_of_the_player_shifts_with_the_traffic() {
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer
        .parked_cars
        .push(traffic_car(50.0, 50.0, 0.45, 0.45, ROAD_LEFT));
    renderer.parked_cars.push(test_car(60.0, 60.0, 0.45, 0.45));
    renderer.set_player(60.0, 60.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    player.set_in_car(true, Some(2));

    // The traffic car in the middle is removed.
    renderer.remove_car(1);

    assert_eq!(
        renderer.player().expect("player").car_index(),
        Some(1),
        "the index of the player moved with the cars"
    );
    assert_eq!(renderer.parked_cars.len(), 2);
    assert_eq!(renderer.take_removed_car_indices(), vec![1]);
}

/// The player that sits in a traffic car comes out when the car is gone.
#[test]
fn the_player_leaves_a_traffic_car_that_is_removed() {
    let mut renderer = test_renderer();
    renderer
        .parked_cars
        .push(traffic_car(50.0, 50.0, 0.45, 0.45, ROAD_LEFT));
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    player.set_in_car(true, Some(0));

    renderer.remove_car(0);

    let player = renderer.player().expect("player");
    assert!(!player.in_car(), "the player is on foot again");
    assert_eq!(player.car_index(), None);
}

/// `pick_traffic_model` uses the police and gang shares of the zone as
/// well as good/bad/average, not only the three ordinary lists.
#[test]
fn traffic_model_selection_includes_police_and_gang_ratios() {
    let mut zone = ZoneInfo::default();
    zone.good_car_ratio = 250;
    zone.bad_car_ratio = 250;
    zone.police_car_ratio = 200;
    zone.gang_car_ratio = 100;
    // The rest (200) goes to average cars.

    fn renderer_with_roll(roll: u32) -> MapRenderer {
        let mut renderer = test_renderer();
        renderer.traffic_models.good = vec![1];
        renderer.traffic_models.bad = vec![2];
        renderer.traffic_models.average = vec![3];
        let seed = (1u32..1_000_000)
            .find(|&seed| {
                let mut probe = PedRng(seed);
                probe.int(1000) == roll
            })
            .expect("a seed for the roll");
        renderer.traffic_rng = PedRng(seed);
        renderer
    }

    assert_eq!(
        renderer_with_roll(249).pick_traffic_model(&zone, None),
        Some(1)
    ); // good
    assert_eq!(
        renderer_with_roll(499).pick_traffic_model(&zone, None),
        Some(2)
    ); // bad
    assert_eq!(
        renderer_with_roll(699).pick_traffic_model(&zone, None),
        Some(crate::renderer::traffic::spawn::POLICE_CAR_MODEL) // police
    );
    assert_eq!(
        renderer_with_roll(799).pick_traffic_model(&zone, None),
        None
    ); // no gang at the player's place: no car
    assert_eq!(
        renderer_with_roll(800).pick_traffic_model(&zone, None),
        Some(3)
    ); // average

    // The car of the gang at the player's place: the zaibatsu of `bil` drive
    // the model 70 with the remap 2 (`SET_GANG_INFO`, reG2
    // `Source/Gang.cpp`).
    let gang = crate::gangs::Gang {
        name: "zaibgang".to_string(),
        remap: 8,
        weapons: [0; 3],
        arrow_colour: 0,
        kill_respect: 1,
        kill_affects_respect: true,
        info_phone: (0.0, 0.0, 0.0),
        car_model: 70,
        car_remap: 2,
        respect: 0,
        kill_reactions: [0; 10],
    };
    assert_eq!(
        renderer_with_roll(799).pick_traffic_model(&zone, Some(&gang)),
        Some(70),
        "the car of the gang at the player's place"
    );
    // A gang without a respect change gives no car at all
    // (`CarManager::SpawnCarOnRoadNetwork_444A70`).
    let quiet = crate::gangs::Gang {
        kill_respect: 0,
        ..gang.clone()
    };
    assert_eq!(
        renderer_with_roll(799).pick_traffic_model(&zone, Some(&quiet)),
        None,
        "a gang without a respect change gives no car"
    );
}

/// The wanted level of the player scales the traffic density.
///
/// `MakeTrafficForCurrCamera_5832C0`: levels 0/1 = 1.0, 3 = 0.6,
/// 2/5 = 0.8, 4/6 = 0.4.
#[test]
fn the_wanted_level_scales_the_traffic_density() {
    use crate::renderer::traffic::spawn::wanted_traffic_scale;
    assert_eq!(wanted_traffic_scale(0), 1.0);
    assert_eq!(wanted_traffic_scale(1), 1.0);
    assert_eq!(wanted_traffic_scale(2), 0.8);
    assert_eq!(wanted_traffic_scale(3), 0.6);
    assert_eq!(wanted_traffic_scale(4), 0.4);
    assert_eq!(wanted_traffic_scale(5), 0.8);
    assert_eq!(wanted_traffic_scale(6), 0.4);
    // `set_wanted_level` clamps to the highest level.
    let mut renderer = test_renderer();
    renderer.set_wanted_level(9);
    assert_eq!(renderer.wanted_level, 6);
}

/// The top speed of a model from `nyc.gci` picks its speed band.
#[test]
fn the_gci_top_speed_picks_the_speed_band() {
    use crate::renderer::traffic::spawn::speed_band;
    let mut renderer = test_renderer();
    renderer.set_model_physics(vec![crate::cars::ModelPhysics {
        model: 13,
        max_speed: 0.38,
        ..Default::default()
    }]);
    let max_speed = renderer.model_physics.max_speed(13).expect("model 13");
    assert_eq!(
        speed_band(max_speed),
        crate::renderer::traffic::spawn::TrafficSpeedBand::Fast
    );
    assert_eq!(renderer.model_physics.max_speed(14), None);
}

/// A gradient slope on the road is not spawnable; a flat road is.
#[test]
fn traffic_does_not_spawn_on_gradient_slope_roads() {
    let mut roads = Vec::new();
    for x in 0..256 {
        roads.push((x, 121, BLOCK_ARROW_LEFT));
    }
    let mut map = traffic_map(&roads);
    let road_block = map
        .blocks
        .iter()
        .position(|b| b.block_type() == BlockType::Road && b.arrows == BLOCK_ARROW_LEFT)
        .expect("the road block");
    let mut renderer = traffic_renderer();
    let zone = ZoneInfo::default();

    // Flat road: a car can spawn.
    renderer.traffic_counter = 100;
    assert!(
        renderer.spawn_traffic(&map, &zone),
        "a flat road has traffic"
    );

    // Gradient slope on every road tile: no traffic.
    map.blocks[road_block].slope_type = 5; // a gradient slope
    let mut renderer = traffic_renderer();
    renderer.traffic_counter = 100;
    assert!(
        !renderer.spawn_traffic(&map, &zone),
        "a gradient road is not spawnable"
    );
}

/// `pick_remap` (`AssignRandomRemap_43A7D0`): `num_remaps` remaps plus
/// one roll restores the sprite's own palette; no remaps always does.
#[test]
fn assign_random_remap_includes_the_no_remap_choice() {
    use crate::renderer::traffic::spawn::pick_remap;

    let remaps = [3u8, 4, 5];
    fn renderer_with_remap_roll(roll: u32, remaps: &[u8]) -> Option<u8> {
        let seed = (1u32..1_000_000)
            .find(|&seed| {
                let mut p = PedRng(seed);
                p.int(remaps.len() as u32 + 1) == roll
            })
            .expect("a seed for the roll");
        let mut rng = PedRng(seed);
        pick_remap(&mut rng, remaps)
    }

    assert_eq!(renderer_with_remap_roll(0, &remaps), Some(3));
    assert_eq!(renderer_with_remap_roll(1, &remaps), Some(4));
    assert_eq!(renderer_with_remap_roll(2, &remaps), Some(5));
    assert_eq!(renderer_with_remap_roll(3, &remaps), None); // own palette
    let mut rng = PedRng(1);
    assert_eq!(pick_remap(&mut rng, &[]), None); // no remaps
}

/// A traffic car has a dummy driver, AI control, a started engine, a
/// random remap or the own palette; a parked car has none of it.
#[test]
fn a_traffic_car_spawns_its_driver_and_ai_state() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.traffic_counter = 100;
    assert!(renderer.spawn_traffic(&map, &ZoneInfo::default()));
    let car = renderer
        .parked_cars
        .iter()
        .find(|c| c.traffic.is_some())
        .expect("a traffic car");
    let traffic = car.traffic.as_ref().expect("traffic");
    assert!(traffic.ai_control);
    assert!(traffic.engine_started);
    assert!(car.is_driven_ai_car());
    let driver = car.driver.clone().expect("a dummy driver");
    assert_eq!(driver.occupation, 4); // dummy_driver_4
    assert!(driver.in_car);
    assert!(driver.driving);
    assert_eq!(driver.target_car_door, 0);
    assert_eq!(driver.health, 100);
    assert_eq!(driver.gang, None, "a civilian driver has no gang");
}

/// The spawn rectangle is rejected when it overlaps a car, a pedestrian,
/// a player, a traffic-light zone or visible area, or has blocked walls.
#[test]
fn spawn_rect_checks_blocked_overlap_zone_and_visibility() {
    use crate::renderer::traffic::spawn::*;

    let rect = SpawnRect::centered(10.5, 10.5, 0.5, 0.5);
    let mut car = test_car(10.5, 10.5, 0.45, 0.45);
    car.z = 2.0;
    assert!(rect_overlaps_cars(rect, 2.0, &[car]));

    let ped = test_ped(10.5, 10.5, 2.0, 0.0);
    assert!(rect_overlaps_peds(rect, 2.0, &[ped], None));
    assert!(rect_overlaps_peds(rect, 2.0, &[], Some((10.5, 10.5, 2.0))));

    let mut map = traffic_map(&[(10, 10, BLOCK_ARROW_LEFT)]);
    map.zones.push(crate::map::GmpZone {
        zone_type: SPAWN_BLOCKED_ZONE_TYPE,
        x: 10,
        y: 10,
        w: 1,
        h: 1,
        name: "traffic light".into(),
    });
    assert!(rect_overlaps_zone(&map, rect, SPAWN_BLOCKED_ZONE_TYPE));

    assert!(rect_visible_to_view(rect, (0.0, 0.0, 11.0, 11.0)));
    assert!(!rect_visible_to_view(rect, (0.0, 0.0, 1.0, 1.0)));

    let plain = traffic_map(&[(10, 10, BLOCK_ARROW_LEFT)]);
    let inside_tile = SpawnRect::centered(10.5, 10.5, 0.4, 0.4);
    assert!(!rect_blocked_by_map(&plain, inside_tile, 1));
    let mut blocked = traffic_map(&[(10, 10, BLOCK_ARROW_LEFT)]);
    // Add a wall on the left face of the block at (10, 10).
    let road_block = blocked
        .blocks
        .iter()
        .position(|b| b.block_type() == BlockType::Road)
        .expect("the road block");
    let left = blocked.blocks[road_block].left | (1u16 << 10);
    blocked.blocks[road_block].left = left;
    // The wall check only rejects when (10,10) is on the rect's left edge.
    let left_rect = SpawnRect::centered(10.5, 10.5, 0.4, 0.4);
    assert!(rect_blocked_by_map(&blocked, left_rect, 1));
}

/// `blocked_direction` prevents a car in that direction from spawning.
#[test]
fn a_blocked_direction_cannot_spawn() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    let view = renderer.view_bounds(2.0);
    assert!(!renderer.try_spawn_traffic(
        &map,
        &ZoneInfo::default(),
        crate::renderer::traffic::spawn::SPAWN_TOP,
        ROAD_DOWN,
        ROAD_DOWN,
        0,
        view,
        None
    ));
}

/// `mSpawnBlock` stops new traffic.
#[test]
fn spawn_block_temporarily_prevents_traffic() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.traffic_counter = 100;
    renderer.spawn_block = 1;
    assert!(!renderer.spawn_traffic(&map, &ZoneInfo::default()));

    renderer.traffic_counter = 100;
    renderer.spawn_block = 0;
    assert!(renderer.spawn_traffic(&map, &ZoneInfo::default()));
}

/// The cap is on traffic cars, not on parked cars.
#[test]
fn parked_cars_do_not_count_against_the_traffic_cap() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(test_car(200.0, 200.0, 0.45, 0.45));
    renderer.traffic_counter = 100;
    assert!(renderer.spawn_traffic(&map, &ZoneInfo::default()));
}

/// Removing one traffic car leaves room under the cap again.
#[test]
fn removing_traffic_makes_room_under_the_cap() {
    let mut renderer = traffic_renderer();
    for i in 0..MAX_TRAFFIC_CARS {
        renderer
            .parked_cars
            .push(traffic_car(108.5 + i as f32, 121.5, 0.45, 0.45, ROAD_LEFT));
    }
    assert_eq!(renderer.traffic_car_count(), MAX_TRAFFIC_CARS);
    let index = renderer
        .parked_cars
        .iter()
        .position(|car| car.traffic.is_some())
        .expect("a traffic car");
    renderer.remove_car(index);
    assert_eq!(renderer.traffic_car_count(), MAX_TRAFFIC_CARS - 1);
}

/// The traffic keeps its lane and drives slowly.
///
/// The direction assist of the engine (`bFlag10`) limits the speed of a car
/// that drives on an arrowed road to 0.06 tiles per tick
/// (`ScanAheadForObstacles_452060`).  The rebuild keeps the assist on (see
/// `direction_assist_is_over` in `traffic/ai.rs`), so the traffic stays in
/// its lane instead of driving at the top speed of its model.
#[test]
fn the_traffic_keeps_its_lane() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The car drives west in the middle of the lane of the road.
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);

    for _ in 0..60 {
        renderer.tick_traffic(&map);
        let car = &renderer.parked_cars[0];
        let traffic = car.traffic.as_ref().expect("the traffic state");
        assert!(
            traffic.direction_assist,
            "the direction assist is on while the car drives on the arrowed road"
        );
        assert!(
            traffic.arrow_ahead,
            "the block under the car carries the arrow of the way it drives"
        );
        let physics = car.physics.as_ref().expect("the physics of the car");
        assert!(
            physics.speed() <= 0.07,
            "the car drives at the slow speed of the engine: {}",
            physics.speed()
        );
        // The lane is the part of the tile between 0.4 and 0.6; the car may
        // be a little outside of it while the lane keeping corrects it.
        let offset = car.y - car.y.floor();
        assert!(
            (0.3..0.7).contains(&offset),
            "the car stays in its lane: {}",
            offset
        );
    }
    // The car drove west.
    assert!(
        renderer.parked_cars[0].x < 108.5,
        "the car drives west: {}",
        renderer.parked_cars[0].x
    );
}

/// The traffic of a road without an arrow in its direction of travel drives
/// at the speed it wants.
///
/// The engine clears its direction assist (`bFlag10`) in
/// `FollowRoadDirection_44A1F0`, so the car is not limited to the slow
/// speed of the arrowed road.
#[test]
fn the_traffic_without_an_arrow_drives_at_its_wanted_speed() {
    // A road without any arrow.
    let roads: Vec<(i32, i32, u8)> = (0..256).map(|x| (x, 121, 0)).collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);

    for _ in 0..120 {
        renderer.tick_traffic(&map);
    }
    let car = &renderer.parked_cars[0];
    let traffic = car.traffic.as_ref().expect("the traffic state");
    assert!(
        !traffic.direction_assist,
        "the direction assist is off without an arrow"
    );
    let physics = car.physics.as_ref().expect("the physics of the car");
    assert!(
        physics.speed() > 0.07,
        "the car drives faster than on an arrowed road: {}",
        physics.speed()
    );
}

/// The traffic of the real map drives in its lanes.
///
/// The test drives the traffic of `wil.gmp` for 600 ticks and counts the
/// cars that leave the road and the cars that stand still.  The cars of the
/// engine keep to the lane of the road and drive on, so the rebuild has to
/// do the same: a car that leaves the road drives over the pavement and
/// crashes into the map, and a car that stands still blocks the traffic
/// behind it.
#[test]
fn the_traffic_of_the_real_map_keeps_to_its_lanes() {
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp should parse");
    let sty_data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    let sty = crate::sty::StyFile::parse(&sty_data).expect("wil.sty should parse");
    let pal = sty.extract_palette_data();
    let mut renderer = MapRenderer::new(sty, pal).expect("the renderer");
    if let Ok(gci) = std::fs::read(crate::test_data::data_file("nyc.gci")) {
        let mut physics = crate::cars::parse_gci(&gci).expect("nyc.gci");
        crate::cars::convert_mass(&mut physics);
        renderer.set_model_physics(physics);
    }
    if let Some(graph) = crate::map::parse_route_graph(&gmp_data) {
        renderer.set_route_graph(graph);
    }
    renderer.screen_rect = ped_screen();
    // The player stands on a road with traffic, so that the cars drive
    // around it.
    let mut placed = false;
    'outer: for y in 0..256i32 {
        for x in 0..256i32 {
            if map.zone_info_at(x, y).car_density == 0 {
                continue;
            }
            let Some((level, block)) = map.highest_block_at(x, y) else {
                continue;
            };
            if block.block_type() != BlockType::Road {
                continue;
            }
            renderer.set_player(
                x as f32 + 0.5,
                y as f32 + 0.5,
                level as f32 + 1.0,
                0.0,
                jumping_player_sprites(),
                Some(&map),
            );
            placed = true;
            break 'outer;
        }
    }
    assert!(placed, "a road with traffic");

    let mut cars_seen = 0usize;
    let mut off_road = 0usize;
    let mut fast = 0usize;
    let mut off_road_cars = std::collections::HashSet::new();
    let mut stuck_cars = std::collections::HashSet::new();
    let mut slow_ticks: HashMap<usize, u32> = HashMap::new();
    // The cars that drive in the wrong lane.
    let mut lane_error: HashMap<usize, f32> = HashMap::new();
    for _ in 0..600 {
        renderer.tick_traffic(&map);
        for (index, car) in renderer.parked_cars.iter().enumerate() {
            let Some(traffic) = car.traffic.as_ref() else {
                continue;
            };
            cars_seen += 1;
            let speed = traffic.speed;
            if speed < 0.005 {
                let ticks = slow_ticks.entry(index).or_insert(0);
                *ticks += 1;
                if *ticks > 60 {
                    stuck_cars.insert(index);
                }
            } else {
                slow_ticks.insert(index, 0);
            }
            if speed > 0.07 {
                fast += 1;
            }
            // The block under the wheels of the car: the road it drives on.
            let bx = car.x.floor() as i32;
            let by = car.y.floor() as i32;
            let level = car.z.floor() as i32 - 1;
            let on_road = map
                .block_at(bx, by, level)
                .map_or(false, |b| b.block_type() == BlockType::Road);
            if !on_road {
                off_road += 1;
                off_road_cars.insert(index);
            }
            // The distance of the car from the middle of its lane.  A car
            // that turns is not in a lane.
            if speed > 0.03 && !traffic.turning {
                let off = match traffic.direction {
                    1 | 2 => car.x - car.x.floor(),
                    _ => car.y - car.y.floor(),
                };
                let error = lane_error.entry(index).or_insert(0.0);
                *error = error.max((off - 0.5).abs());
            }
        }
    }
    assert!(cars_seen > 100, "the traffic drives: {cars_seen} car ticks");
    assert!(
        fast * 100 < cars_seen,
        "the cars keep the speed of the engine: {fast} of {cars_seen} car ticks are too fast"
    );
    assert!(
        stuck_cars.is_empty(),
        "no car stands still: {:?}",
        stuck_cars
    );
    assert!(
        off_road * 100 < cars_seen,
        "the cars keep to the road: {off_road} of {cars_seen} car ticks are off the road ({:?} cars)",
        off_road_cars
    );
    // The cars drive in the middle of their lane (the part of the tile
    // between 0.4 and 0.6).
    let wrong_lane = lane_error.values().filter(|error| **error > 0.2).count();
    assert!(
        wrong_lane * 10 <= lane_error.len(),
        "the cars keep to their lane: {wrong_lane} of {} cars drive in the wrong lane",
        lane_error.len()
    );
}

/// The traffic brakes for the car of the player.
///
/// The engine asks the sprite grid for the cars in the way
/// (`ScanAheadForObstacles_452060`), and the car of the player is a car in
/// the road, also when the player took it from its driver.
#[test]
fn the_traffic_brakes_for_the_car_of_the_player() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The car of the player stands in the road, a traffic car drives west
    // behind it.
    let mut player_car = traffic_car(106.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    player_car.z = 2.0;
    player_car.traffic = None;
    player_car.hijacked = true;
    renderer.parked_cars.push(player_car);
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    renderer.set_player(106.5, 121.5, 2.0, 270.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    let mut fastest: f32 = 0.0;
    for _ in 0..60 {
        renderer.tick_traffic(&map);
        let physics = renderer.parked_cars[1]
            .physics
            .as_ref()
            .expect("the physics of the traffic car");
        fastest = fastest.max(physics.speed());
    }
    assert!(
        fastest < 0.02,
        "the traffic car brakes for the car of the player: {fastest}"
    );
}

/// The reaction of the traffic AI to a collision with the car of the
/// player (`CarAI::ManageCollisions_452A20`): the car takes its foot off
/// the pedals and leaves the steering wheel alone, instead of pressing
/// into the car of the player.
#[test]
fn a_traffic_car_gives_way_to_the_car_of_the_player() {
    let mut state = crate::renderer::traffic::TrafficState::new(ROAD_DOWN, 0.2, 0.0);
    state.collided_with_car = Some(7);
    state.seeking_road = true;
    state.reversing = true;
    let mut physics = test_car_physics();
    physics.place(10.0, 10.0, 0.0);
    let obstacles = [crate::renderer::traffic::ai::Obstacle {
        x: 11.0,
        y: 10.0,
        z: 2.0,
        half_w: 0.45,
        half_h: 0.45,
        is_car: true,
        car_index: Some(7),
        angle: 0.0,
    }];
    let mut input = crate::renderer::traffic::ai::TrafficInputs {
        forward_gas: true,
        foot_brake: true,
        turn_direction: 1,
        ..crate::renderer::traffic::ai::TrafficInputs::none()
    };
    crate::renderer::traffic::ai::manage_collisions(
        &mut state,
        &physics,
        &obstacles,
        Some(7),
        &mut input,
    );
    assert!(
        !input.forward_gas && !input.backward_gas && !input.foot_brake && !input.coasting,
        "the pedals are off: {input:?}"
    );
    assert_eq!(input.turn_direction, 0, "the steering wheel is left alone");
    assert_eq!(state.collided_with_car, None, "the reaction is consumed");
    assert!(
        !state.seeking_road && !state.reversing,
        "the road-seeking is cleared"
    );
}

/// Against another car the traffic AI steers away from it and drives on;
/// after twenty stopped ticks it tries the other way around
/// (`CarAI::ManageCollisions_452A20` by `CarAI::mStoppedTimer`).
#[test]
fn a_traffic_car_steers_around_the_car_it_hit() {
    // The other car is on the left of this car (heading south, the other
    // car to the east): steering away is a turn to the right (-1).
    let run = |stopped_ticks: u32| {
        let mut state = crate::renderer::traffic::TrafficState::new(ROAD_DOWN, 0.2, 0.0);
        state.collided_with_car = Some(7);
        state.stopped_ticks = stopped_ticks;
        let mut physics = test_car_physics();
        physics.place(10.0, 10.0, 0.0);
        let obstacles = [crate::renderer::traffic::ai::Obstacle {
            x: 11.0,
            y: 10.0,
            z: 2.0,
            half_w: 0.45,
            half_h: 0.45,
            is_car: true,
            car_index: Some(7),
            angle: 0.0,
        }];
        let mut input = crate::renderer::traffic::ai::TrafficInputs::none();
        crate::renderer::traffic::ai::manage_collisions(
            &mut state, &physics, &obstacles, None, &mut input,
        );
        input
    };
    let input = run(10);
    assert_eq!(input.turn_direction, -1, "steers away from the other car");
    assert!(input.forward_gas, "drives around it");
    let input = run(30);
    assert_eq!(
        input.turn_direction, 1,
        "after twenty stopped ticks it tries the other side"
    );
    assert!(input.forward_gas);
    let input = run(0);
    assert_eq!(
        input.turn_direction, 0,
        "while still moving it does not steer around"
    );
    assert!(!input.forward_gas);
    let input = run(20);
    assert_eq!(
        input.turn_direction, 0,
        "at twenty ticks it stands and waits"
    );
    assert!(!input.forward_gas);
}

/// A car of a pursuit drives aggressively
/// (`CarAI::mBf24.bDriveAggressively`): against the car of the player it
/// steers away and accelerates instead of giving way
/// (`CarAI::ManageCollisions_452A20`).
#[test]
fn a_pursuing_car_does_not_give_way_to_the_car_of_the_player() {
    let mut state = crate::renderer::traffic::TrafficState::new(ROAD_DOWN, 0.2, 0.0);
    state.collided_with_car = Some(7);
    state.pursuit = Some(crate::renderer::traffic::PursuitTask {
        target: (20.0, 10.0, 2.0),
        crew: crate::renderer::traffic::CrewKind::Police,
        crew_out: false,
        route_dest: None,
    });
    let mut physics = test_car_physics();
    physics.place(10.0, 10.0, 0.0);
    let obstacles = [crate::renderer::traffic::ai::Obstacle {
        x: 11.0,
        y: 10.0,
        z: 2.0,
        half_w: 0.45,
        half_h: 0.45,
        is_car: true,
        car_index: Some(7),
        angle: 0.0,
    }];
    let mut input = crate::renderer::traffic::ai::TrafficInputs::none();
    crate::renderer::traffic::ai::manage_collisions(
        &mut state,
        &physics,
        &obstacles,
        Some(7),
        &mut input,
    );
    assert_eq!(
        input.turn_direction, -1,
        "steers away from the car of the player"
    );
    assert!(input.forward_gas, "and drives on");
}

/// A traffic car that drives into the car ahead remembers the collision
/// (`mBf24.bCollidedWithCar`) and its AI reacts on the next tick
/// (`CarAI::ManageCollisions_452A20`) instead of pressing into it.
#[test]
fn a_traffic_car_reacts_to_the_car_it_drives_into() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The leader, westmost, and the follower right behind it.
    renderer
        .parked_cars
        .push(traffic_car(100.5, 121.5, 0.45, 0.45, ROAD_LEFT));
    renderer
        .parked_cars
        .push(traffic_car(101.5, 121.5, 0.45, 0.45, ROAD_LEFT));
    // Both cars get their physics.
    renderer.tick_traffic(&map);
    // The follower comes at the leader with speed: the probes brake it,
    // but not in time to stop behind it.
    renderer.parked_cars[1]
        .physics
        .as_mut()
        .expect("the physics of the follower")
        .linvel = (-0.3, 0.0);
    let mut collided = false;
    for _ in 0..120 {
        renderer.tick_traffic(&map);
        if renderer.parked_cars[1]
            .traffic
            .as_ref()
            .expect("the traffic of the follower")
            .collided_with_car
            == Some(0)
        {
            collided = true;
            break;
        }
    }
    assert!(collided, "the follower crashes into the leader");
    // On the next tick the AI consumes the reaction.
    renderer.tick_traffic(&map);
    assert_eq!(
        renderer.parked_cars[1]
            .traffic
            .as_ref()
            .expect("the traffic of the follower")
            .collided_with_car,
        None,
        "the reaction is consumed on the next tick"
    );
}

/// The cars of the traffic come from the recycle list of the style
/// (`CarManager::DistributeCarsByRating` over
/// `gtx_0x106C::IsCarModelInRecycleList_5AB380`): the Zaibatsu Z-type
/// (model 70) is not on the list of `ste`, so it never appears as a
/// civilian car with a random remap - only as the black car of its gang
/// (its `mGangCarRemap`).
#[test]
fn the_gang_cars_are_not_in_the_recycle_list_of_the_traffic() {
    let data = std::fs::read(crate::test_data::data_file("ste.sty")).unwrap();
    let sty = crate::sty::StyFile::parse(&data).unwrap();
    let recycle = sty.car_recycling_info().expect("the RECY chunk of ste");
    let models = crate::renderer::traffic::TrafficModels::new(&sty);
    assert!(
        !recycle.contains(&70),
        "the Z-type is not recycled in ste: {recycle:?}"
    );
    for list in [&models.good, &models.average, &models.bad] {
        assert!(
            !list.contains(&70),
            "no civilian Z-type in the traffic lists: {list:?}"
        );
        assert!(
            list.iter().all(|model| recycle.contains(model)),
            "only recycled models are listed: {list:?}"
        );
    }
}
