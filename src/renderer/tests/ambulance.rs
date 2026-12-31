//! The ambulance service: the dead queue up as patients, the paramedic
//! crews revive them.
//!
//! The engine's `AmbulanceService` (reG2 `Source/AmbulanceService.cpp`):
//! a corpse with a road near it queues up (at most 25), a task takes it
//! (two slots, ten patients each), the crew spawns a `MEDICAR` after its
//! 300-tick spawn delay, drives to the road of the target, halts within
//! eight tiles and revives the patients - the paramedic stands at the
//! corpse for 50 ticks (`mReviveTicks == 50`) and the corpse comes back
//! as a live civilian that runs from the scene.

use super::common::{road_map, test_ped, test_renderer, traffic_renderer, walkable_flat_map};
use crate::cars::models::MEDICAR;
use crate::renderer::ambulance::{
    tick_ped_ambulance_duty, AmbulanceDuty, TaskState, MAX_PATIENTS, REVIVE_TICKS,
    SPAWN_DELAY_TICKS, SPAWN_GIVEUP_TICKS,
};
use crate::renderer::peds::{PedDeath, PedKind, PED_BODY_TIME};
use crate::renderer::traffic::{CarKind, ParkedCarSprite};

/// A dead civilian near a road becomes a patient of a new task.
///
/// `AmbulanceService::ProcessPatientQueue_4FA500`: the corpse queues,
/// `FindNearbyTileMatchingSlopeType(ROAD)` finds the road tile of the
/// target and `AllocateTaskSlot_4FA4B0` allocates one of the two slots.
#[test]
fn a_dead_ped_near_a_road_becomes_a_patient() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A civilian killed on the road.
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);
    assert_eq!(renderer.peds[0].dead_timer, PED_BODY_TIME);

    renderer.service_ambulance(&map);

    // The patient left the queue and the task took it.
    assert!(renderer.ambulance.queue.is_empty());
    assert!(renderer.ambulance.tasks[0].in_use);
    assert_eq!(renderer.ambulance.tasks[0].patients.len(), 1);
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::WaitingSpawn);
    // The target is the road tile near the corpse (the road is at y = 121).
    let target = renderer.ambulance.tasks[0].target;
    assert!(
        (target.1 - 121.5).abs() < 1.0,
        "the target is the road tile"
    );
    // The spawn delay of the crew runs first (300 ticks).
    assert_eq!(
        renderer.ambulance.tasks[0].spawn_delay,
        SPAWN_DELAY_TICKS - 1
    );
}

/// The ambulance spawns on the road of the target after its spawn delay.
///
/// `EmergencyCrew::Service_5CC480`: the crew counts its `mSpawnDelay`
/// (300 ticks) down and then spawns the `MEDICAR`
/// (`SpawnCarAtRoadDirection`, `EmergencyCrewPool.cpp:636`); the lights
/// switch on when the crew spawns (`ActivateEmergencyLights`).
#[test]
fn the_ambulance_spawns_after_its_spawn_delay() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);

    // The first call allocates the task (the spawn delay counts down with
    // it); the spawn delay of 300 ticks ends with the 300th call.
    renderer.service_ambulance(&map);
    for _ in 0..SPAWN_DELAY_TICKS - 1 {
        renderer.service_ambulance(&map);
    }

    let car = renderer
        .parked_cars
        .iter()
        .position(|car| car.model == MEDICAR)
        .expect("the ambulance");
    // `car_kind::paramedic_car_4`: the ambulances have their own counter.
    assert_eq!(renderer.parked_cars[car].kind, CarKind::Ambulance);
    assert!(renderer.parked_cars[car].emergency_lights);
    let drive = renderer.parked_cars[car]
        .traffic
        .as_ref()
        .and_then(|traffic| traffic.ambulance)
        .expect("the chase task");
    assert!(!drive.halted);
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Driving);
    assert_eq!(renderer.ambulance.tasks[0].car, Some(car));
}

/// The crew halts at the patient, steps out, and revives the corpse into
/// a live civilian that runs from the scene.
///
/// `AmbulanceTask::HandleObjectiveState_4FAAC0`: within eight tiles the
/// car halts (`HaltAIDriving`), the paramedics walk to the patient
/// (`goto_char_on_foot_16`), stand at it and revive it - while the
/// objective is passed `mReviveTicks` counts to 50, then the patient gets
/// health 100, the walking state, the flee objective and the dummy type.
#[test]
fn the_crew_revives_the_patient() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);

    // The task and the ambulance.
    renderer.service_ambulance(&map);
    for _ in 0..SPAWN_DELAY_TICKS - 1 {
        renderer.service_ambulance(&map);
    }
    let car = renderer
        .parked_cars
        .iter()
        .position(|car| car.model == MEDICAR)
        .expect("the ambulance");

    // The arrival: the car spawned within eight tiles of its target, so
    // it halts and the crew steps out.
    renderer.service_ambulance(&map);
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Servicing);
    assert!(renderer.parked_cars[car]
        .traffic
        .as_ref()
        .and_then(|traffic| traffic.ambulance)
        .is_some_and(|drive| drive.halted));
    // The two paramedics (`SpawnParamedicCrew_4FA820`: the leader and
    // the member).
    let crew = renderer
        .peds
        .iter()
        .filter(|ped| ped.ambulance.is_some())
        .count();
    assert_eq!(crew, 2);
    assert!(renderer.peds.iter().any(|ped| ped
        .ambulance
        .as_ref()
        .is_some_and(|duty| duty.target.is_some())));

    // The paramedic walks to the patient, stands at it for the revive
    // ticks and the service revives the corpse.
    let mut revived = false;
    for _ in 0..200 {
        renderer.tick_peds(&map);
        renderer.service_ambulance(&map);
        if renderer
            .peds
            .iter()
            .any(|ped| ped.ambulance.is_none() && ped.health > 0)
        {
            revived = true;
            break;
        }
    }
    assert!(revived, "the patient was revived");
    let survivor = renderer
        .peds
        .iter()
        .find(|ped| ped.ambulance.is_none())
        .expect("the revived ped");
    // The revival (`HandleObjectiveState`: `set_health(100)`, the walking
    // state, `flee_on_foot_till_safe_1`, `dummy_3`, `run_away_3`).
    assert_eq!(survivor.health, 100);
    assert_eq!(survivor.dead_timer, 0);
    assert!(survivor.corpse.is_none());
    assert_eq!(survivor.kind, PedKind::Dummy);
    assert!(survivor.flee_from.is_some());
    assert!(survivor.threat_flee);
    assert_eq!(survivor.state, 4);
    // The crew boarded and the task drives off (`mDone` →
    // `ResumeAIDriving` → `clean_up_5`).
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Leaving);
    assert!(renderer.parked_cars[car]
        .traffic
        .as_ref()
        .and_then(|traffic| traffic.ambulance)
        .is_none());
}

/// A corpse with no road near it never gets an ambulance
/// (`dead_no_ambulance_50`).
#[test]
fn a_corpse_with_no_road_nearby_never_gets_an_ambulance() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // Far from the road at y = 121 (the road search walks sixteen tile
    // rings around the corpse).
    renderer.peds.push(test_ped(100.5, 100.5, 1.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);

    renderer.service_ambulance(&map);

    assert_eq!(renderer.ambulance.rejected.len(), 1);
    assert!(renderer.ambulance.queue.is_empty());
    assert!(renderer.ambulance.tasks.iter().all(|task| !task.in_use));
    // The rejected corpse does not queue again while its body lies.
    renderer.service_ambulance(&map);
    assert_eq!(renderer.ambulance.rejected.len(), 1);
    assert!(renderer.ambulance.queue.is_empty());
}

/// The patient queue holds at most 25 corpses
/// (`TryAddPatient_4FA470`: `mCorpseCount >= 25` refuses a new patient).
#[test]
fn the_patient_queue_holds_at_most_25_corpses() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // Thirty corpses, eight tiles apart (no task reuse between them).
    for index in 0..30 {
        renderer
            .peds
            .push(test_ped(5.0 + 8.0 * index as f32, 122.5, 1.0, 0.0));
    }
    for ped in renderer.peds.iter_mut() {
        ped.take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);
    }

    renderer.service_ambulance(&map);

    // The registration caps at 25 and the processing takes one of them.
    assert_eq!(renderer.ambulance.queue.len(), MAX_PATIENTS - 1);
    assert!(renderer.ambulance.tasks[0].in_use);
    assert_eq!(renderer.ambulance.tasks[0].patients.len(), 1);
}

/// A corpse within eight tiles of an in-use task joins that task instead
/// of allocating a new one (`ProcessPatientQueue_4FA500`: `kFpEight`,
/// `mPatientCount < 10`).
#[test]
fn a_patient_near_an_active_task_joins_it() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds.push(test_ped(104.5, 121.5, 2.0, 0.0));
    for ped in renderer.peds.iter_mut() {
        ped.take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);
    }

    // The first corpse takes a task; the second one (four tiles away)
    // joins it.
    renderer.service_ambulance(&map);
    renderer.service_ambulance(&map);

    assert_eq!(
        renderer
            .ambulance
            .tasks
            .iter()
            .filter(|task| task.in_use)
            .count(),
        1
    );
    assert_eq!(renderer.ambulance.tasks[0].patients.len(), 2);
}

/// The duty of a paramedic: walk to the patient, stand at it and count
/// the revive ticks (`tick_ped_ambulance_duty`).
#[test]
fn the_duty_walks_to_the_patient_and_counts_the_revive_ticks() {
    let map = walkable_flat_map();
    let cars: Vec<ParkedCarSprite> = Vec::new();
    let mut ped = test_ped(100.0, 120.0, 2.0, 0.0);
    ped.ambulance = Some(AmbulanceDuty {
        gen: 1,
        target: Some((102.0, 120.0, 2.0)),
        wait: 0,
        revive: false,
    });

    // The walk: two tiles at the run speed (3/64 per tick).
    for _ in 0..30 {
        tick_ped_ambulance_duty(&mut ped, &map, &cars);
    }
    assert!(ped.x > 100.0, "the paramedic walks to the patient");
    assert!(!ped.ambulance.as_ref().is_some_and(|duty| duty.revive));

    // The stand: the revive ticks count to 50 (`mReviveTicks == 50`).
    for _ in 0..(REVIVE_TICKS + 60) {
        tick_ped_ambulance_duty(&mut ped, &map, &cars);
    }
    assert!(ped.ambulance.as_ref().is_some_and(|duty| duty.revive));
    assert!(ped
        .ambulance
        .as_ref()
        .is_some_and(|duty| duty.wait >= REVIVE_TICKS));
}

/// A crew without a car after 500 ticks gives up
/// (`mSpawnWaitTicks > 500`, `UpdateState_4FB330`): its patients go back
/// to the queue and the task leaves.
#[test]
fn the_task_gives_up_after_500_spawn_ticks() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);

    renderer.service_ambulance(&map);
    assert!(renderer.ambulance.tasks[0].in_use);

    // The give-up wait is over: the task fails.
    renderer.ambulance.tasks[0].spawn_wait = SPAWN_GIVEUP_TICKS;
    renderer.service_ambulance(&map);
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Leaving);
    // The patient went back to the queue (`clean_up_5` re-queues).
    assert_eq!(renderer.ambulance.queue.len(), 1);

    // The leaving task frees its slot.
    renderer.service_ambulance(&map);
    assert!(!renderer.ambulance.tasks[0].in_use);
}

/// A wrecked ambulance fails its task: the patient goes back to the queue
/// and the task leaves.
#[test]
fn a_wrecked_ambulance_fails_its_task() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);

    renderer.service_ambulance(&map);
    for _ in 0..SPAWN_DELAY_TICKS - 1 {
        renderer.service_ambulance(&map);
    }
    let car = renderer
        .parked_cars
        .iter()
        .position(|car| car.model == MEDICAR)
        .expect("the ambulance");
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Driving);

    // The car wrecks.
    renderer.parked_cars[car].is_wreck = true;
    renderer.service_ambulance(&map);

    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Leaving);
    assert_eq!(renderer.ambulance.queue.len(), 1);
}

/// A removed ambulance car fails its task: `remove_car` rebases the car
/// index of the task to `None` and the service sends the patient back to
/// the queue.
#[test]
fn a_removed_ambulance_car_fails_its_task() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.peds.push(test_ped(100.5, 121.5, 2.0, 0.0));
    renderer.peds[0].take_damage(100, PedDeath::Killed, None, &mut renderer.ped_rng);

    renderer.service_ambulance(&map);
    for _ in 0..SPAWN_DELAY_TICKS - 1 {
        renderer.service_ambulance(&map);
    }
    assert_eq!(renderer.ambulance.tasks[0].car, Some(0));

    // The car leaves the world (the wrecks of the world take it away).
    renderer.remove_car(0);
    assert_eq!(renderer.ambulance.tasks[0].car, None);

    renderer.service_ambulance(&map);
    assert_eq!(renderer.ambulance.tasks[0].state, TaskState::Leaving);
    assert_eq!(renderer.ambulance.queue.len(), 1);
}

/// The service runs on the test renderer without a corpse: nothing
/// happens, nothing panics.
#[test]
fn the_service_is_quiet_without_patients() {
    let map = road_map();
    let mut renderer = test_renderer();
    renderer.set_player(
        100.0,
        120.5,
        2.0,
        90.0,
        super::common::jumping_player_sprites(),
        None,
    );
    renderer.screen_rect = super::common::ped_screen();
    for _ in 0..10 {
        renderer.service_ambulance(&map);
    }
    assert!(renderer.ambulance.queue.is_empty());
    assert!(renderer.ambulance.tasks.iter().all(|task| !task.in_use));
}
