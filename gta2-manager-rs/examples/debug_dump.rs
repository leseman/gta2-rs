//! Debug dumper: writes tile atlases and an offline top-down map render as BMP.
//!
//! Usage: cargo run --release --example debug_dump -- <what>
//!   tiles   -> /tmp/tiles_0_64.bmp, /tmp/tiles_800_864.bmp
//!   map     -> /tmp/map_full.bmp (256x256 cells, 8px each)
//!   zoom    -> /tmp/map_zoom.bmp (cells 0..48 x 0..36, 32px each)

use gta2_manager_rs::map::{face_tile, parse_gmp};
use gta2_manager_rs::sty::{PaletteData, StyFile, StyTile};

const ROOT: &str = "/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/GTA2";

fn write_bmp(path: &str, w: usize, h: usize, rgb: &[u8]) {
    // 24-bit BMP, rows bottom-up, BGR, padded to 4 bytes.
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
        for _ in 0..pad {
            out.push(0);
        }
    }
    std::fs::write(path, out).unwrap();
}

fn load() -> (Vec<StyTile>, gta2_manager_rs::map::GmpMap) {
    let sty_data = std::fs::read(format!("{ROOT}/data/wil.sty")).unwrap();
    let gmp_data = std::fs::read(format!("{ROOT}/data/wil.gmp")).unwrap();
    let sty = StyFile::parse(&sty_data).unwrap();
    let pal: Option<PaletteData> = sty.extract_palette_data();
    let tiles = sty.parse_tiles(&pal).unwrap();
    let map = parse_gmp(&gmp_data).unwrap();
    (tiles, map)
}

/// Blit one 64x64 RGBA tile scaled by `scale` onto an RGB canvas at (dx,dy).
fn blit_tile(canvas: &mut [u8], cw: usize, ch: usize, tile: &StyTile, dx: usize, dy: usize, scale: usize) {
    let tw = tile.width as usize;
    let th = tile.height as usize;
    for y in 0..th {
        for x in 0..tw {
            let si = (y * tw + x) * 4;
            let a = tile.pixels[si + 3];
            // Composite over a mid-grey checker so transparency is visible.
            let bg = if ((x / 8) + (y / 8)) % 2 == 0 { 40 } else { 64 };
            let r = if a == 0 { bg } else { tile.pixels[si] };
            let g = if a == 0 { bg } else { tile.pixels[si + 1] };
            let b = if a == 0 { bg } else { tile.pixels[si + 2] };
            for sy in 0..scale {
                let py = dy + y * scale + sy;
                if py >= ch { continue; }
                for sx in 0..scale {
                    let px = dx + x * scale + sx;
                    if px >= cw { continue; }
                    let di = (py * cw + px) * 3;
                    canvas[di] = r;
                    canvas[di + 1] = g;
                    canvas[di + 2] = b;
                }
            }
        }
    }
}

fn dump_atlas(tiles: &[StyTile], start: usize, count: usize, cols: usize, scale: usize, path: &str) {
    let cell = 64 * scale;
    let rows = (count + cols - 1) / cols;
    let cw = cols * cell;
    let ch = rows * cell;
    let mut canvas = vec![0u8; cw * ch * 3];
    for n in 0..count {
        let idx = start + n;
        if idx >= tiles.len() { break; }
        let dx = (n % cols) * cell;
        let dy = (n / cols) * cell;
        blit_tile(&mut canvas, cw, ch, &tiles[idx], dx, dy, scale);
    }
    write_bmp(path, cw, ch, &canvas);
    println!("wrote {path} ({cw}x{ch}) tiles {start}..{}", start + count);
}

fn render_map(tiles: &[StyTile], map: &gta2_manager_rs::map::GmpMap, x0: i32, y0: i32, w: i32, h: i32, ts: usize, path: &str) {
    let cw = w as usize * ts;
    let ch = h as usize * ts;
    let mut canvas = vec![0u8; cw * ch * 3];
    // Background: black (like unloaded air).
    let mut drawn = 0usize;
    let mut flat = 0usize;
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            if !(0..256).contains(&x) || !(0..256).contains(&y) { continue; }
            let col = match &map.columns[(y * 256 + x) as usize] {
                Some(c) => c,
                None => continue,
            };
            // Visible lid = topmost non-empty lid in the stack.
            let mut lid_tile = 0u16;
            for &bid in col.block_ids.iter().rev() {
                if bid as usize >= map.blocks.len() { continue; }
                let t = face_tile(map.blocks[bid as usize].lid);
                if t > 0 { lid_tile = t; break; }
            }
            if lid_tile == 0 || lid_tile as usize >= tiles.len() { continue; }
            drawn += 1;
            let tile = &tiles[lid_tile as usize];
            let ax = (x - x0) as usize * ts;
            let ay = (y - y0) as usize * ts;
            // tile is 64x64; scale to ts
            for py in 0..ts {
                for px in 0..ts {
                    let sx = px * 64 / ts;
                    let sy = py * 64 / ts;
                    let si = (sy * 64 + sx) * 4;
                    let di = ((ay + py) * cw + ax + px) * 3;
                    if tile.pixels[si + 3] == 0 {
                        flat += 1;
                        continue;
                    }
                    canvas[di] = tile.pixels[si];
                    canvas[di + 1] = tile.pixels[si + 1];
                    canvas[di + 2] = tile.pixels[si + 2];
                }
            }
        }
    }
    write_bmp(path, cw, ch, &canvas);
    println!("wrote {path} ({cw}x{ch}) cells drawn={drawn} transp_px={flat}");
}


/// Oblique top-down render: ground stays flat, each block level above the
/// street is extruded upward, exposing real side textures.
fn render_map_3d(
    tiles: &[StyTile],
    map: &gta2_manager_rs::map::GmpMap,
    x0: i32, y0: i32, w: i32, h: i32,
    ts: usize, zh: usize, path: &str,
) {
    let cw = w as usize * ts;
    let ch = h as usize * ts;
    let mut canvas = vec![0u8; cw * ch * 3];
    // Base level of the flat ground plane (lowest block of each column).
    // Subtract its projection so ground sits at its natural cell position.
    let ground_shift = 0i64;

    // z-major painter's algorithm
    for za in 0..10usize {
        // lids first
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if !(0..256).contains(&x) || !(0..256).contains(&y) { continue; }
                let col = match &map.columns[(y * 256 + x) as usize] { Some(c) => c, None => continue };
                let o = col.offset as usize;
                if za < o || za - o >= col.block_ids.len() { continue; }
                let bid = col.block_ids[za - o] as usize;
                if bid == 0 || bid >= map.blocks.len() { continue; }
                let lid = face_tile(map.blocks[bid].lid) as usize;
                if lid == 0 || lid >= tiles.len() { continue; }
                let tile = &tiles[lid];
                let ax = (x - x0) as i64 * ts as i64;
                // project: screen_y = y*S - (za+1)*zh + ground_shift
                let ay = (y - y0) as i64 * ts as i64 - (za as i64 - 1) * zh as i64 + ground_shift;
                for py in 0..ts as i64 {
                    let sy = py * 64 / ts as i64;
                    for px in 0..ts as i64 {
                        let sx = px * 64 / ts as i64;
                        let si = ((sy * 64 + sx) * 4) as usize;
                        if tile.pixels[si + 3] == 0 { continue; }
                        let dx = ax + px; let dy = ay + py;
                        if dx < 0 || dy < 0 || dx >= cw as i64 || dy >= ch as i64 { continue; }
                        let di = (dy as usize * cw + dx as usize) * 3;
                        canvas[di] = tile.pixels[si];
                        canvas[di + 1] = tile.pixels[si + 1];
                        canvas[di + 2] = tile.pixels[si + 2];
                    }
                }
            }
        }
        // then south walls of this level
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if !(0..256).contains(&x) || !(0..256).contains(&y) { continue; }
                let col = match &map.columns[(y * 256 + x) as usize] { Some(c) => c, None => continue };
                let o = col.offset as usize;
                if za < o || za - o >= col.block_ids.len() { continue; }
                let bid = col.block_ids[za - o] as usize;
                if bid == 0 || bid >= map.blocks.len() { continue; }
                if za <= 1 { continue; } // street level: no visible side faces
                // neighbour to the south at same absolute z
                let south_open = {
                    let ny = y + 1;
                    if ny >= 256 { false } else {
                        match &map.columns[(ny * 256 + x) as usize] {
                            Some(nc) => {
                                let nz = za as i64 - nc.offset as i64;
                                nz < 0 || nz >= nc.block_ids.len() as i64 || nc.block_ids[nz as usize] == 0
                            }
                            None => true,
                        }
                    }
                };
                if !south_open { continue; }
                let tid = face_tile(map.blocks[bid].bottom) as usize;
                if tid == 0 || tid >= tiles.len() { continue; }
                let tile = &tiles[tid];
                let ax = (x - x0) as i64 * ts as i64;
                let ay = (y - y0) as i64 * ts as i64 + ts as i64 - (za as i64 - 1) * zh as i64 + ground_shift;
                for py in 0..zh as i64 {
                    let sy = py * 64 / zh as i64;
                    for px in 0..ts as i64 {
                        let sx = px * 64 / ts as i64;
                        let si = ((sy * 64 + sx) * 4) as usize;
                        if tile.pixels[si + 3] == 0 { continue; }
                        let dx = ax + px; let dy = ay + py;
                        if dx < 0 || dy < 0 || dx >= cw as i64 || dy >= ch as i64 { continue; }
                        let di = (dy as usize * cw + dx as usize) * 3;
                        canvas[di] = tile.pixels[si];
                        canvas[di + 1] = tile.pixels[si + 1];
                        canvas[di + 2] = tile.pixels[si + 2];
                    }
                }
            }
        }
    }
    write_bmp(path, cw, ch, &canvas);
    println!("wrote {path} ({cw}x{ch}) 3d zh={zh}");
}

fn main() {
    let what = std::env::args().nth(1).unwrap_or_else(|| "tiles".to_string());
    let (tiles, map) = load();
    match what.as_str() {
        "tiles" => {
            dump_atlas(&tiles, 0, 64, 8, 2, "/tmp/tiles_0_64.bmp");
            dump_atlas(&tiles, 800, 64, 8, 2, "/tmp/tiles_800_864.bmp");
            dump_atlas(&tiles, 192, 96, 8, 2, "/tmp/tiles_192_288.bmp");
            dump_atlas(&tiles, 544, 64, 8, 2, "/tmp/tiles_544_608.bmp");
        }
        "map" => render_map(&tiles, &map, 0, 0, 256, 256, 8, "/tmp/map_full.bmp"),
        "zoom" => render_map(&tiles, &map, 0, 0, 48, 36, 32, "/tmp/map_zoom.bmp"),
        "area3d" => {
            let a: Vec<i32> = std::env::args().skip(2).take(4).map(|v| v.parse().unwrap()).collect();
            let zh: usize = std::env::args().nth(6).map(|v| v.parse().unwrap()).unwrap_or(8);
            render_map_3d(&tiles, &map, a[0], a[1], a[2], a[3], 28, zh, "/tmp/map_3d.bmp");
        }
        "area" => {
            let a: Vec<i32> = std::env::args().skip(2).map(|v| v.parse().unwrap()).collect();
            render_map(&tiles, &map, a[0], a[1], a[2], a[3], a[4] as usize, "/tmp/map_area.bmp");
        }
        other => println!("unknown: {other}"),
    }
}
