//! The sprites of the style file and the deltas of the damage.

use super::*;

impl StyFile {
    /// Decode one global `SPRX` sprite entry with the requested palette.
    ///
    /// `index` is the global index into `SPRX` (for peds this is
    /// `sprite_graphic_bases()[1] + local_ped_sprite`). Sprite pixels are
    /// 8-bit palette indices stored in `SPRG` with a 256-byte row stride,
    /// exactly like the engine's `sprite_index::CopyPixels_5ABB00`.
    pub fn parse_sprite(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        palette: SpritePalette,
    ) -> Option<StySprite> {
        pal_data.as_ref()?;
        let colors = self.sprite_colors(pal_data, index, palette);
        self.decode_sprite(pal_data, index, &colors)
    }

    /// Decode one global `SPRX` sprite entry, clearing the pixels of one
    /// palette index to transparent.
    ///
    /// `clear_colour` is `None` for every sprite but the gang icons: the
    /// engine clears the pixels of palette index 1 - the red background
    /// of the icon - from the sprites of the definitions 287 to 293 when
    /// the object definitions are built (`ObjectDefinitions::
    /// ClearColour1PixelsOfDefinitions287To293`, reG2
    /// `Source/ObjectDefinitions.cpp:1091`), via
    /// `sprite_index::ClearPixelsOfColour_5ABAA0` (reG2
    /// `Source/gtx_0x106C.cpp:1279`), which writes 0 - the transparent
    /// index - over every pixel of that colour, so that only the logo of
    /// the gang draws over the car. See
    /// [`crate::objects::cleared_sprite_colour`].
    pub fn parse_sprite_clearing_colour(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        palette: SpritePalette,
        clear_colour: Option<u8>,
    ) -> Option<StySprite> {
        pal_data.as_ref()?;
        let colors = self.sprite_colors(pal_data, index, palette);
        self.decode_sprite_cleared(pal_data, index, &colors, clear_colour)
    }

    /// The colours of a sprite with the given palette.
    ///
    /// The palette of a sprite is the one of its own global `SPRX` entry or
    /// one of the shared remap palettes.
    fn sprite_colors(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        palette: SpritePalette,
    ) -> [[u8; 3]; 256] {
        let Some(pd) = pal_data.as_ref() else {
            return [[0u8; 3]; 256];
        };
        let virtual_palette = match palette {
            SpritePalette::Own => pd.sprite_base.wrapping_add(index as u16),
            SpritePalette::PedRemap(remap) => pd.ped_remap_base.wrapping_add(remap as u16),
            SpritePalette::CodeObjRemap(remap) => pd.code_obj_remap_base.wrapping_add(remap as u16),
            SpritePalette::CarRemap(remap) => pd.car_remap_base.wrapping_add(remap as u16),
        };
        Self::palette_for_virtual(pal_data, virtual_palette)
    }

    /// The palette indices of a sprite in the page layout of the engine.
    ///
    /// The engine stores the pixels of a sprite with a stride of 256 bytes
    /// (`sprite_index::CopyPixels_5ABB00`, reG2
    /// `Source/gtx_0x106C.cpp:1303`), and the deltas of the style file
    /// use that layout.
    fn sprite_page(&self, index: usize) -> Option<(usize, usize, Vec<u8>)> {
        let sprx = self.get_section(b"SPRX")?;
        let sprg = self.get_section(b"SPRG")?;
        let entry = index.checked_mul(8)?;
        if entry + 8 > sprx.data.len() {
            return None;
        }
        let data_ptr = u32::from_le_bytes([
            sprx.data[entry],
            sprx.data[entry + 1],
            sprx.data[entry + 2],
            sprx.data[entry + 3],
        ]) as usize;
        let width = sprx.data[entry + 4] as usize;
        let height = sprx.data[entry + 5] as usize;
        if width == 0 || height == 0 {
            return None;
        }
        let mut indices = vec![0u8; height * SPRITE_PAGE_STRIDE];
        for y in 0..height {
            let row = data_ptr + y * SPRITE_PAGE_STRIDE;
            if row + width > sprg.data.len() {
                return None;
            }
            indices[y * SPRITE_PAGE_STRIDE..y * SPRITE_PAGE_STRIDE + width]
                .copy_from_slice(&sprg.data[row..row + width]);
        }
        Some((width, height, indices))
    }

    /// The picture of a damaged sprite.
    ///
    /// `DamageAreaFlags::ApplyDamageDeltas_48F820` (reG2
    /// `Source/sprite.cpp:355`) walks the bits of the damage mask: the bits
    /// 0 to 21 are the deltas of the sprite itself, the bits 22 to 31 are
    /// the mirror images of the deltas 5 to 14
    /// (`sprite_delta::ApplyMirroredToPixels_5ABA40`).
    ///
    /// The result is the picture of the sprite with the deltas drawn over
    /// it - the dents and the broken lights of a damaged car.
    pub fn apply_damage_deltas(
        &self,
        pal_data: &Option<PaletteData>,
        sprite_index: usize,
        mask: u32,
        palette: SpritePalette,
    ) -> Option<StySprite> {
        pal_data.as_ref()?;
        let Some(deltas) = self.deltas.deltas_of(sprite_index as u16) else {
            return None;
        };
        let (width, height, mut indices) = self.sprite_page(sprite_index)?;
        // The bits of the mask: the bit 0 is the first delta.
        let mut remaining = mask;
        let mut delta_index = 0u32;
        let mut bit = 1u32;
        while remaining != 0 {
            if remaining & bit != 0 {
                let delta = if delta_index >= 22 {
                    deltas.get((delta_index - 17) as usize)
                } else {
                    deltas.get(delta_index as usize)
                };
                if let Some(delta) = delta {
                    if delta_index >= 22 {
                        delta.apply_mirrored(&mut indices, width);
                    } else {
                        delta.apply(&mut indices);
                    }
                }
                remaining &= !bit;
            }
            bit <<= 1;
            delta_index += 1;
        }
        // The picture with the colours of the palette.
        let colors = self.sprite_colors(pal_data, sprite_index, palette);
        let mut pixels = vec![0u8; width * height * 4];
        for y in 0..height {
            for x in 0..width {
                let color = indices[y * SPRITE_PAGE_STRIDE + x] as usize;
                if color == 0 {
                    continue;
                }
                let rgb = colors[color];
                let at = (y * width + x) * 4;
                pixels[at] = rgb[0];
                pixels[at + 1] = rgb[1];
                pixels[at + 2] = rgb[2];
                pixels[at + 3] = 255;
            }
        }
        Some(StySprite {
            width: width as u16,
            height: height as u16,
            pixels,
        })
    }

    /// Decode one global `SPRX` sprite entry with a physical palette.
    ///
    /// The palette of a sprite is the one the style file gives it, but the
    /// engine swaps it at run time for the roll of the credits; see
    /// [`StyFile::parse_font_glyph_with_palette`].
    pub fn parse_sprite_with_physical_palette(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        physical_palette: u16,
    ) -> Option<StySprite> {
        let colors = Self::palette_for_physical(pal_data, physical_palette as usize);
        self.decode_sprite(pal_data, index, &colors)
    }

    /// Decode the pixels of a sprite with the colours of a palette.
    fn decode_sprite(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        colors: &[[u8; 3]; 256],
    ) -> Option<StySprite> {
        self.decode_sprite_cleared(pal_data, index, colors, None)
    }

    /// Decode the pixels of a sprite, treating the pixels of one further
    /// palette index as transparent.
    ///
    /// `clear_colour` is `None` for every sprite but the gang icons, whose
    /// red background (palette index 1) the engine clears to the
    /// transparent index 0 when the definitions are built
    /// (`ObjectDefinitions::
    /// ClearColour1PixelsOfDefinitions287To293`, reG2
    /// `Source/ObjectDefinitions.cpp:1091`).
    fn decode_sprite_cleared(
        &self,
        pal_data: &Option<PaletteData>,
        index: usize,
        colors: &[[u8; 3]; 256],
        clear_colour: Option<u8>,
    ) -> Option<StySprite> {
        let sprx = self.get_section(b"SPRX")?;
        let sprg = self.get_section(b"SPRG")?;
        let entry = index.checked_mul(8)?;
        if entry + 8 > sprx.data.len() {
            return None;
        }
        let data_ptr = u32::from_le_bytes([
            sprx.data[entry],
            sprx.data[entry + 1],
            sprx.data[entry + 2],
            sprx.data[entry + 3],
        ]) as usize;
        let width = sprx.data[entry + 4] as usize;
        let height = sprx.data[entry + 5] as usize;
        if width == 0 || height == 0 {
            return None;
        }

        pal_data.as_ref()?;

        let mut pixels = vec![0u8; width * height * 4];
        for y in 0..height {
            let row = data_ptr + y * 256;
            if row + width > sprg.data.len() {
                return None;
            }
            for x in 0..width {
                let color_idx = sprg.data[row + x] as usize;
                let dst = (y * width + x) * 4;
                let cleared = Some(sprg.data[row + x]) == clear_colour;
                if color_idx != 0 && !cleared {
                    let rgb = colors[color_idx];
                    pixels[dst] = rgb[0];
                    pixels[dst + 1] = rgb[1];
                    pixels[dst + 2] = rgb[2];
                    pixels[dst + 3] = 255;
                }
            }
        }

        Some(StySprite {
            width: width as u16,
            height: height as u16,
            pixels,
        })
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
        let section = self.get_section(b"TILE").ok_or("TILE section not found")?;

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
                        rgba.push(255); // A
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
