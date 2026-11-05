//! GTA2 STY style file parser.
//! Contains tile graphics, palette data, and sprite information used by GMP maps.
//! Based on reverse engineering of the STY file format.
//!
//! File structure:
//!   Header:  GBST(4) + version(u16) at offset 0-5
//!   Sections: type([u8;4]) + size(u32) + data(size) starting at offset 6
//!
//! Known section types:
//!   TILE  - Tile graphics (ground, buildings, etc.)
//!   PPAL  - Palette or pixel data
//!   PALX  - Extended palette
//!   PALB  - Palette block (small)
//!   SPRB  - Sprite bitmap
//!   SPRG  - Sprite group
//!   SPRX  - Sprite index/lookup
//!   FONB  - Font data
//!   CARI  - Car info
//!   SPEC  - Special data
//!   DELX/DELS - Deletion data
//!   OBJI  - Object info
//!   RECY  - Recycle data


/// STY file header
#[derive(Debug, Clone, Copy)]
pub struct StyHeader {
    pub version: u16,
}

/// A parsed STY section
#[derive(Debug, Clone)]
pub struct StySection {
    pub section_type: [u8; 4],
    pub data: Vec<u8>,
}

/// Parsed STY file
#[derive(Debug, Clone)]
pub struct StyFile {
    pub version: u16,
    pub sections: Vec<StySection>,
}

/// A single tile graphic (8-bit palette indices)
#[derive(Debug, Clone)]
pub struct StyTile {
    pub tile_id: u16,
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

impl StyFile {
    /// Parse STY file data into sections.
    pub fn parse(data: &[u8]) -> Result<Self, String> {
        if data.len() < 6 || &data[0..4] != b"GBST" {
            return Err("Not a valid STY file (missing GBST magic)".to_string());
        }

        let version = u16::from_le_bytes([data[4], data[5]]);
        let mut sections = Vec::new();
        let mut offset = 6;

        while offset + 8 <= data.len() {
            let section_type = [
                data[offset],
                data[offset + 1],
                data[offset + 2],
                data[offset + 3],
            ];
            let section_size = u32::from_le_bytes([
                data[offset + 4],
                data[offset + 5],
                data[offset + 6],
                data[offset + 7],
            ]) as usize;

            // Zero size means end of sections or invalid
            if section_size == 0 {
                break;
            }

            offset += 8;
            if offset + section_size > data.len() {
                return Err(format!(
                    "Section {:?} exceeds file size",
                    String::from_utf8_lossy(&section_type)
                ));
            }

            let section_data = data[offset..offset + section_size].to_vec();
            sections.push(StySection {
                section_type,
                data: section_data,
            });
            offset += section_size;
        }

        Ok(StyFile { version, sections })
    }

    /// Get a section by type (e.g., b"TILE", b"PPAL", b"PALX").
    pub fn get_section(&self, section_type: &[u8; 4]) -> Option<&StySection> {
        self.sections.iter().find(|s| &s.section_type == section_type)
    }

    /// Get all sections of a given type.
    pub fn get_sections(&self, section_type: &[u8; 4]) -> Vec<&StySection> {
        self.sections
            .iter()
            .filter(|s| &s.section_type == section_type)
            .collect()
    }

    /// Extract the RGB palette from PALX or PPAL sections.
    /// PALX contains 32768 bytes which may be 8192 ARGB entries (4 bytes each)
    /// or other palette formats. Returns None if no usable palette found.
    pub fn extract_palette(&self) -> Option<[[u8; 3]; 256]> {
        // Try PALX first (extended palette)
        if let Some(section) = self.get_section(b"PALX") {
            let data = &section.data;
            // 32768 bytes could be 8192 RGBA entries (4 bytes each)
            // We take the first 256 entries and extract RGB
            if data.len() >= 256 * 4 {
                let mut palette = [[0u8; 3]; 256];
                for i in 0..256 {
                    let base = i * 4;
                    palette[i] = [data[base], data[base + 1], data[base + 2]];
                }
                return Some(palette);
            }
        }

        // Try PPAL as palette data
        if let Some(section) = self.get_section(b"PPAL") {
            let data = &section.data;
            // Check if it looks like 256 RGB triplets (768 bytes)
            if data.len() >= 256 * 3 {
                let mut palette = [[0u8; 3]; 256];
                for i in 0..256 {
                    let base = i * 3;
                    palette[i] = [data[base], data[base + 1], data[base + 2]];
                }
                return Some(palette);
            }
        }

        None
    }

    /// Parse tile graphics from the TILE section.
    /// GTAMP docs confirm tiles 992-1022 are reserved, so only tiles 0-991 exist.
    /// Each tile is 64x64 pixels = 4096 bytes of 8-bit palette indices.
    /// Returns Vec of 992 tiles (index = tile_id).
    pub fn parse_tiles(&self, palette: &[[u8; 3]; 256]) -> Result<Vec<StyTile>, String> {
        let section = self
            .get_section(b"TILE")
            .ok_or("TILE section not found")?;

        let data = &section.data;
        const TILE_SIZE: usize = 64 * 64; // 4096 bytes per tile
        const NUM_TILES: usize = 992; // GTAMP: tiles 0-991 exist, 992-1022 reserved

        if data.len() < NUM_TILES * TILE_SIZE {
            return Err(format!(
                "TILE section too small: {} bytes, need {} for {} tiles",
                data.len(),
                NUM_TILES * TILE_SIZE,
                NUM_TILES
            ));
        }

        let mut tiles = Vec::with_capacity(NUM_TILES);
        for tile_id in 0..NUM_TILES {
            let offset = tile_id * TILE_SIZE;
            let mut rgba = Vec::with_capacity(TILE_SIZE * 4);
            for i in 0..TILE_SIZE {
                let palette_idx = data[offset + i] as usize;
                let rgb = palette[palette_idx];
                rgba.push(rgb[0]); // R
                rgba.push(rgb[1]); // G
                rgba.push(rgb[2]); // B
                rgba.push(255);    // A
            }
            tiles.push(StyTile {
                tile_id: tile_id as u16,
                width: 64,
                height: 64,
                pixels: rgba,
            });
        }

        Ok(tiles)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_fstyle_sty() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/fstyle.sty")
                .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(!sty.sections.is_empty());

        // Check for expected sections
        let section_types: Vec<[u8; 4]> = sty
            .sections
            .iter()
            .map(|s| s.section_type)
            .collect();
        assert!(section_types.contains(&b"PPAL"), "Should have PPAL section");
        assert!(section_types.contains(&b"PALX"), "Should have PALX section");
        assert!(section_types.contains(&b"SPRB"), "Should have SPRB section");
    }

    #[test]
    fn test_parse_wil_sty() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/wil.sty")
                .expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(!sty.sections.is_empty());

        // Check for expected sections
        let section_types: Vec<[u8; 4]> = sty
            .sections
            .iter()
            .map(|s| s.section_type)
            .collect();
        assert!(section_types.contains(&b"TILE"), "Should have TILE section");
        assert!(section_types.contains(&b"PPAL"), "Should have PPAL section");
        assert!(section_types.contains(&b"PALX"), "Should have PALX section");

        // TILE section should be large (tile graphics)
        if let Some(tile_sec) = sty.get_section(b"TILE") {
            assert!(tile_sec.data.len() > 1_000_000, "TILE section should be large");
        }
    }

    #[test]
    fn test_parse_ste_sty() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/ste.sty")
                .expect("ste.sty should exist");
        let sty = StyFile::parse(&data).expect("ste.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(sty.get_section(b"TILE").is_some());
    }

    #[test]
    fn test_parse_bil_sty() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/bil.sty")
                .expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");

        assert_eq!(sty.version, 700);
        assert!(sty.get_section(b"TILE").is_some());
    }

    #[test]
    fn test_parse_tiles() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/wil.sty")
                .expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");

        // Get palette from PALX
        let palette = sty
            .extract_palette()
            .expect("Should extract palette from PALX");

        // Parse tiles
        let tiles = sty.parse_tiles(&palette).expect("Should parse tiles");
        assert_eq!(tiles.len(), 992, "Should have 992 tiles");

        // Check first tile has non-zero pixels
        let tile0 = &tiles[0];
        assert_eq!(tile0.width, 64);
        assert_eq!(tile0.height, 64);
        assert_eq!(tile0.pixels.len(), 64 * 64 * 4);
        let non_zero: usize = tile0.pixels.iter().step_by(4).filter(|&&a| a > 0).count();
        assert!(non_zero > 0, "Tile 0 should have non-zero alpha pixels");
    }

    #[test]
    fn test_parse_tiles_ste() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/ste.sty")
                .expect("ste.sty should exist");
        let sty = StyFile::parse(&data).expect("ste.sty should parse");
        let palette = sty.extract_palette().expect("Should extract palette");
        let tiles = sty.parse_tiles(&palette).expect("Should parse tiles");
        assert_eq!(tiles.len(), 992);
    }

    #[test]
    fn test_parse_tiles_bil() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/bil.sty")
                .expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");
        let palette = sty.extract_palette().expect("Should extract palette");
        let tiles = sty.parse_tiles(&palette).expect("Should parse tiles");
        assert_eq!(tiles.len(), 992);
    }

    #[test]
    fn test_section_sizes() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/fstyle.sty")
                .expect("fstyle.sty should exist");
        let sty = StyFile::parse(&data).expect("fstyle.sty should parse");

        // PALX should be 32768 bytes
        if let Some(palx) = sty.get_section(b"PALX") {
            assert_eq!(palx.data.len(), 32768);
        }

        // SPRB should be 12 bytes
        if let Some(sprb) = sty.get_section(b"SPRB") {
            assert_eq!(sprb.data.len(), 12);
        }

        // PALB should be 16 bytes
        if let Some(palb) = sty.get_section(b"PALB") {
            assert_eq!(palb.data.len(), 16);
        }
    }

    #[test]
    fn test_invalid_file() {
        let result = StyFile::parse(b"Not a STY file");
        assert!(result.is_err());
    }

    #[test]
    fn test_too_short_file() {
        let result = StyFile::parse(b"GBST");
        assert!(result.is_err());
    }
}