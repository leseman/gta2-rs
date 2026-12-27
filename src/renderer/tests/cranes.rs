//! The tests of the cranes of the level scripts.

use super::common::*;
use crate::renderer::*;
use crate::scr::{
    ScrConveyor, ScrCrane, ScrCranePowerup, ScrCraneTarget, ScrCrusher, ScrDestructor, ScrGenerator,
};

/// Two cranes of a pair whose bases overlap must never hook the same car
/// at once: the engine unlinks the car from the grid when the first crane
/// hooks it (`Crane::HookPickupCar_47EF80`), so the second crane's target
/// goes invalid and it stays away.  (Reported from the ste pair at
/// (191.5, 228.5) / (195.5, 224.5): the car stayed in the air while the
/// crane carried another one.)
#[test]
fn two_cranes_of_a_pair_do_not_hook_the_same_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // The ste geometry, scaled to the test map: the mode 1 crane at
    // (128.5, 128.5), its crushed-car partner at (132.5, 124.5) naming it
    // home.  The crushed car stands in the overlap of the two bases, nearer
    // to the partner: both cranes target it, the partner hooks it first.
    let mut first = crane_decl(0, 128.5, 128.5, 0.0, Some((130.5, 126.5, 90.0, false)));
    let mut second = crane_decl(1, 132.5, 124.5, 270.0, Some((132.5, 121.5, 270.0, true)));
    second.home_crane = Some(0);
    first.index = 0;
    renderer.set_cranes(&[first, second], None, &[], &[], &[], &[], &map);
    let mut car = test_car(130.5, 125.5, 0.25, 0.5);
    car.engine_status = crate::cars::engine::EngineStatus::Crushed;
    renderer.parked_cars.push(car);
    // A driving car passes the bases: a car with a driver is never hooked.
    let mut driven = test_car(129.5, 130.5, 0.25, 0.5);
    driven.traffic = Some(crate::renderer::traffic::TrafficState::new(
        crate::renderer::traffic::arrows::ROAD_DOWN,
        2.0,
        0.0,
    ));
    driven.kind = CarKind::Recycled;
    renderer.parked_cars.push(driven);

    for _ in 0..TICKS {
        renderer.tick_world(&map, 0.05, true);
        for (index, crane) in renderer.cranes.iter().enumerate() {
            if let Some(car_index) = crane.hooked {
                assert_eq!(
                    renderer.parked_cars[car_index].on_crane_hook,
                    Some(index),
                    "the car on the hook of crane {index} is flagged by it"
                );
            }
        }
        let hooked: Vec<usize> = renderer
            .cranes
            .iter()
            .filter_map(|crane| crane.hooked)
            .collect();
        assert!(
            hooked.len()
                == hooked
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len(),
            "no car is hooked by two cranes at once: {hooked:?}"
        );
        assert_eq!(
            renderer.parked_cars[1].on_crane_hook, None,
            "the driven car is never hooked"
        );
    }
    // The crushed car ends the carry at one of the targets, on the ground,
    // with no crane still claiming it.
    let car = &renderer.parked_cars[0];
    assert_eq!(car.on_crane_hook, None, "no crane claims the car");
    assert!(
        renderer.cranes.iter().all(|crane| crane.hooked.is_none()),
        "no crane carries a car at the end"
    );
    assert!(
        (car.z - 2.0).abs() < 0.01,
        "the car stands on the ground: z = {}",
        car.z
    );
    let at_first = (car.x - 130.5).abs() < 0.05 && (car.y - 126.5).abs() < 0.05;
    let at_second = (car.x - 132.5).abs() < 0.05 && (car.y - 121.5).abs() < 0.05;
    assert!(
        at_first || at_second,
        "the car stands at a crane target: ({}, {})",
        car.x,
        car.y
    );
}

/// A car that stands in the water and does not move sinks and goes under
/// (`Car::ManageDrowning_43E560` -> `DestroyWhileSinking_43DD60`): the
/// crane at (197.5, 245.5) of `ste` drops its car in the water in the
/// original only under a mission; a car over the water never floats.
#[test]
fn a_car_in_the_water_sinks() {
    // The water check reads the tile groups of the style file.
    if std::fs::read(crate::test_data::data_file("wil.sty")).is_err() {
        return;
    }
    let mut pool: Vec<(i32, i32)> = Vec::new();
    for y in 126..132 {
        for x in 126..132 {
            pool.push((x, y));
        }
    }
    let map = pool_map(&pool);
    let mut renderer = test_renderer_with_sty();
    // Only the water the map animates counts (`Sprite::IsOnWater`).
    renderer.set_tile_animations(&water_animation());
    let mut car = test_car(128.5, 128.5, 0.25, 0.5);
    let mut physics = test_car_physics();
    physics.place(128.5, 128.5, 0.0);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);
    for _ in 0..400 {
        renderer.tick_world(&map, 0.05, true);
    }
    let car = &renderer.parked_cars[0];
    assert!(
        car.scale <= 0.01 || car.z < -50.0,
        "the car went under: scale = {}, z = {}",
        car.scale,
        car.z
    );
}

/// A car on the spot of a crusher is crushed: the side pistons close and
/// set the car off, the top and bottom pistons close and mark the engine
/// crushed (`Crusher::Service_488350`).
#[test]
fn a_crusher_crushes_the_car_on_its_spot() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_crushers(&[ScrCrusher { x: 128.5, y: 128.5 }], &map);
    let mut car = test_car(128.5, 128.5, 0.25, 0.5);
    let mut physics = test_car_physics();
    physics.place(128.5, 128.5, 0.0);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);

    // The crusher takes the car on the first tick.
    renderer.tick_world(&map, 0.05, true);
    assert!(
        renderer.crushers[0].car == Some(0),
        "the crusher took the car on its spot"
    );
    // Run until the cycle ends: crushed, and the crusher idle again.
    for _ in 0..800 {
        renderer.tick_world(&map, 0.05, true);
        if renderer.crushers[0].car.is_none() {
            break;
        }
    }
    let car = &renderer.parked_cars[0];
    assert_eq!(
        car.engine_status,
        crate::cars::engine::EngineStatus::Crushed,
        "the engine of the car is crushed"
    );
    assert!(
        car.damage.is_destroyed(),
        "the car went off under the pistons"
    );
    assert!(
        car.scale < 1.0,
        "the pistons shrunk the picture: {}",
        car.scale
    );
    assert!(
        renderer.crushers[0].car.is_none(),
        "the crusher is idle again"
    );
    assert_eq!(
        renderer.crushers[0].state,
        crate::renderer::crushers::CrusherState::Idle
    );
}

/// The yard flow of the ste pair: the mode 1 crane drops the car on the
/// crusher, the crusher crushes it, and the crushed-car crane takes it to
/// the second target.
#[test]
fn the_yard_crushes_and_clears_a_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // The ste geometry shifted by (-63.5, -100.5): crane bp441 at
    // (128.0, 128.0), its target and the crusher at (130.0, 126.0); the
    // partner bp442 at (132.0, 124.0) with the second target (132.0, 121.0).
    let mut first = crane_decl(0, 128.0, 128.0, 200.0, Some((130.0, 126.0, 180.0, false)));
    let mut second = crane_decl(1, 132.0, 124.0, 180.0, Some((132.0, 121.0, 270.0, true)));
    second.home_crane = Some(0);
    first.index = 0;
    renderer.set_cranes(&[first, second], None, &[], &[], &[], &[], &map);
    renderer.set_crushers(&[ScrCrusher { x: 130.0, y: 126.0 }], &map);
    renderer.parked_cars.push(test_car(128.0, 130.5, 0.25, 0.5));

    let mut crushed_at: Option<usize> = None;
    for tick in 0..2500 {
        renderer.tick_world(&map, 0.05, true);
        let car = &renderer.parked_cars[0];
        if car.engine_status == crate::cars::engine::EngineStatus::Crushed && crushed_at.is_none() {
            crushed_at = Some(tick);
        }
        if car.engine_status == crate::cars::engine::EngineStatus::Crushed
            && car.on_crane_hook.is_none()
            && renderer.cranes.iter().all(|crane| crane.hooked.is_none())
            && (car.x - 132.0).abs() < 0.05
            && (car.y - 121.0).abs() < 0.05
        {
            break;
        }
    }
    assert!(crushed_at.is_some(), "the crusher crushed the car");
    let car = &renderer.parked_cars[0];
    assert!(
        (car.x - 132.0).abs() < 0.05 && (car.y - 121.0).abs() < 0.05,
        "the crushed car stands at the second target: ({}, {})",
        car.x,
        car.y
    );
    assert_eq!(car.on_crane_hook, None, "no crane carries the car");
    assert!((car.z - 2.0).abs() < 0.01, "the car stands on the ground");
    assert!(car.scale < 1.0, "the crusher shrunk the car: {}", car.scale);
}

/// A car without a physics body on a conveyor belt is carried away: the
/// belt gives it a body (`Car::SetupCarPhysicsAndSpriteBindingWithTrailer`)
/// and pushes it along (`CarPhysics::ApplyConveyorPush`).  The crushed
/// cars the cranes drop on the belts stand still long enough to lose
/// their physics (`move_standing_cars`) and were left sitting on the belt
/// - and then offered to the crane again.
#[test]
fn a_conveyor_carries_a_car_without_physics() {
    if std::fs::read(crate::test_data::data_file("wil.sty")).is_err() {
        return;
    }
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_model_physics(vec![handling_of(13)]);
    let belt = ScrConveyor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 13.0,
        speed_x: 0,
        speed_y: 1,
    };
    renderer.set_cranes(&[], None, &[], &[], &[belt], &[], &map);
    // No physics: the car stands on the belt like a dropped crushed car.
    let car = test_car(128.5, 128.5, 0.25, 0.5);
    assert!(car.physics.is_none());
    renderer.parked_cars.push(car);
    tick_until(&mut renderer, &map, |renderer| {
        renderer.parked_cars[0].y > 129.5
    });
    assert!(
        renderer.parked_cars[0].y > 129.5,
        "the belt carried the physicless car south: y = {}",
        renderer.parked_cars[0].y
    );
}

/// A driverless car at a destructor despawns (`Car::OnObjectTouched`:
/// `DespawnSoon`); a driven car does not.
#[test]
fn a_destructor_takes_the_driverless_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let destructors = [ScrDestructor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 1.0,
    }];
    renderer.set_destructors(&destructors, &map);
    // The driverless car on the spot.
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    // A driven car on the same spot.
    let mut driven = test_car(128.5, 128.5, 0.25, 0.5);
    driven.traffic = Some(crate::renderer::traffic::TrafficState::new(
        crate::renderer::traffic::arrows::ROAD_DOWN,
        2.0,
        0.0,
    ));
    driven.kind = CarKind::Recycled;
    renderer.parked_cars.push(driven);

    for _ in 0..10 {
        renderer.tick_world(&map, 0.05, true);
    }
    let car = &renderer.parked_cars[0];
    assert!(
        car.scale == 0.0 && car.z == -100.0,
        "the driverless car despawned: scale {}, z {}",
        car.scale,
        car.z
    );
    let driven = &renderer.parked_cars[1];
    assert!(
        driven.scale == 1.0 && driven.z == 2.0,
        "the driven car stays: scale {}, z {}",
        driven.scale,
        driven.z
    );
}

/// The belt displaces a car by exactly its step per tick and never speeds
/// it up: the engine adds the conveyor velocity for the movement of the
/// tick only (`Field40Add`/`Field40Subtract`), so a car on the belt moves
/// at a sixty-fourth of a tile per tick, however long it rides.
#[test]
fn a_conveyor_moves_a_car_at_its_step_not_faster() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let belt = ScrConveyor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 13.0,
        speed_x: 0,
        speed_y: 1,
    };
    renderer.set_cranes(&[], None, &[], &[], &[belt], &[], &map);
    let mut car = test_car(128.5, 128.5, 0.25, 0.5);
    let mut physics = test_car_physics();
    physics.place(128.5, 128.5, 0.0);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);
    // Ride a while, then measure the displacement over a fixed run:
    // 127 calls at a tick and a half are about 190 logic ticks, and the
    // belt step is a sixty-fourth of a tile: just under three tiles.
    for _ in 0..150 {
        renderer.tick_world(&map, 0.05, true);
    }
    let y0 = renderer.parked_cars[0].y;
    for _ in 0..127 {
        renderer.tick_world(&map, 0.05, true);
    }
    let dy = renderer.parked_cars[0].y - y0;
    assert!(
        (2.2..=3.8).contains(&dy),
        "the belt displaced the car by about three tiles in 190 ticks: {dy}"
    );
}

/// The player on foot is carried by the belt (`Char::OnObjectTouched` of
/// the conveyor: the displacement is added to his movement).
#[test]
fn a_conveyor_carries_the_player_on_foot() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let belt = ScrConveyor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 13.0,
        size_y: 1.0,
        speed_x: 1,
        speed_y: 0,
    };
    renderer.set_cranes(&[], None, &[], &[], &[belt], &[], &map);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    let player = renderer.player().expect("the player");
    assert!(
        player.x > 129.5 && player.x < 132.0,
        "the belt carried the player east: x = {}",
        player.x
    );
    assert!(!player.is_dead(), "the player is alive on the belt");
}

/// The peds on foot are carried by the belt like the player.
#[test]
fn a_conveyor_carries_a_ped_on_foot() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let belt = ScrConveyor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 13.0,
        speed_x: 0,
        speed_y: 1,
    };
    renderer.set_cranes(&[], None, &[], &[], &[belt], &[], &map);
    let mut ped = test_ped(128.5, 128.5, 2.0, 0.0);
    ped.state = 7; // standing still: only the belt moves him
    ped.timer = 100_000;
    renderer.peds.push(ped);
    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    let ped = renderer
        .peds
        .iter()
        .find(|ped| ped.health > 0)
        .expect("the ped");
    assert!(
        ped.y > 129.5 && ped.y < 132.0,
        "the belt carried the ped south: y = {}",
        ped.y
    );
}

/// The pickups the generators spawn inside the yard ride the belt out
/// (`Object::HandleCollisionWithObject` of the conveyor), and the
/// destructor at the end of the belt deallocates them
/// (`mDestroyedByDestructor` of their templates).
#[test]
fn a_pickup_rides_the_belt_and_the_destructor_takes_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let belt = ScrConveyor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 13.0,
        speed_x: 0,
        speed_y: 1,
    };
    renderer.set_cranes(&[], None, &[], &[], &[belt], &[], &map);
    let destructors = [ScrDestructor {
        x: 128.5,
        y: 134.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 1.0,
    }];
    renderer.set_destructors(&destructors, &map);
    // A grenade pickup (model 202) on the belt, as a generator spawns it.
    let mut grenade = test_script_object(202, 128.5, 128.5);
    grenade.z = 2.0;
    renderer.script_objects.push(grenade);

    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    let pickup = renderer
        .script_objects
        .iter()
        .find(|object| object.model == 202)
        .expect("the pickup rides the belt");
    assert!(
        pickup.y > 129.5,
        "the belt carried the pickup south: y = {}",
        pickup.y
    );
    // Ride to the end: the destructor deallocates the pickup.
    for _ in 0..2000 {
        renderer.tick_world(&map, 0.05, true);
        if !renderer
            .script_objects
            .iter()
            .any(|object| object.model == 202)
        {
            break;
        }
    }
    assert!(
        !renderer
            .script_objects
            .iter()
            .any(|object| object.model == 202),
        "the destructor took the pickup at the end of the belt"
    );
}

/// A char on foot at a destructor dies (`Char::OnObjectTouched`:
/// `get_ped()->Kill()`): the player who rides a belt to its end, and the
/// peds of the yard.
#[test]
fn a_destructor_kills_the_player_and_the_peds_on_foot() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let destructors = [ScrDestructor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 2.0,
        size_y: 2.0,
    }];
    renderer.set_destructors(&destructors, &map);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    let mut ped = test_ped(129.0, 128.5, 2.0, 0.0);
    ped.state = 7;
    ped.timer = 100_000;
    renderer.peds.push(ped);
    for _ in 0..10 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert!(
        renderer.player().expect("the player").is_dead(),
        "the player died at the destructor"
    );
    assert!(
        renderer.peds.iter().any(|ped| ped.dead_timer > 0),
        "the ped died at the destructor"
    );
}

/// Walking into an idle crusher does not kill the player: the pistons
/// only move for a car on the spot, and there is no car.  (What kills in
/// the yard is the destructor at the end of a belt, and the explosion
/// when a car goes off under the pistons with somebody inside.)
#[test]
fn walking_into_an_idle_crusher_does_not_kill() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_crushers(&[ScrCrusher { x: 128.5, y: 128.5 }], &map);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert!(
        !renderer.player().expect("the player").is_dead(),
        "the player stands in the idle crusher unharmed"
    );
    assert_eq!(
        renderer.crushers[0].state,
        crate::renderer::crushers::CrusherState::Idle,
        "the crusher never woke without a car"
    );
}

/// A crane declaration for the tests: the kind, the index of its base
/// pointer, the place, the home rotation and the target
/// (place, rotation, whether it is the second target).
fn crane_decl(
    index: usize,
    x: f32,
    y: f32,
    home_rot: f32,
    target: Option<(f32, f32, f32, bool)>,
) -> ScrCrane {
    ScrCrane {
        kind: crate::scr::SCRCMD_CRANE_TARGET_DEC,
        index,
        x,
        y,
        home_rotation_deg: home_rot,
        home_crane: None,
        target: target.map(|(tx, ty, trot, second)| ScrCraneTarget {
            x: tx,
            y: ty,
            rotation_deg: trot,
            second,
        }),
        second: None,
    }
}

/// A generator declaration for the tests.
fn gen_decl(index: usize, x: f32, y: f32, z: f32, obj_id: u16) -> ScrGenerator {
    ScrGenerator {
        index,
        x,
        y,
        z,
        rotation_deg: 0.0,
        obj_id,
        min_delay: 40,
        max_delay: 160,
        ammo: 0,
    }
}

/// The number of `tick_world` calls that carries the tests: the crane swings
/// with two degrees per tick at most, so a full pick-and-carry cycle takes
/// some two hundred logic ticks; the calls run one and a half ticks each.
const TICKS: usize = 600;

/// Ticks the world until `done` holds or the calls run out.
fn tick_until(renderer: &mut MapRenderer, map: &GmpMap, done: impl Fn(&MapRenderer) -> bool) {
    for _ in 0..TICKS {
        renderer.tick_world(map, 0.05, true);
        if done(renderer) {
            return;
        }
    }
}

/// A crane of the first target at (131.5, 128.5) and a car south of its
/// base: the tests of the pick-up and the carry.
fn crane_with_car() -> (MapRenderer, GmpMap) {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let decls = [crane_decl(
        0,
        128.5,
        128.5,
        0.0,
        Some((131.5, 128.5, 90.0, false)),
    )];
    renderer.set_cranes(&decls, None, &[], &[], &[], &[], &map);
    let car = test_car(128.5, 131.0, 0.25, 0.5);
    renderer.parked_cars.push(car);
    (renderer, map)
}

/// A crane picks the car up at its base, swings it to the first target and
/// drops it there (`Crane::PickUpCar_47F930` -> `HookPickupCar_47EF80` ->
/// `DropHookedCar_47E920`).
#[test]
fn a_crane_picks_up_a_car_and_drops_it_at_its_target() {
    let (mut renderer, map) = crane_with_car();
    // The car near the base is offered to the crane on the first tick.
    renderer.tick_world(&map, 0.05, true);
    assert!(
        renderer.cranes[0].pickup.is_some(),
        "the crane targets the car at its base"
    );
    assert_eq!(
        renderer.cranes[0].mode, 1,
        "the first target gives the mode 1"
    );
    // The crane swings and drops the car at the target.
    tick_until(&mut renderer, &map, |renderer| {
        renderer.parked_cars[0].on_crane_hook.is_none()
            && renderer.cranes[0].hooked.is_none()
            && renderer.cranes[0].hook_job == 0
            && (renderer.parked_cars[0].x - 131.5).abs() < 0.01
    });
    let car = &renderer.parked_cars[0];
    assert!(
        (car.x - 131.5).abs() < 0.01 && (car.y - 128.5).abs() < 0.01,
        "the car stands at the target: ({}, {})",
        car.x,
        car.y
    );
    assert!(
        (car.rotation - 90.0).abs() < 0.5,
        "the car keeps the rotation of the target: {}",
        car.rotation
    );
    assert!(car.on_crane_hook.is_none(), "the car is out in the world");
}

/// The car rides the hook: while the crane carries it, the car hangs below
/// the ground plane of the crane and follows the hook.
#[test]
fn the_car_rides_the_hook() {
    let (mut renderer, map) = crane_with_car();
    renderer.tick_world(&map, 0.05, true);
    // The crane moves towards the car; the hook takes it when it arrives.
    let mut carried = false;
    for _ in 0..TICKS {
        renderer.tick_world(&map, 0.05, true);
        if renderer.cranes[0].hooked.is_some() {
            carried = true;
            break;
        }
    }
    assert!(carried, "the crane hooks the car");
    let car = &renderer.parked_cars[0];
    assert_eq!(
        car.on_crane_hook,
        Some(0),
        "the car is flagged as the car on the hook"
    );
    // The car stands at the place of the hook, turned by the axial angle.
    let crane = &renderer.cranes[0];
    let (sin, cos) = crane.crane_angle.to_radians().sin_cos();
    let hx = crane.x + crane.hook_radius * sin + crane.hooked_offset.0;
    let hy = crane.y + crane.hook_radius * cos + crane.hooked_offset.1;
    assert!(
        (car.x - hx).abs() < 0.01 && (car.y - hy).abs() < 0.01,
        "the car hangs at the hook: ({}, {}) vs ({}, {})",
        car.x,
        car.y,
        hx,
        hy
    );
    assert!(
        (car.z - (crane.ground_z - crane.hook_depth)).abs() < 0.01,
        "the car hangs below the ground plane"
    );
}

/// The crane of the second target (mode 3, load phase 2) picks up the cars
/// with a crushed engine only (`Crane::PickUpCar_47F930`).
#[test]
fn the_crushed_car_crane_picks_up_only_crushed_cars() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // The second target of the declaration: the mode 3 crane.
    let decls = [crane_decl(
        0,
        128.5,
        128.5,
        0.0,
        Some((131.5, 128.5, 90.0, true)),
    )];
    renderer.set_cranes(&decls, None, &[], &[], &[], &[], &map);
    renderer.parked_cars.push(test_car(128.5, 131.0, 0.25, 0.5));
    assert_eq!(renderer.cranes[0].mode, 3, "the second target gives mode 3");
    assert_eq!(renderer.cranes[0].load_phase, 2);

    // The healthy car stays: the crane ignores it.
    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert!(
        renderer.cranes[0].pickup.is_none(),
        "the crane ignores the healthy car"
    );
    assert_eq!(renderer.parked_cars[0].x, 128.5, "the car stands still");

    // The crushed car is the one the crane picks up.
    renderer.parked_cars[0].engine_status = crate::cars::engine::EngineStatus::Crushed;
    tick_until(&mut renderer, &map, |renderer| {
        renderer.parked_cars[0].on_crane_hook.is_none()
            && renderer.cranes[0].hooked.is_none()
            && renderer.cranes[0].hook_job == 0
            && (renderer.parked_cars[0].x - 131.5).abs() < 0.01
    });
    assert!(
        (renderer.parked_cars[0].x - 131.5).abs() < 0.01,
        "the crushed car stands at the second target"
    );
}

/// A crane without a target (the `CRANE2TARGET_DEC` of the level scripts)
/// stands still: it never picks a car up.
#[test]
fn an_inert_crane_stands_still() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let decls = [ScrCrane {
        kind: crate::scr::SCRCMD_CRANE2TARGET_DEC,
        index: 0,
        x: 128.5,
        y: 128.5,
        home_rotation_deg: 90.0,
        home_crane: None,
        target: None,
        second: None,
    }];
    renderer.set_cranes(&decls, None, &[], &[], &[], &[], &map);
    renderer.parked_cars.push(test_car(128.5, 131.0, 0.25, 0.5));
    assert_eq!(renderer.cranes[0].mode, 0, "the inert crane has no mode");
    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert!(renderer.cranes[0].pickup.is_none(), "no car is targeted");
    assert!(renderer.cranes[0].hooked.is_none(), "no car is carried");
    assert_eq!(renderer.parked_cars[0].x, 128.5, "the car stands still");
    assert!(
        (renderer.cranes[0].crane_angle - 90.0).abs() < 0.01,
        "the arm stands at its home rotation"
    );
}

/// A car with a driver is not offered to the crane
/// (`Crane::PickUpCar_47F930`: `!pCar->mDriver`).
#[test]
fn a_car_with_a_driver_is_not_picked_up() {
    let (mut renderer, map) = crane_with_car();
    // The traffic drives the car: it has a driver.
    renderer.parked_cars[0].traffic = Some(crate::renderer::traffic::TrafficState::new(
        crate::renderer::traffic::arrows::ROAD_DOWN,
        2.0,
        0.0,
    ));
    renderer.parked_cars[0].kind = CarKind::Recycled;
    for _ in 0..100 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert!(
        renderer.cranes[0].pickup.is_none(),
        "the crane leaves the driven car alone"
    );
}

/// The conveyor belt carries the car along its direction
/// (`CarPhysics::ApplyConveyorPush_559D60`: a step of 1/64 tile per tick).
#[test]
fn a_conveyor_carries_a_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    let belt = ScrConveyor {
        x: 128.5,
        y: 128.5,
        z: 2.0,
        size_x: 1.0,
        size_y: 13.0,
        speed_x: 0,
        speed_y: 1,
    };
    renderer.set_cranes(&[], None, &[], &[], &[belt], &[], &map);
    let mut car = test_car(128.5, 128.5, 0.25, 0.5);
    let mut physics = test_car_physics();
    physics.place(128.5, 128.5, 0.0);
    car.physics = Some(physics);
    renderer.parked_cars.push(car);
    // The belt pushes the car to the south (+y); the friction of the wheels
    // works against it, so the car needs some ticks to get going.
    tick_until(&mut renderer, &map, |renderer| {
        renderer.parked_cars[0].y > 129.0
    });
    assert!(
        renderer.parked_cars[0].y > 129.0,
        "the belt carried the car south: y = {}",
        renderer.parked_cars[0].y
    );
}

/// The power-up of a crane: the crane arms its trigger when it drops the
/// car; a car that touches the trigger turns the generator on
/// (`ScriptManager::AddCranePowerupTrigger_511B10` ->
/// `SetGeneratorTypeForCar_511A70`), and the generator spawns its pickups.
#[test]
fn the_crane_powerup_spawns_its_pickups() {
    // The pickups need the sprites of the style file.
    if std::fs::read(crate::test_data::data_file("wil.sty")).is_err() {
        return;
    }
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // The crane of the first target; its power-up trigger stands where the
    // car lands.
    let decls = [crane_decl(
        0,
        128.5,
        128.5,
        0.0,
        Some((131.5, 128.5, 90.0, false)),
    )];
    // The car model 13 stands at the first place of the car list: the
    // generator becomes the weapon pickup 200 with three spawns.
    let mut car_list = [0u8; 19];
    car_list[0] = 13;
    let powerups = [ScrCranePowerup {
        crane: 0,
        generator: 0,
        x: 131.0,
        y: 128.0,
        z: 3.0,
    }];
    let generators = [gen_decl(0, 132.5, 128.5, 2.0, 3)];
    renderer.set_cranes(
        &decls,
        Some(car_list),
        &powerups,
        &generators,
        &[],
        &[],
        &map,
    );
    renderer.parked_cars.push(test_car(128.5, 131.0, 0.25, 0.5));

    // The crane drops the car on the trigger; the generator turns on.  The
    // car swings over the trigger on its way to the target, so the test
    // waits for the drop to finish, not for the place alone.
    tick_until(&mut renderer, &map, |renderer| {
        renderer.cranes[0].hooked.is_none()
            && renderer.cranes[0].hook_job == 0
            && renderer.parked_cars[0].x > 131.0
            && renderer.crane_triggers.is_empty()
    });
    assert!(
        renderer.parked_cars[0].x > 131.0,
        "the car was dropped on the trigger"
    );
    assert!(
        renderer.crane_generators[0].active,
        "the generator turned on: the car model 13 stands at the first place of the car list"
    );
    assert_eq!(
        renderer.crane_generators[0].obj_id, 200,
        "the first place of the car list gives the weapon pickup 200"
    );
    assert_eq!(renderer.crane_generators[0].spawns_left, 3, "three spawns");

    // The generator spawns its three pickups.
    tick_until(&mut renderer, &map, |renderer| {
        renderer
            .script_objects
            .iter()
            .filter(|object| object.model == 200)
            .count()
            >= 3
    });
    let spawned = renderer
        .script_objects
        .iter()
        .filter(|object| object.model == 200)
        .count();
    assert_eq!(spawned, 3, "the generator spawned its three pickups");
    assert!(
        !renderer.crane_generators[0].active,
        "the generator is spent"
    );
}

/// The last ten places of the car list give the power-ups with one spawn
/// (`ScriptManager::SetGeneratorTypeForCar_511A70`: the types of the table
/// from 0x5B on spawn once).
#[test]
fn the_powerup_places_spawn_once() {
    if std::fs::read(crate::test_data::data_file("wil.sty")).is_err() {
        return;
    }
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let decls = [crane_decl(
        0,
        128.5,
        128.5,
        0.0,
        Some((131.5, 128.5, 90.0, false)),
    )];
    // The car model 44 stands at the tenth place of the car list: the
    // generator becomes the power-up 230 with one spawn.
    let mut car_list = [0u8; 19];
    car_list[9] = 44;
    let powerups = [ScrCranePowerup {
        crane: 0,
        generator: 0,
        x: 131.0,
        y: 128.0,
        z: 3.0,
    }];
    let generators = [gen_decl(0, 132.5, 128.5, 2.0, 3)];
    renderer.set_cranes(
        &decls,
        Some(car_list),
        &powerups,
        &generators,
        &[],
        &[],
        &map,
    );
    let mut car = test_car(128.5, 131.0, 0.25, 0.5);
    car.model = 44;
    renderer.parked_cars.push(car);

    tick_until(&mut renderer, &map, |renderer| {
        renderer.cranes[0].hooked.is_none()
            && renderer.cranes[0].hook_job == 0
            && renderer.parked_cars[0].x > 131.0
            && renderer.crane_triggers.is_empty()
    });
    assert_eq!(
        renderer.crane_generators[0].obj_id, 230,
        "the tenth place of the car list gives the power-up 230"
    );
    assert_eq!(renderer.crane_generators[0].spawns_left, 1, "one spawn");
    tick_until(&mut renderer, &map, |renderer| {
        renderer
            .script_objects
            .iter()
            .any(|object| object.model == 230)
    });
    assert!(
        renderer
            .script_objects
            .iter()
            .filter(|object| object.model == 230)
            .count()
            == 1,
        "the generator spawned its one pickup"
    );
}

/// The level scripts place their cranes, their conveyor belts, their
/// generators and the power-ups of the cranes; `set_cranes` builds them.
#[test]
fn the_level_scripts_place_their_cranes() {
    // (script, cranes, mode 1 cranes, mode 3 cranes, power-ups, belts)
    let cases = [
        ("wil", 4usize, 2usize, 2usize, 2usize, 4usize),
        ("ste", 10, 4, 3, 3, 6),
        ("bil", 8, 4, 3, 3, 12),
    ];
    for (name, cranes, mode1, mode3, powerups, belts) in cases {
        let path = format!("{name}.scr");
        let Ok(data) = std::fs::read(crate::test_data::data_file(&path)) else {
            continue; // The game data is not there.
        };
        let Some(scr) = crate::scr::ScrFile::parse(&data) else {
            panic!("{name}.scr does not parse");
        };
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_cranes(
            &scr.cranes(),
            scr.car_list(),
            &scr.crane_powerups(),
            &scr.generators(),
            &scr.conveyors(),
            &scr.crane_switches(),
            &map,
        );
        assert_eq!(renderer.cranes.len(), cranes, "{name}: the cranes");
        assert_eq!(
            renderer
                .cranes
                .iter()
                .filter(|crane| crane.mode == 1)
                .count(),
            mode1,
            "{name}: the cranes of the first target"
        );
        assert_eq!(
            renderer
                .cranes
                .iter()
                .filter(|crane| crane.mode == 3)
                .count(),
            mode3,
            "{name}: the cranes of the crushed cars"
        );
        assert_eq!(
            renderer
                .cranes
                .iter()
                .filter(|crane| crane.mode == 0)
                .count(),
            cranes - mode1 - mode3,
            "{name}: the inert cranes"
        );
        assert_eq!(
            renderer.crane_powerups.len(),
            powerups,
            "{name}: the power-ups"
        );
        assert_eq!(renderer.conveyors.len(), belts, "{name}: the belts");
        // The car list of the level has its nineteen models.
        assert!(scr.car_list().is_some(), "{name}: the car list");
        // The switches of the level start block: the crane at (197.5, 245.5)
        // of ste and the one at (135.5, 5.5) of bil stand disabled before
        // the level starts (the missions use them; the level start chain of
        // the scripts disables them, `DISABLE_CRANE`).
        let disabled: Vec<(f32, f32)> = renderer
            .cranes
            .iter()
            .filter(|crane| crane.disabled)
            .map(|crane| (crane.x, crane.y))
            .collect();
        match name {
            "ste" => assert_eq!(disabled, vec![(197.5, 245.5)], "ste: the disabled crane"),
            "bil" => assert_eq!(disabled, vec![(135.5, 5.5)], "bil: the disabled crane"),
            _ => assert!(disabled.is_empty(), "{name}: no disabled crane"),
        }
        // Every crane of a pair names its partner, and the partner stands
        // before it in the pool (the declarations come in the order of the
        // base pointers).
        for (index, crane) in renderer.cranes.iter().enumerate() {
            if let Some(home) = crane.home_crane {
                assert!(
                    home < index,
                    "{name}: the partner of the crane stands before it"
                );
            }
        }
    }
}
