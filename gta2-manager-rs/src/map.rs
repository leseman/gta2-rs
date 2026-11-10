//! GTA2 GMP map file parser.
//! Based on GTAMP GMP format documentation:
//! https://gtamp.com/gta2/gta2-gmp-map-file-format/
//!
//! Map is fixed 256x256x8 blocks. Uses column-based compression (CMAP/DMAP).

/// A 256x256x8 map of blocks.
#[derive(Debug, Clone)]
pub struct GmpMap {
    /// For each (x,y) on the ground: offset into column array, or 0 if air.
    ///
    /// Stored row-major on the heap: a 128 KiB inline array makes
    /// `parse_gmp`'s return value overflow the 2 MiB test-thread stack in
    /// debug builds.
    pub base: Vec<[u16; 256]>,
    /// Parsed columns: indexed by y * 256 + x, None if air at ground level.
    pub columns: Vec<Option<Column>>,
    /// Distinct block definitions referenced by block numbers.
    pub blocks: Vec<BlockInfo>,
    /// Static point lights from the GMP `LGHT` chunk.
    pub lights: Vec<MapLight>,
}

/// A static point light from the GMP `LGHT` chunk.
///
/// Record layout (16 bytes, `gmp_map_light`):
/// `u32 argb` (0x00RRGGBB), `s16 x,y,z,radius` in 1/128 tile units,
/// `u8 intensity`, `u8 jitter`, `u8 on_time`, `u8 off_time`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapLight {
    /// Linear RGB colour, each channel 0..1 (alpha is unused in the file).
    pub color: [f32; 3],
    /// World position in tiles.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Radius in tiles (the file stores 1/128 tile units).
    pub radius: f32,
    /// Intensity 0..1.
    pub intensity: f32,
    /// Blink timing; 0 on_time means the light is not animated.
    pub on_time: u8,
    pub off_time: u8,
    pub jitter: u8,
}

/// Per-level lighting parameters stored in the mission script.
///
/// The GMP has no ambient field: each level's `.scr` sets the ambient level
/// with `SET_AMBIENT` (opcode 226) and optionally the global face-shading
/// level with `SET_SHADING_LEV` (opcode 373) when the level starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrLighting {
    /// Ambient level, 0..1.
    pub ambient: f32,
    /// Global face-shading level passed to `set_shading_lev_4E9DB0`.
    pub shading_level: u8,
}

/// Where a level script spawns the player.
///
/// GTA2 stores this as a `PLAYER_PED` command (opcode 5) in the level's
/// `.scr`. It is not derived from the map centre: each area and bonus stage
/// has its own hard-coded position. `ScriptThread::SCRCMD_PLAYER_PED_503A20`
/// passes the record straight to `SpawnPedAt`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerStart {
    /// World x in tiles.
    pub x: f32,
    /// World y in tiles.
    pub y: f32,
    /// Feet height in tiles, or `None` when the script uses the 255.0
    /// "snap to ground" sentinel.
    pub z: Option<f32>,
    /// Facing direction in degrees (`Ang16` is 4 units per degree).
    pub rotation: f32,
    /// Ped remap / skin number (25 for the player ped).
    pub remap: u8,
}

impl PlayerStart {
    /// Resolve the spawn position against a loaded map, computing the ground
    /// height when the script asked for it.
    pub fn position(&self, map: &GmpMap) -> [f32; 3] {
        let z = self
            .z
            .or_else(|| map.ground_z(self.x, self.y))
            .unwrap_or(0.0);
        [self.x, self.y, z]
    }
}

/// A vertical column of blocks at a single (x,y) ground position.
#[derive(Debug, Clone)]
pub struct Column {
    /// One past the highest occupied level of the column (0-8).
    ///
    /// Note: this is NOT the number of blocks. The column occupies levels
    /// `offset .. height` (exclusive), so `block_ids.len() == height - offset`.
    pub height: u8,
    /// Lowest occupied level (number of empty blocks at the bottom).
    pub offset: u8,
    /// Block numbers at z=offset, z=offset+1, ..., z=height-1.
    pub block_ids: Vec<u16>,
}

/// A single block with 5 faces and properties.
#[derive(Debug, Clone, Copy)]
pub struct BlockInfo {
    /// Left face: 16-bit packed value (tile in bits 0-9, flags in bits 10-15).
    pub left: u16,
    /// Right face.
    pub right: u16,
    /// Top face.
    pub top: u16,
    /// Bottom face.
    pub bottom: u16,
    /// Lid face (top surface).
    pub lid: u16,
    /// Arrow bitmap for traffic routing.
    pub arrows: u8,
    /// Slope type.
    pub slope_type: u8,
}

impl BlockInfo {
    /// Surface type stored in the low two bits of the slope byte.
    pub fn block_type(&self) -> BlockType {
        BlockType::from_slope_byte(self.slope_type)
    }
}

/// Surface type of a block, matching the engine's `gmp_slope_type`.
///
/// This lives in the low two bits of the slope byte and tells the game where
/// peds walk and cars drive; it does not select textures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockType {
    /// Empty space (walk-through).
    Air = 0,
    /// Where cars drive.
    Road = 1,
    /// Where peds walk.
    Pavement = 2,
    /// Buildings and other areas with no traffic.
    Field = 3,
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

/// Direction in which a gradient-slope lid rises.
///
/// Matches `gmp_map_slope::field_0_gradient_direction` / the engine's
/// `car_surface_type` values (`NORTH_1` .. `EAST_4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlopeDirection {
    North,
    South,
    West,
    East,
}

/// A gradient slope block's lid geometry within its 1-unit cell.
///
/// The engine's `gGmpSlopes_6F5BA8` table stores a gradient direction, a
/// gradient size (1, 2 or 8 steps per tile) and a level (which step this
/// block occupies). `lower` and `higher` are the lid heights at the low and
/// high edges of the cell, as fractions of one block height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SlopeGradient {
    pub direction: SlopeDirection,
    pub lower: f32,
    pub higher: f32,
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

impl GmpMap {
    /// The block at absolute level `z` in the column at (x, y).
    ///
    /// Returns `None` for out-of-range coordinates, levels outside the
    /// column, and block id 0 (which the map format uses for air).
    pub fn block_at(&self, x: i32, y: i32, z: i32) -> Option<&BlockInfo> {
        if !(0..256).contains(&x) || !(0..256).contains(&y) {
            return None;
        }
        let column = self.columns[y as usize * 256 + x as usize].as_ref()?;
        let idx = z - column.offset as i32;
        if idx < 0 {
            return None;
        }
        let block_id = *column.block_ids.get(idx as usize)?;
        if block_id == 0 {
            return None;
        }
        self.blocks.get(block_id as usize)
    }

    /// Height of the walkable surface at world position (x, y), in tiles.
    ///
    /// Mirrors `Map_0x370::FindGroundZForCoord_4E5B60`: take the highest
    /// non-air block in the column and return its top. Flat blocks end at
    /// `level + 1`; gradient slopes interpolate across the cell with
    /// `UpdateZFromSlopeAtCoord_4E5BF0` (including the 1/64 minimum height).
    pub fn ground_z(&self, x: f32, y: f32) -> Option<f32> {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
            return None;
        }
        let column = self.columns[yi as usize * 256 + xi as usize].as_ref()?;

        for (i, &block_id) in column.block_ids.iter().enumerate().rev() {
            if block_id == 0 {
                continue;
            }
            let Some(block) = self.blocks.get(block_id as usize) else {
                continue;
            };
            if block.block_type() == BlockType::Air {
                continue;
            }
            let level = column.offset as i32 + i as i32;
            return match slope_gradient(block.slope_type) {
                Some(slope) => {
                    let mut relative = slope.height(x - xi as f32, y - yi as f32);
                    if relative == 0.0 {
                        relative = 1.0 / 64.0;
                    }
                    Some(level as f32 + relative)
                }
                None => Some(level as f32 + 1.0),
            };
        }
        None
    }
}

/// Parse a GMP file's CMAP chunk.
pub fn parse_gmp(data: &[u8]) -> Result<GmpMap, String> {
    if data.len() < 6 || &data[0..4] != b"GBMP" {
        return Err("Not a valid GMP file (missing GBMP magic)".to_string());
    }

    // PC maps contain both a legacy 16-bit CMAP and the authoritative 32-bit
    // DMAP chunk. The CMAP is limited to 65536 column words and can be
    // truncated, so always prefer DMAP when present.
    let mut map = if let Some(dmap_offset) = find_chunk(data, b"DMAP") {
        if dmap_offset + 8 <= data.len() {
            let dmap_size = u32::from_le_bytes([
                data[dmap_offset + 4],
                data[dmap_offset + 5],
                data[dmap_offset + 6],
                data[dmap_offset + 7],
            ]) as usize;
            if dmap_offset + 8 + dmap_size <= data.len() {
                let dmap_data = &data[dmap_offset + 8..dmap_offset + 8 + dmap_size];
                parse_dmap(dmap_data)?
            } else {
                return Err("DMAP chunk exceeds file size".to_string());
            }
        } else {
            return Err("truncated DMAP chunk header".to_string());
        }
    } else {
        // Fallback: CMAP chunk
        let cmap_offset = find_chunk(data, b"CMAP").ok_or("Neither DMAP nor CMAP chunk found")?;
        let cmap_size = u32::from_le_bytes([
            data[cmap_offset + 4],
            data[cmap_offset + 5],
            data[cmap_offset + 6],
            data[cmap_offset + 7],
        ]) as usize;
        if cmap_offset + 8 + cmap_size > data.len() {
            return Err("CMAP chunk exceeds file size".to_string());
        }
        let cmap_data = &data[cmap_offset + 8..cmap_offset + 8 + cmap_size];
        parse_cmap(cmap_data)?
    };

    map.lights = parse_lights(data);
    Ok(map)
}

/// Parse the GMP `LGHT` chunk into static point lights.
///
/// `LGHT` records are 16 bytes; coordinates and radius are stored in 1.8.7
/// fixed point (divide by 128 to get tiles). The alpha byte of the colour is
/// unused by the engine and is ignored here.
fn parse_lights(data: &[u8]) -> Vec<MapLight> {
    let Some(chunk) = find_chunk_data(data, b"LGHT") else {
        return Vec::new();
    };
    let mut lights = Vec::with_capacity(chunk.len() / 16);
    for rec in chunk.chunks_exact(16) {
        let argb = u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]);
        let x = i16::from_le_bytes([rec[4], rec[5]]) as f32 / 128.0;
        let y = i16::from_le_bytes([rec[6], rec[7]]) as f32 / 128.0;
        let z = i16::from_le_bytes([rec[8], rec[9]]) as f32 / 128.0;
        let radius = i16::from_le_bytes([rec[10], rec[11]]) as f32 / 128.0;
        lights.push(MapLight {
            color: [
                ((argb >> 16) & 0xFF) as f32 / 255.0,
                ((argb >> 8) & 0xFF) as f32 / 255.0,
                (argb & 0xFF) as f32 / 255.0,
            ],
            x,
            y,
            z,
            radius: radius.max(0.0),
            intensity: rec[12] as f32 / 255.0,
            jitter: rec[13],
            on_time: rec[14],
            off_time: rec[15],
        });
    }
    lights
}

/// Parse per-level ambient and face-shading level from a GTA2 mission script.
///
/// `.scr` layout (`ScriptManager::Load_512330`):
/// * `u16 base_pointers[6000]` — byte offsets into the script data;
/// * `u8 script_data[65536]`;
/// * `u16 string_table_size` + 5118-byte string table.
///
/// Commands share an 8-byte header (`s16 this, u16 type, s16 next, s16 ret`).
/// `SET_AMBIENT` (226) stores an `s32` level in 16.14 fixed point at +8 and a
/// `u16` fade time at +12; `SET_SHADING_LEV` (373) stores the level in the
/// `u16` at +10 (the second header's `type` word).
///
/// Returns `None` when the file is too short or no `SET_AMBIENT` is present.
pub fn parse_scr_lighting(data: &[u8]) -> Option<ScrLighting> {
    const BASE_POINTERS: usize = 6000;
    const SCRIPT_DATA_OFFSET: usize = BASE_POINTERS * 2; // 12000
    const SCRIPT_DATA_LEN: usize = 65536;
    if data.len() < SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN {
        return None;
    }
    let script = &data[SCRIPT_DATA_OFFSET..SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN];

    let mut ambient = None;
    let mut shading_level = 15u8;

    for i in 0..BASE_POINTERS {
        let off = u16::from_le_bytes([data[i * 2], data[i * 2 + 1]]) as usize;
        if off == 0 || off + 16 > script.len() {
            continue;
        }
        let cmd = &script[off..];
        let ty = u16::from_le_bytes([cmd[2], cmd[3]]);
        match ty {
            226 => {
                let level = i32::from_le_bytes([cmd[8], cmd[9], cmd[10], cmd[11]]);
                let time = u16::from_le_bytes([cmd[12], cmd[13]]);
                if (0..=16384).contains(&level) && time < 10_000 && ambient.is_none() {
                    ambient = Some(level as f32 / 16384.0);
                }
            }
            373 => {
                let level = u16::from_le_bytes([cmd[10], cmd[11]]);
                if level <= 255 {
                    shading_level = level as u8;
                }
            }
            _ => {}
        }
    }

    ambient.map(|ambient| ScrLighting { ambient, shading_level })
}

/// Parse the player's spawn from a level script.
///
/// Returns the first `PLAYER_PED` command (opcode 5), which every shipped
/// area and bonus script declares as command index 1. Layout:
///
/// ```text
/// +0x00 s16 cmd_this
/// +0x02 u16 type (= 5)
/// +0x04 s16 cmd_next
/// +0x06 s16 return_value
/// +0x08 u32 ped pointer (filled in at runtime)
/// +0x0C s32 x  (16.14 fixed point)
/// +0x10 s32 y
/// +0x14 s32 z  (255.0 means "snap to ground")
/// +0x18 u16 rotation (Ang16, 4 units per degree)
/// +0x1A s16 remap
/// ```
pub fn parse_scr_player_start(data: &[u8]) -> Option<PlayerStart> {
    const BASE_POINTERS: usize = 6000;
    const SCRIPT_DATA_OFFSET: usize = BASE_POINTERS * 2; // 12000
    const SCRIPT_DATA_LEN: usize = 65536;
    if data.len() < SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN {
        return None;
    }
    let script = &data[SCRIPT_DATA_OFFSET..SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN];

    for i in 0..BASE_POINTERS {
        let off = u16::from_le_bytes([data[i * 2], data[i * 2 + 1]]) as usize;
        if off == 0 || off + 0x1C > script.len() {
            continue;
        }
        let cmd = &script[off..];
        let ty = u16::from_le_bytes([cmd[2], cmd[3]]);
        if ty != 5 {
            continue;
        }

        let read_i32 = |at: usize| {
            i32::from_le_bytes([cmd[at], cmd[at + 1], cmd[at + 2], cmd[at + 3]])
        };
        let x = read_i32(0x0C) as f32 / 16384.0;
        let y = read_i32(0x10) as f32 / 16384.0;
        let z = read_i32(0x14) as f32 / 16384.0;
        let rotation = u16::from_le_bytes([cmd[0x18], cmd[0x19]]) as f32 / 4.0;
        let remap = i16::from_le_bytes([cmd[0x1A], cmd[0x1B]]) as u8;

        return Some(PlayerStart {
            x,
            y,
            z: if z == 255.0 { None } else { Some(z) },
            rotation,
            remap,
        });
    }
    None
}

/// Parse a DMAP (32-bit) compressed map chunk.
///
/// Layout: base[256][256] u32 (dword offsets into the column array),
/// u32 column_words, column array (dwords), u32 num_blocks, block_info[].
fn parse_dmap(dmap_data: &[u8]) -> Result<GmpMap, String> {
    let base_size = 256 * 256 * 4;
    if dmap_data.len() < base_size + 4 {
        return Err("DMAP data too short for base array".to_string());
    }

    let mut base = vec![[0u16; 256]; 256];
    let mut base_offsets = vec![0u32; 256 * 256];
    for y in 0..256 {
        for x in 0..256 {
            let i = y * 256 + x;
            let v = u32::from_le_bytes([
                dmap_data[i * 4],
                dmap_data[i * 4 + 1],
                dmap_data[i * 4 + 2],
                dmap_data[i * 4 + 3],
            ]);
            base_offsets[i] = v;
            base[y][x] = v.min(u16::MAX as u32) as u16;
        }
    }

    let mut offset = base_size;
    let column_words = u32::from_le_bytes([
        dmap_data[offset],
        dmap_data[offset + 1],
        dmap_data[offset + 2],
        dmap_data[offset + 3],
    ]) as usize;
    offset += 4;
    let column_start = offset;

    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    for y in 0..256 {
        for x in 0..256 {
            let col_ptr = base_offsets[y * 256 + x] as usize;
            if col_ptr == 0 {
                continue;
            }
            let col_data_offset = column_start + col_ptr * 4;
            if col_data_offset + 4 > dmap_data.len() {
                continue;
            }
            let height = dmap_data[col_data_offset];
            let col_offset = dmap_data[col_data_offset + 1];
            // bytes 2..3 are padding in DMAP.
            // `height` is the level one past the top of the column, so the
            // number of stored blocks is `height - offset`.
            let count = height.saturating_sub(col_offset) as usize;
            let mut block_ids = Vec::with_capacity(count);
            let blockd_start = col_data_offset + 4;
            for i in 0..count {
                let boff = blockd_start + i * 4;
                if boff + 4 > dmap_data.len() {
                    break;
                }
                block_ids.push(u32::from_le_bytes([
                    dmap_data[boff],
                    dmap_data[boff + 1],
                    dmap_data[boff + 2],
                    dmap_data[boff + 3],
                ]) as u16);
            }
            columns[y * 256 + x] = Some(Column { height, offset: col_offset, block_ids });
        }
    }

    let mut block_header = column_start + column_words * 4;
    if block_header + 4 > dmap_data.len() {
        return Err("DMAP column data exceeds chunk".to_string());
    }
    let num_blocks = u32::from_le_bytes([
        dmap_data[block_header],
        dmap_data[block_header + 1],
        dmap_data[block_header + 2],
        dmap_data[block_header + 3],
    ]) as usize;
    block_header += 4;

    let mut blocks = Vec::with_capacity(num_blocks);
    for i in 0..num_blocks {
        let boff = block_header + i * 12;
        if boff + 12 > dmap_data.len() {
            break;
        }
        blocks.push(read_block(dmap_data, boff));
    }

    Ok(GmpMap { base, columns, blocks, lights: Vec::new() })
}

/// Parse a legacy CMAP (16-bit) compressed map chunk.
fn parse_cmap(cmap_data: &[u8]) -> Result<GmpMap, String> {
    // base[256][256] as UInt16 = 131,072 bytes
    let base_size = 256 * 256 * 2;
    if cmap_data.len() < base_size {
        return Err("CMAP data too short for base array".to_string());
    }

    let mut base = vec![[0u16; 256]; 256];
    for y in 0..256 {
        for x in 0..256 {
            base[y][x] = u16::from_le_bytes([cmap_data[y * 512 + x * 2], cmap_data[y * 512 + x * 2 + 1]]);
        }
    }

    let mut offset = base_size;
    let column_words = u16::from_le_bytes([cmap_data[offset], cmap_data[offset + 1]]) as usize;
    offset += 2;

    // Parse columns referenced by base[]
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    for y in 0..256 {
        for x in 0..256 {
            let col_ptr = base[y][x];
            if col_ptr == 0 {
                continue; // air
            }
            // col_ptr is an index into the column array (word offset)
            let col_data_offset = offset + col_ptr as usize * 2;
            if col_data_offset + 2 > cmap_data.len() {
                continue;
            }
            let height = cmap_data[col_data_offset] as u8;
            let col_offset = cmap_data[col_data_offset + 1] as u8;
            // `height` is one past the top level, not the block count.
            let count = height.saturating_sub(col_offset) as usize;
            let mut block_ids = Vec::with_capacity(count);
            let blockd_start = col_data_offset + 2;
            for i in 0..count {
                let boff = blockd_start + i * 2;
                if boff + 2 > cmap_data.len() {
                    break;
                }
                block_ids.push(u16::from_le_bytes([cmap_data[boff], cmap_data[boff + 1]]));
            }
            columns[y * 256 + x] = Some(Column { height, offset: col_offset, block_ids });
        }
    }

    // After column data: num_blocks (UInt16)
    // Scan column data to find where it ends. Each column entry is:
    //   UInt8 height, UInt8 offset, UInt16 blockd[height - offset]
    //   = 2 + (height - offset)*2 bytes = (1 + height - offset) words
    let mut col_scan = offset;
    let mut words_consumed: usize = 0;
    while words_consumed < column_words && col_scan + 2 <= cmap_data.len() {
        let h = cmap_data[col_scan] as usize;
        let o = cmap_data[col_scan + 1] as usize;
        let count = h.saturating_sub(o);
        let col_size_words = 1 + count;
        col_scan += 2 + count * 2;
        words_consumed += col_size_words;
    }

    let num_blocks = u16::from_le_bytes([cmap_data[col_scan], cmap_data[col_scan + 1]]) as usize;
    let block_data_start = col_scan + 2;

    let mut blocks = Vec::with_capacity(num_blocks);
    for i in 0..num_blocks {
        let boff = block_data_start + i * 12;
        if boff + 12 > cmap_data.len() {
            break;
        }
        blocks.push(read_block(cmap_data, boff));
    }

    Ok(GmpMap { base, columns, blocks, lights: Vec::new() })
}

/// Read one 12-byte block_info record.
fn read_block(data: &[u8], boff: usize) -> BlockInfo {
    let left = u16::from_le_bytes([data[boff], data[boff + 1]]);
    let right = u16::from_le_bytes([data[boff + 2], data[boff + 3]]);
    let top = u16::from_le_bytes([data[boff + 4], data[boff + 5]]);
    let bottom = u16::from_le_bytes([data[boff + 6], data[boff + 7]]);
    let lid = u16::from_le_bytes([data[boff + 8], data[boff + 9]]);
    let arrows = data[boff + 10];
    let slope_type = data[boff + 11];
    BlockInfo { left, right, top, bottom, lid, arrows, slope_type }
}

/// Find a 4-byte ASCII chunk marker in the GMP file.
fn find_chunk(data: &[u8], marker: &[u8]) -> Option<usize> {
    if marker.len() != 4 {
        return None;
    }
    for i in 0..data.len().saturating_sub(3) {
        if &data[i..i + 4] == marker {
            return Some(i);
        }
    }
    None
}

/// Walk the GMP chunk list from the end of the 6-byte header and return the
/// payload of the first chunk with `marker`.
fn find_chunk_data<'a>(data: &'a [u8], marker: &[u8; 4]) -> Option<&'a [u8]> {
    let mut off = 6usize;
    while off + 8 <= data.len() {
        let id = &data[off..off + 4];
        let size = u32::from_le_bytes([
            data[off + 4],
            data[off + 5],
            data[off + 6],
            data[off + 7],
        ]) as usize;
        let start = off + 8;
        let end = start.checked_add(size)?;
        if end > data.len() {
            return None;
        }
        if id == marker {
            return Some(&data[start..end]);
        }
        off = end;
    }
    None
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn test_partial_block_rects_match_engine() {
        const T: f32 = 3.0 / 8.0;
        const F: f32 = 5.0 / 8.0;
        // Slope index in bits 2-7; low two bits are the surface type.
        let cases = [
            (53u8, (0.0, T, 0.0, 1.0)),   // partial left
            (54, (F, 1.0, 0.0, 1.0)),     // partial right
            (55, (0.0, 1.0, 0.0, T)),     // partial top
            (56, (0.0, 1.0, F, 1.0)),     // partial bottom
            (57, (0.0, T, 0.0, T)),       // partial top-left
            (58, (F, 1.0, 0.0, T)),       // partial top-right
            (59, (F, 1.0, F, 1.0)),       // partial bottom-right
            (60, (0.0, T, F, 1.0)),       // partial bottom-left
            (61, (T, F, T, F)),           // partial centre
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

    #[test]
    fn test_wil_uses_dmap_with_full_coverage() {
        let data = std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/wil.gmp")
            .expect("wil.gmp should exist");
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
                b != 0
                    && (b as usize) < map.blocks.len()
                    && face_tile(map.blocks[b as usize].lid) > 0
            }) {
                with_lid += 1;
            }
        }
        assert_eq!(cells, 65535);
        assert_eq!(with_lid, cells, "every column needs a lid tile");
    }

    #[test]
    fn test_parse_lorne2e_gmp() {
        let data = std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/lorne2e.gmp")
            .expect("lorne2e.gmp should exist");
        let map = parse_gmp(&data).expect("lorne2e.gmp should parse");

        // Map should be 256x256
        assert_eq!(map.base.len(), 256);
        assert_eq!(map.base[0].len(), 256);

        // Most ground cells should have columns (non-zero base entries)
        let nonzero_count: usize = map.base.iter().flatten().filter(|&&v| v != 0).count();
        assert!(nonzero_count > 60000, "Most of 65536 cells should have columns");

        // Should have parsed some blocks
        assert!(!map.blocks.is_empty(), "Should have parsed block definitions");

        // Column at (0,0) should have a stack of blocks
        if let Some(ref col) = map.columns[0 * 256 + 0] {
            assert!(col.height > 0);
            assert!(!col.block_ids.is_empty());
        }
    }

    #[test]
    fn test_lght_chunk_parses_area_lights() {
        for (area, expected) in [("wil", 1982usize), ("ste", 1743), ("bil", 1646)] {
            let path = format!(
                "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/{area}.gmp"
            );
            let data = std::fs::read(&path).expect("area gmp should exist");
            let map = parse_gmp(&data).expect("area gmp should parse");
            assert_eq!(map.lights.len(), expected, "{area}: LGHT light count");
            let first = map.lights[0];
            assert!(first.radius > 0.0, "{area}: light radius");
            assert!(first.intensity > 0.0, "{area}: light intensity");
            assert!(
                first.color.iter().any(|c| *c > 0.0),
                "{area}: light colour"
            );
        }
    }

    #[test]
    fn test_scr_lighting_matches_level_scripts() {
        let base = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data";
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
            let data = std::fs::read(format!("{base}/{name}.scr"))
                .unwrap_or_else(|e| panic!("{name}.scr: {e}"));
            let lighting = parse_scr_lighting(&data)
                .unwrap_or_else(|| panic!("{name}.scr: no SET_AMBIENT"));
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
        let base = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data";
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
            let data = std::fs::read(format!("{base}/{name}.scr"))
                .unwrap_or_else(|e| panic!("{name}.scr: {e}"));
            let start = parse_scr_player_start(&data)
                .unwrap_or_else(|| panic!("{name}.scr: no PLAYER_PED"));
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
        let base = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data";
        // All three area starts are on flat level-1 ground, so the walkable
        // surface is z = 2.0. ste uses the 255 sentinel and must resolve to
        // the same height.
        for (name, x, y) in [("wil", 159.5, 139.5), ("ste", 113.5, 124.7), ("bil", 44.5, 102.0)] {
            let data = std::fs::read(format!("{base}/{name}.gmp"))
                .unwrap_or_else(|e| panic!("{name}.gmp: {e}"));
            let map = parse_gmp(&data).expect("gmp should parse");
            let z = map
                .ground_z(x, y)
                .unwrap_or_else(|| panic!("{name}: no ground at ({x}, {y})"));
            assert!((z - 2.0).abs() < 1e-3, "{name}: ground z {z}");
        }
    }
}