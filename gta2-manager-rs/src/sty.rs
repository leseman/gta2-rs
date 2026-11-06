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

/// Palette lookup data extracted from PALB/PALX/PPAL.
#[derive(Debug, Clone)]
pub struct PaletteData {
    /// Virtual palette base for tiles (cumulative; always 0 in practice).
    pub tile_base: u16,
    /// Virtual palette base for sprites (cumulative tile palette count).
    pub sprite_base: u16,
    /// PALX: virtual palette → physical palette number.
    pub phys_palette: Vec<u16>,
    /// PPAL: physical palettes, 64 per 64K page, colour-major.
    pub ppal: Vec<u8>,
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

    /// Extract palette data from PALX/PPAL/PALB sections.
    ///
    /// The STY format stores palettes as:
    /// - PALB: `palette_base` struct whose fields are palette *counts* per graphic
    ///   class (tile, sprite, car_remap, …). The actual bases are cumulative sums
    ///   with the first base set to 0 (GBH Style Format §"Palette Bases").
    /// - PALX: palette index `phys_palette[16384]` mapping virtual → physical palette numbers
    /// - PPAL: physical palettes: pages of 64 palettes × 256 BGRA doublewords.
    pub fn extract_palette_data(&self) -> Option<PaletteData> {
        let palb = self.get_section(b"PALB")?;
        let palx = self.get_section(b"PALX")?;
        let ppal = self.get_section(b"PPAL")?;

        // PALB holds counts; convert to cumulative bases. `tile` is always base 0.
        let mut bases = [0u16; 8];
        for i in 0..8 {
            if palb.data.len() < (i + 1) * 2 {
                return None;
            }
            bases[i] = u16::from_le_bytes([palb.data[i * 2], palb.data[i * 2 + 1]]);
        }
        let counts = bases;
        let mut cumulative = 0u16;
        let mut pb = [0u16; 8];
        for i in 0..8 {
            pb[i] = cumulative;
            cumulative = cumulative.saturating_add(counts[i]);
        }

        // PALX: 16384 u16 values = 32768 bytes
        let mut phys_palette = Vec::with_capacity(16384);
        for i in 0..16384 {
            if palx.data.len() < (i + 1) * 2 {
                break;
            }
            phys_palette.push(u16::from_le_bytes([
                palx.data[i * 2],
                palx.data[i * 2 + 1],
            ]));
        }

        let ppal_data = ppal.data.clone();
        Some(PaletteData {
            tile_base: pb[0],
            sprite_base: pb[1],
            phys_palette,
            ppal: ppal_data,
        })
    }

    /// Read one color from a physical palette.
    ///
    /// Physical palettes are stored in 64K pages, each holding 64 palettes of
    /// 256 BGRA doublewords, saved in doubleword-wide columns down the page:
    /// `offset = page*65536 + color*256 + palette_in_page*4`.
    fn physical_color(ppal: &[u8], phys_palette_num: usize, color: usize) -> [u8; 3] {
        let page = phys_palette_num / 64;
        let in_page = phys_palette_num % 64;
        let offset = page * 65536 + color * 256 + in_page * 4;
        if offset + 4 > ppal.len() {
            return [0, 0, 0];
        }
        // BGRA order: byte 0 = B, byte 1 = G, byte 2 = R, byte 3 = A
        [ppal[offset + 2], ppal[offset + 1], ppal[offset]]
    }

    /// Build the 256-color RGB palette for a virtual palette number.
    fn palette_for_virtual(pal_data: &Option<PaletteData>, virtual_palette: u16) -> [[u8; 3]; 256] {
        let mut palette = [[0u8; 3]; 256];
        let Some(pd) = pal_data else {
            return palette;
        };
        let phys = match pd.phys_palette.get(virtual_palette as usize) {
            Some(&p) => p as usize,
            None => return palette,
        };
        for (i, entry) in palette.iter_mut().enumerate() {
            *entry = Self::physical_color(&pd.ppal, phys, i);
        }
        palette
    }

    /// Get the RGB palette for a specific tile.
    ///
    /// The virtual palette number for a tile is `tile_id + tile_base`.
    pub fn get_tile_palette(pal_data: &Option<PaletteData>, tile_id: u16) -> [[u8; 3]; 256] {
        let virtual_palette = match pal_data {
            Some(pd) => tile_id.wrapping_add(pd.tile_base),
            None => return [[0u8; 3]; 256],
        };
        Self::palette_for_virtual(pal_data, virtual_palette)
    }

    /// Parse tile graphics from the TILE section.
    /// GTAMP docs confirm tiles 992-1022 are reserved, so only tiles 0-991 exist.
    /// Each tile is 64x64 pixels = 4096 bytes of 8-bit palette indices.
    /// Each tile uses its own virtual palette: tile_id + tile_palette_base.
    /// Returns Vec of 992 tiles (index = tile_id).
    pub fn parse_tiles(&self, pal_data: &Option<PaletteData>) -> Result<Vec<StyTile>, String> {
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
            let palette = Self::get_tile_palette(pal_data, tile_id as u16);
            let mut rgba = Vec::with_capacity(TILE_SIZE * 4);
            // Tiles are stored in 64K pages, each page being a 256x256 image
            // containing a 4x4 grid of 64x64 tiles. A tile is therefore a
            // sub-rectangle of its page: rows are 256 bytes apart, not 64.
            let page = tile_id / 16;
            let in_page = tile_id % 16;
            let tx = in_page % 4;
            let ty = in_page / 4;
            let page_offset = page * 65536;
            for y in 0..64 {
                let row_offset = page_offset + (ty * 64 + y) * 256 + tx * 64;
                for x in 0..64 {
                    let palette_idx = data[row_offset + x] as usize;
                    if palette_idx == 0 {
                        // Palette index 0 is always transparent (GBH style format).
                        rgba.push(0);
                        rgba.push(0);
                        rgba.push(0);
                        rgba.push(0);
                    } else {
                        let rgb = palette[palette_idx];
                        rgba.push(rgb[0]); // R
                        rgba.push(rgb[1]); // G
                        rgba.push(rgb[2]); // B
                        rgba.push(255);    // A
                    }
                }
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

        // Get palette data from PALX/PPAL/PALB
        let pal_data = sty.extract_palette_data().expect("Should extract palette data");

        // Parse tiles
        let tiles = sty.parse_tiles(&Some(pal_data)).expect("Should parse tiles");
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
        let pal_data = sty.extract_palette_data().expect("Should extract palette data");
        let tiles = sty.parse_tiles(&Some(pal_data)).expect("Should parse tiles");
        assert_eq!(tiles.len(), 992);
    }

    #[test]
    fn test_parse_tiles_bil() {
        let data =
            std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/bil.sty")
                .expect("bil.sty should exist");
        let sty = StyFile::parse(&data).expect("bil.sty should parse");
        let pal_data = sty.extract_palette_data().expect("Should extract palette data");
        let tiles = sty.parse_tiles(&Some(pal_data)).expect("Should parse tiles");
        assert_eq!(tiles.len(), 992);
    }

    #[test]
    fn test_palette_bases_are_cumulative() {
        let data = std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/wil.sty")
            .expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data().expect("palette data");

        // PALB stores counts (992 tile palettes, 2089 sprite palettes...).
        // Bases are cumulative sums, so tiles start at 0 and sprites at 992.
        assert_eq!(pal.tile_base, 0, "tile palette base must be 0");
        assert_eq!(pal.sprite_base, 992, "sprite base = number of tile palettes");
    }

    #[test]
    fn test_physical_palettes_are_column_major() {
        let data = std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/wil.sty")
            .expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data().expect("palette data");

        // Tile 872 maps to a grey ramp. With palette-major (wrong) layout the
        // same indices resolve to unrelated colours.
        assert_eq!(pal.phys_palette[872], 26);
        let colors = StyFile::get_tile_palette(&Some(pal), 872);
        for (i, c) in colors.iter().enumerate().take(8).skip(1) {
            let spread = (*c.iter().max().unwrap() as i32) - (*c.iter().min().unwrap() as i32);
            assert!(
                spread <= 4,
                "colour {i} of tile 872 palette should be grey, got {c:?}"
            );
        }
    }

    #[test]
    fn test_tiles_are_paged() {
        let data = std::fs::read("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2/data/wil.sty")
            .expect("wil.sty should exist");
        let sty = StyFile::parse(&data).expect("wil.sty should parse");
        let pal = sty.extract_palette_data();

        // Each 64K page is a 256x256 image holding 4x4 tiles. Tile 1 starts at
        // byte 64 of page 0 (not at byte 4096), and its second row is 256 bytes
        // further along, not 64.
        let tile_data = &sty.get_section(b"TILE").expect("TILE").data;
        let tiles = sty.parse_tiles(&pal).expect("parse tiles");
        for y in [0usize, 1, 17, 63] {
            let raw = tile_data[y * 256 + 64];
            let alpha = tiles[1].pixels[(y * 64) * 4 + 3];
            assert_eq!(alpha, if raw == 0 { 0 } else { 255 }, "row {y} of tile 1");
        }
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