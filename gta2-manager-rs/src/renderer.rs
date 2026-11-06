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
            // Centre cell (128,128) in a 640x480 viewport.
            offset_x: 320.0 - 128.0 * 64.0,
            offset_y: 240.0 - 128.0 * 64.0,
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
    pub fn new(sty_file: StyFile, pal_data: Option<crate::sty::PaletteData>) -> Result<Self, String> {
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

    /// Render the map in a top-down view with vertical extrusion.
    ///
    /// The street plane (z=1) is drawn flat, like the original GTA2 view.
    /// Every block level above the street is lifted upward on screen, exposing
    /// its real side texture, which produces the semi-3D depth of the game.
    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let tile_size = 64.0 * self.camera.zoom;
        // Screen height of one block level (vertical extrusion).
        let level_height = tile_size * 0.5;
        let ctx = ui.ctx().clone();

        let screen = ui.available_rect_before_wrap();
        let painter = ui.painter_at(screen);

        // Visible cell range. Include a vertical margin for extruded blocks.
        let margin = ((8.0 * level_height) / tile_size).ceil() as i32 + 2;
        let start_x = (((screen.min.x - self.camera.offset_x) / tile_size).floor() as i32 - margin)
            .clamp(0, 255);
        let end_x = (((screen.max.x - self.camera.offset_x) / tile_size).ceil() as i32 + margin)
            .clamp(0, 255);
        let start_y = (((screen.min.y - self.camera.offset_y) / tile_size).floor() as i32 - margin)
            .clamp(0, 255);
        let end_y = (((screen.max.y - self.camera.offset_y) / tile_size).ceil() as i32 + margin)
            .clamp(0, 255);

        let full_uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));

        // Painter's algorithm: absolute z-level ascending.
        for za in 0..10usize {
            // 1) Lids of this level, north to south.
            for y in start_y..=end_y {
                for x in start_x..=end_x {
                    let block = match block_at(gmp_map, x, y, za) {
                        Some(b) => b,
                        None => continue,
                    };
                    let lid_tile = face_tile(block.lid);
                    if lid_tile == 0 {
                        continue;
                    }
                    let texture = match self.tile_texture(&ctx, lid_tile) {
                        Some(t) => t,
                        None => continue,
                    };
                    let shift = (za as f32 - 1.0) * level_height;
                    let sx = x as f32 * tile_size + self.camera.offset_x;
                    let sy = y as f32 * tile_size + self.camera.offset_y - shift;
                    let rect = egui::Rect::from_min_size(egui::pos2(sx, sy), egui::vec2(tile_size, tile_size));
                    painter.image(texture.id(), rect, full_uv, lid_tint(block.lid));
                }
            }

            // 2) South-facing walls of this level. Only above street level.
            if za >= 2 {
                for y in start_y..=end_y {
                    for x in start_x..=end_x {
                        let block = match block_at(gmp_map, x, y, za) {
                            Some(b) => b,
                            None => continue,
                        };
                        if block_at(gmp_map, x, y + 1, za).is_some() {
                            continue; // wall hidden by the block to the south
                        }
                        let wall_tile = face_tile(block.bottom);
                        if wall_tile == 0 {
                            continue;
                        }
                        let texture = match self.tile_texture(&ctx, wall_tile) {
                            Some(t) => t,
                            None => continue,
                        };
                        let sx = x as f32 * tile_size + self.camera.offset_x;
                        // Wall hangs below the block's lid: the top of the wall
                        // meets the bottom edge of the lid at this level.
                        let sy = (y as f32 + 1.0) * tile_size + self.camera.offset_y
                            - (za as f32 - 1.0) * level_height;
                        let rect = egui::Rect::from_min_size(
                            egui::pos2(sx, sy),
                            egui::vec2(tile_size, level_height),
                        );
                        painter.image(texture.id(), rect, full_uv, WALL_TINT);
                    }
                }
            }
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
/// Tint for a lid tile based on its lighting level (bits 10-11).
fn lid_tint(packed_face: u16) -> egui::Color32 {
    match face_lighting(packed_face) {
        0 => egui::Color32::WHITE,
        1 => egui::Color32::from_rgb(200, 200, 200),
        2 => egui::Color32::from_rgb(150, 150, 150),
        _ => egui::Color32::from_rgb(100, 100, 100),
    }
}

/// Side facing the camera is shaded slightly, like the original engine.
const WALL_TINT: egui::Color32 = egui::Color32::from_rgb(215, 215, 215);

/// Get the block at absolute level `za` in the column at (x, y).
fn block_at<'a>(gmp_map: &'a GmpMap, x: i32, y: i32, za: usize) -> Option<&'a BlockInfo> {
    if !(0..256).contains(&x) || !(0..256).contains(&y) {
        return None;
    }
    let column = gmp_map.columns[y as usize * 256 + x as usize].as_ref()?;
    let idx = za.checked_sub(column.offset as usize)?;
    let block_id = *column.block_ids.get(idx)?;
    if block_id == 0 {
        return None;
    }
    gmp_map.blocks.get(block_id as usize)
}
