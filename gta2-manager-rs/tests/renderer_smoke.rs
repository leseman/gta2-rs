//! Headless smoke test for the map renderer.
//! Confirms render() runs against real wil.sty/wil.gmp without panicking
//! and that STY tiles / GMP columns load correctly. A regression guard for
//! the map rendering path.

use gta2_manager_rs::map::parse_gmp;
use gta2_manager_rs::renderer::MapRenderer;
use gta2_manager_rs::sty::StyFile;

#[test]
fn render_headless_smoke() {
    let sty_data = std::fs::read("GTA2/data/wil.sty").expect("wil.sty");
    let gmp_data = std::fs::read("GTA2/data/wil.gmp").expect("wil.gmp");
    let sty = StyFile::parse(&sty_data).expect("sty parse");
    let pal_data = sty.extract_palette_data();
    let renderer =
        std::cell::RefCell::new(MapRenderer::new(sty, pal_data).expect("renderer new"));
    assert!(renderer.borrow().tiles.len() > 0, "no STY tiles parsed");
    let gmp_map = parse_gmp(&gmp_data).expect("gmp parse");
    assert!(gmp_map.columns.iter().any(|c| c.is_some()), "no map columns");

    egui::__run_test_ui(|ui| {
        let _screen = ui.available_rect_before_wrap();
        renderer.borrow_mut().render(ui, &gmp_map);
    });
}
