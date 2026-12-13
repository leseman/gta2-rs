//! The fonts of the style file and their characters.

use super::*;

/// One font of the `FONB` section.
///
/// `FONB` starts with the number of fonts (`u16`), followed by the number
/// of glyph sprites of every font (`u16` each).  The fonts share the font
/// sprite range of `SPRB` (category 5) one after the other, so a font's
/// glyph sprites start at `base` and run for `size` sprites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StyFontInfo {
    /// First glyph sprite of the font, relative to the font sprite range.
    pub base: u16,
    /// Number of glyph sprites of the font.
    pub size: u16,
}

/// The characters of the game's character set and their glyph index.
///
/// The fonts hold the printable ASCII characters from `!` (glyph 0) to `~`
/// (glyph 94) and then the accented characters of the Western European
/// languages, first in upper case (glyphs 95 to 117), then in lower case
/// (glyphs 118 to 139), and finally `Ñ`, `ñ`, `¿` and `¡` (glyphs 140 to
/// 143).
///
/// The table is the same in every font of every style file: `bil.sty` font
/// 6 has `Â` at glyph 97, `fstyle.sty` font 11 has it at glyph 97 as
/// well, and the German GXT file writes `Ö` as the code 0x91, which is
/// glyph 112 in both.
///
/// Not every font has every character: the menu fonts of the city styles
/// have the upper case characters only, the dialogue font has the lower
/// case ones as well.
pub const FONT_CHARSET: &[(char, u16)] = &[
    ('À', 95),
    ('Á', 96),
    ('Â', 97),
    ('Ä', 98),
    ('Æ', 99),
    ('Ç', 100),
    ('È', 101),
    ('É', 102),
    ('Ê', 103),
    ('Ë', 104),
    ('Ì', 105),
    ('Í', 106),
    ('Î', 107),
    ('Ï', 108),
    ('Ò', 109),
    ('Ó', 110),
    ('Ô', 111),
    ('Ö', 112),
    ('Ù', 113),
    ('Ú', 114),
    ('Û', 115),
    ('Ü', 116),
    ('ß', 117),
    ('à', 118),
    ('á', 119),
    ('â', 120),
    ('ä', 121),
    ('æ', 122),
    ('ç', 123),
    ('è', 124),
    ('é', 125),
    ('ê', 126),
    ('ë', 127),
    ('ì', 128),
    ('í', 129),
    ('î', 130),
    ('ï', 131),
    ('ò', 132),
    ('ó', 133),
    ('ô', 134),
    ('ö', 135),
    ('ù', 136),
    ('ú', 137),
    ('û', 138),
    ('ü', 139),
    ('Ñ', 140),
    ('ñ', 141),
    ('¿', 142),
    ('¡', 143),
];

/// The character of a code point in the game's character set.
///
/// The translation files of the game store their text as UTF-16, but the
/// characters outside ASCII use the code points of the game's own character
/// set: `0x83` is `Ä`, `0x91` is `Ö`, `0x96` is `ß` and `0x9a` is `ä`.
/// The codes are the same in every language.
pub fn font_charset_char(code: u16) -> Option<char> {
    FONT_CHARSET
        .iter()
        .find(|(_, glyph)| *glyph as u16 + 33 == code)
        .map(|(ch, _)| *ch)
}

/// The glyph of a character of the game's character set.
///
/// See [`FONT_CHARSET`] for the table.
pub fn font_charset_glyph(ch: char) -> Option<usize> {
    FONT_CHARSET
        .iter()
        .find(|(c, _)| *c == ch)
        .map(|(_, glyph)| *glyph as usize)
}

/// The upper case of a character, without the special cases of
/// [`char::to_uppercase`].
///
/// `to_uppercase` turns `ß` into `SS`, but the fonts have a glyph for `ß`,
/// so its upper case stays `ß`.
pub fn font_uppercase(ch: char) -> char {
    match ch {
        'à' => 'À',
        'á' => 'Á',
        'â' => 'Â',
        'ã' => 'Ã',
        'ä' => 'Ä',
        'å' => 'Å',
        'æ' => 'Æ',
        'ç' => 'Ç',
        'è' => 'È',
        'é' => 'É',
        'ê' => 'Ê',
        'ë' => 'Ë',
        'ì' => 'Ì',
        'í' => 'Í',
        'î' => 'Î',
        'ï' => 'Ï',
        'ð' => 'Ð',
        'ñ' => 'Ñ',
        'ò' => 'Ò',
        'ó' => 'Ó',
        'ô' => 'Ô',
        'õ' => 'Õ',
        'ö' => 'Ö',
        'ø' => 'Ø',
        'ù' => 'Ù',
        'ú' => 'Ú',
        'û' => 'Û',
        'ü' => 'Ü',
        'ý' => 'Ý',
        'þ' => 'Þ',
        'ÿ' => 'Ÿ',
        _ => ch.to_ascii_uppercase(),
    }
}

impl StyFile {
    /// The fonts of the `FONB` section.
    ///
    /// The section is a `u16` count followed by that many `u16` glyph
    /// counts; the fonts are laid out back to back in the font sprite range
    /// of `SPRB`, so the base of every font is the sum of the sizes before
    /// it.  Returns an empty list when the style file has no `FONB` section.
    ///
    /// The city styles (`wil`, `bil`, `ste`) hold seven fonts of
    /// `[144, 144, 144, 1, 1, 145, 144]` glyphs, which is the engine's
    /// font 0 (the big in-game font) through font 6 (the menu font).  The
    /// frontend style `fstyle` holds fourteen fonts instead.
    pub fn fonts(&self) -> Vec<StyFontInfo> {
        let Some(section) = self.get_section(b"FONB") else {
            return Vec::new();
        };
        if section.data.len() < 2 {
            return Vec::new();
        }
        let count = u16::from_le_bytes([section.data[0], section.data[1]]) as usize;
        let mut fonts = Vec::with_capacity(count);
        let mut base = 0u16;
        for i in 0..count {
            let offset = 2 + i * 2;
            if offset + 2 > section.data.len() {
                break;
            }
            let size = u16::from_le_bytes([section.data[offset], section.data[offset + 1]]);
            fonts.push(StyFontInfo { base, size });
            base = base.saturating_add(size);
        }
        fonts
    }

    /// The font sprite of a glyph.
    ///
    /// `glyph` is the index within the font; the result is the global `SPRX`
    /// index, i.e. the font sprite range of `SPRB` (category 5) plus the
    /// font's base plus the glyph.
    ///
    /// `None` when the style file has no such font, or when the glyph is
    /// outside the font.
    pub fn font_glyph_sprite_index(&self, font: usize, glyph: usize) -> Option<usize> {
        let info = self.fonts().into_iter().nth(font)?;
        if glyph >= info.size as usize {
            return None;
        }
        let font_base = self.sprite_graphic_bases()?[5] as usize;
        Some(font_base + info.base as usize + glyph)
    }

    /// The size of a glyph of a font, in the pixels of the style file.
    ///
    /// The engine reads the sizes of the glyphs from the `SPRX` entries, so
    /// the size is known even for the slots that hold no pixels - the engine
    /// uses the width of glyph 77 as the advance of a space and the height of
    /// the glyph of `A` as the height of a line of text.
    pub fn font_glyph_size(&self, font: usize, glyph: usize) -> Option<(u16, u16)> {
        let index = self.font_glyph_sprite_index(font, glyph)?;
        let sprx = self.get_section(b"SPRX")?;
        let entry = index.checked_mul(8)?;
        if entry + 8 > sprx.data.len() {
            return None;
        }
        Some((sprx.data[entry + 4] as u16, sprx.data[entry + 5] as u16))
    }

    /// Decode one glyph of a font.
    ///
    /// `glyph` is the index within the font, see [`StyFile::font_glyph_sprite_index`].
    pub fn parse_font_glyph(
        &self,
        pal_data: &Option<PaletteData>,
        font: usize,
        glyph: usize,
    ) -> Option<StySprite> {
        let sprite = self.font_glyph_sprite_index(font, glyph)?;
        self.parse_sprite(pal_data, sprite, SpritePalette::Own)
    }

    /// Decode one glyph of a font with another *physical* palette.
    ///
    /// The engine swaps the palette of the font at run time to colour the
    /// lines of the credits roll: the front end style file holds a set of
    /// palettes for the credits font - one for every colour of the roll -
    /// and no sprite of the file uses them.  The glyphs are the same; only
    /// the colours of the palette they are drawn with are different.
    ///
    /// (Reverse engineered from `gta2.exe`: the routine at `0x449d70` parses
    /// the GXT entry `credits` and stores a colour index in every line of the
    /// roll, and the text system turns that index into a palette with the
    /// routine at `0x482410`.)
    pub fn parse_font_glyph_with_palette(
        &self,
        pal_data: &Option<PaletteData>,
        font: usize,
        glyph: usize,
        physical_palette: u16,
    ) -> Option<StySprite> {
        let sprite = self.font_glyph_sprite_index(font, glyph)?;
        self.parse_sprite_with_physical_palette(pal_data, sprite, physical_palette)
    }

    /// The glyph of the character in a font.
    ///
    /// The glyphs start at the exclamation mark: the engine indexes them by
    /// `char_code - 33`, so glyph 0 is `!`, glyph 15 is `0` and glyph 32 is
    /// `A`.  The accented characters follow at glyph 95; see
    /// [`FONT_CHARSET`] for their order.  The fonts do **not** contain the
    /// space - the text system inserts the space itself.
    ///
    /// `None` when the character is before `!`, when the font is too small
    /// for it, or when the character is not in the character set.
    pub fn font_char_glyph(&self, font: usize, ch: char) -> Option<usize> {
        let glyph = if ch.is_ascii() {
            (ch as u32).checked_sub(33)? as usize
        } else {
            font_charset_glyph(ch)?
        };
        if glyph >= self.fonts().get(font)?.size as usize {
            return None;
        }
        Some(glyph)
    }

    /// The global `SPRX` index of the glyph of a character.
    ///
    /// See [`StyFile::font_char_glyph`] for the character-to-glyph mapping.
    pub fn font_char_sprite(&self, font: usize, ch: char) -> Option<usize> {
        let glyph = self.font_char_glyph(font, ch)?;
        self.font_glyph_sprite_index(font, glyph)
    }
}
