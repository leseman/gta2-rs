//! The tests of the mesh of the map: the blocks, the faces, the slopes and the light.

use super::common::*;
use crate::map::SlopeGradient;
use crate::renderer::lighting::FaceShading;
use crate::renderer::mesh::{
    atlas_uv, engine_angle, face_uvs, quad_triangle_indices, segment_hit_sprite,
    sprite_world_corners, triangle_uv, FaceKind, ATLAS_COLS, ATLAS_HEIGHT, ATLAS_WIDTH, TILE_PX,
    TILE_UV_HI, TILE_UV_LO,
};
use crate::renderer::player::GAME_TICK;
use crate::renderer::*;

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

/// The void behind the last city sprites is filled: a cell outside the map
/// draws the block of the edge column it clamps to
/// (`Map_0x370::GetBlockClamped`, reG2 `Source/map_0x370.cpp:821`), so the
/// city runs to the edge of the view instead of ending in emptiness.
#[test]
fn the_city_fills_the_void_past_its_edge() {
    use crate::map::Column;
    // A block on the east edge column (x = 255), the last city tile.
    let mut map = one_block_map(BlockInfo {
        left: 1,
        right: 1,
        top: 1,
        bottom: 1,
        lid: 1,
        arrows: 0,
        slope_type: 0,
    });
    // Move the block from (128, 128) to the east edge (255, 128).
    map.columns[128 * 256 + 128] = None;
    map.columns[128 * 256 + 255] = Some(Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    let mut renderer = test_renderer();
    // The camera sits west of the edge, so the view reaches past x = 255:
    // the cells 256.. draw nothing of their own, but clamp onto the edge
    // column and draw its block.
    renderer.set_camera_center(250.0, 128.5);
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let mesh = renderer.build_mesh(&map, rect, egui::TextureId::default());
    // Every quad of the mesh shows the tile of the edge block.  One block
    // emits at most its five faces; the clamped copies past the edge add
    // their own, so the mesh holds more quads than one block can.
    let quads = mesh.vertices.len() / 4;
    assert!(
        quads > 5,
        "the cells past the map edge draw the edge block: {quads} quads"
    );
}

/// Faces must be emitted in the engine's per-block order
/// (left, right, top, bottom, lid) so painter blending matches.
///
/// A wall the camera is behind is culled (`draw_*` drops it when its
/// projected vertices invert), so no single viewpoint emits all five faces;
/// the emitted faces keep the engine order at every viewpoint.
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
    let mut renderer = test_renderer();
    let rect = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    let tiles_of = |mesh: &egui::Mesh| -> Vec<u16> {
        (0..mesh.vertices.len() / 4)
            .map(|quad| {
                let uv = mesh.vertices[quad * 4].uv;
                let col = (uv.x * ATLAS_WIDTH as f32).floor() as usize / TILE_PX;
                let row = (uv.y * ATLAS_HEIGHT as f32).floor() as usize / TILE_PX;
                (row * ATLAS_COLS + col) as u16
            })
            .collect()
    };

    // The default camera sits on the block's north-west corner: the west and
    // north walls face it, the east and south walls are culled.
    let mesh = renderer.build_mesh(&map, rect, egui::TextureId::default());
    assert_eq!(
        tiles_of(&mesh),
        vec![
            face_tile(faces[0]),
            face_tile(faces[2]),
            face_tile(faces[4])
        ]
    );

    // From the north-east the east and north walls face the camera.
    renderer.camera.center_x = 131.0;
    renderer.camera.center_y = 126.0;
    let mesh = renderer.build_mesh(&map, rect, egui::TextureId::default());
    assert_eq!(
        tiles_of(&mesh),
        vec![
            face_tile(faces[1]),
            face_tile(faces[2]),
            face_tile(faces[4])
        ]
    );

    // From the south-west the west and south walls face the camera.
    renderer.camera.center_x = 126.0;
    renderer.camera.center_y = 131.0;
    let mesh = renderer.build_mesh(&map, rect, egui::TextureId::default());
    assert_eq!(
        tiles_of(&mesh),
        vec![
            face_tile(faces[0]),
            face_tile(faces[3]),
            face_tile(faces[4])
        ]
    );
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

/// Without `flat`, both opposite faces are real walls on their own edges
/// (not mirrored onto one edge like a fence).  From any one viewpoint only
/// the facing wall draws - the away-facing one is culled - so each wall is
/// checked from its own side.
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
    let mut renderer = test_renderer();

    // Default camera on the west edge (x=128): the west wall faces it and
    // every vertex sits on the centre line.
    let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
    assert_eq!(mesh.vertices.len(), 4, "west side: one quad");
    assert_eq!(quad_tile(&mesh, 0), 5);
    for v in &mesh.vertices {
        assert!(
            (v.pos.x - 400.0).abs() < 1.0,
            "west wall must sit on x=128: {:?}",
            v.pos
        );
    }

    // From the east the east wall faces the camera, on its own edge x=129,
    // which projects west of the centre line.
    renderer.camera.center_x = 131.0;
    let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
    assert_eq!(mesh.vertices.len(), 4, "east side: one quad");
    assert_eq!(quad_tile(&mesh, 0), 6);
    for v in &mesh.vertices {
        assert!(v.pos.x < 350.0, "east wall must sit on x=129: {:?}", v.pos);
    }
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
    let mut renderer = test_renderer();
    let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

    // Default camera on the north-west corner: the east and south walls face
    // away and are culled, leaving the cut face and the lid.  The cut still
    // comes first, as in the engine order (right, cut, bottom, lid).
    assert_eq!(mesh.vertices.len(), 2 * 4);
    assert_eq!(quad_tile(&mesh, 0), 7);
    assert_eq!(quad_tile(&mesh, 1), 10);

    // From the north-east the east wall faces the camera and precedes the cut:
    // right, cut, lid (the south wall is culled from there).
    renderer.camera.center_x = 130.0;
    renderer.camera.center_y = 126.0;
    let mesh_ne = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
    assert_eq!(mesh_ne.vertices.len(), 3 * 4);
    assert_eq!(quad_tile(&mesh_ne, 0), 8);
    assert_eq!(quad_tile(&mesh_ne, 1), 7);
    assert_eq!(quad_tile(&mesh_ne, 2), 10);

    // The cut runs from the north-east corner to the south-west corner.
    let cut = &mesh.vertices[0..4];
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
    let mut renderer = test_renderer();
    let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

    // Default camera on the north-west corner: the east and south walls face
    // away and are culled, leaving only the cut triangle (west tile).  No lid.
    assert_eq!(mesh.vertices.len(), 3);
    assert_eq!(vertex_tile(&mesh, 0), 7);

    // From the south-east both walls face the camera and precede the cut:
    // east, south, triangle.
    renderer.camera.center_x = 131.0;
    renderer.camera.center_y = 131.0;
    let mesh_se = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
    assert_eq!(mesh_se.vertices.len(), 2 * 4 + 3);
    assert_eq!(quad_tile(&mesh_se, 0), 8);
    assert_eq!(quad_tile(&mesh_se, 1), 9);
    assert_eq!(vertex_tile(&mesh_se, 8), 7);

    // Peak at the south-east corner, diagonal feet at SW and NE.
    let tri = &mesh.vertices[0..3];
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
    let mut renderer = test_renderer();
    let mesh = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());

    // Default camera on the north-west corner: the east wall faces away and
    // is culled.  Engine order for 51 among the emitted faces: cut triangle,
    // north wall, lid.
    assert_eq!(mesh.vertices.len(), 2 * 4 + 3);
    assert_eq!(vertex_tile(&mesh, 0), 7);
    assert_eq!(vertex_tile(&mesh, 3), 9);
    assert_eq!(vertex_tile(&mesh, 7), 10);

    // From the north-east both walls face the camera, in engine order:
    // cut triangle, east wall, north wall, lid.
    renderer.camera.center_x = 130.0;
    renderer.camera.center_y = 126.0;
    let mesh_ne = renderer.build_mesh(&map, screen_rect(), egui::TextureId::default());
    assert_eq!(mesh_ne.vertices.len(), 3 * 4 + 3);
    assert_eq!(vertex_tile(&mesh_ne, 0), 7);
    assert_eq!(vertex_tile(&mesh_ne, 3), 8);
    assert_eq!(vertex_tile(&mesh_ne, 7), 9);
    assert_eq!(vertex_tile(&mesh_ne, 11), 10);

    // Lid slots for 51 are NW, NE, SE, NW (the last is folded).
    let lid = &mesh.vertices[7..11];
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

    // The lid is the last emitted quad of the block (the east and south
    // walls are culled from the default camera on the north-west corner,
    // leaving left, top, lid).
    const LID: usize = 2 * 4;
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
    // South-west of the block, so the west wall, the south wall and the lid
    // face the camera; the east and north walls are culled.
    renderer.camera.center_x = 126.5;
    renderer.camera.center_y = 131.5;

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
    assert_eq!(
        partial.vertices.len(),
        12,
        "left, bottom, lid: four vertices each"
    );
    assert_eq!(full.vertices.len(), 12);

    // Quads are appended left, bottom, lid from this viewpoint.
    const BOTTOM: usize = 1 * 4;
    const LID: usize = 2 * 4;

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

/// An animated object cycles through its frames: the counter goes up every
/// tick and the frame changes once it reaches `frame_max`
/// (`Object::UpdateAnimation_5257D0`: `mFrameCounter >= mNextFrameMax`),
/// like the thrown objects of the combat code.
#[test]
fn animated_pickup_cycles_through_its_frames() {
    let mut renderer = bare_renderer();
    let mut object = test_script_object(200, 128.5, 128.5);
    object.sprites = (0..3)
        .map(|_| StySprite {
            width: 4,
            height: 4,
            pixels: vec![255; 4 * 4 * 4],
        })
        .collect();
    object.textures = vec![None, None, None];
    object.frame_max = 4;
    renderer.script_objects.push(object);

    for _ in 0..3 {
        renderer.update_script_object_anims();
    }
    assert_eq!(
        renderer.script_objects[0].frame, 0,
        "the first frame is still shown"
    );

    renderer.update_script_object_anims();
    assert_eq!(
        renderer.script_objects[0].frame, 1,
        "the counter reached frame_max"
    );

    for _ in 0..10 {
        renderer.update_script_object_anims();
    }
    assert_eq!(renderer.script_objects[0].frame, 0, "the cycle wraps");
}

/// The kill frenzy skull (286) is animated, not a static marker: the
/// definition table gives it eight sprites cycling every three ticks
/// (`ObjectDefinitions.cpp:134`: behavior `animated_2`, `frame_max` 3), so
/// the decoder hands back all eight frames.
#[test]
fn the_kill_frenzy_icon_decodes_to_eight_frames() {
    let renderer = test_renderer_with_sty();
    let skull = renderer.code_object_sprites(286);
    assert_eq!(skull.len(), 8, "the skull has eight frames");
    assert!(
        skull.windows(2).any(|w| w[0].pixels != w[1].pixels),
        "the frames differ: the skull animates"
    );
}

/// The animated pickups of the style file decode to their eight frames:
/// the machine gun (201) and the armour (231) spin through eight sprites,
/// while the unnamed weapon 11 (211) has a single static sprite.
#[test]
fn wil_pickup_frames_decode() {
    let renderer = test_renderer_with_sty();
    let smg = renderer.code_object_sprites(201);
    assert_eq!(smg.len(), 8, "the machine gun pickup has eight frames");
    assert!(
        smg.iter().all(|s| s.width > 0 && s.height > 0),
        "every frame has a picture"
    );
    assert!(
        smg.windows(2).any(|w| w[0].pixels != w[1].pixels),
        "the frames differ: the pickup spins"
    );

    let armour = renderer.code_object_sprites(231);
    assert_eq!(armour.len(), 8, "the armour pickup has eight frames");

    let single = renderer.code_object_sprites(211);
    assert_eq!(single.len(), 1, "weapon 11 has one static sprite");
}
