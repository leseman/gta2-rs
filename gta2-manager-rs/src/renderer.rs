//! GTA2 map renderer for egui.
//!
//! Renders GMP maps using STY tile graphics with the game's authentic
//! semi-3D radial projection (see `CriminalRETeam/gta2_re`
//! `MapRenderer.cpp`).
//!
//! Projection (MapRenderer::ProjectVert_46BC70):
//!     inv_depth(z) = 1 / (cam_z + 8 - z)
//!     sx = (x - cam_x) * screen_scale * inv_depth(z) + center_x
//!     sy = (y - cam_y) * screen_scale * inv_depth(z) + center_y
//! where `screen_scale = tile_size * (cam_z + 6)` so the street surface
//! (block index 1, lid at z=2) renders at exactly `tile_size` pixels.
//!
//! Each stored block occupies one world level [z, z+1].  Sides connect the
//! bottom (z) projection to the top (z+1) projection and the lid is drawn on
//! top.  All four sides (left/west, right/east, top/north, bottom/south) plus
//! the lid are drawn.  Painter's algorithm: layers ascending z, cells within a
//! layer sorted far -> near (Chebyshev distance from the camera centre).

use crate::map::{face_flip, face_lighting, face_rotation, face_tile, BlockInfo, GmpMap};
use crate::sty::{StyFile, StyTile};
use eframe::egui;

use std::collections::HashMap;

/// Dark fill for undrawn void regions so rare gaps do not look like render bugs.
const VOID_COLOR: egui::Color32 = egui::Color32::from_rgb(30, 30, 36);

/// Tint for side (wall) faces, slightly shaded like the original engine.
const WALL_TINT: egui::Color32 = egui::Color32::from_rgb(205, 205, 205);

/// Lighting multiplier per lid lighting level (bits 10-11): 0=brightest..3=darkest.
const LID_LIGHT: [f32; 4] = [1.00, 0.88, 0.70, 0.55];

/// Tile ids >= this are sentinels and must be skipped.
const TILE_COUNT: usize = 992;

/// Triangle indices for a quad whose four vertices were pushed in ring order
/// (`base+0` .. `base+3`).  Both triangles must share the `0`-`2` diagonal;
/// using the `1`-`3` diagonal for the second triangle instead makes the two
/// triangles overlap on one side and leaves a corner triangle unpainted, which
/// shows up as black void triangles on the map.
#[inline]
fn quad_triangle_indices(base: u32) -> [u32; 6] {
    [base, base + 1, base + 2, base, base + 2, base + 3]
}

/// Apply a face's flip (bit 13) and rotation (bits 14-15) to its texture
/// coordinates, matching the original engine's `gbh_DrawTile`: rotate the tile
/// in 90-degree clockwise steps, then mirror it left-to-right when flipped.
///
/// The engine permutes the four UVs (`new[i] = old[P(i)]`) rather than
/// transforming the values.  This matters for side faces, whose base UVs are
/// already rotated relative to the tile: permuting keeps the map rotation in
/// tile space, exactly like the original.
fn rotate_flip_uvs(uvs: &mut [(f32, f32); 4], face: u16) {
    // P[i] is the old vertex whose UV ends up on vertex i.
    let permutation = match (face_rotation(face), face_flip(face)) {
        (0, false) => [0, 1, 2, 3],
        (1, false) => [3, 0, 1, 2], // 90 deg clockwise
        (2, false) => [2, 3, 0, 1], // 180 deg
        (3, false) => [1, 2, 3, 0], // 270 deg clockwise
        (0, true) => [1, 0, 3, 2],
        (1, true) => [0, 3, 2, 1],
        (2, true) => [3, 2, 1, 0],
        (3, true) => [2, 1, 0, 3],
        _ => [0, 1, 2, 3],
    };
    let old = *uvs;
    for (uv, &src) in uvs.iter_mut().zip(permutation.iter()) {
        *uv = old[src];
    }
}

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

/// Camera for map viewing, in world-space cell coordinates.
#[derive(Debug, Clone, Copy, Default)]
pub struct MapCamera {
    /// World cell x at the centre of the screen.
    pub center_x: f32,
    /// World cell y at the centre of the screen.
    pub center_y: f32,
    /// Zoom multiplier (1.0 = one 64px tile = 64 screen points at street level).
    pub zoom: f32,
    /// Camera height (cam_z).  ~5.0 gives a readable GTA2 city look.
    pub depth: f32,
}

impl MapCamera {
    pub fn new() -> Self {
        Self {
            center_x: 128.0,
            center_y: 128.0,
            zoom: 1.0,
            depth: 5.0,
        }
    }
}

/// Renderer for GTA2 maps with authentic semi-3D depth.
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

    /// Render the map with authentic semi-3D depth.
    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let ctx = ui.ctx().clone();
        let screen = ui.available_rect_before_wrap();
        let center = screen.center();

        let tile_size = 64.0 * self.camera.zoom;
        let cam_z = self.camera.depth;
        let cam_x = self.camera.center_x;
        let cam_y = self.camera.center_y;
        let cam_height = cam_z + 8.0;
        // So the street surface (lid at z=2) projects at exactly `tile_size` px.
        let screen_scale = tile_size * (cam_z + 6.0);

        // Fill the void background.
        ui.painter_at(screen).rect_filled(screen, 0.0, VOID_COLOR);

        // World-space cell range that can project onto the screen.  Use the
        // shallowest scale (z=0) so every possibly-visible cell is included.
        let max_half = screen.width().max(screen.height()) * 0.5;
        let scale_min = tile_size * (cam_z + 6.0) / (cam_z + 8.0);
        let r = (max_half / scale_min).ceil() as i32 + 2;
        let min_x = ((self.camera.center_x - r as f32).floor() as i32).clamp(0, 255);
        let max_x = ((self.camera.center_x + r as f32).ceil() as i32).clamp(0, 255);
        let min_y = ((self.camera.center_y - r as f32).floor() as i32).clamp(0, 255);
        let max_y = ((self.camera.center_y + r as f32).ceil() as i32).clamp(0, 255);

        // One mesh per tile texture, painted separately.
        let mut groups: HashMap<u16, egui::Mesh> = HashMap::new();

        let project = |wx: f32, wy: f32, z: f32| -> egui::Pos2 {
            let depth = cam_height - z;
            let inv = depth.max(0.001).recip();
            let s = screen_scale * inv;
            egui::pos2(
                (wx - cam_x) * s + center.x,
                (wy - cam_y) * s + center.y,
            )
        };

        // Append a textured quad to the mesh group for `face`'s tile, creating
        // the group (and loading the texture) on first use.  The face's flip
        // and rotation bits are applied to the UVs here.
        let add_quad = |groups: &mut HashMap<u16, egui::Mesh>,
                            renderer: &mut MapRenderer,
                            ctx: &egui::Context,
                            face: u16,
                            pts: [egui::Pos2; 4],
                            mut uvs: [(f32, f32); 4],
                            color: egui::Color32| {
            let tile_id = face_tile(face);
            if tile_id == 0 || tile_id as usize >= TILE_COUNT {
                return;
            }
            if renderer.tiles.get(tile_id as usize).is_none() {
                return;
            }
            let texture = match renderer.tile_texture(ctx, tile_id) {
                Some(t) => t,
                None => return,
            };
            rotate_flip_uvs(&mut uvs, face);
            let mesh = groups.entry(tile_id).or_insert_with(|| {
                egui::Mesh::with_texture(texture.id())
            });
            let base = mesh.vertices.len() as u32;
            for i in 0..4 {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pts[i],
                    uv: egui::pos2(uvs[i].0, uvs[i].1),
                    color,
                });
            }
            let tri = quad_triangle_indices(base);
            mesh.add_triangle(tri[0], tri[1], tri[2]);
            mesh.add_triangle(tri[3], tri[4], tri[5]);
        };

        for zb in 0..7i32 {
            let z_bot = zb as f32;
            let z_top = zb as f32 + 1.0;

            // Gather cells with a block at this absolute level.
            let mut cells: Vec<(i32, i32, &BlockInfo)> = Vec::new();
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if let Some(b) = block_at(gmp_map, x, y, zb as usize) {
                        cells.push((x, y, b));
                    }
                }
            }
            // Far (outer) cells first -> near cells last, so nearer geometry
            // paints over farther geometry.
            cells.sort_by(|&(ax, ay, _), &(bx, by, _)| {
                let da = ((ax as f32 - self.camera.center_x).abs())
                    .max((ay as f32 - self.camera.center_y).abs());
                let db = ((bx as f32 - self.camera.center_x).abs())
                    .max((by as f32 - self.camera.center_y).abs());
                db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
            });

            for &(x, y, block) in &cells {
                let xf = x as f32;
                let yf = y as f32;
                let x1 = xf + 1.0;
                let y1 = yf + 1.0;

                // Bottom corners (z = z_bot).
                let p_bl = project(xf, yf, z_bot);
                let p_br = project(x1, yf, z_bot);
                let p_tr = project(x1, y1, z_bot);
                let p_tl = project(xf, y1, z_bot);
                // Top corners (z = z_top).
                let p_bl_t = project(xf, yf, z_top);
                let p_br_t = project(x1, yf, z_top);
                let p_tr_t = project(x1, y1, z_top);
                let p_tl_t = project(xf, y1, z_top);

                let wall_color = WALL_TINT;

                // Face order matches RenderFlatBlock_4F66C0:
                // left, right, top, bottom, then lid.
                // left face (west, x = xf), u along +y, v down from top.
                add_quad(
                    &mut groups, self, &ctx,
                    block.left,
                    [p_bl, p_tl, p_tl_t, p_bl_t],
                    [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                    wall_color,
                );
                // right face (east, x = x1), u along -y, v down from top.
                add_quad(
                    &mut groups, self, &ctx,
                    block.right,
                    [p_br, p_br_t, p_tr_t, p_tr],
                    [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
                    wall_color,
                );
                // top face (north, y = yf), u along +x, v down from top.
                add_quad(
                    &mut groups, self, &ctx,
                    block.top,
                    [p_bl, p_br, p_br_t, p_bl_t],
                    [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
                    wall_color,
                );
                // bottom face (south, y = y1), u along -x, v down from top.
                add_quad(
                    &mut groups, self, &ctx,
                    block.bottom,
                    [p_tl, p_tl_t, p_tr_t, p_tr],
                    [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
                    wall_color,
                );

                // Lid (top surface at z = z_top).
                let lid_tile = face_tile(block.lid);
                if lid_tile != 0 && (lid_tile as usize) < TILE_COUNT {
                    let light = LID_LIGHT[face_lighting(block.lid) as usize];
                    let lid_color = egui::Color32::from_rgb(
                        (255.0 * light) as u8,
                        (255.0 * light) as u8,
                        (255.0 * light) as u8,
                    );
                    add_quad(
                        &mut groups, self, &ctx,
                        block.lid,
                        [p_bl_t, p_br_t, p_tr_t, p_tl_t],
                        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                        lid_color,
                    );
                }
            }
        }

        // Paint each texture group.
        for (_tile_id, mesh) in groups {
            ui.painter_at(screen).add(egui::Shape::mesh(mesh));
        }
    }

    /// Handle camera movement from keyboard input.
    pub fn handle_input(&mut self, ui: &egui::Ui) {
        let step = 2.0 / self.camera.zoom;
        let input = ui.input(|i| i.clone());

        if input.key_down(egui::Key::ArrowLeft) {
            self.camera.center_x -= step;
        }
        if input.key_down(egui::Key::ArrowRight) {
            self.camera.center_x += step;
        }
        if input.key_down(egui::Key::ArrowUp) {
            self.camera.center_y -= step;
        }
        if input.key_down(egui::Key::ArrowDown) {
            self.camera.center_y += step;
        }

        // Zoom with minus/equals keys.
        if input.key_down(egui::Key::Minus) {
            self.camera.zoom = (self.camera.zoom - 0.05).max(0.1);
        }
        if input.key_down(egui::Key::Equals) {
            self.camera.zoom = (self.camera.zoom + 0.05).min(4.0);
        }

        // Camera height with PageUp/PageDown.
        if input.key_pressed(egui::Key::PageUp) {
            self.camera.depth = (self.camera.depth + 0.5).min(14.0);
        }
        if input.key_pressed(egui::Key::PageDown) {
            self.camera.depth = (self.camera.depth - 0.5).max(0.5);
        }
    }
}

/// Get the block at absolute level `za` in the column at (x, y).
///
/// `block_ids[i]` sits at absolute z = `offset + i`; valid z range
/// `[offset, height)`.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn point_in_triangle(p: egui::Pos2, a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> bool {
        let d1 = (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
        let d2 = (p.x - c.x) * (b.y - c.y) - (b.x - c.x) * (p.y - c.y);
        let d3 = (p.x - a.x) * (c.y - a.y) - (c.x - a.x) * (p.y - a.y);
        let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
        let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
        !(has_neg && has_pos)
    }

    /// Every point of a quad must be covered by one of its two triangles.
    ///
    /// Regression test for the black void triangles seen on map textures: the
    /// second triangle used to be built along the other diagonal, so the two
    /// triangles overlapped on the right and left the left corner triangle
    /// unpainted (showing the void background through it).
    #[test]
    fn quad_triangles_cover_the_whole_quad() {
        let corners = [
            egui::pos2(0.0, 0.0),
            egui::pos2(1.0, 0.0),
            egui::pos2(1.0, 1.0),
            egui::pos2(0.0, 1.0),
        ];
        let idx = quad_triangle_indices(0);
        let t0 = [
            corners[idx[0] as usize],
            corners[idx[1] as usize],
            corners[idx[2] as usize],
        ];
        let t1 = [
            corners[idx[3] as usize],
            corners[idx[4] as usize],
            corners[idx[5] as usize],
        ];

        let mut uncovered = Vec::new();
        for yi in 0..=64 {
            for xi in 0..=64 {
                let p = egui::pos2(xi as f32 / 64.0, yi as f32 / 64.0);
                if !point_in_triangle(p, t0[0], t0[1], t0[2])
                    && !point_in_triangle(p, t1[0], t1[1], t1[2])
                {
                    uncovered.push(p);
                }
            }
        }
        assert!(
            uncovered.is_empty(),
            "{} sample points uncovered, e.g. {:?}",
            uncovered.len(),
            &uncovered[..uncovered.len().min(4)]
        );
    }

    /// Rotation/flip must match the original engine's `gbh_DrawTile` UV
    /// permutation: 90/180/270 degrees clockwise, then a left-right mirror.
    #[test]
    fn rotate_flip_uvs_matches_engine() {
        let base = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let cases = [
            (0u16, false, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            (1, false, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (2, false, [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
            (3, false, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (0, true, [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]),
            (1, true, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]),
            (2, true, [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
            (3, true, [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
        ];
        for (rot, flip, expected) in cases {
            let face = (rot << 14) | ((flip as u16) << 13) | 1;
            let mut uvs = base;
            rotate_flip_uvs(&mut uvs, face);
            assert_eq!(uvs, expected, "rot={rot} flip={flip}");
        }
    }
}
