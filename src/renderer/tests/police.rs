//! The tests of the pursuit of the police: the dispatch of the crews, the
//! chase and the cop heads of the HUD.

use super::common::*;
use crate::renderer::peds::PedKind;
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

/// Ticks the traffic until the crews of every kind are the wanted
/// `[police, swat, fbi, army]` counts.
fn tick_until_counts(renderer: &mut MapRenderer, map: &GmpMap, ticks: usize, want: [usize; 4]) {
    for _ in 0..ticks {
        renderer.tick_traffic(map);
        if renderer.crew_counts() == want {
            return;
        }
    }
}

/// The pursuing cars of one kind: (index, model).
fn pursuing_of_kind(
    renderer: &MapRenderer,
    kind: crate::renderer::traffic::CrewKind,
) -> Vec<usize> {
    renderer
        .parked_cars
        .iter()
        .enumerate()
        .filter(|(_, car)| {
            car.traffic
                .as_ref()
                .and_then(|traffic| traffic.pursuit)
                .is_some_and(|task| task.crew == kind)
        })
        .map(|(index, _)| index)
        .collect()
}

/// At the fourth star a SWAT crew joins the two police cars.
///
/// `Police::UpdatePursuitTargets_56FBD0` (reG2 `Source/Police.cpp:542`):
/// the SWAT keeps the two police crews and adds one SWAT crew, dispatched
/// with the delay of 50 while the pursuit is active (`Police.cpp:672`);
/// its car is the `SWATVAN` (`EmergencyCrew::Service_5CC480`).
#[test]
fn the_swat_comes_at_the_fourth_star() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(4);

    tick_until_counts(&mut renderer, &map, 6000, [2, 1, 0, 0]);

    assert_eq!(renderer.crew_counts(), [2, 1, 0, 0]);
    let swat = pursuing_of_kind(&renderer, crate::renderer::traffic::CrewKind::Swat);
    assert_eq!(swat.len(), 1, "one SWAT crew");
    let car = &renderer.parked_cars[swat[0]];
    assert_eq!(
        car.model,
        crate::cars::models::SWATVAN,
        "the SWAT drives the van"
    );
    assert!(car.emergency_lights, "the lights of the SWAT are on");
}

/// At the fifth star the FBI dismisses the police and SWAT crews and
/// comes with cars of its own.
///
/// `Police::UpdatePursuitTargets_56FBD0` (reG2 `Source/Police.cpp:684`)
/// dismisses every police and SWAT crew at the FBI level and asks for two
/// crews (`mMaxPoliceCars = 2`, `Police.cpp:557`); their cars are the
/// `EDSELFBI` (`Car.cpp:7509`).
#[test]
fn the_fbi_dismisses_the_police_at_the_fifth_star() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(3);
    tick_until_counts(&mut renderer, &map, 6000, [2, 0, 0, 0]);
    assert_eq!(renderer.crew_counts(), [2, 0, 0, 0]);

    renderer.set_wanted_level(5);
    tick_until_counts(&mut renderer, &map, 6000, [0, 0, 2, 0]);

    assert_eq!(
        renderer.crew_counts(),
        [0, 0, 2, 0],
        "only FBI crews remain"
    );
    assert!(
        pursuing_of_kind(&renderer, crate::renderer::traffic::CrewKind::Police).is_empty(),
        "the police crews are dismissed"
    );
    for index in pursuing_of_kind(&renderer, crate::renderer::traffic::CrewKind::Fbi) {
        let car = &renderer.parked_cars[index];
        assert_eq!(car.model, crate::cars::models::EDSELFBI, "the FBI car");
        assert!(car.emergency_lights, "the lights of the FBI are on");
    }
}

/// At the sixth star the army dismisses everyone else.
///
/// `Police::UpdatePursuitTargets_56FBD0` (reG2 `Source/Police.cpp:699`):
/// the army crews replace every other crew; their cars are the
/// `GUNJEEP` (`Car.cpp:7512`) and their lights stay off
/// (`Police.cpp:1109`).
#[test]
fn the_army_dismisses_everyone_at_the_sixth_star() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(6);

    tick_until_counts(&mut renderer, &map, 6000, [0, 0, 0, 2]);

    assert_eq!(renderer.crew_counts(), [0, 0, 0, 2]);
    for index in pursuing_of_kind(&renderer, crate::renderer::traffic::CrewKind::Army) {
        let car = &renderer.parked_cars[index];
        assert_eq!(car.model, crate::cars::models::GUNJEEP, "the army jeep");
        assert!(!car.emergency_lights, "the army crews have no lights");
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
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask {
        target: at,
        crew: crate::renderer::traffic::CrewKind::Police,
    });
    renderer.parked_cars.push(car);
    renderer.police_pursuit = Some(PolicePursuit {
        state: PursuitState::Active,
        timer: 250,
        last_seen: at,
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

/// Ticks the traffic until a roadblock stands.
fn tick_until_roadblock(renderer: &mut MapRenderer, map: &GmpMap, ticks: usize) {
    for _ in 0..ticks {
        renderer.tick_traffic(map);
        if renderer.roadblocks[0].is_some() {
            return;
        }
    }
}

/// A map for the roadblock tests: one east-west road row (y = 121) on the
/// ground level, pavement everywhere else - every ground tile at the same
/// level, like the real maps the engine scans for the lanes of a
/// roadblock (`PoliceRoadblock::CreateRoadblock` reads the blocks at one
/// fixed level below the road).
fn flat_road_map() -> GmpMap {
    use crate::map::{BlockInfo, Column};
    let blocks = vec![
        BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0, // block 0 = air (never used)
        },
        BlockInfo {
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid: 5,
            arrows: 0,
            slope_type: 2, // block 1 = pavement (ground)
        },
        BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 5,
            arrows: crate::renderer::traffic::arrows::BLOCK_ARROW_LEFT,
            slope_type: 1, // block 2 = the road, arrow west
        },
    ];
    let mut base = vec![[0u16; 256]; 256];
    let mut columns = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            base[y as usize][x as usize] = 1;
            let block = if y == 121 { 2 } else { 1 };
            columns[y as usize * 256 + x as usize] = Some(Column {
                height: 1,
                offset: 0,
                block_ids: vec![block],
            });
        }
    }
    GmpMap {
        base,
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: vec![crate::map::ZoneInfo {
            car_density: 500,
            good_car_ratio: 300,
            bad_car_ratio: 300,
            police_car_ratio: 100,
            gang_car_ratio: 0,
            ped_density: 0,
            mugger_ratio: 0,
            car_thief_ratio: 0,
            elvis_ratio: 0,
            gang_char_ratio: 0,
            police_ped_ratio: 0,
        }],
    }
}

/// A renderer with the player on the flat road map, wanted at `level`.
fn roadblock_renderer(level: u8) -> MapRenderer {
    let mut renderer = traffic_renderer();
    renderer.set_player(100.0, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
    renderer.set_wanted_level(level);
    renderer
}

/// At the third star a roadblock appears across the road: cars on the odd
/// lanes, barriers and guards on the even ones.
///
/// `Police::TryBeginRoadblock_577320` (reG2 `Source/Police.cpp:1149`):
/// roadblocks start at police 3; the spawner rolls the begin on every
/// spawn attempt and the block takes the place of the car
/// (`Car.cpp:7483`).  `PoliceRoadblock::CreateRoadblock_575FF0` parks a
/// `COPCAR` on every odd lane, two barriers and a guard on the even
/// lanes.
#[test]
fn a_roadblock_appears_at_the_third_star() {
    let map = flat_road_map();
    let mut renderer = roadblock_renderer(3);

    tick_until_roadblock(&mut renderer, &map, 4000);

    let block = renderer.roadblocks[0].as_ref().expect("a roadblock");
    assert!(!block.cars.is_empty(), "the block has cars");
    for &index in &block.cars {
        let car = &renderer.parked_cars[index];
        assert_eq!(car.kind, CarKind::Roadblock, "a car of the block");
        assert_eq!(car.model, crate::cars::models::COPCAR, "a police car");
        assert!(car.traffic.is_none(), "the car stands still");
        assert!(car.emergency_lights, "the lights of the block car are on");
    }
    // The road of the test map is one road row between pavements: three
    // lanes, a car on the middle one, barriers and a guard on the outer
    // ones.
    assert_eq!(block.cars.len(), 1, "one car across the test road");
    assert_eq!(block.barriers.len(), 4, "two barriers on each outer lane");
    assert!(!block.guards.is_empty(), "the block has guards");

    // The guards stand at their spots and do not wander off.
    for &spot in &block.guards {
        let guard = renderer
            .peds
            .iter()
            .find(|ped| ped.guard_spot == Some(spot))
            .expect("the guard");
        assert_eq!(guard.kind, PedKind::Cop, "a cop guard");
        assert_eq!(guard.health, 200, "the health of a guard");
    }
    let spots: Vec<(f32, f32)> = block.guards.clone();
    for _ in 0..60 {
        renderer.tick_traffic(&map);
    }
    for spot in spots {
        let guard = renderer
            .peds
            .iter()
            .find(|ped| ped.guard_spot == Some(spot))
            .expect("the guard is still there");
        assert_eq!(guard.state, 7, "the guard stands at his spot");
        assert!(
            (guard.x - spot.0).abs() < 0.01 && (guard.y - spot.1).abs() < 0.01,
            "the guard did not move from his spot"
        );
    }
}

/// Below the third star no roadblock begins.
///
/// `Police::TryBeginRoadblock_577320` (reG2 `Source/Police.cpp:1151`)
/// refuses below `police_3`.
#[test]
fn no_roadblock_below_the_third_star() {
    let map = flat_road_map();
    let mut renderer = roadblock_renderer(2);

    for _ in 0..600 {
        renderer.tick_traffic(&map);
    }

    assert!(renderer.roadblocks.iter().all(Option::is_none));
    assert!(
        renderer
            .parked_cars
            .iter()
            .all(|car| car.kind != CarKind::Roadblock),
        "no roadblock car at police 2"
    );
}

/// A roadblock nobody sees is taken away: its cars, barriers and guards
/// leave the world.
///
/// `PoliceRoadblock::Update_5757B0` (reG2 `Source/Police_38.cpp:2230`):
/// after 200 unseen ticks with the criminal more than ten tiles away,
/// `PoliceRoadblock::RemoveRoadblock_575CA0` despawns the cars, barriers
/// and guards.
#[test]
fn a_roadblock_is_taken_away_when_unseen() {
    let map = flat_road_map();
    let mut renderer = roadblock_renderer(3);
    tick_until_roadblock(&mut renderer, &map, 4000);
    assert!(renderer.roadblocks[0].is_some(), "the roadblock stands");

    // The criminal drives away and the wanted level is gone, so no new
    // block can begin.
    renderer.set_player(200.0, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
    renderer.wanted_points = 0;
    renderer.wanted_level = 0;

    // The whole world ticks (the offscreen counters of the guards grow
    // in `tick_peds`, like in the game).
    for _ in 0..2000 {
        renderer.tick_world(&map, 0.05, true);
        if renderer.roadblocks[0].is_none() {
            break;
        }
    }

    assert!(
        renderer.roadblocks[0].is_none(),
        "the roadblock is taken away"
    );
    assert!(
        renderer
            .parked_cars
            .iter()
            .all(|car| car.kind != CarKind::Roadblock),
        "the cars of the block are gone"
    );
    assert!(
        renderer.peds.iter().all(|ped| ped.guard_spot.is_none()),
        "the guards are gone"
    );
    assert!(
        renderer
            .script_objects
            .iter()
            .all(|object| object.model != 21),
        "the barriers are gone"
    );
}
