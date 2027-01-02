//! The bus stops and the train stations of the level, and the bus that
//! serves the stops.
//!
//! The maps put a zone of the type `gmp_zone_type::Bus_Stop_7` on the
//! pavement of every bus stop, and `PublicTransport::
//! SetupTrainAndBusStops_576890` gives every one of them a *marker*: an
//! object of the model `objects::bus_stop_marker_129` on the road next to
//! the pavement, at the height of the pavement.  The marker is invisible -
//! the bus looks for it with a collision (`Car::Hit_4605F0` calls
//! `PublicTransport::OnBusStopMarkerHit_579A30`).
//!
//! The bus is one car per level (`PublicTransport::mBus`): it appears at a
//! bus stop that is on the screen, drives with the AI of the traffic and
//! stops at every marker it passes.  `PublicTransport::BusesService_5793A0`
//! runs its stop sequence:
//!
//! | the phase | the ticks | what happens |
//! |---|---|---|
//! | 12 | 10 | the bus halts |
//! | 5 | 10 | the doors open |
//! | 13 | up to 100 | the passengers get in |
//! | 9 | 10 | the doors close |
//! | 14 | 10 | the bus drives on |
//!
//! The pedestrians that wait at a bus stop decide to take the bus
//! (`Ped::EnterPublicTransport_45EE70`): a roll in ten, at most five
//! customers at a time and no more than ten passengers in the bus
//! (`PublicTransport::is_bus_full_579B10`).  A customer stands at the stop
//! and gets into the bus when its doors are open.
//!
//! The train stations are the zones of the types 6, 11, 12 and 13 the maps
//! name `trak<N><M>...` (`PublicTransport::SetupTrainAndBusStops_5794B0`):
//! the platform, where the station stands, and the entry, exit and stop
//! tiles on the track around it.  This module parses them into
//! [`TrainStation`]s, grouped into the ring of every track, with the wagons
//! the level script gives them; the trains that run between them are built
//! on top of this in the notes §37.46.

use super::peds::PedKind;
use super::traffic::arrows::{ROAD_LEFT, ROAD_RIGHT};
use super::traffic::spawn::{
    rect_blocked_by_map, rect_overlaps_cars, rect_overlaps_peds, rect_overlaps_zone,
    rect_visible_to_view, SpawnRect, SPAWN_BLOCKED_ZONE_TYPE,
};
use super::*;
use crate::cars::models::BUS;
use crate::map::{
    TRAIN_STATION_ENTRY_ZONE_TYPE, TRAIN_STATION_EXIT_ZONE_TYPE, TRAIN_STATION_PLATFORM_ZONE_TYPE,
    TRAIN_STATION_STOP_ZONE_TYPE,
};

/// The phases of the stop of the bus (`PublicTransport::mBus::mStopPhase`).
pub(in crate::renderer) mod phase {
    /// The bus drives: no stop is running.
    pub const DRIVING: u8 = 0;
    /// The bus halts (`mBus.mStopPhase = 12`).
    pub const HALT: u8 = 12;
    /// The doors open (`mBus.mStopPhase = 5`).
    pub const DOORS_OPEN: u8 = 5;
    /// The passengers get in (`mBus.mStopPhase = 13`).
    pub const BOARDING: u8 = 13;
    /// The doors close (`mBus.mStopPhase = 9`).
    pub const DOORS_CLOSE: u8 = 9;
    /// The bus drives on (`mBus.mStopPhase = 14`).
    pub const RESUME: u8 = 14;
}

/// How long the bus halts (`mBus.mWaitTimer = 10`).
const HALT_TICKS: u32 = 10;

/// How long the doors take to open and to close (10 ticks each).
const DOORS_TICKS: u32 = 10;

/// How long the passengers have to get in (`mBus.mWaitTimer = 100`).
const BOARD_TICKS: u32 = 100;

/// The number of passengers the bus takes (`is_bus_full`).
const BUS_CAPACITY: u32 = 10;

/// The number of customers that may wait at the stops
/// (`gNumberBusCustomers < 5`).
const MAX_CUSTOMERS: usize = 5;

/// The roll in a hundred from which a ped takes the bus
/// (`gRng.get_int(100) > 90`).
const CUSTOMER_ROLL: u32 = 90;

/// How close the bus has to come to a marker to stop at it.
const STOP_DISTANCE: f32 = 1.5;

/// How close a customer has to stand to the bus to get in.
const BOARD_DISTANCE: f32 = 2.0;

/// How long the bus may stay away before it is gone
/// (`mBus.mCarriages[0]->GetLastSeenTimer() > 200`).
const BUS_GONE_TICKS: u32 = 200;

/// How long it takes for a new bus to appear (`sBusSpawnDelay`).
const BUS_SPAWN_DELAY: u32 = 100;

/// The bus stop of the level: the marker on the road.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BusStop {
    /// The place of the marker in tiles (the middle of the road tile).
    pub x: f32,
    pub y: f32,
    /// The height of the marker.
    pub z: f32,
    /// The direction of the road at the marker (1..4).
    pub direction: u8,
    /// The rectangle of the zone of the pavement (`gmp_map_zone`).
    ///
    /// A pedestrian that stands **in** the zone decides to take the bus
    /// (`Ped::EnterPublicTransport_45EE70` walks the zones at the position
    /// of the ped).
    pub zone_x: u8,
    pub zone_y: u8,
    pub zone_w: u8,
    pub zone_h: u8,
}

impl BusStop {
    /// Whether the tile stands in the zone of the pavement.
    fn zone_contains(&self, x: i32, y: i32) -> bool {
        x >= self.zone_x as i32
            && y >= self.zone_y as i32
            && x < self.zone_x as i32 + self.zone_w as i32
            && y < self.zone_y as i32 + self.zone_h as i32
    }

    /// The place on the pavement where the customers wait.
    ///
    /// `Ped::EnterPublicTransport_45EE70` gives the ped the objective
    /// `enter_bus_30` on the pavement of the zone; the engine's customer
    /// waits there and walks to the door of the bus when it arrives.  The
    /// marker is on the road, so a customer that waited there would stand in
    /// the way of the bus and of the traffic.
    pub(super) fn waiting_place(&self) -> (f32, f32) {
        (
            self.zone_x as f32 + self.zone_w as f32 / 2.0,
            self.zone_y as f32 + self.zone_h as f32 / 2.0,
        )
    }
}

/// The bus of the level (`PublicTransport::mBus`).
#[derive(Debug, Default)]
pub(in crate::renderer) struct Bus {
    /// The index of the car of the bus in the cars of the world.
    car: Option<usize>,
    /// The phase of the stop sequence.
    phase: u8,
    /// The ticks that are left of the phase.
    timer: u32,
    /// The number of passengers in the bus.
    passengers: u32,
    /// The stop the bus stands at.
    at: Option<usize>,
    /// The ticks nobody has seen the bus.
    unseen: u32,
}

/// A train station of the level (`TrainStation`, reG2
/// `Source/PublicTransport.hpp:49`).
///
/// The maps mark a station with four zones that share the first six
/// characters of their name (`trak<N><M>`, the track and the station on
/// it): the platform (type 6, the name of the station, `mpZone`), and the
/// entry (11), exit (12) and stop (13) tiles on the track
/// (`mEntryPoint`, `mExitPoint`, `mStopPoint`).  The stop tile is where the
/// cab holds at the platform; the entry and exit tiles are the triggers of
/// the approach and the departure.
#[derive(Debug, Clone, PartialEq)]
pub struct TrainStation {
    /// The name of the platform zone (`mpZone->mName`), e.g.
    /// `trak01platform` in `wil` or `trak01` in `ste`.
    pub name: String,
    /// The track of the station (`mTrackIdx`, 0..4): the digit after `trak`.
    pub track: u8,
    /// The place of the station on its track (0..4): the second digit of the
    /// name.  The stations of a track stand in this order, in a ring.
    pub slot: u8,
    /// The platform zone (`mpZone`, type 6).
    pub platform: crate::map::GmpZone,
    /// The entry zone (`mEntryPoint`, type 11): the tile before the platform
    /// where the train slows down.  `None` in a map that does not give the
    /// station one; the engine refuses to spawn its train then.
    pub entry: Option<crate::map::GmpZone>,
    /// The exit zone (`mExitPoint`, type 12): the tile after the platform
    /// the train has passed when it leaves.
    pub exit: Option<crate::map::GmpZone>,
    /// The stop zone (`mStopPoint`, type 13): the tile where the cab stops.
    pub stop: Option<crate::map::GmpZone>,
    /// The wagons of the train that serves the station
    /// (`mTrainWagons`): 1 a passenger coach, 2 a freight wagon, 3 a
    /// boxcar, 0 an empty slot.  The level script sets them
    /// (`SCRCMD_SET_STATION`); a station the script never names has none.
    pub wagons: [u8; crate::scr::TRAIN_WAGON_SLOTS],
    /// How many wagons the train has (`mWagonsNumber`).
    pub wagon_count: u8,
    /// The next station on the track (`mNextStation`): the index of this
    /// station in the stations of the level.  The stations of a track form
    /// a ring in slot order, the last one back to the first.
    pub next: usize,
    /// The state of the platform (`mPlatformState`): 1 idle (a train
    /// drives toward the station or has left it), 4 the train has
    /// arrived, 2 the doors are open and the passengers get in and out,
    /// 3 the doors are closing.  The waiting peds start boarding at 2.
    pub platform_state: u8,
}

impl TrainStation {
    /// Whether the station has its entry, exit and stop zones.  The engine
    /// raises a fatal error for a station that spawns a train without one
    /// (`IllegalTrainStationNoEntryZone` and its brothers).
    #[allow(dead_code)]
    pub(super) fn is_complete(&self) -> bool {
        self.entry.is_some() && self.exit.is_some() && self.stop.is_some()
    }

    /// The place of the stop tile in tiles (its middle).
    #[allow(dead_code)]
    pub(super) fn stop_position(&self) -> Option<(f32, f32)> {
        self.stop
            .as_ref()
            .map(|zone| (zone.x as f32 + 0.5, zone.y as f32 + 0.5))
    }
}

/// The track and the slot of a station from the name of its platform zone:
/// `trak` followed by the track digit and the station digit.
///
/// `SetupTrainAndBusStops` compares the first five characters with `trak<N>`
/// for every track `N` in 0..4 and puts the station in the slot of the sixth
/// character (`'0'`..`'4'`); a name without that shape is no station.
fn station_track_slot(name: &str) -> Option<(u8, u8)> {
    let bytes = name.as_bytes();
    if bytes.len() < 6 || &bytes[..4] != b"trak" {
        return None;
    }
    let digit = |byte: u8| byte.is_ascii_digit().then(|| byte - b'0');
    let track = digit(bytes[4])?;
    let slot = digit(bytes[5])?;
    (track <= 4 && slot <= 4).then_some((track, slot))
}

/// The speeds of the gears of a train, in tiles a tick
/// (`PublicTransport::GetTrainSpeed_579B90`): the `Fix16` values of the
/// engine are 16.16 fixed point, so state 0 (full speed back) is
/// `0x1333`, states 1 and 3 (slow back, departing) `0x0666`, state 4
/// (approaching) `0x0CCC` and state 5 (cruise) `0x1999`.  State 2 stands
/// still.
const TRAIN_SPEED_STATE_0: f32 = 0x1333 as f32 / 65536.0;
const TRAIN_SPEED_STATE_1_AND_3: f32 = 0x0666 as f32 / 65536.0;
const TRAIN_SPEED_STATE_4: f32 = 0x0CCC as f32 / 65536.0;
const TRAIN_SPEED_STATE_5: f32 = 0x1999 as f32 / 65536.0;

/// How fast the speed of a train grows a tick
/// (`CarAI::UpdateSpeedTowardTarget` with the `mAcceleration` of the AI
/// of the cab, the default acceleration `Fix16(163)`).
const TRAIN_ACCELERATION: f32 = 163.0 / 65536.0;

/// How fast the speed of a train falls a tick (`speed - 4 * kFpPoint02`,
/// `kFpPoint02` being `Fix16(327)`).
const TRAIN_DECELERATION: f32 = 4.0 * (327.0 / 65536.0);

/// How far behind the car ahead of it a carriage of a train stands, in
/// tiles (`Car::UpdateTrainCarriagesOnTrack_4413B0` advances every
/// carriage two blocks back along the railway from the one ahead of it).
const CARRIAGE_FOLLOW_DISTANCE: f32 = 2.0;

/// The spacing of the wagons behind the cab when a train spawns, in tiles
/// (`kWagonSpacingX` and `kWagonSpacingY` of `SpawnTrainsFromStations`).
const WAGON_SPACING_X: f32 = 4.0;
const WAGON_SPACING_Y: f32 = 2.0;

/// The place beside a coach where its passengers get in and out: half a
/// car width to the side the ped stands on, level with where he is
/// along the coach.  The customers of the train walk there while the
/// train takes its passengers in (`enter_train_37`).
pub(super) fn door_point_beside_coach(
    car: &super::traffic::ParkedCarSprite,
    x: f32,
    y: f32,
) -> (f32, f32) {
    let (sin, cos) = car.rotation.to_radians().sin_cos();
    let perp = (cos, -sin);
    let side = if (x - car.x) * perp.0 + (y - car.y) * perp.1 >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let offset = car.half_w + 0.25;
    (
        car.x + perp.0 * side * offset,
        car.y + perp.1 * side * offset,
    )
}

/// The opposite of a `road_direction`.
fn opposite_direction(direction: u8) -> u8 {
    match direction {
        crate::map::ROAD_DIRECTION_UP => crate::map::ROAD_DIRECTION_DOWN,
        crate::map::ROAD_DIRECTION_DOWN => crate::map::ROAD_DIRECTION_UP,
        crate::map::ROAD_DIRECTION_RIGHT => crate::map::ROAD_DIRECTION_LEFT,
        _ => crate::map::ROAD_DIRECTION_RIGHT,
    }
}

/// The model of a wagon by its type code (`TrainStation::GetWagonType`):
/// 1 a passenger coach, 2 a freight wagon, 3 a boxcar.
fn wagon_model(code: u8) -> Option<u16> {
    match code {
        1 => Some(crate::cars::models::TRAIN),
        2 => Some(crate::cars::models::TRAINFB),
        3 => Some(crate::cars::models::BOXCAR),
        _ => None,
    }
}

/// The target speed of a gear of a train, and whether the gear drives
/// backwards (`PublicTransport::GetTrainSpeed_579B90` returns the speed
/// and whether the train is not reversing: states 0 and 1 reverse).
fn train_target_speed(state: u8) -> (f32, bool) {
    match state {
        0 => (TRAIN_SPEED_STATE_0, true),
        1 => (TRAIN_SPEED_STATE_1_AND_3, true),
        3 => (TRAIN_SPEED_STATE_1_AND_3, false),
        4 => (TRAIN_SPEED_STATE_4, false),
        5 => (TRAIN_SPEED_STATE_5, false),
        _ => (0.0, false),
    }
}

/// The phases of the stop of a train at a station (`Train::mStopPhase`).
pub(in crate::renderer) mod train_phase {
    /// Driving toward the station (cruise, speeding up again after a
    /// departure).
    pub const APPROACH: u8 = 0;
    /// The station is held by another train: the train stands and waits
    /// for it to leave.
    pub const YIELD: u8 = 1;
    /// Creeping from the entry tile to the stop tile.
    pub const CREEP: u8 = 2;
    /// The cab is on the stop tile: the train stops and the doors open.
    pub const ARRIVED: u8 = 4;
    /// The doors open (10 ticks).
    pub const DOORS_OPEN: u8 = 5;
    /// The train stands arrived (10 ticks, the platform state 4).
    pub const ARRIVED_WAIT: u8 = 6;
    /// The passengers get in and out (50 ticks, the platform state 2).
    pub const PASSENGERS: u8 = 7;
    /// Standing with the doors open (50 ticks, the platform state 2); the
    /// announcer names the next station at the end of it.
    pub const CLOSING_WAIT: u8 = 8;
    /// The doors close (10 ticks, the platform state 3).
    pub const DOORS_CLOSE: u8 = 9;
    /// Departing: slowly to the exit tile, there the train commits to the
    /// next station of its ring.
    pub const DEPARTING: u8 = 10;
}

/// The sounds of the trains (`sound_obj::ProcessTrainCab_413B90`): the
/// engine loop and the rolling friction of the cab, and the one-shot
/// horn and station announcer.  The numbers are the sounds of the bank
/// the engine plays them with (`Type_16_InitTrainEngineSound_414320`
/// sets the sound 10 for the engine, `Type_17_..._414690` the sound 11
/// for the rolling friction, the horn of the cab the sound 20 and the
/// announcer the sounds 139 and 140).
pub const TRAIN_ENGINE_ENTRY: u8 = 10;
pub const TRAIN_ROLLING_ENTRY: u8 = 11;
pub const TRAIN_HORN_ENTRY: u8 = 20;
pub const TRAIN_ARRIVING_ENTRY: u8 = 139;
pub const TRAIN_DEPARTING_ENTRY: u8 = 140;

/// A loop sound of a train: the train, the sound of the bank and the
/// loudness the player hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainSound {
    /// The train in the trains of the level.
    pub train: usize,
    /// The sound of the bank.
    pub entry: u8,
    /// The loudness.
    pub volume: u8,
}

/// A one-shot sound of a train: the horn of a cab and the voice of the
/// station announcer, already faded by their distance to the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainOneShot {
    /// The sound of the bank.
    pub entry: u8,
    /// The loudness.
    pub volume: u8,
}

/// A train of the level (`Train`, reG2 `Source/PublicTransport.hpp:10`):
/// the cab and its carriages, the gear it drives in and the station it
/// serves.
///
/// The train is a row of cars of the world: `carriages[0]` is the cab
/// (`TRAINCAB`), the carriages behind it the wagons the station was given
/// (`TRAIN`, `TRAINFB`, `BOXCAR`).  Only the cab is driven, along the
/// railway; every carriage is put two tiles behind the car ahead of it
/// along the track every tick, like the engine does.  The gear
/// (`mState`, 0..5) gives the speed: 2 stands still, 3 departs slowly, 4
/// approaches, 5 cruises; 0 and 1 drive backwards, and passing through
/// state 2 backwards turns the train around (`Train::ReassignTrainHead`),
/// which the rebuild does when a player drives a train (a later phase).
#[derive(Debug, Clone, PartialEq)]
pub struct Train {
    /// The cars of the train in the cars of the world: the cab first, then
    /// the wagons in the order the station was given them.
    pub carriages: Vec<usize>,
    /// The gear of the train (`mState`).
    pub state: u8,
    /// The speed of the train in tiles a tick (`CarAI::mSpeed` of the cab).
    pub speed: f32,
    /// The station the train serves (`mStation`): the index of its station
    /// in the train stations of the level.
    pub station: usize,
    /// The phase of the stop at the station (`mStopPhase`): see
    /// [`train_phase`].  A spawned train stands in phase 4 (arrived) at
    /// its station, like in the engine.
    pub stop_phase: u8,
    /// The ticks that are left of the phase (`mWaitTimer`).
    pub wait_timer: u16,
    /// The ticks until the next passenger gets out at a stop
    /// (`mPassengerTimer` of `Train::UpdatePassengerAI_578390`): a
    /// passenger leaves every seven ticks while the train stands at the
    /// platform.
    pub passenger_timer: i32,
    /// The ticks until the cab honks again (`Car::mHornCooldown`): the
    /// horn sounds for 45 ticks when the player stands on the track
    /// ahead of the train (`Car::TrainUpdate_442D70`).
    pub horn_cooldown: u16,
}

/// Turn the train around (`Train::ReassignTrainHead_578030`): the tail
/// carriage becomes the cab and the cab the tail carriage, so the train
/// drives the other way.  The driver ped and the physics the engine
/// rebinds to the new head are part of a player driving a train (a later
/// phase); the order of the carriages is what the follower needs.
pub(super) fn reassign_train_head(train: &mut Train) {
    let last = train.carriages.len().saturating_sub(1);
    if last > 0 {
        train.carriages.swap(0, last);
    }
}

/// One gear up (`Train::IncrementState_578180`): passing through state 2
/// from below turns the train around.
pub(super) fn train_increment_state(train: &mut Train) {
    match train.state {
        0 => train.state = 1,
        1 => {
            reassign_train_head(train);
            train.state = 2;
        }
        2 => train.state = 3,
        3 => train.state = 4,
        4 => train.state = 5,
        _ => {}
    }
}

/// One gear down (`Train::DecrementState_5781F0`): passing through state
/// 2 from above turns the train around.
pub(super) fn train_decrement_state(train: &mut Train) {
    match train.state {
        1 => train.state = 0,
        2 => {
            reassign_train_head(train);
            train.state = 1;
        }
        3 => train.state = 2,
        4 => train.state = 3,
        5 => train.state = 4,
        _ => {}
    }
}

/// Stop the train (`Train::Stop_578300`): gear 2, turning it around
/// first when it was driving backwards (gears 0 and 1).
pub(super) fn train_stop(train: &mut Train) {
    if train.state < 2 {
        reassign_train_head(train);
    }
    train.state = 2;
}

/// The bus stops of the level and the bus that serves them.
#[derive(Debug, Default)]
pub(in crate::renderer) struct Transport {
    /// The bus stops of the level.
    stops: Vec<BusStop>,
    /// The train stations of the level, in track and slot order.
    train_stations: Vec<TrainStation>,
    /// The trains of the level (`mTrainArray`).
    trains: Vec<Train>,
    /// The bus of the level.
    bus: Bus,
    /// The ticks until a new bus may appear.
    spawn_delay: u32,
    /// Whether the bus passengers stay aboard (`PublicTransport::
    /// mStopGettingOffBus`, `NO_CHARS_OFF_BUS`).  The rebuild's buses do
    /// not model passengers alighting (they only board), so the flag is
    /// stored faithfully but has no observable effect yet.
    stop_getting_off_bus: bool,
}

impl Transport {
    /// `NO_CHARS_OFF_BUS`: stop (or allow) the bus passengers getting off
    /// (`PublicTransport::mStopGettingOffBus`).
    pub(in crate::renderer) fn set_stop_getting_off_bus(&mut self, on: bool) {
        self.stop_getting_off_bus = on;
    }

    /// Whether the bus passengers stay aboard (`mStopGettingOffBus`).
    pub(in crate::renderer) fn stop_getting_off_bus(&self) -> bool {
        self.stop_getting_off_bus
    }

    /// The bus stops of the level.
    pub(in crate::renderer) fn stops(&self) -> &[BusStop] {
        &self.stops
    }

    /// The train stations of the level, in track and slot order.
    #[allow(dead_code)]
    pub(in crate::renderer) fn train_stations(&self) -> &[TrainStation] {
        &self.train_stations
    }

    /// The trains of the level.
    #[allow(dead_code)]
    pub(in crate::renderer) fn trains(&self) -> &[Train] {
        &self.trains
    }

    /// Whether the car is a carriage (or the cab) of a train
    /// (`PublicTransport::GetTrainFromCar_57B5C0`).
    pub(super) fn is_train_car(&self, index: usize) -> bool {
        self.trains
            .iter()
            .any(|train| train.carriages.contains(&index))
    }

    /// The speed of the train the car belongs to, in tiles a tick; the
    /// speed every carriage of a train has (`Car::GetCarLinearSpeed` of a
    /// train car reports the speed of the cab).
    pub(super) fn train_car_speed(&self, index: usize) -> f32 {
        self.trains
            .iter()
            .find(|train| train.carriages.contains(&index))
            .map(|train| train.speed)
            .unwrap_or(0.0)
    }

    /// Whether the doors of the train the car belongs to are open: from
    /// the moment it stands at its stop tile (phase 4) until the doors
    /// start to close (phase 9).  A train is boarded only while its doors
    /// are open - once the doors are closed and the train starts to
    /// depart the enter key does nothing for it
    /// (`Ped::FindUsableCarDoor_467090`: the door of a car whose door is
    /// closed cannot be used).
    pub(super) fn train_doors_open(&self, index: usize) -> bool {
        self.trains
            .iter()
            .find(|train| train.carriages.contains(&index))
            .is_some_and(|train| {
                matches!(
                    train.stop_phase,
                    train_phase::ARRIVED
                        | train_phase::DOORS_OPEN
                        | train_phase::ARRIVED_WAIT
                        | train_phase::PASSENGERS
                        | train_phase::CLOSING_WAIT
                )
            })
    }

    /// The middle of the platform of the station the train serving the
    /// car stands at: the place a ped steps out onto when it leaves the
    /// train at a stop, rather than onto the tracks on the other side.
    pub(in crate::renderer) fn train_platform_target(&self, index: usize) -> Option<(f32, f32)> {
        let train = self
            .trains
            .iter()
            .find(|train| train.carriages.contains(&index))?;
        let station = self.train_stations.get(train.station)?;
        let platform = &station.platform;
        Some((
            platform.x as f32 + platform.w as f32 / 2.0,
            platform.y as f32 + platform.h as f32 / 2.0,
        ))
    }

    /// A car of the world is gone: the trains lose it.  A train whose cab
    /// is gone is given up (its carriages stand where they are); the
    /// carriages behind a removed car shift with the cars of the world.
    pub(super) fn remove_car_from_trains(&mut self, index: usize) {
        self.trains
            .retain(|train| train.carriages.first() != Some(&index));
        for train in &mut self.trains {
            train.carriages.retain(|car| *car != index);
            for car in &mut train.carriages {
                if *car > index {
                    *car -= 1;
                }
            }
        }
    }

    /// The phase of the stop of the bus.
    pub(in crate::renderer) fn phase(&self) -> u8 {
        self.bus.phase
    }

    /// The index of the car of the bus, so that the game can keep it up to
    /// date when the cars of the world shift.
    pub(super) fn car_index_mut(&mut self) -> Option<&mut usize> {
        self.bus.car.as_mut()
    }

    /// The bus of the level is gone: a new one comes a hundred ticks later
    /// (`PublicTransport::BusesService_5793A0`, `sBusSpawnDelay = 100`).
    pub(super) fn release_bus(&mut self) {
        self.bus = Bus::default();
        self.spawn_delay = BUS_SPAWN_DELAY;
    }

    /// The index of the car of the bus, when there is one.
    pub(in crate::renderer) fn car_index(&self) -> Option<usize> {
        self.bus.car
    }

    /// The number of passengers in the bus.
    #[allow(dead_code)]
    pub(in crate::renderer) fn passengers(&self) -> u32 {
        self.bus.passengers
    }
}

impl MapRenderer {
    /// The bus stops of the level: the zones of the type
    /// [`crate::map::BUS_STOP_ZONE_TYPE`] with the markers on the road.
    ///
    /// `PublicTransport::SetupTrainAndBusStops_576890` looks for a road at
    /// the four sides of the zone and puts the marker on it: the north first,
    /// then the east, the south and the west.  The west moves only half a
    /// tile west, the other three a whole tile.
    pub fn set_bus_stops(&mut self, zones: &[crate::map::GmpZone], map: &GmpMap) {
        self.transport.stops = zones
            .iter()
            .filter(|zone| zone.zone_type == crate::map::BUS_STOP_ZONE_TYPE)
            .filter_map(|zone| Self::bus_stop_of(zone, map))
            .collect();
    }

    /// The train stations of the level: the platform zones with their entry,
    /// exit and stop zones and the wagons the script gives them.
    ///
    /// `PublicTransport::SetupTrainAndBusStops_5794B0` makes a station of
    /// every zone of the type [`TRAIN_STATION_PLATFORM_ZONE_TYPE`] whose name
    /// begins `trak<N>` (`N` the track, 0..4), with the station in the slot
    /// of the next digit (`M`, 0..4), and `InitTrainStations_579440` then
    /// looks the entry (11), exit (12) and stop (13) zones up by the first
    /// six characters of the name (`FindStationZoneByName_577EE0`).  The
    /// stations of a track are linked in a ring in slot order
    /// (`InitStationsLinkedList_5793E0`); a train drives the ring and stops
    /// at every station of it.
    ///
    /// `configs` are the wagon setups of the level script
    /// (`SCRCMD_SET_STATION`): the command names its platform zone by the
    /// index of its string (`strings` is the table of the script), and the
    /// station gets its wagons.  A station the script never names keeps an
    /// empty train (`mWagonsNumber` 0) and spawns none, like in the engine.
    pub fn set_train_stations(
        &mut self,
        zones: &[crate::map::GmpZone],
        configs: &[crate::scr::ScrTrainStation],
        strings: &[(i16, String)],
    ) {
        // The stations of the platforms, in track and slot order.
        let mut stations: Vec<TrainStation> = zones
            .iter()
            .filter(|zone| zone.zone_type == TRAIN_STATION_PLATFORM_ZONE_TYPE)
            .filter_map(|zone| {
                let (track, slot) = station_track_slot(&zone.name)?;
                Some(TrainStation {
                    name: zone.name.clone(),
                    track,
                    slot,
                    platform: zone.clone(),
                    entry: None,
                    exit: None,
                    stop: None,
                    wagons: [0; crate::scr::TRAIN_WAGON_SLOTS],
                    wagon_count: 0,
                    next: 0,
                    platform_state: 1,
                })
            })
            .collect();
        stations.sort_by_key(|station| (station.track, station.slot));
        // The entry, exit and stop zones of every station: the first zone of
        // the type whose name begins with the six characters of the platform
        // (`FindStationZoneByName` walks the zones and takes the first match).
        let find_zone = |prefix: &str, zone_type: u8| {
            zones
                .iter()
                .find(|zone| {
                    zone.zone_type == zone_type
                        && zone.name.get(..6).is_some_and(|head| head == prefix)
                })
                .cloned()
        };
        for station in &mut stations {
            let prefix = station.name.get(..6).unwrap_or(&station.name).to_string();
            station.entry = find_zone(&prefix, TRAIN_STATION_ENTRY_ZONE_TYPE);
            station.exit = find_zone(&prefix, TRAIN_STATION_EXIT_ZONE_TYPE);
            station.stop = find_zone(&prefix, TRAIN_STATION_STOP_ZONE_TYPE);
        }
        // The wagons of the script: the command names its platform zone by
        // the index of its string.
        for config in configs {
            let Some(name) = strings
                .iter()
                .find(|(index, _)| *index == config.platform)
                .map(|(_, name)| name)
            else {
                continue;
            };
            if let Some(station) = stations.iter_mut().find(|s| &s.name == name) {
                station.wagons = config.wagons;
                station.wagon_count = config.wagon_count;
            }
        }
        // The ring of every track: the next station in slot order, the last
        // one back to the first.
        for index in 0..stations.len() {
            let track = stations[index].track;
            stations[index].next = stations
                .iter()
                .enumerate()
                .skip(index + 1)
                .find(|(_, station)| station.track == track)
                .map(|(next, _)| next)
                .unwrap_or_else(|| {
                    stations
                        .iter()
                        .position(|station| station.track == track)
                        .unwrap_or(index)
                });
        }
        self.transport.train_stations = stations;
    }

    /// Spawn the trains of the stations at their stop tiles
    /// (`PublicTransport::SpawnTrainsFromStations_578860`).
    ///
    /// The engine looks at the first ten stations and spawns a train at
    /// every one that has wagons: the cab on the stop tile of the station
    /// and the wagons in a row behind it along the track, the way the
    /// green arrow of the stop tile points.  A station without its entry,
    /// exit or stop zone is a fatal error there; the rebuild leaves its
    /// train unspawned.  Only the cab gets an AI in the engine (halted,
    /// driven by the track follower); the rebuild drives the cab the
    /// same way in [`Self::service_trains`] and puts every carriage
    /// behind it along the track.
    ///
    /// A freshly spawned train stands at its station in stop phase 4
    /// (arrived, gear 2), like in the engine; the stop sequence of
    /// [`Self::service_trains`] opens its doors and sends it on.
    pub fn spawn_trains(&mut self, map: &GmpMap) {
        if !self.transport.trains.is_empty() {
            return;
        }
        for station_index in 0..self.transport.train_stations.len().min(10) {
            let station = &self.transport.train_stations[station_index];
            if station.wagon_count == 0 || !station.is_complete() {
                continue;
            }
            let Some(stop) = station.stop.as_ref() else {
                continue;
            };
            let Some((_, block)) = map.find_railway_at(stop.x as i32, stop.y as i32) else {
                continue;
            };
            // The layout behind the stop tile, by the green arrow of its
            // block, in the order the engine checks them: left, down,
            // right, up.  `step` is where every wagon stands from the one
            // ahead of it; the cab stands on the stop tile.
            let (step, wagon_angle, cab_angle, cab_pos) = if block.arrows & 0x01 != 0 {
                // Green left: the wagons to the east, facing west.
                (
                    (WAGON_SPACING_X, 0.0),
                    270.0,
                    270.0,
                    (stop.x as f32, stop.y as f32 + 0.5),
                )
            } else if block.arrows & 0x08 != 0 {
                // Green down: the wagons to the north, facing south.
                (
                    (0.0, -WAGON_SPACING_Y),
                    0.0,
                    0.0,
                    (stop.x as f32 + 0.5, stop.y as f32),
                )
            } else if block.arrows & 0x02 != 0 {
                // Green right: the wagons to the west (facing west in
                // the engine), the cab facing east.
                (
                    (-WAGON_SPACING_X, 0.0),
                    270.0,
                    90.0,
                    (stop.x as f32, stop.y as f32 + 0.5),
                )
            } else if block.arrows & 0x04 != 0 {
                // Green up: the wagons to the south, facing north.
                (
                    (0.0, WAGON_SPACING_Y),
                    180.0,
                    180.0,
                    (stop.x as f32 + 0.5, stop.y as f32),
                )
            } else {
                continue;
            };
            let wagons: Vec<u16> = station
                .wagons
                .iter()
                .take(station.wagon_count as usize)
                .filter_map(|code| wagon_model(*code))
                .collect();
            if wagons.len() != station.wagon_count as usize {
                continue;
            }
            let mut carriages = vec![self.spawn_train_car(
                map,
                crate::cars::models::TRAINCAB,
                cab_pos.0,
                cab_pos.1,
                cab_angle,
            )];
            for (index, model) in wagons.iter().enumerate() {
                let ahead = (index + 1) as f32;
                carriages.push(self.spawn_train_car(
                    map,
                    *model,
                    cab_pos.0 + step.0 * ahead,
                    cab_pos.1 + step.1 * ahead,
                    wagon_angle,
                ));
            }
            self.transport.trains.push(Train {
                carriages,
                state: 2,
                speed: 0.0,
                station: station_index,
                stop_phase: train_phase::ARRIVED,
                wait_timer: 0,
                passenger_timer: 0,
                horn_cooldown: 0,
            });
        }
    }

    /// One car of a train in the cars of the world: a parked car the
    /// traffic does not drive.  A passenger coach can be entered - as a
    /// passenger, never as the driver (the engine's `enter_train_37`);
    /// the cab, a flatbed and a boxcar cannot be entered at all
    /// (`Car::IsEnterable_445360` excludes them), so a train cannot be
    /// hijacked.
    fn spawn_train_car(&mut self, map: &GmpMap, model: u16, x: f32, y: f32, angle: f32) -> usize {
        let z = map
            .railway_z_at(x, y)
            .or_else(|| map.ground_z(x, y))
            .unwrap_or(2.0);
        let info = self.car_info_of(model as u8);
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite = info
            .as_ref()
            .and_then(|info| {
                self.sty_file.parse_sprite(
                    &self.pal_data,
                    bases[0] as usize + info.sprite as usize,
                    crate::sty::SpritePalette::Own,
                )
            })
            .unwrap_or_else(|| crate::sty::StySprite {
                width: 32,
                height: 32,
                pixels: vec![255; 32 * 32 * 4],
            });
        let half_w = info
            .as_ref()
            .map(|info| info.w as f32 / 128.0)
            .unwrap_or(0.4);
        let half_h = info
            .as_ref()
            .map(|info| info.h as f32 / 128.0)
            .unwrap_or(0.4);
        let index = self.parked_cars.len();
        self.parked_cars.push(super::traffic::ParkedCarSprite {
            model,
            x,
            y,
            z,
            rotation: angle,
            // A train keeps its own palette.
            remap: 255,
            half_w,
            half_h,
            enterable: model == crate::cars::models::TRAIN,
            sprite,
            texture: None,
            damage_sprite: None,
            damage_texture: None,
            traffic: None,
            hijacked: false,
            kind: super::traffic::CarKind::Parked,
            driver: None,
            damage: crate::cars::CarDamage::new(),
            flags: 0,
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            doors: crate::cars::doors::CarDoors::new(2),
            physics: None,
            engine_status: crate::cars::engine::EngineStatus::new(),
            horn: crate::cars::horn::Horn::new(),
            emergency_lights: false,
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
        index
    }

    /// Drive the trains along their railways and through their stops at
    /// the stations (`PublicTransport::PublicTransportService_57A7A0` and
    /// `CarAI::UpdateTrainMovement_453A40`).
    ///
    /// Every tick the stop phase of a train runs first (the gear changes
    /// of the approach, the dwell at the platform with its doors, the
    /// departure to the next station), then the cab is advanced along
    /// the track by its speed (the target point of
    /// `AdvanceAlongRailway`, which the physics of the engine then
    /// drives it to) and every carriage is put two tiles behind the car
    /// ahead of it along the track
    /// (`Car::UpdateTrainCarriagesOnTrack_4413B0`), facing the way the
    /// train travels.  The speed ramps toward the speed of the gear
    /// (`UpdateSpeedTowardTarget_4539D0`).
    ///
    /// A train of the player is not driven by this yet (a later phase):
    /// the player cannot get into a train until then either.
    pub(super) fn service_trains(&mut self, map: &GmpMap) {
        self.train_sounds.clear();
        for index in 0..self.transport.trains.len() {
            let mut train = self.transport.trains[index].clone();
            train.horn_cooldown = train.horn_cooldown.saturating_sub(1);
            self.service_train_stop(map, index, &mut train);
            self.move_train(map, &mut train);
            self.train_sounds_of(map, index, &mut train);
            self.transport.trains[index] = train;
            // The headlight of the cab: the engine attaches a light to the
            // cab when the train spawns (`PublicTransport::
            // SpawnTrainsFromStations_578860`: `NewLight(94, 138, 2,
            // 0xFF8000, 3, 255)` - orange, radius 3 tiles, intensity 255 -
            // attached at offset (0, 2) with `PushAttachedSprite`, which
            // puts it two tiles ahead of the cab at its height
            // (`Object::UpdateMovementAndEffects`).  The cab is the head of
            // the carriages (`reassign_train_head` keeps it first).
            if let Some(&cab_index) = self.transport.trains[index].carriages.first() {
                if let Some(cab) = self.parked_cars.get(cab_index) {
                    let (dx, dy) = crate::cars::physics::rotate_vector((0.0, 2.0), cab.rotation);
                    self.dynamic_lights.push(super::lighting::DynamicLight {
                        x: cab.x + dx,
                        y: cab.y + dy,
                        z: cab.z,
                        // `0xFF8000` is `0xRRGGBB` (reG2 `Source/rgb.hpp`):
                        // orange, 255/128/0.
                        color: [1.0, 128.0 / 255.0, 0.0],
                        radius: 3.0,
                        intensity: 1.0,
                    });
                }
            }
            // A player that rides this train as a passenger travels with
            // the carriage he sits in - but never a ped that is dead,
            // paralyzed, knocked down, shoved or falling: the corpse must
            // stay where it died (`begin_death` clears the car, this is the
            // guard for every other state).
            if let Some(player) = self.player.as_mut() {
                if let Some(car_index) = player.car_index() {
                    let cannot_ride = player.is_dead()
                        || player.down.is_some()
                        || player.shoved.is_some()
                        || player.electrocuted > 0
                        || player.is_jumping()
                        || player.is_falling();
                    if !cannot_ride && self.transport.trains[index].carriages.contains(&car_index) {
                        if let Some(car) = self.parked_cars.get(car_index) {
                            player.x = car.x;
                            player.y = car.y;
                            player.z = car.z;
                            player.angle = car.rotation;
                        }
                    }
                }
            }
        }
        self.service_train_customers(map);
    }

    /// Whether another train holds the station: it is from its creep to
    /// the platform (phase 2) until it passes the exit tile (phase 10)
    /// at the station (`TrainStation::mpStoppedTrain`).
    fn station_held_by_other(&self, station: usize, train_index: usize) -> bool {
        self.transport
            .trains
            .iter()
            .enumerate()
            .any(|(index, train)| {
                index != train_index
                    && train.station == station
                    && train.stop_phase >= train_phase::CREEP
            })
    }

    /// Open or close the doors of the first two carriages of a train
    /// (`Train::OpenCarriageDoors_578360` / `CloseCarriageDoors_578330`):
    /// only the passenger coaches that stand right behind the cab.
    fn carriage_doors(&mut self, train: &Train, open: bool) {
        for &carriage in train.carriages.iter().skip(1).take(2) {
            if let Some(car) = self.parked_cars.get_mut(carriage) {
                if car.model == crate::cars::models::TRAIN {
                    if open {
                        car.doors.open_all();
                    } else {
                        car.doors.close_all();
                    }
                }
            }
        }
    }

    /// Queue the voice of the station announcer for a train
    /// (`sound_obj::HandleTrainStationSound_414710`): the arriving voice
    /// (139) when the cab passes the entry tile, the departing voice
    /// (140) before the doors close.  It sounds from the middle of the
    /// platform, at the volume 100, and is gone seventy tiles away.
    fn queue_announcer(&mut self, station_index: usize, entry: u8) {
        if self.player.is_none() {
            return;
        }
        let Some(station) = self.transport.train_stations.get(station_index) else {
            return;
        };
        let zone = &station.platform;
        let (x, y) = (
            zone.x as f32 + zone.w as f32 / 2.0,
            zone.y as f32 + zone.h as f32 / 2.0,
        );
        if let Some(volume) = super::sound_volume(100, self.distance_to(x, y), 70.0) {
            self.train_one_shots.push(TrainOneShot { entry, volume });
        }
    }

    /// The loop sounds of a train and its horn
    /// (`sound_obj::HandleTrainEngineSound_4140C0`,
    /// `HandleTrainCabRollingFrictionSound_4143A0`, the horn of
    /// `Car::TrainUpdate_442D70`).
    ///
    /// The engine loop (sound 10) follows the speed of the train to the
    /// loudness 65 and is heard 130 tiles; the rolling friction (sound
    /// 11) follows it to 127, is heard 30 tiles and sounds only without
    /// a ceiling over the cab.  A moving cab whose track ahead (ten
    /// tiles, a tile to both sides) holds the player honks (sound 20,
    /// the loudness 127, fifteen tiles), then not again for 45 ticks.
    fn train_sounds_of(&mut self, map: &GmpMap, train_index: usize, train: &mut Train) {
        if self.player.is_none() || train.speed <= 0.0 {
            return;
        }
        let Some(&cab_index) = train.carriages.first() else {
            return;
        };
        let Some(car) = self.parked_cars.get(cab_index) else {
            return;
        };
        let (cx, cy, cz, rotation) = (car.x, car.y, car.z, car.rotation);
        let max_speed = self
            .model_physics
            .max_speed(crate::cars::models::TRAINCAB as u8)
            .unwrap_or(0.1)
            .max(1e-6);
        let ratio = train.speed / max_speed;
        let distance = self.distance_to(cx, cy);
        let engine_volume = ((ratio * 65.0).round() as u8).max(1);
        if let Some(volume) = super::sound_volume(engine_volume, distance, 130.0) {
            self.train_sounds.push(TrainSound {
                train: train_index,
                entry: TRAIN_ENGINE_ENTRY,
                volume,
            });
        }
        // The rolling friction: only with no solid above the cab.
        let level = crate::map::collision_level(cz);
        let ceiling = map
            .effective_block(cx.floor() as i32, cy.floor() as i32, level + 1)
            .is_some_and(|block| {
                block.face_wall(crate::map::FaceSide::Left)
                    || block.face_wall(crate::map::FaceSide::Right)
                    || block.face_wall(crate::map::FaceSide::Top)
                    || block.face_wall(crate::map::FaceSide::Bottom)
            });
        if !ceiling {
            let rolling_volume = ((ratio * 127.0).round() as u8).max(1);
            if let Some(volume) = super::sound_volume(rolling_volume, distance, 30.0) {
                self.train_sounds.push(TrainSound {
                    train: train_index,
                    entry: TRAIN_ROLLING_ENTRY,
                    volume,
                });
            }
        }
        // The horn: the player on the track ahead of the cab.
        if train.horn_cooldown == 0 {
            if let Some(player) = self.player.as_ref() {
                let (sin, cos) = rotation.to_radians().sin_cos();
                let rel = (player.x - cx, player.y - cy);
                let ahead = rel.0 * sin + rel.1 * cos;
                let across = (rel.0 * cos - rel.1 * sin).abs();
                if ahead > 0.0
                    && ahead <= 10.0
                    && across <= 1.0
                    && player.z >= cz - 0.5
                    && player.z < cz + 0.5
                {
                    if let Some(volume) = super::sound_volume(127, distance, 15.0) {
                        self.train_one_shots.push(TrainOneShot {
                            entry: TRAIN_HORN_ENTRY,
                            volume,
                        });
                    }
                    train.horn_cooldown = 45;
                }
            }
        }
    }

    /// One tick of the stop sequence of a train at its station
    /// (`PublicTransport::PublicTransportService_57A7A0`, the branches of
    /// `mStopPhase` for a train the game drives).
    ///
    /// The sequence: cruise toward the station (0), slowing down to the
    /// approach speed when the cab passes the entry tile (2, creeping
    /// to the stop tile), stop there (4) and open the doors of the first
    /// two coaches (5, 10 ticks), stand arrived (6, 10 ticks, platform
    /// state 4), the passengers (7, 50 ticks, platform state 2; the
    /// getting in and out is the next phase), stand with the doors open
    /// (8, 50 ticks; the announcer names the next station at the end of
    /// it, a later phase), close the doors (9, 10 ticks, platform state
    /// 3), and depart slowly (10) until the cab passes the exit tile,
    /// where the train commits to the next station of its ring.  A
    /// station held by another train makes this one stand and wait
    /// (1) until it is free.
    fn service_train_stop(&mut self, map: &GmpMap, train_index: usize, train: &mut Train) {
        let station_index = train.station;
        let Some(station) = self.transport.train_stations.get(station_index) else {
            return;
        };
        let (entry, exit, stop) = (
            station.entry.clone(),
            station.exit.clone(),
            station.stop.clone(),
        );
        let Some(&cab) = train.carriages.first() else {
            return;
        };
        let Some(car) = self.parked_cars.get(cab) else {
            return;
        };
        let cab_tile = (car.x.floor() as i32, car.y.floor() as i32);
        let at_zone = |zone: &Option<crate::map::GmpZone>| {
            zone.as_ref()
                .is_some_and(|zone| cab_tile == (zone.x as i32, zone.y as i32))
        };
        match train.stop_phase {
            train_phase::DEPARTING => {
                self.carriage_doors(train, false);
                // `StartIfHasDriver`: a train of the game departs in gear
                // 3 until it passes the exit tile.
                train.state = 3;
                if at_zone(&exit) {
                    train.stop_phase = train_phase::APPROACH;
                    train_increment_state(train);
                    train.station = self.transport.train_stations[station_index].next;
                    self.transport.train_stations[train.station].platform_state = 1;
                }
            }
            train_phase::YIELD => {
                if !self.station_held_by_other(station_index, train_index) {
                    train.state = 3;
                    train.stop_phase = train_phase::APPROACH;
                    train_increment_state(train);
                }
            }
            train_phase::APPROACH => {
                if self.station_held_by_other(station_index, train_index) {
                    train_stop(train);
                    train.stop_phase = train_phase::YIELD;
                } else if at_zone(&entry) {
                    // `SetDriverStation`: the announcer speaks.
                    self.queue_announcer(station_index, TRAIN_ARRIVING_ENTRY);
                    train.stop_phase = train_phase::CREEP;
                    train_decrement_state(train);
                } else if train.state != 2 {
                    train_increment_state(train);
                }
            }
            train_phase::CREEP => {
                if at_zone(&stop) {
                    train.stop_phase = train_phase::ARRIVED;
                }
            }
            train_phase::ARRIVED => {
                train_stop(train);
                train.stop_phase = train_phase::DOORS_OPEN;
                train.wait_timer = 10;
                self.carriage_doors(train, true);
            }
            train_phase::DOORS_OPEN => {
                train.wait_timer = train.wait_timer.saturating_sub(1);
                self.carriage_doors(train, true);
                if train.wait_timer == 0 {
                    train.stop_phase = train_phase::ARRIVED_WAIT;
                    train.wait_timer = 10;
                    self.transport.train_stations[station_index].platform_state = 4;
                }
            }
            train_phase::ARRIVED_WAIT => {
                train.wait_timer = train.wait_timer.saturating_sub(1);
                if train.wait_timer == 0 {
                    train.stop_phase = train_phase::PASSENGERS;
                    train.wait_timer = 50;
                    self.transport.train_stations[station_index].platform_state = 2;
                }
            }
            train_phase::PASSENGERS => {
                // `Train::UpdatePassengerAI_578390`: the passengers get
                // out here (and the waiting peds get in, serviced apart).
                self.update_passenger_ai(map, train);
                train.wait_timer = train.wait_timer.saturating_sub(1);
                if train.wait_timer == 0 {
                    train.stop_phase = train_phase::CLOSING_WAIT;
                    train.wait_timer = 50;
                    self.transport.train_stations[station_index].platform_state = 2;
                }
            }
            train_phase::CLOSING_WAIT => {
                train.wait_timer = train.wait_timer.saturating_sub(1);
                if train.wait_timer == 0 {
                    // `SetDriverStation`: the announcer names the next
                    // station here.
                    self.queue_announcer(station_index, TRAIN_DEPARTING_ENTRY);
                    train.stop_phase = train_phase::DOORS_CLOSE;
                    train.wait_timer = 10;
                    self.transport.train_stations[station_index].platform_state = 3;
                }
            }
            train_phase::DOORS_CLOSE => {
                self.carriage_doors(train, false);
                train.wait_timer = train.wait_timer.saturating_sub(1);
                if train.wait_timer == 0 {
                    train.stop_phase = train_phase::DEPARTING;
                    self.transport.train_stations[station_index].platform_state = 1;
                }
            }
            _ => {}
        }
    }

    /// Let the passengers out (`Train::UpdatePassengerAI_578390`, the
    /// train branch): every seven ticks a passenger steps out of the
    /// first passenger coach that is on the screen and has a door with
    /// pavement at it, and walks away from the train.
    ///
    /// The engine counts the passengers in `mPassengerCount`, but resets
    /// it to one for every coach it looks at, so what shows is the rate:
    /// one passenger out per coach-window of seven ticks.  The rebuild
    /// keeps the rate and lets the count go.
    fn update_passenger_ai(&mut self, map: &GmpMap, train: &mut Train) {
        if self.peds.len() >= super::peds::MAX_DUMMY_CHARS {
            train.passenger_timer -= 1;
            return;
        }
        if train.passenger_timer <= 0 {
            'wagons: for &carriage in train.carriages.iter().skip(1) {
                let Some(car) = self.parked_cars.get(carriage) else {
                    continue;
                };
                if car.model != crate::cars::models::TRAIN {
                    continue;
                }
                // Only a coach the player can see lets its passengers out
                // (`IsSpriteInAnyPlayerBounds`).
                if !self.point_on_screen(car.x, car.y, car.z) {
                    continue;
                }
                let (car_x, car_y, car_z, rotation) = (car.x, car.y, car.z, car.rotation);
                let Some((point, angle)) =
                    self.coach_door_with_pavement(map, carriage, car_x, car_y, car_z, rotation)
                else {
                    continue;
                };
                self.spawn_train_leaver(map, point, angle);
                train.passenger_timer = 7;
                break 'wagons;
            }
        }
        train.passenger_timer -= 1;
    }

    /// The first door of a coach (from a random door on, like the engine)
    /// that has pavement at it, with the place beside the coach and the
    /// angle away from it.  `None` when no door does.
    fn coach_door_with_pavement(
        &mut self,
        map: &GmpMap,
        carriage: usize,
        car_x: f32,
        car_y: f32,
        car_z: f32,
        rotation: f32,
    ) -> Option<((f32, f32, f32), f32)> {
        let car = self.parked_cars.get(carriage)?;
        let (sin, cos) = rotation.to_radians().sin_cos();
        // The four door places: two along the coach, on both sides.
        let along = car.half_h * 0.5;
        let side = car.half_w + 0.25;
        let points = [
            (
                car_x + cos * side + sin * along,
                car_y - sin * side + cos * along,
            ),
            (
                car_x - cos * side + sin * along,
                car_y + sin * side + cos * along,
            ),
            (
                car_x + cos * side - sin * along,
                car_y - sin * side - cos * along,
            ),
            (
                car_x - cos * side - sin * along,
                car_y + sin * side - cos * along,
            ),
        ];
        let first = self.ped_rng.int(4) as usize;
        for offset in 0..4 {
            let (px, py) = points[(first + offset) % 4];
            let pavement = map
                .block_under(px, py, car_z)
                .is_some_and(|block| block.block_type() == crate::map::BlockType::Pavement);
            if pavement {
                let z = map.ground_z(px, py).unwrap_or(car_z);
                let angle = super::peds::angle_between((car_x, car_y), (px, py));
                return Some(((px, py, z), angle));
            }
        }
        None
    }

    /// Spawn a passenger that got out of the train
    /// (`PedManager::SpawnTrainLeaver_470E30`): an ordinary pedestrian of
    /// half health who walks away from the train.
    fn spawn_train_leaver(&mut self, map: &GmpMap, (x, y, z): (f32, f32, f32), angle: f32) {
        let _ = map;
        let graphic = super::peds::PED_GRAPHIC_CIVILIAN;
        let remap = super::peds::PED_REMAP_RUNAWAY[self.ped_rng.int(4) as usize];
        self.ensure_ped_sprites(graphic, remap);
        self.peds.push(super::peds::Ped {
            x,
            y,
            z,
            angle,
            graphic,
            remap,
            kind: super::peds::PedKind::Dummy,
            elvis_leader: false,
            health: 50,
            shock: 0,
            electrocuted: 0,
            shock_by_player: false,
            on_fire: false,
            bus_stop: None,
            train_station: None,
            guard_spot: None,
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
            anim: super::player::FrameAnim::new(),
            state: 3,
            timer: 300,
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 0,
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
    }

    /// The customers of the trains: the peds on a platform decide to take
    /// the train, and get in while it takes its passengers
    /// (`Ped::EnterPublicTransport_45EE70`, `Ped::WaitForTrain_46D030`).
    ///
    /// A dummy on the platform of a station the player can see, with a
    /// train whose first carriage is a passenger coach, becomes a
    /// customer on a roll in ten (at most five customers of bus and train
    /// together).  While the platform state is 2 the customer walks to
    /// the door of the coach (in the ped tick) and gets in when he
    /// reaches it: the ped leaves the world and rides the train.
    fn service_train_customers(&mut self, map: &GmpMap) {
        let _ = map;
        // The boarding trains and their coach doors.
        let boarding: Vec<(usize, (f32, f32))> = self
            .transport
            .trains()
            .iter()
            .filter_map(|train| {
                let station = &self.transport.train_stations()[train.station];
                if station.platform_state != 2 {
                    return None;
                }
                let coach = train
                    .carriages
                    .get(1)
                    .and_then(|index| self.parked_cars.get(*index))
                    .filter(|car| car.model == crate::cars::models::TRAIN)?;
                Some((train.station, (coach.x, coach.y)))
            })
            .collect();
        if !boarding.is_empty() {
            let mut boarders: Vec<usize> = Vec::new();
            for (index, ped) in self.peds.iter().enumerate() {
                if ped.kind != super::peds::PedKind::TrainCustomer {
                    continue;
                }
                let Some(station_index) = ped.train_station else {
                    continue;
                };
                if let Some(&(_, (coach_x, coach_y))) = boarding
                    .iter()
                    .find(|(station, _)| *station == station_index)
                {
                    let coach = self
                        .transport
                        .trains()
                        .iter()
                        .find(|train| train.station == station_index)
                        .and_then(|train| train.carriages.get(1))
                        .and_then(|index| self.parked_cars.get(*index));
                    let near_door = coach.is_some_and(|car| {
                        let (dx, dy) = door_point_beside_coach(car, ped.x, ped.y);
                        (ped.x - dx).powi(2) + (ped.y - dy).powi(2) < 0.36
                    });
                    let _ = (coach_x, coach_y);
                    if near_door {
                        boarders.push(index);
                    }
                }
            }
            for index in boarders.into_iter().rev() {
                self.peds.remove(index);
            }
        }
        // The decision of the peds on the platforms.
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py, pz) = (player.x, player.y, player.z);
        let customers = self
            .peds
            .iter()
            .filter(|ped| {
                ped.kind == super::peds::PedKind::BusCustomer
                    || ped.kind == super::peds::PedKind::TrainCustomer
            })
            .count();
        if customers >= MAX_CUSTOMERS {
            return;
        }
        for (station_index, station) in self.transport.train_stations().iter().enumerate() {
            let serving = self.transport.trains().iter().any(|train| {
                train.station == station_index
                    && train
                        .carriages
                        .get(1)
                        .and_then(|index| self.parked_cars.get(*index))
                        .is_some_and(|car| car.model == crate::cars::models::TRAIN)
            });
            if !serving {
                continue;
            }
            if !self.point_on_screen(station.platform.x as f32, station.platform.y as f32, pz) {
                continue;
            }
            let near = self.peds.iter().position(|ped| {
                ped.kind == super::peds::PedKind::Dummy
                    && ped.dead_timer == 0
                    && ped.train_station.is_none()
                    && station
                        .platform
                        .contains(ped.x.floor() as i32, ped.y.floor() as i32)
                    && (ped.x - px).powi(2) + (ped.y - py).powi(2) < 3600.0
            });
            let Some(index) = near else {
                continue;
            };
            if self.ped_rng.int(100) <= CUSTOMER_ROLL {
                continue;
            }
            self.peds[index].kind = super::peds::PedKind::TrainCustomer;
            self.peds[index].train_station = Some(station_index);
            break;
        }
    }

    /// One tick of one train: the speed ramps toward its gear, the cab
    /// advances along the railway and the carriages follow.
    fn move_train(&mut self, map: &GmpMap, train: &mut Train) {
        let (target, reversing) = train_target_speed(train.state);
        if train.speed < target {
            train.speed = (train.speed + TRAIN_ACCELERATION).min(target);
        } else if train.speed > target {
            train.speed = (train.speed - TRAIN_DECELERATION).max(target);
        }
        let Some(&cab) = train.carriages.first() else {
            return;
        };
        let Some(car) = self.parked_cars.get(cab) else {
            return;
        };
        let (cx, cy, cz) = (car.x, car.y, car.z);
        // The cab advances when the train drives; standing still it
        // stays where it is.  The carriages are put behind it either
        // way (`UpdateTrainCarriagesOnTrack` runs on every tick of the
        // cab, driving or not).
        let (nx, ny, nz) = if train.speed > 0.0 {
            let Some((nx, ny, nz, direction)) =
                map.advance_along_railway(cx, cy, cz, train.speed, reversing)
            else {
                return;
            };
            if let Some(car) = self.parked_cars.get_mut(cab) {
                car.x = nx;
                car.y = ny;
                car.z = nz;
                car.rotation = super::traffic::arrows::angle_of_direction(direction);
                car.last_speed = train.speed;
                // No carriage of a train carries a physics body of its own:
                // a crash that attached one must not move the train (see
                // `move_standing_cars`).
                car.physics = None;
            }
            (nx, ny, nz)
        } else {
            // As the cab above: no carriage carries a physics body.
            if let Some(car) = self.parked_cars.get_mut(cab) {
                car.physics = None;
            }
            (cx, cy, cz)
        };
        // Every carriage two tiles behind the car ahead of it along the
        // track, facing the way the train travels.
        let mut prev = (nx, ny, nz);
        for &carriage in train.carriages.iter().skip(1) {
            let Some((wx, wy, wz, way)) = map.advance_along_railway(
                prev.0,
                prev.1,
                prev.2,
                CARRIAGE_FOLLOW_DISTANCE,
                !reversing,
            ) else {
                continue;
            };
            if let Some(car) = self.parked_cars.get_mut(carriage) {
                car.x = wx;
                car.y = wy;
                car.z = wz;
                car.rotation = super::traffic::arrows::angle_of_direction(opposite_direction(way));
                car.last_speed = train.speed;
                // As the cab: no carriage carries a physics body.
                car.physics = None;
            }
            prev = (wx, wy, wz);
        }
    }

    /// The marker of one zone of a bus stop.
    pub(super) fn bus_stop_of(zone: &crate::map::GmpZone, map: &GmpMap) -> Option<BusStop> {
        let (x, y) = (zone.x as f32, zone.y as f32);
        // The level of the block of the zone (`FindHighestBlockForCoord`).
        let (level, _) = map.highest_block_at(zone.x as i32, zone.y as i32)?;
        let zpos = map.ground_z(x, y)?;
        let road = |dx: i32, dy: i32| {
            map.block_at(zone.x as i32 + dx, zone.y as i32 + dy, level)
                .is_some_and(|block| block.block_type() == BlockType::Road)
        };
        // The marker sits on the road, in the middle of the tile
        // (`kFpHalf + xpos`).
        let (marker_x, marker_y) = if road(0, -1) {
            (x, y - 1.0)
        } else if road(1, 0) {
            (x + 1.0, y)
        } else if road(0, 1) {
            (x, y + 1.0)
        } else if road(-1, 0) {
            (x - 0.5, y)
        } else {
            return None;
        };
        let marker_x = marker_x + 0.5;
        let marker_y = marker_y + 0.5;
        let direction = self_road_arrow(map, marker_x, marker_y)?;
        Some(BusStop {
            x: marker_x,
            y: marker_y,
            z: zpos + 1.0,
            direction,
            zone_x: zone.x,
            zone_y: zone.y,
            zone_w: zone.w,
            zone_h: zone.h,
        })
    }

    /// The stop sequence of the bus, the customers at the stops and the
    /// passengers that get in and out (`PublicTransport::BusesService`).
    ///
    /// The bus is a car of the world that the AI of the traffic drives
    /// ([`MapRenderer::move_traffic`]); this service decides when it halts
    /// and when it drives on, and it moves the customers.
    pub(super) fn service_bus(&mut self, map: &GmpMap) {
        if self.transport.stops.is_empty() {
            return;
        }
        self.spawn_bus(map);
        let Some(car) = self.bus_car() else {
            return;
        };
        // Nobody has seen the bus for a while: it is gone and a new one
        // comes (`mBus.mCarriages[0]->GetLastSeenTimer() > 200`,
        // `PublicTransport.cpp:1385`; the timer resets while the car
        // sprite is in the bounds of a player,
        // `Car.cpp:5505` `IsSpriteInPlayerBounds`).  **A rebuild
        // correction**: the seen test is the view rectangle itself, not
        // a distance - a bus inside the (zoomed-out) view is seen
        // however far from the player it stands, so it can never vanish
        // while the player watches it.
        let seen = self.player.as_ref().is_some_and(|player| {
            let car = &self.parked_cars[car];
            rect_visible_to_view(
                SpawnRect::centered(car.x, car.y, car.half_w, car.half_h),
                self.view_bounds(player.z),
            )
        });
        if seen {
            self.transport.bus.unseen = 0;
        } else {
            self.transport.bus.unseen += 1;
            if self.transport.bus.unseen > BUS_GONE_TICKS {
                self.remove_car(car);
                self.transport.release_bus();
                return;
            }
        }
        self.service_bus_phases(map, car);
        self.service_bus_customers(map, car);
    }

    /// The bus appears at a bus stop that is on the screen.
    ///
    /// `PublicTransport::BusesService_5793A0` waits for a bus stop the
    /// player can see and spawns the bus on the road **off the screen**
    /// back along the road from it (`SpawnBusAtValidRoadPosition_446FE0`),
    /// in the direction of the green arrow, so it drives into the view
    /// to the stop.
    fn spawn_bus(&mut self, map: &GmpMap) {
        if self.transport.bus.car.is_some() {
            return;
        }
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let stop = self
            .transport
            .stops
            .iter()
            .enumerate()
            .find(|(_, stop)| {
                // `PublicTransport::GetBusStopOnScreen_579900` asks
                // `Game::IsPointOnScreen_4B9330` for the **zone** of the stop
                // (`pStation->mpZone->mX, mY`), not for its marker, and the
                // look is at the height of the camera: the stop is measured
                // at the height of the player.
                self.point_on_screen(stop.zone_x as f32, stop.zone_y as f32, player.z)
            })
            .map(|(index, _)| index);
        let Some(stop) = stop else {
            return;
        };
        let stop = self.transport.stops[stop];
        // `CarManager::SpawnBusAtValidRoadPosition_446FE0` walks back along
        // the road from the marker until it finds an off-screen place, so
        // the bus *drives* to its stop and does not appear on top of it -
        // or anywhere in the view.  Without such a place (the road ends
        // first) no bus comes this tick, exactly like the engine's NULL.
        let Some(spawn) = self.bus_spawn_position(map, &stop) else {
            return;
        };
        let car_index = self.parked_cars.len();
        let max_speed = self.model_physics.max_speed(BUS as u8).unwrap_or(0.2);
        let (_, speed) = self.traffic_speed_of(max_speed);
        let info = self.car_info_of(BUS as u8);
        let physics = self.new_traffic_physics(
            BUS,
            info.as_ref()
                .map(|info| info.w as f32 / 128.0)
                .unwrap_or(0.4),
            info.as_ref()
                .map(|info| info.h as f32 / 128.0)
                .unwrap_or(0.4),
        );
        let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
        let sprite = info
            .as_ref()
            .and_then(|info| {
                self.sty_file.parse_sprite(
                    &self.pal_data,
                    bases[0] as usize + info.sprite as usize,
                    crate::sty::SpritePalette::Own,
                )
            })
            .unwrap_or_else(|| crate::sty::StySprite {
                width: 32,
                height: 32,
                pixels: vec![255; 32 * 32 * 4],
            });
        let mut physics = physics;
        let angle = super::traffic::arrows::angle_of_direction(stop.direction);
        physics.place(spawn.0, spawn.1, angle);
        physics.z = spawn.2;
        self.parked_cars.push(super::traffic::ParkedCarSprite {
            model: BUS,
            x: spawn.0,
            y: spawn.1,
            z: spawn.2,
            rotation: angle,
            // The bus keeps its own palette (255).
            remap: 255,
            half_w: info
                .as_ref()
                .map(|info| info.w as f32 / 128.0)
                .unwrap_or(0.4),
            half_h: info
                .as_ref()
                .map(|info| info.h as f32 / 128.0)
                .unwrap_or(0.4),
            enterable: true,
            sprite,
            texture: None,
            damage_sprite: None,
            damage_texture: None,
            traffic: Some(super::traffic::TrafficState::new(
                stop.direction,
                speed,
                0.0,
            )),
            hijacked: false,
            kind: super::traffic::CarKind::Recycled,
            driver: None,
            damage: crate::cars::CarDamage::new(),
            flags: 0,
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            doors: crate::cars::doors::CarDoors::new(2),
            physics: Some(physics),
            engine_status: crate::cars::engine::EngineStatus::new(),
            horn: crate::cars::horn::Horn::new(),
            emergency_lights: false,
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
        self.transport.bus = Bus {
            car: Some(car_index),
            phase: phase::DRIVING,
            timer: 0,
            passengers: 0,
            at: None,
            unseen: 0,
        };
    }

    /// Where the bus appears: back along the road from the marker, off
    /// the screen - the walk of
    /// `CarManager::SpawnBusAtValidRoadPosition_446FE0` (`Car.cpp:446FE0`):
    /// it steps **backwards** along the road direction (up to 200 tiles)
    /// until a road tile is off the screen (`!IsPointOnScreen`), its
    /// rectangle invisible to any player and free
    /// (`CheckRectForCollisions` + `IsRectBlockedByMap`), and only then
    /// spawns the bus there.  The bus therefore always drives into the
    /// view to its stop; it never pops in beside the waiting customers.
    ///
    /// The bus stands in **its own lane**: the walk only steps on tiles
    /// that carry the green arrow of the direction, so the bus never
    /// appears against the traffic.  **A rebuild simplification**: at a
    /// corner the engine adjusts the driving direction to the arrows it
    /// finds and keeps walking; the rebuild stops the walk there and no
    /// bus comes from that stop until the road runs straight again.
    fn bus_spawn_position(&self, map: &GmpMap, stop: &BusStop) -> Option<(f32, f32, f32)> {
        let (step_x, step_y) = drive_step(stop.direction);
        let player = self
            .player
            .as_ref()
            .map(|player| (player.x, player.y, player.z));
        let view = player.map(|(_, _, z)| self.view_bounds(z));
        // The rectangle the engine checks: the sprite of the car, swapped
        // for a car that drives sideways (`SwapIf3or4_41FE40`) and a half
        // longer along the way it drives - like the crew-car spawns.
        let info = self.car_info_of(BUS as u8);
        let (mut half_w, mut half_h) = info
            .as_ref()
            .map(|info| (info.w as f32 / 128.0, info.h as f32 / 128.0))
            .unwrap_or((0.4, 0.4));
        if matches!(stop.direction, ROAD_LEFT | ROAD_RIGHT) {
            std::mem::swap(&mut half_w, &mut half_h);
            half_w *= 1.5;
        } else {
            half_h *= 1.5;
        }
        let (mut x, mut y) = (stop.x, stop.y);
        for _ in 0..200 {
            let nx = x - step_x;
            let ny = y - step_y;
            let Some((level, block)) = map.highest_block_at(nx.floor() as i32, ny.floor() as i32)
            else {
                break;
            };
            if block.block_type() != BlockType::Road
                || block.arrows & super::traffic::arrows::arrow_bit_for_direction(stop.direction)
                    == 0
            {
                break;
            }
            x = nx;
            y = ny;
            let z = level as f32 + 1.0;
            let rect = SpawnRect::centered(x, y, half_w, half_h);
            // Off the screen and invisible
            // (`!IsPointOnScreen && !IsRectVisibleToAnyPlayer`): the bus
            // drives into the view.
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
            return Some((x, y, z));
        }
        None
    }

    /// The car of the bus, when the index still points at it.
    ///
    /// The cars of the world shift when one of them is removed, and the
    /// index of the bus is moved with them (`MapRenderer::remove_car`); the
    /// check is a belt and braces for the day a path is missed, so that a
    /// stale index never reads a car that is not the bus.
    fn bus_car(&self) -> Option<usize> {
        let car = self.transport.bus.car?;
        let is_bus = self
            .parked_cars
            .get(car)
            .is_some_and(|car| car.model == BUS);
        is_bus.then_some(car)
    }

    /// The stop sequence of the bus (`PublicTransport::BusesService_5793A0`).
    fn service_bus_phases(&mut self, map: &GmpMap, car: usize) {
        let bus = &mut self.transport.bus;
        if bus.phase == phase::DRIVING {
            // The bus drives: it stops when it comes to a marker.
            let (x, y) = {
                let car = &self.parked_cars[car];
                (car.x, car.y)
            };
            // The bus has served a stop: it drives on and it only looks for
            // the next marker when it has left the one it has just served.
            // Without that a bus that stops on top of the marker would halt
            // again and again, because the marker is under it while it
            // stands.
            if let Some(last) = bus.at {
                if let Some(stop) = self.transport.stops.get(last) {
                    if ((stop.x - x).powi(2) + (stop.y - y).powi(2)).sqrt() < STOP_DISTANCE {
                        return;
                    }
                }
                // The bus has left the stop.
                bus.at = None;
            }
            let at = self.transport.stops.iter().position(|stop| {
                ((stop.x - x).powi(2) + (stop.y - y).powi(2)).sqrt() < STOP_DISTANCE
            });
            if let Some(at) = at {
                bus.phase = phase::HALT;
                bus.timer = HALT_TICKS;
                bus.at = Some(at);
            }
            return;
        }
        bus.timer = bus.timer.saturating_sub(1);
        if bus.timer > 0 {
            return;
        }
        match bus.phase {
            phase::HALT => {
                bus.phase = phase::DOORS_OPEN;
                bus.timer = DOORS_TICKS;
                // `mBus.mCarriages[0]->OpenAllDoors()`.
                self.parked_cars[car].doors.open_all();
            }
            phase::DOORS_OPEN => {
                bus.phase = phase::BOARDING;
                bus.timer = BOARD_TICKS;
            }
            phase::BOARDING => {
                bus.phase = phase::DOORS_CLOSE;
                bus.timer = DOORS_TICKS;
                // `mBus.mCarriages[0]->CloseAllDoors()`.
                self.parked_cars[car].doors.close_all();
            }
            phase::DOORS_CLOSE => {
                bus.phase = phase::RESUME;
                bus.timer = DOORS_TICKS;
            }
            _ => {
                bus.phase = phase::DRIVING;
                bus.timer = 0;
                // `bus.at` stays: the bus is leaving the stop it has served
                // (see the arrival check above).
            }
        }
        let _ = map;
    }

    /// The customers at the stops and the passengers that get in
    /// (`Ped::EnterPublicTransport_45EE70`).
    fn service_bus_customers(&mut self, map: &GmpMap, car: usize) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py) = (player.x, player.y);
        let _ = map;
        // The peds that walk at a bus stop decide to take the bus: a roll in
        // ten, at most five customers, and the bus must not be full.
        let customers = self
            .peds
            .iter()
            .filter(|ped| ped.kind == PedKind::BusCustomer)
            .count();
        if customers < MAX_CUSTOMERS && self.transport.bus.passengers < BUS_CAPACITY {
            for stop in &self.transport.stops {
                // The stop is only interesting when the player can see it:
                // `IsPointOnScreen_4B9330` looks at the zone of the stop.
                if !self.point_on_screen(stop.zone_x as f32, stop.zone_y as f32, player.z) {
                    continue;
                }
                let near: Option<usize> = self.peds.iter().position(|ped| {
                    ped.kind != PedKind::BusCustomer
                        && ped.dead_timer == 0
                        && stop.zone_contains(ped.x.floor() as i32, ped.y.floor() as i32)
                        && (ped.x - px).powi(2) + (ped.y - py).powi(2) < 3600.0
                });
                let Some(index) = near else {
                    continue;
                };
                // `gRng.get_int(100) > 90`: one in ten.
                if self.ped_rng.int(100) <= CUSTOMER_ROLL {
                    continue;
                }
                self.peds[index].kind = PedKind::BusCustomer;
                self.peds[index].bus_stop = Some(
                    self.transport
                        .stops
                        .iter()
                        .position(|s| s == stop)
                        .unwrap_or(0),
                );
                break;
            }
        }
        // The customers get in when the doors of the bus are open.
        if self.transport.bus.phase != phase::BOARDING {
            return;
        }
        let station = self.transport.bus.at;
        let Some(station) = station else {
            return;
        };
        let stop = self.transport.stops[station];
        let bus = {
            let car = &self.parked_cars[car];
            (car.x, car.y)
        };
        let mut boarders: Vec<usize> = self
            .peds
            .iter()
            .enumerate()
            .filter(|(_, ped)| {
                ped.kind == PedKind::BusCustomer
                    && (ped.x - stop.x).powi(2) + (ped.y - stop.y).powi(2) < 4.0
                    && (ped.x - bus.0).powi(2) + (ped.y - bus.1).powi(2)
                        < BOARD_DISTANCE * BOARD_DISTANCE
            })
            .map(|(index, _)| index)
            .collect();
        // From the back: removing a ped shifts the indices of the peds
        // behind it, so ascending removal would take the wrong peds
        // (and run off the end of the pool with two boarders).
        boarders.sort_unstable_by(|a, b| b.cmp(a));
        for index in boarders {
            self.peds.remove(index);
            self.transport.bus.passengers += 1;
        }
    }

    /// The stops the bus serves.
    pub fn bus_stops(&self) -> &[BusStop] {
        self.transport.stops()
    }

    /// The phase of the stop of the bus (`PublicTransport::mBus::mStopPhase`).
    ///
    /// 0 = the bus drives, 12 = it halts, 5 = the doors open, 13 = the
    /// passengers get in, 9 = the doors close, 14 = it drives on.
    #[allow(dead_code)]
    pub(in crate::renderer) fn transport_phase(&self) -> u8 {
        self.transport.phase()
    }
}

/// The step of a road direction: the way a car drives (tiles per step).
///
/// `ReturnAngleFromRoadDirection_4F7940` gives the angle of the direction
/// and a car drives along its facing, so the step is `(sin, cos)` of it.
fn drive_step(direction: u8) -> (f32, f32) {
    let angle = super::traffic::arrows::angle_of_direction(direction).to_radians();
    (angle.sin(), angle.cos())
}

/// The arrow of the road at the point.
fn self_road_arrow(map: &GmpMap, x: f32, y: f32) -> Option<u8> {
    // The arrows of the block the point stands on.
    let (level, block) = map.highest_block_at(x.floor() as i32, y.floor() as i32)?;
    let _ = level;
    if block.block_type() != BlockType::Road {
        return None;
    }
    let arrows = block.arrows;
    if arrows == 0 {
        return None;
    }
    // The first arrow of the block.
    Some(
        [
            super::traffic::arrows::ROAD_UP,
            super::traffic::arrows::ROAD_DOWN,
            super::traffic::arrows::ROAD_RIGHT,
            super::traffic::arrows::ROAD_LEFT,
        ]
        .into_iter()
        .find(|arrow| arrows & super::traffic::arrows::arrow_bit_for_direction(*arrow) != 0)
        .unwrap_or(super::traffic::arrows::ROAD_UP),
    )
}
