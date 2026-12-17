//! The tests of the bus stops and of the bus that serves them.

use super::common::*;
use crate::map::{GmpMap, GmpZone};
use crate::renderer::traffic::arrows::BLOCK_ARROW_LEFT;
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
