//! The pursuit of the police (`Police`).
//!
//! The engine's `Police` (reG2 `Source/Police.cpp`) registers every wanted
//! criminal as a pursuit target (`Police::RegisterCriminal_56F940`) and
//! sends police crews after him: `Police::Service_570270` runs
//! `Police::UpdatePursuitTargets_56FBD0` on every logic tick, which reads
//! the star count of the criminal, keeps the number of crews it asks for
//! (`mTargetPoliceCrews`: 1 crew at police 1, 2 crews at police 2 and 3)
//! and dispatches new crews (`Police::DispatchNewCrewToPursuit_56FAA0`).
//!
//! A dispatch is an `EmergencyCrew` (`EmergencyCrewPool.cpp`): it counts
//! down its `mSpawnDelay` (200 ticks for the first crew of a pursuit, 50
//! for the crews that follow - `sDispatchCrewSpawnDelay`,
//! `Police.cpp:618` and `:657`) and then spawns a `COPCAR`
//! (`EmergencyCrew::Service_5CC480`) on a road near the last place the
//! crews saw the criminal
//! (`PathFinder::FindNearbyTileMatchingSlopeType`,
//! `Police.cpp:426`), off the screen
//! (`CarManager::SpawnCarAtRoadDirection_444D20` ->
//! `SpawnCarOnRoadNetwork_444A70` -> `RouteFinder::FindOffScreenRoute_58A130`).
//!
//! The crew chases the criminal (`PoliceCrew::State5_PursueOrChase`,
//! reG2 `Source/Police_38.cpp:864`): while the timer of the pursuit runs,
//! the crew in its car tracks the criminal wherever he is
//! (`PoliceCrew::CanTrackCriminal_572210` is true for a crew in its car,
//! and `CarAI::UpdateChase_44E0C0` drives to the current position of the
//! target ped); when the timer runs out the crew drives to the last place
//! it saw him and searches there (`police_crew_state::alerted_search_3`).
//! A crew gives up when the criminal moved more than five tiles away from
//! the last seen place (`kFpFive_6FECFC`, `Police.cpp:752`).
//!
//! The pursuit ends when the wanted level is gone
//! (`pursuit_state::ended_4`): the crews leave their cars
//! (`Police::DespawnCrewInCar_56F6D0` marks them for despawn).
//!
//! The heads of the wanted level shake while the player is pursued
//! (`Police::IsBeingPursued_56F800`: crews are on the way and the pursuit
//! is active or the timer runs; `Hud.cpp:539`).
//!
//! **The escalation** (the notes §39): the star count asks for the crews of
//! [`crew_targets`] - the police crews, plus a SWAT crew at the fourth
//! star; at the FBI and army levels the lower crews are dismissed
//! (`PoliceCrew::RemoveFromPursuit`) and the FBI and army crews come
//! instead.  From the third star the traffic spawner also rolls the
//! roadblocks of the police (`Police::TryBeginRoadblock_577320`): cars
//! parked across the road with barriers and guards
//! (`PoliceRoadblock::CreateRoadblock_575FF0`), taken away when nobody
//! sees them for 200 ticks (`PoliceRoadblock::Update_5757B0`).
//!
//! **The rebuild keeps the state machine of the engine, not its crews**:
//! the crews of the engine are peds with objectives that find their own
//! way to the criminal; the rebuild marks the police cars themselves with
//! a [`PursuitTask`] and lets the traffic AI drive them
//! (`traffic/ai.rs`).  The crew peds materialize when they leave their
//! car (or the player takes it from them): they hunt the criminal on
//! foot, shoot at him and bust him on the punch, and climb back in when
//! he escapes them in a car (the crew branch of `tick_peds`, the notes
//! §39).

use super::arrows::*;
use super::spawn::{
    rect_blocked_by_map, rect_overlaps_cars, rect_overlaps_peds, rect_overlaps_zone,
    rect_visible_to_view, SpawnRect, SPAWN_BLOCKED_ZONE_TYPE,
};
use super::*;

/// The ticks the timer of the pursuit runs after a crew saw the criminal
/// (`PolicePursuitTarget::mTimer = 250`,
/// `Police::UpdateLastSeenCoordsForCriminal_5708C0`, reG2
/// `Source/Police.cpp:1127`; the pursuit turns active when the timer hits
/// 250, `Police.cpp:638`).
pub(in crate::renderer) const PURSUIT_SEEN_TICKS: u32 = 250;

/// The spawn delay of the first crew of a pursuit
/// (`sDispatchCrewSpawnDelay = 200`, `Police.cpp:618` and `:766`).
pub(in crate::renderer) const DISPATCH_DELAY_FIRST: u32 = 200;

/// The spawn delay of the crews that follow the first one
/// (`sDispatchCrewSpawnDelay = 50`, `Police.cpp:657` and `:667`).
pub(in crate::renderer) const DISPATCH_DELAY_MORE: u32 = 50;

/// The distance at which a searching crew gives up when the criminal moved
/// away from the last seen place (`kFpFive_6FECFC`, reG2
/// `Source/Police.cpp:459`; the check is at `Police.cpp:752`).
pub(in crate::renderer) const PURSUIT_GIVEUP_TILES: f32 = 5.0;

/// The distance at which a crew sees the criminal.
///
/// **A rebuild simplification**: the engine's crews are peds with eyes -
/// they see the criminal with the threat search of the peds
/// (`Ped::CanSeePed`, the call at `Ped.cpp:2018` sets the timer of the
/// pursuit).  The rebuild has no crew peds yet, so a crew sees the player
/// when it comes within ten tiles of him.
pub(in crate::renderer) const POLICE_SPOT_TILES: f32 = 10.0;

/// The top speed of a pursuing car, in tiles per logic tick.
///
/// `CarAI::UpdateChase_44E0C0` (reG2 `Source/CarAI.cpp:2789`): the chase
/// drives the car at the run speed of its driver
/// (`this->mMaxSpeed = this->mCar->mDriver->mRunSpeed`), and the dummy
/// driver of a car has the run speed of every ped
/// (`Ped::mRunSpeed = kFpPoint8_6784A0`, reG2 `Source/Ped.cpp:681` - the
/// constant is `Fix16(0x3333)`, which is 0.2).
pub(in crate::renderer) const POLICE_PURSUIT_MAX_SPEED: f32 = 0.2;

/// The most police units on the map at once
/// (`CarManager::CanAllocateCarOfKind`, `car_kind::police_6`:
/// `mUnitCars < 6`, reG2 `Source/Car.cpp:1731`).
pub(in crate::renderer) const MAX_POLICE_UNIT_CARS: usize = 6;

/// How far the dispatch looks around the last seen place for a road
/// (the rebuild's `PathFinder::FindNearbyTileMatchingSlopeType`).
///
/// The engine spawns the car on a route that leaves the screen
/// (`RouteFinder::FindOffScreenRoute_58A130`), which can be well outside
/// the view of the camera; the rings are walked until the first road tile
/// past the edge of the view, so the radius only has to cover the view.
pub(in crate::renderer) const DISPATCH_SEARCH_TILES: i32 = 48;

/// The speed below which a pursuing car that is not blocked counts as
/// stuck.
pub(in crate::renderer) const PURSUIT_STUCK_SPEED: f32 = 0.01;

/// The state of the pursuit of one criminal (`pursuit_state`, reG2
/// `Source/Police_38.hpp:27`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum PursuitState {
    /// `pursuit_state::idle_0`: criminal registered, no crew sent yet.
    Idle,
    /// `pursuit_state::responding_1`: first crew sent, waiting until the
    /// criminal is spotted.
    Responding,
    /// `pursuit_state::active_3`: crews engaged, more are sent as the
    /// wanted level changes.
    Active,
    /// `pursuit_state::searching_5`: criminal not seen for a while: the
    /// crews search the last seen place.
    Searching,
}

/// The pursuit of the police after one criminal
/// (`PolicePursuitTarget`, reG2 `Source/Police_38.hpp:99`).
///
/// The engine keeps an array of pursuit targets - one per wanted criminal;
/// the rebuild has a single-player game, so it keeps the one pursuit of the
/// player.
#[derive(Debug, Clone)]
pub(in crate::renderer) struct PolicePursuit {
    /// `PolicePursuitTarget::mState`.
    pub(in crate::renderer) state: PursuitState,
    /// `PolicePursuitTarget::mTimer`: the ticks since the crews last saw
    /// the criminal; it is 250 when they see him and counts down every
    /// tick (`Police::UpdateFirstPursuitTimer_56FA40`).
    pub(in crate::renderer) timer: u32,
    /// `PolicePursuitTarget::mX/mY/mZ`: the last place the crews saw the
    /// criminal.
    pub(in crate::renderer) last_seen: (f32, f32, f32),
    /// The crew that is on its way: the countdown of its
    /// `EmergencyCrew::mSpawnDelay` and the kind of the crew
    /// (`None` = no crew pending).
    pub(in crate::renderer) pending: Option<(u32, CrewKind)>,
    /// `PolicePursuitTarget::mCrewGaveUp`: the crews of this search gave
    /// up (`Police.cpp:758`).
    pub(in crate::renderer) gave_up: bool,
}

impl PolicePursuit {
    /// The pursuit that starts when the first crime is registered
    /// (`Police::RegisterCriminal_56F940`: the target starts in
    /// `pursuit_state::idle_0` at the place of the criminal).
    fn new(at: (f32, f32, f32)) -> Self {
        PolicePursuit {
            state: PursuitState::Idle,
            timer: 0,
            last_seen: at,
            pending: None,
            gave_up: false,
        }
    }
}

/// The crews the star count asks for, per kind
/// (`[police, swat, fbi, army]`, `Police::UpdatePursuitTargets_56FBD0`,
/// reG2 `Source/Police.cpp:491`).
///
/// Police 1 asks for one police crew, police 2 and 3 for two
/// (`mTargetPoliceCrews`, `Police.cpp:503` and `:519`); the SWAT keeps the
/// two police crews and adds one SWAT crew (`Police.cpp:542`, the dispatch
/// at `:672`); the FBI dismisses the police and SWAT crews and comes with
/// two crews of its own (`mMaxPoliceCars = 2` while `mNumFbiCrews <= 1`,
/// `Police.cpp:557`); the army dismisses everyone else
/// (`Police.cpp:567` and `:699`) - the rebuild asks for two army crews,
/// like the FBI.
pub(in crate::renderer) fn crew_targets(stars: u8) -> [u8; 4] {
    match stars {
        0 => [0, 0, 0, 0],
        1 => [1, 0, 0, 0],
        2 | 3 => [2, 0, 0, 0],
        4 => [2, 1, 0, 0],
        5 => [0, 0, 2, 0],
        _ => [0, 0, 0, 2],
    }
}

impl MapRenderer {
    /// One logic tick of the police (`Police::Service_570270` +
    /// `Police::UpdatePursuitTargets_56FBD0`).
    ///
    /// The service registers the player as the criminal when he has wanted
    /// points, keeps the crews the star count asks for, lets the pending
    /// crew spawn, tracks the criminal with the crews that are on the way
    /// and moves the state machine of the pursuit.
    pub(in crate::renderer) fn service_police(&mut self, map: &GmpMap) {
        let Some((px, py, pz)) = self
            .player
            .as_ref()
            .map(|player| (player.x, player.y, player.z))
        else {
            return;
        };
        // `Police::RegisterCriminal_56F940`: the first crime registers the
        // criminal; the pursuit ends when the wanted level is gone
        // (`pursuit_state::ended_4`).
        if self.wanted_points > 0 {
            if self.police_pursuit.is_none() {
                self.police_pursuit = Some(PolicePursuit::new((px, py, pz)));
            }
        } else if self.police_pursuit.is_some() {
            // The wanted level is gone: the crews leave their cars
            // (`Police::DespawnCrewInCar_56F6D0` marks them for despawn);
            // the rebuild clears the pursuit and the traffic drives the
            // cars off and recycles them.
            self.police_pursuit = None;
            self.release_pursuit_crews();
            return;
        }
        // The pursuit is taken out of the renderer, so that it can be
        // updated while the crews look for the player and the next crew
        // spawns; it is put back at the end of the tick.
        let Some(mut pursuit) = self.police_pursuit.take() else {
            return;
        };

        // `Police::UpdatePursuitTargets_56FBD0`: the star count of the
        // criminal sets the crews the pursuit asks for (see
        // [`crew_targets`]), and the crews it no longer asks for are
        // dismissed - the FBI dismisses the police and SWAT crews
        // (`Police.cpp:685`), the army everyone else (`Police.cpp:699`),
        // and a pursuit that asks for fewer police crews dismisses the
        // excess (`Police.cpp:715`).
        //
        // **A rebuild difference**: the engine dismisses in the
        // `active_3` case only; the rebuild dismisses whenever the star
        // count changes, whatever the state of the pursuit.
        let targets = crew_targets(self.wanted_star_count());
        self.dismiss_outranked_crews(targets);

        // `Police::UpdateFirstPursuitTimer_56FA40`: the timer counts down
        // every tick.
        if pursuit.timer > 0 {
            pursuit.timer -= 1;
        }

        // The crews see the criminal: the rebuild lets a crew see the
        // player when it comes within [`POLICE_SPOT_TILES`] of him (the
        // engine's crews are peds with eyes, `Ped.cpp:2018`).  A crew that
        // sees the criminal sets the timer of the pursuit
        // (`Police::UpdateLastSeenCoordsForCriminal_5708C0`) and the
        // pursuit turns active.
        if self.crews_see_player() {
            pursuit.last_seen = (px, py, pz);
            pursuit.timer = PURSUIT_SEEN_TICKS;
            pursuit.gave_up = false;
            pursuit.state = PursuitState::Active;
        }

        // `PoliceCrew::CanTrackCriminal_572210`: the crew in its car
        // tracks the criminal while the timer of the pursuit runs, and it
        // drives to the last seen place after that
        // (`PoliceCrew::State5_PursueOrChase`, reG2
        // `Source/Police_38.cpp:937`).
        let target = if pursuit.timer > 0 {
            (px, py, pz)
        } else {
            pursuit.last_seen
        };
        for car in self.parked_cars.iter_mut() {
            if let Some(task) = car
                .traffic
                .as_mut()
                .and_then(|traffic| traffic.pursuit.as_mut())
            {
                task.target = target;
            }
        }

        // A car whose crew is gone - boarded, dead or despawned - drives
        // again (`crew_out` off, `enter_car_as_driver_35` done).
        let mut cars_with_crew: Vec<usize> = Vec::new();
        for ped in &self.peds {
            if ped.health > 0 && matches!(ped.kind, crate::renderer::peds::PedKind::Crew(_)) {
                if let Some(car_index) = ped.crew_car {
                    if !cars_with_crew.contains(&car_index) {
                        cars_with_crew.push(car_index);
                    }
                }
            }
        }
        for (index, car) in self.parked_cars.iter_mut().enumerate() {
            if cars_with_crew.contains(&index) {
                continue;
            }
            if let Some(task) = car
                .traffic
                .as_mut()
                .and_then(|traffic| traffic.pursuit.as_mut())
            {
                task.crew_out = false;
            }
        }

        // The crews leave their cars when the criminal is on foot close
        // by (`leave_car_36`, reG2 `Source/Police_38.cpp:1046`): they
        // hunt him on foot (`kill_char_on_foot_20`, the crew branch of
        // `tick_peds`).
        self.crew_exit_trigger(map, px, py, pz);

        // The crew that is on its way (`EmergencyCrew::Service_5CC480`:
        // `mSpawnDelay` counts down before the car spawns).
        let mut crews = self.pursuing_car_count();
        if let Some((delay, kind)) = pursuit.pending.as_mut() {
            *delay = delay.saturating_sub(1);
            if *delay == 0 {
                let kind = *kind;
                pursuit.pending = None;
                // The kind is only dispatched while the star count still
                // asks for it.
                if targets[kind.idx()] > 0 && self.dispatch_crew_car(map, pursuit.last_seen, kind) {
                    crews += 1;
                }
            }
        }

        // The state machine of the pursuit
        // (`Police::UpdatePursuitTargets_56FBD0`, reG2
        // `Source/Police.cpp:609`).
        match pursuit.state {
            PursuitState::Idle => {
                if crews > 0 {
                    // Crews are already after the criminal (a traffic car
                    // that became one, or a crew that spawned this tick).
                    pursuit.state = PursuitState::Active;
                } else if pursuit.pending.is_none() {
                    if let Some(kind) = self.next_crew_kind(targets) {
                        // `sDispatchCrewSpawnDelay = 200` for the first
                        // crew.  The dispatch only happens above the
                        // first star (`Police.cpp:612`:
                        // `if (mWantedLevel > 0)` - `crew_targets` asks
                        // for nobody at no stars).
                        pursuit.pending = Some((DISPATCH_DELAY_FIRST, kind));
                        pursuit.state = PursuitState::Responding;
                    }
                }
            }
            PursuitState::Responding => {
                // The engine waits here until a crew sees the criminal
                // (`mTimer == 250` turns the pursuit active,
                // `Police.cpp:638`).  The rebuild also moves on when the
                // crew is gone without having seen the criminal - it was
                // abandoned or recycled - so that the pursuit does not
                // stall without a crew.
                if crews == 0 && pursuit.pending.is_none() {
                    pursuit.state = PursuitState::Searching;
                }
            }
            PursuitState::Active => {
                pursuit.gave_up = false;
                // `Police.cpp:648`: the pursuit sends more crews while the
                // star count asks for them - the police crews first, then
                // the SWAT (`Police.cpp:664` and `:672`) -
                // (`sDispatchCrewSpawnDelay = 50`).
                if pursuit.pending.is_none() {
                    if let Some(kind) = self.next_crew_kind(targets) {
                        pursuit.pending = Some((DISPATCH_DELAY_MORE, kind));
                    }
                }
                // `Police::UpdateFirstPursuitTimer_56FA40`: the pursuit
                // turns to searching when the timer runs out.
                if pursuit.timer == 0 {
                    pursuit.state = PursuitState::Searching;
                }
            }
            PursuitState::Searching => {
                if pursuit.timer > 0 {
                    pursuit.state = PursuitState::Active;
                } else if !pursuit.gave_up {
                    // `Police.cpp:752`: the criminal moved away from the
                    // last seen place: the searching crews give up.
                    let dx = (pursuit.last_seen.0 - px).abs();
                    let dy = (pursuit.last_seen.1 - py).abs();
                    if dx.max(dy) > PURSUIT_GIVEUP_TILES {
                        self.release_pursuit_crews();
                        pursuit.gave_up = true;
                        crews = 0;
                    }
                }
                if pursuit.gave_up {
                    // **A rebuild difference**: the engine keeps the
                    // pursuit dormant after the crews gave up - patrol
                    // cars of the city wake it up again when they see the
                    // criminal (`Ped.cpp:2022`,
                    // `Police::TryAssignCarCrewToCriminal_5706E0`).  The
                    // rebuild has no patrol crews yet (phase 4), so the
                    // pursuit starts over: a new crew is dispatched after
                    // the delay of the first crew.
                    pursuit.gave_up = false;
                    pursuit.state = PursuitState::Idle;
                } else if crews == 0 && pursuit.pending.is_none() {
                    // `Police.cpp:764`: no crew is searching and no
                    // police car is on the way: a new one is dispatched.
                    if let Some(kind) = self.next_crew_kind(targets) {
                        pursuit.pending = Some((DISPATCH_DELAY_FIRST, kind));
                    }
                }
            }
        }

        // The pursuit goes back into the renderer.
        self.police_pursuit = Some(pursuit);
    }

    /// `Police::IsBeingPursued_56F800` (reG2 `Source/Police.cpp:276`):
    /// crews are after the criminal and the pursuit is active or its timer
    /// runs.  The cop heads of the HUD shake while this is true
    /// (`Hud_CopHead_C_Array::UpdateWantedLevel`, reG2
    /// `Source/Hud.cpp:539`).
    pub(in crate::renderer) fn is_being_pursued(&self) -> bool {
        match self.police_pursuit.as_ref() {
            Some(pursuit) => {
                self.pursuing_car_count() > 0
                    && (pursuit.state == PursuitState::Active || pursuit.timer > 0)
            }
            None => false,
        }
    }

    /// The cars that chase the criminal right now: the crews of the
    /// engine are peds in cars; the rebuild counts the cars that carry a
    /// [`PursuitTask`] (`PolicePursuitTarget::mNumCrews`).
    pub(in crate::renderer) fn pursuing_car_count(&self) -> usize {
        self.parked_cars
            .iter()
            .filter(|car| {
                car.traffic
                    .as_ref()
                    .is_some_and(|traffic| traffic.pursuit.is_some())
            })
            .count()
    }

    /// The crews of every kind that chase the criminal right now
    /// (`[police, swat, fbi, army]`, the counters
    /// `PolicePursuitTarget::mNumPoliceCrews` and following).
    pub(in crate::renderer) fn crew_counts(&self) -> [usize; 4] {
        let mut counts = [0usize; 4];
        for car in self.parked_cars.iter() {
            if let Some(task) = car.traffic.as_ref().and_then(|traffic| traffic.pursuit) {
                counts[task.crew.idx()] += 1;
            }
        }
        counts
    }

    /// The kind of the next crew the star count asks for, in the order of
    /// the engine's dispatch (the police first, then the SWAT,
    /// `Police.cpp:664` and `:672`).
    ///
    /// **A rebuild difference**: the FBI and army crews of the engine come
    /// from the traffic spawner and join the pursuit when they see the
    /// criminal (`Car.cpp:7503`, `Police::TryAssignCarCrewToCriminal_5706E0`);
    /// the rebuild dispatches them like the police crews, because the
    /// patrol assignment comes with the police on foot (phase 4).
    fn next_crew_kind(&self, targets: [u8; 4]) -> Option<CrewKind> {
        let counts = self.crew_counts();
        [
            CrewKind::Police,
            CrewKind::Swat,
            CrewKind::Fbi,
            CrewKind::Army,
        ]
        .into_iter()
        .find(|kind| counts[kind.idx()] < usize::from(targets[kind.idx()]))
    }

    /// Dismiss the crews the star count no longer asks for
    /// (`PoliceCrew::RemoveFromPursuit`, reG2 `Source/Police_38.cpp:95`):
    /// the FBI dismisses the police and SWAT crews (`Police.cpp:685`),
    /// the army everyone else (`Police.cpp:699`), and a lower star count
    /// dismisses the excess police crews (`Police.cpp:715`).
    ///
    /// The rebuild clears the pursuit task of the dismissed cars and
    /// gives them back to the traffic; the engine marks them for despawn
    /// (`Police::DespawnCrewInCar_56F6D0`).
    fn dismiss_outranked_crews(&mut self, targets: [u8; 4]) {
        let mut kept = [0usize; 4];
        let mut dismissed: Vec<usize> = Vec::new();
        for (index, car) in self.parked_cars.iter_mut().enumerate() {
            let Some(traffic) = car.traffic.as_mut() else {
                continue;
            };
            let Some(task) = traffic.pursuit else {
                continue;
            };
            if kept[task.crew.idx()] < usize::from(targets[task.crew.idx()]) {
                kept[task.crew.idx()] += 1;
            } else {
                traffic.pursuit = None;
                car.kind = CarKind::Recycled;
                dismissed.push(index);
            }
        }
        // The crew peds on foot of a dismissed car have no car to return
        // to any more: they despawn off screen like ordinary peds.
        if !dismissed.is_empty() {
            for ped in self.peds.iter_mut() {
                if ped
                    .crew_car
                    .is_some_and(|car_index| dismissed.contains(&car_index))
                {
                    ped.crew_car = None;
                }
            }
        }
    }

    /// The crews leave their cars: the pursuit is cleared from every car
    /// (`Police::DespawnCrewInCar_56F6D0` marks the cars of the crew for
    /// despawn; the rebuild lets the traffic drive them off and recycle
    /// them).
    fn release_pursuit_crews(&mut self) {
        for car in self.parked_cars.iter_mut() {
            if let Some(traffic) = car.traffic.as_mut() {
                if traffic.pursuit.take().is_some() {
                    car.kind = CarKind::Recycled;
                }
            }
        }
        // The crew peds on foot have no pursuit any more: they go back
        // to being ordinary peds of the street (and despawn off screen).
        for ped in self.peds.iter_mut() {
            if matches!(ped.kind, crate::renderer::peds::PedKind::Crew(_)) {
                ped.crew_car = None;
            }
        }
    }

    /// The crews whose car came close to the criminal on foot leave
    /// their cars (`PoliceCrew::HandleLeaveCarObjective`, reG2
    /// `Source/Police_38.cpp:1077` - the leader gets the objective
    /// `leave_car_36` when the criminal is on foot, `Police_38.cpp:1046`).
    ///
    /// **A rebuild simplification**: the engine leaves the car at once
    /// when the criminal is on foot (the crew drove to him first); the
    /// rebuild leaves it when the car comes within eight tiles of him -
    /// the range of the hunt on foot, which sends the ped back to his
    /// car beyond it (`kFpEight`, `Police_38.cpp:1128`).  Leaving the
    /// car any farther away would loop forever: the ped steps out,
    /// sees the criminal too far to hunt, climbs straight back in and
    /// the car leaves him out again, without anyone ever closing in.
    fn crew_exit_trigger(&mut self, map: &GmpMap, px: f32, py: f32, pz: f32) {
        let on_foot = self
            .player
            .as_ref()
            .is_some_and(|player| player.car_index().is_none() && player.car_transition.is_none());
        if !on_foot {
            return;
        }
        let mut exits: Vec<usize> = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            let Some(task) = car.traffic.as_ref().and_then(|traffic| traffic.pursuit) else {
                continue;
            };
            if task.crew_out {
                continue;
            }
            let dx = (car.x - px).abs();
            let dy = (car.y - py).abs();
            // One level of height is the road beside the pavement the
            // criminal stands on (the road top a level above the
            // pavement): the crew steps out over that step like any
            // ped; two levels are another floor or bridge.
            if dx.max(dy) <= 8.0 && (car.z - pz).abs() <= 1.0 {
                exits.push(index);
            }
        }
        for index in exits {
            self.spawn_crew_from_car(map, index, px, py);
        }
    }

    /// The crew of a car gets out beside it
    /// (`PoliceCrew::HandleLeaveCarObjective`): the members step out and
    /// hunt the criminal on foot; the car stands still until they are
    /// back in it (`crew_out`, `enter_car_as_driver_35`).
    fn spawn_crew_from_car(&mut self, map: &GmpMap, index: usize, px: f32, py: f32) -> bool {
        let Some(car) = self.parked_cars.get(index) else {
            return false;
        };
        let Some(kind) = car
            .traffic
            .as_ref()
            .and_then(|traffic| traffic.pursuit)
            .map(|task| task.crew)
        else {
            return false;
        };
        let (x, y, z, angle, half_w, half_h) =
            (car.x, car.y, car.z, car.rotation, car.half_w, car.half_h);
        // The crew steps out on the side of the criminal, not behind
        // its own car.
        let door = self
            .closest_usable_car_door(map, index, px, py)
            .and_then(|door| self.car_door_position(index, door));
        let (bx, by) = match door {
            Some(pos) => pos,
            None => {
                let (sin, cos) = angle.to_radians().sin_cos();
                let distance = half_w.max(half_h) + crate::renderer::peds::PED_HALF_SIZE;
                (x - cos * distance, y + sin * distance)
            }
        };
        if !self.spawn_crew_peds(
            map,
            Some(index),
            kind,
            bx,
            by,
            z,
            (angle - 90.0).rem_euclid(360.0),
        ) {
            return false;
        }
        // The cop bark when the crew acquires its target
        // (`Threat_Reaction_AI` voice event 17 for emergency peds,
        // `Ped.cpp:5817`).
        let spawned = kind.member_count();
        for ped in self.peds.iter_mut().rev().take(spawned) {
            ped.set_voice_event(17);
        }
        if let Some(task) = self
            .parked_cars
            .get_mut(index)
            .and_then(|car| car.traffic.as_mut())
            .and_then(|traffic| traffic.pursuit.as_mut())
        {
            task.crew_out = true;
        }
        true
    }

    /// The members of a crew step out of their car
    /// (`Police::SpawnCrewInCar` - the crew peds of the engine sit in the
    /// car from its spawn; the rebuild materializes them when they leave
    /// it, or when the player takes the car from them).
    ///
    /// They come out one behind the other along the side of the car, at
    /// the run (`ped_state_1::flee_or_running_1` is the state of a ped
    /// that hunts), look and weapons of their kind.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::renderer) fn spawn_crew_peds(
        &mut self,
        map: &GmpMap,
        crew_car: Option<usize>,
        kind: CrewKind,
        base_x: f32,
        base_y: f32,
        car_z: f32,
        angle: f32,
    ) -> bool {
        use crate::renderer::peds::{
            ped_ground, PedKind, PED_GRAPHIC_CHARACTER, PED_GRAPHIC_COP, PED_REMAP_ARMY,
            PED_REMAP_ZAIBATSU,
        };
        let (graphic, remap) = match kind {
            CrewKind::Fbi => (PED_GRAPHIC_CHARACTER, PED_REMAP_ZAIBATSU),
            CrewKind::Army => (PED_GRAPHIC_COP, PED_REMAP_ARMY),
            // The police and the SWAT wear the cop art with its blue
            // remap (the SWAT keeps its own palette in the engine -
            // `set_remap(-1)` - the rebuild simplification).
            _ => (PED_GRAPHIC_COP, 0),
        };
        self.ensure_ped_sprites(graphic, remap);
        let stars = self.wanted_star_count();
        let (sin, cos) = angle.to_radians().sin_cos();
        let mut spawned = false;
        for member in 0..kind.member_count() {
            let px = base_x + sin * 0.5 * member as f32;
            let py = base_y + cos * 0.5 * member as f32;
            let ground = ped_ground(map, px, py, car_z, true).unwrap_or(car_z);
            self.peds.push(crate::renderer::peds::Ped {
                x: px,
                y: py,
                z: ground,
                angle,
                graphic,
                remap,
                kind: PedKind::Crew(kind),
                elvis_leader: false,
                health: kind.health(stars),
                shock: 0,
                electrocuted: 0,
                shock_by_player: false,
                on_fire: false,
                bus_stop: None,
                train_station: None,
                guard_spot: None,
                crew_car,
                ambulance: None,
                steal_target: None,
                taxi_target: None,
                taxi_car: None,
                taxi_stopped: 0,
                mug_count: 0,
                dead_timer: 0,
                corpse: None,
                knockdown: None,
                shoved: None,
                falling: None,
                jump: None,
                anim: crate::renderer::player::FrameAnim::new(),
                state: 4,
                // The timer is out: the hunt aims at the criminal on the
                // first tick instead of walking the way out of the car.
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
                weapon: Some(kind.weapon()),
                fire_timer: 0,
                var_index: usize::MAX,
                occupation: 0,
                objective: None,
                objective_status: 0,
                threat_reaction: 0,
                threat_search: 0,
                in_car_var: None,
                group: 0,
                group_leader: false,
                patrol: Vec::new(),
                patrol_index: 0,
                drive_aggressive: false,
                run_speed: 0.8,
                follow_car: None,
                spotted_player: false,
                gang_car_model: 0,
            });
            spawned = true;
        }
        spawned
    }

    /// The police arrest the player (`Player::Busted_5679E0`): the punch
    /// of a crew ped knocks him down and busts him instead of hurting
    /// him (`Ped.cpp:9652`), the wanted level is cleared
    /// (`ClearWantedPoints`) and the pursuit ends.
    ///
    /// The voice and the message of the engine come with the death/hospital
    /// presentation the rebuild does not have yet (it has no texts at
    /// all); the jail card and the lives of the engine are not in the
    /// rebuild either.
    pub(in crate::renderer) fn bust_player(&mut self, front: bool) {
        let now = self.logic_ticks;
        {
            let Some(player) = self.player.as_mut() else {
                return;
            };
            if player.is_dead() || player.is_busted() {
                return;
            }
            // The pain shout of the punch, rate limited
            // (`Ped.cpp:9614`).
            player.trigger_voice_event_rate_limited(now);
            player.begin_busted(front);
        }
        // The announcer: "BUSTED!" (`voice_line::busted_17`, played by
        // `Player::Busted`).
        self.play_voice_line(17);
        self.wanted_points = 0;
        self.wanted_level = 0;
        self.wanted_cooldown = 0;
        self.police_pursuit = None;
        self.release_pursuit_crews();
    }

    /// A crew ped pulls the criminal out of his car
    /// (`objectives_enum::pull_driver_out_32`, reG2
    /// `Source/Police_38.cpp:1183`): the ped steps out beside the car.
    ///
    /// **A rebuild simplification**: no climb-out animation - the ped is
    /// placed beside the car at once, like a car without doors in the
    /// `CARI` section.
    pub(in crate::renderer) fn pull_player_from_car(&mut self, map: &GmpMap, car_index: usize) {
        let Some(car) = self.parked_cars.get(car_index) else {
            return;
        };
        if self.player.as_ref().and_then(|player| player.car_index()) != Some(car_index) {
            return;
        }
        let (car_x, car_y, car_z, car_angle) = (car.x, car.y, car.z, car.rotation);
        self.stop_car(car_index);
        let (x, y, z) = self
            .car_exit_position(map, car_index, None)
            .unwrap_or((car_x, car_y, car_z));
        if let Some(player) = self.player.as_mut() {
            player.x = x;
            player.y = y;
            player.z = z;
            player.angle = car_angle;
            player.set_in_car(false, None);
            player.anim = crate::renderer::player::PlayerAnim::Standing(
                crate::renderer::player::FrameAnim::new(),
            );
        }
    }

    /// Does a crew come within [`POLICE_SPOT_TILES`] of the player?
    ///
    /// The distance is the maximum of the two axis differences - the
    /// `Fix16::MaxAbsDistance` of the engine (reG2
    /// `Source/fix16.hpp`).
    fn crews_see_player(&self) -> bool {
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        self.parked_cars.iter().any(|car| {
            if !car
                .traffic
                .as_ref()
                .is_some_and(|traffic| traffic.pursuit.is_some())
            {
                return false;
            }
            let dx = (car.x - player.x).abs();
            let dy = (car.y - player.y).abs();
            dx.max(dy) <= POLICE_SPOT_TILES
        })
    }

    /// Alert the patrol crews that see a crime
    /// (`Police::TryAssignCarCrewToCriminal_5706E0` over the crew ped's
    /// threat reaction to the reported crime, `CrimeReportQueue::
    /// ReportCrimeForPed`): a crew car of the traffic that comes within
    /// [`POLICE_SPOT_TILES`] of the place of the crime joins the pursuit
    /// at once - its crew turns its car on the criminal (and the wanted
    /// level rises to the first star as the crew engages,
    /// `Ped::IsPedAThreat_465D00`, `Ped.cpp:6270`), instead of waiting
    /// for a dispatched crew.  Called for the reported crimes the rebuild
    /// tracks (the car theft, `vehicles_hijacked_5`).
    pub(in crate::renderer) fn alert_patrol_crews(&mut self, x: f32, y: f32, z: f32) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let target = (player.x, player.y, player.z);
        let mut alerted = false;
        for car in self.parked_cars.iter_mut() {
            let Some(traffic) = car.traffic.as_mut() else {
                continue;
            };
            if traffic.pursuit.is_some() {
                continue;
            }
            let Some(kind) = CrewKind::of_model(car.model) else {
                continue;
            };
            if (car.x - x).abs().max((car.y - y).abs()) > POLICE_SPOT_TILES {
                continue;
            }
            // One level is the road beside the pavement; farther apart
            // the crew cannot see the crime across floors.
            if (car.z - z).abs() > 1.5 {
                continue;
            }
            traffic.pursuit = Some(PursuitTask {
                target,
                crew: kind,
                crew_out: false,
                route_dest: None,
            });
            traffic.max_speed = POLICE_PURSUIT_MAX_SPEED;
            car.kind = CarKind::PoliceUnit;
            car.emergency_lights = kind != CrewKind::Army;
            alerted = true;
        }
        if alerted {
            self.raise_wanted_to_first_star();
        }
    }

    /// Send a crew of the given kind after the criminal
    /// (`Police::DispatchNewCrewToPursuit_56FAA0` +
    /// `EmergencyCrew::Service_5CC480`).
    ///
    /// The engine looks for a road tile near the last place the crews saw
    /// the criminal (`PathFinder::FindNearbyTileMatchingSlopeType`,
    /// `Police.cpp:426`) and spawns the car of the crew on it, off the
    /// screen (`CarManager::SpawnCarAtRoadDirection_444D20` checks the green
    /// arrow of the tile and calls `SpawnCarOnRoadNetwork_444A70`, which
    /// spawns the car on a route that leaves the screen).  The rebuild
    /// walks the rings of tiles around the last seen place and takes the
    /// first flat road whose tile carries a green arrow and whose
    /// rectangle is off the screen and free.
    fn dispatch_crew_car(
        &mut self,
        map: &GmpMap,
        last_seen: (f32, f32, f32),
        kind: CrewKind,
    ) -> bool {
        // `CarManager::CanAllocateCarOfKind(car_kind::police_6)`: at most
        // six police units at once (`mUnitCars < 6`, reG2
        // `Source/Car.cpp:1731`).
        if self.pursuing_car_count() >= MAX_POLICE_UNIT_CARS {
            return false;
        }
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        let view = self.view_bounds(player.z);
        let center_x = last_seen.0.floor() as i32;
        let center_y = last_seen.1.floor() as i32;
        for radius in 0..=DISPATCH_SEARCH_TILES {
            for (tile_x, tile_y) in ring_tiles(center_x, center_y, radius) {
                if !(0..256).contains(&tile_x) || !(0..256).contains(&tile_y) {
                    continue;
                }
                // `PathFinder::FindNearbyTileMatchingSlopeType(ROAD)`: a
                // flat road tile with a green arrow.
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
                // `SpawnCarAtRoadDirection_444D20` spawns the car on the
                // tile, facing the way of its green arrow.  The model of
                // the car decides how big it is; without a style file the
                // rebuild falls back to a placeholder footprint, like the
                // traffic spawner (`spawn_at`).
                let car_info = self.car_info_of(kind.car_model() as u8);
                let (mut half_w, mut half_h) = car_info
                    .as_ref()
                    .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
                    .unwrap_or((0.4, 0.4));
                // The engine swaps the width and the height of a car that
                // drives sideways (`SwapIf3or4_41FE40`) and makes its
                // rectangle a half longer along the way it drives.
                if matches!(direction, ROAD_RIGHT | ROAD_LEFT) {
                    std::mem::swap(&mut half_w, &mut half_h);
                    half_w *= 1.5;
                } else {
                    half_h *= 1.5;
                }
                let spawn_x = tile_x as f32 + 0.5;
                let spawn_y = tile_y as f32 + 0.5;
                let z = level as f32 + 1.0;
                let rect = SpawnRect::centered(spawn_x, spawn_y, half_w, half_h);
                // The car spawns off the screen
                // (`RouteFinder::FindOffScreenRoute_58A130`) and on a free
                // place (`CheckRectForCollisions_477F60`,
                // `IsRectBlockedByMap_59DE80`, `RectOverlapsZone_59DF20`).
                if rect_visible_to_view(rect, view)
                    || rect_blocked_by_map(map, rect, level)
                    || rect_overlaps_cars(rect, z, &self.parked_cars)
                    || rect_overlaps_peds(rect, z, &self.peds, Some((player.x, player.y, player.z)))
                    || rect_overlaps_zone(map, rect, SPAWN_BLOCKED_ZONE_TYPE)
                {
                    continue;
                }
                self.spawn_crew_car(spawn_x, spawn_y, z, direction, last_seen, kind);
                return true;
            }
        }
        false
    }

    /// The car of a dispatched crew
    /// (`EmergencyCrew::Service_5CC480`:
    /// `CarManager::SpawnCarAtRoadDirection(car_model_enum::COPCAR, ...)`
    /// for the police, `car_model_enum::SWATVAN` for the SWAT).
    ///
    /// The car is a traffic car with a [`PursuitTask`]: the traffic AI
    /// drives it (`traffic/ai.rs`), the physics and the collisions are the
    /// ones of every other car.  Its emergency lights are on
    /// (`Police::TryAssignCarCrewToCriminal_5706E0` switches them on,
    /// `Car::ActivateEmergencyLights_43C920` - except for the army crews).
    fn spawn_crew_car(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        direction: u8,
        target: (f32, f32, f32),
        kind: CrewKind,
    ) {
        let model = kind.car_model();
        let car_info = self.car_info_of(model as u8);
        let (half_w, half_h) = car_info
            .as_ref()
            .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        let angle = angle_of_direction(direction);
        let mut physics = self.new_traffic_physics(model, half_w, half_h);
        physics.place(x, y, angle);
        physics.z = z;
        let mut traffic = TrafficState::new(direction, POLICE_PURSUIT_MAX_SPEED, 0.0);
        traffic.pursuit = Some(PursuitTask {
            target,
            crew: kind,
            crew_out: false,
            route_dest: None,
        });
        // Decode the sprite of the car: the crew car has its own picture
        // and its own palette (no gang remap).
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite_index = car_info
            .as_ref()
            .map(|c| c.sprite as usize + bases[0] as usize)
            .unwrap_or(0);
        let sprite = self
            .sty_file
            .parse_sprite(&self.pal_data, sprite_index, crate::sty::SpritePalette::Own)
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
            // `car_kind::police_6`: the police units have their own
            // counter (`CarManager::mUnitCars`), not the one of the
            // traffic.
            kind: CarKind::PoliceUnit,
            // `SpawnDriverPed` + `InitCarAIControl` + `StartEngine`.
            driver: Some(DriverPed::dummy_driver()),
            damage: crate::cars::CarDamage::new(),
            flags: 0,
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            doors: crate::cars::doors::CarDoors::new(
                car_info.as_ref().map(|c| c.num_doors as usize).unwrap_or(0),
            ),
            physics: Some(physics),
            engine_status: crate::cars::engine::EngineStatus::On,
            horn: crate::cars::horn::Horn::new(),
            // The lights of every crew but the army are switched on
            // (`Police.cpp:1109`: an army crew gets no lights).
            emergency_lights: kind != CrewKind::Army,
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
    }

    /// Start the arrest sequence (`objectives_enum::
    /// call_police_car_54`, reG2 `Source/Ped.cpp:8695`): the engine
    /// calls the police car two ticks before the arrest countdown ends
    /// (`Player.cpp:2081`), spawns a `COPCAR` with a crew on the road
    /// near the arrested player (`Ped::CallPoliceCar`:
    /// `FindNearbyTileMatchingSlopeType(ROAD)` +
    /// `SpawnCarAtRoadDirection` + `SpawnCrewInCar`, off the screen like
    /// every crew car) and takes the player aboard as its passenger
    /// (`mEnterCarAsPassenger`).  The sequence ends 60 ticks later: the
    /// player is thrown out of the moving car
    /// (`leave_car_and_stop_33` → `LeaveCarThenStop`, `Ped.cpp:7920`)
    /// and the car drives on.  The rebuild spawns the car off the
    /// screen on the road near the restart point and drives it there
    /// with the ride of [`PICKUP_RIDE_TICKS`] ticks (**a rebuild
    /// simplification**: the engine's timer runs from the call and the
    /// player is aboard from the spawn; the rebuild boards him when the
    /// car reaches him and counts the ride from there).
    pub(in crate::renderer) fn start_police_pickup(&mut self, map: &GmpMap, at: (f32, f32, f32)) {
        if self.police_pickup_car.is_some() {
            return;
        }
        let Some(spot) = self.find_pickup_spawn_spot(map, at) else {
            // No road near the restart point: the player stands there
            // (the engine gives the objective up the same way when it
            // cannot allocate the car).
            return;
        };
        let car = self.spawn_pickup_car(spot, at);
        self.police_pickup_car = Some(car);
        self.police_pickup_ride = 0;
    }

    /// The spawn spot of the arrest car: a flat road tile with a green
    /// arrow **off the screen** near the restart point, whose rectangle
    /// is invisible and free - the acceptance of
    /// `SpawnCarOnRoadNetwork_444A70` (`Car.cpp:1179`), like the crew
    /// dispatch of the pursuit ([`Self::dispatch_crew_car`]).
    fn find_pickup_spawn_spot(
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
        for radius in 0..=PICKUP_SEARCH_TILES {
            for (tile_x, tile_y) in ring_tiles(center_x, center_y, radius) {
                if !(0..256).contains(&tile_x) || !(0..256).contains(&tile_y) {
                    continue;
                }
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
                let car_info = self.car_info_of(crate::cars::models::COPCAR as u8);
                let (mut half_w, mut half_h) = car_info
                    .as_ref()
                    .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
                    .unwrap_or((0.4, 0.4));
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
                // Off the screen and invisible (`SpawnCarOnRoadNetwork`:
                // the car drives in from off the screen).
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

    /// The arrest car (`Ped::CallPoliceCar`: `SpawnCarAtRoadDirection`
    /// with `car_model_enum::COPCAR`, kind
    /// `car_kind::call_police_car_10`, crew in it).  It drives to the
    /// restart point with the [`PolicePickupDrive`] chase; when the
    /// player is aboard the chase is cleared and the traffic AI takes
    /// the car (the engine's crew drives on with its own route).
    fn spawn_pickup_car(
        &mut self,
        (x, y, z, direction): (f32, f32, f32, u8),
        target: (f32, f32, f32),
    ) -> usize {
        let model = crate::cars::models::COPCAR;
        let car_info = self.car_info_of(model as u8);
        let (half_w, half_h) = car_info
            .as_ref()
            .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        let angle = angle_of_direction(direction);
        let mut physics = self.new_traffic_physics(model, half_w, half_h);
        physics.place(x, y, angle);
        physics.z = z;
        let mut traffic = TrafficState::new(direction, POLICE_PURSUIT_MAX_SPEED, 0.0);
        traffic.police_pickup = Some(PolicePickupDrive {
            target,
            route_dest: None,
            wait_left: PICKUP_APPROACH_TIMEOUT,
        });
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite_index = car_info
            .as_ref()
            .map(|c| c.sprite as usize + bases[0] as usize)
            .unwrap_or(0);
        let sprite = self
            .sty_file
            .parse_sprite(&self.pal_data, sprite_index, crate::sty::SpritePalette::Own)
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
            kind: CarKind::PoliceUnit,
            driver: Some(DriverPed::dummy_driver()),
            damage: crate::cars::CarDamage::new(),
            flags: 0,
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            doors: crate::cars::doors::CarDoors::new(
                car_info.as_ref().map(|c| c.num_doors as usize).unwrap_or(0),
            ),
            physics: Some(physics),
            engine_status: crate::cars::engine::EngineStatus::On,
            horn: crate::cars::horn::Horn::new(),
            // The lights of the police car are on (`Car::
            // ActivateEmergencyLights_43C920` for every crew car).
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

    /// One logic tick of the arrest sequence (`call_police_car_54`):
    /// the car drives in from off the screen to the restart point, the
    /// arrested player boards it when it reaches him, rides it for
    /// [`PICKUP_RIDE_TICKS`] ticks and is thrown out of the moving car
    /// (`leave_car_and_stop_33`); the car drives on as traffic.
    pub(in crate::renderer) fn service_police_pickup(&mut self, map: &GmpMap) {
        let Some(car_index) = self.police_pickup_car else {
            return;
        };
        let Some(car) = self.parked_cars.get(car_index) else {
            // The car is gone (rebasing left the task without one); a
            // player riding it is put out where it was.
            if let Some(player) = self.player.as_mut() {
                if player.car_index() == Some(car_index) {
                    player.set_in_car(false, None);
                    player.car_transition = None;
                    player.anim = crate::renderer::player::PlayerAnim::Standing(
                        crate::renderer::player::FrameAnim::new(),
                    );
                }
            }
            self.police_pickup_car = None;
            self.police_pickup_ride = 0;
            return;
        };
        let (car_x, car_y, car_z, car_rotation, car_has_traffic) =
            (car.x, car.y, car.z, car.rotation, car.traffic.is_some());
        let Some(player) = self.player.as_ref() else {
            return;
        };
        if player.car_index() == Some(car_index) {
            // The ride: the player travels with the car (the train
            // passenger, `service_trains`), the countdown runs, and at
            // its end he is thrown out of the moving car.
            if self.police_pickup_ride == 0 {
                // A ride without a countdown: the sequence is over.
                self.police_pickup_car = None;
                return;
            }
            if let Some(player) = self.player.as_mut() {
                player.x = car_x;
                player.y = car_y;
                player.z = car_z;
                player.angle = car_rotation;
            }
            self.police_pickup_ride -= 1;
            if self.police_pickup_ride == 0 {
                self.throw_out_pickup_passenger(map, car_index);
                self.police_pickup_car = None;
            }
            return;
        }
        // The approach: the car drives in to the restart point; the
        // player boards it when it reaches him.  A player still lying
        // arrested, dead, down or in another car does not board.
        let free_to_board = !player.is_dead()
            && !player.is_busted()
            && !player.is_down()
            && player.car_index().is_none()
            && player.shoved.is_none()
            && player.car_transition.is_none();
        let near = (car_x - player.x).abs().max((car_y - player.y).abs()) <= PICKUP_BOARD_RANGE
            && (car_z - player.z).abs() <= 1.5;
        if free_to_board && near {
            if let Some(player) = self.player.as_mut() {
                player.set_in_car(true, Some(car_index));
                player.anim = crate::renderer::player::PlayerAnim::Standing(
                    crate::renderer::player::FrameAnim::new(),
                );
            }
            self.police_pickup_ride = PICKUP_RIDE_TICKS;
            // The car drives on with its own route now (the engine's
            // crew drives the car after the passenger left the
            // objective).
            if let Some(traffic) = self
                .parked_cars
                .get_mut(car_index)
                .and_then(|car| car.traffic.as_mut())
            {
                traffic.police_pickup = None;
                traffic.route.clear();
                traffic.route_idx = -1;
                traffic.route_pos = 0;
            }
            return;
        }
        // The player took the arrest car for himself (a hijack clears
        // its traffic): the sequence is over, the car is his.
        if !car_has_traffic {
            self.police_pickup_car = None;
            self.police_pickup_ride = 0;
            return;
        }
        // The car drives to the arrested player: while he is still
        // lying arrested it drives to the restart point he will respawn
        // at; once he is up it chases him wherever he goes (the engine's
        // crew car drives to the criminal's block, `GoToBlock_447CA0`).
        // The approach gives up when the car cannot reach him
        // (**a rebuild simplification**: the engine's `call_police_car_54`
        // timer simply runs out and the player is thrown out wherever
        // the car is; the rebuild ends the sequence and the car drives
        // on).
        if let Some(drive) = self
            .parked_cars
            .get_mut(car_index)
            .and_then(|car| car.traffic.as_mut())
            .and_then(|traffic| traffic.police_pickup.as_mut())
        {
            if !player.is_busted() {
                drive.target = (player.x, player.y, player.z);
            }
            drive.wait_left = drive.wait_left.saturating_sub(1);
            if drive.wait_left == 0 {
                if let Some(traffic) = self
                    .parked_cars
                    .get_mut(car_index)
                    .and_then(|car| car.traffic.as_mut())
                {
                    traffic.police_pickup = None;
                }
                self.police_pickup_car = None;
            }
        }
    }

    /// Throw the arrested player out of the moving arrest car
    /// (`leave_car_and_stop_33` → `leave_car_36`: the passenger is
    /// allocated at the door of the car and left standing while it
    /// drives on, `Ped.cpp:9948`).  **A rebuild simplification**: the
    /// player is placed beside the car and stands (the engine's
    /// `ped2_at_car_door_17` immobilised frame settles to standing the
    /// same way).
    fn throw_out_pickup_passenger(&mut self, map: &GmpMap, car_index: usize) {
        let (x, y, z) = self
            .car_exit_position(map, car_index, None)
            .unwrap_or_else(|| {
                self.parked_cars
                    .get(car_index)
                    .map(|car| (car.x, car.y, car.z))
                    .unwrap_or((0.0, 0.0, 0.0))
            });
        if let Some(player) = self.player.as_mut() {
            player.x = x;
            player.y = y;
            player.z = z;
            player.set_in_car(false, None);
            player.car_transition = None;
            player.anim = crate::renderer::player::PlayerAnim::Standing(
                crate::renderer::player::FrameAnim::new(),
            );
        }
    }
}

/// The ticks between the arrest countdown ending and the police car of
/// the arrest being called (`Player.cpp:2081`: the objective
/// `call_police_car_54` is set when `mDeathCountdown == 2`).
pub(in crate::renderer) const PICKUP_CALL_TICKS: u32 = 2;

/// The ticks the arrested player rides the police car before he is
/// thrown out of it (**a rebuild simplification**: the engine's
/// `call_police_car_54` timer runs 60 ticks from the call, most of it
/// the drive in from off the screen; the rebuild counts the ride from
/// the boarding, so 40 ticks is the drive of the engine's ride).
pub(in crate::renderer) const PICKUP_RIDE_TICKS: u32 = 40;

/// The distance (tiles, Chebyshev) within which the arrest car takes
/// the arrested player aboard.
pub(in crate::renderer) const PICKUP_BOARD_RANGE: f32 = 2.0;

/// The ticks the arrest car looks for the player before the sequence
/// ends (**a rebuild simplification**, see
/// [`Self::service_police_pickup`]).
pub(in crate::renderer) const PICKUP_APPROACH_TIMEOUT: u32 = 300;

/// The rings of tiles the spawn scan of the arrest car walks around
/// the restart point.
pub(in crate::renderer) const PICKUP_SEARCH_TILES: i32 = 16;

/// The ticks a new roadblock needs before the police may take it away
/// (`PoliceRoadblock::mStartupTimer = 100`, reG2
/// `Source/Police_38.cpp:3201`).
pub(in crate::renderer) const ROADBLOCK_STARTUP_TICKS: u32 = 100;

/// The unseen ticks after which a roadblock that nobody sees is removed
/// (`PoliceRoadblock::Update`: `++mUnseenTimer <= 200` keeps it, reG2
/// `Source/Police_38.cpp:2232`).
pub(in crate::renderer) const ROADBLOCK_UNSEEN_TICKS: u32 = 200;

/// The cooldown of a roadblock begin
/// (`Police::mRoadblockCooldown = 40`, reG2 `Source/Police.cpp:1155`).
pub(in crate::renderer) const ROADBLOCK_COOLDOWN_TICKS: u32 = 40;

/// The model of the barriers of a roadblock (`objects::roadblock_21`,
/// reG2 `Source/enums.hpp:624`; a map object of the style file, like the
/// bins and cones of the map).
const ROADBLOCK_BARRIER_MODEL: u16 = 21;

/// The most lanes of a roadblock (`width > 12` refuses it, reG2
/// `Source/Police_38.cpp:2616`).
const ROADBLOCK_MAX_LANES: usize = 12;

/// A roadblock across a road (`PoliceRoadblock`, reG2
/// `Source/Police_38.hpp:143`): the cars the police park across the lanes,
/// the barriers and the guards.
#[derive(Debug, Clone)]
pub(in crate::renderer) struct Roadblock {
    /// `PoliceRoadblock::mX/mY`: the tile the block was created at.
    pub(in crate::renderer) center: (f32, f32),
    /// The height of the block (`z` in the engine): the top of its road.
    pub(in crate::renderer) z: f32,
    /// The indices of its cars in the world (`mCar1..mCar6`).
    pub(in crate::renderer) cars: Vec<usize>,
    /// The places of its barriers (`mBarrier1..mBarrier12`): they do not
    /// move, so the place is the identity of the object.
    pub(in crate::renderer) barriers: Vec<(f32, f32)>,
    /// The spots of its guards (`mGuard1..mGuard6`).
    pub(in crate::renderer) guards: Vec<(f32, f32)>,
    /// `PoliceRoadblock::mStartupTimer`.
    pub(in crate::renderer) startup: u32,
    /// `PoliceRoadblock::mUnseenTimer`.
    pub(in crate::renderer) unseen: u32,
}

impl MapRenderer {
    /// May a roadblock begin now? (`Police::TryBeginRoadblock_577320`,
    /// reG2 `Source/Police.cpp:1149`): the wanted level is police 3 or
    /// more (the roadblocks start at the third star), the first roadblock
    /// is free and the cooldown of the last begin has run out.  The
    /// traffic spawner rolls this on every spawn attempt
    /// (`Car.cpp:7483`); a begin that succeeds spends the cooldown, even
    /// when the creation then refuses the place.
    pub(in crate::renderer) fn try_begin_roadblock(&mut self) -> bool {
        if self.wanted_star_count() < 3
            || self.roadblocks[0].is_some()
            || self.roadblock_cooldown > 0
        {
            return false;
        }
        self.roadblock_cooldown = ROADBLOCK_COOLDOWN_TICKS;
        true
    }

    /// One logic tick of the roadblocks: the update of the blocks
    /// (`PoliceRoadblock::Update_5757B0`, reG2
    /// `Source/Police_38.cpp:1894`) and the cooldown of the police
    /// service (`Police::Service_570270`, reG2 `Source/Police.cpp:854`).
    ///
    /// A roadblock stays while anyone sees it: a car on the screen, a
    /// barrier on the screen or a guard that was seen within 80 ticks
    /// (`mGuard->mOffscreenCounter < 0x50`).  When nothing of it is seen
    /// for 200 ticks and the criminal is more than ten tiles away, the
    /// police take it away (`PoliceRoadblock::RemoveRoadblock_575CA0`).
    pub(in crate::renderer) fn service_roadblocks(&mut self) {
        self.roadblock_cooldown = self.roadblock_cooldown.saturating_sub(1);
        for slot in 0..2 {
            // The block is taken out of its slot while it is serviced, so
            // the cars and peds of the world can be looked at freely.
            let Some(mut block) = self.roadblocks[slot].take() else {
                continue;
            };
            if block.startup > 0 {
                block.startup -= 1;
                if block.startup > 0 {
                    self.roadblocks[slot] = Some(block);
                    continue;
                }
            }
            // The cars that are gone - or that the player took, which
            // changes their kind - leave the block (the engine drops the
            // pointer when the driver ped type is no longer the crew's).
            block.cars.retain(|index| {
                self.parked_cars
                    .get(*index)
                    .is_some_and(|car| car.kind == CarKind::Roadblock)
            });

            let mut clear = true;
            for &index in &block.cars {
                if let Some(car) = self.parked_cars.get(index) {
                    if self.point_on_screen(car.x, car.y, car.z) {
                        clear = false;
                    }
                }
            }
            for &(bx, by) in &block.barriers {
                if self.point_on_screen(bx, by, block.z) {
                    clear = false;
                }
            }
            for &spot in &block.guards {
                if let Some(ped) = self
                    .peds
                    .iter()
                    .find(|ped| ped.guard_spot == Some(spot) && ped.health > 0)
                {
                    if ped.offscreen < 80 {
                        clear = false;
                    }
                }
            }

            let mut remove = false;
            if clear {
                block.unseen += 1;
                if block.unseen > ROADBLOCK_UNSEEN_TICKS {
                    remove = self.player.as_ref().is_none_or(|player| {
                        (player.x - block.center.0)
                            .abs()
                            .max((player.y - block.center.1).abs())
                            > 10.0
                    });
                }
            } else {
                block.unseen = 0;
            }
            if remove {
                self.remove_roadblock(block);
            } else {
                self.roadblocks[slot] = Some(block);
            }
        }
    }

    /// Take a roadblock away (`PoliceRoadblock::RemoveRoadblock_575CA0`):
    /// its cars are marked for despawn, its barriers deallocated and its
    /// guards deallocated (a guard that was seen stays as a dummy of the
    /// street in the engine; the rebuild removes the living guards with
    /// the block and leaves the corpses of the dead ones).
    fn remove_roadblock(&mut self, block: Roadblock) {
        // From the last car to the first: removing a car shifts the
        // indices of the cars behind it.
        let mut indices = block.cars;
        indices.sort_unstable_by(|a, b| b.cmp(a));
        for index in indices {
            if self
                .parked_cars
                .get(index)
                .is_some_and(|car| car.kind == CarKind::Roadblock)
            {
                self.remove_car(index);
            }
        }
        let barriers = block.barriers;
        self.script_objects.retain(|object| {
            !(object.model == ROADBLOCK_BARRIER_MODEL && barriers.contains(&(object.x, object.y)))
        });
        let guards = block.guards;
        self.peds.retain(|ped| {
            !(ped.health > 0 && ped.guard_spot.is_some_and(|spot| guards.contains(&spot)))
        });
    }

    /// Build a roadblock across a road near the player
    /// (`Police::TryCreateRoadblockAt_577370` +
    /// `PoliceRoadblock::CreateRoadblock_575FF0`).
    ///
    /// The engine creates the block at the tile the traffic spawner just
    /// picked for a car (off the screen, `Car.cpp:7718`); the rebuild
    /// walks the rings around the criminal like the dispatch and takes
    /// the first flat road off the screen whose span across the road is
    /// free.  The crew kind follows the star count (`Police.cpp:1163`):
    /// the police cars (and police guards) at police 3 and SWAT, the FBI
    /// cars (and FBI guards) at the FBI, the tanks of the army at the
    /// army - without guards, and without a car in the last lane.
    ///
    /// **Rebuild simplifications**: one block per begin (the engine's
    /// "both sides" creates a second block at the same tile), the lanes
    /// are the contiguous road/pavement/field run across the road (the
    /// engine counts its edges its own way), and a block with no car is
    /// refused (the engine keeps the barriers and guards of a full car
    /// pool).  The barriers are drawn but do not collide with cars - the
    /// rebuild has no car-object collision; the cars of the block do the
    /// blocking.
    pub(in crate::renderer) fn try_create_roadblock(&mut self, map: &GmpMap) -> bool {
        let Some(player) = self
            .player
            .as_ref()
            .map(|player| (player.x, player.y, player.z))
        else {
            return false;
        };
        let stars = self.wanted_star_count();
        if stars < 3 {
            return false;
        }
        let slot = if self.roadblocks[0].is_none() {
            0
        } else if self.roadblocks[1].is_none() {
            1
        } else {
            return false;
        };
        let center_x = player.0.floor() as i32;
        let center_y = player.1.floor() as i32;
        for radius in 0..=DISPATCH_SEARCH_TILES {
            for (tile_x, tile_y) in ring_tiles(center_x, center_y, radius) {
                if !(0..256).contains(&tile_x) || !(0..256).contains(&tile_y) {
                    continue;
                }
                // A flat road tile with a green arrow, off the screen
                // (`Car.cpp:7714`: the block is created at the spawn
                // candidate, which is not visible to any player).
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
                let z = level as f32 + 1.0;
                if self.point_on_screen(tile_x as f32 + 0.5, tile_y as f32 + 0.5, z) {
                    continue;
                }
                // A road that runs north-south is spanned along x (the
                // orientation 3 of the engine), the other along y (2).
                let span_x = matches!(direction, ROAD_UP | ROAD_DOWN);
                if self.create_roadblock_at(map, tile_x, tile_y, level, span_x, stars, slot) {
                    return true;
                }
            }
        }
        false
    }

    /// The roadblock across the road at the seed tile
    /// (`PoliceRoadblock::CreateRoadblock_575FF0`): the lanes are the run
    /// of road, pavement and field tiles across the road through the
    /// seed; the cars stand on the odd lanes, the barriers and a guard
    /// on the even ones the lane before armed with them.
    #[allow(clippy::too_many_arguments)]
    fn create_roadblock_at(
        &mut self,
        map: &GmpMap,
        seed_x: i32,
        seed_y: i32,
        level: i32,
        span_x: bool,
        stars: u8,
        slot: usize,
    ) -> bool {
        let (step_x, step_y) = if span_x { (1, 0) } else { (0, 1) };
        // The lanes across the road (the two scans of
        // `PoliceRoadblock::CreateRoadblock`, reG2
        // `Source/Police_38.cpp:2520`): walk from the seed to the near
        // edge - road tiles count, the first pavement or field tile is
        // the edge, air or a second pavement tile ends the scan - then
        // count the width to the far edge the same way.  At most twelve
        // tries each way, and a width of at most twelve.
        let type_at = |x: i32, y: i32| -> Option<BlockType> {
            map.block_at(x, y, level).map(|b| b.block_type())
        };
        let (mut cx, mut cy) = (seed_x, seed_y);
        let mut edge = false;
        let mut tries = 0u32;
        loop {
            cx -= step_x;
            cy -= step_y;
            let found = match type_at(cx, cy) {
                Some(BlockType::Road) => false,
                Some(BlockType::Pavement | BlockType::Field) => {
                    if !edge {
                        edge = true;
                        false
                    } else {
                        true
                    }
                }
                // Air (or off the map): the scan ends one tile back.
                _ => {
                    cx += step_x;
                    cy += step_y;
                    true
                }
            };
            tries += 1;
            if tries > ROADBLOCK_MAX_LANES as u32 {
                return false;
            }
            if found {
                break;
            }
        }
        // The pavement edge counts as the first lane, and the lanes then
        // start one tile inside it.
        let mut width = 0usize;
        if edge {
            width = 1;
            cx += step_x;
            cy += step_y;
        }
        let (start_x, start_y) = (cx, cy);
        edge = false;
        tries = 0;
        loop {
            cx += step_x;
            cy += step_y;
            let found = match type_at(cx, cy) {
                Some(BlockType::Road) => {
                    width += 1;
                    false
                }
                Some(BlockType::Pavement | BlockType::Field) if !edge => {
                    width += 1;
                    edge = true;
                    false
                }
                Some(BlockType::Pavement | BlockType::Field) => true,
                _ => true,
            };
            tries += 1;
            if tries > ROADBLOCK_MAX_LANES as u32 {
                return false;
            }
            if found {
                break;
            }
        }
        if width == 0 || width > ROADBLOCK_MAX_LANES {
            return false;
        }
        let lanes: Vec<(i32, i32)> = (0..width)
            .map(|i| (start_x + step_x * i as i32, start_y + step_y * i as i32))
            .collect();

        let z = level as f32 + 1.0;
        let (first_x, first_y) = lanes[0];
        let (last_x, last_y) = *lanes.last().expect("the lanes");
        let rect = if span_x {
            SpawnRect {
                left: first_x as f32,
                right: last_x as f32 + 1.0,
                top: seed_y as f32,
                bottom: seed_y as f32 + 1.0,
            }
        } else {
            SpawnRect {
                left: seed_x as f32,
                right: seed_x as f32 + 1.0,
                top: first_y as f32,
                bottom: last_y as f32 + 1.0,
            }
        };
        // The span rect has to be free
        // (`PoliceRoadblock::CreateRoadblock`: `CheckRectForCollisions`
        // and `HasWallInArea` over the whole block).
        if rect_blocked_by_map(map, rect, level)
            || rect_overlaps_cars(rect, z, &self.parked_cars)
            || rect_overlaps_peds(
                rect,
                z,
                &self.peds,
                self.player
                    .as_ref()
                    .map(|player| (player.x, player.y, player.z)),
            )
            || rect_overlaps_zone(map, rect, SPAWN_BLOCKED_ZONE_TYPE)
        {
            return false;
        }

        let mut block = Roadblock {
            center: (seed_x as f32 + 0.5, seed_y as f32 + 0.5),
            z,
            cars: Vec::new(),
            barriers: Vec::new(),
            guards: Vec::new(),
            startup: ROADBLOCK_STARTUP_TICKS,
            unseen: 0,
        };
        // The statics `sRoadblockLaneHasBarriers` / `sRoadblockLaneHasGuard`
        // of the engine: the car of a lane arms the barriers and the guard
        // of the next even lane (the army tanks disarm both).
        let mut has_barriers = true;
        let mut has_guard = true;
        let lane_count = lanes.len();
        for (lane, &(lx, ly)) in lanes.iter().enumerate() {
            if lane % 2 == 1 {
                let (model, barriers, guard) = match stars {
                    5 => (crate::cars::models::EDSELFBI, true, true),
                    6 => (crate::cars::models::TANK, false, false),
                    _ => (crate::cars::models::COPCAR, true, true),
                };
                // The tanks of the army skip the last lane.
                if !(stars == 6 && lane == lane_count - 1) {
                    // The middle cars stand at a small random angle
                    // (`Police_38.cpp:2648` and `:2990`).
                    let base = if span_x { 90.0 } else { 0.0 };
                    let angle = if lane > 0 && lane < lane_count - 1 {
                        let jitter = if span_x {
                            (self.traffic_rng.int(16) as f32 - 8.0) / 64.0
                        } else {
                            (self.traffic_rng.int(32) as f32 - 16.0) / 64.0
                        };
                        base + jitter
                    } else {
                        base
                    };
                    if let Some(index) =
                        self.spawn_roadblock_car(model, lx as f32 + 0.5, ly as f32 + 0.5, z, angle)
                    {
                        block.cars.push(index);
                    }
                }
                has_barriers = barriers;
                has_guard = guard;
            } else {
                if has_barriers {
                    // Two barriers on the lane (`objects::roadblock_21` at
                    // the offsets `kFpPoint2` and `kFpPoint8` along the
                    // road): the engine turns them across the road.
                    let angle = if span_x { 0.0 } else { 90.0 };
                    let spots = if span_x {
                        [
                            (lx as f32 + 0.5, seed_y as f32 + 0.05),
                            (lx as f32 + 0.5, seed_y as f32 + 0.2),
                        ]
                    } else {
                        [
                            (seed_x as f32 + 0.05, ly as f32 + 0.5),
                            (seed_x as f32 + 0.2, ly as f32 + 0.5),
                        ]
                    };
                    for (bx, by) in spots {
                        if self.spawn_roadblock_barrier(bx, by, z, angle) {
                            block.barriers.push((bx, by));
                        }
                    }
                }
                if has_guard && stars < 6 {
                    let angle = if span_x { 0.0 } else { 90.0 };
                    let spot = (lx as f32 + 0.5, ly as f32 + 0.5);
                    if self.spawn_roadblock_guard(spot.0, spot.1, z, angle, stars) {
                        block.guards.push(spot);
                    }
                }
            }
        }
        if block.cars.is_empty() {
            return false;
        }
        self.roadblocks[slot] = Some(block);
        true
    }

    /// A car of a roadblock (`PoliceRoadblock::CreateRoadblock`:
    /// `CarManager::SpawnCarAtCorrectZ_Scaled` - the car stands across
    /// the lane, empty, with its lights on).  Returns its index.
    fn spawn_roadblock_car(
        &mut self,
        model: u16,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
    ) -> Option<usize> {
        // `car_kind::roadblock_car_7`: at most twelve roadblock cars
        // (`CarManager::CanAllocateCarOfKind`, reG2 `Source/Car.cpp:1733`).
        let roadblock_cars = self
            .parked_cars
            .iter()
            .filter(|car| car.kind == CarKind::Roadblock)
            .count();
        if roadblock_cars >= 12 {
            return None;
        }
        let car_info = self.car_info_of(model as u8);
        let (half_w, half_h) = car_info
            .as_ref()
            .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite_index = car_info
            .as_ref()
            .map(|c| c.sprite as usize + bases[0] as usize)
            .unwrap_or(0);
        let sprite = self
            .sty_file
            .parse_sprite(&self.pal_data, sprite_index, crate::sty::SpritePalette::Own)
            .unwrap_or_else(|| StySprite {
                width: 32,
                height: 32,
                pixels: vec![255; 32 * 32 * 4],
            });
        // The lights of the roadblock cars are on
        // (`ActivateEmergencyLights` when the car has them).
        let emergency =
            model == crate::cars::models::COPCAR || model == crate::cars::models::EDSELFBI;
        self.parked_cars.push(ParkedCarSprite {
            model,
            x,
            y,
            z,
            rotation: angle,
            remap: 255,
            half_w,
            half_h,
            enterable: true,
            sprite,
            texture: None,
            damage_sprite: None,
            damage_texture: None,
            // A car of the roadblock stands still: no driver, no AI
            // (the tank man of an army tank is inside it in the engine;
            // the rebuild leaves the tanks empty).
            traffic: None,
            hijacked: false,
            kind: CarKind::Roadblock,
            driver: None,
            damage: crate::cars::CarDamage::new(),
            flags: 0,
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            doors: crate::cars::doors::CarDoors::new(
                car_info.as_ref().map(|c| c.num_doors as usize).unwrap_or(0),
            ),
            physics: None,
            engine_status: crate::cars::engine::EngineStatus::Off,
            horn: crate::cars::horn::Horn::new(),
            emergency_lights: emergency,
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
        Some(self.parked_cars.len() - 1)
    }

    /// A barrier of a roadblock (`Object::NewPhysicsObj(objects::
    /// roadblock_21, ...)`): the map object 21 of the style file.
    fn spawn_roadblock_barrier(&mut self, x: f32, y: f32, z: f32, angle: f32) -> bool {
        let sprite = self
            .sty_file
            .map_object_sprite(ROADBLOCK_BARRIER_MODEL as u8)
            .and_then(|index| {
                self.sty_file
                    .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
            })
            .unwrap_or_else(|| StySprite {
                width: 32,
                height: 32,
                pixels: vec![255; 32 * 32 * 4],
            });
        let textures = vec![None];
        self.script_objects
            .push(crate::renderer::mesh::ScriptObjectSprite {
                // A roadblock barrier: placed by the pursuit, not by a
                // script command.
                var_index: usize::MAX,
                model: ROADBLOCK_BARRIER_MODEL,
                x,
                y,
                z,
                rotation: angle,
                param: 0,
                sprites: vec![sprite],
                textures,
                frame: 0,
                frame_counter: 0,
                frame_max: 0,
                removal: crate::renderer::mesh::ObjectRemoval::Live,
            });
        true
    }

    /// A guard of a roadblock
    /// (`Police::SpawnRoadblockGuard_56F5C0`): a special ped at his spot
    /// (`guard_spot_24`) - a police cop with a pistol at police 3 and
    /// SWAT, an FBI agent with a silenced SMG at the FBI.  He stands at
    /// his spot; his shooting comes with the police on foot (phase 4).
    fn spawn_roadblock_guard(&mut self, x: f32, y: f32, z: f32, angle: f32, stars: u8) -> bool {
        use crate::renderer::peds::{
            PedKind, PED_GRAPHIC_CHARACTER, PED_GRAPHIC_COP, PED_REMAP_ZAIBATSU,
        };
        let (graphic, remap, weapon) = if stars >= 5 {
            (
                PED_GRAPHIC_CHARACTER,
                PED_REMAP_ZAIBATSU,
                crate::weapons::WeaponType::SilencedSmg,
            )
        } else {
            (PED_GRAPHIC_COP, 0, crate::weapons::WeaponType::Pistol)
        };
        self.ensure_ped_sprites(graphic, remap);
        self.peds.push(crate::renderer::peds::Ped {
            x,
            y,
            z,
            angle,
            graphic,
            remap,
            kind: PedKind::Cop,
            elvis_leader: false,
            health: 200,
            shock: 0,
            electrocuted: 0,
            shock_by_player: false,
            on_fire: false,
            bus_stop: None,
            train_station: None,
            guard_spot: Some((x, y)),
            crew_car: None,
            ambulance: None,
            steal_target: None,
            taxi_target: None,
            taxi_car: None,
            taxi_stopped: 0,
            mug_count: 0,
            dead_timer: 0,
            corpse: None,
            knockdown: None,
            shoved: None,
            falling: None,
            jump: None,
            anim: crate::renderer::player::FrameAnim::new(),
            state: 7,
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
            weapon: Some(weapon.index()),
            fire_timer: 0,
            var_index: usize::MAX,
            occupation: 0,
            objective: None,
            objective_status: 0,
            threat_reaction: 0,
            threat_search: 0,
            in_car_var: None,
            group: 0,
            group_leader: false,
            patrol: Vec::new(),
            patrol_index: 0,
            drive_aggressive: false,
            run_speed: 0.8,
            follow_car: None,
            spotted_player: false,
            gang_car_model: 0,
        });
        true
    }
}

/// The tiles of a square ring around a tile (`PathFinder::
/// FindNearbyTileMatchingSlopeType` walks the rings around the place).
pub(in crate::renderer) fn ring_tiles(
    center_x: i32,
    center_y: i32,
    radius: i32,
) -> Vec<(i32, i32)> {
    if radius == 0 {
        return vec![(center_x, center_y)];
    }
    let mut tiles = Vec::with_capacity((4 * radius) as usize);
    for offset in -radius..=radius {
        tiles.push((center_x - radius, center_y + offset));
        tiles.push((center_x + radius, center_y + offset));
        if offset != -radius && offset != radius {
            tiles.push((center_x + offset, center_y - radius));
            tiles.push((center_x + offset, center_y + radius));
        }
    }
    tiles
}
