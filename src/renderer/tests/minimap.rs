//! The minimap: the map built from the lids, the explored cells and
//! the pins (`PortMinimap`, reG2 `port/src/minimap.cpp`).
//!
//! The map picture is built once per level from the top lid of every
//! column (`BuildMap`/`TopLid`): blocks with no lid show the level's
//! most common water lid, and a mostly see-through lid above the
//! ground lets the one below show.  A pin shows once its place is
//! explored (the church always).

use super::common::{road_map, test_renderer_with_sty};
use crate::renderer::minimap::{
    blocks_across, build_minimap_colours, edge_alpha, pin_found, ExploredMinimap, MinimapPin,
    PinKind, MAX_BLOCKS_ACROSS, MIN_BLOCKS_ACROSS,
};

/// The empty map's colour (`Rgba(0.04, 0.06, 0.08)` in the port's
/// `DrawMap`).
const EMPTY: egui::Color32 = egui::Color32::from_rgb(10, 15, 20);

/// The map picture is built from the lids of the level: every block of
/// the test map has a lid tile of the style, so no texel of the city
/// stays the empty colour.
#[test]
fn the_map_picture_is_built_from_the_lids() {
    let map = road_map();
    let mut renderer = test_renderer_with_sty();
    renderer.tiles = renderer
        .sty_file
        .parse_tiles(&renderer.pal_data)
        .expect("the tiles of wil.sty");
    renderer.set_minimap_map(&map);

    let image = renderer.minimap_image.as_ref().expect("the map picture");
    assert_eq!(image.pixels().len(), 1024 * 1024, "4 texels per block");
    // The middle texel of the road block at (100, 121) and of the
    // pavement block at (100, 100) both carry their lid's colour.
    let texel = |x: usize, y: usize| image.pixels()[y * 1024 + x];
    assert_ne!(
        texel(100 * 4 + 2, 121 * 4 + 2),
        EMPTY,
        "the road block shows its lid"
    );
    assert_ne!(
        texel(100 * 4 + 2, 100 * 4 + 2),
        EMPTY,
        "the pavement block shows its lid"
    );
}

/// The colour builder on its own: a map without a style (no tiles)
/// builds the empty colour everywhere instead of failing.
#[test]
fn the_map_picture_without_tiles_is_the_empty_colour() {
    let map = road_map();
    let pixels = build_minimap_colours(&map, &[], &|_| false);
    assert_eq!(pixels.len(), 1024 * 1024 * 4);
    assert_eq!(&pixels[0..4], &[10, 15, 20, 255]);
}

/// Blocks across the map: 22 on foot up to 36 widened
/// (`BlocksAcross`, `minimap.cpp`).
#[test]
fn blocks_across_the_map_clamps_between_22_and_36() {
    assert_eq!(blocks_across(4.0), MIN_BLOCKS_ACROSS);
    assert_eq!(blocks_across(11.0), MIN_BLOCKS_ACROSS);
    assert_eq!(blocks_across(15.0), 30.0);
    assert_eq!(blocks_across(100.0), MAX_BLOCKS_ACROSS);
}

/// A marker past the edge fades to half (`EdgeAlpha`).
#[test]
fn a_marker_past_the_edge_fades_to_half() {
    assert_eq!(edge_alpha(0.5), 1.0);
    assert_eq!(edge_alpha(1.0), 1.0);
    assert_eq!(edge_alpha(3.0), 0.75);
    assert_eq!(edge_alpha(5.0), 0.5);
    assert_eq!(edge_alpha(9.0), 0.5);
}

/// The explored cells: the square of the view marks its cells, and a
/// pin shows once its cell is marked - the church always
/// (`PortExplored`, `Found`).
#[test]
fn a_pin_shows_once_its_place_is_explored() {
    let mut explored = ExploredMinimap::default();
    let garage = MinimapPin {
        x: 100.0,
        y: 100.0,
        kind: PinKind::Garage,
    };
    let church = MinimapPin {
        x: 200.0,
        y: 200.0,
        kind: PinKind::Church,
    };
    assert!(!pin_found(&garage, &explored), "unexplored: no pin yet");
    assert!(pin_found(&church, &explored), "the church always shows");

    // The view square (22 blocks across centred on the player) marks
    // the cells it touches.
    explored.mark(100.0, 100.0, 22.0);
    assert!(explored.is_explored(100.0, 100.0));
    assert!(
        explored.is_explored(111.0, 100.0),
        "the edge cell is marked"
    );
    assert!(!explored.is_explored(200.0, 200.0));
    assert!(pin_found(&garage, &explored));
}

/// The churches of the level script are found: the `THREAD_DECLARE5`
/// areas whose thread saves the game (`FindChurches`).
#[test]
fn the_churches_of_the_level_script_are_found() {
    let data = std::fs::read(crate::test_data::data_file("wil.scr")).expect("wil.scr");
    let scr = crate::scr::ScrFile::parse(&data).expect("wil.scr parses");
    let vm = crate::script::ScriptManager::new(scr.base_pointers(), scr.script_data().to_vec());
    let churches = vm.church_positions();
    assert!(!churches.is_empty(), "Downtown has a church save point");
    for (x, y) in &churches {
        assert!(
            (0.0..256.0).contains(x) && (0.0..256.0).contains(y),
            "the church at ({x}, {y}) is in the city"
        );
    }
}
