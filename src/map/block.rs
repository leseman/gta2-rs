//! The blocks of the map: the faces, the slopes and the heights.

use super::*;

impl BlockInfo {
    /// Surface type stored in the low two bits of the slope byte.
    pub fn block_type(&self) -> BlockType {
        BlockType::from_slope_byte(self.slope_type)
    }

    /// Whether the block is a railway block the trains run on.
    ///
    /// The engine's `Map_0x370::FindRailwayAtCoord_4E62D0` scans a column
    /// for a block of the type `FIELD` (3) with at least one green arrow
    /// (`has_any_green_arrows`, the low nibble of the arrow byte): the maps
    /// draw the rails on such blocks, and the green arrows on them are the
    /// direction the train drives.  `wil` places 1360 of them.
    pub fn is_railway(&self) -> bool {
        self.block_type() == BlockType::Field && self.arrows & 0x0f != 0
    }

    /// The direction the train drives on this block
    /// (`Map_0x370::GetArrowDirectionFromBlock_4E5FC0`): the first of the
    /// directions right, down, left, up whose arrow (green or red, the
    /// masks of `block_arrow`) the block carries, as a
    /// [`ROAD_DIRECTION_UP`] value.
    ///
    /// With `reverse` the opposite direction is returned
    /// (`bDontFlip = false`): the way back along the track, which the
    /// carriages of a train and a reversing train travel.
    pub fn railway_direction(&self, reverse: bool) -> Option<u8> {
        const RIGHT: u8 = 0x02 | 0x20;
        const DOWN: u8 = 0x08 | 0x80;
        const LEFT: u8 = 0x01 | 0x10;
        const UP: u8 = 0x04 | 0x40;
        let direction = if self.arrows & RIGHT != 0 {
            ROAD_DIRECTION_RIGHT
        } else if self.arrows & DOWN != 0 {
            ROAD_DIRECTION_DOWN
        } else if self.arrows & LEFT != 0 {
            ROAD_DIRECTION_LEFT
        } else if self.arrows & UP != 0 {
            ROAD_DIRECTION_UP
        } else {
            return None;
        };
        Some(if reverse {
            match direction {
                ROAD_DIRECTION_UP => ROAD_DIRECTION_DOWN,
                ROAD_DIRECTION_DOWN => ROAD_DIRECTION_UP,
                ROAD_DIRECTION_RIGHT => ROAD_DIRECTION_LEFT,
                _ => ROAD_DIRECTION_RIGHT,
            }
        } else {
            direction
        })
    }
}

impl EffectiveBlock {
    /// The empty block of the engine (`sBlockInfo1`): no face is a wall.
    pub const EMPTY: EffectiveBlock = EffectiveBlock {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        slope_type: 0,
    };

    /// The solid block of the engine (`sBlockInfo2`): every face is a wall.
    pub const SOLID: EffectiveBlock = EffectiveBlock {
        left: 3073,
        right: 3073,
        top: 3073,
        bottom: 3073,
        slope_type: 3,
    };

    /// The face of the block (`mLeft`, `mRight`, `mTop`, `mBottom`).
    pub fn face(&self, side: FaceSide) -> u16 {
        match side {
            FaceSide::Left => self.left,
            FaceSide::Right => self.right,
            FaceSide::Top => self.top,
            FaceSide::Bottom => self.bottom,
        }
    }

    /// Whether the face has the wall bit (bit 10).
    pub fn face_wall(&self, side: FaceSide) -> bool {
        face_wall(self.face(side))
    }
}

impl BlockType {
    /// Decode the low two bits of a GMP slope byte.
    #[inline]
    pub fn from_slope_byte(slope_byte: u8) -> Self {
        match slope_byte & 3 {
            0 => Self::Air,
            1 => Self::Road,
            2 => Self::Pavement,
            _ => Self::Field,
        }
    }
}

/// Slope index bits (2-7) of a GMP slope byte.
#[inline]
pub fn slope_bits(slope_byte: u8) -> u8 {
    slope_byte & 0xFC
}

/// Extract tile graphic number (bits 0-9) from a packed 16-bit face value.
#[inline]
pub fn face_tile(value: u16) -> u16 {
    value & 0x03FF
}

/// Check if face has wall collision (bit 10).
#[inline]
pub fn face_wall(value: u16) -> bool {
    (value >> 10) & 1 == 1
}

/// Check if a face stops bullets (bit 11, the manual's "bullet wall").
///
/// 1 means bullets collide with the face, 0 means they pass through.  This is
/// independent of [`face_wall`] (bit 10, which stops peds and cars), although
/// the map format only permits `(wall=1, bullet=1)`, `(wall=1, bullet=0)` and
/// `(wall=0, bullet=0)`; `(wall=0, bullet=1)` would be a wall that stops
/// bullets but not peds.  Diagonal slopes must leave both bits clear, and
/// neither bit may be set on a face with tile 0 or opposite a flat face.
///
/// Bullets themselves are not implemented yet; this accessor exists so the
/// data model is complete and future collision code reads the right bit.
#[inline]
pub fn face_bullet_wall(value: u16) -> bool {
    (value >> 11) & 1 == 1
}

/// Check if face is flat (bit 12).
#[inline]
pub fn face_flat(value: u16) -> bool {
    (value >> 12) & 1 == 1
}

/// Check if face is flipped (bit 13).
#[inline]
pub fn face_flip(value: u16) -> bool {
    (value >> 13) & 1 == 1
}

/// Get rotation code (bits 14-15): 0=0°, 1=90°, 2=180°, 3=270°.
#[inline]
pub fn face_rotation(value: u16) -> u8 {
    ((value >> 14) & 3) as u8
}

/// Get lighting level (bits 10-11 of lid): 0=brightest, 3=darkest.
#[inline]
pub fn face_lighting(value: u16) -> u8 {
    ((value >> 10) & 3) as u8
}

impl SlopeGradient {
    /// Lid height at a tile-local position (`x_off`, `y_off` in 0..1).
    pub fn height(self, x_off: f32, y_off: f32) -> f32 {
        let t = match self.direction {
            SlopeDirection::North => 1.0 - y_off,
            SlopeDirection::South => y_off,
            SlopeDirection::West => 1.0 - x_off,
            SlopeDirection::East => x_off,
        };
        self.lower + (self.higher - self.lower) * t
    }
}

/// Decode a GMP slope byte into a gradient slope, or `None` when the block is
/// flat or uses one of the special (diagonal wall / triangular / partial)
/// slope types.
///
/// Bits 0-1 are the surface type (air/road/pavement/field); bits 2-7 are the
/// slope index. Indices 1-8 are half-height (2-step) slopes, 9-40 are
/// 1/8-height (8-step) slopes, and 41-44 are full-height (1-step) slopes.
/// Indices 45+ are the special types in `MapSlopes` (0xB4..0xF4) and index 63
/// (0xFC) means "the slope is in the block above".
pub fn slope_gradient(slope_type: u8) -> Option<SlopeGradient> {
    let bits = slope_bits(slope_type);
    if bits == 0 || bits >= 0xB4 {
        return None;
    }

    let idx = (slope_type >> 2) as usize;
    let (size, level, direction): (usize, usize, SlopeDirection) = if idx <= 8 {
        let direction = match (idx + 1) / 2 {
            1 => SlopeDirection::North,
            2 => SlopeDirection::South,
            3 => SlopeDirection::West,
            _ => SlopeDirection::East,
        };
        (2, if idx % 2 == 1 { 1 } else { 0 }, direction)
    } else if idx <= 40 {
        let k = idx - 9;
        let direction = match k / 8 + 1 {
            1 => SlopeDirection::North,
            2 => SlopeDirection::South,
            3 => SlopeDirection::West,
            _ => SlopeDirection::East,
        };
        (8, 7 - (k % 8), direction)
    } else {
        let direction = match idx - 40 {
            1 => SlopeDirection::North,
            2 => SlopeDirection::South,
            3 => SlopeDirection::West,
            _ => SlopeDirection::East,
        };
        (1, 0, direction)
    };

    Some(SlopeGradient {
        direction,
        lower: (size - level - 1) as f32 / size as f32,
        higher: (size - level) as f32 / size as f32,
    })
}

/// The gradient size (1, 2 or 8 steps per tile) and gradient level (which
/// step this block is) of a gradient-slope block
/// (`gmp_map_slope::mGradientSize` / `mGradientLevel`).
pub fn slope_size_level(slope_type: u8) -> Option<(u8, u8)> {
    let bits = slope_bits(slope_type);
    if bits == 0 || bits >= 0xB4 {
        return None;
    }
    let idx = (slope_type >> 2) as usize;
    let (size, level): (usize, usize) = if idx <= 8 {
        (2, if idx % 2 == 1 { 1 } else { 0 })
    } else if idx <= 40 {
        let k = idx - 9;
        (8, 7 - (k % 8))
    } else if idx <= 44 {
        (1, 0)
    } else {
        return None;
    };
    Some((size as u8, level as u8))
}

/// The gradient of a block: the direction its lid rises to and whether it
/// is the top step of the slope.
///
/// The engine's `gmp_map_slope` table (`gGmpSlopes_6F5BA8`) has a
/// gradient direction and a gradient level for every slope index; the
/// level 0 is the top step of the slope - the step that touches the
/// block above it.
pub fn block_gradient(slope_type: u8) -> Option<(SlopeDirection, bool)> {
    let direction = slope_gradient(slope_type)?.direction;
    let top_step = slope_size_level(slope_type).is_some_and(|(_, level)| level == 0);
    Some((direction, top_step))
}

impl BlockInfo {
    /// The packed 16-bit value of one vertical face.
    #[inline]
    pub fn face(&self, side: FaceSide) -> u16 {
        match side {
            FaceSide::Left => self.left,
            FaceSide::Right => self.right,
            FaceSide::Top => self.top,
            FaceSide::Bottom => self.bottom,
        }
    }
}

/// Largest height difference, in tiles, that the player can step up in one
/// move.
///
/// This keeps kerbs, 1/8 and 1/2-height slopes walkable while refusing to
/// climb a full block.  Without it, `ground_z` would teleport a ped onto the
/// roof of any building it walked into.
pub const MAX_STEP_UP: f32 = 0.5;

/// The block level that occupies the space just above a feet height.
///
/// A flat block at level `L` has its top at `L + 1`, so a player standing on
/// it (`z = L + 1`) collides with the block at level `L + 1`.  Gradient slopes
/// put the feet at `L + h`, so rounding up selects the block above the slope.
/// The small epsilon absorbs the fixed-point rounding in `ground_z`.
#[inline]
pub fn collision_level(z: f32) -> i32 {
    (z - 1e-3).ceil() as i32
}

/// Whether a cell-local point lies in the solid half of a diagonal-wall block.
///
/// Diagonal walls (slope indices 45-48) and the lidless 3-sided triangular
/// diagonals (49-52 with lid tile `0x3FF`) are always solid along their cut,
/// regardless of the wall/bullet bits: the engine places a temporary invisible
/// dummy object on the diagonal.  The four types put the solid half at:
///
/// | type    | solid half             |
/// |---------|------------------------|
/// | 45 / 49 | south-east (`u+v > 1`) |
/// | 46 / 50 | south-west (`u < v`)   |
/// | 47 / 51 | north-east (`u > v`)   |
/// | 48 / 52 | north-west (`u+v < 1`) |
///
/// Four-sided triangular diagonals are chamfers, not diagonal walls, so they
/// are not treated as diagonal collision.
pub fn diagonal_solid_half(block: &BlockInfo, x_off: f32, y_off: f32) -> bool {
    let lidless = face_tile(block.lid) == 0x3FF;
    match block.slope_type >> 2 {
        45 => x_off + y_off > 1.0,
        46 => x_off < y_off,
        47 => x_off > y_off,
        48 => x_off + y_off < 1.0,
        49 if lidless => x_off + y_off > 1.0,
        50 if lidless => x_off < y_off,
        51 if lidless => x_off > y_off,
        52 if lidless => x_off + y_off < 1.0,
        _ => false,
    }
}

/// Top of a block as a walkable surface, or `None` when it cannot be stood on.
///
/// Diagonal walls and triangular diagonals are excluded: their tops are not
/// covered by the engine's dummy collision object, so the game expects level
/// designers to stop peds from reaching them.  Partial blocks only support a
/// position inside their sub-cell footprint.
/// The walkable top surface of a block at cell-local offset `(x_off, y_off)`.
///
/// Returns `None` for diagonal/triangular slopes (indices 45-52) which are
/// not walkable.
pub fn walkable_top(block: &BlockInfo, level: i32, x_off: f32, y_off: f32) -> Option<f32> {
    let slope_idx = block.slope_type >> 2;
    if (45..=52).contains(&slope_idx) {
        return None;
    }
    if let Some((x0, x1, y0, y1)) = partial_block_rect(block.slope_type) {
        if x_off < x0 || x_off > x1 || y_off < y0 || y_off > y1 {
            return None;
        }
        return Some(level as f32 + 1.0);
    }
    match slope_gradient(block.slope_type) {
        Some(slope) => {
            let mut relative = slope.height(x_off, y_off);
            if relative == 0.0 {
                relative = 1.0 / 64.0;
            }
            Some(level as f32 + relative)
        }
        None => Some(level as f32 + 1.0),
    }
}

/// Footprint of a partial block within its 1x1 cell, as
/// `(x_min, x_max, y_min, y_max)` in cell-local units.
///
/// Slope indices 53-61 are the "partial block" types (`PARTIAL_BLOCK_LEFT` =
/// 0xD4 .. `PARTIAL_CENTRE_BLOCK` = 0xF4).  They keep the full block height but
/// only occupy a 3/8-wide strip or corner (1/4 for the centre block), so the
/// engine draws their faces on the sub-rectangle's edges and crops the tile
/// UVs to the matching part of the texture.  Returns `None` for every other
/// slope type.
pub fn partial_block_rect(slope_type: u8) -> Option<(f32, f32, f32, f32)> {
    const T: f32 = 3.0 / 8.0;
    const F: f32 = 5.0 / 8.0;
    Some(match slope_bits(slope_type) {
        0xD4 => (0.0, T, 0.0, 1.0), // PARTIAL_BLOCK_LEFT
        0xD8 => (F, 1.0, 0.0, 1.0), // PARTIAL_BLOCK_RIGHT
        0xDC => (0.0, 1.0, 0.0, T), // PARTIAL_BLOCK_TOP
        0xE0 => (0.0, 1.0, F, 1.0), // PARTIAL_BLOCK_BOTTOM
        0xE4 => (0.0, T, 0.0, T),   // PARTIAL_TOP_LEFT_CORNER
        0xE8 => (F, 1.0, 0.0, T),   // PARTIAL_TOP_RIGHT_CORNER
        0xEC => (F, 1.0, F, 1.0),   // PARTIAL_BOTTOM_RIGHT_CORNER
        0xF0 => (0.0, T, F, 1.0),   // PARTIAL_BOTTOM_LEFT_CORNER
        0xF4 => (T, F, T, F),       // PARTIAL_CENTRE_BLOCK
        _ => return None,
    })
}
