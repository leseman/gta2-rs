//! GTA2 map renderer for egui.
//! Renders GMP maps using STY tile graphics in isometric projection.

use crate::map::{face_rotation, face_tile, BlockInfo, Column, GmpMap};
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
                egui::TextureOptions::default(),
            );
            self.textures[tile_id as usize] = Some(handle);
        }

        self.textures[tile_id as usize].clone()
    }
}

/// Camera position for map viewing.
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

/// Renderer for GTA2 maps.
pub struct MapRenderer {
    pub sty_file: StyFile,
    pub tiles: Vec<StyTile>,
    pub palette: [[u8; 3]; 256],
    texture_cache: TileTextureCache,
    camera: MapCamera,
}

impl MapRenderer {
    pub fn new(sty_file: StyFile, palette: [[u8; 3]; 256]) -> Result<Self, String> {
        let tiles = sty_file.parse_tiles(&palette)?;
        Ok(Self {
            sty_file,
            tiles,
            palette,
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

    /// Render the map in isometric projection.
    /// Only renders visible tiles based on camera position.
    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let tile_size = 64.0 * self.camera.zoom;
        let half_w = tile_size / 2.0;
        let half_h = tile_size / 4.0; // Isometric diamond height is half of width

        // Calculate visible range based on camera and screen size
        let screen_rect = ui.available_rect_before_wrap();
        let screen_w = screen_rect.width();
        let screen_h = screen_rect.height();

        // Map coordinates of screen corners (in isometric space)
        // screen_x = (map_x - map_y) * half_w + camera.offset_x
        // screen_y = (map_x + map_y) * half_h - map_z * half_h + camera.offset_y

        // For simplicity, render a window around the center
        let center_map_x = (screen_w / 2.0 - self.camera.offset_x) / half_w;
        let center_map_y = (screen_h / 2.0 - self.camera.offset_y) / half_h;

        let visible_range = ((screen_w.max(screen_h) / half_w) as i32) + 2;

        let start_x = (center_map_x - visible_range as f32).floor() as i32;
        let end_x = (center_map_x + visible_range as f32).ceil() as i32;
        let start_y = (center_map_y - visible_range as f32).floor() as i32;
        let end_y = (center_map_y + visible_range as f32).ceil() as i32;

        // Clamp to map bounds
        let start_x = start_x.clamp(0, 255);
        let end_x = end_x.clamp(0, 255);
        let start_y = start_y.clamp(0, 255);
        let end_y = end_y.clamp(0, 255);

        // Render each visible cell's top-most block lid
        for y in start_y..=end_y {
            for x in start_x..=end_x {
                self.render_cell(ui, gmp_map, x, y, half_w, half_h);
            }
        }
    }

    /// Render a single map cell (x,y) - draw the top-most block's lid.
    fn render_cell(
        &mut self,
        ui: &mut egui::Ui,
        gmp_map: &GmpMap,
        x: i32,
        y: i32,
        half_w: f32,
        half_h: f32,
    ) {
        // Find the column at (x,y)
        let col_idx = y as usize * 256 + x as usize;
        let column = match &gmp_map.columns[col_idx] {
            Some(c) => c,
            None => return, // Air at ground level
        };

        // Render from bottom to top (painter's algorithm)
        for (z, &block_id) in column.block_ids.iter().enumerate() {
            let z_level = column.offset as usize + z;
            if block_id == 0 || block_id as usize >= gmp_map.blocks.len() {
                continue; // Air or invalid block
            }

            let block = gmp_map.blocks[block_id as usize];

            // Draw lid (top surface)
            let lid_tile = face_tile(block.lid);
            if lid_tile > 0 {
                self.draw_iso_tile(
                    ui,
                    lid_tile,
                    x as f32,
                    y as f32,
                    z_level as f32,
                    half_w,
                    half_h,
                );
            }

            // Draw side faces
            self.draw_side_faces(ui, gmp_map, x, y, z_level, &block, half_w, half_h);
        }
    }

    /// Draw a single isometric tile at map position (x,y,z).
    fn draw_iso_tile(
        &mut self,
        ui: &mut egui::Ui,
        tile_id: u16,
        map_x: f32,
        map_y: f32,
        map_z: f32,
        half_w: f32,
        half_h: f32,
    ) {
        // Isometric projection:
        // screen_x = (map_x - map_y) * half_w + camera.offset_x
        // screen_y = (map_x + map_y) * half_h - map_z * tile_height + camera.offset_y
        let screen_x = (map_x - map_y) * half_w + self.camera.offset_x;
        let screen_y = (map_x + map_y) * half_h - map_z * half_h + self.camera.offset_y;

        // Get texture
        let texture = match self.tile_texture(ui.ctx(), tile_id) {
            Some(t) => t,
            None => return,
        };

        let size = egui::vec2(texture.size_vec2().x * self.camera.zoom,
                              texture.size_vec2().y * self.camera.zoom);

        // Draw at isometric position using ui.put() for exact positioning
        ui.put(
            egui::Rect::from_center_size(egui::pos2(screen_x, screen_y), size),
            egui::Image::new((texture.id(), size)),
        );
    }

    /// Draw side faces of a block where adjacent cells don't block the view.
    fn draw_side_faces(
        &mut self,
        ui: &mut egui::Ui,
        gmp_map: &GmpMap,
        x: i32,
        y: i32,
        z: usize,
        block: &BlockInfo,
        half_w: f32,
        half_h: f32,
    ) {
        // Left face
        if !self.cell_has_block_at(gmp_map, x - 1, y, z) {
            let left_tile = face_tile(block.left);
            if left_tile > 0 {
                self.draw_iso_tile(
                    ui,
                    left_tile,
                    x as f32 - 0.5,
                    y as f32 + 0.5,
                    z as f32,
                    half_w,
                    half_h,
                );
            }
        }

        // Right face
        if !self.cell_has_block_at(gmp_map, x + 1, y, z) {
            let right_tile = face_tile(block.right);
            if right_tile > 0 {
                self.draw_iso_tile(
                    ui,
                    right_tile,
                    x as f32 + 0.5,
                    y as f32 - 0.5,
                    z as f32,
                    half_w,
                    half_h,
                );
            }
        }

        // Top face (north)
        if !self.cell_has_block_at(gmp_map, x, y - 1, z) {
            let top_tile = face_tile(block.top);
            if top_tile > 0 {
                self.draw_iso_tile(
                    ui,
                    top_tile,
                    x as f32 - 0.5,
                    y as f32 - 0.5,
                    z as f32,
                    half_w,
                    half_h,
                );
            }
        }

        // Bottom face (south)
        if !self.cell_has_block_at(gmp_map, x, y + 1, z) {
            let bottom_tile = face_tile(block.bottom);
            if bottom_tile > 0 {
                self.draw_iso_tile(
                    ui,
                    bottom_tile,
                    x as f32 + 0.5,
                    y as f32 + 0.5,
                    z as f32,
                    half_w,
                    half_h,
                );
            }
        }
    }

    /// Check if there's a block at (x,y) at height z.
    fn cell_has_block_at(&self, gmp_map: &GmpMap, x: i32, y: i32, z: usize) -> bool {
        if x < 0 || x >= 256 || y < 0 || y >= 256 {
            return true; // Treat out-of-bounds as solid (don't draw face)
        }
        let col_idx = y as usize * 256 + x as usize;
        match &gmp_map.columns[col_idx] {
            Some(col) => {
                // Check if z falls within this column's block range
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

        // Zoom with mouse wheel
        if input.key_down(egui::Key::Minus) {
            self.camera.zoom = (self.camera.zoom - 0.05).max(0.1);
        }
        if input.key_down(egui::Key::Equals) {
            self.camera.zoom = (self.camera.zoom + 0.05).min(3.0);
        }
    }
}

impl Default for MapRenderer {
    fn default() -> Self {
        // This won't work without STY data, but provides a Default impl
        panic!("MapRenderer must be created with MapRenderer::new()");
    }
}
