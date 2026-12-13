//! The parsers of the chunks of the map file.

use super::*;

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

impl RouteSegment {
    /// Does the segment cover the point?
    pub fn contains_point(&self, x: u8, y: u8) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }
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
