//! Prints the road arrows of a GMP map.
//!
//! The traffic spawner and the driving AI read the arrows of the road
//! blocks (`gmp_block_info::field_A_arrows`): the low nibble is green
//! (the way a car may drive) and the high nibble is red (the way it must
//! not).  This tool prints the arrows of every road block of a map, so
//! the layout of the roads can be checked against the engine's
//! `EveryTileMatchesArrowType_59DFB0` and `GetArrowDirectionFromBlock_4E5FC0`.
//!
//! ```sh
//! cargo run --release --example arrow_dump -- data/wil.gmp data/ste.gmp
//! ```

use gta2_rs::map::{parse_gmp, BlockType};

fn main() {
    let mut args = std::env::args().skip(1);
    while let Some(path) = args.next() {
        let data = std::fs::read(&path).expect("the map");
        let map = parse_gmp(&data).expect("the map parses");
        println!("== {path}");
        for y in 0..256i32 {
            for x in 0..256i32 {
                for z in 0..8i32 {
                    let Some(block) = map.block_at(x, y, z) else {
                        continue;
                    };
                    if block.block_type() != BlockType::Road || block.arrows == 0 {
                        continue;
                    }
                    let green = block.arrows & 0x0f;
                    let red = (block.arrows >> 4) & 0x0f;
                    println!(
                        "({x:3},{y:3}) z={z} arrows=0x{:02x} green=0x{green:x} red=0x{red:x}",
                        block.arrows
                    );
                }
            }
        }
    }
}
