//! Debug dumper: writes tile atlases and an offline top-down map render as BMP.
//!
//! Usage: cargo run --release --example debug_dump -- <what>
//!   tiles   -> /tmp/tiles_0_64.bmp, /tmp/tiles_800_864.bmp
//!   map     -> /tmp/map_full.bmp (256x256 cells, 8px each)
//!   zoom    -> /tmp/map_zoom.bmp (cells 0..48 x 0..36, 32px each)

use gta2_rs::map::{face_lighting, face_tile, parse_gmp, BlockInfo, GmpMap};
use gta2_rs::sty::{PaletteData, StyFile, StyTile};

const ROOT: &str = "/Users/leseman/Documents/GTA2-RE/GTA2";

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

fn load() -> (Vec<StyTile>, gta2_rs::map::GmpMap) {
    let sty_data = std::fs::read(format!("{ROOT}/data/wil.sty")).unwrap();
    let gmp_data = std::fs::read(format!("{ROOT}/data/wil.gmp")).unwrap();
    let sty = StyFile::parse(&sty_data).unwrap();
    let pal: Option<PaletteData> = sty.extract_palette_data();
    let tiles = sty.parse_tiles(&pal).unwrap();
    let map = parse_gmp(&gmp_data).unwrap();
    (tiles, map)
}

/// Blit one 64x64 RGBA tile scaled by `scale` onto an RGB canvas at (dx,dy).
fn blit_tile(
    canvas: &mut [u8],
    cw: usize,
    ch: usize,
    tile: &StyTile,
    dx: usize,
    dy: usize,
    scale: usize,
) {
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
                if py >= ch {
                    continue;
                }
                for sx in 0..scale {
                    let px = dx + x * scale + sx;
                    if px >= cw {
                        continue;
                    }
                    let di = (py * cw + px) * 3;
                    canvas[di] = r;
                    canvas[di + 1] = g;
                    canvas[di + 2] = b;
                }
            }
        }
    }
}

fn dump_atlas(
    tiles: &[StyTile],
    start: usize,
    count: usize,
    cols: usize,
    scale: usize,
    path: &str,
) {
    let cell = 64 * scale;
    let rows = (count + cols - 1) / cols;
    let cw = cols * cell;
    let ch = rows * cell;
    let mut canvas = vec![0u8; cw * ch * 3];
    for n in 0..count {
        let idx = start + n;
        if idx >= tiles.len() {
            break;
        }
        let dx = (n % cols) * cell;
        let dy = (n / cols) * cell;
        blit_tile(&mut canvas, cw, ch, &tiles[idx], dx, dy, scale);
    }
    write_bmp(path, cw, ch, &canvas);
    println!("wrote {path} ({cw}x{ch}) tiles {start}..{}", start + count);
}

fn render_map(
    tiles: &[StyTile],
    map: &gta2_rs::map::GmpMap,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    ts: usize,
    path: &str,
) {
    let cw = w as usize * ts;
    let ch = h as usize * ts;
    let mut canvas = vec![0u8; cw * ch * 3];
    // Background: black (like unloaded air).
    let mut drawn = 0usize;
    let mut flat = 0usize;
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            if !(0..256).contains(&x) || !(0..256).contains(&y) {
                continue;
            }
            let col = match &map.columns[(y * 256 + x) as usize] {
                Some(c) => c,
                None => continue,
            };
            // Visible lid = topmost non-empty lid in the stack.
            let mut lid_tile = 0u16;
            for &bid in col.block_ids.iter().rev() {
                if bid as usize >= map.blocks.len() {
                    continue;
                }
                let t = face_tile(map.blocks[bid as usize].lid);
                if t > 0 {
                    lid_tile = t;
                    break;
                }
            }
            if lid_tile == 0 || lid_tile as usize >= tiles.len() {
                continue;
            }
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
    map: &gta2_rs::map::GmpMap,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    ts: usize,
    zh: usize,
    path: &str,
) {
    let cw = w as usize * ts;
    let ch = h as usize * ts;
    let mut canvas = vec![0u8; cw * ch * 3];
    // Base level of the flat ground plane (lowest block of each column).
    // Subtract its projection so ground sits at its natural cell position.
    let ground_shift = 0i64;

    // z-major painter's algorithm
    for za in 0..8usize {
        // lids first
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if !(0..256).contains(&x) || !(0..256).contains(&y) {
                    continue;
                }
                let col = match &map.columns[(y * 256 + x) as usize] {
                    Some(c) => c,
                    None => continue,
                };
                let o = col.offset as usize;
                if za < o || za - o >= col.block_ids.len() {
                    continue;
                }
                let bid = col.block_ids[za - o] as usize;
                if bid == 0 || bid >= map.blocks.len() {
                    continue;
                }
                let lid = face_tile(map.blocks[bid].lid) as usize;
                if lid == 0 || lid >= tiles.len() {
                    continue;
                }
                let tile = &tiles[lid];
                let ax = (x - x0) as i64 * ts as i64;
                // project: screen_y = y*S - (za+1)*zh + ground_shift
                let ay = (y - y0) as i64 * ts as i64 - (za as i64 - 1) * zh as i64 + ground_shift;
                for py in 0..ts as i64 {
                    let sy = py * 64 / ts as i64;
                    for px in 0..ts as i64 {
                        let sx = px * 64 / ts as i64;
                        let si = ((sy * 64 + sx) * 4) as usize;
                        if tile.pixels[si + 3] == 0 {
                            continue;
                        }
                        let dx = ax + px;
                        let dy = ay + py;
                        if dx < 0 || dy < 0 || dx >= cw as i64 || dy >= ch as i64 {
                            continue;
                        }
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
                if !(0..256).contains(&x) || !(0..256).contains(&y) {
                    continue;
                }
                let col = match &map.columns[(y * 256 + x) as usize] {
                    Some(c) => c,
                    None => continue,
                };
                let o = col.offset as usize;
                if za < o || za - o >= col.block_ids.len() {
                    continue;
                }
                let bid = col.block_ids[za - o] as usize;
                if bid == 0 || bid >= map.blocks.len() {
                    continue;
                }
                if za <= 1 {
                    continue;
                } // street level: no visible side faces
                  // neighbour to the south at same absolute z
                let south_open = {
                    let ny = y + 1;
                    if ny >= 256 {
                        false
                    } else {
                        match &map.columns[(ny * 256 + x) as usize] {
                            Some(nc) => {
                                let nz = za as i64 - nc.offset as i64;
                                nz < 0
                                    || nz >= nc.block_ids.len() as i64
                                    || nc.block_ids[nz as usize] == 0
                            }
                            None => true,
                        }
                    }
                };
                if !south_open {
                    continue;
                }
                let tid = face_tile(map.blocks[bid].bottom) as usize;
                if tid == 0 || tid >= tiles.len() {
                    continue;
                }
                let tile = &tiles[tid];
                let ax = (x - x0) as i64 * ts as i64;
                let ay = (y - y0) as i64 * ts as i64 + ts as i64 - (za as i64 - 1) * zh as i64
                    + ground_shift;
                for py in 0..zh as i64 {
                    let sy = py * 64 / zh as i64;
                    for px in 0..ts as i64 {
                        let sx = px * 64 / ts as i64;
                        let si = ((sy * 64 + sx) * 4) as usize;
                        if tile.pixels[si + 3] == 0 {
                            continue;
                        }
                        let dx = ax + px;
                        let dy = ay + py;
                        if dx < 0 || dy < 0 || dx >= cw as i64 || dy >= ch as i64 {
                            continue;
                        }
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

// ---------------------------------------------------------------------------
// Authentic GTA2 projection prototype.
//
// MapRenderer::ProjectVert_46BC70 (decompiled):
//     inv_depth = 1 / (cam_z + 8 - z)
//     sx = (x - cam_x) * screen_scale * inv_depth + center_x
//     sy = (y - cam_y) * screen_scale * inv_depth + center_y
//
// The result is a radial perspective about the camera centre: a block at
// screen distance d from the centre is displaced outward by d * (scale_top -
// scale_bottom).  Each stored block occupies one world level [z, z+1]; sides
// connect the bottom (z) projection to the top (z+1) projection and the lid is
// drawn on top.  All four sides are drawn in the original's order
// (left, right, top, bottom, lid); map data leaves the faces that are not
// meant to be seen as zero.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct ScreenPt {
    x: f32,
    y: f32,
}

fn project_pt(
    wx: f32,
    wy: f32,
    cam_x: f32,
    cam_y: f32,
    scale: f32,
    cw: usize,
    ch: usize,
) -> ScreenPt {
    ScreenPt {
        x: (wx - cam_x) * scale + cw as f32 * 0.5,
        y: (wy - cam_y) * scale + ch as f32 * 0.5,
    }
}

fn draw_tri(
    canvas: &mut [u8],
    cw: usize,
    ch: usize,
    p: [ScreenPt; 3],
    uv: [(f32, f32); 3],
    tile: &StyTile,
    tint: [f32; 3],
) {
    let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
    if area.abs() < 1.0e-4 {
        return;
    }
    let inv_area = 1.0 / area;
    let min_x = p
        .iter()
        .map(|v| v.x)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as usize;
    let max_x = (p
        .iter()
        .map(|v| v.x)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i64)
        .clamp(0, cw as i64) as usize;
    let min_y = p
        .iter()
        .map(|v| v.y)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as usize;
    let max_y = (p
        .iter()
        .map(|v| v.y)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil() as i64)
        .clamp(0, ch as i64) as usize;
    if min_x >= max_x || min_y >= max_y {
        return;
    }
    let eps = -0.0001f32;
    for py in min_y..max_y {
        let fy = py as f32 + 0.5;
        for px in min_x..max_x {
            let fx = px as f32 + 0.5;
            let w0 = ((p[1].x - fx) * (p[2].y - fy) - (p[2].x - fx) * (p[1].y - fy)) * inv_area;
            let w1 = ((p[2].x - fx) * (p[0].y - fy) - (p[0].x - fx) * (p[2].y - fy)) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 < eps || w1 < eps || w2 < eps {
                continue;
            }
            let u = w0 * uv[0].0 + w1 * uv[1].0 + w2 * uv[2].0;
            let v = w0 * uv[0].1 + w1 * uv[1].1 + w2 * uv[2].1;
            let sx = ((u.clamp(0.0, 0.999) * 64.0) as usize).min(63);
            let sy = ((v.clamp(0.0, 0.999) * 64.0) as usize).min(63);
            let si = (sy * 64 + sx) * 4;
            if tile.pixels[si + 3] == 0 {
                continue;
            }
            let di = (py * cw + px) * 3;
            canvas[di] = (tile.pixels[si] as f32 * tint[0]) as u8;
            canvas[di + 1] = (tile.pixels[si + 1] as f32 * tint[1]) as u8;
            canvas[di + 2] = (tile.pixels[si + 2] as f32 * tint[2]) as u8;
        }
    }
}

fn draw_quad(
    canvas: &mut [u8],
    cw: usize,
    ch: usize,
    p: [ScreenPt; 4],
    uv: [(f32, f32); 4],
    tile: &StyTile,
    tint: [f32; 3],
) {
    draw_tri(
        canvas,
        cw,
        ch,
        [p[0], p[1], p[2]],
        [uv[0], uv[1], uv[2]],
        tile,
        tint,
    );
    draw_tri(
        canvas,
        cw,
        ch,
        [p[0], p[2], p[3]],
        [uv[0], uv[2], uv[3]],
        tile,
        tint,
    );
}

fn block_at_abs<'a>(map: &'a GmpMap, x: i32, y: i32, z: i32) -> Option<&'a BlockInfo> {
    if !(0..256).contains(&x) || !(0..256).contains(&y) {
        return None;
    }
    let col = map.columns[(y * 256 + x) as usize].as_ref()?;
    let idx = z - col.offset as i32;
    if idx < 0 {
        return None;
    }
    let bid = *col.block_ids.get(idx as usize)?;
    if bid == 0 {
        return None;
    }
    map.blocks.get(bid as usize)
}

fn has_block_abs(map: &GmpMap, x: i32, y: i32, z: i32) -> bool {
    block_at_abs(map, x, y, z).is_some()
}

#[allow(clippy::too_many_arguments)]
fn render_map_proj(
    tiles: &[StyTile],
    map: &GmpMap,
    x0: i32,
    y0: i32,
    w: i32,
    h: i32,
    ts: usize,
    cam_z: f32,
    path: &str,
) {
    let cw = w as usize * ts;
    let ch = h as usize * ts;
    let mut canvas = vec![0u8; cw * ch * 3];
    if std::env::var("MAGENTA").is_ok() {
        for px in canvas.chunks_exact_mut(3) {
            px[0] = 255;
            px[2] = 255;
        }
    }
    let cam_x = x0 as f32 + w as f32 * 0.5;
    let cam_y = y0 as f32 + h as f32 * 0.5;
    let cam_height = cam_z + 8.0;
    // Pick the constant so the street surface (block index 1, lid at z=2)
    // projects at exactly `ts` pixels.
    let street_surface_z = 2.0;
    let screen_scale = ts as f32 * (cam_height - street_surface_z);
    let mut cells_drawn = 0usize;
    let mut faces_drawn = 0usize;

    for zb in 0..7i32 {
        let z_bot = zb as f32;
        let z_top = zb as f32 + 1.0;
        let depth_bot = cam_height - z_bot;
        let depth_top = cam_height - z_top;
        if depth_bot <= 0.1 || depth_top <= 0.1 {
            continue;
        }
        let scale_bot = screen_scale / depth_bot;
        let scale_top = screen_scale / depth_top;

        // Generous visible-cell bounds for this layer (higher layers project
        // outward, so they need a larger world margin).
        let ext = (cw.max(ch) as f32 * 0.5) / scale_top.max(1.0) + 2.0;
        let min_x = ((cam_x - ext).floor() as i32).max(-8);
        let max_x = ((cam_x + ext).ceil() as i32).min(263);
        let min_y = ((cam_y - ext).floor() as i32).max(-8);
        let max_y = ((cam_y + ext).ceil() as i32).min(263);

        let mut cells: Vec<(i32, i32)> = Vec::new();
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if block_at_abs(map, x, y, zb).is_some() {
                    cells.push((x, y));
                }
            }
        }
        // Far (outer) cells first, the camera-centre cells last: nearer
        // geometry paints over farther geometry.
        cells.sort_by(|&(ax, ay), &(bx, by)| {
            let da = ((ax as f32 - cam_x).abs()).max((ay as f32 - cam_y).abs());
            let db = ((bx as f32 - cam_x).abs()).max((by as f32 - cam_y).abs());
            db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
        });

        for &(x, y) in &cells {
            let block = match block_at_abs(map, x, y, zb) {
                Some(b) => b,
                None => continue,
            };
            cells_drawn += 1;
            let xf = x as f32;
            let yf = y as f32;
            let x1 = xf + 1.0;
            let y1 = yf + 1.0;

            // Face order matches RenderFlatBlock_4F66C0: left, right, top,
            // bottom, then lid.
            let wall_tint = [0.82, 0.82, 0.82];
            // A face shared with a block at the same level is interior.
            let side_visible = [true, true, true, true];
            let sides: [(u16, [ScreenPt; 4], [(f32, f32); 4]); 4] = [
                (
                    face_tile(block.left),
                    [
                        project_pt(xf, yf, cam_x, cam_y, scale_bot, cw, ch),
                        project_pt(xf, yf, cam_x, cam_y, scale_top, cw, ch),
                        project_pt(xf, y1, cam_x, cam_y, scale_top, cw, ch),
                        project_pt(xf, y1, cam_x, cam_y, scale_bot, cw, ch),
                    ],
                    [(0.0, 1.0), (0.0, 0.0), (1.0, 0.0), (1.0, 1.0)],
                ),
                (
                    face_tile(block.right),
                    [
                        project_pt(x1, yf, cam_x, cam_y, scale_bot, cw, ch),
                        project_pt(x1, yf, cam_x, cam_y, scale_top, cw, ch),
                        project_pt(x1, y1, cam_x, cam_y, scale_top, cw, ch),
                        project_pt(x1, y1, cam_x, cam_y, scale_bot, cw, ch),
                    ],
                    [(1.0, 1.0), (1.0, 0.0), (0.0, 0.0), (0.0, 1.0)],
                ),
                (
                    face_tile(block.top),
                    [
                        project_pt(xf, yf, cam_x, cam_y, scale_bot, cw, ch),
                        project_pt(x1, yf, cam_x, cam_y, scale_bot, cw, ch),
                        project_pt(x1, yf, cam_x, cam_y, scale_top, cw, ch),
                        project_pt(xf, yf, cam_x, cam_y, scale_top, cw, ch),
                    ],
                    [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
                ),
                (
                    face_tile(block.bottom),
                    [
                        project_pt(xf, y1, cam_x, cam_y, scale_bot, cw, ch),
                        project_pt(x1, y1, cam_x, cam_y, scale_bot, cw, ch),
                        project_pt(x1, y1, cam_x, cam_y, scale_top, cw, ch),
                        project_pt(xf, y1, cam_x, cam_y, scale_top, cw, ch),
                    ],
                    [(0.0, 1.0), (1.0, 1.0), (1.0, 0.0), (0.0, 0.0)],
                ),
            ];
            for (side_idx, (tile_id, pts, uv)) in sides.into_iter().enumerate() {
                if !side_visible[side_idx] {
                    continue;
                }
                if tile_id == 0 || tile_id as usize >= tiles.len() {
                    continue;
                }
                draw_quad(
                    &mut canvas,
                    cw,
                    ch,
                    pts,
                    uv,
                    &tiles[tile_id as usize],
                    wall_tint,
                );
                faces_drawn += 1;
            }

            let lid_tile = face_tile(block.lid);
            if lid_tile != 0 && (lid_tile as usize) < tiles.len() {
                let light = match face_lighting(block.lid) {
                    0 => 1.0,
                    1 => 0.88,
                    2 => 0.7,
                    _ => 0.55,
                };
                let lid_pts = [
                    project_pt(xf, yf, cam_x, cam_y, scale_top, cw, ch),
                    project_pt(x1, yf, cam_x, cam_y, scale_top, cw, ch),
                    project_pt(x1, y1, cam_x, cam_y, scale_top, cw, ch),
                    project_pt(xf, y1, cam_x, cam_y, scale_top, cw, ch),
                ];
                draw_quad(
                    &mut canvas,
                    cw,
                    ch,
                    lid_pts,
                    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
                    &tiles[lid_tile as usize],
                    [light, light, light],
                );
                faces_drawn += 1;
            }
        }
    }

    write_bmp(path, cw, ch, &canvas);
    println!(
        "wrote {path} ({cw}x{ch}) proj cam=({cam_x:.1},{cam_y:.1}) cam_z={cam_z} cells={cells_drawn} faces={faces_drawn}"
    );
}

/// Dump the ped animation frames as a contact sheet.
///
/// Rows are (graphic, animation): civilian walk/run/standing, character
/// walk/run/standing, cop walk/run/standing.  Columns are the animation
/// frames.  Each cell is the sprite scaled 4x over a row-tinted background.
fn dump_ped_sheet(path: &str) {
    use gta2_rs::sty::SpritePalette;
    let sty_data = std::fs::read(format!("{ROOT}/data/wil.sty")).unwrap();
    let sty = StyFile::parse(&sty_data).unwrap();
    let pal: Option<PaletteData> = sty.extract_palette_data();
    let bases = sty.sprite_graphic_bases().unwrap();
    let ped_base = bases[1] as usize;

    // (graphic base, remap, first local sprite, frame count)
    let rows: [(usize, u8, usize, usize); 9] = [
        (0, 27, 0, 6),
        (0, 27, 8, 6),
        (0, 27, 53, 4),
        (158, 25, 0, 6),
        (158, 25, 8, 6),
        (158, 25, 53, 4),
        (316, 0, 0, 6),
        (316, 0, 8, 6),
        (316, 0, 53, 4),
    ];
    let cell = 24 * 4;
    let cols = 6;
    let cw = cols * cell;
    let ch = rows.len() * cell;
    let mut canvas = vec![0u8; cw * ch * 3];
    for (row, &(graphic, remap, first, count)) in rows.iter().enumerate() {
        let tint = [30 + row as u8 * 12, 40, 90 - row as u8 * 6];
        for y in 0..cell {
            for x in 0..cw {
                let di = ((row * cell + y) * cw + x) * 3;
                canvas[di] = tint[0];
                canvas[di + 1] = tint[1];
                canvas[di + 2] = tint[2];
            }
        }
        for frame in 0..count {
            let sprite = sty
                .parse_sprite(
                    &pal,
                    ped_base + graphic + first + frame,
                    SpritePalette::PedRemap(remap),
                )
                .expect("ped sprite should decode");
            let w = sprite.width as usize;
            let h = sprite.height as usize;
            for y in 0..h {
                for x in 0..w {
                    let si = (y * w + x) * 4;
                    if sprite.pixels[si + 3] == 0 {
                        continue;
                    }
                    for sy in 0..4 {
                        for sx in 0..4 {
                            let px = frame * cell + x * 4 + sx + 4;
                            let py = row * cell + y * 4 + sy + 4;
                            if px >= cw || py >= ch {
                                continue;
                            }
                            let di = (py * cw + px) * 3;
                            canvas[di] = sprite.pixels[si];
                            canvas[di + 1] = sprite.pixels[si + 1];
                            canvas[di + 2] = sprite.pixels[si + 2];
                        }
                    }
                }
            }
            println!(
                "row {row} graphic {graphic} sprite {} -> {}x{}",
                graphic + first + frame,
                w,
                h
            );
        }
    }
    write_bmp(path, cw, ch, &canvas);
    println!("wrote {path} ({cw}x{ch})");
}

/// Dump the car sprites of the parking lot of the first level.
///
/// The level script places the car models 13, 36, 50 and 65 around x 88,
/// y 130 (the B-Type, the Messer, the Stype and the truck container).  Each
/// model has its own sprite in the `CARI` section, so the sheet shows four
/// different cars.
fn dump_car_sheet(path: &str) {
    use gta2_rs::sty::SpritePalette;
    let sty_data = std::fs::read(format!("{ROOT}/data/wil.sty")).unwrap();
    let sty = StyFile::parse(&sty_data).unwrap();
    let pal: Option<PaletteData> = sty.extract_palette_data();

    let models = [13u8, 36, 50, 65];
    let scale = 2;
    let cell = 80 * scale;
    let cw = models.len() * cell;
    let ch = cell;
    let mut canvas = vec![0u8; cw * ch * 3];
    for (col, model) in models.iter().enumerate() {
        let index = sty.car_sprite(*model).expect("car sprite");
        let sprite = sty
            .parse_sprite(&pal, index, SpritePalette::CarRemap(3))
            .expect("car sprite should decode");
        let w = sprite.width as usize;
        let h = sprite.height as usize;
        println!("model {model} -> sprite {index} ({w}x{h})");
        for y in 0..h {
            for x in 0..w {
                let si = (y * w + x) * 4;
                if sprite.pixels[si + 3] == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = col * cell + x * scale + sx + 4;
                        let py = y * scale + sy + 4;
                        if px >= cw || py >= ch {
                            continue;
                        }
                        let di = (py * cw + px) * 3;
                        canvas[di] = sprite.pixels[si];
                        canvas[di + 1] = sprite.pixels[si + 1];
                        canvas[di + 2] = sprite.pixels[si + 2];
                    }
                }
            }
        }
    }
    write_bmp(path, cw, ch, &canvas);
    println!("wrote {path} ({cw}x{ch})");
}

fn main() {
    let what = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tiles".to_string());
    let (tiles, map) = load();
    match what.as_str() {
        "tiles" => {
            dump_atlas(&tiles, 0, 64, 8, 2, "/tmp/tiles_0_64.bmp");
            dump_atlas(&tiles, 800, 64, 8, 2, "/tmp/tiles_800_864.bmp");
            dump_atlas(&tiles, 192, 96, 8, 2, "/tmp/tiles_192_288.bmp");
            dump_atlas(&tiles, 200, 4, 4, 4, "/tmp/tiles_200_204.bmp");
            dump_atlas(&tiles, 512, 8, 4, 4, "/tmp/tiles_512_520.bmp");
            dump_atlas(&tiles, 544, 64, 8, 2, "/tmp/tiles_544_608.bmp");
        }
        "map" => render_map(&tiles, &map, 0, 0, 256, 256, 8, "/tmp/map_full.bmp"),
        "zoom" => render_map(&tiles, &map, 0, 0, 48, 36, 32, "/tmp/map_zoom.bmp"),
        "area3d" => {
            let a: Vec<i32> = std::env::args()
                .skip(2)
                .take(4)
                .map(|v| v.parse().unwrap())
                .collect();
            let zh: usize = std::env::args()
                .nth(6)
                .map(|v| v.parse().unwrap())
                .unwrap_or(8);
            render_map_3d(
                &tiles,
                &map,
                a[0],
                a[1],
                a[2],
                a[3],
                28,
                zh,
                "/tmp/map_3d.bmp",
            );
        }
        "area3dproj" => {
            let a: Vec<i32> = std::env::args()
                .skip(2)
                .take(4)
                .map(|v| v.parse().unwrap())
                .collect();
            let ts: usize = std::env::args()
                .nth(6)
                .map(|v| v.parse().unwrap())
                .unwrap_or(28);
            let cam_z: f32 = std::env::args()
                .nth(7)
                .map(|v| v.parse().unwrap())
                .unwrap_or(1.0);
            render_map_proj(
                &tiles,
                &map,
                a[0],
                a[1],
                a[2],
                a[3],
                ts,
                cam_z,
                "/tmp/map_proj.bmp",
            );
        }
        "area" => {
            let a: Vec<i32> = std::env::args()
                .skip(2)
                .map(|v| v.parse().unwrap())
                .collect();
            render_map(
                &tiles,
                &map,
                a[0],
                a[1],
                a[2],
                a[3],
                a[4] as usize,
                "/tmp/map_area.bmp",
            );
        }
        "peds" => dump_ped_sheet("/tmp/ped_sheet.bmp"),
        "cars" => dump_car_sheet("/tmp/car_sheet.bmp"),
        "roads" => dump_roads(&map),
        other => println!("unknown: {other}"),
    }
}

/// The road blocks of the map and their arrows (`gmp_block_info::field_A_arrows`).
fn dump_roads(map: &GmpMap) {
    use gta2_rs::map::BlockType;
    let mut road = 0;
    let mut road_with_arrows = 0;
    let mut arrows: [u32; 8] = [0; 8];
    let mut rows: Vec<(u8, u8, u8, u8)> = Vec::new();
    for y in 0..256 {
        for x in 0..256 {
            let Some(column) = map.columns[y * 256 + x].as_ref() else {
                continue;
            };
            for (index, block_id) in column.block_ids.iter().enumerate() {
                let Some(block) = map.blocks.get(*block_id as usize) else {
                    continue;
                };
                if block.block_type() != BlockType::Road {
                    continue;
                }
                road += 1;
                if block.arrows != 0 {
                    road_with_arrows += 1;
                    for bit in 0..8 {
                        if block.arrows & (1 << bit) != 0 {
                            arrows[bit] += 1;
                        }
                    }
                }
                if block.arrows & 0x0F != 0 && rows.len() < 24 {
                    let z = column.offset as i32 + index as i32;
                    rows.push((x as u8, y as u8, block.arrows, z as u8));
                }
            }
        }
    }
    println!("road blocks: {road}, with green arrows: {road_with_arrows}");
    println!(
        "arrows: left(0x01)={} right(0x02)={} up(0x04)={} down(0x08)={}",
        arrows[0], arrows[1], arrows[2], arrows[3]
    );
    println!(
        "red: left(0x10)={} right(0x20)={} up(0x40)={} down(0x80)={}",
        arrows[4], arrows[5], arrows[6], arrows[7]
    );
    println!("first road blocks with a green arrow (x, y, arrows, z):");
    for (x, y, a, z) in rows {
        println!("  ({x}, {y}) arrows=0x{a:02X} z={z}");
    }
    let (px, py) = (128.0, 128.0);
    let info = map.zone_info_at(px as i32, py as i32);
    println!(
        "zone at ({px}, {py}): car_density={} good={} bad={} police={} gang={} ped={}",
        info.car_density,
        info.good_car_ratio,
        info.bad_car_ratio,
        info.police_car_ratio,
        info.gang_car_ratio,
        info.ped_density
    );

    // Check road arrows at camera top edge (y=116) and bottom edge (y=140)
    println!("\nRoad arrows at y=116 (camera top edge):");
    for x in 100..160 {
        let col_idx = 116 * 256 + x;
        if let Some(column) = map.columns[col_idx].as_ref() {
            for (index, block_id) in column.block_ids.iter().enumerate() {
                let level = column.offset as i32 + index as i32;
                if level == 1 {
                    let block = &map.blocks[*block_id as usize];
                    if block.block_type() == BlockType::Road && block.arrows & 0x0F != 0 {
                        println!("  ({x}, 116) arrows=0x{:02X} z=1", block.arrows);
                    }
                }
            }
        }
    }

    println!("\nRoad arrows at y=140 (camera bottom edge):");
    for x in 100..160 {
        let col_idx = 140 * 256 + x;
        if let Some(column) = map.columns[col_idx].as_ref() {
            for (index, block_id) in column.block_ids.iter().enumerate() {
                let level = column.offset as i32 + index as i32;
                if level == 1 {
                    let block = &map.blocks[*block_id as usize];
                    if block.block_type() == BlockType::Road && block.arrows & 0x0F != 0 {
                        println!("  ({x}, 140) arrows=0x{:02X} z=1", block.arrows);
                    }
                }
            }
        }
    }
}
