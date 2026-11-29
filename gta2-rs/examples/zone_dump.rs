//! Prints the zones of a GMP map.
//!
//! The zones are the rectangles of the `ZONE` chunk: the navigation zones
//! of the spawner, the tram stops, the gang areas, the hospitals (the
//! `restart` zones) and the police stations (the `arrest` zones).
//!
//! ```sh
//! cargo run --release --example zone_dump -- data/wil.gmp data/ste.gmp
//! ```

use gta2_rs::map::parse_gmp;

fn main() {
    let mut args = std::env::args().skip(1);
    while let Some(path) = args.next() {
        let data = std::fs::read(&path).expect("the map");
        let map = parse_gmp(&data).expect("the map parses");
        println!("== {path}: {} zones", map.zones.len());
        let mut types = std::collections::BTreeMap::new();
        for zone in &map.zones {
            *types.entry(zone.zone_type).or_insert(0usize) += 1;
        }
        println!("   zone types: {types:?}");
        for zone in &map.zones {
            println!(
                "   type {:2} rect ({},{}) {}x{} name {:?}",
                zone.zone_type, zone.x, zone.y, zone.w, zone.h, zone.name
            );
        }
    }
}
