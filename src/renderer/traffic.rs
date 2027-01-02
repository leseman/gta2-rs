//! The traffic cars.
//!
//! Traffic cars are spawned from the edges of the view according to the
//! zone's traffic density and good/bad car ratios, then drive along the
//! road arrows of the blocks.  A traffic car is a `ParkedCarSprite` with a
//! `TrafficState`.
//!
//! The module is split into three files, so that no file grows too large:
//!
//! * `traffic.rs` - the types (`ParkedCarSprite`, `TrafficState`,
//!   `TrafficModels`), the damage of the cars and the tick that runs the
//!   whole traffic system.
//! * `traffic/arrows.rs` - the road arrows of the map blocks and the
//!   directions they stand for.
//! * `traffic/spawn.rs` - the spawner: the density of the traffic, the
//!   edges of the view, the lanes of the road and the car models.
//! * `traffic/drive.rs` - the driving: the arrow of the road, the speed,
//!   the collisions and the cars that leave the view.

pub(in crate::renderer) mod ai;
pub(in crate::renderer) mod arrows;
pub(in crate::renderer) mod drive;
pub(in crate::renderer) mod police;
pub(in crate::renderer) mod route;
pub(in crate::renderer) mod spawn;

use super::*;
use arrows::angle_of_direction;

/// The most traffic cars on screen at once.
///
/// The engine caps the recycled traffic at 16 cars
/// (`MakeTrafficForCurrCamera_5832C0` refuses to spend more).
pub(super) const MAX_TRAFFIC_CARS: usize = 16;

/// The car models the traffic may use, grouped by their `CARI` rating.
///
/// `CarManager::DistributeCarsByRating_444980` walks every car model of the
/// style file and adds it `rating % 10` times to the list of its rating
/// group: a rating below 10 is "bad", 10..19 "average" and 20..29 "good".
/// A rating of 99 keeps the model out of the traffic completely (the
/// special vehicles).
#[derive(Debug, Clone, Default)]
pub(super) struct TrafficModels {
    pub(super) bad: Vec<u8>,
    pub(super) average: Vec<u8>,
    pub(super) good: Vec<u8>,
}

impl TrafficModels {
    /// Build the lists from the style file's `CARI` section
    /// (`CarManager::DistributeCarsByRating_446790`): the models of the
    /// recycle list of the style (`RECY`), by the tens of their rating,
    /// every model as many times as the unit of its rating.
    pub(super) fn new(sty_file: &StyFile) -> Self {
        let mut lists = Self::default();
        let Some(infos) = sty_file.car_info() else {
            return lists;
        };
        // The recycle list of the style: a model that is not on it never
        // appears as a civilian car - the gang cars (the Zaibatsu
        // Z-type, model 70) are recycled only as cars of their gangs.
        // No `RECY` chunk: every model may appear.
        let recycle = sty_file.car_recycling_info();
        for info in infos {
            if let Some(recycle) = &recycle {
                if !recycle.contains(&info.model) {
                    continue;
                }
            }
            let list = match info.rating {
                0..=9 => &mut lists.bad,
                10..=19 => &mut lists.average,
                20..=29 => &mut lists.good,
                _ => continue,
            };
            for _ in 0..(info.rating % 10) {
                list.push(info.model);
            }
        }
        lists
    }
}

/// The driving state of a traffic car (`CarAI`).
///
/// A car that came from the level script's `PARKED_CAR` command has no
/// traffic state and stands still, exactly like in the engine, where a
/// parked car is a car without a driver and without AI.
#[derive(Debug, Clone)]
pub(super) struct TrafficState {
    /// The engine's `road_direction` the car drives in: 1 = up (north),
    /// 2 = down (south), 3 = right (east), 4 = left (west).
    ///
    /// It is the cardinal direction of the heading of the car
    /// (`CarAI::mCurrDirection`, `Ang16::GetAngleFace`).
    pub(super) direction: u8,
    /// The angle the car wants to point at (degrees, the §24 convention).
    ///
    /// It is the angle of the road direction of the block the car is on.
    pub(super) target_angle: f32,
    /// The current speed in tiles per logic tick.
    pub(super) speed: f32,
    /// The fastest speed this car may reach (`CarAI::field_74_max_speed`).
    pub(super) max_speed: f32,
    /// The lane of the road the car drives in: the distance from the
    /// middle of the road, in tiles, to the right of the driver.
    ///
    /// The engine picks the lane with `GetLaneOffset_5838E0`: the five
    /// lanes of a road are two tiles to the left of its middle, one tile
    /// to the left, the middle itself, one tile to the right and two
    /// tiles to the right.
    pub(super) lane_offset: f32,
    /// `InitCarAIControl_440590`: the car's AI controls it.
    ///
    /// A `TrafficState` means AI control; this makes the engine's split
    /// explicit.  Ordinary traffic has it, parked cars do not.
    pub(super) ai_control: bool,
    /// `StartEngine_426E00`: the engine of the car is running.
    pub(super) engine_started: bool,
    /// `CarAI::mTargetDirection`: the direction the car drives to.
    ///
    /// 0 = straight on, 1 = north, 2 = south, 3 = east, 4 = west.  The
    /// arrows of the road in front of the car set it
    /// (`TrySetTargetDirectionFromArrows_447D40`).
    pub(super) target_direction: u8,
    /// The lane the car drives to when it turns.
    ///
    /// The coordinate of the lane across the road: the x coordinate of the
    /// lane for a car that drives north or south, its y coordinate for a car
    /// that drives east or west.  The lane is the tile of the block that
    /// asks for the turn.
    ///
    /// The engine does not know the lane: it ends the turn when the
    /// cardinal direction of the heading of the car is the direction it
    /// drives to, so the car can be up to 45 degrees off and a whole tile
    /// away from the lane it drives to.  The rebuild keeps the lane, so that
    /// the car steers into it while it turns.
    pub(super) target_lane: Option<f32>,
    /// `CarAI::mFlags` bit 7 (`bTurning`): the car is in a turn.
    pub(super) turning: bool,
    /// `CarAI::mFlags` bit 6 (`bReversing`): the car backs away from an
    /// obstacle.
    pub(super) reversing: bool,
    /// `CarAI::mFlags` bit 4 (`bFlag4`): the block under the car carries
    /// the arrow of the way the car drives.
    pub(super) arrow_ahead: bool,
    /// `CarAI::mFlags` bit 10 (`bFlag10`): the direction assist of the car
    /// is at work.  While it is, the car drives slowly
    /// (`ScanAheadForObstacles_452060`).
    pub(super) direction_assist: bool,
    /// `CarAI::mFlags` bit 14 (`bTargetSetFromArrows`): the arrows of the
    /// road three tiles ahead ask for a turn.
    pub(super) target_from_arrows: bool,
    /// `CarAI::mFlags` bit 8 (`bChangingLane`): the car changes its lane.
    ///
    /// The engine's lane change (`DetectCarAhead_44D1D0`) is not part of
    /// the rebuild yet; the flag is here for the speed control.
    pub(super) changing_lane: bool,
    /// `CarAI::mManeuverActive`: the car is in a manoeuvre of the arrows.
    ///
    /// The engine sets it to 20 when the arrows ask for a turn and never
    /// counts it down.
    pub(super) maneuver_active: u8,
    /// `CarAI::mSeekingRoad`: the car looks for the road.
    ///
    /// The engine sets the flag when the road in front of the car has no
    /// arrow (`FollowRoadDirection_44A1F0`, the `default:` case) and clears
    /// it when the car is on an arrowed road again.  A car that looks for
    /// the road for 200 ticks is abandoned (`CarAI::UpdateDrivingAI_452DF0`).
    pub(super) seeking_road: bool,
    /// `CarAI::mSeekRoadTurn`: where the car looks for the road.
    ///
    /// 0 = straight ahead, 1 = to the left, 2 = to the right, 3 = behind
    /// the car.  The engine looks at the four blocks around the probe of the
    /// car and keeps the first one that carries an arrow.
    pub(super) seek_road_turn: u8,
    /// `CarAI::mOffRoadTimer`: how long the car looks for the road.
    ///
    /// The engine gives the car up after 200 ticks.  The rebuild also
    /// counts the ticks of a car that is wedged without progress
    /// (`traffic/ai.rs`), with the same limit.
    pub(super) off_road_timer: u32,
    /// The place the stuck timer measures the progress of the car from.
    ///
    /// **A rebuild fix**: a car that is wedged against a wall holds the
    /// gas and bounces in place - its speed spikes above the stuck speed
    /// on the bounce ticks, so a check of the speed alone never counts
    /// the ticks of the wedge.  The rebuild measures the progress of the
    /// car instead: the distance from this place; a car that stays
    /// within `AI_STUCK_PROGRESS` of it for `AI_OFF_ROAD_TICKS` ticks is
    /// given up (`traffic/ai.rs`).  It is the place of the last tick the
    /// car made progress or waited for an obstacle.
    pub(super) stuck_from: Option<(f32, f32)>,
    /// `CarPhysics::mTurnDirection`: the steering wheel of the car.
    ///
    /// -1 = clockwise, 0 = straight, 1 = anticlockwise.  The engine only
    /// writes the field when it turns the wheel, so the car keeps its
    /// steering when the AI leaves the wheel alone.
    pub(super) turn_direction: i32,
    /// `Car::mAbandoned`: the car is given up.
    ///
    /// The engine abandons a car that looks for the road for 200 ticks;
    /// the rebuild gives up a car that is wedged without progress as
    /// well (`traffic/ai.rs`).  The engine halts the AI of an abandoned
    /// car (`Car::SetAIHalted`, `CarAI::UpdateDriving_453470`) - the car
    /// brakes to a stop and stands in the world until the despawn rules
    /// take it out of the view; the rebuild halts a given-up traffic car
    /// the same way (`traffic/drive.rs`).  A given-up pursuing car is
    /// the exception: it leaves the world, because the pursuit service
    /// counts its crews and a car that stands with its task would keep
    /// the count up.
    pub(super) abandoned: bool,
    /// `CarAI::mForcedStopTimer`: the ticks the car stands still after it
    /// hit a ped or the player (`Char::HandleCarImpact_5538A0` sets it to
    /// 100 for a dummy driver).
    pub(super) forced_stop: u32,
    /// The AI of the car is halted for a taxi customer that hailed it
    /// (`Car::HaltAIDriving`, reG2 `Source/Car.cpp:2622`): the car brakes
    /// to a stop and stands until the customer has boarded - or given up
    /// (`Car::ResumeAIDriving`, reG2 `Source/Car.cpp:2612`).
    pub(super) taxi_halted: bool,
    /// `Car::mAI->mCarInCollision` with `mBf24.bCollidedWithCar`
    /// (`CarPhysics::HandleCarCollision_55FF20`): the index of the car
    /// this car crashed into in the last physics step, either as the car
    /// that hit or as the car that was hit.
    ///
    /// The traffic AI reacts to the collision before it drives on
    /// (`CarAI::ManageCollisions_452A20`, `traffic/ai.rs`): against the
    /// car of the player it takes its foot off the pedals, against another
    /// car it steers away from it - by the stopped timer - instead of
    /// pressing into it until the two cars wedge together.  The index
    /// shifts with the cars of the world (`MapRenderer::remove_car`).
    pub(super) collided_with_car: Option<usize>,
    /// `CarAI::mStoppedTimer`: how many ticks the car has stood still
    /// while its AI wanted it to move (`CarAI::UpdateDrivingAI_452DF0`
    /// counts a tick when the car does not move, and clears the timer
    /// when it drives on).  The reaction to a collision
    /// (`CarAI::ManageCollisions_452A20`) steers one way while the timer
    /// is below twenty ticks and the other way above it, to get around
    /// the car it hit.
    pub(super) stopped_ticks: u32,
    /// `Car::mBfA6.bTurnLeft`: the turn the car plans at the next
    /// junction.
    pub(super) turn_left: bool,
    /// `Car::mBfA6.bTurnRight`: the turn the car plans at the next
    /// junction.
    pub(super) turn_right: bool,
    /// The junctions of the route the car drives (`CarAI::mRouteIdx`).
    ///
    /// The route comes from the junction graph of the map
    /// (`traffic/route.rs`); the engine reads it from the `RGEN` chunk of
    /// the map file (`RouteFinder::Load_RGEN_588B30`).
    pub(super) route: Vec<u16>,
    /// The index of the route (-1 = no route) (`CarAI::mRouteIdx`).
    pub(super) route_idx: i32,
    /// The position in the route (`CarAI::mRoutePos`).
    pub(super) route_pos: usize,
    /// The junction the car drives into and the direction it drives in.
    ///
    /// The rebuild remembers it to refuse the turn that leads the car back
    /// through the arm of the junction it came from - the u-turn of the
    /// traffic.  The engine has no such rule: its cars turn west in a
    /// junction and then south in the same junction, so that they drive
    /// back the way they came.
    pub(super) junction_entry: Option<(u16, u8)>,
    /// The chase task of a police crew that pursues the criminal
    /// (`Car::mpChaseTask`, `CarAI::UpdateChase_44E0C0`).
    ///
    /// A car with a pursuit task is a police crew of the wanted level: it
    /// drives to the place of its task instead of following the road
    /// (`traffic/ai.rs`, the pursuit of the police, `traffic/police.rs`).
    pub(super) pursuit: Option<PursuitTask>,
    /// The chase task of an ambulance that drives to its patient
    /// (`AmbulanceTask`, reG2 `Source/AmbulanceService.cpp`): the engine's
    /// crew car drives with a chase task (`CarAI::UpdateChase_44E0C0`)
    /// like the police car; the rebuild marks the car itself
    /// (`renderer/ambulance.rs`).
    pub(super) ambulance: Option<AmbulanceDrive>,
    /// The drive of the police car that carries the arrested player away
    /// (`objectives_enum::call_police_car_54`, reG2
    /// `Source/Ped.cpp:8695`): the crew car drives to the restart point
    /// with the player as its passenger and is cleared when he is thrown
    /// out (`leave_car_and_stop_33`).
    pub(super) police_pickup: Option<PolicePickupDrive>,
}

/// The chase task of an ambulance (`AmbulanceTask`, reG2
/// `Source/AmbulanceService.cpp`).
///
/// The engine's ambulance is an `EmergencyCrew` of the pool
/// (`crew_type::paramedic_1`): its car spawns on the road of the target
/// (`CarManager::SpawnCarAtRoadDirection` with `car_model_enum::MEDICAR`,
/// `EmergencyCrewPool.cpp:636`) and the crew drives to the target with the
/// objective `goto_area_in_car_14`; within eight tiles (`kFpEight`) the car
/// halts (`Car::HaltAIDriving`) and the paramedics step out to revive the
/// patients (`AmbulanceTask::HandleObjectiveState_4FAAC0`).
#[derive(Debug, Clone, Copy)]
pub(super) struct AmbulanceDrive {
    /// The place the ambulance drives to: the road tile near the patient
    /// (`AmbulanceTask::mTargetX/Y/Z`).
    pub(super) target: (f32, f32, f32),
    /// The ambulance halted at its target (`HaltAIDriving`): the paramedics
    /// are on foot reviving the patients; the car stands still until the
    /// task ends (`Car::ResumeAIDriving`).
    pub(super) halted: bool,
    /// The destination tile of the route the car drives (`GoToBlock_447CA0`):
    /// the route is recomputed when the target's tile changes.
    pub(super) route_dest: Option<(u8, u8, i32)>,
}

/// The drive of the police car of the arrest (`call_police_car_54`,
/// reG2 `Source/Ped.cpp:8695`): the crew spawns off the screen on the
/// road near the restart point and drives there with the arrested
/// player as its passenger; when the objective's 60 ticks run out the
/// player is thrown out of the moving car (`leave_car_and_stop_33`)
/// and the car drives on.
#[derive(Debug, Clone, Copy)]
pub(super) struct PolicePickupDrive {
    /// The place the car drives to: the road tile near the restart
    /// point where the arrested player waits.
    pub(super) target: (f32, f32, f32),
    /// The destination tile of the route the car drives
    /// (`GoToBlock_447CA0`).
    pub(super) route_dest: Option<(u8, u8, i32)>,
    /// The ticks the car looks for the player before the sequence ends
    /// (**a rebuild simplification**: the engine's `call_police_car_54`
    /// timer simply runs out and the player is thrown out wherever the
    /// car is; the rebuild ends the sequence and the car drives on).
    pub(super) wait_left: u32,
}

/// The chase task of a pursuing police car (`CarChaseTask`, reG2
/// `Source/Car_3C.hpp`).
///
/// The engine's chase task holds the ped the car chases
/// (`mpTargetPed`) and the state of the chase
/// (`CarAI::UpdateChase_44E0C0` reads the current position of the ped);
/// the rebuild keeps the place the car drives to, which the police service
/// updates every tick (`traffic/police.rs`).
#[derive(Debug, Clone, Copy)]
pub(super) struct PursuitTask {
    /// The place the car drives to: the position of the criminal while the
    /// crews track him (`PoliceCrew::CanTrackCriminal_572210`), the last
    /// place they saw him after that.
    pub(super) target: (f32, f32, f32),
    /// The kind of the crew (`crew_kind`, reG2 `Source/enums.hpp:241`):
    /// the police, the SWAT, the FBI or the army - it decides the car of
    /// the crew and whether the star count still asks for it.
    pub(super) crew: CrewKind,
    /// Whether the crew is on foot (`crew_phase::on_foot_0`): the crew
    /// left the car to chase the criminal on foot (`leave_car_36`), so
    /// the car stands still until the crew is back in it
    /// (`enter_car_as_driver_35`).
    pub(super) crew_out: bool,
    /// The destination tile of the route the car drives to the criminal
    /// (`CarAI::GoToBlock_447CA0`): the route is recomputed when the
    /// criminal's tile changes.
    pub(super) route_dest: Option<(u8, u8, i32)>,
}

/// The kind of a police crew (`crew_kind`, reG2 `Source/enums.hpp:241`):
/// which unit is built for the pursuit - and for a roadblock
/// (`Police::TryCreateRoadblockAt_577370`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CrewKind {
    /// `crew_kind::police_1`: the ordinary police cars.
    Police,
    /// `crew_kind::swat_2`: the SWAT van.
    Swat,
    /// `crew_kind::fbi_3`: the cars of the FBI.
    Fbi,
    /// `crew_kind::army_4`: the vehicles of the army.
    Army,
}

impl CrewKind {
    /// The index of the kind in the crew counts and targets of the police
    /// service (`[police, swat, fbi, army]`).
    pub(super) fn idx(self) -> usize {
        match self {
            CrewKind::Police => 0,
            CrewKind::Swat => 1,
            CrewKind::Fbi => 2,
            CrewKind::Army => 3,
        }
    }

    /// The kind of a crew by the model of its car (the inverse of
    /// [`CrewKind::car_model`]): the crew cars of the traffic that a
    /// witnessed crime alerts (`Police::TryAssignCarCrewToCriminal_5706E0`).
    pub(super) fn of_model(model: u16) -> Option<CrewKind> {
        use crate::cars::models;
        match model {
            models::COPCAR => Some(CrewKind::Police),
            models::SWATVAN => Some(CrewKind::Swat),
            models::EDSELFBI => Some(CrewKind::Fbi),
            models::GUNJEEP => Some(CrewKind::Army),
            _ => None,
        }
    }

    /// The car model of the crew (`EmergencyCrew::Service_5CC480` spawns a
    /// `COPCAR` for the police and a `SWATVAN` for the SWAT; the FBI cars
    /// of the traffic spawner are the `EDSELFBI` and the army cars the
    /// `GUNJEEP`, `Car.cpp:7508`).
    pub(super) fn car_model(self) -> u16 {
        match self {
            CrewKind::Police => crate::cars::models::COPCAR,
            CrewKind::Swat => crate::cars::models::SWATVAN,
            CrewKind::Fbi => crate::cars::models::EDSELFBI,
            CrewKind::Army => crate::cars::models::GUNJEEP,
        }
    }

    /// The members of the crew (`Police::SpawnCrewInCar` puts a leader
    /// and a passenger in the car; `PoliceCrew::SpawnSWAT` a leader and
    /// three members).
    pub(super) fn member_count(self) -> usize {
        match self {
            CrewKind::Swat => 4,
            _ => 2,
        }
    }

    /// The health of a crew member at the given star count
    /// (`Police::SpawnCrewInCar`, reG2 `Source/Police.cpp:951`: the police
    /// have 50 at the first star and 100 after, the SWAT 400
    /// (`PoliceCrew::SpawnSWAT`, `Police_38.cpp:252`), the FBI and the
    /// army 250).
    pub(super) fn health(self, stars: u8) -> u32 {
        match self {
            CrewKind::Police => {
                if stars <= 1 {
                    50
                } else {
                    100
                }
            }
            CrewKind::Swat => 400,
            CrewKind::Fbi | CrewKind::Army => 250,
        }
    }

    /// The weapon of a crew member (`PoliceCrew::SpawnSWAT` forces a
    /// pistol, `Police::SpawnCrewInCar` a pistol for the police, a
    /// silenced SMG for the FBI and an SMG for the army).
    pub(super) fn weapon(self) -> u8 {
        match self {
            CrewKind::Police | CrewKind::Swat => crate::weapons::WeaponType::Pistol.index(),
            CrewKind::Fbi => crate::weapons::WeaponType::SilencedSmg.index(),
            CrewKind::Army => crate::weapons::WeaponType::Smg.index(),
        }
    }
}

impl TrafficState {
    /// The state of a traffic car that drives in a direction.
    pub(super) fn new(direction: u8, max_speed: f32, lane_offset: f32) -> Self {
        TrafficState {
            direction,
            target_angle: angle_of_direction(direction),
            speed: 0.0,
            max_speed,
            lane_offset,
            ai_control: true,
            engine_started: true,
            target_direction: 0,
            target_lane: None,
            turning: false,
            reversing: false,
            arrow_ahead: false,
            direction_assist: false,
            target_from_arrows: false,
            changing_lane: false,
            maneuver_active: 0,
            seeking_road: false,
            seek_road_turn: 0,
            off_road_timer: 0,
            stuck_from: None,
            forced_stop: 0,
            taxi_halted: false,
            collided_with_car: None,
            stopped_ticks: 0,
            turn_direction: 0,
            abandoned: false,
            turn_left: false,
            turn_right: false,
            route: Vec::new(),
            route_idx: -1,
            route_pos: 0,
            junction_entry: None,
            pursuit: None,
            ambulance: None,
            police_pickup: None,
        }
    }
}

/// `threat_reaction_enum::react_as_emergency_1`.
pub(super) const REACT_AS_EMERGENCY_1: u8 = 1;
/// `threat_reaction_enum::run_away_3`.
pub(super) const RUN_AWAY_3: u8 = 3;

/// A dummy driver inside a traffic car (`PedManager::CreateDummyDriver`).
///
/// The original creates a real ped in `ped_state_1::in_car_10` /
/// `ped_state_2::ped2_driving_10`, with occupation `dummy_driver_4`, health
/// 100 and a target door 0.  The rebuild keeps the driver state with the
/// car; it does not render or schedule this ped separately.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct DriverPed {
    /// `ped_ocupation_enum::dummy_driver_4`.
    pub(super) occupation: u8,
    /// `ped_state_1::in_car_10`.
    pub(super) in_car: bool,
    /// `ped_state_2::ped2_driving_10`.
    pub(super) driving: bool,
    /// `set_target_car_door(0)`.
    pub(super) target_car_door: u8,
    /// `set_health(100)`.
    pub(super) health: u32,
    /// `mThreatReaction` (`threat_reaction_enum`): no reaction, emergency,
    /// normal, run away.  `react_as_emergency_1` keeps the player out
    /// (`Car::CanBeEnteredByPed`, `Car::IsDoorLockedForPed`).
    pub(super) threat_reaction: u8,
    /// The gang of the driver (`Ped::mpGang`): the car of the traffic of a
    /// gang is driven by a member of that gang
    /// (`Car::AddGangDriver_4304A0` -> `PedManager::SpawnGangDriver_50AF90`:
    /// occupation `gang_driver_42`, the remap and the weapon of the gang,
    /// `ped_class::gang_member_1`).  `None` for an ordinary civilian driver.
    pub(super) gang: Option<String>,
}

impl DriverPed {
    /// `PedManager::CreateDummyDriver` + `Car::SpawnDriverPed`.
    pub(super) fn dummy_driver() -> Self {
        Self {
            occupation: 4,
            in_car: true,
            driving: true,
            target_car_door: 0,
            health: 100,
            threat_reaction: RUN_AWAY_3,
            gang: None,
        }
    }

    /// `PedManager::SpawnGangDriver_50AF90`: the driver of the car of the
    /// traffic of a gang is a member of that gang (`Car::AddGangDriver_4304A0`).
    ///
    /// The engine gives him the occupation `gang_driver_42`, the remap and
    /// the weapon of the gang (`ForceWeapon(pGang->GetCurrentWeapon())`)
    /// and the class `gang_member_1`; the remap of the rednecks is half of
    /// them the blond head variant.  The stepped-out driver of a gang car
    /// is the member of the gang, not an ordinary civilian
    /// (`spawn_robbed_driver` wears his identity).
    pub(super) fn gang_driver(gang: String) -> Self {
        Self {
            occupation: 42,
            in_car: true,
            driving: true,
            target_car_door: 0,
            health: 100,
            threat_reaction: RUN_AWAY_3,
            gang: Some(gang),
        }
    }
}

/// The kind of a car (`car_kind`).
///
/// The engine counts the traffic cars in two counters
/// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`).
/// A car that the player takes away from its driver moves from the first
/// counter to the second one (`Car::MarkProtoRecycled`), but both counters
/// count against the limit of the traffic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CarKind {
    /// `car_kind::parked_car_9`: a car of the level script.  It does not
    /// count against the traffic.
    Parked,
    /// `car_kind::recycled_1`: a traffic car.
    Recycled,
    /// `car_kind::proto_recycled_2`: a traffic car the player took away
    /// from its driver.
    ProtoRecycled,
    /// `car_kind::police_6`: a police unit of the pursuit
    /// (`CarManager::CanAllocateCarOfKind`, reG2 `Source/Car.cpp:1731`:
    /// the police units have their own counter, `mUnitCars`, and they do
    /// not count against the traffic).
    PoliceUnit,
    /// `car_kind::paramedic_car_4`: the ambulance of the ambulance
    /// service (`CarManager::CanAllocateCarOfKind`, reG2
    /// `Source/Car.cpp:1731`: the paramedic cars have their own counter
    /// and do not count against the traffic; the rebuild has at most two
    /// of them - one per task slot of `AmbulanceService`).
    Ambulance,
    /// `car_kind::roadblock_car_7`: a car of a roadblock
    /// (`PoliceRoadblock::CreateRoadblock`, reG2
    /// `Source/Police_38.cpp:2504`): the cars the police park across the
    /// road.  They stand still and do not count against the traffic
    /// (`mRoadblockCars < 12`).
    Roadblock,
}

/// A parked car placed by the level script.
pub(super) struct ParkedCarSprite {
    /// The car model ID.
    pub(super) model: u16,
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The height in tiles.
    pub(super) z: f32,
    /// The rotation in degrees.
    pub(super) rotation: f32,
    /// The car remap palette (`car_remap_enum`): the shared palette
    /// number, or 255 for the car's own palette
    /// (`Sprite::SetPaletteSprites_420700`).
    pub(super) remap: u8,
    /// Half-width of the car collision box in tiles (from CARI `w` pixels / 128).
    pub(super) half_w: f32,
    /// Half-height of the car collision box in tiles (from CARI `h` pixels / 128).
    pub(super) half_h: f32,
    /// Whether the player may enter the car.
    ///
    /// The engine's `Car::IsEnterable_445360` refuses a car whose
    /// `info_flags` have the `trailer` bit (`Car::IsTrailerInfo_421640`),
    /// so the container (the car model 65) is not enterable.
    pub(super) enterable: bool,
    /// The car's graphic.
    pub(super) sprite: StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
    /// The picture of the damaged car.
    ///
    /// The picture of a damaged car is the picture of the car with the
    /// deltas of the style file drawn over it
    /// (`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2
    /// `Source/sprite.cpp:355`).  It is `None` while the car has no
    /// damaged place.
    pub(super) damage_sprite: Option<StySprite>,
    /// The uploaded texture of the damaged car.
    pub(super) damage_texture: Option<egui::TextureHandle>,
    /// The traffic state, when the car drives by itself.
    ///
    /// `None` for a parked car of the level script: it stands still, like
    /// the engine's parked cars do.  A traffic car has a state and drives
    /// along the road arrows (see the notes §37).
    pub(super) traffic: Option<TrafficState>,
    /// Whether the player has taken the car away from its driver.
    ///
    /// The engine gives the car to the player and the AI of the car is gone
    /// (`Car::AssignDriver` calls `Car::DeAllocateAI` when the new driver
    /// is the player).  The car keeps its physics and its speed, but the
    /// traffic does not drive it any more.
    pub(super) hijacked: bool,
    /// The kind of the car (`car_kind`).
    ///
    /// The engine counts the traffic cars in two counters
    /// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`);
    /// a car the player took away from its driver is a "proto recycled"
    /// car (`Car::MarkProtoRecycled`).
    pub(super) kind: CarKind,
    /// The physics of the car (`CarPhysics`).
    ///
    /// `None` while nobody drives the car: a parked car of the level script
    /// stands still, like in the engine.  The physics is built when the
    /// player gets into the car (or when the traffic starts to drive it).
    pub(super) physics: Option<crate::cars::CarPhysics>,
    /// The dummy driver of a traffic car (`Car::SpawnDriverPed`).
    pub(super) driver: Option<DriverPed>,
    /// The damage of the car (`Car::mDamage` and the rest).
    ///
    /// The engine does not have a health of 100 for its cars: the damage
    /// grows with every hit and every crash, the car catches fire at 16000,
    /// burns bigger at 25000 and explodes at 32000
    /// (`Car::AccumulateDamage_43DA90`, reG2 `Source/Car.cpp:3689`).
    pub(super) damage: crate::cars::CarDamage,
    /// How many ticks the car ignores further crash damage
    /// (`renderer::car_response::CRASH_DAMAGE_COOLDOWN_TICKS`).
    ///
    /// **A rebuild fix**: a car in sustained contact with another car would
    /// otherwise take the damage of every bounce of the contact until it
    /// catches fire.  The crash that damages the car starts the cooldown;
    /// the crashes that follow while the car stays in contact do not
    /// damage it until the cooldown runs down.  It counts down in the
    /// service that drives the car (the player, the traffic or nobody).
    pub(super) crash_cooldown: u32,
    /// The variable index of the car: the base-pointer index of the command
    /// that declares it (`SCR_CAR_DATA_DEC`), the index the script names it
    /// by - the mission cleanup and the stored car resolve by it.
    /// `usize::MAX` for a car the script does not name (a traffic car).
    pub(super) var_index: usize,
    /// The flags of the car (`car_flags.hpp`).
    ///
    /// The level script sets them (`ScriptThread.cpp:5679`): a car of the
    /// script can be bulletproof, rocketproof or flameproof.
    pub(super) flags: u16,
    /// The alarm of the car (`Car::TriggerCarAlarm_43A9F0`).
    ///
    /// The alarm rings when the car is stolen or when it takes damage, and
    /// it rings for twenty seconds while the lights of the car flash.  The
    /// car has to have the alarm for that: the level script gives it with
    /// `GIVE_CAR_ALARM` (the flag `car_flag::CarAlarm`).
    pub(super) alarm: crate::cars::alarm::CarAlarm,
    /// The fire of the car (`Car::SpawnDamageFireEffect_43B870`).
    ///
    /// The fire is attached to the car, so it follows the car while it
    /// drives.  It is there from the damage of 16000 on and it grows bigger
    /// at the damage of 25000.
    pub(super) fire: Option<super::combat::CarFire>,
    /// Whether the car has become a wreck (`Car::TurnToWreck_4436A0`).
    ///
    /// A wreck has the picture of the wreck model of its car and it burns.
    pub(super) is_wreck: bool,
    /// The doors of the car (`Car::mDoors`).
    ///
    /// The doors open and close in four animation frames, and every frame is
    /// a delta sprite of the style file that is drawn over the picture of
    /// the car (`Car_Door::Service_439DA0`, `Car::ServiceDoors_441B00`).
    pub(super) doors: crate::cars::doors::CarDoors,
    /// The state of the engine of the car (`Car::mEngineStatus`).
    ///
    /// The engine of a car that stands still is off; the accelerator (or
    /// the reverse gear) starts it and it runs on the next tick
    /// (`Car::UpdateEngineStatus_441520`).  The engine of a car of the
    /// traffic runs from the start (`Car::StartEngine_426E00`).
    pub(super) engine_status: crate::cars::engine::EngineStatus,
    /// The horn of the car (`Car::mHorn`).
    ///
    /// The driver of the car holds the special key to sound the horn; the
    /// emergency vehicles have no horn: the key switches their emergency
    /// lights on and off (`Car::HandleSpecialInput_441800`).
    pub(super) horn: crate::cars::horn::Horn,
    /// Whether the emergency lights of the car are on
    /// (`Car::mBfA4.bEmergencyLights`).
    ///
    /// The siren of an emergency vehicle belongs to its lights: they are
    /// switched on with the special key and the siren sounds while they
    /// are on (`Car::ActivateEmergencyLights_43C920`).
    pub(super) emergency_lights: bool,
    /// The trailer of the car (`Car::mpTrailer`).
    ///
    /// The place of the pair in [`MapRenderer::trailers`].  A cab has the
    /// trailer that it pulls and a trailer has the cab that pulls it.
    pub(super) trailer_link: Option<usize>,
    /// The scale of the picture of the car (`Car::mScale`).
    ///
    /// The small cars of the script (the ones with a trailer id of -2) are
    /// half as big as the other cars (`CarManager::SpawnCar_426AC0`).
    pub(super) scale: f32,
    /// The cargo that stands on a flatbed.
    ///
    /// `ScriptThread::SCRCMD_CAR_DECSET_503BC0` (reG2
    /// `Source/ScriptThread.cpp:528`): the picture of the cargo is attached
    /// to the picture of the flatbed and turned by 180 degrees.  The cargo
    /// is not a trailer of its own: it has no physics and it does not
    /// follow the flatbed on its own.
    pub(super) cargo: Option<AttachedSprite>,
    /// The gang icon on the roof of a gang car (`Car::AttachGangIcon_440660`):
    /// the picture of the object `arrow_colour + 286` attached to the centre
    /// of the car, turned with it.  A car of the traffic of a gang wears the
    /// icon of its gang (`CarManager::SpawnCarOnRoadNetwork_444A70`); a
    /// respray takes it off again (`Car::ResprayOrChangePlates` clears it).
    pub(super) gang_icon: Option<AttachedSprite>,
    /// The cannon on the roof of a tank (`Car::PutTankCannonOnRoof_440B10`:
    /// the sprite of the object `tank_cannon_148`, attached a little
    /// forward of the centre and turned by [`Self::turret_offset`]).
    /// `None` on every other car.
    pub(super) turret: Option<AttachedSprite>,
    /// The turn of the turret against the heading of the car, in degrees
    /// (`AttachedSprite::mOffsetRot`): the world angle of the cannon is
    /// the rotation of the car plus this offset.
    pub(super) turret_offset: f32,
    /// The weapons of this car (`WeaponManager::add_car_weapon_4338E0`):
    /// the bought bomb, oil stain, mines and machine gun (15..18) and the
    /// roof weapons the car is spawned with - the tank gun (19), the
    /// fire truck gun (20) and the army gun jeep gun (22) - in slot order
    /// by weapon number less 15.  The weapons belong to the car: another
    /// car does not have them.
    pub(super) car_weapons: [Option<crate::weapons::Weapon>; 8],
    /// Whether the car bomb is armed on this car
    /// (`objects::car_bomb_132`, attached to the car by
    /// `Car::FireCarBomb`): the bomb is a **timed** bomb - it counts
    /// [`bomb_timer`] down and sets the car off when it runs out
    /// (`Object::TriggerCarExplosionIfApplicable` when the animation of
    /// the attached bomb finishes); there is no manual detonation.  A
    /// car that explodes while armed goes off with it.
    pub(super) bomb_armed: bool,
    /// The ticks until the armed car bomb sets the car off
    /// (`Object::mTimer` of the attached bomb, `mNextDefinitionTimer`
    /// 120 of the `car_bomb_132` template).
    pub(super) bomb_timer: u32,
    /// The crane that carries this car (`Crane::mpSpriteOnHook`).
    ///
    /// A car on a hook is out of the world: the engine unlinks it from the
    /// active list, deactivates it and frees its physics
    /// (`Crane::HookPickupCar_47EF80`).  The rebuild keeps the car and flags
    /// it: the car services skip it, and the crane places it at the hook
    /// every tick (`Crane::UpdateCraneSprites`).
    pub(super) on_crane_hook: Option<usize>,
    /// The speed of the car in the tick before (`SoundPosEntry::mLastSpeed`).
    ///
    /// The engine keeps the speed of every car of the world to know when a
    /// heavy vehicle comes to a full stop: the air brakes hiss when the car
    /// drove in the tick before and stands still now
    /// (`sound_obj::HandleHeavyVehicleStopSound_417E30`, reG2
    /// `Source/sound_obj.cpp:2708`).
    pub(super) last_speed: f32,
}

/// A picture the engine attaches to the picture of a car
/// (`Sprite::AttachSprite`): the cargo that stands on a flatbed
/// (`TRUKTRNS`, turned by 180 degrees) and the gang icon on the roof of a
/// gang car (`Car::AttachGangIcon_440660`, at the centre of the car).
#[derive(Clone)]
pub(super) struct AttachedSprite {
    /// The picture that is attached.
    pub(super) sprite: StySprite,
    /// The uploaded texture of the picture.
    pub(super) texture: Option<egui::TextureHandle>,
}

impl ParkedCarSprite {
    /// The layer the car is drawn on at height `z`
    /// (`Sprite::ComputeZLayer_5A1BD0`).
    ///
    /// An ordinary car is drawn on the layer of its height plus the
    /// slope adjustment of its footprint (`CheckSlopeTopInFootprint`:
    /// a slope lifts it a layer, a slope in the block above two).  A car
    /// of a train (`Car::IsTrainModel`) is drawn on the bare layer of
    /// its height, without the adjustment: the railways run on slopes
    /// and bridges, and the adjustment would flicker the draw order of
    /// the train where it crosses them.
    pub(super) fn draw_layer(&self, map: &crate::map::GmpMap, z: f32) -> i32 {
        if crate::cars::models::is_train_model(self.model) {
            (z - 1.0).floor() as i32
        } else {
            super::mesh::sprite_layer(map, self.x, self.y, z)
        }
    }

    /// A car with a dummy driver, AI control and a started engine.
    pub(super) fn is_driven_ai_car(&self) -> bool {
        self.driver.is_some()
            && self
                .traffic
                .as_ref()
                .is_some_and(|traffic| traffic.ai_control && traffic.engine_started)
    }

    /// The picture of the car and the slot of its texture.
    ///
    /// The engine draws the deltas of the damaged places over the picture
    /// of the car itself (`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2
    /// `Source/sprite.cpp:355`), so a damaged car is drawn with its dents.
    /// The rebuild keeps the picture of the whole car and the picture of
    /// the damaged car apart, so every path that draws a car has to ask
    /// for the picture here.
    pub(super) fn picture(&mut self) -> (&StySprite, &mut Option<egui::TextureHandle>) {
        match self.damage_sprite.as_ref() {
            Some(sprite) => (sprite, &mut self.damage_texture),
            None => (&self.sprite, &mut self.texture),
        }
    }
}

/// The alarm of the cars of the world.
impl MapRenderer {
    /// `Car::TriggerCarAlarm_43A9F0` (reG2 `Source/Car.cpp:2343`): the alarm
    /// of a car rings when the car has the alarm, has no driver and is not
    /// destroyed yet.
    ///
    /// The engine calls this when the car is stolen (`Ped.cpp:9847`), when a
    /// bullet hits it (`Weapon.cpp:1301`), when it collides with something
    /// (`CarPhysics.cpp:2420`) and when an explosion hits it
    /// (`Explosion.cpp:546`).
    pub(super) fn trigger_car_alarm(&mut self, index: usize) {
        self.trigger_car_alarm_inner(index, false);
    }

    /// `Car::TriggerCarAlarm_43A9F0` for a stolen car: the alarm only
    /// sounds on the first theft, not when the player steps out and
    /// back in again.
    pub(super) fn trigger_car_alarm_when_stolen(&mut self, index: usize) {
        self.trigger_car_alarm_inner(index, true);
    }

    fn trigger_car_alarm_inner(&mut self, index: usize, stolen: bool) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        let armed = car.flags & crate::cars::damage::car_flag::CAR_ALARM != 0;
        let has_driver = car.driver.is_some()
            || self.player.as_ref().and_then(|player| player.car_index()) == Some(index);
        let destroyed = car.damage.is_destroyed();
        let emergency = car.emergency_lights;
        if let Some(car) = self.parked_cars.get_mut(index) {
            if stolen {
                car.alarm
                    .trigger_when_stolen(armed, has_driver, destroyed, emergency);
            } else {
                car.alarm.trigger(armed, has_driver, destroyed, emergency);
            }
        }
    }

    /// `Car::UpdateLights_441E70` (reG2 `Source/Car.cpp:5352`): the alarm
    /// of every car of the world counts down on the logic tick.
    ///
    /// The engine services the lights of every car with
    /// `Car::ServiceDoorsLightsAndHorn_4426D0`, so the alarm of a car
    /// counts down while nobody looks at it.
    pub(super) fn service_car_alarms(&mut self) {
        for car in self.parked_cars.iter_mut() {
            car.alarm.update();
        }
    }

    /// The sound of the damage of the cars of the world.
    ///
    /// `sound_obj::HandleCarDamageSound_4174B0` (reG2
    /// `Source/sound_obj.cpp:2350`): the engine of a car that takes damage
    /// rattles while the engine of the car runs and the car takes more
    /// damage than the 16000 - the damage at which the car catches fire.
    ///
    /// The loudness of the sound falls off with the distance to the player
    /// (`VolCalc(vol, Fix16(7), ...)`), so the sound is gone at seven tiles.
    pub(super) fn car_damage_sounds_of_tick(
        &self,
    ) -> Vec<(usize, crate::cars::car_sounds::CarDamageSound)> {
        let Some(player) = self.player.as_ref() else {
            return Vec::new();
        };
        let player_car = player.car_index();
        let mut sounds = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            if Some(index) == player_car {
                // The car of the player has a sound of its own.
                continue;
            }
            let Some(physics) = &car.physics else {
                continue;
            };
            let Some(sound) = crate::cars::car_sounds::car_damage_sound(
                physics,
                car.engine_status,
                car.damage.damage,
            ) else {
                continue;
            };
            let dx = car.x - player.x;
            let dy = car.y - player.y;
            let distance = (dx * dx + dy * dy).sqrt();
            let Some(volume) = crate::renderer::sound_volume(
                sound.volume,
                distance,
                crate::renderer::DAMAGE_SOUND_DISTANCE,
            ) else {
                // The car is too far away to be heard.
                continue;
            };
            sounds.push((
                index,
                crate::cars::car_sounds::CarDamageSound {
                    // The loudness that the player hears.
                    volume,
                    ..sound
                },
            ));
        }
        sounds
    }

    /// The sound of the alarm of the cars of the world.
    ///
    /// `sound_obj::HandleCarAlarmSound_417680` (reG2
    /// `Source/sound_obj.cpp:2280`): the alarm of a car rings while the
    /// lights of the car flash.  The engine plays it with the volume 50.
    ///
    /// The loudness of the sound falls off with the distance to the player
    /// (`VolCalc(50, Fix16(204800, 0), ...)`), so the alarm is gone at
    /// twelve and a half tiles.
    pub(super) fn car_alarm_sounds_of_tick(
        &self,
    ) -> Vec<(usize, crate::cars::car_sounds::CarAlarmSound)> {
        let Some(player) = self.player.as_ref() else {
            return Vec::new();
        };
        let player_car = player.car_index();
        let mut sounds = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            if Some(index) == player_car {
                // The car of the player has a sound of its own.
                continue;
            }
            let Some(sound) =
                crate::cars::car_sounds::car_alarm_sound(car.model, car.alarm.is_ringing())
            else {
                continue;
            };
            let dx = car.x - player.x;
            let dy = car.y - player.y;
            let distance = (dx * dx + dy * dy).sqrt();
            let Some(volume) = crate::renderer::sound_volume(
                sound.volume,
                distance,
                crate::renderer::ALARM_SOUND_DISTANCE,
            ) else {
                // The car is too far away to be heard.
                continue;
            };
            sounds.push((
                index,
                crate::cars::car_sounds::CarAlarmSound {
                    // The loudness that the player hears.
                    volume,
                    ..sound
                },
            ));
        }
        sounds
    }

    /// The sound of the cars that burn.
    ///
    /// The fire of a car is an explosion of the world (`Car::
    /// SpawnDamageFireEffect_43B870`), and the explosion makes the sound of a
    /// burning car (`sound_obj::ProcessOtherObjects`, reG2
    /// `Source/sound_obj.cpp:5606`).  The fire of the engine lives as long
    /// as the car (`explosion_timer::forever_9999`), so the sound of the
    /// burning car does not stop while the car burns: the engine queues it
    /// again and again, and the sound starts over when it is over.
    ///
    /// The loudness of the sound falls off with the distance to the player
    /// (`VolCalc(volume, Fix16(7), ...)`), so the sound is gone at seven
    /// tiles.
    pub(super) fn car_burning_sounds_of_tick(
        &self,
    ) -> Vec<(usize, crate::cars::car_sounds::CarFireSound)> {
        let Some(player) = self.player.as_ref() else {
            return Vec::new();
        };
        let mut sounds = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            let Some(fire) = car.fire.as_ref() else {
                // The car does not burn.
                continue;
            };
            let sound = crate::cars::car_sounds::car_fire_sound(fire.level);
            let dx = car.x - player.x;
            let dy = car.y - player.y;
            let distance = (dx * dx + dy * dy).sqrt();
            let Some(volume) = crate::renderer::sound_volume(
                sound.volume,
                distance,
                crate::renderer::CAR_FIRE_SOUND_DISTANCE,
            ) else {
                // The car is too far away to be heard.
                continue;
            };
            sounds.push((
                index,
                crate::cars::car_sounds::CarFireSound {
                    // The loudness that the player hears.
                    volume,
                },
            ));
        }
        sounds
    }
}

/// A map with a road at the level 0 for the given tiles and arrows.
///
/// The tests of the traffic and of the route finder need a map with a road
/// whose arrows they know; every other tile of the map is empty.
#[cfg(test)]
pub(in crate::renderer) fn test_road_map(roads: &[(i32, i32, u8)]) -> GmpMap {
    let mut blocks = vec![crate::map::BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 1, // a road
    }];
    let mut columns = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            let id = roads
                .iter()
                .find(|(rx, ry, _)| *rx == x && *ry == y)
                .map(|(_, _, arrows)| {
                    let id = blocks.len() as u16;
                    blocks.push(crate::map::BlockInfo {
                        left: 0,
                        right: 0,
                        top: 0,
                        bottom: 0,
                        lid: 0,
                        arrows: *arrows,
                        slope_type: 1,
                    });
                    id
                })
                .unwrap_or(0);
            columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
                height: 1,
                offset: 0,
                block_ids: vec![id],
            });
        }
    }
    GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: Vec::new(),
    }
}

impl MapRenderer {
    /// The anti strength of a car model (`Car::GetAntiStrength_43A1D0`).
    ///
    /// The value comes from the `.gci` file of the city (`mAntiStrngth`): it
    /// scales the damage that the car takes.  A car without handling data
    /// takes the damage as it comes.
    pub(super) fn anti_strength_of(&self, model: u16) -> f32 {
        self.model_physics
            .physics_of(model as u8)
            .map(|handling| handling.anti_strength)
            .unwrap_or(1.0)
    }

    /// A damaged car is slower (`Car::GetDamageFactorOnSpeed_439EE0`).
    ///
    /// The factor belongs to the physics of the car, so it is given to the
    /// physics of the car that took the damage.
    fn update_car_speed_factor(&mut self, index: usize) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        let damage = car.damage.damage;
        if let Some(physics) = self.parked_cars[index].physics.as_mut() {
            physics.set_damage(damage as u16);
        }
    }

    /// `Car::AccumulateDamage_43DA90` (reG2 `Source/Car.cpp:3689`).
    ///
    /// The damage of the car grows: at 16000 the car catches fire, at 25000
    /// it burns bigger and at 32000 it explodes.  The damage that was really
    /// applied is returned - the engine uses it for the score of the player
    /// (`PlayerScoreTracker::AwardCarDamageScore`).
    pub(super) fn damage_car(&mut self, index: usize, damage: i32) -> i32 {
        self.damage_car_hit(index, damage, None)
    }

    /// The damage of a weapon that hits the car.
    ///
    /// `hit` is the place of the hit in the world: the engine puts the
    /// fire of the car at the place of the hit
    /// (`Car::SpawnDamageFireEffect_43B870`).
    pub(super) fn damage_car_hit(
        &mut self,
        index: usize,
        damage: i32,
        hit: Option<(f32, f32)>,
    ) -> i32 {
        self.damage_car_hit_by_player(index, damage, hit, false)
    }

    /// The damage of a weapon that hits the car, with the blame of the
    /// hit: if the damage destroys the car, the blast of its explosion
    /// credits the shooter the way the engine credits `mExploderPedId`
    /// (`Car::HandleCarHitByObject_43F130`, `Explosion.cpp:510-548`).
    pub(super) fn damage_car_hit_by_player(
        &mut self,
        index: usize,
        damage: i32,
        hit: Option<(f32, f32)>,
        by_player: bool,
    ) -> i32 {
        let Some(car) = self.parked_cars.get(index) else {
            return 0;
        };
        if car.damage.is_destroyed() {
            return 0;
        }
        let anti_strength = self.anti_strength_of(car.model);
        let level = car.damage.level;
        let applied = self.parked_cars[index]
            .damage
            .accumulate(damage, anti_strength);
        let new_level = self.parked_cars[index].damage.level;
        // `Car::SpawnDamageFireEffect_43B870`: the fire of the car.  A
        // single hit can cross both stages (the rocket does 32000), so
        // every stage that is new gets its fire.
        for fire_level in (level + 1)..=new_level {
            if fire_level >= 3 {
                // The damage level 3 is the small flame, the level 4 the
                // big fire.  The engine puts the fire at the place of the
                // hit: the middle between the hit and the centre of the
                // car.
                let offset = hit.map(|(x, y)| {
                    let (car_x, car_y, rotation) = {
                        let car = &self.parked_cars[index];
                        (car.x, car.y, car.rotation)
                    };
                    crate::cars::physics::rotate_vector(
                        ((x - car_x) * 0.5, (y - car_y) * 0.5),
                        rotation,
                    )
                });
                self.spawn_car_fire(index, fire_level - 2, offset);
            }
        }
        if self.parked_cars[index].damage.damage >= crate::cars::damage::MAX_DAMAGE {
            // `Car::HandleCarExplosion_43D840` at the damage of 32000:
            // the explosion of the item (`explosion_type::item_19`).
            self.explode_car_with_blast(index, super::combat::ITEM_BLAST_RADIUS, by_player);
            if by_player {
                // The wanted points of the destroyed car
                // (`Car.cpp:3677` and `:3871`): on screen, at least the
                // first star, else 200 more.
                self.report_car_destroyed_wanted(index);
            }
        } else {
            // A damaged car is slower (`Car::GetDamageFactorOnSpeed_439EE0`).
            self.update_car_speed_factor(index);
        }
        // `Car::TriggerCarAlarm_43A9F0` (reG2 `Source/Car.cpp:2343`): the
        // alarm of the car rings when the car takes damage
        // (`Weapon.cpp:1301`).
        self.trigger_car_alarm(index);
        applied
    }

    /// The wanted points of a car the player destroyed
    /// (`Car::HandleCarExplosion_43D840` and its twin at `Car.cpp:3871`):
    /// reported only when the car is in the player's view
    /// (`CrimeReportQueue::ShouldReportCarCrime_485090`:
    /// `IsSpriteInPlayerBounds` of the car sprite), and then the wanted
    /// level rises to at least the first star (`cop_1_stars` = 600), or
    /// by 200 points above it.
    fn report_car_destroyed_wanted(&mut self, index: usize) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        let rect = spawn::SpawnRect::centered(car.x, car.y, car.half_w, car.half_h);
        if !spawn::rect_visible_to_view(rect, self.view_bounds(player.z)) {
            return;
        }
        if self.wanted_points < 600 {
            self.raise_wanted_to_first_star();
        } else {
            self.add_wanted_points(200);
        }
    }

    /// The damage of a crash (`Car::ApplyImpactDamage_43D5D0`).
    ///
    /// The impulse of the collision is multiplied by 200 and the result is
    /// the damage of the car.
    ///
    /// `area` is the place of the car that the crash hit: the engine marks
    /// it, so that the picture of the car shows the damage
    /// (`Car::TryDamageArea_43D2C0`).
    pub(super) fn impact_damage_car(
        &mut self,
        index: usize,
        impulse: f32,
        area: Option<crate::cars::DamageArea>,
    ) -> i32 {
        let Some(car) = self.parked_cars.get(index) else {
            return 0;
        };
        if car.flags & crate::cars::damage::car_flag::NO_COLLISION_DAMAGE != 0 {
            // `Car::ApplyImpactDamage_43D5D0`: a car with the flag takes no
            // damage from a crash.
            return 0;
        }
        // A crash too weak to move the car does not damage it either:
        // `CarPhysics::ApplyImpactForcesAndDamage_55FA60` only applies
        // force (and its flat damage) above `kFpPoint01_6FE37C`.  Without
        // this gate, two cars that stay in contact while one drives into
        // the other damage each other on every tick - the closing speed
        // of the creep contact is below the force threshold, so the cars
        // never separate, and the damage accumulates until they explode.
        let model = car.model;
        let mass = self
            .model_physics
            .physics_of(model as u8)
            .map(|handling| handling.mass)
            .unwrap_or(0.0);
        if mass > 0.0 && impulse / mass <= super::car_response::MIN_IMPULSE {
            return 0;
        }
        let anti_strength = self.anti_strength_of(model);
        // The place of the car that was hit.
        if let Some(area) = area {
            let info = self.car_info_of(model as u8);
            let popup_headlights = info
                .as_ref()
                .is_some_and(|info| info.has_popup_headlights());
            let top_roof_lights = info.as_ref().is_some_and(|info| info.has_top_roof_lights());
            if self.parked_cars[index].damage.try_damage_area(
                area,
                impulse,
                anti_strength,
                popup_headlights,
                top_roof_lights,
            ) {
                // The picture of the car shows the damage.
                self.rebuild_damage_sprite(index);
            }
        }
        let level = self.parked_cars[index].damage.level;
        let applied = self.parked_cars[index]
            .damage
            .apply_impact(impulse, anti_strength);
        let new_level = self.parked_cars[index].damage.level;
        for fire_level in (level + 1)..=new_level {
            if fire_level >= 3 {
                // The damage level 3 is the small flame, the level 4 the
                // big fire.
                self.spawn_car_fire(index, fire_level - 2, None);
            }
        }
        if self.parked_cars[index].damage.damage >= crate::cars::damage::MAX_DAMAGE {
            self.explode_car(index);
        } else {
            // A damaged car is slower (`Car::GetDamageFactorOnSpeed_439EE0`).
            self.update_car_speed_factor(index);
        }
        // `Car::TriggerCarAlarm_43A9F0` (reG2 `Source/Car.cpp:2343`): the
        // alarm of the car rings when the car collides with something
        // (`CarPhysics.cpp:2420`).
        self.trigger_car_alarm(index);
        applied
    }

    /// Crush a car (`Car::ProcessCarToCarImpact` crush_damage): a heavy
    /// car that lands on it (or rams it hard) damages every corner of it
    /// (`Car::DamageArea_43CF30` for the areas 3, 2, 0 and 1) and its
    /// velocity is zeroed in the dispatch of the crash
    /// (`renderer::car_sweep::dispatch`).
    ///
    /// The numeric damage of the landing is given through the crash
    /// damage like every other crash; this only marks the places and
    /// rebuilds the picture of the car.
    pub(super) fn crush_car(&mut self, victim: usize) {
        let Some(car) = self.parked_cars.get(victim) else {
            return;
        };
        let model = car.model;
        let info = self.car_info_of(model as u8);
        let popup_headlights = info
            .as_ref()
            .is_some_and(|info| info.has_popup_headlights());
        let top_roof_lights = info.as_ref().is_some_and(|info| info.has_top_roof_lights());
        let mut marked = false;
        for area_index in 0..4 {
            if let Some(area) = crate::cars::damage::DamageArea::from_index(area_index) {
                self.parked_cars[victim].damage.damage_area(
                    area,
                    popup_headlights,
                    top_roof_lights,
                );
                marked = true;
            }
        }
        if marked {
            self.rebuild_damage_sprite(victim);
            self.trigger_car_alarm(victim);
        }
    }

    /// The `CARI` entry of a car model.
    pub(super) fn car_info_of(&self, model: u8) -> Option<crate::sty::StyCarInfo> {
        self.sty_file
            .car_info()?
            .into_iter()
            .find(|info| info.model == model)
    }

    /// The picture of the damaged car.
    ///
    /// `DamageAreaFlags::ApplyDamageDeltas_48F820` (reG2
    /// `Source/sprite.cpp:355`): the picture of the car with the deltas of
    /// the damaged places drawn over it.  The deltas are the dents, the
    /// broken lights and the broken doors of the car.
    pub(super) fn rebuild_damage_sprite(&mut self, index: usize) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        if car.damage.areas == 0 || car.is_wreck {
            self.parked_cars[index].damage_sprite = None;
            self.parked_cars[index].damage_texture = None;
            return;
        }
        let Some(info) = self.car_info_of(car.model as u8) else {
            return;
        };
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return;
        };
        let sprite_index = info.sprite as usize + bases[0] as usize;
        // 255 is the own palette (`ParkedCarSprite::remap`).
        let palette = if car.remap == 255 {
            crate::sty::SpritePalette::Own
        } else {
            crate::sty::SpritePalette::CarRemap(car.remap)
        };
        let areas = car.damage.areas;
        let Some(sprite) =
            self.sty_file
                .apply_damage_deltas(&self.pal_data, sprite_index, areas, palette)
        else {
            return;
        };
        self.parked_cars[index].damage_sprite = Some(sprite);
        self.parked_cars[index].damage_texture = None;
    }

    /// `Car::HandleCarExplosion_43D840` (reG2 `Source/Car.cpp:3596`).
    ///
    /// The car explodes: the people inside die, the car burns down to a
    /// wreck and its damage becomes 32001 - the value of a car that is
    /// destroyed (`Car::IsMaxDamage`).
    ///
    /// The car stays in the world: the engine starts the countdown to the
    /// wreck (`Car::StartWreckCountdown_441380`, 50 ticks) and the car
    /// becomes the wreck model when the countdown is over
    /// (`Car::TurnToWreck_4436A0`).  The car does not drive any more and
    /// cannot be entered.
    pub(super) fn explode_car(&mut self, index: usize) {
        // The standard explosion of a destroyed car (the item, radius
        // 1.0) with no shooter to credit.
        self.explode_car_with_blast(index, super::combat::ITEM_BLAST_RADIUS, false);
    }

    /// Explode a car with a blast of the given radius
    /// (`Car::HandleCarExplosion_43D840`, `Car::TriggerExplosion_43D7B0`):
    /// the people inside die, the car burns down to a wreck and its damage
    /// becomes 32001 - the value of a car that is destroyed
    /// (`Car::IsMaxDamage`).  The explosion hurts everything around it
    /// (`Explosion::ApplyBlastDamage`): the destroyed car is the item
    /// explosion (radius 1.0), the car bomb the large one (radius 2.0).
    ///
    /// The car stays in the world: the engine starts the countdown to the
    /// wreck (`Car::StartWreckCountdown_441380`, 50 ticks) and the car
    /// becomes the wreck model when the countdown is over
    /// (`Car::TurnToWreck_4436A0`).  The car does not drive any more and
    /// cannot be entered.
    pub(super) fn explode_car_with_blast(&mut self, index: usize, radius: f32, by_player: bool) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        if car.damage.is_destroyed() {
            return;
        }
        let (x, y, z) = (car.x, car.y, car.z);
        // The damage of a destroyed car (`mDamage = 32001`).
        self.parked_cars[index].damage.damage = crate::cars::damage::DESTROYED_DAMAGE;
        // `Car::StartWreckCountdown_441380`: the car burns down to a wreck
        // after 50 ticks.
        self.parked_cars[index].damage.wreck_countdown = crate::cars::damage::WRECK_COUNTDOWN;
        // The car does not drive any more and nobody can get into it.
        self.parked_cars[index].traffic = None;
        self.parked_cars[index].driver = None;
        self.parked_cars[index].enterable = false;
        // A car bomb armed on the car goes off with it (the explosion
        // below); the bomb is spent either way.
        self.parked_cars[index].bomb_armed = false;
        if let Some(physics) = self.parked_cars[index].physics.as_mut() {
            physics.linvel = (0.0, 0.0);
            physics.ang_vel = 0.0;
        }
        // The player that is inside the car dies with it.  The
        // invulnerability power-up and the grace period after the respawn
        // are the two things that save the player from it: the scripting
        // guide says the invincible character is safe from the bullets,
        // the flames, the rockets and the explosions.
        let player_inside = self
            .player
            .as_ref()
            .is_some_and(|player| player.car_index() == Some(index));
        if player_inside {
            if let Some(player) = self.player.as_mut() {
                player.kill();
                // The player comes out of the car (`Car::KillContainedPeds`
                // kills the people inside the car).
                player.set_in_car(false, None);
            }
        }
        // The taxi customer riding in the car dies with it as well
        // (`Car::KillContainedPeds` kills the people inside the car; the
        // customer is the only real ped a traffic car carries).
        for ped in self.peds.iter_mut() {
            if ped.taxi_car == Some(index) {
                ped.taxi_car = None;
                if ped.health > 0 && ped.dead_timer == 0 {
                    ped.take_damage(
                        10000,
                        super::peds::PedDeath::Killed,
                        None,
                        &mut self.ped_rng,
                    );
                }
            }
        }
        self.spawn_explosion(x, y, z);
        // The blast of the explosion (`Explosion::ApplyBlastDamage`):
        // the peds and cars around the destroyed car take its explosion
        // damage on the following ticks, chain-exploding the cars in
        // their turn.
        self.spawn_blast(x, y, z, radius, by_player);

        // Process car destroyed bonus event (`PlayerScoreTracker::
        // AwardCarDestroyedScore`): the event carries the car's model,
        // remap and the gang that owns the model (the engine's
        // `FindGangByCarModel`).  The rebuild does not track how a car
        // died (its death cause is the any-cause wildcard) nor the
        // killer's car (no alternate model) - documented simplifications.
        let event = {
            let car = &self.parked_cars[index];
            let gang = self
                .gangs
                .all()
                .iter()
                .find(|gang| gang.car_model == car.model)
                .map(|gang| gang.name.clone());
            crate::script::BonusEvent {
                event_type: 1, // car_destroyed
                car_model: car.model as i32,
                occupation: crate::script::bonus_filters::OCCUPATION_NONE,
                gang,
                remap: car.remap as i16,
                death_cause: crate::script::bonus_filters::DEATH_CAUSE_ANY,
                alt_car_model: crate::script::bonus_filters::CAR_MODEL_NONE,
            }
        };
        if let Some(script_manager) = self.script_manager.as_mut() {
            script_manager.process_bonus_event(&event);
            // `MODEL_CHECK`: a car of the watched model blew up
            // (`Car.cpp:3635`).
            script_manager.note_car_model_destroyed(event.car_model);
        }
    }

    /// `Car::CountDownToWreck_441360` (reG2 `Source/Car.cpp:4767`).
    ///
    /// Every car that exploded counts down to its wreck.  When the
    /// countdown is over the car becomes the wreck model
    /// (`Car::TurnToWreck_4436A0`).
    pub(super) fn count_down_wrecks(&mut self) {
        for index in 0..self.parked_cars.len() {
            if self.parked_cars[index].damage.wreck_countdown == 0 {
                continue;
            }
            self.parked_cars[index].damage.wreck_countdown -= 1;
            if self.parked_cars[index].damage.wreck_countdown == 0 {
                self.turn_to_wreck(index);
            }
        }
    }

    /// `Car::TurnToWreck_4436A0` (reG2 `Source/Car.cpp:4780`).
    ///
    /// The car becomes the wreck of its model: the sprite of the car is
    /// the sprite of the wreck model, the collision shape follows the
    /// picture (`CopyCollisionShapeToVisual`) and the wreck burns
    /// (`Car::SpawnFire`).
    ///
    /// The wreck model is the wreck of the car plus the first wreck model
    /// (`car_model_enum::WRECK0`).
    pub(super) fn turn_to_wreck(&mut self, index: usize) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        if car.is_wreck {
            // The car is already a wreck.
            return;
        }
        let Some(infos) = self.sty_file.car_info() else {
            return;
        };
        let Some(info) = infos.iter().find(|info| info.model == car.model as u8) else {
            return;
        };
        let wreck_model = info.wreck as u16 + crate::cars::models::WRECK0;
        let Some(wreck_info) = infos.iter().find(|info| info.model as u16 == wreck_model) else {
            return;
        };
        // The wreck has its own palette (`palette_types_enum::sprites_2`).
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite_index = wreck_info.sprite as usize + bases[0] as usize;
        let sprite = self.sty_file.parse_sprite(
            &self.pal_data,
            sprite_index,
            crate::sty::SpritePalette::Own,
        );
        let Some(sprite) = sprite else {
            return;
        };
        let half_w = wreck_info.w as f32 / 128.0;
        let half_h = wreck_info.h as f32 / 128.0;
        let car = &mut self.parked_cars[index];
        car.sprite = sprite;
        car.texture = None;
        // The wreck has its own picture: the picture of the damaged car is
        // gone.
        car.damage_sprite = None;
        car.damage_texture = None;
        car.half_w = half_w;
        car.half_h = half_h;
        car.enterable = false;
        car.is_wreck = true;
        // `mDamagedAreas.m_var = 0`: the wreck has no damage any more.
        car.damage.areas = 0;
        // `Car::SpawnFire`: the wreck burns.
        self.spawn_car_fire(index, 3, None);
    }

    /// Put the destroyed cars back into the world.
    ///
    /// The player comes back from the hospital and the level's parked cars
    /// are there again - whole and undamaged (`Car::RepairDamage_43D400`).
    /// The traffic cars are not restored: the traffic brings new ones.
    pub(super) fn restore_destroyed_cars(&mut self) {
        for mut car in self.destroyed_cars.drain(..) {
            car.damage.repair();
            car.fire = None;
            self.parked_cars.push(car);
        }
        // The cars that exploded are wrecks now.  The parked cars of the
        // level script are whole again, the traffic cars are gone: the
        // traffic brings new ones.
        let mut gone = Vec::new();
        let mut repair = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            if !car.damage.is_destroyed() {
                continue;
            }
            if car.kind == CarKind::Parked {
                repair.push(index);
            } else {
                gone.push(index);
            }
        }
        for index in repair {
            self.repair_car(index);
        }
        for index in gone.into_iter().rev() {
            self.remove_car(index);
        }
    }

    /// `Car::RepairDamage_43D400` (reG2 `Source/Car.cpp:3545`).
    ///
    /// The car is whole again: the damage, the fire and the damaged places
    /// are gone and the car has its own picture again.
    pub(super) fn repair_car(&mut self, index: usize) {
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        let model = car.model;
        let remap = car.remap;
        // The picture of the car comes from the style file.  A level
        // without a style file has no pictures to restore, but the damage
        // is gone all the same.
        if let Some(infos) = self.sty_file.car_info() {
            let Some(info) = infos.iter().find(|info| info.model == model as u8) else {
                return;
            };
            let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
            let sprite_index = info.sprite as usize + bases[0] as usize;
            // 255 is the own palette (`ParkedCarSprite::remap`).
            let sprite_palette = if remap == 255 {
                crate::sty::SpritePalette::Own
            } else {
                crate::sty::SpritePalette::CarRemap(remap)
            };
            let Some(sprite) =
                self.sty_file
                    .parse_sprite(&self.pal_data, sprite_index, sprite_palette)
            else {
                return;
            };
            let half_w = info.w as f32 / 128.0;
            let half_h = info.h as f32 / 128.0;
            let car = &mut self.parked_cars[index];
            car.sprite = sprite;
            car.texture = None;
            // The car is whole again: the picture of the damaged car is
            // gone.
            car.damage_sprite = None;
            car.damage_texture = None;
            car.half_w = half_w;
            car.half_h = half_h;
        }
        let car = &mut self.parked_cars[index];
        car.enterable = true;
        car.is_wreck = false;
        car.damage.repair();
        car.fire = None;
    }

    /// Remove a car from the world.
    ///
    /// The indices of the cars shift when one of them is gone, so the
    /// player that sits in a car behind it has to move with it (the
    /// damage of a car does the same).  The index of the removed car is
    /// remembered, so the game can move the radio stations of the cars
    /// behind it as well.
    pub(super) fn remove_car(&mut self, index: usize) {
        if index >= self.parked_cars.len() {
            return;
        }
        self.parked_cars.remove(index);
        // The bus of the level keeps its place: the index of its car shifts
        // with the cars that were before it.  A bus that is gone (the
        // traffic gave it up because it looked for the road for too long,
        // or the level rebuilt the cars) releases the level
        // (`PublicTransport::BusesService`: the level gets a new bus a
        // hundred ticks later).
        if self.transport.car_index() == Some(index) {
            // The bus of the level is gone.
            self.transport.release_bus();
        } else if let Some(car) = self.transport.car_index_mut() {
            if *car > index {
                *car -= 1;
            }
        }
        // The trains lose the car as well, and their other carriages
        // shift with the cars of the world.
        self.transport.remove_car_from_trains(index);
        // The roadblocks keep the places of their cars the same way: a
        // car that is gone is marked, and the roadblock service drops it.
        for block in self.roadblocks.iter_mut().flatten() {
            for car_index in block.cars.iter_mut() {
                if *car_index == index {
                    *car_index = usize::MAX;
                } else if *car_index > index {
                    *car_index -= 1;
                }
            }
        }
        // The crew peds on foot remember the car they came from the same
        // way; a gone car leaves them without one to return to.
        for ped in self.peds.iter_mut() {
            if let Some(car_index) = ped.crew_car {
                if car_index == index {
                    ped.crew_car = None;
                } else if car_index > index {
                    ped.crew_car = Some(car_index - 1);
                }
            }
            // A car thief walks to the car it means to steal; a gone car
            // leaves it without a target.
            if let Some(car_index) = ped.steal_target {
                if car_index == index {
                    ped.steal_target = None;
                } else if car_index > index {
                    ped.steal_target = Some(car_index - 1);
                }
            }
            // A taxi customer walks to the taxi it hailed; a gone taxi
            // leaves it without a target (it never boarded, so it walks
            // on).  A customer riding in the taxi dies with it: the
            // engine kills the passenger of a despawning taxi
            // (`Ped::TaxiCustomer_AI`, reG2 `Source/Ped.cpp:3274`).
            if let Some(car_index) = ped.taxi_target {
                if car_index == index {
                    ped.taxi_target = None;
                } else if car_index > index {
                    ped.taxi_target = Some(car_index - 1);
                }
            }
            if let Some(car_index) = ped.taxi_car {
                if car_index == index {
                    ped.taxi_car = None;
                    if ped.health > 0 && ped.dead_timer == 0 {
                        ped.take_damage(
                            10000,
                            super::peds::PedDeath::Killed,
                            None,
                            &mut self.ped_rng,
                        );
                    }
                } else if car_index > index {
                    ped.taxi_car = Some(car_index - 1);
                }
            }
        }
        // The ambulance tasks remember their car the same way; a gone car
        // leaves the task without one and the service fails it (its
        // patients go back to the queue, `renderer/ambulance.rs`).
        for task in self.ambulance.tasks.iter_mut() {
            if let Some(car_index) = task.car {
                if car_index == index {
                    task.car = None;
                } else if car_index > index {
                    task.car = Some(car_index - 1);
                }
            }
        }
        // So does the police car of an arrest (`call_police_car_54`): a
        // gone car ends the sequence - a player riding it is put out
        // where the car was (`service_police_pickup`).
        if let Some(car_index) = self.police_pickup_car {
            if car_index == index {
                self.police_pickup_car = None;
                self.police_pickup_ride = 0;
            } else if car_index > index {
                self.police_pickup_car = Some(car_index - 1);
            }
        }
        // The traffic AI remembers the car it crashed into by its index
        // (`TrafficState::collided_with_car`); a gone car leaves it
        // without one, the others shift with the cars of the world.
        for car in self.parked_cars.iter_mut() {
            if let Some(traffic) = car.traffic.as_mut() {
                if let Some(other) = traffic.collided_with_car {
                    if other == index {
                        traffic.collided_with_car = None;
                    } else if other > index {
                        traffic.collided_with_car = Some(other - 1);
                    }
                }
            }
        }
        if let Some(player) = self.player.as_mut() {
            if let Some(car_index) = player.car_index() {
                if car_index == index {
                    // The player sat in the car that is gone.
                    player.set_in_car(false, None);
                } else if car_index > index {
                    player.set_in_car(true, Some(car_index - 1));
                }
            }
            // The ped walking to a car door, or climbing in or out, has
            // to follow the same shift: otherwise the walk to the door of
            // a car that was taken off the road ends at the car that
            // shifted into its place - a traffic car - and the ped climbs
            // into it while its AI drives on (`remove_car`).
            if let Some(transition) = player.car_transition.as_mut() {
                if !transition.shift_target_car(index) {
                    player.car_transition = None;
                }
            }
        }
        self.removed_car_indices.push(index);
    }

    /// The indices of the cars that were removed since the last call.
    ///
    /// The radio station of a car is remembered by its index, so the game
    /// has to move the stations of the cars behind a removed car.
    pub fn take_removed_car_indices(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.removed_car_indices)
    }

    /// Traffic cars (cars with AI): (model, x, y, rotation, direction, speed, max_speed, lane_offset)
    pub fn traffic_cars_debug(&self) -> Vec<(u16, f32, f32, f32, u8, f32, f32, f32)> {
        self.parked_cars
            .iter()
            .filter_map(|car| {
                car.traffic.as_ref().map(|t| {
                    (
                        car.model,
                        car.x,
                        car.y,
                        car.rotation,
                        t.direction,
                        t.speed,
                        t.max_speed,
                        t.lane_offset,
                    )
                })
            })
            .collect()
    }

    /// The number of traffic cars on the map.
    ///
    /// The engine has two counters for the traffic
    /// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`);
    /// both of them count against the limit of 16 cars.
    pub(super) fn traffic_car_count(&self) -> usize {
        self.recycled_car_count() + self.proto_recycled_car_count()
    }

    /// The traffic cars that drive by themselves
    /// (`CarManager::mRecycledCars`).
    pub(super) fn recycled_car_count(&self) -> usize {
        self.parked_cars
            .iter()
            .filter(|c| c.kind == CarKind::Recycled)
            .count()
    }

    /// The traffic cars the player took away from their driver
    /// (`CarManager::mProtoRecycledCars`).
    pub(super) fn proto_recycled_car_count(&self) -> usize {
        self.parked_cars
            .iter()
            .filter(|c| c.kind == CarKind::ProtoRecycled)
            .count()
    }

    /// One logic tick of the traffic cars (`TrafficSpawner` + `CarAI`).
    ///
    /// The spawning and the movement are two separate steps: the cars
    /// always move, no matter whether a new car appears or the cap of the
    /// traffic is reached.  See `docs/cars-traffic-plan.md`, Phase 0.
    pub(super) fn tick_traffic(&mut self, map: &GmpMap) {
        // `CarManager::mSpawnBlock` counts down independently of whether a
        // car can be placed.
        self.spawn_block = self.spawn_block.saturating_sub(1);
        // `AmbulanceService::AmbulancesService_4FA790` (reG2
        // `Source/AmbulanceService.cpp`, serviced at `Game.cpp:596`): the
        // dead peds queue up as patients and the paramedic crews revive
        // them.  It runs before the police like in the engine, where the
        // emergency crew pool and the ambulance service are serviced
        // before `Police::Service`.
        self.service_ambulance(map);
        // `Police::Service_570270` (reG2 `Source/Police.cpp:819`): the
        // pursuit of the police runs before the traffic moves, so a crew
        // that spawns this tick drives this tick.
        self.service_police(map);
        // `PoliceRoadblock::Update_5757B0` (reG2
        // `Source/Police_38.cpp:1894`): the roadblocks stay while anyone
        // sees them and are taken away unseen.
        self.service_roadblocks();
        // The movement always runs first: a successful spawn or a full cap
        // never keeps the cars that are already there from moving.
        self.move_traffic(map);

        // The sounds of the damage and of the alarm of the other cars of the
        // world (`sound_obj::HandleCarDamageSound_4174B0` and
        // `sound_obj::HandleCarAlarmSound_417680`).
        self.car_damage_sounds = self.car_damage_sounds_of_tick();
        self.car_alarm_sounds = self.car_alarm_sounds_of_tick();

        // The sound of the cars that burn (`sound_obj::ProcessOtherObjects`):
        // the fire of a car lives as long as the car, so the sound of the
        // burning car goes on while the car burns.
        self.car_burning_sounds = self.car_burning_sounds_of_tick();

        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (cx, cy) = (player.x, player.y);

        // The engine's `TrafficSpawner::GenerateTraffic_583670` iterates all
        // the player cameras and calls `MakeTrafficForCurrCamera_5832C0` for
        // each one.  The rebuild has one camera and one player, so it tries
        // once.
        //
        // The counter of the engine's player grows every tick
        // (`Player::Service_5687F0`).
        self.traffic_counter = self.traffic_counter.saturating_add(1).min(100);

        // The zone of the player decides how much traffic there is and
        // which car models it uses.
        let zone = map.zone_info_at(cx as i32, cy as i32);
        if zone.car_density == 0 {
            return;
        }
        self.spawn_traffic(map, &zone);
    }
}
