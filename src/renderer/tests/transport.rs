//! The tests of the bus stops and of the bus that serves them.

use super::common::*;
use crate::map::{GmpMap, GmpZone};
use crate::renderer::traffic::arrows::BLOCK_ARROW_LEFT;
use crate::renderer::MapRenderer;
use crate::renderer::{PlayerInput, GAME_TICK};

/// A map with a road and a bus stop on the pavement next to it.
///
/// The road runs along y = 121 with its blocks on the level 1, and the
/// pavement next to it reaches the same level, the way the maps build their
/// streets: the bus stop stands on the pavement beside the road.
fn bus_map() -> (GmpMap, GmpZone) {
    use crate::map::{BlockInfo, Column};
    let road = BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: BLOCK_ARROW_LEFT,
        slope_type: 1, // a road
    };
    let pavement = BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: 0,
        slope_type: 2, // pavement
    };
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    for y in 0..256 {
        for x in 0..256 {
            let ids = if y == 121 {
                vec![1, 2] // pavement below, road above
            } else {
                vec![1, 1] // two pavement blocks
            };
            columns[y as usize * 256 + x as usize] = Some(Column {
                height: 2,
                offset: 0,
                block_ids: ids,
            });
        }
    }
    let map = GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks: vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            pavement,
            road,
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: vec![crate::map::ZoneInfo::default()],
    };
    let zone = GmpZone {
        zone_type: crate::map::BUS_STOP_ZONE_TYPE,
        x: 128,
        y: 120,
        w: 1,
        h: 1,
        name: "bus_test".to_string(),
    };
    let mut map = map;
    map.zones.push(zone.clone());
    (map, zone)
}

/// The bus stops of the level are the markers on the road next to the
/// pavement.
///
/// `PublicTransport::SetupTrainAndBusStops_576890` puts the marker one tile
/// north of the zone when the block there is a road.
#[test]
fn the_bus_stops_are_the_markers_on_the_road() {
    let (map, zone) = bus_map();
    let mut renderer = test_renderer();
    renderer.set_bus_stops(std::slice::from_ref(&zone), &map);
    let stops = renderer.bus_stops();
    assert_eq!(stops.len(), 1, "the zone gives one marker");
    // The road of the map runs along y = 121, so the marker is one tile
    // south of the zone at y = 120.
    assert_eq!((stops[0].x, stops[0].y), (128.5, 121.5), "the marker");
    assert!(
        (1..=4).contains(&stops[0].direction),
        "the marker has a road direction"
    );
}

/// A zone whose four sides have no road gets no marker.
#[test]
fn a_zone_without_a_road_gets_no_marker() {
    let mut map = walkable_flat_map();
    let zone = GmpZone {
        zone_type: crate::map::BUS_STOP_ZONE_TYPE,
        x: 128,
        y: 128,
        w: 1,
        h: 1,
        name: "bus_test".to_string(),
    };
    map.zones.push(zone.clone());
    let mut renderer = test_renderer();
    renderer.set_bus_stops(std::slice::from_ref(&zone), &map);
    assert!(
        renderer.bus_stops().is_empty(),
        "no road: no marker, so no bus comes"
    );
}

/// The bus appears at a bus stop the player can see, halts there and drives
/// on again (`PublicTransport::BusesService_5793A0`).
#[test]
fn the_bus_halts_at_a_stop_and_drives_on() {
    let (map, zone) = bus_map();
    let mut renderer = test_renderer();
    renderer.screen_rect = ped_screen();
    renderer.set_bus_stops(std::slice::from_ref(&zone), &map);
    // The player stands at the bus stop, so the bus comes.
    renderer.set_player(128.5, 119.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The bus takes a little while to appear: the engine waits for a stop on
    // the screen and then spawns the car.  The phases of the engine are 12
    // (halt), 5 (the doors open), 13 (the customers get in), 9 (the doors
    // close), 14 (drive on) and 0 (driving).
    let mut phases: Vec<u8> = Vec::new();
    for _ in 0..600 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let phase = renderer.transport_phase();
        if phases.last() != Some(&phase) {
            phases.push(phase);
        }
        if phases.last() == Some(&0) && phases.len() > 1 {
            break;
        }
    }
    // The bus appeared and ran its stop sequence: halt, doors open,
    // boarding, doors close, drive on.
    assert!(
        phases.len() >= 4,
        "the bus stops at the bus stop: {phases:?}"
    );
    // The bus drives on after the customers got in: it is a car of the
    // traffic, so the traffic of the level keeps it and the bus is not gone
    // (`PublicTransport::BusesService_5793A0`, the bus is only gone when
    // nobody has seen it for two hundred ticks).
    let buses: Vec<&crate::renderer::traffic::ParkedCarSprite> = renderer
        .parked_cars
        .iter()
        .filter(|car| car.model == crate::cars::models::BUS)
        .collect();
    assert_eq!(buses.len(), 1, "the bus drives on after the stop");
    assert_eq!(
        renderer.transport_phase(),
        0,
        "the bus drives again: {phases:?}"
    );
}

/// A pedestrian that stands at a bus stop becomes a customer and waits for
/// the bus (`Ped::EnterPublicTransport_45EE70`).
#[test]
fn a_ped_at_a_bus_stop_waits_for_the_bus() {
    let (map, zone) = bus_map();
    let mut renderer = test_renderer_with_sty();
    renderer.screen_rect = ped_screen();
    renderer.set_bus_stops(std::slice::from_ref(&zone), &map);
    // The player stands at the bus stop, so the bus comes.
    renderer.set_player(128.5, 119.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    // A few pedestrians walk at the stop.
    for index in 0..4 {
        renderer.spawn_pedestrian(&map, 128.5 + 0.1 * index as f32, 120.5, 2.0, 0.0);
    }

    // The peds decide to take the bus: a roll in ten, and the stop has to be
    // on the screen.  Many peds and many ticks give it its chance.
    let mut customer = false;
    for _ in 0..200 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer
            .peds
            .iter()
            .any(|ped| ped.kind == crate::renderer::peds::PedKind::BusCustomer)
        {
            customer = true;
            break;
        }
    }
    assert!(customer, "a ped at the bus stop becomes a customer");
}

/// The bus drives on and on, and nothing explodes.
///
/// The bus is the bus of the level while `PublicTransport::mBus` points at
/// its car: the traffic does not recycle it, the cars around it come and go
/// and its own position in the list of the cars shifts with them.  A long
/// run with the player walking towards the stop catches a stale index.
#[test]
fn the_bus_drives_on_and_on() {
    let (map, zone) = bus_map();
    let mut renderer = test_renderer();
    renderer.screen_rect = ped_screen();
    renderer.set_bus_stops(std::slice::from_ref(&zone), &map);
    // The player walks to the bus stop from the south: the facing 180 is
    // north, so the player walks towards the stop.
    renderer.set_player(
        128.5,
        130.5,
        2.0,
        180.0,
        jumping_player_sprites(),
        Some(&map),
    );

    let mut stopped = 0;
    for _ in 0..3_000 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.transport_phase() != 0 {
            stopped += 1;
        }
    }
    assert!(stopped > 0, "the bus stopped at the stop");
}

/// The bus stands in its own lane, never against the traffic.
///
/// `CarManager::SpawnBusAtValidRoadPosition_446FE0` walks the road to find
/// the place of the bus, and the road of the level carries the arrow of one
/// direction only, so the bus has to appear behind the marker and in the
/// lane that drives to it.
#[test]
fn the_bus_appears_in_its_own_lane() {
    let (map, zone) = bus_map();
    let mut renderer = test_renderer();
    renderer.screen_rect = ped_screen();
    renderer.set_bus_stops(std::slice::from_ref(&zone), &map);
    renderer.set_player(128.5, 119.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The road of the map runs from west to east (`BLOCK_ARROW_LEFT` is the
    // arrow "left", a car drives west on it), so the bus appears **east** of
    // the marker: the way it comes from.
    let mut spawned: Option<(f32, f32, f32)> = None;
    for _ in 0..300 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if let Some(bus) = renderer
            .parked_cars
            .iter()
            .find(|car| car.model == crate::cars::models::BUS)
        {
            spawned = Some((bus.x, bus.y, bus.z));
            break;
        }
    }
    let (x, y, z) = spawned.expect("the bus appeared");
    let stop = renderer.bus_stops()[0];
    assert_eq!(y, stop.y, "the bus drives along the road");
    assert!(
        x > stop.x,
        "the bus appears east of the marker and drives to it: {x} > {}",
        stop.x
    );
    // And it appeared **off the screen** (`SpawnBusAtValidRoadPosition_
    // 446FE0` walks back along the road until the tile is off the screen
    // and its rectangle invisible) - it drives into the view.
    assert!(
        !renderer.point_on_screen(x, y, z),
        "the bus appeared off-screen: ({x}, {y})"
    );
}

/// The bus of the real level drives for a long time without crashing.
///
/// The bus is the bus of the level while `PublicTransport::mBus` points at
/// its car, and the traffic around it comes and goes: a car that explodes
/// shifts the indices of the cars behind it and the place of the bus has to
/// follow.  A long run of the real map of Downtown catches what the little
/// road of the other tests cannot.
#[test]
fn the_bus_of_the_real_level_drives_for_a_long_time() {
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
    // The bus stop of `bus3` of Downtown is at (105, 48); the player stands
    // next to it, so the bus comes.
    let zone = map
        .zones
        .iter()
        .find(|zone| zone.zone_type == crate::map::BUS_STOP_ZONE_TYPE && zone.name == "bus3")
        .expect("bus3 of wil");
    let stop_zones: Vec<crate::map::GmpZone> = map
        .zones
        .iter()
        .filter(|zone| zone.zone_type == crate::map::BUS_STOP_ZONE_TYPE)
        .cloned()
        .collect();
    renderer.set_bus_stops(&stop_zones, &map);
    renderer.set_player(
        zone.x as f32 + 1.5,
        zone.y as f32 - 2.5,
        2.0,
        90.0,
        jumping_player_sprites(),
        Some(&map),
    );

    let mut phases = std::collections::HashSet::new();
    for _ in 0..3_000 {
        renderer.tick_world(&map, 1.0 / 30.0, false);
        let phase = renderer.transport_phase();
        if phase != 0 {
            phases.insert(phase);
        }
    }

    // The bus ran its stop sequence, and the world is still in one piece.
    assert!(!phases.is_empty(), "the bus served the stop of the level");
}

/// A zone of a train station, for the station tests.
fn station_zone(zone_type: u8, x: u8, y: u8, name: &str) -> GmpZone {
    GmpZone {
        zone_type,
        x,
        y,
        w: 1,
        h: 1,
        name: name.to_string(),
    }
}

/// The stations of the level are the platform zones named `trak<N><M>`, with
/// the entry, exit and stop zones of the same prefix, in the ring of their
/// track (`PublicTransport::SetupTrainAndBusStops_5794B0`,
/// `InitTrainStations_579440`, `InitStationsLinkedList_5793E0`).
#[test]
fn train_stations_form_the_rings_of_their_tracks() {
    use crate::map::{
        TRAIN_STATION_ENTRY_ZONE_TYPE, TRAIN_STATION_EXIT_ZONE_TYPE,
        TRAIN_STATION_PLATFORM_ZONE_TYPE, TRAIN_STATION_STOP_ZONE_TYPE,
    };
    // Two tracks of two stations, deliberately unordered in the map.
    let mut zones = Vec::new();
    for (prefix, x) in [
        ("trak10", 30u8),
        ("trak00", 0),
        ("trak11", 40),
        ("trak01", 10),
    ] {
        zones.push(GmpZone {
            zone_type: TRAIN_STATION_PLATFORM_ZONE_TYPE,
            x,
            y: 20,
            w: 2,
            h: 3,
            name: format!("{prefix}platform"),
        });
        zones.push(station_zone(
            TRAIN_STATION_ENTRY_ZONE_TYPE,
            x,
            10,
            &format!("{prefix}entry"),
        ));
        zones.push(station_zone(
            TRAIN_STATION_EXIT_ZONE_TYPE,
            x,
            30,
            &format!("{prefix}exit"),
        ));
        zones.push(station_zone(
            TRAIN_STATION_STOP_ZONE_TYPE,
            x,
            25,
            &format!("{prefix}stop"),
        ));
    }
    // The script gives `trak00` a train of two coaches and a boxcar.
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 1, 3, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 3,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];

    let mut renderer = test_renderer();
    renderer.set_train_stations(&zones, &configs, &strings);
    let stations = renderer.transport.train_stations();

    assert_eq!(stations.len(), 4, "the stations of the level");
    let order: Vec<&str> = stations.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        order,
        [
            "trak00platform",
            "trak01platform",
            "trak10platform",
            "trak11platform"
        ],
        "in track and slot order"
    );
    // The ring of every track: the next station, the last back to the first.
    assert_eq!(stations[0].next, 1, "trak00 then trak01");
    assert_eq!(stations[1].next, 0, "trak01 back to trak00");
    assert_eq!(stations[2].next, 3, "trak10 then trak11");
    assert_eq!(stations[3].next, 2, "trak11 back to trak10");
    // Every station found its entry, exit and stop zones.
    assert!(
        stations.iter().all(|s| s.is_complete()),
        "complete stations"
    );
    assert_eq!(
        stations[0].stop_position(),
        Some((0.5, 25.5)),
        "the stop tile of trak00"
    );
    // The wagons of the script, and an empty train where the script is silent.
    assert_eq!(stations[0].wagon_count, 3, "the train of trak00");
    assert_eq!(
        stations[0].wagons[..3],
        [1, 1, 3],
        "coaches, then the boxcar"
    );
    assert_eq!(stations[1].wagon_count, 0, "no train for trak01 yet");
}

/// A station without one of its zones is kept incomplete: the engine finds
/// the zones by name and refuses the train of such a station later.
#[test]
fn a_station_without_its_zones_is_incomplete() {
    use crate::map::{
        TRAIN_STATION_ENTRY_ZONE_TYPE, TRAIN_STATION_PLATFORM_ZONE_TYPE,
        TRAIN_STATION_STOP_ZONE_TYPE,
    };
    let zones = vec![
        GmpZone {
            zone_type: TRAIN_STATION_PLATFORM_ZONE_TYPE,
            x: 5,
            y: 6,
            w: 2,
            h: 2,
            name: "trak20platform".to_string(),
        },
        station_zone(TRAIN_STATION_ENTRY_ZONE_TYPE, 5, 4, "trak20entry"),
        station_zone(TRAIN_STATION_STOP_ZONE_TYPE, 5, 7, "trak20stop"),
        // No exit zone.
    ];
    let mut renderer = test_renderer();
    renderer.set_train_stations(&zones, &[], &[]);
    let stations = renderer.transport.train_stations();
    assert_eq!(stations.len(), 1, "the station is kept");
    assert_eq!(stations[0].track, 2);
    assert_eq!(stations[0].slot, 0);
    assert!(stations[0].entry.is_some(), "the entry is found");
    assert!(stations[0].stop.is_some(), "the stop is found");
    assert!(stations[0].exit.is_none(), "the exit is missing");
    assert!(!stations[0].is_complete(), "the station is incomplete");
    assert_eq!(
        stations[0].next, 0,
        "a ring of one station points at itself"
    );
}

/// The stations of `wil`: two tracks of four stations, every one of them
/// complete, in the ring of its track.
#[test]
fn wil_has_eight_complete_train_stations_in_two_rings() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let mut renderer = test_renderer();
    renderer.set_train_stations(&map.zones, &[], &[]);
    let stations = renderer.transport.train_stations();

    assert_eq!(stations.len(), 8, "wil: the train stations");
    for track in [0u8, 1] {
        let names: Vec<&str> = stations
            .iter()
            .filter(|s| s.track == track)
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names.len(), 4, "wil track {track}: the stations");
        assert!(
            stations
                .iter()
                .filter(|s| s.track == track)
                .all(|s| s.is_complete()),
            "wil track {track}: complete"
        );
    }
    // The ring of track 0 runs through its stations in slot order and back.
    let trak00 = stations
        .iter()
        .position(|s| s.name == "trak00platform")
        .expect("trak00");
    assert_eq!(
        stations[stations[trak00].next].name, "trak01platform",
        "trak00 is followed by trak01"
    );
    assert_eq!(
        stations[trak00].stop_position(),
        Some((99.5, 97.5)),
        "the stop tile of trak00"
    );
}

/// A straight railway along y = 25, with one station on it whose stop
/// tile is (20, 25): the green right arrow of the stop block lays the
/// wagons out to the west of the cab.
fn train_map() -> GmpMap {
    use crate::map::{BlockInfo, Column};
    let rail = BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 1,
        arrows: 0x02,  // green right
        slope_type: 3, // field: a railway block
    };
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    for x in 4..36 {
        columns[25 * 256 + x] = Some(Column {
            height: 1,
            offset: 0,
            block_ids: vec![1],
        });
        // The pavements beside the track, where the passengers get out.
        for y in [24usize, 26] {
            columns[y * 256 + x] = Some(Column {
                height: 1,
                offset: 0,
                block_ids: vec![2],
            });
        }
    }
    let mut map = GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks: vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            rail,
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 1,
                arrows: 0,
                slope_type: 2, // pavement
            },
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: vec![crate::map::ZoneInfo::default()],
    };
    map.zones = vec![
        GmpZone {
            zone_type: crate::map::TRAIN_STATION_PLATFORM_ZONE_TYPE,
            x: 18,
            y: 23,
            w: 2,
            h: 3,
            name: "trak00platform".to_string(),
        },
        station_zone(
            crate::map::TRAIN_STATION_ENTRY_ZONE_TYPE,
            18,
            25,
            "trak00entry",
        ),
        station_zone(
            crate::map::TRAIN_STATION_EXIT_ZONE_TYPE,
            22,
            25,
            "trak00exit",
        ),
        station_zone(
            crate::map::TRAIN_STATION_STOP_ZONE_TYPE,
            20,
            25,
            "trak00stop",
        ),
    ];
    map
}

/// A train spawns at its station: the cab on the stop tile and the wagons
/// in a row behind it along the track
/// (`SpawnTrainsFromStations_578860`, the green-right branch).
#[test]
fn a_train_spawns_at_its_station_with_its_wagons_behind_the_cab() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 2, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 2,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);

    let trains = renderer.transport.trains();
    assert_eq!(trains.len(), 1, "one train for the one station with wagons");
    let train = &trains[0];
    assert_eq!(train.carriages.len(), 3, "the cab and two wagons");
    assert_eq!(train.state, 2, "a spawned train stands (gear 2)");
    assert_eq!(
        train.stop_phase,
        crate::renderer::transport::train_phase::ARRIVED,
        "arrived at its station"
    );
    let (cab, coach, flatbed) = (
        &renderer.parked_cars[train.carriages[0]],
        &renderer.parked_cars[train.carriages[1]],
        &renderer.parked_cars[train.carriages[2]],
    );
    assert_eq!(cab.model, crate::cars::models::TRAINCAB);
    assert_eq!((cab.x, cab.y), (20.0, 25.5), "the cab on the stop tile");
    assert_eq!(cab.rotation, 90.0, "the cab faces along the green right");
    assert_eq!(coach.model, crate::cars::models::TRAIN, "a passenger coach");
    assert_eq!(
        (coach.x, coach.y),
        (16.0, 25.5),
        "four tiles behind the cab"
    );
    assert_eq!(
        flatbed.model,
        crate::cars::models::TRAINFB,
        "a freight wagon"
    );
    assert_eq!((flatbed.x, flatbed.y), (12.0, 25.5));
}

/// The trains of `wil` spawn at the stations the script gives wagons and
/// drive their rings: after some hundreds of ticks every car of a train
/// is still on the railway, behind the one ahead of it.
#[test]
fn the_trains_of_wil_drive_their_rings() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).expect("wil.scr");
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let mut renderer = test_renderer();
    renderer.set_train_stations(&map.zones, &scr.train_stations(), &scr.strings());
    renderer.spawn_trains(&map);

    let trains = renderer.transport.trains();
    assert_eq!(trains.len(), 2, "wil: the stations with a train");
    assert!(
        trains.iter().all(|train| train.carriages.len() == 4),
        "wil: the cab and three coaches a train"
    );
    let starts: Vec<(f32, f32)> = trains
        .iter()
        .map(|train| {
            let cab = &renderer.parked_cars[train.carriages[0]];
            (cab.x, cab.y)
        })
        .collect();

    // The trains dwell at their spawn stations (the stop sequence), and
    // the platform of a boarding train is seen in state 2 on the way.
    let mut boarding_seen = false;
    for _ in 0..400 {
        renderer.service_trains(&map);
        if renderer
            .transport
            .train_stations()
            .iter()
            .any(|station| station.platform_state == 2)
        {
            boarding_seen = true;
        }
    }
    assert!(boarding_seen, "a train opened its doors for passengers");

    let trains = renderer.transport.trains();
    for (train, start) in trains.iter().zip(&starts) {
        assert!(train.speed <= 0.1, "never above cruise: {}", train.speed);
        let cab = &renderer.parked_cars[train.carriages[0]];
        let moved = ((cab.x - start.0).powi(2) + (cab.y - start.1).powi(2)).sqrt();
        assert!(
            moved > 2.0,
            "the cab left its spawn station and drove {moved} tiles"
        );
        for &carriage in &train.carriages {
            let car = &renderer.parked_cars[carriage];
            assert!(
                map.find_railway_at(car.x.floor() as i32, car.y.floor() as i32)
                    .is_some(),
                "{} at ({}, {}) is on the railway",
                car.model,
                car.x,
                car.y
            );
        }
    }
}

/// The stop sequence of a train at its station
/// (`PublicTransport::PublicTransportService_57A7A0`): the doors open,
/// the platform runs through its states, and the train departs to the
/// next station of its ring.
#[test]
fn a_train_stops_at_its_station_and_drives_on() {
    use crate::renderer::transport::train_phase;
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 2, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 2,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);

    let train = |renderer: &MapRenderer| renderer.transport.trains()[0].clone();
    let cab_x = |renderer: &MapRenderer| {
        let train = &renderer.transport.trains()[0];
        renderer.parked_cars[train.carriages[0]].x
    };

    // Spawned arrived: the first tick stops it and opens the doors of
    // the coach behind the cab.
    renderer.service_trains(&map);
    assert_eq!(train(&renderer).stop_phase, train_phase::DOORS_OPEN);
    assert_eq!(train(&renderer).state, 2, "standing at the platform");
    let coach = renderer.transport.trains()[0].carriages[1];
    assert!(
        renderer.parked_cars[coach].doors.is_active(0),
        "the doors of the coach open"
    );
    let flatbed = renderer.transport.trains()[0].carriages[2];
    assert!(
        !renderer.parked_cars[flatbed].doors.is_starting_to_open(0),
        "the freight wagon is no passenger coach"
    );

    // The platform state runs 4 (arrived) then 2 (boarding).
    let mut ticks = 0;
    while renderer.transport.train_stations()[0].platform_state != 2 && ticks < 100 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert_eq!(
        renderer.transport.train_stations()[0].platform_state,
        2,
        "the passengers get in after {ticks} ticks"
    );
    assert_eq!(cab_x(&renderer), 20.0, "the cab holds at the stop tile");

    // Then the doors close (platform state 3) and the train departs.
    let mut ticks = 0;
    while renderer.transport.train_stations()[0].platform_state != 3 && ticks < 200 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert_eq!(
        renderer.transport.train_stations()[0].platform_state,
        3,
        "the doors close after {ticks} ticks"
    );

    // Departing: past the exit tile the train is in approach again, in
    // gear 4 climbing to cruise, its station the ring's next (itself).
    let mut ticks = 0;
    while train(&renderer).stop_phase != train_phase::APPROACH && ticks < 400 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert_eq!(
        train(&renderer).stop_phase,
        train_phase::APPROACH,
        "departed after {ticks} ticks"
    );
    assert!(
        cab_x(&renderer) > 22.0,
        "past the exit tile: {}",
        cab_x(&renderer)
    );
    assert_eq!(train(&renderer).station, 0, "one station ring: itself next");
    assert_eq!(
        renderer.transport.train_stations()[0].platform_state,
        1,
        "the platform is idle again"
    );
}

/// The gears of a train (`Train::IncrementState` / `DecrementState` /
/// `Stop`): passing through gear 2 turns the train around by swapping
/// the cab with the tail carriage.
#[test]
fn the_gears_of_a_train_turn_it_around_through_gear_two() {
    use crate::renderer::transport::Train;
    let mut train = Train {
        carriages: vec![10, 11, 12, 13],
        state: 5,
        speed: 0.0,
        station: 0,
        stop_phase: 0,
        wait_timer: 0,
        passenger_timer: 0,
        horn_cooldown: 0,
    };
    // Down: 5 -> 4 -> 3 -> 2, then 2 -> 1 turns the train around.
    crate::renderer::transport::train_decrement_state(&mut train);
    assert_eq!(train.state, 4);
    crate::renderer::transport::train_decrement_state(&mut train);
    assert_eq!(train.state, 3);
    crate::renderer::transport::train_decrement_state(&mut train);
    assert_eq!(train.state, 2);
    assert_eq!(train.carriages, [10, 11, 12, 13], "no turn yet");
    crate::renderer::transport::train_decrement_state(&mut train);
    assert_eq!(train.state, 1);
    assert_eq!(train.carriages, [13, 11, 12, 10], "the tail is the new cab");
    // Back up through 2 turns it around again.
    crate::renderer::transport::train_increment_state(&mut train);
    assert_eq!(train.state, 2);
    assert_eq!(
        train.carriages,
        [10, 11, 12, 13],
        "the cab is the cab again"
    );
    crate::renderer::transport::train_increment_state(&mut train);
    assert_eq!(train.state, 3);
    // Stop from a reverse gear turns it around and stands it in gear 2.
    train.state = 0;
    crate::renderer::transport::train_stop(&mut train);
    assert_eq!(train.state, 2);
    assert_eq!(train.carriages, [13, 11, 12, 10]);
}

/// The camera follows the player riding the train: while the player sits
/// in a car the game ticks the world without the ped update
/// (`MapRenderer::update_world`), so the follow of the car in
/// `drive_player_car` is the only camera move - a train coach must not
/// be skipped there.
#[test]
fn the_camera_follows_the_player_riding_the_train() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).expect("wil.scr");
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let mut renderer = test_renderer_with_sty();
    renderer.screen_rect = ped_screen();
    renderer.set_train_stations(&map.zones, &scr.train_stations(), &scr.strings());
    renderer.spawn_trains(&map);
    let coach = renderer.transport.trains()[0].carriages[1];
    let (cx, cy, cz) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y, car.z)
    };
    renderer.set_player(
        cx + 1.0,
        cy + 1.0,
        cz,
        270.0,
        jumping_player_sprites(),
        Some(&map),
    );
    assert_eq!(renderer.toggle_car(&map), Some(true), "the player gets in");
    // The ped walks to the door and climbs in (the ped update).
    let mut ticks = 0;
    while !renderer.player().is_some_and(|player| player.in_car()) && ticks < 300 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        ticks += 1;
    }
    assert!(
        renderer.player().is_some_and(|player| player.in_car()),
        "the player is in the coach after {ticks} ticks"
    );
    let start = (renderer.camera.center_x, renderer.camera.center_y);

    // In the car the game ticks the world only: the train departs and
    // the camera travels with the coach.
    for _ in 0..500 {
        renderer.update_world(&map, GAME_TICK);
    }
    let car = &renderer.parked_cars[coach];
    let travelled = ((car.x - start.0).powi(2) + (car.y - start.1).powi(2)).sqrt();
    assert!(travelled > 5.0, "the train drove {travelled} tiles");
    let off = ((renderer.camera.center_x - car.x).powi(2)
        + (renderer.camera.center_y - car.y).powi(2))
    .sqrt();
    assert!(
        off < 4.0,
        "the camera is at the coach ({off} tiles off), not at the station"
    );
    let player = renderer.player().expect("player");
    assert!(
        (player.x - car.x).abs() < 1e-4 && (player.y - car.y).abs() < 1e-4,
        "the passenger travels with the carriage"
    );
}

/// A pedestrian on the platform becomes a customer of the train on a roll
/// in ten (`Ped::EnterPublicTransport_45EE70`, `wait_for_train_29`).
#[test]
fn a_ped_on_the_platform_becomes_a_train_customer() {
    let map = train_map();
    let mut renderer = test_renderer_with_sty();
    renderer.screen_rect = ped_screen();
    renderer.set_player(20.5, 25.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    // The camera looks at the platform, so the station is on the screen.
    renderer.camera.center_x = 20.5;
    renderer.camera.center_y = 25.5;
    for index in 0..4 {
        let mut ped = test_ped(18.5 + 0.2 * index as f32, 24.5, 1.0, 0.0);
        ped.state = 7;
        ped.timer = 400;
        renderer.peds.push(ped);
    }

    let mut customer = false;
    for _ in 0..300 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer
            .peds
            .iter()
            .any(|ped| ped.kind == crate::renderer::peds::PedKind::TrainCustomer)
        {
            customer = true;
            break;
        }
    }
    assert!(customer, "a ped on the platform became a train customer");
}

/// A customer of the train walks to the door of the coach while the
/// train takes its passengers in (platform state 2) and gets in
/// (`Ped::WaitForTrain_46D030`, `enter_train_37`).
#[test]
fn a_train_customer_gets_in_at_the_coach_door() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);

    // Run to the boarding window (platform state 2).
    let mut ticks = 0;
    while renderer.transport.train_stations()[0].platform_state != 2 && ticks < 100 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert_eq!(
        renderer.transport.train_stations()[0].platform_state,
        2,
        "boarding after {ticks} ticks"
    );

    // A customer beside the coach gets in.  (The ped tick needs a player,
    // and the camera at the station so the ped is not despawned off
    // screen.)
    renderer.screen_rect = ped_screen();
    renderer.set_player(20.5, 25.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));
    renderer.camera.center_x = 20.5;
    renderer.camera.center_y = 25.5;
    let mut ped = test_ped(17.5, 24.5, 1.0, 90.0);
    ped.kind = crate::renderer::peds::PedKind::TrainCustomer;
    ped.train_station = Some(0);
    ped.state = 3;
    renderer.peds.push(ped);
    for _ in 0..150 {
        renderer.tick_peds(&map);
        renderer.service_trains(&map);
        if !renderer
            .peds
            .iter()
            .any(|ped| ped.kind == crate::renderer::peds::PedKind::TrainCustomer)
        {
            break;
        }
    }
    assert!(
        !renderer
            .peds
            .iter()
            .any(|ped| ped.kind == crate::renderer::peds::PedKind::TrainCustomer),
        "the customer got into the train"
    );
}

/// Passengers get out while the train stands at the platform
/// (`Train::UpdatePassengerAI_578390`): a leaver steps out at a coach
/// door with pavement and walks away.
#[test]
fn passengers_get_out_at_the_station() {
    let map = train_map();
    let mut renderer = test_renderer_with_sty();
    renderer.screen_rect = ped_screen();
    renderer.set_player(20.5, 25.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    // The camera follows the player, so the coach is on the screen.
    for _ in 0..3 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let before = renderer.peds.len();

    // Run into the passengers phase and a little further.
    let mut ticks = 0;
    while renderer.transport.train_stations()[0].platform_state != 2 && ticks < 100 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    for _ in 0..20 {
        renderer.service_trains(&map);
    }
    assert!(
        renderer.peds.len() > before,
        "a passenger got out: {} -> {} peds",
        before,
        renderer.peds.len()
    );
    let coach = renderer.transport.trains()[0].carriages[1];
    let (coach_x, coach_y) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y)
    };
    assert!(
        renderer.peds.iter().any(|ped| {
            ped.health == 50 && (ped.x - coach_x).powi(2) + (ped.y - coach_y).powi(2) < 4.0
        }),
        "the leaver stands by the coach at ({coach_x}, {coach_y})"
    );
}

/// The player rides a coach as a passenger (`enter_train_37`): he gets
/// in at the standing train, travels with it, cannot leave it while it
/// drives, and never drives it himself - a train cannot be hijacked.
#[test]
fn the_player_rides_the_coach_as_a_passenger() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    renderer.set_player(19.0, 24.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));
    let coach = renderer.transport.trains()[0].carriages[1];
    let cab = renderer.transport.trains()[0].carriages[0];
    assert!(
        renderer.parked_cars[coach].enterable,
        "a passenger coach can be entered"
    );
    assert!(
        !renderer.parked_cars[cab].enterable,
        "the cab cannot be entered: no hijacking"
    );

    // Get in while the train stands at the station.
    assert_eq!(renderer.toggle_car(&map), Some(true), "the player gets in");
    {
        let player = renderer.player().expect("player");
        assert!(player.in_car(), "in the coach");
        assert_eq!(player.car_index(), Some(coach));
    }
    // Get out again while it still stands.
    assert_eq!(
        renderer.toggle_car(&map),
        Some(false),
        "the player gets out"
    );
    assert!(
        !renderer.player().expect("player").in_car(),
        "out of the coach"
    );
    // Get in again and ride: the player travels with the carriage and
    // the coach is never driven by him.
    assert_eq!(
        renderer.toggle_car(&map),
        Some(true),
        "the player gets in again"
    );
    let mut ticks = 0;
    while renderer.transport.trains()[0].speed <= 0.09 && ticks < 600 {
        renderer.service_trains(&map);
        ticks += 1;
        let (player, car) = {
            let player = renderer.player().expect("player");
            let car = &renderer.parked_cars[coach];
            ((player.x, player.y), (car.x, car.y))
        };
        assert!(
            (player.0 - car.0).abs() < 1e-4 && (player.1 - car.1).abs() < 1e-4,
            "the passenger travels with the coach at tick {ticks}"
        );
    }
    assert!(
        renderer.transport.trains()[0].speed > 0.09,
        "the train reached its cruise after {ticks} ticks"
    );
    assert!(
        renderer.parked_cars[coach].physics.is_none(),
        "the coach was never driven by the player"
    );
    // While the train drives the player cannot leave it.
    assert_eq!(renderer.toggle_car(&map), None, "no leaving a moving train");
    assert!(renderer.player().expect("player").in_car(), "still riding");
}

/// A player paralyzed by the shock does not board the train: the
/// engine's electrocuted ped stands in `ped_state_2::electrocuted_27`
/// and does nothing (`Char::Update_54C1A0`), so it never reaches for a
/// door.  Climbing in would freeze the electrocution - the shock only
/// ticks on foot - and the player would lie jolting forever, never
/// taken to the hospital.
#[test]
fn a_paralyzed_player_does_not_board_the_train() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    renderer.set_player(19.0, 24.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));

    // The player is paralyzed by the shock (`electrocuted > 0`).
    if let Some(player) = renderer.player_mut() {
        player.electrocuted = 1;
        player.shock = 150;
    }
    // The enter key does nothing: the paralyzed player stays on foot.
    assert_eq!(
        renderer.toggle_car(&map),
        None,
        "a paralyzed player does not board"
    );
    assert!(
        !renderer.player().expect("player").in_car(),
        "the paralyzed player is still on foot"
    );
}

/// A moving train is not boarded (`Car::GetNearestFrontVehicle_445210`
/// returns a wagon only when the lead car stands): a player beside a
/// departing coach cannot climb in, even unhurt.
#[test]
fn a_moving_train_is_not_boarded() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    renderer.set_player(19.0, 24.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));

    // The train departs.
    let mut ticks = 0;
    while renderer.transport.trains()[0].speed <= 0.02 && ticks < 600 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert!(
        renderer.transport.trains()[0].speed > 0.02,
        "the train departed after {ticks} ticks"
    );

    // The player stands right beside the moving coach.
    let coach = renderer.transport.trains()[0].carriages[1];
    let (cx, cy, cz) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y, car.z)
    };
    renderer.set_player(cx + 1.0, cy, cz, 90.0, jumping_player_sprites(), Some(&map));

    // The enter key does nothing: a moving train is not boarded.
    assert_eq!(
        renderer.toggle_car(&map),
        None,
        "a moving train is not boarded"
    );
    assert!(
        !renderer.player().expect("player").in_car(),
        "the player is still on foot"
    );
}

/// A train that stands at its station makes no loop sound; driving, its
/// engine and its rolling friction sound
/// (`sound_obj::HandleTrainEngineSound_4140C0`,
/// `HandleTrainCabRollingFrictionSound_4143A0`).
#[test]
fn a_driving_train_sounds_its_engine_and_rolling() {
    let map = train_map();
    let mut renderer = test_renderer();
    renderer.set_player(28.0, 25.5, 1.0, 270.0, jumping_player_sprites(), Some(&map));
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);

    // Standing at the station: no loop sounds.
    for _ in 0..5 {
        renderer.service_trains(&map);
    }
    assert!(
        renderer.train_sounds().is_empty(),
        "a standing train is silent"
    );

    // Driving: the engine (10) and the rolling friction (11) sound, and
    // the cab honks at the player on the track ahead of it (20).
    let mut horn_seen = false;
    let mut ticks = 0;
    while renderer.transport.trains()[0].speed < 0.09 && ticks < 600 {
        renderer.service_trains(&map);
        ticks += 1;
        if renderer
            .take_train_one_shots()
            .iter()
            .any(|sound| sound.entry == crate::renderer::transport::TRAIN_HORN_ENTRY)
        {
            horn_seen = true;
        }
    }
    assert!(
        renderer.transport.trains()[0].speed > 0.09,
        "the train reached its cruise after {ticks} ticks"
    );
    let entries: Vec<u8> = renderer
        .train_sounds()
        .iter()
        .map(|sound| sound.entry)
        .collect();
    assert!(
        entries.contains(&crate::renderer::transport::TRAIN_ENGINE_ENTRY),
        "the engine loop sounds: {entries:?}"
    );
    assert!(
        entries.contains(&crate::renderer::transport::TRAIN_ROLLING_ENTRY),
        "the rolling friction sounds: {entries:?}"
    );
    assert!(
        renderer.train_sounds().iter().all(|sound| sound.volume > 0),
        "both loops are heard"
    );
    assert!(horn_seen, "the cab honked at the player on its track");
}

/// The announcer speaks when the train reaches the entry tile of its
/// station (139) and before it departs (140)
/// (`sound_obj::HandleTrainStationSound_414710`).
#[test]
fn the_announcer_speaks_at_the_entry_and_before_departure() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).expect("wil.scr");
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let mut renderer = test_renderer();
    renderer.set_train_stations(&map.zones, &scr.train_stations(), &scr.strings());
    renderer.spawn_trains(&map);
    // The player stands by the southern stations, within hearing of
    // their announcers.
    renderer.set_player(48.0, 232.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    let mut arriving = false;
    let mut departing = false;
    for _ in 0..4000 {
        // The player stands by the station the train drives to, within
        // hearing of its announcer.
        let station = renderer.transport.trains()[0].station;
        let (px, py) = {
            let platform = &renderer.transport.train_stations()[station].platform;
            (
                platform.x as f32 + platform.w as f32 / 2.0,
                platform.y as f32 + platform.h as f32 / 2.0,
            )
        };
        if let Some(player) = renderer.player_mut() {
            player.x = px;
            player.y = py;
        }
        renderer.service_trains(&map);
        for sound in renderer.take_train_one_shots() {
            if sound.entry == crate::renderer::transport::TRAIN_ARRIVING_ENTRY {
                arriving = true;
            }
            if sound.entry == crate::renderer::transport::TRAIN_DEPARTING_ENTRY {
                departing = true;
            }
        }
        if arriving && departing {
            break;
        }
    }
    assert!(departing, "the departing voice speaks before a departure");
    assert!(arriving, "the arriving voice speaks at an entry tile");
}

/// The player that tries to board the departing train stands on the
/// electrified tracks: the shock paralyzes them at the door of the car
/// (the bug report: they stayed on the tracks jolting and were never
/// taken to the hospital).
#[test]
fn the_player_boarding_the_departing_train_is_taken_to_the_hospital() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).expect("wil.scr");
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_train_stations(&map.zones, &scr.train_stations(), &scr.strings());
    renderer.spawn_trains(&map);

    // The player stands on an electrified tile of the tracks, right
    // beside an enterable coach of the train (the cab is locked): the
    // same check `MapRenderer::is_electrified` makes.
    let coach = renderer.transport.trains()[0]
        .carriages
        .iter()
        .copied()
        .find(|&index| renderer.parked_cars[index].enterable)
        .expect("the train has an enterable coach");
    let (cx, cy) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y)
    };
    let coach_z = renderer.parked_cars[coach].z;
    let spot = {
        let mut spot = None;
        // Scan the tiles around the coach for an electrified floor at the
        // height the player stands at - the same check
        // `MapRenderer::is_electrified` makes: the block under the point
        // at the ground height.
        for dy in -8..=8 {
            for dx in -8..=8 {
                let (px, py) = (cx + dx as f32, cy + dy as f32);
                let Some(z) = map.ground_z(px, py) else {
                    continue;
                };
                let Some(block) = map.block_under(px, py, z) else {
                    continue;
                };
                let tile = crate::renderer::face_tile(block.lid);
                if renderer.sty_file.tile_groups.group(tile)
                    == crate::renderer::electric::SPEC_ELECTRIFIED_GROUP
                {
                    spot = Some((px, py, z));
                    break;
                }
            }
            if spot.is_some() {
                break;
            }
        }
        spot
    };
    let Some((px, py, pz)) = spot else {
        panic!("no electrified tile near the coach (coach z {coach_z})");
    };
    renderer.set_player(px, py, pz, 0.0, jumping_player_sprites(), Some(&map));

    // The train departs; once it drives, the player presses the enter
    // key at the door of the coach.  The game loop switches between
    // `update_player` (on foot) and `update_world` (in a car) exactly
    // like `gameplay.rs` does.
    //
    // The player must not climb into the departing train: they are
    // paralyzed by the shock on the electrified tracks (and the train
    // drives), so the enter key does nothing.  They stay on the tracks,
    // the shock runs its course, and the hospital takes them.
    let mut attempted = false;
    let mut boarded = false;
    let mut died_at = None;
    let mut respawned_at = None;
    for tick in 0..1500 {
        if !attempted && renderer.transport.trains()[0].speed > 0.005 {
            attempted = true;
            renderer.toggle_car(&map);
        }
        if renderer.player().is_some_and(|p| p.in_car()) {
            boarded = true;
        }
        let in_car = renderer.player().is_some_and(|p| p.in_car());
        if in_car {
            renderer.update_world(&map, GAME_TICK);
        } else {
            renderer.update_player(crate::renderer::PlayerInput::default(), &map, GAME_TICK);
        }
        let player = renderer.player().expect("player");
        if died_at.is_none() && player.health == 0 {
            died_at = Some(tick);
        }
        if died_at.is_some() && player.health > 0 {
            respawned_at = Some(tick);
            break;
        }
    }
    assert!(
        !boarded,
        "the paralyzed player does not climb into the departing train"
    );
    let died_at = died_at.expect("the player on the electrified tracks dies");
    assert!(
        respawned_at.is_some(),
        "the hospital takes the player (died at {died_at})"
    );
}

/// The player that stands still on an electrified tile of the real `wil`
/// map is electrocuted, dies and the hospital takes them.
#[test]
fn the_player_still_on_the_wil_tracks_dies_and_respawns() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let mut renderer = test_renderer_with_sty();

    // Find a tile of the map whose floor is electrified (the group 5 of
    // the `SPEC` section of the style) and stand the player on it: the
    // same check `MapRenderer::is_electrified` makes - the block under
    // the point, at the height of the ground.
    let spot = {
        let mut spot = None;
        'outer: for y in (0..256).step_by(2) {
            for x in (0..256).step_by(2) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let Some(z) = map.ground_z(px, py) else {
                    continue;
                };
                let Some(block) = map.block_under(px, py, z) else {
                    continue;
                };
                let tile = crate::renderer::face_tile(block.lid);
                if renderer.sty_file.tile_groups.group(tile)
                    == crate::renderer::electric::SPEC_ELECTRIFIED_GROUP
                {
                    spot = Some((px, py, z));
                    break 'outer;
                }
            }
        }
        spot.expect("the map has an electrified tile")
    };
    renderer.set_player(
        spot.0,
        spot.1,
        spot.2,
        0.0,
        jumping_player_sprites(),
        Some(&map),
    );

    let mut died_at = None;
    let mut respawned_at = None;
    for tick in 0..600 {
        renderer.update_player(crate::renderer::PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player().expect("player");
        if died_at.is_none() && player.health == 0 {
            died_at = Some(tick);
        }
        if died_at.is_some() && player.health > 0 {
            respawned_at = Some(tick);
            break;
        }
    }
    let died_at = died_at.expect("the player standing on the electrified tile dies");
    assert!(
        respawned_at.is_some(),
        "the hospital takes the player (died at {died_at})"
    );
}

/// The cab of a train carries its headlight as a dynamic light
/// (`PublicTransport::SpawnTrainsFromStations_578860`:
/// `NewLight(94, 138, 2, 0xFF8000, 3, 255)` attached two tiles ahead of
/// the cab): orange, radius three tiles, full intensity, at the cab's
/// height.
#[test]
fn the_train_cab_carries_its_headlight() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);

    // One service of the trains puts the cab's headlight in the world.
    renderer.dynamic_lights.clear();
    renderer.service_trains(&map);
    assert_eq!(
        renderer.dynamic_lights.len(),
        1,
        "the cab carries one headlight"
    );
    let light = renderer.dynamic_lights[0];
    let cab = renderer.transport.trains()[0].carriages[0];
    let car = &renderer.parked_cars[cab];
    // The light sits two tiles ahead of the cab
    // (`Object::UpdateMovementAndEffects`), at its height.
    let (dx, dy) = crate::cars::physics::rotate_vector((0.0, 2.0), car.rotation);
    assert!(
        (light.x - (car.x + dx)).abs() < 1e-3 && (light.y - (car.y + dy)).abs() < 1e-3,
        "the headlight is two tiles ahead of the cab"
    );
    assert!(
        (light.z - car.z).abs() < 1e-3,
        "the headlight is at the cab's height"
    );
    // Orange (`0xFF8000` is `0xRRGGBB`), radius three tiles, full
    // intensity.
    assert!(
        (light.color[0] - 1.0).abs() < 1e-3
            && light.color[1] > 0.4
            && light.color[1] < 0.6
            && light.color[2] < 0.1,
        "the headlight is orange: {:?}",
        light.color
    );
    assert!(
        (light.radius - 3.0).abs() < 1e-3,
        "the headlight reaches three tiles"
    );
    assert!(
        (light.intensity - 1.0).abs() < 1e-3,
        "the headlight is at full intensity"
    );
}

/// The headlight shades the faces around it like any other light
/// (`LightGrid::SubmitLightsInArea` submits the dynamic lights with the
/// static ones): its orange at the cab, nothing beyond its radius.
#[test]
fn the_headlight_lights_the_faces() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    renderer.dynamic_lights.clear();
    renderer.service_trains(&map);
    let light = renderer.dynamic_lights[0];

    // At the headlight the light sum is its orange.
    let at = renderer.light_sum([light.x, light.y, light.z]);
    assert!(
        at[0] > 0.0,
        "the headlight lights the faces with its orange"
    );
    assert!(
        at[2] < at[0],
        "the headlight is orange, not white: {:?}",
        at
    );
    // Beyond its radius the headlight is nothing.
    let far = renderer.light_sum([light.x + 10.0, light.y, light.z]);
    assert!(
        far[0] < 1e-6 && far[1] < 1e-6 && far[2] < 1e-6,
        "beyond the radius the headlight is nothing: {:?}",
        far
    );
}

/// A crash that attaches a physics body to a carriage never moves the
/// train: `move_standing_cars` skips the cars of a train
/// (`Car::TrainUpdate` services them on the track) and `move_train`
/// clears the body.  On `ste` a traffic car stopped at the level
/// crossing shoved the departing cab west onto the opposite track, the
/// train (and the riding player) snapped onto the wrong track and then
/// off the railway, where it stalled forever.
#[test]
fn a_crash_physics_body_does_not_move_a_train_car() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    let cab = renderer.transport.trains()[0].carriages[0];
    let (cx, cy) = {
        let car = &renderer.parked_cars[cab];
        (car.x, car.y)
    };

    // A crash attaches a physics body moving across the track.
    let mut physics = test_car_physics();
    physics.place(cx, cy, 0.0);
    physics.linvel = (0.0, 0.5);
    renderer.parked_cars[cab].physics = Some(physics);

    // The standing cars are simulated: a train car is not one of them.
    renderer.move_standing_cars(&map);
    let car = &renderer.parked_cars[cab];
    assert!(
        (car.x - cx).abs() < 1e-4 && (car.y - cy).abs() < 1e-4,
        "the cab did not move off its place ({:.2},{:.2} -> {:.2},{:.2})",
        cx,
        cy,
        car.x,
        car.y
    );

    // And the train service drops the body again.
    renderer.service_trains(&map);
    assert!(
        renderer.parked_cars[cab].physics.is_none(),
        "no carriage of a train carries a physics body"
    );
}

/// A player that dies while riding is out of the coach at once
/// (`begin_death` clears the car, like `Car::KillContainedPeds`): the
/// train leaves without the corpse instead of dragging it along
/// (`service_trains` puts a riding player at his carriage).
#[test]
fn a_dead_passenger_is_not_dragged_by_the_train() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    let coach = renderer.transport.trains()[0].carriages[1];
    renderer.set_player(19.0, 24.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));
    assert_eq!(renderer.toggle_car(&map), Some(true), "the player gets in");
    assert!(renderer.player().expect("player").in_car(), "riding");

    // The player dies in the coach.
    renderer
        .player_mut()
        .expect("player")
        .begin_death(crate::renderer::peds::PedDeath::Charred, None);
    let player = renderer.player().expect("player");
    assert!(!player.in_car(), "the corpse is out of the coach");
    assert_eq!(player.car_index(), None, "no carriage carries the corpse");
    let (px, py) = (player.x, player.y);

    // The train departs: the corpse stays where it died.
    for _ in 0..300 {
        renderer.service_trains(&map);
    }
    let player = renderer.player().expect("player");
    assert!(
        (player.x - px).abs() < 1e-3 && (player.y - py).abs() < 1e-3,
        "the corpse was not dragged ({px},{py} -> {},{})",
        player.x,
        player.y
    );
}

/// A ped that is paralyzed while it climbs into a coach does not keep
/// being pinned to the door of the departing train: the transition is
/// given up at once (`service_player_car_transition`), so the shock runs
/// its course on the tracks and the hospital takes the player.
#[test]
fn a_paralyzed_ped_is_not_pinned_to_the_departing_trains_door() {
    use crate::renderer::player::{CarAnimState, CarTransition};

    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    let coach = renderer.transport.trains()[0].carriages[1];
    renderer.set_player(19.0, 24.5, 1.0, 90.0, jumping_player_sprites(), Some(&map));

    // The ped is climbing into the coach when the shock paralyzes it.
    if let Some(player) = renderer.player_mut() {
        player.car_transition = Some(CarTransition::Entering(CarAnimState::entering(
            coach, 0, false,
        )));
        player.electrocuted = 1;
    }
    renderer.service_player_car_transition(&map);
    let player = renderer.player().expect("player");
    assert!(
        player.car_transition.is_none(),
        "the boarding of the paralyzed ped is given up"
    );
    assert!(!player.in_car(), "the paralyzed ped did not get in");
}

/// The full `ste` world: the player rides the trak00 train north from
/// platform 1.  A traffic car stopped at the level crossing north of
/// the station used to attach a physics body to the cab, the standing
/// cars then shoved the cab west onto the opposite (southbound) track -
/// the whole train, and the riding player, snapped onto the wrong
/// track and off the railway, where the train stalled forever.
#[test]
fn the_player_rides_the_ste_train_to_the_next_station() {
    let data = std::fs::read(crate::test_data::data_file("ste.gmp")).expect("ste.gmp");
    let map = crate::map::parse_gmp(&data).expect("ste.gmp should parse");
    let scr_data = std::fs::read(crate::test_data::data_file("ste.scr")).expect("ste.scr");
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("ste.scr parses");
    let mut renderer = test_renderer_with_sty();
    // The style, the handling and the route graph of the level, like
    // `load_map` sets them, so the traffic of the crossing drives.
    let sty_data = std::fs::read(crate::test_data::data_file("ste.sty")).expect("ste.sty");
    renderer.sty_file =
        std::sync::Arc::new(crate::sty::StyFile::parse(&sty_data).expect("ste.sty parses"));
    if let Ok(gci_data) = std::fs::read(crate::test_data::data_file("nyc.gci")) {
        if let Ok(mut physics) = crate::cars::parse_gci(&gci_data) {
            crate::cars::convert_mass(&mut physics);
            renderer.set_model_physics(physics);
        }
    }
    if let Some(graph) = crate::map::parse_route_graph(&data) {
        renderer.set_route_graph(graph);
    }
    renderer.screen_rect = ped_screen();
    renderer.set_parked_cars(&scr.cars(), &map);
    renderer.set_train_stations(&map.zones, &scr.train_stations(), &scr.strings());
    renderer.spawn_trains(&map);

    let start_station = renderer.transport.trains()[0].station;
    let coach = renderer.transport.trains()[0].carriages[1];
    let (cx, cy, cz) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y, car.z)
    };
    renderer.set_player(
        cx + 1.0,
        cy + 1.0,
        cz,
        270.0,
        jumping_player_sprites(),
        Some(&map),
    );
    assert_eq!(renderer.toggle_car(&map), Some(true), "the player gets in");
    let mut ticks = 0;
    while !renderer.player().is_some_and(|player| player.in_car()) && ticks < 300 {
        renderer.update_player(crate::renderer::PlayerInput::default(), &map, GAME_TICK);
        ticks += 1;
    }
    assert!(
        renderer.player().is_some_and(|player| player.in_car()),
        "the player is in the coach after {ticks} ticks"
    );

    // The world runs with the player in the coach, traffic included:
    // the cab stays on its own track (tile x121 between the stop at
    // y122 and the exit at y106), no carriage grows a physics body, and
    // the player travels with his coach to the next station.
    let mut arrived = false;
    for tick in 0..3000 {
        renderer.update_world(&map, GAME_TICK);
        let train = &renderer.transport.trains()[0];
        for &carriage in &train.carriages {
            assert!(
                renderer.parked_cars[carriage].physics.is_none(),
                "carriage {carriage} grew a physics body at tick {tick}"
            );
        }
        let cab = &renderer.parked_cars[train.carriages[0]];
        if cab.y <= 122.0 && cab.y >= 106.0 {
            assert_eq!(
                cab.x.floor(),
                121.0,
                "the cab left its track at tick {tick}: ({:.2},{:.2})",
                cab.x,
                cab.y
            );
        }
        let car = &renderer.parked_cars[coach];
        let player = renderer.player().expect("player");
        assert!(
            (player.x - car.x).abs() < 1e-3 && (player.y - car.y).abs() < 1e-3,
            "the passenger travels with his coach at tick {tick}"
        );
        if train.station != start_station {
            arrived = true;
            break;
        }
    }
    assert!(
        arrived,
        "the train reached the next station (still at {start_station}, phase {})",
        renderer.transport.trains()[0].stop_phase
    );
}

/// A train runs a player standing on the tracks over: its gears are
/// slower than the shove band of an ordinary car, but a train does not
/// stop for anything, so the player is run over and dies on the spot
/// instead of being shoved along the track carriage after carriage.
#[test]
fn a_train_runs_over_a_player_on_the_tracks() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    // The train departs.
    let mut ticks = 0;
    while renderer.transport.trains()[0].speed <= 0.02 && ticks < 600 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert!(
        renderer.transport.trains()[0].speed > 0.02,
        "the train departed after {ticks} ticks"
    );
    // A player stands on the tracks, right where the cab is.
    let cab = renderer.transport.trains()[0].carriages[0];
    let (cx, cy, cz) = {
        let car = &renderer.parked_cars[cab];
        (car.x, car.y, car.z)
    };
    renderer.set_player(cx, cy, cz, 0.0, jumping_player_sprites(), Some(&map));
    // The train runs the player over.
    renderer.service_car_ped_impacts();
    let player = renderer.player().expect("player");
    assert!(
        player.is_dead(),
        "the train runs the player over instead of shoving them aside"
    );
}

/// A train with its doors closed is not boarded: once the doors are
/// closed and the train starts to depart the enter key does nothing for
/// it, so the player does not keep trying to enter the departing train.
#[test]
fn a_train_with_closed_doors_is_not_boarded() {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    let coach = renderer.transport.trains()[0].carriages[1];
    // The train stands at its station with the doors open; run the stop
    // machine until the doors close.
    let mut ticks = 0;
    while renderer.transport.train_doors_open(coach) && ticks < 500 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert!(
        !renderer.transport.train_doors_open(coach),
        "the doors closed after {ticks} ticks"
    );
    // The player stands beside the coach.
    let (cx, cy, cz) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y, car.z)
    };
    renderer.set_player(cx + 1.0, cy, cz, 90.0, jumping_player_sprites(), Some(&map));
    // The doors are closed: the enter key does nothing.
    assert_eq!(
        renderer.toggle_car(&map),
        None,
        "a train with closed doors is not boarded"
    );
}

/// A train standing at its station with the player seated in its coach:
/// the map, the renderer with the train spawned, and the player sitting in
/// the coach - the doors are open, the train stands.
fn train_with_the_player_seated() -> (GmpMap, MapRenderer, usize) {
    let map = train_map();
    let mut renderer = test_renderer();
    let configs = vec![crate::scr::ScrTrainStation {
        platform: 7,
        wagons: [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        wagon_count: 1,
    }];
    let strings = vec![(7i16, "trak00platform".to_string())];
    renderer.set_train_stations(&map.zones, &configs, &strings);
    renderer.spawn_trains(&map);
    let coach = renderer.transport.trains()[0].carriages[1];
    let (cx, cy, cz) = {
        let car = &renderer.parked_cars[coach];
        (car.x, car.y, car.z)
    };
    renderer.set_player(cx, cy, cz, 90.0, jumping_player_sprites(), Some(&map));
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(coach));
    (map, renderer, coach)
}

/// The player leaves a train only at a station, while its doors are open -
/// the same gate as boarding it.  A train that stands with its doors closed
/// (it departs, or it yields for another train mid-route) cannot be left:
/// the player stays aboard until the train reaches a station.  Riding a
/// train is no car for the radio, so the renderer reports the player as
/// riding a train (`MapRenderer::player_in_train`).
#[test]
fn the_player_leaves_the_train_only_at_a_station() {
    // At the station, with the doors open, the player leaves onto the
    // platform.
    let (map, mut renderer, coach) = train_with_the_player_seated();
    assert!(
        renderer.player_in_train(),
        "the player riding a train counts for the radio rules"
    );
    assert!(
        renderer.transport.train_doors_open(coach),
        "the train stands at its station with its doors open"
    );
    assert_eq!(
        renderer.toggle_car(&map),
        Some(false),
        "the player leaves the train at the station"
    );
    assert!(
        !renderer.player().is_some_and(|p| p.in_car()),
        "the player is off the train"
    );
    assert!(
        !renderer.player_in_train(),
        "off the train, the player no longer rides one"
    );

    // A train that stands with its doors closed cannot be left: the player
    // stays aboard.  The speed gate alone would let a train that yields
    // mid-route be left, so the closed door is what holds the player.
    let (map, mut renderer, coach) = train_with_the_player_seated();
    let mut ticks = 0;
    while renderer.transport.train_doors_open(coach) && ticks < 500 {
        renderer.service_trains(&map);
        ticks += 1;
    }
    assert!(
        !renderer.transport.train_doors_open(coach),
        "the train's doors closed after {ticks} ticks"
    );
    assert!(
        renderer.transport.train_car_speed(coach) < 0.005,
        "the train stands while its doors close, so it is the closed door that holds the player"
    );
    assert_eq!(
        renderer.toggle_car(&map),
        None,
        "a train with its doors closed is not left"
    );
    assert!(
        renderer.player().is_some_and(|p| p.in_car()),
        "the player stays aboard the train with its doors closed"
    );
}
