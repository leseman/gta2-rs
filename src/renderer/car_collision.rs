//! The collision of the cars with the walls of the map.
//!
//! The engine tests the collision shape of the car - a rectangle in the
//! frame of the car - against the faces of the blocks of the map:
//! `Sprite::CheckSpriteMovementRegion_5A2500` (sprite.cpp:2198) calls
//! `Map_0x370::IsMovementRegionBlocked_4E4460` (map_0x370.cpp:2255), which
//! asks `Map_0x370::IsTileBlockedForSprite_4E1E00` (map_0x370.cpp:1860)
//! about the tile the car is in and about its neighbours.
//!
//! The faces of the map are lines; the engine asks whether the rectangle
//! of the car crosses such a line:
//! `Sprite::CheckBBoxScanlineIntersection_5A0970` (sprite.cpp:1740) for the
//! horizontal faces and `Sprite::HitTestVerticalLine_5A0EF0`
//! (sprite.cpp:1838) for the vertical ones.  The rebuild does the same, so
//! a car that drives along a wall hits it with its side and not only with
//! its four corners.
//!
//! The rules of the slopes are the rules of the engine:
//!
//! * the face of the **top step** of a slope on the side the slope rises
//!   to is the face of the block **above** the slope, so a car can drive
//!   down a ramp;
//! * the faces **across** the gradient never stop a car;
//! * the neighbour on the high side of the top step of a slope is looked
//!   up **one level higher**;
//! * a diagonal wall (the slope bits `0xC4..=0xD0`) is a solid block and
//!   a partial block (the slope bits `0xD4..=0xF4`) is air.

use crate::map::{
    block_gradient, face_tile, face_wall, slope_gradient, BlockType, EffectiveBlock, GmpMap,
    SlopeDirection,
};

use super::car::CarBox;

/// The four corners of the collision shape of a car, in world coordinates.
type Corners = [(f32, f32); 4];

/// The levels of the four neighbours of the tile the car is in.
///
/// The engine keeps them in the statics `sNorthTileZ`, `sSouthTileZ`,
/// `sEastTileZ` and `sWestTileZ` of `map_0x370.cpp`.
#[derive(Debug, Clone, Copy, Default)]
struct NeighbourLevels {
    north: i32,
    south: i32,
    east: i32,
    west: i32,
}

/// Is the car blocked by a wall of the map?
///
/// `Sprite::CheckSpriteMovementRegion_5A2500` with the collision mask of
/// the cars (1024, the wall bit): the region of the car is the bounding
/// box of its collision shape and the faces of the blocks of the map are
/// lines that the shape must not cross.
///
/// `z` is the height of the car **after** the move: the engine updates the
/// height of the car before it tests the collision
/// (`CarPhysics::ApplyMovementStep_2895` -> `UpdateZPhysics_55AD90`).
/// `on_ground` is `Map_0x370::IsZOnGround_4E4DB0` at the new place: a car
/// in the air is tested against every wall of the area around it.
pub(in crate::renderer) fn car_wall_blocks(
    map: &GmpMap,
    car: &CarBox,
    z: f32,
    on_ground: bool,
) -> bool {
    // `Sprite::CheckSpriteMovementRegion_5A2500`: a car that is high up
    // (z >= 7) must not leave the map.
    if z >= 7.0 && (car.x < 1.0 || car.x > 255.0 || car.y < 1.0 || car.y > 255.0) {
        return true;
    }
    let corners = car.world_corners();
    let tile_x = car.x.floor() as i32;
    let tile_y = car.y.floor() as i32;
    let tile_z = z.floor() as i32;
    // A car in the air that is not on a slope is tested against every wall
    // of the area around it (`Map_0x370::SpriteHitsBlockFacesInArea_4E1A30`).
    let in_air = !on_ground && !is_gradient_slope_at(map, tile_x, tile_y, tile_z);
    movement_region_blocked(map, &corners, tile_x, tile_y, tile_z, in_air)
}

/// Would the car drive under the map?
///
/// The engine lets a car drive under a deck: the height of the car
/// follows the ground below it (`CarPhysics::UpdateZPhysics_55AD90`), so a
/// car drives under the footbridge of the bonus stage `ste`.  A car that
/// drives over a place without a floor - the end of the train tracks -
/// would drive under the map; the rebuild stops the car there (a
/// deliberate deviation, see the notes).
///
/// The floor of a car is the block it stands on: the block under its
/// wheels has to have a lid, otherwise nothing is drawn under the car.
pub(in crate::renderer) fn car_without_floor(map: &GmpMap, x: f32, y: f32, z: f32) -> bool {
    let Some((_, block)) = map.block_under_level(x, y, z) else {
        // No ground under the car: it is in the air.
        return false;
    };
    // A block without a lid tile has no floor.
    face_tile(block.lid) == 0
}

/// `Map_0x370::IsMovementRegionBlocked_4E4460` (map_0x370.cpp:2255).
///
/// The region of the car is the bounding box of its collision shape; the
/// engine looks at the tile the car is in and at the tiles at the edges of
/// the region.
fn movement_region_blocked(
    map: &GmpMap,
    corners: &Corners,
    tile_x: i32,
    tile_y: i32,
    tile_z: i32,
    in_air: bool,
) -> bool {
    let (left, right, top, bottom) = region(corners);
    // The levels of the neighbours of the tile the car is in.
    let mut levels = NeighbourLevels::default();

    if right - left >= 3 || tile_x > left + 1 || tile_x < right - 1 {
        // The car is wide: the engine looks at the tile it is in and then
        // at the tile at the edge of the region.
        if tile_blocked(
            map,
            corners,
            tile_x - 1,
            tile_x + 1,
            top,
            bottom,
            tile_x,
            tile_y,
            tile_z,
            in_air,
            &mut levels,
        ) {
            return true;
        }
        if right == tile_x + 2 {
            return tile_blocked(
                map,
                corners,
                right - 1,
                right,
                top,
                bottom,
                right - 1,
                tile_y,
                levels.east,
                in_air,
                &mut levels,
            );
        }
        return tile_blocked(
            map,
            corners,
            left,
            left + 1,
            top,
            bottom,
            left + 1,
            tile_y,
            levels.west,
            in_air,
            &mut levels,
        );
    }
    if bottom - top >= 3 || tile_y > top + 1 || tile_y < bottom - 1 {
        // The car is long: the engine looks at the tile it is in and then
        // at the tile at the edge of the region.
        if tile_blocked(
            map,
            corners,
            left,
            right,
            tile_y - 1,
            tile_y + 1,
            tile_x,
            tile_y,
            tile_z,
            in_air,
            &mut levels,
        ) {
            return true;
        }
        if bottom == tile_y + 2 {
            return tile_blocked(
                map,
                corners,
                left,
                right,
                bottom - 1,
                bottom,
                tile_x,
                bottom - 1,
                levels.south,
                in_air,
                &mut levels,
            );
        }
        return tile_blocked(
            map,
            corners,
            left,
            right,
            top,
            top + 1,
            tile_x,
            top + 1,
            levels.north,
            in_air,
            &mut levels,
        );
    }
    tile_blocked(
        map,
        corners,
        left,
        right,
        top,
        bottom,
        tile_x,
        tile_y,
        tile_z,
        in_air,
        &mut levels,
    )
}

/// `Map_0x370::IsTileBlockedForSprite_4E1E00` (map_0x370.cpp:1860).
///
/// The faces of the tile the car is in and of its neighbours are lines;
/// the car is blocked when its collision shape crosses one of them.
#[allow(clippy::too_many_arguments)]
fn tile_blocked(
    map: &GmpMap,
    corners: &Corners,
    region_left: i32,
    region_right: i32,
    region_top: i32,
    region_bottom: i32,
    tile_x: i32,
    tile_y: i32,
    z_level: i32,
    in_air: bool,
    levels: &mut NeighbourLevels,
) -> bool {
    levels.north = z_level;
    levels.south = z_level;
    levels.east = z_level;
    levels.west = z_level;

    // A car in the air is tested against every wall of the area around it
    // (`Map_0x370::SpriteHitsBlockFacesInArea_4E1A30`).
    if in_air {
        return hits_block_faces_in_area(
            map,
            corners,
            region_left,
            region_right,
            region_top,
            region_bottom,
            z_level,
        );
    }

    // The block of the tile the car is in.
    let block = map
        .effective_block(tile_x, tile_y, z_level)
        .unwrap_or(EffectiveBlock::EMPTY);

    // The gradient of the block: the top step of a slope rises to one
    // side; that side is looked up one level higher and the face of the
    // slope on that side is the face of the block above the slope.
    let gradient = block_gradient(block.slope_type);
    let direction = gradient.map(|(direction, _)| direction);
    let mut rising = None;
    let mut block_above = None;
    if let Some((direction, true)) = gradient {
        rising = Some(direction);
        match direction {
            SlopeDirection::North => levels.north += 1,
            SlopeDirection::South => levels.south += 1,
            SlopeDirection::West => levels.west += 1,
            SlopeDirection::East => levels.east += 1,
        }
        block_above = map.block_at(tile_x, tile_y, z_level + 1);
    }

    // The lines of the faces of the tile the car is in and of its
    // neighbours.
    let north_line = tile_y as f32;
    let south_line = (tile_y + 1) as f32;
    let west_line = tile_x as f32;
    let east_line = (tile_x + 1) as f32;
    let x_min = tile_x as f32;
    let x_max = (tile_x + 1) as f32;

    // North (y - 1).
    let mut north_block = None;
    if region_top < tile_y {
        if rising == Some(SlopeDirection::North) {
            // The face of the top step of the slope is the face of the
            // block above the slope.
            if let Some(above) = block_above {
                if face_wall(above.top) && hits_horizontal(corners, x_min, x_max, north_line) {
                    return true;
                }
            }
        } else if face_wall(block.top)
            && direction != Some(SlopeDirection::West)
            && direction != Some(SlopeDirection::East)
            && hits_horizontal(corners, x_min, x_max, north_line)
        {
            return true;
        }

        north_block = map.effective_block(tile_x, tile_y - 1, levels.north);
        if let Some(north) = north_block {
            if face_wall(north.bottom) && hits_horizontal(corners, x_min, x_max, north_line) {
                return true;
            }
        }
    }

    // South (y + 1).
    let mut south_block = None;
    if region_bottom > tile_y {
        if rising == Some(SlopeDirection::South) {
            if let Some(above) = block_above {
                if face_wall(above.bottom) && hits_horizontal(corners, x_min, x_max, south_line) {
                    return true;
                }
            }
        } else if face_wall(block.bottom)
            && direction != Some(SlopeDirection::West)
            && direction != Some(SlopeDirection::East)
            && hits_horizontal(corners, x_min, x_max, south_line)
        {
            return true;
        }

        south_block = map.effective_block(tile_x, tile_y + 1, levels.south);
        if let Some(south) = south_block {
            if face_wall(south.top) && hits_horizontal(corners, x_min, x_max, south_line) {
                return true;
            }
        }
    }

    // West (x - 1) and the north west / south west corners.
    if region_left < tile_x {
        if rising == Some(SlopeDirection::West) {
            if let Some(above) = block_above {
                if face_wall(above.left)
                    && hits_vertical(corners, north_line, south_line, west_line)
                {
                    return true;
                }
            }
        } else if face_wall(block.left)
            && direction != Some(SlopeDirection::North)
            && direction != Some(SlopeDirection::South)
            && hits_vertical(corners, north_line, south_line, west_line)
        {
            return true;
        }

        let west_block = map.effective_block(tile_x - 1, tile_y, levels.west);
        if let Some(west) = west_block {
            if face_wall(west.right) && hits_vertical(corners, north_line, south_line, west_line) {
                return true;
            }
        }

        if region_top < tile_y {
            // The north west corner.
            if let Some(north) = north_block {
                if levels.west <= levels.north
                    && face_wall(north.left)
                    && !north_south_gradient(north.slope_type)
                    && hits_vertical(corners, north_line - 1.0, north_line, west_line)
                {
                    return true;
                }
            }
            if let Some(west) = west_block {
                if levels.north <= levels.west
                    && face_wall(west.top)
                    && !west_east_gradient(west.slope_type)
                    && hits_horizontal(corners, west_line - 1.0, west_line, north_line)
                {
                    return true;
                }
            }
            if let Some(north_west) =
                map.effective_block(tile_x - 1, tile_y - 1, levels.north.max(levels.west))
            {
                if face_wall(north_west.right)
                    && hits_vertical(corners, north_line - 1.0, north_line, west_line)
                {
                    return true;
                }
                if face_wall(north_west.bottom)
                    && hits_horizontal(corners, west_line - 1.0, west_line, north_line)
                {
                    return true;
                }
            }
        }

        if region_bottom > tile_y {
            // The south west corner.
            if let Some(south) = south_block {
                if levels.west <= levels.south
                    && face_wall(south.left)
                    && !north_south_gradient(south.slope_type)
                    && hits_vertical(corners, south_line, south_line + 1.0, west_line)
                {
                    return true;
                }
            }
            if let Some(west) = west_block {
                if levels.south <= levels.west
                    && face_wall(west.bottom)
                    && !west_east_gradient(west.slope_type)
                    && hits_horizontal(corners, west_line - 1.0, west_line, south_line)
                {
                    return true;
                }
            }
            if let Some(south_west) =
                map.effective_block(tile_x - 1, tile_y + 1, levels.south.max(levels.west))
            {
                if face_wall(south_west.right)
                    && hits_vertical(corners, south_line, south_line + 1.0, west_line)
                {
                    return true;
                }
                if face_wall(south_west.top)
                    && hits_horizontal(corners, west_line - 1.0, west_line, south_line)
                {
                    return true;
                }
            }
        }
    }

    // East (x + 1) and the north east / south east corners.
    if region_right > tile_x {
        if rising == Some(SlopeDirection::East) {
            if let Some(above) = block_above {
                if face_wall(above.right)
                    && hits_vertical(corners, north_line, south_line, east_line)
                {
                    return true;
                }
            }
        } else if face_wall(block.right)
            && direction != Some(SlopeDirection::North)
            && direction != Some(SlopeDirection::South)
            && hits_vertical(corners, north_line, south_line, east_line)
        {
            return true;
        }

        let east_block = map.effective_block(tile_x + 1, tile_y, levels.east);
        if let Some(east) = east_block {
            if face_wall(east.left) && hits_vertical(corners, north_line, south_line, east_line) {
                return true;
            }
        }

        if region_top < tile_y {
            // The north east corner.
            if let Some(north) = north_block {
                if levels.east <= levels.north
                    && face_wall(north.right)
                    && !north_south_gradient(north.slope_type)
                    && hits_vertical(corners, north_line - 1.0, north_line, east_line)
                {
                    return true;
                }
            }
            if let Some(east) = east_block {
                if levels.north <= levels.east
                    && face_wall(east.top)
                    && !west_east_gradient(east.slope_type)
                    && hits_horizontal(corners, east_line, east_line + 1.0, north_line)
                {
                    return true;
                }
            }
            if let Some(north_east) =
                map.effective_block(tile_x + 1, tile_y - 1, levels.north.max(levels.east))
            {
                if face_wall(north_east.left)
                    && hits_vertical(corners, north_line - 1.0, north_line, east_line)
                {
                    return true;
                }
                if face_wall(north_east.bottom)
                    && hits_horizontal(corners, east_line, east_line + 1.0, north_line)
                {
                    return true;
                }
            }
        }

        if region_bottom > tile_y {
            // The south east corner.
            if let Some(south) = south_block {
                if levels.east <= levels.south
                    && face_wall(south.right)
                    && !north_south_gradient(south.slope_type)
                    && hits_vertical(corners, south_line, south_line + 1.0, east_line)
                {
                    return true;
                }
            }
            if let Some(east) = east_block {
                if levels.south <= levels.east
                    && face_wall(east.bottom)
                    && !west_east_gradient(east.slope_type)
                    && hits_horizontal(corners, east_line, east_line + 1.0, south_line)
                {
                    return true;
                }
            }
            if let Some(south_east) =
                map.effective_block(tile_x + 1, tile_y + 1, levels.south.max(levels.east))
            {
                if face_wall(south_east.left)
                    && hits_vertical(corners, south_line, south_line + 1.0, east_line)
                {
                    return true;
                }
                if face_wall(south_east.top)
                    && hits_horizontal(corners, east_line, east_line + 1.0, south_line)
                {
                    return true;
                }
            }
        }
    }

    false
}

/// `Map_0x370::SpriteHitsBlockFacesInArea_4E1A30` (map_0x370.cpp:1779).
///
/// The faces of every block of the area around the car are lines; a car
/// in the air must not cross any of them.
fn hits_block_faces_in_area(
    map: &GmpMap,
    corners: &Corners,
    x_min: i32,
    x_max: i32,
    y_min: i32,
    y_max: i32,
    z: i32,
) -> bool {
    for y in y_min..=y_max {
        for x in x_min..=x_max {
            if x < x_max {
                // The right face of the block at (x, y) and the left face
                // of the block at (x + 1, y) are the same line.
                if let Some(block) = map.effective_block(x, y, z) {
                    if face_wall(block.right)
                        && !north_south_gradient(block.slope_type)
                        && hits_vertical(corners, y as f32, (y + 1) as f32, (x + 1) as f32)
                    {
                        return true;
                    }
                }
                if let Some(block) = map.effective_block(x + 1, y, z) {
                    if face_wall(block.left)
                        && !north_south_gradient(block.slope_type)
                        && hits_vertical(corners, y as f32, (y + 1) as f32, (x + 1) as f32)
                    {
                        return true;
                    }
                }
            }
            if y < y_max {
                // The bottom face of the block at (x, y) and the top face
                // of the block at (x, y + 1) are the same line.
                if let Some(block) = map.effective_block(x, y, z) {
                    if face_wall(block.bottom)
                        && !west_east_gradient(block.slope_type)
                        && hits_horizontal(corners, x as f32, (x + 1) as f32, (y + 1) as f32)
                    {
                        return true;
                    }
                }
                if let Some(block) = map.effective_block(x, y + 1, z) {
                    if face_wall(block.top)
                        && !west_east_gradient(block.slope_type)
                        && hits_horizontal(corners, x as f32, (x + 1) as f32, (y + 1) as f32)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// The region of the car: the bounding box of its collision shape.
///
/// `Fix16_Rect::DoSetCurrentRect` (Fix16_Rect.cpp:19) puts the bounds of
/// the shape into the globals `gSpriteGrid_left`, `gSpriteGrid_right`,
/// `gSpriteGrid_top` and `gSpriteGrid_bottom`.
fn region(corners: &Corners) -> (i32, i32, i32, i32) {
    let mut left = f32::MAX;
    let mut right = f32::MIN;
    let mut top = f32::MAX;
    let mut bottom = f32::MIN;
    for (x, y) in corners {
        left = left.min(*x);
        right = right.max(*x);
        top = top.min(*y);
        bottom = bottom.max(*y);
    }
    (
        left.floor() as i32,
        right.floor() as i32,
        top.floor() as i32,
        bottom.floor() as i32,
    )
}

/// `Sprite::CheckBBoxScanlineIntersection_5A0970` (sprite.cpp:1740).
///
/// Does the shape of the car cross the horizontal line `y` between `x_min`
/// and `x_max`?  The engine computes the intersection in fixed point
/// arithmetic, the rebuild in floating point.
fn hits_horizontal(corners: &Corners, x_min: f32, x_max: f32, y: f32) -> bool {
    for index in 0..4 {
        let (x0, y0) = corners[index];
        let (x1, y1) = corners[(index + 1) % 4];
        if y0 == y1 {
            continue;
        }
        let x = if y0 <= y && y1 >= y {
            x0 + (y - y0) * ((x1 - x0) / (y1 - y0))
        } else if y1 <= y && y0 >= y {
            x1 + (y - y1) * ((x0 - x1) / (y0 - y1))
        } else {
            continue;
        };
        if x >= x_min && x <= x_max {
            return true;
        }
    }
    false
}

/// `Sprite::HitTestVerticalLine_5A0EF0` (sprite.cpp:1838).
///
/// Does the shape of the car cross the vertical line `x` between `y_min`
/// and `y_max`?
fn hits_vertical(corners: &Corners, y_min: f32, y_max: f32, x: f32) -> bool {
    for index in 0..4 {
        let (x0, y0) = corners[index];
        let (x1, y1) = corners[(index + 1) % 4];
        if x0 == x1 {
            continue;
        }
        let y = if x0 <= x && x1 >= x {
            y0 + (x - x0) * ((y1 - y0) / (x1 - x0))
        } else if x1 <= x && x0 >= x {
            y1 + (x - x1) * ((y0 - y1) / (x0 - x1))
        } else {
            continue;
        };
        if y >= y_min && y <= y_max {
            return true;
        }
    }
    false
}

/// `Map_0x370::IsGradientSlopeAt_466CF0` (map_0x370.hpp:740).
///
/// Is there a gradient slope at the place?
fn is_gradient_slope_at(map: &GmpMap, x: i32, y: i32, level: i32) -> bool {
    map.block_at(x, y, level).is_some_and(|block| {
        block.block_type() != BlockType::Air && slope_gradient(block.slope_type).is_some()
    })
}

/// `Map_0x370::IsNorthOrSouthGradSlope_4634B0` (map_0x370.hpp:765).
///
/// Does the lid of the block rise to the north or to the south?  The faces
/// across such a gradient never stop a car.
fn north_south_gradient(slope_type: u8) -> bool {
    matches!(
        slope_gradient(slope_type).map(|slope| slope.direction),
        Some(SlopeDirection::North) | Some(SlopeDirection::South)
    )
}

/// `Map_0x370::IsWestOrEastGradSlope_463480` (map_0x370.hpp:777).
///
/// Does the lid of the block rise to the west or to the east?
fn west_east_gradient(slope_type: u8) -> bool {
    matches!(
        slope_gradient(slope_type).map(|slope| slope.direction),
        Some(SlopeDirection::West) | Some(SlopeDirection::East)
    )
}
