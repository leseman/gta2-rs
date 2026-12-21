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
//! **The rebuild keeps the state machine of the engine, not its crews**:
//! the crews of the engine are peds with objectives that find their own
//! way to the criminal; the rebuild marks the police cars themselves with
//! a [`PursuitTask`] and lets the traffic AI drive them
//! (`traffic/ai.rs`).  The crew peds, the roadblocks and the escalation to
//! SWAT, FBI and army crews come with the later phases (the notes §39).

use super::arrows::*;
use super::spawn::{
    rect_blocked_by_map, rect_overlaps_cars, rect_overlaps_peds, rect_overlaps_zone,
    rect_visible_to_view, SpawnRect, POLICE_CAR_MODEL, SPAWN_BLOCKED_ZONE_TYPE,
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
    /// `PolicePursuitTarget::mTargetPoliceCrews`: the crews the star count
    /// asks for.
    pub(in crate::renderer) target_crews: u8,
    /// The crew that is on its way: the countdown of its
    /// `EmergencyCrew::mSpawnDelay` (`None` = no crew pending).
    pub(in crate::renderer) pending: Option<u32>,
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
            target_crews: 0,
            pending: None,
            gave_up: false,
        }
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
        // criminal sets the crews the pursuit asks for - police 1 sends one
        // crew, police 2 and 3 send two.  The SWAT, FBI and army crews of
        // the higher star counts come with the escalation (phase 3, the
        // notes §39).
        pursuit.target_crews = match self.wanted_star_count() {
            0 => 0,
            1 => 1,
            _ => 2,
        };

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

        // The crew that is on its way (`EmergencyCrew::Service_5CC480`:
        // `mSpawnDelay` counts down before the car spawns).
        let mut crews = self.pursuing_car_count();
        if let Some(delay) = pursuit.pending.as_mut() {
            *delay = delay.saturating_sub(1);
            if *delay == 0 {
                pursuit.pending = None;
                if self.dispatch_police_car(map, pursuit.last_seen) {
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
                } else if pursuit.pending.is_none() && pursuit.target_crews > 0 {
                    // `sDispatchCrewSpawnDelay = 200` for the first crew.
                    // The dispatch only happens above the first star
                    // (`Police.cpp:612`: `if (mWantedLevel > 0)`).
                    pursuit.pending = Some(DISPATCH_DELAY_FIRST);
                    pursuit.state = PursuitState::Responding;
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
                // star count asks for them (`sDispatchCrewSpawnDelay = 50`).
                let on_the_way = usize::from(pursuit.pending.is_some());
                if crews + on_the_way < usize::from(pursuit.target_crews)
                    && pursuit.pending.is_none()
                {
                    pursuit.pending = Some(DISPATCH_DELAY_MORE);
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
                } else if crews == 0 && pursuit.pending.is_none() && pursuit.target_crews > 0 {
                    // `Police.cpp:764`: no crew is searching and no
                    // police car is on the way: a new one is dispatched.
                    pursuit.pending = Some(DISPATCH_DELAY_FIRST);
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

    /// The crews leave their cars: the pursuit is cleared from every car
    /// (`Police::DespawnCrewInCar_56F6D0` marks the cars of the crew for
    /// despawn; the rebuild lets the traffic drive them off and recycle
    /// them).
    fn release_pursuit_crews(&mut self) {
        for car in self.parked_cars.iter_mut() {
            if let Some(traffic) = car.traffic.as_mut() {
                traffic.pursuit = None;
            }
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

    /// Send a police crew after the criminal
    /// (`Police::DispatchNewCrewToPursuit_56FAA0` +
    /// `EmergencyCrew::Service_5CC480`).
    ///
    /// The engine looks for a road tile near the last place the crews saw
    /// the criminal (`PathFinder::FindNearbyTileMatchingSlopeType`,
    /// `Police.cpp:426`) and spawns a `COPCAR` on it, off the screen
    /// (`CarManager::SpawnCarAtRoadDirection_444D20` checks the green
    /// arrow of the tile and calls `SpawnCarOnRoadNetwork_444A70`, which
    /// spawns the car on a route that leaves the screen).  The rebuild
    /// walks the rings of tiles around the last seen place and takes the
    /// first flat road whose tile carries a green arrow and whose
    /// rectangle is off the screen and free.
    fn dispatch_police_car(&mut self, map: &GmpMap, last_seen: (f32, f32, f32)) -> bool {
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
                let car_info = self.car_info_of(POLICE_CAR_MODEL);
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
                self.spawn_police_car(spawn_x, spawn_y, z, direction, last_seen);
                return true;
            }
        }
        false
    }

    /// The `COPCAR` of a dispatched crew
    /// (`EmergencyCrew::Service_5CC480`:
    /// `CarManager::SpawnCarAtRoadDirection(car_model_enum::COPCAR, ...)`).
    ///
    /// The car is a traffic car with a [`PursuitTask`]: the traffic AI
    /// drives it (`traffic/ai.rs`), the physics and the collisions are the
    /// ones of every other car.  Its emergency lights are on
    /// (`Police::TryAssignCarCrewToCriminal_5706E0` switches them on,
    /// `Car::ActivateEmergencyLights_43C920`).
    fn spawn_police_car(&mut self, x: f32, y: f32, z: f32, direction: u8, target: (f32, f32, f32)) {
        let model = POLICE_CAR_MODEL;
        let car_info = self.car_info_of(model);
        let (half_w, half_h) = car_info
            .as_ref()
            .map(|c| (c.w as f32 / 128.0, c.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        let angle = angle_of_direction(direction);
        let mut physics = self.new_traffic_physics(model as u16, half_w, half_h);
        physics.place(x, y, angle);
        physics.z = z;
        let mut traffic = TrafficState::new(direction, POLICE_PURSUIT_MAX_SPEED, 0.0);
        traffic.pursuit = Some(PursuitTask { target });
        // Decode the sprite of the car: the police car has its own picture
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
            model: model as u16,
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
            emergency_lights: true,
            trailer_link: None,
            scale: 1.0,
            cargo: None,
            last_speed: 0.0,
        });
    }
}

/// The tiles of a square ring around a tile (`PathFinder::
/// FindNearbyTileMatchingSlopeType` walks the rings around the place).
fn ring_tiles(center_x: i32, center_y: i32, radius: i32) -> Vec<(i32, i32)> {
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
