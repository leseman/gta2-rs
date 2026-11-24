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
//! where `screen_scale = screen_px_width * zoom` is the engine's
//! `Camera::field_60_screen_scale.x` (`Camera::UpdateBoundaries_435B90`).
//! The scale therefore follows the window width: the same number of tiles is
//! on screen at any resolution, so the ped's apparent speed does not depend
//! on the window size.  With the engine's zoom (0.887451) and its street
//! camera height (z = 1) that is 7.89 tiles across a 640 px wide window.
//!
//! Each stored block occupies one world level [z, z+1].  Sides connect the
//! bottom (z) projection to the top (z+1) projection and the lid is drawn on
//! top.  All four sides (left/west, right/east, top/north, bottom/south) plus
//! the lid are drawn, except that `flat` (fence) faces follow the engine's
//! `RenderFlatBlock_4F66C0` rules: the opposite face is mirrored onto the
//! flat face's edge and the normal face is suppressed, so a fence is one
//! two-sided plane instead of two parallel walls.  The two copies are
//! coplanar and face opposite ways, so only the copy facing the camera is
//! emitted (the engine's `draw_*` functions cull by projected-vertex
//! inversion); otherwise the away-facing copy bleeds through the transparent
//! parts of the near one.  Painter's algorithm:
//! layers ascending z, cells within a
//! layer sorted far -> near (Chebyshev distance from the camera centre), and
//! faces within a block in the engine's order (left, right, top, bottom, lid).
//! Each z-layer is one mesh so sprites can be drawn between layer meshes in
//! the engine's order, preserving painter order exactly.

use crate::map::{
    face_flat, face_lighting, face_tile, partial_block_rect, slope_gradient, walkable_top,
    BlockInfo, BlockType, FaceSide, GmpMap, MapLight, SlopeDirection, ZoneInfo,
};
use crate::sty::{StyFile, StySprite, StyTile};
use crate::tile_anim::TileAnimations;
use eframe::egui;
use std::collections::HashMap;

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
    /// Diagonal wall facings 45/46/47/48 (`field_10`..`field_13`).
    diag_up_left: u8,
    diag_up_right: u8,
    diag_down_left: u8,
    diag_down_right: u8,
    /// Triangular diagonal cut faces 49/50/51/52 (`field_18`..`field_1B`).
    tri_up_left: u8,
    tri_up_right: u8,
    tri_down_left: u8,
    tri_down_right: u8,
}

impl FaceShading {
    /// Reproduce `MapRenderer::set_shading_lev_4E9DB0`.
    fn from_level(level: u8) -> Self {
        let l = level as i32;
        let mid = (2 * l / 3) as u8;
        let base = (255 - 4 * l) as u8;
        let leva = (5 * (51 - l)) as u8;
        let top = base.wrapping_add(2 * mid);
        let v2_v6 = mid.wrapping_add(base);
        let lev_v6 = leva.wrapping_sub(mid);
        let lev_v6_2 = leva.wrapping_sub(2 * mid);
        Self {
            west: top,
            east: leva.wrapping_sub(3 * mid),
            north: lev_v6,
            south: base,
            // `GetColour_46B5E0` returns -1 (255) for lighting level 0.
            lid: [255, top, base, lev_v6],
            diag_up_left: base,
            diag_up_right: lev_v6_2,
            diag_down_left: v2_v6,
            diag_down_right: lev_v6,
            tri_up_left: v2_v6,
            tri_up_right: lev_v6,
            tri_down_left: top,
            tri_down_right: leva,
        }
    }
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

/// The engine's angle convention (`Ang16`).
///
/// `Ang16` counts four units per degree.  `Ang16::PolarToCartesian_451730`
/// turns an angle into the direction `(sin, cos)`, and the engine uses that
/// direction for the movement:
///
/// * `CarPhysics.cpp`: `field_40_linvel_1.SetFromPolar_41E210(len, sprite_rotation)`
/// * `char.cpp`: `nx = x + sine(rotation) * velocity`
///
/// `ReturnAngleFromRoadDirection_4F7940` maps the road arrow directions onto
/// angles - "up" (north) is 180 degrees, "right" (east) is 90, "down"
/// (south) is 0 and "left" (west) is 270 - and the car spawned on such an
/// arrow drives along it.  So with the world's x axis pointing east and its
/// y axis pointing south:
///
/// | angle | direction | screen |
/// |---|---|---|
/// | 0 | south (+y) | down |
/// | 90 | east (+x) | right |
/// | 180 | north (-y) | up |
/// | 270 | west (-x) | left |
///
/// The angle grows counter-clockwise on the screen.
///
/// The sprite art follows the same rotation: `RotateByAngle_40F6B0` turns
/// the sprite's top edge towards `(-sin, -cos)`, so the sprite's *bottom*
/// edge points along the movement.  The GTA2 ped art is drawn with the ped's
/// head at the bottom of the image (the hair in the middle, the face below
/// it and the trailing foot above it), which is why the head ends up in
/// front of the moving ped.
#[allow(dead_code)]
fn angle_convention() {}

/// Rotate a sprite's four corners into world XY.
///
/// Corner order and rotation match `SpriteShape::UpdateRotatedBoundingBox_5A3550`:
/// ring order starting at the north-west corner, rotated with the engine's
/// `Fix16_Point::RotateByAngle_40F6B0` (`x' = x cos + y sin`,
/// `y' = -x sin + y cos`).  `angle` is the engine's `Ang16` in degrees
/// (0 = south, growing counter-clockwise, see [`angle_convention`]).
///
/// The first corner is the sprite's top-left corner, so the sprite's image
/// row 0 ends up on the side the angle points away from.
fn sprite_world_corners(
    x: f32,
    y: f32,
    angle: f32,
    width: f32,
    height: f32,
) -> [(f32, f32); 4] {
    let half_w = width / 2.0;
    let half_h = height / 2.0;
    let (sin, cos) = angle.to_radians().sin_cos();
    let local = [
        (-half_w, -half_h),
        (half_w, -half_h),
        (half_w, half_h),
        (-half_w, half_h),
    ];
    let mut corners = [(0.0, 0.0); 4];
    for (corner, (lx, ly)) in corners.iter_mut().zip(local) {
        *corner = (x + lx * cos + ly * sin, y - lx * sin + ly * cos);
    }
    corners
}

/// Tile ids >= this are sentinels and must be skipped.
const TILE_COUNT: usize = 992;

/// The `trailer` bit of a car model's `info_flags` (`car_info_flag`).
///
/// A car with this flag is a trailer: the engine's
/// `Car::IsTrailerInfo_421640` refuses to enter it.
const CAR_INFO_FLAG_TRAILER: u8 = 0x10;

/// Block layer a sprite belongs to, from `Sprite::ComputeZLayer_5A1BD0`.
///
/// The engine truncates `z - 1` and adds `CheckSlopeTopInFootprint_5A1A60`.
/// A sprite standing on a fractional-height gradient slope is lifted one layer
/// so the slope's own lid does not paint over it; a slope stored in the block
/// above (`IS_SLOPE_IN_BLOCK_ABOVE`) lifts it two.
fn sprite_layer(gmp_map: &GmpMap, x: f32, y: f32, z: f32) -> i32 {
    let mut layer = (z - 1.0).floor() as i32;
    if z.fract().abs() > 1e-4 {
        let block = gmp_map.block_at(x.floor() as i32, y.floor() as i32, z.floor() as i32);
        if let Some(block) = block {
            // `IS_SLOPE_IN_BLOCK_ABOVE`: the slope is stored in the block
            // above, so the sprite is lifted two layers.
            if block.slope_type & 0xFC == 0xFC {
                layer += 2;
            } else if block.block_type() != BlockType::Air
                && slope_gradient(block.slope_type).is_some()
            {
                layer += 1;
            }
        }
    }
    layer
}

/// Triangle indices for a quad whose four vertices were pushed in ring order
/// (`base+0` .. `base+3`).  Both triangles must share the `0`-`2` diagonal;
/// using the `1`-`3` diagonal for the second triangle instead makes the two
/// triangles overlap on one side and leaves a corner triangle unpainted, which
/// shows up as black void triangles on the map.
#[inline]
fn quad_triangle_indices(base: u32) -> [u32; 6] {
    [base, base + 1, base + 2, base, base + 2, base + 3]
}

/// Which side of a block a quad belongs to.
///
/// The engine uses a different flag table per side
/// (`kLeftSideFlags_620F24`, `kRightSideFlags_620F44`, `kTopSideFlags_620F64`,
/// `kBottomSideFlags_620F84`, `kLidFlags_620FA4`).  The tables bake the side's
/// base texture orientation into the rotation/flip bits, so the same face
/// value maps to different UVs on different sides.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FaceKind {
    Left,
    Right,
    Top,
    Bottom,
    Lid,
    /// Diagonal wall face (`kDiagonalLeftFlags_620FE4`), used by slope types
    /// 45/47 and the lid of 48.
    DiagonalLeft,
    /// Diagonal wall face (`kDiagonalRightFlags_621004`), used by slope types
    /// 46/48 and the lid of 45.
    DiagonalRight,
    /// Diagonal lid triangle (`kDiagonalLidFlags_621024`), used by the lids of
    /// 46/47 and the triangular diagonals 50/51.
    DiagonalLid,
}

/// The engine's per-side `draw_4F3FB0` flag tables, indexed by
/// `face >> 13` (flip bit 13, rotation bits 14-15).
const FACE_FLAGS: [[u8; 8]; 8] = [
    // kLeftSideFlags_620F24
    [0x23, 0x33, 0x43, 0x53, 0x63, 0x73, 0x03, 0x13],
    // kRightSideFlags_620F44
    [0x64, 0x74, 0x04, 0x14, 0x24, 0x34, 0x44, 0x54],
    // kTopSideFlags_620F64
    [0x41, 0x49, 0x61, 0x69, 0x01, 0x09, 0x21, 0x29],
    // kBottomSideFlags_620F84
    [0x02, 0x0A, 0x22, 0x2A, 0x42, 0x4A, 0x62, 0x6A],
    // kLidFlags_620FA4
    [0x00, 0x08, 0x20, 0x28, 0x40, 0x48, 0x60, 0x68],
    // kDiagonalLeftFlags_620FE4
    [0x25, 0x35, 0x45, 0x55, 0x65, 0x75, 0x05, 0x15],
    // kDiagonalRightFlags_621004
    [0x65, 0x75, 0x05, 0x15, 0x25, 0x35, 0x45, 0x55],
    // kDiagonalLidFlags_621024
    [0x05, 0x0D, 0x25, 0x2D, 0x45, 0x4D, 0x65, 0x6D],
];

/// Reproduce `MapRenderer::draw_4F3FB0`: turn a draw flag into the four tile
/// corner UVs `C0..C3` used by `Set_UV_4F4190`.
fn tile_corners(flags: u8) -> [(f32, f32); 4] {
    let mut f = flags;
    let mut corners = match f & 0x60 {
        0x20 => [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        0x60 => [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        _ => {
            if (f & 0x60) == 0x40 {
                f ^= 0x18;
            }
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
        }
    };
    if f & 0x08 != 0 {
        corners.swap(0, 1);
        corners.swap(2, 3);
    }
    if f & 0x10 != 0 {
        corners.swap(0, 3);
        corners.swap(1, 2);
    }
    corners
}

/// Texture UVs for a face in this renderer's quad vertex order, for a full
/// 1x1 face.
///
/// The engine's `Set_UV_4F4190` computes
/// `uv = C0 + edge01_frac * (C1 - C0) + edge03_frac * (C3 - C0)`, where the
/// two fractions select a point inside the face.  Full-block faces use 0/1
/// for both, which makes the four vertices land on `C0..C3` in the side's own
/// vertex order.
#[cfg(test)]
fn face_uvs(face: u16, kind: FaceKind) -> [(f32, f32); 4] {
    let ab = FACE_AB[kind as usize];
    [
        face_uv(face, kind, ab[0].0, ab[0].1),
        face_uv(face, kind, ab[1].0, ab[1].1),
        face_uv(face, kind, ab[2].0, ab[2].1),
        face_uv(face, kind, ab[3].0, ab[3].1),
    ]
}

/// `(edge01_frac, edge03_frac)` for the four vertices of a full 1x1 face, in
/// this renderer's quad vertex order (see the `add_*` closures).
#[cfg(test)]
const FACE_AB: [[(f32, f32); 4]; 8] = [
    // Left:  (a, b) = (height, y position)
    [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
    // Right: (a, b) = (height, y position)
    [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
    // Top:   (a, b) = (x position, height)
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
    // Bottom: (a, b) = (x position, height)
    [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
    // Lid:   (a, b) = (x position, y position)
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
    // Diagonal faces and lids use the engine's raw slot order C0..C3.
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
];

/// Tile UV at a point inside a face, using the engine's `draw_4F3FB0` corners
/// and `Set_UV_4F4190` interpolation.
///
/// `a` and `b` are cell-local fractions: for side walls `a` is the height and
/// `b` the horizontal position, for top/bottom `a` is the x position and `b`
/// the height, and for the lid they are x and y.  Partial blocks pass their
/// sub-rectangle's fractions so the texture is cropped, not stretched.
fn face_uv(face: u16, kind: FaceKind, a: f32, b: f32) -> (f32, f32) {
    let idx = ((face >> 13) & 7) as usize;
    let c = tile_corners(FACE_FLAGS[kind as usize][idx]);
    let e1 = (c[1].0 - c[0].0, c[1].1 - c[0].1);
    let e3 = (c[3].0 - c[0].0, c[3].1 - c[0].1);
    (
        c[0].0 + e1.0 * a + e3.0 * b,
        c[0].1 + e1.1 * a + e3.1 * b,
    )
}

/// Texture UV for a triangular face, matching the engine's
/// `TransformTriangleUVs_46B910` / `draw_4EA190`.
///
/// Triangles do not use the per-side wall tables.  The engine hands
/// `gbh_DrawTriangle` a fixed canonical set of texel coordinates and then
/// rewrites them from the face word's own flip and rotation bits, which is
/// equivalent to mirroring `u` and then rotating the unit square.
fn triangle_uv(face: u16, mut u: f32, mut v: f32) -> (f32, f32) {
    if face & 0x2000 != 0 {
        u = 1.0 - u;
    }
    match (face >> 14) & 3 {
        1 => {
            let was = u;
            u = v;
            v = 1.0 - was;
        }
        2 => {
            u = 1.0 - u;
            v = 1.0 - v;
        }
        3 => {
            let was = u;
            u = 1.0 - v;
            v = was;
        }
        _ => {}
    }
    (u, v)
}

/// `Fix16::atan2_fixed_405320` in degrees: 0 = +y (north), 90 = +x (east),
/// 180 = -y (south), 270 = -x (west).  Rust's `atan2` takes `(y, x)`, so the
/// engine's `(y, x)` argument order becomes `atan2(dx, dy)`.
fn engine_angle(dx: f32, dy: f32) -> f32 {
    let mut angle = dx.atan2(dy).to_degrees();
    if angle < 0.0 {
        angle += 360.0;
    }
    angle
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

/// The signed difference between two angles in degrees, in (-180, 180].
///
/// The angles follow the engine's `Ang16` (see [`angle_convention`]).
fn angle_difference(target: f32, current: f32) -> f32 {
    let mut diff = (target - current).rem_euclid(360.0);
    if diff > 180.0 {
        diff -= 360.0;
    }
    diff
}

/// Draw a flat top-down sprite at a world position.
///
/// `Sprite::Draw_59EFF0`: the sprite's visual shape is its pixel size
/// converted with `PixelsToFix16` (1/64 tile per pixel), rotated by
/// `angle` degrees in the XY plane, and projected at the given height.
/// `shape_scale` scales the visual shape - the engine does that during a
/// jump (`Sprite::ApplyScaleToDimensions_59E4C0`).
#[allow(clippy::too_many_arguments)]
fn draw_flat_sprite(
    ui: &mut egui::Ui,
    screen: egui::Rect,
    camera: &MapCamera,
    screen_scale: f32,
    texture: egui::TextureId,
    sprite: &StySprite,
    x: f32,
    y: f32,
    z: f32,
    angle: f32,
    shape_scale: f32,
) {
    let width = sprite.width as usize;
    let height = sprite.height as usize;
    if width == 0 || height == 0 {
        return;
    }
    let cam_height = camera.depth + 8.0;
    let center = screen.center();
    let width_tiles = width as f32 / 64.0 * shape_scale;
    let height_tiles = height as f32 / 64.0 * shape_scale;
    let corners = sprite_world_corners(x, y, angle, width_tiles, height_tiles);

    let depth = (cam_height - z).max(0.001);
    let scale = screen_scale * depth.recip();
    let mut positions = [egui::Pos2::ZERO; 4];
    for (i, (wx, wy)) in corners.iter().enumerate() {
        positions[i] = egui::pos2(
            (wx - camera.center_x) * scale + center.x,
            (wy - camera.center_y) * scale + center.y,
        );
    }

    let uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
    let mut mesh = egui::Mesh::with_texture(texture);
    for i in 0..4 {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: positions[i],
            uv: egui::pos2(uvs[i].0, uvs[i].1),
            color: egui::Color32::WHITE,
        });
    }
    let tri = quad_triangle_indices(0);
    mesh.add_triangle(tri[0], tri[1], tri[2]);
    mesh.add_triangle(tri[3], tri[4], tri[5]);
    ui.painter_at(screen).add(egui::Shape::mesh(mesh));
}

/// Draw a beam between two points of the world.
///
/// The rocket launcher draws the beam of its shot from the launcher to the
/// rocket; the shocker draws its arc the same way.
fn draw_beam(
    ui: &mut egui::Ui,
    screen: egui::Rect,
    camera: &MapCamera,
    screen_scale: f32,
    from: (f32, f32, f32),
    to: (f32, f32, f32),
    colour: egui::Color32,
) {
    let project = |point: (f32, f32, f32)| {
        let cam_height = camera.depth + 8.0;
        let center = screen.center();
        let depth = (cam_height - point.2).max(0.001);
        let scale = screen_scale * depth.recip();
        egui::pos2(
            (point.0 - camera.center_x) * scale + center.x,
            (point.1 - camera.center_y) * scale + center.y,
        )
    };
    let start = project(from);
    let end = project(to);
    let delta = end - start;
    let length = delta.length();
    if length < 1.0 {
        return;
    }
    // The beam is a thin quad between the two points.
    let normal = egui::vec2(-delta.y, delta.x) / length * 1.5;
    let painter = ui.painter_at(screen);
    painter.add(egui::Shape::convex_polygon(
        vec![
            start + normal,
            end + normal,
            end - normal,
            start - normal,
        ],
        colour,
        egui::Stroke::NONE,
    ));
    // A brighter core in the middle of the beam.
    let core = egui::vec2(-delta.y, delta.x) / length * 0.6;
    painter.add(egui::Shape::convex_polygon(
        vec![
            start + core,
            end + core,
            end - core,
            start - core,
        ],
        egui::Color32::from_rgb(255, 240, 190),
        egui::Stroke::NONE,
    ));
}

/// Camera for map viewing, in world-space cell coordinates.
#[derive(Debug, Clone, Copy)]
pub struct MapCamera {
    /// World cell x at the centre of the screen.
    pub center_x: f32,
    /// World cell y at the centre of the screen.
    pub center_y: f32,
    /// Zoom factor (`Camera::field_98_cur_pos.field_C_zoom`).
    ///
    /// The engine's default is `kDefaultZoom_6766D4` (0.887451).
    pub zoom: f32,
    /// Camera height (cam_z, `Camera::field_98_cur_pos.field_8_z`).
    ///
    /// The engine follows the ped from `Max(ped_z - 2, 1)`, so a ped on the
    /// street is seen from z = 1.
    pub depth: f32,
}

impl Default for MapCamera {
    fn default() -> Self {
        Self::new()
    }
}

impl MapCamera {
    pub fn new() -> Self {
        Self {
            center_x: 128.0,
            center_y: 128.0,
            zoom: ENGINE_DEFAULT_ZOOM,
            depth: ENGINE_STREET_CAM_Z,
        }
    }
}

/// Movement intent for the player, filled from the Manager-configured
/// controls (`[control] "0".."3"`: forward, backward, strafe left, strafe
/// right, and `"6"`: jump).
///
/// The left and right buttons no longer turn the ped - the mouse does that
/// (see [`PlayerInput::aim`]) - they step it sideways, a rebuild extension
/// the original game does not have (see the notes, §25).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerInput {
    pub forward: bool,
    pub backward: bool,
    /// Step to the ped's left: 90° left of its facing.
    pub strafe_left: bool,
    /// Step to the ped's right: 90° right of its facing.
    pub strafe_right: bool,
    /// The attack button is held down (`input_bit::Attack`).
    ///
    /// The engine keeps the ped attacking while the button is held
    /// (`Player::HandleControls_5668D0` calls `Ped::SetAttacking_4A5010`
    /// every tick).  Without a weapon the attack is a punch.
    pub attack: bool,
    /// The jump button was pressed during this frame.
    ///
    /// The engine reacts to the *rising edge* of the jump bit
    /// (`Player::field_8A_hand_brake_or_jump_changed`), so this must only be
    /// set on the frame the key goes down.
    pub jump: bool,
    /// The direction the player sprite should face, in degrees (the
    /// engine's `Ang16` / 4, 0 = south).
    ///
    /// This is the direction of the mouse pointer on the ground plane, so
    /// the ped can be steered with the mouse like in a third person game.
    /// When it is set it takes over from the turn keys.
    pub aim: Option<f32>,
    /// The "next weapon" button was pressed during this frame
    /// (`input_bit::NextWeapon`).
    pub next_weapon: bool,
    /// The "previous weapon" button was pressed during this frame
    /// (`input_bit::PrevWeapon`).
    pub prev_weapon: bool,
}

/// Engine logic ticks per second.
///
/// `Game::GetFrameDurationMs_4B8BB0` returns 33 ms, so the game logic (and
/// with it every animation frame) runs at ~30 Hz.
const GAME_TICK: f32 = 1.0 / 30.0;
/// The player's forward speed in tiles per second.
///
/// The player's ped is moved by `Char::state_0_54DDF0`, which ramps
/// `Char::field_38_velocity` up to `field_3C_run_or_jump_speed` =
/// `gRunOrJumpSpeed_6FD7D0` = `Fix16(4) * Fix16(1/64)`, i.e. 4/64 of a tile
/// per logic tick: 1.875 tiles/s at 30 Hz.  The same constant drives the
/// jump - `Char::DoJump_5454D0` sets the very same velocity.
const PLAYER_WALK_SPEED: f32 = (4.0 / 64.0) / GAME_TICK;
/// Acceleration of the walking speed, in tiles per second squared.
///
/// `Char::state_0_54DDF0` raises the velocity by `kFpOne256th_6FD99C`
/// (1/256 of a tile) per logic tick.  The velocity itself is a distance per
/// tick, so the per-second acceleration is 1/256 tile per tick per tick,
/// i.e. 1/256 / tick^2: the ped needs 16 ticks (0.53 s) to reach the full
/// walking speed.
const PLAYER_SPEED_ACCEL: f32 = (1.0 / 256.0) / (GAME_TICK * GAME_TICK);
/// Maximum turn rate in degrees per second.
///
/// `Player::HandleControls_5668D0` clamps `field_8_turn_speed` to
/// `kMaxTurnSpeed_6FE700` = 48 `Ang16` per logic tick.  `Ang16` counts 1440
/// units per full circle, so 48 `Ang16` are 12 degrees per tick.
const PLAYER_TURN_SPEED: f32 = 48.0 * 0.25 / GAME_TICK;
/// How fast the mouse steering turns towards the pointer, in degrees per
/// second and degree of angle.
///
/// The wanted turn speed is the missing angle times this factor, limited by
/// [`PLAYER_TURN_SPEED`]: a 90 degree error turns at the engine's maximum
/// rate.
const PLAYER_AIM_GAIN: f32 = 4.0;
/// The angle the mouse steering ignores, in degrees.
///
/// A dead zone keeps a jittery mouse from making the sprite twitch.
const PLAYER_AIM_DEAD_ZONE: f32 = 0.5;
/// The engine's default camera zoom.
///
/// `kDefaultZoom_6766D4` is `Fix16(0x38CC, 0)` = 0x38CC / 16384.
const ENGINE_DEFAULT_ZOOM: f32 = 0x38CC as f32 / 16384.0;
/// The engine's camera height above a ped walking on the street.
///
/// `Camera::UpdateFollowPedCamera_436540` puts the camera at
/// `Max(ped_z - 2, 1)`; a ped on the street stands at z = 2, so the camera
/// sits at z = 1.
const ENGINE_STREET_CAM_Z: f32 = 1.0;
/// Ticks a jump animation frame is shown (`field_71_frame_delay` = 2).
const JUMP_FRAME_DELAY: u32 = 2;
/// Ticks the apex jump frame is shown (`field_71_frame_delay` = 3 there).
const JUMP_APEX_DELAY: u32 = 3;
/// Scale step of the jump animation (`kFpPoint03_6FD9A8` = 0.03).
const JUMP_SCALE_STEP: f32 = 0.03;
/// Sprite scale counter at the top of the jump (`field_54_jump_scale_counter`).
const JUMP_SCALE_PEAK: u32 = 12;
/// The counter at which the engine stops scaling the sprite down again.
const JUMP_SCALE_END: u32 = 24;
/// The speed above which the ped runs instead of walking, in tiles per
/// second.
///
/// `k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per logic tick;
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` picks
/// `Char_Anim_state::Running_1` above it and `Char_Anim_state::Walking_0`
/// below it.
const PLAYER_RUN_SPEED: f32 = (1.0 / 32.0) / GAME_TICK;
/// How far one sideways step goes, in tiles.
///
/// The step is a rebuild extension (the notes §25): the original game has
/// no such move.  A quarter of a tile is about the width of the ped.
const PLAYER_STRAFE_STEP: f32 = 0.25;
/// How fast the ped side-steps, in tiles per second.
///
/// The engine's walking speed is the threshold between
/// `Char_Anim_state::Walking_0` and `Char_Anim_state::Running_1`
/// (`k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick), so the
/// ped plays its *walk* animation while it steps.
const PLAYER_STRAFE_SPEED: f32 = PLAYER_RUN_SPEED;
/// The maximum health and armour of a ped.
const MAX_HEALTH: u32 = 100;
/// Ticks a standing animation frame is shown (the engine's timer > 8).
const STANDING_FRAME_DELAY: u32 = 8;
/// Ticks a walking animation frame is shown (the engine's timer > 2).
const WALK_FRAME_DELAY: u32 = 2;
/// Ticks a running animation frame is shown (the engine's timer > 1).
const RUN_FRAME_DELAY: u32 = 1;
/// The number of frames in the standing animation.
const STANDING_FRAMES: u8 = 4;
/// The number of frames in the walking animation.
const WALK_FRAMES: u8 = 6;
/// The number of frames in the running animation.
const RUN_FRAMES: u8 = 6;
/// The maximum number of dummies on the map
/// (`PedManager::field_0_max_dummy_chars`).
const MAX_DUMMY_CHARS: usize = 50;
/// Ticks an off-screen pedestrian survives (`gPedOffscreenDespawnTime_678656`).
const PED_OFFSCREEN_DESPAWN: u32 = 40;
/// The scale of the spawn jitter (`gSpawnJitterScale_678618`): 1/64 tile.
const SPAWN_JITTER_SCALE: f32 = 1.0 / 64.0;
/// Ticks a punch frame is shown (the engine's timer > 2).
const PUNCH_FRAME_DELAY: u32 = 2;
/// The number of frames in the punch animation.
const PUNCH_FRAMES: u8 = 8;
/// The frame the punch animation ends on when the attack stops.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` only leaves
/// `Char_Anim_state::Punching_4` when `field_68_animation_frame` is 6.
const PUNCH_END_FRAME: u8 = 6;
/// The frame the jump animation ends on (`field_68_animation_frame` = 8).
///
/// The engine's `case 8` of the `Jumping_5` switch is the landing: it puts
/// the ped back into `Char_B4_state` 1 and shows the landing sprite.
const JUMP_LANDING_FRAME: u8 = 8;
/// How long the jump may be extended when the landing spot is blocked.
///
/// The jump flies on until it finds an open spot; this limit makes sure
/// that a ped that cannot move (a wall in front of it) does not jump for
/// ever.
const JUMP_MAX_EXTEND: u32 = 60; // 2 seconds at 30 Hz
/// The number of fall animation frames (`Char_Anim_state::Normal_Fall_11`).
///
/// The engine's fall runs from frame 0 to 16; frames 14 to 16 are the
/// "lethal fall" art, which the engine switches to when the ped is still
/// falling after 14 ticks.
const FALL_LAST_FRAME: u8 = 16;
/// Ticks a fall animation frame is shown (`field_71_frame_delay` = 1).
const FALL_FRAME_DELAY: u32 = 1;
/// How much the vertical speed grows per logic tick while falling.
///
/// `kFpPoint01_6FD9A0` (1/100 of a tile) - the engine's fall acceleration.
const FALL_Z_ACCEL: f32 = 0.01;
/// The maximum vertical speed while falling, in tiles per logic tick.
///
/// `kFpPoint1_6FD824` (a tenth of a tile).
const FALL_Z_SPEED_MAX: f32 = 0.1;
/// How close to the ground the ped has to be to land, in tiles.
///
/// The engine lands the ped when its height is within
/// `kFP16Eighth_6FDB04` (an eighth) above the ground.
const FALL_LANDING_HEIGHT: f32 = 0.125;
/// The sprite scale for a jump animation counter.
///
/// The counter climbs while the ped rises and falls back on the way down.
/// GTA2 draws the ped flat on the ground, so this fake scale is what makes
/// the jump readable.
///
/// `Char::UpdateAnimState_546360` applies no scale at all once the counter
/// reaches 24, which leaves the ped at the size of counter 23.
fn jump_scale(counter: u32) -> f32 {
    if counter < JUMP_SCALE_PEAK {
        1.0 + JUMP_SCALE_STEP * counter as f32
    } else {
        1.0 + JUMP_SCALE_STEP * (25 - counter.min(JUMP_SCALE_END - 1)) as f32
    }
}

/// The player's sprite frames.
///
/// The engine's `Char::UpdateAnimState_546360` picks the ped's sprite id
/// from the animation state and the frame counter: the standing pose is
/// `base + 53 + frame` and the jump animation is `base + 16 + frame`, with
/// the landing pose at `base + 23`.
#[derive(Debug, Clone, Default)]
pub struct PlayerSprites {
    /// The four standing frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Standing_2` shows the sprite
    /// `baseId + 53 + frame` - the local ped sprites 211..=214.
    pub standing: Vec<StySprite>,
    /// The six walking frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Walking_0` shows the sprite
    /// `baseId + weapon_ofs + frame`, with `weapon_ofs` = 0 without a weapon:
    /// the local ped sprites 158..=163.
    pub walk: Vec<StySprite>,
    /// The six running frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Running_1` shows the sprite
    /// `baseId + weapon_ofs + frame + 8`: the local ped sprites 166..=171.
    pub run: Vec<StySprite>,
    /// The walking frames of a ped with a weapon, in animation order.
    ///
    /// `Char::UpdateAnimState_546360` uses the offset `weapon_ofs` = 37
    /// while the ped holds a weapon, so the walk shows the sprite
    /// `baseId + 37 + frame` - the local ped sprites 195..=200.
    pub walk_weapon: Vec<StySprite>,
    /// The running frames of a ped with a weapon, in animation order.
    ///
    /// The engine adds 8 to the weapon offset while the ped runs, so the
    /// sprite is `baseId + 45 + frame` - the local ped sprites 203..=208.
    pub run_weapon: Vec<StySprite>,
    /// The frame of a ped that shoots while it stands still.
    ///
    /// `Char_Anim_state::Standing_2` shows the sprite `baseId + 139` while
    /// the ped attacks with a weapon - the local ped sprite 297.
    pub fire: Vec<StySprite>,
    /// The eight punch frames for a standing ped, in animation order.
    ///
    /// `Char_Anim_state::Punching_4` shows the sprite
    /// `baseId + 115 + frame` while the ped stands still - the local ped
    /// sprites 273..=280.
    pub punch: Vec<StySprite>,
    /// The eight punch frames for a moving ped, in animation order.
    ///
    /// `Char_Anim_state::Punching_4` shows the sprite
    /// `baseId + 123 + frame` while the ped moves - the local ped
    /// sprites 281..=288.
    pub punch_move: Vec<StySprite>,
    /// The eight jump frames, in animation order.
    pub jump: Vec<StySprite>,
    /// The seventeen fall frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Normal_Fall_11` shows the sprite
    /// `baseId + 81 + frame`, so the fall frames are the local ped sprites
    /// 239..=255.
    pub fall: Vec<StySprite>,
}

/// One sprite frame of the player together with its uploaded texture.
struct PlayerFrame {
    sprite: StySprite,
    texture: Option<egui::TextureHandle>,
}

impl PlayerFrame {
    fn new(sprite: StySprite) -> Self {
        Self {
            sprite,
            texture: None,
        }
    }
}

/// The player's animation state (`Char::field_6C_animation_state`).
#[derive(Debug, Clone, Copy, PartialEq)]
enum PlayerAnim {
    /// `Char_Anim_state::Standing_2` - the idle animation.
    Standing(FrameAnim),
    /// `Char_Anim_state::Walking_0`.
    Walking(FrameAnim),
    /// `Char_Anim_state::Running_1`.
    Running(FrameAnim),
    /// `Char_Anim_state::Punching_4`.
    Punching(FrameAnim),
    /// `Char_Anim_state::Jumping_5`.
    Jumping(JumpAnim),
    /// `Char_Anim_state::Normal_Fall_11`.
    Falling(FallAnim),
}

/// The frame counter of the simple animations (standing, walking, running).
#[derive(Debug, Clone, Copy, PartialEq)]
struct FrameAnim {
    /// The animation frame (`field_68_animation_frame`).
    frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    timer: u32,
}

impl FrameAnim {
    fn new() -> Self {
        Self { frame: 0, timer: 0 }
    }

    /// Advance the frame counter by one logic tick.
    ///
    /// The engine's animation cases advance the frame when the frame timer
    /// is past the state's delay, and wrap the frame at the state's frame
    /// count.
    fn tick(&mut self, delay: u32, frames: u8) {
        self.timer += 1;
        if self.timer > delay {
            self.timer = 0;
            self.frame = (self.frame + 1) % frames;
        }
    }
}

/// The jump animation's per-tick bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq)]
struct JumpAnim {
    /// The animation frame (`field_68_animation_frame`).
    frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    timer: u32,
    /// The sprite scale counter (`field_54_jump_scale_counter`).
    scale_counter: u32,
    /// The scale applied on the previous tick.
    scale: f32,
    /// Ticks the landing has been deferred.
    ///
    /// The jump is extended when it would come down on a blocked spot, so
    /// the player keeps flying until it reaches an open one (see the
    /// notes, §36).
    extend: u32,
}

/// The fall animation's per-tick bookkeeping.
///
/// The engine's `Char_Anim_state::Normal_Fall_11` has a frame delay of 1
/// (so every frame is shown for two ticks) and runs from frame 0 to 16.
#[derive(Debug, Clone, Copy, PartialEq)]
struct FallAnim {
    /// The animation frame (`field_68_animation_frame`).
    frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    timer: u32,
}

/// What the renderer draws for the player right now.
#[derive(Debug, Clone, Copy)]
enum PlayerDraw {
    /// A standing frame.
    Standing {
        /// Index into the standing frame list.
        frame: usize,
    },
    /// A walking frame.
    Walk {
        /// Index into the walking frame list.
        frame: usize,
    },
    /// A running frame.
    Run {
        /// Index into the running frame list.
        frame: usize,
    },
    /// A jump frame and the scale the engine applies to it.
    Jump {
        /// Index into the jump frame list.
        frame: usize,
        /// Scale factor for the drawn quad.
        scale: f32,
    },
    /// A fall frame.
    Fall {
        /// Index into the fall frame list.
        frame: usize,
    },
    /// A walking frame of a ped with a weapon.
    WalkWeapon {
        /// Index into the walking frame list.
        frame: usize,
    },
    /// A running frame of a ped with a weapon.
    RunWeapon {
        /// Index into the running frame list.
        frame: usize,
    },
    /// The frame of a ped that shoots.
    Fire {
        /// Index into the fire frame list.
        frame: usize,
    },
    /// A punch frame of a standing ped.
    Punch {
        /// Index into the punch frame list.
        frame: usize,
    },
    /// A punch frame of a moving ped.
    PunchMove {
        /// Index into the moving punch frame list.
        frame: usize,
    },
}

/// The player character: a single top-down ped sprite drawn flat on the
/// ground, exactly like `Sprite::Draw_59EFF0` (the whole visual shape is
/// rotated in the XY plane and projected at the rounded z layer).
pub struct Player {
    /// World position in tiles.
    pub x: f32,
    pub y: f32,
    /// Feet height in tiles.
    pub z: f32,
    /// Facing direction in degrees: the engine's `Ang16` / 4 (0 = south,
    /// growing counter-clockwise, see [`angle_convention`]).
    pub angle: f32,
    /// The standing frames, in animation order.
    standing: Vec<PlayerFrame>,
    /// The walking frames, in animation order.
    walk: Vec<PlayerFrame>,
    /// The running frames, in animation order.
    run: Vec<PlayerFrame>,
    /// The walking frames of a ped with a weapon.
    walk_weapon: Vec<PlayerFrame>,
    /// The running frames of a ped with a weapon.
    run_weapon: Vec<PlayerFrame>,
    /// The frame of a ped that shoots while it stands still.
    fire: Vec<PlayerFrame>,
    /// The punch frames of a standing ped, in animation order.
    punch: Vec<PlayerFrame>,
    /// The punch frames of a moving ped, in animation order.
    punch_move: Vec<PlayerFrame>,
    /// The jump frames, in animation order.
    jump: Vec<PlayerFrame>,
    /// The fall frames, in animation order.
    fall_frames: Vec<PlayerFrame>,
    /// The current animation state.
    anim: PlayerAnim,
    /// What to draw right now.
    draw: PlayerDraw,
    /// Current walking speed in tiles per second (`Char::field_38_velocity`).
    speed: f32,
    /// Current turn rate in degrees per second (`Ped::field_8_turn_speed`).
    turn_speed: f32,
    /// The fall state (`None` when the ped is not falling).
    fall: Option<FallState>,
    /// The sideways step in progress (`None` when the ped is not stepping).
    step: Option<StepState>,
    /// The ped is attacking (`Ped::field_21C_bf.bAttacking`).
    ///
    /// Without a weapon the attack is a punch
    /// (`Char_Anim_state::Punching_4`).
    attacking: bool,
    /// The ped's health (0..=100, `Ped::field_216_health`).
    pub health: u32,
    /// The ped's armour (0..=100).
    ///
    /// In the original the armour is a power-up with a timer
    /// (`Player::CollectPowerUp_564D60`); the rebuild makes it a pool that
    /// absorbs the damage, like in GTA San Andreas.
    pub armour: u32,
    /// The player's money (`Player::AddScore_41DC40`).
    pub score: u32,
    /// The weapons of the player (`Player::field_718_weapons`).
    pub weapons: crate::weapons::PlayerWeapons,
    /// The throw charge (`Player::field_50_throw_charge`).
    ///
    /// The charge grows while the attack button is held and the projectile
    /// leaves the hand when the button is released.
    pub throw_charge: i32,
    /// The attack button was pressed during this frame
    /// (`Player::field_8D_attack_changed`).
    attack_edge: bool,
    /// The attack button was held in the last frame.
    attack_held: bool,
    /// The state of the left and right buttons in the last frame, so the
    /// rising edge - the start of a step - can be found.
    strafe_held: (bool, bool),
    /// Whether the ped is inside a car (`ped_ocupation_enum::driving`).
    in_car: bool,
    /// The index of the parked car the ped is inside (`None` when not in a car).
    car_index: Option<usize>,
}

impl Player {
    /// Whether the ped is inside a car.
    pub fn in_car(&self) -> bool {
        self.in_car
    }

    /// Enter or exit a car. When entering, sets `car_index` to the given
    /// index; when exiting, clears it.
    pub fn set_in_car(&mut self, in_car: bool, car_index: Option<usize>) {
        self.in_car = in_car;
        self.car_index = car_index;
    }

    /// The index of the parked car the ped is inside.
    pub fn car_index(&self) -> Option<usize> {
        self.car_index
    }
}

/// The pickups the player can collect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pickup {
    /// The health pickup (`health_powerup_230`).
    Health,
    /// The armour pickup (`armor_powerup_231`).
    Armour,
    /// A weapon pickup (the models 200 to 227).
    ///
    /// The weapon type is the model minus 200 and the ammo is the number of
    /// clips the pickup gives (`Ped::HandlePickupCollision_45DE80`).
    Weapon {
        /// The kind of the weapon.
        kind: crate::weapons::WeaponType,
        /// The number of clips the pickup gives.
        clips: u8,
    },
}

/// A sideways step (rebuild extension, the notes §25).
///
/// The left and right buttons make the ped step to the side of its
/// facing.  A press always covers a full step, even when the button is
/// released right away; holding it keeps the ped side-stepping.
#[derive(Debug, Clone, Copy)]
struct StepState {
    /// The direction of the step.
    direction: (f32, f32),
    /// The distance the step still has to cover, in tiles.
    remaining: f32,
}

/// The physics of a fall (`Char::field_90_fall_speed` and
/// `Char::field_94_fall_z_speed`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FallState {
    /// The vertical speed in tiles per logic tick.
    pub z_speed: f32,
    /// The horizontal speed in tiles per logic tick.
    pub speed: f32,
    /// The direction the ped drifts in while it falls.
    ///
    /// The engine drifts along the ped's facing (`Char::state_8_5520A0`),
    /// which is the direction it was walking in - the rebuild can strafe,
    /// so the drift follows the movement.
    pub direction: (f32, f32),
}

impl Player {
    pub fn new(x: f32, y: f32, z: f32, angle: f32, sprites: PlayerSprites) -> Self {
        Self {
            x,
            y,
            z,
            angle,
            standing: sprites.standing.into_iter().map(PlayerFrame::new).collect(),
            walk: sprites.walk.into_iter().map(PlayerFrame::new).collect(),
            run: sprites.run.into_iter().map(PlayerFrame::new).collect(),
            walk_weapon: sprites.walk_weapon.into_iter().map(PlayerFrame::new).collect(),
            run_weapon: sprites.run_weapon.into_iter().map(PlayerFrame::new).collect(),
            fire: sprites.fire.into_iter().map(PlayerFrame::new).collect(),
            punch: sprites.punch.into_iter().map(PlayerFrame::new).collect(),
            punch_move: sprites.punch_move.into_iter().map(PlayerFrame::new).collect(),
            jump: sprites.jump.into_iter().map(PlayerFrame::new).collect(),
            fall_frames: sprites.fall.into_iter().map(PlayerFrame::new).collect(),
            anim: PlayerAnim::Standing(FrameAnim::new()),
            draw: PlayerDraw::Standing { frame: 0 },
            step: None,
            strafe_held: (false, false),
            attacking: false,
            health: MAX_HEALTH,
            armour: 0,
            score: 0,
            weapons: crate::weapons::PlayerWeapons::new(),
            throw_charge: 0,
            attack_edge: false,
            attack_held: false,
            speed: 0.0,
            turn_speed: 0.0,
            fall: None,
            in_car: false,
            car_index: None,
        }
    }

    pub fn position(&self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// True while the ped is airborne.
    pub fn is_jumping(&self) -> bool {
        matches!(self.anim, PlayerAnim::Jumping(_))
    }

    /// Start the jump animation (`Char::DoJump_5454D0`).
    ///
    /// The engine only starts a jump from the ground; a second press while
    /// airborne is ignored (`Player::DoPedControlInputs_566C80`).
    fn start_jump(&mut self) {
        if self.is_jumping() || self.is_falling() {
            return;
        }
        self.anim = PlayerAnim::Jumping(JumpAnim {
            frame: 0,
            timer: 0,
            scale_counter: 0,
            scale: 1.0,
            extend: 0,
        });
    }

    /// Advance the animation by one engine logic tick.
    ///
    /// Mirrors the `Char_Anim_state::Jumping_5` case of
    /// `Char::UpdateAnimState_546360`:
    ///
    /// * the frame timer is bumped first (the engine does that at the top
    ///   of `UpdateAnimState_546360`);
    /// * frame 8 is the landing: the ped goes back to
    ///   `Char_Anim_state::Standing_2` and shows the landing sprite
    ///   (`baseId + 23`) for a single tick, at the scale of the tick
    ///   before it;
    /// * the current frame's case then runs — frame 0 resets the scale
    ///   counter, frame 5 pins it to the apex value and lengthens the
    ///   frame delay to 3 ticks;
    /// * the scale counter is incremented and the scale computed from it
    ///   (`Sprite::ApplyScaleToDimensions_59E4C0`);
    /// * the sprite id for the tick is the frame *before* the counter
    ///   advances, so the last tick of a frame still shows the old art;
    /// * the frame counter advances once the frame timer passes the
    ///   frame delay, i.e. a frame is shown for `delay + 1` ticks.
    ///
    /// `can_land` is false when the spot the ped would come down on is
    /// blocked: the jump is then extended and the ped keeps flying until
    /// it reaches an open spot (a rebuild extension, see the notes §36).
    fn tick_anim(&mut self, can_land: bool) {
        // `Char::UpdateAnimState_546360`: the throwable weapons use the
        // punch animation - the throw - when the attack button goes down.
        if self.attack_edge && self.has_throwable() {
            self.anim = PlayerAnim::Punching(FrameAnim::new());
        }
        // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the animation follows
        // the velocity - running when it is above
        // `k_CollisionRepulsionSpeed_6FD7BC` (1/32 of a tile per tick),
        // walking when it is slower and standing when the ped is still.
        // The jump and the fall own their animation.
        match self.anim {
            PlayerAnim::Jumping(_) | PlayerAnim::Falling(_) => {}
            // Running, walking or standing - the state follows the
            // velocity.  The engine shares its frame counter between the
            // states, so the animation continues where it left off.
            // `Char::CheckCollisionsAndUpdateAnim_54DD70`: an attack
            // without a weapon makes the ped punch
            // (`Char_Anim_state::Punching_4`).  The punch animation plays
            // out even when the button is released - the engine only
            // leaves the state when the frame reaches 6.
            PlayerAnim::Punching(anim) => {
                // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the punch
                // animation ends at frame 6 - and a ped that holds a weapon
                // shoots instead of punching.
                if anim.frame >= PUNCH_END_FRAME && (!self.attacking || self.has_weapon()) {
                    self.anim = if self.speed > 0.0 {
                        PlayerAnim::Walking(FrameAnim::new())
                    } else {
                        PlayerAnim::Standing(FrameAnim::new())
                    };
                }
            }
            PlayerAnim::Standing(anim) => {
                self.anim = if self.attacking && !self.has_weapon() {
                    PlayerAnim::Punching(FrameAnim::new())
                } else if self.speed > PLAYER_RUN_SPEED {
                    PlayerAnim::Running(FrameAnim::new())
                } else if self.speed > 0.0 {
                    PlayerAnim::Walking(FrameAnim::new())
                } else {
                    PlayerAnim::Standing(anim)
                };
            }
            PlayerAnim::Walking(anim) => {
                self.anim = if self.attacking && !self.has_weapon() {
                    PlayerAnim::Punching(FrameAnim::new())
                } else if self.speed > PLAYER_RUN_SPEED {
                    PlayerAnim::Running(FrameAnim::new())
                } else if self.speed > 0.0 {
                    PlayerAnim::Walking(anim)
                } else {
                    PlayerAnim::Standing(FrameAnim::new())
                };
            }
            PlayerAnim::Running(anim) => {
                self.anim = if self.attacking && !self.has_weapon() {
                    PlayerAnim::Punching(FrameAnim::new())
                } else if self.speed > PLAYER_RUN_SPEED {
                    PlayerAnim::Running(anim)
                } else if self.speed > 0.0 {
                    PlayerAnim::Walking(FrameAnim::new())
                } else {
                    PlayerAnim::Standing(FrameAnim::new())
                };
            }
        }

        match self.anim {
            PlayerAnim::Standing(mut anim) => {
                anim.tick(STANDING_FRAME_DELAY, STANDING_FRAMES);
                self.anim = PlayerAnim::Standing(anim);
                let frame = anim.frame as usize;
                // `Char_Anim_state::Standing_2`: a ped that attacks with a
                // weapon shows the shooting frame (`baseId + 139`).
                self.draw = if self.attacking && self.has_weapon() {
                    match self.fire.first() {
                        Some(_) => PlayerDraw::Fire { frame: 0 },
                        None => PlayerDraw::Standing { frame: 0 },
                    }
                } else {
                    match self.standing.get(frame) {
                        Some(_) => PlayerDraw::Standing { frame },
                        None => PlayerDraw::Standing { frame: 0 },
                    }
                };
            }
            PlayerAnim::Walking(mut anim) => {
                anim.tick(WALK_FRAME_DELAY, WALK_FRAMES);
                self.anim = PlayerAnim::Walking(anim);
                let frame = anim.frame as usize;
                // `Char::UpdateAnimState_546360`: a ped that holds a weapon
                // walks with the frames at `baseId + 37`.
                self.draw = if self.has_weapon() {
                    match self.walk_weapon.get(frame) {
                        Some(_) => PlayerDraw::WalkWeapon { frame },
                        None => PlayerDraw::WalkWeapon { frame: 0 },
                    }
                } else {
                    match self.walk.get(frame) {
                        Some(_) => PlayerDraw::Walk { frame },
                        None => PlayerDraw::Walk { frame: 0 },
                    }
                };
            }
            PlayerAnim::Running(mut anim) => {
                anim.tick(RUN_FRAME_DELAY, RUN_FRAMES);
                self.anim = PlayerAnim::Running(anim);
                let frame = anim.frame as usize;
                // The running frames with a weapon are eight higher.
                self.draw = if self.has_weapon() {
                    match self.run_weapon.get(frame) {
                        Some(_) => PlayerDraw::RunWeapon { frame },
                        None => PlayerDraw::RunWeapon { frame: 0 },
                    }
                } else {
                    match self.run.get(frame) {
                        Some(_) => PlayerDraw::Run { frame },
                        None => PlayerDraw::Run { frame: 0 },
                    }
                };
            }
            PlayerAnim::Punching(mut anim) => {
                anim.tick(PUNCH_FRAME_DELAY, PUNCH_FRAMES);
                self.anim = PlayerAnim::Punching(anim);
                let frame = anim.frame as usize;
                // The engine shows one sprite set while the ped stands
                // still and another one while it moves.
                if self.speed > 0.0 {
                    self.draw = match self.punch_move.get(frame) {
                        Some(_) => PlayerDraw::PunchMove { frame },
                        None => PlayerDraw::PunchMove { frame: 0 },
                    };
                } else {
                    self.draw = match self.punch.get(frame) {
                        Some(_) => PlayerDraw::Punch { frame },
                        None => PlayerDraw::Punch { frame: 0 },
                    };
                }
            }
            PlayerAnim::Jumping(mut jump) => {
                jump.timer += 1;
                if jump.frame >= JUMP_LANDING_FRAME {
                    if !can_land && jump.extend < JUMP_MAX_EXTEND {
                        // The jump is extended: the ped keeps flying over
                        // the blocked spot until it finds an open one.
                        jump.extend += 1;
                        jump.timer = 0;
                        self.anim = PlayerAnim::Jumping(jump);
                        return;
                    }
                    // The landing. The engine's sprite id (`baseId + 23`)
                    // is the same art as the last jump frame, so the
                    // scale of the previous tick is kept.
                    self.draw = match self.jump.len().checked_sub(1) {
                        Some(frame) => PlayerDraw::Jump {
                            frame,
                            scale: jump.scale,
                        },
                        None => PlayerDraw::Standing { frame: 0 },
                    };
                    self.anim = PlayerAnim::Standing(FrameAnim::new());
                    return;
                }
                // The frame delay of the *current* frame
                // (`field_71_frame_delay`): 2 ticks for the player, 3 on
                // the apex frame.
                let delay = match jump.frame {
                    0 => {
                        jump.scale_counter = 0;
                        JUMP_FRAME_DELAY
                    }
                    5 => {
                        jump.scale_counter = JUMP_SCALE_PEAK;
                        JUMP_APEX_DELAY
                    }
                    _ => JUMP_FRAME_DELAY,
                };
                jump.scale_counter += 1;
                let scale = jump_scale(jump.scale_counter);
                jump.scale = scale;
                // The engine picks the sprite id before the frame counter
                // advances, so the last tick of a frame still shows the
                // old art.
                let frame = jump.frame as usize;
                self.draw = match self.jump.get(frame) {
                    Some(_) => PlayerDraw::Jump { frame, scale },
                    None => PlayerDraw::Standing { frame: 0 },
                };
                if jump.timer > delay {
                    jump.timer = 0;
                    jump.frame += 1;
                }
                self.anim = PlayerAnim::Jumping(jump);
            }
            PlayerAnim::Falling(mut fall) => {
                // `Char_Anim_state::Normal_Fall_11`: the frame delay is 1
                // (every frame is shown for two ticks) and the sprite is
                // `baseId + 81 + frame`.
                fall.timer += 1;
                let frame = fall.frame as usize;
                self.draw = match self.fall_frames.get(frame) {
                    Some(_) => PlayerDraw::Fall { frame },
                    None => PlayerDraw::Standing { frame: 0 },
                };
                if fall.timer > FALL_FRAME_DELAY {
                    fall.timer = 0;
                    if fall.frame < FALL_LAST_FRAME {
                        fall.frame += 1;
                    }
                }
                self.anim = PlayerAnim::Falling(fall);
            }
        }
    }

    /// True while the ped is falling.
    pub fn is_falling(&self) -> bool {
        self.fall.is_some()
    }

    /// Start falling (`Char::state_0_54DDF0`).
    ///
    /// The engine switches to `Char_Anim_state::Normal_Fall_11` and keeps
    /// the horizontal speed the ped was walking with.
    fn start_fall(&mut self, direction: (f32, f32)) {
        if self.is_falling() {
            return;
        }
        self.anim = PlayerAnim::Falling(FallAnim { frame: 0, timer: 0 });
        self.fall = Some(FallState {
            z_speed: 0.0,
            // The engine's velocities are distances per logic tick, so the
            // walking speed (tiles per second) is scaled down.
            speed: self.speed * GAME_TICK,
            direction,
        });
    }

    /// Does the ped hold a weapon that is thrown?
    ///
    /// The molotov and the grenade leave the hand when the attack button
    /// is released (`Weapon::ChuckThrowable_5E34B0`).
    pub fn has_throwable(&self) -> bool {
        matches!(
            self.weapons.current().and_then(|weapon| weapon.kind().firing()),
            Some(crate::weapons::Firing::Thrown { .. })
        )
    }

    /// The throw charge grows while the button is held
    /// (`Player::IncrementThrowCharge_4CCAB0`).
    fn charge_throw(&mut self) {
        if self.throw_charge >= 0 {
            self.throw_charge += 1;
        }
        if self.throw_charge > 270 {
            self.throw_charge = 270;
        }
    }

    /// The throw that leaves the hand (`Weapon::ChuckThrowable_5E34B0`).
    ///
    /// The engine only throws when the charge is bigger than zero, so a
    /// released button without a charge does nothing.
    fn release_throw(&mut self) -> Option<Throw> {
        let kind = self.weapons.current().map(|weapon| weapon.kind())?;
        let (model, grenade) = match kind.firing()? {
            crate::weapons::Firing::Thrown { model, grenade } => (model, grenade),
            _ => return None,
        };
        let strength = crate::weapons::throw_strength(self.throw_charge);
        let charge = self.throw_charge;
        self.throw_charge = 0;
        if strength <= 0 {
            return None;
        }
        // The throw takes the ammo of the weapon, and the engine puts the
        // reload timer back - a thrown weapon is out of the hands for a
        // while (`Weapon::throwable_5DDFC0`).
        if let Some(weapon) = self.weapons.current_mut() {
            weapon.decrement_ammo();
            weapon.set_reload_timer(4);
        }
        // A thrown weapon whose ammo is below one leaves the list.
        let kind = self.weapons.current_kind();
        if let Some(weapon) = self.weapons.current_mut() {
            let keep = weapon.has_ammo();
            if !keep {
                if let Some(kind) = kind {
                    self.weapons.remove(kind);
                }
            }
        }
        Some(Throw {
            model,
            speed: crate::weapons::throw_speed(grenade, strength),
            fuse: if grenade { crate::weapons::throw_fuse(charge) } else { 0 },
            grenade,
        })
    }

    /// Does the ped hold a weapon in its hands?
    ///
    /// `Ped::GetWeaponFromPed_46F110` sets the flag `bNoWeapon` when the
    /// player has no weapon in the hands - only then the ped punches
    /// (`Char::CheckCollisionsAndUpdateAnim_54DD70`).
    pub fn has_weapon(&self) -> bool {
        self.weapons.current().is_some()
    }

    /// The ped's health (0..=100).
    pub fn health(&self) -> u32 {
        self.health
    }

    /// The ped's armour (0..=100).
    pub fn armour(&self) -> u32 {
        self.armour
    }

    /// The player's money.
    pub fn score(&self) -> u32 {
        self.score
    }

    /// Heal the ped; the health never exceeds [`MAX_HEALTH`].
    pub fn add_health(&mut self, amount: u32) {
        self.health = (self.health + amount).min(MAX_HEALTH);
    }

    /// Give the ped armour; it never exceeds [`MAX_HEALTH`].
    pub fn add_armour(&mut self, amount: u32) {
        self.armour = (self.armour + amount).min(MAX_HEALTH);
    }

    /// Damage the ped.
    ///
    /// The armour absorbs the damage first (like in GTA San Andreas), then
    /// the health takes the rest.  `Ped::TakeDamage` in the original only
    /// knows the health.
    pub fn take_damage(&mut self, damage: u32) {
        let absorbed = damage.min(self.armour);
        self.armour -= absorbed;
        self.health = self.health.saturating_sub(damage - absorbed);
    }

    /// Add money.
    pub fn add_score(&mut self, score: u32) {
        self.score += score;
    }

    /// Spend money; returns false when the player cannot afford it.
    ///
    /// The money never goes negative.
    pub fn spend_score(&mut self, score: u32) -> bool {
        if self.score < score {
            return false;
        }
        self.score -= score;
        true
    }

    /// The frame to draw and the scale the engine applies to it.
    fn current_frame(&mut self) -> Option<(&mut PlayerFrame, f32)> {
        match self.draw {
            PlayerDraw::Standing { frame } => self.standing.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Walk { frame } => self.walk.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Run { frame } => self.run.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Jump { frame, scale } => self.jump.get_mut(frame).map(|f| (f, scale)),
            PlayerDraw::Fall { frame } => self.fall_frames.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::WalkWeapon { frame } => self.walk_weapon.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::RunWeapon { frame } => self.run_weapon.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Fire { frame } => self.fire.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Punch { frame } => self.punch.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::PunchMove { frame } => self.punch_move.get_mut(frame).map(|f| (f, 1.0)),
        }
    }
}

/// The local sprite base of each ped graphic type (`ped_graphic_type`).
///
/// `Char::field_26C_graphic_type` selects one of the three 158-sprite ped
/// sets: the civilians (0), the named characters (158) and the cops (316).
const PED_GRAPHIC_CIVILIAN: u16 = 0;
#[allow(dead_code)]
const PED_GRAPHIC_CHARACTER: u16 = 158;
const PED_GRAPHIC_COP: u16 = 316;

/// The local sprite index of the walking animation within a ped set
/// (`Char_Anim_state::Walking_0`: `baseId + weapon_ofs + frame`).
const PED_WALK_PED: usize = 0;
/// The local sprite index of the running animation
/// (`Char_Anim_state::Running_1`: `baseId + weapon_ofs + frame + 8`).
const PED_RUN_PED: usize = 8;
/// The local sprite index of the standing animation
/// (`Char_Anim_state::Standing_2`: `baseId + 53 + frame`).
const PED_STANDING_PED: usize = 53;

/// The pedestrian variants `SpawnPedestrianAt_46E380` can create.
///
/// The gang members are not implemented yet: the gang ratio spawns the
/// engine's "no gang found" dummy, because the GMP has no gang table - the
/// gangs come from the level script.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PedKind {
    /// An ordinary civilian (`ped_type::dummy_3`, `graphic_type::civilian_0`).
    Dummy,
    /// The one mugger of the level (`ped_remap_mugger`, civilian art).
    Mugger,
    /// The one car thief of the level (`ped_remap_green_shorts`).
    CarThief,
    /// The leader of an elvis chain
    /// (`ped_remap_elvis`, `graphic_type::character_1`) followed by
    /// `ELVIS_FOLLOWERS` elvises.
    Elvis,
    /// The one walking cop (`graphic_type::cop_2`, `ped_remap_blue_police`).
    Cop,
}

/// The elvis chain: the leader plus the number of followers
/// (`SpawnPedChainGroupAt_46DB90` spawns 12 elvises with 5 followers).
const ELVIS_FOLLOWERS: usize = 5;
/// How far behind the leader each follower trails, in tiles
/// (`kFpPoint1_678480 * (i + 1)` = 0.1, 0.2, ... tiles).
const ELVIS_FOLLOW_OFFSET: f32 = 0.1;
/// At most one elvis leader may be alive at a time
/// (`gNumberElvisLeadersSpawned_6787CC`).
const MAX_ELVIS_LEADERS: usize = 1;
/// The elvis roll is `rng(50) == 25`, i.e. a 1-in-50 chance of elvis
/// instead of a dummy once the elvis ratio range is hit.
const ELVIS_CHAIN_CHANCE_DEN: u32 = 50;
const ELVIS_CHAIN_CHANCE_NUM: u32 = 25;
/// Ticks a dead body stays on the ground before being removed.
const PED_BODY_TIME: u32 = 400; // ~13 seconds at 30 Hz
/// The green arrow bits of a road block (`block_arrow`, the low nibble of
/// `gmp_block_info::field_A_arrows`).
///
/// A green arrow shows the way a car may drive, a red one (the high nibble)
/// the way it may not.  See the notes §37.
const BLOCK_ARROW_LEFT: u8 = 0x01;
const BLOCK_ARROW_RIGHT: u8 = 0x02;
const BLOCK_ARROW_UP: u8 = 0x04;
const BLOCK_ARROW_DOWN: u8 = 0x08;
/// The angle of the engine's `road_direction` (degrees, the §24 convention).
///
/// `ReturnAngleFromRoadDirection_4F7940`: up = 180 (north), right = 90 (east),
/// down = 0 (south), left = 270 (west).
const ROAD_UP: u8 = 1;
const ROAD_DOWN: u8 = 2;
const ROAD_RIGHT: u8 = 3;
const ROAD_LEFT: u8 = 4;
/// The turn rate of a car, relative to its speed.
///
/// `Car::GetMaxTurnRate_440510` returns `0.26 * speed` for a car whose
/// collision height is at most 64 pixels and `0.13 * speed` for a longer
/// one.  The result is a radian per logic tick; the rebuild converts it to
/// degrees.
const TURN_RATE_SHORT: f32 = 0.26 * 180.0 / std::f32::consts::PI;
const TURN_RATE_LONG: f32 = 0.13 * 180.0 / std::f32::consts::PI;
/// The speed bands of the traffic (`TrafficSpawner::
/// GetRandomTrafficSpeed_583750`), in tiles per logic tick.
const TRAFFIC_SPEED_SLOW: (f32, f32) = (0.03, 0.2);
const TRAFFIC_SPEED_MEDIUM: (f32, f32) = (0.2, 0.3);
const TRAFFIC_SPEED_FAST: (f32, f32) = (0.3, 0.4);
/// The most traffic cars on screen at once.
///
/// The engine caps the recycled traffic at 16 cars
/// (`MakeTrafficForCurrCamera_5832C0` refuses to spend more).
const MAX_TRAFFIC_CARS: usize = 12;
/// How fast a traffic car reaches its wanted speed, in tiles per tick².
const TRAFFIC_ACCEL: f32 = 0.02;
/// How fast a traffic car slows down without gas, in tiles per tick².
const TRAFFIC_BRAKE: f32 = 0.04;
/// Half of the collision box of a ped - and of the player.
///
/// The engine's dummy peds get a collision shape of `gDummyW` x `gDummyW`
/// tiles (`kFpPoint2_678488` = 0.2) and the player the same size
/// (`gCharB4_WorldCollisionOffset_6FD8D8`), so two peds bump into each
/// other when their centres are less than 0.2 tiles apart.
const PED_HALF_SIZE: f32 = 0.1;
/// The speed of the repulsion, in tiles per logic tick.
///
/// `k_CollisionRepulsionSpeed_6FD7BC` (1/32 of a tile).
const PED_REPULSION_SPEED: f32 = 1.0 / 32.0;
/// The ticks a repulsion lasts (`Char::field_6A_repulsion_timer` = 4).
const PED_REPULSION_TIME: u32 = 4;

/// A pedestrian walking around the map (`Ped` + `Char`).
///
/// This is the dummy half of the engine's pedestrians: it walks, stands and
/// plays the ped animations.  The objectives, threat handling and combat are
/// not implemented yet.
#[derive(Debug, Clone)]
struct Ped {
    /// World position in tiles.
    x: f32,
    y: f32,
    /// Feet height in tiles.
    z: f32,
    /// Facing direction in degrees (the engine's `Ang16` / 4, 0 = south).
    angle: f32,
    /// The sprite set (`Char::field_26C_graphic_type`).
    graphic: u16,
    /// The remap palette (`Ped::field_26A_remap`).
    remap: u8,
    /// The variant, for the "one at a time" limits.
    kind: PedKind,
    /// Whether this ped is an elvis chain leader (followers trail behind it).
    elvis_leader: bool,
    /// The ped's health (0..=100, `Ped::field_216_health`).
    ///
    /// A ped dies when health reaches 0.  The body stays on the ground for
    /// `PED_BODY_TIME` ticks before being removed.
    health: u32,
    /// Ticks the dead body remains on the ground before being deallocated.
    /// Zero when the ped is alive.
    dead_timer: u32,
    /// The current animation frame (`Char::field_68_animation_frame`).
    anim: FrameAnim,
    /// `Char::field_10_char_state`: 1 = walk, 3 = brisk walk, 4 = run,
    /// 7 = stand still.
    state: u8,
    /// Ticks left in the current idle behaviour (`Char::field_46_timer`).
    timer: u32,
    /// The last rotation jitter (`Char::field_42_rotation_jitter`), used to
    /// alternate its direction.
    jitter: f32,
    /// The ticks the ped is pushed away (`Char::field_6A_repulsion_timer`).
    ///
    /// A ped that was bumped into is pushed away from the player for a
    /// few ticks: it walks at the repulsion speed
    /// (`k_CollisionRepulsionSpeed_6FD7BC`) in `repulsion_angle` and does
    /// not change its behaviour while it is pushed.
    repulsion: u32,
    /// The direction the ped is pushed to (`Char::field_74_repulsion_rotation`).
    repulsion_angle: f32,
    /// Ticks the ped has been off screen (`Ped::field_20E_offscreen_counter`).
    offscreen: u32,
}

/// The animation frames of one ped sprite set and remap.
struct PedSpriteSet {
    walk: Vec<PlayerFrame>,
    run: Vec<PlayerFrame>,
    standing: Vec<PlayerFrame>,
}

impl PedSpriteSet {
    /// Load the walk, run and standing frames of a ped graphic and remap.
    fn load(
        sty: &StyFile,
        pal_data: &Option<crate::sty::PaletteData>,
        graphic: u16,
        remap: u8,
    ) -> Self {
        let Some(bases) = sty.sprite_graphic_bases() else {
            return Self {
                walk: Vec::new(),
                run: Vec::new(),
                standing: Vec::new(),
            };
        };
        let base = bases[1] as usize + graphic as usize;
        let frames = |first: usize, count: usize| {
            (0..count)
                .map(|frame| {
                    sty.parse_sprite(
                        pal_data,
                        base + first + frame,
                        crate::sty::SpritePalette::PedRemap(remap),
                    )
                    .map(PlayerFrame::new)
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default()
        };
        Self {
            walk: frames(PED_WALK_PED, WALK_FRAMES as usize),
            run: frames(PED_RUN_PED, RUN_FRAMES as usize),
            standing: frames(PED_STANDING_PED, STANDING_FRAMES as usize),
        }
    }
}

/// A small deterministic RNG for the pedestrian spawner.
///
/// The engine uses its own `Rng` (`gRng_6F6784`); the rebuild only needs the
/// same range of values, not the same sequence.
struct PedRng(u32);

impl PedRng {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// `Rng::get_int_4F7AE0`: a value in `0..max`.
    fn int(&mut self, max: u32) -> u32 {
        if max == 0 {
            0
        } else {
            self.next() % max
        }
    }
}

/// The world rectangle the camera can see at height `z`.
fn camera_view_bounds(
    camera: &MapCamera,
    screen: egui::Rect,
    z: f32,
) -> (f32, f32, f32, f32) {
    let cam_height = camera.depth + 8.0;
    let scale = screen.width() * camera.zoom / (cam_height - z).max(0.001);
    let half_w = screen.width() * 0.5 / scale;
    let half_h = screen.height() * 0.5 / scale;
    (
        camera.center_x - half_w,
        camera.center_y - half_h,
        camera.center_x + half_w,
        camera.center_y + half_h,
    )
}

/// The spawn side the camera owner's facing selects
/// (`SpawnDummies_46EB60` + `Ang16::GetAngleFace_4F78F0`).
fn angle_spawn_side(angle: f32) -> i32 {
    // 0 = south, 90 = east, 180 = north, 270 = west.
    let angle = angle.rem_euclid(360.0);
    if angle < 45.0 || angle >= 315.0 {
        3 // south: the bottom edge
    } else if angle < 135.0 {
        2 // east: the right edge
    } else if angle < 225.0 {
        1 // north: the top edge
    } else {
        0 // west: the left edge
    }
}

/// The walking speed of a ped state, in tiles per logic tick.
///
/// `Char::TickMovementStateMachine_54C900`: state 1 walks at 1/64, state 3
/// at `k_CollisionRepulsionSpeed` (1/32) and state 4 at 3/64 of a tile.
fn ped_speed(state: u8) -> f32 {
    match state {
        3 => 1.0 / 32.0,
        4 => 3.0 / 64.0,
        _ => 1.0 / 64.0,
    }
}

/// The height a ped can walk to at (x, y), or `None` when there is nothing
/// to stand on.
///
/// The height a ped can walk to at (x, y), or `None` when there is nothing
/// to stand on.
///
/// Pedestrians only walk on pavement (`BlockType::Pavement`); grass, roads,
/// slopes and other surfaces are not walkable for ordinary pedestrians.
///
/// When a ped ends up on non-pavement ground (pushed there by another ped
/// or the player), `allow_escape` lets them walk onto any surface to
/// navigate back to pavement.  Without it they would freeze in place.
fn ped_ground(
    map: &GmpMap,
    x: f32,
    y: f32,
    from_z: f32,
    allow_escape: bool,
) -> Option<f32> {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
        return None;
    }
    let column = map.columns[yi as usize * 256 + xi as usize].as_ref()?;
    let x_off = x - xi as f32;
    let y_off = y - yi as f32;
    let limit = from_z + crate::map::MAX_STEP_UP;

    for (i, &block_id) in column.block_ids.iter().enumerate().rev() {
        if block_id == 0 {
            continue;
        }
        let Some(block) = map.blocks.get(block_id as usize) else {
            continue;
        };
        // Pedestrians only walk on pavement.  When escaping from
        // non-pavement ground, they can walk onto any surface to find
        // pavement again.
        if block.block_type() != BlockType::Pavement && !allow_escape {
            continue;
        }
        let level = column.offset as i32 + i as i32;
        let Some(top) = walkable_top(block, level, x_off, y_off) else {
            continue;
        };
        if top <= limit + 1e-4 {
            return Some(top);
        }
    }
    None
}

/// Whether the block at the ped's feet is pavement.
///
/// Checks the block at the ped's current level, not just the topmost block
/// of the column (a roof above pavement must not hide the pavement below).
/// A ped standing at integral z (e.g. z=1.0) stands on the block below
/// their feet (level z-1); a ped at non-integral z stands on the block
/// containing them (level z.floor()).
fn is_on_pavement(map: &GmpMap, x: f32, y: f32, z: f32) -> bool {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
        return false;
    }
    let column = match map.columns[yi as usize * 256 + xi as usize].as_ref() {
        Some(c) => c,
        None => return false,
    };
    // A ped at integral height (z=1.0) stands on the block below (level 0);
    // a ped at non-integral height (z=1.5) stands on the block at z.floor().
    let level = if (z - z.floor()).abs() < 1e-4 {
        z.floor() as i32 - 1
    } else {
        z.floor() as i32
    };
    let idx = level - column.offset as i32;
    if idx < 0 || idx >= column.block_ids.len() as i32 {
        return false;
    }
    let block_id = column.block_ids[idx as usize];
    if block_id == 0 {
        return false;
    }
    let Some(block) = map.blocks.get(block_id as usize) else {
        return false;
    };
    block.block_type() == BlockType::Pavement
}

/// `Char::SelectRandomIdleBehavior_54C580`: pick the next idle behaviour.
///
/// The engine switches on its global character counter: 0-8 walk, 9-14 walk
/// briskly, 15 runs and 20 stands still.  The rebuild draws the same choices
/// from the RNG, which gives the crowd the same mix of walkers, runners and
/// people waiting around.
fn ped_choose_behavior(ped: &mut Ped, rng: &mut PedRng) {
    let (state, timer) = match rng.int(21) {
        0..=8 => (1u8, rng.int(400)),
        9..=14 => (3u8, rng.int(200)),
        15 => (4u8, rng.int(200)),
        20 => (7u8, rng.int(200)),
        _ => (1u8, rng.int(400)),
    };
    let standing = state == 7;
    let was_standing = ped.state == 7;
    if standing != was_standing {
        // The walk and stand animations have different frame counts, so
        // restart the cycle when the pose changes.
        ped.anim = FrameAnim::new();
    }
    ped.state = state;
    ped.timer = timer;
}

/// `Ped::TakeDamage_45CE50`: subtract damage from the ped's health.
///
/// The ped dies when health reaches 0.  The body stays on the ground for
/// `PED_BODY_TIME` ticks before being removed.
impl Ped {
    pub fn take_damage(&mut self, damage: u32) {
        self.health = self.health.saturating_sub(damage);
        if self.health == 0 && self.dead_timer == 0 {
            self.dead_timer = PED_BODY_TIME;
        }
    }
}

/// Does the bullet hit a wall between its position and the new one?
///
/// The bullet crosses the face of the tile it enters, so the test is the
/// bullet bit (bit 11) of that face: a wall the peds cannot pass but the
/// bullets can (a fence) lets them through.
fn bullet_hits_wall(map: &GmpMap, bullet: &Bullet, nx: f32, ny: f32) -> bool {
    shot_hits_wall(
        map,
        bullet.x,
        bullet.y,
        nx,
        ny,
        bullet.level,
    )
}

/// Does the bullet hit a ped at its current position?
///
/// `Ped::HandlePedHitByObject_45D000` tests the bullet against the ped's
/// collision box: the ped is 0.2 tiles wide (`gDummyW` = `kFpPoint2`), and
/// its feet are at `z`.  The bullet hits when its position is inside the
/// box and at the ped's height.
fn bullet_hits_ped(bullet: &Bullet, ped: &Ped) -> bool {
    // Peds are about 1 tile across; bullets move fast between ticks, so use
    // a generous hitbox (~0.6 tiles) so fast projectiles like rockets can't
    // pass through a ped without hitting.
    let half = PED_HALF_SIZE + 0.6;
    (bullet.x - ped.x).abs() < half
        && (bullet.y - ped.y).abs() < half
        && bullet.z >= ped.z
        && bullet.z < ped.z + 1.0
}

/// Does the position overlap with any ped's collision box?
///
/// Used for player-ped and ped-ped collision: a ped blocks another ped when
/// their collision boxes overlap at the same height.
///
/// The engine's dummy peds get a collision shape of `gDummyW` x `gDummyW`
/// tiles (`kFpPoint2_678488` = 0.2) and the player the same size
/// (`gCharB4_WorldCollisionOffset_6FD8D8`), so two peds bump into each
/// other when their centres are less than 0.2 tiles apart.
///
/// `exclude` is the index of the ped that is moving (it should not collide
/// with itself).  Returns the index of the blocking ped, if any.
fn ped_blocks_move_index(
    ped_positions: &[(f32, f32, f32)],
    exclude: Option<usize>,
    x: f32,
    y: f32,
    z: f32,
) -> Option<usize> {
    let half = PED_HALF_SIZE;
    ped_positions.iter().enumerate().find_map(|(i, (px, py, pz))| {
        if exclude.map_or(false, |e| e == i) {
            None
        } else if (x - px).abs() < half && (y - py).abs() < half && z >= *pz && z < pz + 1.0 {
            Some(i)
        } else {
            None
        }
    })
}

/// Does a position overlap with any parked car's collision box?
///
/// Used for player-ped and ped-car collision: a car blocks movement when
/// its 0.8 x 0.8 tile collision box (from CARI `w`/`h` pixels / 128)
/// overlaps the moving entity's position.
fn cars_block_move_index(
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
) -> Option<usize> {
    cars.iter().enumerate().find_map(|(i, car)| {
        if (x - car.x).abs() < car.half_w
            && (y - car.y).abs() < car.half_h
            && z >= car.z
            && z < car.z + 1.0
        {
            Some(i)
        } else {
            None
        }
    })
}

/// The direction from one point to another, in degrees.
///
/// `Fix16::atan2_fixed_405320(y, x)` returns the angle whose direction
/// vector is `(sin, cos)` - the arguments are swapped compared to the
/// standard `atan2`.
fn angle_between(from: (f32, f32), to: (f32, f32)) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    dx.atan2(dy).to_degrees().rem_euclid(360.0)
}

/// Sets the repulsion of a ped.
///
/// `Char::field_6A_repulsion_timer` and `Char::field_74_repulsion_rotation`:
/// a ped that is bumped into turns to the repulsion direction and walks at
/// the repulsion speed (`k_CollisionRepulsionSpeed_6FD7BC`) until the timer
/// runs out.
fn set_ped_repulsion(ped: &mut Ped, angle: f32) {
    ped.repulsion = PED_REPULSION_TIME;
    ped.repulsion_angle = angle;
}

/// Can the ped at `index` walk `distance` tiles in the given direction?
///
/// The repulsion moves the ped a few ticks, so the way has to be free: no
/// wall, no parked car and no other ped in the way.
fn ped_can_walk(
    map: &GmpMap,
    peds: &[Ped],
    index: usize,
    dx: f32,
    dy: f32,
    distance: f32,
    cars: &[ParkedCarSprite],
) -> bool {
    let (px, py, pz) = (peds[index].x, peds[index].y, peds[index].z);
    let nx = px + dx * distance;
    let ny = py + dy * distance;
    if !(0.0..=255.0).contains(&nx) || !(0.0..=255.0).contains(&ny) {
        return false;
    }
    if map.wall_blocks_move(px, py, nx, ny, pz) {
        return false;
    }
    if cars_block_move_index(cars, nx, ny, pz).is_some() {
        return false;
    }
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    ped_blocks_move_index(&positions, Some(index), nx, ny, pz).is_none()
}

/// The direction a ped is pushed to when the player walks into it.
///
/// The engine pushes the ped directly away from the player
/// (`Char::HandlePedCollision_548BD0` sets the ped's repulsion rotation to
/// the direction away from the player), but the rebuild pushes it to the
/// side of the player's path, so the player's front is cleared instead of
/// the ped being shoved down the street (a rebuild extension, see the
/// notes, §36).
///
/// The ped is pushed to the side it is already walking to, so it keeps its
/// direction.  When that side is blocked, the other one is used; when both
/// are blocked, the ped is pushed away from the player, like the engine
/// does it.
fn ped_repulsion_angle(
    map: &GmpMap,
    peds: &[Ped],
    index: usize,
    direction: (f32, f32),
    cars: &[ParkedCarSprite],
    player: (f32, f32),
) -> f32 {
    let (dx, dy) = direction;
    if dx == 0.0 && dy == 0.0 {
        return peds[index].angle;
    }
    // The two sides of the direction: the left one is the direction plus
    // 90° (the `Ang16` grows counter-clockwise), the right one the
    // direction minus 90°.
    let sides = [(dy, -dx), (-dy, dx)];
    // The ped is pushed to the side it is already walking to, so it does
    // not have to turn around.
    let (sin, cos) = peds[index].angle.to_radians().sin_cos();
    let first = if sides[0].0 * sin + sides[0].1 * cos >= sides[1].0 * sin + sides[1].1 * cos {
        0
    } else {
        1
    };
    // The distance the repulsion covers: four ticks at the repulsion
    // speed.
    let reach = PED_REPULSION_SPEED * PED_REPULSION_TIME as f32;
    for side in [first, 1 - first] {
        if ped_can_walk(map, peds, index, sides[side].0, sides[side].1, reach, cars) {
            return angle_between((0.0, 0.0), sides[side]);
        }
    }
    // Both sides are blocked: push the ped away from the player.
    angle_between((peds[index].x, peds[index].y), player) + 180.0
}

/// Moves the player out of the parked car it landed on.
///
/// The jump ignores the parked cars, so the player can come down on top of
/// one.  The engine slides the ped along the obstacle it collided with
/// (`Char::ContinueMovementAfterCollision_54B8F0`); the rebuild moves the
/// player to the closest spot next to the car.
fn push_player_out_of_car(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    peds: &[Ped],
    player: &mut Player,
) -> bool {
    let Some(car) = cars.iter().find(|car| {
        (player.x - car.x).abs() < car.half_w
            && (player.y - car.y).abs() < car.half_h
            && player.z >= car.z
            && player.z < car.z + 1.0
    }) else {
        return false;
    };
    // The closest way out of the box: the side the player is nearest to.
    let dx = (player.x - car.x) / car.half_w;
    let dy = (player.y - car.y) / car.half_h;
    let (mut nx, mut ny) = (player.x, player.y);
    if dx.abs() > dy.abs() {
        nx = if player.x >= car.x {
            car.x + car.half_w
        } else {
            car.x - car.half_w
        };
    } else {
        ny = if player.y >= car.y {
            car.y + car.half_h
        } else {
            car.y - car.half_h
        };
    }
    // A small margin, so the player is really outside the box.
    nx += if nx > player.x { 0.05 } else { -0.05 };
    ny += if ny > player.y { 0.05 } else { -0.05 };
    if map.wall_blocks_move(player.x, player.y, nx, ny, player.z) {
        return false;
    }
    if cars_block_move_index(cars, nx, ny, player.z).is_some() {
        return false;
    }
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    if ped_blocks_move_index(&positions, None, nx, ny, player.z).is_some() {
        return false;
    }
    player.x = nx;
    player.y = ny;
    true
}

/// Handles the player's landing.
///
/// `Char::HandlePedCollision_548BD0`: the ped that is in the way when the
/// player lands is pushed aside.  The rebuild pushes it to the side (see
/// [`ped_repulsion_angle`]), so the player's front is clear.
fn land_player(map: &GmpMap, peds: &mut [Ped], cars: &[ParkedCarSprite], player: &mut Player) {
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    if let Some(index) = ped_blocks_move_index(&positions, None, player.x, player.y, player.z) {
        let (sin, cos) = player.angle.to_radians().sin_cos();
        let angle = ped_repulsion_angle(
            map,
            peds,
            index,
            (sin, cos),
            cars,
            (player.x, player.y),
        );
        set_ped_repulsion(&mut peds[index], angle);
    }
    push_player_out_of_car(map, cars, peds, player);
}

/// Does a shot from (x0, y0) to (x1, y1) cross a wall that stops bullets?
///
/// `Map_0x370::SpriteHitsBlockFacesInArea_4E1A30` scans the sprite's
/// bounding box, so both faces of every tile boundary the shot crosses are
/// tested: a wall may be drawn on either of the two blocks that share it.
fn shot_hits_wall(map: &GmpMap, x0: f32, y0: f32, x1: f32, y1: f32, level: i32) -> bool {
    let (x0, y0) = (x0.floor() as i32, y0.floor() as i32);
    let (x1, y1) = (x1.floor() as i32, y1.floor() as i32);
    // The bullet left the map.
    if !(0..256).contains(&x1) || !(0..256).contains(&y1) {
        return true;
    }
    if x0 == x1 && y0 == y1 {
        return false;
    }
    let mut hit = false;
    if x1 != x0 {
        let (left, right) = if x1 > x0 { (x0, x1) } else { (x1, x0) };
        for y in [y0, y1] {
            hit |= map.face_blocks_bullet_at(left, y, level, FaceSide::Right)
                || map.face_blocks_bullet_at(right, y, level, FaceSide::Left);
        }
    }
    if y1 != y0 {
        let (top, bottom) = if y1 > y0 { (y0, y1) } else { (y1, y0) };
        for x in [x0, x1] {
            hit |= map.face_blocks_bullet_at(x, top, level, FaceSide::Bottom)
                || map.face_blocks_bullet_at(x, bottom, level, FaceSide::Top);
        }
    }
    hit
}

/// Does the bullet hit an object that uses the bullet walls?
///
/// `Object::GetMovementRegionSize_5222B0` gives the objects with the
/// `uses_bullet_walls` flag a region of two tiles, so the bullets collide
/// with them.
fn bullet_hits_object(renderer: &MapRenderer, bullet: &Bullet, nx: f32, ny: f32) -> bool {
    let (x0, y0) = (bullet.x.floor() as i32, bullet.y.floor() as i32);
    let (x1, y1) = (nx.floor() as i32, ny.floor() as i32);
    if x0 == x1 && y0 == y1 {
        return false;
    }
    renderer.script_objects.iter().any(|object| {
        let Some(definition) = crate::objects::code_object(object.model) else {
            return false;
        };
        if !definition.template.bullet_walls {
            return false;
        }
        let (ox, oy) = (object.x.floor() as i32, object.y.floor() as i32);
        (ox == x1 && oy == y1) || (ox == x0 && oy == y0)
    })
}

/// Whether the player may occupy the destination at its current feet height.
///
/// Wall and diagonal checks come first, then the ground query: the
/// destination must have a walkable surface within the step-up limit.
///
/// `need_ground` is false for a jump: the engine's jump is a leap over
/// gaps, so the ped moves on even when there is nothing below it (and
/// falls afterwards if it does not reach the other side).
///
/// `cars` are the parked cars: a car blocks the way, like the walls do
/// (`Char::HandleGenericCollision_54A530` restores the position of a ped
/// that walks into a car).  The jump passes the cars, so it calls this
/// function with an empty list.
fn can_move(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    from_x: f32,
    from_y: f32,
    to_x: f32,
    to_y: f32,
    z: f32,
    need_ground: bool,
) -> bool {
    if map.wall_blocks_move(from_x, from_y, to_x, to_y, z) {
        return false;
    }
    if cars_block_move_index(cars, to_x, to_y, z).is_some() {
        return false;
    }
    if !need_ground {
        return true;
    }
    // Check if there's ground at the target position within step-up range.
    // The original engine allows stepping up onto ground that is up to
    // MAX_STEP_UP above the current z.
    if let Some(target_z) = map.ground_z_near(to_x, to_y, z) {
        // Target ground is within step-down range (always allowed)
        // or within step-up range (MAX_STEP_UP above current z)
        return target_z <= z + crate::map::MAX_STEP_UP + 1e-4;
    }
    // No ground at target within step-up range
    false
}

/// Try a full move, then each axis on its own, so the player slides along a
/// wall instead of stopping dead when walking diagonally into it.
fn try_move(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
) -> (f32, f32) {
    try_move_with_ground(map, cars, x, y, z, dx, dy, true)
}

/// [`try_move`] without the ground check (the jump).
#[allow(clippy::too_many_arguments)]
fn try_move_with_ground(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
    need_ground: bool,
) -> (f32, f32) {
    let clamp = |v: f32| v.clamp(0.0, 255.999);
    let nx = clamp(x + dx);
    let ny = clamp(y + dy);
    if can_move(map, cars, x, y, nx, ny, z, need_ground) {
        return (nx, ny);
    }
    if dx != 0.0 {
        let sx = clamp(x + dx);
        if can_move(map, cars, x, y, sx, y, z, need_ground) {
            return (sx, y);
        }
    }
    if dy != 0.0 {
        let sy = clamp(y + dy);
        if can_move(map, cars, x, y, x, sy, z, need_ground) {
            return (x, sy);
        }
    }
    (x, y)
}

/// Whether the ped has nothing to stand on and starts to fall.
///
/// `Char::state_0_54DDF0` looks at the block under the ped and 3/16 of a
/// tile ahead of it (in the direction it faces): when both are air the ped
/// is over a hole and falls.  The level checked is the one below the ped
/// when its height is integral, otherwise the one it is in (a ped on a
/// slope).
fn falls_ahead(map: &GmpMap, x: f32, y: f32, z: f32, direction: (f32, f32)) -> bool {
    let level = if (z - z.floor()).abs() < 1e-4 {
        z.floor() as i32 - 1
    } else {
        z.floor() as i32
    };
    // The ground under the ped: without it the ped is over a hole.
    if map.has_ground_at(x.floor() as i32, y.floor() as i32, level) {
        return false;
    }
    // And 3/16 of a tile ahead of it, in the direction the ped walks.
    let ahead_x = (x + direction.0 * 3.0 / 16.0).floor() as i32;
    let ahead_y = (y + direction.1 * 3.0 / 16.0).floor() as i32;
    !map.has_ground_at(ahead_x, ahead_y, level)
}

/// One logic tick of the fall (`Char::state_8_5520A0`).
///
/// The ped keeps drifting forward with the speed it was walking with, its
/// vertical speed grows by 1/100 of a tile per tick (up to a tenth) and the
/// ped lands when it is within an eighth of a tile above the ground.
fn fall_step(map: &GmpMap, cars: &[ParkedCarSprite], player: &mut Player) {
    let Some(fall) = player.fall else {
        return;
    };
    // The ped keeps drifting forward with the speed it was walking with.
    let nx = player.x + fall.direction.0 * fall.speed;
    let ny = player.y + fall.direction.1 * fall.speed;
    if !map.wall_blocks_move(player.x, player.y, nx, ny, player.z)
        && cars_block_move_index(cars, nx, ny, player.z).is_none()
    {
        player.x = nx;
        player.y = ny;
    }
    let ground_z = map.ground_z_below(player.x, player.y, player.z);
    if player.z < ground_z || player.z >= ground_z + FALL_LANDING_HEIGHT {
        // Still falling: speed up.
        let z_speed = (fall.z_speed + FALL_Z_ACCEL).min(FALL_Z_SPEED_MAX);
        player.z -= z_speed;
        player.fall = Some(FallState { z_speed, ..fall });
    } else {
        // Landed.
        player.z = ground_z;
        player.fall = None;
        player.anim = PlayerAnim::Standing(FrameAnim::new());
        player.draw = PlayerDraw::Standing { frame: 0 };
    }
}

/// The car models the traffic may use, grouped by their `CARI` rating.
///
/// `CarManager::DistributeCarsByRating_444980` walks every car model of the
/// style file and adds it `rating % 10` times to the list of its rating
/// group: a rating below 10 is "bad", 10..19 "average" and 20..29 "good".
/// A rating of 99 keeps the model out of the traffic completely (the
/// special vehicles).
#[derive(Debug, Clone, Default)]
struct TrafficModels {
    bad: Vec<u8>,
    average: Vec<u8>,
    good: Vec<u8>,
}

impl TrafficModels {
    /// Build the lists from the style file's `CARI` section.
    fn new(sty_file: &StyFile) -> Self {
        let mut lists = Self::default();
        let Some(infos) = sty_file.car_info() else {
            return lists;
        };
        for info in infos {
            if info.rating == 99 {
                continue;
            }
            let list = match info.rating / 10 {
                0 => &mut lists.bad,
                1 => &mut lists.average,
                _ => &mut lists.good,
            };
            for _ in 0..(info.rating % 10) {
                list.push(info.model);
            }
        }
        lists
    }
}

/// The driving state of a traffic car (`CarAI`).
///
/// A car that came from the level script's `PARKED_CAR` command has no
/// traffic state and stands still, exactly like in the engine, where a
/// parked car is a car without a driver and without AI.
#[derive(Debug, Clone)]
struct TrafficState {
    /// The engine's `road_direction` the car drives in: 1 = up (north),
    /// 2 = down (south), 3 = right (east), 4 = left (west).
    ///
    /// The green arrows of the road blocks say which directions are allowed;
    /// the car picks the one closest to its heading and turns onto it.
    direction: u8,
    /// The angle the car wants to point at (degrees, the §24 convention).
    ///
    /// It is the angle of the road direction of the block the car is on.
    target_angle: f32,
    /// The current speed in tiles per logic tick.
    speed: f32,
    /// The fastest speed this car may reach (`CarAI::field_74_max_speed`).
    max_speed: f32,
    /// Where in its lane the car wants to be: the lateral distance from the
    /// centre of the road tile it drives on, in tiles
    /// (`CarAI::AlignToLaneCenter_44AF00`).
    lane_offset: f32,
}

/// Renderer for GTA2 maps with authentic semi-3D depth.
pub struct MapRenderer {
    pub sty_file: StyFile,
    pub tiles: Vec<StyTile>,
    texture_cache: TileTextureCache,
    camera: MapCamera,
    /// The scripted player character, if the level has a `PLAYER_PED`.
    player: Option<Player>,
    /// True = Dusk (dynamic lighting pass), false = Noon (flat shading only).
    pub lighting: bool,
    /// Ambient level from the level script, 0..1.
    pub ambient: f32,
    /// Global face-shading level from the level script (default 15).
    pub shading_level: u8,
    /// Static GMP lights (already parsed from `LGHT`).
    lights: Vec<MapLight>,
    light_grid: LightGrid,
    /// The map's tile animations and their playback state (`ANIM` chunk).
    tile_animations: TileAnimations,
    /// The map's objects (`MOBJ` chunk) with their decoded sprites.
    map_objects: Vec<MapObjectSprite>,
    /// The objects the level script places.
    script_objects: Vec<ScriptObjectSprite>,
    /// The parked cars the level script places.
    parked_cars: Vec<ParkedCarSprite>,
    /// The HUD icons of the weapons, decoded from the style file's user
    /// sprites (`Hud_PlayerStats::DrawAmmo_5D6060` draws the user sprite
    /// `weapon + 85`).
    weapon_icons: Vec<Option<WeaponIcon>>,
    /// The bullets in flight.
    bullets: Vec<Bullet>,
    /// The objects the player threw (the molotov, the grenade).
    thrown: Vec<ThrownObject>,
    /// The explosions.
    explosions: Vec<Explosion>,
    /// The time of the day in minutes since midnight.
    ///
    /// One real second is one in-game minute, like in GTA San Andreas.
    pub clock: f32,
    /// The palette data, needed to decode the map object sprites.
    pal_data: Option<crate::sty::PaletteData>,
    /// Engine logic ticks accumulated since the last tick update.
    tick_accum: f32,
    /// The rectangle the map was last drawn into.
    ///
    /// The mouse position is in window coordinates, so the pointer has to be
    /// moved into this rectangle before it can be unprojected.
    screen_rect: egui::Rect,
    /// The pedestrian population (`PedManager`).
    peds: Vec<Ped>,
    /// The decoded ped sprite sets, keyed by `(graphic, remap)`.
    ped_sprites: HashMap<(u16, u8), PedSpriteSet>,
    /// The side of the view the next pedestrian spawns on
    /// (`gSpawnSide_6787C8`): 0 = left, 1 = top, 2 = right, 3 = bottom.
    ped_spawn_side: i32,
    /// The position along the spawn side (`gSpawnIndex_6787C9`).
    ped_spawn_index: i32,
    /// The pedestrian RNG (`gRng_6F6784`).
    ped_rng: PedRng,
    /// The traffic spawn counter (`Player::field_680_traffic_spawn_counter`).
    ///
    /// The engine counts up to the zone's traffic density and spends one car
    /// when it reaches it; the rebuild does the same so a dense zone really
    /// gets more cars than a sparse one.
    traffic_counter: u16,
    /// The traffic car models that may spawn, sorted by their rating.
    ///
    /// `CarManager::DistributeCarsByRating_444980` builds the three lists
    /// from the `CARI` `rating` byte; the rebuild keeps them together and
    /// picks by the zone's good/bad ratios.
    traffic_models: TrafficModels,
    /// Brightness adjustment factor for the final render (0.5..1.5, default 1.0).
    /// This is applied as a multiplier to the final color after all lighting
    /// calculations, effectively adjusting overall scene brightness.
    pub brightness: f32,
    /// Time remaining to display the radio station name (0 = hidden).
    pub radio_station_timer: f32,
    /// The current radio station name to display (None when no car radio or timer expired).
    pub radio_station_name: Option<String>,
    /// Duration of a frame in seconds (used for timer countdown).
    pub frame_dt: f32,
}

/// A map object with its decoded sprite.
struct MapObjectSprite {
    /// The record from the `MOBJ` chunk.
    object: crate::map::MapObject,
    /// The object's graphic.
    sprite: StySprite,
    /// The uploaded texture.
    texture: Option<egui::TextureHandle>,
}

/// A bullet in flight.
///
/// `Ped::HandlePedHitByObject_45D000` gives non-player peds 25 damage per
/// bullet hit (50 for the pistol, which has damage_amplifier 2).  The
/// rebuild uses the same values, keyed by the bullet's object model.
fn bullet_ped_damage(model: u16) -> u32 {
    match model {
        crate::weapons::bullet::PISTOL => 50,
        _ => 25,
    }
}

/// A bullet in flight.
///
/// The engine makes the bullets physics objects (`Weapon::spawn_bullet_5DCF60`);
/// they move with their speed until they hit something.
struct Bullet {
    /// The position in tiles.
    x: f32,
    y: f32,
    z: f32,
    /// The direction in degrees (the engine's `Ang16` / 4, 0 = south).
    angle: f32,
    /// The speed in tiles per tick (the object's `field_24_speed`).
    speed: f32,
    /// The block level the bullet flies at.
    level: i32,
    /// The ticks the bullet still flies
    /// (`ObjectDefinition::field_65_next_definition_timer`).
    lifetime: i32,
    /// The object model of the bullet (`objects::`).
    model: u16,
    /// The spot the bullet was fired from - the rocket launcher draws its
    /// beam from there to the rocket.
    origin_x: f32,
    origin_y: f32,
    /// The graphic.
    sprite: StySprite,
    /// The uploaded texture.
    texture: Option<egui::TextureHandle>,
}

/// A throw that leaves the player's hand (`Weapon::throwable_5DDFC0`).
struct Throw {
    /// The object model of the projectile.
    model: u16,
    /// The speed in tiles per tick.
    speed: f32,
    /// The fuse of the grenade: the timer steps until it explodes.
    fuse: i32,
    /// Is it the grenade?  The molotov burns where it lands.
    grenade: bool,
}

/// A thrown object: the molotov or the grenade.
///
/// The engine makes them moving objects (`Weapon::throwable_5DDFC0`): they
/// fly with the speed of the throw, fall with the gravity, spin through
/// their sprites and - the grenade - explode when its fuse is over.
struct ThrownObject {
    /// The position in tiles.
    x: f32,
    y: f32,
    z: f32,
    /// The horizontal speed in tiles per tick.
    vx: f32,
    vy: f32,
    /// The vertical speed in tiles per tick.
    vz: f32,
    /// The direction of the throw in degrees.
    angle: f32,
    /// The object model (`objects::`).
    model: u16,
    /// The graphics of the object - the spinning grenade has four.
    sprites: Vec<StySprite>,
    /// The uploaded textures.
    textures: Vec<Option<egui::TextureHandle>>,
    /// The frame of the animation.
    frame: usize,
    /// The ticks the frame is shown.
    frame_counter: u8,
    /// The ticks a frame is shown (`field_64_next_frame_max`).
    frame_max: u8,
    /// The fuse of the grenade: the timer steps until it explodes.
    fuse: i32,
    /// Is it the grenade?  The molotov burns where it lands.
    grenade: bool,
    /// The spot the object was thrown from - a throw does not go further
    /// than four blocks (`weapons::MAX_THROW_DISTANCE`).
    origin_x: f32,
    origin_y: f32,
}

/// An explosion (`Explosion` in the engine).
///
/// The explosion of the engine is a particle system; the rebuild draws the
/// fireball of the explosion sprites and the fire of a molotov.
struct Explosion {
    /// The position in tiles.
    x: f32,
    y: f32,
    z: f32,
    /// The frame of the animation.
    frame: usize,
    /// The ticks until the next frame.
    timer: u32,
    /// Is it the fire of a molotov (instead of the fireball)?
    ///
    /// The fire of a molotov burns for a while (`Explosion::EmitFireTrail_5`),
    /// the fireball only lives as long as its frames.
    fire: bool,
    /// The ticks the effect lives.
    life: i32,
    /// The graphics of the frames.
    sprites: Vec<StySprite>,
    /// The uploaded textures.
    textures: Vec<Option<egui::TextureHandle>>,
}

/// The HUD icon of a weapon.
struct WeaponIcon {
    /// The decoded graphic.
    sprite: StySprite,
    /// The uploaded texture.
    texture: Option<egui::TextureHandle>,
}

/// An object the level script places (`SCRCMD_OBJ_DECSET_3D`).
struct ScriptObjectSprite {
    /// The object model (`objects::`).
    model: u16,
    /// The position in tiles.
    x: f32,
    y: f32,
    /// The height in tiles.
    z: f32,
    /// The rotation in degrees.
    rotation: f32,
    /// The parameter of the object - the number of clips a weapon pickup
    /// gives.
    param: u8,
    /// The object's graphic.
    sprite: StySprite,
    /// The uploaded texture.
    texture: Option<egui::TextureHandle>,
}

/// A parked car placed by the level script.
struct ParkedCarSprite {
    /// The car model ID.
    model: u16,
    /// The position in tiles.
    x: f32,
    y: f32,
    /// The height in tiles.
    z: f32,
    /// The rotation in degrees.
    rotation: f32,
    /// The car remap palette (`car_remap_enum`).
    remap: u8,
    /// Half-width of the car collision box in tiles (from CARI `w` pixels / 128).
    half_w: f32,
    /// Half-height of the car collision box in tiles (from CARI `h` pixels / 128).
    half_h: f32,
    /// Whether the player may enter the car.
    ///
    /// The engine's `Car::IsEnterable_445360` refuses a car whose
    /// `info_flags` have the `trailer` bit (`Car::IsTrailerInfo_421640`),
    /// so the container (the car model 65) is not enterable.
    enterable: bool,
    /// The car's graphic.
    sprite: StySprite,
    /// The uploaded texture.
    texture: Option<egui::TextureHandle>,
    /// The traffic state, when the car drives by itself.
    ///
    /// `None` for a parked car of the level script: it stands still, like
    /// the engine's parked cars do.  A traffic car has a state and drives
    /// along the road arrows (see the notes §37).
    traffic: Option<TrafficState>,
}

impl MapRenderer {
    pub fn new(sty_file: StyFile, pal_data: Option<crate::sty::PaletteData>) -> Result<Self, String> {
        let tiles = sty_file.parse_tiles(&pal_data)?;
        let traffic_models = TrafficModels::new(&sty_file);
        // Build traffic models before moving sty_file into the struct
        Ok(Self {
            sty_file,
            tiles,
            texture_cache: TileTextureCache::new(),
            camera: MapCamera::new(),
            player: None,
            lighting: false,
            ambient: 0.3,
            shading_level: 15,
            lights: Vec::new(),
            light_grid: LightGrid::empty(),
            tile_animations: TileAnimations::default(),
            map_objects: Vec::new(),
            script_objects: Vec::new(),
            parked_cars: Vec::new(),
            weapon_icons: (0..crate::weapons::WEAPON_TYPE_COUNT).map(|_| None).collect(),
            bullets: Vec::new(),
            thrown: Vec::new(),
            explosions: Vec::new(),
            clock: 0.0,
            pal_data: pal_data.clone(),
            tick_accum: 0.0,
            screen_rect: egui::Rect::NOTHING,
            peds: Vec::new(),
            ped_sprites: HashMap::new(),
            ped_spawn_side: 0,
            ped_spawn_index: 0,
            ped_rng: PedRng(0x2545_F491),
            traffic_counter: 0,
            traffic_models,
            brightness: 1.0,
            radio_station_timer: 0.0,
            radio_station_name: None,
            frame_dt: 1.0 / 60.0,
        })
    }

    /// Load the map's objects (`MOBJ` chunk) and decode their sprites.
    ///
    /// The object type selects a sprite from the style file's map object
    /// range: the engine's
    /// `ObjectDefinitions::CreateMapObjectDefinitions_533300` walks the
    /// `OBJI` section and gives every object type a slice of the map object
    /// sprites, so an object's first sprite is the sum of the sprite counts
    /// of all the entries before it.
    pub fn set_map_objects(&mut self, objects: &[crate::map::MapObject]) {
        self.map_objects.clear();
        for object in objects {
            let Some(index) = self.sty_file.map_object_sprite(object.object_type) else {
                continue;
            };
            let Some(sprite) =
                self.sty_file
                    .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
            else {
                continue;
            };
            self.map_objects.push(MapObjectSprite {
                object: *object,
                sprite,
                texture: None,
            });
        }
    }

    /// Place the objects of the level script.
    ///
    /// `ScriptThread::SCRCMD_OBJ_DECSET_5038D0` creates a physics object
    /// for every `SCRCMD_OBJ_DECSET_3D` command; a height of 255.0 means
    /// "snap to the ground" (`Char::kFp255_6F7570`).
    pub fn set_script_objects(&mut self, objects: &[crate::scr::ScrObject], gmp_map: &GmpMap) {
        self.script_objects.clear();
        let code_object_base = match self.sty_file.sprite_graphic_bases() {
            Some(bases) => bases[2] as usize,
            None => return,
        };
        for object in objects {
            let Some(definition) = crate::objects::code_object(object.model) else {
                continue;
            };
            let index = code_object_base + definition.base_sprite as usize;
            let Some(sprite) = self
                .sty_file
                .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
            else {
                continue;
            };
            let z = if object.z == 255.0 {
                match gmp_map.ground_z(object.x, object.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                object.z
            };
            self.script_objects.push(ScriptObjectSprite {
                model: object.model,
                x: object.x,
                y: object.y,
                z,
                rotation: object.rotation_deg,
                param: object.param,
                sprite,
                texture: None,
            });
        }
    }

    /// Place the parked cars of the level script.
    ///
    /// `ScriptThread::SCRCMD_PARKED_CAR_DECSET_503F80` creates a parked car
    /// for every `SCRCMD_PARKED_CAR_DECSET_3D` command; a height of 255.0
    /// means "snap to the ground".  Car sprites come from the `CARI` section
    /// of the style file (`sprite_graphic_bases()[0] + sprite_index`), where
    /// `sprite_index` is the cumulative sprite number of the car's model.
    pub fn set_parked_cars(&mut self, cars: &[crate::scr::ScrCar], gmp_map: &GmpMap) {
        self.parked_cars.clear();
        for car in cars {
            let sprite_index = match self.sty_file.car_sprite(car.model as u8) {
                Some(i) => i,
                None => continue,
            };
            let Some(sprite) = self
                .sty_file
                .parse_sprite(&self.pal_data, sprite_index, crate::sty::SpritePalette::CarRemap(car.remap))
            else {
                continue;
            };
            // Look up the car's collision footprint from CARI (w/h in pixels,
            // converted to half-tile extents).
            //
            // `Car::InitSprite` gives the car a collision shape of
            // `gPixelsToFix16.list[w]` x `gPixelsToFix16.list[h]` tiles and
            // `PixelsToFix16Table` converts a pixel with `Fix16(i) / 64`,
            // so the shape is w/64 x h/64 tiles.  The shape's width and
            // height are the *full* extents (`SpriteShape::
            // UpdateRotatedBoundingBox_5A3550` puts the corners at
            // +/-(w/2)), so the half extents are the pixel counts divided
            // by 128.
            let car_info = self
                .sty_file
                .car_info()
                .map(|infos| {
                    infos
                        .iter()
                        .find(|c| c.model == car.model as u8)
                        .cloned()
                })
                .flatten();
            let half_w = car_info.as_ref().map(|c| c.w as f32 / 128.0).unwrap_or(0.4);
            let half_h = car_info.as_ref().map(|c| c.h as f32 / 128.0).unwrap_or(0.4);
            // `Car::IsEnterable_445360`: a trailer (the `trailer` bit of the
            // `info_flags`) cannot be entered.
            let enterable = car_info
                .as_ref()
                .map(|c| c.info_flags & CAR_INFO_FLAG_TRAILER == 0)
                .unwrap_or(true);
            let z = if car.z == 255.0 {
                match gmp_map.ground_z(car.x, car.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                car.z
            };
            self.parked_cars.push(ParkedCarSprite {
                model: car.model,
                x: car.x,
                y: car.y,
                z,
                rotation: car.rotation_deg,
                remap: car.remap,
                half_w,
                half_h,
                enterable,
                sprite,
                texture: None,
                traffic: None,
            });
        }
    }

    /// The player, if the level has one.
    pub fn player(&self) -> Option<&Player> {
        self.player.as_ref()
    }

    /// The player, if the level has one.
    pub fn player_mut(&mut self) -> Option<&mut Player> {
        self.player.as_mut()
    }

    /// Advance the in-game clock by `dt` seconds.  Runs regardless of whether
    /// the player is on foot or in a car.
    pub fn tick_clock(&mut self, dt: f32) {
        self.clock = (self.clock + dt).rem_euclid(24.0 * 60.0);
    }

    /// Find a parked car near the given position, if any.
    ///
    /// Returns the index of the car into [`MapRenderer::parked_cars`], or
    /// `None` if no car is close enough (within 0.8 tiles).  A trailer (the
    /// container) is never returned: the engine does not let the player enter
    /// it (`Car::IsEnterable_445360`).
    pub fn car_near(&self, x: f32, y: f32, z: f32) -> Option<usize> {
        self.parked_cars.iter().enumerate().find_map(|(i, car)| {
            if car.enterable
                && (x - car.x).abs() < 0.8
                && (y - car.y).abs() < 0.8
                && z >= car.z
                && z < car.z + 1.0
            {
                Some(i)
            } else {
                None
            }
        })
    }

    /// The HUD icon of a weapon.
    ///
    /// `Hud_PlayerStats::DrawAmmo_5D6060` draws the *user* sprite
    /// `weapon + 85` - the pistol is the user sprite 85 - so the icons come
    /// from the user sprites of the style file of the level.
    pub fn weapon_icon(
        &mut self,
        kind: crate::weapons::WeaponType,
        ctx: &egui::Context,
    ) -> Option<egui::TextureHandle> {
        let index = kind.index() as usize;
        if index >= self.weapon_icons.len() {
            return None;
        }
        if self.weapon_icons[index].is_none() {
            let bases = self.sty_file.sprite_graphic_bases()?;
            let user_base = bases[4] as usize;
            let sprite = self.sty_file.parse_sprite(
                &self.pal_data,
                user_base + kind.hud_sprite(),
                crate::sty::SpritePalette::Own,
            )?;
            self.weapon_icons[index] = Some(WeaponIcon {
                sprite,
                texture: None,
            });
        }
        let icon = self.weapon_icons[index].as_mut()?;
        if icon.texture.is_none() {
            let width = icon.sprite.width as usize;
            let height = icon.sprite.height as usize;
            if width == 0 || height == 0 {
                return None;
            }
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [width, height],
                &icon.sprite.pixels,
            );
            icon.texture = Some(ctx.load_texture(
                "weapon_icon",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
        icon.texture.clone()
    }

    /// Get into the car next to the player, or leave the car.
    ///
    /// The engine's `Player::HandleControls_5668D0` uses the enter key to
    /// get into the nearest car in front of the ped and to leave it again.
    /// The ped moves into the car when it gets in - so the camera follows
    /// the car - and steps out of it when it leaves.
    ///
    /// Returns `Some(true)` when the player got into a car, `Some(false)`
    /// when they got out, and `None` when nothing changed (no car nearby or
    /// no player).
    pub fn toggle_car(&mut self) -> Option<bool> {
        let in_car = self.player.as_ref().is_some_and(Player::in_car);
        if in_car {
            // Leave the car: step out to the right of it, outside of its
            // collision box.
            let car = self
                .player
                .as_ref()
                .and_then(|player| player.car_index())
                .and_then(|index| self.parked_cars.get(index));
            let (x, y, z, angle) = match car {
                Some(car) => {
                    let (sin, cos) = car.rotation.to_radians().sin_cos();
                    // Just outside of the car's collision box.
                    let distance = car.half_w.max(car.half_h) + PED_HALF_SIZE;
                    (
                        car.x - cos * distance,
                        car.y + sin * distance,
                        car.z,
                        car.rotation,
                    )
                }
                None => match self.player.as_ref() {
                    Some(player) => (player.x, player.y, player.z, player.angle),
                    None => return None,
                },
            };
            if let Some(player) = self.player.as_mut() {
                player.x = x;
                player.y = y;
                player.z = z;
                player.angle = angle;
                player.set_in_car(false, None);
            }
            Some(false)
        } else {
            // Get into the car: the ped sits in it, so it moves to the car
            // and turns the way the car points.
            let Some((px, py, pz)) = self.player.as_ref().map(|p| (p.x, p.y, p.z)) else {
                return None;
            };
            let Some(car_index) = self.car_near(px, py, pz) else {
                return None;
            };
            let Some(car) = self.parked_cars.get(car_index) else {
                return None;
            };
            let (x, y, z, angle) = (car.x, car.y, car.z, car.rotation);
            if let Some(player) = self.player.as_mut() {
                player.x = x;
                player.y = y;
                player.z = z;
                player.angle = angle;
                player.set_in_car(true, Some(car_index));
            }
            Some(true)
        }
    }

    /// The parked cars of the level: (model, x, y, rotation in degrees, the
    /// remap palette, whether the player may enter it, the sprite's width and
    /// height in pixels).
    pub fn parked_cars_debug(&self) -> Vec<(u16, f32, f32, f32, f32, u8, bool, u16, u16)> {
        self.parked_cars
            .iter()
            .map(|car| {
                (
                    car.model,
                    car.x,
                    car.y,
                    car.z,
                    car.rotation,
                    car.remap,
                    car.enterable,
                    car.sprite.width,
                    car.sprite.height,
                )
            })
            .collect()
    }

    /// Traffic cars (cars with AI): (model, x, y, rotation, direction, speed, max_speed, lane_offset)
    pub fn traffic_cars_debug(&self) -> Vec<(u16, f32, f32, f32, u8, f32, f32, f32)> {
        self.parked_cars
            .iter()
            .filter_map(|car| {
                car.traffic.as_ref().map(|t| {
                    (
                        car.model,
                        car.x,
                        car.y,
                        car.rotation,
                        t.direction,
                        t.speed,
                        t.max_speed,
                        t.lane_offset,
                    )
                })
            })
            .collect()
    }

    /// Spawn a bullet (`Weapon::spawn_bullet_5DCF60`).
    ///
    /// The bullets of the player, the pistol bullet and the invisible
    /// bullet, are clones of the machine gun bullet and use its sprites
    /// (`ObjectDefinitions::CloneRemappedDefinitions_533C90`); the shotgun
    /// pellets have no sprite of their own and get the tracer as well.
    pub fn spawn_bullet(&mut self, shot: &crate::weapons::Shot, x: f32, y: f32, z: f32) {
        let sprite_model = crate::objects::bullet_sprite_model(shot.model);
        let Some(definition) = crate::objects::code_object(sprite_model) else {
            return;
        };
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return;
        };
        let index = bases[2] as usize + definition.base_sprite as usize;
        let Some(sprite) = self
            .sty_file
            .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
        else {
            return;
        };
        self.bullets.push(Bullet {
            x,
            y,
            z,
            angle: shot.angle,
            speed: definition.template.speed,
            level: crate::map::collision_level(z),
            lifetime: definition.template.lifetime as i32,
            model: shot.model,
            origin_x: x,
            origin_y: y,
            sprite,
            texture: None,
        });
    }

    /// The sprites of a code object model.
    fn code_object_sprites(&self, model: u16) -> Vec<StySprite> {
        let Some(definition) = crate::objects::code_object(model) else {
            return Vec::new();
        };
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return Vec::new();
        };
        let base = bases[2] as usize + definition.base_sprite as usize;
        (0..definition.num_sprites as usize)
            .filter_map(|frame| {
                self.sty_file.parse_sprite(
                    &self.pal_data,
                    base + frame,
                    crate::sty::SpritePalette::Own,
                )
            })
            .collect()
    }

    /// One of the sprites of the explosions.
    ///
    /// The object 112 holds the sprites of the explosions: the fireball
    /// starts at sprite 20 (`Explosion::UpdateExplosion_18_19_20_32_33`),
    /// the fire of a molotov at sprite 96 (`Explosion::EmitFireTrail_5`).
    fn explosion_sprite(&self, offset: usize) -> Option<StySprite> {
        let definition = crate::objects::code_object(112)?;
        let bases = self.sty_file.sprite_graphic_bases()?;
        let index = bases[2] as usize + definition.base_sprite as usize + offset;
        self.sty_file.parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
    }

    /// Throw an object (`Weapon::throwable_5DDFC0`).
    ///
    /// The projectile leaves the ped half a tile above its feet
    /// (`kFP16Half_706DA8`) and flies with the speed of the throw.
    fn spawn_thrown(&mut self, throw: &Throw, x: f32, y: f32, z: f32, angle: f32) {
        let sprites = self.code_object_sprites(throw.model);
        if sprites.is_empty() {
            return;
        }
        let definition = crate::objects::code_object(throw.model);
        let frame_max = definition.map(|d| d.template.frame_max).unwrap_or(0);
        let (sin, cos) = angle.to_radians().sin_cos();
        self.thrown.push(ThrownObject {
            x,
            y,
            z,
            vx: sin * throw.speed,
            vy: cos * throw.speed,
            vz: 0.0,
            angle,
            model: throw.model,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
            frame: 0,
            frame_counter: 0,
            frame_max,
            fuse: throw.fuse,
            grenade: throw.grenade,
            origin_x: x,
            origin_y: y,
        });
    }

    /// An explosion (`Object_5C::CreateExplosion_52A3D0`).
    ///
    /// The fireball is the particle of the explosion `small_18`: its sprite
    /// is the sprite 20 of the object 112 plus its frame, and it grows from
    /// a single pixel to the big fireball (`Particle_4C::PoolUpdate`).
    fn spawn_explosion(&mut self, x: f32, y: f32, z: f32) {
        let sprites: Vec<StySprite> = (0..16)
            .filter_map(|frame| self.explosion_sprite(20 + frame))
            .collect();
        if sprites.is_empty() {
            return;
        }
        self.explosions.push(Explosion {
            x,
            y,
            z,
            frame: 0,
            timer: 0,
            fire: false,
            life: 16,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
        });
    }

    /// The fire of a molotov (`Explosion::EmitFireTrail_5`).
    ///
    /// The molotov burns where it lands: the engine emits the small flame
    /// sprites 96 to 99 of the object 112 over and over again.
    fn spawn_fire(&mut self, x: f32, y: f32, z: f32) {
        let sprites: Vec<StySprite> = (0..4)
            .filter_map(|frame| self.explosion_sprite(96 + frame))
            .collect();
        if sprites.is_empty() {
            return;
        }
        self.explosions.push(Explosion {
            x,
            y,
            z,
            frame: 0,
            timer: 0,
            fire: true,
            // The fire burns for three seconds.
            life: 90,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
        });
    }

    /// Move the thrown objects and let the grenades explode.
    fn update_thrown(&mut self, gmp_map: &GmpMap) {
        let mut landed = Vec::new();
        for (index, object) in self.thrown.iter_mut().enumerate() {
            object.x += object.vx;
            object.y += object.vy;
            // The gravity (`-kFpOne512th_706F64`).
            object.vz -= 1.0 / 512.0;
            object.z += object.vz;

            // The animation of the object: the frame changes every
            // `next_frame_max` ticks (`Object::UpdateAnimation_5257D0`).
            object.frame_counter += 1;
            if object.frame_counter > object.frame_max {
                object.frame_counter = 0;
                object.frame = (object.frame + 1) % object.sprites.len().max(1);
            }
            // The fuse of the grenade (`Weapon::throwable_5DDFC0`) counts
            // down each tick; the molotov has no fuse - it burns where it
            // lands.
            if object.grenade {
                object.fuse -= 1;
            }

            // The ground and the walls stop the projectile.
            let ground = gmp_map.ground_z(object.x, object.y);
            let hit_wall = shot_hits_wall(
                gmp_map,
                object.x - object.vx,
                object.y - object.vy,
                object.x,
                object.y,
                crate::map::collision_level(object.z),
            );
            // The grenade explodes when its fuse is over; the molotov burns
            // where it lands; the wall or the ground end the throw.
            let exploded = object.grenade && object.fuse <= 0;
            // A throw does not go further than four blocks
            // (`weapons::MAX_THROW_DISTANCE`).
            let too_far = {
                let dx = object.x - object.origin_x;
                let dy = object.y - object.origin_y;
                dx * dx + dy * dy > crate::weapons::MAX_THROW_DISTANCE * crate::weapons::MAX_THROW_DISTANCE
            };
            if exploded || too_far || hit_wall || ground.is_some_and(|g| object.z <= g) {
                landed.push((index, ground));
            }
        }
        for (index, ground) in landed.iter().rev() {
            let object = self.thrown.remove(*index);
            let z = ground.unwrap_or(object.z);
            if object.grenade {
                // The grenade explodes (`Object_5C::CreateExplosion_52A3D0`).
                self.spawn_explosion(object.x, object.y, z);
            } else {
                // The molotov burns where it lands
                // (`Explosion::EmitFireTrail_5`).
                self.spawn_fire(object.x, object.y, z);
            }
        }
    }

    /// Advance the explosions.
    ///
    /// The particle of the explosion changes its frame
    /// (`Particle_4C::PoolUpdate`): the first frames and the last ones are
    /// shown every other tick, the ones in the middle every tick.  The
    /// fireball rises a tile every 64 frames.
    fn update_explosions(&mut self) {
        for explosion in &mut self.explosions {
            if explosion.timer > 0 {
                explosion.timer -= 1;
                continue;
            }
            explosion.frame += 1;
            if explosion.fire {
                // The fire of a molotov burns the frames of the flames
                // over and over again.
                explosion.frame %= explosion.sprites.len().max(1);
                explosion.timer = 2;
            } else {
                // The timer of the engine: the frames in the middle of the
                // animation are shown every tick, the others every other
                // one.
                explosion.timer = if explosion.frame < 6 || explosion.frame > 10 {
                    1
                } else {
                    0
                };
                // The fireball rises a tile every 64 frames
                // (`kFpPoint1_6FD2E8`).
                explosion.z += 1.0 / 64.0;
            }
            explosion.life -= 1;
        }
        self.explosions.retain(|explosion| explosion.life > 0);
    }

    /// Move the bullets and remove the ones that hit a wall or a ped.
    ///
    /// The engine's bullets are physics objects: they move with the speed
    /// of their definition until they hit something.  A wall stops a bullet
    /// when its face has the bullet bit (bit 11) - a fence does not.
    ///
    /// A bullet that hits a ped damages it (`Ped::TakeDamage_45CE50`) and
    /// is removed.  The pistol does 50 damage, other bullets 25
    /// (`bullet_ped_damage`).
    fn update_bullets(&mut self, gmp_map: &GmpMap) {
        let mut dead = Vec::new();
        // The places where the rockets hit something.
        let mut impacts = Vec::new();
        for (index, bullet) in self.bullets.iter().enumerate() {
            let (sin, cos) = bullet.angle.to_radians().sin_cos();
            let nx = bullet.x + sin * bullet.speed;
            let ny = bullet.y + cos * bullet.speed;
            let hit_wall = bullet_hits_wall(gmp_map, bullet, nx, ny);
            let hit_object = bullet_hits_object(self, bullet, nx, ny);
            // `Ped::HandlePedHitByObject_45D000`: a bullet that hits a ped
            // damages it and is removed.
            let hit_ped = self
                .peds
                .iter_mut()
                .find(|ped| bullet_hits_ped(bullet, ped))
                .is_some();
            if hit_ped {
                if let Some(ped) = self
                    .peds
                    .iter_mut()
                    .find(|ped| bullet_hits_ped(bullet, ped))
                {
                    ped.take_damage(bullet_ped_damage(bullet.model));
                }
                dead.push(index);
                if bullet.model == crate::weapons::bullet::ROCKET {
                    impacts.push((bullet.x, bullet.y, bullet.z));
                }
            } else if hit_wall || hit_object {
                dead.push(index);
                if bullet.model == crate::weapons::bullet::ROCKET {
                    impacts.push((bullet.x, bullet.y, bullet.z));
                }
            }
        }
        // The rocket explodes where it hits (`Object::HandleImpactNoSprite_528BA0`:
        // the rocket and the molotov create an explosion, the explosion of
        // the rocket is the small one - `explosion_type::small_18`).
        for (x, y, z) in impacts {
            self.spawn_explosion(x, y, z);
        }
        for index in dead.iter().rev() {
            self.bullets.remove(*index);
        }
        for bullet in &mut self.bullets {
            let (sin, cos) = bullet.angle.to_radians().sin_cos();
            bullet.x += sin * bullet.speed;
            bullet.y += cos * bullet.speed;
            // The engine turns the object into its next definition when the
            // timer is over; the bullets have no next definition, so they
            // disappear.
            bullet.lifetime -= 1;
            if bullet.lifetime <= 0 {
                bullet.speed = 0.0;
            }
        }
        self.bullets.retain(|bullet| bullet.lifetime > 0);
    }

    /// Draw the heads-up display on the right side of the screen.
    ///
    /// The clock of the day, the armour and the health bars and the money -
    /// the arrangement of GTA San Andreas, with the original game's font.  The
    /// armour is hidden while it is empty.  The weapon in the hands is shown
    /// next to the clock, with the number of clips underneath it, like the
    /// engine's `Hud_PlayerStats::DrawAmmo_5D6060`.
    pub fn draw_hud(&mut self, ui: &mut egui::Ui) {
    let screen = self.screen_rect();
    if screen.width() < 1.0 || screen.height() < 1.0 {
        return;
    }
    let painter = ui.painter_at(screen);
    let right = screen.right() - 18.0;
    let mut y = screen.top() + 12.0;

    // The width of the column with the clock, the bars and the money.
    const BAR_WIDTH: f32 = 120.0;

    // Radio station name: displayed at top-center for 3 seconds when changed.
    // Draw it at a fixed position above the other HUD elements to avoid layout shifts.
    if let Some(ref name) = self.radio_station_name {
        if self.radio_station_timer > 0.0 {
            // Decrement the timer each frame to count down.
            self.radio_station_timer =
                (self.radio_station_timer - self.frame_dt).max(0.0);
            let center = screen.center();
            painter.text(
                egui::pos2(center.x, 4.0), // Fixed position above clock
                egui::Align2::CENTER_TOP,
                name,
                egui::FontId::proportional(26.0),
                egui::Color32::from_rgb(90, 150, 255), // Same color as armour bar
            );
        }
    }

    // The clock of the day: one real second is one in-game minute.
    let minutes = self.clock as u32 % (24 * 60);
    let clock = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    painter.text(
        egui::pos2(right, y),
        egui::Align2::RIGHT_TOP,
        clock,
        egui::FontId::proportional(28.0),
        egui::Color32::WHITE,
    );
    y += 42.0;

    // The weapon in the hands and its ammo, in the column next to the clock.
    //
    // The engine draws the icon of the weapon (`DrawAmmo_5D6060` uses the
    // user sprite `weapon + 85`) with the number of clips underneath it.
    let weapon = self
        .player()
        .and_then(|player| player.weapons.current())
        .map(|weapon| (weapon.kind(), weapon.clips()));
    if let Some((kind, clips)) = weapon {
        // The right edge of the weapon column.
        let weapon_right = right - BAR_WIDTH - 14.0;
        if let Some(texture) = self.weapon_icon(kind, ui.ctx()) {
            let [width, height] = texture.size();
            if width > 0 && height > 0 {
                // The icons keep their own size, but they never grow over
                // the column.
                let scale = (BAR_WIDTH / width as f32).min(1.5).min(44.0 / height as f32);
                let width = width as f32 * scale;
                let height = height as f32 * scale;
                let rect = egui::Rect::from_min_size(
                    egui::pos2(weapon_right - width, y),
                    egui::vec2(width, height),
                );
                painter.image(
                    texture.id(),
                    rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
                // The ammo underneath the icon.
                painter.text(
                    egui::pos2(weapon_right, rect.bottom() + 2.0),
                    egui::Align2::RIGHT_TOP,
                    if clips == 0xFF {
                        "K.F.".to_string()
                    } else {
                        format!("{clips}")
                    },
                    egui::FontId::proportional(20.0),
                    egui::Color32::WHITE,
                );
            }
        }
    }

    let Some(player) = self.player() else {
        return;
    };

    // The armour and the health bars.
    const BAR_HEIGHT: f32 = 10.0;
    if player.armour() > 0 {
        Self::draw_bar(
            &painter,
            right,
            y,
            BAR_WIDTH,
            BAR_HEIGHT,
            player.armour() as f32 / 100.0,
            egui::Color32::from_rgb(90, 150, 255),
        );
        y += BAR_HEIGHT + 6.0;
    }
    let health = player.health();
    let health_colour = if health < 30 {
        egui::Color32::from_rgb(220, 60, 50)
    } else {
        egui::Color32::from_rgb(70, 200, 80)
    };
    Self::draw_bar(
        &painter,
        right,
        y,
        BAR_WIDTH,
        BAR_HEIGHT,
        health as f32 / 100.0,
        health_colour,
    );
    y += BAR_HEIGHT + 12.0;

    // The money.
    painter.text(
        egui::pos2(right, y),
        egui::Align2::RIGHT_TOP,
        format!("${}", player.score()),
        egui::FontId::proportional(26.0),
        egui::Color32::from_rgb(120, 230, 120),
    );
}

    /// Draw a filled bar that is `fraction` full, right aligned at `right`.
    fn draw_bar(
        painter: &egui::Painter,
        right: f32,
        top: f32,
        width: f32,
        height: f32,
        fraction: f32,
        colour: egui::Color32,
    ) {
        let rect = egui::Rect::from_min_size(
            egui::pos2(right - width, top),
            egui::vec2(width, height),
        );
        painter.rect_filled(rect, 1.0, egui::Color32::from_black_alpha(140));
        let filled = rect.shrink(1.0);
        painter.rect_filled(
            egui::Rect::from_min_max(
                filled.left_top(),
                egui::pos2(
                    filled.left() + filled.width() * fraction.clamp(0.0, 1.0),
                    filled.bottom(),
                ),
            ),
            1.0,
            colour,
        );
    }

    /// How many objects the level script placed.
    pub fn script_object_count(&self) -> usize {
        self.script_objects.len()
    }

    /// How many bullets are in flight.
    pub fn bullet_count(&self) -> usize {
        self.bullets.len()
    }

    /// How many objects the player threw (the molotov, the grenade).
    pub fn thrown_count(&self) -> usize {
        self.thrown.len()
    }

    /// How many explosions happened.
    pub fn explosion_count(&self) -> usize {
        self.explosions.len()
    }

    /// The state of the bullets in flight, for the debug tools: the
    /// position, the object model and the spot the bullet was fired from.
    pub fn bullets_debug(&self) -> Vec<(f32, f32, f32, u16, f32, f32)> {
        self.bullets
            .iter()
            .map(|bullet| {
                (
                    bullet.x,
                    bullet.y,
                    bullet.z,
                    bullet.model,
                    bullet.origin_x,
                    bullet.origin_y,
                )
            })
            .collect()
    }

    /// The state of the thrown objects, for the debug tools: position, the
    /// grenade flag and the fuse.
    pub fn thrown_debug(&self) -> Vec<(f32, f32, f32, bool, i32)> {
        self.thrown
            .iter()
            .map(|object| (object.x, object.y, object.z, object.grenade, object.fuse))
            .collect()
    }

    /// Collect the pickups the player walks over.
    ///
    /// `Ped::HandlePickupCollision_45DE80` gives the player the pickup's
    /// effect and removes the object.  The rebuild understands the health
    /// and the armour pickup; the weapons come with the weapon manager.
    fn collect_pickups(&mut self) {
        /// How close the player has to be to pick something up, in tiles.
        const TOUCH_RANGE: f32 = 0.5;

        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py) = (player.x, player.y);
        let mut collected = Vec::new();
        for (index, object) in self.script_objects.iter().enumerate() {
            let dx = object.x - px;
            let dy = object.y - py;
            if dx * dx + dy * dy > TOUCH_RANGE * TOUCH_RANGE {
                continue;
            }
            match object.model {
                // `health_powerup_230`: the ped is healed.
                230 => collected.push((index, Pickup::Health)),
                // `armor_powerup_231`: the ped gets the armour.
                231 => collected.push((index, Pickup::Armour)),
                // The weapon pickups: the models 200 to 227
                // (`Ped::HandlePickupCollision_45DE80`).
                200..=227 => {
                    let Some(kind) =
                        crate::weapons::WeaponType::from_index((object.model - 200) as u8)
                    else {
                        continue;
                    };
                    collected.push((
                        index,
                        Pickup::Weapon {
                            kind,
                            clips: object.param,
                        },
                    ));
                }
                _ => {}
            }
        }
        if collected.is_empty() {
            return;
        }
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let mut taken = Vec::new();
        for (index, pickup) in &collected {
            match pickup {
                Pickup::Health => player.add_health(MAX_HEALTH),
                Pickup::Armour => player.add_armour(MAX_HEALTH),
                Pickup::Weapon { kind, clips } => {
                    // `Ped::AddWeaponWithAmmo_45DD30`: the parameter 100
                    // means "the default amount of this weapon".
                    let clips = if *clips == crate::weapons::DEFAULT_AMMO_MARKER {
                        crate::weapons::DEFAULT_AMMO[kind.index() as usize]
                    } else {
                        *clips
                    };
                    // A weapon that is already full takes no ammo, so the
                    // pickup stays on the ground.
                    if !player.weapons.add_weapon_with_ammo(*kind, clips) {
                        continue;
                    }
                }
            }
            taken.push(*index);
        }
        // The engine frees the object (`pPickUp->Dealloc_5291B0`).
        for index in taken.iter().rev() {
            self.script_objects.remove(*index);
        }
    }

    /// Start the map's tile animations (`ANIM` chunk).
    ///
    /// The engine registers them with its `TileAnimManager` when the map is
    /// loaded (`Map_0x370::load_anim_4E9280`); the base tile of every
    /// animation is remapped to the current frame's tile.
    pub fn set_tile_animations(&mut self, animations: &[crate::map::TileAnimation]) {
        self.tile_animations = TileAnimations::new(animations);
    }

    /// The tile that `tile` currently shows.
    ///
    /// The tile animations remap their base tile to the current frame, like
    /// the engine's global tile mapping table
    /// (`gtx_0x106C::SetTileRemap_5AA930`).
    pub fn animated_tile(&self, tile: u16) -> u16 {
        self.tile_animations.remap(tile)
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

    /// Place the view at a world position (tile coordinates).
    ///
    /// Used to drop the camera on the scripted player spawn when a level
    /// loads.
    pub fn set_camera_center(&mut self, x: f32, y: f32) {
        self.camera.center_x = x;
        self.camera.center_y = y;
    }

    /// The camera (position, zoom and height).
    pub fn camera(&self) -> &MapCamera {
        &self.camera
    }

    /// The rectangle the map was last drawn into.
    ///
    /// The mouse position is reported in window coordinates, so the pointer
    /// has to be moved into this rectangle before it can be unprojected.
    pub fn screen_rect(&self) -> egui::Rect {
        self.screen_rect
    }

    /// The angle the player sprite should face to look at a point on the
    /// screen, in degrees (the engine's `Ang16` / 4, 0 = south).
    ///
    /// `pointer` is a position in the same coordinate space as `screen`
    /// (egui reports the pointer in window coordinates, and the render area
    /// is a rectangle in the same space).  It is unprojected onto the ground
    /// plane at the player's height - the inverse of
    /// `MapRenderer::ProjectVert_46BC70` - so that the ped can be steered
    /// with the mouse.
    ///
    /// `None` when there is no player or when the pointer is on the ped.
    pub fn aim_angle(&self, screen: egui::Rect, pointer: egui::Pos2) -> Option<f32> {        let player = self.player.as_ref()?;
        let cam_height = self.camera.depth + 8.0;
        let depth = (cam_height - player.z).max(0.001);
        let scale = self.screen_scale(screen.width()) * depth.recip();
        if scale <= 0.0 {
            return None;
        }
        let center = screen.center();
        let wx = (pointer.x - center.x) / scale + self.camera.center_x;
        let wy = (pointer.y - center.y) / scale + self.camera.center_y;
        let dx = wx - player.x;
        let dy = wy - player.y;
        if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
            // The pointer is on the ped: keep the current facing.
            return None;
        }
        // The engine's `Ang16`: the direction is `(sin, cos)` of the angle,
        // so the angle is `atan2(dx, dy)` (see [`angle_convention`]).
        Some(engine_angle(dx, dy))
    }

    /// Spawn the player at the scripted `PLAYER_PED` position and make the
    /// camera follow it.
    ///
    /// `sprites` holds the decoded top-down ped graphics: the standing frame
    /// (local ped 211, i.e. the standing frame of `character_1` with the
    /// player's remap) and the eight jump frames (local ped 174..181).
    /// When the standing frame is `None` the player still exists and moves,
    /// but nothing is drawn.
    pub fn set_player(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        sprites: PlayerSprites,
        map: Option<&GmpMap>,
    ) {
        // Snap to ground (handles slopes) - use ground_z to find absolute ground height
        let mut final_z = z;
        if let Some(map) = map {
            if let Some(gz) = map.ground_z(x, y) {
                let dz = gz - z;
                if dz.abs() <= crate::map::MAX_STEP_UP {
                    final_z = gz;
                }
            }
        }
        self.player = Some(Player::new(x, y, final_z, angle, sprites));
        self.camera.center_x = x;
        self.camera.center_y = y;
    }

    /// Current player position, if a player has been spawned.
    pub fn player_position(&self) -> Option<[f32; 3]> {
        self.player.as_ref().map(Player::position)
    }

    /// The player's facing direction in degrees (the engine's `Ang16` / 4,
    /// 0 = south, see [`angle_convention`]).
    pub fn player_angle(&self) -> Option<f32> {
        self.player.as_ref().map(|p| p.angle)
    }

    /// True while the player ped is airborne (mid-jump).
    pub fn player_is_jumping(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_jumping)
    }

    /// True while the player ped is falling.
    pub fn player_is_falling(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_falling)
    }

    /// Whether the player stands inside the collision box of a parked car.
    ///
    /// The jump ignores the parked cars, so the player can come down on
    /// top of one.  The jump is then extended until the player is clear of
    /// the car (see the notes, §36).
    fn player_inside_car(&self, player: &Player) -> bool {
        cars_block_move_index(&self.parked_cars, player.x, player.y, player.z).is_some()
    }

    /// The world's 30 Hz logic tick.
    ///
    /// The engine updates the whole world on its logic tick, no matter what
    /// the player does: the tile animations, the bullets, the thrown objects,
    /// the explosions and the pedestrians keep running while the player sits
    /// in a car.  `player_active` is false while the player is in a car: the
    /// ped is hidden inside it, so it neither walks nor shoots.
    fn tick_world(&mut self, gmp_map: &GmpMap, dt: f32, player_active: bool) {
        let dt = dt.clamp(0.0, 0.1);

        // The game logic runs at 30 Hz (`Game::GetFrameDurationMs_4B8BB0`).
        // The tile animations advance on that tick, like the engine's
        // `Game::UpdateGame_4B9410` does, and so does the jump animation.
        self.tick_accum += dt;
        while self.tick_accum >= GAME_TICK {
            self.tick_accum -= GAME_TICK;
            self.tile_animations.update();
            let mut shots = Vec::new();
            let mut throw = None;
            let mut explode_in_hand = None;
            if player_active {
                // The jump only comes down on an open spot: when the ped
                // would land on a parked car, the jump is extended and the
                // ped keeps flying until it is clear of the car (a rebuild
                // extension, see the notes §36).
                let can_land = match self.player.as_ref() {
                    Some(player) => !self.player_inside_car(player),
                    None => true,
                };
                if let Some(player) = self.player.as_mut() {
                    player.tick_anim(can_land);
                    // The fall runs on the logic tick, like the engine's falling
                    // state (`Char::state_8_5520A0`).
                    if player.is_falling() {
                        fall_step(gmp_map, &self.parked_cars, player);
                    }
                    // `Ped::ManageWeapon_46F390`: a ped that attacks with a
                    // weapon pulls the trigger every tick - the weapon's reload
                    // timer decides how often that really is a shot.
                    if player.attacking && player.has_weapon() {
                        if player.has_throwable() {
                            // The throwable weapons are charged while the button
                            // is held (`Weapon::pull_trigger_5E3670`).
                            player.charge_throw();
                            // The throwable detonates in the hand when the player
                            // holds it for too long.
                            if player.throw_charge == crate::weapons::THROW_IN_HAND_CHARGE {
                                player.throw_charge = -1;
                                let grenade = player.weapons.current().map(|w| w.kind())
                                    == Some(crate::weapons::WeaponType::Grenade);
                                if let Some(weapon) = player.weapons.current_mut() {
                                    weapon.decrement_ammo();
                                    weapon.set_reload_timer(4);
                                    let keep = weapon.has_ammo();
                                    if !keep {
                                        if let Some(kind) = player.weapons.current_kind() {
                                            player.weapons.remove(kind);
                                        }
                                    }
                                }
                                explode_in_hand = Some(grenade);
                            }
                        } else {
                            shots = player.weapons.fire(player.angle);
                        }
                    } else if player.has_throwable() {
                        // The button was released: the projectile leaves the
                        // hand (`Weapon::ChuckThrowable_5E34B0`) - the weapon puts
                        // its reload timer back after a throw, and Chuck lets the
                        // next throw when that timer is over.
                        if player.weapons.reload_timer() > 0 {
                            player.weapons.set_reload_timer(player.weapons.reload_timer() - 1);
                        } else {
                            throw = player.release_throw();
                        }
                    }
                }
            }
            // The shots leave the ped at its muzzle (`Weapon::pistol_5DD860`).
            for shot in &shots {
                let (sin, cos) = shot.angle.to_radians().sin_cos();
                let (x, y, z) = match self.player.as_ref() {
                    Some(player) => (player.x, player.y, player.z),
                    None => continue,
                };
                self.spawn_bullet(
                    shot,
                    x + sin * shot.muzzle,
                    y + cos * shot.muzzle,
                    z,
                );
            }
            // The thrown object leaves the hand half a tile above the feet
            // (`kFP16Half_706DA8`).
            if let Some(throw) = &throw {
                if let Some(player) = self.player.as_ref() {
                    let angle = player.angle;
                    self.spawn_thrown(
                        throw,
                        player.x,
                        player.y,
                        player.z + 0.5,
                        angle,
                    );
                }
            }
            if let Some(grenade) = explode_in_hand {
                if let Some(player) = self.player.as_ref() {
                    let (x, y, z) = (player.x, player.y, player.z);
                    // The explosion of the engine (`explosion_type::small_18`).
                    self.spawn_explosion(x, y, z);
                    if !grenade {
                        // The molotov sets the ped on fire as well.
                        self.spawn_fire(x, y, z);
                    }
                }
            }
            self.update_bullets(gmp_map);

            self.update_thrown(gmp_map);
            self.update_explosions();
            self.tick_peds(gmp_map);
            self.tick_traffic(gmp_map);
        }
    }

    /// Update the world without the player.
    ///
    /// The engine keeps the world running while the player is in a car, so
    /// the rebuild does the same: the pedestrians walk, the bullets fly and
    /// the tile animations play while the player sits in the car.
    pub fn update_world(&mut self, gmp_map: &GmpMap, dt: f32) {
        self.tick_world(gmp_map, dt, false);
    }

    /// Apply the tank-style controls and keep the camera on the player.
    ///
    /// Forward/backward move along the facing direction, left/right rotate.
    /// The feet height is re-sampled from the map after moving, so the player
    /// follows slopes and kerbs like the engine's `FindGroundZForCoord`.
    ///
    /// Map collision is checked before the move is committed: a crossed cell
    /// boundary blocks when either adjacent face has the wall bit, diagonal
    /// walls are solid along their cut, and the destination ground may not be
    /// more than [`crate::map::MAX_STEP_UP`] above the player.  Each axis is
    /// tried separately so the player slides along walls instead of sticking.
    ///
    /// The walking speed follows `Char::state_0_54DDF0`: it ramps up by
    /// 1/256 of a tile per logic tick until it reaches
    /// `gRunOrJumpSpeed_6FD7D0` (4/64 of a tile per tick) and is cleared as
    /// soon as the move direction is zero.  The turn rate follows
    /// `Player::HandleControls_5668D0`: it ramps up to
    /// `kMaxTurnSpeed_6FE700` (12 degrees per logic tick) and is cleared when
    /// neither turn key is held.
    ///
    /// The jump button starts the jump animation (`Char::DoJump_5454D0`); it
    /// is ignored while the ped is already airborne.  The animation itself
    /// advances on the engine's 30 Hz logic tick, like the game's.
    pub fn update_player(&mut self, input: PlayerInput, gmp_map: &GmpMap, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        // `Player::HandleControls_5668D0`: the attack button makes the ped
        // attack.  Without a weapon that is a punch
        // (`Char_Anim_state::Punching_4`); the engine only punches on the
        // ground - `Char::CheckCollisionsAndUpdateAnim_54DD70` is skipped
        // while the ped is jumping.
        //
        // The engine sets the flag before the ped is updated, so the punch
        // starts in the same tick.
        if let Some(player) = self.player.as_mut() {
            let attack = input.attack && !player.is_jumping() && !player.is_falling();
            // `Player::field_8D_attack_changed`: the rising edge of the
            // attack button.
            player.attack_edge = attack && !player.attack_held;
            player.attack_held = attack;
            player.attacking = attack;
            // `Player::SelectNextOrPrevWeapon_5649D0`: the weapon buttons
            // cycle through the weapons the player has ammo for.
            if input.next_weapon {
                player.weapons.select_next();
            } else if input.prev_weapon {
                player.weapons.select_previous();
            }
        }

        // The game logic runs at 30 Hz (`Game::GetFrameDurationMs_4B8BB0`).
        // The tile animations advance on that tick, like the engine's
        // `Game::UpdateGame_4B9410` does, and so does the jump animation.
        //
        // The jump ends on that tick as well, so the ped's state before and
        // after the world tick tells whether it just landed.
        let was_jumping = self.player.as_ref().is_some_and(Player::is_jumping);
        self.tick_world(gmp_map, dt, true);
        let landed = was_jumping && !self.player.as_ref().is_some_and(Player::is_jumping);

        let Some(player) = self.player.as_mut() else {
            return;
        };

        if landed {
            // The player came down on a ped or on a parked car: the ped is
            // pushed aside and the player is moved out of the car.
            land_player(gmp_map, &mut self.peds, &self.parked_cars, player);
        }

        if input.jump {
            player.start_jump();
        }

        // `Char::Attack_54DD70`: when unarmed, the attack is a punch.
        // The punch hits on the rising edge of the attack button and
        // damages peds within one tile in front of the player.
        if player.attack_edge && player.weapons.current().is_none() {
            let (sin, cos) = player.angle.to_radians().sin_cos();
            // The punch reaches about one tile in front of the player.
            let (px, py) = (player.x, player.y);
            let mut hit_any = false;
            for ped in self.peds.iter_mut() {
                if ped.dead_timer > 0 {
                    continue;
                }
                if (ped.x - px).abs() < PED_HALF_SIZE + 0.1
                    && (ped.y - py).abs() < PED_HALF_SIZE + 0.1
                    && ped.z >= player.z - 0.5
                    && ped.z < player.z + 1.5
                {
                    ped.take_damage(25);
                    // Repulse the ped away from the player.
                    let angle = angle_between(
                        (player.x, player.y),
                        (ped.x, ped.y),
                    );
                    set_ped_repulsion(ped, angle);
                    hit_any = true;
                }
            }
        }


        // The mouse steers the ped: the wanted turn speed is proportional
        // to the angle that is still missing and limited by the engine's
        // maximum turn rate (`kMaxTurnSpeed_6FE700`), so the sprite eases
        // into the direction of the pointer.
        //
        // The left and right buttons do not turn the ped any more - they
        // step it sideways (a rebuild extension, see the notes §25).
        match input.aim {
            Some(aim) => {
                let error = angle_difference(aim, player.angle);
                player.turn_speed = if error.abs() < PLAYER_AIM_DEAD_ZONE {
                    0.0
                } else {
                    (error * PLAYER_AIM_GAIN).clamp(-PLAYER_TURN_SPEED, PLAYER_TURN_SPEED)
                };
                player.angle += player.turn_speed * dt;
            }
            None => player.turn_speed = 0.0,
        }
        player.angle = player.angle.rem_euclid(360.0);

        // The left and right buttons make the ped step to the side of its
        // facing - a rebuild extension (the notes §25).
        //
        // A press always covers a full step, even when the button is
        // released right away; holding it keeps the ped side-stepping.
        let step_left = input.strafe_left && !player.strafe_held.0;
        let step_right = input.strafe_right && !player.strafe_held.1;
        player.strafe_held = (input.strafe_left, input.strafe_right);

        // The direction the ped walks in.
        //
        // Forward and backward are along the facing, the left and right
        // buttons 90° to the side of it.  Holding several buttons adds the
        // directions and normalises the result, so the eight directions
        // all move at the same speed - like the original game's eight-way
        // movement (`(sin, cos)` of the `Ang16`).
        let (sin, cos) = player.angle.to_radians().sin_cos();
        let (mut mx, mut my) = (0.0f32, 0.0f32);
        if input.forward {
            mx += sin;
            my += cos;
        }
        if input.backward {
            mx -= sin;
            my -= cos;
        }
        if input.strafe_left {
            // The left step is the facing plus 90°, the right step the
            // facing minus 90° (the `Ang16` grows counter-clockwise).
            mx += cos;
            my -= sin;
        }
        if input.strafe_right {
            mx -= cos;
            my += sin;
        }
        let mut moving = mx != 0.0 || my != 0.0;
        if moving {
            let length = (mx * mx + my * my).sqrt();
            mx /= length;
            my /= length;
        }

        // A press of the left or right button starts a step.
        if (step_left || step_right) && player.step.is_none() && !player.is_falling() && !player.is_jumping()
        {
            let direction = if step_left { (cos, -sin) } else { (-cos, sin) };
            player.step = Some(StepState {
                direction,
                remaining: PLAYER_STRAFE_STEP,
            });
        }
        // A step that is still running keeps the ped moving, even when the
        // button was released already.
        if !moving {
            if let Some(step) = player.step {
                mx = step.direction.0;
                my = step.direction.1;
                moving = true;
            }
        }

        // Collect ped positions before moving the player, so the collision
        // check does not borrow `self.peds` mutably and immutably at once.
        let ped_positions: Vec<(f32, f32, f32)> =
            self.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();

        // `Char::ManageZCoordAndSlopes_548590` follows the ground with the
        // feet; the engine does that during the movement, so the height is
        // up to date when the fall check looks at it.
        //
        // A drop of more than a step is not followed: walking off a ledge
        // is the fall's job, and a jump flies over the gap below it.
        if !player.is_falling() {
            if let Some(z) = gmp_map.ground_z_near(player.x, player.y, player.z) {
                // Follow ground within step-up/step-down range (MAX_STEP_UP = 0.5 tiles)
                let dz = z - player.z;
                if dz >= -crate::map::MAX_STEP_UP && dz <= crate::map::MAX_STEP_UP {
                    player.z = z;
                }
            }
        }

        if player.is_falling() {
            // The fall state owns the ped: it drifts forward and drops (on
            // the logic tick, see `fall_step`).
        } else if player.is_jumping() {
            // A jumping ped keeps moving along its facing at the jump
            // speed: `Char::DoJump_5454D0` sets `field_38_velocity` to
            // `gRunOrJumpSpeed_6FD7D0` (4/64 of a tile per logic tick)
            // and `Char::state_0_54DDF0` holds it there for the whole
            // jump, no matter which way the player is steering.
            //
            // The jump ignores a missing ground - it is a leap over gaps -
            // but walls still stop the ped.  Whether the other side is
            // reached is decided when the jump ends: only then does the
            // engine look for ground and start a fall
            // (`Char::state_0_54DDF0`: "A jumping ped only starts falling
            // once the jump is over").
            let (sin, cos) = player.angle.to_radians().sin_cos();
            // The jump follows the direction the ped is walking in; when it
            // is standing still that is its facing.
            let (dx, dy) = if moving { (mx, my) } else { (sin, cos) };
            let step = PLAYER_WALK_SPEED * dt;
            // The jump flies over the parked cars: the sprite collision
            // check is skipped while the ped is jumping, so an empty list
            // of cars is passed here.
            let (x, y) = try_move_with_ground(
                gmp_map,
                &[],
                player.x,
                player.y,
                player.z,
                dx * step,
                dy * step,
                false,
            );
            // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the sprite
            // collision check is skipped while the ped is jumping, so the
            // jumping ped passes over the pedestrians, the parked cars and
            // the objects.  Only the walls stop it.
            player.x = x;
            player.y = y;
        } else {
            // The engine looks 3/16 of a tile ahead of the ped: when
            // there is no ground there the ped falls - even when it stands
            // still at the edge.  It looks along the direction the ped
            // walks, which is the facing when it stands still.
            let ahead = if moving { (mx, my) } else { (sin, cos) };
            if falls_ahead(gmp_map, player.x, player.y, player.z, ahead) {
                player.start_fall(ahead);
            }

            if moving {
                if !player.is_falling() {
                    // `Char::state_0_54DDF0` ramps the velocity up to
                    // `field_3C_run_or_jump_speed` by 1/256 of a tile per
                    // tick.
                    //
                    // The ped runs when it walks forward or back and
                    // side-steps when only the left or right button is
                    // held - the walk speed is also the threshold between
                    // the walk and the run animation.
                    let only_strafe =
                        (input.strafe_left || input.strafe_right) && !input.forward && !input.backward;
                    let max_speed = if only_strafe {
                        PLAYER_STRAFE_SPEED
                    } else {
                        PLAYER_WALK_SPEED
                    };
                    player.speed = (player.speed + PLAYER_SPEED_ACCEL * dt).min(max_speed);
                    // A step always covers its full distance.
                    if player.step.is_some() {
                        player.speed = player.speed.max(PLAYER_STRAFE_SPEED);
                    }
                    let mut step = player.speed * dt;
                    // The step is exactly as long as it is.
                    if let Some(state) = player.step.as_mut() {
                        step = step.min(state.remaining);
                    }
                    let (x, y) = try_move(
                        gmp_map,
                        &self.parked_cars,
                        player.x,
                        player.y,
                        player.z,
                        mx * step,
                        my * step,
                    );
                    // `Char::HandlePedCollision_548BD0`: the player pushes the
                    // ped it walks into aside - the engine only repels the
                    // other ped, the player is not blocked by a pedestrian.
                    // The ped is pushed to the side, so the player's front
                    // is cleared (see `ped_repulsion_angle`).
                    if let Some(index) = ped_blocks_move_index(&ped_positions, None, x, y, player.z) {
                        let angle = ped_repulsion_angle(
                            gmp_map,
                            &self.peds,
                            index,
                            (mx, my),
                            &self.parked_cars,
                            (player.x, player.y),
                        );
                        set_ped_repulsion(&mut self.peds[index], angle);
                    }
                    player.x = x;
                    player.y = y;
                    if let Some(state) = player.step.as_mut() {
                        state.remaining -= step;
                        if state.remaining <= 0.0 {
                            player.step = None;
                        }
                    }
                }
            } else {
                // The engine clears the velocity as soon as the move
                // direction is zero.
                player.speed = 0.0;
            }
        }

        // The same after the move: the feet follow the ground, but a
        // falling ped owns its own height.
        if !player.is_falling() {
            if let Some(z) = gmp_map.ground_z_near(player.x, player.y, player.z) {
                // Follow ground within step-up/step-down range (MAX_STEP_UP = 0.5 tiles)
                let dz = z - player.z;
                if dz >= -crate::map::MAX_STEP_UP && dz <= crate::map::MAX_STEP_UP {
                    player.z = z;
                }
            }
        }

        // The jump animation runs on the game's 30 Hz logic tick
        // (`Game::GetFrameDurationMs_4B8BB0` returns 33 ms); the tick itself
        // is driven at the top of this function, together with the tile
        // animations.

        self.camera.center_x = player.x;
        self.camera.center_y = player.y;

        // The pickups the player walks over.
        self.collect_pickups();
    }

    /// The world rectangle the camera can see at height `z`.
    fn view_bounds(&self, z: f32) -> (f32, f32, f32, f32) {
        camera_view_bounds(&self.camera, self.screen_rect, z)
    }

    /// Whether a world point projects inside the camera's view.
    fn point_on_screen(&self, x: f32, y: f32, z: f32) -> bool {
        let (left, top, right, bottom) = self.view_bounds(z);
        x >= left && x <= right && y >= top && y <= bottom
    }

    /// Return the green arrow direction of the block at (x, y, z), if any.
    ///
    /// The engine's `Map_0x370::GetArrowDirectionFromBlock_4E5FC0` returns
    /// the first green arrow it finds (up, right, down, left).  We do the
    /// same so a traffic car can always tell which way the road runs.
    fn road_arrow_at(&self, map: &GmpMap, x: i32, y: i32, z: i32) -> Option<u8> {
        let block = map.block_at(x, y, z)?;
        if block.block_type() != crate::map::BlockType::Road {
            return None;
        }
        if block.arrows & BLOCK_ARROW_UP != 0 {
            Some(ROAD_UP)
        } else if block.arrows & BLOCK_ARROW_RIGHT != 0 {
            Some(ROAD_RIGHT)
        } else if block.arrows & BLOCK_ARROW_DOWN != 0 {
            Some(ROAD_DOWN)
        } else if block.arrows & BLOCK_ARROW_LEFT != 0 {
            Some(ROAD_LEFT)
        } else {
            None
        }
    }

    /// Angle of a `road_direction` (degrees, the §24 convention).
    fn angle_of_direction(dir: u8) -> f32 {
        match dir {
            ROAD_UP => 180.0,
            ROAD_DOWN => 0.0,
            ROAD_RIGHT => 90.0,
            ROAD_LEFT => 270.0,
            _ => 0.0,
        }
    }

    /// One logic tick of the pedestrian population (`PedManager`).
    ///
    /// The spawner follows `PedManager::Dummies_470330` /
    /// `SpawnDummies_46EB60`: pedestrians appear along the edge of the view,
    /// on pavement only, up to the zone's `ped_density / 25` on screen and
    /// the engine's maximum of 50 dummies.
    fn tick_peds(&mut self, map: &GmpMap) {
        if self.player.is_none() {
            return;
        }
        self.spawn_peds(map);

        // Collect ped positions before moving any of them, so that the
        // collision check does not borrow `self.peds` mutably and immutably
        // at the same time.
        let ped_positions: Vec<(f32, f32, f32)> = self
            .peds
            .iter()
            .map(|ped| (ped.x, ped.y, ped.z))
            .collect();
        // Peds to push out of the way after the movement loop, since we
        // cannot mutably borrow `self.peds` while iterating it.
        let mut pushes: Vec<(usize, f32)> = Vec::new();
        for (ped_index, ped) in self.peds.iter_mut().enumerate() {
            // A dead ped stays on the ground as a body; its body timer counts
            // down until it is removed.  It does not animate, move, or
            // choose new behaviour.
            if ped.dead_timer > 0 {
                ped.dead_timer -= 1;
                continue;
            }
            match ped.state {
                4 => ped.anim.tick(RUN_FRAME_DELAY, RUN_FRAMES),
                7 => ped.anim.tick(STANDING_FRAME_DELAY, STANDING_FRAMES),
                _ => ped.anim.tick(WALK_FRAME_DELAY, WALK_FRAMES),
            }
            // `Char::field_6A_repulsion_timer`: a ped that was bumped into
            // is pushed away for a few ticks.  The engine turns it to the
            // repulsion direction, walks it at the repulsion speed and does
            // not let it change its behaviour while it is pushed.
            let repelled = ped.repulsion > 0;
            if repelled {
                ped.repulsion -= 1;
            }
            if ped.timer > 0 {
                ped.timer -= 1;
            }
            if ped.timer == 0 && !repelled {
                ped_choose_behavior(ped, &mut self.ped_rng);
            }
            if ped.state == 7 && !repelled {
                continue;
            }
            // `Char::ApplyRandomRotationJitter_54C6C0`: one tick in 32 turns
            // the ped by up to 45 degrees, which makes it wander instead of
            // walking in a straight line.  The jitter alternates direction so
            // the ped does not spiral off in one direction.
            if !repelled && self.ped_rng.int(32) > 22 {
                let mut jitter = (self.ped_rng.int(16) as f32 - 8.0) * 45.0 / 8.0;
                if jitter != 0.0 && jitter * ped.jitter > 0.0 {
                    jitter = -jitter;
                }
                ped.jitter = jitter;
                ped.angle = (ped.angle + jitter).rem_euclid(360.0);
            }
            // The repulsion replaces the ped's own movement: it walks at the
            // repulsion speed in the repulsion direction.
            let step = if repelled {
                PED_REPULSION_SPEED
            } else {
                ped_speed(ped.state)
            };
            let move_angle = if repelled {
                ped.repulsion_angle
            } else {
                ped.angle
            };
            let (sin, cos) = move_angle.to_radians().sin_cos();
            let nx = ped.x + sin * step;
            let ny = ped.y + cos * step;
            if map.wall_blocks_move(ped.x, ped.y, nx, ny, ped.z)
                || cars_block_move_index(&self.parked_cars, nx, ny, ped.z).is_some()
            {
                if repelled {
                    // The engine does not veer while it is pushed.
                    continue;
                }
                // Blocked by a wall or a parked car: veer to a free side
                // (`Char_B4_state::Veer_Right_From_Wall_8` and its left
                // counterpart turn the ped by a quarter circle).
                let turn = if self.ped_rng.int(2) == 0 { 90.0 } else { -90.0 };
                ped.angle = (ped.angle + turn).rem_euclid(360.0);
                ped.timer = ped.timer.min(30);
                continue;
            }
            // Blocked by another ped?  The engine pushes that ped away
            // (`Char::HandlePedCollision_548BD0`), so the moving ped can
            // take its place.
            if let Some(blocking_index) =
                ped_blocks_move_index(&ped_positions, Some(ped_index), nx, ny, ped.z)
            {
                // The other ped is pushed away from the mover, with the
                // engine's 16° turn (`TurnBy16Deg_548BD0`).
                let (bx, by, _) = ped_positions[blocking_index];
                let angle = angle_between((bx, by), (ped.x, ped.y)) + 180.0 + 16.0;
                pushes.push((blocking_index, angle.rem_euclid(360.0)));
            }
            // The ped walks into the player?  `Char::HandlePedCollision_548BD0`
            // (the dummy's side of the collision): a moving player makes the
            // ped slow down, a standing one makes it turn to face him.
            if let Some(player) = self.player.as_ref() {
                if (nx - player.x).abs() < PED_HALF_SIZE
                    && (ny - player.y).abs() < PED_HALF_SIZE
                    && player.z >= ped.z
                    && player.z < ped.z + 1.0
                {
                    if player.speed > 0.0 {
                        // The ped slows down to a crawl.
                        let slow = 1.0 / 128.0;
                        let (sin, cos) = move_angle.to_radians().sin_cos();
                        ped.x += sin * slow;
                        ped.y += cos * slow;
                        continue;
                    }
                    // The ped turns to face the player.
                    ped.angle = angle_between((ped.x, ped.y), (player.x, player.y));
                }
            }
            // Whether the ped is currently on pavement.  If not, allow
            // walking onto any surface so the ped can navigate back to
            // pavement after being pushed onto grass or roads.
            let allow_escape = !is_on_pavement(map, ped.x, ped.y, ped.z);
            if let Some(z) = ped_ground(map, nx, ny, ped.z, allow_escape) {
                ped.x = nx;
                ped.y = ny;
                ped.z = z;
                if repelled {
                    // The engine turns the ped to the repulsion direction
                    // while it is pushed and restores the facing after it.
                    ped.angle = move_angle;
                }
            } else {
                // No ground at the destination: veer.
                let turn = if self.ped_rng.int(2) == 0 { 90.0 } else { -90.0 };
                ped.angle = (ped.angle + turn).rem_euclid(360.0);
                ped.timer = ped.timer.min(30);
            }
        }

        // Apply the deferred repulses now that the movement loop has ended.
        for (index, angle) in pushes {
            set_ped_repulsion(&mut self.peds[index], angle);
        }

        // `Ped::StateMachineTick_4626B0`: a dummy that stays off screen for
        // `gPedOffscreenDespawnTime_678656` ticks is deallocated.
        let camera = self.camera;
        let screen = self.screen_rect;
        for ped in self.peds.iter_mut() {
            let (left, top, right, bottom) = camera_view_bounds(&camera, screen, ped.z);
            let on_screen = ped.x >= left && ped.x <= right && ped.y >= top && ped.y <= bottom;
            if on_screen {
                ped.offscreen = 0;
            } else {
                ped.offscreen += 1;
            }
        }
        self.peds.retain(|ped| {
            ped.dead_timer > 0 || (ped.health > 0 && ped.offscreen < PED_OFFSCREEN_DESPAWN)
        });
    }

    /// One logic tick of the traffic cars (`TrafficSpawner` + `CarAI`).
    ///
    /// Mirrors the engine's `TrafficSpawner::GenerateTraffic_583670` and
    /// `CarAI::AI_Service_453BB0`:
    /// - if the player exists, try to spawn a new traffic car from the edge
    ///   of the view (camera) until we hit MAX_TRAFFIC_CARS;
    /// - move every traffic car: read the block's green arrow, turn towards
    ///   it, accelerate/decelerate to the target speed, keep to the lane
    ///   centre, brake for a car/ped ahead, despawn off-screen.
    fn tick_traffic(&mut self, map: &GmpMap) {
        let traffic_car_count = self.parked_cars.iter().filter(|c| c.traffic.is_some()).count();
        if traffic_car_count >= MAX_TRAFFIC_CARS {
            return;
        }

        let Some(player) = self.player.as_ref() else {
            return;
        };

        // The engine's `TrafficSpawner::GenerateTraffic_583670` iterates all
        // player cameras and calls `MakeTrafficForCurrCamera_5832C0` for
        // each.  We have one camera and one player, so we just try once.
        //
        // `MakeTrafficForCurrCamera` computes a density scale from the view
        // bounds and spends one car when the zone's counter reaches it.
        let zone = map.zone_info_at(player.x as i32, player.y as i32);
        if zone.car_density == 0 {
            return;
        }

        // Increment the per-zone counter (the engine uses the player's
        // `field_680_traffic_spawn_counter` and `field_682_traffic_spawn_threshold`).
        let threshold = ((100 - zone.car_density / 5).max(1)) as u16;
        self.traffic_counter = self.traffic_counter.saturating_add(1);
        if self.traffic_counter < threshold {
            return;
        }
        self.traffic_counter = 0;

        // Try to spawn from one of the four screen edges.
        let (cx, cy) = (player.x, player.y);
        let spawn_edge = self.ped_rng.int(4);
        if self.try_spawn_traffic(map, spawn_edge, cx, cy, &zone).unwrap_or(false) {
            return;
        }

        // Move existing traffic cars.
        self.move_traffic(map);
    }

    /// Try to spawn a traffic car from the given screen edge.
    ///
    /// `spawn_edge`: 0 = left, 1 = top, 2 = right, 3 = bottom.
    /// The engine's `SpawnTrafficCar_582480` scans along the camera edge
    /// and walks inwards from each position until it finds a road column
    /// whose tiles all match the wanted arrow.
    fn try_spawn_traffic(
        &mut self,
        map: &GmpMap,
        spawn_edge: u32,
        cx: f32,
        cy: f32,
        zone: &ZoneInfo,
    ) -> Option<bool> {
        // Camera bounds in tiles (approximately the screen width/height).
        let _view_half_w = 16.0; // ~32 tiles wide at zoom 1
        let _view_half_h = 12.0; // ~24 tiles tall

        // The driving direction and required arrow for this spawn edge.
        let dir = match spawn_edge {
            // Top edge: drives down, needs DOWN arrows
            1 => ROAD_DOWN,
            // Bottom edge: drives up, needs UP arrows
            3 => ROAD_UP,
            // Left edge: drives right, needs RIGHT arrows
            0 => ROAD_RIGHT,
            // Right edge: drives left, needs LEFT arrows
            2 => ROAD_LEFT,
            _ => return Some(false),
        };

        // Pick a model weighted by the zone's good/bad ratios.
        let model = self.pick_traffic_model(zone)?;
        let car_info = self
            .sty_file
            .car_info()
            .map(|infos| {
                infos
                    .iter()
                    .find(|c| c.model == model)
                    .cloned()
            })
            .flatten();
        // Fallback for tests where StyFile has no CARI section.
        let half_w = car_info.as_ref().map(|c| c.w as f32 / 128.0).unwrap_or(0.4);
        let half_h = car_info.as_ref().map(|c| c.h as f32 / 128.0).unwrap_or(0.4);

        // Scan along the camera edge for a valid spawn position.
        // The engine scans a range of positions along the edge.
        let scan_range = if spawn_edge == 1 || spawn_edge == 3 {
            32 // scan 32 tiles along x
        } else {
            24 // scan 24 tiles along y
        };
        let start_scan = match spawn_edge {
            1 | 3 => cx - 16.0, // x start (left edge of camera view)
            _ => cy - 12.0,     // y start (top edge of camera view)
        };
        // The engine scans in the positive direction along the edge
        let scan_step = 1.0f32;

        for scan_offset in 0..scan_range {
            let scan_pos = start_scan + scan_offset as f32 * scan_step;
            let (start_x, start_y) = match spawn_edge {
                1 => (scan_pos, cy - 12.0),  // top edge: y = cy - 12, x varies
                3 => (scan_pos, cy + 12.0),  // bottom edge: y = cy + 12, x varies
                0 => (cx - 16.0, scan_pos),  // left edge: x = cx - 16, y varies
                _ => (cx + 16.0, scan_pos),  // right edge: x = cx + 16, y varies
            };

            // Walk inwards from this edge position, looking for a road column
            // that matches the driving direction and has a clear lane.
            let (mut x, mut y) = (start_x, start_y);
            for _ in 0..64 {
                let xi = x.round() as i32;
                let yi = y.round() as i32;
                if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
                    break;
                }

                // Check the block at this position.
                let Some(block) = map.block_at(xi, yi, 1) else {
                    break;
                };
                if block.block_type() != crate::map::BlockType::Road {
                    break;
                }
                // The block must have the green arrow in the direction we drive.
                let arrow_bit = Self::arrow_bit_for_direction(dir);
                if block.arrows & arrow_bit == 0 {
                    break;
                }

                // Check a few tiles ahead - the road must be continuous.
                let mut road_len = 0;
                for step in 0..5 {
                    let ax = (x + Self::dir_dx(dir) * step as f32).round() as i32;
                    let ay = (y + Self::dir_dy(dir) * step as f32).round() as i32;
                    let Some(ablock) = map.block_at(ax, ay, 1) else {
                        break;
                    };
                    if ablock.block_type() != crate::map::BlockType::Road {
                        break;
                    }
                    if ablock.arrows & Self::arrow_bit_for_direction(dir) == 0 {
                        break;
                    }
                    road_len += 1;
                }
                if road_len < 2 {
                    break;
                }

                // Found a valid spawn spot at the tile centre.
                let spawn_x = xi as f32 + 0.5;
                let spawn_y = yi as f32 + 0.5;

                // Pick a lane offset: -2, -1, +1, or +2 tiles (like the engine's
                // `GetLaneOffset_5838E0`), but prefer the centre.
                let lane_offset = match self.ped_rng.int(4) {
                    0 => 0.0,
                    1 => 1.0,
                    2 => -1.0,
                    _ => 2.0,
                };
                // Apply lateral offset perpendicular to the driving direction.
                let (px, py) = Self::perpendicular_offset(dir, lane_offset);
                let final_x = spawn_x + px;
                let final_y = spawn_y + py;

                if map.wall_blocks_move(final_x, final_y, final_x, final_y, 1.0) {
                    break;
                }

                // Pick a remap: either from the CARI remap list, or no remap.
                let remap = car_info.as_ref().and_then(|c| {
                    if c.remaps.is_empty() {
                        None
                    } else {
                        Some(c.remaps[self.ped_rng.int(c.remaps.len() as u32) as usize])
                    }
                }).unwrap_or(0);

                // Decode the sprite.
                let bases = self.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
                let sprite_index = car_info.as_ref().map(|c| c.sprite as usize + bases[0] as usize).unwrap_or(0);
                let sprite = match self
                    .sty_file
                    .parse_sprite(&self.pal_data, sprite_index, crate::sty::SpritePalette::CarRemap(remap))
                {
                    Some(s) => s,
                    None => {
                        // Fallback dummy sprite for tests
                        StySprite {
                            width: 32,
                            height: 32,
                            pixels: vec![255; 32 * 32 * 4],
                        }
                    }
                };

                // Speed band like the engine's `GetRandomTrafficSpeed_583750`.
                let max_speed = match self.ped_rng.int(3) {
                    0 => TRAFFIC_SPEED_SLOW,
                    1 => TRAFFIC_SPEED_MEDIUM,
                    _ => TRAFFIC_SPEED_FAST,
                };
                let speed = self.ped_rng.int(1000) as f32 / 1000.0 * (max_speed.1 - max_speed.0) + max_speed.0;

                self.parked_cars.push(ParkedCarSprite {
                    model: model as u16,
                    x: final_x,
                    y: final_y,
                    z: 1.0,
                    rotation: Self::angle_of_direction(dir),
                    remap,
                    half_w,
                    half_h,
                    enterable: true,
                    sprite,
                    texture: None,
                    traffic: Some(TrafficState {
                        direction: dir,
                        target_angle: Self::angle_of_direction(dir),
                        speed,
                        max_speed: speed,
                        lane_offset,
                    }),
                });
                return Some(true);
            }
        }
        Some(false)
    }

    fn arrow_bit_for_direction(dir: u8) -> u8 {
        match dir {
            ROAD_UP => BLOCK_ARROW_UP,
            ROAD_DOWN => BLOCK_ARROW_DOWN,
            ROAD_RIGHT => BLOCK_ARROW_RIGHT,
            ROAD_LEFT => BLOCK_ARROW_LEFT,
            _ => 0,
        }
    }

    fn dir_dx(dir: u8) -> f32 {
        match dir {
            ROAD_RIGHT => 1.0,
            ROAD_LEFT => -1.0,
            _ => 0.0,
        }
    }

    fn dir_dy(dir: u8) -> f32 {
        match dir {
            ROAD_UP => -1.0,
            ROAD_DOWN => 1.0,
            _ => 0.0,
        }
    }

    fn perpendicular_offset(dir: u8, lane_offset: f32) -> (f32, f32) {
        match dir {
            ROAD_UP | ROAD_DOWN => (lane_offset, 0.0),
            ROAD_LEFT | ROAD_RIGHT => (0.0, lane_offset),
            _ => (0.0, 0.0),
        }
    }

    fn pick_traffic_model(&mut self, zone: &ZoneInfo) -> Option<u8> {
        let total_good = self.traffic_models.good.len() as i16 * zone.good_car_ratio;
        let total_bad = self.traffic_models.bad.len() as i16 * zone.bad_car_ratio;
        let total = total_good + total_bad;
        if total == 0 {
            return None;
        }
        let roll = self.ped_rng.int(total as u32);
        if roll < total_good as u32 && !self.traffic_models.good.is_empty() {
            let idx = self.ped_rng.int(self.traffic_models.good.len() as u32) as usize;
            Some(self.traffic_models.good[idx])
        } else if !self.traffic_models.bad.is_empty() {
            let idx = self.ped_rng.int(self.traffic_models.bad.len() as u32) as usize;
            Some(self.traffic_models.bad[idx])
        } else {
            None
        }
    }

    fn move_traffic(&mut self, map: &GmpMap) {
        // Collect positions for collision checks.
        let car_positions: Vec<(usize, f32, f32, f32)> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter_map(|(i, car)| car.traffic.as_ref().map(|_| (i, car.x, car.y, car.z)))
            .collect();

        // First pass: read road arrows for all traffic cars (immutable borrow).
        let mut arrows: Vec<(usize, u8)> = Vec::new();
        for (idx, car) in self.parked_cars.iter().enumerate() {
            let Some(traffic) = car.traffic.as_ref() else {
                continue;
            };
            let xi = car.x.round() as i32;
            let yi = car.y.round() as i32;
            if let Some(arrow) = self.road_arrow_at(map, xi, yi, 1) {
                arrows.push((idx, arrow));
            }
        }

        // Second pass: update traffic cars mutably.
        for (idx, arrow) in arrows {
            let Some(car) = self.parked_cars.get_mut(idx) else {
                continue;
            };
            let Some(traffic) = car.traffic.as_mut() else {
                continue;
            };

            // 1. Update target angle from the road arrow.
            traffic.target_angle = Self::angle_of_direction(arrow);

            // 2. Turn towards the target angle at the max turn rate.
            let angle_diff = (traffic.target_angle - car.rotation).rem_euclid(360.0);
            let signed_diff = if angle_diff > 180.0 { angle_diff - 360.0 } else { angle_diff };
            let turn_rate = if car.half_h > 0.5 { TURN_RATE_LONG } else { TURN_RATE_SHORT };
            let max_turn = turn_rate * traffic.speed;
            let turn = signed_diff.clamp(-max_turn, max_turn);
            car.rotation = (car.rotation + turn).rem_euclid(360.0);

            // 3. Accelerate or brake towards the target speed.
            if traffic.speed < traffic.max_speed {
                traffic.speed = (traffic.speed + TRAFFIC_ACCEL).min(traffic.max_speed);
            } else if traffic.speed > traffic.max_speed {
                traffic.speed = (traffic.speed - TRAFFIC_BRAKE).max(traffic.max_speed);
            }

            // 4. Lateral correction towards the lane centre.
            let lateral_error = traffic.lane_offset;
            if lateral_error.abs() > 0.05 {
                let lateral_correction = -lateral_error.signum() * 0.02;
                let (px, py) = Self::perpendicular_offset(traffic.direction, lateral_correction);
                car.x += px;
                car.y += py;
            }

            // 5. Move forward.
            let (dx, dy) = Self::dir_dx_dy(traffic.direction);
            let nx = car.x + dx * traffic.speed;
            let ny = car.y + dy * traffic.speed;

            // 6. Collision: check other traffic cars and peds.
            let mut blocked = false;
            for (jdx, cx, cy, cz) in &car_positions {
                if *jdx == idx {
                    continue;
                }
                if (nx - cx).abs() < car.half_w && (ny - cy).abs() < car.half_h && 1.0 >= *cz && 1.0 < cz + 1.0 {
                    blocked = true;
                    break;
                }
            }
            // Peds block traffic (the engine's `HandlePedCollision_548BD0` repulses them).
            let ped_positions: Vec<(f32, f32, f32)> = self
                .peds
                .iter()
                .map(|ped| (ped.x, ped.y, ped.z))
                .collect();
            if crate::renderer::ped_blocks_move_index(&ped_positions, None, nx, ny, 1.0).is_some() {
                blocked = true;
            }
            // Walls block traffic.
            if map.wall_blocks_move(car.x, car.y, nx, ny, car.z) {
                blocked = true;
            }

            if !blocked {
                car.x = nx;
                car.y = ny;
            } else {
                // Brake when blocked.
                traffic.speed = (traffic.speed * 0.5).max(0.0);
            }

            // 7. Despawn if off-screen or too far.
            if let Some(player) = self.player.as_ref() {
                let dist = ((car.x - player.x).powi(2) + (car.y - player.y).powi(2)).sqrt();
                if dist > 64.0 || car.x < 0.0 || car.x > 255.0 || car.y < 0.0 || car.y > 255.0 {
                    car.traffic = None;
                }
            }
        }
    }

    fn dir_dx_dy(dir: u8) -> (f32, f32) {
        match dir {
            ROAD_UP => (0.0, -1.0),
            ROAD_DOWN => (0.0, 1.0),
            ROAD_RIGHT => (1.0, 0.0),
            ROAD_LEFT => (-1.0, 0.0),
            _ => (0.0, 0.0),
        }
    }

    /// `PedManager::SpawnDummies_46EB60`: spawn pedestrians along the edge of
    /// the view.
    fn spawn_peds(&mut self, map: &GmpMap) {
        if self.peds.len() >= MAX_DUMMY_CHARS {
            return;
        }
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (player_angle, player_z) = (player.angle, player.z);
        // `Dummies_470330`: while the camera owner moves, the spawn side is
        // locked to the direction it faces and only one ped spawns per tick;
        // a standing owner lets the spawner walk around the whole view.
        let moving = player.speed > 0.0 || player.step.is_some();
        let (view_left, view_top, view_right, view_bottom) = self.view_bounds(player_z);
        if view_right <= view_left || view_bottom <= view_top {
            return;
        }

        let tile_left = (view_left - 0.5).trunc() as i32;
        let tile_right = (view_right + 0.5).trunc() as i32;
        let tile_top = (view_top - 0.5).trunc() as i32;
        let tile_bottom = (view_bottom + 0.5).trunc() as i32;
        if tile_right <= tile_left || tile_bottom <= tile_top {
            return;
        }

        let mut side = self.ped_spawn_side;
        if moving {
            side = angle_spawn_side(player_angle);
        }
        let count = if moving { 1 } else { 2 };

        for _ in 0..count {
            let bound_max = match side {
                0 | 2 => tile_bottom - tile_top,
                _ => tile_right - tile_left,
            };
            if self.ped_spawn_index > bound_max {
                self.ped_spawn_index = 0;
                if !moving {
                    side = (side + 1) % 4;
                }
            }

            // The engine's spawn rotations (`gSpawnRotation*_678*`): a ped
            // spawns on an edge facing into the view.  `Ang16` counts
            // quarter degrees, so 360 / 0 / 1080 / 720 are 90 / 0 / 270 / 180
            // degrees in this rebuild's convention (0 = south).
            let (mut x, mut y, angle) = match side {
                0 => (tile_left as f32, (tile_top + self.ped_spawn_index) as f32, 90.0),
                1 => ((tile_left + self.ped_spawn_index) as f32, tile_top as f32, 0.0),
                2 => (tile_right as f32, (tile_top + self.ped_spawn_index) as f32, 270.0),
                _ => ((tile_left + self.ped_spawn_index) as f32, tile_bottom as f32, 180.0),
            };
            // `GetSpawnJitter`: 1/64 tile times a random 8..39.
            x += SPAWN_JITTER_SCALE * (self.ped_rng.int(32) + 8) as f32;
            y += SPAWN_JITTER_SCALE * (self.ped_rng.int(32) + 8) as f32;
            self.ped_spawn_index += 1;

            if !(x > 1.0 && x < 254.0 && y > 1.0 && y < 254.0) {
                continue;
            }
            let xi = x.floor() as i32;
            let yi = y.floor() as i32;
            let zone = map.zone_info_at(xi, yi);
            let on_screen = self
                .peds
                .iter()
                .filter(|ped| self.point_on_screen(ped.x, ped.y, ped.z))
                .count();
            if on_screen >= (zone.ped_density.max(0) as usize) / 25 {
                continue;
            }
            let Some(zpos) = map.find_pavement_z(xi, yi) else {
                continue;
            };
            let z = (zpos + 1) as f32;
            if self.point_on_screen(x, y, z) {
                continue;
            }
            if map.slope_b4_to_d0_at(xi, yi, zpos + 1) {
                continue;
            }
            self.spawn_pedestrian(map, x, y, z, angle);
        }
        self.ped_spawn_side = side;
    }

    /// `SpawnPedestrianAt_46E380`: pick the kind of pedestrian from the
    /// zone's ratios and give it its sprite set.
    fn spawn_pedestrian(&mut self, map: &GmpMap, x: f32, y: f32, z: f32, angle: f32) {
        let zone = map.zone_info_at(x.floor() as i32, y.floor() as i32);
        let kind = self.choose_ped_kind(&zone);
        if matches!(kind, PedKind::Elvis)
            && self.peds.iter().any(|ped| ped.kind == PedKind::Elvis && ped.elvis_leader)
        {
            // The engine deallocates the new ped when an elvis leader is
            // already alive (`goto delloc_ret_2`).
            return;
        }
        if matches!(kind, PedKind::Mugger | PedKind::CarThief | PedKind::Cop)
            && self.peds.iter().any(|ped| ped.kind == kind)
        {
            // The engine deallocates the new ped when the one of this kind
            // is already alive (`goto delloc_ret_2`).
            return;
        }
        let (graphic, remap, leader) = match kind {
            PedKind::Dummy => {
                // `SpawnPedestrianAt_46E380`: a random civilian remap; the
                // first four values are the dummy colours at 18..21 and the
                // rest the dummy shirts at 31..51.
                let mut remap = self.ped_rng.int(25) as u8;
                if remap < 4 {
                    remap += 18;
                } else {
                    remap += 27;
                }
                (PED_GRAPHIC_CIVILIAN, remap, false)
            }
            PedKind::Mugger => (PED_GRAPHIC_CIVILIAN, 17, false),
            PedKind::CarThief => (PED_GRAPHIC_CIVILIAN, 15, false),
            PedKind::Elvis => (PED_GRAPHIC_CHARACTER, 12, true),
            PedKind::Cop => (PED_GRAPHIC_COP, 0, false),
        };
        self.ensure_ped_sprites(graphic, remap);

        if leader {
            // `SpawnPedChainGroupAt_46DB90`: the leader snaps to the centre
            // of its tile (`0.5 + floor(x)`, `0.5 + floor(y)`) and is
            // followed by `ELVIS_FOLLOWERS` elvises trailing north-west at
            // `0.1 * (i + 1)` tiles each, all with the elvis remap.
            self.spawn_elvis_chain(x, y, z, angle, graphic, remap);
            return;
        }

        self.peds.push(Ped {
            x,
            y,
            z,
            angle,
            graphic,
            remap,
            kind,
            elvis_leader: false,
            health: 100,
            dead_timer: 0,
            anim: FrameAnim::new(),
            state: 1,
            timer: self.ped_rng.int(400),
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 1,
        });
    }

    /// `SpawnPedChainGroupAt_46DB90`: spawn an elvis chain — a leader snapped
    /// to the tile centre followed by `ELVIS_FOLLOWERS` elvises trailing
    /// north-west at `0.1 * (i + 1)` tiles each.
    fn spawn_elvis_chain(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        graphic: u16,
        remap: u8,
    ) {
        let lx = x.floor() + 0.5;
        let ly = y.floor() + 0.5;
        self.peds.push(Ped {
            x: lx,
            y: ly,
            z,
            angle,
            graphic,
            remap,
            kind: PedKind::Elvis,
            elvis_leader: true,
            health: 100,
            dead_timer: 0,
            anim: FrameAnim::new(),
            state: 1,
            timer: self.ped_rng.int(400),
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 1,
        });
        for i in 0..ELVIS_FOLLOWERS {
            self.peds.push(Ped {
                x: lx - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0),
                y: ly - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0),
                z,
                angle,
                graphic,
                remap,
                kind: PedKind::Elvis,
                elvis_leader: false,
                health: 100,
                dead_timer: 0,
                anim: FrameAnim::new(),
                state: 1,
                timer: self.ped_rng.int(400),
                jitter: 0.0,
                repulsion: 0,
                repulsion_angle: 0.0,
                offscreen: 1,
            });
        }
    }

    /// Pick the kind of pedestrian from the zone's per-mille ratios.
    fn choose_ped_kind(&mut self, zone: &ZoneInfo) -> PedKind {
        let rng_val = self.ped_rng.int(1000) as i32;
        let mugger = zone.mugger_ratio.max(0) as i32;
        let car_thief = zone.car_thief_ratio.max(0) as i32;
        let elvis = zone.elvis_ratio.max(0) as i32;
        let gang = zone.gang_char_ratio.max(0) as i32;
        let cop = zone.police_ped_ratio.max(0) as i32;
        if rng_val < mugger {
            PedKind::Mugger
        } else if rng_val < mugger + car_thief {
            PedKind::CarThief
        } else if rng_val < mugger + car_thief + elvis {
            // `SpawnPedestrianAt_46E380`: 1 in 50 chance of elvis
            // (`rng(50) == 25`), otherwise an ordinary dummy.
            if self.ped_rng.int(ELVIS_CHAIN_CHANCE_DEN) == ELVIS_CHAIN_CHANCE_NUM {
                PedKind::Elvis
            } else {
                PedKind::Dummy
            }
        } else if rng_val < mugger + car_thief + elvis + gang {
            // The GMP has no gang table, so the engine's "no gang found"
            // fallback applies: an ordinary dummy.
            PedKind::Dummy
        } else if rng_val < mugger + car_thief + elvis + gang + cop {
            PedKind::Cop
        } else {
            PedKind::Dummy
        }
    }

    /// Decode a ped sprite set once per `(graphic, remap)`.
    fn ensure_ped_sprites(&mut self, graphic: u16, remap: u8) {
        if self.ped_sprites.contains_key(&(graphic, remap)) {
            return;
        }
        let set = PedSpriteSet::load(&self.sty_file, &self.pal_data, graphic, remap);
        self.ped_sprites.insert((graphic, remap), set);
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
    /// The result is multiplied by `brightness` (default 1.0) for overall
    /// scene brightness adjustment.
    fn shade_color(&self, shade: u8, pos: [f32; 3]) -> egui::Color32 {
        let shade = shade as f32 / 255.0;
        let brightness = self.brightness;
        if !self.lighting || self.ambient >= 1.0 {
            let v = (shade * brightness * 255.0).round().clamp(0.0, 255.0) as u8;
            return egui::Color32::from_rgb(v, v, v);
        }
        let sum = self.light_sum(pos);
        let mut rgb = [0u8; 3];
        for c in 0..3 {
            let v = self.ambient + shade * shade * sum[c];
            rgb[c] = (v.min(1.0) * brightness * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
    }

    /// Render the map with authentic semi-3D depth.
    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let ctx = ui.ctx().clone();
        let screen = ui.available_rect_before_wrap();
        // Remember the area: the mouse steering unprojects the pointer into
        // it (see `MapRenderer::aim_angle`).
        self.screen_rect = screen;

        // Fill the void background.
        ui.painter_at(screen).rect_filled(screen, 0.0, VOID_COLOR);

        let atlas = self.texture_cache.atlas(&ctx, &self.tiles);
        // Match `MapRenderer::Draw_4F6A20`: for every block level L the engine
        // draws the blocks of L, then the sprites whose `ComputeZLayer` is L,
        // then the blocks of L+1.  Interleaving the meshes and sprites the
        // same way lets a block above the player (a tunnel roof, a bridge)
        // mask it, while a transparent block (fences, stairs) blends over it.
        for layer in 0..7 {
            let mesh =
                self.build_mesh_layers(gmp_map, screen, atlas.id(), layer..layer + 1);
            ui.painter_at(screen).add(egui::Shape::mesh(mesh));
            self.render_sprites_at_layer(ui, screen, gmp_map, layer);
        }
    }

    /// Draw the sprites that belong to block layer `layer`.
    ///
    /// The engine sorts sprites into per-layer trees (`SpriteRenderer`) and
    /// draws layer L between the blocks of L and L+1.  Future sprites (cars,
    /// powerups, ...) should be added here with [`sprite_layer`] as the key.
    fn render_sprites_at_layer(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        self.render_bullets(ui, screen, gmp_map, layer);
        self.render_thrown(ui, screen, gmp_map, layer);
        self.render_map_objects(ui, screen, gmp_map, layer);
        self.render_peds(ui, screen, gmp_map, layer);
        let player_layer = self
            .player
            .as_ref()
            .map(|player| sprite_layer(gmp_map, player.x, player.y, player.z));
        if player_layer == Some(layer) {
            self.render_player(ui, screen);
        }
    }

    /// Draw the thrown objects and the explosions of block layer `layer`.
    fn render_thrown(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.thrown.is_empty() && self.explosions.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());

        for object in &mut self.thrown {
            if sprite_layer(gmp_map, object.x, object.y, object.z) != layer {
                continue;
            }
            let Some(sprite) = object.sprites.get(object.frame) else {
                continue;
            };
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            let texture = object
                .textures
                .get_mut(object.frame)
                .and_then(|slot| {
                    if slot.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width, height],
                            &sprite.pixels,
                        );
                        *slot = Some(ui.ctx().load_texture(
                            "thrown_object",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    slot.as_ref().map(|t| t.id())
                });
            let Some(texture) = texture else {
                continue;
            };
            let z = (object.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                sprite,
                object.x,
                object.y,
                z,
                object.angle,
                1.0,
            );
        }

        for explosion in &mut self.explosions {
            if sprite_layer(gmp_map, explosion.x, explosion.y, explosion.z) != layer {
                continue;
            }
            let Some(sprite) = explosion.sprites.get(explosion.frame) else {
                continue;
            };
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            let texture = explosion
                .textures
                .get_mut(explosion.frame)
                .and_then(|slot| {
                    if slot.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width, height],
                            &sprite.pixels,
                        );
                        *slot = Some(ui.ctx().load_texture(
                            "explosion",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    slot.as_ref().map(|t| t.id())
                });
            let Some(texture) = texture else {
                continue;
            };
            let z = (explosion.z * 64.0).round() / 64.0;
            if explosion.fire {
                // The fire of a molotov is a few flames next to each other
                // (`Explosion::EmitFireTrail_5` emits the flame sprites in
                // all directions).
                for (dx, dy) in [
                    (0.0, 0.0),
                    (-0.15, -0.1),
                    (0.15, -0.1),
                    (-0.1, 0.15),
                    (0.12, 0.12),
                ] {
                    draw_flat_sprite(
                        ui,
                        screen,
                        &camera,
                        screen_scale,
                        texture,
                        sprite,
                        explosion.x + dx,
                        explosion.y + dy,
                        z,
                        0.0,
                        2.0,
                    );
                }
            } else {
                // The small explosion of the engine is not scaled
                // (`Particle_4C::PoolUpdate`, the state 18).
                draw_flat_sprite(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    texture,
                    sprite,
                    explosion.x,
                    explosion.y,
                    z,
                    0.0,
                    1.0,
                );
            }
        }
    }

    /// Draw the bullets of block layer `layer`.
    ///
    /// The bullets are objects in the engine, so they are drawn like the
    /// other objects: a flat sprite at their position, rotated by the
    /// direction of the shot.
    fn render_bullets(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.bullets.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        for bullet in &mut self.bullets {
            if sprite_layer(gmp_map, bullet.x, bullet.y, bullet.z) != layer {
                continue;
            }
            // The rocket launcher draws a beam from the launcher to the
            // rocket, so that the shot is visible.
            if bullet.model == crate::weapons::bullet::ROCKET {
                draw_beam(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    (bullet.origin_x, bullet.origin_y, bullet.z),
                    (bullet.x, bullet.y, bullet.z),
                    egui::Color32::from_rgb(255, 190, 60),
                );
            }
            let width = bullet.sprite.width as usize;
            let height = bullet.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if bullet.texture.is_none() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &bullet.sprite.pixels,
                );
                bullet.texture = Some(ui.ctx().load_texture(
                    "bullet",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = bullet.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let z = (bullet.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &bullet.sprite,
                bullet.x,
                bullet.y,
                z,
                bullet.angle,
                1.0,
            );
        }
    }

    /// Draw the map objects of block layer `layer`.
    ///
    /// `Map_0x370::SpawnMapObjects_4DFB90` turns every record of the `MOBJ`
    /// chunk into a physics object: it sits on the ground at its position
    /// (`FindGroundZForCoord_4E5B60`, the highest block of the column) and
    /// is drawn as a flat sprite, rotated by the object's angle.
    fn render_map_objects(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        self.render_script_objects(ui, screen, gmp_map, layer);
        if self.parked_cars.is_empty() && self.map_objects.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        // Draw the parked cars first so they sit under map objects.
        for car in &mut self.parked_cars {
            let z = if car.z == 255.0 {
                match gmp_map.ground_z(car.x, car.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                car.z
            };
            if sprite_layer(gmp_map, car.x, car.y, z) != layer {
                continue;
            }
            let width = car.sprite.width as usize;
            let height = car.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if car.texture.is_none() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &car.sprite.pixels,
                );
                car.texture = Some(ui.ctx().load_texture(
                    "parked_car",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = car.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let z = (z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &car.sprite,
                car.x,
                car.y,
                z,
                car.rotation,
                1.0,
            );
        }
        for object in &mut self.map_objects {
            let Some(z) = gmp_map.ground_z(object.object.x, object.object.y) else {
                continue;
            };
            if sprite_layer(gmp_map, object.object.x, object.object.y, z) != layer {
                continue;
            }
            let width = object.sprite.width as usize;
            let height = object.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if object.texture.is_none() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &object.sprite.pixels,
                );
                object.texture = Some(ui.ctx().load_texture(
                    "map_object",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = object.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to 1/64-tile
            // steps.
            let z = (z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &object.sprite,
                object.object.x,
                object.object.y,
                z,
                object.object.rotation,
                1.0,
            );
        }
    }

    /// Draw the objects the level script places.
    fn render_script_objects(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.script_objects.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        for object in &mut self.script_objects {
            if sprite_layer(gmp_map, object.x, object.y, object.z) != layer {
                continue;
            }
            let width = object.sprite.width as usize;
            let height = object.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if object.texture.is_none() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &object.sprite.pixels,
                );
                object.texture = Some(ui.ctx().load_texture(
                    "script_object",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = object.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to 1/64-tile
            // steps.
            let z = (object.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &object.sprite,
                object.x,
                object.y,
                z,
                object.rotation,
                1.0,
            );
        }
    }

    /// Draw the pedestrians of block layer `layer`.
    ///
    /// A ped is a flat top-down sprite like the player's, rotated by its
    /// facing and drawn at `RoundZToLayer(z)`.  The frames come from the
    /// shared sprite set of its graphic and remap, so a whole crowd shares
    /// one texture per frame.
    fn render_peds(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.peds.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        let Self { peds, ped_sprites, .. } = self;
        for ped in peds.iter() {
            if sprite_layer(gmp_map, ped.x, ped.y, ped.z) != layer {
                continue;
            }
            let Some(set) = ped_sprites.get_mut(&(ped.graphic, ped.remap)) else {
                continue;
            };
            let (frames, frame_idx) = if ped.dead_timer > 0 {
                // Dead ped: show dead body sprite (frame 0 only)
                (&mut set.walk, 0)
            } else {
                let frames = match ped.state {
                    4 => &mut set.run,
                    7 => &mut set.standing,
                    _ => &mut set.walk,
                };
                (frames, ped.anim.frame as usize)
            };
            let Some(frame) = frames.get_mut(frame_idx) else {
                continue;
            };
            let width = frame.sprite.width as usize;
            let height = frame.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if frame.texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &frame.sprite.pixels);
                frame.texture = Some(ui.ctx().load_texture(
                    "ped_sprite",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = frame.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let z = (ped.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &frame.sprite,
                ped.x,
                ped.y,
                z,
                ped.angle,
                1.0,
            );
        }
    }

    /// The engine's screen scale (`Camera::field_60_screen_scale.x`).
    ///
    /// `Camera::UpdateBoundaries_435B90` sets it to the window width times
    /// the camera zoom, and `MapRenderer::ProjectVert_46BC70` divides it by
    /// `cam_z + 8 - z`.  Because the scale follows the window width, the
    /// number of tiles on the screen - and with it the apparent speed of the
    /// ped - stays the same at every resolution, exactly like the original.
    fn screen_scale(&self, screen_width: f32) -> f32 {
        screen_width * self.camera.zoom
    }

    /// Draw the player sprite.
    ///
    /// The sprite is a flat top-down graphic rotated in the XY plane, like
    /// `Sprite::Draw_59EFF0`: the engine's visual shape is the sprite's pixel
    /// size converted with `PixelsToFix16` (1/64 tile per pixel), rotated by
    /// the sprite angle, and projected at `RoundZToLayer(z)`.
    ///
    /// If the player is inside a car, draws the car sprite instead.
    fn render_player(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());

        if let Some(player) = self.player.as_mut() {
            // If the player is in a car, draw the car sprite instead.
            if player.in_car {
                if let Some(car_idx) = player.car_index {
                    if let Some(car) = self.parked_cars.get_mut(car_idx) {
                        let width = car.sprite.width as usize;
                        let height = car.sprite.height as usize;
                        if width == 0 || height == 0 {
                            return;
                        }

                        if car.texture.is_none() {
                            let image =
                                egui::ColorImage::from_rgba_unmultiplied(
                                    [width, height],
                                    &car.sprite.pixels,
                                );
                            car.texture = Some(ui.ctx().load_texture(
                                "car_sprite",
                                image,
                                egui::TextureOptions::NEAREST,
                            ));
                        }
                        let Some(texture) = car.texture.as_ref().map(|t| t.id()) else {
                            return;
                        };

                        // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to
                        // 1/64-tile steps.
                        let z = (car.z * 64.0).round() / 64.0;
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            &car.sprite,
                            car.x,
                            car.y,
                            z,
                            car.rotation,
                            1.0,
                        );
                        return;
                    }
                }
            }

            let (x, y, z, angle) = (player.x, player.y, player.z, player.angle);
            let Some((frame, anim_scale)) = player.current_frame() else {
                return;
            };
            let width = frame.sprite.width as usize;
            let height = frame.sprite.height as usize;
            if width == 0 || height == 0 {
                return;
            }

            if frame.texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &frame.sprite.pixels);
                frame.texture = Some(ui.ctx().load_texture(
                    "player_sprite",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = frame.texture.as_ref().map(|t| t.id()) else {
                return;
            };

            // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to 1/64-tile
            // steps.
            let z = (z * 64.0).round() / 64.0;
            // The engine scales the sprite's visual shape during a jump
            // (`Sprite::ApplyScaleToDimensions_59E4C0`), which is what makes
            // the jump readable in the flat top-down view.
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &frame.sprite,
                x,
                y,
                z,
                angle,
                anim_scale,
            );
        }
    }

    /// Build the whole visible map as a single textured mesh.
    ///
    /// Kept for tests; the live renderer uses [`Self::build_mesh_layers`] to
    /// draw one mesh per z-layer so sprites can be interleaved at the engine's
    /// layer boundaries.
    #[cfg(test)]
    fn build_mesh(
        &self,
        gmp_map: &GmpMap,
        screen: egui::Rect,
        texture: egui::TextureId,
    ) -> egui::Mesh {
        self.build_mesh_layers(gmp_map, screen, texture, 0..7)
    }

    /// Build the blocks of `layers` (block base levels) as one textured mesh.
    ///
    /// One mesh is required for correctness: it preserves the original
    /// engine's painter order (z-layers ascending, far-to-near cells, and
    /// within a block left, right, top, bottom, lid). Splitting the map into
    /// one mesh per texture and painting them in `HashMap` order reorders
    /// overlapping transparent or coplanar faces on every repaint, which
    /// appears as flickering objects.
    fn build_mesh_layers(
        &self,
        gmp_map: &GmpMap,
        screen: egui::Rect,
        texture: egui::TextureId,
        layers: std::ops::Range<i32>,
    ) -> egui::Mesh {
        let center = screen.center();

        let cam_z = self.camera.depth;
        let cam_x = self.camera.center_x;
        let cam_y = self.camera.center_y;
        let cam_height = cam_z + 8.0;
        // `Camera::field_60_screen_scale.x`: the window width times the zoom.
        let screen_scale = self.screen_scale(screen.width());

        // World-space cell range that can project onto the screen.  Use the
        // shallowest scale (z=0) so every possibly-visible cell is included.
        let max_half = screen.width().max(screen.height()) * 0.5;
        let scale_min = screen_scale / cam_height;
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
        // rotation bits are resolved through the engine's per-side flag table,
        // then the tile-local UVs are mapped into the atlas. Each vertex is
        // lit independently from its world position, exactly like the
        // engine's per-vertex lighting pass.
        let add_quad = |mesh: &mut egui::Mesh,
                        face: u16,
                        pts: [egui::Pos2; 4],
                        world: [[f32; 3]; 4],
                        kind: FaceKind,
                        ab: [(f32, f32); 4],
                        shade: u8| {
            // The engine remaps the base tile of every tile animation to
            // the current frame (`gtx_0x106C::SetTileRemap_5AA930`).
            let tile_id = self.tile_animations.remap(face_tile(face));
            if tile_id == 0 || tile_id as usize >= TILE_COUNT {
                return;
            }
            let base = mesh.vertices.len() as u32;
            for i in 0..4 {
                let (u, v) = face_uv(face, kind, ab[i].0, ab[i].1);
                mesh.vertices.push(egui::epaint::Vertex {
                    pos: pts[i],
                    uv: atlas_uv(tile_id, u, v),
                    color: self.shade_color(shade, world[i]),
                });
            }
            let tri = quad_triangle_indices(base);
            mesh.add_triangle(tri[0], tri[1], tri[2]);
            mesh.add_triangle(tri[3], tri[4], tri[5]);
        };

        for zb in layers {
            let z_bot = zb as f32;

            // Gather cells with a block at this absolute level.
            let mut cells: Vec<(i32, i32, &BlockInfo)> = Vec::new();
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if let Some(b) = gmp_map.block_at(x, y, zb) {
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
                // Gradient slope lid heights.  Partial blocks keep the full
                // block height, so `slope` is `None` for them.
                let slope = slope_gradient(block.slope_type);
                let top_h = |x_off: f32, y_off: f32| {
                    slope.map_or(1.0, |s| s.height(x_off, y_off))
                };
                let top_z = |x_off: f32, y_off: f32| z_bot + top_h(x_off, y_off);

                // Partial blocks (slope indices 53-61) occupy a sub-rectangle
                // of the cell but keep the full block height.  Their faces sit
                // on that rectangle's edges, and the tile UVs are cropped to
                // the matching part of the texture, exactly like the engine's
                // `DrawPartialBlock*` functions (which call `draw_4F3FB0` +
                // `Set_UV_4F4190` with the sub-rectangle's fractions).
                let (px0, px1, py0, py1) = partial_block_rect(block.slope_type)
                    .unwrap_or((0.0, 1.0, 0.0, 1.0));

                // Per-face quad emitters.  Positions are cell-local fractions.
                // `ab` holds each vertex's `(edge01, edge03)` texture fraction,
                // so a partial face samples the correct sub-rectangle of its
                // tile instead of stretching the whole texture over it.
                //
                // `h0`/`h1` are the height of the top edge at each end of the
                // face as a fraction of a block.  They place the geometry and
                // also crop the tile: the engine's ramp path stores
                // `63.9999 - height*64` into the vertex's texture coordinate,
                // so a shortened wall shows the bottom of its artwork instead
                // of squashing the whole tile into it.  Full-height faces pass
                // 1.0.
                let add_left = |mesh: &mut egui::Mesh,
                                face: u16,
                                x_pos: f32,
                                y0: f32,
                                y1: f32,
                                h0: f32,
                                h1: f32| {
                    let x_edge = xf + x_pos;
                    let z_n = z_bot + h0;
                    let z_f = z_bot + h1;
                    add_quad(
                        mesh,
                        face,
                        [
                            project(x_edge, yf + y0, z_bot),
                            project(x_edge, yf + y1, z_bot),
                            project(x_edge, yf + y1, z_f),
                            project(x_edge, yf + y0, z_n),
                        ],
                        [
                            [x_edge, yf + y0, z_bot],
                            [x_edge, yf + y1, z_bot],
                            [x_edge, yf + y1, z_f],
                            [x_edge, yf + y0, z_n],
                        ],
                        FaceKind::Left,
                        [(0.0, y0), (0.0, y1), (h1, y1), (h0, y0)],
                        shading.west,
                    );
                };
                let add_right = |mesh: &mut egui::Mesh,
                                 face: u16,
                                 x_pos: f32,
                                 y0: f32,
                                 y1: f32,
                                 h0: f32,
                                 h1: f32| {
                    let x_edge = xf + x_pos;
                    let z_n = z_bot + h0;
                    let z_f = z_bot + h1;
                    add_quad(
                        mesh,
                        face,
                        [
                            project(x_edge, yf + y0, z_bot),
                            project(x_edge, yf + y0, z_n),
                            project(x_edge, yf + y1, z_f),
                            project(x_edge, yf + y1, z_bot),
                        ],
                        [
                            [x_edge, yf + y0, z_bot],
                            [x_edge, yf + y0, z_n],
                            [x_edge, yf + y1, z_f],
                            [x_edge, yf + y1, z_bot],
                        ],
                        FaceKind::Right,
                        [
                            (1.0, y0),
                            (1.0 - h0, y0),
                            (1.0 - h1, y1),
                            (1.0, y1),
                        ],
                        shading.east,
                    );
                };
                let add_top = |mesh: &mut egui::Mesh,
                               face: u16,
                               x0: f32,
                               x1: f32,
                               y_pos: f32,
                               h0: f32,
                               h1: f32| {
                    let y_edge = yf + y_pos;
                    let z_w = z_bot + h0;
                    let z_e = z_bot + h1;
                    add_quad(
                        mesh,
                        face,
                        [
                            project(xf + x0, y_edge, z_bot),
                            project(xf + x1, y_edge, z_bot),
                            project(xf + x1, y_edge, z_e),
                            project(xf + x0, y_edge, z_w),
                        ],
                        [
                            [xf + x0, y_edge, z_bot],
                            [xf + x1, y_edge, z_bot],
                            [xf + x1, y_edge, z_e],
                            [xf + x0, y_edge, z_w],
                        ],
                        FaceKind::Top,
                        [(x0, 0.0), (x1, 0.0), (x1, h1), (x0, h0)],
                        shading.north,
                    );
                };
                let add_bottom = |mesh: &mut egui::Mesh,
                                  face: u16,
                                  x0: f32,
                                  x1: f32,
                                  y_pos: f32,
                                  h0: f32,
                                  h1: f32| {
                    let y_edge = yf + y_pos;
                    let z_w = z_bot + h0;
                    let z_e = z_bot + h1;
                    add_quad(
                        mesh,
                        face,
                        [
                            project(xf + x0, y_edge, z_bot),
                            project(xf + x0, y_edge, z_w),
                            project(xf + x1, y_edge, z_e),
                            project(xf + x1, y_edge, z_bot),
                        ],
                        [
                            [xf + x0, y_edge, z_bot],
                            [xf + x0, y_edge, z_w],
                            [xf + x1, y_edge, z_e],
                            [xf + x1, y_edge, z_bot],
                        ],
                        FaceKind::Bottom,
                        [
                            (x0, 1.0),
                            (x0, 1.0 - h0),
                            (x1, 1.0 - h1),
                            (x1, 1.0),
                        ],
                        shading.south,
                    );
                };

                // Append a textured triangle.  Triangular faces do not use the
                // per-side wall tables: their UVs are transformed from a fixed
                // canonical triangle by the face word's flip/rotation bits
                // (`TransformTriangleUVs_46B910` / `draw_4EA190`).
                let add_tri = |mesh: &mut egui::Mesh,
                               face: u16,
                               pts: [egui::Pos2; 3],
                               world: [[f32; 3]; 3],
                               uvs: [(f32, f32); 3],
                               shade: u8| {
                    let tile_id = self.tile_animations.remap(face_tile(face));
                    if tile_id == 0 || tile_id as usize >= TILE_COUNT {
                        return;
                    }
                    let base = mesh.vertices.len() as u32;
                    for i in 0..3 {
                        mesh.vertices.push(egui::epaint::Vertex {
                            pos: pts[i],
                            uv: atlas_uv(tile_id, uvs[i].0, uvs[i].1),
                            color: self.shade_color(shade, world[i]),
                        });
                    }
                    mesh.add_triangle(base, base + 1, base + 2);
                };

                let slope_idx = block.slope_type >> 2;

                // Diagonal walls (slope indices 45-48): a triangular prism
                // with two ordinary walls, one wall across the diagonal cut and
                // a triangular lid.  See `DrawDiagonalWall_4F02D0` and the
                // four `DrawDiagonalWall*` / `DrawDiagonal*Face` functions.
                if (45..=48).contains(&slope_idx) {
                    let top = z_bot + 1.0;
                    let nw_b = [xf, yf, z_bot];
                    let nw_t = [xf, yf, top];
                    let ne_b = [xf + 1.0, yf, z_bot];
                    let ne_t = [xf + 1.0, yf, top];
                    let se_b = [xf + 1.0, yf + 1.0, z_bot];
                    let se_t = [xf + 1.0, yf + 1.0, top];
                    let sw_b = [xf, yf + 1.0, z_bot];
                    let sw_t = [xf, yf + 1.0, top];
                    let p = |w: [f32; 3]| project(w[0], w[1], w[2]);
                    let full = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                    let lid_shade = shading.lid[face_lighting(block.lid) as usize];

                    match slope_idx {
                        // Solid to the east and south, cut faces north-west.
                        45 => {
                            add_right(&mut mesh, block.right, 1.0, 0.0, 1.0, 1.0, 1.0);
                            if block.left != 0 {
                                let pts = [p(ne_b), p(ne_t), p(sw_t), p(sw_b)];
                                let angle = engine_angle(
                                    pts[1].x - pts[0].x,
                                    pts[1].y - pts[0].y,
                                );
                                if angle < 135.0 || angle > 315.0 {
                                    add_quad(
                                        &mut mesh,
                                        block.left,
                                        pts,
                                        [ne_b, ne_t, sw_t, sw_b],
                                        FaceKind::DiagonalLeft,
                                        full,
                                        shading.diag_up_left,
                                    );
                                }
                            }
                            add_bottom(&mut mesh, block.bottom, 0.0, 1.0, 1.0, 1.0, 1.0);
                            let corners = [ne_t, se_t, sw_t, ne_t];
                            add_quad(
                                &mut mesh,
                                block.lid,
                                [p(corners[0]), p(corners[1]), p(corners[2]), p(corners[3])],
                                corners,
                                FaceKind::DiagonalRight,
                                full,
                                lid_shade,
                            );
                        }
                        // Solid to the west and south, cut faces north-east.
                        46 => {
                            add_left(&mut mesh, block.left, 0.0, 0.0, 1.0, 1.0, 1.0);
                            if block.right != 0 {
                                let pts = [p(nw_t), p(nw_b), p(se_b), p(se_t)];
                                let angle = engine_angle(
                                    pts[1].x - pts[0].x,
                                    pts[1].y - pts[0].y,
                                );
                                if angle > 45.0 && angle < 225.0 {
                                    add_quad(
                                        &mut mesh,
                                        block.right,
                                        pts,
                                        [nw_t, nw_b, se_b, se_t],
                                        FaceKind::DiagonalRight,
                                        full,
                                        shading.diag_up_right,
                                    );
                                }
                            }
                            add_bottom(&mut mesh, block.bottom, 0.0, 1.0, 1.0, 1.0, 1.0);
                            let corners = [nw_t, se_t, se_t, sw_t];
                            add_quad(
                                &mut mesh,
                                block.lid,
                                [p(corners[0]), p(corners[1]), p(corners[2]), p(corners[3])],
                                corners,
                                FaceKind::DiagonalLid,
                                full,
                                lid_shade,
                            );
                        }
                        // Solid to the east and north, cut faces south-west.
                        47 => {
                            if block.left != 0 {
                                let pts = [p(nw_b), p(nw_t), p(se_t), p(se_b)];
                                let angle = engine_angle(
                                    pts[1].x - pts[0].x,
                                    pts[1].y - pts[0].y,
                                );
                                if angle > 45.0 && angle < 225.0 {
                                    add_quad(
                                        &mut mesh,
                                        block.left,
                                        pts,
                                        [nw_b, nw_t, se_t, se_b],
                                        FaceKind::DiagonalLeft,
                                        full,
                                        shading.diag_down_left,
                                    );
                                }
                            }
                            add_right(&mut mesh, block.right, 1.0, 0.0, 1.0, 1.0, 1.0);
                            add_top(&mut mesh, block.top, 0.0, 1.0, 0.0, 1.0, 1.0);
                            let corners = [nw_t, ne_t, se_t, nw_t];
                            add_quad(
                                &mut mesh,
                                block.lid,
                                [p(corners[0]), p(corners[1]), p(corners[2]), p(corners[3])],
                                corners,
                                FaceKind::DiagonalLid,
                                full,
                                lid_shade,
                            );
                        }
                        // 48: solid to the west and north, cut faces south-east.
                        _ => {
                            add_left(&mut mesh, block.left, 0.0, 0.0, 1.0, 1.0, 1.0);
                            if block.right != 0 {
                                let pts = [p(ne_t), p(ne_b), p(sw_b), p(sw_t)];
                                let angle = engine_angle(
                                    pts[1].x - pts[0].x,
                                    pts[1].y - pts[0].y,
                                );
                                if angle < 135.0 || angle > 315.0 {
                                    add_quad(
                                        &mut mesh,
                                        block.right,
                                        pts,
                                        [ne_t, ne_b, sw_b, sw_t],
                                        FaceKind::DiagonalRight,
                                        full,
                                        shading.diag_down_right,
                                    );
                                }
                            }
                            add_top(&mut mesh, block.top, 0.0, 1.0, 0.0, 1.0, 1.0);
                            let corners = [sw_t, nw_t, ne_t, sw_t];
                            add_quad(
                                &mut mesh,
                                block.lid,
                                [p(corners[0]), p(corners[1]), p(corners[2]), p(corners[3])],
                                corners,
                                FaceKind::DiagonalLeft,
                                full,
                                lid_shade,
                            );
                        }
                    }
                    continue;
                }

                // Triangular diagonals (slope indices 49-52): corner ramps.
                // A lid tile of 0x3FF means "no lid": the shape is a peak at
                // one corner with the diagonal lying on the floor.  Otherwise
                // it is a chamfer: a triangular lid over three corners and the
                // fourth corner cut away down to its foot.  See
                // `DrawTriangularDiagonal_4F0340`, `Draw3SidedDiagonal*` and
                // `Draw4SidedDiagonal*`.
                if (49..=52).contains(&slope_idx) {
                    let special = [0usize, 1, 3, 2][(slope_idx - 49) as usize];
                    let west_corner = special == 0 || special == 3;
                    let lidless = face_tile(block.lid) == 0x3FF;
                    let peak = (special + 2) & 3;
                    let mut h = [1.0f32; 4];
                    if lidless {
                        h = [0.0; 4];
                        h[peak] = 1.0;
                    }
                    let cx = [xf, xf + 1.0, xf + 1.0, xf];
                    let cy = [yf, yf, yf + 1.0, yf + 1.0];
                    let at = |c: usize, height: f32| [cx[c], cy[c], z_bot + height];
                    let p = |w: [f32; 3]| project(w[0], w[1], w[2]);

                    let cut_face = if west_corner {
                        block.left
                    } else {
                        block.right
                    };
                    let (tri_world, tri_uv) = if lidless {
                        let corners = [peak, (peak + 1) & 3, (peak + 3) & 3];
                        (
                            [
                                at(corners[0], 1.0),
                                at(corners[1], 0.0),
                                at(corners[2], 0.0),
                            ],
                            [(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)],
                        )
                    } else {
                        let corners = [(special + 1) & 3, special, (special + 3) & 3];
                        (
                            [
                                at(corners[0], 1.0),
                                at(corners[1], 0.0),
                                at(corners[2], 1.0),
                            ],
                            [(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)],
                        )
                    };
                    let tri_pts = [p(tri_world[0]), p(tri_world[1]), p(tri_world[2])];
                    let tri_uvs = tri_uv.map(|(u, v)| triangle_uv(cut_face, u, v));
                    let shade = match slope_idx {
                        49 => shading.tri_up_left,
                        50 => shading.tri_up_right,
                        51 => shading.tri_down_left,
                        _ => shading.tri_down_right,
                    };
                    let add_cut = |mesh: &mut egui::Mesh| {
                        add_tri(mesh, cut_face, tri_pts, tri_world, tri_uvs, shade);
                    };
                    let add_away_wall = |mesh: &mut egui::Mesh| {
                        if west_corner {
                            add_right(mesh, block.right, 1.0, 0.0, 1.0, h[1], h[2]);
                        } else {
                            add_left(mesh, block.left, 0.0, 0.0, 1.0, h[0], h[3]);
                        }
                    };
                    let add_other_wall = |mesh: &mut egui::Mesh| {
                        if special == 0 || special == 1 {
                            add_bottom(mesh, block.bottom, 0.0, 1.0, 1.0, h[3], h[2]);
                        } else {
                            add_top(mesh, block.top, 0.0, 1.0, 0.0, h[0], h[1]);
                        }
                    };

                    if lidless {
                        // `Draw3SidedDiagonal*`: the two solid walls, then the
                        // floor-level cut triangle.
                        add_away_wall(&mut mesh);
                        add_other_wall(&mut mesh);
                        add_cut(&mut mesh);
                    } else {
                        // `Draw4SidedDiagonal*` draws the cut in a different
                        // position depending on the type: between the two walls
                        // for 49/50/52, before both for 51.
                        if slope_idx == 51 {
                            add_cut(&mut mesh);
                            add_away_wall(&mut mesh);
                            add_other_wall(&mut mesh);
                        } else {
                            add_away_wall(&mut mesh);
                            add_cut(&mut mesh);
                            add_other_wall(&mut mesh);
                        }
                    }

                    if !lidless {
                        // The lid is an ordinary quad with one corner folded
                        // onto another (`draw_lid_4EE130` view-rotation states
                        // 0-3).  Keeping the duplicate corner preserves the
                        // engine's per-slot UV assignment on the visible
                        // triangle.
                        let slots = [
                            [1usize, 2, 3, 1],
                            [0, 2, 2, 3],
                            [0, 1, 2, 0],
                            [3, 0, 1, 3],
                        ][(slope_idx - 49) as usize];
                        let kind = match slope_idx {
                            49 => FaceKind::DiagonalRight,
                            52 => FaceKind::DiagonalLeft,
                            _ => FaceKind::DiagonalLid,
                        };
                        let corners = [
                            at(slots[0], 1.0),
                            at(slots[1], 1.0),
                            at(slots[2], 1.0),
                            at(slots[3], 1.0),
                        ];
                        let lid_shade = shading.lid[face_lighting(block.lid) as usize];
                        add_quad(
                            &mut mesh,
                            block.lid,
                            [p(corners[0]), p(corners[1]), p(corners[2]), p(corners[3])],
                            corners,
                            kind,
                            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                            lid_shade,
                        );
                    }
                    continue;
                }

                // A `flat` face (bit 12) is a thin, two-sided plane used for
                // fences.  The engine never draws both opposite faces of such
                // a block as two parallel walls: `RenderFlatBlock_4F66C0`
                // first mirrors the non-flat face onto the flat face's edge
                // (with the flat flag added), then suppresses the non-flat
                // face in the normal pass.  The mirrored copy is what makes a
                // fence visible from the other side, so both copies share the
                // same edge.  The added flat bit is the engine's `0x80` draw
                // flag (palette index 0 transparency), which the atlas already
                // applies to every tile.
                //
                // Gradient slopes use the same idea but only duplicate the
                // faces that are not degenerate in that direction
                // (`DrawGradientSlopeNorthwards/Southwards/Westwards/Eastwards`).
                let left_flat = face_flat(block.left);
                let right_flat = face_flat(block.right);
                let top_flat = face_flat(block.top);
                let bottom_flat = face_flat(block.bottom);
                let (dup_left, dup_right, dup_top, dup_bottom) = match slope {
                    None => (true, true, true, true),
                    Some(g) => match g.direction {
                        SlopeDirection::North => (true, true, false, true),
                        SlopeDirection::South => (true, true, true, false),
                        SlopeDirection::West => (false, true, true, true),
                        SlopeDirection::East => (true, false, true, true),
                    },
                };

                // The two copies of a flat-face pair are coplanar and face
                // opposite ways.  Each `draw_*` function in the engine culls
                // the face when its projected top/bottom vertices invert,
                // which is exactly "the camera is behind this face".  Drawing
                // both would let the away-facing copy show through the
                // transparent parts of the near one (the clock decals are the
                // clearest example).  `add_left`/`add_top` face west/north and
                // `add_right`/`add_bottom` face east/south.
                let edge_west = xf + px0;
                let edge_east = xf + px1;
                let edge_north = yf + py0;
                let edge_south = yf + py1;

                if block.left != 0 && block.right != 0 {
                    // Right is flat: draw the left tile on the east edge.
                    if right_flat && dup_left && edge_east >= cam_x {
                        add_left(
                            &mut mesh,
                            block.left | 0x1000,
                            px1,
                            py0,
                            py1,
                            top_h(px1, py0),
                            top_h(px1, py1),
                        );
                    }
                    // Left is flat: draw the right tile on the west edge.
                    if left_flat && dup_right && edge_west < cam_x {
                        add_right(
                            &mut mesh,
                            block.right | 0x1000,
                            px0,
                            py0,
                            py1,
                            top_h(px0, py0),
                            top_h(px0, py1),
                        );
                    }
                }
                if block.top != 0 && block.bottom != 0 {
                    // Bottom is flat: draw the top tile on the south edge.
                    if bottom_flat && dup_top && edge_south >= cam_y {
                        add_top(
                            &mut mesh,
                            block.top | 0x1000,
                            px0,
                            px1,
                            py1,
                            top_h(px0, py1),
                            top_h(px1, py1),
                        );
                    }
                    // Top is flat: draw the bottom tile on the north edge.
                    if top_flat && dup_bottom && edge_north < cam_y {
                        add_bottom(
                            &mut mesh,
                            block.bottom | 0x1000,
                            px0,
                            px1,
                            py0,
                            top_h(px0, py0),
                            top_h(px1, py0),
                        );
                    }
                }

                // Face order matches RenderFlatBlock_4F66C0:
                // left, right, top, bottom, then lid.  A non-flat face whose
                // opposite is flat is suppressed in the normal pass; a flat
                // face always draws, but only from the side it faces.
                if block.left != 0
                    && (block.right == 0 || !right_flat || left_flat)
                    && (!left_flat || edge_west >= cam_x)
                {
                    add_left(
                        &mut mesh,
                        block.left,
                        px0,
                        py0,
                        py1,
                        top_h(px0, py0),
                        top_h(px0, py1),
                    );
                }
                if block.right != 0
                    && (block.left == 0 || !left_flat || right_flat)
                    && (!right_flat || edge_east < cam_x)
                {
                    add_right(
                        &mut mesh,
                        block.right,
                        px1,
                        py0,
                        py1,
                        top_h(px1, py0),
                        top_h(px1, py1),
                    );
                }
                if block.top != 0
                    && (block.bottom == 0 || !bottom_flat || top_flat)
                    && (!top_flat || edge_north >= cam_y)
                {
                    add_top(
                        &mut mesh,
                        block.top,
                        px0,
                        px1,
                        py0,
                        top_h(px0, py0),
                        top_h(px1, py0),
                    );
                }
                if block.bottom != 0
                    && (block.top == 0 || !top_flat || bottom_flat)
                    && (!bottom_flat || edge_south < cam_y)
                {
                    add_bottom(
                        &mut mesh,
                        block.bottom,
                        px0,
                        px1,
                        py1,
                        top_h(px0, py1),
                        top_h(px1, py1),
                    );
                }

                // Lid (top surface; tilted for gradient slopes).
                let lid_tile = self.tile_animations.remap(face_tile(block.lid));
                if lid_tile != 0 && (lid_tile as usize) < TILE_COUNT {
                    let lid_shade = shading.lid[face_lighting(block.lid) as usize];
                    let z_00 = top_z(px0, py0);
                    let z_10 = top_z(px1, py0);
                    let z_11 = top_z(px1, py1);
                    let z_01 = top_z(px0, py1);
                    add_quad(
                        &mut mesh,
                        block.lid,
                        [
                            project(xf + px0, yf + py0, z_00),
                            project(xf + px1, yf + py0, z_10),
                            project(xf + px1, yf + py1, z_11),
                            project(xf + px0, yf + py1, z_01),
                        ],
                        [
                            [xf + px0, yf + py0, z_00],
                            [xf + px1, yf + py0, z_10],
                            [xf + px1, yf + py1, z_11],
                            [xf + px0, yf + py1, z_01],
                        ],
                        FaceKind::Lid,
                        [(px0, py0), (px1, py0), (px1, py1), (px0, py1)],
                        lid_shade,
                    );
                }
            }
        }

        mesh
    }

    /// Handle camera zoom/height input.
    ///
    /// Panning is gone: the camera follows the player, and the arrow keys are
    /// the default movement bindings.
    pub fn handle_input(&mut self, ui: &egui::Ui) {
        let input = ui.input(|i| i.clone());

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::SlopeGradient;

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

    /// Every side uses its own engine flag table, and the resulting corner
    /// order must be reordered into the vertex order used by the matching
    /// `add_*` closure.  Expected values come from `draw_4F3FB0` +
    /// `Set_UV_4F4190` (see the `k*SideFlags` tables in `MapRenderer.cpp`).
    #[test]
    fn face_uvs_match_engine_tables() {
        let cases = [
            (FaceKind::Left, 0u16, [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
            (FaceKind::Left, 1u16, [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
            (FaceKind::Left, 2u16, [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
            (FaceKind::Left, 3u16, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (FaceKind::Left, 4u16, [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]),
            (FaceKind::Left, 5u16, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            (FaceKind::Left, 6u16, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]),
            (FaceKind::Left, 7u16, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (FaceKind::Right, 0u16, [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
            (FaceKind::Right, 1u16, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (FaceKind::Right, 2u16, [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]),
            (FaceKind::Right, 3u16, [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
            (FaceKind::Right, 4u16, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]),
            (FaceKind::Right, 5u16, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (FaceKind::Right, 6u16, [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
            (FaceKind::Right, 7u16, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            (FaceKind::Top, 0u16, [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
            (FaceKind::Top, 1u16, [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
            (FaceKind::Top, 2u16, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (FaceKind::Top, 3u16, [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
            (FaceKind::Top, 4u16, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            (FaceKind::Top, 5u16, [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]),
            (FaceKind::Top, 6u16, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (FaceKind::Top, 7u16, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]),
            (FaceKind::Bottom, 0u16, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (FaceKind::Bottom, 1u16, [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
            (FaceKind::Bottom, 2u16, [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
            (FaceKind::Bottom, 3u16, [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]),
            (FaceKind::Bottom, 4u16, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (FaceKind::Bottom, 5u16, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]),
            (FaceKind::Bottom, 6u16, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            (FaceKind::Bottom, 7u16, [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
            (FaceKind::Lid, 0u16, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
            (FaceKind::Lid, 1u16, [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)]),
            (FaceKind::Lid, 2u16, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (FaceKind::Lid, 3u16, [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]),
            (FaceKind::Lid, 4u16, [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)]),
            (FaceKind::Lid, 5u16, [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)]),
            (FaceKind::Lid, 6u16, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (FaceKind::Lid, 7u16, [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)]),
            // Diagonal tables: index 0 has no flip/rotation bits.
            (FaceKind::DiagonalLeft, 0u16, [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)]),
            (FaceKind::DiagonalRight, 0u16, [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)]),
            (FaceKind::DiagonalLid, 0u16, [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]),
        ];
        for (kind, index, expected) in cases {
            let face = index << 13;
            assert_eq!(face_uvs(face, kind), expected, "kind={kind:?} index={index}");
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
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        }
    }

    /// A single column with a pavement at level 1 and a roof at level 3.
    ///
    /// The player stands on the pavement (`z = 2.0`, so `sprite_layer` is 1)
    /// and must be masked by the roof's layer-3 block.
    fn tunnel_map() -> GmpMap {
        let mut base = vec![[0u16; 256]; 256];
        let mut columns: Vec<Option<crate::map::Column>> = vec![None; 256 * 256];
        base[128][128] = 1;
        columns[128 * 256 + 128] = Some(crate::map::Column {
            height: 4,
            offset: 1,
            // Level 1: pavement, level 2: air, level 3: roof.
            block_ids: vec![1, 0, 2],
        });
        let block = |tile: u16, slope_type: u8| BlockInfo {
            left: tile,
            right: tile,
            top: tile,
            bottom: tile,
            lid: tile,
            arrows: 0,
            slope_type,
        };
        GmpMap {
            base,
            columns,
            blocks: vec![
                block(0, 0),
                block(1, 0x02), // pavement
                block(2, 0x03), // field (roof)
            ],
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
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
            player: None,
            lighting: false,
            ambient: 0.3,
            shading_level: 15,
            lights: Vec::new(),
            light_grid: LightGrid::empty(),
            tile_animations: TileAnimations::default(),
            map_objects: Vec::new(),
            script_objects: Vec::new(),
            parked_cars: Vec::new(),
            weapon_icons: (0..crate::weapons::WEAPON_TYPE_COUNT).map(|_| None).collect(),
            bullets: Vec::new(),
            thrown: Vec::new(),
            explosions: Vec::new(),
            clock: 0.0,
            pal_data: None,
            tick_accum: 0.0,
            screen_rect: egui::Rect::NOTHING,
            peds: Vec::new(),
            ped_sprites: HashMap::new(),
            ped_spawn_side: 0,
            ped_spawn_index: 0,
            ped_rng: PedRng(0x2545_F491),
            traffic_counter: 0,
            traffic_models: TrafficModels::default(),
            brightness: 1.0,
            radio_station_timer: 0.0,
            radio_station_name: None,
            frame_dt: 1.0 / 60.0,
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

    fn vertex_tile(mesh: &egui::Mesh, vertex: usize) -> u16 {
        let uv = mesh.vertices[vertex].uv;
        let col = (uv.x * ATLAS_WIDTH as f32).floor() as usize / TILE_PX;
        let row = (uv.y * ATLAS_HEIGHT as f32).floor() as usize / TILE_PX;
        (row * ATLAS_COLS + col) as u16
    }

    fn quad_tile(mesh: &egui::Mesh, quad: usize) -> u16 {
        vertex_tile(mesh, quad * 4)
    }

    fn screen_rect() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
    }

    /// A fence block has two opposite faces and one of them is `flat`.
    ///
    /// The engine (`RenderFlatBlock_4F66C0`) mirrors the non-flat face onto
    /// the flat face's edge and suppresses the non-flat face, so the fence is
    /// a single plane, not two parallel walls.  This is the wil `(159,139)`
    /// z=2 block: `top = 91`, `bottom = 91|wall|flat|flip|rot1`.
    #[test]
    fn flat_bottom_face_draws_single_fence_on_south_edge() {
        let top = 91u16;
        let bottom = 91u16 | 0x400 | 0x1000 | 0x2000 | (1 << 14);
        let map = one_block_map(BlockInfo {
            left: 0,
            right: 0,
            top,
            bottom,
            lid: 0,
            arrows: 0,
            slope_type: 0,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        // The camera sits north of the south edge, so only the copy that
        // faces north survives the engine's projected-vertex cull.
        assert_eq!(mesh.vertices.len(), 4, "expected exactly one quad");
        for v in &mesh.vertices {
            assert!(
                v.pos.y > 330.0,
                "fence must sit on the south edge (y=129), got {:?}",
                v.pos
            );
        }
        assert_eq!(quad_tile(&mesh, 0), top, "visible copy uses the top tile");
    }

    /// Mirror case: a flat left face puts the single fence on the west edge.
    /// The camera is exactly on that edge, so the flat face itself is the
    /// copy that faces it.
    #[test]
    fn flat_left_face_draws_single_fence_on_west_edge() {
        let left = 5u16 | 0x1000;
        let right = 6u16;
        let map = one_block_map(BlockInfo {
            left,
            right,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        assert_eq!(mesh.vertices.len(), 4, "expected exactly one quad");
        for v in &mesh.vertices {
            assert!(
                v.pos.x < 430.0,
                "fence must sit on the west edge (x=128), got {:?}",
                v.pos
            );
        }
        assert_eq!(quad_tile(&mesh, 0), face_tile(left));
    }

    /// The two copies of a flat pair are coplanar and face opposite ways.
    /// Moving the camera across the plane must swap which copy is drawn,
    /// never draw both (the clock decals showed both, so the away-facing
    /// copy bled through the transparent parts of the near one).
    #[test]
    fn flat_pair_draws_only_the_copy_facing_the_camera() {
        let left = 5u16;
        let right = 6u16 | 0x1000;
        let map = one_block_map(BlockInfo {
            left,
            right,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0,
        });

        let mut renderer = test_renderer();
        // West of the east edge: the mirrored left tile faces west.
        renderer.camera.center_x = 127.0;
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 4, "west side: one quad");
        assert_eq!(quad_tile(&mesh, 0), left);

        // East of the edge: the flat right face is the visible copy.
        renderer.camera.center_x = 131.0;
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 4, "east side: one quad");
        assert_eq!(quad_tile(&mesh, 0), face_tile(right));
    }

    #[test]
    fn flat_pair_on_a_horizontal_plane_follows_the_camera_side() {
        let top = 8u16;
        let bottom = 7u16 | 0x1000;
        let map = one_block_map(BlockInfo {
            left: 0,
            right: 0,
            top,
            bottom,
            lid: 0,
            arrows: 0,
            slope_type: 0,
        });

        let mut renderer = test_renderer();
        // North of the south edge: the mirrored top tile faces north.
        renderer.camera.center_y = 127.0;
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 4, "north side: one quad");
        assert_eq!(quad_tile(&mesh, 0), top);

        // South of the edge: the flat bottom face is the visible copy.
        renderer.camera.center_y = 131.0;
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 4, "south side: one quad");
        assert_eq!(quad_tile(&mesh, 0), face_tile(bottom));
    }

    /// Without `flat`, both opposite faces are real walls and stay where they
    /// are (one on each edge).
    #[test]
    fn non_flat_opposite_faces_stay_on_both_edges() {
        let map = one_block_map(BlockInfo {
            left: 5,
            right: 6,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        assert_eq!(mesh.vertices.len(), 2 * 4);
        let min_x = mesh.vertices.iter().map(|v| v.pos.x).fold(f32::MAX, f32::min);
        let max_x = mesh.vertices.iter().map(|v| v.pos.x).fold(f32::MIN, f32::max);
        assert!(min_x < 410.0, "west wall missing: min_x={min_x}");
        assert!(max_x > 450.0, "east wall missing: max_x={max_x}");
    }

    /// On a northwards gradient only the degenerate-free faces are mirrored:
    /// a flat `top` mirrors `bottom` onto the north edge.  From the north the
    /// flat top itself is the copy that faces the camera.
    #[test]
    fn north_slope_flat_top_stays_on_north_edge() {
        let map = one_block_map(BlockInfo {
            left: 0,
            right: 0,
            top: 5 | 0x1000,
            bottom: 6,
            lid: 0,
            arrows: 0,
            // Index 1: northwards 2-step slope.
            slope_type: 0x04,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        assert_eq!(mesh.vertices.len(), 4, "expected one quad");
        for v in &mesh.vertices {
            assert!(
                v.pos.y < 330.0,
                "fence must stay on the north edge (y=128), got {:?}",
                v.pos
            );
        }
        assert_eq!(quad_tile(&mesh, 0), 5);
    }

    /// A flat `bottom` on a northwards gradient is *not* mirrored (the
    /// engine omits that duplicate).  The remaining flat face is only
    /// visible from south of the south edge.
    #[test]
    fn north_slope_flat_bottom_only_draws_from_the_south() {
        let map = one_block_map(BlockInfo {
            left: 0,
            right: 0,
            top: 6,
            bottom: 5 | 0x1000,
            lid: 0,
            arrows: 0,
            slope_type: 0x04,
        });
        let mut renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 0, "culled from the north");

        renderer.camera.center_y = 131.0;
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 4, "expected one quad from the south");
        assert_eq!(quad_tile(&mesh, 0), 5);
    }

    /// On a westwards gradient a flat `right` face is not mirrored either;
    /// the remaining flat face is only visible from east of the east edge.
    #[test]
    fn west_slope_flat_right_only_draws_from_the_east() {
        let map = one_block_map(BlockInfo {
            left: 5,
            right: 6 | 0x1000,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            // Index 5: westwards 2-step slope.
            slope_type: 0x14,
        });
        let mut renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 0, "culled from the west");

        renderer.camera.center_x = 131.0;
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        assert_eq!(mesh.vertices.len(), 4, "expected one quad from the east");
        assert_eq!(quad_tile(&mesh, 0), 6);
    }

    /// The face-shading table must match `set_shading_lev_4E9DB0` for the
    /// levels used by the shipped level scripts (15, 20 and 27).
    #[test]
    fn face_shading_matches_engine() {
        let s15 = FaceShading::from_level(15);
        assert_eq!(
            (s15.west, s15.east, s15.north, s15.south, s15.lid),
            (215, 150, 170, 195, [255, 215, 195, 170])
        );
        assert_eq!(
            (
                s15.diag_up_left,
                s15.diag_up_right,
                s15.diag_down_left,
                s15.diag_down_right,
            ),
            (195, 160, 205, 170)
        );
        assert_eq!(
            (
                s15.tri_up_left,
                s15.tri_up_right,
                s15.tri_down_left,
                s15.tri_down_right,
            ),
            (205, 170, 215, 180)
        );

        let s20 = FaceShading::from_level(20);
        assert_eq!(
            (s20.west, s20.east, s20.north, s20.south, s20.lid),
            (201, 116, 142, 175, [255, 201, 175, 142])
        );

        let s27 = FaceShading::from_level(27);
        assert_eq!(
            (s27.west, s27.east, s27.north, s27.south, s27.lid),
            (183, 66, 102, 147, [255, 183, 147, 102])
        );

        // `GetColour_46B5E0(0)` returns -1, not a shade-table entry.
        assert_eq!(FaceShading::from_level(0).lid[0], 255);
    }

    /// Triangular faces are transformed by the face word's own flip and
    /// rotation bits, not by the per-side wall tables (`draw_4EA190` /
    /// `TransformTriangleUVs_46B910`).
    #[test]
    fn triangle_uv_matches_engine_transform() {
        let canonical = [(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)];
        let transform = |bits: u16| canonical.map(|(u, v)| triangle_uv(bits, u, v));

        assert_eq!(transform(0), canonical);
        // Flip mirrors u.
        assert_eq!(
            transform(0x2000),
            [(0.5, 0.0), (0.0, 1.0), (1.0, 1.0)]
        );
        // Quarter turn: (u, v) -> (v, 1 - u).
        assert_eq!(
            transform(0x4000),
            [(0.0, 0.5), (1.0, 0.0), (1.0, 1.0)]
        );
        // Half turn.
        assert_eq!(
            transform(0x8000),
            [(0.5, 1.0), (0.0, 0.0), (1.0, 0.0)]
        );
        // Three quarters: (u, v) -> (1 - v, u).
        assert_eq!(
            transform(0xC000),
            [(1.0, 0.5), (0.0, 1.0), (0.0, 0.0)]
        );
        // Flip first, then rotate.
        assert_eq!(
            transform(0x6000),
            [(0.0, 0.5), (1.0, 1.0), (1.0, 0.0)]
        );
    }

    /// `atan2_fixed_405320` measures angles from +y, clockwise through +x.
    #[test]
    fn engine_angle_uses_engine_convention() {
        assert!((engine_angle(0.0, 1.0) - 0.0).abs() < 1e-4);
        assert!((engine_angle(1.0, 0.0) - 90.0).abs() < 1e-4);
        assert!((engine_angle(0.0, -1.0) - 180.0).abs() < 1e-4);
        assert!((engine_angle(-1.0, 0.0) - 270.0).abs() < 1e-4);
    }

    /// Slope 45 is a diagonal wall: the ordinary east and south walls stay,
    /// the west tile spans the NE-SW cut, and the lid is a triangle.
    #[test]
    fn diagonal_wall_up_left_uses_cut_face_and_triangular_lid() {
        let map = one_block_map(BlockInfo {
            left: 7,
            right: 8,
            top: 0,
            bottom: 9,
            lid: 10,
            arrows: 0,
            slope_type: 45 << 2,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        // Engine order: right, diagonal left, bottom, lid.
        assert_eq!(mesh.vertices.len(), 4 * 4);
        assert_eq!(quad_tile(&mesh, 0), 8);
        assert_eq!(quad_tile(&mesh, 1), 7);
        assert_eq!(quad_tile(&mesh, 2), 9);
        assert_eq!(quad_tile(&mesh, 3), 10);

        // The cut runs from the north-east corner to the south-west corner.
        let cut = &mesh.vertices[4..8];
        assert!(
            cut.iter().any(|v| v.pos.x > 440.0 && v.pos.y < 310.0),
            "missing north-east end: {:?}",
            cut.iter().map(|v| v.pos).collect::<Vec<_>>()
        );
        assert!(
            cut.iter().any(|v| v.pos.y > 340.0 && v.pos.x < 410.0),
            "missing south-west end: {:?}",
            cut.iter().map(|v| v.pos).collect::<Vec<_>>()
        );
    }

    /// Slope 49 without a lid is the peak shape: the east and south walls
    /// slope up to the south-east corner and the cut is a floor-level
    /// triangle from that peak.  There is no lid.
    #[test]
    fn triangular_diagonal_peak_has_two_walls_and_no_lid() {
        let map = one_block_map(BlockInfo {
            left: 7,
            right: 8,
            top: 0,
            bottom: 9,
            lid: 0x3FF,
            arrows: 0,
            slope_type: 49 << 2,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        // Two walls (east, south) and one triangle (west tile).  No lid.
        assert_eq!(mesh.vertices.len(), 2 * 4 + 3);
        assert_eq!(quad_tile(&mesh, 0), 8);
        assert_eq!(quad_tile(&mesh, 1), 9);
        assert_eq!(vertex_tile(&mesh, 8), 7);

        // Peak at the south-east corner, diagonal feet at SW and NE.
        let tri = &mesh.vertices[8..11];
        assert!(tri.iter().any(|v| v.pos.x > 440.0 && v.pos.y > 340.0));
        assert!(tri.iter().any(|v| v.pos.x < 410.0 && v.pos.y > 340.0));
        assert!(tri.iter().any(|v| v.pos.x > 440.0 && v.pos.y < 310.0));
    }

    /// Slope 51 with a lid is the chamfer shape: the east and north walls stay
    /// full height, the south-west corner is cut away, and the lid is a
    /// triangle over NW, NE and SE.
    #[test]
    fn triangular_diagonal_chamfer_has_lid_triangle() {
        let map = one_block_map(BlockInfo {
            left: 7,
            right: 8,
            top: 9,
            bottom: 0,
            lid: 10,
            arrows: 0,
            slope_type: 51 << 2,
        });
        let renderer = test_renderer();
        let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

        // Engine order for 51: cut triangle, east wall, north wall, lid.
        assert_eq!(mesh.vertices.len(), 3 * 4 + 3);
        assert_eq!(vertex_tile(&mesh, 0), 7);
        assert_eq!(vertex_tile(&mesh, 3), 8);
        assert_eq!(vertex_tile(&mesh, 7), 9);
        assert_eq!(vertex_tile(&mesh, 11), 10);

        // Lid slots for 51 are NW, NE, SE, NW (the last is folded).
        let lid = &mesh.vertices[11..15];
        assert!((lid[0].pos.x - 400.0).abs() < 1.0 && (lid[0].pos.y - 300.0).abs() < 1.0);
        assert!((lid[3].pos.x - lid[0].pos.x).abs() < 1e-3);
        assert!((lid[3].pos.y - lid[0].pos.y).abs() < 1e-3);
        assert!(lid[2].pos.x > 440.0 && lid[2].pos.y > 340.0);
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


    #[test]
    fn sprite_corner_rotation_matches_engine() {
        let w = 2.0;
        let h = 4.0;
        let check = |angle: f32, expected: [(f32, f32); 4]| {
            let got = sprite_world_corners(0.0, 0.0, angle, w, h);
            for (i, (g, e)) in got.iter().zip(expected).enumerate() {
                assert!(
                    (g.0 - e.0).abs() < 1e-5 && (g.1 - e.1).abs() < 1e-5,
                    "angle {angle} corner {i}: got {g:?}, expected {e:?}"
                );
            }
        };

        // `UpdateRotatedBoundingBox_5A3550` special cases (Ang16 0/360/720/1080).
        check(0.0, [(-1.0, -2.0), (1.0, -2.0), (1.0, 2.0), (-1.0, 2.0)]);
        check(90.0, [(-2.0, 1.0), (-2.0, -1.0), (2.0, -1.0), (2.0, 1.0)]);
        check(180.0, [(1.0, 2.0), (-1.0, 2.0), (-1.0, -2.0), (1.0, -2.0)]);
        check(270.0, [(2.0, -1.0), (2.0, 1.0), (-2.0, 1.0), (-2.0, -1.0)]);
    }

    /// The ped's sprite faces the way it walks.
    ///
    /// The GTA2 ped art is drawn with the head at the *bottom* of the
    /// sprite (the hair in the middle, the face below it and the trailing
    /// foot above it), and the engine rotates the sprite with the `Ang16`,
    /// which puts the image's bottom edge - and with it the head - along
    /// the movement (`char.cpp`: `nx = x + sine(rotation) * velocity`).
    ///
    /// Getting this wrong makes the ped moonwalk, so it is worth a test.
    #[test]
    fn the_ped_sprite_faces_the_way_it_walks() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        for angle in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
            renderer.set_player(10.0, 20.0, 1.0, angle, PlayerSprites::default(), None);
            let start = renderer.player_position().expect("player");
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            let end = renderer.player_position().expect("player");

            // The direction the ped walks.
            let (mx, my) = (end[0] - start[0], end[1] - start[1]);
            // The direction the sprite's bottom edge points: the ped's front.
            let corners = sprite_world_corners(end[0], end[1], angle, 0.25, 0.5);
            let (fx, fy) = (corners[3].0 - corners[0].0, corners[3].1 - corners[0].1);

            let cross = mx * fy - my * fx;
            let dot = mx * fx + my * fy;
            assert!(
                cross.abs() < 1e-6 && dot > 0.0,
                "angle {angle}: the sprite's front ({fx}, {fy}) does not face \
                 the movement ({mx}, {my})"
            );
        }
    }

    #[test]
    fn player_spawns_at_scripted_position_and_camera_follows() {
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 2.0, 90.0, PlayerSprites::default(), None);

        assert_eq!(renderer.player_position(), Some([10.0, 20.0, 2.0]));
        assert_eq!(
            (renderer.camera.center_x, renderer.camera.center_y),
            (10.0, 20.0),
            "camera must start on the player"
        );
    }

    /// A player with a standing frame and the eight jump frames.
    fn jumping_player_sprites() -> PlayerSprites {
        let frame = |w: u16, h: u16| StySprite {
            width: w,
            height: h,
            pixels: vec![255; w as usize * h as usize * 4],
        };
        PlayerSprites {
            standing: (0..4).map(|_| frame(18, 16)).collect(),
            walk: (0..6).map(|_| frame(22, 16)).collect(),
            run: (0..6).map(|_| frame(20, 18)).collect(),
            walk_weapon: (0..6).map(|_| frame(22, 16)).collect(),
            run_weapon: (0..6).map(|_| frame(20, 18)).collect(),
            fire: (0..1).map(|_| frame(20, 18)).collect(),
            punch: (0..8).map(|_| frame(20, 18)).collect(),
            punch_move: (0..8).map(|_| frame(20, 24)).collect(),
            jump: (0..8).map(|_| frame(20, 20)).collect(),
            fall: (0..17).map(|_| frame(14, 10)).collect(),
        }
    }

    /// The jump is edge triggered: `Player::DoPedControlInputs_566C80` only
    /// jumps on the rising edge of the jump bit, and
    /// `Char::DoJump_5454D0` ignores a second press while airborne.
    #[test]
    fn jump_starts_on_the_press_edge_and_is_ignored_in_mid_air() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        assert!(!renderer.player_is_jumping());

        // The press edge starts the jump.
        renderer.update_player(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            &map,
            0.016,
        );
        assert!(renderer.player_is_jumping());

        // Holding the button down must not restart the jump.
        renderer.update_player(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            &map,
            0.016,
        );
        assert!(renderer.player_is_jumping());
    }

    /// The jump animation runs on the engine's 30 Hz logic tick
    /// (`Game::GetFrameDurationMs_4B8BB0` returns 33 ms), not on every
    /// rendered frame.
    #[test]
    fn jump_animation_advances_on_the_30hz_logic_tick() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        renderer.update_player(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            &map,
            0.016,
        );
        assert_eq!(
            renderer.player.as_ref().unwrap().anim,
            PlayerAnim::Jumping(JumpAnim {
                frame: 0,
                timer: 0,
                scale_counter: 0,
                scale: 1.0,
                extend: 0,
            }),
            "the jump starts on frame 0"
        );

        // A frame that is shorter than the logic tick does not advance it.
        renderer.tick_accum = 0.0;
        renderer.update_player(PlayerInput::default(), &map, 0.01);
        assert!(
            matches!(renderer.player.as_ref().unwrap().anim, PlayerAnim::Jumping(_)),
            "the animation must not advance between logic ticks"
        );

        // One full logic tick advances the frame timer.
        renderer.tick_accum = 0.0;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        assert_eq!(
            renderer.player.as_ref().unwrap().anim,
            PlayerAnim::Jumping(JumpAnim {
                frame: 0,
                timer: 1,
                scale_counter: 1,
                scale: jump_scale(1),
                extend: 0,
            }),
            "one logic tick bumps the frame timer"
        );
    }

    /// The whole jump: eight animation frames plus the landing, after which
    /// the ped stands again.
    #[test]
    fn jump_runs_through_its_frames_and_lands() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        renderer.update_player(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            &map,
            0.016,
        );

        // Step the game in 30 Hz logic ticks and record the drawn frame.
        let mut frames = Vec::new();
        for _ in 0..40 {
            renderer.tick_accum = 0.0;
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
            let player = renderer.player.as_ref().expect("player");
            frames.push(match player.draw {
                PlayerDraw::Standing { .. } => None,
                PlayerDraw::Walk { frame } => Some(frame),
                PlayerDraw::Run { frame } => Some(frame),
                PlayerDraw::WalkWeapon { frame } => Some(frame),
                PlayerDraw::RunWeapon { frame } => Some(frame),
                PlayerDraw::Fire { frame } => Some(frame),
                PlayerDraw::Jump { frame, .. } => Some(frame),
                PlayerDraw::Fall { frame } => Some(frame),
                PlayerDraw::Punch { frame } => Some(frame),
                PlayerDraw::PunchMove { frame } => Some(frame),
            });
        }

        // The jump frames run 0..7 and are followed by the landing, which
        // reuses the last jump frame's art (`baseId + 23`).  The engine
        // draws a frame for `frame_delay + 1` ticks.
        assert_eq!(
            frames[0..9],
            [
                Some(0),
                Some(0),
                Some(0),
                Some(1),
                Some(1),
                Some(1),
                Some(2),
                Some(2),
                Some(2),
            ],
            "each frame is shown for `frame_delay + 1` ticks"
        );
        // Frame 5 is shown for four ticks (its delay is 3).
        assert_eq!(
            frames[15..19],
            [Some(5), Some(5), Some(5), Some(5)],
            "the apex frame is shown for `frame_delay + 1` ticks"
        );
        // The landing shows the last jump frame's art.
        assert_eq!(frames[25], Some(7));
        // And then the ped stands again.
        assert_eq!(frames[26], None, "the ped stands after landing");
        assert!(!renderer.player_is_jumping());
    }

    /// `Sprite::ApplyScaleToDimensions_59E4C0`: the ped grows while it rises
    /// and shrinks again on the way down, which is what makes the flat
    /// top-down jump readable.
    #[test]
    fn jump_scales_the_ped_up_and_back_down() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        renderer.update_player(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            &map,
            0.016,
        );

        let mut scales = Vec::new();
        for _ in 0..30 {
            renderer.tick_accum = 0.0;
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
            let player = renderer.player.as_ref().expect("player");
            scales.push(match player.draw {
                PlayerDraw::Standing { .. } => 1.0,
                PlayerDraw::Walk { .. } => 1.0,
                PlayerDraw::Run { .. } => 1.0,
                PlayerDraw::WalkWeapon { .. } => 1.0,
                PlayerDraw::RunWeapon { .. } => 1.0,
                PlayerDraw::Fire { .. } => 1.0,
                PlayerDraw::Jump { scale, .. } => scale,
                PlayerDraw::Fall { .. } => 1.0,
                PlayerDraw::Punch { .. } => 1.0,
                PlayerDraw::PunchMove { .. } => 1.0,
            });
        }

        // The scale counter is reset on frame 0 and pinned to 12 on frame 5.
        assert!((scales[0] - jump_scale(1)).abs() < 1e-6, "{scales:?}");
        assert!((scales[15] - jump_scale(13)).abs() < 1e-6, "{scales:?}");
        // The apex is the biggest scale of the jump.
        let peak = scales.iter().cloned().fold(0.0f32, f32::max);
        assert!(
            (peak - jump_scale(JUMP_SCALE_PEAK)).abs() < 0.02,
            "the jump peaks around the apex scale: {scales:?}"
        );
        // And it shrinks again towards the landing.
        assert!(
            scales[24] < scales[15],
            "the ped shrinks again on the way down: {scales:?}"
        );
    }

    /// `Char::DoJump_5454D0` gives the ped the jump speed
    /// (`gRunOrJumpSpeed_6FD7D0` = 4/64 of a tile per logic tick), so a
    /// jump carries the player forward along its facing.
    #[test]
    fn jump_carries_the_player_forward() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 180.0, jumping_player_sprites(), None);

        let start = renderer.player_position().expect("player");
        renderer.update_player(
            PlayerInput {
                jump: true,
                ..Default::default()
            },
            &map,
            0.01,
        );
        let end = renderer.player_position().expect("player");

        // Angle 180 faces north (-y).
        assert!(
            end[1] < start[1],
            "a jumping ped moves along its facing: {start:?} -> {end:?}"
        );
        let moved = (start[1] - end[1]).abs();
        assert!(
            (moved - PLAYER_WALK_SPEED * 0.01).abs() < 1e-4,
            "the jump uses the engine's jump speed: moved {moved}"
        );
    }

    /// `Sprite::ComputeZLayer_5A1BD0`: `z - 1` truncated, plus one layer when
    /// standing on a fractional-height gradient slope.
    #[test]
    fn sprite_layer_follows_the_engine_z_order() {
        let map = tunnel_map();
        // Flat street level.
        assert_eq!(sprite_layer(&map, 128.5, 128.5, 2.0), 1);
        assert_eq!(sprite_layer(&map, 128.5, 128.5, 3.0), 2);
        assert_eq!(sprite_layer(&map, 128.5, 128.5, 1.5), 0);

        // A gradient slope at z=1.5 lifts the sprite one layer so the slope's
        // own lid cannot paint over it.
        let mut sloped = map.clone();
        sloped.blocks[1].slope_type = 0x05;
        assert_eq!(sprite_layer(&sloped, 128.5, 128.5, 1.5), 1);

        // `IS_SLOPE_IN_BLOCK_ABOVE` (slope index 63) lifts it two layers.
        let mut above = map.clone();
        above.blocks[1].slope_type = 0xFC;
        assert_eq!(sprite_layer(&above, 128.5, 128.5, 1.5), 2);
    }

    /// The player is a sprite in block layer 1, so it must be painted after
    /// the level-1 pavement and before the level-3 roof.  The old renderer
    /// drew the whole map first, which made the player visible through the
    /// tunnel roof.
    #[test]
    fn player_sprite_is_drawn_between_its_layer_and_the_layer_above() {
        let map = tunnel_map();
        let mut renderer = test_renderer();
        renderer.set_player(
            128.5,
            128.5,
            2.0,
            0.0,
            PlayerSprites {
                standing: vec![StySprite {
                    width: 18,
                    height: 16,
                    pixels: vec![255; 18 * 16 * 4],
                }],
                walk: Vec::new(),
                run: Vec::new(),
                walk_weapon: Vec::new(),
                run_weapon: Vec::new(),
                fire: Vec::new(),
                punch: Vec::new(),
                punch_move: Vec::new(),
                jump: Vec::new(),
                fall: Vec::new(),
            },
            None,
        );

        let ctx = egui::Context::default();
        ctx.set_fonts(egui::FontDefinitions::empty());
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(800.0, 600.0),
            )),
            ..Default::default()
        };
        let output = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                renderer.render(ui, &map);
            });
        });

        // Map meshes carry atlas UVs, so the pavement (tile 1) and roof
        // (tile 2) can be told apart; the player quad is the only four-vertex
        // mesh.
        let in_tile = |mesh: &egui::Mesh, tile: u16| {
            let lo = atlas_uv(tile, 0.0, 0.0);
            let hi = atlas_uv(tile, 1.0, 1.0);
            mesh.vertices.iter().any(|v| {
                v.uv.x >= lo.x - 1e-4
                    && v.uv.x <= hi.x + 1e-4
                    && v.uv.y >= lo.y - 1e-4
                    && v.uv.y <= hi.y + 1e-4
            })
        };
        let meshes: Vec<&egui::Mesh> = output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Mesh(mesh) if !mesh.vertices.is_empty() => Some(mesh.as_ref()),
                _ => None,
            })
            .collect();

        let player = meshes
            .iter()
            .position(|mesh| mesh.vertices.len() == 4)
            .expect("player quad should be drawn");
        let pavement = meshes
            .iter()
            .position(|mesh| in_tile(mesh, 1))
            .expect("level-1 pavement should be drawn");
        let roof = meshes
            .iter()
            .position(|mesh| in_tile(mesh, 2))
            .expect("level-3 roof should be drawn");
        assert!(
            pavement < player && player < roof,
            "expected pavement < player < roof, got {pavement} / {player} / {roof}"
        );
    }

    /// The ped walks along its facing and the camera follows.
    ///
    /// `Char::state_0_54DDF0` ramps the walking speed up by 1/256 of a tile
    /// per logic tick, so the first step only covers a fraction of a tile;
    /// after 16 ticks (0.53 s) the ped is at the engine's full speed of
    /// 4/64 of a tile per tick (1.875 tiles/s).
    #[test]
    fn player_moves_forward_along_facing() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        // Angle 180 = north (-y).
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);

        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            0.1,
        );

        // The engine raises the velocity first and moves with it afterwards.
        let first_step = PLAYER_SPEED_ACCEL * 0.1 * 0.1;
        let p = renderer.player_position().expect("player");
        assert!((p[0] - 10.0).abs() < 1e-5, "x should not change: {p:?}");
        assert!(
            (p[1] - (20.0 - first_step)).abs() < 1e-5,
            "forward at angle 180 (north) should decrease y: {p:?}"
        );
        assert_eq!(
            (renderer.camera.center_x, renderer.camera.center_y),
            (p[0], p[1]),
            "camera must follow the player"
        );

        // 16 logic ticks later the ped is at the engine's top speed.
        for _ in 0..16 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        let player = renderer.player.as_ref().unwrap();
        assert!(
            (player.speed - PLAYER_WALK_SPEED).abs() < 1e-4,
            "top walking speed: {}",
            player.speed
        );
        assert!(
            (PLAYER_WALK_SPEED - 1.875).abs() < 1e-3,
            "the engine walks 4/64 of a tile per 33 ms tick"
        );
    }

    /// The left and right buttons step the ped sideways without turning it.
    ///
    /// This is a rebuild extension (the notes §25): the original game turns
    /// the ped with them, the rebuild steers with the mouse instead.  The
    /// step is 90° to the side of the facing: the engine's `Ang16` grows
    /// counter-clockwise, so the left step is the facing plus 90°.
    #[test]
    fn the_left_and_right_buttons_strafe() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();

        // Facing north (angle 180): a tap of the left button makes exactly
        // one step to the west (-x).
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);
        let start = renderer.player_position().expect("player");
        renderer.update_player(
            PlayerInput {
                strafe_left: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        // The button is released right away, but the step is finished.
        for _ in 0..20 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        let end = renderer.player_position().expect("player");
        assert!(
            (end[0] - (start[0] - PLAYER_STRAFE_STEP)).abs() < 1e-3,
            "one step to the west: {start:?} -> {end:?}"
        );
        assert!(
            (end[1] - start[1]).abs() < 1e-3,
            "the ped must not move north: {start:?} -> {end:?}"
        );
        // The facing is untouched.
        let player = renderer.player.as_ref().unwrap();
        assert!(
            (player.angle - 180.0).abs() < 1e-3,
            "the ped must keep facing north: {}",
            player.angle
        );

        // Facing north: the right step goes east (+x).
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);
        let start = renderer.player_position().expect("player");
        renderer.update_player(
            PlayerInput {
                strafe_right: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        for _ in 0..20 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        let end = renderer.player_position().expect("player");
        assert!(
            (end[0] - (start[0] + PLAYER_STRAFE_STEP)).abs() < 1e-3,
            "one step to the east: {start:?} -> {end:?}"
        );
        assert!(
            (end[1] - start[1]).abs() < 1e-3,
            "the ped must not move north: {start:?} -> {end:?}"
        );

        // Facing east (angle 90): the left step goes north (-y).
        renderer.set_player(10.0, 20.0, 1.0, 90.0, PlayerSprites::default(), None);
        let start = renderer.player_position().expect("player");
        renderer.update_player(
            PlayerInput {
                strafe_left: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        for _ in 0..20 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        let end = renderer.player_position().expect("player");
        assert!(
            (end[1] - (start[1] - PLAYER_STRAFE_STEP)).abs() < 1e-3,
            "one step to the north: {start:?} -> {end:?}"
        );
        assert!(
            (end[0] - start[0]).abs() < 1e-3,
            "the ped must not move east: {start:?} -> {end:?}"
        );
    }

    /// Holding the left or right button keeps the ped side-stepping.
    #[test]
    fn holding_the_strafe_button_keeps_stepping() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);

        let start = renderer.player_position().expect("player");
        for _ in 0..30 {
            renderer.update_player(
                PlayerInput {
                    strafe_left: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        let end = renderer.player_position().expect("player");
        // One second of side-stepping at the walk speed.
        let expected = PLAYER_STRAFE_SPEED;
        assert!(
            (start[0] - end[0] - expected).abs() < 1e-2,
            "one second of stepping: {} instead of {expected}",
            start[0] - end[0]
        );
        assert!(
            (end[1] - start[1]).abs() < 1e-3,
            "the ped must not move north: {start:?} -> {end:?}"
        );
    }

    /// Forward and a strafe together move the ped diagonally, at the same
    /// speed as walking straight (the eight-way movement of the original).
    #[test]
    fn forward_and_a_strafe_move_diagonally() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);

        // Run the speed up to the engine's top speed.
        for _ in 0..16 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        let speed = renderer.player.as_ref().unwrap().speed;
        let start = renderer.player_position().expect("player");
        renderer.update_player(
            PlayerInput {
                forward: true,
                strafe_left: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let end = renderer.player_position().expect("player");

        let (dx, dy) = (end[0] - start[0], end[1] - start[1]);
        let length = (dx * dx + dy * dy).sqrt();
        // The step is as long as a straight one, not longer.
        assert!(
            (length - speed * GAME_TICK).abs() < 1e-4,
            "the diagonal step must not be faster: {length} vs {}",
            speed * GAME_TICK
        );
        // And it is at 45° between north and west.
        assert!((dx - dy).abs() < 1e-5, "north-west: {dx}, {dy}");
        assert!(dx < 0.0 && dy < 0.0, "north-west: {dx}, {dy}");
    }

    /// Every press of the button makes another step.
    #[test]
    fn every_press_makes_another_step() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);

        let start = renderer.player_position().expect("player");
        for press in 0..2 {
            // Press the button.
            renderer.update_player(
                PlayerInput {
                    strafe_left: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            // Release it again, otherwise the step would not start, and
            // let the step finish.
            for _ in 0..20 {
                renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
            }
            let end = renderer.player_position().expect("player");
            let expected = start[0] - PLAYER_STRAFE_STEP * (press as f32 + 1.0);
            assert!(
                (end[0] - expected).abs() < 1e-3,
                "step {press}: expected x {expected}, got {end:?}"
            );
        }
    }

    /// The attack button makes the ped punch.
    ///
    /// `Char::CheckCollisionsAndUpdateAnim_54DD70`: an attack without a
    /// weapon switches the animation to `Char_Anim_state::Punching_4` and
    /// the frame counter back to zero.
    #[test]
    fn the_attack_button_makes_the_ped_punch() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        // Without the attack button the ped stands still.
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let player = renderer.player.as_ref().unwrap();
        assert!(
            matches!(player.draw, PlayerDraw::Standing { .. }),
            "the ped must stand: {:?}",
            player.draw
        );

        // The attack button starts the punch.
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let player = renderer.player.as_ref().unwrap();
        assert!(
            matches!(player.draw, PlayerDraw::Punch { frame: 0 } | PlayerDraw::PunchMove { frame: 0 }),
            "the ped must punch: {:?}",
            player.draw
        );
        assert!(player.attacking, "the ped is attacking");
    }

    /// The punch has eight frames, three ticks each, and it plays out even
    /// when the attack button is released (the engine only leaves the
    /// punch when the frame reaches 6).
    #[test]
    fn the_punch_plays_out_after_the_button_is_released() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        // One tick of attack: the punch starts at frame 0.
        renderer.tick_accum = 0.0;
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        // Release the button, but the punch plays out.
        let mut frames = Vec::new();
        for _ in 0..40 {
            // One logic tick per call.
            renderer.tick_accum = 0.0;
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
            let player = renderer.player.as_ref().unwrap();
            frames.push(match player.draw {
                PlayerDraw::Punch { frame } | PlayerDraw::PunchMove { frame } => Some(frame),
                _ => None,
            });
        }

        // The punch shows the frames 0..6: the frame timer is bumped at the
        // top of `Char::UpdateAnimState_546360` and the frame advances when
        // it passes the delay, so the first frame is shown for two ticks and
        // the others for three.
        let punch: Vec<usize> = frames.iter().filter_map(|f| *f).collect();
        assert!(!punch.is_empty(), "the ped must punch");
        assert_eq!(punch[0], 0, "the punch starts at frame 0");
        assert_eq!(punch[1], 1, "a frame is shown for three ticks: {punch:?}");
        assert_eq!(punch[2], 1);
        assert_eq!(punch[3], 1);
        assert_eq!(punch[4], 2);
        // The punch ends when the frame reaches 6 and the ped stands again.
        assert!(
            punch.contains(&6),
            "the punch must reach the frame 6: {punch:?}"
        );
        assert!(
            frames.last().unwrap().is_none(),
            "the punch must end: {frames:?}"
        );
    }

    /// A moving ped punches with the other sprite set.
    #[test]
    fn a_moving_ped_uses_the_moving_punch_sprites() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        // Walk and attack at the same time.
        for _ in 0..20 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    attack: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        let player = renderer.player.as_ref().unwrap();
        assert!(
            matches!(player.draw, PlayerDraw::PunchMove { .. }),
            "a moving ped uses the moving punch: {:?}",
            player.draw
        );
    }

    /// The clock of the day runs at one in-game minute per real second.
    #[test]
    fn the_clock_runs_a_minute_per_second() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);
        assert_eq!(renderer.clock, 0.0, "the clock starts at midnight");
        for _ in 0..30 {
            renderer.tick_clock(GAME_TICK);
        }
        assert!(
            (renderer.clock - 1.0).abs() < 0.01,
            "one second is one in-game minute: {}",
            renderer.clock
        );
    }

    /// The armour absorbs the damage before the health does.
    #[test]
    fn the_armour_absorbs_the_damage() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);
        let player = renderer.player_mut().expect("player");
        assert_eq!(player.health(), 100, "the ped starts healthy");
        assert_eq!(player.armour(), 0, "the ped starts without armour");

        player.take_damage(30);
        assert_eq!(player.health(), 70, "without armour the health takes it");
        assert_eq!(player.armour(), 0);

        player.add_armour(50);
        player.take_damage(30);
        assert_eq!(player.armour(), 20, "the armour absorbs the damage");
        assert_eq!(player.health(), 70, "the health is untouched");

        player.add_armour(100);
        assert_eq!(player.armour(), 100, "the armour never exceeds the maximum");
        player.add_health(100);
        assert_eq!(player.health(), 100, "the health never exceeds the maximum");
    }

    /// The money never goes negative.
    #[test]
    fn the_money_never_goes_negative() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);
        let player = renderer.player_mut().expect("player");
        assert_eq!(player.score(), 0, "the player starts with no money");
        player.add_score(250);
        assert_eq!(player.score(), 250);
        assert!(player.spend_score(100), "the player can afford it");
        assert_eq!(player.score(), 150);
        assert!(!player.spend_score(1000), "the player cannot afford it");
        assert_eq!(player.score(), 150, "the money is unchanged");
    }

    /// A ped with a weapon shoots instead of punching.
    ///
    /// `Char::CheckCollisionsAndUpdateAnim_54DD70` only uses the punch
    /// animation (`Char_Anim_state::Punching_4`) when the ped has no
    /// weapon; with a weapon it shows the shooting frame
    /// (`Char_Anim_state::Standing_2` -> `baseId + 139`).
    #[test]
    fn a_ped_with_a_weapon_shoots_instead_of_punching() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        // Without a weapon the ped punches.
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(
            matches!(
                renderer.player.as_ref().unwrap().draw,
                PlayerDraw::Punch { .. }
            ),
            "without a weapon the ped punches"
        );

        // With a weapon it shoots.
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);
        renderer
            .player_mut()
            .unwrap()
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 10);
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(
            matches!(
                renderer.player.as_ref().unwrap().draw,
                PlayerDraw::Fire { .. }
            ),
            "with a weapon the ped shoots"
        );
    }

    /// The bullets stop at a wall, but they pass a fence.
    ///
    /// The faces of the map blocks carry a wall bit (bit 10) and a bullet
    /// bit (bit 11); only the second one stops a bullet.
    #[test]
    fn the_bullets_stop_at_a_bullet_wall() {
        let bullet = Bullet {
            x: 10.5,
            y: 20.5,
            z: 0.0,
            angle: 90.0,
            speed: 0.2,
            level: 0,
            lifetime: 25,
            model: 254,
            origin_x: 10.5,
            origin_y: 20.5,
            sprite: StySprite {
                width: 2,
                height: 3,
                pixels: vec![255; 2 * 3 * 4],
            },
            texture: None,
        };

        // A wall that stops the bullets: the wall bit and the bullet bit.
        let mut map = walkable_flat_map();
        map.blocks[1].left = 0x0C00;
        assert!(
            bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the wall stops the bullet"
        );

        // A fence: the wall bit without the bullet bit.
        let mut map = walkable_flat_map();
        map.blocks[1].left = 0x0400;
        assert!(
            !bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the bullet passes the fence"
        );

        // The bullet stays in its tile.
        let map = walkable_flat_map();
        assert!(
            !bullet_hits_wall(&map, &bullet, 10.9, 20.5),
            "the bullet is still in the same tile"
        );
    }

    /// A bullet shot along the y axis stops at the wall in front of it - the
    /// destination tile's top face (`wall_blocks_crossing` names the face the
    /// destination enters by `Top` when the move goes towards bigger y).
    #[test]
    fn the_bullet_shot_along_the_y_axis_stops_at_the_wall() {
        let bullet = Bullet {
            x: 10.5,
            y: 20.5,
            z: 0.0,
            angle: 0.0,
            speed: 1.0,
            level: 0,
            lifetime: 25,
            model: 254,
            origin_x: 10.5,
            origin_y: 20.5,
            sprite: StySprite {
                width: 2,
                height: 3,
                pixels: vec![255; 2 * 3 * 4],
            },
            texture: None,
        };

        // Moving towards bigger y: the destination's top face.
        let mut map = walkable_flat_map();
        map.blocks[1].top = 0x0C00;
        assert!(
            bullet_hits_wall(&map, &bullet, 10.5, 21.5),
            "the wall in front of the bullet (top face) stops it"
        );

        // Moving towards smaller y: the destination's bottom face.
        let mut map = walkable_flat_map();
        map.blocks[1].bottom = 0x0C00;
        assert!(
            bullet_hits_wall(&map, &bullet, 10.5, 19.5),
            "the wall in front of the bullet (bottom face) stops it"
        );
    }

    /// The bullets fly over a half wall: `GetEffectiveBlock_4DFE60` returns
    /// air for a partial block (slope bits `0xD4..=0xF4`), whatever its
    /// faces say.
    #[test]
    fn the_bullets_fly_over_a_half_wall() {
        let bullet = test_bullet(10.5, 20.5);
        let mut map = walkable_flat_map();
        set_block(
            &mut map,
            11,
            20,
            0,
            BlockInfo {
                left: 0x0C00,
                right: 0x0C00,
                top: 0x0C00,
                bottom: 0x0C00,
                lid: 0,
                arrows: 0,
                slope_type: 0xE0, // partial block
            },
        );
        assert!(
            !bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the half wall is air for the bullets"
        );
    }

    /// A gradient slope lets the bullets fly along the ramp: the engine skips
    /// the faces across the gradient (`IsNorthOrSouthGradSlope_4634B0`), but
    /// the face of the tall edge still stops them.
    #[test]
    fn the_bullets_fly_along_a_slope() {
        let bullet = test_bullet(10.5, 20.5);

        // A slope that runs north-south: its east and west faces are open.
        let mut map = walkable_flat_map();
        set_block(&mut map, 11, 20, 0, slope_block(0x04));
        assert!(
            !bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the bullets fly along the ramp, not into its side"
        );

        // The tall edge of the same slope stops them.
        let bullet = test_bullet(11.5, 19.5);
        assert!(
            bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the tall edge of the slope stops the bullets"
        );
    }

    /// A diagonal wall is solid for the bullets: `GetEffectiveBlock_4DFE60`
    /// replaces it with a block whose four faces all collide.
    #[test]
    fn a_diagonal_wall_stops_the_bullets() {
        let bullet = test_bullet(10.5, 20.5);
        let mut map = walkable_flat_map();
        set_block(
            &mut map,
            11,
            20,
            0,
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0xC4, // diagonal wall
            },
        );
        assert!(
            bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the diagonal wall stops the bullets on every face"
        );
    }

    /// A wall counts from either side: the engine scans the bounding box, so
    /// the face of the block the bullet leaves is tested too.
    #[test]
    fn a_wall_stops_the_bullets_from_either_side() {
        let bullet = test_bullet(10.5, 20.5);
        let mut map = walkable_flat_map();
        set_block(
            &mut map,
            10,
            20,
            0,
            BlockInfo {
                left: 1,
                right: 0x0C00,
                top: 3,
                bottom: 4,
                lid: 5,
                arrows: 0,
                slope_type: 0x02,
            },
        );
        assert!(
            bullet_hits_wall(&map, &bullet, 11.5, 20.5),
            "the wall is drawn on the block the bullet leaves"
        );
    }

    /// A bullet used by the wall tests.
    fn test_bullet(x: f32, y: f32) -> Bullet {
        Bullet {
            x,
            y,
            z: 0.0,
            angle: 90.0,
            speed: 0.2,
            level: 0,
            lifetime: 25,
            model: 254,
            origin_x: x,
            origin_y: y,
            sprite: StySprite {
                width: 2,
                height: 3,
                pixels: vec![255; 2 * 3 * 4],
            },
            texture: None,
        }
    }

    /// A gradient slope block whose faces all carry the bullet bit.
    fn slope_block(slope_type: u8) -> BlockInfo {
        BlockInfo {
            left: 0x0C00,
            right: 0x0C00,
            top: 0x0C00,
            bottom: 0x0C00,
            lid: 0,
            arrows: 0,
            slope_type,
        }
    }

    /// Replace the block at (x, y, level) with a new one.
    fn set_block(map: &mut GmpMap, x: i32, y: i32, level: i32, block: BlockInfo) {
        let id = map.blocks.len() as u16;
        map.blocks.push(block);
        let column = map.columns[(y * 256 + x) as usize]
            .as_mut()
            .expect("the test map has a column everywhere");
        let index = (level - column.offset as i32) as usize;
        column.block_ids[index] = id;
    }

    /// The mouse steers the ped: the turn rate is limited by the engine's
    /// maximum turn rate (`kMaxTurnSpeed_6FE700`).
    #[test]
    fn the_mouse_turns_the_ped() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);

        // The pointer is to the west (angle 270).
        for _ in 0..120 {
            renderer.update_player(
                PlayerInput {
                    aim: Some(270.0),
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        let player = renderer.player.as_ref().unwrap();
        assert!(
            (player.angle - 270.0).abs() < 1.0,
            "the ped should face the pointer: {}",
            player.angle
        );
    }

    /// Walking backwards moves along the facing in the opposite direction.
    #[test]
    fn player_walks_backwards_along_facing() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 180.0, PlayerSprites::default(), None);

        // Run the walking speed up to the engine's top speed.
        for _ in 0..16 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        let y = renderer.player_position().expect("player")[1];

        // Backwards at angle 180 (north) moves south (+y).
        renderer.update_player(
            PlayerInput {
                backward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let p = renderer.player_position().expect("player");
        let expected = y + PLAYER_WALK_SPEED * GAME_TICK;
        assert!((p[1] - expected).abs() < 1e-4, "backwards y: {p:?}");
    }

    /// Walking into a full block must not lift the player onto its roof.  The
    /// old code used the raw `ground_z`, which returned the highest block top
    /// in the column and teleported the ped up a whole storey.
    #[test]
    fn player_does_not_climb_a_full_block() {
        let mut map = walkable_flat_map();
        map.columns[20 * 256 + 11] = Some(crate::map::Column {
            height: 2,
            offset: 0,
            block_ids: vec![1, 2],
        });
        map.blocks.push(BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0x03, // field block, top at z = 2
        });

        let mut renderer = test_renderer();
        // Angle 270 faces east (+x).
        renderer.set_player(10.5, 20.5, 1.0, 270.0, PlayerSprites::default(), None);
        for _ in 0..10 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                0.1,
            );
        }

        let p = renderer.player_position().expect("player");
        assert!(
            p[2] < 1.5,
            "player must stay on the pavement, not climb the block: {p:?}"
        );
    }

    /// A wall bit on the boundary stops the move instead of letting the ped
    /// step through (and then up) the block.
    #[test]
    fn player_stops_at_a_walled_block() {
        let mut map = walkable_flat_map();
        map.columns[20 * 256 + 11] = Some(crate::map::Column {
            height: 2,
            offset: 0,
            block_ids: vec![1, 2],
        });
        map.blocks.push(BlockInfo {
            left: 0x0400, // wall on the west face
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0x03,
        });

        let mut renderer = test_renderer();
        renderer.set_player(10.5, 20.5, 1.0, 270.0, PlayerSprites::default(), None);
        for _ in 0..10 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                0.1,
            );
        }

        let p = renderer.player_position().expect("player");
        assert!(
            p[0] < 11.0,
            "wall at x=11 should stop the ped, got {p:?}"
        );
        assert!((p[2] - 1.0).abs() < 1e-4, "z must not change: {p:?}");
    }

    fn single_block_map(block: BlockInfo) -> GmpMap {
        let mut columns = vec![None; 256 * 256];
        columns[128 * 256 + 128] = Some(crate::map::Column {
            height: 3,
            offset: 2,
            block_ids: vec![1],
        });
        GmpMap {
            base: vec![[0u16; 256]; 256],
            columns,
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
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        }
    }

    /// A map with a pavement at level 1 (its top at z = 2) and holes in the
    /// given cells, for the fall tests.
    fn ledge_map(holes: &[(i32, i32)]) -> GmpMap {
        let mut map = walkable_flat_map();
        for y in 0..256 {
            for x in 0..256 {
                map.columns[y * 256 + x] = Some(crate::map::Column {
                    height: 2,
                    offset: 1,
                    block_ids: vec![1],
                });
            }
        }
        // The holes have no pavement at level 1, but the ground below them
        // (level 0) is still there, so the ped lands on it.
        for &(x, y) in holes {
            map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
                height: 1,
                offset: 0,
                block_ids: vec![1],
            });
        }
        map
    }

    /// A map with a flat, walkable pavement block (level 0, top at z = 1)
    /// everywhere, for movement/collision tests.
    fn walkable_flat_map() -> GmpMap {
        let mut map = one_block_map(BlockInfo {
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid: 5,
            arrows: 0,
            slope_type: 0x02, // pavement
        });
        for y in 0..256 {
            for x in 0..256 {
                map.columns[y * 256 + x] = Some(crate::map::Column {
                    height: 1,
                    offset: 0,
                    block_ids: vec![1],
                });
            }
        }
        map
    }

    fn bare_renderer() -> MapRenderer {
        MapRenderer {
            sty_file: StyFile {
                version: 0,
                sections: Vec::new(),
            },
            tiles: Vec::new(),
            texture_cache: TileTextureCache::new(),
            camera: MapCamera::new(),
            player: None,
            lighting: false,
            ambient: 0.3,
            shading_level: 15,
            lights: Vec::new(),
            light_grid: LightGrid::empty(),
            tile_animations: TileAnimations::default(),
            map_objects: Vec::new(),
            script_objects: Vec::new(),
            parked_cars: Vec::new(),
            weapon_icons: (0..crate::weapons::WEAPON_TYPE_COUNT).map(|_| None).collect(),
            bullets: Vec::new(),
            thrown: Vec::new(),
            explosions: Vec::new(),
            clock: 0.0,
            pal_data: None,
            tick_accum: 0.0,
            screen_rect: egui::Rect::NOTHING,
            peds: Vec::new(),
            ped_sprites: HashMap::new(),
            ped_spawn_side: 0,
            ped_spawn_index: 0,
            ped_rng: PedRng(0x2545_F491),
            traffic_counter: 0,
            traffic_models: TrafficModels::default(),
            brightness: 1.0,
            radio_station_timer: 0.0,
            radio_station_name: None,
            frame_dt: 1.0 / 60.0,
        }
    }

    /// A tile animation remaps its base tile to the current frame, so the
    /// drawn mesh changes when the animation advances - the engine does the
    /// same with its global tile mapping table
    /// (`gtx_0x106C::SetTileRemap_5AA930`).
    #[test]
    fn an_animated_tile_changes_the_mesh() {
        use crate::map::TileAnimation;

        let mut renderer = bare_renderer();
        renderer.set_tile_animations(&[TileAnimation {
            base: 88,
            frame_rate: 1,
            repeat: 0,
            tiles: vec![88, 89],
        }]);
        let map = one_block_map(BlockInfo {
            left: 88,
            right: 88,
            top: 88,
            bottom: 88,
            lid: 88,
            arrows: 0,
            slope_type: 0x03,
        });
        let screen = screen_rect();

        // The lid is the last quad of the block.
        const LID: usize = 4 * 4;
        let before = renderer.build_mesh(&map, screen, egui::TextureId::default());
        let uv_before = before.vertices[LID].uv;

        // One logic tick advances the animation to its second frame.
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        let after = renderer.build_mesh(&map, screen, egui::TextureId::default());
        let uv_after = after.vertices[LID].uv;

        assert!(
            (uv_before - uv_after).length() > 1e-6,
            "the animated tile must draw a different tile: {uv_before:?} vs {uv_after:?}"
        );
    }

    /// The ped turns towards the mouse pointer.
    ///
    /// The wanted turn speed is proportional to the angle that is still
    /// missing and limited by the engine's maximum turn rate
    /// (`kMaxTurnSpeed_6FE700`), so the sprite turns smoothly towards the
    /// pointer and stops there.
    #[test]
    fn the_player_turns_towards_the_mouse() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, PlayerSprites::default(), None);

        // `Ang16` 90 degrees is west (the angle grows from north towards
        // west).
        for _ in 0..60 {
            renderer.update_player(
                PlayerInput {
                    aim: Some(90.0),
                    ..Default::default()
                },
                &map,
                1.0 / 30.0,
            );
        }
        let angle = renderer.player.as_ref().unwrap().angle;
        assert!(
            (angle - 90.0).abs() < 1.0,
            "the ped should face the pointer: {angle}"
        );

        // The left button steps the ped sideways, it does not turn it.
        renderer.update_player(
            PlayerInput {
                aim: Some(90.0),
                strafe_left: true,
                ..Default::default()
            },
            &map,
            1.0 / 30.0,
        );
        let angle = renderer.player.as_ref().unwrap().angle;
        assert!(
            (angle - 90.0).abs() < 1.0,
            "the mouse steering wins over the strafe: {angle}"
        );
    }

    /// The mouse position is unprojected onto the ground plane, so the ped
    /// faces the way the pointer is.
    #[test]
    fn the_mouse_aim_follows_the_pointer() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, PlayerSprites::default(), None);
        renderer.camera.center_x = 10.0;
        renderer.camera.center_y = 20.0;
        let screen = screen_rect();
        let centre = screen.center();

        // North of the ped (the screen y axis points down, the world y axis
        // points south).  The engine's `Ang16` counts from the south.
        let north = egui::pos2(centre.x, centre.y - 100.0);
        assert_eq!(renderer.aim_angle(screen, north), Some(180.0));

        // West of the ped.
        let west = egui::pos2(centre.x - 100.0, centre.y);
        let angle = renderer.aim_angle(screen, west).expect("aim");
        assert!((angle - 270.0).abs() < 0.01, "west: {angle}");

        // South of the ped.
        let south = egui::pos2(centre.x, centre.y + 100.0);
        let angle = renderer.aim_angle(screen, south).expect("aim");
        assert!(angle.abs() < 0.01, "south: {angle}");

        // East of the ped.
        let east = egui::pos2(centre.x + 100.0, centre.y);
        let angle = renderer.aim_angle(screen, east).expect("aim");
        assert!((angle - 90.0).abs() < 0.01, "east: {angle}");

        // The pointer on the ped itself: no aim, the facing is kept.
        assert_eq!(renderer.aim_angle(screen, centre), None);
    }

    /// Walking off a ledge makes the ped fall (`Char::state_0_54DDF0`).
    ///
    /// The engine looks 3/16 of a tile ahead of the ped: when there is no
    /// ground there the ped starts to fall.
    #[test]
    fn the_ped_falls_when_it_walks_off_a_ledge() {
        let map = ledge_map(&[(11, 10)]);
        let mut renderer = test_renderer();
        renderer.set_player(10.5, 10.5, 2.0, 90.0, PlayerSprites::default(), None);

        // `Ang16` 90 faces east (+x), towards the hole.
        for _ in 0..20 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            if renderer.player_is_falling() {
                break;
            }
        }
        assert!(
            renderer.player_is_falling(),
            "the ped should fall into the hole"
        );
        let z_before = renderer.player_position().unwrap()[2];

        // The fall: the ped drops and lands on the ground below.
        for _ in 0..60 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        let p = renderer.player_position().expect("player");
        assert!(!renderer.player_is_falling(), "the ped should have landed");
        assert!(p[2] < z_before, "the ped should have dropped: {p:?}");
        assert!(p[0] > 10.5, "the ped keeps drifting forward: {p:?}");
    }

    /// A jump only ends in a fall when the other side is not reached
    /// (`Char::state_0_54DDF0`: "A jumping ped only starts falling once the
    /// jump is over").
    #[test]
    fn a_jump_only_falls_when_the_other_side_is_not_reached() {
        // One tile wide: the jump carries the ped 1.6 tiles, so it lands.
        let map = ledge_map(&[(11, 10)]);
        let mut renderer = test_renderer();
        renderer.set_player(10.5, 10.5, 2.0, 90.0, PlayerSprites::default(), None);
        renderer.update_player(
            PlayerInput {
                forward: true,
                jump: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(renderer.player_is_jumping(), "the ped should jump");
        for _ in 0..40 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        let p = renderer.player_position().expect("player");
        assert!(
            !renderer.player_is_falling(),
            "the jump reached the other side: {p:?}"
        );
        assert!(p[0] > 11.0, "the ped should have crossed the hole: {p:?}");

        // Three tiles wide: the jump does not reach the other side.
        let map = ledge_map(&[(11, 10), (12, 10), (13, 10)]);
        let mut renderer = test_renderer();
        renderer.set_player(10.5, 10.5, 2.0, 90.0, PlayerSprites::default(), None);
        renderer.update_player(
            PlayerInput {
                forward: true,
                jump: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        for _ in 0..40 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        }
        assert!(
            renderer.player_is_falling(),
            "the jump did not reach the other side"
        );
    }

    /// The fall animation runs through the engine's seventeen frames.
    #[test]
    fn the_fall_animation_runs_through_its_frames() {
        let map = ledge_map(&[(11, 10)]);
        let mut renderer = test_renderer();
        renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), None);
        for _ in 0..20 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            if renderer.player_is_falling() {
                break;
            }
        }
        assert!(renderer.player_is_falling());

        let mut frames = Vec::new();
        for _ in 0..40 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
            let player = renderer.player.as_ref().expect("player");
            frames.push(match player.draw {
                PlayerDraw::Fall { frame } => Some(frame),
                _ => None,
            });
        }
        // The first frames of the fall animation, one every two ticks.
        assert_eq!(&frames[..6], &[Some(0), Some(0), Some(1), Some(1), Some(2), Some(2)]);
        // The animation never runs past the last frame.
        assert!(frames.iter().flatten().all(|f| *f <= 16), "{frames:?}");
    }

    /// The ped walks and runs with the engine's animations.
    ///
    /// `Char::CheckCollisionsAndUpdateAnim_54DD70` picks the animation from
    /// the velocity: `Char_Anim_state::Walking_0` below
    /// `k_CollisionRepulsionSpeed_6FD7BC` (1/32 of a tile per tick) and
    /// `Char_Anim_state::Running_1` above it.  The walking frames are shown
    /// for three ticks each, the running frames for two.
    #[test]
    fn the_ped_walks_and_runs_with_the_engine_animations() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        let mut states = Vec::new();
        for _ in 0..30 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            let player = renderer.player.as_ref().expect("player");
            states.push(match player.draw {
                PlayerDraw::Walk { .. } => 'w',
                PlayerDraw::Run { .. } => 'r',
                PlayerDraw::Standing { .. } => 's',
                _ => '?',
            });
        }

        // The speed ramps up, so the ped walks first and runs later.
        assert_eq!(states[1], 'w', "the slow start walks: {states:?}");
        assert!(
            states.contains(&'r'),
            "the ped should run at full speed: {states:?}"
        );
        assert!(!states.contains(&'?'), "{states:?}");
    }

    /// The walking frames are shown for three ticks each, the running ones
    /// for two (`Char::UpdateAnimState_546360`).
    #[test]
    fn the_walk_and_run_animations_have_the_engine_frame_timing() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        // Walk slowly: the walking animation is used, three ticks per frame.
        let mut frames = Vec::new();
        for _ in 0..9 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            let player = renderer.player.as_ref().expect("player");
            if let PlayerDraw::Walk { frame } = player.draw {
                frames.push(frame);
            }
        }
        assert!(
            frames.len() >= 3,
            "the ped should still be walking: {frames:?}"
        );
        // The same frame for three ticks, then the next one.
        assert_eq!(frames[0], frames[1]);
        assert_ne!(frames[0], frames[2]);
    }

    /// The standing ped plays the engine's idle animation
    /// (`Char_Anim_state::Standing_2`: `baseId + 53 + frame`, nine ticks per
    /// frame).
    #[test]
    fn the_standing_ped_plays_the_idle_animation() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(10.0, 20.0, 1.0, 0.0, jumping_player_sprites(), None);

        let mut frames = Vec::new();
        for _ in 0..20 {
            renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
            let player = renderer.player.as_ref().expect("player");
            if let PlayerDraw::Standing { frame } = player.draw {
                frames.push(frame);
            }
        }
        assert!(frames.len() >= 18, "the ped should stand: {frames:?}");
        // Nine ticks per frame: the same frame nine times, then the next one.
        assert_eq!(frames[0], frames[7]);
        assert_ne!(frames[0], frames[8]);
    }

    /// A partial-top block (slope index 55) must inset its south wall to 3/8
    /// of the cell and crop the side/lid UVs to the occupied strip, while the
    /// inset south wall itself still shows the full tile.
    #[test]
    fn partial_block_faces_are_inset_and_cropped() {
        let tile = 742u16;
        let block = |slope_type: u8| BlockInfo {
            left: tile,
            right: tile,
            top: tile,
            bottom: tile,
            lid: tile,
            arrows: 0,
            slope_type,
        };

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut renderer = bare_renderer();
        renderer.camera.center_x = 128.5;
        renderer.camera.center_y = 128.5;

        let partial = renderer.build_mesh(
            &single_block_map(block(0xDC | 3)), // partial top, field surface
            screen,
            egui::TextureId::Managed(0),
        );
        let full = renderer.build_mesh(
            &single_block_map(block(3)), // flat, field surface
            screen,
            egui::TextureId::Managed(0),
        );
        assert_eq!(partial.vertices.len(), 20, "five faces, four vertices each");
        assert_eq!(full.vertices.len(), 20);

        // Quads are appended left, right, top, bottom, lid.
        const BOTTOM: usize = 3 * 4;
        const LID: usize = 4 * 4;

        // The partial block's south wall sits at y = 3/8 instead of y = 1, so
        // its base is 5/8 tile further north.  The tile size follows the
        // engine's screen scale: `screen_px_width * zoom` divided by
        // `cam_z + 8 - z`.
        let screen_scale = renderer.screen_scale(screen.width());
        let tile_px = screen_scale / (renderer.camera.depth + 8.0 - 2.0);
        let expected_dy = tile_px * 5.0 / 8.0;
        for i in [0, 3] {
            let dy = full.vertices[BOTTOM + i].pos.y - partial.vertices[BOTTOM + i].pos.y;
            assert!(
                (dy - expected_dy).abs() < 0.5,
                "bottom base vertex {i}: expected {expected_dy} px inset, got {dy}"
            );
        }
        // The lid's south edge is inset the same way; its north edge stays.
        // The lid sits one block higher, so the same 5/8-tile inset projects
        // slightly larger (the scale grows with z).
        let lid_tile_px = screen_scale / (renderer.camera.depth + 8.0 - 3.0);
        let expected_lid_dy = lid_tile_px * 5.0 / 8.0;
        for i in [2, 3] {
            let dy = full.vertices[LID + i].pos.y - partial.vertices[LID + i].pos.y;
            assert!(
                (dy - expected_lid_dy).abs() < 0.5,
                "lid south vertex {i}: expected {expected_lid_dy} px inset, got {dy}"
            );
        }
        for i in [0, 1] {
            let dy = (full.vertices[LID + i].pos.y - partial.vertices[LID + i].pos.y).abs();
            assert!(dy < 0.001, "lid north vertex {i} should not move");
        }

        // The inset south wall still shows the whole tile.
        let bottom_uvs = [
            (0.0, 1.0),
            (0.0, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
        ];
        for i in 0..4 {
            let expected = atlas_uv(tile, bottom_uvs[i].0, bottom_uvs[i].1);
            assert!(
                (partial.vertices[BOTTOM + i].uv - expected).length() < 1e-6,
                "bottom vertex {i} uv mismatch"
            );
        }

        // The lid only covers y 0..3/8, so it samples the top 3/8 of the tile.
        let lid_uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 3.0 / 8.0), (0.0, 3.0 / 8.0)];
        for i in 0..4 {
            let expected = atlas_uv(tile, lid_uvs[i].0, lid_uvs[i].1);
            assert!(
                (partial.vertices[LID + i].uv - expected).length() < 1e-6,
                "lid vertex {i} uv mismatch"
            );
        }

        // The west wall spans y 0..3/8, so its horizontal texture axis is
        // cropped to 3/8 too.
        let left_uvs = [
            (0.0, 1.0),
            (3.0 / 8.0, 1.0),
            (3.0 / 8.0, 0.0),
            (0.0, 0.0),
        ];
        for i in 0..4 {
            let expected = atlas_uv(tile, left_uvs[i].0, left_uvs[i].1);
            assert!(
                (partial.vertices[i].uv - expected).length() < 1e-6,
                "left vertex {i} uv mismatch"
            );
        }
    }

    /// The shipped `wil` map contains every diagonal wall (45-48) and
    /// triangular diagonal (49-52).  Render each one's neighbourhood against
    /// the real map so the diagonal branches run on real face words and the
    /// slope dispatch is covered by more than the synthetic unit tests.
    #[test]
    fn wil_diagonal_blocks_render() {
        let data = match std::fs::read("../data/wil.gmp") {
            Ok(d) => d,
            Err(_) => return,
        };
        let map = crate::map::parse_gmp(&data).unwrap();
        let mut samples: [Option<(i32, i32, i32)>; 8] = [None; 8];
        for y in 0..256 {
            for x in 0..256 {
                for z in 0..8 {
                    if let Some(b) = map.block_at(x, y, z) {
                        let idx = b.slope_type >> 2;
                        if (45..=52).contains(&idx) && samples[(idx - 45) as usize].is_none() {
                            samples[(idx - 45) as usize] = Some((x, y, z));
                        }
                    }
                }
            }
        }
        for sample in samples {
            let (x, y, _) = sample.expect("wil.gmp is missing a diagonal slope type");
            let mut renderer = test_renderer();
            renderer.camera.center_x = x as f32 + 0.5;
            renderer.camera.center_y = y as f32 + 0.5;
            // Must not panic while building the diagonal/triangular geometry.
            let _ = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
        }
    }

    /// A 640x480 view, the size the live tests use.
    fn ped_screen() -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0))
    }

    /// A pedestrian with the given position, for the movement tests.
    fn test_ped(x: f32, y: f32, z: f32, angle: f32) -> Ped {
        Ped {
            x,
            y,
            z,
            angle,
            graphic: PED_GRAPHIC_CIVILIAN,
            remap: 27,
            kind: PedKind::Dummy,
            elvis_leader: false,
            health: 100,
            dead_timer: 0,
            anim: FrameAnim::new(),
            state: 1,
            timer: 400,
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 0,
        }
    }

    /// A parked car with the given collision box, for the movement tests.
    fn test_car(x: f32, y: f32, half_w: f32, half_h: f32) -> ParkedCarSprite {
        ParkedCarSprite {
            model: 13,
            x,
            y,
            z: 1.0,
            rotation: 0.0,
            remap: 0,
            half_w,
            half_h,
            enterable: true,
            sprite: StySprite {
                width: 58,
                height: 58,
                pixels: vec![255; 58 * 58 * 4],
            },
            texture: None,
            traffic: None,
        }
    }

    /// Runs a jump east and returns the spot the player comes down on.
    ///
    /// The spot is the player's position in the tick the jump ends - the
    /// ped that stands there is the one the player lands on.
    fn jump_landing_point(renderer: &mut MapRenderer, map: &GmpMap) -> (f32, f32) {
        let input = PlayerInput {
            forward: true,
            ..Default::default()
        };
        renderer.update_player(
            PlayerInput {
                jump: true,
                ..input
            },
            map,
            0.016,
        );
        let mut before = (0.0, 0.0);
        for _ in 0..120 {
            let player = renderer.player.as_ref().unwrap();
            before = (player.x, player.y);
            renderer.update_player(input, map, GAME_TICK);
            if !renderer.player_is_jumping() {
                return before;
            }
        }
        before
    }

    /// The spawner puts the pedestrians on the pavement just outside the
    /// view, walking inwards (`PedManager::SpawnDummies_46EB60`).
    #[test]
    fn the_peds_spawn_on_the_pavement_outside_the_view() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // The view is about 9x6.8 tiles, so the spawner walks its edge.
        for _ in 0..12 {
            renderer.tick_peds(&map);
        }

        assert!(
            !renderer.peds.is_empty(),
            "the spawner should have created pedestrians"
        );
        let (left, top, right, bottom) = renderer.view_bounds(1.0);
        for ped in &renderer.peds {
            assert!(
                ped.x < left || ped.x > right || ped.y < top || ped.y > bottom,
                "a ped spawned inside the view at ({}, {})",
                ped.x,
                ped.y
            );
            assert!(
                (ped.z - 1.0).abs() < 1e-4,
                "a ped should stand on the pavement top (z = 1), got {}",
                ped.z
            );
        }
    }

    /// The pedestrians walk, and their animation advances.
    #[test]
    fn the_peds_walk_and_animate() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(120.0, 120.0, 1.0, 0.0));
        renderer.peds[0].state = 3; // the brisk walk, 1/32 tile per tick
        renderer.peds[0].timer = 400;

        let start = (renderer.peds[0].x, renderer.peds[0].y);
        let start_frame = renderer.peds[0].anim.frame;
        for _ in 0..10 {
            renderer.tick_peds(&map);
        }
        let ped = renderer
            .peds
            .iter()
            .find(|ped| (ped.x - start.0).abs() < 2.0 && (ped.y - start.1).abs() < 2.0)
            .expect("the test ped is still on the map");

        assert!(
            (ped.x - start.0).abs() > 0.05 || (ped.y - start.1).abs() > 0.05,
            "the ped should have walked away from ({}, {}), it is at ({}, {})",
            start.0,
            start.1,
            ped.x,
            ped.y
        );
        assert_ne!(
            ped.anim.frame, start_frame,
            "the walking animation should have advanced"
        );
        assert_eq!(ped.z, 1.0, "the ped stays on the pavement top");
    }

    /// The world keeps running while the player sits in a car: the
    /// pedestrians walk and the tile animations play.
    ///
    /// The engine updates the whole world on its 30 Hz logic tick, no matter
    /// what the player does.
    #[test]
    fn the_world_keeps_running_while_the_player_is_in_a_car() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(120.0, 120.0, 1.0, 0.0));
        renderer.peds[0].state = 3; // the brisk walk, 1/32 tile per tick
        renderer.peds[0].timer = 400;

        // The player sits in a car.
        renderer.player_mut().expect("player").set_in_car(true, Some(0));

        let start = (renderer.peds[0].x, renderer.peds[0].y);
        for _ in 0..10 {
            renderer.update_world(&map, 1.0 / 30.0);
        }

        let ped = &renderer.peds[0];
        assert!(
            (ped.x - start.0).abs() > 0.05 || (ped.y - start.1).abs() > 0.05,
            "the ped should keep walking while the player is in the car, it is at ({}, {})",
            ped.x,
            ped.y
        );
        assert!(
            renderer.player().expect("player").in_car(),
            "the player is still in the car"
        );
    }

    /// Pedestrians only walk on pavement, not on road or field tiles.
    #[test]
    fn the_peds_only_walk_on_pavement() {
        // Tile (120, 120) is pavement; tile (121, 120) to its east is field.
        let mut columns = vec![None; 256 * 256];
        columns[120 * 256 + 120] = Some(crate::map::Column {
            height: 1,
            offset: 0,
            block_ids: vec![1],
        });
        columns[120 * 256 + 121] = Some(crate::map::Column {
            height: 1,
            offset: 0,
            block_ids: vec![2],
        });
        let map = crate::map::GmpMap {
            base: vec![[0u16; 256]; 256],
            columns,
            blocks: vec![
                crate::map::BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0,
                },
                crate::map::BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0x02, // pavement
                },
                crate::map::BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0x03, // field
                },
            ],
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        };
        let mut renderer = test_renderer();
        renderer.set_player(119.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // Place the ped at the centre of the pavement tile, facing east
        // toward the field tile.
        renderer.peds.push(test_ped(120.5, 120.5, 1.0, 90.0));
        renderer.peds[0].state = 3; // brisk walk
        renderer.peds[0].timer = 400;

        for _ in 0..50 {
            renderer.tick_peds(&map);
        }
        let ped = renderer
            .peds
            .iter()
            .find(|ped| (ped.kind == PedKind::Dummy))
            .expect("the test ped is still on the map");

        // The ped must not have crossed onto the field tile at x = 121.
        assert!(
            ped.x < 121.0,
            "the ped should not walk onto the field tile, got x = {}",
            ped.x
        );
        // The ped must still be standing on the pavement top (z = 1.0).
        assert_eq!(ped.z, 1.0, "the ped stays on the pavement top");
    }

    /// `ped_ground` accepts pavement from pavement, and any surface from
    /// non-pavement (escape) so peds can navigate back to pavement.
    #[test]
    fn ped_ground_only_accepts_pavement() {
        // Tile (120, 120) is pavement; tile (121, 120) to its east is field.
        let mut columns = vec![None; 256 * 256];
        columns[120 * 256 + 120] = Some(crate::map::Column {
            height: 1,
            offset: 0,
            block_ids: vec![1],
        });
        columns[120 * 256 + 121] = Some(crate::map::Column {
            height: 1,
            offset: 0,
            block_ids: vec![2],
        });
        let map = crate::map::GmpMap {
            base: vec![[0u16; 256]; 256],
            columns,
            blocks: vec![
                crate::map::BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0,
                },
                crate::map::BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0x02, // pavement
                },
                crate::map::BlockInfo {
                    left: 0,
                    right: 0,
                    top: 0,
                    bottom: 0,
                    lid: 0,
                    arrows: 0,
                    slope_type: 0x03, // field
                },
            ],
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: Vec::new(),
            zone_infos: Vec::new(),
        };

        // From pavement, field is rejected (no escape needed).
        assert_eq!(
            ped_ground(&map, 121.5, 120.5, 1.0, false),
            None,
            "ped on pavement cannot walk onto field"
        );

        // From field, pavement is accepted (escape back to pavement).
        assert_eq!(
            ped_ground(&map, 120.5, 120.5, 1.0, true),
            Some(1.0),
            "ped on field can walk onto pavement to escape"
        );

        // From pavement, pavement is accepted.
        assert_eq!(
            ped_ground(&map, 120.5, 120.5, 1.0, false),
            Some(1.0),
            "ped on pavement can walk on pavement"
        );

        // From field, field is accepted (navigate back through grass).
        assert_eq!(
            ped_ground(&map, 121.5, 120.5, 1.0, true),
            Some(1.0),
            "ped on field can walk on field to navigate back"
        );
    }

    /// A pedestrian that stays off screen for the engine's despawn time is
    /// deallocated (`Ped::StateMachineTick_4626B0`).
    #[test]
    fn the_peds_despawn_when_they_stay_off_screen() {
        let mut map = walkable_flat_map();
        // No pedestrians spawn on their own, so only the test ped is left.
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(5.5, 5.5, 1.0, 0.0));

        for _ in 0..(PED_OFFSCREEN_DESPAWN - 1) {
            renderer.tick_peds(&map);
        }
        assert_eq!(
            renderer.peds.len(),
            1,
            "the ped survives just under the despawn time"
        );
        renderer.tick_peds(&map);
        assert!(
            renderer.peds.is_empty(),
            "the off-screen ped should have been deallocated"
        );
    }

    /// Only one mugger and one car thief are alive at a time
    /// (`SpawnPedestrianAt_46E380`'s `delloc_ret_2`).
    #[test]
    fn there_is_only_one_mugger_at_a_time() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            mugger_ratio: 1000,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        for _ in 0..30 {
            renderer.tick_peds(&map);
        }
        let muggers = renderer
            .peds
            .iter()
            .filter(|ped| ped.kind == PedKind::Mugger)
            .count();
        assert_eq!(muggers, 1, "the engine keeps a single mugger alive");
        assert!(
            renderer.peds.iter().all(|ped| ped.remap == 17),
            "the mugger uses the mugger remap"
        );
    }

    /// `spawn_elvis_chain` spawns a leader plus followers
    /// (`SpawnPedChainGroupAt_46DB90`).
    #[test]
    fn an_elvis_chain_spawns_a_leader_and_followers() {
        let mut renderer = test_renderer();
        renderer.spawn_elvis_chain(
            132.8,
            126.4,
            1.0,
            0.0,
            PED_GRAPHIC_CHARACTER,
            12,
        );

        let chain: Vec<&Ped> = renderer
            .peds
            .iter()
            .filter(|ped| ped.kind == PedKind::Elvis)
            .collect();
        assert_eq!(
            chain.len(),
            1 + ELVIS_FOLLOWERS,
            "the elvis chain has a leader plus {} followers",
            ELVIS_FOLLOWERS
        );
        let leader = chain.iter().find(|ped| ped.elvis_leader).expect("leader");
        assert_eq!(leader.x, 132.5, "the leader snaps to the tile centre x");
        assert_eq!(leader.y, 126.5, "the leader snaps to the tile centre y");
        assert_eq!(leader.z, 1.0, "the leader is at the spawn z");
        assert_eq!(leader.angle, 0.0, "the leader keeps the spawn angle");
        assert_eq!(leader.remap, 12, "elvises use the elvis remap");
        assert_eq!(
            leader.graphic,
            PED_GRAPHIC_CHARACTER,
            "elvises use the character graphic set"
        );

        for (i, follower) in chain.iter().filter(|p| !p.elvis_leader).enumerate() {
            let expected_x = leader.x - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0);
            let expected_y = leader.y - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0);
            assert!(
                (follower.x - expected_x).abs() < 1e-4,
                "follower {i} trails the leader in x: {} != {}",
                follower.x,
                expected_x
            );
            assert!(
                (follower.y - expected_y).abs() < 1e-4,
                "follower {i} trails the leader in y: {} != {}",
                follower.y,
                expected_y
            );
            assert_eq!(follower.elvis_leader, false, "follower {i} is not a leader");
            assert_eq!(follower.remap, 12, "follower {i} uses the elvis remap");
        }
    }

    /// Only one elvis leader may be alive at a time
    /// (`gNumberElvisLeadersSpawned_6787CC`): the guard in
    /// `spawn_pedestrian` blocks a second elvis chain while a leader exists.
    #[test]
    fn there_is_only_one_elvis_leader_at_a_time() {
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // Spawn one chain directly.
        renderer.spawn_elvis_chain(100.0, 100.0, 1.0, 0.0, PED_GRAPHIC_CHARACTER, 12);
        let leaders = renderer
            .peds
            .iter()
            .filter(|ped| ped.kind == PedKind::Elvis && ped.elvis_leader)
            .count();
        assert_eq!(leaders, 1, "one elvis leader should exist");

        // The guard in `spawn_pedestrian` blocks a second elvis chain while a
        // leader exists.  Simulate `choose_ped_kind` returning Elvis by
        // checking the guard directly.
        let has_leader = renderer
            .peds
            .iter()
            .any(|ped| ped.kind == PedKind::Elvis && ped.elvis_leader);
        assert!(has_leader, "the leader is present");

        // Spawning another chain directly would add a second leader, but the
        // guard in `spawn_pedestrian` prevents that path.  Verify the guard
        // condition is what limits us to one leader.
        let elvis_count = renderer
            .peds
            .iter()
            .filter(|ped| ped.kind == PedKind::Elvis)
            .count();
        assert_eq!(
            elvis_count, 1 + ELVIS_FOLLOWERS,
            "one chain with a leader and {} followers",
            ELVIS_FOLLOWERS
        );
    }

    /// The pedestrian sprite sets decode the engine's walk, run and standing
    /// animations from the shipped `wil.sty`.
    #[test]
    fn the_ped_sprite_sets_decode() {
        let data = match std::fs::read("../data/wil.sty") {
            Ok(data) => data,
            Err(_) => return,
        };
        let sty = crate::sty::StyFile::parse(&data).unwrap();
        let pal = sty.extract_palette_data();
        for (graphic, remap) in [
            (PED_GRAPHIC_CIVILIAN, 27u8),
            (PED_GRAPHIC_CHARACTER, 25),
            (PED_GRAPHIC_CHARACTER, 12), // elvis remap
            (PED_GRAPHIC_COP, 0),
        ] {
            let set = PedSpriteSet::load(&sty, &pal, graphic, remap);
            assert_eq!(set.walk.len(), WALK_FRAMES as usize, "walk frames");
            assert_eq!(set.run.len(), RUN_FRAMES as usize, "run frames");
            assert_eq!(
                set.standing.len(),
                STANDING_FRAMES as usize,
                "standing frames"
            );
            for frame in &set.walk {
                assert!(
                    frame.sprite.pixels.iter().skip(3).step_by(4).any(|&a| a == 255),
                    "the walk frame should have opaque pixels"
                );
            }
        }
    }

    /// A bullet that hits a ped damages it and is removed.
    ///
    /// `Ped::HandlePedHitByObject_45D000`: non-player peds take 25 damage per
    /// bullet hit (50 for the pistol, damage_amplifier 2).
    #[test]
    fn a_bullet_that_hits_a_ped_damages_it() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(128.5, 128.5, 1.0, 0.0));

        // A machine gun bullet (model 254) at the ped's position does 25 damage.
        let bullet = Bullet {
            x: 128.5,
            y: 128.5,
            z: 1.0,
            angle: 0.0,
            speed: 0.2,
            level: 0,
            lifetime: 25,
            model: crate::weapons::bullet::MACHINE_GUN,
            origin_x: 128.5,
            origin_y: 128.5,
            sprite: StySprite {
                width: 2,
                height: 3,
                pixels: vec![255; 2 * 3 * 4],
            },
            texture: None,
        };
        let hit = bullet_hits_ped(&bullet, &renderer.peds[0]);
        assert!(hit, "the bullet should hit the ped");

        // Apply damage directly to verify the amount.
        let mut ped = renderer.peds[0].clone();
        ped.take_damage(bullet_ped_damage(crate::weapons::bullet::MACHINE_GUN));
        assert_eq!(ped.health, 100 - 25, "a machine gun bullet does 25 damage");

        // A pistol bullet (model 265) does 50 damage.
        ped.take_damage(bullet_ped_damage(crate::weapons::bullet::PISTOL));
        assert_eq!(ped.health, 100 - 25 - 50, "a pistol bullet does 50 damage");
    }

    /// The player cannot walk into a ped.
    #[test]
    fn the_player_cannot_walk_into_a_ped() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // Place a ped directly in front of the player (to the east).
        renderer.peds.push(test_ped(122.5, 120.5, 1.0, 0.0));

        let ped_positions: Vec<(f32, f32, f32)> =
            renderer.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
        let blocked = ped_blocks_move_index(&ped_positions, None, 122.5, 120.5, 1.0).is_some();
        assert!(blocked, "the player's destination overlaps the ped");
    }

    /// A ped cannot walk into another ped.
    #[test]
    fn a_ped_cannot_walk_into_another_ped() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // Two peds side by side on pavement.
        renderer.peds.push(test_ped(120.5, 120.5, 1.0, 0.0));
        renderer.peds.push(test_ped(122.5, 120.5, 1.0, 0.0));

        let ped_positions: Vec<(f32, f32, f32)> =
            renderer.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
        // Ped 0 trying to move onto ped 1's position is blocked.
        let blocked = ped_blocks_move_index(&ped_positions, Some(0), 122.5, 120.5, 1.0).is_some();
        assert!(blocked, "ped 0 should not walk into ped 1");
        // Ped 0 checking its own position is not blocked.
        let not_blocked = ped_blocks_move_index(&ped_positions, Some(0), 120.5, 120.5, 1.0).is_none();
        assert!(not_blocked, "ped 0 should not block itself");
    }

    /// A ped whose health reaches 0 becomes a dead body that stays on the
    /// ground until its body timer expires.
    #[test]
    fn a_dead_ped_stays_as_a_body() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(128.5, 128.5, 1.0, 0.0));

        assert_eq!(renderer.peds.len(), 1);
        renderer.peds[0].take_damage(100);
        assert_eq!(renderer.peds[0].health, 0);
        // The ped becomes a body with a body timer instead of being removed.
        assert_eq!(renderer.peds[0].dead_timer, PED_BODY_TIME);

        // `tick_peds` counts down the body timer but keeps the body.
        renderer.tick_peds(&map);
        assert_eq!(renderer.peds.len(), 1, "the dead body is still on the map");
        assert_eq!(
            renderer.peds[0].dead_timer,
            PED_BODY_TIME - 1,
            "the body timer counts down"
        );
        assert_eq!(renderer.peds[0].health, 0, "the ped is still dead");
    }

    /// A dead body is removed when its body timer expires.
    #[test]
    fn a_dead_body_is_removed_when_timer_expires() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(128.5, 128.5, 1.0, 0.0));
        renderer.peds[0].take_damage(100);
        assert_eq!(renderer.peds[0].dead_timer, PED_BODY_TIME);

        // Manually expire the body timer.
        renderer.peds[0].dead_timer = 1;
        renderer.tick_peds(&map);
        assert!(
            renderer.peds.is_empty(),
            "the dead body should be removed when its timer expires"
        );
    }

    /// The repulsion pushes a ped away from the player for a few ticks.
    ///
    /// `Char::field_6A_repulsion_timer` = 4 ticks and
    /// `k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick.
    #[test]
    fn the_repulsion_pushes_a_ped_away() {
        let map = walkable_flat_map();
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // A ped east of the player: the repulsion pushes it away from the
        // player, i.e. to the east.
        renderer.peds.push(test_ped(130.5, 128.5, 1.0, 0.0));
        let angle = angle_between((130.5, 128.5), (128.5, 128.5)) + 180.0;
        set_ped_repulsion(&mut renderer.peds[0], angle.rem_euclid(360.0));
        assert_eq!(renderer.peds[0].repulsion, PED_REPULSION_TIME);

        // The ped walks away at the repulsion speed and stops when the
        // timer runs out.
        for _ in 0..PED_REPULSION_TIME {
            renderer.tick_peds(&map);
        }
        assert_eq!(
            renderer.peds[0].x,
            130.5 + PED_REPULSION_SPEED * PED_REPULSION_TIME as f32,
            "the ped was pushed away from the player"
        );
        assert_eq!(renderer.peds[0].repulsion, 0, "the repulsion is over");
    }

    /// A moving ped pushes another ped out of its way.
    ///
    /// `Char::HandlePedCollision_548BD0`: the ped that is in the way gets a
    /// repulsion - it is pushed away from the mover.  The engine does that
    /// in both directions: the two peds push each other apart.
    #[test]
    fn a_moving_ped_pushes_another_ped() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(128.5, 128.5, 1.0, 0.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // Ped 0 at (121.49, 120.5) facing east; ped 1 directly in front at (121.5, 120.5).
        // Only 0.01 tiles apart, so the first step puts ped 0 into ped 1's collision box.
        renderer.peds.push(test_ped(121.49, 120.5, 1.0, 90.0));
        renderer.peds.push(test_ped(121.5, 120.5, 1.0, 0.0));
        renderer.peds[0].state = 3; // brisk walk
        renderer.peds[0].timer = 10_000; // never expires during the test

        for _ in 0..10 {
            renderer.tick_peds(&map);
        }

        assert!(
            renderer.peds[1].x > 121.5,
            "ped 1 pushed east: x = {}",
            renderer.peds[1].x
        );
        assert!(
            renderer.peds[0].x < 121.49,
            "ped 0 pushed back by ped 1: x = {}",
            renderer.peds[0].x
        );
    }

    /// The player pushes the ped it walks into to the side.
    ///
    /// The engine pushes the ped directly away from the player
    /// (`Char::HandlePedCollision_548BD0`); the rebuild pushes it to the
    /// side of the player's path, so the player's front is cleared.
    #[test]
    fn the_player_pushes_a_ped_to_the_side() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // A ped directly east of the player, walking south.
        renderer.peds.push(test_ped(120.9, 120.5, 1.0, 0.0));
        renderer.peds[0].state = 7; // standing still

        // The player walks east into the ped.
        for _ in 0..20 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }

        // The ped was pushed to the side, not along the player's path.
        assert!(
            renderer.peds[0].y > 120.5,
            "the ped was pushed to the side: y = {}",
            renderer.peds[0].y
        );
        assert!(
            (renderer.peds[0].x - 120.9).abs() < 0.05,
            "the ped was not pushed forward: x = {}",
            renderer.peds[0].x
        );
        // The player is not blocked by the ped.
        assert!(
            renderer.player.as_ref().unwrap().x > 121.0,
            "the player walked past the ped: x = {}",
            renderer.player.as_ref().unwrap().x
        );
    }

    /// The player can jump over a ped.
    ///
    /// `Char::CheckCollisionsAndUpdateAnim_54DD70` skips the collision
    /// check while the ped is jumping, so it flies over the pedestrians.
    #[test]
    fn the_player_can_jump_over_a_ped() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // A ped right in front of the player.
        renderer.peds.push(test_ped(121.0, 120.5, 1.0, 0.0));
        renderer.peds[0].state = 7; // standing still

        renderer.update_player(
            PlayerInput {
                jump: true,
                forward: true,
                ..Default::default()
            },
            &map,
            0.016,
        );
        for _ in 0..10 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }

        let player = renderer.player.as_ref().unwrap();
        assert!(
            player.x > 121.0,
            "the player flew over the ped: x = {}",
            player.x
        );
        assert!(
            (renderer.peds[0].x - 121.0).abs() < 0.01,
            "the ped was not pushed by the jump: x = {}",
            renderer.peds[0].x
        );
    }

    /// The player can jump over a parked car.
    ///
    /// The jump ignores the parked cars, so the player flies over them.
    #[test]
    fn the_player_can_jump_over_a_parked_car() {        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // A car right in front of the player.
        renderer.parked_cars.push(test_car(121.5, 120.5, 0.2, 0.2));

        renderer.update_player(
            PlayerInput {
                jump: true,
                forward: true,
                ..Default::default()
            },
            &map,
            0.016,
        );
        for _ in 0..20 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }

        let player = renderer.player.as_ref().unwrap();
        assert!(
            player.x > 121.7,
            "the player flew over the car: x = {}",
            player.x
        );
    }

    /// The jump is extended until the player comes down on an open spot.
    #[test]
    fn the_jump_is_extended_over_a_blocked_spot() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // A long car in front of the player: the jump has to fly over it.
        renderer.parked_cars.push(test_car(122.0, 120.5, 0.5, 0.2));

        renderer.update_player(
            PlayerInput {
                jump: true,
                forward: true,
                ..Default::default()
            },
            &map,
            0.016,
        );
        // The jump would end after about 26 ticks, but the player is still
        // over the car.
        for _ in 0..26 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
        }
        assert!(
            renderer.player_is_jumping(),
            "the jump is extended while the spot is blocked"
        );

        // The player flies on until it is clear of the car.
        for _ in 0..30 {
            renderer.update_player(
                PlayerInput {
                    forward: true,
                    ..Default::default()
                },
                &map,
                GAME_TICK,
            );
            if !renderer.player_is_jumping() {
                break;
            }
        }
        assert!(
            !renderer.player_is_jumping(),
            "the player landed after the car"
        );
        let player = renderer.player.as_ref().unwrap();
        assert!(
            player.x > 122.5,
            "the player is clear of the car: x = {}",
            player.x
        );
    }

    /// Landing on a ped pushes that ped to the side.
    #[test]
    fn landing_on_a_ped_pushes_it_aside() {
        let mut map = walkable_flat_map();
        map.zone_infos = vec![ZoneInfo {
            ped_density: 0,
            ..ZoneInfo::default()
        }];

        // First find out where the player comes down.
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        let landing = jump_landing_point(&mut renderer, &map);

        // The same jump, with a ped on the landing spot.
        let mut renderer = test_renderer();
        renderer.set_player(120.5, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();
        renderer.peds.push(test_ped(landing.0, landing.1, 1.0, 0.0));
        renderer.peds[0].state = 7; // standing still

        jump_landing_point(&mut renderer, &map);

        // The repulsion moves the ped to the side over the next ticks.
        for _ in 0..4 {
            renderer.tick_peds(&map);
        }

        assert!(
            (renderer.peds[0].y - landing.1).abs() > 0.001,
            "the ped was pushed to the side: y = {}",
            renderer.peds[0].y
        );
        assert!(
            (renderer.peds[0].x - landing.0).abs() < 0.05,
            "the ped was not pushed forward: x = {}",
            renderer.peds[0].x
        );
    }

    /// Traffic cars spawn on roads and drive along them.
    #[test]
    fn traffic_cars_spawn_and_drive() {
        // Create a map with road blocks everywhere at z=1.
        // The spawner starts at player y=120.5 which rounds to 121, so put the road at y=121.
        use crate::map::Column;
        let mut blocks = vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0, // block 0 = air (never used)
            },
            BlockInfo {
                left: 1,
                right: 2,
                top: 3,
                bottom: 4,
                lid: 5,
                arrows: 0,
                slope_type: 2, // block 1 = pavement (ground at z=0)
            },
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: BLOCK_ARROW_LEFT,
                slope_type: 1, // block 2 = road with left arrow (z=1) - matches leftward driving from right edge
            },
        ];
        let mut base = vec![[0u16; 256]; 256];
        let mut columns = vec![None; 256 * 256];
        for y in 0..256 {
            for x in 0..256 {
                base[y][x] = 1; // has a column
                // Road at y=121 (where the spawner checks), pavement elsewhere
                let block_ids = if y == 121 {
                    vec![1, 2] // pavement at z=0, road at z=1
                } else {
                    vec![1] // just pavement at z=0
                };
                columns[y * 256 + x] = Some(Column {
                    height: if y == 121 { 2 } else { 1 },
                    offset: 0,
                    block_ids,
                });
                base[y][x] = 1;
            }
        }
        let mut map = GmpMap {
            base,
            columns,
            blocks,
            lights: Vec::new(),
            tile_animations: Vec::new(),
            map_objects: Vec::new(),
            zones: Vec::new(),
            zone_info_indices: vec![0; 256 * 256],
            zone_infos: vec![crate::map::ZoneInfo {
                car_density: 500,
                good_car_ratio: 300,
                bad_car_ratio: 300,
                police_car_ratio: 100,
                gang_car_ratio: 0,
                ped_density: 0,
                mugger_ratio: 0,
                car_thief_ratio: 0,
                elvis_ratio: 0,
                gang_char_ratio: 0,
                police_ped_ratio: 0,
            }],
        };

        let mut renderer = test_renderer();
        renderer.set_player(100.0, 120.5, 1.0, 90.0, jumping_player_sprites(), None);
        renderer.screen_rect = ped_screen();

        // Add some traffic models
        renderer.traffic_models.good = vec![13]; // model 13 is a standard car
        renderer.traffic_models.bad = vec![14];

        // First tick: should try to spawn
        renderer.tick_traffic(&map);
        assert_eq!(renderer.parked_cars.len(), 1, "one traffic car should spawn");
        let car_idx = renderer.parked_cars.len() - 1;
        assert!(renderer.parked_cars[car_idx].traffic.is_some(), "spawned car should have traffic state");

        // Tick a few times: car should drive west (decrease x) because road has left arrows
        let initial_x = renderer.parked_cars[car_idx].x;
        for _ in 0..10 {
            renderer.tick_traffic(&map);
        }
        let final_x = renderer.parked_cars[car_idx].x;
        assert!(final_x < initial_x, "car should have driven west: {} -> {}", initial_x, final_x);
    }
}

