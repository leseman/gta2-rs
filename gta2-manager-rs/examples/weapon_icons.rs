//! Prints the HUD icons of the weapons as ASCII art.
//!
//! The engine draws the icon of the weapon in the hands with the user
//! sprite `weapon + 85` (`DrawAmmo_5D6060`) - this shows what every weapon
//! looks like in the HUD.
//!
//! Run with: `cargo run --release --example weapon_icons`

use gta2_manager_rs::sty::{SpritePalette, StyFile};
use gta2_manager_rs::weapons::WeaponType;

fn main() {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| "GTA2/data/wil.sty".to_string());
    let sty_data = std::fs::read(&path).expect("the style file");
    let sty = StyFile::parse(&sty_data).expect("the style file parses");
    let pal_data = sty.extract_palette_data();
    let bases = sty.sprite_graphic_bases().expect("SPRB");
    let user_base = bases[4] as usize;
    println!("{path}: user base {user_base}");

    for index in 0..16u8 {
        let Some(kind) = WeaponType::from_index(index) else {
            continue;
        };
        let sprite_index = user_base + kind.hud_sprite();
        let Some(sprite) = sty.parse_sprite(&pal_data, sprite_index, SpritePalette::Own) else {
            println!("\n== {index} {:?} sprite {sprite_index}: NO SPRITE", kind);
            continue;
        };
        let opaque = sprite
            .pixels
            .chunks(4)
            .filter(|p| p[3] != 0)
            .count();
        println!(
            "\n== {index} {:?} sprite {sprite_index}: {}x{} ({} opaque pixels)",
            kind, sprite.width, sprite.height, opaque
        );
        if sprite.width == 0 || sprite.height == 0 || opaque == 0 {
            println!("   (empty)");
            continue;
        }
        // The bounding box of the opaque pixels.
        let mut min_x = sprite.width as usize;
        let mut max_x = 0usize;
        let mut min_y = sprite.height as usize;
        let mut max_y = 0usize;
        for y in 0..sprite.height as usize {
            for x in 0..sprite.width as usize {
                if sprite.pixels[(y * sprite.width as usize + x) * 4 + 3] != 0 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        println!("   bounding box: x {min_x}..{max_x}, y {min_y}..{max_y}");
        // The ASCII art: the darker the pixel, the darker the character.
        let rows = (sprite.height as usize).min(40);
        let cols = (sprite.width as usize).min(60);
        for y in 0..rows {
            let mut line = String::new();
            for x in 0..cols {
                let px = sprite.pixels[(y * sprite.width as usize + x) * 4];
                let alpha = sprite.pixels[(y * sprite.width as usize + x) * 4 + 3];
                line.push(if alpha == 0 {
                    ' '
                } else if px < 64 {
                    '#'
                } else if px < 128 {
                    '+'
                } else if px < 192 {
                    ':'
                } else {
                    '.'
                });
            }
            println!("   |{line}|");
        }
    }
}
