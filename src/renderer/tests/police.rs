//! The tests of the pursuit of the police: the dispatch of the crews, the
//! chase and the cop heads of the HUD.

use super::common::*;
use crate::renderer::traffic::police::{PolicePursuit, PursuitState};
use crate::renderer::traffic::spawn::POLICE_CAR_MODEL;
use crate::renderer::traffic::{CarKind, PursuitTask};
use crate::renderer::*;

/// The indices of the dispatched police cars (the crews of the pursuit).
fn police_cars(renderer: &MapRenderer) -> Vec<usize> {
    renderer
        .parked_cars
        .iter()
        .enumerate()
        .filter(|(_, car)| car.kind == CarKind::PoliceUnit)
        .map(|(index, _)| index)
        .collect()
}

/// Ticks the traffic until `count` police cars pursue the player.
fn tick_until_pursuing(renderer: &mut MapRenderer, map: &GmpMap, ticks: usize, count: usize) {
    for _ in 0..ticks {
        renderer.tick_traffic(map);
        if renderer.pursuing_car_count() >= count {
            return;
        }
    }
}

/// The police dispatch one car at the first star, off the screen and with
/// its emergency lights on.
///
/// `Police::UpdatePursuitTargets_56FBD0` (reG2 `Source/Police.cpp:502`):
/// police 1 asks for one crew; the first crew spawns after the delay of
/// 200 ticks (`sDispatchCrewSpawnDelay`, `Police.cpp:618`) on a road off
/// the screen (`RouteFinder::FindOffScreenRoute_58A130`).
#[test]
fn the_police_dispatch_one_car_at_the_first_star() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);

    tick_until_pursuing(&mut renderer, &map, 4000, 1);

    let cars = police_cars(&renderer);
    assert_eq!(cars.len(), 1, "one crew at police 1");
    let car = &renderer.parked_cars[cars[0]];
    assert_eq!(
        car.model, POLICE_CAR_MODEL as u16,
        "the crew car is a COPCAR"
    );
    assert!(car.emergency_lights, "the lights of the crew are on");
    let traffic = car.traffic.as_ref().expect("the traffic state");
    assert!(traffic.pursuit.is_some(), "the car pursues the criminal");
    assert_eq!(
        traffic.max_speed, 0.2,
        "the chase drives at the run speed of the driver"
    );
    // The car is off the screen when it appears.
    let view = renderer.view_bounds(2.0);
    let on_screen = car.x >= view.0 && car.x <= view.2 && car.y >= view.1 && car.y <= view.3;
    assert!(!on_screen, "the crew car spawns off the screen");
}

/// At police 3 the pursuit asks for a second crew.
///
/// `Police::UpdatePursuitTargets_56FBD0` (reG2 `Source/Police.cpp:530`):
/// police 3 asks for two crews; the second one is dispatched with the
/// delay of 50 ticks while the pursuit is active (`Police.cpp:657`).
#[test]
fn the_police_dispatch_a_second_car_at_the_third_star() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(3);

    tick_until_pursuing(&mut renderer, &map, 6000, 2);

    assert_eq!(renderer.pursuing_car_count(), 2, "two crews at police 3");
    assert_eq!(police_cars(&renderer).len(), 2);
}

/// Below the first star no crew is dispatched.
///
/// `Police::UpdatePursuitTargets_56FBD0` (reG2 `Source/Police.cpp:612`)
/// only dispatches while the wanted level is above `none_0`: a criminal
/// with points but no star yet gets no crew.
#[test]
fn no_crew_is_dispatched_below_the_first_star() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.wanted_points = 100;
    renderer.wanted_level = 0;

    for _ in 0..400 {
        renderer.tick_traffic(&map);
    }

    assert_eq!(
        renderer.pursuing_car_count(),
        0,
        "no crew below the first star"
    );
    assert!(police_cars(&renderer).is_empty());
}

/// A pursuing car closes in on the player until it sees him.
///
/// The crew in its car tracks the criminal and drives to his position
/// (`PoliceCrew::State5_PursueOrChase`, reG2 `Source/Police_38.cpp:937`,
/// `CarAI::UpdateChase_44E0C0`); once it comes within sight the player is
/// pursued and the cop heads shake (`Police::IsBeingPursued_56F800`).
#[test]
fn a_pursuing_car_closes_in_until_the_player_is_pursued() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);
    let player = renderer.player().expect("the player");
    let (px, py) = (player.x, player.y);

    tick_until_pursuing(&mut renderer, &map, 4000, 1);
    // The index of the car moves when other cars leave the world, so the
    // car is found again every tick.
    let find_car = |renderer: &MapRenderer| {
        let index = police_cars(renderer)[0];
        let car = &renderer.parked_cars[index];
        (car.x, car.y, car.rotation)
    };
    let (cx, cy, _) = find_car(&renderer);
    let spawn_dist = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();

    // The car chases the player: it comes closer and sees him, so the
    // pursuit turns active and the player is pursued.
    let mut pursued = false;
    let mut closest = f32::MAX;
    for _ in 0..600 {
        renderer.tick_traffic(&map);
        pursued |= renderer.is_being_pursued();
        if !police_cars(&renderer).is_empty() {
            let (cx, cy, _) = find_car(&renderer);
            closest = closest.min(((cx - px).powi(2) + (cy - py).powi(2)).sqrt());
        }
    }
    assert!(
        pursued,
        "the crew sees the criminal and the pursuit is active"
    );
    assert!(
        closest < spawn_dist - 1.0,
        "the crew closes in: spawn {spawn_dist}, closest {closest}"
    );
}

/// When the wanted level is gone the pursuit ends and the crews leave
/// their cars.
///
/// `pursuit_state::ended_4` (reG2 `Source/Police.cpp:775`):
/// `Police::DespawnCrewInCar_56F6D0` marks the cars of the crew for
/// despawn; the rebuild clears the pursuit task of every car.
#[test]
fn the_pursuit_ends_when_the_wanted_level_is_gone() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);
    tick_until_pursuing(&mut renderer, &map, 4000, 1);
    let index = police_cars(&renderer)[0];
    assert!(
        renderer.police_pursuit.is_some(),
        "the pursuit is registered"
    );

    renderer.wanted_points = 0;
    renderer.wanted_level = 0;
    renderer.tick_traffic(&map);

    assert!(renderer.police_pursuit.is_none(), "the pursuit is over");
    let car = &renderer.parked_cars[index];
    let traffic = car.traffic.as_ref().expect("the traffic state");
    assert!(traffic.pursuit.is_none(), "the crew left the car");
    assert!(!renderer.is_being_pursued());
}

/// The cop heads shake while the player is pursued and rest otherwise.
///
/// `Hud_CopHead::UpdateHead` (reG2 `Source/Hud.cpp:505`): while
/// `Police::IsBeingPursued_56F800` is true the height of the head moves
/// between -4 and +4; without a pursuit it is 0.
#[test]
fn the_cop_heads_shake_while_pursued_and_rest_otherwise() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);
    // A crew car next to the player and an active pursuit, as the police
    // service leaves them once the crew sees the criminal.
    let player = renderer.player().expect("the player");
    let at = (player.x, player.y, player.z);
    let mut car = traffic_car(
        at.0 + 4.5,
        at.1 + 0.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    car.z = 2.0;
    car.kind = CarKind::PoliceUnit;
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask { target: at });
    renderer.parked_cars.push(car);
    renderer.police_pursuit = Some(PolicePursuit {
        state: PursuitState::Active,
        timer: 250,
        last_seen: at,
        target_crews: 1,
        pending: None,
        gave_up: false,
    });

    let mut lowest = 0;
    let mut highest = 0;
    for _ in 0..80 {
        renderer.tick_world(&map, 0.05, true);
        lowest = lowest.min(renderer.cop_head_shake);
        highest = highest.max(renderer.cop_head_shake);
    }
    assert_eq!(lowest, -4, "the heads shake up");
    assert_eq!(highest, 4, "the heads shake down");

    // Without a pursuit the heads rest at 0.
    renderer.wanted_points = 0;
    renderer.wanted_level = 0;
    for _ in 0..5 {
        renderer.tick_world(&map, 0.05, true);
    }
    assert_eq!(
        renderer.cop_head_shake, 0,
        "the heads rest without a pursuit"
    );
}
