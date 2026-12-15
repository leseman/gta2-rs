//! Dump the objects of a style file: the map object types (`OBJI`), the
//! code objects and the pictures of the skid marks.
//!
//!     cargo run --example obj_dump -- /Users/jimleseman/Documents/GTA2/data/wil.sty
//!
//! The tool is for the reverse engineering: it shows which pictures of the
//! style file belong to which object, so the code objects of the engine
//! (`ObjectDefinitions`, reG2 `Source/ObjectDefinitions.cpp:119`) can be
//! checked against the pictures of the shipped files.

use gta2_rs::sty::{SpritePalette, StyFile};

fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "GTA2/data/wil.sty".to_string());
    let data = std::fs::read(&path).expect("the style file");
    let sty = StyFile::parse(&data).expect("the style file parses");
    for entry in sty.map_object_info() {
        println!(
            "model {:3} sprites {:2} first sprite {:?}",
            entry.object_type,
            entry.sprites,
            sty.map_object_sprite(entry.object_type)
        );
    }
    println!("---- code objects ----");
    for template in gta2_rs::objects::CODE_OBJECT_TEMPLATES {
        println!(
            "model {:3} sprites {:2} behaviour {}",
            template.model, template.sprites, template.behavior
        );
    }
    println!("---- the skid marks ----");
    let pal = sty.extract_palette_data();
    let bases = sty.sprite_graphic_bases().expect("SPRB");
    for model in [
        116u16, 117, 118, 119, 120, 121, 124, 125, 126, 144, 145, 146, 147, 249, 250, 253,
    ] {
        let Some(definition) = gta2_rs::objects::code_object(model) else {
            println!("model {model:3} is not a code object");
            continue;
        };
        let base = bases[2] as usize + definition.base_sprite as usize;
        let frames: Vec<String> = (0..definition.num_sprites as usize)
            .map(|frame| {
                let index = base + frame;
                match sty.parse_sprite(&pal, index, SpritePalette::Own) {
                    Some(sprite) => format!("{}x{}", sprite.width, sprite.height),
                    None => "none".to_string(),
                }
            })
            .collect();
        println!("model {model:3} base {base:5} frames {frames:?}");
    }
}
