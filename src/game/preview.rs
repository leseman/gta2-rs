//! A tool that draws the screens of the front end into pictures.
//!
//! This is the tool of phase 8 of `docs/frontend-backgrounds-plan.md`: it
//! writes the screens of the front end as PNG files, so they can be looked
//! at and compared with the original game without starting the game.
//!
//! It is only used by the tests:
//!
//! ```text
//! cargo test --lib write_the_previews -- --ignored
//! ```
//!
//! The pictures are written into `target/frontend-preview`.

use super::*;

/// Draw a frame of the game into a picture.
///
/// The shapes of the frame are cut into triangles by egui and then drawn
/// here, one pixel at a time.  The colours of the textures are taken as
/// they are; the font of egui is a picture of its own, so its coverage is
/// used as the transparency of the text.
pub(super) fn render_frame(
    ctx: &egui::Context,
    output: &egui::FullOutput,
    width: usize,
    height: usize,
) -> Vec<u8> {
    let mut pixels = vec![0u8; width * height * 4];

    // The pictures of the frame.
    let mut images: HashMap<egui::TextureId, &egui::ColorImage> = HashMap::new();
    for (id, delta) in &output.textures_delta.set {
        if let egui::epaint::ImageData::Color(image) = &delta.image {
            images.insert(*id, image.as_ref());
        }
    }

    // The font of egui is not a picture of the frame but a picture of the
    // fonts, which holds the coverage of every glyph.
    let atlas = ctx
        .fonts(|fonts| fonts.texture_atlas())
        .lock()
        .image()
        .clone();

    // The picture of the font is the first one of the egui context.
    let font_texture = {
        let manager = ctx.tex_manager();
        let manager = manager.read();
        manager
            .meta(egui::TextureId::Managed(0))
            .filter(|meta| meta.name == "egui_font_texture")
            .map(|_| egui::TextureId::Managed(0))
    };

    let primitives = ctx.tessellate(output.shapes.clone(), output.pixels_per_point);
    for primitive in primitives {
        let egui::epaint::ClippedPrimitive {
            clip_rect,
            primitive,
        } = primitive;
        let egui::epaint::Primitive::Mesh(mesh) = primitive else {
            // Only the triangles are drawn.
            continue;
        };
        draw_mesh(
            &mut pixels,
            width,
            height,
            clip_rect,
            &mesh,
            &images,
            &atlas,
            font_texture,
        );
    }
    pixels
}

/// The pictures a frame can draw from.
struct Pictures<'a> {
    /// The pictures of the frame, by their id.
    images: &'a HashMap<egui::TextureId, &'a egui::ColorImage>,
    /// The coverage of the glyphs of the egui font.
    atlas: &'a egui::epaint::image::FontImage,
    /// The picture of the font of egui.
    font_texture: Option<egui::TextureId>,
}

impl Pictures<'_> {
    /// The colour of a point of a picture.
    ///
    /// The four numbers are the red, green, blue and alpha of the colour,
    /// all between 0 and 1.
    fn sample(&self, texture: egui::TextureId, u: f32, v: f32) -> [f32; 4] {
        if Some(texture) == self.font_texture {
            // The font is a picture of the coverage of the glyphs.
            let width = self.atlas.size[0];
            let height = self.atlas.size[1];
            let x = (u * width as f32).floor().clamp(0.0, width as f32 - 1.0) as usize;
            let y = (v * height as f32).floor().clamp(0.0, height as f32 - 1.0) as usize;
            let coverage = self.atlas.pixels[y * width + x];
            return [1.0, 1.0, 1.0, coverage];
        }
        let Some(image) = self.images.get(&texture) else {
            // A picture that is not there is drawn in magenta, so it is
            // noticed.
            return [1.0, 0.0, 1.0, 1.0];
        };
        let width = image.width();
        let height = image.height();
        let x = (u * width as f32).floor().clamp(0.0, width as f32 - 1.0) as usize;
        let y = (v * height as f32).floor().clamp(0.0, height as f32 - 1.0) as usize;
        let pixel = image.pixels[y * width + x];
        [
            pixel[0] as f32 / 255.0,
            pixel[1] as f32 / 255.0,
            pixel[2] as f32 / 255.0,
            pixel[3] as f32 / 255.0,
        ]
    }
}

/// Draw the triangles of a mesh into a picture.
fn draw_mesh(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    clip_rect: egui::Rect,
    mesh: &egui::epaint::Mesh,
    images: &HashMap<egui::TextureId, &egui::ColorImage>,
    atlas: &egui::epaint::image::FontImage,
    font_texture: Option<egui::TextureId>,
) {
    let pictures = Pictures {
        images,
        atlas,
        font_texture,
    };
    for triangle in mesh.indices.chunks_exact(3) {
        let corners = [
            mesh.vertices[triangle[0] as usize],
            mesh.vertices[triangle[1] as usize],
            mesh.vertices[triangle[2] as usize],
        ];
        draw_triangle(
            pixels,
            width,
            height,
            clip_rect,
            &corners,
            mesh.texture_id,
            &pictures,
        );
    }
}

/// Draw one triangle into a picture.
fn draw_triangle(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    clip_rect: egui::Rect,
    corners: &[egui::epaint::Vertex; 3],
    texture: egui::TextureId,
    pictures: &Pictures<'_>,
) {
    let area = edge(corners[0].pos, corners[1].pos, corners[2].pos);
    if area == 0.0 {
        return;
    }

    let left = corners
        .iter()
        .map(|corner| corner.pos.x)
        .fold(f32::INFINITY, f32::min)
        .max(clip_rect.left())
        .max(0.0)
        .floor() as i64;
    let right = corners
        .iter()
        .map(|corner| corner.pos.x)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(clip_rect.right())
        .min(width as f32)
        .ceil() as i64;
    let top = corners
        .iter()
        .map(|corner| corner.pos.y)
        .fold(f32::INFINITY, f32::min)
        .max(clip_rect.top())
        .max(0.0)
        .floor() as i64;
    let bottom = corners
        .iter()
        .map(|corner| corner.pos.y)
        .fold(f32::NEG_INFINITY, f32::max)
        .min(clip_rect.bottom())
        .min(height as f32)
        .ceil() as i64;

    for y in top..bottom {
        for x in left..right {
            let point = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            let w0 = edge(corners[1].pos, corners[2].pos, point) / area;
            let w1 = edge(corners[2].pos, corners[0].pos, point) / area;
            let w2 = 1.0 - w0 - w1;
            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                continue;
            }

            let u = w0 * corners[0].uv.x + w1 * corners[1].uv.x + w2 * corners[2].uv.x;
            let v = w0 * corners[0].uv.y + w1 * corners[1].uv.y + w2 * corners[2].uv.y;
            let texel = pictures.sample(texture, u, v);
            let colour = [
                w0 * corners[0].color[0] as f32 / 255.0,
                w0 * corners[0].color[1] as f32 / 255.0,
                w0 * corners[0].color[2] as f32 / 255.0,
                w1 * corners[1].color[0] as f32 / 255.0,
                w1 * corners[1].color[1] as f32 / 255.0,
                w1 * corners[1].color[2] as f32 / 255.0,
                w2 * corners[2].color[0] as f32 / 255.0,
                w2 * corners[2].color[1] as f32 / 255.0,
                w2 * corners[2].color[2] as f32 / 255.0,
            ];
            let red = colour[0] * texel[0];
            let green = colour[1] * texel[1];
            let blue = colour[2] * texel[2];
            let alpha = texel[3]
                * (w0 * corners[0].color[3] as f32 / 255.0
                    + w1 * corners[1].color[3] as f32 / 255.0
                    + w2 * corners[2].color[3] as f32 / 255.0);
            blend(pixels, width, height, x, y, [red, green, blue, alpha]);
        }
    }
}

/// The signed area of the triangle of three points.
fn edge(a: egui::Pos2, b: egui::Pos2, c: egui::Pos2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Put one colour over a pixel of the picture.
fn blend(pixels: &mut [u8], width: usize, height: usize, x: i64, y: i64, source: [f32; 4]) {
    if x < 0 || y < 0 || x >= width as i64 || y >= height as i64 {
        return;
    }
    let at = (y as usize * width + x as usize) * 4;
    let alpha = source[3].clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let dst_alpha = pixels[at + 3] as f32 / 255.0;
    let out_alpha = alpha + dst_alpha * (1.0 - alpha);
    for (channel, value) in [source[0], source[1], source[2]].into_iter().enumerate() {
        let dst = pixels[at + channel] as f32 / 255.0;
        let out = (value + dst * dst_alpha * (1.0 - alpha)) / out_alpha.max(0.0001);
        pixels[at + channel] = (out.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    pixels[at + 3] = (out_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
}

/// Write a picture as a PNG file.
///
/// The file is written without any crate: the picture is stored in blocks
/// that are not compressed at all, which the readers of PNG understand as
/// well as the compressed ones.
pub(super) fn write_png(path: &Path, width: usize, height: usize, rgba: &[u8]) {
    // The rows of the picture, each with the filter byte in front of it.
    let mut raw = Vec::with_capacity(height * (1 + width * 4));
    for y in 0..height {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * width * 4..(y + 1) * width * 4]);
    }

    let mut file = Vec::new();
    file.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut header = Vec::new();
    header.extend_from_slice(&(width as u32).to_be_bytes());
    header.extend_from_slice(&(height as u32).to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]); // eight bits, red green blue alpha
    write_chunk(&mut file, b"IHDR", &header);
    write_chunk(&mut file, b"IDAT", &zlib_store(&raw));
    write_chunk(&mut file, b"IEND", &[]);

    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, &file).expect("the preview can be written");
}

/// Put one chunk of a PNG file into the file.
fn write_chunk(file: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    file.extend_from_slice(&(data.len() as u32).to_be_bytes());
    file.extend_from_slice(kind);
    file.extend_from_slice(data);
    let mut check = Vec::with_capacity(4 + data.len());
    check.extend_from_slice(kind);
    check.extend_from_slice(data);
    file.extend_from_slice(&crc32(&check).to_be_bytes());
}

/// Wrap the data in the zlib format, without compressing it.
fn zlib_store(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut rest = data;
    loop {
        let take = rest.len().min(0xffff);
        let last = rest.len() == take;
        out.push(if last { 1 } else { 0 });
        out.extend_from_slice(&(take as u16).to_le_bytes());
        out.extend_from_slice(&(!(take as u16)).to_le_bytes());
        out.extend_from_slice(&rest[..take]);
        rest = &rest[take..];
        if last {
            break;
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// The checksum of a block of the zlib format.
fn adler32(data: &[u8]) -> u32 {
    let mut a = 1u32;
    let mut b = 0u32;
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

/// The checksum of a chunk of a PNG file.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}
