//! Bitmap text from the fonts of the game.
//!
//! The `.sty` files hold the original bitmap fonts: the `FONB` section
//! describes the fonts, and their glyphs are sprites in the font range of
//! `SPRB` (see [`crate::sty::StyFile::fonts`]).  This module decodes those
//! glyphs, caches them as egui textures and draws text with them.
//!
//! A character the font does not have - the infinity sign of the infinite
//! ammo, for example - is drawn with an egui font instead, so text never
//! disappears just because the original font is missing a glyph.

use crate::sty::{PaletteData, StyFile};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

/// One decoded glyph, cached as an egui texture.
struct Glyph {
    texture: egui::TextureHandle,
    /// The size of the glyph in pixels (before scaling).
    size: egui::Vec2,
    /// The index of the glyph in its font.
    ///
    /// The index is needed to decode the glyph again with another palette.
    glyph_index: usize,
}

/// How the colour of a [`TextStyle`] is applied to the glyphs of a font.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorMode {
    /// Multiply the palette colours of the glyphs with the colour of the
    /// style.
    ///
    /// `WHITE` draws the glyphs with the colours of the original game; any
    /// other colour darkens them towards it.
    #[default]
    Multiply,
    /// Replace the hue of the glyphs with the colour of the style and keep
    /// their brightness.
    ///
    /// The body of a glyph is white and its shadow is a red gradient in some
    /// fonts, so a recoloured label is the colour of the style with the
    /// shadow still a shadow.
    ///
    /// The menus of the original game do **not** use this: the frontend style
    /// file holds a second font with the red glyphs, and the engine swaps the
    /// font for the selected entry of a menu.
    Recolor,
}

impl Glyph {
    /// The index of the glyph in its font.
    ///
    /// The index is needed to decode the glyph again with another palette.
    fn glyph_index(&self) -> usize {
        self.glyph_index
    }
}

/// How to draw a piece of text with a `.sty` font.
#[derive(Clone, Debug)]
pub struct TextStyle {
    /// The font of the style file ([`crate::sty::StyFile::fonts`]).
    pub font: usize,
    /// Scale of the glyphs (1.0 draws them at their original size).
    pub scale: f32,
    /// The colour the glyphs are drawn with.
    ///
    /// How it is applied depends on [`TextStyle::color_mode`].
    pub color: egui::Color32,
    /// How the colour of the style is applied to the glyphs.
    pub color_mode: ColorMode,
    /// The egui font of the characters the `.sty` font does not have.
    ///
    /// It also gives the width of the space when [`TextStyle::space_advance`]
    /// is `None`: the original fonts have no space glyph.  Set its size to
    /// the height of the `.sty` glyphs, so the fallback characters match the
    /// font.
    pub fallback: egui::FontId,
    /// Draw the text in upper case.
    ///
    /// The menu fonts of the game have upper case letters only, so the
    /// lower case of a label is drawn with the upper case glyph.
    pub uppercase: bool,
    /// The width of a space, in the pixels of the unscaled font.
    ///
    /// The fonts of the game have no space glyph - the engine advances the
    /// pen by a fixed amount instead - so the width of the space is a
    /// constant of the font.  `None` uses the advance of the egui fallback
    /// font instead.
    pub space_advance: Option<f32>,
    /// The physical palette the glyphs are drawn with.
    ///
    /// `None` uses the palette of the font, the one the style file gives the
    /// glyphs.  The engine swaps the palette of the font at run time to
    /// colour the roll of the credits; the front end style file holds a set
    /// of palettes for the credits font that no sprite of the file uses.
    pub palette: Option<u16>,
}

impl TextStyle {
    /// A style for a `.sty` font with an egui fallback of `fallback_size`.
    pub fn new(font: usize, scale: f32, color: egui::Color32, fallback_size: f32) -> Self {
        Self {
            font,
            scale,
            color,
            color_mode: ColorMode::default(),
            fallback: egui::FontId::proportional(fallback_size),
            uppercase: false,
            space_advance: None,
            palette: None,
        }
    }

    /// Draw the text in upper case.
    pub fn with_uppercase(mut self, uppercase: bool) -> Self {
        self.uppercase = uppercase;
        self
    }

    /// Apply the colour of the style to the glyphs in the given way.
    pub fn with_color_mode(mut self, color_mode: ColorMode) -> Self {
        self.color_mode = color_mode;
        self
    }

    /// Advance the pen by `advance` pixels for a space.
    ///
    /// The advance is in the pixels of the unscaled font, like the width of
    /// a glyph, so it is scaled with the rest of the text.
    pub fn with_space_advance(mut self, advance: f32) -> Self {
        self.space_advance = Some(advance);
        self
    }

    /// Draw the glyphs with another physical palette.
    ///
    /// The glyphs are the same; only the colours of the palette they are
    /// drawn with are different.  This is how the engine colours the roll
    /// of the credits: one font, one palette per colour.
    pub fn with_palette(mut self, palette: u16) -> Self {
        self.palette = Some(palette);
        self
    }
}

/// A piece of a laid out text line.
enum Piece {
    Glyph {
        texture: egui::TextureHandle,
        size: egui::Vec2,
    },
    /// A character of the egui fallback (or the space between two words).
    Text { galley: Arc<egui::Galley> },
    /// A space of a fixed advance.
    Space { width: f32 },
}

/// The key of a cached glyph.
///
/// The colour is part of the key because a recoloured glyph is a different
/// texture: the hue is baked into the pixels of the texture.  The palette is
/// part of it too, because a glyph drawn with another palette is a different
/// texture as well.
type GlyphKey = (usize, usize, Option<[u8; 4]>, Option<u16>);

/// The glyph the fonts keep blank for the space.
///
/// The engine advances the pen by the width of the sprite of this glyph
/// instead of drawing it, so the slot has the size of a space but no pixels.
const SPACE_GLYPH: usize = 77;

/// The glyph the engine takes the height of a line of text from.
///
/// It is the glyph of `A`, the tallest letter of the fonts.
const LINE_HEIGHT_GLYPH: usize = 32;

/// The glyphs of one `.sty` style file, cached as textures.
pub struct StyFont {
    sty: Arc<StyFile>,
    pal: Option<PaletteData>,
    /// `(font, glyph, colour)` -> the glyph, or `None` when the glyph is
    /// empty.
    glyphs: HashMap<GlyphKey, Option<Glyph>>,
    /// The missing characters that have already been logged, so a frame that
    /// draws the same text does not flood the log.
    logged_missing: HashSet<(usize, char)>,
}

impl StyFont {
    /// Load the fonts of a `.sty` file.
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let sty = StyFile::parse(&data)?;
        Ok(Self::from_sty(sty))
    }

    /// Load the fonts from the raw data of a parsed `.sty` file.
    pub fn from_data(sty_data: &[u8]) -> Result<Self, String> {
        let sty = StyFile::parse(sty_data)?;
        Ok(Self::from_sty(sty))
    }

    /// Use the fonts of an already parsed style file.
    pub fn from_sty(sty: StyFile) -> Self {
        Self::from_shared(Arc::new(sty))
    }

    /// Use the fonts of a style file that is shared with others.
    ///
    /// The renderer shares its style file with the fonts of the HUD, so the
    /// data of the file is not copied.
    pub fn from_shared(sty: Arc<StyFile>) -> Self {
        let pal = sty.extract_palette_data();
        Self {
            sty,
            pal,
            glyphs: HashMap::new(),
            logged_missing: HashSet::new(),
        }
    }

    /// The number of fonts of the style file.
    pub fn font_count(&self) -> usize {
        self.sty.fonts().len()
    }

    /// The number of glyphs of a font.
    pub fn glyph_count(&self, font: usize) -> Option<usize> {
        self.sty.fonts().get(font).map(|info| info.size as usize)
    }

    /// The advance of a space in a font, in the pixels of the unscaled font.
    ///
    /// The fonts have no space glyph, so the engine advances the pen by a
    /// fixed amount instead.  It reads that amount from the style file: it is
    /// the width of the sprite of **glyph 77** of the font, which is the
    /// blank slot the fonts keep for it.  (Reverse engineered from
    /// `gta2.exe`: the routine at `0x4bf5d0` reads the width byte of the
    /// `SPRX` entry of glyph 77.)
    ///
    /// `None` when the font or the glyph is not in the style file.
    pub fn space_advance(&self, font: usize) -> Option<f32> {
        self.sty
            .font_glyph_size(font, SPACE_GLYPH)
            .map(|(width, _)| width as f32)
    }

    /// The height of a line of text in a font, in the pixels of the font.
    ///
    /// The engine reads it from the style file as well: it is the height of
    /// the sprite of the glyph of `A` (glyph 32).  (Reverse engineered from
    /// `gta2.exe`: the routine at `0x4bf630` reads the height byte of the
    /// `SPRX` entry of glyph 32.)
    ///
    /// `None` when the font or the glyph is not in the style file.
    pub fn line_height(&self, font: usize) -> Option<f32> {
        self.sty
            .font_glyph_size(font, LINE_HEIGHT_GLYPH)
            .map(|(_, height)| height as f32)
    }

    /// Does the font have a glyph for the character?
    ///
    /// The empty glyph slots of the fonts - the ones with a width and a
    /// height but no pixels - count as missing, so they fall back to egui
    /// like the characters outside the font.
    pub fn has_glyph(&mut self, ctx: &egui::Context, font: usize, ch: char) -> bool {
        self.glyph(ctx, font, ch, None, None).is_some()
    }

    /// The glyph of a character, decoded and cached on first use.
    ///
    /// `recolor` is the colour the glyph is drawn in; `None` keeps the
    /// colours of the original game.  `palette` is the physical palette the
    /// glyph is decoded with; `None` uses the palette of the font.
    fn glyph(
        &mut self,
        ctx: &egui::Context,
        font: usize,
        ch: char,
        recolor: Option<egui::Color32>,
        palette: Option<u16>,
    ) -> Option<&Glyph> {
        let glyph_index = self.sty.font_char_glyph(font, ch)?;
        let key: GlyphKey = (
            font,
            glyph_index,
            recolor.map(|color| color.to_array()),
            palette,
        );
        if !self.glyphs.contains_key(&key) {
            let glyph = self.decode_glyph(ctx, font, glyph_index, recolor, palette);
            self.glyphs.insert(key, glyph);
        }
        self.glyphs.get(&key).and_then(|glyph| glyph.as_ref())
    }

    /// The colour of a glyph pixel after the recolour.
    ///
    /// The hue of the pixel is replaced with the colour of the style and its
    /// brightness is kept, so the white body of a glyph becomes the colour
    /// of the style and its darker shadow stays a shadow.
    fn recolor(pixel: [u8; 3], color: egui::Color32) -> [u8; 3] {
        let brightness = pixel[0].max(pixel[1]).max(pixel[2]) as f32 / 255.0;
        [
            (color.r() as f32 * brightness).round() as u8,
            (color.g() as f32 * brightness).round() as u8,
            (color.b() as f32 * brightness).round() as u8,
        ]
    }

    /// Decode one glyph and upload it as a texture.
    fn decode_glyph(
        &self,
        ctx: &egui::Context,
        font: usize,
        glyph_index: usize,
        recolor: Option<egui::Color32>,
        palette: Option<u16>,
    ) -> Option<Glyph> {
        let sprite = match palette {
            Some(palette) => {
                self.sty
                    .parse_font_glyph_with_palette(&self.pal, font, glyph_index, palette)?
            }
            None => self.sty.parse_font_glyph(&self.pal, font, glyph_index)?,
        };
        if sprite.width == 0 || sprite.height == 0 {
            return None;
        }
        // A glyph slot can be a placeholder with no pixels at all; treat it
        // as missing so the fallback draws a real character instead.
        if !sprite.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0) {
            return None;
        }
        let (width, height) = (sprite.width as usize, sprite.height as usize);
        let mut pixels = sprite.pixels;
        if let Some(color) = recolor {
            for pixel in pixels.chunks_exact_mut(4) {
                if pixel[3] != 0 {
                    let rgb = Self::recolor([pixel[0], pixel[1], pixel[2]], color);
                    pixel[0] = rgb[0];
                    pixel[1] = rgb[1];
                    pixel[2] = rgb[2];
                }
            }
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &pixels);
        let name = match (recolor, palette) {
            (Some(color), Some(palette)) => format!(
                "sty_font_{font}_{glyph_index}_{}_{}_{}_{}_pal{palette}",
                color.r(),
                color.g(),
                color.b(),
                color.a()
            ),
            (Some(color), None) => format!(
                "sty_font_{font}_{glyph_index}_{}_{}_{}_{}",
                color.r(),
                color.g(),
                color.b(),
                color.a()
            ),
            (None, Some(palette)) => format!("sty_font_{font}_{glyph_index}_pal{palette}"),
            (None, None) => format!("sty_font_{font}_{glyph_index}"),
        };
        let texture = ctx.load_texture(name, image, egui::TextureOptions::NEAREST);
        Some(Glyph {
            texture,
            size: egui::vec2(width as f32, height as f32),
            glyph_index,
        })
    }

    /// The pieces of a text line, the glyphs and the egui fallbacks.
    fn layout(&mut self, ctx: &egui::Context, text: &str, style: &TextStyle) -> Vec<Piece> {
        // A recoloured glyph is a texture of its own, so the glyphs are
        // looked up in the colour they are drawn in.
        let recolor = match style.color_mode {
            ColorMode::Multiply => None,
            ColorMode::Recolor => Some(style.color),
        };
        let mut pieces = Vec::with_capacity(text.chars().count());
        for ch in text.chars() {
            // The fonts of the game have upper case letters only, so the
            // text is drawn in upper case when the style asks for it.
            let ch = if style.uppercase {
                crate::sty::font_uppercase(ch)
            } else {
                ch
            };
            // The fonts have no space glyph: the engine advances the pen by
            // a fixed amount instead.
            if ch == ' ' {
                if let Some(advance) = style.space_advance {
                    pieces.push(Piece::Space {
                        width: advance * style.scale,
                    });
                    continue;
                }
            }
            let glyph = self
                .glyph(ctx, style.font, ch, recolor, style.palette)
                .map(|glyph| (glyph.texture.clone(), glyph.size * style.scale));
            match glyph {
                Some((texture, size)) => pieces.push(Piece::Glyph { texture, size }),
                None => {
                    self.log_missing(style.font, ch);
                    let galley = ctx.fonts_mut(|fonts| {
                        fonts.layout_no_wrap(ch.to_string(), style.fallback.clone(), style.color)
                    });
                    pieces.push(Piece::Text { galley });
                }
            }
        }
        pieces
    }

    /// Note a character the font does not have, once.
    ///
    /// The space is missing from every `.sty` font and is expected, so it is
    /// not logged.
    fn log_missing(&mut self, font: usize, ch: char) {
        if ch.is_whitespace() || ch.is_control() || !cfg!(debug_assertions) {
            return;
        }
        if self.logged_missing.insert((font, ch)) {
            eprintln!(
                "gta2: font {font} has no glyph for {ch:?} (U+{:04X}); \
                 the egui fallback draws it",
                ch as u32
            );
        }
    }

    /// The size of a laid out line.
    fn pieces_size(pieces: &[Piece]) -> egui::Vec2 {
        let mut width = 0.0f32;
        let mut height = 0.0f32;
        for piece in pieces {
            match piece {
                Piece::Glyph { size, .. } => {
                    width += size.x;
                    height = height.max(size.y);
                }
                Piece::Text { galley } => {
                    width += galley.size().x;
                    height = height.max(galley.size().y);
                }
                // A space is only an advance: it has no height of its own.
                Piece::Space { width: advance } => width += advance,
            }
        }
        egui::vec2(width, height)
    }

    /// The size of a text line, in screen pixels.
    ///
    /// The height is the height of the tallest piece, so a line with the
    /// infinity sign in the fallback font is as tall as that sign.
    pub fn measure_text(
        &mut self,
        ctx: &egui::Context,
        text: &str,
        style: &TextStyle,
    ) -> egui::Vec2 {
        let pieces = self.layout(ctx, text, style);
        Self::pieces_size(&pieces)
    }

    /// Draw one line of text with the font, and return the rectangle it used.
    ///
    /// Characters the font does not have are drawn with the fallback font of
    /// the style, so the infinity sign of the infinite ammo and any other
    /// missing character still show up.
    pub fn draw_text(
        &mut self,
        painter: &egui::Painter,
        pos: egui::Pos2,
        align: egui::Align2,
        text: &str,
        style: &TextStyle,
    ) -> egui::Rect {
        let ctx = painter.ctx().clone();
        let pieces = self.layout(&ctx, text, style);
        let size = Self::pieces_size(&pieces);
        let line = align.anchor_size(pos, size);

        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        // A recoloured glyph already has the colour of the style baked into
        // its texture, so it is not tinted again.
        let tint = match style.color_mode {
            ColorMode::Multiply => style.color,
            ColorMode::Recolor => egui::Color32::WHITE,
        };
        let mut x = line.left();
        for piece in pieces {
            match piece {
                Piece::Glyph { texture, size } => {
                    // The glyphs of a font have different heights; they sit
                    // on the same baseline, so a short glyph is moved down.
                    let y = line.top() + (line.height() - size.y);
                    let rect = egui::Rect::from_min_size(egui::pos2(x, y), size);
                    painter.image(texture.id(), rect, uv, tint);
                    x += size.x;
                }
                Piece::Text { galley } => {
                    let y = line.top() + (line.height() - galley.size().y).max(0.0);
                    let width = galley.size().x;
                    painter.galley(egui::pos2(x, y), galley, style.color);
                    x += width;
                }
                Piece::Space { width: advance } => x += advance,
            }
        }

        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wil_font() -> StyFont {
        StyFont::from_path(&crate::test_data::data_file("wil.sty")).expect("wil.sty loads")
    }

    fn style(font: usize) -> TextStyle {
        TextStyle::new(font, 1.0, egui::Color32::WHITE, 20.0)
    }

    /// A context with the default egui fonts behind it.
    ///
    /// `egui::__run_test_ui` installs no fonts at all to save time, so the
    /// fallback of a missing character would have no size there.  This
    /// context runs one empty frame, which builds the default fonts.
    fn test_ctx() -> egui::Context {
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        // The pictures of a frame are applied by the renderer; this frame is
        // only run to build the fonts, so its pictures are dropped with it.
        output.textures_delta.clear();
        ctx
    }

    fn test_painter(ctx: &egui::Context) -> egui::Painter {
        ctx.layer_painter(egui::LayerId::background())
    }

    #[test]
    fn the_fonts_of_the_style_file_are_available() {
        let font = wil_font();
        assert_eq!(font.font_count(), 7);
        assert_eq!(font.glyph_count(0), Some(144));
        assert_eq!(font.glyph_count(6), Some(144));
        assert_eq!(font.glyph_count(7), None);
    }

    #[test]
    fn a_glyph_of_the_font_is_not_a_fallback() {
        let ctx = test_ctx();
        let mut font = wil_font();
        assert!(font.has_glyph(&ctx, 6, 'A'));
        assert!(font.has_glyph(&ctx, 6, '!'));
        assert!(font.has_glyph(&ctx, 6, '0'));
    }

    #[test]
    fn the_infinity_sign_falls_back_to_egui() {
        let ctx = test_ctx();
        let mut font = wil_font();
        // The original fonts have no infinity sign: it must fall back.
        assert!(!font.has_glyph(&ctx, 6, '\u{221e}'));
        let size = font.measure_text(&ctx, "\u{221e}", &style(6));
        assert!(size.x > 0.0, "the fallback has a width");
        assert!(size.y > 0.0, "the fallback has a height");
    }

    #[test]
    fn an_empty_glyph_slot_falls_back_to_egui() {
        let ctx = test_ctx();
        let mut font = wil_font();
        // The city style has an empty slot for `#` in font 6; it must be
        // treated as missing, not drawn as a blank.
        assert!(!font.has_glyph(&ctx, 6, '#'));
    }

    #[test]
    fn text_with_glyphs_has_the_width_of_the_glyphs() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let layout = style(6);
        let size = font.measure_text(&ctx, "PLAY", &layout);
        assert!(size.x > 0.0);
        assert!(size.y > 0.0);

        // Every letter of the city menu font is present, so the width is
        // the sum of the four glyphs and there is no fallback in it.
        let letters: f32 = ['P', 'L', 'A', 'Y']
            .into_iter()
            .map(|ch| {
                font.glyph(&ctx, 6, ch, None, None)
                    .expect("the letter is in the font")
                    .size
                    .x
            })
            .sum();
        assert!((size.x - letters).abs() < 0.01);
    }

    #[test]
    fn a_glyph_is_decoded_once_and_cached() {
        let ctx = test_ctx();
        let mut font = wil_font();
        assert!(font.has_glyph(&ctx, 6, 'A'));
        assert_eq!(font.glyphs.len(), 1);
        assert!(font.has_glyph(&ctx, 6, 'A'));
        assert_eq!(font.glyphs.len(), 1);

        // The empty glyph slots are cached as missing, so they are only
        // decoded once as well.
        assert!(!font.has_glyph(&ctx, 6, '#'));
        assert_eq!(font.glyphs.len(), 2);
        assert!(!font.has_glyph(&ctx, 6, '#'));
        assert_eq!(font.glyphs.len(), 2);
    }

    #[test]
    fn the_space_uses_the_fallback_advance() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let no_space = font.measure_text(&ctx, "AB", &style(6)).x;
        let with_space = font.measure_text(&ctx, "A B", &style(6)).x;
        assert!(with_space > no_space);
    }

    /// The fonts of the game have no space glyph, so the engine advances the
    /// pen by a fixed amount.  The advance is a constant of the font and not
    /// the width of the egui fallback, which is far too narrow for the big
    /// font of the menu.
    #[test]
    fn the_space_advance_is_the_width_of_the_font() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let letters = font.measure_text(&ctx, "AB", &style(6)).x;
        let fallback = font.measure_text(&ctx, "A B", &style(6)).x - letters;

        let wide = style(6).with_space_advance(22.0);
        let advance = font.measure_text(&ctx, "A B", &wide).x - letters;
        assert!((advance - 22.0).abs() < 0.01, "the advance is {advance}");
        assert!(
            advance > fallback,
            "the space of the menu font is wider than the egui fallback"
        );
    }

    /// The advance of the space is scaled with the rest of the text.
    #[test]
    fn the_space_advance_is_scaled() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let one = style(6).with_space_advance(22.0);
        let two = {
            let mut style = style(6).with_space_advance(22.0);
            style.scale = 2.0;
            style
        };
        let letters = font.measure_text(&ctx, "AB", &one).x;
        let letters2 = font.measure_text(&ctx, "AB", &two).x;
        let advance = font.measure_text(&ctx, "A B", &one).x - letters;
        let advance2 = font.measure_text(&ctx, "A B", &two).x - letters2;
        assert!((advance2 - advance * 2.0).abs() < 0.01);
    }

    /// The recolour replaces the hue of a glyph and keeps its brightness: the
    /// white body of a glyph becomes the colour of the style and the darker
    /// shadow of the glyph stays a shadow.
    #[test]
    fn the_recolour_keeps_the_brightness() {
        let red = egui::Color32::from_rgb(189, 8, 24);
        // The white body of the glyph becomes the colour of the style.
        assert_eq!(
            StyFont::recolor([255, 255, 255], red),
            [189, 8, 24],
            "the white body is not the colour of the style"
        );
        // The shadow of the glyph stays a shadow: it is darker, but it has
        // the same hue.
        let shadow = StyFont::recolor([163, 7, 7], red);
        assert!(shadow[0] < 189, "the shadow is not darker than the body");
        assert!(
            (shadow[0] as i32 - shadow[1] as i32).abs() > 100,
            "the shadow has the colour of the style: {shadow:?}"
        );
        // A black pixel stays black.
        assert_eq!(StyFont::recolor([0, 0, 0], red), [0, 0, 0]);
    }

    /// A recoloured glyph is a texture of its own, so it is cached under its
    /// own key and the two versions of a glyph can be drawn side by side.
    #[test]
    fn a_recoloured_glyph_is_cached_separately() {
        let ctx = test_ctx();
        let mut font = wil_font();
        assert!(font.has_glyph(&ctx, 6, 'A'));
        assert_eq!(font.glyphs.len(), 1);

        let red = egui::Color32::from_rgb(189, 8, 24);
        assert!(font.glyph(&ctx, 6, 'A', Some(red), None).is_some());
        assert_eq!(font.glyphs.len(), 2);

        // The plain glyph is still cached and still the same one.
        assert!(font.glyph(&ctx, 6, 'A', None, None).is_some());
        assert_eq!(font.glyphs.len(), 2);
    }

    #[test]
    fn the_scale_scales_the_glyphs() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let one = font.measure_text(&ctx, "PLAY", &style(6));
        let mut doubled = style(6);
        doubled.scale = 2.0;
        let two = font.measure_text(&ctx, "PLAY", &doubled);
        assert!((two.x - one.x * 2.0).abs() < 0.01);
        assert!((two.y - one.y * 2.0).abs() < 0.01);
    }

    #[test]
    fn drawing_text_returns_the_used_rectangle() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let layout = style(6);
        let painter = test_painter(&ctx);
        let rect = font.draw_text(
            &painter,
            egui::pos2(10.0, 20.0),
            egui::Align2::LEFT_TOP,
            "PLAY",
            &layout,
        );
        assert!(rect.width() > 0.0);
        assert!(rect.height() > 0.0);
        assert_eq!(rect.min, egui::pos2(10.0, 20.0));

        let centered = font.draw_text(
            &painter,
            egui::pos2(100.0, 100.0),
            egui::Align2::CENTER_CENTER,
            "PLAY",
            &layout,
        );
        assert_eq!(centered.center(), egui::pos2(100.0, 100.0));
    }

    #[test]
    fn a_missing_character_is_drawn_with_the_fallback() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let layout = style(6);
        let painter = test_painter(&ctx);
        let rect = font.draw_text(
            &painter,
            egui::pos2(10.0, 20.0),
            egui::Align2::LEFT_TOP,
            "A\u{221e}B",
            &layout,
        );
        // The line is wider than the two glyphs alone: the infinity sign
        // takes its width from the fallback.
        let ab = font.measure_text(&ctx, "AB", &layout).x;
        assert!(rect.width() > ab);
    }

    /// The menu font has the accented characters in upper case only.
    #[test]
    fn the_accented_characters_are_in_the_font() {
        let ctx = test_ctx();
        let mut font = wil_font();
        // The upper case characters of the character set are in the font...
        assert!(font.has_glyph(&ctx, 6, 'Ö'));
        assert!(font.has_glyph(&ctx, 6, 'Ü'));
        assert!(font.has_glyph(&ctx, 6, 'Â'));
        // ... the lower case ones are not: the menu font is upper case.
        assert!(!font.has_glyph(&ctx, 6, 'ö'));
        assert!(!font.has_glyph(&ctx, 6, 'é'));
    }

    /// The text is drawn in upper case when the style asks for it, so a
    /// label of the menu keeps the look of the original game.
    #[test]
    fn the_text_can_be_drawn_in_upper_case() {
        let ctx = test_ctx();
        let mut font = wil_font();
        let lower = style(6);
        let upper = style(6).with_uppercase(true);

        // The lower case letters are not in the menu font, so they are
        // drawn with the fallback...
        assert!(!font.has_glyph(&ctx, 6, 'a'));
        let lower_size = font.measure_text(&ctx, "play", &lower);
        // ... and the upper case text is drawn with the glyphs of the font.
        let upper_size = font.measure_text(&ctx, "play", &upper);
        let capitals = font.measure_text(&ctx, "PLAY", &lower);
        assert!((upper_size.x - capitals.x).abs() < 0.01);
        assert!(
            upper_size.y > lower_size.y,
            "the glyphs are taller than the fallback"
        );
    }

    /// The font of the front end style file the menus of the original game
    /// are drawn with.
    fn fstyle_font() -> StyFont {
        StyFont::from_path(&crate::test_data::data_file("fstyle.sty")).expect("fstyle.sty loads")
    }

    /// The advance of a space is the width of the sprite of glyph 77, which
    /// the engine reads from the style file.
    ///
    /// The value is 13 pixels for the menu font of the front end and 25
    /// pixels for font 6 of the city styles.
    #[test]
    fn the_space_advance_is_the_width_of_glyph_77() {
        let font = fstyle_font();
        assert_eq!(font.space_advance(4), Some(13.0));
        assert_eq!(font.space_advance(5), Some(13.0));

        let font = wil_font();
        assert_eq!(font.space_advance(6), Some(25.0));

        // A font that is not in the file has no advance.
        assert_eq!(font.space_advance(99), None);
    }

    /// The height of a line of text is the height of the glyph of `A`.
    #[test]
    fn the_line_height_is_the_height_of_the_a() {
        let font = fstyle_font();
        assert_eq!(font.line_height(4), Some(22.0));
        assert_eq!(font.line_height(5), Some(22.0));

        let font = wil_font();
        assert_eq!(font.line_height(6), Some(42.0));
    }

    /// The front end style file holds a white font and a red one with the
    /// very same glyphs, and the engine draws the selected entry of a menu
    /// with the red one.
    ///
    /// (Reverse engineered from `gta2.exe`: the renderer swaps the font for
    /// the selected entry at `0x457d8f`.)
    #[test]
    fn the_red_font_has_the_same_glyphs_as_the_white_one() {
        let ctx = test_ctx();
        let mut font = fstyle_font();

        for ch in ['A', 'P', 'L', 'O', 'Y', '0', '!', '<', '>'] {
            let (white_size, white_index) = {
                let glyph = font
                    .glyph(&ctx, 4, ch, None, None)
                    .expect("the white font has the glyph");
                (glyph.size, glyph.glyph_index())
            };
            let (red_size, red_index) = {
                let glyph = font
                    .glyph(&ctx, 5, ch, None, None)
                    .expect("the red font has the glyph");
                (glyph.size, glyph.glyph_index())
            };
            assert_eq!(white_size, red_size, "the glyphs of {ch:?} differ in size");

            // The white font draws a white body...
            let body = brightest_body(&font, 4, white_index);
            assert_eq!(body, [255, 255, 255], "the body of {ch:?} is not white");

            // ... and the red font the same glyph in red.
            let body = brightest_body(&font, 5, red_index);
            assert_eq!(body, [255, 16, 0], "the body of {ch:?} is not red");
        }
    }

    /// The brightest colour of a glyph, ignoring the transparent pixels.
    fn brightest_body(font: &StyFont, font_id: usize, glyph: usize) -> [u8; 3] {
        font.sty
            .parse_font_glyph(&font.pal, font_id, glyph)
            .expect("the glyph decodes")
            .pixels
            .chunks_exact(4)
            .filter(|pixel| pixel[3] != 0)
            .max_by_key(|pixel| pixel[0].max(pixel[1]).max(pixel[2]))
            .map(|pixel| [pixel[0], pixel[1], pixel[2]])
            .expect("the glyph has pixels")
    }

    /// The colour most of the pixels of a glyph have - the body of the
    /// letter, as opposed to its shadow.
    fn dominant_body(font: &StyFont, font_id: usize, glyph: usize) -> [u8; 3] {
        dominant_body_with_palette(font, font_id, glyph, None)
    }

    /// The same, but with another physical palette.
    fn dominant_body_with_palette(
        font: &StyFont,
        font_id: usize,
        glyph: usize,
        palette: Option<u16>,
    ) -> [u8; 3] {
        let sprite = match palette {
            Some(palette) => font
                .sty
                .parse_font_glyph_with_palette(&font.pal, font_id, glyph, palette),
            None => font.sty.parse_font_glyph(&font.pal, font_id, glyph),
        };
        let pixels = sprite.expect("the glyph decodes").pixels;
        let mut counts: std::collections::HashMap<[u8; 3], usize> =
            std::collections::HashMap::new();
        for pixel in pixels.chunks_exact(4) {
            if pixel[3] != 0 {
                *counts.entry([pixel[0], pixel[1], pixel[2]]).or_default() += 1;
            }
        }
        counts
            .into_iter()
            .max_by_key(|(_, count)| *count)
            .map(|(colour, _)| colour)
            .expect("the glyph has pixels")
    }

    /// The roll of the credits is drawn with one font of the front end style
    /// file; the colour of a line is the palette the font is drawn with.
    ///
    /// The style file holds a set of palettes for the roll that no sprite of
    /// the file uses: one for every colour of the roll.
    #[test]
    fn the_credits_font_has_a_palette_for_every_colour() {
        let font = fstyle_font();
        // The body of the `A` of the font of the roll is white with a red
        // shadow - the palette of the font itself.
        assert_eq!(dominant_body(&font, 9, 32), [243, 243, 243], "not white");

        // The palettes of the roll: the body of the letter takes the colour
        // of the palette.
        for (palette, colour) in [
            (24u16, [59u8, 167, 247]),
            (25, [183, 35, 35]),
            (26, [255, 255, 255]),
            (27, [0, 230, 218]),
            (28, [7, 230, 0]),
        ] {
            let body = dominant_body_with_palette(&font, 9, 32, Some(palette));
            assert_eq!(
                body, colour,
                "the palette {palette} is not the colour of the roll"
            );
        }
    }

    /// The font of the roll is 18 pixels tall and advances a space by 11
    /// pixels.
    #[test]
    fn the_credits_font_has_its_metrics() {
        let font = fstyle_font();
        assert_eq!(font.space_advance(9), Some(11.0));
        assert_eq!(font.line_height(9), Some(18.0));
    }

    /// The yellow font of the original game is a different face without any
    /// digits, so it is not used for the credits.
    #[test]
    fn the_yellow_font_is_not_used_for_the_credits() {
        let font = fstyle_font();
        assert_eq!(dominant_body(&font, 0, 32), [255, 247, 0], "not yellow");
    }
}
