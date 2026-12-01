//! Temporary: dump the menu fonts of `fstyle.sty` to a BMP for inspection.

use gta2_rs::sty::{PaletteData, StyFile};

const OUT: &str = "/private/var/folders/df/tdjz_h7n009fx6_92j5hb8mm0000gp/T/opencode/menu_fonts.bmp";
const SCALE: usize = 2;

fn write_bmp(path: &str, w: usize, h: usize, rgb: &[u8]) {
    let row_bytes = w * 3;
    let pad = (4 - (row_bytes % 4)) % 4;
    let stride = row_bytes + pad;
    let data_size = stride * h;
    let file_size = 54 + data_size;
    let mut out = Vec::with_capacity(file_size);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&(file_size as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&24u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(data_size as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    for y in (0..h).rev() {
        for x in 0..w {
            let i = (y * w + x) * 3;
            out.push(rgb[i + 2]);
            out.push(rgb[i + 1]);
            out.push(rgb[i]);
        }
        out.extend(std::iter::repeat_n(0u8, pad));
    }
    std::fs::write(path, out).unwrap();
}

fn main() {
    let data = std::fs::read("data/fstyle.sty").unwrap();
    let sty = StyFile::parse(&data).unwrap();
    let pal: Option<PaletteData> = sty.extract_palette_data();

    let fonts = [4usize, 6, 11, 13];
    let text = "PLAY OPTIONS QUIT";
    let cell_w = 40 * SCALE;
    let cell_h = 34 * SCALE;
    let rows = fonts.len();
    let cols = text.chars().count();
    let cw = cols * cell_w;
    let ch = rows * cell_h;
    let mut canvas = vec![0u8; cw * ch * 3];

    for (row, &font) in fonts.iter().enumerate() {
        for (col, chx) in text.chars().enumerate() {
            let glyph = gta2_rs::sty::font_charset_glyph(chx)
                .unwrap_or((chx as u32).saturating_sub(33) as usize);
            let Some(sprite) = sty.parse_font_glyph(&pal, font, glyph) else {
                continue;
            };
            let w = sprite.width as usize;
            let h = sprite.height as usize;
            let ox = col * cell_w;
            let oy = row * cell_h;
            for y in 0..h * SCALE {
                for x in 0..w * SCALE {
                    let si = ((y / SCALE) * w + x / SCALE) * 4;
                    let a = sprite.pixels[si + 3];
                    let dst = ((oy + y) * cw + ox + x) * 3;
                    if a == 0 {
                        canvas[dst] = 30;
                        canvas[dst + 1] = 30;
                        canvas[dst + 2] = 30;
                    } else {
                        canvas[dst] = sprite.pixels[si];
                        canvas[dst + 1] = sprite.pixels[si + 1];
                        canvas[dst + 2] = sprite.pixels[si + 2];
                    }
                }
            }
        }
        println!("row {row}: font {font}");
    }
    write_bmp(OUT, cw, ch, &canvas);
    println!("{OUT}");
}
