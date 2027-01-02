//! The tests of the map.

use super::*;

#[test]
fn test_face_tile_extraction() {
    // Tile number in bits 0-9
    assert_eq!(face_tile(0x0001), 1);
    assert_eq!(face_tile(0x03FF), 1023);
    assert_eq!(face_tile(0x0000), 0);
}

#[test]
fn test_block_type_decoding() {
    // The low two bits are the surface type; the rest is the slope index.
    assert_eq!(BlockType::from_slope_byte(0x00), BlockType::Air);
    assert_eq!(BlockType::from_slope_byte(0xFC), BlockType::Air);
    assert_eq!(BlockType::from_slope_byte(0x01), BlockType::Road);
    assert_eq!(BlockType::from_slope_byte(0xA9), BlockType::Road);
    assert_eq!(BlockType::from_slope_byte(0x02), BlockType::Pavement);
    assert_eq!(BlockType::from_slope_byte(0x03), BlockType::Field);

    assert_eq!(slope_bits(0xA9), 0xA8);
    assert_eq!(slope_bits(0x03), 0x00);
}

/// A railway block is a field block with a green arrow
/// (`Map_0x370::FindRailwayAtCoord_4E62D0`): the trains run on the blocks
/// the maps draw the rails on, and the green arrows on them are the
/// direction of the run.
#[test]
fn a_railway_block_is_a_field_block_with_a_green_arrow() {
    let block = |arrows: u8, slope_type: u8| BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows,
        slope_type,
    };
    // Field (3) with a green arrow (the low nibble): a railway block.
    assert!(block(0x04, 3).is_railway(), "field with green up");
    assert!(block(0x01, 3).is_railway(), "field with green left");
    // Field without an arrow, and field with only a red arrow (the high
    // nibble): no railway.
    assert!(!block(0x00, 3).is_railway(), "field without arrows");
    assert!(!block(0x40, 3).is_railway(), "field with a red arrow only");
    // A road with a green arrow is a road, not a railway.
    assert!(!block(0x04, 1).is_railway(), "road with green up");
    assert!(!block(0x04, 2).is_railway(), "pavement with green up");
}

/// `wil` ships its railways and its train stations in the map: 1360 tiles
/// of railway block, eight stations on two tracks, every station with its
/// platform, entry, exit and stop zones.
#[test]
fn wil_has_railway_blocks_and_train_station_zones() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    for zone_type in [
        TRAIN_STATION_PLATFORM_ZONE_TYPE,
        TRAIN_STATION_ENTRY_ZONE_TYPE,
        TRAIN_STATION_EXIT_ZONE_TYPE,
        TRAIN_STATION_STOP_ZONE_TYPE,
    ] {
        let count = map
            .zones
            .iter()
            .filter(|zone| zone.zone_type == zone_type)
            .count();
        assert_eq!(count, 8, "wil: the zones of the type {zone_type}");
    }

    // The placed railway tiles.
    let mut railway_tiles = 0usize;
    for column in map.columns.iter().flatten() {
        for block_id in &column.block_ids {
            if *block_id != 0
                && map
                    .blocks
                    .get(*block_id as usize)
                    .is_some_and(|block| block.is_railway())
            {
                railway_tiles += 1;
            }
        }
    }
    assert_eq!(railway_tiles, 1360, "wil: the tiles of the railway");

    // The stop tile of `trak00` is a railway tile, and its height is the
    // top of its block.
    let (level, block) = map.find_railway_at(99, 97).expect("the stop of trak00");
    assert!(block.is_railway(), "the stop tile is a railway block");
    let z = map
        .railway_z_at(99.5, 97.5)
        .expect("the height of the railway");
    assert!(
        z > level as f32 && z <= level as f32 + 1.0,
        "the height is the top of the block at level {level}: {z}"
    );
}

/// A little railway: east along y = 10 from x = 10 to the corner at
/// (14, 10), then north from there.
fn rail_map() -> GmpMap {
    let rail = |arrows: u8| BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 1,
        arrows,
        slope_type: 3, // field
    };
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    let mut put = |x: usize, y: usize, id: u16| {
        columns[y * 256 + x] = Some(Column {
            height: 1,
            offset: 0,
            block_ids: vec![id],
        });
    };
    for x in 10..14 {
        put(x, 10, 1); // east (green right)
    }
    for y in 8..11 {
        put(14, y, 2); // north (green up), the corner at (14, 10)
    }
    GmpMap {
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
            rail(0x02),
            rail(0x04),
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: vec![ZoneInfo::default()],
    }
}

/// Advancing along the railway follows the arrows block by block and
/// turns at the corner block (`AdvanceAlongRailway_4E6660`).
#[test]
fn advancing_along_the_railway_follows_the_arrows() {
    let map = rail_map();
    let (x, y, z, dir) = map
        .advance_along_railway(10.5, 10.5, 1.0, 3.5, false)
        .expect("on the railway");
    assert!(
        (x - 14.0).abs() < 1e-4 && (y - 10.5).abs() < 1e-4,
        "at ({x}, {y})"
    );
    assert_eq!(dir, ROAD_DIRECTION_RIGHT);
    assert!((z - 1.0).abs() < 1e-4, "the height of the rail: {z}");

    let (x, y, _, dir) = map
        .advance_along_railway(10.5, 10.5, 1.0, 5.0, false)
        .expect("on the railway");
    assert!(
        (x - 14.5).abs() < 1e-4 && (y - 9.5).abs() < 1e-4,
        "at ({x}, {y})"
    );
    assert_eq!(dir, ROAD_DIRECTION_UP, "turned at the corner");

    // No distance: the direction of the block here.
    let (x, y, _, dir) = map
        .advance_along_railway(10.5, 10.5, 1.0, 0.0, false)
        .expect("on the railway");
    assert_eq!((x, y, dir), (10.5, 10.5, ROAD_DIRECTION_RIGHT));
}

/// A cell outside the map draws the block of the edge column it clamps to
/// (`Map_0x370::GetBlockClamped`, reG2 `Source/map_0x370.cpp:821`), so the
/// void behind the last city sprites is filled with the edge block instead
/// of staying empty.
#[test]
fn the_block_outside_the_map_clamps_to_the_edge() {
    let map = rail_map();
    // The block at (10, 10) is a railway tile; `block_at` returns it.
    assert!(map.block_at(10, 10, 0).is_some(), "the block at (10, 10)");
    // Outside the map there is no block...
    assert!(map.block_at(-1, 10, 0).is_none(), "nothing west of the map");
    assert!(
        map.block_at(300, 10, 0).is_none(),
        "nothing east of the map"
    );
    // ...but the clamped lookup finds the edge column's block.  The rail map
    // has no block on its edge columns, so a far cell clamps to air; put a
    // block on the east edge column to see the fill.
    let mut map = map;
    map.columns[10 * 256 + 255] = Some(Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    // A cell east of the map clamps onto the east edge column and finds its
    // block - the void behind the last city sprites draws the edge block.
    assert!(
        map.block_at_clamped(300, 10, 0).is_some(),
        "a cell east clamps to the edge column's block"
    );
    assert_eq!(
        map.block_at_clamped(300, 10, 0).map(|b| b.lid),
        map.block_at(255, 10, 0).map(|b| b.lid),
        "the clamped cell draws the edge column's block"
    );
    // A cell west of the map clamps to x = 0, which is air here.
    assert!(
        map.block_at_clamped(-300, 10, 0).is_none(),
        "a cell west clamps to the west edge (air)"
    );
}

/// Driving back along the railway goes round the corner the way the
/// carriages of a train follow (`AdvanceAlongRailwayChecked_4E7190`):
/// south to the corner block, then west along the straight.
#[test]
fn advancing_backwards_rounds_the_corner() {
    let map = rail_map();
    let (x, y, _, dir) = map
        .advance_along_railway(14.5, 9.5, 1.0, 2.0, true)
        .expect("on the railway");
    assert!(
        (x - 13.5).abs() < 1e-4 && (y - 10.5).abs() < 1e-4,
        "at ({x}, {y})"
    );
    assert_eq!(dir, ROAD_DIRECTION_LEFT);
}

/// Off the railway, and past the end of the track, there is nowhere to
/// advance to.
#[test]
fn advancing_off_the_railway_fails() {
    let map = rail_map();
    assert!(
        map.advance_along_railway(20.5, 20.5, 1.0, 1.0, false)
            .is_none(),
        "no railway there"
    );
    assert!(
        map.advance_along_railway(14.5, 8.5, 1.0, 2.0, false)
            .is_none(),
        "the track ends at the north end"
    );
}

#[test]
fn test_partial_block_rects_match_engine() {
    const T: f32 = 3.0 / 8.0;
    const F: f32 = 5.0 / 8.0;
    // Slope index in bits 2-7; low two bits are the surface type.
    let cases = [
        (53u8, (0.0, T, 0.0, 1.0)), // partial left
        (54, (F, 1.0, 0.0, 1.0)),   // partial right
        (55, (0.0, 1.0, 0.0, T)),   // partial top
        (56, (0.0, 1.0, F, 1.0)),   // partial bottom
        (57, (0.0, T, 0.0, T)),     // partial top-left
        (58, (F, 1.0, 0.0, T)),     // partial top-right
        (59, (F, 1.0, F, 1.0)),     // partial bottom-right
        (60, (0.0, T, F, 1.0)),     // partial bottom-left
        (61, (T, F, T, F)),         // partial centre
    ];
    for (idx, rect) in cases {
        let slope_byte = (idx << 2) | 3; // field surface
        assert_eq!(partial_block_rect(slope_byte), Some(rect), "slope {idx}");
    }
    assert_eq!(partial_block_rect(0x00), None);
    assert_eq!(partial_block_rect(0xFC), None); // slope in block above
    assert_eq!(partial_block_rect(0xF8), None); // reserved
}

#[test]
fn test_face_flags() {
    // bits 10-15 all set: wall, bullet_wall, flat, flip, rotation=3
    let val = 0xFC00;
    assert!(face_wall(val));
    assert!(face_bullet_wall(val));
    assert!(face_flat(val));
    assert!(face_flip(val));
    assert_eq!(face_rotation(val), 3);

    let val2 = 0x0000;
    assert!(!face_wall(val2));
    assert!(!face_bullet_wall(val2));
    assert!(!face_flat(val2));
    assert!(!face_flip(val2));
    assert_eq!(face_rotation(val2), 0);

    // Bit 11 is the bullet wall, separate from bit 10's wall collision.
    assert!(face_wall(0x0400));
    assert!(!face_bullet_wall(0x0400));
    assert!(!face_wall(0x0800));
    assert!(face_bullet_wall(0x0800));
}

fn test_block(slope_type: u8) -> BlockInfo {
    BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type,
    }
}

/// A map whose columns are given as `(x, y, offset, block ids)`.
fn collision_map(columns: &[(i32, i32, u8, &[u16])], blocks: Vec<BlockInfo>) -> GmpMap {
    let mut cols = vec![None; 256 * 256];
    for &(x, y, offset, ids) in columns {
        cols[(y * 256 + x) as usize] = Some(Column {
            height: offset + ids.len() as u8,
            offset,
            block_ids: ids.to_vec(),
        });
    }
    GmpMap {
        base: vec![[0u16; 256]; 256],
        columns: cols,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    }
}

#[test]
fn collision_level_rounds_up_from_the_feet() {
    // Flat ground at level L has its top at L + 1: the block above is the
    // one that carries the wall faces.
    assert_eq!(collision_level(1.0), 1);
    assert_eq!(collision_level(2.0), 2);
    // A gradient slope puts the feet between levels; the block above the
    // slope is the one that can block.
    assert_eq!(collision_level(2.5), 3);
    assert_eq!(collision_level(1.875), 2);
    // Fixed-point rounding just under an integer must not select the
    // ground block itself.
    assert_eq!(collision_level(1.9999), 2);
}

#[test]
fn ground_z_near_refuses_to_climb_a_full_block() {
    // Level 0 pavement (top 1) with a level 1 field block (top 2) above.
    let map = collision_map(
        &[(10, 10, 0, &[1, 2])],
        vec![test_block(0), test_block(0x02), test_block(0x03)],
    );
    // From the pavement the roof is 1 tile up: too high to step onto.
    assert_eq!(map.ground_z_near(10.5, 10.5, 1.0), Some(1.0));
    // From just below the roof (a slope/kerb), it is reachable.
    assert_eq!(map.ground_z_near(10.5, 10.5, 1.6), Some(2.0));
    // The raw query still reports the roof.
    assert_eq!(map.ground_z(10.5, 10.5), Some(2.0));
}

#[test]
fn ground_z_near_rejects_columns_with_no_reachable_ground() {
    // A lone level 1 block has no lower surface.
    let map = collision_map(&[(10, 10, 1, &[1])], vec![test_block(0), test_block(0x03)]);
    assert_eq!(map.ground_z_near(10.5, 10.5, 1.0), None);
    assert_eq!(map.ground_z_near(10.5, 10.5, 1.6), Some(2.0));
}

#[test]
fn ground_z_near_respects_partial_block_footprints() {
    // Partial-left block (slope index 53): occupied x in [0, 3/8].
    let map = collision_map(
        &[(10, 10, 0, &[1])],
        vec![test_block(0), test_block(0xD7)], // 0xD4 | field surface
    );
    assert_eq!(map.ground_z_near(10.1, 10.5, 1.0), Some(1.0));
    assert_eq!(map.ground_z_near(10.8, 10.5, 1.0), None);
}

#[test]
fn wall_bit_blocks_a_crossed_cell_boundary() {
    // Cell (10,10) has a wall on its east face at level 1.
    let mut wall = test_block(0);
    wall.right = 0x0400;
    let map = collision_map(
        &[(10, 10, 0, &[1, 2]), (11, 10, 0, &[3])],
        vec![test_block(0), test_block(0x02), wall, test_block(0x02)],
    );
    // Standing on level 0 (top 1), the level 1 wall is at collision level 1.
    assert!(map.wall_blocks_move(10.5, 10.5, 11.5, 10.5, 1.0));
    // The same move at a height below the wall is not blocked by it.
    assert!(!map.wall_blocks_move(10.5, 10.5, 11.5, 10.5, 0.0));
    // Moving away from the wall is fine.
    assert!(!map.wall_blocks_move(10.5, 10.5, 9.5, 10.5, 1.0));
}

#[test]
fn wall_bit_on_the_neighbour_also_blocks() {
    // The wall may be stored on the tile behind the boundary.
    let mut wall = test_block(0);
    wall.left = 0x0400;
    let map = collision_map(
        &[(10, 10, 0, &[1, 2]), (11, 10, 0, &[3, 4])],
        vec![
            test_block(0),
            test_block(0x02),
            test_block(0),
            test_block(0x02),
            wall,
        ],
    );
    assert!(map.wall_blocks_move(10.5, 10.5, 11.5, 10.5, 1.0));
}

/// A slope's high-side face carries a wall bit to keep peds that are
/// *below* the slope out.  Walking *up* the slope must ignore it, or
/// every slope would be a dead end.
///
/// The engine's rule (`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130`):
/// for a slope whose gradient level is 0 - the top step, which reaches
/// the full height of its block - the step up is decided by the block
/// *above* the target, so the faces at the ped's current level do not
/// block it at all.
#[test]
fn walking_up_a_slope_ignores_the_wall_on_its_high_side() {
    // Slope index 4 = the upper half of a 2-step slope rising to the
    // south (0x13), with a wall on its south face.
    let mut slope = test_block(0x13);
    slope.bottom = 0x0400;
    // The placeholder block below the slope carries the same wall, which
    // is what keeps peds on the street out.
    let mut placeholder = test_block(0xFC);
    placeholder.bottom = 0x0400;
    let map = collision_map(
        &[(10, 10, 3, &[1, 2]), (10, 11, 4, &[3, 4])],
        vec![
            test_block(0),    // id 0 = air
            placeholder,      // level 3
            slope,            // level 4
            test_block(0x03), // level 4 of the cell south of it
            test_block(0x00), // level 5: the block the ped lands on
        ],
    );
    // The ped stands on the slope (its top edge is at z = 5) and walks
    // south onto the platform: allowed.
    assert!(!map.wall_blocks_move(10.5, 10.95, 10.5, 11.05, 4.975));
    // The wall bit is still there for everyone else: the same face blocks
    // a ped that is *below* the slope.
    assert!(map.wall_blocks_move(10.5, 10.95, 10.5, 11.05, 3.0));
}

/// The step up onto a platform is still blocked when the block *above* the
/// target has a wall on the face the ped would cross - that is the face
/// the engine checks in its step-up case.
#[test]
fn a_wall_on_the_target_still_blocks_the_step_up() {
    let mut slope = test_block(0x13);
    slope.bottom = 0x0400;
    // The block above the target: its north face is the one the ped
    // crosses when it walks south.
    let mut above = test_block(0x00);
    above.top = 0x0400;
    let map = collision_map(
        &[(10, 10, 3, &[1, 2]), (10, 11, 4, &[3, 4])],
        vec![
            test_block(0),
            test_block(0xFC),
            slope,
            test_block(0x03),
            above,
        ],
    );
    assert!(map.wall_blocks_move(10.5, 10.95, 10.5, 11.05, 4.975));
}

/// The wall on the target's *current* level does not block the step up:
/// the ped lands on the level above, so that face is below its new
/// position.  This is the `wil` platform at (166,119), whose level 5
/// field carries a wall on its south edge.
#[test]
fn a_wall_below_the_step_up_does_not_block_it() {
    let mut slope = test_block(0x13);
    slope.bottom = 0x0400;
    let mut field = test_block(0x03);
    field.top = 0x0400;
    let map = collision_map(
        &[(10, 10, 3, &[1, 2]), (10, 11, 4, &[3, 4])],
        vec![
            test_block(0),
            test_block(0xFC),
            slope,
            field,
            test_block(0x00),
        ],
    );
    assert!(!map.wall_blocks_move(10.5, 10.95, 10.5, 11.05, 4.975));
}

/// A slope that only reaches half the block height (the lower step) keeps
/// its high-side wall bit, exactly like the engine.
#[test]
fn the_lower_step_of_a_slope_keeps_its_wall() {
    // Slope index 3 = the lower half of a 2-step slope rising south.
    let mut slope = test_block(0x0F);
    slope.bottom = 0x0400;
    let map = collision_map(
        &[(10, 10, 3, &[1, 2]), (10, 11, 4, &[3, 4])],
        vec![
            test_block(0),
            test_block(0xFC),
            slope,
            test_block(0x03),
            test_block(0x00),
        ],
    );
    assert!(map.wall_blocks_move(10.5, 10.95, 10.5, 11.05, 4.975));
}

/// The top step of a slope steps up onto the platform next to it, even
/// when the platform has no level above it and the slope carries a wall
/// bit on its high side.
///
/// The engine's rule (`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130`):
/// the block *above* the target decides the step up.  When the target has
/// no level above it, the target itself has to be there and must not be
/// air - the slope's own high-side wall is below the ped's new position
/// and cannot block the move.
///
/// This is the ramp of the `lorne2h` bonus stage: the level 3 north
/// slope at (118,126) has a wall on its north face and the pavement at
/// (118,125) ends at level 3.
#[test]
fn the_top_step_of_a_slope_steps_up_onto_the_platform() {
    // Slope index 2 = the top step of a 2-step slope rising north
    // (0x0A), with a wall on its north face.
    let mut slope = test_block(0x0A);
    slope.top = 0x0400;
    // The cell west of the ramp, with a wall on its east face.
    let mut side = test_block(0x02);
    side.right = 0x0400;
    let map = collision_map(
        &[
            // The ramp: level 1 pavement, level 2 placeholder, level 3 slope.
            (10, 10, 1, &[1, 2, 3]),
            // The platform: level 3 pavement.
            (10, 9, 1, &[1, 2, 4]),
            // The cell west of the ramp.
            (9, 10, 1, &[1, 2, 5]),
        ],
        vec![
            test_block(0),    // id 0: air
            test_block(0x02), // id 1: the pavement at level 1
            test_block(0xFC), // id 2: the placeholder below the slope
            slope,            // id 3: the slope at level 3
            test_block(0x02), // id 4: the pavement at level 3 of the platform
            side,             // id 5: the cell west of the ramp
        ],
    );
    // The ped stands on the slope (its top edge is at z = 4) and walks
    // north onto the platform: allowed.
    assert!(!map.wall_blocks_move(10.5, 10.05, 10.5, 9.95, 3.975));
    // The wall bit of the slope's high side is only skipped for the step
    // up; a ped that walks into the side of the ramp is stopped by the
    // wall of the cell next to it.
    assert!(map.wall_blocks_move(9.5, 10.5, 10.5, 10.5, 3.5));
}

/// A step up onto a platform that has no level above it needs a target
/// to step onto: without one the ped would step into thin air.
#[test]
fn a_step_up_without_a_target_is_blocked() {
    // The same ramp, but the cell north of it is empty.
    let mut slope = test_block(0x0A);
    slope.top = 0x0400;
    let map = collision_map(
        &[(10, 10, 1, &[1, 2, 3])],
        vec![test_block(0), test_block(0x02), test_block(0xFC), slope],
    );
    assert!(map.wall_blocks_move(10.5, 10.05, 10.5, 9.95, 3.975));
}

/// The `lorne2h` bonus stage has a ramp that ends on the pavement of the
/// joint block: the player walks north from (118,126) to (118,125).
#[test]
fn the_ramp_of_the_bonus_stage_walks_up_to_the_pavement() {
    let data = std::fs::read(crate::test_data::data_file("lorne2h.gmp"))
        .expect("lorne2h.gmp should exist");
    let map = parse_gmp(&data).expect("lorne2h.gmp should parse");

    // The ramp at (118,126) is the top step of a north slope (0x0A) with
    // a wall on its north face, and the pavement at (118,125) has no
    // level above it.
    let slope = map
        .block_at(118, 126, 3)
        .expect("the ramp at (118,126) level 3");
    assert_eq!(slope.slope_type, 0x0A, "the ramp's slope byte");
    assert!(face_wall(slope.top), "the ramp's north face has a wall");
    assert!(
        !map.has_level(118, 125, 4),
        "the pavement at (118,125) ends at level 3"
    );

    // The player walks north over the ramp onto the pavement: allowed.
    assert!(!map.wall_blocks_move(118.5, 126.05, 118.5, 125.95, 3.975));
    // The pavement is one tile high: the ground there is at z = 4.
    assert_eq!(map.ground_z(118.5, 125.5), Some(4.0));
    // And the ramp itself is climbed from the south.
    assert!(!map.wall_blocks_move(118.5, 127.05, 118.5, 126.95, 3.475));
}

#[test]
fn diagonal_solid_halves_match_the_cut() {
    let block = |idx: u8, lid: u16| BlockInfo {
        lid,
        ..test_block((idx << 2) | 3)
    };
    // 45/49 solid south-east (u + v > 1).
    for idx in [45u8, 49] {
        let b = block(idx, if idx >= 49 { 0x3FF } else { 0 });
        assert!(!diagonal_solid_half(&b, 0.25, 0.25));
        assert!(diagonal_solid_half(&b, 0.75, 0.75));
    }
    // 46/50 solid south-west (u < v).
    for idx in [46u8, 50] {
        let b = block(idx, if idx >= 49 { 0x3FF } else { 0 });
        assert!(diagonal_solid_half(&b, 0.25, 0.75));
        assert!(!diagonal_solid_half(&b, 0.75, 0.25));
    }
    // 47/51 solid north-east (u > v).
    for idx in [47u8, 51] {
        let b = block(idx, if idx >= 49 { 0x3FF } else { 0 });
        assert!(diagonal_solid_half(&b, 0.75, 0.25));
        assert!(!diagonal_solid_half(&b, 0.25, 0.75));
    }
    // 48/52 solid north-west (u + v < 1).
    for idx in [48u8, 52] {
        let b = block(idx, if idx >= 49 { 0x3FF } else { 0 });
        assert!(diagonal_solid_half(&b, 0.25, 0.25));
        assert!(!diagonal_solid_half(&b, 0.75, 0.75));
    }
    // A four-sided triangular diagonal is a chamfer, not a diagonal wall.
    assert!(!diagonal_solid_half(&block(49, 0x1234), 0.75, 0.75));
}

#[test]
fn diagonal_wall_blocks_without_a_wall_bit() {
    // Diagonal wall (45) at level 1 with no wall bits at all.
    let mut diag = test_block(45 << 2 | 3);
    diag.left = 0;
    diag.right = 0;
    diag.top = 0;
    diag.bottom = 0;
    let map = collision_map(
        &[(10, 10, 0, &[1, 2]), (11, 10, 0, &[3])],
        vec![test_block(0), test_block(0x02), diag, test_block(0x02)],
    );
    // The south-east half of cell (10,10) is solid: a move from the
    // north-west half into it is blocked even though every wall bit is 0.
    assert!(!map.wall_blocks_move(10.2, 10.2, 10.4, 10.4, 1.0));
    assert!(map.wall_blocks_move(10.2, 10.2, 10.8, 10.8, 1.0));
}

#[test]
fn test_wil_uses_dmap_with_full_coverage() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp should exist");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    // The legacy CMAP chunk is truncated for large PC maps; the DMAP block
    // table for wil.gmp has 14298 distinct blocks.
    assert_eq!(map.blocks.len(), 14298, "should parse the DMAP block table");

    // Every ground cell must resolve to a column with a drawable lid,
    // otherwise the top-down view shows holes in the map.
    let mut cells = 0;
    let mut with_lid = 0;
    for col in map.columns.iter().flatten() {
        cells += 1;
        if col.block_ids.iter().any(|&b| {
            b != 0 && (b as usize) < map.blocks.len() && face_tile(map.blocks[b as usize].lid) > 0
        }) {
            with_lid += 1;
        }
    }
    assert_eq!(cells, 65535);
    assert_eq!(with_lid, cells, "every column needs a lid tile");
}

#[test]
fn test_parse_lorne2e_gmp() {
    let data = std::fs::read(crate::test_data::data_file("lorne2e.gmp"))
        .expect("lorne2e.gmp should exist");
    let map = parse_gmp(&data).expect("lorne2e.gmp should parse");

    // Map should be 256x256
    assert_eq!(map.base.len(), 256);
    assert_eq!(map.base[0].len(), 256);

    // Most ground cells should have columns (non-zero base entries)
    let nonzero_count: usize = map.base.iter().flatten().filter(|&&v| v != 0).count();
    assert!(
        nonzero_count > 60000,
        "Most of 65536 cells should have columns"
    );

    // Should have parsed some blocks
    assert!(
        !map.blocks.is_empty(),
        "Should have parsed block definitions"
    );

    // Column at (0,0) should have a stack of blocks
    if let Some(ref col) = map.columns[0] {
        assert!(col.height > 0);
        assert!(!col.block_ids.is_empty());
    }
}

#[test]
fn test_lght_chunk_parses_area_lights() {
    for (area, expected) in [("wil", 1982usize), ("ste", 1743), ("bil", 1646)] {
        let path = crate::test_data::data_file(&format!("{area}.gmp"));
        let data = std::fs::read(&path).expect("area gmp should exist");
        let map = parse_gmp(&data).expect("area gmp should parse");
        assert_eq!(map.lights.len(), expected, "{area}: LGHT light count");
        let first = map.lights[0];
        assert!(first.radius > 0.0, "{area}: light radius");
        assert!(first.intensity > 0.0, "{area}: light intensity");
        assert!(first.color.iter().any(|c| *c > 0.0), "{area}: light colour");
    }
}

#[test]
fn test_scr_lighting_matches_level_scripts() {
    let base = crate::test_data::data_dir();
    // (script, ambient, shading level)
    let cases = [
        ("wil", 0.30, 15),
        ("ste", 0.30, 20),
        ("bil", 0.30, 27),
        ("lorne2e", 0.80, 15),
        ("lorne2m", 0.80, 15),
        ("lorne2h", 0.80, 15),
        ("mike1e", 0.80, 15),
        ("mike1m", 0.80, 15),
        ("mike1h", 0.80, 15),
        ("mike2e", 0.30, 15),
        ("mike2m", 0.30, 15),
        ("mike2h", 0.30, 15),
    ];
    for (name, ambient, shading_level) in cases {
        let data = std::fs::read(base.join(format!("{name}.scr")))
            .unwrap_or_else(|e| panic!("{name}.scr: {e}"));
        let lighting =
            parse_scr_lighting(&data).unwrap_or_else(|| panic!("{name}.scr: no SET_AMBIENT"));
        assert!(
            (lighting.ambient - ambient).abs() < 0.01,
            "{name}: ambient {} != {ambient}",
            lighting.ambient
        );
        assert_eq!(
            lighting.shading_level, shading_level,
            "{name}: shading level"
        );
    }
}

#[test]
fn test_scr_player_starts_match_scripts() {
    let base = crate::test_data::data_dir();
    // (script, x, y, z, rotation) — z None means the 255.0 ground sentinel.
    let cases = [
        ("wil", 159.5, 139.5, Some(2.0), 45.0),
        ("ste", 113.5, 124.7, None, 0.25),
        ("bil", 44.5, 102.0, Some(2.0), 0.0),
        ("lorne2e", 125.0, 132.0, None, 0.25),
        ("lorne2m", 164.0, 203.0, None, 0.25),
        ("lorne2h", 117.5, 133.5, None, 0.25),
        ("mike1e", 99.5, 104.5, Some(3.0), 45.0),
        ("mike1m", 123.5, 83.5, Some(3.0), 45.0),
        ("mike1h", 75.5, 110.5, Some(3.0), 45.0),
        ("mike2e", 131.0, 193.5, Some(3.0), 45.0),
        ("mike2m", 136.5, 135.0, Some(4.0), 45.0),
        ("mike2h", 105.5, 121.0, Some(3.0), 45.0),
    ];
    for (name, x, y, z, rotation) in cases {
        let data = std::fs::read(base.join(format!("{name}.scr")))
            .unwrap_or_else(|e| panic!("{name}.scr: {e}"));
        let start =
            parse_scr_player_start(&data).unwrap_or_else(|| panic!("{name}.scr: no PLAYER_PED"));
        assert!((start.x - x).abs() < 1e-3, "{name}: x {}", start.x);
        assert!((start.y - y).abs() < 1e-3, "{name}: y {}", start.y);
        match (start.z, z) {
            (Some(a), Some(b)) => assert!((a - b).abs() < 1e-3, "{name}: z {a}"),
            (None, None) => {}
            (a, b) => panic!("{name}: z {a:?} != {b:?}"),
        }
        assert!(
            (start.rotation - rotation).abs() < 1e-3,
            "{name}: rotation {}",
            start.rotation
        );
        assert_eq!(start.remap, 25, "{name}: remap");
    }
}

#[test]
fn test_ground_z_at_area_player_starts() {
    let base = crate::test_data::data_dir();
    // All three area starts are on flat level-1 ground, so the walkable
    // surface is z = 2.0. ste uses the 255 sentinel and must resolve to
    // the same height.
    for (name, x, y) in [
        ("wil", 159.5, 139.5),
        ("ste", 113.5, 124.7),
        ("bil", 44.5, 102.0),
    ] {
        let data = std::fs::read(base.join(format!("{name}.gmp")))
            .unwrap_or_else(|e| panic!("{name}.gmp: {e}"));
        let map = parse_gmp(&data).expect("gmp should parse");
        let z = map
            .ground_z(x, y)
            .unwrap_or_else(|| panic!("{name}: no ground at ({x}, {y})"));
        assert!((z - 2.0).abs() < 1e-3, "{name}: ground z {z}");
    }
}

/// The `ZONE` chunk holds the variable-length zone records.
#[test]
fn the_zones_parse_from_the_area_gmp() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");
    assert_eq!(map.zones.len(), 175, "wil.gmp zone count");

    let types: std::collections::BTreeSet<u8> =
        map.zones.iter().map(|zone| zone.zone_type).collect();
    assert_eq!(types, [1, 2, 6, 7, 10, 11, 12, 13, 14, 15, 16, 20].into());

    // The first record is the `bus3` general-purpose zone; the first
    // navigation zone is the `road_yh2` information zone.
    let first = &map.zones[0];
    assert_eq!(first.zone_type, 7);
    assert_eq!((first.x, first.y, first.w, first.h), (105, 48, 1, 1));
    assert_eq!(first.name, "bus3");

    let nav = map.nav_zone_at(53, 169).expect("(53, 169) is navigable");
    assert_eq!(nav.zone_type, 10);
    assert_eq!((nav.x, nav.y, nav.w, nav.h), (53, 169, 4, 6));
    assert_eq!(nav.name, "road_yh2");
    assert!(nav.contains(53, 169));
    assert!(nav.contains(56, 174));
    assert!(!nav.contains(57, 169), "the right edge is exclusive");
    assert!(!nav.contains(53, 175), "the bottom edge is exclusive");
}

/// Only the navigation zones get a zone info record, and the records are
/// deduplicated by name (`do_process_loaded_zone_data_4E8E30`).
#[test]
fn the_zone_infos_are_deduplicated_by_name() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    let nav = map
        .zones
        .iter()
        .filter(|zone| matches!(zone.zone_type, 1 | 10 | 15))
        .count();
    let names: std::collections::BTreeSet<&str> = map
        .zones
        .iter()
        .filter(|zone| matches!(zone.zone_type, 1 | 10 | 15))
        .map(|zone| zone.name.as_str())
        .collect();
    assert_eq!(nav, 68, "wil.gmp navigation zones");
    assert_eq!(names.len(), 51, "wil.gmp distinct navigation names");
    // Record 0 is the default outside every navigation zone.
    assert_eq!(map.zone_infos.len(), names.len() + 1);
    assert_eq!(map.zone_info_indices.len(), map.zones.len());

    // The shared `road_yh2` zones point at the same record.
    let road: Vec<usize> = map
        .zones
        .iter()
        .enumerate()
        .filter(|(_, zone)| zone.name == "road_yh2")
        .map(|(index, _)| index)
        .collect();
    assert!(road.len() > 1, "wil.gmp has several road_yh2 zones");
    let info = map.zone_info_indices[road[0]];
    assert!(info > 0, "a navigation zone gets a real record");
    for index in road {
        assert_eq!(map.zone_info_indices[index], info, "shared record");
    }
    // Non-navigation zones never get one.
    for (index, zone) in map.zones.iter().enumerate() {
        if !matches!(zone.zone_type, 1 | 10 | 15) {
            assert_eq!(map.zone_info_indices[index], 0, "{}", zone.name);
        }
    }
}

/// `zone_info_at` picks the first navigation zone containing the point
/// and falls back to the default record elsewhere.
#[test]
fn the_zone_info_at_a_point_uses_the_navigation_zone() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    let zone = map
        .nav_zone_at(53, 169)
        .expect("(53, 169) is inside the first navigation zone");
    assert_eq!(zone.name, "road_yh2");
    let info = map.zone_info_at(53, 169);
    assert_eq!(info, ZoneInfo::default(), "no script has changed it yet");

    // A tile outside every navigation zone uses record 0.
    let outside = (0..256)
        .flat_map(|y| (0..256).map(move |x| (x, y)))
        .find(|&(x, y)| map.nav_zone_at(x, y).is_none())
        .expect("some tile is outside every zone");
    assert_eq!(map.zone_info_at(outside.0, outside.1), ZoneInfo::default());
}

/// `FindPavementBlockForCoord_4E4BB0` only accepts a pavement as the
/// topmost non-air block of the column.
#[test]
fn find_pavement_z_requires_pavement_on_top() {
    let map = collision_map(
        &[
            (10, 10, 0, &[1]), // level 0: pavement
            (11, 11, 0, &[2]), // level 0: pavement under a roof
            (11, 11, 1, &[3]), // level 1: solid block
            (12, 12, 0, &[2]), // level 0: grass
        ],
        vec![
            test_block(0),
            test_block(0x02), // pavement
            test_block(0x03), // field
            test_block(0x03),
        ],
    );
    assert_eq!(map.find_pavement_z(10, 10), Some(0));
    assert_eq!(
        map.find_pavement_z(11, 11),
        None,
        "a block above the pavement hides it"
    );
    assert_eq!(map.find_pavement_z(12, 12), None, "grass is not pavement");
    assert_eq!(map.find_pavement_z(200, 200), None, "empty column");
}

/// Every city has the zones where the player comes back to life.
///
/// The zones are the ones the maps call `restart1` … `restart6` and
/// `restart_game1` … `restart_game4`; `wil` has one for each of its six
/// districts.
#[test]
fn the_maps_have_the_restart_zones() {
    let base = crate::test_data::data_dir();
    let cases = [
        ("wil", 6, "restart2", (48, 177), (5, 3)),
        ("ste", 4, "restart1", (7, 121), (4, 3)),
        ("bil", 4, "restart_game1", (42, 190), (4, 3)),
    ];
    for (name, count, zone_name, (x, y), (w, h)) in cases {
        let data = std::fs::read(base.join(format!("{name}.gmp")))
            .unwrap_or_else(|e| panic!("{name}.gmp: {e}"));
        let map = parse_gmp(&data).expect("the map should parse");
        let zones: Vec<&GmpZone> = map
            .zones
            .iter()
            .filter(|zone| zone.zone_type == RESTART_ZONE_TYPE)
            .collect();
        assert_eq!(zones.len(), count, "{name}: the restart zones");
        let zone = zones
            .iter()
            .find(|zone| zone.name == zone_name)
            .unwrap_or_else(|| panic!("{name}: the zone {zone_name}"));
        assert_eq!((zone.x, zone.y), (x, y), "{name}: the place of {zone_name}");
        assert_eq!((zone.w, zone.h), (w, h), "{name}: the size of {zone_name}");
    }
}

/// The junction graph of the road network comes from the `RGEN` chunk
/// of the map file.
///
/// The engine reads the chunk while it loads the map
/// (`Map_0x370::load_rgen_4E94A0` -> `RouteFinder::Load_RGEN_588B30`);
/// there is no separate `.rgen` file in an install of the game.
#[test]
fn the_junction_graph_comes_from_the_map_file() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let graph = parse_route_graph(&data).expect("wil.gmp has a junction graph");
    assert_eq!(graph.junctions.len(), 312, "wil.gmp junctions");
    assert_eq!(
        graph.horz_segments.len(),
        366,
        "wil.gmp horizontal segments"
    );
    assert_eq!(graph.vert_segments.len(), 365, "wil.gmp vertical segments");

    // The first junction of the map is the empty one the engine uses as
    // the answer "there is no junction".
    let empty = &graph.junctions[0];
    assert_eq!((empty.min_x, empty.min_y), (0, 0));
    assert_eq!(empty.north.target, 0);
    assert_eq!(empty.south.target, 0);

    // Every link of a junction leads to a junction of the graph.
    for junction in graph.junctions.iter().skip(1) {
        for link in [junction.north, junction.south, junction.east, junction.west] {
            if link.enabled {
                assert!(
                    (link.target as usize) < graph.junctions.len(),
                    "the link leads to a junction of the graph"
                );
            }
        }
    }
}

/// The player is taken to the restart zone nearest to the accident.
#[test]
fn the_nearest_restart_zone_is_the_closest_hospital() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    // The player start of `wil` is at (159.5, 139.5); the nearest
    // hospital to it is `restart1` at (122, 91).
    let zone = map
        .nearest_restart_zone(159.5, 139.5)
        .expect("wil has a restart zone");
    assert_eq!(zone.name, "restart1");

    // A point right next to `restart2` belongs to that hospital.
    let zone = map
        .nearest_restart_zone(50.5, 178.5)
        .expect("wil has a restart zone");
    assert_eq!(zone.name, "restart2");

    // The zone knows how far away it is.
    assert_eq!(zone.distance_to(50.5, 178.5), 0.0, "inside the zone");
    assert_eq!(zone.distance_to(60.5, 178.5), 7.5, "right of the zone");
}

/// The player comes back to life on the ground of the hospital.
#[test]
fn the_restart_point_is_on_the_ground_of_the_hospital() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    let (x, y) = map
        .restart_point(159.5, 139.5)
        .expect("wil has a restart point");
    // The spot is inside the `restart1` zone (122, 91) 8x9.
    let zone = map.nearest_restart_zone(159.5, 139.5).unwrap();
    assert!(
        zone.contains(x.floor() as i32, y.floor() as i32),
        "the spot {x},{y} is inside the zone {:?}",
        zone.name
    );
    // There is ground under the spot, so the player does not fall.
    let ground = map.ground_z(x, y).expect("the spot has ground");
    assert!(
        (ground - 3.0).abs() < 0.5,
        "the hospital of wil is on the level 3, not {ground}"
    );
}

/// The block under the feet is the block the ped walks on.
///
/// The sea of `wil` is on the level 0 and the city is on the level 1, so
/// the block under a ped that walks in the city is the street and not
/// the sea below it.  A ped that is in the air over the sea is not on
/// it yet.
#[test]
fn the_block_under_the_feet_is_the_block_the_ped_walks_on() {
    /// The tile of the water in the styles of the game.
    const WATER_TILE: u16 = 608;

    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = parse_gmp(&data).expect("wil.gmp should parse");

    // The player start is on the level 1: the block under the ped is
    // the street of the city.
    let street = map
        .block_under(159.5, 139.5, 2.0)
        .expect("the player start has ground");
    assert_ne!(
        face_tile(street.lid),
        WATER_TILE,
        "the street of wil is not the sea"
    );

    // Find a tile of the open sea: a column with nothing but the block
    // of the floor, and the water tile as its lid.
    let mut sea = None;
    'search: for y in 0..256 {
        for x in 0..256 {
            let Some(column) = map.columns[y * 256 + x].as_ref() else {
                continue;
            };
            if column.height != 1 || column.offset != 0 || column.block_ids.len() != 1 {
                continue;
            }
            let Some(block) = map.blocks.get(column.block_ids[0] as usize) else {
                continue;
            };
            if face_tile(block.lid) == WATER_TILE {
                sea = Some((x, y));
                break 'search;
            }
        }
    }
    let (x, y) = sea.expect("wil has a sea");
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);

    // A ped that stands on the sea is on the block of the water.
    let block = map.block_under(px, py, 1.0).expect("the sea has a floor");
    assert_eq!(face_tile(block.lid), WATER_TILE);

    // A ped that is in the air above the sea is not on it yet.
    assert!(
        map.block_under(px, py, 5.0).is_none(),
        "the ped is in the air"
    );
}
