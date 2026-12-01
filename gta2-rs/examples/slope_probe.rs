//! Prints the blocks around a point of a GMP map: every level, the slope
//! byte, the lid tile and the four side faces with their wall bits.
//!
//! ```sh
//! cargo run --release --example slope_probe -- data/lorne2h.gmp 118 125 3
//! ```

use gta2_rs::map::{face_tile, face_wall, parse_gmp, slope_gradient};

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().expect("the map");
    let cx: i32 = args.next().expect("x").parse().unwrap();
    let cy: i32 = args.next().expect("y").parse().unwrap();
    let radius: i32 = args.next().unwrap_or_else(|| "2".into()).parse().unwrap();
    let data = std::fs::read(&path).expect("the map");
    let map = parse_gmp(&data).expect("the map parses");
    for y in cy - radius..=cy + radius {
        for x in cx - radius..=cx + radius {
            let Some(col) = map.columns[(y * 256 + x) as usize].as_ref() else {
                continue;
            };
            println!("cell ({x},{y}) offset={} height={}", col.offset, col.height);
            for (index, &block_id) in col.block_ids.iter().enumerate() {
                let level = col.offset as i32 + index as i32;
                let Some(block) = map.blocks.get(block_id as usize) else {
                    println!("  L{level}: air");
                    continue;
                };
                if block_id == 0 {
                    println!("  L{level}: air");
                    continue;
                }
                let slope = slope_gradient(block.slope_type)
                    .map(|s| format!("{:?} lower={} higher={}", s.direction, s.lower, s.higher))
                    .unwrap_or_else(|| "-".into());
                println!(
                    "  L{level}: id={block_id} slope=0x{:02X} (idx {}) lid={} left={}(wall={}) right={}(wall={}) top={}(wall={}) bottom={}(wall={}) {}",
                    block.slope_type,
                    block.slope_type >> 2,
                    face_tile(block.lid),
                    face_tile(block.left),
                    face_wall(block.left),
                    face_tile(block.right),
                    face_wall(block.right),
                    face_tile(block.top),
                    face_wall(block.top),
                    face_tile(block.bottom),
                    face_wall(block.bottom),
                    slope,
                );
            }
            println!(
                "  ground_z={:?} ground_z_near(3.9)={:?} ground_z_near(3.5)={:?}",
                map.ground_z(x as f32 + 0.5, y as f32 + 0.5),
                map.ground_z_near(x as f32 + 0.5, y as f32 + 0.5, 3.9),
                map.ground_z_near(x as f32 + 0.5, y as f32 + 0.5, 3.5),
            );
        }
    }
}
