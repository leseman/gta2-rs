//! The decoder for the Targa pictures of the front end.
//!
//! The original game draws its menus on top of the uncompressed Targa
//! pictures in `data/frontend`.  The files are read straight from the disk
//! and turned into pixels here - there is no conversion step and no extra
//! crate needed.
//!
//! # The header of these files
//!
//! A standard Targa header is 18 bytes long and starts with the length of
//! the image identification field, followed by the colour map type and the
//! image type.  The files of GTA2 leave the identification length out and
//! move the fields up by one byte, so the header is:
//!
//! | byte | meaning                                        |
//! |------|------------------------------------------------|
//! | 0-1  | colour map type (always 0 here)               |
//! | 2-3  | image type (2 = uncompressed true colour)     |
//! | 4-5  | colour map origin                              |
//! | 6-7  | colour map length                              |
//! | 8-9  | colour map entry size                          |
//! | 10-11| x origin                                       |
//! | 12-13| width                                          |
//! | 14-15| height                                         |
//! | 16   | number of bits per pixel (16 or 24)           |
//! | 17   | descriptor                                     |
//!
//! The descriptor's bit 5 says that the rows come top down; without it they
//! come bottom up, which is what all the shipped files do.  The low nibble
//! counts the attribute bits, but the 16 bit pictures are fully opaque even
//! though some of them have that bit set, so it is ignored.
//!
//! The pictures are 16 bit RGB555 or 24 bit BGR and they are followed by a
//! Targa 2.0 footer and sometimes by more bytes.  Only the pixels are read,
//! everything after them is skipped.

/// A picture decoded from a Targa file.
pub(super) struct TgaImage {
    /// The width of the picture in pixels.
    pub(super) width: usize,
    /// The height of the picture in pixels.
    pub(super) height: usize,
    /// The pixels, four bytes each: red, green, blue, alpha.
    pub(super) rgba: Vec<u8>,
}

/// The length of the header of the Targa files of the game.
const HEADER_LEN: usize = 18;

/// Read a Targa picture of the front end.
///
/// Returns [`None`] when the bytes are not a picture this decoder can read:
/// a short header, a colour mapped or compressed picture, an unknown pixel
/// size or missing pixel data.  Broken files never panic, they only lose
/// their background.
pub(super) fn decode_tga(bytes: &[u8]) -> Option<TgaImage> {
    if bytes.len() < HEADER_LEN {
        return None;
    }

    let image_type = u16::from_le_bytes([bytes[2], bytes[3]]);
    if image_type != 2 {
        // Only uncompressed true colour pictures are used.
        return None;
    }

    let width = u16::from_le_bytes([bytes[12], bytes[13]]) as usize;
    let height = u16::from_le_bytes([bytes[14], bytes[15]]) as usize;
    if width == 0 || height == 0 {
        return None;
    }

    let bytes_per_pixel = match bytes[16] {
        16 => 2,
        24 => 3,
        _ => return None,
    };

    let pixel_count = width.checked_mul(height)?;
    let data_len = pixel_count.checked_mul(bytes_per_pixel)?;
    let data = bytes.get(HEADER_LEN..HEADER_LEN + data_len)?;
    let top_down = bytes[17] & 0x20 != 0;

    let mut rgba = vec![0u8; pixel_count * 4];
    for (index, pixel) in data.chunks_exact(bytes_per_pixel).enumerate() {
        let (r, g, b) = if bytes_per_pixel == 2 {
            // RGB555, little endian.  The top bit is an attribute bit that
            // some pixels have set, but the pictures are opaque anyway.
            let value = u16::from_le_bytes([pixel[0], pixel[1]]);
            (
                expand_5((value >> 10) & 0x1f),
                expand_5((value >> 5) & 0x1f),
                expand_5(value & 0x1f),
            )
        } else {
            // 24 bit BGR.
            (pixel[2], pixel[1], pixel[0])
        };
        let at = index * 4;
        rgba[at] = r;
        rgba[at + 1] = g;
        rgba[at + 2] = b;
        rgba[at + 3] = 255;
    }

    if !top_down {
        flip_rows(&mut rgba, width, height);
    }

    Some(TgaImage {
        width,
        height,
        rgba,
    })
}

/// Widen one of the five bits of an RGB555 colour to eight bits.
fn expand_5(value: u16) -> u8 {
    let value = value as u8;
    (value << 3) | (value >> 2)
}

/// Turn the rows of a picture upside down.
///
/// The pictures of the game are stored bottom up, the first row of the data
/// is the bottom row of the picture.
fn flip_rows(rgba: &mut [u8], width: usize, height: usize) {
    let row_len = width * 4;
    for row in 0..height / 2 {
        let top = row * row_len;
        let bottom = (height - 1 - row) * row_len;
        // The rows cannot overlap, so swapping them is safe.
        let (head, tail) = rgba.split_at_mut(bottom);
        head[top..top + row_len].swap_with_slice(&mut tail[0..row_len]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build the header of a Targa picture of the front end.
    fn header(width: u16, height: u16, depth: u8, descriptor: u8) -> Vec<u8> {
        let mut header = vec![0u8; HEADER_LEN];
        header[2] = 2; // uncompressed true colour
        header[12..14].copy_from_slice(&width.to_le_bytes());
        header[14..16].copy_from_slice(&height.to_le_bytes());
        header[16] = depth;
        header[17] = descriptor;
        header
    }

    /// Build a 16 bit RGB555 pixel.
    fn rgb555(r: u16, g: u16, b: u16) -> [u8; 2] {
        let value = (r << 10) | (g << 5) | b;
        value.to_le_bytes()
    }

    #[test]
    fn decodes_a_16_bit_picture() {
        let mut bytes = header(2, 1, 16, 0x01);
        bytes.extend_from_slice(&rgb555(31, 0, 0));
        bytes.extend_from_slice(&rgb555(0, 31, 0));

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(image.width, 2);
        assert_eq!(image.height, 1);
        assert_eq!(
            image.rgba,
            vec![255, 0, 0, 255, 0, 255, 0, 255],
            "the colours are widened to eight bits"
        );
    }

    #[test]
    fn expands_the_colours_the_way_the_engine_does() {
        // The five bits are copied into the high three bits of the eight and
        // the top five bits are put back into the low three bits.
        let mut bytes = header(1, 1, 16, 0x00);
        bytes.extend_from_slice(&rgb555(16, 8, 1));

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(
            &image.rgba[..3],
            &[132, 66, 8],
            "the low bits are filled in"
        );
        assert_eq!(image.rgba[3], 255, "the picture is opaque");
    }

    #[test]
    fn ignores_the_attribute_bit() {
        // Some pixels of the shipped pictures have the top bit set, but the
        // pictures are opaque anyway.
        let mut bytes = header(1, 1, 16, 0x01);
        bytes.extend_from_slice(&0x8000u16.to_le_bytes());

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(image.rgba[3], 255, "the picture is opaque");
        assert_eq!(&image.rgba[..3], &[0, 0, 0]);
    }

    #[test]
    fn reads_the_rows_bottom_up() {
        // The data of a bottom up picture starts with the bottom row.
        let mut bytes = header(2, 2, 16, 0x01);
        bytes.extend_from_slice(&rgb555(31, 0, 0)); // bottom left
        bytes.extend_from_slice(&rgb555(31, 0, 0)); // bottom right
        bytes.extend_from_slice(&rgb555(0, 0, 31)); // top left
        bytes.extend_from_slice(&rgb555(0, 0, 31)); // top right

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(&image.rgba[0..4], &[0, 0, 255, 255], "the top row first");
        assert_eq!(
            &image.rgba[4..8],
            &[0, 0, 255, 255],
            "the top row is the second one of the data"
        );
        assert_eq!(&image.rgba[8..12], &[255, 0, 0, 255], "then the bottom row");
        assert_eq!(&image.rgba[12..16], &[255, 0, 0, 255]);
    }

    #[test]
    fn reads_top_down_pictures_as_they_are() {
        let mut bytes = header(2, 2, 16, 0x21);
        bytes.extend_from_slice(&rgb555(0, 0, 31)); // top left
        bytes.extend_from_slice(&rgb555(0, 0, 31)); // top right
        bytes.extend_from_slice(&rgb555(31, 0, 0)); // bottom left
        bytes.extend_from_slice(&rgb555(31, 0, 0)); // bottom right

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(&image.rgba[0..4], &[0, 0, 255, 255], "the top row first");
        assert_eq!(&image.rgba[8..12], &[255, 0, 0, 255], "then the bottom row");
    }

    #[test]
    fn decodes_a_24_bit_picture() {
        let mut bytes = header(1, 1, 24, 0x00);
        bytes.extend_from_slice(&[0x10, 0x20, 0x30]); // BGR

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(image.rgba, vec![0x30, 0x20, 0x10, 255]);
    }

    #[test]
    fn skips_the_bytes_after_the_picture() {
        // The files end with a Targa 2.0 footer and sometimes more.
        let mut bytes = header(1, 1, 16, 0x01);
        bytes.extend_from_slice(&rgb555(31, 31, 31));
        bytes.extend_from_slice(&[0xAB; 64]);

        let image = decode_tga(&bytes).expect("the picture decodes");
        assert_eq!(image.width, 1);
        assert_eq!(image.height, 1);
        assert_eq!(image.rgba, vec![255, 255, 255, 255]);
    }

    #[test]
    fn rejects_broken_pictures() {
        // Too short for a header.
        assert!(decode_tga(&[]).is_none());
        assert!(decode_tga(&[0; 17]).is_none());

        // A colour mapped picture.
        let mut bytes = header(1, 1, 16, 0x01);
        bytes[2] = 1;
        assert!(decode_tga(&bytes).is_none());

        // A compressed picture.
        let mut bytes = header(1, 1, 16, 0x01);
        bytes[2] = 10;
        assert!(decode_tga(&bytes).is_none());

        // An unknown pixel size.
        let bytes = header(1, 1, 8, 0x01);
        assert!(decode_tga(&bytes).is_none());

        // No pixels.
        let bytes = header(1, 1, 16, 0x01);
        assert!(decode_tga(&bytes).is_none());

        // Missing pixels.
        let mut bytes = header(2, 2, 16, 0x01);
        bytes.extend_from_slice(&rgb555(0, 0, 0));
        assert!(decode_tga(&bytes).is_none());

        // A picture without a size.
        let bytes = header(0, 1, 16, 0x01);
        assert!(decode_tga(&bytes).is_none());
    }

    /// The pictures of the game, if the game data is there.
    fn frontend_dir() -> Option<std::path::PathBuf> {
        // The game data sits next to the crate in the repository and in the
        // install folder of the game.
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut candidates = vec![manifest.to_path_buf(), manifest.join("..").to_path_buf()];
        if let Ok(current) = std::env::current_dir() {
            candidates.push(current.clone());
            candidates.push(current.join(".."));
        }
        candidates
            .into_iter()
            .map(|root| root.join("data").join("frontend"))
            .find(|dir| dir.is_dir())
    }

    #[test]
    fn decodes_the_pictures_of_the_game() {
        let Some(dir) = frontend_dir() else {
            // Without the game data there is nothing to check.
            return;
        };

        let mut names: Vec<String> = std::fs::read_dir(&dir)
            .expect("the frontend folder can be read")
            .filter_map(|entry| {
                let name = entry.ok()?.file_name().to_string_lossy().into_owned();
                name.ends_with(".tga").then_some(name)
            })
            .collect();
        names.sort();

        assert!(!names.is_empty(), "the frontend folder has pictures");
        for name in &names {
            let bytes = std::fs::read(dir.join(name)).expect("the picture can be read");
            let image = decode_tga(&bytes).unwrap_or_else(|| panic!("the picture {name} decodes"));
            assert_eq!(
                image.rgba.len(),
                image.width * image.height * 4,
                "the picture {name} has all its pixels"
            );
            assert!(
                image.width <= 640 && image.height <= 480,
                "the picture {name} fits on the screen"
            );
        }
    }

    #[test]
    fn the_pictures_of_the_game_have_the_expected_sizes() {
        let Some(dir) = frontend_dir() else {
            return;
        };

        let expected = [
            ("1.tga", 362, 480),
            ("1_play.tga", 278, 480),
            ("2.tga", 362, 480),
            ("2_name.tga", 278, 480),
            ("3_tables.tga", 640, 480),
            ("credits.tga", 640, 480),
            ("mask3.tga", 451, 144),
        ];
        for (name, width, height) in expected {
            let path = dir.join(name);
            if !path.exists() {
                continue;
            }
            let bytes = std::fs::read(&path).expect("the picture can be read");
            let image = decode_tga(&bytes).unwrap_or_else(|| panic!("{name} decodes"));
            assert_eq!((image.width, image.height), (width, height), "{name}");
        }
    }
}
