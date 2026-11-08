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
//! layer sorted far -> near (Chebyshev distance from the camera centre), and
//! faces within a block in the engine's order (left, right, top, bottom, lid).
//! Everything goes into one mesh so that order is preserved exactly.

use crate::map::{face_flip, face_lighting, face_rotation, face_tile, BlockInfo, GmpMap};
use crate::sty::{StyFile, StyTile};
use eframe::egui;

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

/// Texture atlas for map tiles.
///
/// Every 64x64 STY tile lives in a fixed grid slot, so the whole map can be
/// drawn as a *single* mesh. That is essential for correctness: the original
/// engine paints every face immediately, in block order, so overlapping
/// transparent/coplanar tiles blend in a fixed order. Drawing one mesh per
/// tile and iterating a `HashMap` (as this renderer used to) reorders those
/// overlaps on every repaint, which shows up as flickering objects.
const TILE_PX: usize = 64;
const ATLAS_COLS: usize = 32;
const ATLAS_ROWS: usize = 32;
const ATLAS_WIDTH: usize = TILE_PX * ATLAS_COLS;
const ATLAS_HEIGHT: usize = TILE_PX * ATLAS_ROWS;

/// Half-texel inset, matching the engine's `0.5 .. 63.4999` tile UVs so
/// NEAREST sampling never bleeds into a neighbouring atlas slot.
const TILE_UV_LO: f32 = 0.5;
const TILE_UV_HI: f32 = 63.4999;

#[derive(Clone, Default)]
pub struct TileTextureCache {
    atlas: Option<egui::TextureHandle>,
}

impl TileTextureCache {
    pub fn new() -> Self {
        Self { atlas: None }
    }

    /// Build the atlas once and return its handle.
    pub fn atlas(&mut self, ctx: &egui::Context, tiles: &[StyTile]) -> egui::TextureHandle {
        if self.atlas.is_none() {
            let mut rgba = vec![0u8; ATLAS_WIDTH * ATLAS_HEIGHT * 4];
            for (tile_id, tile) in tiles.iter().enumerate().take(TILE_COUNT) {
                let dst_x = (tile_id % ATLAS_COLS) * TILE_PX;
                let dst_y = (tile_id / ATLAS_COLS) * TILE_PX;
                let w = (tile.width as usize).min(TILE_PX);
                let h = (tile.height as usize).min(TILE_PX);
                for y in 0..h {
                    let src = y * tile.width as usize * 4;
                    let dst = ((dst_y + y) * ATLAS_WIDTH + dst_x) * 4;
                    rgba[dst..dst + w * 4].copy_from_slice(&tile.pixels[src..src + w * 4]);
                }
            }
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [ATLAS_WIDTH, ATLAS_HEIGHT],
                &rgba,
            );
            self.atlas = Some(ctx.load_texture(
                "tile_atlas",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
        self.atlas.clone().expect("atlas was just created")
    }
}

/// Map tile-local UV coordinates (0..1) to atlas coordinates for `tile_id`.
fn atlas_uv(tile_id: u16, u: f32, v: f32) -> egui::Pos2 {
    let col = (tile_id as usize % ATLAS_COLS) as f32;
    let row = (tile_id as usize / ATLAS_COLS) as f32;
    let span = TILE_UV_HI - TILE_UV_LO;
    egui::pos2(
        (col * TILE_PX as f32 + TILE_UV_LO + u * span) / ATLAS_WIDTH as f32,
        (row * TILE_PX as f32 + TILE_UV_LO + v * span) / ATLAS_HEIGHT as f32,
    )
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

    /// Render the map with authentic semi-3D depth.
    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let ctx = ui.ctx().clone();
        let screen = ui.available_rect_before_wrap();

        // Fill the void background.
        ui.painter_at(screen).rect_filled(screen, 0.0, VOID_COLOR);

        let atlas = self.texture_cache.atlas(&ctx, &self.tiles);
        let mesh = self.build_mesh(gmp_map, screen, atlas.id());
        ui.painter_at(screen).add(egui::Shape::mesh(mesh));
    }

    /// Build the whole visible map as a single textured mesh.
    ///
    /// One mesh is required for correctness: it preserves the original
    /// engine's painter order (z-layers ascending, far-to-near cells, and
    /// within a block left, right, top, bottom, lid). Splitting the map into
    /// one mesh per texture and painting them in `HashMap` order reorders
    /// overlapping transparent or coplanar faces on every repaint, which
    /// appears as flickering objects.
    fn build_mesh(
        &self,
        gmp_map: &GmpMap,
        screen: egui::Rect,
        texture: egui::TextureId,
    ) -> egui::Mesh {
        let center = screen.center();

        let tile_size = 64.0 * self.camera.zoom;
        let cam_z = self.camera.depth;
        let cam_x = self.camera.center_x;
        let cam_y = self.camera.center_y;
        let cam_height = cam_z + 8.0;
        // So the street surface (lid at z=2) projects at exactly `tile_size` px.
        let screen_scale = tile_size * (cam_z + 6.0);

        // World-space cell range that can project onto the screen.  Use the
        // shallowest scale (z=0) so every possibly-visible cell is included.
        let max_half = screen.width().max(screen.height()) * 0.5;
        let scale_min = tile_size * (cam_z + 6.0) / (cam_z + 8.0);
        let r = (max_half / scale_min).ceil() as i32 + 2;
        let min_x = ((self.camera.center_x - r as f32).floor() as i32).clamp(0, 255);
        let max_x = ((self.camera.center_x + r as f32).ceil() as i32).clamp(0, 255);
        let min_y = ((self.camera.center_y - r as f32).floor() as i32).clamp(0, 255);
        let max_y = ((self.camera.center_y + r as f32).ceil() as i32).clamp(0, 255);

        let mut mesh = egui::Mesh::with_texture(texture);

        let project = |wx: f32, wy: f32, z: f32| -> egui::Pos2 {
            let depth = cam_height - z;
            let inv = depth.max(0.001).recip();
            let s = screen_scale * inv;
            egui::pos2(
                (wx - cam_x) * s + center.x,
                (wy - cam_y) * s + center.y,
            )
        };

        // Append a textured quad for `face` to the mesh. The face's flip and
        // rotation bits are applied to the UVs, then the tile-local UVs are
        // mapped into the atlas.
        let add_quad = |mesh: &mut egui::Mesh,
                        face: u16,
                        pts: [egui::Pos2; 4],
                        mut uvs: [(f32, f32); 4],
                        color: egui::Color32| {
            let tile_id = face_tile(face);
            if tile_id == 0 || tile_id as usize >= TILE_COUNT {
                return;
            }
            rotate_flip_uvs(&mut uvs, face);
            let base = mesh.vertices.len() as u32;
            for i in 0..4 {
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pts[i],
                    uv: atlas_uv(tile_id, uvs[i].0, uvs[i].1),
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
                    &mut mesh,
                    block.left,
                    [p_bl, p_tl, p_tl_t, p_bl_t],
                    [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                    wall_color,
                );
                // right face (east, x = x1), u along -y, v down from top.
                add_quad(
                    &mut mesh,
                    block.right,
                    [p_br, p_br_t, p_tr_t, p_tr],
                    [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
                    wall_color,
                );
                // top face (north, y = yf), u along +x, v down from top.
                add_quad(
                    &mut mesh,
                    block.top,
                    [p_bl, p_br, p_br_t, p_bl_t],
                    [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
                    wall_color,
                );
                // bottom face (south, y = y1), u along -x, v down from top.
                add_quad(
                    &mut mesh,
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
                        &mut mesh,
                        block.lid,
                        [p_bl_t, p_br_t, p_tr_t, p_tl_t],
                        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                        lid_color,
                    );
                }
            }
        }

        mesh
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

    /// Atlas UVs must stay inside their tile's slot (with the half-texel
    /// inset), otherwise NEAREST sampling picks up a neighbouring tile.
    #[test]
    fn atlas_uv_stays_inside_its_tile() {
        for tile_id in [0u16, 1, 31, 32, 33, 500, 991] {
            let col = tile_id as usize % ATLAS_COLS;
            let row = tile_id as usize / ATLAS_COLS;
            for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0), (0.5, 0.5)] {
                let p = atlas_uv(tile_id, u, v);
                let x = p.x * ATLAS_WIDTH as f32;
                let y = p.y * ATLAS_HEIGHT as f32;
                let min_x = (col * TILE_PX) as f32 + TILE_UV_LO;
                let max_x = (col * TILE_PX) as f32 + TILE_UV_HI;
                let min_y = (row * TILE_PX) as f32 + TILE_UV_LO;
                let max_y = (row * TILE_PX) as f32 + TILE_UV_HI;
                assert!(
                    x >= min_x - 1e-3 && x <= max_x + 1e-3,
                    "tile {tile_id} u={u} x={x} outside [{min_x}, {max_x}]"
                );
                assert!(
                    y >= min_y - 1e-3 && y <= max_y + 1e-3,
                    "tile {tile_id} v={v} y={y} outside [{min_y}, {max_y}]"
                );
            }
        }
    }

    fn one_block_map(block: BlockInfo) -> GmpMap {
        use crate::map::Column;
        let mut base = [[0u16; 256]; 256];
        let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
        base[128][128] = 1;
        columns[128 * 256 + 128] = Some(Column {
            height: 1,
            offset: 0,
            block_ids: vec![1],
        });
        GmpMap {
            base,
            columns,
            // Block 0 is never referenced; block 1 is the one drawn.
            blocks: vec![
                BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0,
                },
                block,
            ],
        }
    }

    fn test_renderer() -> MapRenderer {
        MapRenderer {
            sty_file: StyFile {
                version: 0,
                sections: Vec::new(),
            },
            tiles: Vec::new(),
            texture_cache: TileTextureCache::new(),
            camera: MapCamera::new(),
        }
    }

    /// Regression test for the transparent-tile flicker: the same view must
    /// produce exactly the same mesh every time.  The old renderer grouped
    /// quads by texture in a `HashMap`, whose iteration order changes between
    /// repaints, so overlapping transparent/coplanar tiles swapped order.
    #[test]
    fn mesh_build_is_deterministic() {
        let map = one_block_map(BlockInfo {
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid: 5,
            arrows: 0,
            slope_type: 0,
        });
        let renderer = test_renderer();
        let rect = egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 600.0),
        );
        let a = renderer.build_mesh(&map, rect, egui::TextureId::default());
        let b = renderer.build_mesh(&map, rect, egui::TextureId::default());
        assert_eq!(a.vertices, b.vertices);
        assert_eq!(a.indices, b.indices);
    }

    /// Faces must be emitted in the engine's per-block order
    /// (left, right, top, bottom, lid) so painter blending matches.
    #[test]
    fn mesh_keeps_engine_face_order() {
        let faces = [1u16, 2, 3, 4, 5];
        let map = one_block_map(BlockInfo {
            left: faces[0],
            right: faces[1],
            top: faces[2],
            bottom: faces[3],
            lid: faces[4],
            arrows: 0,
            slope_type: 0,
        });
        let renderer = test_renderer();
        let rect = egui::Rect::from_min_size(
            egui::pos2(0.0, 0.0),
            egui::vec2(800.0, 600.0),
        );
        let mesh = renderer.build_mesh(&map, rect, egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), faces.len() * 4);
        for (quad, &face) in faces.iter().enumerate() {
            let uv = mesh.vertices[quad * 4].uv;
            let col = (uv.x * ATLAS_WIDTH as f32).floor() as usize / TILE_PX;
            let row = (uv.y * ATLAS_HEIGHT as f32).floor() as usize / TILE_PX;
            let tile_id = (row * ATLAS_COLS + col) as u16;
            assert_eq!(
                tile_id,
                face_tile(face),
                "quad {quad} should use face tile {}",
                face_tile(face)
            );
        }
    }
}
