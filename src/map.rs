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
    /// Tile animations from the GMP `ANIM` chunk.
    pub tile_animations: Vec<TileAnimation>,
    /// Map objects from the GMP `MOBJ` chunk.
    pub map_objects: Vec<MapObject>,
    /// Zones from the GMP `ZONE` chunk (`gmp_map_zone`).
    pub zones: Vec<GmpZone>,
    /// For each zone, the index of its record in [`GmpMap::zone_infos`].
    ///
    /// The engine's `Map_0x370::field_330_pZoneArray`: only the navigation
    /// zones (types 1, 10 and 15) get a record, and zones that share a name
    /// share one record.  Everything else is 0, the default record.
    pub zone_info_indices: Vec<u8>,
    /// The deduplicated zone info records (`gmp_zone_info`).
    ///
    /// Index 0 is the default that applies outside every navigation zone.
    pub zone_infos: Vec<ZoneInfo>,
}

/// The type of the zones where the player comes back to life.
///
/// The maps put a zone of this type around every hospital: `wil` has six of
/// them (`restart1` … `restart6`), `ste` four and `bil` four
/// (`restart_game1` … `restart_game4`).  A dead player is taken to the
/// nearest one.
pub const RESTART_ZONE_TYPE: u8 = 16;

/// A zone from the GMP `ZONE` chunk.
///
/// The records are variable length (`Map_0x370::build_zone_list_4E90E0`):
///
/// ```text
/// u8 zone_type;   // `gmp_zone_type`
/// u8 x, y, w, h;  // tile rectangle, x/y inclusive, w/h in tiles
/// u8 name_length;
/// char name[name_length];
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GmpZone {
    /// The `gmp_zone_type` value (1 = navigation, 10 = information,
    /// 14 = gang, 15 = local navigation, ...).
    pub zone_type: u8,
    /// Left tile of the rectangle.
    pub x: u8,
    /// Top tile of the rectangle.
    pub y: u8,
    /// Width of the rectangle in tiles.
    pub w: u8,
    /// Height of the rectangle in tiles.
    pub h: u8,
    /// The zone name (the level script refers to zones by this name).
    pub name: String,
}

impl GmpZone {
    /// `gmp_map_zone::ContainsPoint_463020`.
    #[inline]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x as i32
            && y >= self.y as i32
            && x < self.x as i32 + self.w as i32
            && y < self.y as i32 + self.h as i32
    }

    /// The distance from the world point to the rectangle of the zone.
    ///
    /// The rectangle covers the tiles `x .. x + w` and `y .. y + h`, so the
    /// point inside the zone has the distance zero.
    pub fn distance_to(&self, x: f32, y: f32) -> f32 {
        let left = self.x as f32;
        let top = self.y as f32;
        let right = (self.x + self.w) as f32;
        let bottom = (self.y + self.h) as f32;
        let dx = (left - x).max(0.0).max(x - right);
        let dy = (top - y).max(0.0).max(y - bottom);
        (dx * dx + dy * dy).sqrt()
    }
}

/// The densities and character ratios of one zone (`gmp_zone_info`).
///
/// The values are `s16` in the engine; the script's `SET_ZONE_INFO` and the
/// `SET_*` commands modify them.  The defaults are the ones
/// `Map_0x370::do_process_loaded_zone_data_4E8E30` writes into every record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneInfo {
    /// `field_0_car_density`.
    pub car_density: i16,
    /// `field_2_goodcar_ratio`.
    pub good_car_ratio: i16,
    /// `field_4_badcar_ratio`.
    pub bad_car_ratio: i16,
    /// `field_6_policecar_ratio`.
    pub police_car_ratio: i16,
    /// `field_8_gangcar_ratio`.
    pub gang_car_ratio: i16,
    /// `field_A_ped_density`.
    pub ped_density: i16,
    /// `field_C_mugger_ratio` (per mille).
    pub mugger_ratio: i16,
    /// `field_E_carthief_ratio` (per mille).
    pub car_thief_ratio: i16,
    /// `field_10_elvis_ratio` (per mille).
    pub elvis_ratio: i16,
    /// `field_12_gangchar_ratio` (per mille).
    pub gang_char_ratio: i16,
    /// `field_14_policeped_ratio` (per mille).
    pub police_ped_ratio: i16,
}

impl Default for ZoneInfo {
    fn default() -> Self {
        Self {
            car_density: 500,
            good_car_ratio: 300,
            bad_car_ratio: 300,
            police_car_ratio: 100,
            gang_car_ratio: 0,
            ped_density: 500,
            mugger_ratio: 50,
            car_thief_ratio: 40,
            elvis_ratio: 10,
            gang_char_ratio: 200,
            police_ped_ratio: 40,
        }
    }
}

/// A map object from the GMP `MOBJ` chunk.
///
/// The engine's `gmp_map_object` (map_0x370.hpp) is a six byte record:
///
/// ```text
/// u16 x;          // the position, 1.7.9 fixed point (see `MapObject::new`)
/// u16 y;
/// u8  rotation;   // Ang8: 0..255 maps the circle onto 0..360 degrees
/// u8  object_type;// the index into the style file's object info
/// ```
///
/// `Map_0x370::SpawnMapObjects_4DFB90` turns every record into a physics
/// object that sits on the ground at its position:
/// `FindGroundZForCoord_4E5B60` gives the height, so the object is never
/// placed in mid air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapObject {
    /// World position in tiles.
    pub x: f32,
    /// World position in tiles.
    pub y: f32,
    /// The rotation in degrees: the engine's `Ang8` scaled to degrees
    /// (0 = south, growing counter-clockwise, like `Ang16`).
    pub rotation: f32,
    /// The object type - the index into the style file's object info.
    pub object_type: u8,
}

impl MapObject {
    /// Decode one `MOBJ` record.
    ///
    /// The position is a 16 bit fixed point number in the map's 1.8.7
    /// format: the upper nine bits are the block (with a sign) and the
    /// lower seven bits the position inside it.  The engine reads it with
    /// `Fix16::ctor_462ED0`, which shifts the value left by seven and
    /// treats it as a `Fix16` (a 2.14 fixed point number), so the stored
    /// value is the position in 1/128 of a tile.
    pub fn new(x: u16, y: u16, rotation: u8, object_type: u8) -> Self {
        Self {
            x: x as f32 / 128.0,
            y: y as f32 / 128.0,
            // `Ang8::convert_to_ang16` maps the 256 steps of an `Ang8` onto
            // the 1440 units of an `Ang16`.
            rotation: rotation as f32 * 360.0 / 256.0,
            object_type,
        }
    }
}

/// A tile animation from the GMP `ANIM` chunk.///
/// The engine's `gmp_tile_animation` (map_0x370.hpp:244) is a variable
/// length record:
///
/// ```text
/// u16 base;         // the tile in the map that is remapped to the frames
/// u8  frame_rate;   // logic ticks each frame is shown for
/// u8  repeat;       // number of plays, 0 = forever
/// u8  anim_length;  // number of tiles in the animation
/// u8  unused;
/// u16 tiles[anim_length];
/// ```
///
/// The engine registers every animation with `TileAnimManager` and remaps
/// the base tile to the current frame's tile
/// (`TileAnim::ApplyCurrentFrame_5BC150` -> `gtx_0x106C::SetTileRemap_5AA930`),
/// so every use of the base tile in the map shows the same frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileAnimation {
    /// The base tile - the tile in the map that is remapped to the frames.
    pub base: u16,
    /// How many logic ticks each frame is shown for.
    pub frame_rate: u8,
    /// How often the animation is played; 0 means forever.
    pub repeat: u8,
    /// The tiles that make up the animation.
    pub tiles: Vec<u16>,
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
    /// Facing direction in degrees: the engine's `Ang16` (4 units per
    /// degree, 0 = south, growing counter-clockwise).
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

/// The cell boundary a move crosses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Crossing {
    /// Between two columns (an x boundary).
    Vertical,
    /// Between two rows (a y boundary).
    Horizontal,
}

/// One of the four vertical faces of a block.
///
/// The engine names them relative to the cell: `left` is the west face at
/// `x`, `right` the east face at `x + 1`, `top` the north face at `y` and
/// `bottom` the south face at `y + 1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaceSide {
    Left,
    Right,
    Top,
    Bottom,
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

    /// The highest block of the column at (x, y) and the level it is at.
    ///
    /// The engine's `Map_0x370::FindHighestBlockForCoord_4E4C30`: the
    /// traffic spawner looks at the highest block of a column to find out
    /// whether there is a road there.
    pub fn highest_block_at(&self, x: i32, y: i32) -> Option<(i32, &BlockInfo)> {
        if !(0..256).contains(&x) || !(0..256).contains(&y) {
            return None;
        }
        let column = self.columns[y as usize * 256 + x as usize].as_ref()?;
        for (i, &block_id) in column.block_ids.iter().enumerate().rev() {
            if block_id == 0 {
                continue;
            }
            let block = self.blocks.get(block_id as usize)?;
            let level = column.offset as i32 + i as i32;
            return Some((level, block));
        }
        None
    }

    /// The block under the feet of a ped at (x, y, z).
    ///
    /// The block whose top the ped stands on: the highest block of the
    /// column whose walkable top is not above the feet.  The ped has to
    /// stand on the block, so a block that is more than [`MAX_STEP_UP`]
    /// below the feet does not count - a ped that falls into the sea is
    /// not in the water until they reach it.
    ///
    /// The engine asks for the block under the ped the same way
    /// (`FUN_00465650`), and the lid tile of that block is the tile the
    /// ped walks on.  The block is found without looking at its surface
    /// type: the engine's block fetch does not care about it either, and
    /// the sea of `wil` has blocks of every surface type.
    pub fn block_under(&self, x: f32, y: f32, z: f32) -> Option<&BlockInfo> {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
            return None;
        }
        let column = self.columns[yi as usize * 256 + xi as usize].as_ref()?;
        let x_off = x - xi as f32;
        let y_off = y - yi as f32;

        for (i, &block_id) in column.block_ids.iter().enumerate().rev() {
            if block_id == 0 {
                continue;
            }
            let Some(block) = self.blocks.get(block_id as usize) else {
                continue;
            };
            let level = column.offset as i32 + i as i32;
            let Some(top) = walkable_top(block, level, x_off, y_off) else {
                continue;
            };
            if top > z + 1e-4 {
                // The block is above the feet: the ped walks under it.
                continue;
            }
            if z - top > MAX_STEP_UP {
                // The block is too far below the feet: the ped is in the air.
                return None;
            }
            return Some(block);
        }
        None
    }

    /// Height of the walkable surface at world position (x, y), in tiles.
    ///
    /// Mirrors `Map_0x370::FindGroundZForCoord_4E5B60`: take the highest
    /// non-air block in the column and return its top. Flat blocks end at
    /// `level + 1`; gradient slopes interpolate across the cell with
    /// `UpdateZFromSlopeAtCoord_4E5BF0` (including the 1/64 minimum height).
    ///
    /// This is the raw ground query used when a level spawns the player.  It
    /// can return a roof that is far above the player, so movement uses
    /// [`Self::ground_z_near`] instead.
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

    /// Height of the highest walkable surface at (x, y) that a player at
    /// `from_z` can reach without climbing more than [`MAX_STEP_UP`].
    ///
    /// Unlike [`Self::ground_z`] this ignores diagonal-wall tops and surfaces
    /// above the player's step height, so walking into a building stops at the
    /// pavement instead of teleporting onto the roof.  It still allows walking
    /// under an overhang: only the surfaces below `from_z + MAX_STEP_UP` are
    /// considered, so a bridge deck above the player is ignored.
    ///
    /// Returns `None` when the column has no reachable walkable surface (air,
    /// out of bounds, or only a wall top).
    pub fn ground_z_near(&self, x: f32, y: f32, from_z: f32) -> Option<f32> {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
            return None;
        }
        let column = self.columns[yi as usize * 256 + xi as usize].as_ref()?;
        let x_off = x - xi as f32;
        let y_off = y - yi as f32;
        let limit = from_z + MAX_STEP_UP;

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
            let Some(top) = walkable_top(block, level, x_off, y_off) else {
                continue;
            };
            if top <= limit + 1e-4 {
                return Some(top);
            }
        }
        None
    }

    /// Whether the vertical face `side` of the block at (x, y, level) has the
    /// wall bit (bit 10), which stops peds, cars and objects.
    #[inline]
    pub fn face_wall_at(&self, x: i32, y: i32, level: i32, side: FaceSide) -> bool {
        self.block_at(x, y, level)
            .map_or(false, |block| face_wall(block.face(side)))
    }

    /// Whether the vertical face `side` of the block at (x, y, level) stops
    /// bullets (bit 11).
    ///
    /// A wall without the bullet bit is a wall the bullets pass through -
    /// a fence, for example.
    #[inline]
    pub fn face_bullet_wall_at(&self, x: i32, y: i32, level: i32, side: FaceSide) -> bool {
        self.block_at(x, y, level)
            .map_or(false, |block| face_bullet_wall(block.face(side)))
    }

    /// Whether a bullet flying at `level` is stopped by the vertical face
    /// `side` of the block at (x, y).
    ///
    /// `Map_0x370::SpriteHitsBlockFacesInArea_4E1A30` tests the faces of
    /// `GetEffectiveBlock_4DFE60`, not of the raw block:
    ///
    /// * a partial block (slope bits `0xD4..=0xF4` - a step shorter than a
    ///   whole level) is air, so the bullets fly over it;
    /// * a diagonal wall (slope bits `0xC4..=0xD0`) is replaced by a solid
    ///   block, so every one of its faces stops the bullets;
    /// * a gradient slope does not block the faces across its gradient - the
    ///   bullets fly along the ramp - only the face of its tall edge.
    ///
    /// The remaining faces use the bullet bit (bit 11), so a fence lets the
    /// bullets through.
    pub fn face_blocks_bullet_at(&self, x: i32, y: i32, level: i32, side: FaceSide) -> bool {
        let Some(block) = self.block_at(x, y, level) else {
            return false;
        };
        let bits = slope_bits(block.slope_type);
        if (0xD4..=0xF4).contains(&bits) {
            return false;
        }
        if (0xC4..=0xD0).contains(&bits) {
            return true;
        }
        if let Some(gradient) = slope_gradient(block.slope_type) {
            let across_gradient = match gradient.direction {
                SlopeDirection::North | SlopeDirection::South => {
                    matches!(side, FaceSide::Left | FaceSide::Right)
                }
                SlopeDirection::West | SlopeDirection::East => {
                    matches!(side, FaceSide::Top | FaceSide::Bottom)
                }
            };
            if across_gradient {
                return false;
            }
        }
        face_bullet_wall(block.face(side))
    }

    /// Whether the cell (x, y) has ground at `level`.
    ///
    /// The engine's `GetBlockTypeAtCoord_420420` returns the block's surface
    /// type, and `AIR` means "no ground".  A block whose slope lives in the
    /// block above (the slope byte 0xFC) has no surface of its own, but it
    /// carries the floor that the slope starts from - and that floor is
    /// drawn, so the ped walks on it.
    pub fn has_ground_at(&self, x: i32, y: i32, level: i32) -> bool {
        match self.block_at(x, y, level) {
            Some(block) => {
                block.block_type() != BlockType::Air || (block.slope_type & 0xFC) == 0xFC
            }
            None => false,
        }
    }

    /// The height of the ground below (x, y, z).
    ///
    /// `Map_0x370::FindGroundZBelowCoord_4E4D40`: the top of the highest
    /// non-air block at or below `z - 1`, with the slope adjustment.  When
    /// there is no block at all the engine returns 1.0 - a height above the
    /// ped, so that the fall goes on.
    pub fn ground_z_below(&self, x: f32, y: f32, z: f32) -> f32 {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let mut level = z.floor() as i32 - 1;
        let mut found = None;
        while level >= 0 {
            if let Some(block) = self.block_at(xi, yi, level) {
                if block.block_type() != BlockType::Air {
                    found = Some((level, block));
                    break;
                }
            }
            level -= 1;
        }
        let Some((level, block)) = found else {
            return 1.0;
        };
        if let Some(slope) = slope_gradient(block.slope_type) {
            let mut relative = slope.height(x - xi as f32, y - yi as f32);
            if relative == 0.0 {
                relative = 1.0 / 64.0;
            }
            return level as f32 + relative;
        }
        (level + 1) as f32
    }

    /// `Map_0x370::GetGroundZBelowCoord_4E5030`.  Like [`Self::ground_z_below`]
    /// but returns 0 when there is no block at all.
    pub fn ground_z_below_or_zero(&self, x: f32, y: f32, z: f32) -> f32 {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let mut level = z.floor() as i32 - 1;
        let mut found = None;
        while level >= 0 {
            if let Some(block) = self.block_at(xi, yi, level) {
                if block.block_type() != BlockType::Air {
                    found = Some((level, block));
                    break;
                }
            }
            level -= 1;
        }
        let Some((level, block)) = found else {
            return 0.0;
        };
        if let Some(slope) = slope_gradient(block.slope_type) {
            let mut relative = slope.height(x - xi as f32, y - yi as f32);
            if relative == 0.0 {
                relative = 1.0 / 64.0;
            }
            return level as f32 + relative;
        }
        (level + 1) as f32
    }

    /// Whether (x, y) is inside the solid half of a diagonal-wall block at
    /// `level`.
    #[inline]
    pub fn diagonal_solid_at(&self, x: f32, y: f32, level: i32) -> bool {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let Some(block) = self.block_at(xi, yi, level) else {
            return false;
        };
        diagonal_solid_half(block, x - xi as f32, y - yi as f32)
    }

    /// Whether a move from (from_x, from_y) to (to_x, to_y) at feet height
    /// `z` crosses a wall face or a diagonal wall.
    ///
    /// The player is a point.  Both faces on each crossed cell boundary are
    /// checked, because a wall bit may be stored on either the solid block or
    /// the tile behind the diagonal.  Axis-separated callers get exact results;
    /// a diagonal move checks the destination row/column.
    ///
    /// Two block levels are tested: the one containing the feet and the one
    /// above.  On flat ground (`z = L + 1`) both are `L + 1`, the block that
    /// carries the wall faces.  On a gradient slope (`z = L + h`) they are `L`
    /// and `L + 1`, so the slope's own side faces and the wall above it both
    /// collide.
    ///
    /// The exception is the top step of a slope: the ped that walks up it
    /// lands on the level above the target, so the faces at its current level
    /// cannot block it (see [`Self::step_up_allowed`]).
    pub fn wall_blocks_move(&self, from_x: f32, from_y: f32, to_x: f32, to_y: f32, z: f32) -> bool {
        let feet_level = z.floor() as i32;
        let above_level = collision_level(z);
        let fx = from_x.floor() as i32;
        let fy = from_y.floor() as i32;
        let tx = to_x.floor() as i32;
        let ty = to_y.floor() as i32;

        if tx != fx
            && self.wall_blocks_crossing(
                fx,
                fy,
                tx,
                ty,
                feet_level,
                above_level,
                Crossing::Vertical,
            )
        {
            return true;
        }
        if ty != fy
            && self.wall_blocks_crossing(
                fx,
                fy,
                tx,
                ty,
                feet_level,
                above_level,
                Crossing::Horizontal,
            )
        {
            return true;
        }
        // Diagonal walls are solid regardless of their wall bits.  Only the
        // destination is tested so a ped that somehow starts inside the solid
        // half can still move out.
        self.diagonal_solid_at(to_x, to_y, feet_level)
            || (above_level != feet_level && self.diagonal_solid_at(to_x, to_y, above_level))
    }

    /// Whether the cell boundary the move crosses is blocked by a wall.
    ///
    /// `crossing` selects the boundary: a vertical one (between two
    /// columns) or a horizontal one (between two rows).
    fn wall_blocks_crossing(
        &self,
        fx: i32,
        fy: i32,
        tx: i32,
        ty: i32,
        feet_level: i32,
        above_level: i32,
        crossing: Crossing,
    ) -> bool {
        // The cell the ped is leaving, the face of it on the boundary, the
        // cell it is entering and the face of that one.
        let (src_x, src_y, src_face, dst_x, dst_y, dst_face) = match crossing {
            Crossing::Vertical => {
                if tx > fx {
                    (fx, fy, FaceSide::Right, tx, ty, FaceSide::Left)
                } else {
                    (fx, fy, FaceSide::Left, tx, ty, FaceSide::Right)
                }
            }
            Crossing::Horizontal => {
                if ty > fy {
                    (fx, fy, FaceSide::Bottom, tx, ty, FaceSide::Top)
                } else {
                    (fx, fy, FaceSide::Top, tx, ty, FaceSide::Bottom)
                }
            }
        };

        // The direction of the move: the slope that rises in this direction
        // is the one the ped walks up.
        let rise = match crossing {
            Crossing::Vertical => {
                if tx > fx {
                    SlopeDirection::East
                } else {
                    SlopeDirection::West
                }
            }
            Crossing::Horizontal => {
                if ty > fy {
                    SlopeDirection::South
                } else {
                    SlopeDirection::North
                }
            }
        };

        // The top step of a slope that rises in the direction of the move:
        // the ped steps up onto the level above the target, so the faces at
        // its current level - the slope's own high-side wall and the
        // target's wall - are below its new position and cannot block it.
        // The engine decides the step by the block above the target
        // (`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130`).
        let source_slope = self
            .block_at(src_x, src_y, feet_level)
            .and_then(|block| slope_gradient(block.slope_type));
        if let Some(slope) = source_slope {
            // `higher == 1.0` is the engine's "gradient level 0": the top
            // step of the slope, the one that reaches the full height of its
            // block.
            if slope.higher >= 1.0 && slope.direction == rise {
                if !self.step_up_allowed(dst_x, dst_y, feet_level, above_level) {
                    return true;
                }
                // The ped lands on the level above the target: the walls at
                // that level still stop it.
                return self.face_wall_at(src_x, src_y, above_level, src_face)
                    || self.face_wall_at(dst_x, dst_y, above_level, dst_face);
            }
        }

        // The ordinary move: the wall bit of the crossed faces at the ped's
        // own level stops it.
        if self.face_wall_at(src_x, src_y, feet_level, src_face)
            || self.face_wall_at(dst_x, dst_y, feet_level, dst_face)
        {
            return true;
        }

        // Check walls above the destination
        if self.face_wall_at(src_x, src_y, above_level, src_face)
            || self.face_wall_at(dst_x, dst_y, above_level, dst_face)
        {
            return true;
        }
        false
    }

    /// Whether a car that moves from (from_x, from_y) to (to_x, to_y) at
    /// feet height `z` crosses a wall.
    ///
    /// The cars do not use the rule of the pedestrians
    /// ([`Self::wall_blocks_move`]) but the rule of the sprite movement
    /// region of the engine (`Map_0x370::IsTileBlockedForSprite_4E1E00`,
    /// called by `Sprite::CheckSpriteMovementRegion_5A2500` through
    /// `Map_0x370::IsMovementRegionBlocked_4E4460`).  It differs in three
    /// points from the rule of the pedestrians:
    ///
    /// * The face of the **top step** of a slope (the gradient level 0) on
    ///   the side the slope rises to is the face of the block **above** the
    ///   slope.  The face of the slope itself is the edge of the ramp: it
    ///   does not stop the car, so the car can drive down the ramp.
    /// * The faces **across** the gradient never stop the car: the north
    ///   and south faces of an east-west slope and the east and west faces
    ///   of a north-south slope are open, the car drives sideways over the
    ///   ramp.
    /// * The neighbour on the high side of the top step of a slope is
    ///   looked up **one level higher**: the ground there is one step up.
    ///
    /// The level of the faces is the level of the space the car is in: the
    /// feet height rounded down (`mZpos.ToInt()`).  A car on a flat floor
    /// at `z = L + 1` is in the space of the level `L + 1` and meets the
    /// walls of that level; a car on a slope at `z = L + h` is in the space
    /// of the level `L`.
    pub fn car_wall_blocks_move(
        &self,
        from_x: f32,
        from_y: f32,
        to_x: f32,
        to_y: f32,
        z: f32,
    ) -> bool {
        let z_level = z.floor() as i32;
        let fx = from_x.floor() as i32;
        let fy = from_y.floor() as i32;
        let tx = to_x.floor() as i32;
        let ty = to_y.floor() as i32;

        if tx != fx && self.car_wall_blocks_crossing(fx, fy, tx, ty, z_level, Crossing::Vertical) {
            return true;
        }
        if ty != fy && self.car_wall_blocks_crossing(fx, fy, tx, ty, z_level, Crossing::Horizontal)
        {
            return true;
        }
        // The diagonal walls are solid whatever their wall bits say; the
        // engine puts an invisible object on them.  Only the destination is
        // tested, so a car that starts inside the solid half can still
        // move out.
        self.diagonal_solid_at(to_x, to_y, z_level)
            || (z.fract() != 0.0 && self.diagonal_solid_at(to_x, to_y, z_level + 1))
    }

    /// Whether the cell boundary the car crosses is blocked by a wall.
    ///
    /// The faces of the two cells are checked with the rules of the engine
    /// for the slopes (see [`Self::car_wall_blocks_move`]).
    fn car_wall_blocks_crossing(
        &self,
        fx: i32,
        fy: i32,
        tx: i32,
        ty: i32,
        z_level: i32,
        crossing: Crossing,
    ) -> bool {
        // The cell the car is leaving, the face of it on the boundary, the
        // cell it is entering and the face of that one.  `towards` is the
        // direction the car drives to.
        let (src_x, src_y, src_face, dst_x, dst_y, dst_face, towards) = match crossing {
            Crossing::Vertical => {
                if tx > fx {
                    (
                        fx,
                        fy,
                        FaceSide::Right,
                        tx,
                        ty,
                        FaceSide::Left,
                        SlopeDirection::East,
                    )
                } else {
                    (
                        fx,
                        fy,
                        FaceSide::Left,
                        tx,
                        ty,
                        FaceSide::Right,
                        SlopeDirection::West,
                    )
                }
            }
            Crossing::Horizontal => {
                if ty > fy {
                    (
                        fx,
                        fy,
                        FaceSide::Bottom,
                        tx,
                        ty,
                        FaceSide::Top,
                        SlopeDirection::South,
                    )
                } else {
                    (
                        fx,
                        fy,
                        FaceSide::Top,
                        tx,
                        ty,
                        FaceSide::Bottom,
                        SlopeDirection::North,
                    )
                }
            }
        };

        // The face of the cell the car is leaving.
        if self.car_face_blocks(src_x, src_y, z_level, src_face, towards) {
            return true;
        }
        // The face of the cell the car is entering.  The engine looks up
        // the neighbour one level higher when the cell it is leaving is
        // the top step of a slope that rises towards it.
        let level = if self.slope_rises_to(src_x, src_y, z_level, towards) {
            z_level + 1
        } else {
            z_level
        };
        let back = match towards {
            SlopeDirection::East => SlopeDirection::West,
            SlopeDirection::West => SlopeDirection::East,
            SlopeDirection::South => SlopeDirection::North,
            SlopeDirection::North => SlopeDirection::South,
        };
        // The face of the cell the car is entering.
        self.car_face_blocks(dst_x, dst_y, level, dst_face, back)
    }

    /// The height of the solid ground of the block at the tile position.
    ///
    /// The solid space of a block is the part of its level that is filled:
    ///
    /// * a flat block fills its whole level: from `level` to `level + 1`;
    /// * a gradient slope is filled below its lid, so the solid space ends
    ///   at the height of the lid at the place;
    /// * a tridiagonal block (the slope bits `0xC4..=0xD0`) is a solid
    ///   block (`Map_0x370::GetEffectiveBlock_4DFE60`);
    /// * a partial block (the slope bits `0xD4..=0xF4`) is air for the
    ///   collision, and so is a block of the air type.
    ///
    /// Returns `None` when the block is not solid.
    pub fn solid_ceiling(&self, x: f32, y: f32, level: i32) -> Option<f32> {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let block = self.block_at(xi, yi, level)?;
        if block.block_type() == BlockType::Air {
            return None;
        }
        let bits = slope_bits(block.slope_type);
        if (0xD4..=0xF4).contains(&bits) {
            // A partial block is air for the collision.
            return None;
        }
        if (0xC4..=0xD0).contains(&bits) {
            // A tridiagonal block is a solid block.
            return Some(level as f32 + 1.0);
        }
        match slope_gradient(block.slope_type) {
            Some(slope) => {
                let x_off = x - xi as f32;
                let y_off = y - yi as f32;
                let mut relative = slope.height(x_off, y_off);
                if relative == 0.0 {
                    relative = 1.0 / 64.0;
                }
                Some(level as f32 + relative)
            }
            None => Some(level as f32 + 1.0),
        }
    }

    /// Whether the body of a car at (x, y, z) would be inside the ground.
    ///
    /// The body of a car is the level its height is in: the engine collides
    /// the car with the level `mZpos.ToInt()` (`Sprite::
    /// CheckSpriteMovementRegion_5A2500` -> `Map_0x370::
    /// IsTileBlockedForSprite_4E1E00`), so the body of a car at `z = L + h`
    /// reaches from `z` to the top of the level `L`.
    ///
    /// The engine only looks at the wall bits of the faces of that level, so
    /// a car can drive into a block without walls - under the map.  The
    /// rebuild stops the car instead (a deliberate deviation, see the
    /// notes).
    ///
    /// The ground may be half a tile above the car: the engine follows the
    /// ground when it is less than `kFP16Half` above the car
    /// (`CarPhysics::UpdateZPhysics_55AD90`), and a car on a slope is
    /// always a little below the lid at its front.
    pub fn car_inside_solid_ground(&self, x: f32, y: f32, z: f32) -> bool {
        let level = z.floor() as i32;
        let Some(top) = self.solid_ceiling(x, y, level) else {
            return false;
        };
        // The solid ground reaches too far above the car: the car would be
        // inside the block (under the map).
        top > z + MAX_STEP_UP
    }

    /// Whether the face `side` of the block at (x, y, level) stops a car.
    ///
    /// The rules of the engine for the slopes (see
    /// [`Self::car_wall_blocks_move`]): `towards` is the direction the face
    /// looks at.
    fn car_face_blocks(
        &self,
        x: i32,
        y: i32,
        level: i32,
        side: FaceSide,
        towards: SlopeDirection,
    ) -> bool {
        let Some(block) = self.block_at(x, y, level) else {
            return false;
        };
        let bits = slope_bits(block.slope_type);
        // A partial block (a step shorter than a whole level) is air for
        // the collision (`Map_0x370::GetEffectiveBlock_4DFE60`).
        if (0xD4..=0xF4).contains(&bits) {
            return false;
        }
        // A diagonal wall is a solid block: every face of it is a wall.
        if (0xC4..=0xD0).contains(&bits) {
            return true;
        }
        if let Some(gradient) = slope_gradient(block.slope_type) {
            // The top step of a slope: the face on the side the slope rises
            // to is the face of the block above the slope.
            if gradient.direction == towards && self.slope_is_top_step(block.slope_type) {
                return self.face_wall_at(x, y, level + 1, side);
            }
            // The faces across the gradient never stop the car.
            let across = match gradient.direction {
                SlopeDirection::North | SlopeDirection::South => {
                    matches!(side, FaceSide::Left | FaceSide::Right)
                }
                SlopeDirection::West | SlopeDirection::East => {
                    matches!(side, FaceSide::Top | FaceSide::Bottom)
                }
            };
            if across {
                return false;
            }
        }
        self.face_wall_at(x, y, level, side)
    }

    /// Whether the block at (x, y, level) is the top step of a slope that
    /// rises towards `direction`.
    fn slope_rises_to(&self, x: i32, y: i32, level: i32, direction: SlopeDirection) -> bool {
        let Some(block) = self.block_at(x, y, level) else {
            return false;
        };
        let Some(gradient) = slope_gradient(block.slope_type) else {
            return false;
        };
        gradient.direction == direction && self.slope_is_top_step(block.slope_type)
    }

    /// Whether the slope byte belongs to the top step of a slope (the
    /// gradient level 0 of `gmp_map_slope`).
    fn slope_is_top_step(&self, slope_type: u8) -> bool {
        slope_size_level(slope_type).is_some_and(|(_, level)| level == 0)
    }

    /// Whether the ped may step up from the top step of a slope onto the
    /// target cell.
    ///
    /// The engine's rule (`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130`):
    /// the block *above* the target decides.
    ///
    /// * when the target has a level above it, the ped steps up onto that
    ///   level - its face towards the ped is the wall that can stop the
    ///   step, and it is checked by the caller;
    /// * when the target has no level above it, the ped steps onto the
    ///   target itself, which then has to exist and must not be air.
    ///
    /// The second case is the ramp of the `lorne2h` bonus stage: the slope
    /// at (118,126) ends on the pavement at (118,125), whose column has no
    /// level above the pavement.
    fn step_up_allowed(&self, dst_x: i32, dst_y: i32, feet_level: i32, above_level: i32) -> bool {
        if self.has_level(dst_x, dst_y, above_level) {
            return true;
        }
        matches!(
            self.block_at(dst_x, dst_y, feet_level),
            Some(block) if block.block_type() != BlockType::Air
        )
    }

    /// Whether the column at (x, y) has a block level at `level`.
    ///
    /// The engine's `GetEffectiveBlock_4DFE60` returns the block record of
    /// every level inside the column - including the "air" ones - and `NULL`
    /// only outside it.
    pub fn has_level(&self, x: i32, y: i32, level: i32) -> bool {
        if !(0..256).contains(&x) || !(0..256).contains(&y) {
            return false;
        }
        let Some(column) = self.columns[y as usize * 256 + x as usize].as_ref() else {
            return false;
        };
        level >= column.offset as i32 && level < column.height as i32
    }

    /// Index of the first navigation zone containing the tile, if any.
    ///
    /// `Map_0x370::GetNavZoneAtPos_4DF5C0` accepts the navigation types
    /// `Information_10`, `Navigation_1` and `Local_Navigation_15` and takes
    /// the first match in file order.
    pub fn nav_zone_index_at(&self, x: i32, y: i32) -> Option<usize> {
        self.zones
            .iter()
            .position(|zone| matches!(zone.zone_type, 1 | 10 | 15) && zone.contains(x, y))
    }

    /// The first navigation zone containing the tile.
    pub fn nav_zone_at(&self, x: i32, y: i32) -> Option<&GmpZone> {
        self.nav_zone_index_at(x, y).map(|index| &self.zones[index])
    }

    /// The first zone of `zone_type` containing the tile
    /// (`Map_0x370::GetZoneAtPosOfType_4DF4D0`).
    pub fn zone_of_type_at(&self, x: i32, y: i32, zone_type: u8) -> Option<&GmpZone> {
        self.zones
            .iter()
            .find(|zone| zone.zone_type == zone_type && zone.contains(x, y))
    }

    /// The restart zone (the hospital) nearest to the world point.
    ///
    /// The zones of the type [`RESTART_ZONE_TYPE`] are the places where the
    /// player comes back to life; the nearest one to the place of the
    /// accident is the one the player is taken to.
    pub fn nearest_restart_zone(&self, x: f32, y: f32) -> Option<&GmpZone> {
        self.zones
            .iter()
            .filter(|zone| zone.zone_type == RESTART_ZONE_TYPE)
            .min_by(|a, b| a.distance_to(x, y).total_cmp(&b.distance_to(x, y)))
    }

    /// The spot where the player comes back to life after a fatal accident.
    ///
    /// The player is taken to the restart zone (the hospital) nearest to the
    /// place where they died.  Inside the zone the spot is the tile with a
    /// ground that is nearest to the middle of the zone; the pavement is
    /// preferred, so the player does not come back inside a building.
    ///
    /// The height of the ground is not part of the answer - the caller asks
    /// the map for it with [`Self::ground_z`].
    pub fn restart_point(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let zone = self.nearest_restart_zone(x, y)?;
        Some(self.zone_restart_point(zone))
    }

    /// The spot inside the restart zone where the player comes back to life.
    fn zone_restart_point(&self, zone: &GmpZone) -> (f32, f32) {
        let middle_x = zone.x as f32 + zone.w as f32 / 2.0;
        let middle_y = zone.y as f32 + zone.h as f32 / 2.0;
        // The best spot on the pavement and the best spot on any ground.
        let mut pavement: Option<(f32, (f32, f32))> = None;
        let mut ground: Option<(f32, (f32, f32))> = None;
        for tile_y in zone.y..zone.y + zone.h {
            for tile_x in zone.x..zone.x + zone.w {
                let point = (tile_x as f32 + 0.5, tile_y as f32 + 0.5);
                if self.ground_z(point.0, point.1).is_none() {
                    continue;
                }
                let distance = (point.0 - middle_x).powi(2) + (point.1 - middle_y).powi(2);
                if self.find_pavement_z(tile_x as i32, tile_y as i32).is_some() {
                    if pavement.is_none_or(|(best, _)| distance < best) {
                        pavement = Some((distance, point));
                    }
                } else if ground.is_none_or(|(best, _)| distance < best) {
                    ground = Some((distance, point));
                }
            }
        }
        pavement
            .or(ground)
            .map(|(_, point)| point)
            .unwrap_or((middle_x, middle_y))
    }

    /// The zone info that applies at a tile
    /// (`Map_0x370::GetZoneInfoAt_4DF890`).
    ///
    /// A tile outside every navigation zone uses the default record 0.
    pub fn zone_info_at(&self, x: i32, y: i32) -> ZoneInfo {
        let Some(zone_index) = self.nav_zone_index_at(x, y) else {
            return self.zone_infos.first().copied().unwrap_or_default();
        };
        let info_index = self.zone_info_indices.get(zone_index).copied().unwrap_or(0) as usize;
        self.zone_infos.get(info_index).copied().unwrap_or_default()
    }

    /// The block level of the topmost non-air block at (x, y) when it is
    /// pavement (`Map_0x370::FindPavementBlockForCoord_4E4BB0`).
    ///
    /// The engine walks the column from its highest non-empty block down:
    /// air blocks are skipped, the first pavement block is the answer, and
    /// any other surface type means "no pavement here".  So a pavement under
    /// a fence or a roof does not count - the topmost block must be pavement.
    pub fn find_pavement_z(&self, x: i32, y: i32) -> Option<i32> {
        if !(0..256).contains(&x) || !(0..256).contains(&y) {
            return None;
        }
        let column = self.columns[y as usize * 256 + x as usize].as_ref()?;
        for (index, &block_id) in column.block_ids.iter().enumerate().rev() {
            if block_id == 0 {
                continue;
            }
            let Some(block) = self.blocks.get(block_id as usize) else {
                continue;
            };
            match block.block_type() {
                BlockType::Air => continue,
                BlockType::Pavement => return Some(column.offset as i32 + index as i32),
                _ => return None,
            }
        }
        None
    }

    /// Whether the block at (x, y, level) is one of the diagonal or
    /// triangular diagonal slope types (`Map_0x370::IsSlopeB4ToD0At_433430`).
    ///
    /// The pedestrians are not spawned on these blocks.
    pub fn slope_b4_to_d0_at(&self, x: i32, y: i32, level: i32) -> bool {
        self.block_at(x, y, level).map_or(false, |block| {
            (0xB4..=0xD0).contains(&slope_bits(block.slope_type))
        })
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
    map.tile_animations = parse_tile_animations(data);
    map.map_objects = parse_map_objects(data);
    map.zones = parse_zones(data);
    let (zone_info_indices, zone_infos) = build_zone_info(&map.zones);
    map.zone_info_indices = zone_info_indices;
    map.zone_infos = zone_infos;
    Ok(map)
}

/// Parse the GMP `ZONE` chunk into zones.
///
/// The records are variable length (`build_zone_list_4E90E0` walks them with
/// `name_length + 6` bytes each).
fn parse_zones(data: &[u8]) -> Vec<GmpZone> {
    let Some(chunk) = find_chunk_data(data, b"ZONE") else {
        return Vec::new();
    };
    let mut zones = Vec::new();
    let mut pos = 0usize;
    while pos + 6 <= chunk.len() {
        let zone_type = chunk[pos];
        let x = chunk[pos + 1];
        let y = chunk[pos + 2];
        let w = chunk[pos + 3];
        let h = chunk[pos + 4];
        let name_length = chunk[pos + 5] as usize;
        let name_start = pos + 6;
        let name_end = name_start + name_length;
        if name_end > chunk.len() {
            break;
        }
        let name = String::from_utf8_lossy(&chunk[name_start..name_end]).into_owned();
        zones.push(GmpZone {
            zone_type,
            x,
            y,
            w,
            h,
            name,
        });
        pos = name_end;
    }
    zones
}

/// Build the engine's zone info table and per-zone indices
/// (`Map_0x370::do_process_loaded_zone_data_4E8E30`).
///
/// Only the navigation zone types get a record, and zones with the same name
/// share one.  Record 0 is the default and is used outside every navigation
/// zone.
fn build_zone_info(zones: &[GmpZone]) -> (Vec<u8>, Vec<ZoneInfo>) {
    let mut indices = vec![0u8; zones.len()];
    let mut infos = vec![ZoneInfo::default()];
    let mut count = 0u8;
    for (zone_index, zone) in zones.iter().enumerate() {
        if !matches!(zone.zone_type, 1 | 10 | 15) {
            continue;
        }
        let mut shared = 0u8;
        for previous in 0..zone_index {
            if indices[previous] == 0 {
                continue;
            }
            if zones[previous].name == zone.name {
                shared = indices[previous];
                break;
            }
        }
        if shared == 0 {
            count += 1;
            shared = count;
            infos.push(ZoneInfo::default());
        }
        indices[zone_index] = shared;
    }
    (indices, infos)
}

/// Parse the GMP `MOBJ` chunk into map objects.
///
/// The chunk holds six byte records (`Map_0x370::load_mobj_4E91A0`):
/// `u16 x, u16 y, u8 rotation, u8 object_type`.
fn parse_map_objects(data: &[u8]) -> Vec<MapObject> {
    let Some(chunk) = find_chunk_data(data, b"MOBJ") else {
        return Vec::new();
    };
    let mut objects = Vec::with_capacity(chunk.len() / 6);
    for rec in chunk.chunks_exact(6) {
        let x = u16::from_le_bytes([rec[0], rec[1]]);
        let y = u16::from_le_bytes([rec[2], rec[3]]);
        objects.push(MapObject::new(x, y, rec[4], rec[5]));
    }
    objects
}

/// A link of a junction (`RouteFinder::Link`).
///
/// The link is a packed `u16`: bit 15 says whether the link is open, the
/// bits 14..9 hold the length of the link and the bits 8..0 the index of
/// the junction the link leads to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteLink {
    /// The index of the junction the link leads to.
    pub target: u16,
    /// The length of the link, in map tiles.
    pub length: u8,
    /// Is the link open?
    pub enabled: bool,
}

impl RouteLink {
    /// Read a link from its packed representation.
    fn from_packed(packed: u16) -> Self {
        RouteLink {
            target: packed & 0x1ff,
            length: ((packed >> 9) & 0x3f) as u8,
            enabled: (packed >> 15) & 1 == 1,
        }
    }
}

/// A junction of the road network (`RouteFinder::Junction`).
///
/// A junction is a rectangle of the map with a link to its neighbour in
/// every direction.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteJunction {
    /// The link to the north.
    pub north: RouteLink,
    /// The link to the south.
    pub south: RouteLink,
    /// The link to the east.
    pub east: RouteLink,
    /// The link to the west.
    pub west: RouteLink,
    /// The type of the junction (`mType`).
    ///
    /// The engine does not name the types; it only uses them to filter the
    /// junctions of a search (`IsUsableWithArrowType_588580`).
    pub junction_type: i32,
    /// The left edge of the junction.
    pub min_x: u8,
    /// The top edge of the junction.
    pub min_y: u8,
    /// The right edge of the junction.
    pub max_x: u8,
    /// The bottom edge of the junction.
    pub max_y: u8,
}

impl RouteJunction {
    /// Does the junction cover the point?
    ///
    /// `RouteFinder::Junction::ContainsPoint`: the bounds are inclusive.
    pub fn contains_point(&self, x: u8, y: u8) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    /// `RouteFinder::Junction::IsUsableWithArrowType_588580`.
    ///
    /// The arrow type is `gmp_arrow_type`: 1 = green, 2 = red, 3 = green or
    /// red.  A junction of the type 1 is not usable with the red arrows and
    /// a junction of the type 2 is not usable with the green arrows.
    pub fn is_usable_with_arrow_type(&self, arrow_type: u8) -> bool {
        match arrow_type {
            2 => self.junction_type != 1,
            1 => self.junction_type != 2,
            3 => true,
            _ => false,
        }
    }
}

/// A segment of the road network (`RouteFinder::JunctionSegment`).
///
/// A segment is the rectangle between two junctions: the horizontal
/// segments run from west to east, the vertical ones from north to south.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RouteSegment {
    /// The junction at the start of the segment.
    pub junction1: u16,
    /// The junction at the end of the segment.
    pub junction2: u16,
    /// The left edge of the segment.
    pub min_x: u8,
    /// The top edge of the segment.
    pub min_y: u8,
    /// The right edge of the segment.
    pub max_x: u8,
    /// The bottom edge of the segment.
    pub max_y: u8,
}

impl RouteSegment {
    /// Does the segment cover the point?
    pub fn contains_point(&self, x: u8, y: u8) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }
}

/// The junction graph of the road network (the GMP `RGEN` chunk).
///
/// The engine's `RouteFinder::Load_RGEN_588B30` reads the graph from the
/// `RGEN` chunk of the map file.  The chunk has a fixed payload of 0x4426
/// bytes: 545 junctions, 545 horizontal segments, 545 vertical segments
/// and three counts.
///
/// The three counts are the number of the junctions (`mUnused4`), the
/// number of the horizontal segments (`mHorzSegmentCount`) and the number
/// of the vertical segments (`mVertSegmentCount`).  The engine never reads
/// the first one - it walks the fixed arrays of 545 entries and stops at
/// the junction whose bounds are empty - but it holds the number of the
/// junctions in every map of the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RouteGraph {
    /// The junctions of the graph.
    ///
    /// The junction 0 is the empty one the engine uses as the "no
    /// junction" answer.
    pub junctions: Vec<RouteJunction>,
    /// The horizontal segments of the graph.
    pub horz_segments: Vec<RouteSegment>,
    /// The vertical segments of the graph.
    pub vert_segments: Vec<RouteSegment>,
}

/// The size of a junction record of the `RGEN` chunk.
const RGEN_JUNCTION_SIZE: usize = 16;

/// The size of a segment record of the `RGEN` chunk.
const RGEN_SEGMENT_SIZE: usize = 8;

/// The number of junctions the `RGEN` chunk can hold.
const RGEN_JUNCTION_CAPACITY: usize = 545;

/// The size of the payload of the `RGEN` chunk.
const RGEN_PAYLOAD_SIZE: usize = 0x4426;

/// Parse the GMP `RGEN` chunk into the junction graph of the road network.
///
/// The chunk is the junction graph of the map: the engine reads it with
/// `RouteFinder::Load_RGEN_588B30`, which reads the three arrays and the
/// three counts with fixed sizes.  Every shipped map has the chunk; a map
/// without it has no road network for the route finder.
pub fn parse_route_graph(data: &[u8]) -> Option<RouteGraph> {
    let chunk = find_chunk_data(data, b"RGEN")?;
    if chunk.len() < RGEN_PAYLOAD_SIZE {
        return None;
    }
    // The junctions: 545 records of 16 bytes.
    let mut junctions = Vec::with_capacity(RGEN_JUNCTION_CAPACITY);
    for index in 0..RGEN_JUNCTION_CAPACITY {
        let offset = index * RGEN_JUNCTION_SIZE;
        let north = u16::from_le_bytes([chunk[offset], chunk[offset + 1]]);
        let south = u16::from_le_bytes([chunk[offset + 2], chunk[offset + 3]]);
        let east = u16::from_le_bytes([chunk[offset + 4], chunk[offset + 5]]);
        let west = u16::from_le_bytes([chunk[offset + 6], chunk[offset + 7]]);
        let junction_type = i32::from_le_bytes([
            chunk[offset + 8],
            chunk[offset + 9],
            chunk[offset + 10],
            chunk[offset + 11],
        ]);
        junctions.push(RouteJunction {
            north: RouteLink::from_packed(north),
            south: RouteLink::from_packed(south),
            east: RouteLink::from_packed(east),
            west: RouteLink::from_packed(west),
            junction_type,
            min_x: chunk[offset + 12],
            min_y: chunk[offset + 13],
            max_x: chunk[offset + 14],
            max_y: chunk[offset + 15],
        });
    }
    // The horizontal segments: 545 records of 8 bytes after the junctions.
    let horz_offset = RGEN_JUNCTION_CAPACITY * RGEN_JUNCTION_SIZE;
    let vert_offset = horz_offset + RGEN_JUNCTION_CAPACITY * RGEN_SEGMENT_SIZE;
    let mut horz_segments = Vec::with_capacity(RGEN_JUNCTION_CAPACITY);
    let mut vert_segments = Vec::with_capacity(RGEN_JUNCTION_CAPACITY);
    for index in 0..RGEN_JUNCTION_CAPACITY {
        let offset = horz_offset + index * RGEN_SEGMENT_SIZE;
        horz_segments.push(RouteSegment {
            junction1: u16::from_le_bytes([chunk[offset], chunk[offset + 1]]),
            junction2: u16::from_le_bytes([chunk[offset + 2], chunk[offset + 3]]),
            min_x: chunk[offset + 4],
            min_y: chunk[offset + 5],
            max_x: chunk[offset + 6],
            max_y: chunk[offset + 7],
        });
        let offset = vert_offset + index * RGEN_SEGMENT_SIZE;
        vert_segments.push(RouteSegment {
            junction1: u16::from_le_bytes([chunk[offset], chunk[offset + 1]]),
            junction2: u16::from_le_bytes([chunk[offset + 2], chunk[offset + 3]]),
            min_x: chunk[offset + 4],
            min_y: chunk[offset + 5],
            max_x: chunk[offset + 6],
            max_y: chunk[offset + 7],
        });
    }
    // The counts: the junctions, the horizontal and the vertical segments.
    // The engine reads the first one into an unused field; it is the number
    // of the junctions of the map.
    let junction_count = u16::from_le_bytes([chunk[0x4420], chunk[0x4421]]) as usize;
    let horz_count = u16::from_le_bytes([chunk[0x4422], chunk[0x4423]]) as usize;
    let vert_count = u16::from_le_bytes([chunk[0x4424], chunk[0x4425]]) as usize;
    // The engine walks the fixed array of the junctions and stops at the
    // first one whose bounds are empty (`RouteFinder::ShowJunctionIds`).
    // The count and the empty junction agree in every map of the game.
    // The junction 0 is the empty one the engine uses as the answer "there
    // is no junction", so the walk starts at the junction 1.
    let terminator = junctions
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, junction)| junction.min_x == 0 && junction.min_y == 0)
        .map(|(index, _)| index)
        .unwrap_or(RGEN_JUNCTION_CAPACITY);
    let junction_count = junction_count.min(terminator).max(1);
    junctions.truncate(junction_count);
    horz_segments.truncate(horz_count.min(RGEN_JUNCTION_CAPACITY));
    vert_segments.truncate(vert_count.min(RGEN_JUNCTION_CAPACITY));
    Some(RouteGraph {
        junctions,
        horz_segments,
        vert_segments,
    })
}

/// Parse the GMP `ANIM` chunk into tile animations.
///
/// The chunk is a list of variable length records
/// (`Map_0x370::load_anim_4E9280` -> `AddTileAnimations_4E9160`):
///
/// ```text
/// u16 base; u8 frame_rate; u8 repeat; u8 anim_length; u8 unused;
/// u16 tiles[anim_length];
/// ```
///
/// The engine walks the chunk with the record size
/// `6 + 2 * anim_length` bytes.
fn parse_tile_animations(data: &[u8]) -> Vec<TileAnimation> {
    let Some(chunk) = find_chunk_data(data, b"ANIM") else {
        return Vec::new();
    };
    let mut anims = Vec::new();
    let mut pos = 0usize;
    while pos + 6 <= chunk.len() {
        let base = u16::from_le_bytes([chunk[pos], chunk[pos + 1]]);
        let frame_rate = chunk[pos + 2];
        let repeat = chunk[pos + 3];
        let anim_length = chunk[pos + 4] as usize;
        // field_5 is unused; the tiles follow the 6 byte header.
        let tiles_start = pos + 6;
        let tiles_end = tiles_start + anim_length * 2;
        if tiles_end > chunk.len() {
            // Truncated record: stop instead of reading past the chunk.
            break;
        }
        let mut tiles = Vec::with_capacity(anim_length);
        for i in 0..anim_length {
            let at = tiles_start + i * 2;
            tiles.push(u16::from_le_bytes([chunk[at], chunk[at + 1]]));
        }
        anims.push(TileAnimation {
            base,
            frame_rate,
            repeat,
            tiles,
        });
        pos = tiles_end;
    }
    anims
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

    ambient.map(|ambient| ScrLighting {
        ambient,
        shading_level,
    })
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

        let read_i32 =
            |at: usize| i32::from_le_bytes([cmd[at], cmd[at + 1], cmd[at + 2], cmd[at + 3]]);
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
            columns[y * 256 + x] = Some(Column {
                height,
                offset: col_offset,
                block_ids,
            });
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

    Ok(GmpMap {
        base,
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    })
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
            base[y][x] =
                u16::from_le_bytes([cmap_data[y * 512 + x * 2], cmap_data[y * 512 + x * 2 + 1]]);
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
            columns[y * 256 + x] = Some(Column {
                height,
                offset: col_offset,
                block_ids,
            });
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

    Ok(GmpMap {
        base,
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    })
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
    BlockInfo {
        left,
        right,
        top,
        bottom,
        lid,
        arrows,
        slope_type,
    }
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
        let size = u32::from_le_bytes([data[off + 4], data[off + 5], data[off + 6], data[off + 7]])
            as usize;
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
        let data =
            std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp should exist");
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
}
