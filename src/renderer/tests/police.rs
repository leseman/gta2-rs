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

    // The crew chases the player: the car comes closer, the crew gets
    // out beside the on-foot criminal and hunts him down, so the pursuit
    // turns active and the player is pursued.  The whole world ticks,
    // because the crew peds walk in `tick_peds`.
    let mut pursued = false;
    let mut closest = f32::MAX;
    for _ in 0..600 {
        renderer.tick_world(&map, 0.05, true);
        pursued |= renderer.is_being_pursued();
        if !police_cars(&renderer).is_empty() {
            let (cx, cy, _) = find_car(&renderer);
            closest = closest.min(((cx - px).powi(2) + (cy - py).powi(2)).sqrt());
        }
        for ped in &renderer.peds {
            if matches!(ped.kind, PedKind::Crew(_)) {
                closest = closest.min(((ped.x - px).powi(2) + (ped.y - py).powi(2)).sqrt());
            }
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
        crew_out: false,
        route_dest: None,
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

/// The crew leaves its car beside the on-foot criminal, hunts him down
/// and busts him on the punch; the wanted level is cleared and the
/// arrested player comes back at the restart point.
///
/// The leader gets `leave_car_36` when the criminal is on foot (reG2
/// `Source/Police_38.cpp:1046`), then hunts with
/// `kill_char_on_foot_20`; the punch that knocks the player down busts
/// him instead of hurting him (`Ped.cpp:9652`), and `Player::Busted`
/// clears the wanted level and respawns him after the countdown.
#[test]
fn the_crew_leaves_the_car_and_busts_the_player_on_foot() {
    // The flat map: every ground tile at one level, like the real maps
    // (the `road_map` stacks its road over the pavement, which puts the
    // player a level above the crew peds beside the road).
    let map = flat_road_map();
    let mut renderer = roadblock_renderer(1);
    // The crew shoots while it approaches; give the player health enough
    // to be arrested, not shot dead.
    renderer.player_mut().expect("the player").health = 10_000;

    let mut saw_crew_out = false;
    for _ in 0..3000 {
        renderer.tick_world(&map, 0.05, true);
        if renderer
            .peds
            .iter()
            .any(|ped| matches!(ped.kind, PedKind::Crew(_)))
        {
            saw_crew_out = true;
        }
        if renderer.player().is_some_and(|player| player.is_busted()) {
            break;
        }
    }

    let player = renderer.player().expect("the player");
    assert!(player.is_busted(), "the crew busts the player on foot");
    assert!(saw_crew_out, "the crew hunted the player on foot");
    assert_eq!(renderer.wanted_points, 0, "the wanted level is cleared");
    assert_eq!(renderer.wanted_level, 0);
    assert!(renderer.police_pursuit.is_none(), "the pursuit is over");

    // The countdown runs out and the restart brings the player back.
    for _ in 0..400 {
        renderer.tick_world(&map, 0.05, true);
        if renderer
            .player()
            .is_some_and(|player| player.busted && player.busted_left == 0)
        {
            break;
        }
    }
    assert!(
        renderer.respawn_busted_player(&map),
        "the arrested player respawns"
    );
    let player = renderer.player().expect("the player");
    assert!(!player.is_busted(), "free again");
    assert_eq!(player.health(), 100, "back with a full health");
}

/// The arrest sequence (`objectives_enum::call_police_car_54`, reG2
/// `Source/Ped.cpp:8695`): the police car is called two ticks before the
/// arrest countdown ends, spawns off the screen on the road near the
/// restart point, and the arrested player - respawned there when the
/// countdown runs out - is taken aboard, ridden for a while and thrown
/// out of the **moving** car (`leave_car_and_stop_33`), which drives on.
#[test]
fn the_arrested_player_is_thrown_out_of_a_police_car() {
    // The flat road map with a restart zone far from the arrest: the
    // police car spawns off the screen on the road beside it.
    let mut map = flat_road_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::RESTART_ZONE_TYPE,
        x: 150,
        y: 119,
        w: 6,
        h: 3,
        name: "restart1".to_string(),
    });
    let mut renderer = roadblock_renderer(1);
    renderer.bust_player(true);
    assert!(renderer.player().expect("player").is_busted());

    // The arrest countdown runs through `update_player` - the game's
    // on-foot path, which ticks the downed player and restarts him at
    // the restart point when the countdown runs out.  The police car is
    // called two ticks before the countdown ends (`Player.cpp:2081`).
    let mut saw_pickup_car = false;
    let mut respawned = false;
    for _ in 0..200 {
        renderer.update_player(PlayerInput::default(), &map, 0.05);
        if renderer.police_pickup_car.is_some() {
            saw_pickup_car = true;
        }
        if saw_pickup_car && renderer.player().is_some_and(|p| !p.is_busted()) {
            respawned = true;
            break;
        }
    }
    assert!(saw_pickup_car, "the police car of the arrest is called");
    assert!(respawned, "the restart takes the player away");
    let car = renderer
        .parked_cars
        .get(renderer.police_pickup_car.expect("the arrest car"))
        .expect("the arrest car");
    assert_eq!(car.model, crate::cars::models::COPCAR, "it is a police car");
    assert!(car.emergency_lights, "its lights are on");
    let player = renderer.player().expect("player");
    assert!(!player.is_busted(), "free of the arrest");
    assert_eq!(player.health(), 100, "back with a full health");

    // The car reaches him, he boards, rides and is thrown out of the
    // moving car - the game keeps calling `update_player` (the player is
    // in a car now), which ticks the ride and the throw-out.
    let mut boarded = false;
    let mut thrown_out = false;
    for _ in 0..400 {
        renderer.update_player(PlayerInput::default(), &map, 0.05);
        let player = renderer.player().expect("player");
        if player.car_index().is_some() && renderer.police_pickup_car.is_some() {
            boarded = true;
        }
        if boarded && player.car_index().is_none() && renderer.police_pickup_car.is_none() {
            thrown_out = true;
            break;
        }
    }
    assert!(boarded, "the arrested player boards the police car");
    assert!(thrown_out, "the player is thrown out of the car");
    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the arrest is not a death");
    assert_eq!(player.health(), 100, "thrown out alive");
    // The car drove on: it is an ordinary traffic car now.
    assert!(
        renderer.parked_cars.iter().any(|car| {
            car.model == crate::cars::models::COPCAR
                && car
                    .traffic
                    .as_ref()
                    .is_some_and(|t| t.police_pickup.is_none())
        }),
        "the car drives on"
    );
}

/// The arrest sequence on the real STE map (`call_police_car_54`): the
/// player is arrested on a road far from the restart zones, the police
/// car is called near the nearest one, and the arrested player -
/// respawned there - is taken aboard, ridden and thrown out of the
/// moving car.
#[test]
fn the_arrest_sequence_runs_on_the_real_ste_map() {
    let gmp_data = std::fs::read(crate::test_data::data_file("ste.gmp")).expect("ste.gmp");
    let map = crate::map::parse_gmp(&gmp_data).expect("ste.gmp should parse");
    let sty_data = std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty");
    let sty = crate::sty::StyFile::parse(&sty_data).expect("ste.sty should parse");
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
    // No traffic on this test: the arrest sequence is about the police
    // car and the arrested player, not about the traffic around them.
    renderer.traffic_models.bad.clear();
    renderer.traffic_models.average.clear();
    renderer.traffic_models.good.clear();

    // The restart zones of the map.
    let restarts: Vec<(f32, f32)> = map
        .zones
        .iter()
        .filter(|z| z.zone_type == crate::map::RESTART_ZONE_TYPE)
        .map(|z| (z.x as f32 + z.w as f32 / 2.0, z.y as f32 + z.h as f32 / 2.0))
        .collect();
    assert!(!restarts.is_empty(), "the STE map has a restart zone");

    let flat_road = |x: i32, y: i32| -> Option<(f32, f32, f32)> {
        let (level, block) = map.highest_block_at(x, y)?;
        (block.block_type() == crate::map::BlockType::Road
            && crate::map::slope_gradient(block.slope_type).is_none())
        .then_some((x as f32 + 0.5, y as f32 + 0.5, level as f32 + 1.0))
    };
    // A road tile far from every restart zone: the police car spawns off
    // the screen beside the restart zone the arrest restarts at.
    let mut arrest: Option<(f32, f32, f32)> = None;
    'outer: for y in 0..256i32 {
        for x in 0..256i32 {
            let Some(tile) = flat_road(x, y) else {
                continue;
            };
            let far = restarts
                .iter()
                .all(|(rx, ry)| (tile.0 - rx).abs().max((tile.1 - ry).abs()) >= 24.0);
            if far {
                arrest = Some(tile);
                break 'outer;
            }
        }
    }
    let arrest = arrest.expect("a road tile far from the restart zones");
    renderer.set_player(
        arrest.0,
        arrest.1,
        arrest.2,
        0.0,
        jumping_player_sprites(),
        Some(&map),
    );
    renderer.bust_player(true);

    // The countdown, the restart and the police car.
    let mut saw_pickup_car = false;
    let mut respawned = false;
    for _ in 0..200 {
        renderer.update_player(PlayerInput::default(), &map, 0.05);
        if renderer.police_pickup_car.is_some() {
            saw_pickup_car = true;
        }
        if saw_pickup_car && renderer.player().is_some_and(|p| !p.is_busted()) {
            respawned = true;
            break;
        }
    }
    assert!(saw_pickup_car, "the police car of the arrest is called");
    assert!(respawned, "the restart takes the player away");

    // The car reaches him, he boards, rides and is thrown out of the
    // moving car.
    let mut boarded = false;
    let mut thrown_out = false;
    for _ in 0..600 {
        renderer.update_player(PlayerInput::default(), &map, 0.05);
        let player = renderer.player().expect("player");
        if player.car_index().is_some() && renderer.police_pickup_car.is_some() {
            boarded = true;
        }
        if boarded && player.car_index().is_none() && renderer.police_pickup_car.is_none() {
            thrown_out = true;
            break;
        }
    }
    assert!(boarded, "the arrested player boards the police car");
    assert!(thrown_out, "the player is thrown out of the car");
    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the arrest is not a death");
}

/// A crew whose car stops nine tiles from the on-foot criminal drives
/// on, leaves the car within the hunt range and closes in on foot: the
/// exit must not fire beyond the eight tiles of the hunt on foot
/// (`kFpEight`, reG2 `Source/Police_38.cpp:1128`), or the ped steps
/// out, finds the criminal too far to hunt and climbs straight back
/// in - over and over, never closing in.
#[test]
fn the_crew_closes_in_from_nine_tiles() {
    let map = flat_road_map();
    let mut renderer = roadblock_renderer(1);
    // A pursuing car nine tiles east of the criminal: inside the range
    // in which the crew sees him, outside the range of the hunt.
    let mut car = traffic_car(
        109.5,
        121.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    car.z = 1.0;
    car.model = crate::cars::models::COPCAR;
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask {
        target: (100.0, 120.5, 1.0),
        crew: crate::renderer::traffic::CrewKind::Police,
        crew_out: false,
        route_dest: None,
    });
    renderer.parked_cars.push(car);

    let mut saw_crew_out = false;
    let mut closest = f32::MAX;
    for _ in 0..900 {
        renderer.tick_world(&map, 0.05, true);
        for ped in &renderer.peds {
            if matches!(ped.kind, PedKind::Crew(_)) {
                saw_crew_out = true;
                let dist = ((ped.x - 100.0).powi(2) + (ped.y - 120.5).powi(2)).sqrt();
                closest = closest.min(dist);
            }
        }
        if renderer.player().is_some_and(|player| player.is_busted()) {
            break;
        }
    }

    assert!(saw_crew_out, "the crew left its car");
    assert!(
        closest < 1.5,
        "a crew ped closed in on the criminal: closest {closest}"
    );
}

/// Taking a pursuing car away puts its whole crew on foot after the
/// thief.
///
/// `Police::SpawnCrewInCar` puts the leader and a passenger in the car;
/// when the player takes it, both get out (`Ped::PullDriverOutOfCar`,
/// the crew with `react_as_emergency_1` - they hunt the thief instead
/// of running away like an ordinary driver).
#[test]
fn hijacking_a_pursuing_car_puts_its_crew_on_foot() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);
    let mut car = traffic_car(
        100.5,
        121.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    car.z = 2.0;
    car.model = crate::cars::models::COPCAR;
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask {
        target: (100.0, 120.5, 2.0),
        crew: crate::renderer::traffic::CrewKind::Police,
        crew_out: false,
        route_dest: None,
    });
    renderer.parked_cars.push(car);

    assert!(renderer.hijack_car(0, &map), "the player takes the car");

    let car = &renderer.parked_cars[0];
    assert!(car.traffic.is_none(), "the AI of the car is gone");
    assert_eq!(
        car.kind,
        CarKind::ProtoRecycled,
        "the car belongs to the player"
    );
    let crew: Vec<_> = renderer
        .peds
        .iter()
        .filter(|ped| {
            matches!(
                ped.kind,
                PedKind::Crew(crate::renderer::traffic::CrewKind::Police)
            )
        })
        .collect();
    assert_eq!(crew.len(), 2, "the leader and the passenger get out");
    for ped in &crew {
        assert_eq!(
            ped.crew_car, None,
            "no car to return to: it is the thief's now"
        );
        assert_eq!(ped.health, 50, "the health of a first-star crew");
        assert_eq!(
            ped.weapon,
            Some(crate::weapons::WeaponType::Pistol.index()),
            "the pistol of the crew"
        );
    }
}

/// A crew ped beside a slow car pulls the criminal out of it.
///
/// The criminal in a slow car close by loses his driver to the crew
/// ped on foot (`objectives_enum::pull_driver_out_32`, reG2
/// `Source/Police_38.cpp:1183`).
#[test]
fn a_crew_ped_pulls_the_player_out_of_a_slow_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);

    // The car of the player, stopped; the player sits in it.
    let mut player_car = test_car(110.5, 121.5, 0.45, 0.45);
    player_car.z = 2.0;
    renderer.parked_cars.push(player_car);
    renderer.set_player(110.5, 121.5, 2.0, 270.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    // A crew ped on foot beside the car (his own car is the one at 0 -
    // the link only has to exist for the hunt).
    assert!(renderer.spawn_crew_peds(
        &map,
        None,
        crate::renderer::traffic::CrewKind::Police,
        109.5,
        121.5,
        2.0,
        270.0,
    ));

    for _ in 0..30 {
        renderer.tick_world(&map, 0.05, true);
        if renderer
            .player()
            .is_some_and(|player| player.car_index().is_none())
        {
            break;
        }
    }

    assert!(
        renderer.player().expect("the player").car_index().is_none(),
        "the crew ped pulled the player out of the car"
    );
}

/// A walking cop beside a stopped car pulls the driver out
/// (`objectives_enum::pull_driver_out_32`) instead of jittering against
/// the car: he can neither punch a driver nor shoot an unarmed one, so
/// the pull-out is his way to the arrest.
#[test]
fn a_walking_cop_pulls_the_player_out_of_a_stopped_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);

    // The car of the player, stopped; the player sits in it.
    let mut player_car = test_car(110.5, 121.5, 0.45, 0.45);
    player_car.z = 2.0;
    renderer.parked_cars.push(player_car);
    renderer.set_player(110.5, 121.5, 2.0, 270.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    // A walking cop a few tiles away.
    let mut cop = test_ped(108.5, 121.5, 2.0, 90.0);
    cop.kind = PedKind::Cop;
    cop.remap = 98;
    renderer.peds.push(cop);

    // The cop runs to the car and pulls the player out.
    let mut pulled = false;
    for _ in 0..300 {
        renderer.tick_world(&map, 0.05, true);
        if renderer
            .player()
            .is_some_and(|player| player.car_index().is_none())
        {
            pulled = true;
            break;
        }
    }
    assert!(pulled, "the walking cop pulled the player out of the car");
    // And the arrest follows on foot: the cop's first punch busts the
    // criminal instead of hurting him (`Ped::MeleeAttackStateMachine`,
    // `Ped.cpp:9652`).
    for _ in 0..300 {
        renderer.tick_world(&map, 0.05, true);
        if renderer.player().expect("the player").is_busted() {
            break;
        }
    }
    let player = renderer.player().expect("the player");
    assert!(player.is_busted(), "the cop busts the pulled-out criminal");
    assert!(!player.is_dead(), "the arrest is not a death");
    assert_eq!(player.health(), 100, "the arresting punch does no damage");
}

/// When the criminal escapes in a car, the crew goes back to its own
/// car and the car drives again.
///
/// The criminal too far or too fast for a hunt on foot sends the crew
/// back in (`enter_car_as_driver_35`, reG2
/// `Source/Police_38.cpp:1151`): the peds climb in and the car resumes
/// the chase in its car.
#[test]
fn the_crew_returns_to_the_car_when_the_player_escapes_in_a_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_wanted_level(1);

    // The pursuing car with its crew already out.
    let mut car = traffic_car(
        100.5,
        121.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    car.z = 2.0;
    car.model = crate::cars::models::COPCAR;
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask {
        target: (140.0, 121.5, 2.0),
        crew: crate::renderer::traffic::CrewKind::Police,
        crew_out: true,
        route_dest: None,
    });
    renderer.parked_cars.push(car);
    assert!(renderer.spawn_crew_peds(
        &map,
        Some(0),
        crate::renderer::traffic::CrewKind::Police,
        103.5,
        121.5,
        2.0,
        270.0,
    ));
    // The criminal sits in another car far away (stopped, but far).
    let mut far_car = test_car(140.5, 121.5, 0.45, 0.45);
    far_car.z = 2.0;
    renderer.parked_cars.push(far_car);
    renderer.set_player(140.5, 121.5, 2.0, 270.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(1));

    let mut back_in = false;
    for _ in 0..2000 {
        renderer.tick_world(&map, 0.05, true);
        let task = renderer.parked_cars[0]
            .traffic
            .as_ref()
            .and_then(|traffic| traffic.pursuit);
        if task.is_some_and(|task| !task.crew_out) {
            back_in = true;
            break;
        }
    }

    assert!(back_in, "the crew climbs back into its car");
    assert!(
        renderer
            .peds
            .iter()
            .all(|ped| !matches!(ped.kind, PedKind::Crew(_))),
        "no crew ped is left on foot"
    );
}

/// A crew car reaches a criminal across the city by its route
/// (`CarAI::GoToBlock_447CA0`): far from him it steers at the next
/// junction of the route of the junction graph instead of straight at
/// him through the buildings (where the straight chase wedges and the
/// crew is given up without ever arriving).
#[test]
fn a_crew_car_routes_to_the_criminal_across_the_city() {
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

    let flat_road = |x: i32, y: i32| -> Option<(f32, f32, f32)> {
        let (level, block) = map.highest_block_at(x, y)?;
        (block.block_type() == crate::map::BlockType::Road
            && crate::map::slope_gradient(block.slope_type).is_none())
        .then_some((x as f32 + 0.5, y as f32 + 0.5, level as f32 + 1.0))
    };
    // The crew starts on a road near the middle of Downtown; the
    // criminal stands on a road at least 24 tiles away, not on the same
    // straight.
    let start = (110..150)
        .flat_map(|y| (110..150).map(move |x| (x, y)))
        .find_map(|(x, y)| flat_road(x, y))
        .expect("a road tile");
    let mut criminal: Option<(f32, f32, f32)> = None;
    let mut best_dev = i32::MAX;
    for y in 0..256 {
        for x in 0..256 {
            let Some(tile) = flat_road(x, y) else {
                continue;
            };
            let dist = (tile.0 - start.0).abs().max((tile.1 - start.1).abs()) as i32;
            if !(24..=36).contains(&dist) || tile.0 == start.0 || tile.1 == start.1 {
                continue;
            }
            let dev = (dist - 28).abs();
            if dev < best_dev {
                best_dev = dev;
                criminal = Some(tile);
            }
        }
    }
    let criminal = criminal.expect("a road tile across the city");
    renderer.set_player(
        criminal.0,
        criminal.1,
        criminal.2,
        0.0,
        jumping_player_sprites(),
        Some(&map),
    );
    renderer.add_wanted_points(600);
    renderer.police_pursuit = Some(PolicePursuit {
        state: PursuitState::Active,
        timer: 250,
        last_seen: criminal,
        pending: None,
        gave_up: false,
    });
    let mut car = traffic_car(
        start.0,
        start.1,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    car.z = start.2;
    car.model = crate::cars::models::COPCAR;
    car.kind = CarKind::PoliceUnit;
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask {
        target: criminal,
        crew: crate::renderer::traffic::CrewKind::Police,
        crew_out: false,
        route_dest: None,
    });
    renderer.parked_cars.push(car);

    let mut min_dist = f32::INFINITY;
    let mut routed = false;
    for tick in 0..3000 {
        if tick % 200 == 0 {
            // The wanted level does not cool down while the pursuit runs.
            renderer.add_wanted_points(0);
        }
        renderer.tick_world(&map, 1.0 / 30.0, true);
        if let Some(task) = renderer.parked_cars[0]
            .traffic
            .as_ref()
            .and_then(|traffic| traffic.pursuit)
        {
            if task.route_dest.is_some() {
                routed = true;
            }
        }
        let mut nearest = ((renderer.parked_cars[0].x - criminal.0).powi(2)
            + (renderer.parked_cars[0].y - criminal.1).powi(2))
        .sqrt();
        for ped in &renderer.peds {
            if ped.health > 0 && matches!(ped.kind, PedKind::Crew(_)) {
                let d = ((ped.x - criminal.0).powi(2) + (ped.y - criminal.1).powi(2)).sqrt();
                nearest = nearest.min(d);
            }
        }
        min_dist = min_dist.min(nearest);
        if min_dist < 8.0 {
            break;
        }
    }
    assert!(routed, "the crew drove by the route of the junction graph");
    assert!(
        min_dist < 8.0,
        "the crew reached the criminal across the city (within exit range): {min_dist}"
    );
}

/// The crew leaves its car when the criminal stands on the pavement
/// beside the road (`leave_car_36`): the road top is one level above
/// the pavement, and that step does not hold the crew in the car.
#[test]
fn the_crew_leaves_its_car_when_the_criminal_stands_on_the_pavement() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The player on foot on the pavement (z = 1), the road a level up.
    renderer.set_player(100.5, 119.5, 1.0, 0.0, jumping_player_sprites(), None);
    renderer.add_wanted_points(600);
    let mut car = traffic_car(
        104.5,
        121.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    car.z = 2.0;
    car.traffic.as_mut().expect("the traffic state").pursuit = Some(PursuitTask {
        target: (100.5, 119.5, 1.0),
        crew: crate::renderer::traffic::CrewKind::Police,
        crew_out: false,
        route_dest: None,
    });
    renderer.parked_cars.push(car);

    renderer.service_police(&map);

    let crew = renderer
        .peds
        .iter()
        .filter(|ped| matches!(ped.kind, PedKind::Crew(_)))
        .count();
    assert!(crew > 0, "the crew stepped out over the kerb: {crew} peds");
}

/// Hijacking a car beside a patrol police car alerts it
/// (`ReportCrimeForPed` of the theft, `vehicles_hijacked_5`, and
/// `Police::TryAssignCarCrewToCriminal_5706E0`): the recent crime timer
/// starts, the patrol car joins the pursuit and the wanted level rises
/// to the first star.
#[test]
fn hijacking_a_car_beside_a_police_car_alerts_it() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.set_player(102.5, 121.5, 2.0, 90.0, jumping_player_sprites(), None);
    // The victim two tiles east, the patrol cop car four tiles west.
    renderer.parked_cars.push(traffic_car(
        104.5,
        121.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    ));
    let mut cop = traffic_car(
        98.5,
        121.5,
        0.45,
        0.45,
        crate::renderer::traffic::arrows::ROAD_LEFT,
    );
    cop.model = crate::cars::models::COPCAR;
    renderer.parked_cars.push(cop);

    assert!(renderer.hijack_car(0, &map), "the car had a driver");

    assert!(renderer.recent_crime > 0, "the theft is a reported crime");
    let task = renderer.parked_cars[1]
        .traffic
        .as_ref()
        .and_then(|traffic| traffic.pursuit);
    assert!(task.is_some(), "the patrol car joined the pursuit");
    assert!(
        renderer.wanted_points >= 600,
        "the engagement raised the first star: {}",
        renderer.wanted_points
    );
}
