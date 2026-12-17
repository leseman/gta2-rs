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
    let mut spawned: Option<(f32, f32)> = None;
    for _ in 0..300 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if let Some(bus) = renderer
            .parked_cars
            .iter()
            .find(|car| car.model == crate::cars::models::BUS)
        {
            spawned = Some((bus.x, bus.y));
            break;
        }
    }
    let (x, y) = spawned.expect("the bus appeared");
    let stop = renderer.bus_stops()[0];
    assert_eq!(y, stop.y, "the bus drives along the road");
    assert!(
        x > stop.x,
        "the bus appears east of the marker and drives to it: {x} > {}",
        stop.x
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
    let mut bus_ever = 0;
    let mut bus_ticks = 0;
    for tick in 0..3_000 {
        renderer.tick_world(&map, 1.0 / 30.0, false);
        let phase = renderer.transport_phase();
        if phase != 0 {
            phases.insert(phase);
        }
        let bus = renderer
            .parked_cars
            .iter()
            .find(|car| car.model == crate::cars::models::BUS);
        if let Some(bus) = bus {
            bus_ticks += 1;
            if tick % 250 == 0 {
                eprintln!(
                    "tick {tick}: bus at ({:.1},{:.1}) phase {phase}",
                    bus.x, bus.y
                );
            }
        } else if bus_ticks == 0 && tick % 250 == 0 {
            eprintln!(
                "tick {tick}: no bus, phase {phase}, stops {}",
                renderer.bus_stops().len()
            );
        }
        if bus.is_some() {
            bus_ever += 1;
        }
    }

    // The bus ran its stop sequence, and the world is still in one piece.
    assert!(!phases.is_empty(), "the bus served the stop of the level");
}
