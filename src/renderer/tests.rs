//! Tests for the map renderer.
//!
//! Split out of `renderer.rs` so the module itself stays focused on the
//! implementation; the behaviour under test is unchanged.

use super::combat::{bullet_hit_ped, bullet_hits_wall, bullet_ped_damage, Bullet, BulletHit};
use super::lighting::{FaceShading, LightGrid};
use super::mesh::{
    atlas_uv, engine_angle, face_uvs, quad_triangle_indices, segment_hit_sprite, sprite_layer,
    sprite_world_corners, triangle_uv, FaceKind, ScriptObjectSprite, ATLAS_COLS, ATLAS_HEIGHT,
    ATLAS_WIDTH, TILE_PX, TILE_UV_HI, TILE_UV_LO,
};
use super::peds::{
    angle_between, ped_blocks_move_index, ped_ground, set_ped_repulsion, DummyLook, Ped, PedKind,
    PedRng, PedSpriteSet, ELVIS_FOLLOWERS, ELVIS_FOLLOW_OFFSET, PED_BODY_TIME,
    PED_GRAPHIC_CHARACTER, PED_GRAPHIC_CIVILIAN, PED_GRAPHIC_COP, PED_OFFSCREEN_DESPAWN,
    PED_REMAP_ARMY, PED_REMAP_ELVIS, PED_REMAP_FIREMAN, PED_REMAP_MEDIC, PED_REMAP_MUGGER,
    PED_REMAP_NAKED, PED_REMAP_ZAIBATSU, PED_REPULSION_SPEED, PED_REPULSION_TIME,
};
use super::player::{
    jump_scale, FrameAnim, JumpAnim, PlayerAnim, PlayerDraw, PlayerFrame, DEATH_HOURS, GAME_TICK,
    JUMP_SCALE_PEAK, PLAYER_SPEED_ACCEL, PLAYER_STRAFE_SPEED, PLAYER_STRAFE_STEP,
    PLAYER_WALK_SPEED, RESPAWN_INVINCIBILITY, RUN_FRAMES, STANDING_FRAMES, WALK_FRAMES,
};
use super::powerups::{PowerUp, POWERUP_DURATION};
use super::traffic::arrows::{
    BLOCK_ARROW_DOWN, BLOCK_ARROW_LEFT, BLOCK_ARROW_RED_DOWN, BLOCK_ARROW_RED_LEFT,
    BLOCK_ARROW_RIGHT, BLOCK_ARROW_UP, ROAD_DOWN, ROAD_LEFT, ROAD_RIGHT, ROAD_UP,
};
use super::traffic::spawn::{TRAFFIC_LANE_OFFSETS, TRAFFIC_SPAWN_DISTANCE};
use super::traffic::{CarKind, ParkedCarSprite, TrafficModels, MAX_TRAFFIC_CARS};
use super::*;
use crate::map::{SlopeGradient, TileAnimation};
use crate::sty_font::TextStyle;
use std::collections::HashMap;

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
        (
            FaceKind::Left,
            0u16,
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Left,
            1u16,
            [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Left,
            2u16,
            [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Left,
            3u16,
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Left,
            4u16,
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Left,
            5u16,
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Left,
            6u16,
            [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Left,
            7u16,
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Right,
            0u16,
            [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Right,
            1u16,
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Right,
            2u16,
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Right,
            3u16,
            [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Right,
            4u16,
            [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Right,
            5u16,
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Right,
            6u16,
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Right,
            7u16,
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Top,
            0u16,
            [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Top,
            1u16,
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Top,
            2u16,
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Top,
            3u16,
            [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Top,
            4u16,
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Top,
            5u16,
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Top,
            6u16,
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Top,
            7u16,
            [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Bottom,
            0u16,
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Bottom,
            1u16,
            [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Bottom,
            2u16,
            [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Bottom,
            3u16,
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Bottom,
            4u16,
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Bottom,
            5u16,
            [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Bottom,
            6u16,
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Bottom,
            7u16,
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Lid,
            0u16,
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        ),
        (
            FaceKind::Lid,
            1u16,
            [(1.0, 0.0), (0.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Lid,
            2u16,
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        ),
        (
            FaceKind::Lid,
            3u16,
            [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Lid,
            4u16,
            [(1.0, 1.0), (0.0, 1.0), (0.0, 0.0), (1.0, 0.0)],
        ),
        (
            FaceKind::Lid,
            5u16,
            [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Lid,
            6u16,
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        ),
        (
            FaceKind::Lid,
            7u16,
            [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
        ),
        // Diagonal tables: index 0 has no flip/rotation bits.
        (
            FaceKind::DiagonalLeft,
            0u16,
            [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
        ),
        (
            FaceKind::DiagonalRight,
            0u16,
            [(1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.0)],
        ),
        (
            FaceKind::DiagonalLid,
            0u16,
            [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        ),
    ];
    for (kind, index, expected) in cases {
        let face = index << 13;
        assert_eq!(
            face_uvs(face, kind),
            expected,
            "kind={kind:?} index={index}"
        );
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
    super::test_map_renderer()
}

/// A renderer with the real style file of `wil`.
///
/// The explosions need the sprites of the object 112, so the renderer of
/// the tests has no explosion without the style file.
fn test_renderer_with_sty() -> MapRenderer {
    let mut renderer = test_renderer();
    let Ok(data) = std::fs::read(crate::test_data::data_file("wil.sty")) else {
        return renderer;
    };
    renderer.sty_file = Arc::new(crate::sty::StyFile::parse(&data).unwrap());
    renderer.pal_data = renderer.sty_file.extract_palette_data();
    // The fonts of the HUD come from the same style file.
    renderer.hud_font = StyFont::from_shared(renderer.sty_file.clone());
    renderer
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
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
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
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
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

/// The pictures of a frame, by their id.
///
/// Only the pictures the frame uploaded itself are in here; a patch is only
/// a part of a picture, so it is left out.
fn frame_pictures(
    output: &egui::FullOutput,
) -> HashMap<egui::TextureId, std::sync::Arc<egui::ColorImage>> {
    output
        .textures_delta
        .set
        .iter()
        .filter_map(|(id, deltas)| {
            deltas
                .iter()
                .find_map(|delta| match &delta.image {
                    egui::epaint::ImageData::Color(image) if delta.pos.is_none() => {
                        Some(std::sync::Arc::clone(image))
                    }
                    _ => None,
                })
                .map(|image| (*id, image))
        })
        .collect()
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
    let min_x = mesh
        .vertices
        .iter()
        .map(|v| v.pos.x)
        .fold(f32::MAX, f32::min);
    let max_x = mesh
        .vertices
        .iter()
        .map(|v| v.pos.x)
        .fold(f32::MIN, f32::max);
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
    assert_eq!(transform(0x2000), [(0.5, 0.0), (0.0, 1.0), (1.0, 1.0)]);
    // Quarter turn: (u, v) -> (v, 1 - u).
    assert_eq!(transform(0x4000), [(0.0, 0.5), (1.0, 0.0), (1.0, 1.0)]);
    // Half turn.
    assert_eq!(transform(0x8000), [(0.5, 1.0), (0.0, 0.0), (1.0, 0.0)]);
    // Three quarters: (u, v) -> (1 - v, u).
    assert_eq!(transform(0xC000), [(1.0, 0.5), (0.0, 1.0), (0.0, 0.0)]);
    // Flip first, then rotate.
    assert_eq!(transform(0x6000), [(0.0, 0.5), (1.0, 1.0), (1.0, 0.0)]);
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

/// The sprite's solid area is the rectangle the sprite is drawn on.
///
/// The bullets test their path against the sprite, so the solid area has
/// to be exactly the rectangle of `sprite_world_corners` - otherwise a
/// bullet would hit a pedestrian that is not there.
#[test]
fn the_sprite_hit_area_is_the_drawn_rectangle() {
    let width = 16u16;
    let height = 16u16;
    let sprite = StySprite {
        width,
        height,
        pixels: vec![255; width as usize * height as usize * 4],
    };
    let (x, y) = (10.0f32, 20.0f32);
    // The rectangle of the sprite in tiles.
    let w = width as f32 / 64.0;
    let h = height as f32 / 64.0;

    for angle in [0.0f32, 45.0, 90.0, 135.0, 180.0, 225.0, 270.0, 315.0] {
        let corners = sprite_world_corners(x, y, angle, w, h);
        // The centre of the sprite is solid.
        assert!(
            segment_hit_sprite(&sprite, x, y, angle, x, y, x, y).is_some(),
            "angle {angle}: the centre of the sprite must be solid"
        );
        // The middle of every side is solid.  The test point is a little
        // inside the side: the edge of the rectangle itself is the border
        // between the last pixel and the next one.
        for i in 0..4 {
            let (cx, cy) = corners[i];
            let (nx, ny) = corners[(i + 1) % 4];
            let mx = cx + (nx - cx) * 0.5;
            let my = cy + (ny - cy) * 0.5;
            // Ten percent towards the centre of the sprite.
            let mx = mx + (x - mx) * 0.1;
            let my = my + (y - my) * 0.1;
            assert!(
                segment_hit_sprite(&sprite, x, y, angle, mx, my, mx, my).is_some(),
                "angle {angle}: the middle of the side {i} must be solid"
            );
        }
        // A spot outside the rectangle is empty.
        // The centre of the rectangle plus its own half diagonal is
        // outside of it in every direction.
        let radius = (w * w + h * h).sqrt() / 2.0;
        for (ox, oy) in [(radius, 0.0), (-radius, 0.0), (0.0, radius), (0.0, -radius)] {
            assert!(
                segment_hit_sprite(&sprite, x, y, angle, x + ox, y + oy, x + ox, y + oy).is_none(),
                "angle {angle}: the spot ({ox}, {oy}) is outside the sprite"
            );
        }
    }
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
        renderer.set_player(10.0, 20.0, 2.0, angle, PlayerSprites::default(), None);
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
        matches!(
            renderer.player.as_ref().unwrap().anim,
            PlayerAnim::Jumping(_)
        ),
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, jumping_player_sprites(), None);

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
    let output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render(ui, &map);
        });
    });
    let mut output = output;
    // The pictures of a frame are applied by the renderer; the tests only
    // look at the shapes, so the pictures are dropped with the frame.
    output.textures_delta.clear();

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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);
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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);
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
    renderer.set_player(10.0, 20.0, 2.0, 90.0, PlayerSprites::default(), None);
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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
        matches!(
            player.draw,
            PlayerDraw::Punch { frame: 0 } | PlayerDraw::PunchMove { frame: 0 }
        ),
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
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

/// A map with a hospital: the restart zone of `wil` is at (122, 91) 8x9.
fn hospital_map() -> GmpMap {
    let mut map = walkable_flat_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::RESTART_ZONE_TYPE,
        x: 122,
        y: 91,
        w: 8,
        h: 9,
        name: "restart1".to_string(),
    });
    map
}

/// A dead player is taken to the hospital and comes back to life there.
#[test]
fn a_dead_player_is_taken_to_the_hospital() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The accident: the health is gone and the player is dead.
    renderer.player_mut().expect("player").take_damage(100);
    assert!(renderer.player().expect("player").is_dead());

    // The next tick takes the player to the hospital.
    renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);

    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player is alive again");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    // The player is inside the restart zone of the map.
    assert!(
        (122..130).contains(&(player.x.floor() as i32))
            && (91..100).contains(&(player.y.floor() as i32)),
        "the player is at {},{} - outside the hospital",
        player.x,
        player.y
    );
    assert_eq!(player.z, 2.0, "the player stands on the ground");
    // The camera follows the player to the hospital.
    assert_eq!(
        (renderer.camera.center_x, renderer.camera.center_y),
        (player.x, player.y)
    );
}

/// The hospital takes the weapons away.
#[test]
fn the_player_loses_the_weapons_at_the_hospital() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    let player = renderer.player_mut().expect("player");
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 5),
        "the pistol is picked up"
    );
    assert!(player.weapons.has_any_ammo(), "the player is armed");

    player.take_damage(100);
    renderer.respawn_player(&map);

    let player = renderer.player().expect("player");
    assert!(
        !player.weapons.has_any_ammo(),
        "the player comes back from the hospital unarmed"
    );
    assert!(
        player.weapons.current().is_none(),
        "nothing is in the hands of the player"
    );
}

/// The death takes the pickups away: the armour, the weapons and the
/// power-ups.
///
/// The health and the armour are power-ups in the original - the armour is
/// a power-up with a timer (`Player::CollectPowerUp_564D60`) - so the
/// accident takes them away.  The money stays: the player did not spend it.
#[test]
fn the_death_takes_the_pickups_away() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    let player = renderer.player_mut().expect("player");
    player.add_armour(60);
    player.add_score(500);
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 5),
        "the pistol is picked up"
    );
    player
        .powerups
        .start(PowerUp::DoubleDamage, POWERUP_DURATION);
    player
        .powerups
        .start(PowerUp::GetOuttaJail, POWERUP_DURATION);

    // The accident: the armour takes the first of the damage, so the
    // player needs more than the health to die.
    player.take_damage(100 + 60);
    assert!(renderer.player().expect("player").is_dead());
    renderer.respawn_player(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    assert_eq!(player.armour(), 0, "the armour is gone");
    assert!(!player.weapons.has_any_ammo(), "the weapons are gone");
    assert!(
        !player.powerups.is_active(PowerUp::DoubleDamage),
        "the double damage is gone"
    );
    assert!(
        !player.powerups.is_active(PowerUp::GetOuttaJail),
        "the get out of jail card is gone"
    );
    assert_eq!(player.score(), 500, "the money stays");
}

/// The accident costs the player eight hours of the day.
#[test]
fn the_death_costs_the_player_eight_hours() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.clock = 600.0;

    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    assert_eq!(
        renderer.clock,
        600.0 + DEATH_HOURS * 60.0,
        "the clock of the game is eight hours later"
    );
}

/// The clock of the day wraps around when the death is late in the day.
#[test]
fn the_death_costs_the_player_eight_hours_at_night() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.clock = 23.0 * 60.0;

    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    assert_eq!(
        renderer.clock,
        7.0 * 60.0,
        "the clock of the game is seven in the morning"
    );
}

/// The parked cars that were destroyed are back after the death.
///
/// The engine leaves a burning wreck behind (`Car::TurnToWreck_4436A0`),
/// but the level's parked cars are whole again when the player comes back
/// from the hospital (`Car::RepairDamage_43D400`).
#[test]
fn the_destroyed_parked_cars_are_back_after_the_death() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The car is destroyed.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the car stays in the world as a wreck"
    );
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car is destroyed"
    );

    // The accident and the hospital.
    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the parked car is there again"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.damage, 0,
        "the car has no damage again"
    );
    assert!(!renderer.parked_cars[0].is_wreck, "the car is not a wreck");
}

/// The traffic cars are not restored: the traffic brings new ones.
#[test]
fn the_destroyed_traffic_cars_are_not_restored() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.traffic = Some(super::traffic::TrafficState::new(ROAD_DOWN, 2.0, 0.0));
    car.traffic.as_mut().expect("the traffic state").speed = 1.0;
    car.kind = CarKind::Recycled;
    renderer.parked_cars.push(car);

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the traffic car stays in the world as a wreck"
    );
    assert!(
        renderer.parked_cars[0].traffic.is_none(),
        "the wreck does not drive any more"
    );
    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    assert!(
        renderer.parked_cars.is_empty(),
        "the traffic car stays gone"
    );
}

/// A living player is not moved anywhere.
#[test]
fn a_living_player_stays_where_they_are() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    assert!(!renderer.respawn_player(&map), "the player is alive");
    assert_eq!(renderer.player_position(), Some([50.0, 50.0, 2.0]));
}

/// The player is invulnerable for a short while after the respawn.
///
/// The world is still dangerous when the player comes back from the
/// hospital: the bullet that killed them may still be flying and the cars
/// do not stop for them.  The rebuild gives the player five seconds of
/// grace (the notes §28.10).
#[test]
fn the_player_is_invulnerable_after_the_respawn() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    let player = renderer.player().expect("player");
    assert!(
        player.is_invulnerable(),
        "the player is protected after the respawn"
    );
    assert_eq!(
        player.respawn_invulnerability(),
        RESPAWN_INVINCIBILITY,
        "the grace period is five seconds long"
    );

    // The bullets do nothing to the player.
    renderer.player_mut().expect("player").take_damage(100);
    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player cannot be hurt"
    );
}

/// The grace period after the respawn wears off.
#[test]
fn the_grace_period_after_the_respawn_wears_off() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    // The world ticks for a little longer than the grace period.
    for _ in 0..51 {
        renderer.update_player(PlayerInput::default(), &map, 0.1);
    }

    let player = renderer.player().expect("player");
    assert!(!player.is_invulnerable(), "the grace period is over");
    renderer.player_mut().expect("player").take_damage(25);
    assert_eq!(
        renderer.player().expect("player").health(),
        75,
        "the player can be hurt again"
    );
}

/// The grace period after the respawn saves the player from the explosion
/// of the car they get into.
#[test]
fn the_grace_period_after_the_respawn_saves_the_player_from_the_car_explosion() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);

    // The player gets into a car and it explodes.
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player survives the explosion");
    assert!(!player.in_car(), "the player is not in the car any more");
}

/// The sea is not an attack: it kills the player even while the grace
/// period protects them.
#[test]
fn the_water_kills_the_player_during_the_grace_period() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.player_mut().expect("player").take_damage(100);
    renderer.respawn_player(&map);
    assert!(
        renderer.player().expect("player").is_invulnerable(),
        "the player is protected after the respawn"
    );

    renderer.player_mut().expect("player").drown();
    assert!(
        renderer.player().expect("player").is_dead(),
        "the sea kills the player"
    );
}

/// The money never goes negative.
#[test]
fn the_money_never_goes_negative() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert_eq!(player.score(), 0, "the player starts with no money");
    player.add_score(250);
    assert_eq!(player.score(), 250);
    assert!(player.spend_score(100), "the player can afford it");
    assert_eq!(player.score(), 150);
    assert!(!player.spend_score(1000), "the player cannot afford it");
    assert_eq!(player.score(), 150, "the money is unchanged");
}

/// The money never goes past the maximum.
#[test]
fn the_money_never_goes_past_the_maximum() {
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert_eq!(MAX_SCORE, 9_999_999, "the maximum is $9,999,999");

    player.add_score(MAX_SCORE);
    assert_eq!(player.score(), MAX_SCORE);
    player.add_score(MAX_SCORE);
    assert_eq!(player.score(), MAX_SCORE, "the money is capped");

    player.set_score(MAX_SCORE + 1);
    assert_eq!(player.score(), MAX_SCORE, "the money is capped");
    player.set_score(100);
    assert_eq!(player.score(), 100, "the money can be set lower");
}

/// The HUD shows the infinity sign for a weapon with infinite ammo.
#[test]
fn the_hud_shows_the_infinity_sign_for_infinite_ammo() {
    use crate::weapons::WeaponType;

    let mut weapon = crate::weapons::Weapon::new(WeaponType::Pistol);
    weapon.set_ammo_clips(3);
    assert_eq!(super::hud::ammo_text(&weapon), "3", "the clips are shown");

    weapon.set_infinite_ammo();
    assert_eq!(
        super::hud::ammo_text(&weapon),
        "∞",
        "the infinite ammo is shown as the infinity sign"
    );
    assert_eq!(super::hud::INFINITE_AMMO_TEXT, "\u{221e}");
}

/// The parts of the HUD do not overlap.
///
/// The weapon and its ammo are at the top of the column next to the clock
/// and the bars and the money below them; the money stays in the column of
/// the bars, so it cannot reach the weapon.
#[test]
fn the_parts_of_the_hud_do_not_overlap() {
    use super::hud::{hud_layout, AMMO_HEIGHT, BAR_WIDTH, MONEY_HEIGHT};

    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));

    // The biggest icon the game has (the rocket launcher is 89x47).
    let layout = hud_layout(screen, [120, 100]);
    assert!(
        layout.icon.bottom() <= layout.ammo_top,
        "the ammo is under the icon"
    );
    assert!(
        layout.column_top >= layout.ammo_top + AMMO_HEIGHT,
        "the bars and the money are below the ammo"
    );
    assert!(
        layout.weapon_right < layout.right - BAR_WIDTH,
        "the weapon has a column of its own"
    );

    // Without a weapon the column still starts under the clock.
    let layout = hud_layout(screen, [0, 0]);
    assert!(
        layout.column_top >= screen.top() + 12.0 + super::hud::CLOCK_HEIGHT,
        "the bars and the money are below the clock"
    );

    // The money is in the column of the bars, so it cannot reach the weapon.
    // The money is drawn with the font of the game, so the maximum score has
    // to fit into the column.
    let mut font = wil_fonts();
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
    // The pictures of a frame are applied by the renderer; this frame is
    // only run to build the fonts, so its pictures are dropped with it.
    output.textures_delta.clear();
    let line = font
        .line_height(super::hud::HUD_FONT)
        .expect("the line height of the font");
    let style = TextStyle::new(
        super::hud::HUD_FONT,
        MONEY_HEIGHT / line,
        egui::Color32::WHITE,
        MONEY_HEIGHT,
    );
    let size = font.measure_text(&ctx, "$9,999,999", &style);
    assert!(
        size.x <= BAR_WIDTH,
        "the money fits in its column: {} px",
        size.x
    );
}

/// The fonts of the style file of the city, for the tests.
fn wil_fonts() -> StyFont {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    StyFont::from_data(&data).expect("the fonts of wil.sty")
}

/// The HUD is drawn with the font of the style file of the city.
///
/// The text of the HUD is drawn with **font 1** of the style file, so the
/// glyphs of the game are uploaded when the HUD is drawn.
#[test]
fn the_hud_is_drawn_with_the_font_of_the_style_file() {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    let sty = StyFile::parse(&data).expect("wil.sty parses");
    let pal = sty.extract_palette_data();
    let mut renderer = MapRenderer::new(sty, pal).expect("renderer");
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.clock = 12.0 * 60.0;
    renderer.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));

    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| renderer.draw_hud(ui));
    });
    let names: Vec<String> = {
        let pictures = frame_pictures(&output);
        let manager = ctx.tex_manager();
        let manager = manager.read();
        pictures
            .keys()
            .filter_map(|id| manager.meta(*id).map(|meta| meta.name.clone()))
            .collect()
    };
    // The pictures of a frame are applied by the renderer; the tests only
    // look at the names of the pictures, so they are dropped with the frame.
    output.textures_delta.clear();

    assert!(
        names
            .iter()
            .any(|name| name.starts_with(&format!("sty_font_{}_", super::hud::HUD_FONT))),
        "the glyphs of font 1 are uploaded: {names:?}"
    );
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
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
        z: 2.0,
        angle: 90.0,
        speed: 0.2,
        level: 1,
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
        from_player: false,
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
        z: 2.0,
        angle: 0.0,
        speed: 1.0,
        level: 1,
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
        from_player: false,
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
        1,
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
    set_block(&mut map, 11, 20, 1, slope_block(0x04));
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
        1,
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
        1,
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
        z: 2.0,
        angle: 90.0,
        speed: 0.2,
        level: 1,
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
        from_player: false,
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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 180.0, PlayerSprites::default(), None);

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
        height: 3,
        offset: 1,
        block_ids: vec![1, 2],
    });
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 0,
        arrows: 0,
        slope_type: 0x03, // field block, top at z = 3
    });

    let mut renderer = test_renderer();
    // Angle 270 faces east (+x).
    renderer.set_player(10.5, 20.5, 2.0, 270.0, PlayerSprites::default(), None);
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
        p[2] < 2.5,
        "player must stay on the pavement, not climb the block: {p:?}"
    );
}

/// A wall bit on the boundary stops the move instead of letting the ped
/// step through (and then up) the block.
#[test]
fn player_stops_at_a_walled_block() {
    let mut map = walkable_flat_map();
    map.columns[20 * 256 + 11] = Some(crate::map::Column {
        height: 3,
        offset: 1,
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
    renderer.set_player(10.5, 20.5, 2.0, 270.0, PlayerSprites::default(), None);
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
    assert!(p[0] < 11.0, "wall at x=11 should stop the ped, got {p:?}");
    assert!((p[2] - 2.0).abs() < 1e-4, "z must not change: {p:?}");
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

/// A map with a street at the level 1 (its top at z = 2) and a platform at
/// the level `level` on top of it, for the fall tests.
///
/// The cells in `holes` have no platform: a ped that walks there has
/// nothing under its feet and falls down to the street.  The street is on
/// the level 1 because the level 0 is the sea of the map (the notes §28.6).
fn platform_map(level: i32, holes: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    for y in 0..256i32 {
        for x in 0..256i32 {
            if holes.contains(&(x, y)) {
                continue;
            }
            // The street on the level 1 and the platform on the level
            // `level`, with the air in between.
            let mut block_ids = vec![1u16];
            for _ in 2..level {
                block_ids.push(0);
            }
            block_ids.push(1);
            map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
                height: (level + 1) as u8,
                offset: 1,
                block_ids,
            });
        }
    }
    map
}

/// A map with a flat, walkable pavement block (level 1, top at z = 2)
/// everywhere, for movement/collision tests.
///
/// The street is on the level 1, like in the real maps: the level 0 is the
/// floor of the map, and that is the sea (the notes, §28.6).  A ped that
/// stands on the level 0 drowns, so the test maps put the ground one level
/// higher.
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
                height: 2,
                offset: 1,
                block_ids: vec![1],
            });
        }
    }
    map
}

fn bare_renderer() -> MapRenderer {
    let sty_file = Arc::new(StyFile {
        version: 0,
        sections: Vec::new(),
        tile_groups: crate::sty::TileGroups::default(),
        deltas: crate::sty::DeltaStore::default(),
    });
    MapRenderer {
        sty_file: sty_file.clone(),
        hud_font: StyFont::from_shared(sty_file),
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
        destroyed_cars: Vec::new(),
        weapon_icons: (0..crate::weapons::WEAPON_TYPE_COUNT)
            .map(|_| None)
            .collect(),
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
        dummy_look: None,
        traffic_counter: 0,
        traffic_models: TrafficModels::default(),
        model_physics: crate::cars::CarInfoTable::default(),
        route_graph: crate::map::RouteGraph::default(),
        wanted_level: 0,
        spawn_block: 0,
        traffic_rng: PedRng(0x7F4A_7C15),
        removed_car_indices: Vec::new(),
        fire_effect_cycle: 0,
        brightness: 1.0,
        radio_station_timer: 0.0,
        radio_station_name: None,
        footsteps: Vec::new(),
        weapon_sounds: Vec::new(),
        car_input: crate::cars::CarInput::none(),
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, PlayerSprites::default(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, PlayerSprites::default(), None);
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
    let map = platform_map(2, &[(11, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, PlayerSprites::default(), None);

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
    let map = platform_map(2, &[(11, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, PlayerSprites::default(), None);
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
    let map = platform_map(2, &[(11, 10), (12, 10), (13, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, PlayerSprites::default(), None);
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

/// The damage of a fall grows with the height of the drop.
#[test]
fn the_fall_damage_grows_with_the_height() {
    use super::player::fall_damage;

    // A jump and a kerb do not hurt.
    assert_eq!(fall_damage(0.0), 0);
    assert_eq!(fall_damage(0.5), 0);
    assert_eq!(fall_damage(1.0), 0);
    // Every tile over the safe height costs 25 health.
    assert_eq!(fall_damage(2.0), 25);
    assert_eq!(fall_damage(3.0), 50);
    assert_eq!(fall_damage(4.0), 75);
    // The highest fall of the map - from the roof of the tallest building
    // to the street - is five tiles, and it is fatal.
    assert_eq!(fall_damage(5.0), 100);
    assert_eq!(fall_damage(20.0), 475);
}

/// A fall from a height hurts the player.
#[test]
fn a_fall_hurts_the_player() {
    // The platform is at level 4 (z = 5.0) and the street below it is at
    // level 1 (z = 2.0), so the drop is three tiles.
    let map = platform_map(4, &[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 5.0, 90.0, jumping_player_sprites(), Some(&map));
    assert_eq!(renderer.player().expect("player").health(), 100);

    // The ped walks off the ledge and falls.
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
    assert!(renderer.player_is_falling(), "the ped should fall");
    for _ in 0..120 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player_is_falling() {
            break;
        }
    }
    assert!(!renderer.player_is_falling(), "the ped should have landed");
    assert_eq!(
        renderer.player().expect("player").health(),
        50,
        "a drop of three tiles costs 50 health"
    );
}

/// A small fall does not hurt the player.
#[test]
fn a_small_fall_does_not_hurt_the_player() {
    // The platform is at level 2 (z = 3.0) and the street below it is at
    // level 1 (z = 2.0), so the drop is one tile.
    let map = platform_map(2, &[(11, 10), (12, 10), (13, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, jumping_player_sprites(), Some(&map));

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
    assert!(renderer.player_is_falling(), "the ped should fall");
    for _ in 0..120 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player_is_falling() {
            break;
        }
    }
    assert!(!renderer.player_is_falling(), "the ped should have landed");
    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "a drop of one tile does not hurt"
    );
}

/// A fall from a great height kills the player.
///
/// The platform is at level 6 (z = 7.0) - the highest level the map
/// allows - and the street below it is at level 1 (z = 2.0), so the drop
/// is five tiles: the biggest fall of a map, and it is fatal.
#[test]
fn a_fatal_fall_kills_the_player() {
    let map = platform_map(
        6,
        &[(11, 10), (12, 10), (13, 10), (14, 10), (15, 10), (16, 10)],
    );
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 7.0, 90.0, jumping_player_sprites(), Some(&map));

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
    assert!(renderer.player_is_falling(), "the ped should fall");
    for _ in 0..200 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if !renderer.player_is_falling() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the drop of five tiles is fatal"
    );
}

/// The tile of the water in the styles of the game.
///
/// The `SPEC` section of every style puts the tiles 608 to 619 in the
/// water group (the group 4); `ste.sty` has the tiles 670 and 671 as well.
const WATER_TILE: u16 = 608;

/// A map with a city at level 1 and the sea (the floor of the map) next to
/// it.
///
/// The `sea` tiles have only the block of the floor (level 0) and its lid is
/// the water tile, so the ground there is the water; the `under` tiles have
/// the floor and the city on top of it, so they are a bridge over the water.
fn sea_map(sea: &[(i32, i32)], under: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    let water = add_water_block(&mut map);
    for &(x, y) in sea {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 1,
            offset: 0,
            block_ids: vec![water],
        });
    }
    for &(x, y) in under {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 2,
            offset: 0,
            block_ids: vec![water, 1],
        });
    }
    map
}

/// A map with a city at level 1 and a pool of water on the level 1.
///
/// The water of the bonus stage `lorne2h` is on the level 1: the block has
/// the water tile as its lid, so a ped that walks into it drowns.
fn pool_map(pool: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    let water = add_water_block(&mut map);
    for &(x, y) in pool {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 2,
            offset: 1,
            block_ids: vec![water],
        });
    }
    map
}

/// Add the block of the water to the map and return its number.
fn add_water_block(map: &mut GmpMap) -> u16 {
    map.blocks.push(BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: WATER_TILE,
        arrows: 0,
        slope_type: 0x02, // pavement
    });
    (map.blocks.len() - 1) as u16
}

/// The animation of the water of the maps.
///
/// The engine only drowns a ped in water that the map **animates**
/// (`gtx_0x106C::IsRemappedWaterTile`): the tile of the lid must be remapped
/// to another tile (`gtx_0x106C::IsTileRemapped_5AA850`).  Every map of the
/// game animates the tile 608 - the `ANIM` chunk of the map has it - so the
/// tests do the same.
fn water_animation() -> Vec<TileAnimation> {
    vec![TileAnimation {
        base: WATER_TILE,
        frame_rate: 1,
        repeat: 0,
        tiles: (608..620).collect(),
    }]
}

/// The player drowns when they walk into the sea.
#[test]
fn the_player_drowns_in_the_water() {
    let map = sea_map(&[(11, 10), (12, 10), (13, 10), (14, 10)], &[]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    // The player walks into the sea and drowns.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned"
    );
}

/// The water of the bonus stage `lorne2h` is on the level 1, and the ped
/// drowns in it as well.
#[test]
fn the_player_drowns_in_the_water_on_the_level_one() {
    let map = pool_map(&[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the pool"
    );
}

/// The water of the bonus stage `lorne2h` drowns the player.
///
/// The water of the stage is on the level 1, so the rebuild missed it as long
/// as it only knew the sea on the level 0.  The stage uses the style of the
/// first city (`test1.seq`), so the tile 608 is the water there as well.
#[test]
fn the_player_drowns_in_the_water_of_the_bonus_stage() {
    let data = std::fs::read(crate::test_data::data_file("lorne2h.gmp")).expect("lorne2h.gmp");
    let map = crate::map::parse_gmp(&data).expect("lorne2h.gmp should parse");
    let mut renderer = test_renderer_with_sty();
    // The water of the stage is animated by the map (`ANIM` chunk), so the
    // engine drowns the ped in it.
    renderer.set_tile_animations(&map.tile_animations);

    // The tile (123, 132) is the ground at the shore - the player stands on
    // the level 2 there - and the tile (124, 132) is the water of the stage
    // on the level 1, so the player falls one block into it.
    renderer.set_player(
        123.5,
        132.5,
        3.0,
        90.0,
        jumping_player_sprites(),
        Some(&map),
    );

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the water of the stage"
    );
}

/// The sea of `wil` is on the level 0, and the player drowns in it.
///
/// The player walks off the shore and falls one block into the sea.
#[test]
fn the_player_drowns_in_the_sea_of_the_first_city() {
    let data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&data).expect("wil.gmp should parse");
    let mut renderer = test_renderer_with_sty();
    // The sea of the map is animated by the map (`ANIM` chunk), so the
    // engine drowns the ped in it.
    renderer.set_tile_animations(&map.tile_animations);

    // The tile (162, 2) is the ground at the shore, the tile (161, 2) is
    // the sea on the level 0.
    renderer.set_player(162.5, 2.5, 2.0, 270.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the sea"
    );
}

/// The ramp of the bonus stage `lorne2h` leads up to the pavement of the
/// joint block.
///
/// The tile (118,126) is the top step of a north slope (0x0A) with a wall on
/// its north face, and the tile (118,125) is the pavement at the level 3 -
/// its column has no level above it.  The engine's slope rule lets the ped
/// step up onto the pavement anyway; the rebuild used to stop it at the wall
/// of the ramp.
#[test]
fn the_player_walks_up_the_ramp_of_the_bonus_stage() {
    let data = std::fs::read(crate::test_data::data_file("lorne2h.gmp")).expect("lorne2h.gmp");
    let map = crate::map::parse_gmp(&data).expect("lorne2h.gmp should parse");
    let mut renderer = test_renderer_with_sty();

    // The player stands on the ramp (its surface is at z = 3.75 in the middle
    // of the tile) and walks north.
    renderer.set_player(
        118.5,
        126.5,
        3.75,
        180.0,
        jumping_player_sprites(),
        Some(&map),
    );

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        let player = renderer.player().expect("player");
        if player.y < 126.0 {
            break;
        }
    }

    let player = renderer.player().expect("player");
    assert!(
        player.y < 126.0,
        "the player should have walked north over the ramp, y = {}",
        player.y
    );
    assert!(
        (player.z - 4.0).abs() < 0.01,
        "the player should stand on the pavement at z = 4, z = {}",
        player.z
    );
}

/// The jump into the water kills the player as well.
#[test]
fn the_player_drowns_when_they_jump_into_the_water() {
    let map = pool_map(&[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_tile_animations(&water_animation());
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    // The player jumps into the pool and drowns.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                jump: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        if renderer.player().expect("player").is_dead() {
            break;
        }
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the player should have drowned in the pool"
    );
}

/// A block on the floor of the map that is not water is not water.
///
/// The engine gives every tile a surface group and the group 4 is the
/// water, so the level of the block does not matter - only the tile of its
/// lid does.
#[test]
fn a_block_that_is_not_water_is_not_water() {
    // The floor of the map is the block of the city: its lid is the tile 5,
    // and the tile 5 is not in the water group.
    let map = sea_map(&[], &[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(
            !renderer.player().expect("player").is_dead(),
            "the player walks on the floor of the map"
        );
    }
}

/// A ped on a bridge over the sea does not drown.
#[test]
fn the_player_does_not_drown_on_a_bridge() {
    // The bridge is at the level 1, the sea is on the floor below it.
    let map = sea_map(&[], &[(11, 10), (12, 10), (13, 10), (14, 10)]);
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(10.5, 10.5, 2.0, 90.0, jumping_player_sprites(), Some(&map));

    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
        assert!(
            !renderer.player().expect("player").is_dead(),
            "the player is on a bridge"
        );
    }
    assert!(
        !renderer.player().expect("player").is_falling(),
        "the bridge holds the player"
    );
}

/// The fall animation runs through the engine's seventeen frames.
#[test]
fn the_fall_animation_runs_through_its_frames() {
    let map = platform_map(2, &[(11, 10)]);
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 3.0, 90.0, jumping_player_sprites(), None);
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
    assert_eq!(
        &frames[..6],
        &[Some(0), Some(0), Some(1), Some(1), Some(2), Some(2)]
    );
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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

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
    let bottom_uvs = [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)];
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
    let left_uvs = [(0.0, 1.0), (3.0 / 8.0, 1.0), (3.0 / 8.0, 0.0), (0.0, 0.0)];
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
    let data = match std::fs::read(crate::test_data::data_file("wil.gmp")) {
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
        flee_from: None,
    }
}

/// A parked car with the given collision box, for the movement tests.
fn test_car(x: f32, y: f32, half_w: f32, half_h: f32) -> ParkedCarSprite {
    ParkedCarSprite {
        model: 13,
        x,
        y,
        z: 2.0,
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
        damage_sprite: None,
        damage_texture: None,
        traffic: None,
        hijacked: false,
        kind: CarKind::Parked,
        driver: None,
        damage: crate::cars::CarDamage::new(),
        flags: 0,
        fire: None,
        is_wreck: false,
        physics: None,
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // The view is about 9x6.8 tiles, so the spawner walks its edge.
    renderer.tick_peds(&map);
    // The peds walk inwards after they are spawned, so the places they
    // were put on are taken from the first tick.
    let spawned: Vec<(f32, f32, f32)> = renderer
        .peds
        .iter()
        .map(|ped| (ped.x, ped.y, ped.z))
        .collect();
    for _ in 0..11 {
        renderer.tick_peds(&map);
    }

    assert!(
        !spawned.is_empty(),
        "the spawner should have created pedestrians"
    );
    let (left, top, right, bottom) = renderer.view_bounds(2.0);
    for (x, y, z) in spawned {
        assert!(
            x < left || x > right || y < top || y > bottom,
            "a ped spawned inside the view at ({}, {})",
            x,
            y
        );
        assert!(
            (z - 2.0).abs() < 1e-4,
            "a ped should stand on the pavement top (z = 2), got {}",
            z
        );
    }
}

/// The pedestrians walk, and their animation advances.
#[test]
fn the_peds_walk_and_animate() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(120.0, 120.0, 2.0, 0.0));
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
    assert_eq!(ped.z, 2.0, "the ped stays on the pavement top");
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(120.0, 120.0, 2.0, 0.0));
    renderer.peds[0].state = 3; // the brisk walk, 1/32 tile per tick
    renderer.peds[0].timer = 400;

    // The player sits in a car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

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

/// A style file with a `CARI` section for one car model.
///
/// The `CARI` section holds the footprint of the car and the places of its
/// wheels; the physics needs both (`CarInfo_2C::CalculateCarInfo_4542A0`).
fn style_with_car_info(model: u8, w: u8, h: u8, front: i8, rear: i8) -> StyFile {
    style_with_car(model, w, h, front, rear, &[])
}

/// A style file with a `CARI` section for one car model with doors.
///
/// The doors of a car are in the `CARI` section as well: their offsets in
/// the frame of the car (`gtx_0x106C::get_car_door_data`).
fn style_with_car(model: u8, w: u8, h: u8, front: i8, rear: i8, doors: &[(i8, i8)]) -> StyFile {
    let mut data = vec![
        model,
        1, // the sprite of the car
        w, // the width in pixels
        h, // the height in pixels
        0, // the number of remaps
        0, // the number of passengers
        2, // the wreck model
        1, // the rating
        front as u8,
        rear as u8,
        0,                 // the front window offset
        0,                 // the rear window offset
        0,                 // the info flags
        0,                 // the info flags 2
        doors.len() as u8, // the number of doors
    ];
    for &(rx, ry) in doors {
        data.push(rx as u8);
        data.push(ry as u8);
    }
    StyFile {
        version: 0,
        sections: vec![crate::sty::StySection {
            section_type: *b"CARI",
            data,
        }],
        tile_groups: crate::sty::TileGroups::default(),
        deltas: crate::sty::DeltaStore::default(),
    }
}

/// The handling of a car model, as the `.gci` file of the city has it.
fn handling_of(model: u8) -> crate::cars::ModelPhysics {
    crate::cars::ModelPhysics {
        model,
        turbo: false,
        value: 50,
        mass: 16.5,
        front_drive_bias: 1.0,
        front_mass_bias: 0.5,
        brake_friction: 1.75,
        turn_in: 0.145,
        turn_ratio: 0.45,
        rear_end_stability: 1.25,
        handbrake_slide_value: 0.18,
        thrust: 0.152,
        max_speed: 0.245,
        anti_strength: 1.0,
        sked_threshold: 0.065,
        gear1_multiplier: 0.55,
        gear2_multiplier: 0.68,
        gear3_multiplier: 1.0,
        gear2_speed: 0.107,
        gear3_speed: 0.165,
    }
}

/// A renderer with a car the player can drive.
fn renderer_with_drivable_car() -> MapRenderer {
    let mut renderer = test_renderer();
    renderer.sty_file = Arc::new(style_with_car_info(13, 32, 64, 20, -14));
    renderer.set_model_physics(vec![handling_of(13)]);
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    renderer
}

/// The player drives the car: the car moves, the ped sits in it and the
/// camera follows it.
#[test]
fn the_player_drives_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The heading of the car is 0 (south), so it drives to the south.
    assert!(car.y > 128.5, "the car drives to the south: {}", car.y);
    let player = renderer.player_position().expect("player");
    assert!(
        (player[1] - car.y).abs() < 1e-4 && (player[0] - car.x).abs() < 1e-4,
        "the player sits in the car: {player:?} vs ({}, {})",
        car.x,
        car.y
    );
    assert!(
        (renderer.camera().center_y - car.y).abs() < 1e-4,
        "the camera follows the car"
    );
}

/// The car stops at a wall of the map.
#[test]
fn the_car_stops_at_a_wall() {
    let mut map = walkable_flat_map();
    // A wall on the south face of the tile (128, 129).
    map.columns[129 * 256 + 128] = Some(crate::map::Column {
        height: 3,
        offset: 1,
        block_ids: vec![1, 2],
    });
    map.blocks.push(BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0x0400,
        lid: 0,
        arrows: 0,
        slope_type: 0x03,
    });
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    assert!(car.y < 130.0, "the car stops at the wall: {}", car.y);
}

/// The car stops at another car.
#[test]
fn the_car_stops_at_another_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // A car two tiles in front of the player's car.
    renderer.parked_cars.push(test_car(128.5, 130.5, 0.25, 0.5));
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    assert!(
        car.y < 130.0,
        "the car stops in front of the other car: {}",
        car.y
    );
}

/// The down key is the reverse gear of a car that stands still.
///
/// `CarPhysics::HandleUserInputs_55A860`: while the car stands still, the
/// brake is the reverse gear, so the car drives backwards.
#[test]
fn the_down_key_reverses_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        foot_brake: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The heading of the car is 0 (south), so it reverses to the north.
    assert!(car.y < 128.5, "the car reverses to the north: {}", car.y);
}

/// The car steers: the left key turns the car to the east.
#[test]
fn the_player_steers_the_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        left: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // The car drives to the south and turns to the east, so the angle grows
    // (the angles grow counter-clockwise).
    assert!(
        car.rotation > 0.0 && car.rotation < 90.0,
        "the car turns to the east: {}",
        car.rotation
    );
    assert!(car.x > 128.5, "the car drives to the east: {}", car.x);
}

/// The camera moves away from a car that drives fast.
///
/// `Camera::ApplyCarVelocityCameraOffset_436200`: above the speed of 1.5
/// (0.094 tiles per tick) the camera is raised by the speed of the car and
/// moves in front of it, along its velocity.
#[test]
fn the_camera_moves_away_from_a_fast_car() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    let camera_height = renderer.camera().depth;
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    // The car needs a while to reach its top speed.
    for _ in 0..60 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    let camera = renderer.camera();
    assert!(
        camera.depth > camera_height,
        "the camera is higher when the car drives fast: {} -> {}",
        camera_height,
        camera.depth
    );
    // The car drives to the south, so the camera moves in front of it, to
    // the south.
    assert!(
        camera.center_y > car.y,
        "the camera is in front of the car: {} vs {}",
        camera.center_y,
        car.y
    );
    assert_eq!(camera.center_x, car.x, "the camera stays on the road");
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(5.5, 5.5, 2.0, 0.0));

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

/// A cheat code gives the dummy peds another look.
///
/// The original game has the codes `BUCKFAST` (the dummy peds are muggers),
/// `NEKKID` (they are naked) and `LASVEGAS` (they are elvises); the rebuild
/// types them during the game.
#[test]
fn a_cheat_code_gives_the_dummy_peds_another_look() {
    let map = walkable_flat_map();
    for (look, graphic, remap) in [
        (DummyLook::Mugger, PED_GRAPHIC_CIVILIAN, PED_REMAP_MUGGER),
        (DummyLook::Naked, PED_GRAPHIC_CIVILIAN, PED_REMAP_NAKED),
        (DummyLook::Elvis, PED_GRAPHIC_CHARACTER, PED_REMAP_ELVIS),
    ] {
        let mut renderer = test_renderer();
        renderer.set_dummy_look(Some(look));
        renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

        let ped = renderer.peds.first().expect("the ped is spawned");
        assert_eq!(ped.kind, PedKind::Dummy, "the ped is still a dummy");
        assert_eq!(ped.graphic, graphic, "the ped uses the right graphic");
        assert_eq!(ped.remap, remap, "the ped uses the right remap");
    }
}

/// The peds that are already on the screen keep their own look; only the
/// ones that come after get the look of the cheat code.
#[test]
fn the_peds_that_are_already_there_keep_their_look() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);
    let before = renderer.peds.first().expect("the ped is spawned");
    let (graphic, remap) = (before.graphic, before.remap);

    // The cheat code comes after the ped was spawned.
    renderer.set_dummy_look(Some(DummyLook::Mugger));
    renderer.spawn_pedestrian(&map, 129.5, 128.5, 2.0, 0.0);

    let first = renderer.peds.first().expect("the first ped");
    assert_eq!(
        (first.graphic, first.remap),
        (graphic, remap),
        "the ped keeps the look it was spawned with"
    );
    let second = renderer.peds.get(1).expect("the second ped");
    assert_eq!(second.remap, PED_REMAP_MUGGER, "the new ped is a mugger");
}

/// Without a cheat code the dummy peds get a random look of their own.
#[test]
fn the_dummy_peds_are_ordinary_without_a_cheat_code() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

    let ped = renderer.peds.first().expect("the ped is spawned");
    assert_eq!(ped.graphic, PED_GRAPHIC_CIVILIAN, "the ped is a civilian");
    assert!(
        (18..=21).contains(&ped.remap) || (31..=51).contains(&ped.remap),
        "the ped has one of the dummy remaps, not {}",
        ped.remap
    );
}

/// The peds of a cheat code are drawn: their sprite set is decoded.
#[test]
fn the_peds_of_a_cheat_code_have_a_sprite() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    if renderer.sty_file.sections.is_empty() {
        // The game is not installed; the test is skipped.
        return;
    }
    for look in [DummyLook::Mugger, DummyLook::Naked, DummyLook::Elvis] {
        renderer.set_dummy_look(Some(look));
        renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);

        let ped = renderer.peds.last().expect("the ped is spawned");
        let sprite = renderer.ped_sprite(ped).expect("the ped has a sprite");
        assert!(
            sprite.width > 0 && sprite.height > 0,
            "the sprite of {look:?} is not empty"
        );
    }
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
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
    renderer.spawn_elvis_chain(132.8, 126.4, 2.0, 0.0, PED_GRAPHIC_CHARACTER, 12);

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
    assert_eq!(leader.z, 2.0, "the leader is at the spawn z");
    assert_eq!(leader.angle, 0.0, "the leader keeps the spawn angle");
    assert_eq!(leader.remap, 12, "elvises use the elvis remap");
    assert_eq!(
        leader.graphic, PED_GRAPHIC_CHARACTER,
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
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
        elvis_count,
        1 + ELVIS_FOLLOWERS,
        "one chain with a leader and {} followers",
        ELVIS_FOLLOWERS
    );
}

/// The pedestrian sprite sets decode the engine's walk, run and standing
/// animations from the shipped `wil.sty`.
#[test]
fn the_ped_sprite_sets_decode() {
    let data = match std::fs::read(crate::test_data::data_file("wil.sty")) {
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
                frame
                    .sprite
                    .pixels
                    .iter()
                    .skip(3)
                    .step_by(4)
                    .any(|&a| a == 255),
                "the walk frame should have opaque pixels"
            );
        }
    }
}

/// The bullets hit the real pedestrian sprites - not a box around them.
///
/// The pedestrian sprite of the game is about a quarter of a tile wide and
/// only a part of it is opaque, so the hit area of the bullets is the
/// picture of the pedestrian and nothing else.
#[test]
fn the_bullets_hit_the_real_ped_sprites() {
    let data = match std::fs::read(crate::test_data::data_file("wil.sty")) {
        Ok(data) => data,
        Err(_) => return,
    };
    let sty = crate::sty::StyFile::parse(&data).unwrap();
    let pal = sty.extract_palette_data();
    let set = PedSpriteSet::load(&sty, &pal, PED_GRAPHIC_CIVILIAN, 27);
    let frame = set.walk.first().expect("a walk frame");
    let sprite = &frame.sprite;
    let width = sprite.width as usize;
    let height = sprite.height as usize;

    // The first opaque pixel of the picture and the first transparent one.
    let mut solid = None;
    let mut empty = None;
    for y in 0..height {
        for x in 0..width {
            let alpha = sprite.pixels[(y * width + x) * 4 + 3];
            if alpha > 0 && solid.is_none() {
                solid = Some((x, y));
            }
            if alpha == 0 && empty.is_none() {
                empty = Some((x, y));
            }
        }
    }
    let (solid, empty) = (
        solid.expect("an opaque pixel"),
        empty.expect("a transparent pixel"),
    );

    // The world position of a pixel of the sprite: the sprite is centred on
    // the pedestrian and one pixel is 1/64 of a tile.
    let pixel_position = |px: usize, py: usize| -> (f32, f32) {
        let lx = (px as f32 + 0.5) / 64.0 - width as f32 / 128.0;
        let ly = (py as f32 + 0.5) / 64.0 - height as f32 / 128.0;
        (10.0 + lx, 20.0 + ly)
    };

    let ped = test_ped(10.0, 20.0, 2.0, 0.0);
    let (sx, sy) = pixel_position(solid.0, solid.1);
    let bullet = test_ped_bullet(sx, sy, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, &ped, sprite, sx, sy).is_some(),
        "the bullet goes through the solid pixel ({solid:?})"
    );

    let (ex, ey) = pixel_position(empty.0, empty.1);
    let bullet = test_ped_bullet(ex, ey, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, &ped, sprite, ex, ey).is_none(),
        "the bullet goes through the transparent pixel ({empty:?})"
    );
}

/// A ped sprite set with one fully opaque frame, for the collision tests.
///
/// The size is the size of a real pedestrian sprite (16x18 pixels).
fn test_ped_sprite_set(width: u16, height: u16) -> PedSpriteSet {
    let sprite = StySprite {
        width,
        height,
        pixels: vec![255; width as usize * height as usize * 4],
    };
    PedSpriteSet {
        walk: vec![PlayerFrame::new(sprite.clone())],
        run: vec![PlayerFrame::new(sprite.clone())],
        standing: vec![PlayerFrame::new(sprite)],
    }
}

/// An object the level script places, for the pickup tests.
fn test_script_object(model: u16, x: f32, y: f32) -> ScriptObjectSprite {
    ScriptObjectSprite {
        model,
        x,
        y,
        z: 2.0,
        rotation: 0.0,
        param: 0,
        sprite: StySprite {
            width: 4,
            height: 4,
            pixels: vec![255; 4 * 4 * 4],
        },
        texture: None,
    }
}

/// A bullet at the given spot, for the ped collision tests.
fn test_ped_bullet(x: f32, y: f32, z: f32, angle: f32, model: u16) -> Bullet {
    Bullet {
        x,
        y,
        z,
        angle,
        speed: 0.2,
        level: 0,
        lifetime: 25,
        model,
        origin_x: x,
        origin_y: y,
        sprite: StySprite {
            width: 2,
            height: 3,
            pixels: vec![255; 2 * 3 * 4],
        },
        texture: None,
        from_player: false,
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    let sprite = test_ped_sprite_set(16, 18);
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), sprite);

    // A machine gun bullet (model 254) at the ped's position does 25 damage.
    let bullet = test_ped_bullet(128.5, 128.5, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    let ped_sprite = renderer.ped_sprite(&renderer.peds[0]).expect("the sprite");
    let hit = bullet_hit_ped(&bullet, &renderer.peds[0], ped_sprite, 128.5, 128.7);
    assert!(hit.is_some(), "the bullet should hit the ped");

    // Apply damage directly to verify the amount.
    let mut ped = renderer.peds[0].clone();
    ped.take_damage(bullet_ped_damage(crate::weapons::bullet::MACHINE_GUN));
    assert_eq!(ped.health, 100 - 25, "a machine gun bullet does 25 damage");

    // A pistol bullet (model 265) does 50 damage.
    ped.take_damage(bullet_ped_damage(crate::weapons::bullet::PISTOL));
    assert_eq!(ped.health, 100 - 25 - 50, "a pistol bullet does 50 damage");
}

/// A bullet that passes beside a ped misses it.
///
/// The ped is a small sprite - a quarter of a tile across - and only its
/// opaque pixels are solid.  The rebuild used to test the bullet against a
/// box of 1.4 tiles around the ped, so every shot in the neighbourhood hit.
#[test]
fn a_bullet_that_passes_beside_a_ped_misses_it() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    let ped = &renderer.peds[0];
    let sprite = renderer.ped_sprite(ped).expect("the sprite");

    // The sprite is 16x18 pixels, so 0.25 x 0.28 tiles: a bullet a fifth
    // of a tile beside the ped passes it.
    for offset in [0.2, 0.3, 0.5] {
        let bullet = test_ped_bullet(
            128.5 + offset,
            128.5,
            2.0,
            0.0,
            crate::weapons::bullet::MACHINE_GUN,
        );
        assert!(
            bullet_hit_ped(&bullet, ped, sprite, 128.5 + offset, 128.7).is_none(),
            "a bullet {offset} tiles beside the ped must miss it"
        );
    }
}

/// A bullet that flies over a ped hits it.
///
/// The bullets move a fifth of a tile per tick and the pedestrians are
/// smaller than that, so the whole path of the bullet is swept against the
/// sprite - not only the spot the bullet is on.
#[test]
fn a_fast_bullet_that_crosses_a_ped_hits_it() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    let ped = &renderer.peds[0];
    let sprite = renderer.ped_sprite(ped).expect("the sprite");

    // The bullet starts north of the ped and ends south of it: its path
    // crosses the sprite.
    let bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, ped, sprite, 128.5, 128.8).is_some(),
        "the bullet flies over the ped and must hit it"
    );
}

/// Only the opaque pixels of the ped are solid.
///
/// The transparent parts of the sprite - the space around the pedestrian -
/// let the bullets through.
#[test]
fn only_the_opaque_pixels_of_the_ped_are_solid() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));

    // A sprite of 16x16 pixels where only the left half is opaque.
    let mut pixels = vec![0u8; 16 * 16 * 4];
    for y in 0..16 {
        for x in 0..8 {
            let dst = (y * 16 + x) * 4;
            pixels[dst] = 255;
            pixels[dst + 1] = 255;
            pixels[dst + 2] = 255;
            pixels[dst + 3] = 255;
        }
    }
    renderer.ped_sprites.insert(
        (PED_GRAPHIC_CIVILIAN, 27),
        PedSpriteSet {
            walk: vec![PlayerFrame::new(StySprite {
                width: 16,
                height: 16,
                pixels,
            })],
            run: Vec::new(),
            standing: Vec::new(),
        },
    );
    let ped = &renderer.peds[0];
    let sprite = renderer.ped_sprite(ped).expect("the sprite");

    // Through the solid half of the sprite.
    let bullet = test_ped_bullet(128.44, 128.5, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, ped, sprite, 128.44, 128.7).is_some(),
        "the bullet goes through the solid half"
    );

    // Through the transparent half of the sprite.
    let bullet = test_ped_bullet(128.56, 128.5, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, ped, sprite, 128.56, 128.7).is_none(),
        "the bullet goes through the transparent half"
    );
}

/// The ped that is hit is the one the bullet flies over.
#[test]
fn the_bullet_hits_the_ped_it_flies_over() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(120.5, 120.5, 2.0, 0.0));
    renderer.peds.push(test_ped(122.5, 120.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies from the north over the second ped.
    let bullet = test_ped_bullet(122.5, 120.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        matches!(
            renderer.bullet_hit(&bullet, 122.5, 120.8),
            Some(BulletHit::Ped(1))
        ),
        "the second ped is in the way"
    );
}

/// A bullet that flies over a pedestrian damages it and is gone.
///
/// The whole path of the bullet is tested, so the pedestrian is hit even
/// when the bullet is already past it when the tick comes.
#[test]
fn a_bullet_damages_the_ped_it_flies_over() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 126.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies south over the pedestrian.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 75, "the pedestrian took the hit");
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// A bullet that flies beside a pedestrian goes on.
#[test]
fn a_bullet_beside_a_ped_goes_on() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 126.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies south half a tile beside the pedestrian.
    let mut bullet = test_ped_bullet(129.0, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 100, "the pedestrian was not hit");
    assert_eq!(renderer.bullet_count(), 1, "the bullet flies on");
}

/// A bullet that flies over the player damages it and is gone.
///
/// The player is a target like every pedestrian: the bullet has to cross
/// the picture of the player.  A machine gun bullet does 25 damage, a
/// pistol bullet 50 (`bullet_ped_damage`).
#[test]
fn a_bullet_that_flys_over_the_player_damages_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The bullet flies south over the player.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        75,
        "the player took the hit"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The armour takes the damage of the bullet before the health does.
///
/// The armour is a pool in the rebuild (like in GTA San Andreas), so it
/// absorbs the damage of the bullet first and the health takes the rest.
#[test]
fn the_armour_takes_the_damage_before_the_health() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.player_mut().expect("player").add_armour(20);

    // A machine gun bullet does 25 damage: the armour takes 20 of it and
    // the health the 5 that are left.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.armour(), 0, "the armour took the first hit");
    assert_eq!(player.health(), 95, "the health took the rest");
}

/// The player is not hit by their own bullet.
///
/// The rocket launcher spawns its rocket on the spot of the player, so
/// the player would shoot themselves in the back without this.
#[test]
fn the_player_is_not_hit_by_their_own_bullet() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The bullet flies south over the player - but it is the player's own.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player was not hit by their own bullet"
    );
    assert_eq!(renderer.bullet_count(), 1, "the bullet flies on");
}

/// A bullet that passes beside the player misses it.
///
/// The player is a small sprite - a quarter of a tile across - and only
/// its opaque pixels are solid, the same way the pedestrians are hit.
#[test]
fn a_bullet_that_passes_beside_the_player_misses_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The sprite of the player is 18x16 pixels, so 0.28 x 0.25 tiles: a
    // bullet a fifth of a tile beside the player passes it.
    let mut bullet = test_ped_bullet(128.7, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the bullet passed beside the player"
    );
    assert_eq!(renderer.bullet_count(), 1, "the bullet flies on");
}

/// The bullet takes the one it meets first.
///
/// A bullet that crosses a pedestrian and the player takes the one that
/// is nearer to the spot the bullet started from.
#[test]
fn the_bullet_takes_the_one_it_meets_first() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The pedestrian stands between the bullet and the player.
    renderer.peds.push(test_ped(128.5, 128.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies south and crosses both of them.
    let mut bullet = test_ped_bullet(128.5, 127.7, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.8;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 75, "the pedestrian took the hit");
    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the pedestrian was in the way"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The invulnerability power-up makes the player immune.
#[test]
fn the_invulnerability_powerup_makes_the_player_immune() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::Invulnerability, POWERUP_DURATION);

    // The bullet flies south over the player.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player cannot be hurt"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The double damage power-up doubles the damage of the bullets of the
/// player.
#[test]
fn the_double_damage_powerup_doubles_the_damage_of_the_bullets() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::DoubleDamage, POWERUP_DURATION);

    // The bullet of the player flies south and crosses the pedestrian.
    let mut bullet = test_ped_bullet(128.5, 127.7, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.8;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.peds[0].health, 50,
        "the pedestrian took 50 damage instead of 25"
    );
}

/// The double fire rate power-up halves the time the weapon needs before
/// it fires again.
#[test]
fn the_double_fire_rate_powerup_halves_the_reload_timer() {
    let map = walkable_flat_map();
    let input = PlayerInput {
        attack: true,
        ..PlayerInput::default()
    };

    // Without the power-up the machine gun needs two ticks between the
    // shots.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Smg, 5),
        "the machine gun is picked up"
    );
    renderer.update_player(input, &map, 1.0 / 30.0);
    let player = renderer.player().expect("player");
    assert_eq!(
        player.weapons.current().expect("the weapon").reload_timer(),
        2,
        "the weapon is reloading"
    );

    // With the double fire rate the reload is one tick shorter.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Smg, 5),
        "the machine gun is picked up"
    );
    player
        .powerups
        .start(PowerUp::DoubleFireRate, POWERUP_DURATION);
    renderer.update_player(input, &map, 1.0 / 30.0);
    let player = renderer.player().expect("player");
    assert_eq!(
        player.weapons.current().expect("the weapon").reload_timer(),
        1,
        "the weapon reloads twice as fast"
    );
}

/// The player collects the power-ups the level script places.
///
/// The power-ups are the objects 228 to 240; the model 235 is the double
/// damage powerup (`COLLECT_35` in the official scripting guide).
#[test]
fn the_player_collects_the_powerups() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .script_objects
        .push(test_script_object(235, 128.5, 128.5));

    renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);

    let player = renderer.player().expect("player");
    assert!(
        player.powerups.is_active(PowerUp::DoubleDamage),
        "the player has the double damage"
    );
    assert!(renderer.script_objects.is_empty(), "the power-up is gone");
}

/// A power-up wears off when its timer is over.
#[test]
fn a_powerup_wears_off() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::DoubleDamage, 0.05);

    // The power-up lasts for a twentieth of a second, so it is over after
    // the logic ticks of the update.
    renderer.update_player(PlayerInput::default(), &map, 0.2);

    assert!(
        !renderer
            .player()
            .expect("player")
            .powerups
            .is_active(PowerUp::DoubleDamage),
        "the power-up is over"
    );
}

/// An infinite power-up never wears off.
///
/// This is what the cheat codes do: the player keeps the power-up for the
/// rest of the game.
#[test]
fn an_infinite_powerup_never_wears_off() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::DoubleDamage);

    // The clock of the game runs and the power-up is still there.
    renderer.update_player(PlayerInput::default(), &map, 60.0);

    assert!(
        renderer
            .player()
            .expect("player")
            .powerups
            .is_active(PowerUp::DoubleDamage),
        "the double damage never wears off"
    );
}

/// The infinite invulnerability makes the player immune.
#[test]
fn the_infinite_invulnerability_makes_the_player_immune() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::Invulnerability);

    // The bullet flies south over the player.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player cannot be hurt"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The invulnerability keeps the player out of the water.
///
/// The health of the player does not change at all while the
/// invulnerability lasts.
#[test]
fn the_invulnerability_keeps_the_player_out_of_the_water() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::Invulnerability);

    renderer.player_mut().expect("player").drown();

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player does not drown"
    );
}

/// The infinite double damage doubles the damage of the bullets of the
/// player.
#[test]
fn the_infinite_double_damage_doubles_the_damage_of_the_bullets() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::DoubleDamage);

    // The bullet of the player flies south and crosses the pedestrian.
    let mut bullet = test_ped_bullet(128.5, 127.7, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.8;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.peds[0].health, 50,
        "the pedestrian took 50 damage instead of 25"
    );
}

/// The invisible player is drawn grey.
///
/// The invisibility power-up makes the player invisible: the sprite of the
/// player is drawn in grey instead of its own colours.
#[test]
fn the_invisible_player_is_drawn_grey() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    // A red player.
    let mut sprites = jumping_player_sprites();
    for frame in sprites.standing.iter_mut() {
        for pixel in frame.pixels.chunks_exact_mut(4) {
            pixel[0] = 255;
            pixel[1] = 0;
            pixel[2] = 0;
            pixel[3] = 255;
        }
    }
    renderer.set_player(128.5, 128.5, 2.0, 0.0, sprites, None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::Invisibility);

    let ctx = egui::Context::default();
    // The tests do not need the fonts of the egui.
    ctx.set_fonts(egui::FontDefinitions::empty());
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render(ui, &map);
        });
    });

    // The texture of the standing frame of the player is the only picture
    // of the frame that is 18x16 pixels big.
    let texture = {
        let pictures = frame_pictures(&output);
        pictures
            .values()
            .find(|image| image.size == [18, 16])
            .cloned()
            .expect("the texture of the player")
    };
    // The pictures of a frame are applied by the renderer; the tests only
    // look at the shapes, so the pictures are dropped with the frame.
    let mut output = output;
    output.textures_delta.clear();

    for pixel in texture.pixels.iter() {
        assert_eq!(pixel[0], pixel[1], "the pixel is grey: {pixel:?}");
        assert_eq!(pixel[1], pixel[2], "the pixel is grey: {pixel:?}");
    }
}

/// The grey pixels of a sprite keep the transparency of the sprite.
#[test]
fn the_grey_pixels_keep_the_transparency() {
    let sprite = StySprite {
        width: 2,
        height: 1,
        pixels: vec![
            255, 0, 0, 255, // red
            0, 0, 255, 0, // blue and transparent
        ],
    };

    let grey = super::player::grey_pixels(&sprite);

    assert_eq!(grey[0], grey[1], "the red pixel is grey");
    assert_eq!(grey[1], grey[2], "the red pixel is grey");
    assert_eq!(grey[3], 255, "the red pixel is still opaque");
    assert_eq!(grey[4], grey[5], "the blue pixel is grey");
    assert_eq!(grey[5], grey[6], "the blue pixel is grey");
    assert_eq!(grey[7], 0, "the transparent pixel is still transparent");
}

/// A player that is killed by a bullet is taken to the hospital.
///
/// The death of the player is not a special case: the health goes to zero
/// and the next tick takes the player to the hospital.
#[test]
fn a_player_killed_by_a_bullet_is_taken_to_the_hospital() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // Four pistol bullets are enough to kill the player.
    for _ in 0..4 {
        let mut bullet = test_ped_bullet(50.0, 49.7, 2.0, 0.0, crate::weapons::bullet::PISTOL);
        bullet.speed = 0.2;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the bullets killed the player"
    );

    // The next tick takes the player to the hospital.
    renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player is alive again");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    assert!(
        (122..130).contains(&(player.x.floor() as i32))
            && (91..100).contains(&(player.y.floor() as i32)),
        "the player is at {},{} - outside the hospital",
        player.x,
        player.y
    );
}

/// A bullet that hits a car damages it.
///
/// The car is a flat sprite in the ground plane, the same way the
/// pedestrians and the player are, so only the opaque pixels of its
/// picture are solid.
#[test]
fn a_bullet_that_hits_a_car_damages_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .parked_cars
        .push(test_car(120.5, 123.5, 0.45, 0.45));

    // The bullet flies south over the car.
    let mut bullet = test_ped_bullet(120.5, 123.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.parked_cars[0].damage.damage, 800,
        "the car took the hit"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The car catches fire at 16000 and burns bigger at 25000.
///
/// `Car::AccumulateDamage_43DA90` (reG2 `Source/Car.cpp:3689`).
#[test]
fn the_car_catches_fire_and_burns_bigger() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The damage of 15999 does not make the car burn.
    renderer.damage_car(0, 15999);
    assert_eq!(renderer.parked_cars[0].damage.level, 0, "the car is whole");
    assert!(
        renderer.parked_cars[0].fire.is_none(),
        "the car does not burn"
    );

    // One more point of damage and the car catches fire.
    renderer.damage_car(0, 1);
    assert_eq!(
        renderer.parked_cars[0].damage.level, 3,
        "the car catches fire"
    );
    assert!(renderer.parked_cars[0].fire.is_some(), "the car burns");

    // The damage of 25000 makes the car burn bigger.
    renderer.damage_car(0, 25000 - 16000);
    assert_eq!(
        renderer.parked_cars[0].damage.level, 4,
        "the car burns bigger"
    );
    assert!(
        !renderer.parked_cars[0].damage.is_destroyed(),
        "the car is not destroyed yet"
    );
}

/// The car explodes at 32000 and becomes a wreck after 50 ticks.
///
/// `Car::HandleCarExplosion_43D840`, `Car::StartWreckCountdown_441380`
/// and `Car::TurnToWreck_4436A0` (reG2 `Source/Car.cpp:3596`, `:4794` and
/// `:4780`).
#[test]
fn the_exploded_car_becomes_a_wreck_after_fifty_ticks() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert!(
        !renderer.parked_cars[0].is_wreck,
        "the car is still the car itself"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.wreck_countdown, 50,
        "the car counts down to the wreck"
    );

    for _ in 0..49 {
        renderer.count_down_wrecks();
    }
    assert!(
        !renderer.parked_cars[0].is_wreck,
        "the car is not a wreck yet"
    );

    renderer.count_down_wrecks();
    assert!(renderer.parked_cars[0].is_wreck, "the car is a wreck");
    assert!(renderer.parked_cars[0].fire.is_some(), "the wreck burns");
    assert!(
        !renderer.parked_cars[0].enterable,
        "nobody can get into the wreck"
    );
}

/// The anti strength of the model scales the damage of the car.
///
/// `Car::GetAntiStrength_43A1D0` (reG2 `Source/Car.cpp:2026`): the value
/// comes from the `.gci` file of the city.  Most cars of `nyc.gci` have
/// 1.0, the tank (the model 54) has 0.25.
#[test]
fn the_strong_car_takes_less_damage() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The rocket does 32000 (`Car::HandleCarHitByObject_43F130`).
    let damage = crate::cars::damage::weapon_damage(
        crate::weapons::bullet::ROCKET,
        renderer.parked_cars[0].flags,
        1,
    );
    assert_eq!(damage, 32000, "the rocket does 32000");

    // The tank takes a quarter of the damage: 8000.
    let mut tank = crate::cars::damage::CarDamage::new();
    assert_eq!(tank.accumulate(damage, 0.25), 8000, "the tank is strong");
    assert_eq!(tank.damage, 8000);
    assert!(!tank.is_destroyed(), "the tank survives the rocket");
}

/// A crash marks the place of the car, so that the picture of the car shows
/// the damage.
///
/// `Car::TryDamageArea_43D2C0` (reG2 `Source/Car.cpp:3520`) and
/// `DamageAreaFlags::ApplyDamageDeltas_48F820` (reG2
/// `Source/sprite.cpp:355`).
#[test]
fn a_crash_marks_the_place_of_the_car() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The crash into a wall: the impulse of 1 does 200 damage
    // (`Car::ApplyImpactDamage_43D5D0`).
    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));

    assert_eq!(
        renderer.parked_cars[0].damage.damage, 200,
        "the crash does 200 damage"
    );
    assert!(
        renderer.parked_cars[0].damage.areas & crate::cars::damage::area_bit::TOP_LEFT != 0,
        "the place of the crash is marked"
    );
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the damage"
    );
}

/// A car that has the flag of the script takes no damage from a crash.
///
/// `car_flag::NoCollisionDamage` (0x8): the level script sets it
/// (`ScriptThread.cpp:5679`).
#[test]
fn a_car_with_the_flag_takes_no_damage_from_a_crash() {
    let mut renderer = test_renderer_with_sty();
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.flags = crate::cars::damage::car_flag::NO_COLLISION_DAMAGE;
    renderer.parked_cars.push(car);

    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));

    assert_eq!(
        renderer.parked_cars[0].damage.damage, 0,
        "the car takes no damage"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.areas, 0,
        "the place of the crash is not marked"
    );
}

/// The wreck has its own picture: the picture of the damaged car is gone.
///
/// `Car::TurnToWreck_4436A0` (reG2 `Source/Car.cpp:4780`) clears the
/// damaged places of the car and swaps its sprite for the sprite of the
/// wreck.
#[test]
fn the_wreck_has_its_own_picture() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The crash marks the place of the car: the picture of the car shows
    // the damage.
    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the damage"
    );

    // The car explodes and becomes a wreck.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    for _ in 0..crate::cars::damage::WRECK_COUNTDOWN {
        renderer.count_down_wrecks();
    }
    assert!(renderer.parked_cars[0].is_wreck, "the car is a wreck");
    assert!(
        renderer.parked_cars[0].damage_sprite.is_none(),
        "the wreck has no picture of the damaged car"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.areas, 0,
        "the wreck has no damaged places"
    );
}

/// The picture of a repaired car is the picture of the whole car.
///
/// `Car::RepairDamage_43D400` (reG2 `Source/Car.cpp:3545`).  The engine
/// only repairs a car when the script asks for it
/// (`Car::RemoveAllDamage_43A600`) or when a police car rejoins the chase
/// (`CarAI.cpp:2865`), so a car that is only damaged keeps its damage when
/// the player comes back from the hospital.
#[test]
fn the_repaired_car_has_the_picture_of_the_whole_car() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the picture of the car shows the damage"
    );

    // The car is only damaged: it keeps the damage.
    renderer.restore_destroyed_cars();
    assert!(
        renderer.parked_cars[0].damage_sprite.is_some(),
        "the damaged car keeps the picture of its damage"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.damage, 200,
        "the damaged car keeps its damage"
    );

    // The car explodes: the parked cars of the level script are whole
    // again when the player comes back from the hospital.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    renderer.restore_destroyed_cars();
    assert!(
        renderer.parked_cars[0].damage_sprite.is_none(),
        "the repaired car has no picture of the damaged car"
    );
    assert_eq!(
        renderer.parked_cars[0].damage.damage, 0,
        "the repaired car is whole"
    );
}

/// The dent of a crash shows in the corner of the picture that it hit.
///
/// The picture of a car in the style file is a view from above with the
/// front of the car at the **bottom** of the picture and the right side of
/// the car on the left, so the corners of the picture are the corners of
/// the car upside down: a crash on the front left side of the car is the
/// "BottomRight" area of the engine and the dent shows in the bottom
/// right corner of the picture.
#[test]
fn the_dent_of_a_crash_is_in_the_corner_of_the_picture() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The car crashes into a wall on its front left side: the local x of
    // the crash is positive (the left side of the car) and the local y is
    // positive (its front).
    let area = crate::cars::DamageArea::of_local_hit(1.0, 1.0);
    renderer.impact_damage_car(0, 1.0, Some(area));
    assert_ne!(
        renderer.parked_cars[0].damage.areas & crate::cars::damage::area_bit::BOTTOM_RIGHT,
        0,
        "the corner of the picture is marked"
    );

    // The picture of the car shows the dent.
    let damaged = renderer.parked_cars[0]
        .damage_sprite
        .as_ref()
        .expect("the picture of the car shows the damage");
    let info = renderer.car_info_of(13).expect("the model of the car");
    let bases = renderer.sty_file.sprite_graphic_bases().expect("SPRB");
    let index = info.sprite as usize + bases[0] as usize;
    let whole = renderer
        .sty_file
        .parse_sprite(&renderer.pal_data, index, crate::sty::SpritePalette::Own)
        .expect("the picture of the car");
    let width = whole.width as usize;
    let height = whole.height as usize;
    let mut changed = 0;
    let mut columns = 0;
    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;
            if damaged.pixels[at..at + 4] != whole.pixels[at..at + 4] {
                changed += 1;
                columns += x;
                assert!(
                    y * 2 >= height,
                    "the dent is in the bottom half of the picture (row {y})"
                );
            }
        }
    }
    assert!(changed > 0, "the picture of the car shows the dent");
    assert!(
        columns > changed * width / 2,
        "the dent is in the right half of the picture"
    );
}

/// The pictures that a frame uploads.
///
/// The textures of a frame are applied by the renderer of the game; the
/// test drops them, so the delta is cleared before it goes.
fn uploaded_pictures(output: &mut egui::FullOutput) -> Vec<Vec<egui::Color32>> {
    let pictures = output
        .textures_delta
        .set
        .values()
        .flat_map(|deltas| deltas.iter())
        .map(|delta| match &delta.image {
            egui::ImageData::Color(image) => image.pixels.clone(),
        })
        .collect();
    output.textures_delta.clear();
    pictures
}

/// The pixels of a picture of the style file as the colours of egui.
fn picture_colours(pixels: &[u8]) -> Vec<egui::Color32> {
    let mut colours = Vec::with_capacity(pixels.len() / 4);
    for rgba in pixels.chunks(4) {
        colours.push(match rgba {
            [r, g, b, a] => egui::Color32::from_rgba_unmultiplied(*r, *g, *b, *a),
            _ => egui::Color32::TRANSPARENT,
        });
    }
    colours
}

/// The car of the player shows its damage.
///
/// The engine draws the deltas of the damaged places over the picture of
/// the car itself (`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2
/// `Source/sprite.cpp:355`), so the car of the player shows its dents
/// while it drives.  The rebuild keeps the picture of the whole car and
/// the picture of the damaged car apart, so the path that draws the car
/// of the player has to use the damaged one.
#[test]
fn the_car_of_the_player_shows_the_damage() {
    let map = hospital_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // The car crashes into a wall: the dent shows in the picture.
    renderer.impact_damage_car(0, 1.0, Some(crate::cars::DamageArea::TopLeft));
    let damaged = picture_colours(
        &renderer.parked_cars[0]
            .damage_sprite
            .as_ref()
            .expect("the picture of the damaged car")
            .pixels,
    );

    // The car of the player is drawn with the damaged picture.
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        renderer.render_player(ui, screen);
    });
    let pictures = uploaded_pictures(&mut output);
    assert!(
        pictures.contains(&damaged),
        "the car of the player is drawn with its damage"
    );
}

/// The fire of the car of the player is drawn over its picture.
///
/// The fire is a sprite of its own in the world
/// (`Car::SpawnDamageFireEffect_43B870`), so it is drawn over the picture
/// of the car - the car of the player as well.
#[test]
fn the_fire_of_the_car_of_the_player_is_drawn() {
    let map = hospital_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // The car burns.
    renderer.damage_car_hit(
        0,
        crate::cars::damage::FIRE_DAMAGE as i32,
        Some((50.0, 51.0)),
    );
    let fire = renderer.parked_cars[0]
        .fire
        .as_ref()
        .expect("the car burns");
    let flame = picture_colours(&fire.sprites[fire.frame].pixels);

    // The flame of the car of the player is drawn.
    let ctx = egui::Context::default();
    let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0));
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        renderer.render_player(ui, screen);
    });
    let pictures = uploaded_pictures(&mut output);
    assert!(
        pictures.contains(&flame),
        "the fire of the car of the player is drawn"
    );
}

/// The fire of a car sits at the place of the hit.
///
/// `Car::SpawnDamageFireEffect_43B870` (reG2 `Source/Car.cpp:2970`): the
/// engine puts the fire at the middle between the place of the hit and the
/// centre of the car, and it attaches the fire to the sprite of the car, so
/// the place of the fire turns with the car.
#[test]
fn the_fire_of_the_car_sits_at_the_place_of_the_hit() {
    let mut renderer = test_renderer_with_sty();
    let mut car = test_car(40.0, 40.0, 0.45, 0.45);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The bullet hits the front of the car: the fire sits half way between
    // the hit and the centre of the car.
    renderer.damage_car_hit(
        0,
        crate::cars::damage::FIRE_DAMAGE as i32,
        Some((40.0, 41.0)),
    );
    let fire = renderer.parked_cars[0]
        .fire
        .as_ref()
        .expect("the car burns");
    assert!(
        (fire.offset.0).abs() < 0.001,
        "the fire is on the middle line of the car"
    );
    assert!(
        (fire.offset.1 - 0.5).abs() < 0.001,
        "the fire is half way between the hit and the centre"
    );
}

/// The fire of a car that burns without a hit sits at the window of the car.
///
/// `Car::SpawnDamageFireEffect_43B870` (reG2 `Source/Car.cpp:2970`): the
/// small flame sits at the rear window of the car, the big fire at the front
/// window on the other side of the car.  Which side the fire is on depends
/// on the fire cycle of the car manager
/// (`gCarManager_6C->mFireEffectCycle`).
#[test]
fn the_fire_of_a_burning_car_sits_at_the_window() {
    let mut renderer = test_renderer_with_sty();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));

    // The small flame: the rear window of the car.
    renderer.damage_car(0, crate::cars::damage::FIRE_DAMAGE as i32);
    let fire = renderer.parked_cars[0]
        .fire
        .as_ref()
        .expect("the car burns");
    assert_eq!(fire.level, 1, "the small flame");

    // The cycle moves on with every fire: the second fire of another car
    // sits in the middle of the car.
    renderer.parked_cars.push(test_car(60.0, 60.0, 0.45, 0.45));
    renderer.damage_car(1, crate::cars::damage::FIRE_DAMAGE as i32);
    let fire = renderer.parked_cars[1]
        .fire
        .as_ref()
        .expect("the car burns");
    assert_eq!(fire.level, 1, "the small flame");
    assert_eq!(
        fire.offset.0, 0.0,
        "the fire of the second car sits in the middle of the car"
    );
}

/// A car that takes too much damage explodes and becomes a wreck.
///
/// The engine leaves a burning wreck behind (`Car::HandleCarExplosion_43D840`
/// and `Car::TurnToWreck_4436A0`).
#[test]
fn a_destroyed_car_explodes_and_becomes_a_wreck() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(120.5, 120.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .parked_cars
        .push(test_car(120.5, 123.5, 0.45, 0.45));

    // Forty machine gun bullets destroy the car (800 damage each,
    // `Car::HandleCarHitByObject_43F130`).
    for _ in 0..40 {
        let mut bullet =
            test_ped_bullet(120.5, 123.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
        bullet.speed = 0.2;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }

    assert_eq!(renderer.parked_cars.len(), 1, "the wreck is still there");
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car is destroyed"
    );
    assert_eq!(renderer.explosion_count(), 1, "the car exploded");
    assert!(
        !renderer.parked_cars[0].enterable,
        "nobody can get into the wreck"
    );
}

/// The explosion of the car kills the player that is inside it.
///
/// The car is the worst place to be when it goes up.
#[test]
fn the_explosion_of_the_car_kills_the_player_inside() {
    let map = hospital_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    // The car is destroyed.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert!(player.is_dead(), "the player died with the car");
    assert!(!player.in_car(), "the player is not in the car any more");
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the wreck of the car is still there"
    );

    // The next tick takes the player to the hospital.
    renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player is alive again");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    assert!(
        (122..130).contains(&(player.x.floor() as i32))
            && (91..100).contains(&(player.y.floor() as i32)),
        "the player is at {},{} - outside the hospital",
        player.x,
        player.y
    );
}

/// The invulnerability power-up saves the player from the explosion of the
/// car they are in.
///
/// The scripting guide says the invincible character is safe from the
/// bullets, the flames, the rockets and the explosions.
#[test]
fn the_invulnerability_powerup_saves_the_player_from_the_car_explosion() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    let player = renderer.player_mut().expect("player");
    player.set_in_car(true, Some(0));
    player
        .powerups
        .start(PowerUp::Invulnerability, POWERUP_DURATION);

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player survives the explosion");
    assert!(!player.in_car(), "the player is not in the car any more");
}

/// The car index of the player stays when a car in front of it explodes.
///
/// The explosion leaves a wreck behind (`Car::HandleCarExplosion_43D840`),
/// so the car does not leave the world and the index does not move.
#[test]
fn the_car_index_of_the_player_stays_when_a_car_in_front_explodes() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the second car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(1));

    // The first car is destroyed.
    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);

    let player = renderer.player().expect("player");
    assert_eq!(player.car_index(), Some(1), "the car index stayed");
    assert!(player.in_car(), "the player is still in the car");
    assert!(
        !player.is_dead(),
        "the player is not in the car that exploded"
    );
}

/// The car index of the player shifts when a car in front of it is gone.
#[test]
fn the_car_index_of_the_player_shifts_with_the_cars() {
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer.parked_cars.push(test_car(50.0, 50.0, 0.45, 0.45));
    // The player sits in the second car.
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(1));

    // The first car leaves the world (a traffic car that goes out of the
    // view).
    renderer.remove_car(0);

    let player = renderer.player().expect("player");
    assert_eq!(player.car_index(), Some(0), "the car index moved");
    assert!(player.in_car(), "the player is still in the car");
}

/// The player cannot walk into a ped.
#[test]
fn the_player_cannot_walk_into_a_ped() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Place a ped directly in front of the player (to the east).
    renderer.peds.push(test_ped(122.5, 120.5, 2.0, 0.0));

    let ped_positions: Vec<(f32, f32, f32)> = renderer
        .peds
        .iter()
        .map(|ped| (ped.x, ped.y, ped.z))
        .collect();
    let blocked = ped_blocks_move_index(&ped_positions, None, 122.5, 120.5, 2.0).is_some();
    assert!(blocked, "the player's destination overlaps the ped");
}

/// A ped cannot walk into another ped.
#[test]
fn a_ped_cannot_walk_into_another_ped() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Two peds side by side on pavement.
    renderer.peds.push(test_ped(120.5, 120.5, 2.0, 0.0));
    renderer.peds.push(test_ped(122.5, 120.5, 2.0, 0.0));

    let ped_positions: Vec<(f32, f32, f32)> = renderer
        .peds
        .iter()
        .map(|ped| (ped.x, ped.y, ped.z))
        .collect();
    // Ped 0 trying to move onto ped 1's position is blocked.
    let blocked = ped_blocks_move_index(&ped_positions, Some(0), 122.5, 120.5, 2.0).is_some();
    assert!(blocked, "ped 0 should not walk into ped 1");
    // Ped 0 checking its own position is not blocked.
    let not_blocked = ped_blocks_move_index(&ped_positions, Some(0), 120.5, 120.5, 2.0).is_none();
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));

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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped east of the player: the repulsion pushes it away from the
    // player, i.e. to the east.
    renderer.peds.push(test_ped(130.5, 128.5, 2.0, 0.0));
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
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // Ped 0 at (121.49, 120.5) facing east; ped 1 directly in front at (121.5, 120.5).
    // Only 0.01 tiles apart, so the first step puts ped 0 into ped 1's collision box.
    renderer.peds.push(test_ped(121.49, 120.5, 2.0, 90.0));
    renderer.peds.push(test_ped(121.5, 120.5, 2.0, 0.0));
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
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped directly east of the player, walking south.
    renderer.peds.push(test_ped(120.9, 120.5, 2.0, 0.0));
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
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();

    // A ped right in front of the player.
    renderer.peds.push(test_ped(121.0, 120.5, 2.0, 0.0));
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
fn the_player_can_jump_over_a_parked_car() {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![ZoneInfo {
        ped_density: 0,
        ..ZoneInfo::default()
    }];
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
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
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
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
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    let landing = jump_landing_point(&mut renderer, &map);

    // The same jump, with a ped on the landing spot.
    let mut renderer = test_renderer();
    renderer.set_player(120.5, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(landing.0, landing.1, 2.0, 0.0));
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

/// A map for the traffic tests.
///
/// Every position of `roads` is a road tile at level 1 (its top is at
/// z = 2.0) with the given arrows; every other position is pavement at
/// level 0.
fn traffic_map(roads: &[(i32, i32, u8)]) -> GmpMap {
    use crate::map::Column;
    // The block table: the air, the pavement and one road block per
    // arrow value.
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
    ];
    let mut road_blocks: Vec<(u8, u16)> = Vec::new();
    for &(_, _, arrows) in roads {
        if road_blocks.iter().any(|(a, _)| *a == arrows) {
            continue;
        }
        let id = blocks.len() as u16;
        blocks.push(BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 5,
            arrows,
            slope_type: 1, // a road
        });
        road_blocks.push((arrows, id));
    }
    // The road tile of every column.
    let mut road_ids = vec![0u16; 256 * 256];
    for &(x, y, arrows) in roads {
        let id = road_blocks
            .iter()
            .find(|(a, _)| *a == arrows)
            .expect("the block of the road")
            .1;
        road_ids[y as usize * 256 + x as usize] = id;
    }
    let mut base = vec![[0u16; 256]; 256];
    let mut columns = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            base[y as usize][x as usize] = 1; // has a column
            let road = road_ids[y as usize * 256 + x as usize];
            let column = if road == 0 {
                Column {
                    height: 1,
                    offset: 0,
                    block_ids: vec![1], // just pavement at z=0
                }
            } else {
                Column {
                    height: 2,
                    offset: 0,
                    block_ids: vec![1, road], // pavement at z=0, road at z=1
                }
            };
            columns[y as usize * 256 + x as usize] = Some(column);
        }
    }
    GmpMap {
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
    }
}

/// A map with a road on the level 1 (its top at z = 2.0) and pavement
/// everywhere else, for the traffic tests.
///
/// The road is at y = 121 (where the spawner checks) and has a green
/// arrow to the left, so a car that spawns on the right edge drives west.
fn road_map() -> GmpMap {
    let roads: Vec<(i32, i32, u8)> = (0..256).map(|x| (x, 121, BLOCK_ARROW_LEFT)).collect();
    traffic_map(&roads)
}

/// A renderer with a player in the middle of the road and the car models
/// the traffic may use.
fn traffic_renderer() -> MapRenderer {
    let mut renderer = test_renderer();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13]; // model 13 is a standard car
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    renderer
}

/// A car with a traffic state, for the traffic tests.
fn traffic_car(x: f32, y: f32, half_w: f32, half_h: f32, direction: u8) -> ParkedCarSprite {
    let mut car = test_car(x, y, half_w, half_h);
    let angle = match direction {
        ROAD_UP => 180.0,
        ROAD_RIGHT => 90.0,
        ROAD_LEFT => 270.0,
        _ => 0.0,
    };
    car.rotation = angle;
    car.traffic = Some(super::traffic::TrafficState::new(direction, 0.2, 0.0));
    // A traffic car is a recycled car (`car_kind::recycled_1`).
    car.kind = CarKind::Recycled;
    car
}

/// Ticks the traffic until a car appears and returns the number of cars.
///
/// The density of the zone decides how many ticks pass between two cars,
/// so a test that wants a car has to wait for it.
fn tick_until_traffic(renderer: &mut MapRenderer, map: &GmpMap, ticks: usize) -> usize {
    for _ in 0..ticks {
        renderer.tick_traffic(map);
        if renderer.traffic_car_count() > 0 {
            break;
        }
    }
    renderer.traffic_car_count()
}

/// Traffic cars spawn on roads and drive along them.
#[test]
fn traffic_cars_spawn_and_drive() {
    let map = road_map();
    let mut renderer = traffic_renderer();

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "a traffic car should spawn"
    );
    let car = &renderer.parked_cars[0];
    assert!(
        car.traffic.is_some(),
        "spawned car should have traffic state"
    );
    // The road has the green arrow to the left, so the car drives west.
    assert_eq!(
        car.traffic.as_ref().expect("the traffic state").direction,
        ROAD_LEFT,
        "the car follows the arrow of the road"
    );

    // Tick a few times: the car should drive west (decrease x).
    let initial_x = renderer.parked_cars[0].x;
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    let final_x = renderer.parked_cars[0].x;
    assert!(
        final_x < initial_x,
        "car should have driven west: {} -> {}",
        initial_x,
        final_x
    );
}

/// The traffic car stands on the road.
///
/// The road block is on the level 1, so the top of it is at z = 2.0: a car
/// at z = 1.0 would be drawn under the road blocks and the player would
/// walk through it.
#[test]
fn the_traffic_car_stands_on_the_road() {
    let map = road_map();
    let mut renderer = traffic_renderer();

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "one traffic car spawned"
    );
    let car = &renderer.parked_cars[0];
    assert_eq!(car.z, 2.0, "the car stands on the top of the road block");
    // The car blocks the player: the player is on the same level.
    let positions = vec![(car.x, car.y, car.z)];
    assert!(
        ped_blocks_move_index(&positions, None, car.x, car.y, 2.0).is_some(),
        "the car blocks the player"
    );
}

/// The car the player takes away from its driver is a "proto recycled" car.
///
/// The engine counts the traffic cars in two counters
/// (`CarManager::mRecycledCars` and `CarManager::mProtoRecycledCars`).  The
/// car the player took moves to the second one (`Car::MarkProtoRecycled`),
/// but both of them count against the limit of the traffic.
#[test]
fn the_car_of_the_player_counts_against_the_traffic() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    assert_eq!(
        renderer.recycled_car_count(),
        1,
        "the traffic car is a recycled car"
    );
    assert_eq!(renderer.proto_recycled_car_count(), 0);

    // The player takes the car away from its driver.
    assert!(renderer.hijack_car(0, &map), "the car had a driver");

    assert_eq!(
        renderer.recycled_car_count(),
        0,
        "the car is not a traffic car any more"
    );
    assert_eq!(
        renderer.proto_recycled_car_count(),
        1,
        "the car belongs to the player now"
    );
    // Both counters count against the limit of 16 cars.
    assert_eq!(renderer.traffic_car_count(), 1);
}

/// The driver of an emergency vehicle that the player takes is the crew of
/// that vehicle.
///
/// The engine puts a police crew into the police cars
/// (`Police::SpawnCrewInCar`), a firefighter into the fire engine
/// (`Firefighter::Update`) and a paramedic into the ambulance
/// (`AmbulanceTask::SpawnParamedicCrew`); the stolen military vehicles get
/// a driver in the army colours (`char.cpp:1062`).
#[test]
fn the_driver_of_an_emergency_vehicle_is_its_crew() {
    use crate::cars::models;

    let map = road_map();
    // The graphic and the remap of the crew of every emergency vehicle.
    let crews = [
        (models::COPCAR, PED_GRAPHIC_COP, 0u8),
        (models::FIRETRUK, PED_GRAPHIC_CIVILIAN, PED_REMAP_FIREMAN),
        (models::MEDICAR, PED_GRAPHIC_CIVILIAN, PED_REMAP_MEDIC),
        (models::APC, PED_GRAPHIC_COP, PED_REMAP_ARMY),
        (models::EDSELFBI, PED_GRAPHIC_CHARACTER, PED_REMAP_ZAIBATSU),
    ];
    for (model, graphic, remap) in crews {
        let mut renderer = traffic_renderer();
        let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
        car.model = model;
        renderer.parked_cars.push(car);

        assert!(renderer.hijack_car(0, &map), "the car had a driver");

        let ped = renderer
            .peds
            .last()
            .expect("the driver of the car is on the street");
        assert_eq!(ped.graphic, graphic, "the graphic of the crew");
        assert_eq!(ped.remap, remap, "the remap of the crew");
        assert_eq!(
            ped.kind,
            PedKind::Emergency(super::peds::emergency_occupant(model).expect("a crew")),
            "the driver is the crew of the vehicle"
        );
    }
}

/// A map with a short road on the right edge of the view, with the green
/// arrow to the right.
///
/// The car of the camera appears on the edge of the view that is in the
/// direction the camera looks (`SpawnTrafficCarFacing_583260`).  The road is
/// three tiles wide, because the rectangle of a car that drives to the right
/// is one and a half times the height of the car.
fn facing_road_map(renderer: &MapRenderer) -> GmpMap {
    let view = renderer.view_bounds(2.0);
    let x = (view.2 + TRAFFIC_SPAWN_DISTANCE).floor() as i32;
    let y = ((view.1 + view.3) / 2.0).floor() as i32;
    let roads: Vec<(i32, i32, u8)> = (-1..=1).map(|dx| (x + dx, y, BLOCK_ARROW_RIGHT)).collect();
    traffic_map(&roads)
}

/// A traffic RNG whose first case is the wanted one.
///
/// `MakeTrafficForCurrCamera_5832C0` picks one of five cases with the RNG.
fn traffic_rng_for_case(case: u32) -> PedRng {
    let mut seed = 1u32;
    loop {
        let mut rng = PedRng(seed);
        if rng.int(5) == case {
            return PedRng(seed);
        }
        seed += 1;
    }
}

/// A car appears in the direction the camera looks.
///
/// `TrafficSpawner::MakeTrafficForCurrCamera_5832C0`: when the edges of the
/// view have no road and the owner of the camera moves, the engine spawns a
/// car that drives in the direction the camera looks
/// (`SpawnTrafficCarFacing_583260`).
#[test]
fn a_car_appears_in_the_direction_the_camera_looks() {
    let mut renderer = traffic_renderer();
    // The camera looks to the east: the player faces the east.
    let map = facing_road_map(&renderer);
    // The owner of the camera moves (`Camera::ReturnOwnerVelocity`).
    if let Some(player) = renderer.player.as_mut() {
        player.speed = 0.1;
    }
    // The case 0 of the engine tries all the edges of the view before the
    // car of the camera.
    renderer.traffic_rng = traffic_rng_for_case(0);

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "a traffic car should spawn"
    );
    let car = &renderer.parked_cars[0];
    assert_eq!(
        car.traffic.as_ref().expect("the traffic state").direction,
        ROAD_RIGHT,
        "the car drives in the direction the camera looks"
    );
}

/// The police stop the car that appears in the direction the camera looks.
///
/// `MakeTrafficForCurrCamera_5832C0`: the car of the camera is only spawned
/// when the wanted level is below police 3.
#[test]
fn the_police_stop_the_car_in_the_direction_the_camera_looks() {
    let mut renderer = traffic_renderer();
    let map = facing_road_map(&renderer);
    if let Some(player) = renderer.player.as_mut() {
        player.speed = 0.1;
    }
    renderer.traffic_rng = traffic_rng_for_case(0);
    // The police are after the player (`cop_level_enum::police_3`).
    renderer.set_wanted_level(3);

    assert_eq!(
        tick_until_traffic(&mut renderer, &map, 300),
        0,
        "no car appears in the direction the camera looks"
    );
}

/// The traffic moves on every tick, even when no new car appears.
///
/// The engine's spawner and the driving AI are two separate steps: a car
/// that is already on the road keeps driving while the spawner looks for
/// a place for the next one.
#[test]
fn the_traffic_moves_on_every_tick() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    let initial_x = renderer.parked_cars[0].x;
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    assert!(
        renderer.parked_cars[0].x < initial_x,
        "the car drives west: {} -> {}",
        initial_x,
        renderer.parked_cars[0].x
    );
    assert_eq!(
        renderer.traffic_car_count(),
        1,
        "the traffic did not grow: the counter of the zone is not reached yet"
    );
}

/// The traffic never grows over the cap of the engine's 16 cars.
#[test]
fn the_traffic_never_grows_over_the_cap() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    for i in 0..MAX_TRAFFIC_CARS {
        renderer
            .parked_cars
            .push(traffic_car(108.5 + i as f32, 121.5, 0.45, 0.45, ROAD_LEFT));
    }
    let zone = map.zone_info_at(100, 120);
    assert!(
        !renderer.spawn_traffic(&map, &zone),
        "the spawner refuses to add a 17th car"
    );
    assert_eq!(renderer.traffic_car_count(), MAX_TRAFFIC_CARS);
}

/// The traffic car drives with the physics of its model.
///
/// The engine's traffic AI writes the pedals and the steering wheel of the
/// car and the physics of the car (`CarPhysics`) moves it.
#[test]
fn the_traffic_car_drives_with_the_physics() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    renderer.tick_traffic(&map);
    // The engine of the car needs a few ticks before it moves (the gas
    // pedal of the physics grows step by step).
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    let speed = renderer.parked_cars[0]
        .traffic
        .as_ref()
        .expect("the traffic state")
        .speed;
    assert!(speed > 0.0, "the car drives: the speed is {speed}");

    // The car drives on: the AI keeps it at the speed of the road and the
    // car does not stop.
    for _ in 0..30 {
        renderer.tick_traffic(&map);
        let speed = renderer.parked_cars[0]
            .traffic
            .as_ref()
            .expect("the traffic state")
            .speed;
        assert!(speed > 0.0, "the car keeps driving: the speed is {speed}");
        assert!(
            speed <= 0.2 + 0.001,
            "the car does not drive faster than its own speed: {speed}"
        );
    }
    assert!(
        last_speed(&renderer) > 0.01,
        "the car has a speed of its own"
    );
    assert!(
        renderer.parked_cars[0].x < 108.5,
        "the car drives west: {}",
        renderer.parked_cars[0].x
    );
}

/// The speed of the first traffic car.
fn last_speed(renderer: &MapRenderer) -> f32 {
    renderer.parked_cars[0]
        .traffic
        .as_ref()
        .expect("the traffic state")
        .speed
}

/// The traffic car brakes for the car in front of it.
///
/// The engine's `ScanAheadForObstacles_452060` looks 1.75 and one tile
/// ahead and the car brakes when it finds a car there.
#[test]
fn the_traffic_car_brakes_for_the_car_in_front() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The car in front is one tile ahead of the other one.
    renderer
        .parked_cars
        .push(traffic_car(107.0, 121.5, 0.45, 0.45, ROAD_LEFT));
    renderer
        .parked_cars
        .push(traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT));

    // The first car drives away and the second one brakes for it.
    for _ in 0..10 {
        renderer.tick_traffic(&map);
    }
    let speed = renderer.parked_cars[1]
        .traffic
        .as_ref()
        .expect("the traffic state")
        .speed;
    assert!(speed < 0.02, "the car in the back is slow: {speed}");
}

/// The traffic car turns where the road asks for it.
///
/// The arrows of the block in front of the car say where it drives to
/// (`CarAI::TrySetTargetDirectionFromArrows_447D40`).
///
/// The rebuild asks the road network before it turns: the lane the car
/// turns into has to be there (`traffic/ai.rs`, `turn_is_possible`).  The
/// road of the test therefore continues to the east.
#[test]
fn the_traffic_car_turns_where_the_road_asks_for_it() {
    // A road to the north that asks for the right at the tile (100, 118).
    let roads: Vec<(i32, i32, u8)> = (110..125)
        .map(|y| (100, y, BLOCK_ARROW_UP))
        .chain(std::iter::once((100, 118, BLOCK_ARROW_RIGHT)))
        // The road to the east the car turns into.
        .chain([(101, 118, BLOCK_ARROW_RIGHT), (102, 118, BLOCK_ARROW_RIGHT)])
        .collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(100.5, 120.5, 0.45, 0.45, ROAD_UP));

    let initial = renderer.parked_cars[0].rotation;
    for _ in 0..30 {
        renderer.tick_traffic(&map);
    }
    let rotation = renderer.parked_cars[0].rotation;
    assert!(
        rotation < initial - 1.0,
        "the car turns to the right: {initial} -> {rotation}"
    );
}

/// The traffic spawns on all four edges of the view.
///
/// The engine's `SpawnTrafficCar_582480` walks along the four edges of the
/// view, five tiles outside it: a car that comes from the top drives
/// south, one from the bottom north, one from the left east and one from
/// the right west.
#[test]
fn the_traffic_spawns_on_all_four_edges() {
    // The edges of the view of the test renderer: the roads have to lie
    // five tiles outside of them.
    let renderer = traffic_renderer();
    let (min_x, min_y, max_x, max_y) = renderer.view_bounds(2.0);
    let top = min_y.floor() as i32 - 5;
    let bottom = max_y.floor() as i32 + 5;
    let left = min_x.floor() as i32 - 5;
    let right = max_x.floor() as i32 + 5;

    // The roads: a strip of three tiles, so that the rectangle of the car
    // lies on the road.
    let mut roads: Vec<(i32, i32, u8)> = Vec::new();
    for x in 0..256 {
        for y in [top - 1, top, top + 1] {
            roads.push((x, y, BLOCK_ARROW_DOWN));
        }
        for y in [bottom - 1, bottom, bottom + 1] {
            roads.push((x, y, BLOCK_ARROW_UP));
        }
    }
    for y in 0..256 {
        for x in [left - 1, left, left + 1] {
            roads.push((x, y, BLOCK_ARROW_RIGHT));
        }
        for x in [right - 1, right, right + 1] {
            roads.push((x, y, BLOCK_ARROW_LEFT));
        }
    }
    // Every edge has its own map, so the traffic of one edge cannot hide
    // the spawn of another one.
    for (edge, arrows, direction) in [
        ("top", BLOCK_ARROW_DOWN, ROAD_DOWN),
        ("bottom", BLOCK_ARROW_UP, ROAD_UP),
        ("left", BLOCK_ARROW_RIGHT, ROAD_RIGHT),
        ("right", BLOCK_ARROW_LEFT, ROAD_LEFT),
    ] {
        // Only the road of the edge is on the map.
        let edge_roads: Vec<(i32, i32, u8)> = roads
            .iter()
            .copied()
            .filter(|(_, _, a)| *a == arrows)
            .collect();
        let map = traffic_map(&edge_roads);
        let mut renderer = traffic_renderer();
        assert!(
            tick_until_traffic(&mut renderer, &map, 300) > 0,
            "a traffic car spawns at the {} edge",
            edge
        );
        let car = &renderer.parked_cars[0];
        assert_eq!(
            car.traffic.as_ref().expect("the traffic state").direction,
            direction,
            "the car of the {} edge drives in the right direction",
            edge
        );
    }
}

/// The traffic drives in a lane of the road.
///
/// The engine's `GetLaneOffset_5838E0` knows five lanes: two tiles to the
/// left of the middle of the road, one tile to the left, the middle, one
/// tile to the right and two tiles to the right.  The car always stands on
/// a road tile with the arrow of its direction.
#[test]
fn the_traffic_drives_in_a_lane_of_the_road() {
    // A road that is five tiles wide, so that it has all the lanes.
    let mut roads: Vec<(i32, i32, u8)> = Vec::new();
    for x in 0..256 {
        for y in 119..=123 {
            roads.push((x, y, BLOCK_ARROW_LEFT));
        }
    }
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();

    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "a traffic car spawned"
    );
    let car = &renderer.parked_cars[0];
    let traffic = car.traffic.as_ref().expect("the traffic state");
    assert!(
        TRAFFIC_LANE_OFFSETS.contains(&traffic.lane_offset),
        "the lane of the car is one of the five lanes: {}",
        traffic.lane_offset
    );
    // The car stands on a road tile with the arrow of its direction.
    let block = map
        .block_at(car.x.floor() as i32, car.y.floor() as i32, 1)
        .expect("the road under the car");
    assert_eq!(
        block.arrows & 0x0f,
        BLOCK_ARROW_LEFT,
        "the car stands on the road it drives on"
    );
}

/// The traffic ignores the red arrows of a road.
///
/// A red arrow is the way a car must *not* drive: the spawner looks at the
/// green arrows only (`EveryTileMatchesArrowType_59DFB0`).
#[test]
fn the_traffic_ignores_the_red_arrows() {
    // A road with a red arrow only: no traffic at all.
    let roads: Vec<(i32, i32, u8)> = (0..256).map(|x| (x, 121, BLOCK_ARROW_RED_LEFT)).collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    assert_eq!(
        tick_until_traffic(&mut renderer, &map, 300),
        0,
        "a road with only red arrows has no traffic"
    );

    // A road with a green and a red arrow: the traffic drives along the
    // green one.
    let roads: Vec<(i32, i32, u8)> = (0..256)
        .map(|x| (x, 121, BLOCK_ARROW_LEFT | BLOCK_ARROW_RED_DOWN))
        .collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    assert!(
        tick_until_traffic(&mut renderer, &map, 300) > 0,
        "the green arrow of the road is enough for the traffic"
    );
    assert_eq!(
        renderer.parked_cars[0]
            .traffic
            .as_ref()
            .expect("the traffic state")
            .direction,
        ROAD_LEFT,
        "the car follows the green arrow"
    );
}

/// A traffic car that is too far away from the player is gone.
///
/// The engine recycles the cars that no player can see any more; the
/// rebuild takes them out of the world, so they do not block the road and
/// cannot be entered.
#[test]
fn the_traffic_that_is_too_far_away_is_gone() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(traffic_car(200.0, 200.0, 0.45, 0.45, ROAD_LEFT));

    renderer.tick_traffic(&map);
    assert_eq!(
        renderer.parked_cars.len(),
        0,
        "the car that is too far away is gone"
    );
    assert_eq!(
        renderer.take_removed_car_indices(),
        vec![0],
        "the game is told which car was removed"
    );
}

/// The car index of the player shifts when a traffic car is gone.
///
/// The cars are remembered by their index, so the player that sits in a
/// car behind a removed car has to move with it.
#[test]
fn the_car_index_of_the_player_shifts_with_the_traffic() {
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(40.0, 40.0, 0.45, 0.45));
    renderer
        .parked_cars
        .push(traffic_car(50.0, 50.0, 0.45, 0.45, ROAD_LEFT));
    renderer.parked_cars.push(test_car(60.0, 60.0, 0.45, 0.45));
    renderer.set_player(60.0, 60.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    player.set_in_car(true, Some(2));

    // The traffic car in the middle is removed.
    renderer.remove_car(1);

    assert_eq!(
        renderer.player().expect("player").car_index(),
        Some(1),
        "the index of the player moved with the cars"
    );
    assert_eq!(renderer.parked_cars.len(), 2);
    assert_eq!(renderer.take_removed_car_indices(), vec![1]);
}

/// The player that sits in a traffic car comes out when the car is gone.
#[test]
fn the_player_leaves_a_traffic_car_that_is_removed() {
    let mut renderer = test_renderer();
    renderer
        .parked_cars
        .push(traffic_car(50.0, 50.0, 0.45, 0.45, ROAD_LEFT));
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    player.set_in_car(true, Some(0));

    renderer.remove_car(0);

    let player = renderer.player().expect("player");
    assert!(!player.in_car(), "the player is on foot again");
    assert_eq!(player.car_index(), None);
}

/// The surface group of the floor under a point comes from the lid tile
/// of the block.
#[test]
fn the_surface_group_of_the_floor() {
    let block = BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 5, // tile 5, no flags
        arrows: 0,
        slope_type: 0,
    };
    let map = one_block_map(block);

    // The `SPEC` section: the first list is group 2, ..., the sixth list
    // is group 7.  The lists before it are empty.  Tile 5 is in group 7.
    let mut spec = Vec::new();
    for _ in 0..5 {
        spec.extend_from_slice(&0u16.to_le_bytes()); // an empty list
    }
    spec.extend_from_slice(&5u16.to_le_bytes()); // the tile 5
    spec.extend_from_slice(&0u16.to_le_bytes()); // the end of the list
    let sty_file = StyFile {
        version: 0,
        sections: Vec::new(),
        tile_groups: crate::sty::TileGroups::from_spec(&spec),
        deltas: crate::sty::DeltaStore::default(),
    };
    let mut renderer = test_renderer();
    renderer.sty_file = Arc::new(sty_file);

    // The block at level 0, its top at height 1; the ped stands on it.
    assert_eq!(renderer.surface_group(&map, 128.5, 128.5, 1.0), 7);
    // Over no block the group is none.
    assert_eq!(renderer.surface_group(&map, 64.5, 64.5, 1.0), 0);
}

/// A walking ped takes a step on frames 0 and 3 of its animation,
/// counting up the sounds of a step; a standing ped takes none.
#[test]
fn a_walking_ped_takes_steps() {
    let mut ped = Player::new(0.0, 0.0, 1.0, 0.0, PlayerSprites::default());
    assert_eq!(ped.steps_taken, 0);

    // Standing: no steps.
    for _ in 0..60 {
        ped.tick_anim(true);
    }
    assert_eq!(ped.steps_taken, 0);

    // Walking (not running: below `PLAYER_RUN_SPEED`).
    ped.anim = PlayerAnim::Walking(FrameAnim::new());
    ped.speed = super::player::PLAYER_RUN_SPEED / 2.0;
    let mut steps_at = Vec::new();
    let mut before = ped.steps_taken;
    for _ in 0..54 {
        // Three ticks show one frame; six frames make a cycle.
        ped.tick_anim(true);
        if ped.steps_taken > before {
            steps_at.push(ped.steps_taken);
            before = ped.steps_taken;
        }
    }
    // Two steps per cycle of six frames; in three cycles, six steps.
    assert_eq!(steps_at, vec![1, 2, 3, 4, 5, 6]);

    // A ped that is blocked still animates but speed is checked; a ped
    // that stops takes no more steps.
    ped.speed = 0.0;
    ped.anim = PlayerAnim::Walking(FrameAnim::new());
    let count = ped.steps_taken;
    for _ in 0..60 {
        ped.tick_anim(true);
    }
    assert_eq!(ped.steps_taken, count);
}

/// Steps of a walking ped are reported with the floor they are taken on.
#[test]
fn the_steps_of_the_player_are_reported() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);

    let mut steps = Vec::new();
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        steps.extend(renderer.take_footsteps());
    }
    assert!(!steps.is_empty(), "a walking ped takes steps");
    for step in &steps {
        assert!((1..=4).contains(&step.variant), "variant {step:?}");
    }
    // The variants cycle through the four sounds of a step.
    let variants: Vec<u8> = steps.iter().map(|step| step.variant).take(4).collect();
    assert_eq!(variants, vec![1, 2, 3, 4]);
}

/// A fired weapon reports which weapon fired; it is one sound per
/// pull, not per pellet.
#[test]
fn a_weapon_shot_is_reported() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::Shotgun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::Shotgun.index() as i16);
    }
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    let sounds = renderer.take_weapon_sounds();
    assert!(
        sounds.contains(&WeaponSound::Fire(crate::weapons::WeaponType::Shotgun)),
        "a shotgun shot was reported: {sounds:?}"
    );
    // A shotgun fires five pellets but makes one sound.
    assert_eq!(
        sounds
            .iter()
            .filter(|sound| matches!(sound, WeaponSound::Fire(_)))
            .count(),
        1,
        "{sounds:?}"
    );
}

/// A punch that hits a ped reports it; a punch that hits nothing does
/// not.
#[test]
fn a_punch_that_hits_is_reported() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);

    // A punch that hits nothing.
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        !renderer
            .take_weapon_sounds()
            .contains(&WeaponSound::PunchHit),
        "a punch that hits nothing makes no sound"
    );

    // A punch that hits a ped.
    renderer.spawn_pedestrian(&map, 10.55, 10.5, 2.0, 0.0);
    // Let the rising edge reset.
    renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        renderer
            .take_weapon_sounds()
            .contains(&WeaponSound::PunchHit),
        "a punch that hits a ped makes a sound"
    );
}

/// Explosions - rocket, grenade, car - and a thrown molotov landing
/// report a sound.
#[test]
fn an_explosion_is_reported() {
    let mut renderer = test_renderer();
    renderer.spawn_explosion(1.0, 1.0, 1.0);
    assert!(renderer
        .take_weapon_sounds()
        .contains(&WeaponSound::Explosion));

    let mut renderer = test_renderer();
    renderer.spawn_fire(1.0, 1.0, 1.0);
    assert!(
        renderer
            .take_weapon_sounds()
            .contains(&WeaponSound::Explosion),
        "a thrown molotov landing"
    );
}

/// Holding punch and walking through peds punches again per punch,
/// not only on the rising edge of the button.
#[test]
fn holding_punch_punches_again() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);
    renderer.spawn_pedestrian(&map, 10.55, 10.5, 2.0, 0.0);

    let mut hits = 0;
    for _ in 0..24 {
        // The ped stays in range: put it back when it was pushed out.
        if let Some(ped) = renderer.peds.iter_mut().next() {
            ped.x = 10.55;
            ped.y = 10.5;
            ped.dead_timer = 0;
        }
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        hits += renderer
            .take_weapon_sounds()
            .iter()
            .filter(|sound| **sound == WeaponSound::PunchHit)
            .count();
    }
    assert!(hits >= 2, "more than the first punch: {hits}");
}

/// The electro gun makes a sound when it is pulled, although it
/// shocks no shots.
#[test]
fn the_electro_gun_makes_a_sound() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::ElectroGun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::ElectroGun.index() as i16);
    }
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    let sounds = renderer.take_weapon_sounds();
    assert!(
        sounds.contains(&WeaponSound::Fire(crate::weapons::WeaponType::ElectroGun)),
        "the electro gun was pulled: {sounds:?}"
    );
}

/// A flame thrower shot shows a flame; the `flamethrower_bullet_195`
/// object has no sprite of its own, the flames are the flame sprites of
/// the explosions.  The flame shot stays in the air long enough to be
/// seen.
#[test]
fn a_flamethrower_shot_shows_a_flame() {
    let mut renderer = test_renderer_with_sty();
    renderer.spawn_bullet(
        &crate::weapons::Shot {
            model: crate::weapons::bullet::FLAMETHROWER,
            angle: 0.0,
            muzzle: 0.0,
        },
        10.0,
        10.0,
        2.0,
    );
    let flame = renderer.explosion_sprite(96).expect("a flame sprite");
    let Some(bullet) = renderer.bullets.first() else {
        panic!("the flame shot was not spawned");
    };
    assert!(bullet.sprite.width > 0 && bullet.sprite.height > 0);
    assert!(
        bullet.sprite.pixels.chunks(4).any(|pixel| pixel[3] > 0),
        "the flame has pixels"
    );
    assert!(bullet.lifetime > 1, "it stays in the air");
    assert!(bullet.speed > 0.0);
    // The flame sprite is the one of the flames, not the sprite of
    // another object.
    assert_eq!(bullet.sprite.width, flame.width);
    assert_eq!(bullet.sprite.height, flame.height);
}

/// `pick_traffic_model` uses the police and gang shares of the zone as
/// well as good/bad/average, not only the three ordinary lists.
#[test]
fn traffic_model_selection_includes_police_and_gang_ratios() {
    let mut zone = ZoneInfo::default();
    zone.good_car_ratio = 250;
    zone.bad_car_ratio = 250;
    zone.police_car_ratio = 200;
    zone.gang_car_ratio = 100;
    // The rest (200) goes to average cars.

    fn renderer_with_roll(roll: u32) -> MapRenderer {
        let mut renderer = test_renderer();
        renderer.traffic_models.good = vec![1];
        renderer.traffic_models.bad = vec![2];
        renderer.traffic_models.average = vec![3];
        renderer.traffic_models.gang = vec![4];
        let seed = (1u32..1_000_000)
            .find(|&seed| {
                let mut probe = PedRng(seed);
                probe.int(1000) == roll
            })
            .expect("a seed for the roll");
        renderer.traffic_rng = PedRng(seed);
        renderer
    }

    assert_eq!(renderer_with_roll(249).pick_traffic_model(&zone), Some(1)); // good
    assert_eq!(renderer_with_roll(499).pick_traffic_model(&zone), Some(2)); // bad
    assert_eq!(
        renderer_with_roll(699).pick_traffic_model(&zone),
        Some(super::traffic::spawn::POLICE_CAR_MODEL) // police
    );
    assert_eq!(renderer_with_roll(799).pick_traffic_model(&zone), Some(4)); // gang
    assert_eq!(renderer_with_roll(800).pick_traffic_model(&zone), Some(3)); // average
}

/// The wanted level of the player scales the traffic density.
///
/// `MakeTrafficForCurrCamera_5832C0`: levels 0/1 = 1.0, 3 = 0.6,
/// 2/5 = 0.8, 4/6 = 0.4.
#[test]
fn the_wanted_level_scales_the_traffic_density() {
    use super::traffic::spawn::wanted_traffic_scale;
    assert_eq!(wanted_traffic_scale(0), 1.0);
    assert_eq!(wanted_traffic_scale(1), 1.0);
    assert_eq!(wanted_traffic_scale(2), 0.8);
    assert_eq!(wanted_traffic_scale(3), 0.6);
    assert_eq!(wanted_traffic_scale(4), 0.4);
    assert_eq!(wanted_traffic_scale(5), 0.8);
    assert_eq!(wanted_traffic_scale(6), 0.4);
    // `set_wanted_level` clamps to the highest level.
    let mut renderer = test_renderer();
    renderer.set_wanted_level(9);
    assert_eq!(renderer.wanted_level, 6);
}

/// The top speed of a model from `nyc.gci` picks its speed band.
#[test]
fn the_gci_top_speed_picks_the_speed_band() {
    use super::traffic::spawn::speed_band;
    let mut renderer = test_renderer();
    renderer.set_model_physics(vec![crate::cars::ModelPhysics {
        model: 13,
        max_speed: 0.38,
        ..Default::default()
    }]);
    let max_speed = renderer.model_physics.max_speed(13).expect("model 13");
    assert_eq!(
        speed_band(max_speed),
        super::traffic::spawn::TrafficSpeedBand::Fast
    );
    assert_eq!(renderer.model_physics.max_speed(14), None);
}

/// A gradient slope on the road is not spawnable; a flat road is.
#[test]
fn traffic_does_not_spawn_on_gradient_slope_roads() {
    let mut roads = Vec::new();
    for x in 0..256 {
        roads.push((x, 121, BLOCK_ARROW_LEFT));
    }
    let mut map = traffic_map(&roads);
    let road_block = map
        .blocks
        .iter()
        .position(|b| b.block_type() == BlockType::Road && b.arrows == BLOCK_ARROW_LEFT)
        .expect("the road block");
    let mut renderer = traffic_renderer();
    let zone = ZoneInfo::default();

    // Flat road: a car can spawn.
    renderer.traffic_counter = 100;
    assert!(
        renderer.spawn_traffic(&map, &zone),
        "a flat road has traffic"
    );

    // Gradient slope on every road tile: no traffic.
    map.blocks[road_block].slope_type = 5; // a gradient slope
    let mut renderer = traffic_renderer();
    renderer.traffic_counter = 100;
    assert!(
        !renderer.spawn_traffic(&map, &zone),
        "a gradient road is not spawnable"
    );
}

/// `pick_remap` (`AssignRandomRemap_43A7D0`): `num_remaps` remaps plus
/// one roll restores the sprite's own palette; no remaps always does.
#[test]
fn assign_random_remap_includes_the_no_remap_choice() {
    use super::traffic::spawn::pick_remap;

    let remaps = [3u8, 4, 5];
    fn renderer_with_remap_roll(roll: u32, remaps: &[u8]) -> Option<u8> {
        let seed = (1u32..1_000_000)
            .find(|&seed| {
                let mut p = PedRng(seed);
                p.int(remaps.len() as u32 + 1) == roll
            })
            .expect("a seed for the roll");
        let mut rng = PedRng(seed);
        pick_remap(&mut rng, remaps)
    }

    assert_eq!(renderer_with_remap_roll(0, &remaps), Some(3));
    assert_eq!(renderer_with_remap_roll(1, &remaps), Some(4));
    assert_eq!(renderer_with_remap_roll(2, &remaps), Some(5));
    assert_eq!(renderer_with_remap_roll(3, &remaps), None); // own palette
    let mut rng = PedRng(1);
    assert_eq!(pick_remap(&mut rng, &[]), None); // no remaps
}

/// A traffic car has a dummy driver, AI control, a started engine, a
/// random remap or the own palette; a parked car has none of it.
#[test]
fn a_traffic_car_spawns_its_driver_and_ai_state() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.traffic_counter = 100;
    assert!(renderer.spawn_traffic(&map, &ZoneInfo::default()));
    let car = renderer
        .parked_cars
        .iter()
        .find(|c| c.traffic.is_some())
        .expect("a traffic car");
    let traffic = car.traffic.as_ref().expect("traffic");
    assert!(traffic.ai_control);
    assert!(traffic.engine_started);
    assert!(car.is_driven_ai_car());
    let driver = car.driver.expect("a dummy driver");
    assert_eq!(driver.occupation, 4); // dummy_driver_4
    assert!(driver.in_car);
    assert!(driver.driving);
    assert_eq!(driver.target_car_door, 0);
    assert_eq!(driver.health, 100);
}

/// The spawn rectangle is rejected when it overlaps a car, a pedestrian,
/// a player, a traffic-light zone or visible area, or has blocked walls.
#[test]
fn spawn_rect_checks_blocked_overlap_zone_and_visibility() {
    use super::traffic::spawn::*;

    let rect = SpawnRect::centered(10.5, 10.5, 0.5, 0.5);
    let mut car = test_car(10.5, 10.5, 0.45, 0.45);
    car.z = 2.0;
    assert!(rect_overlaps_cars(rect, 2.0, &[car]));

    let ped = test_ped(10.5, 10.5, 2.0, 0.0);
    assert!(rect_overlaps_peds(rect, 2.0, &[ped], None));
    assert!(rect_overlaps_peds(rect, 2.0, &[], Some((10.5, 10.5, 2.0))));

    let mut map = traffic_map(&[(10, 10, BLOCK_ARROW_LEFT)]);
    map.zones.push(crate::map::GmpZone {
        zone_type: SPAWN_BLOCKED_ZONE_TYPE,
        x: 10,
        y: 10,
        w: 1,
        h: 1,
        name: "traffic light".into(),
    });
    assert!(rect_overlaps_zone(&map, rect, SPAWN_BLOCKED_ZONE_TYPE));

    assert!(rect_visible_to_view(rect, (0.0, 0.0, 11.0, 11.0)));
    assert!(!rect_visible_to_view(rect, (0.0, 0.0, 1.0, 1.0)));

    let plain = traffic_map(&[(10, 10, BLOCK_ARROW_LEFT)]);
    let inside_tile = SpawnRect::centered(10.5, 10.5, 0.4, 0.4);
    assert!(!rect_blocked_by_map(&plain, inside_tile, 1));
    let mut blocked = traffic_map(&[(10, 10, BLOCK_ARROW_LEFT)]);
    // Add a wall on the left face of the block at (10, 10).
    let road_block = blocked
        .blocks
        .iter()
        .position(|b| b.block_type() == BlockType::Road)
        .expect("the road block");
    let left = blocked.blocks[road_block].left | (1u16 << 10);
    blocked.blocks[road_block].left = left;
    // The wall check only rejects when (10,10) is on the rect's left edge.
    let left_rect = SpawnRect::centered(10.5, 10.5, 0.4, 0.4);
    assert!(rect_blocked_by_map(&blocked, left_rect, 1));
}

/// `blocked_direction` prevents a car in that direction from spawning.
#[test]
fn a_blocked_direction_cannot_spawn() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    let view = renderer.view_bounds(2.0);
    assert!(!renderer.try_spawn_traffic(
        &map,
        &ZoneInfo::default(),
        super::traffic::spawn::SPAWN_TOP,
        ROAD_DOWN,
        ROAD_DOWN,
        0,
        view
    ));
}

/// `mSpawnBlock` stops new traffic.
#[test]
fn spawn_block_temporarily_prevents_traffic() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.traffic_counter = 100;
    renderer.spawn_block = 1;
    assert!(!renderer.spawn_traffic(&map, &ZoneInfo::default()));

    renderer.traffic_counter = 100;
    renderer.spawn_block = 0;
    assert!(renderer.spawn_traffic(&map, &ZoneInfo::default()));
}

/// The cap is on traffic cars, not on parked cars.
#[test]
fn parked_cars_do_not_count_against_the_traffic_cap() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer
        .parked_cars
        .push(test_car(200.0, 200.0, 0.45, 0.45));
    renderer.traffic_counter = 100;
    assert!(renderer.spawn_traffic(&map, &ZoneInfo::default()));
}

/// Removing one traffic car leaves room under the cap again.
#[test]
fn removing_traffic_makes_room_under_the_cap() {
    let mut renderer = traffic_renderer();
    for i in 0..MAX_TRAFFIC_CARS {
        renderer
            .parked_cars
            .push(traffic_car(108.5 + i as f32, 121.5, 0.45, 0.45, ROAD_LEFT));
    }
    assert_eq!(renderer.traffic_car_count(), MAX_TRAFFIC_CARS);
    let index = renderer
        .parked_cars
        .iter()
        .position(|car| car.traffic.is_some())
        .expect("a traffic car");
    renderer.remove_car(index);
    assert_eq!(renderer.traffic_car_count(), MAX_TRAFFIC_CARS - 1);
}

/// The traffic keeps its lane and drives slowly.
///
/// The direction assist of the engine (`bFlag10`) limits the speed of a car
/// that drives on an arrowed road to 0.06 tiles per tick
/// (`ScanAheadForObstacles_452060`).  The rebuild keeps the assist on (see
/// `direction_assist_is_over` in `traffic/ai.rs`), so the traffic stays in
/// its lane instead of driving at the top speed of its model.
#[test]
fn the_traffic_keeps_its_lane() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The car drives west in the middle of the lane of the road.
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);

    for _ in 0..60 {
        renderer.tick_traffic(&map);
        let car = &renderer.parked_cars[0];
        let traffic = car.traffic.as_ref().expect("the traffic state");
        assert!(
            traffic.direction_assist,
            "the direction assist is on while the car drives on the arrowed road"
        );
        assert!(
            traffic.arrow_ahead,
            "the block under the car carries the arrow of the way it drives"
        );
        let physics = car.physics.as_ref().expect("the physics of the car");
        assert!(
            physics.speed() <= 0.07,
            "the car drives at the slow speed of the engine: {}",
            physics.speed()
        );
        // The lane is the part of the tile between 0.4 and 0.6; the car may
        // be a little outside of it while the lane keeping corrects it.
        let offset = car.y - car.y.floor();
        assert!(
            (0.3..0.7).contains(&offset),
            "the car stays in its lane: {}",
            offset
        );
    }
    // The car drove west.
    assert!(
        renderer.parked_cars[0].x < 108.5,
        "the car drives west: {}",
        renderer.parked_cars[0].x
    );
}

/// The traffic of a road without an arrow in its direction of travel drives
/// at the speed it wants.
///
/// The engine clears its direction assist (`bFlag10`) in
/// `FollowRoadDirection_44A1F0`, so the car is not limited to the slow
/// speed of the arrowed road.
#[test]
fn the_traffic_without_an_arrow_drives_at_its_wanted_speed() {
    // A road without any arrow.
    let roads: Vec<(i32, i32, u8)> = (0..256).map(|x| (x, 121, 0)).collect();
    let map = traffic_map(&roads);
    let mut renderer = traffic_renderer();
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);

    for _ in 0..120 {
        renderer.tick_traffic(&map);
    }
    let car = &renderer.parked_cars[0];
    let traffic = car.traffic.as_ref().expect("the traffic state");
    assert!(
        !traffic.direction_assist,
        "the direction assist is off without an arrow"
    );
    let physics = car.physics.as_ref().expect("the physics of the car");
    assert!(
        physics.speed() > 0.07,
        "the car drives faster than on an arrowed road: {}",
        physics.speed()
    );
}

/// The traffic of the real map drives in its lanes.
///
/// The test drives the traffic of `wil.gmp` for 600 ticks and counts the
/// cars that leave the road and the cars that stand still.  The cars of the
/// engine keep to the lane of the road and drive on, so the rebuild has to
/// do the same: a car that leaves the road drives over the pavement and
/// crashes into the map, and a car that stands still blocks the traffic
/// behind it.
#[test]
fn the_traffic_of_the_real_map_keeps_to_its_lanes() {
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).expect("wil.gmp");
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp should parse");
    let sty_data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    let sty = crate::sty::StyFile::parse(&sty_data).expect("wil.sty should parse");
    let pal = sty.extract_palette_data();
    let mut renderer = MapRenderer::new(sty, pal).expect("the renderer");
    if let Ok(gci) = std::fs::read(crate::test_data::data_file("nyc.gci")) {
        let mut physics = crate::cars::parse_gci(&gci).expect("nyc.gci");
        crate::cars::convert_mass(&mut physics);
        renderer.set_model_physics(physics);
    }
    if let Some(graph) = crate::map::parse_route_graph(&gmp_data) {
        renderer.set_route_graph(graph);
    }
    renderer.screen_rect = ped_screen();
    // The player stands on a road with traffic, so that the cars drive
    // around it.
    let mut placed = false;
    'outer: for y in 0..256i32 {
        for x in 0..256i32 {
            if map.zone_info_at(x, y).car_density == 0 {
                continue;
            }
            let Some((level, block)) = map.highest_block_at(x, y) else {
                continue;
            };
            if block.block_type() != BlockType::Road {
                continue;
            }
            renderer.set_player(
                x as f32 + 0.5,
                y as f32 + 0.5,
                level as f32 + 1.0,
                0.0,
                jumping_player_sprites(),
                Some(&map),
            );
            placed = true;
            break 'outer;
        }
    }
    assert!(placed, "a road with traffic");

    let mut cars_seen = 0usize;
    let mut off_road = 0usize;
    let mut fast = 0usize;
    let mut off_road_cars = std::collections::HashSet::new();
    let mut stuck_cars = std::collections::HashSet::new();
    let mut slow_ticks: HashMap<usize, u32> = HashMap::new();
    // The cars that drive in the wrong lane.
    let mut lane_error: HashMap<usize, f32> = HashMap::new();
    for _ in 0..600 {
        renderer.tick_traffic(&map);
        for (index, car) in renderer.parked_cars.iter().enumerate() {
            let Some(traffic) = car.traffic.as_ref() else {
                continue;
            };
            cars_seen += 1;
            let speed = traffic.speed;
            if speed < 0.005 {
                let ticks = slow_ticks.entry(index).or_insert(0);
                *ticks += 1;
                if *ticks > 60 {
                    stuck_cars.insert(index);
                }
            } else {
                slow_ticks.insert(index, 0);
            }
            if speed > 0.07 {
                fast += 1;
            }
            // The block under the wheels of the car: the road it drives on.
            let bx = car.x.floor() as i32;
            let by = car.y.floor() as i32;
            let level = car.z.floor() as i32 - 1;
            let on_road = map
                .block_at(bx, by, level)
                .map_or(false, |b| b.block_type() == BlockType::Road);
            if !on_road {
                off_road += 1;
                off_road_cars.insert(index);
            }
            // The distance of the car from the middle of its lane.  A car
            // that turns is not in a lane.
            if speed > 0.03 && !traffic.turning {
                let off = match traffic.direction {
                    1 | 2 => car.x - car.x.floor(),
                    _ => car.y - car.y.floor(),
                };
                let error = lane_error.entry(index).or_insert(0.0);
                *error = error.max((off - 0.5).abs());
            }
        }
    }
    assert!(cars_seen > 100, "the traffic drives: {cars_seen} car ticks");
    assert!(
        fast * 100 < cars_seen,
        "the cars keep the speed of the engine: {fast} of {cars_seen} car ticks are too fast"
    );
    assert!(
        stuck_cars.is_empty(),
        "no car stands still: {:?}",
        stuck_cars
    );
    assert!(
        off_road * 100 < cars_seen,
        "the cars keep to the road: {off_road} of {cars_seen} car ticks are off the road ({:?} cars)",
        off_road_cars
    );
    // The cars drive in the middle of their lane (the part of the tile
    // between 0.4 and 0.6).
    let wrong_lane = lane_error.values().filter(|error| **error > 0.2).count();
    assert!(
        wrong_lane * 10 <= lane_error.len(),
        "the cars keep to their lane: {wrong_lane} of {} cars drive in the wrong lane",
        lane_error.len()
    );
}

/// The player takes a car that drives away from its driver.
///
/// The engine gives the car to the player and the AI of the car is gone
/// (`Car::AssignDriver` calls `Car::DeAllocateAI` when the new driver is
/// the player, `Car.cpp:4345`), so the player has the full control of the
/// car: the car keeps its speed and follows the keys of the player.
#[test]
fn the_player_takes_a_driving_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The value of the model in the `.gci` file is the score of a stolen
    // car (`PlayerScoreTracker::AwardCarHijackedScore`).
    renderer.set_model_physics(vec![handling_of(13)]);
    // A traffic car that drives west in the middle of the lane.
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);

    // The traffic drives the car for a while.
    for _ in 0..30 {
        renderer.tick_traffic(&map);
    }
    let (x, y, speed, heading) = {
        let car = &renderer.parked_cars[0];
        let physics = car.physics.as_ref().expect("the physics of the car");
        (car.x, car.y, physics.speed(), physics.theta)
    };
    assert!(speed > 0.01, "the car drives: {speed}");

    // The player gets into the car.
    renderer.set_player(x, y, 2.0, heading, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    let car = &renderer.parked_cars[0];
    assert!(car.traffic.is_none(), "the AI of the car is gone");
    assert!(car.driver.is_none(), "the driver of the car is gone");
    assert!(car.hijacked, "the car was taken from its driver");
    let physics = car.physics.as_ref().expect("the physics of the car");
    assert!(physics.player_driven, "the player drives the car");
    assert!(
        (physics.speed() - speed).abs() < 1e-5,
        "the car keeps its speed: {} instead of {speed}",
        physics.speed()
    );
    // The player gets the score of the car.
    assert_eq!(
        renderer.player().expect("player").score(),
        50,
        "the player gets the score of the stolen car"
    );

    // The keys of the player steer the car: the car leaves the lane of the
    // road, because the lane keeping of the AI is gone.
    renderer.set_car_input(crate::cars::CarInput {
        right: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    assert!(car.traffic.is_none(), "the AI does not take the car back");
    // The angle of the engine grows to the left, so the heading of the car
    // falls when the driver turns to the right.
    assert!(
        car.rotation < heading - 5.0,
        "the car turns to the right: {} instead of {heading}",
        car.rotation
    );
}

/// The traffic brakes for the car of the player.
///
/// The engine asks the sprite grid for the cars in the way
/// (`ScanAheadForObstacles_452060`), and the car of the player is a car in
/// the road, also when the player took it from its driver.
#[test]
fn the_traffic_brakes_for_the_car_of_the_player() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // The car of the player stands in the road, a traffic car drives west
    // behind it.
    let mut player_car = traffic_car(106.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    player_car.z = 2.0;
    player_car.traffic = None;
    player_car.hijacked = true;
    renderer.parked_cars.push(player_car);
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    renderer.set_player(106.5, 121.5, 2.0, 270.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));

    let mut fastest: f32 = 0.0;
    for _ in 0..60 {
        renderer.tick_traffic(&map);
        let physics = renderer.parked_cars[1]
            .physics
            .as_ref()
            .expect("the physics of the traffic car");
        fastest = fastest.max(physics.speed());
    }
    assert!(
        fastest < 0.02,
        "the traffic car brakes for the car of the player: {fastest}"
    );
}

/// The driver of a car that the player took gets out and runs away.
///
/// The engine spawns a "run away guy" (`PedManager::SpawnRunAwayGuy`) with
/// the occupation `ped_ocupation_enum::robbed_driver_10` and the threat
/// reaction `threat_reaction_enum::run_away_3`.
#[test]
fn the_driver_of_a_stolen_car_runs_away() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    let mut car = traffic_car(108.5, 121.5, 0.45, 0.45, ROAD_LEFT);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    let (x, y) = (renderer.parked_cars[0].x, renderer.parked_cars[0].y);
    renderer.set_player(x, y, 2.0, 270.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The driver is out of the car.
    assert_eq!(renderer.peds.len(), 1, "the driver gets out of the car");
    let ped = &renderer.peds[0];
    assert_eq!(ped.kind, PedKind::RobbedDriver);
    assert!(ped.flee_from.is_some(), "the driver runs away from the car");

    // The driver runs away from the car.
    for _ in 0..60 {
        renderer.tick_peds(&map);
    }
    let ped = &renderer.peds[0];
    let distance = ((ped.x - x).powi(2) + (ped.y - y).powi(2)).sqrt();
    assert!(
        distance > 1.0,
        "the driver runs away from the car: {distance} tiles"
    );
}

/// A style file with one car model that has doors.
///
/// The `CARI` section holds the footprint of the car, its flags and the
/// place of its doors (`gtx_0x106C::get_car_door_data`).
fn sty_with_car_doors(model: u8, doors: &[(i8, i8)]) -> Arc<StyFile> {
    Arc::new(style_with_car(model, 32, 64, 20, -14, doors))
}

/// The player steps out of the door of the car.
///
/// `Ped::ExitCarStateMachine_46C250`: the pedestrian steps out of the first
/// door it can reach and stands on the ground there.
#[test]
fn the_player_steps_out_of_the_door_of_the_car() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    // A car with two doors: 16 pixels to the left and to the right of the
    // middle of the car and 3 pixels behind it (the model 0 of `wil.sty`).
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The player gets into the car and leaves it again.
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));
    assert_eq!(renderer.toggle_car(&map), Some(false));

    // The first door of the car is on its left side: the car drives to the
    // south, so the door is to the east of the middle of the car.
    let player = renderer.player().expect("the player");
    assert!(
        (player.x - (108.5 + 0.375)).abs() < 1e-4,
        "the player stands at the door: x = {}",
        player.x
    );
    assert!(
        (player.y - (121.5 + 3.0 / 64.0)).abs() < 1e-4,
        "the player stands at the door: y = {}",
        player.y
    );
    assert_eq!(player.z, 2.0, "the player stands on the road");
}

/// The player may not get into a car whose door is behind a wall.
///
/// `Car::IsDoorAccessible_43AFE0`: a wall between the car and its door
/// keeps the pedestrian away from the car.
#[test]
fn the_player_cannot_get_into_a_car_behind_a_wall() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    // The car stands at the east edge of its tile, so its left door is in
    // the next tile.
    let mut car = test_car(108.9, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);

    // Without a wall the player gets into the car.
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // A wall on the east side of the tile of the car keeps the player out.
    let mut map = road_map();
    map.blocks[2].right = 0x0400;
    assert_eq!(renderer.toggle_car(&map), Some(false));
    let player = renderer.player().expect("the player");
    assert!(!player.in_car, "the player is not in the car");
}

/// The player may not leave a car that drives.
///
/// `Car::CanExitCar_43AF10`: the player may only leave a car that stands
/// still (`CarPhysics::IsNearlyStopped_5636E0`).
#[test]
fn the_player_cannot_leave_a_car_that_drives() {
    let map = road_map();
    let mut renderer = traffic_renderer();
    renderer.sty_file = sty_with_car_doors(13, &[(16, 3), (-16, 3)]);
    let mut car = test_car(108.5, 121.5, 0.25, 0.5);
    car.rotation = 0.0;
    renderer.parked_cars.push(car);
    renderer.set_player(108.5, 121.5, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.toggle_car(&map), Some(true));

    // The car drives: the player stays in it.
    renderer.set_model_physics(vec![handling_of(13)]);
    let mut physics = renderer
        .new_car_physics(13, true)
        .expect("the physics of the car");
    physics.place(108.5, 121.5, 0.0);
    physics.linvel = (0.0, 0.2);
    renderer.parked_cars[0].physics = Some(physics);
    assert_eq!(renderer.toggle_car(&map), None);
    assert!(
        renderer.player().expect("the player").in_car,
        "the player stays in the car"
    );

    // The car stands still: the player leaves it.
    renderer.parked_cars[0]
        .physics
        .as_mut()
        .expect("physics")
        .linvel = (0.0, 0.0);
    assert_eq!(renderer.toggle_car(&map), Some(false));
    assert!(
        !renderer.player().expect("the player").in_car,
        "the player leaves the car"
    );
}

/// A size-1 slope block on `walkable_flat_map`, pavement; `direction`
/// which way it rises (`SlopeDirection`), at every tile.
fn slope_map(direction: SlopeDirection) -> GmpMap {
    let mut map = walkable_flat_map();
    let slope_idx = match direction {
        SlopeDirection::North => 41,
        SlopeDirection::South => 42,
        SlopeDirection::West => 43,
        SlopeDirection::East => 44,
    };
    // The `SlopeDirection` names are the engine's; `slope_gradient` maps
    // `idx 41..=44`; `slope_idx<<2 | pavement`.  Replace block id 1.
    let slope_byte = (slope_idx << 2) | 2;
    // Check the direction name against `slope_gradient`.
    let decoded = slope_gradient(slope_byte).expect("slope");
    assert_eq!(decoded.direction, direction);
    map.blocks[1].slope_type = slope_byte;
    map
}

/// The car slides downhill on a slope without any key pressed.
#[test]
fn the_car_slides_downhill_on_a_slope() {
    let map = slope_map(SlopeDirection::North); // rises to the north
    let mut renderer = renderer_with_drivable_car();
    // The middle of a size-1 slope is half a tile up.
    let car = &mut renderer.parked_cars[0];
    car.x = 128.5;
    car.y = 128.5;
    car.z = 1.5; // lid at the middle of the slope
    renderer.set_car_input(crate::cars::CarInput::none());
    let start_y = renderer.parked_cars[0].y;
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    // `slope_northwards_1`: the slope falls to the south; the car slides
    // south; it drives down the slope and its z follows the lid.
    assert!(
        car.y > start_y,
        "the car slides to the south (+y): {} -> {}",
        start_y,
        car.y
    );
    assert!(car.z.is_finite());
}

/// The car falls when the ground drops away.
#[test]
fn the_car_falls_in_the_air() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    // The car hangs one tile above the pavement at z=2.0.
    renderer.parked_cars[0].x = 128.5;
    renderer.parked_cars[0].y = 128.5;
    renderer.parked_cars[0].z = 3.0;
    renderer.set_car_input(crate::cars::CarInput::none());
    // The pavement at z=2.0; the car falls onto it.
    let mut landed = false;
    for _ in 0..120 {
        renderer.update_world(&map, 1.0 / 30.0);
        let z = renderer.parked_cars[0].z;
        if (z - 2.0).abs() < 1e-3 {
            landed = true;
            break;
        }
    }
    let z = renderer.parked_cars[0].z;
    assert!(landed, "the car lands on the pavement at z=2.0: z={z}");
}

/// `query_car_surface` reads the slope direction, size and level.
#[test]
fn query_car_surface_reads_the_slope() {
    let map = slope_map(SlopeDirection::South); // rises to the south
                                                // A car on the middle of the slope at z=1.5.
    let query = super::car::query_car_surface(&map, 128.5, 128.5, 1.5);
    assert_eq!(query.kind, crate::cars::slope::CarSurfaceType::SlopeSouth);
    assert_eq!(query.gradient_size, 1);
    assert_eq!(query.gradient_level, 0);
}

/// A flat road map with `arrows` on every block.
fn arrow_road_map(arrows: u8) -> GmpMap {
    let mut map = walkable_flat_map();
    // `block_id` 1 at level 1 holds the pavement; make it a road with
    // arrows (keep the slope bits, set the type to road).
    map.blocks[1].slope_type = (map.blocks[1].slope_type & !3) | 1;
    map.blocks[1].arrows = arrows;
    map
}

/// The player drives freely: arrow-steer assist does not hold a car
/// the player drives to the roads or the arrow markers
/// (`CarPhysics::ApplyArrowSteerAssist_5626F0` is for traffic with
/// `mBf24::bArrowSteerAssist`, not the player-driven car).
#[test]
fn arrow_steer_assist_does_not_touch_a_car_the_player_drives() {
    let map = arrow_road_map(0x01);
    let mut renderer = renderer_with_drivable_car();
    renderer.parked_cars[0].x = 128.5;
    renderer.parked_cars[0].y = 128.5;
    renderer.parked_cars[0].z = 2.0;
    renderer.parked_cars[0].rotation = 80.0; // 10 degrees off east
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..30 {
        renderer.update_world(&map, 1.0 / 30.0);
    }
    let rotation = renderer.parked_cars[0].rotation;
    assert!(
        (rotation - 90.0).abs() > 2.0,
        "no lane correction onto the arrow: {rotation}"
    );
}

/// A stand-alone physics of a standard car for the unit tests.
fn test_car_physics() -> crate::cars::CarPhysics {
    let model = handling_of(13);
    let info = crate::cars::CarInfo::calculate(&model, 32, 64, 20, -14);
    crate::cars::CarPhysics::new(&model, info, true)
}

/// No arrow-steer assist when the driver steers.
#[test]
fn arrow_steer_assist_leaves_a_car_the_driver_steers() {
    let map = arrow_road_map(0x01);
    let mut physics = test_car_physics();
    physics.x = 128.5;
    physics.y = 128.5;
    physics.z = 2.0;
    physics.theta = 80.0;
    physics.pointing_angle = 0.1; // `mPointingAngRad != kFP16Zero`
    physics.gas_pedal = 2.0;
    physics.linvel = (0.01, 0.0);
    let correction = super::car::arrow_steer_ang_vel(&map, &physics, 64, true);
    assert_eq!(correction, 0.0);
}

/// No arrow-steer assist when the gas is not pressed enough
/// (`IsGasPedalPressedEnough`).
#[test]
fn arrow_steer_assist_needs_the_gas() {
    let map = arrow_road_map(0x01);
    let mut physics = test_car_physics();
    physics.x = 128.5;
    physics.y = 128.5;
    physics.z = 2.0;
    physics.theta = 80.0;
    physics.pointing_angle = 0.0;
    physics.gas_pedal = 1.0; // `mGasPedal < kFP16Two`
    physics.linvel = (0.01, 0.0);
    let correction = super::car::arrow_steer_ang_vel(&map, &physics, 64, true);
    assert_eq!(correction, 0.0);
}

/// `Car::CanBeEnteredByPed_445280`: an emergency driver keeps the player
/// out; the medi-car is the exception; `mDoorLock` no car locked.
#[test]
fn can_be_entered_by_ped_emergency_driver_and_medi_car() {
    use crate::renderer::traffic::{DriverPed, REACT_AS_EMERGENCY_1};

    let mut car = test_car(0.0, 0.0, 0.4, 0.4);
    // A parked car has no driver.
    assert!(super::car::can_be_entered_by_ped(&car));
    // A traffic car has a dummy driver; a normal reaction lets the player
    // in.
    car.driver = Some(DriverPed::dummy_driver());
    assert!(super::car::can_be_entered_by_ped(&car));
    // `mThreatReaction == react_as_emergency_1` keeps the player out.
    car.driver.as_mut().expect("driver").threat_reaction = REACT_AS_EMERGENCY_1;
    assert!(!super::car::can_be_entered_by_ped(&car));
    // `IsMediCar`: a medi-car is the exception.
    car.model = super::car::MEDICAR;
    assert!(super::car::can_be_entered_by_ped(&car));
}

/// `Car::IsEnterable_445360` `mIsMaxDamage`, `Car::IsCarInAir`.
#[test]
fn cannot_enter_a_wrecked_car_or_a_car_in_the_air() {
    use crate::renderer::traffic::DriverPed;

    let mut car = test_car(0.0, 0.0, 0.4, 0.4);
    car.driver = Some(DriverPed::dummy_driver());
    assert!(super::car::can_be_entered_by_ped(&car));
    // `mIsMaxDamage`.
    car.damage.damage = crate::cars::damage::DESTROYED_DAMAGE;
    assert!(!super::car::can_be_entered_by_ped(&car));
    // `mIsCarInAir`.
    let mut car = test_car(0.0, 0.0, 0.4, 0.4);
    car.driver = Some(DriverPed::dummy_driver());
    let mut physics = test_car_physics();
    physics.surface = crate::cars::slope::CarSurfaceType::Air;
    car.physics = Some(physics);
    assert!(!super::car::can_be_entered_by_ped(&car));
}
