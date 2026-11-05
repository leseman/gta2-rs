//! GTA2 GMP map file parser.
//! Based on GTAMP GMP format documentation:
//! https://gtamp.com/gta2/gta2-gmp-map-file-format/
//!
//! Map is fixed 256x256x8 blocks. Uses column-based compression (CMAP/DMAP).

use std::fs;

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
    /// Height of the column (number of blocks, 0-7).
    pub height: u8,
    /// Number of empty (air) blocks at the bottom (0 to height).
    pub offset: u8,
    /// Block numbers at z=offset, z=offset+1, ..., z=offset+height-1.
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

    // Find CMAP chunk
    let cmap_offset = find_chunk(data, b"CMAP").ok_or("CMAP chunk not found")?;
    let cmap_size = u32::from_le_bytes([data[cmap_offset + 4], data[cmap_offset + 5], data[cmap_offset + 6], data[cmap_offset + 7]]) as usize;
    let cmap_data = &data[cmap_offset + 8..cmap_offset + 8 + cmap_size];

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
            let mut block_ids = Vec::with_capacity(height as usize);
            let blockd_start = col_data_offset + 2;
            for i in 0..height as usize {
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
    //   UInt8 height, UInt8 offset, UInt16 blockd[height]
    //   = 2 + height*2 bytes = (1 + height) words
    let mut col_scan = offset;
    let mut words_consumed: usize = 0;
    while words_consumed < column_words && col_scan + 2 <= cmap_data.len() {
        let h = cmap_data[col_scan] as usize;
        let col_size_words = 1 + h;
        col_scan += 2 + h * 2;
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
        let left = u16::from_le_bytes([cmap_data[boff], cmap_data[boff + 1]]);
        let right = u16::from_le_bytes([cmap_data[boff + 2], cmap_data[boff + 3]]);
        let top = u16::from_le_bytes([cmap_data[boff + 4], cmap_data[boff + 5]]);
        let bottom = u16::from_le_bytes([cmap_data[boff + 6], cmap_data[boff + 7]]);
        let lid = u16::from_le_bytes([cmap_data[boff + 8], cmap_data[boff + 9]]);
        let arrows = cmap_data[boff + 10];
        let slope_type = cmap_data[boff + 11];
        blocks.push(BlockInfo { left, right, top, bottom, lid, arrows, slope_type });
    }

    Ok(GmpMap { base, columns, blocks })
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