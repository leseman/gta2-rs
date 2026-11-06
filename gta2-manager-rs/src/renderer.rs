//! GTA2 map renderer for egui.
//! Renders GMP maps using STY tile graphics in top-down orthographic view (like original GTA2).

use crate::map::{face_lighting, face_tile, BlockInfo, GmpMap};
use crate::sty::{StyFile, StyTile};
use eframe::egui;

/// Texture cache for map tiles.
/// Stores egui TextureHandles indexed by tile_id.
#[derive(Clone, Default)]
pub struct TileTextureCache {
    textures: Vec<Option<egui::TextureHandle>>,
}

impl TileTextureCache {
    pub fn new() -> Self {
        Self {
            textures: vec![None; 1024], // tile IDs 0-1023
        }
    }

    /// Get or create a texture for the given tile.
    pub fn get_or_create(
        &mut self,
        ctx: &egui::Context,
        tile_id: u16,
        tile: &StyTile,
    ) -> Option<egui::TextureHandle> {
        if tile_id as usize >= self.textures.len() {
            return None;
        }

        if self.textures[tile_id as usize].is_none() {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [tile.width as usize, tile.height as usize],
                &tile.pixels,
            );
            let handle = ctx.load_texture(
                format!("tile_{}", tile_id),
                image,
                egui::TextureOptions::NEAREST,
            );
            self.textures[tile_id as usize] = Some(handle);
        }

        self.textures[tile_id as usize].clone()
    }
}

/// Camera position for map viewing (top-down).
#[derive(Debug, Clone, Copy, Default)]
pub struct MapCamera {
    pub offset_x: f32,
    pub offset_y: f32,
    pub zoom: f32,
}

impl MapCamera {
    pub fn new() -> Self {
        Self {
            offset_x: 400.0,
            offset_y: 300.0,
            zoom: 1.0,
        }
    }
}

/// Renderer for GTA2 maps (top-down orthographic, like the original game).
pub struct MapRenderer {
    pub sty_file: StyFile,
    pub tiles: Vec<StyTile>,
    texture_cache: TileTextureCache,
    camera: MapCamera,
}

impl MapRenderer {
    pub fn new(sty_file: StyFile, pal_data: Option<(u16, Vec<u16>, Vec<u8>)>) -> Result<Self, String> {
        let tiles = sty_file.parse_tiles(&pal_data)?;
        Ok(Self {
            sty_file,
            tiles,
            texture_cache: TileTextureCache::new(),
            camera: MapCamera::new(),
        })
    }

    /// Get the tile texture for a given tile ID, creating it if needed.
    fn tile_texture(&mut self, ctx: &egui::Context, tile_id: u16) -> Option<egui::TextureHandle> {
        if tile_id as usize >= self.tiles.len() {
            return None;
        }
        let tile = &self.tiles[tile_id as usize];
        self.texture_cache.get_or_create(ctx, tile_id, tile)
    }

    /// Render the map in top-down orthographic projection.
    /// Only renders visible tiles based on camera position.
    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let tile_size = 64.0 * self.camera.zoom;

        // Calculate visible range based on camera and screen size
        let screen_rect = ui.available_rect_before_wrap();
        let screen_w = screen_rect.width();
        let screen_h = screen_rect.height();

        // Map coordinates of screen corners (top-down)
        // screen_x = map_x * tile_size + camera.offset_x
        // screen_y = map_y * tile_size + camera.offset_y

        // For simplicity, render a window around the center
        let center_map_x = (screen_w / 2.0 - self.camera.offset_x) / tile_size;
        let center_map_y = (screen_h / 2.0 - self.camera.offset_y) / tile_size;

        let visible_range_x = ((screen_w / tile_size) as i32) + 2;
        let visible_range_y = ((screen_h / tile_size) as i32) + 2;

        let start_x = (center_map_x - visible_range_x as f32).floor() as i32;
        let end_x = (center_map_x + visible_range_x as f32).ceil() as i32;
        let start_y = (center_map_y - visible_range_y as f32).floor() as i32;
        let end_y = (center_map_y + visible_range_y as f32).ceil() as i32;

        // Clamp to map bounds
        let start_x = start_x.clamp(0, 255);
        let end_x = end_x.clamp(0, 255);
        let start_y = start_y.clamp(0, 255);
        let end_y = end_y.clamp(0, 255);

        // Render back-to-front for correct occlusion (painter's algorithm)
        // In top-down view: higher y is "further away", render those first
        for y in (start_y..=end_y).rev() {
            for x in (start_x..=end_x).rev() {
                self.render_cell(ui, gmp_map, x, y, tile_size);
            }
        }
    }

    /// Render a single map cell (x,y) - draw all blocks in the column.
    fn render_cell(
        &mut self,
        ui: &mut egui::Ui,
        gmp_map: &GmpMap,
        x: i32,
        y: i32,
        tile_size: f32,
    ) {
        // Find the column at (x,y)
        let col_idx = y as usize * 256 + x as usize;
        let column = match &gmp_map.columns[col_idx] {
            Some(c) => c,
            None => return, // Air at ground level
        };

        // Render blocks from bottom to top (painter's algorithm)
        for (z, &block_id) in column.block_ids.iter().enumerate() {
            let z_level = column.offset as usize + z;
            if block_id == 0 || block_id as usize >= gmp_map.blocks.len() {
                continue; // Air or invalid block
            }

            let block = gmp_map.blocks[block_id as usize];

            // Draw lid (top surface) - this is what you see in top-down view.
            // Only the topmost block of the column has a visible top surface;
            // interior blocks in a stack must not render their lids.
            if z + 1 >= column.block_ids.len() {
                let lid_tile = face_tile(block.lid);
                if lid_tile > 0 {
                    self.draw_topdown_tile(
                        ui,
                        lid_tile,
                        x as f32,
                        y as f32,
                        block.lid,
                        tile_size,
                    );
                }
            }

            // Draw side faces for blocks that stick up above neighbors
            // In top-down view, side faces only show at building edges
            self.draw_side_faces_topdown(ui, gmp_map, x, y, z_level, &block, tile_size);
        }
    }

    /// Draw a single top-down tile at map position (x,y).
    fn draw_topdown_tile(
        &mut self,
        ui: &mut egui::Ui,
        tile_id: u16,
        map_x: f32,
        map_y: f32,
        packed_face: u16,
        tile_size: f32,
    ) {
        // Top-down projection:
        // screen_x = map_x * tile_size + camera.offset_x
        // screen_y = map_y * tile_size + camera.offset_y
        let screen_x = map_x * tile_size + self.camera.offset_x;
        let screen_y = map_y * tile_size + self.camera.offset_y;

        // Get texture
        let texture = match self.tile_texture(ui.ctx(), tile_id) {
            Some(t) => t,
            None => return,
        };

        let size = egui::vec2(texture.size_vec2().x * self.camera.zoom,
                              texture.size_vec2().y * self.camera.zoom);

        // Apply lighting tint from face bits 10-11
        let lighting = face_lighting(packed_face);
        let tint = match lighting {
            0 => egui::Color32::WHITE,      // Full brightness
            1 => egui::Color32::from_rgb(200, 200, 200), // Slightly darker
            2 => egui::Color32::from_rgb(150, 150, 150), // Darker
            3 => egui::Color32::from_rgb(100, 100, 100), // Darkest
            _ => egui::Color32::WHITE,
        };

        // Draw at screen position
        ui.put(
            egui::Rect::from_center_size(egui::pos2(screen_x, screen_y), size),
            egui::Image::new((texture.id(), size)).tint(tint),
        );
    }

    /// Draw side faces of a block where adjacent cells don't block the view.
    /// In top-down view, side faces appear as thin strips at building edges.
    fn draw_side_faces_topdown(
        &mut self,
        ui: &mut egui::Ui,
        gmp_map: &GmpMap,
        x: i32,
        y: i32,
        z: usize,
        block: &BlockInfo,
        tile_size: f32,
    ) {
        // For top-down view, side faces are drawn as thin strips
        // at the edges of blocks where height changes

        // Left face strip (west wall of this cell)
        if !self.cell_has_block_at(gmp_map, x - 1, y, z) {
            let left_tile = face_tile(block.left);
            if left_tile > 0 {
                // Draw a thin vertical strip on the left edge
                let w = 4.0 * self.camera.zoom;
                let x0 = x as f32 * tile_size + self.camera.offset_x;
                let y0 = y as f32 * tile_size + self.camera.offset_y;
                let rect = egui::Rect::from_min_size(egui::pos2(x0 - w, y0), egui::vec2(w, tile_size));
                let strip_size = egui::vec2(w, tile_size);

                if let Some(texture) = self.tile_texture(ui.ctx(), left_tile) {
                    ui.put(rect, egui::Image::new((texture.id(), strip_size)));
                }
            }
        }

        // Right face strip (east wall of this cell)
        if !self.cell_has_block_at(gmp_map, x + 1, y, z) {
            let right_tile = face_tile(block.right);
            if right_tile > 0 {
                let w = 4.0 * self.camera.zoom;
                let x0 = x as f32 * tile_size + self.camera.offset_x;
                let y0 = y as f32 * tile_size + self.camera.offset_y;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(x0 + tile_size - w, y0),
                    egui::vec2(w, tile_size),
                );
                let strip_size = egui::vec2(w, tile_size);

                if let Some(texture) = self.tile_texture(ui.ctx(), right_tile) {
                    ui.put(rect, egui::Image::new((texture.id(), strip_size)));
                }
            }
        }

        // Top face strip (north wall)
        if !self.cell_has_block_at(gmp_map, x, y - 1, z) {
            let top_tile = face_tile(block.top);
            if top_tile > 0 {
                let w = 4.0 * self.camera.zoom;
                let x0 = x as f32 * tile_size + self.camera.offset_x;
                let y0 = y as f32 * tile_size + self.camera.offset_y;
                let rect = egui::Rect::from_min_size(egui::pos2(x0, y0 - w), egui::vec2(tile_size, w));
                let strip_size = egui::vec2(tile_size, w);

                if let Some(texture) = self.tile_texture(ui.ctx(), top_tile) {
                    ui.put(rect, egui::Image::new((texture.id(), strip_size)));
                }
            }
        }

        // Bottom face strip (south wall)
        if !self.cell_has_block_at(gmp_map, x, y + 1, z) {
            let bottom_tile = face_tile(block.bottom);
            if bottom_tile > 0 {
                let w = 4.0 * self.camera.zoom;
                let x0 = x as f32 * tile_size + self.camera.offset_x;
                let y0 = y as f32 * tile_size + self.camera.offset_y;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(x0, y0 + tile_size - w),
                    egui::vec2(tile_size, w),
                );
                let strip_size = egui::vec2(tile_size, w);

                if let Some(texture) = self.tile_texture(ui.ctx(), bottom_tile) {
                    ui.put(rect, egui::Image::new((texture.id(), strip_size)));
                }
            }
        }
    }

    /// Check if there's a block at (x,y) at height z.
    fn cell_has_block_at(&self, gmp_map: &GmpMap, x: i32, y: i32, z: usize) -> bool {
        if x < 0 || x >= 256 || y < 0 || y >= 256 {
            return true; // Treat out-of-bounds as solid
        }
        let col_idx = y as usize * 256 + x as usize;
        match &gmp_map.columns[col_idx] {
            Some(col) => {
                let col_start = col.offset as usize;
                let col_end = col_start + col.block_ids.len();
                if z >= col_start && z < col_end {
                    let block_id = col.block_ids[z - col_start];
                    block_id != 0
                } else {
                    false
                }
            }
            None => false,
        }
    }

    /// Handle camera movement from keyboard input.
    pub fn handle_input(&mut self, ui: &egui::Ui) {
        let speed = 20.0 / self.camera.zoom;
        let input = ui.input(|i| i.clone());

        if input.key_down(egui::Key::ArrowLeft) {
            self.camera.offset_x += speed;
        }
        if input.key_down(egui::Key::ArrowRight) {
            self.camera.offset_x -= speed;
        }
        if input.key_down(egui::Key::ArrowUp) {
            self.camera.offset_y += speed;
        }
        if input.key_down(egui::Key::ArrowDown) {
            self.camera.offset_y -= speed;
        }

        // Zoom with minus/equals keys
        if input.key_down(egui::Key::Minus) {
            self.camera.zoom = (self.camera.zoom - 0.05).max(0.1);
        }
        if input.key_down(egui::Key::Equals) {
            self.camera.zoom = (self.camera.zoom + 0.05).min(3.0);
        }
    }
}