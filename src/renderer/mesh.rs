//! Tile geometry, sprite decoding and the block mesh.
//!
//! The tile mesh is built from the GMP block data: every block contributes
//! its four side faces plus a lid, projected with the engine's radial
//! projection and cut into one mesh per z-layer so that sprites can be
//! painted between the layers in the engine's order.

use super::lighting::FaceShading;
use super::*;

/// Dark fill for undrawn void regions so rare gaps do not look like render bugs.
pub(super) const VOID_COLOR: egui::Color32 = egui::Color32::from_rgb(30, 30, 36);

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
pub(super) fn sprite_world_corners(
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

/// Where does the segment from (x0, y0) to (x1, y1) hit the sprite?
///
/// The sprite is drawn as a flat rectangle in the ground plane
/// (`Sprite::Draw_59EFF0`): its pixels are 1/64 of a tile, the rectangle is
/// centred on (x, y) and turned by `angle` degrees.  The function walks the
/// segment in half-pixel steps and tests the pixel under every step, so
/// only the opaque pixels of the sprite are solid - a shot that passes
/// beside the sprite misses it.
///
/// The whole segment is swept, not only its end: the bullets move a fifth
/// of a tile per tick and the pedestrians are smaller than that, so a shot
/// that flies over a pedestrian would miss it without the sweep.
///
/// The result is the fraction of the segment (0 at the start, 1 at the end)
/// where the first opaque pixel is, so a bullet that crosses two sprites
/// takes the one it meets first.
pub(super) fn segment_hit_sprite(
    sprite: &StySprite,
    x: f32,
    y: f32,
    angle: f32,
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
) -> Option<f32> {
    let width = sprite.width as usize;
    let height = sprite.height as usize;
    if width == 0 || height == 0 || sprite.pixels.len() < width * height * 4 {
        return None;
    }
    // The rectangle of the sprite in tiles, centred on its position.
    let half_w = width as f32 / 128.0;
    let half_h = height as f32 / 128.0;

    // The segment in the sprite's own coordinate system - the inverse of
    // the rotation of `sprite_world_corners`.
    let (sin, cos) = angle.to_radians().sin_cos();
    let to_local = |wx: f32, wy: f32| -> (f32, f32) {
        let dx = wx - x;
        let dy = wy - y;
        (dx * cos - dy * sin, dx * sin + dy * cos)
    };
    let (lx0, ly0) = to_local(x0, y0);
    let (lx1, ly1) = to_local(x1, y1);

    // The quick test: the segment has to reach the rectangle at all.
    if lx0.max(lx1) < -half_w
        || lx0.min(lx1) > half_w
        || ly0.max(ly1) < -half_h
        || ly0.min(ly1) > half_h
    {
        return None;
    }

    // Walk the segment in half-pixel steps and test the pixel under every
    // step.  A pixel is 1/64 of a tile.
    let dx = lx1 - lx0;
    let dy = ly1 - ly0;
    let steps = ((dx.abs().max(dy.abs())) * 128.0).ceil().max(1.0) as usize;
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let lx = lx0 + dx * t;
        let ly = ly0 + dy * t;
        let px = (lx * 64.0 + width as f32 / 2.0).floor() as i64;
        let py = (ly * 64.0 + height as f32 / 2.0).floor() as i64;
        if px < 0 || py < 0 || px >= width as i64 || py >= height as i64 {
            continue;
        }
        let alpha = sprite.pixels[((py as usize) * width + px as usize) * 4 + 3];
        if alpha > 0 {
            return Some(t);
        }
    }
    None
}

/// Tile ids >= this are sentinels and must be skipped.
pub(super) const TILE_COUNT: usize = 992;

/// Block layer a sprite belongs to, from `Sprite::ComputeZLayer_5A1BD0`.
///
/// The engine truncates `z - 1` and adds `CheckSlopeTopInFootprint_5A1A60`.
/// A sprite standing on a fractional-height gradient slope is lifted one layer
/// so the slope's own lid does not paint over it; a slope stored in the block
/// above (`IS_SLOPE_IN_BLOCK_ABOVE`) lifts it two.
pub(super) fn sprite_layer(gmp_map: &GmpMap, x: f32, y: f32, z: f32) -> i32 {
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
pub(super) fn quad_triangle_indices(base: u32) -> [u32; 6] {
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
pub(super) enum FaceKind {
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
pub(super) const FACE_FLAGS: [[u8; 8]; 8] = [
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
pub(super) fn tile_corners(flags: u8) -> [(f32, f32); 4] {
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
pub(super) fn face_uvs(face: u16, kind: FaceKind) -> [(f32, f32); 4] {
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
pub(super) const FACE_AB: [[(f32, f32); 4]; 8] = [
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
pub(super) fn face_uv(face: u16, kind: FaceKind, a: f32, b: f32) -> (f32, f32) {
    let idx = ((face >> 13) & 7) as usize;
    let c = tile_corners(FACE_FLAGS[kind as usize][idx]);
    let e1 = (c[1].0 - c[0].0, c[1].1 - c[0].1);
    let e3 = (c[3].0 - c[0].0, c[3].1 - c[0].1);
    (c[0].0 + e1.0 * a + e3.0 * b, c[0].1 + e1.1 * a + e3.1 * b)
}

/// Texture UV for a triangular face, matching the engine's
/// `TransformTriangleUVs_46B910` / `draw_4EA190`.
///
/// Triangles do not use the per-side wall tables.  The engine hands
/// `gbh_DrawTriangle` a fixed canonical set of texel coordinates and then
/// rewrites them from the face word's own flip and rotation bits, which is
/// equivalent to mirroring `u` and then rotating the unit square.
pub(super) fn triangle_uv(face: u16, mut u: f32, mut v: f32) -> (f32, f32) {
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
pub(super) fn engine_angle(dx: f32, dy: f32) -> f32 {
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
pub(super) const TILE_PX: usize = 64;

pub(super) const ATLAS_COLS: usize = 32;

pub(super) const ATLAS_ROWS: usize = 32;

pub(super) const ATLAS_WIDTH: usize = TILE_PX * ATLAS_COLS;

pub(super) const ATLAS_HEIGHT: usize = TILE_PX * ATLAS_ROWS;

/// Half-texel inset, matching the engine's `0.5 .. 63.4999` tile UVs so
/// NEAREST sampling never bleeds into a neighbouring atlas slot.
pub(super) const TILE_UV_LO: f32 = 0.5;

pub(super) const TILE_UV_HI: f32 = 63.4999;

#[derive(Clone, Default)]
pub struct TileTextureCache {
    pub(super) atlas: Option<egui::TextureHandle>,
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
            let image =
                egui::ColorImage::from_rgba_unmultiplied([ATLAS_WIDTH, ATLAS_HEIGHT], &rgba);
            self.atlas = Some(ctx.load_texture("tile_atlas", image, egui::TextureOptions::NEAREST));
        }
        self.atlas.clone().expect("atlas was just created")
    }
}

/// Map tile-local UV coordinates (0..1) to atlas coordinates for `tile_id`.
pub(super) fn atlas_uv(tile_id: u16, u: f32, v: f32) -> egui::Pos2 {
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
pub(super) fn angle_difference(target: f32, current: f32) -> f32 {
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
pub(super) fn draw_flat_sprite(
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

/// Draw the fire of a car (`Car::SpawnDamageFireEffect_43B870`).
///
/// The fire is attached to the sprite of the car, so it sits at the place
/// of the fire in the picture of the car and turns with it.  The fire is
/// drawn over the picture of the car, so the car of the player gets its
/// fire here as well.
pub(super) fn draw_car_fire(
    ui: &mut egui::Ui,
    screen: egui::Rect,
    camera: &MapCamera,
    screen_scale: f32,
    z: f32,
    car: &mut ParkedCarSprite,
) {
    let Some(fire) = car.fire.as_mut() else {
        return;
    };
    let (dx, dy) = crate::cars::physics::rotate_vector(fire.offset, car.rotation);
    let Some(sprite) = fire.sprites.get(fire.frame) else {
        return;
    };
    let width = sprite.width as usize;
    let height = sprite.height as usize;
    if width == 0 || height == 0 {
        return;
    }
    let texture = fire.textures.get_mut(fire.frame).and_then(|slot| {
        if slot.is_none() {
            let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
            *slot = Some(
                ui.ctx()
                    .load_texture("car_fire", image, egui::TextureOptions::NEAREST),
            );
        }
        slot.as_ref().map(|t| t.id())
    });
    let Some(texture) = texture else {
        return;
    };
    draw_flat_sprite(
        ui,
        screen,
        camera,
        screen_scale,
        texture,
        sprite,
        car.x + dx,
        car.y + dy,
        z,
        car.rotation,
        1.0,
    );
}

/// Draw a beam between two points of the world.
///
/// The rocket launcher draws the beam of its shot from the launcher to the
/// rocket; the electro gun draws its arc the same way.
pub(super) fn draw_beam(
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
        vec![start + normal, end + normal, end - normal, start - normal],
        colour,
        egui::Stroke::NONE,
    ));
    // A brighter core in the middle of the beam.
    let core = egui::vec2(-delta.y, delta.x) / length * 0.6;
    painter.add(egui::Shape::convex_polygon(
        vec![start + core, end + core, end - core, start - core],
        egui::Color32::from_rgb(255, 240, 190),
        egui::Stroke::NONE,
    ));
}

/// A map object with its decoded sprite.
pub(super) struct MapObjectSprite {
    /// The record from the `MOBJ` chunk.
    pub(super) object: crate::map::MapObject,
    /// The object's graphic.
    pub(super) sprite: StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
}

/// An object the level script places (`SCRCMD_OBJ_DECSET_3D`).
pub(super) struct ScriptObjectSprite {
    /// The variable index of the object: the base-pointer index of the
    /// command that declares it (`SCR_OBJ_DATA`), the index the script
    /// names it by.  The phone triggers and the morphs are keyed by it.
    /// `usize::MAX` for objects the rebuild spawns itself (the crane
    /// power-ups).
    pub(super) var_index: usize,
    /// The object model (`objects::`).
    pub(super) model: u16,
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The height in tiles.
    pub(super) z: f32,
    /// The rotation in degrees.
    pub(super) rotation: f32,
    /// The parameter of the object - the number of clips a weapon pickup
    /// gives.
    pub(super) param: u8,
    /// The object's graphics: one frame for a static object, every frame of
    /// the animation for an animated pickup (the weapon and power-up
    /// pickups of the models 200..=244 have eight frames each).
    pub(super) sprites: Vec<StySprite>,
    /// The uploaded textures, one per frame.
    pub(super) textures: Vec<Option<egui::TextureHandle>>,
    /// The frame shown now.
    pub(super) frame: usize,
    /// How many ticks the current frame has been shown
    /// (`Object::mFrameCount`).
    pub(super) frame_counter: u8,
    /// The ticks a frame is shown (`field_3C_next_frame_max` of the code
    /// object template).
    pub(super) frame_max: u8,
    /// The removal state of the object (`Object::mRemovalState`, reG2
    /// `Source/Object_5C.hpp:40`): a live object, or one the mission
    /// cleanup scheduled for removal once it leaves the view
    /// (`RequestRemovalWhenOffScreen`, `Object_5C.cpp:3009`).
    pub(super) removal: ObjectRemoval,
}

/// The removal state of a script object (`Object::mRemovalState`, reG2
/// `Source/Object_5C.hpp:40`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ObjectRemoval {
    /// A live object (`none_0` / `requested_1`): the rebuild removes the
    /// requested objects at once, so only the live state is kept.
    #[default]
    Live,
    /// The object was scheduled by the mission cleanup and stays until it
    /// leaves the view (`when_off_screen_2`).
    WhenOffScreen,
}

impl MapRenderer {
    /// The sprites of a code object model.
    ///
    /// The gang icons (the models 287 to 293) are decoded with their red
    /// background cleared: the engine clears the pixels of palette index 1
    /// of those sprites when the definitions are built
    /// (`ObjectDefinitions::
    /// ClearColour1PixelsOfDefinitions287To293`, reG2
    /// `Source/ObjectDefinitions.cpp:1091`), so that only the logo of the
    /// gang draws over the car (`Car::AttachGangIcon_440660`).
    pub(super) fn code_object_sprites(&self, model: u16) -> Vec<StySprite> {
        let Some(definition) = crate::objects::code_object(model) else {
            return Vec::new();
        };
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return Vec::new();
        };
        let clear = crate::objects::cleared_sprite_colour(model);
        let base = bases[2] as usize + definition.base_sprite as usize;
        (0..definition.num_sprites as usize)
            .filter_map(|frame| {
                self.sty_file.parse_sprite_clearing_colour(
                    &self.pal_data,
                    base + frame,
                    crate::sty::SpritePalette::Own,
                    clear,
                )
            })
            .collect()
    }

    /// Draw the sprites that belong to block layer `layer`.
    ///
    /// The engine sorts sprites into per-layer trees (`SpriteRenderer`) and
    /// draws layer L between the blocks of L and L+1.  Future sprites (cars,
    /// powerups, ...) should be added here with [`sprite_layer`] as the key.
    pub(super) fn render_sprites_at_layer(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        self.render_bullets(ui, screen, gmp_map, layer);
        self.render_thrown(ui, screen, gmp_map, layer);
        // The skid marks lie on the ground, under the cars.
        self.render_skid_marks(ui, screen, gmp_map, layer);
        self.render_map_objects(ui, screen, gmp_map, layer);
        // The crane parts stand on the ground like the map objects, under
        // the peds and the cars.
        self.render_cranes(ui, screen, gmp_map, layer);
        // The crusher pistons and bases stand on the ground with them.
        self.render_crushers(ui, screen, gmp_map, layer);
        self.render_peds(ui, screen, gmp_map, layer);
        let player_layer = self
            .player
            .as_ref()
            .map(|player| sprite_layer(gmp_map, player.x, player.y, player.z));
        if player_layer == Some(layer) {
            self.render_player(ui, screen);
        }
    }

    /// Draw the map objects of block layer `layer`.
    ///
    /// `Map_0x370::SpawnMapObjects_4DFB90` turns every record of the `MOBJ`
    /// chunk into a physics object: it sits on the ground at its position
    /// (`FindGroundZForCoord_4E5B60`, the highest block of the column) and
    /// is drawn as a flat sprite, rotated by the object's angle.
    pub(super) fn render_map_objects(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        self.render_script_objects(ui, screen, gmp_map, layer);
        // The traffic lights stand at the crossroads, above the map.
        self.draw_traffic_lights(ui, screen, gmp_map, layer);
        if self.parked_cars.is_empty() && self.map_objects.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        // The car of the player is drawn with the player (see
        // `render_player`), so that the fire of the car is drawn over its
        // picture.
        let player_car = self.player.as_ref().and_then(|player| player.car_index());
        // Draw the parked cars first so they sit under map objects.
        for (index, car) in self.parked_cars.iter_mut().enumerate() {
            if Some(index) == player_car {
                continue;
            }
            let z = if car.z == 255.0 {
                match gmp_map.ground_z(car.x, car.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                car.z
            };
            if car.draw_layer(gmp_map, z) != layer {
                continue;
            }
            // The picture of the car: a damaged car is drawn with the
            // deltas of the style file over its picture
            // (`DamageAreaFlags::ApplyDamageDeltas_48F820`).
            let (x, y, rotation) = (car.x, car.y, car.rotation);
            let scale = car.scale;
            let (sprite, texture_slot) = car.picture();
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if texture_slot.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
                *texture_slot = Some(ui.ctx().load_texture(
                    "parked_car",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = texture_slot.as_ref().map(|t| t.id()) else {
                continue;
            };
            let z = (z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                sprite,
                x,
                y,
                z,
                rotation,
                scale,
            );
            // The gang icon on the roof of the car of a gang
            // (`Car::AttachGangIcon_440660`): attached to the centre of the
            // car and turned with it.
            if let Some(icon) = car.gang_icon.as_mut() {
                let width = icon.sprite.width as usize;
                let height = icon.sprite.height as usize;
                if width != 0 && height != 0 {
                    if icon.texture.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width, height],
                            &icon.sprite.pixels,
                        );
                        icon.texture = Some(ui.ctx().load_texture(
                            "car_gang_icon",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    if let Some(texture) = icon.texture.as_ref().map(|t| t.id()) {
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            &icon.sprite,
                            x,
                            y,
                            z,
                            rotation,
                            1.0,
                        );
                    }
                }
            }
            // The cargo of a flatbed: its picture is attached to the
            // picture of the flatbed and turned by 180 degrees
            // (`ScriptThread::SCRCMD_CAR_DECSET_503BC0`).
            if let Some(cargo) = car.cargo.as_mut() {
                let width = cargo.sprite.width as usize;
                let height = cargo.sprite.height as usize;
                if width != 0 && height != 0 {
                    if cargo.texture.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width, height],
                            &cargo.sprite.pixels,
                        );
                        cargo.texture = Some(ui.ctx().load_texture(
                            "car_cargo",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    if let Some(texture) = cargo.texture.as_ref().map(|t| t.id()) {
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            &cargo.sprite,
                            x,
                            y,
                            z,
                            rotation + 180.0,
                            1.0,
                        );
                    }
                }
            }
            // The gun on the roof of a tank, a gun jeep or a fire truck
            // (`Car::PutTankCannonOnRoof_440B10` and kin): attached a
            // little forward of the centre and turned by the turret
            // offset against the heading of the car (the water cannon
            // is mounted turned by a half turn).
            if let Some(turret) = car.turret.as_mut() {
                let width = turret.sprite.width as usize;
                let height = turret.sprite.height as usize;
                if width != 0 && height != 0 {
                    if turret.texture.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width, height],
                            &turret.sprite.pixels,
                        );
                        turret.texture = Some(ui.ctx().load_texture(
                            "tank_cannon",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    if let Some(texture) = turret.texture.as_ref().map(|t| t.id()) {
                        let (sin, cos) = rotation.to_radians().sin_cos();
                        let back = if car.model == crate::cars::models::FIRETRUK {
                            180.0
                        } else {
                            0.0
                        };
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            &turret.sprite,
                            x + sin * 0.125,
                            y + cos * 0.125,
                            z,
                            rotation + car.turret_offset + back,
                            1.0,
                        );
                    }
                }
            }
            // The fire of the damaged car (`Car::SpawnDamageFireEffect_43B870`).
            draw_car_fire(ui, screen, &camera, screen_scale, z, car);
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

    /// Advance the animation of the script objects
    /// (`Object::UpdateAnimation_5257D0`, called from the object tick):
    /// the counter goes up every tick and the frame changes once it
    /// reaches `frame_max` (`mFrameCounter >= mNextFrameMax`,
    /// `Object_5C.cpp:1607`) - the kill frenzy skull (286) shows every
    /// frame for three ticks.
    pub(super) fn update_script_object_anims(&mut self) {
        for object in &mut self.script_objects {
            if object.sprites.len() <= 1 || object.frame_max == 0 {
                continue;
            }
            object.frame_counter += 1;
            if object.frame_counter >= object.frame_max {
                object.frame_counter = 0;
                object.frame = (object.frame + 1) % object.sprites.len();
            }
        }
    }

    /// Draw the objects the level script places.
    pub(super) fn render_script_objects(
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
            // The frame shown now; an animated pickup cycles through its
            // frames (`update_script_object_anims`).
            let frame = object.frame.min(object.sprites.len().saturating_sub(1));
            let (width, height) = {
                let sprite = &object.sprites[frame];
                (sprite.width as usize, sprite.height as usize)
            };
            if width == 0 || height == 0 {
                continue;
            }
            if object.textures[frame].is_none() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &object.sprites[frame].pixels,
                );
                object.textures[frame] = Some(ui.ctx().load_texture(
                    "script_object",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = object.textures[frame].as_ref().map(|t| t.id()) else {
                continue;
            };
            // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to 1/64-tile
            // steps.
            let z = (object.z * 64.0).round() / 64.0;
            let (x, y, rotation) = (object.x, object.y, object.rotation);
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &object.sprites[frame],
                x,
                y,
                z,
                rotation,
                1.0,
            );
        }
    }

    /// The engine's screen scale (`Camera::field_60_screen_scale.x`).
    ///
    /// `Camera::UpdateBoundaries_435B90` sets it to the window width times
    /// the camera zoom, and `MapRenderer::ProjectVert_46BC70` divides it by
    /// `cam_z + 8 - z`, which is the pixel size of one tile.  The engine
    /// holds the number of tiles on the screen fixed and scales the tiles to
    /// the resolution; the rebuild does the same at 640 pixels, but its
    /// camera zooms out on a wider window (`camera::adaptive_zoom`), so the
    /// tiles keep the classic pixel size and more of the city shows - there
    /// the scale is the constant `640 * ENGINE_DEFAULT_ZOOM`.
    pub(super) fn screen_scale(&self, screen_width: f32) -> f32 {
        screen_width * self.camera.zoom
    }

    /// Build the whole visible map as a single textured mesh.
    ///
    /// Kept for tests; the live renderer uses [`Self::build_mesh_layers`] to
    /// draw one mesh per z-layer so sprites can be interleaved at the engine's
    /// layer boundaries.
    #[cfg(test)]
    pub(super) fn build_mesh(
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
    pub(super) fn build_mesh_layers(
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
        //
        // The range is not clamped to the map: a cell outside the map - the
        // void behind the last city sprites - draws the block of the edge
        // column it clamps to (`Map_0x370::GetBlockClamped`, reG2
        // `Source/map_0x370.cpp:821`), so the city runs to the edge of the
        // view instead of ending in emptiness (the engine's
        // `MapRenderer::RenderBlockAt` looks its block up this way, reG2
        // `Source/MapRenderer.cpp:3468`).
        let max_half = screen.width().max(screen.height()) * 0.5;
        let scale_min = screen_scale / cam_height;
        let r = (max_half / scale_min).ceil() as i32 + 2;
        let min_x = (self.camera.center_x - r as f32).floor() as i32;
        let max_x = (self.camera.center_x + r as f32).ceil() as i32;
        let min_y = (self.camera.center_y - r as f32).floor() as i32;
        let max_y = (self.camera.center_y + r as f32).ceil() as i32;

        let mut mesh = egui::Mesh::with_texture(texture);

        let project = |wx: f32, wy: f32, z: f32| -> egui::Pos2 {
            let depth = cam_height - z;
            let inv = depth.max(0.001).recip();
            let s = screen_scale * inv;
            egui::pos2((wx - cam_x) * s + center.x, (wy - cam_y) * s + center.y)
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

            // Gather cells with a block at this absolute level.  A cell
            // outside the map clamps to the edge column, so the void behind
            // the last city sprites draws the edge block instead of staying
            // empty (`Map_0x370::GetBlockClamped`).
            let mut cells: Vec<(i32, i32, &BlockInfo)> = Vec::new();
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    if let Some(b) = gmp_map.block_at_clamped(x, y, zb) {
                        cells.push((x, y, b));
                    }
                }
            }
            // Far (outer) cells first -> near cells last, so nearer geometry
            // paints over farther geometry.
            //
            // The distance is the true radial distance from the camera centre
            // to the cell's centre, not the Chebyshev (`max(|dx|,|dy|)`) one
            // and not the distance to its corner: the projection scales a
            // cell by `1 / (cam_z + 8 - z)` around the centre, so two cells
            // that project to overlapping pixels are ordered by how far they
            // are from the centre along the view.  Chebyshev ties cells that
            // sit on the same diagonal ring but at different radii - e.g.
            // (126,120) and (127,120) around a camera at (126,122) are both 2
            // tiles away in Chebyshev terms but 2.0 and 2.24 in radius - and
            // the corner ties whenever the camera sits at a half-tile x
            // between two columns (164.5 is equidistant from the corners 164
            // and 165 but not from the centres 164.5 and 165.5).  Either tie
            // makes the stable sort paint a farther cell's wall over a nearer
            // cell's lid, which is the "sides showing through the lids"
            // artifact.
            cells.sort_by(|&(ax, ay, _), &(bx, by, _)| {
                let dax = ax as f32 + 0.5 - self.camera.center_x;
                let day = ay as f32 + 0.5 - self.camera.center_y;
                let dbx = bx as f32 + 0.5 - self.camera.center_x;
                let dby = by as f32 + 0.5 - self.camera.center_y;
                let da = dax * dax + day * day;
                let db = dbx * dbx + dby * dby;
                db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
            });

            for &(x, y, block) in &cells {
                let xf = x as f32;
                let yf = y as f32;
                // Gradient slope lid heights.  Partial blocks keep the full
                // block height, so `slope` is `None` for them.
                let slope = slope_gradient(block.slope_type);
                let top_h = |x_off: f32, y_off: f32| slope.map_or(1.0, |s| s.height(x_off, y_off));
                let top_z = |x_off: f32, y_off: f32| z_bot + top_h(x_off, y_off);

                // Partial blocks (slope indices 53-61) occupy a sub-rectangle
                // of the cell but keep the full block height.  Their faces sit
                // on that rectangle's edges, and the tile UVs are cropped to
                // the matching part of the texture, exactly like the engine's
                // `DrawPartialBlock*` functions (which call `draw_4F3FB0` +
                // `Set_UV_4F4190` with the sub-rectangle's fractions).
                let (px0, px1, py0, py1) =
                    partial_block_rect(block.slope_type).unwrap_or((0.0, 1.0, 0.0, 1.0));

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
                        [(1.0, y0), (1.0 - h0, y0), (1.0 - h1, y1), (1.0, y1)],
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
                        [(x0, 1.0), (x0, 1.0 - h0), (x1, 1.0 - h1), (x1, 1.0)],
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

                    // The ordinary walls of a diagonal block are culled exactly
                    // like the normal pass below: a wall the camera is behind
                    // (`xf + 1.0 < cam_x` fails for the east wall, and so on)
                    // would otherwise paint over the cut face, which is drawn
                    // before the walls for types 47/48 - the side showing
                    // through the diagonal corner.
                    match slope_idx {
                        // Solid to the east and south, cut faces north-west.
                        45 => {
                            if xf + 1.0 < cam_x {
                                add_right(&mut mesh, block.right, 1.0, 0.0, 1.0, 1.0, 1.0);
                            }
                            if block.left != 0 {
                                let pts = [p(ne_b), p(ne_t), p(sw_t), p(sw_b)];
                                let angle = engine_angle(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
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
                            if yf + 1.0 < cam_y {
                                add_bottom(&mut mesh, block.bottom, 0.0, 1.0, 1.0, 1.0, 1.0);
                            }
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
                            if xf >= cam_x {
                                add_left(&mut mesh, block.left, 0.0, 0.0, 1.0, 1.0, 1.0);
                            }
                            if block.right != 0 {
                                let pts = [p(nw_t), p(nw_b), p(se_b), p(se_t)];
                                let angle = engine_angle(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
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
                            if yf + 1.0 < cam_y {
                                add_bottom(&mut mesh, block.bottom, 0.0, 1.0, 1.0, 1.0, 1.0);
                            }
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
                                let angle = engine_angle(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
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
                            if xf + 1.0 < cam_x {
                                add_right(&mut mesh, block.right, 1.0, 0.0, 1.0, 1.0, 1.0);
                            }
                            if yf >= cam_y {
                                add_top(&mut mesh, block.top, 0.0, 1.0, 0.0, 1.0, 1.0);
                            }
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
                            if xf >= cam_x {
                                add_left(&mut mesh, block.left, 0.0, 0.0, 1.0, 1.0, 1.0);
                            }
                            if block.right != 0 {
                                let pts = [p(ne_t), p(ne_b), p(sw_b), p(sw_t)];
                                let angle = engine_angle(pts[1].x - pts[0].x, pts[1].y - pts[0].y);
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
                            if yf >= cam_y {
                                add_top(&mut mesh, block.top, 0.0, 1.0, 0.0, 1.0, 1.0);
                            }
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

                    let cut_face = if west_corner { block.left } else { block.right };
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
                    // The two ordinary walls are culled like every other wall:
                    // only the side the camera is on draws.
                    let add_away_wall = |mesh: &mut egui::Mesh| {
                        if west_corner {
                            if xf + 1.0 < cam_x {
                                add_right(mesh, block.right, 1.0, 0.0, 1.0, h[1], h[2]);
                            }
                        } else if xf >= cam_x {
                            add_left(mesh, block.left, 0.0, 0.0, 1.0, h[0], h[3]);
                        }
                    };
                    let add_other_wall = |mesh: &mut egui::Mesh| {
                        if special == 0 || special == 1 {
                            if yf + 1.0 < cam_y {
                                add_bottom(mesh, block.bottom, 0.0, 1.0, 1.0, h[3], h[2]);
                            }
                        } else if yf >= cam_y {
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
                        let slots = [[1usize, 2, 3, 1], [0, 2, 2, 3], [0, 1, 2, 0], [3, 0, 1, 3]]
                            [(slope_idx - 49) as usize];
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
                // opposite is flat is suppressed in the normal pass.
                //
                // Every wall only draws from the side it faces, flat or not:
                // the engine's `draw_*` functions cull a face whose projected
                // top/bottom vertices invert, which for a vertical wall is
                // exactly "the camera is behind this wall" (`edge_west` is the
                // west wall's own x, and so on).  A wall facing away is never
                // visible, but painting it anyway lets it land on top of a
                // nearer front-facing face - a diagonal cut face, another
                // cell's lid - because the painter's order is by cell and
                // layer, not by face.  Culling it here keeps only the faces
                // the camera can see; a wall at the cull boundary is edge-on
                // and zero-width, so it comes and goes without popping.
                if block.left != 0
                    && (block.right == 0 || !right_flat || left_flat)
                    && edge_west >= cam_x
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
                    && edge_east < cam_x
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
                    && edge_north >= cam_y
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
                    && edge_south < cam_y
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
}

/// Render a flat sprite stretched from `from` to `to`, keeping the
/// sprite's width: the flame thrower draws its flame beam as one sprite
/// extended along the beam rather than single flames.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_flat_sprite_beam(
    ui: &mut egui::Ui,
    screen: egui::Rect,
    camera: &MapCamera,
    screen_scale: f32,
    texture: egui::TextureId,
    sprite: &StySprite,
    from: (f32, f32),
    to: (f32, f32),
    z: f32,
) {
    let width = sprite.width as usize;
    let height = sprite.height as usize;
    if width == 0 || height == 0 {
        return;
    }
    let dx = to.0 - from.0;
    let dy = to.1 - from.1;
    let length = (dx * dx + dy * dy).sqrt();
    if length < 1e-3 {
        draw_flat_sprite(
            ui,
            screen,
            camera,
            screen_scale,
            texture,
            sprite,
            from.0,
            from.1,
            z,
            0.0,
            1.0,
        );
        return;
    }
    let dir_x = dx / length;
    let dir_y = dy / length;
    let perp = (-dir_y, dir_x);
    let half_width = sprite.height as f32 / 64.0 / 2.0;
    let perp_p = (perp.0 * half_width, perp.1 * half_width);
    let world_corners = [
        (from.0 - perp_p.0, from.1 - perp_p.1),
        (to.0 - perp_p.0, to.1 - perp_p.1),
        (to.0 + perp_p.0, to.1 + perp_p.1),
        (from.0 + perp_p.0, from.1 + perp_p.1),
    ];
    let cam_height = camera.depth + 8.0;
    let center = screen.center();
    let depth = (cam_height - z).max(0.001);
    let scale = screen_scale * depth.recip();
    let mut positions = [egui::Pos2::ZERO; 4];
    for (i, (wx, wy)) in world_corners.iter().enumerate() {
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
    ui.painter_at(screen).add(mesh);
}
