//! GTA2 GMP map file parser.
//! Based on GTAMP GMP format documentation:
//! https://gtamp.com/gta2/gta2-gmp-map-file-format/
//!
//! Map is fixed 256x256x8 blocks. Uses column-based compression (CMAP/DMAP).

/// A 256x256x8 map of blocks.
#[derive(Debug, Clone)]
pub struct GmpMap {
    /// For each (x,y) on the ground: offset into column array, or 0 if air.
    pub base: [[u16; 256]; 256],
    /// Parsed columns: indexed by y * 256 + x, None if air at ground level.
    pub columns: Vec<Option<Column>>,
    /// Distinct block definitions referenced by block numbers.
    pub blocks: Vec<BlockInfo>,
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

/// Parse a GMP file's CMAP chunk.
pub fn parse_gmp(data: &[u8]) -> Result<GmpMap, String> {
    if data.len() < 6 || &data[0..4] != b"GBMP" {
        return Err("Not a valid GMP file (missing GBMP magic)".to_string());
    }

    // PC maps contain both a legacy 16-bit CMAP and the authoritative 32-bit
    // DMAP chunk. The CMAP is limited to 65536 column words and can be
    // truncated, so always prefer DMAP when present.
    if let Some(dmap_offset) = find_chunk(data, b"DMAP") {
        if dmap_offset + 8 <= data.len() {
            let dmap_size = u32::from_le_bytes([
                data[dmap_offset + 4],
                data[dmap_offset + 5],
                data[dmap_offset + 6],
                data[dmap_offset + 7],
            ]) as usize;
            if dmap_offset + 8 + dmap_size <= data.len() {
                let dmap_data = &data[dmap_offset + 8..dmap_offset + 8 + dmap_size];
                return parse_dmap(dmap_data);
            }
        }
    }

    // Fallback: CMAP chunk
    let cmap_offset = find_chunk(data, b"CMAP").ok_or("Neither DMAP nor CMAP chunk found")?;
    let cmap_size = u32::from_le_bytes([data[cmap_offset + 4], data[cmap_offset + 5], data[cmap_offset + 6], data[cmap_offset + 7]]) as usize;
    let cmap_data = &data[cmap_offset + 8..cmap_offset + 8 + cmap_size];
    parse_cmap(cmap_data)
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

    let mut base = [[0u16; 256]; 256];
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

    Ok(GmpMap { base, columns, blocks })
}

/// Parse a legacy CMAP (16-bit) compressed map chunk.
fn parse_cmap(cmap_data: &[u8]) -> Result<GmpMap, String> {
    // base[256][256] as UInt16 = 131,072 bytes
    let base_size = 256 * 256 * 2;
    if cmap_data.len() < base_size {
        return Err("CMAP data too short for base array".to_string());
    }

    let mut base = [[0u16; 256]; 256];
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

    Ok(GmpMap { base, columns, blocks })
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
    fn test_face_flags() {
        // bits 10-15 all set: wall, bullet_wall, flat, flip, rotation=3
        let val = 0xFC00;
        assert!(face_wall(val));
        assert!(face_flat(val));
        assert!(face_flip(val));
        assert_eq!(face_rotation(val), 3);

        let val2 = 0x0000;
        assert!(!face_wall(val2));
        assert!(!face_flat(val2));
        assert!(!face_flip(val2));
        assert_eq!(face_rotation(val2), 0);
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
}