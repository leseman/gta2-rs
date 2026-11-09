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

use crate::map::{
    face_flip, face_lighting, face_rotation, face_tile, slope_bits, BlockInfo, GmpMap, MapLight,
};
use crate::sty::{StyFile, StyTile};
use eframe::egui;

/// Dark fill for undrawn void regions so rare gaps do not look like render bugs.
const VOID_COLOR: egui::Color32 = egui::Color32::from_rgb(30, 30, 36);

/// Static per-face brightness bytes produced by the engine's
/// `set_shading_lev_4E9DB0` for the default level 15.
///
/// The four values are the left/west, right/east, top/north and bottom/south
/// face shades; `lid` is indexed by the GMP lid's bits 10-11 (0 = normal,
/// 1-3 = increasing darkness).
#[derive(Debug, Clone, Copy)]
struct FaceShading {
    west: u8,
    east: u8,
    north: u8,
    south: u8,
    lid: [u8; 4],
}

impl FaceShading {
    /// Reproduce `MapRenderer::set_shading_lev_4E9DB0`.
    fn from_level(level: u8) -> Self {
        let l = level as i32;
        let mid = (2 * l / 3) as u8;
        let base = (255 - 4 * l) as u8;
        let leva = (5 * (51 - l)) as u8;
        let top = base.wrapping_add(2 * mid);
        let lev_v6 = leva.wrapping_sub(mid);
        Self {
            west: top,
            east: leva.wrapping_sub(3 * mid),
            north: lev_v6,
            south: base,
            lid: [
                base.wrapping_add(3 * mid),
                top,
                base,
                lev_v6,
            ],
        }
    }
}

/// Direction in which a gradient-slope lid rises.
///
/// Matches `gmp_map_slope::field_0_gradient_direction` / the engine's
/// `car_surface_type` values (`NORTH_1` .. `EAST_4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SlopeDirection {
    North,
    South,
    West,
    East,
}

/// A gradient slope block's lid geometry within its 1-unit cell.
///
/// The engine's `gGmpSlopes_6F5BA8` table stores a gradient direction, a
/// gradient size (1, 2 or 8 steps per tile) and a level (which step this
/// block occupies).  `lower` and `higher` are the lid heights at the low and
/// high edges of the cell, as fractions of one block height.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SlopeGradient {
    direction: SlopeDirection,
    lower: f32,
    higher: f32,
}

impl SlopeGradient {
    /// Lid height at a tile-local corner (`x_off`, `y_off` in 0..1).
    fn height(self, x_off: f32, y_off: f32) -> f32 {
        let t = match self.direction {
            SlopeDirection::North => 1.0 - y_off,
            SlopeDirection::South => y_off,
            SlopeDirection::West => 1.0 - x_off,
            SlopeDirection::East => x_off,
        };
        self.lower + (self.higher - self.lower) * t
    }
}

/// Decode a GMP slope byte into a gradient slope, or `None` when the block is
/// flat or uses one of the special (diagonal wall / triangular / partial)
/// slope types.
///
/// Bits 0-1 are the surface type (air/road/pavement/field); bits 2-7 are the
/// slope index.  Indices 1-8 are half-height (2-step) slopes, 9-40 are
/// 1/8-height (8-step) slopes, and 41-44 are full-height (1-step) slopes.
/// Indices 45+ are the special types in `MapSlopes` (0xB4..0xF4) and index 63
/// (0xFC) means "the slope is in the block above".
fn slope_gradient(slope_type: u8) -> Option<SlopeGradient> {
    let bits = slope_bits(slope_type);
    if bits == 0 || bits >= 0xB4 {
        return None;
    }

    let idx = (slope_type >> 2) as usize;
    let (size, level, direction): (usize, usize, SlopeDirection) = if idx <= 8 {
        let direction = match (idx + 1) / 2 {
            1 => SlopeDirection::North,
            2 => SlopeDirection::South,
            3 => SlopeDirection::West,
            _ => SlopeDirection::East,
        };
        (2, if idx % 2 == 1 { 1 } else { 0 }, direction)
    } else if idx <= 40 {
        let k = idx - 9;
        let direction = match k / 8 + 1 {
            1 => SlopeDirection::North,
            2 => SlopeDirection::South,
            3 => SlopeDirection::West,
            _ => SlopeDirection::East,
        };
        (8, 7 - (k % 8), direction)
    } else {
        let direction = match idx - 40 {
            1 => SlopeDirection::North,
            2 => SlopeDirection::South,
            3 => SlopeDirection::West,
            _ => SlopeDirection::East,
        };
        (1, 0, direction)
    };

    Some(SlopeGradient {
        direction,
        lower: (size - level - 1) as f32 / size as f32,
        higher: (size - level) as f32 / size as f32,
    })
}

/// Spatial index for static map lights, matching the engine's 64x64 grid of
/// 4x4-tile buckets (`LightGrid`). A light is inserted into every bucket its
/// radius overlaps, so a vertex only has to inspect its own bucket.
const LIGHT_GRID_DIM: usize = 64;
const LIGHT_BUCKET_TILES: f32 = 4.0;

struct LightGrid {
    buckets: Vec<Vec<u32>>,
}

impl LightGrid {
    fn empty() -> Self {
        Self {
            buckets: vec![Vec::new(); LIGHT_GRID_DIM * LIGHT_GRID_DIM],
        }
    }

    fn new(lights: &[MapLight]) -> Self {
        let mut grid = Self::empty();
        for (idx, light) in lights.iter().enumerate() {
            if light.radius <= 0.0 {
                continue;
            }
            let x0 = ((light.x - light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            let x1 = ((light.x + light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            let y0 = ((light.y - light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            let y1 = ((light.y + light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            for by in y0.max(0)..=y1.min(LIGHT_GRID_DIM as i32 - 1) {
                for bx in x0.max(0)..=x1.min(LIGHT_GRID_DIM as i32 - 1) {
                    grid.buckets[by as usize * LIGHT_GRID_DIM + bx as usize]
                        .push(idx as u32);
                }
            }
        }
        grid
    }

    fn query(&self, x: f32, y: f32) -> &[u32] {
        let bx = ((x / LIGHT_BUCKET_TILES).floor() as i32).clamp(0, LIGHT_GRID_DIM as i32 - 1);
        let by = ((y / LIGHT_BUCKET_TILES).floor() as i32).clamp(0, LIGHT_GRID_DIM as i32 - 1);
        &self.buckets[by as usize * LIGHT_GRID_DIM + bx as usize]
    }
}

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
    /// True = Dusk (dynamic lighting pass), false = Noon (flat shading only).
    pub lighting: bool,
    /// Ambient level from the level script, 0..1.
    pub ambient: f32,
    /// Global face-shading level from the level script (default 15).
    pub shading_level: u8,
    /// Static GMP lights (already parsed from `LGHT`).
    lights: Vec<MapLight>,
    light_grid: LightGrid,
}

impl MapRenderer {
    pub fn new(sty_file: StyFile, pal_data: Option<crate::sty::PaletteData>) -> Result<Self, String> {
        let tiles = sty_file.parse_tiles(&pal_data)?;
        Ok(Self {
            sty_file,
            tiles,
            texture_cache: TileTextureCache::new(),
            camera: MapCamera::new(),
            lighting: false,
            ambient: 0.3,
            shading_level: 15,
            lights: Vec::new(),
            light_grid: LightGrid::empty(),
        })
    }

    /// Configure the static lighting model for a loaded map.
    ///
    /// `ambient` and `shading_level` come from the level's `.scr`; `enabled`
    /// is the manager's Noon/Dusk setting (`[video] lighting`).
    pub fn set_lighting(
        &mut self,
        lights: &[MapLight],
        ambient: f32,
        shading_level: u8,
        enabled: bool,
    ) {
        self.lights = lights.to_vec();
        self.light_grid = LightGrid::new(&self.lights);
        self.ambient = ambient;
        self.shading_level = shading_level;
        self.lighting = enabled;
    }

    /// Sum the static point lights at a world position.
    fn light_sum(&self, pos: [f32; 3]) -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        for &idx in self.light_grid.query(pos[0], pos[1]) {
            let Some(light) = self.lights.get(idx as usize) else {
                continue;
            };
            let dx = pos[0] - light.x;
            let dy = pos[1] - light.y;
            let dz = pos[2] - light.z;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 > light.radius * light.radius {
                continue;
            }
            let att = (light.radius - d2.sqrt()) / light.radius;
            if att <= 0.0 {
                continue;
            }
            let k = att * light.intensity;
            sum[0] += light.color[0] * k;
            sum[1] += light.color[1] * k;
            sum[2] += light.color[2] * k;
        }
        sum
    }

    /// Per-vertex colour for a face with static shade byte `shade`.
    ///
    /// Noon: `texture * shade/255`.
    /// Dusk: `min(1, ambient + (shade/255)^2 * sum(light))`.
    fn shade_color(&self, shade: u8, pos: [f32; 3]) -> egui::Color32 {
        let shade = shade as f32 / 255.0;
        if !self.lighting || self.ambient >= 1.0 {
            let v = (shade * 255.0).round().clamp(0.0, 255.0) as u8;
            return egui::Color32::from_rgb(v, v, v);
        }
        let sum = self.light_sum(pos);
        let mut rgb = [0u8; 3];
        for c in 0..3 {
            let v = self.ambient + shade * shade * sum[c];
            rgb[c] = (v.min(1.0) * 255.0).round() as u8;
        }
        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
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

        let shading = FaceShading::from_level(self.shading_level);

        // Append a textured quad for `face` to the mesh. The face's flip and
        // rotation bits are applied to the UVs, then the tile-local UVs are
        // mapped into the atlas. Each vertex is lit independently from its
        // world position, exactly like the engine's per-vertex lighting pass.
        let add_quad = |mesh: &mut egui::Mesh,
                        face: u16,
                        pts: [egui::Pos2; 4],
                        world: [[f32; 3]; 4],
                        mut uvs: [(f32, f32); 4],
                        shade: u8| {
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
                    color: self.shade_color(shade, world[i]),
                });
            }
            let tri = quad_triangle_indices(base);
            mesh.add_triangle(tri[0], tri[1], tri[2]);
            mesh.add_triangle(tri[3], tri[4], tri[5]);
        };

        for zb in 0..7i32 {
            let z_bot = zb as f32;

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

                // Top corners.  A gradient slope's lid is tilted: each
                // corner sits at a different height inside the block.
                // Flat blocks keep the full z_bot + 1 height.
                let slope = slope_gradient(block.slope_type);
                let top_z = |x_off: f32, y_off: f32| {
                    z_bot + slope.map_or(1.0, |s| s.height(x_off, y_off))
                };
                let z_bl = top_z(0.0, 0.0); // north-west
                let z_br = top_z(1.0, 0.0); // north-east
                let z_tr = top_z(1.0, 1.0); // south-east
                let z_tl = top_z(0.0, 1.0); // south-west
                let p_bl_t = project(xf, yf, z_bl);
                let p_br_t = project(x1, yf, z_br);
                let p_tr_t = project(x1, y1, z_tr);
                let p_tl_t = project(xf, y1, z_tl);

                // Face order matches RenderFlatBlock_4F66C0:
                // left, right, top, bottom, then lid.
                // left face (west, x = xf), u along +y, v down from top.
                add_quad(
                    &mut mesh,
                    block.left,
                    [p_bl, p_tl, p_tl_t, p_bl_t],
                    [
                        [xf, yf, z_bot],
                        [xf, y1, z_bot],
                        [xf, y1, z_tl],
                        [xf, yf, z_bl],
                    ],
                    [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                    shading.west,
                );
                // right face (east, x = x1), u along -y, v down from top.
                add_quad(
                    &mut mesh,
                    block.right,
                    [p_br, p_br_t, p_tr_t, p_tr],
                    [
                        [x1, yf, z_bot],
                        [x1, yf, z_br],
                        [x1, y1, z_tr],
                        [x1, y1, z_bot],
                    ],
                    [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
                    shading.east,
                );
                // top face (north, y = yf), u along +x, v down from top.
                add_quad(
                    &mut mesh,
                    block.top,
                    [p_bl, p_br, p_br_t, p_bl_t],
                    [
                        [xf, yf, z_bot],
                        [x1, yf, z_bot],
                        [x1, yf, z_br],
                        [xf, yf, z_bl],
                    ],
                    [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
                    shading.north,
                );
                // bottom face (south, y = y1), u along -x, v down from top.
                add_quad(
                    &mut mesh,
                    block.bottom,
                    [p_tl, p_tl_t, p_tr_t, p_tr],
                    [
                        [xf, y1, z_bot],
                        [xf, y1, z_tl],
                        [x1, y1, z_tr],
                        [x1, y1, z_bot],
                    ],
                    [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
                    shading.south,
                );

                // Lid (top surface; tilted for gradient slopes).
                let lid_tile = face_tile(block.lid);
                if lid_tile != 0 && (lid_tile as usize) < TILE_COUNT {
                    let lid_shade = shading.lid[face_lighting(block.lid) as usize];
                    add_quad(
                        &mut mesh,
                        block.lid,
                        [p_bl_t, p_br_t, p_tr_t, p_tl_t],
                        [
                            [xf, yf, z_bl],
                            [x1, yf, z_br],
                            [x1, y1, z_tr],
                            [xf, y1, z_tl],
                        ],
                        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                        lid_shade,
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
        let mut base = vec![[0u16; 256]; 256];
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
            lights: Vec::new(),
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
            lighting: false,
            ambient: 0.3,
            shading_level: 15,
            lights: Vec::new(),
            light_grid: LightGrid::empty(),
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

    /// The face-shading table must match `set_shading_lev_4E9DB0` for the
    /// levels used by the shipped level scripts (15, 20 and 27).
    #[test]
    fn face_shading_matches_engine() {
        let s15 = FaceShading::from_level(15);
        assert_eq!(
            (s15.west, s15.east, s15.north, s15.south, s15.lid),
            (215, 150, 170, 195, [225, 215, 195, 170])
        );

        let s20 = FaceShading::from_level(20);
        assert_eq!(
            (s20.west, s20.east, s20.north, s20.south, s20.lid),
            (201, 116, 142, 175, [214, 201, 175, 142])
        );

        let s27 = FaceShading::from_level(27);
        assert_eq!(
            (s27.west, s27.east, s27.north, s27.south, s27.lid),
            (183, 66, 102, 147, [201, 183, 147, 102])
        );
    }

    /// Slope bytes decode to the same direction/size/level entries as the
    /// engine's `gGmpSlopes_6F5BA8` table.  `slope_type & 3` is the surface
    /// type and is irrelevant to the geometry.
    #[test]
    fn slope_gradient_matches_engine_table() {
        // Flat surface types and special slopes are not gradient slopes.
        for flat in [0u8, 1, 2, 3, 0xFC, 0xB4, 0xF4] {
            assert_eq!(slope_gradient(flat), None, "slope byte {flat:#x}");
        }

        // 2-step slopes: 1..8, alternating half/full height.
        assert_eq!(
            slope_gradient(0x04),
            Some(SlopeGradient {
                direction: SlopeDirection::North,
                lower: 0.0,
                higher: 0.5,
            })
        );
        assert_eq!(
            slope_gradient(0x08),
            Some(SlopeGradient {
                direction: SlopeDirection::North,
                lower: 0.5,
                higher: 1.0,
            })
        );
        assert_eq!(
            slope_gradient(0x0C),
            Some(SlopeGradient {
                direction: SlopeDirection::South,
                lower: 0.0,
                higher: 0.5,
            })
        );

        // 8-step slopes: indices 9..40.
        assert_eq!(
            slope_gradient(0x24),
            Some(SlopeGradient {
                direction: SlopeDirection::North,
                lower: 0.0,
                higher: 0.125,
            })
        );
        // The selected block in the map editor: raw slope byte 41
        // (0x29) -> index 10 -> northwards 1/8 slope at level 6.
        assert_eq!(
            slope_gradient(41),
            Some(SlopeGradient {
                direction: SlopeDirection::North,
                lower: 0.125,
                higher: 0.25,
            })
        );
        assert_eq!(
            slope_gradient(0xA0),
            Some(SlopeGradient {
                direction: SlopeDirection::East,
                lower: 0.875,
                higher: 1.0,
            })
        );

        // 1-step slopes: indices 41..44.
        let one_step = [
            (0xA7, SlopeDirection::North),
            (0xAB, SlopeDirection::South),
            (0xAF, SlopeDirection::West),
            (0xB3, SlopeDirection::East),
        ];
        for (byte, direction) in one_step {
            assert_eq!(
                slope_gradient(byte),
                Some(SlopeGradient {
                    direction,
                    lower: 0.0,
                    higher: 1.0,
                }),
                "slope byte {byte:#x}"
            );
        }
    }

    #[test]
    fn slope_heights_rise_in_the_gradient_direction() {
        let north = SlopeGradient {
            direction: SlopeDirection::North,
            lower: 0.125,
            higher: 0.25,
        };
        assert_eq!(north.height(0.0, 0.0), 0.25);
        assert_eq!(north.height(1.0, 0.0), 0.25);
        assert_eq!(north.height(0.0, 1.0), 0.125);
        assert_eq!(north.height(1.0, 1.0), 0.125);

        let south = SlopeGradient {
            direction: SlopeDirection::South,
            ..north
        };
        assert_eq!(south.height(0.0, 0.0), 0.125);
        assert_eq!(south.height(1.0, 1.0), 0.25);

        let west = SlopeGradient {
            direction: SlopeDirection::West,
            ..north
        };
        assert_eq!(west.height(0.0, 0.0), 0.25);
        assert_eq!(west.height(1.0, 0.0), 0.125);

        let east = SlopeGradient {
            direction: SlopeDirection::East,
            ..north
        };
        assert_eq!(east.height(0.0, 0.0), 0.125);
        assert_eq!(east.height(1.0, 0.0), 0.25);
    }

    fn white_light(x: f32, y: f32, z: f32, radius: f32) -> MapLight {
        MapLight {
            color: [1.0, 1.0, 1.0],
            x,
            y,
            z,
            radius,
            intensity: 1.0,
            on_time: 0,
            off_time: 0,
            jitter: 0,
        }
    }

    #[test]
    fn light_sum_falls_off_linearly() {
        let mut renderer = test_renderer();
        renderer.set_lighting(&[white_light(10.0, 10.0, 2.0, 4.0)], 0.3, 15, true);

        let at_centre = renderer.light_sum([10.0, 10.0, 2.0]);
        assert!((at_centre[0] - 1.0).abs() < 1e-5, "{at_centre:?}");

        let halfway = renderer.light_sum([12.0, 10.0, 2.0]);
        assert!((halfway[0] - 0.5).abs() < 1e-5, "{halfway:?}");

        let at_edge = renderer.light_sum([14.0, 10.0, 2.0]);
        assert!(at_edge[0].abs() < 1e-5, "{at_edge:?}");

        let outside = renderer.light_sum([20.0, 10.0, 2.0]);
        assert!(outside[0].abs() < 1e-5, "{outside:?}");
    }

    #[test]
    fn shade_color_uses_ambient_and_point_light() {
        let mut renderer = test_renderer();
        renderer.set_lighting(&[white_light(10.0, 10.0, 2.0, 4.0)], 0.3, 15, true);

        // Dusk, no light nearby: only ambient remains.
        let dark = renderer.shade_color(255, [0.0, 0.0, 0.0]);
        assert_eq!(dark, egui::Color32::from_rgb(77, 77, 77));

        // Dusk at the light centre: ambient + (shade/255)^2 * 1.
        let lit = renderer.shade_color(255, [10.0, 10.0, 2.0]);
        assert_eq!(lit, egui::Color32::from_rgb(255, 255, 255));

        // Noon ignores lights and uses the single shade byte.
        renderer.lighting = false;
        let noon = renderer.shade_color(128, [10.0, 10.0, 2.0]);
        assert_eq!(noon, egui::Color32::from_rgb(128, 128, 128));
    }
}
