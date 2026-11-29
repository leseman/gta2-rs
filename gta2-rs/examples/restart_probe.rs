//! Prints the ground inside the restart zones (the hospitals) of a GMP map.
//!
//! The restart zones are the places where the player comes back to life
//! after a fatal accident, so their ground has to be walkable.
//!
//! ```sh
//! cargo run --release --example restart_probe -- data/wil.gmp data/ste.gmp
//! ```

use gta2_rs::map::{parse_gmp, RESTART_ZONE_TYPE};

fn main() {
    let mut args = std::env::args().skip(1);
    while let Some(path) = args.next() {
        let data = std::fs::read(&path).expect("the map");
        let map = parse_gmp(&data).expect("the map parses");
        println!("== {path}");
        for zone in map
            .zones
            .iter()
            .filter(|zone| zone.zone_type == RESTART_ZONE_TYPE)
        {
            println!(
                "   zone {:?} rect ({},{}) {}x{}",
                zone.name, zone.x, zone.y, zone.w, zone.h
            );
            for y in zone.y..zone.y + zone.h {
                let mut row = String::new();
                for x in zone.x..zone.x + zone.w {
                    let ground = map.ground_z(x as f32 + 0.5, y as f32 + 0.5);
                    let pavement = map.find_pavement_z(x as i32, y as i32);
                    let cell = match (ground, pavement) {
                        (None, _) => " none ".to_string(),
                        (Some(g), None) => format!(" g{g:4.2}"),
                        (Some(g), Some(p)) => format!(" g{g:4.2}p{p:2}"),
                    };
                    row.push_str(&cell);
                }
                println!("      y={y:3} [{row}]");
            }
        }
    }
}
