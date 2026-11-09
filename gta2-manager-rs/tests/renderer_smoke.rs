//! Headless smoke test for the map renderer.
//! Confirms render() runs against the real area maps (wil, ste, bil)
//! without panicking and that STY tiles / GMP columns load correctly.
//! A regression guard for the map rendering path.

use gta2_manager_rs::map::{parse_gmp, parse_scr_lighting};
use gta2_manager_rs::renderer::MapRenderer;
use gta2_manager_rs::sty::StyFile;

#[test]
fn render_headless_smoke() {
    // The three playable areas: 1 = wil, 2 = ste, 3 = bil.
    for area in ["wil", "ste", "bil"] {
        let sty_data = std::fs::read(format!("GTA2/data/{area}.sty"))
            .unwrap_or_else(|e| panic!("{area}.sty: {e}"));
        let gmp_data = std::fs::read(format!("GTA2/data/{area}.gmp"))
            .unwrap_or_else(|e| panic!("{area}.gmp: {e}"));
        let sty =
            StyFile::parse(&sty_data).unwrap_or_else(|e| panic!("{area}.sty parse: {e}"));
        let pal_data = sty.extract_palette_data();
        let renderer = std::cell::RefCell::new(
            MapRenderer::new(sty, pal_data)
                .unwrap_or_else(|e| panic!("{area} renderer: {e}")),
        );
        assert!(
            !renderer.borrow().tiles.is_empty(),
            "{area}: no STY tiles parsed"
        );
        let gmp_map =
            parse_gmp(&gmp_data).unwrap_or_else(|e| panic!("{area}.gmp parse: {e}"));
        assert!(
            gmp_map.columns.iter().any(|c| c.is_some()),
            "{area}: no map columns"
        );

        let scr_data = std::fs::read(format!("GTA2/data/{area}.scr"))
            .unwrap_or_else(|e| panic!("{area}.scr: {e}"));
        let lighting = parse_scr_lighting(&scr_data)
            .unwrap_or_else(|| panic!("{area}.scr: no SET_AMBIENT"));
        renderer.borrow_mut().set_lighting(
            &gmp_map.lights,
            lighting.ambient,
            lighting.shading_level,
            true,
        );

        egui::__run_test_ui(|ui| {
            let _screen = ui.available_rect_before_wrap();
            renderer.borrow_mut().render(ui, &gmp_map);
        });
    }
}
