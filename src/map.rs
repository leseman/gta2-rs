//! GTA2 GMP map file parser.
//! Based on GTAMP GMP format documentation:
//! https://gtamp.com/gta2/gta2-gmp-map-file-format/
//!
//! Map is fixed 256x256x8 blocks. Uses column-based compression (CMAP/DMAP).
//!
//! The module is split into three files, so that no file grows too large:
//!
//! * `map.rs` - the map itself, the zones, the objects and the questions the
//!   game asks about the map.
//! * `map/block.rs` - the blocks of the map: the faces, the slopes and the
//!   heights.
//! * `map/parse.rs` - the parsers of the chunks of the map file.
//! * `map/tests.rs` - the tests of the map.

mod block;
mod parse;
#[cfg(test)]
mod tests;

pub use block::*;
pub use parse::*;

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

/// The type of the zones of the bus stops (`gmp_zone_type::Bus_Stop_7`).
///
/// The maps put a zone of this type on the pavement of every bus stop: `wil`
/// has six of them, `ste` nine and `bil` five.  The bus stop itself has no
/// picture - the marker of the engine is an invisible object on the road
/// (`objects::bus_stop_marker_129`).
pub const BUS_STOP_ZONE_TYPE: u8 = 7;

/// The type of the zones of the traffic lights (`gmp_zone_type::Traffic_light_2`).
///
/// The maps put a zone of this type around every crossroads that has lights:
/// `wil` has seventy-two of them, `ste` thirty-three and `bil` eighty.  A
/// zone of this type is the *rectangle of the crossroads*, and the light
/// stands at its sides (`TrafficLights::CreateFromMapZones_5C2A80`).
pub const TRAFFIC_LIGHT_ZONE_TYPE: u8 = 2;

/// The type of the zones of the gangs (`gmp_zone_type::Gang_14`).
///
/// The maps put zones of this type around the places of the gangs, and the
/// name of the zone is the name of the gang
/// (`Map_0x370::AllocZones_4DFCA0`).  `wil` has thirteen of them, `ste` eleven
/// and `bil` fourteen.
pub const GANG_ZONE_TYPE: u8 = 14;

/// The type of the zones that block the gang arrows
/// (`gmp_zone_type::Arrow_Blocker_5`): standing in one hides the gang
/// phone arrows (`Hud_Arrow::CheckVisibility` treats the player as in no
/// gang's territory).
pub const ARROW_BLOCKER_ZONE_TYPE: u8 = 5;

/// The type of the platform zones of the train stations
/// (`gmp_zone_type::railway_station_platform`).
///
/// `PublicTransport::SetupTrainAndBusStops_5794B0` turns every zone of this
/// type whose name begins `trak` into a train station (`trak<N><M>`: the
/// track `N`, the station `M` on it); `wil` has eight of them, `ste` six and
/// `bil` eight.  The name of the zone is the platform, and the station's
/// entry, exit and stop zones carry the same first six characters.
pub const TRAIN_STATION_PLATFORM_ZONE_TYPE: u8 = 6;

/// The type of the entry zones of the train stations
/// (`gmp_zone_type::railway_station_entry_point`).
///
/// The single tile on the track before the platform: the train slows down
/// when its cab reaches it (`PublicTransport::PublicTransportService_57A7A0`).
/// Every station of the maps has one, named like its platform
/// (`trak00entry` in `wil`, `trak00en` in `ste`).
pub const TRAIN_STATION_ENTRY_ZONE_TYPE: u8 = 11;

/// The type of the exit zones of the train stations
/// (`gmp_zone_type::railway_station_exit_point`).
///
/// The single tile on the track after the platform: the train has left the
/// station when its cab passes it.  Every station of the maps has one.
pub const TRAIN_STATION_EXIT_ZONE_TYPE: u8 = 12;

/// The type of the stop zones of the train stations
/// (`gmp_zone_type::railway_station_stop_point`).
///
/// The single tile on the track where the cab holds at the platform.  Every
/// station of the maps has one.
pub const TRAIN_STATION_STOP_ZONE_TYPE: u8 = 13;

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

impl ZoneInfo {
    /// Set the values of the record; a value of -1 leaves the field alone
    /// (`Map_0x370::SetZoneInfo_4DF0F0`).
    pub fn set_values(&mut self, values: &[i16; crate::scr::ZONE_INFO_VALUES]) {
        let keep = |value: i16| (value != -1).then_some(value);
        if let Some(value) = keep(values[0]) {
            self.car_density = value;
        }
        if let Some(value) = keep(values[1]) {
            self.good_car_ratio = value;
        }
        if let Some(value) = keep(values[2]) {
            self.bad_car_ratio = value;
        }
        if let Some(value) = keep(values[3]) {
            self.police_car_ratio = value;
        }
        if let Some(value) = keep(values[4]) {
            self.ped_density = value;
        }
        if let Some(value) = keep(values[5]) {
            self.mugger_ratio = value;
        }
        if let Some(value) = keep(values[6]) {
            self.car_thief_ratio = value;
        }
        if let Some(value) = keep(values[7]) {
            self.elvis_ratio = value;
        }
        if let Some(value) = keep(values[8]) {
            self.gang_char_ratio = value;
        }
        if let Some(value) = keep(values[9]) {
            self.police_ped_ratio = value;
        }
        if let Some(value) = keep(values[10]) {
            self.gang_car_ratio = value;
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

/// A block of the map as the collision sees it
/// (`Map_0x370::GetEffectiveBlock_4DFE60`, map_0x370.cpp:794).
///
/// * a partial block (the slope bits `0xD4..=0xF4` - a step shorter than
///   a whole level) is air: the engine returns no block for it;
/// * a tridiagonal block (the slope bits `0xC4..=0xD0` - a diagonal
///   wall) is a solid block: the engine returns its own `sBlockInfo2`,
///   whose four faces are all `3073` (the wall bit is set);
/// * every other block is its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveBlock {
    /// The face to the west (`mLeft`).
    pub left: u16,
    /// The face to the east (`mRight`).
    pub right: u16,
    /// The face to the north (`mTop`).
    pub top: u16,
    /// The face to the south (`mBottom`).
    pub bottom: u16,
    /// The slope byte of the block (`mSlopeType`): it has the gradient of
    /// the block.
    pub slope_type: u8,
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

/// The engine's `road_direction` values: the way a car (or a train)
/// drives when it follows an arrow.  Up is north (the smaller y), down is
/// south, right is east and left is west.
pub const ROAD_DIRECTION_UP: u8 = 1;
/// The engine's `road_direction::down_2`.
pub const ROAD_DIRECTION_DOWN: u8 = 2;
/// The engine's `road_direction::right_3`.
pub const ROAD_DIRECTION_RIGHT: u8 = 3;
/// The engine's `road_direction::left_4`.
pub const ROAD_DIRECTION_LEFT: u8 = 4;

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

    /// The block at absolute level `z` in the column at (x, y), with the
    /// coordinates clamped to the map (`Map_0x370::GetBlockClamped`, reG2
    /// `Source/map_0x370.cpp:821`).
    ///
    /// A cell outside the map - the void behind the last city sprites -
    /// draws the block of the edge column the cell clamps to, so the city
    /// runs to the edge of the view instead of ending in emptiness (the
    /// engine's `MapRenderer::RenderBlockAt` looks its block up this way,
    /// reG2 `Source/MapRenderer.cpp:3468`).
    pub fn block_at_clamped(&self, x: i32, y: i32, z: i32) -> Option<&BlockInfo> {
        let x = x.clamp(0, 255);
        let y = y.clamp(0, 255);
        self.block_at(x, y, z)
    }

    /// The block of the map as the collision sees it
    /// (`Map_0x370::GetEffectiveBlock_4DFE60`, map_0x370.cpp:794).
    ///
    /// Returns `None` when there is no block at the place and when the
    /// block is a partial block (the slope bits `0xD4..=0xF4`): a partial
    /// block is air for the collision.  A tridiagonal block (the slope
    /// bits `0xC4..=0xD0`) is a solid block whose faces are all walls.
    pub fn effective_block(&self, x: i32, y: i32, z: i32) -> Option<EffectiveBlock> {
        let block = self.block_at(x, y, z)?;
        let bits = slope_bits(block.slope_type);
        if (0xD4..=0xF4).contains(&bits) {
            // A partial block is air for the collision.
            return None;
        }
        if (0xC4..=0xD0).contains(&bits) {
            // A diagonal wall is a solid block.
            return Some(EffectiveBlock::SOLID);
        }
        Some(EffectiveBlock {
            left: block.left,
            right: block.right,
            top: block.top,
            bottom: block.bottom,
            slope_type: block.slope_type,
        })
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

    /// The railway block of the column at (x, y) and the level it is at: the
    /// highest block of the column the trains run on ([`BlockInfo::is_railway`]).
    ///
    /// The engine's `Map_0x370::FindRailwayAtCoord_4E62D0` scans the column
    /// from the top for a railway block; the trains spawn and run at the
    /// block it finds.  A road can run under the railway in the same column
    /// (the tunnel of `wil`), so the search looks for the railway block
    /// itself and not for the highest block.
    pub fn find_railway_at(&self, x: i32, y: i32) -> Option<(i32, &BlockInfo)> {
        if !(0..256).contains(&x) || !(0..256).contains(&y) {
            return None;
        }
        let column = self.columns[y as usize * 256 + x as usize].as_ref()?;
        for (i, &block_id) in column.block_ids.iter().enumerate().rev() {
            if block_id == 0 {
                continue;
            }
            let Some(block) = self.blocks.get(block_id as usize) else {
                continue;
            };
            if block.is_railway() {
                let level = column.offset as i32 + i as i32;
                return Some((level, block));
            }
        }
        None
    }

    /// The height of the railway at (x, y), or `None` when the column has
    /// no railway block.
    ///
    /// The engine's `Map_0x370::GetRailwayZCoordAtXY_4E6510`: the top of
    /// the railway block, `level + 1`, with a gradient slope interpolated
    /// across the cell like [`Self::ground_z`] does (the 1/64 minimum
    /// height included).  The trains keep this height while they run.
    pub fn railway_z_at(&self, x: f32, y: f32) -> Option<f32> {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let (level, block) = self.find_railway_at(xi, yi)?;
        match slope_gradient(block.slope_type) {
            Some(slope) => {
                let mut relative = slope.height(x - xi as f32, y - yi as f32);
                if relative == 0.0 {
                    relative = 1.0 / 64.0;
                }
                Some(level as f32 + relative)
            }
            None => Some(level as f32 + 1.0),
        }
    }

    /// Advance a place `dist` tiles along the railway from (x, y, z),
    /// following the arrows of the railway blocks, and return the new
    /// place and the direction of the last block travelled (a
    /// [`ROAD_DIRECTION_UP`] value).  `None` when the place is not on a
    /// railway block or the track ends.
    ///
    /// The engine's `Map_0x370::AdvanceAlongRailway_4E6660`: the position
    /// is first brought to the centreline of its block (the lateral
    /// offset of `GetLateralOffsetInBlock_4E5D70`, equal to half a tile
    /// when the place is centred), then stepped block by block, the
    /// direction being read again from every block, so a corner block
    /// turns the train onto the next straight.  With `reverse` the
    /// opposite of every arrow is followed
    /// (`AdvanceAlongRailwayChecked_4E7190`): the way back along the
    /// track, which the carriages of a train are placed by.
    ///
    /// The height is the height of the railway at the new place
    /// ([`Self::railway_z_at`]), as the engine snaps it at every block
    /// (`SnapZToRailway_4E65A0`).
    pub fn advance_along_railway(
        &self,
        x: f32,
        y: f32,
        z: f32,
        dist: f32,
        reverse: bool,
    ) -> Option<(f32, f32, f32, u8)> {
        fn step_of(direction: u8) -> (f32, f32) {
            match direction {
                ROAD_DIRECTION_UP => (0.0, -1.0),
                ROAD_DIRECTION_DOWN => (0.0, 1.0),
                ROAD_DIRECTION_RIGHT => (1.0, 0.0),
                _ => (-1.0, 0.0),
            }
        }
        let (mut px, mut py) = (x, y);
        let mut remaining = dist.max(0.0);
        // The heading travelled: read from the arrow of the block the
        // place stands on (flipped when driving backwards), then kept
        // across blocks and only read again at a block centre, where
        // the next tile is the successor on the track: the tile the
        // arrow points to going forward, or the tile whose arrow points
        // at this one going backwards.
        let (xi, yi) = (px.floor() as i32, py.floor() as i32);
        let (_, block) = self.find_railway_at(xi, yi)?;
        let mut heading = block.railway_direction(reverse)?;
        let mut last_direction = heading;
        // A broken track must not loop forever.
        for _ in 0..100_000 {
            if remaining <= 1e-6 {
                break;
            }
            let (xi, yi) = (px.floor() as i32, py.floor() as i32);
            self.find_railway_at(xi, yi)?;
            let (dx, dy) = step_of(heading);
            let centre = (xi as f32 + 0.5, yi as f32 + 0.5);
            let rel = (centre.0 - px, centre.1 - py);
            let along = rel.0 * dx + rel.1 * dy;
            let lateral = (rel.0 - along * dx, rel.1 - along * dy);
            let lateral_len = (lateral.0 * lateral.0 + lateral.1 * lateral.1).sqrt();
            if lateral_len > 1e-6 {
                // Off the centreline: step sideways onto it first.
                let step = remaining.min(lateral_len);
                px += lateral.0 / lateral_len * step;
                py += lateral.1 / lateral_len * step;
                remaining -= step;
                continue;
            }
            if along > 1e-6 {
                // To the centre of this block.
                let step = remaining.min(along);
                px += dx * step;
                py += dy * step;
                remaining -= step;
                continue;
            }
            // At (or past) the centre: on to the next tile of the track.
            let (next_x, next_y, next_heading) =
                self.railway_successor(xi, yi, heading, reverse)?;
            heading = next_heading;
            last_direction = heading;
            let (dx, dy) = step_of(heading);
            let next_centre = (next_x as f32 + 0.5, next_y as f32 + 0.5);
            let to_next = (next_centre.0 - px) * dx + (next_centre.1 - py) * dy;
            let step = remaining.min(to_next.max(0.0));
            if step <= 0.0 {
                break;
            }
            px += dx * step;
            py += dy * step;
            remaining -= step;
        }
        let z = self.railway_z_at(px, py).unwrap_or(z);
        Some((px, py, z, last_direction))
    }

    /// The next tile of the railway on from (x, y) and the direction
    /// travelled to it.
    ///
    /// Going forward: the tile the arrow of (x, y) points to
    /// (`GetArrowDirectionFromBlock_4E5FC0` without the flip).  Going
    /// backwards: the tile behind, found by looking for the neighbour
    /// whose arrow points at (x, y) - continuing straight back first,
    /// then the other sides.  `None` when the track ends there.
    fn railway_successor(
        &self,
        x: i32,
        y: i32,
        heading: u8,
        reverse: bool,
    ) -> Option<(i32, i32, u8)> {
        fn step_of(direction: u8) -> (i32, i32) {
            match direction {
                ROAD_DIRECTION_UP => (0, -1),
                ROAD_DIRECTION_DOWN => (0, 1),
                ROAD_DIRECTION_RIGHT => (1, 0),
                _ => (-1, 0),
            }
        }
        fn opposite(direction: u8) -> u8 {
            match direction {
                ROAD_DIRECTION_UP => ROAD_DIRECTION_DOWN,
                ROAD_DIRECTION_DOWN => ROAD_DIRECTION_UP,
                ROAD_DIRECTION_RIGHT => ROAD_DIRECTION_LEFT,
                _ => ROAD_DIRECTION_RIGHT,
            }
        }
        if !reverse {
            let (_, block) = self.find_railway_at(x, y)?;
            let direction = block.railway_direction(false)?;
            let (dx, dy) = step_of(direction);
            let (next_x, next_y) = (x + dx, y + dy);
            self.find_railway_at(next_x, next_y)?;
            return Some((next_x, next_y, direction));
        }
        // Backwards: the neighbour behind first (straight back), then
        // the other sides in the order of `GetArrowDirectionFromBlock`.
        let straight_back = opposite(heading);
        for travel in [
            straight_back,
            ROAD_DIRECTION_RIGHT,
            ROAD_DIRECTION_DOWN,
            ROAD_DIRECTION_LEFT,
            ROAD_DIRECTION_UP,
        ] {
            let (dx, dy) = step_of(travel);
            let (next_x, next_y) = (x + dx, y + dy);
            if let Some((_, block)) = self.find_railway_at(next_x, next_y) {
                if block.railway_direction(false) == Some(opposite(travel)) {
                    return Some((next_x, next_y, travel));
                }
            }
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
        self.block_under_level(x, y, z).map(|(_, block)| block)
    }

    /// The block under the feet of a car at (x, y, z) and its level.
    ///
    /// The same as [`Self::block_under`], but the level of the block is
    /// returned as well: the rebuild needs it to find the block above the
    /// car (the deck it drives under).
    pub fn block_under_level(&self, x: f32, y: f32, z: f32) -> Option<(i32, &BlockInfo)> {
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
            return Some((level, block));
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
    /// The surface of the gradient slope in the block at the level of
    /// `z`, when `z` is fractional and the surface is at or below `z`
    /// (`GetGroundZBelowCoord_4E5030` first branch): a falling ped
    /// inside the slope's own level finds the slope surface under it,
    /// instead of searching strictly below its level and falling
    /// through the ramp to whatever is under the slope-filled column.
    fn gradient_surface_at(&self, x: f32, y: f32, z: f32) -> Option<f32> {
        if z.fract() == 0.0 {
            return None;
        }
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        let level = z.floor() as i32;
        let block = self.block_at(xi, yi, level)?;
        if block.block_type() == BlockType::Air {
            return None;
        }
        let slope = slope_gradient(block.slope_type)?;
        let mut relative = slope.height(x - xi as f32, y - yi as f32);
        if relative == 0.0 {
            relative = 1.0 / 64.0;
        }
        let surface = level as f32 + relative;
        (surface <= z).then_some(surface)
    }

    /// `Map_0x370::FindGroundZBelowCoord_4E4D40`: the top of the highest
    /// non-air block at or below `z - 1`, with the slope adjustment.  When
    /// there is no block at all the engine returns 1.0 - a height above the
    /// ped, so that the fall goes on.
    pub fn ground_z_below(&self, x: f32, y: f32, z: f32) -> f32 {
        if let Some(surface) = self.gradient_surface_at(x, y, z) {
            return surface;
        }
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
        if let Some(surface) = self.gradient_surface_at(x, y, z) {
            return surface;
        }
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

    /// The zones of the map with the given name.
    ///
    /// `Map_0x370::FindZoneIdxByName_4DF050` compares the length of the name
    /// and the name itself, case-insensitively (`_strnicmp`), and gives the
    /// first zone that matches.
    pub fn zones_by_name<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a GmpZone> {
        self.zones.iter().filter(move |zone| {
            zone.name.len() == name.len() && zone.name.eq_ignore_ascii_case(name)
        })
    }

    /// The script sets the info of the zones with the given name.
    ///
    /// `ScriptThread::Handle_MAP_ZONE_SET_504150` names the zone with the
    /// index of a string and writes the values into the record of the zone
    /// (`Map_0x370::SetZoneInfo_4DF0F0`); a value of -1 leaves the record
    /// alone, so a command that only changes the density of the cars keeps
    /// the rest.
    ///
    /// The zones that share a name share one record, so every zone with the
    /// name gets the values.
    pub fn set_zone_info_by_name(
        &mut self,
        name: &str,
        values: &[i16; crate::scr::ZONE_INFO_VALUES],
    ) {
        for (zone_index, zone) in self.zones.iter().enumerate() {
            if zone.name.len() != name.len() || !zone.name.eq_ignore_ascii_case(name) {
                continue;
            }
            let Some(&info_index) = self.zone_info_indices.get(zone_index) else {
                continue;
            };
            if let Some(info) = self.zone_infos.get_mut(info_index as usize) {
                info.set_values(values);
            }
        }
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
