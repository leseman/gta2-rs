//! The ambulance service (`AmbulanceService`).
//!
//! The engine's `AmbulanceService` (reG2 `Source/AmbulanceService.cpp`)
//! answers the dead of the street: every corpse that is not a player and
//! not a script ped queues up as a patient when its lying timer expires
//! (`char.cpp:5944`: the objective `dead_patient_28`, fed to
//! `AmbulanceService::TryAddPatient` at `Ped.cpp:4830`), and the service
//! sends paramedic crews to revive them.
//!
//! **The patient queue** (`TryAddPatient_4FA470`): the corpse goes to the
//! front of `mPatientQueue`, at most 25 corpses at once (`mCorpseCount >=
//! 25` refuses a new one).  `ProcessPatientQueue_4FA500` runs once per
//! tick and takes **one** patient:
//!
//! - a corpse whose nearest sprite is a car (`IsNearestSpriteACar` - the
//!   body lies on or next to a car) goes back to the front of the queue
//!   and the queue waits for the car to move;
//! - a corpse with no road tile near it
//!   (`PathFinder::FindNearbyTileMatchingSlopeType(ROAD)`, a 32x32 window
//!   around the body, `PathFinder.cpp:898`) never gets an ambulance - the
//!   engine marks it with `dead_no_ambulance_50` and leaves the body;
//! - a corpse within eight tiles (`kFpEight_6F6FC0`) of the target of an
//!   in-use task whose crew leader is alive and that holds fewer than ten
//!   patients (`mPatientCount < 10`) joins that task;
//! - otherwise a new task is allocated (`AllocateTaskSlot_4FA4B0`: the
//!   service holds two task slots, `mTasks[2]`) with the road tile of the
//!   corpse as its target and an `EmergencyCrew` of the pool
//!   (`crew_type::paramedic_1`, state `spawn_car_3`, spawn delay 300).
//!   With no slot free the engine drops the patient.
//!
//! **The task** (`AmbulanceTask::UpdateState_4FB330`): the crew counts
//! down its spawn delay (300 ticks, `EmergencyCrew::Service_5CC480`) and
//! then spawns the ambulance **off the screen** on a road that leads to
//! the target (`CarManager::SpawnCarAtRoadDirection` with
//! `car_model_enum::MEDICAR`, `EmergencyCrewPool.cpp:636`, over
//! `SpawnCarOnRoadNetwork_444A70`: `FindOffScreenRoute_58A130` searches
//! the junction graph from the target junction until a junction is
//! entirely off the screen, then the car is placed on the first
//! off-screen, invisible, free tile back along the road and drives the
//! route to the target - it never appears in front of the player); a
//! crew without a car after 500 ticks (`mSpawnWaitTicks > 500`) gives
//! up and its patients go back to the queue (`clean_up_5`).  The crew
//! is two paramedics
//! (`SpawnParamedicCrew_4FA820`: the occupation `paramedic_23`, the type
//! `special_ped_4`, the remap `ped_remap_medic`, the civilian art, the run
//! speed `sParamedicRunSpeed` ≈ 0.4 tiles per tick); the leader drives to
//! the target with the objective `goto_area_in_car_14`.  Within eight
//! tiles of the target the car halts (`HaltAIDriving`) and the crew steps
//! out (`HandleObjectiveState_4FAAC0`): every paramedic walks to a patient
//! (`goto_char_on_foot_16`), stands at it and revives it - while the
//! objective is passed, `mReviveTicks` counts up and at 50 the patient is
//! revived: health 100, the walking state, the objective
//! `flee_on_foot_till_safe_1` with the threat reaction `run_away_3`, the
//! type `dummy_3` and the occupation `dummy` - a live civilian that runs
//! from the scene.  A dead paramedic becomes a patient itself
//! (`HandlePedDeath_4FA330`, `Ped.cpp:11701`).  When nobody had anything
//! left to do (`mDone`) the crew climbs back into the car
//! (`enter_car_as_driver_35` → `in_car_10`), the car resumes its AI driving
//! (`ResumeAIDriving`, `EvaluatePickupState_4FA9D0`) and drives off; the
//! crew car and the crew are despawned when nobody has seen them for
//! `mIdleLimit` = 150 ticks
//! (`CleanupExpiredEntities_5CC1C0`, `EmergencyCrewPool.cpp:62`), and the
//! patients a task ends with go back to the queue (`clean_up_5`).
//!
//! **The rebuild keeps the state machine of the engine, not its peds with
//! objectives**: the patients are the *places* of the corpses (a corpse
//! never moves, so its place keys it in the queue), the crew peds are found
//! by the generation of their task (the ped pool shifts on removal, so no
//! ped index is kept), and the crew car is a traffic car with an
//! [`AmbulanceDrive`](super::traffic::AmbulanceDrive) chase task that the
//! traffic AI drives straight at the target - the same chase the police
//! pursuit uses (`CarAI::UpdateChase_44E0C0`, `traffic/ai.rs`).  The crew
//! peds materialize beside the car when it halts, like the crew peds of
//! the police (`traffic/police.rs`), and they leave the world when the task
//! ends (the crew boarding of `tick_peds`); the car rejoins the traffic
//! and drives off.  The deviations from the engine are documented at every
//! step below.

use super::peds::{
    angle_between, cars_block_move_index, ped_ground, step_ped_toward, EmergencyOccupant, Ped,
    PedKind, PED_FLEE_TICKS, PED_GRAPHIC_CIVILIAN, PED_HALF_SIZE, PED_REMAP_MEDIC,
};
use super::player::{
    FrameAnim, RUN_FRAMES, RUN_FRAME_DELAY, STANDING_FRAMES, STANDING_FRAME_DELAY,
};
use super::traffic::arrows::{arrow_direction_of, ROAD_LEFT, ROAD_RIGHT};
use super::traffic::police::ring_tiles;
use super::traffic::spawn::{
    rect_blocked_by_map, rect_overlaps_cars, rect_overlaps_peds, rect_overlaps_zone,
    rect_visible_to_view, SpawnRect, SPAWN_BLOCKED_ZONE_TYPE,
};
use super::traffic::{CarKind, DriverPed, ParkedCarSprite, TrafficState, RUN_AWAY_3};
use super::MapRenderer;
use crate::cars::alarm::CarAlarm;
use crate::cars::doors::CarDoors;
use crate::cars::engine::EngineStatus;
use crate::cars::horn::Horn;
use crate::cars::models::MEDICAR;
use crate::cars::CarDamage;
use crate::map::{slope_gradient, BlockType, GmpMap};
use crate::sty::{SpritePalette, StySprite};
use std::collections::VecDeque;

/// The patient queue holds at most this many corpses
/// (`AmbulanceService::TryAddPatient_4FA470`: `mCorpseCount >= 25`
/// refuses a new patient, reG2 `Source/AmbulanceService.cpp:120`).
pub(in crate::renderer) const MAX_PATIENTS: usize = 25;

/// A task holds at most this many patients
/// (`mPatientCount < 10`, `ProcessPatientQueue_4FA500`).
pub(in crate::renderer) const MAX_TASK_PATIENTS: usize = 10;

/// The task slots of the service (`AmbulanceService::mTasks[2]`,
/// `AmbulanceService.hpp`).
pub(in crate::renderer) const TASK_SLOTS: usize = 2;

/// The spawn delay of the crew (`EmergencyCrew::mSpawnDelay = 300`,
/// `ProcessPatientQueue_4FA500`; `EmergencyCrew::Service_5CC480` counts it
/// down before the first spawn attempt).
pub(in crate::renderer) const SPAWN_DELAY_TICKS: u32 = 300;

/// The crew gives up after this many ticks without a car
/// (`mSpawnWaitTicks > 500`, `AmbulanceTask::UpdateState_4FB330`).
pub(in crate::renderer) const SPAWN_GIVEUP_TICKS: u32 = 500;

/// The paramedic stands at the patient this many ticks before it revives
/// it (`mReviveTicks == 50`, `HandleObjectiveState_4FAAC0`).
pub(in crate::renderer) const REVIVE_TICKS: u32 = 50;

/// The crew halts within this many tiles of its target
/// (`kFpEight_6F6FC0`, `AmbulanceService.cpp:436`); a patient within the
/// same range joins an in-use task.
pub(in crate::renderer) const ARRIVE_TILES: f32 = 8.0;

/// The crew car and the crew are despawned when nobody has seen them for
/// this many ticks (`EmergencyCrew::mIdleLimit = 150`,
/// `EmergencyCrewPool.cpp:62`).
pub(in crate::renderer) const IDLE_LIMIT: u32 = 150;

/// The road search around a corpse walks this many tile rings
/// (`PathFinder::FindNearbyTileMatchingSlopeType` grids a 32x32 window
/// around the corpse - sixteen tiles in every direction,
/// `PathFinder.cpp:912`).
pub(in crate::renderer) const ROAD_SEARCH_TILES: i32 = 16;

/// The spawn scan walks this many tile rings around the target until it
/// finds a road tile off the screen.  The engine searches the junction
/// graph from the target junction until a junction is entirely off the
/// screen (`RouteFinder::FindOffScreenRoute_58A130` →
/// `SearchUntilOffScreen`, `RouteFinder.cpp:1131`) and then walks back
/// along the road to the first off-screen, invisible, free tile
/// (`CarManager::SpawnCarOnRoadNetwork_444A70`, `Car.cpp:1179`); **a
/// rebuild simplification**: the ring scan of the police dispatch
/// ([`super::traffic::police::DISPATCH_SEARCH_TILES`]) takes the first
/// such tile, and the chase drives the car straight to the target
/// instead of along the route.
pub(in crate::renderer) const SPAWN_SEARCH_TILES: i32 = 48;

/// The revival takes the nearest settled corpse within this many tiles of
/// the place the paramedic stands at.  **A rebuild simplification**: the
/// engine revives the patient ped by pointer
/// (`set_objective_target_ped(pPatient)`); the rebuild keys patients by
/// place, so the revival scans for the nearest body.
pub(in crate::renderer) const REVIVE_RANGE: f32 = 1.5;

/// The paramedic stops walking this close to its patient (tiles, Chebyshev).
/// **A rebuild simplification**: the engine's objective `goto_char_on_foot_16`
/// passes on arrival at the patient ped.
pub(in crate::renderer) const DUTY_ARRIVE: f32 = 0.6;

/// The speed of the ambulance car, in tiles per logic tick: the police
/// chase speed (`POLICE_PURSUIT_MAX_SPEED`, `traffic/police.rs`).  The
/// engine drives the crew car at the run speed of its driver
/// (`CarAI::UpdateChase_44E0C0`: `mMaxSpeed = mDriver->mRunSpeed`), which
/// for the paramedic is `sParamedicRunSpeed` = `Fix16(0x1999, 0)` ≈ 0.4
/// tiles per tick (`AmbulanceService.cpp:21`).
pub(in crate::renderer) const AMBULANCE_MAX_SPEED: f32 = 0.2;

/// The state of an ambulance task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum TaskState {
    /// `crew_state::spawn_car_3`: the crew counts down its spawn delay and
    /// waits for the ambulance to spawn on the road of the target.
    WaitingSpawn,
    /// The ambulance drives to the target (the engine: the crew drives with
    /// the objective `goto_area_in_car_14`, `HandleObjectiveState`).
    Driving,
    /// `crew_state::update_6`: the crew is on foot, reviving the patients
    /// one by one (`HandleObjectiveState_4FAAC0`).
    Servicing,
    /// `crew_state::clean_up_5`: the task ends; the car drives off and is
    /// taken away when nobody sees it for [`IDLE_LIMIT`] ticks
    /// (`CleanupExpiredEntities_5CC1C0`).
    Leaving,
}

/// The ambulance duty of a paramedic (`AmbulanceTask::SpawnParamedicCrew`,
/// reG2 `Source/AmbulanceService.cpp:4FA820`): the patient it walks to and
/// revives.  The ped carries it (`Ped::ambulance`); the service finds the
/// crew by the generation of its task, because the ped pool shifts on
/// removal and no ped index survives.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct AmbulanceDuty {
    /// The generation of the task the paramedic serves
    /// (`AmbulanceService::gen`).
    pub(in crate::renderer) gen: u32,
    /// The place of the corpse the paramedic walks to; `None` while it
    /// waits beside its car for a patient.
    pub(in crate::renderer) target: Option<(f32, f32, f32)>,
    /// The ticks the paramedic has stood at the patient (`mReviveTicks`,
    /// counts to [`REVIVE_TICKS`]).
    pub(in crate::renderer) wait: u32,
    /// The stand is over: the service revives the patient and clears the
    /// duty (`mReviveTicks == 50` in `HandleObjectiveState`).
    pub(in crate::renderer) revive: bool,
}

/// One ambulance task (`AmbulanceTask`, `AmbulanceService.hpp`).
#[derive(Debug, Clone)]
pub(in crate::renderer) struct AmbulanceTask {
    /// `AmbulanceTask::mInUse`.
    pub(in crate::renderer) in_use: bool,
    /// The generation of the task: every new task takes the next one and
    /// the crew peds carry it (`AmbulanceDuty::gen`).
    pub(in crate::renderer) gen: u32,
    /// The state machine state.
    pub(in crate::renderer) state: TaskState,
    /// `mTargetX/Y/Z`: the road tile the crew drives to - the tile
    /// `FindNearbyTileMatchingSlopeType(ROAD)` found near the first
    /// patient.
    pub(in crate::renderer) target: (f32, f32, f32),
    /// `mPatients`: the places of the corpses still to be picked up, at
    /// most [`MAX_TASK_PATIENTS`] (`mPatientCount < 10`).
    pub(in crate::renderer) patients: Vec<(f32, f32, f32)>,
    /// The ambulance car: its index in the pool of the cars.  A gone car
    /// leaves the task without one (`MapRenderer::remove_car` rebases it);
    /// the task fails and its patients go back to the queue.
    pub(in crate::renderer) car: Option<usize>,
    /// `EmergencyCrew::mSpawnDelay`: counts down from
    /// [`SPAWN_DELAY_TICKS`] before the first spawn attempt.
    pub(in crate::renderer) spawn_delay: u32,
    /// `EmergencyCrew::mSpawnWaitTicks`: counts up from the allocation;
    /// the crew gives up after [`SPAWN_GIVEUP_TICKS`].
    pub(in crate::renderer) spawn_wait: u32,
    /// The unseen-ticks countdown of a task that leaves
    /// (`EmergencyCrew::mIdleLimit`).
    pub(in crate::renderer) idle: u32,
}

impl AmbulanceTask {
    /// A free task slot (`AmbulanceTask::ClearTask_4FA7D0`).
    fn fresh() -> Self {
        Self {
            in_use: false,
            gen: 0,
            state: TaskState::WaitingSpawn,
            target: (0.0, 0.0, 0.0),
            patients: Vec::new(),
            car: None,
            spawn_delay: 0,
            spawn_wait: 0,
            idle: 0,
        }
    }
}

/// The ambulance service (`AmbulanceService`, reG2
/// `Source/AmbulanceService.cpp`): the patient queue and the two task
/// slots.
#[derive(Debug, Clone)]
pub(in crate::renderer) struct AmbulanceService {
    /// The task generation counter (see [`AmbulanceTask::gen`]).
    pub(in crate::renderer) gen: u32,
    /// The task slots (`AmbulanceService::mTasks[2]`).
    pub(in crate::renderer) tasks: [AmbulanceTask; TASK_SLOTS],
    /// `mPatientQueue`: the places of the corpses waiting for an
    /// ambulance, at most [`MAX_PATIENTS`].
    pub(in crate::renderer) queue: VecDeque<(f32, f32, f32)>,
    /// The corpses no road was found near (`dead_no_ambulance_50`,
    /// `ProcessPatientQueue_4FA500`): they never get an ambulance; the
    /// list keeps the registration scan from queueing them again while
    /// their body lies on the ground.
    pub(in crate::renderer) rejected: Vec<(f32, f32, f32)>,
}

impl Default for AmbulanceService {
    fn default() -> Self {
        Self {
            gen: 0,
            tasks: std::array::from_fn(|_| AmbulanceTask::fresh()),
            queue: VecDeque::new(),
            rejected: Vec::new(),
        }
    }
}

impl AmbulanceService {
    /// A fresh service (`AmbulanceService::init_4FA310`).
    pub(in crate::renderer) fn new() -> Self {
        Self::default()
    }
}

impl MapRenderer {
    /// The ambulance service of the tick
    /// (`AmbulanceService::AmbulancesService_4FA790`, serviced at
    /// `Game.cpp:596` between the emergency crew pool and the police):
    /// register the new corpses, sweep the ones whose body is gone,
    /// process one patient of the queue and run the task slots.
    pub(in crate::renderer) fn service_ambulance(&mut self, map: &GmpMap) {
        self.sweep_patients();
        self.register_patients();
        self.process_patient_queue(map);
        for index in 0..self.ambulance.tasks.len() {
            if !self.ambulance.tasks[index].in_use {
                continue;
            }
            // `UpdateState_4FB330`: the patients that are no longer
            // corpses left the task in the sweep above
            // (`mPatients.RemoveNonCorpses`).
            let state = self.ambulance.tasks[index].state;
            match state {
                TaskState::WaitingSpawn => self.update_waiting_spawn(map, index),
                TaskState::Driving => self.update_driving(map, index),
                TaskState::Servicing => self.update_servicing(index),
                TaskState::Leaving => self.update_leaving(index),
            }
        }
    }

    /// Register the new patients: every settled corpse of the street
    /// population.
    ///
    /// The engine queues a corpse when its lying timer expires
    /// (`char.cpp:5944`: the objective `dead_patient_28` for every ped
    /// but the player and the script peds; `Ped.cpp:4830` feeds it to
    /// `TryAddPatient`, whose cap is [`MAX_PATIENTS`] corpses).  The
    /// rebuild queues every settled corpse of the street population -
    /// **a rebuild simplification**: the corpses do not move, so their
    /// place keys them in the queue instead of a ped pointer, and the
    /// engine's lying-timer delay is skipped (the corpse queues the tick
    /// it settles).
    fn register_patients(&mut self) {
        let corpses: Vec<(f32, f32, f32)> = self
            .peds
            .iter()
            .filter(|ped| {
                ped.dead_timer > 0
                    && ped.corpse.is_some()
                    // The script peds are no corpses of the street
                    // (`ped_type::script_created_5`, char.cpp:5944).
                    && ped.var_index == usize::MAX
            })
            .map(|ped| (ped.x, ped.y, ped.z))
            .collect();
        for pos in corpses {
            if self.ambulance.queue.len() >= MAX_PATIENTS {
                // `TryAddPatient` refuses a new patient at the cap.
                break;
            }
            if self.position_taken(pos) {
                continue;
            }
            self.ambulance.queue.push_back(pos);
        }
    }

    /// Is the place of a corpse already spoken for: in the queue, in a
    /// task, in the rejected list, or the patient of a living paramedic?
    fn position_taken(&self, pos: (f32, f32, f32)) -> bool {
        let near = |place: &(f32, f32, f32)| {
            (place.0 - pos.0).abs() < 0.05 && (place.1 - pos.1).abs() < 0.05
        };
        self.ambulance.queue.iter().any(near)
            || self.ambulance.rejected.iter().any(near)
            || self
                .ambulance
                .tasks
                .iter()
                .any(|task| task.patients.iter().any(near))
            || self.peds.iter().any(|ped| {
                ped.health > 0
                    && ped
                        .ambulance
                        .as_ref()
                        .is_some_and(|duty| duty.target.is_some_and(|target| near(&target)))
            })
    }

    /// Drop the patients whose body is gone (`RemoveNonCorpses`,
    /// `ProcessPatientQueue_4FA500` and `UpdateState_4FB330`): the body
    /// timer expired, or another service revived the ped.
    fn sweep_patients(&mut self) {
        let corpses: Vec<(f32, f32, f32)> = self
            .peds
            .iter()
            .filter(|ped| ped.dead_timer > 0 && ped.corpse.is_some())
            .map(|ped| (ped.x, ped.y, ped.z))
            .collect();
        let still = |pos: (f32, f32, f32)| {
            corpses
                .iter()
                .any(|corpse| (corpse.0 - pos.0).abs() < 0.6 && (corpse.1 - pos.1).abs() < 0.6)
        };
        self.ambulance.queue.retain(|pos| still(*pos));
        for task in self.ambulance.tasks.iter_mut() {
            task.patients.retain(|pos| still(*pos));
        }
        self.ambulance.rejected.retain(|pos| still(*pos));
    }

    /// Process one patient of the queue
    /// (`ProcessPatientQueue_4FA500`).
    fn process_patient_queue(&mut self, map: &GmpMap) {
        let Some(front) = self.ambulance.queue.front().copied() else {
            return;
        };
        // `IsNearestSpriteACar`: a car stands on the corpse - the patient
        // goes back to the front of the queue and the queue waits for the
        // car to move (the engine re-queues it, 4FA500).  **A rebuild
        // approximation**: the engine asks whether the nearest sprite of
        // the corpse is a car; the rebuild asks whether a car covers the
        // place of the corpse.
        if cars_block_move_index(&self.parked_cars, front.0, front.1, front.2).is_some() {
            return;
        }
        let patient = self.ambulance.queue.pop_front().expect("the front patient");
        // `PathFinder::FindNearbyTileMatchingSlopeType(ROAD)`: the crew
        // spawns on a road tile near the corpse; without one no ambulance
        // comes (the engine sets `dead_no_ambulance_50` on the corpse and
        // leaves the body, 4FA500).
        let Some(target) = find_nearby_road(map, patient) else {
            self.ambulance.rejected.push(patient);
            return;
        };
        // A task whose crew is close to the corpse (`kFpEight`) and not
        // full takes the patient (4FA500).  **A rebuild simplification**:
        // the engine also restarts a crew that is cleaning up; the rebuild
        // tasks in [`TaskState::Leaving`] keep their slot and a new patient
        // waits for a free slot.
        for index in 0..self.ambulance.tasks.len() {
            let task = &self.ambulance.tasks[index];
            if !task.in_use || task.state == TaskState::Leaving {
                continue;
            }
            if task.patients.len() >= MAX_TASK_PATIENTS {
                continue;
            }
            if !self.crew_alive(task) {
                continue;
            }
            let dist = (patient.0 - task.target.0)
                .abs()
                .max((patient.1 - task.target.1).abs());
            if dist >= ARRIVE_TILES {
                continue;
            }
            self.ambulance.tasks[index].patients.push(patient);
            return;
        }
        // A new task (`AllocateTaskSlot_4FA4B0`: two slots).  With no
        // slot free the engine drops the patient (4FA500: `pNew == NULL`
        // → the corpse count falls without a task).
        let Some(index) = self.ambulance.tasks.iter().position(|task| !task.in_use) else {
            return;
        };
        self.ambulance.gen = self.ambulance.gen.saturating_add(1);
        let task = &mut self.ambulance.tasks[index];
        *task = AmbulanceTask::fresh();
        task.in_use = true;
        task.gen = self.ambulance.gen;
        task.state = TaskState::WaitingSpawn;
        task.target = target;
        task.patients.push(patient);
        task.spawn_delay = SPAWN_DELAY_TICKS;
    }

    /// Is the crew of the task alive (`EmergencyCrew::IsLeaderAlive_5CBC60`:
    /// the leader ped - which is NULL before the crew spawned - or alive)?
    fn crew_alive(&self, task: &AmbulanceTask) -> bool {
        match task.state {
            // The crew has not spawned: the engine's leader ped is NULL,
            // which `IsLeaderAlive` reads as alive.
            TaskState::WaitingSpawn => true,
            TaskState::Driving => task.car.is_some_and(|car| {
                self.parked_cars.get(car).is_some_and(|car| {
                    !car.is_wreck && car.traffic.as_ref().and_then(|t| t.ambulance).is_some()
                })
            }),
            TaskState::Servicing => self.peds.iter().any(|ped| {
                ped.health > 0
                    && ped
                        .ambulance
                        .as_ref()
                        .is_some_and(|duty| duty.gen == task.gen)
            }),
            TaskState::Leaving => false,
        }
    }

    /// Push a patient back into the queue (`TryAddPatient_4FA470`: the cap
    /// is the only refusal).
    fn push_patient(&mut self, pos: (f32, f32, f32)) {
        if self.ambulance.queue.len() < MAX_PATIENTS {
            self.ambulance.queue.push_back(pos);
        }
    }

    /// The spawn wait of a task (`crew_state::spawn_car_3`,
    /// `UpdateState_4FB330`).
    fn update_waiting_spawn(&mut self, map: &GmpMap, index: usize) {
        {
            let task = &mut self.ambulance.tasks[index];
            // `mSpawnWaitTicks` counts from the allocation, the spawn
            // delay runs first (`EmergencyCrew::Service_5CC480` counts
            // `mSpawnDelay` down before the first spawn attempt).
            task.spawn_wait = task.spawn_wait.saturating_add(1);
            if task.spawn_delay > 0 {
                task.spawn_delay -= 1;
            }
        }
        if self.ambulance.tasks[index].spawn_wait > SPAWN_GIVEUP_TICKS {
            // The crew gives up: the patients go back to the queue and
            // the slot is freed (`clean_up_5`).
            self.fail_ambulance_task(index);
            return;
        }
        if self.ambulance.tasks[index].spawn_delay > 0 {
            return;
        }
        let target = self.ambulance.tasks[index].target;
        let Some(spot) = self.find_ambulance_spawn_spot(map, target) else {
            // The engine retries the spawn every tick until it gives up
            // (`SpawnCarAtRoadDirection` returns NULL without a road and
            // a green arrow at the spawn tile).
            return;
        };
        let car = self.spawn_ambulance_car(spot, target);
        let task = &mut self.ambulance.tasks[index];
        task.car = Some(car);
        task.state = TaskState::Driving;
    }

    /// The drive of the ambulance to its target.
    fn update_driving(&mut self, map: &GmpMap, index: usize) {
        let Some(car_index) = self.ambulance.tasks[index].car else {
            // The car is gone (`remove_car` rebased the task).
            self.fail_ambulance_task(index);
            return;
        };
        let Some(car) = self.parked_cars.get(car_index) else {
            self.fail_ambulance_task(index);
            return;
        };
        let (is_wreck, driving, abandoned, car_x, car_y) = (
            car.is_wreck,
            car.traffic.as_ref().and_then(|t| t.ambulance).is_some(),
            car.traffic.as_ref().is_some_and(|t| t.abandoned),
            car.x,
            car.y,
        );
        if is_wreck || !driving || abandoned {
            // The car wrecked, the player took it (`hijack_car` clears
            // the traffic AI), or the chase gave up on it (stuck for
            // `AI_OFF_ROAD_TICKS`): the task fails.  **A rebuild
            // simplification**: the engine leaves the crew on foot and
            // lets it continue serving (`crew_phase::on_foot_0`); the
            // rebuild ends the task.  A given-up car is not deleted: the
            // chase is cleared and the car halts like every abandoned
            // car (`Car::mAbandoned`), to be taken away off-screen by the
            // distance rule - it never vanishes in front of the player.
            self.fail_ambulance_task(index);
            return;
        }
        if self.ambulance.tasks[index].patients.is_empty() {
            // Nobody left to serve: the car drives off (the engine
            // resumes the AI driving, `EvaluatePickupState_4FA9D0`) and
            // the task leaves.
            self.leave_ambulance_task(index);
            return;
        }
        // The arrival (`HandleObjectiveState_4FAAC0`): the crew halts
        // within eight tiles of its target (`HaltAIDriving`).  **A rebuild
        // simplification**: the engine also waits for the objective timer
        // to pass 50; the rebuild halts on the distance alone.
        let target = self.ambulance.tasks[index].target;
        let dist = (car_x - target.0).abs().max((car_y - target.1).abs());
        if dist < ARRIVE_TILES {
            if let Some(traffic) = self
                .parked_cars
                .get_mut(car_index)
                .and_then(|car| car.traffic.as_mut())
            {
                if let Some(drive) = traffic.ambulance.as_mut() {
                    drive.halted = true;
                }
            }
            self.spawn_paramedics(map, index);
            self.ambulance.tasks[index].state = TaskState::Servicing;
        }
    }

    /// The crew on foot: revive the patients one by one
    /// (`HandleObjectiveState_4FAAC0` / `EvaluatePickupState_4FA9D0`).
    fn update_servicing(&mut self, index: usize) {
        let Some(car_index) = self.ambulance.tasks[index].car else {
            self.fail_ambulance_task(index);
            return;
        };
        let Some(car) = self.parked_cars.get(car_index) else {
            self.fail_ambulance_task(index);
            return;
        };
        let (is_wreck, driving) = (
            car.is_wreck,
            car.traffic.as_ref().and_then(|t| t.ambulance).is_some(),
        );
        if is_wreck || !driving {
            self.fail_ambulance_task(index);
            return;
        }
        let gen = self.ambulance.tasks[index].gen;
        // The corpses of this tick: a patient whose body is gone leaves
        // the duty (`RemoveNonCorpses_4FB330`).
        let corpses: Vec<(f32, f32, f32)> = self
            .peds
            .iter()
            .filter(|ped| ped.dead_timer > 0 && ped.corpse.is_some())
            .map(|ped| (ped.x, ped.y, ped.z))
            .collect();
        let corpse_at = |pos: (f32, f32, f32)| {
            corpses
                .iter()
                .any(|corpse| (corpse.0 - pos.0).abs() < 0.6 && (corpse.1 - pos.1).abs() < 0.6)
        };

        let mut boarded: Vec<usize> = Vec::new();
        let mut requeue: Vec<(f32, f32, f32)> = Vec::new();
        let mut revives: Vec<(f32, f32, f32)> = Vec::new();
        for (ped_index, ped) in self.peds.iter_mut().enumerate() {
            let Some(duty) = ped.ambulance.as_mut() else {
                continue;
            };
            if duty.gen != gen {
                continue;
            }
            if ped.health == 0 {
                // The crew member died: its patient goes back to the
                // queue (`HandlePedDeath_4FA330` re-queues the patients
                // of a dead crew member; the corpse of the crew member
                // itself becomes a patient through the registration
                // scan).  The body stays until its body timer expires.
                if let Some(target) = duty.target.take() {
                    requeue.push(target);
                }
                continue;
            }
            if duty.revive {
                // The 50 ticks at the patient are up
                // (`mReviveTicks == 50`): revive it after the loop - the
                // revival walks the ped list.
                if let Some(target) = duty.target {
                    revives.push(target);
                }
                duty.revive = false;
                duty.wait = 0;
                duty.target = None;
            }
            // A patient whose body is gone leaves the duty.
            if duty.target.is_some_and(|target| !corpse_at(target)) {
                duty.target = None;
            }
            // The paramedic takes the next patient of the task (the
            // engine: the leader and the member each take one,
            // `mPatients.RemoveFirstPed`, `HandleObjectiveState`).
            if duty.target.is_none() {
                if let Some(next) = self.ambulance.tasks[index].patients.pop() {
                    duty.target = Some(next);
                    duty.wait = 0;
                } else {
                    // No patient left: the paramedic boards (the engine
                    // sends it back into the car,
                    // `enter_car_as_driver_35` → `in_car_10`; the rebuild
                    // removes it like the crew boarding of `tick_peds`).
                    boarded.push(ped_index);
                }
            }
        }
        // The revivals land.
        for target in revives {
            self.revive_patient_at(target);
        }
        // The boarded paramedics leave the world (from the back, so the
        // indices of the peds before them do not move).
        if !boarded.is_empty() {
            boarded.sort_unstable_by(|a, b| b.cmp(a));
            for ped_index in boarded {
                self.peds.remove(ped_index);
            }
        }
        // The patients of the dead crew members go back to the queue.
        for target in requeue {
            self.push_patient(target);
        }
        let crew_left = self.peds.iter().any(|ped| {
            ped.health > 0 && ped.ambulance.as_ref().is_some_and(|duty| duty.gen == gen)
        });
        // Done: no patient left and no crew member on duty - the car
        // drives off (`mDone` → `ResumeAIDriving` → `clean_up_5`,
        // `EvaluatePickupState_4FA9D0`) and the task leaves.
        if self.ambulance.tasks[index].patients.is_empty() && !crew_left {
            self.leave_ambulance_task(index);
            return;
        }
        if !crew_left {
            // The whole crew died with patients left: the task fails and
            // its patients go back to the queue (`HandlePedDeath_4FA330`
            // re-queues the patients of a crew without a leader).
            self.fail_ambulance_task(index);
        }
    }

    /// The task that leaves: the car drives off and is taken away when
    /// nobody sees it for [`IDLE_LIMIT`] ticks.
    fn update_leaving(&mut self, index: usize) {
        let Some(car_index) = self.ambulance.tasks[index].car else {
            self.free_ambulance_task(index);
            return;
        };
        let Some(car) = self.parked_cars.get(car_index) else {
            self.free_ambulance_task(index);
            return;
        };
        let (car_x, car_y, half_w, half_h, hijacked, is_wreck) = (
            car.x,
            car.y,
            car.half_w,
            car.half_h,
            car.traffic.is_none(),
            car.is_wreck,
        );
        if hijacked {
            // A car the player took is no longer the car of the task: the
            // task ends and the car stays with the player.
            self.free_ambulance_task(index);
            return;
        }
        if is_wreck {
            // A wreck is released at once (`CleanupExpiredEntities_5CC1C0`:
            // `IsMaxDamage` releases the car; the wreck itself counts down
            // to its removal with the wrecks of the world).
            self.free_ambulance_task(index);
            return;
        }
        // The engine despawns the crew car when nobody has seen it for
        // `mIdleLimit` ticks (`GetLastSeenTimer > mIdleLimit` →
        // `MarkForDespawn`, `CleanupExpiredEntities_5CC1C0`).
        let seen = self.player.as_ref().is_some_and(|player| {
            let view = self.view_bounds(player.z);
            rect_visible_to_view(SpawnRect::centered(car_x, car_y, half_w, half_h), view)
        });
        if seen {
            self.ambulance.tasks[index].idle = 0;
            return;
        }
        self.ambulance.tasks[index].idle = self.ambulance.tasks[index].idle.saturating_add(1);
        if self.ambulance.tasks[index].idle > IDLE_LIMIT {
            self.remove_car(car_index);
            self.free_ambulance_task(index);
        }
    }

    /// A task that ended badly: its patients go back to the queue
    /// (`clean_up_5` re-queues every patient of a task that ends,
    /// `UpdateState_4FB330`) and its car drives off (or halts, given up).
    ///
    /// The living crew stays in the world with its duty cleared: the
    /// engine's paramedic peds persist (`HandlePedDeath_4FA330` re-queues
    /// their patients, the peds themselves walk on), and the rebuild
    /// lets them wander away and despawn off-screen like every other
    /// street ped - they never vanish in front of the player.
    fn fail_ambulance_task(&mut self, index: usize) {
        let mut requeue = std::mem::take(&mut self.ambulance.tasks[index].patients);
        let gen = self.ambulance.tasks[index].gen;
        for ped in self.peds.iter_mut() {
            if ped.health > 0 && ped.ambulance.as_ref().is_some_and(|duty| duty.gen == gen) {
                if let Some(target) = ped.ambulance.as_ref().and_then(|duty| duty.target) {
                    requeue.push(target);
                }
                ped.ambulance = None;
                ped.crew_car = None;
            }
        }
        for target in requeue {
            self.push_patient(target);
        }
        self.leave_ambulance_task(index);
    }

    /// The task that ends well or badly alike: the car leaves the chase
    /// and rejoins the traffic (the engine resumes its AI driving,
    /// `ResumeAIDriving`), and the task counts its unseen ticks.
    fn leave_ambulance_task(&mut self, index: usize) {
        if let Some(car_index) = self.ambulance.tasks[index].car {
            if let Some(traffic) = self
                .parked_cars
                .get_mut(car_index)
                .and_then(|car| car.traffic.as_mut())
            {
                traffic.ambulance = None;
            }
        }
        let task = &mut self.ambulance.tasks[index];
        task.state = TaskState::Leaving;
        task.idle = 0;
    }

    /// Free a task slot (`ClearTask_4FA7D0`).
    fn free_ambulance_task(&mut self, index: usize) {
        self.ambulance.tasks[index] = AmbulanceTask::fresh();
    }

    /// The spawn spot of the ambulance: a flat road tile with a green
    /// arrow **off the screen**, whose rectangle is invisible to the
    /// player and free - the acceptance test of
    /// `CarManager::SpawnCarOnRoadNetwork_444A70` (`Car.cpp:1179`): it
    /// walks back along the road from an off-screen junction
    /// (`RouteFinder::FindOffScreenRoute_58A130`) until
    /// `!IsPointOnScreen && !IsRectVisibleToAnyPlayer &&` free by
    /// `CheckRectForCollisions_477F60`.  The ambulance therefore always
    /// **drives into the view** to its patient instead of appearing beside
    /// it.  **A rebuild simplification**: the ring scan around the target
    /// replaces the junction search, like the dispatch of the police
    /// crew cars (`traffic/police.rs`); without a player there is no view
    /// and the first free road tile serves.
    fn find_ambulance_spawn_spot(
        &self,
        map: &GmpMap,
        target: (f32, f32, f32),
    ) -> Option<(f32, f32, f32, u8)> {
        let center_x = target.0.floor() as i32;
        let center_y = target.1.floor() as i32;
        let player = self
            .player
            .as_ref()
            .map(|player| (player.x, player.y, player.z));
        let view = player.map(|(_, _, z)| self.view_bounds(z));
        for radius in 0..=SPAWN_SEARCH_TILES {
            for (tile_x, tile_y) in ring_tiles(center_x, center_y, radius) {
                if !(0..256).contains(&tile_x) || !(0..256).contains(&tile_y) {
                    continue;
                }
                // A flat road tile with a green arrow
                // (`SpawnCarAtRoadDirection` checks the four arrow
                // directions of the block).
                let Some((level, block)) = map.highest_block_at(tile_x, tile_y) else {
                    continue;
                };
                if block.block_type() != BlockType::Road
                    || slope_gradient(block.slope_type).is_some()
                {
                    continue;
                }
                let Some(direction) = arrow_direction_of(block.arrows) else {
                    continue;
                };
                let car_info = self.car_info_of(MEDICAR as u8);
                let (mut half_w, mut half_h) = car_info
                    .as_ref()
                    .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
                    .unwrap_or((0.4, 0.4));
                // The engine swaps the width and the height of a car that
                // drives sideways (`SwapIf3or4_41FE40`) and makes its
                // rectangle a half longer along the way it drives.
                if matches!(direction, ROAD_LEFT | ROAD_RIGHT) {
                    std::mem::swap(&mut half_w, &mut half_h);
                    half_w *= 1.5;
                } else {
                    half_h *= 1.5;
                }
                let spawn_x = tile_x as f32 + 0.5;
                let spawn_y = tile_y as f32 + 0.5;
                let z = level as f32 + 1.0;
                let rect = SpawnRect::centered(spawn_x, spawn_y, half_w, half_h);
                // Off the screen and invisible
                // (`!IsRectVisibleToAnyPlayer`, `SpawnCarOnRoadNetwork`):
                // the ambulance drives into the view.
                if view.is_some_and(|view| rect_visible_to_view(rect, view)) {
                    continue;
                }
                if rect_blocked_by_map(map, rect, level)
                    || rect_overlaps_cars(rect, z, &self.parked_cars)
                    || rect_overlaps_peds(rect, z, &self.peds, player)
                    || rect_overlaps_zone(map, rect, SPAWN_BLOCKED_ZONE_TYPE)
                {
                    continue;
                }
                return Some((spawn_x, spawn_y, z, direction));
            }
        }
        None
    }

    /// The ambulance car (`EmergencyCrew::Service_5CC480` spawns
    /// `car_model_enum::MEDICAR` for `crew_type::paramedic_1`, with the
    /// car kind `paramedic_car_4`; the lights switch on when the crew
    /// spawns, `ActivateEmergencyLights_43C920`).
    fn spawn_ambulance_car(
        &mut self,
        (x, y, z, direction): (f32, f32, f32, u8),
        target: (f32, f32, f32),
    ) -> usize {
        let model = MEDICAR;
        let car_info = self.car_info_of(model as u8);
        let (half_w, half_h) = car_info
            .as_ref()
            .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        let angle = super::traffic::arrows::angle_of_direction(direction);
        let mut physics = self.new_traffic_physics(model, half_w, half_h);
        physics.place(x, y, angle);
        physics.z = z;
        let mut traffic = TrafficState::new(direction, AMBULANCE_MAX_SPEED, 0.0);
        traffic.ambulance = Some(super::traffic::AmbulanceDrive {
            target,
            halted: false,
            route_dest: None,
        });
        // Decode the sprite of the car: the ambulance has its own picture
        // and its own palette (no gang remap).
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite_index = car_info
            .as_ref()
            .map(|c| c.sprite as usize + bases[0] as usize)
            .unwrap_or(0);
        let sprite = self
            .sty_file
            .parse_sprite(&self.pal_data, sprite_index, SpritePalette::Own)
            .unwrap_or_else(|| StySprite {
                width: 32,
                height: 32,
                pixels: vec![255; 32 * 32 * 4],
            });
        self.parked_cars.push(ParkedCarSprite {
            model,
            x,
            y,
            z,
            rotation: angle,
            // 255 is the own palette (`ParkedCarSprite::remap`).
            remap: 255,
            half_w,
            half_h,
            enterable: true,
            sprite,
            texture: None,
            damage_sprite: None,
            damage_texture: None,
            traffic: Some(traffic),
            hijacked: false,
            // `car_kind::paramedic_car_4`: the ambulances have their own
            // counter, not the one of the traffic.
            kind: CarKind::Ambulance,
            // The engine's driver is the paramedic leader
            // (`SpawnParamedicCrew`); the rebuild keeps a dummy driver
            // with the car like every other AI car (`DriverPed`), and the
            // paramedics materialize when the crew halts.
            driver: Some(DriverPed::dummy_driver()),
            damage: CarDamage::new(),
            flags: 0,
            alarm: CarAlarm::new(),
            fire: None,
            is_wreck: false,
            doors: CarDoors::new(car_info.as_ref().map(|c| c.num_doors as usize).unwrap_or(0)),
            physics: Some(physics),
            engine_status: EngineStatus::On,
            horn: Horn::new(),
            // `ActivateEmergencyLights` when the crew spawns
            // (`UpdateState_4FB330`).
            emergency_lights: true,
            trailer_link: None,
            scale: 1.0,
            cargo: None,
            car_weapons: [None; 8],
            bomb_armed: false,
            bomb_timer: 0,
            on_crane_hook: None,
            gang_icon: None,
            turret: None,
            turret_offset: 0.0,
            crash_cooldown: 0,
            var_index: usize::MAX,
            last_speed: 0.0,
        });
        self.parked_cars.len() - 1
    }

    /// The paramedic crew steps out beside the halting car
    /// (`SpawnParamedicCrew_4FA820`: a two-ped group - the leader and the
    /// member; the occupation `paramedic_23`, the type `special_ped_4`,
    /// the remap `ped_remap_medic`, the civilian art, the run speed
    /// `sParamedicRunSpeed`).  The rebuild materializes them when the car
    /// halts, like the crew peds of the police (`spawn_crew_peds`), and
    /// gives each of the first two patients a duty.
    fn spawn_paramedics(&mut self, map: &GmpMap, index: usize) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        let (car_x, car_y, car_z, car_angle, half_w, half_h) =
            (car.x, car.y, car.z, car.rotation, car.half_w, car.half_h);
        let gen = self.ambulance.tasks[index].gen;
        // The first two patients: the leader and the member each take one
        // (`HandleObjectiveState`: `mPatients.RemoveFirstPed`).
        let patients: Vec<(f32, f32, f32)> = {
            let task = &mut self.ambulance.tasks[index];
            let count = task.patients.len().min(2);
            task.patients.drain(..count).collect()
        };
        if patients.is_empty() {
            return;
        }
        self.ensure_ped_sprites(PED_GRAPHIC_CIVILIAN, PED_REMAP_MEDIC);
        // The crew steps out beside the car, on the side of its first
        // patient (the crew of the police steps out on the side of the
        // criminal, `spawn_crew_from_car`).
        let toward = angle_between((car_x, car_y), (patients[0].0, patients[0].1));
        let (tsin, tcos) = toward.to_radians().sin_cos();
        let distance = half_w.max(half_h) + PED_HALF_SIZE;
        let base_x = car_x + tsin * (distance + 0.3);
        let base_y = car_y + tcos * (distance + 0.3);
        let (sin, cos) = car_angle.to_radians().sin_cos();
        for member in 0..2 {
            let px = base_x + sin * 0.5 * member as f32;
            let py = base_y + cos * 0.5 * member as f32;
            let ground = ped_ground(map, px, py, car_z, true).unwrap_or(car_z);
            self.peds.push(Ped {
                x: px,
                y: py,
                z: ground,
                angle: toward,
                graphic: PED_GRAPHIC_CIVILIAN,
                remap: PED_REMAP_MEDIC,
                kind: PedKind::Emergency(EmergencyOccupant::Paramedic),
                elvis_leader: false,
                health: 100,
                bus_stop: None,
                train_station: None,
                guard_spot: None,
                crew_car: Some(index),
                ambulance: Some(AmbulanceDuty {
                    gen,
                    target: patients.get(member).copied(),
                    wait: 0,
                    revive: false,
                }),
                steal_target: None,
                taxi_target: None,
                taxi_car: None,
                taxi_stopped: 0,
                mug_count: 0,
                shock: 0,
                electrocuted: 0,
                shock_by_player: false,
                on_fire: false,
                dead_timer: 0,
                corpse: None,
                knockdown: None,
                shoved: None,
                falling: None,
                jump: None,
                anim: FrameAnim::new(),
                state: 4,
                timer: 0,
                jitter: 0.0,
                repulsion: 0,
                repulsion_angle: 0.0,
                offscreen: 1,
                flee_from: None,
                flee_always: false,
                hit_by_player: false,
                blame: None,
                blame_ticks: 0,
                stolen_car: None,
                threat_flee: false,
                fight_back: false,
                fight_back_unseen: 0,
                voice_event: 0,
                voice_stamp: 0,
                gang: None,
                weapon: None,
                fire_timer: 0,
                var_index: usize::MAX,
                // `ped_ocupation_enum::paramedic_23`
                // (`SpawnParamedicCrew`).
                occupation: 23,
                objective: None,
                objective_status: 0,
                in_car_var: None,
                group: 0,
                group_leader: false,
                patrol: Vec::new(),
                patrol_index: 0,
                drive_aggressive: false,
                // `sParamedicRunSpeed` (`AmbulanceService.cpp:21`):
                // `Fix16(0x1999, 0)` = 0x1999/16384 ≈ 0.4 tiles per tick.
                run_speed: 0.4,
                follow_car: None,
                spotted_player: false,
                gang_car_model: 0,
                // `threat_reaction_enum::react_as_emergency_1`
                // (`SpawnParamedicCrew`: `mThreatReaction`).
                threat_reaction: 1,
                threat_search: 0,
            });
        }
    }

    /// Revive the corpse at the place of a duty
    /// (`HandleObjectiveState_4FAAC0`, the `mReviveTicks == 50` branch):
    /// health 100, the walking state, the objective
    /// `flee_on_foot_till_safe_1` with the threat reaction `run_away_3`,
    /// the type `dummy_3` and the occupation `dummy` - a live civilian
    /// that runs from the scene.
    ///
    /// **A rebuild simplification**: the engine revives the patient ped
    /// by pointer; the rebuild keys patients by place, so the revival
    /// takes the nearest settled corpse within [`REVIVE_RANGE`] of the
    /// place.  A dead paramedic is no revival target (the engine revives
    /// a paramedic victim as a paramedic, `bParamedicVictim`; the rebuild
    /// leaves dead crew members as bodies - their corpses queue as
    /// patients like every other corpse, `HandlePedDeath_4FA330`).
    fn revive_patient_at(&mut self, target: (f32, f32, f32)) {
        let Some(victim) = self
            .peds
            .iter()
            .enumerate()
            .filter(|(_, ped)| {
                ped.dead_timer > 0 && ped.corpse.is_some() && ped.ambulance.is_none()
            })
            .filter(|(_, ped)| {
                (ped.x - target.0).abs() <= REVIVE_RANGE && (ped.y - target.1).abs() <= REVIVE_RANGE
            })
            .min_by(|(_, a), (_, b)| {
                let da = (a.x - target.0).abs().max((a.y - target.1).abs());
                let db = (b.x - target.0).abs().max((b.y - target.1).abs());
                da.total_cmp(&db)
            })
            .map(|(index, _)| index)
        else {
            return;
        };
        let victim = &mut self.peds[victim];
        victim.health = 100; // `pVictim->set_health(100)`
        victim.dead_timer = 0;
        victim.corpse = None;
        victim.knockdown = None;
        victim.shoved = None;
        victim.falling = None;
        victim.electrocuted = 0;
        victim.shock = 0;
        // A charred or burning body would die again at once: the revival
        // puts it out (**a rebuild simplification**; the engine's
        // `ClearPanicking` clears the panic, not the fire).
        victim.on_fire = false;
        // `SetPedType(dummy_3)` + `set_occupation(dummy)`: the revived
        // ped is an ordinary civilian again - even a gang member some
        // other ambulance revived loses its rank.
        victim.kind = PedKind::Dummy;
        victim.gang = None;
        victim.weapon = None;
        victim.elvis_leader = false;
        victim.threat_reaction = RUN_AWAY_3 as i16;
        // The engine gives the revived ped the objective
        // `flee_on_foot_till_safe_1` (target: its own place): it runs
        // from the scene until it is safe again.  The rebuild has it
        // flee the place of the revival - the same runner flee
        // (`tick_ped_flee`) until it is `THREAT_SAFE_DISTANCE` away.
        victim.flee_from = Some((target.0, target.1));
        victim.threat_flee = true;
        victim.state = 4; // the run
        victim.timer = PED_FLEE_TICKS;
    }
}

/// The road tile near a corpse
/// (`PathFinder::FindNearbyTileMatchingSlopeType(ROAD)`,
/// `AmbulanceService.cpp:176`): the tile the crew spawns on and drives
/// to.  The engine grids a 32x32 window around the corpse
/// (`PathFinder.cpp:912`: `mGridOriginX = *xpos - 16`); the rebuild walks
/// the rings of tiles up to [`ROAD_SEARCH_TILES`] tiles around it and
/// takes the first flat road (**a rebuild simplification**: the engine's
/// search also walks the slope network and constrains the height; the
/// rebuild takes the highest block of the column like the traffic
/// spawner).
fn find_nearby_road(map: &GmpMap, pos: (f32, f32, f32)) -> Option<(f32, f32, f32)> {
    let center_x = pos.0.floor() as i32;
    let center_y = pos.1.floor() as i32;
    for radius in 0..=ROAD_SEARCH_TILES {
        for (tile_x, tile_y) in ring_tiles(center_x, center_y, radius) {
            if !(0..256).contains(&tile_x) || !(0..256).contains(&tile_y) {
                continue;
            }
            let Some((level, block)) = map.highest_block_at(tile_x, tile_y) else {
                continue;
            };
            if block.block_type() != BlockType::Road || slope_gradient(block.slope_type).is_some() {
                continue;
            }
            return Some((tile_x as f32 + 0.5, tile_y as f32 + 0.5, level as f32 + 1.0));
        }
    }
    None
}

/// One tick of the ambulance duty of a paramedic
/// (`Ped::ambulance`, `HandleObjectiveState_4FAAC0`): walk to the patient,
/// stand at it and count the revive ticks.  The duty spends the ped's
/// tick - it does not wander, flee or fight while it serves the dead.
pub(in crate::renderer) fn tick_ped_ambulance_duty(
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
) {
    let Some(duty) = ped.ambulance.as_mut() else {
        return;
    };
    match duty.target {
        None => {
            // The paramedic waits beside its car for a patient.
            ped.state = 7;
            ped.anim.tick(STANDING_FRAME_DELAY, STANDING_FRAMES);
        }
        Some(target) => {
            let dist = (ped.x - target.0).abs().max((ped.y - target.1).abs());
            if dist > DUTY_ARRIVE {
                // `goto_char_on_foot_16`: the paramedic walks to the
                // patient.
                step_ped_toward(ped, map, parked_cars, target.0, target.1, 4);
                ped.anim.tick(RUN_FRAME_DELAY, RUN_FRAMES);
            } else {
                // The paramedic stands at the patient and revives it:
                // `mReviveTicks` counts to 50 while the objective is
                // passed (`HandleObjectiveState_4FAAC0`).
                duty.wait = duty.wait.saturating_add(1);
                if duty.wait >= REVIVE_TICKS {
                    duty.revive = true;
                }
                ped.state = 7;
                ped.angle = angle_between((ped.x, ped.y), (target.0, target.1));
                ped.anim.tick(STANDING_FRAME_DELAY, STANDING_FRAMES);
            }
        }
    }
}
