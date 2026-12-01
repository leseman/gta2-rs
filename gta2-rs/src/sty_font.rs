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
}

/// How to draw a piece of text with a `.sty` font.
#[derive(Clone, Debug)]
pub struct TextStyle {
    /// The font of the style file ([`crate::sty::StyFile::fonts`]).
    pub font: usize,
    /// Scale of the glyphs (1.0 draws them at their original size).
    pub scale: f32,
    /// The colour the glyphs are multiplied by.
    ///
    /// The glyphs keep the palette colours of the original game, so `WHITE`
    /// draws them as they are; any other colour darkens them towards it.
    pub color: egui::Color32,
    /// The egui font of the characters the `.sty` font does not have.
    ///
    /// It also gives the width of the space: the original fonts have no
    /// space glyph.  Set its size to the height of the `.sty` glyphs, so the
    /// spaces and the fallback characters match the font.
    pub fallback: egui::FontId,
    /// Draw the text in upper case.
    ///
    /// The menu fonts of the game have upper case letters only, so the
    /// lower case of a label is drawn with the upper case glyph.
    pub uppercase: bool,
}

impl TextStyle {
    /// A style for a `.sty` font with an egui fallback of `fallback_size`.
    pub fn new(font: usize, scale: f32, color: egui::Color32, fallback_size: f32) -> Self {
        Self {
            font,
            scale,
            color,
            fallback: egui::FontId::proportional(fallback_size),
            uppercase: false,
        }
    }

    /// Draw the text in upper case.
    pub fn with_uppercase(mut self, uppercase: bool) -> Self {
        self.uppercase = uppercase;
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
}

/// The glyphs of one `.sty` style file, cached as textures.
pub struct StyFont {
    sty: StyFile,
    pal: Option<PaletteData>,
    /// `(font, glyph)` -> the glyph, or `None` when the glyph is empty.
    glyphs: HashMap<(usize, usize), Option<Glyph>>,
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

    /// Does the font have a glyph for the character?
    ///
    /// The empty glyph slots of the fonts - the ones with a width and a
    /// height but no pixels - count as missing, so they fall back to egui
    /// like the characters outside the font.
    pub fn has_glyph(&mut self, ctx: &egui::Context, font: usize, ch: char) -> bool {
        self.glyph(ctx, font, ch).is_some()
    }

    /// The glyph of a character, decoded and cached on first use.
    fn glyph(&mut self, ctx: &egui::Context, font: usize, ch: char) -> Option<&Glyph> {
        let glyph_index = self.sty.font_char_glyph(font, ch)?;
        let key = (font, glyph_index);
        if !self.glyphs.contains_key(&key) {
            let glyph = self.decode_glyph(ctx, font, glyph_index);
            self.glyphs.insert(key, glyph);
        }
        self.glyphs.get(&key).and_then(|glyph| glyph.as_ref())
    }

    /// Decode one glyph and upload it as a texture.
    fn decode_glyph(&self, ctx: &egui::Context, font: usize, glyph_index: usize) -> Option<Glyph> {
        let sprite = self.sty.parse_font_glyph(&self.pal, font, glyph_index)?;
        if sprite.width == 0 || sprite.height == 0 {
            return None;
        }
        // A glyph slot can be a placeholder with no pixels at all; treat it
        // as missing so the fallback draws a real character instead.
        if !sprite.pixels.chunks_exact(4).any(|pixel| pixel[3] != 0) {
            return None;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [sprite.width as usize, sprite.height as usize],
            &sprite.pixels,
        );
        let name = format!("sty_font_{font}_{glyph_index}");
        let texture = ctx.load_texture(name, image, egui::TextureOptions::NEAREST);
        Some(Glyph {
            texture,
            size: egui::vec2(sprite.width as f32, sprite.height as f32),
        })
    }

    /// The pieces of a text line, the glyphs and the egui fallbacks.
    fn layout(&mut self, ctx: &egui::Context, text: &str, style: &TextStyle) -> Vec<Piece> {
        let mut pieces = Vec::with_capacity(text.chars().count());
        for ch in text.chars() {
            // The fonts of the game have upper case letters only, so the
            // text is drawn in upper case when the style asks for it.
            let ch = if style.uppercase {
                crate::sty::font_uppercase(ch)
            } else {
                ch
            };
            let glyph = self
                .glyph(ctx, style.font, ch)
                .map(|glyph| (glyph.texture.clone(), glyph.size * style.scale));
            match glyph {
                Some((texture, size)) => pieces.push(Piece::Glyph { texture, size }),
                None => {
                    self.log_missing(style.font, ch);
                    let galley = ctx.fonts(|fonts| {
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
        let mut x = line.left();
        for piece in pieces {
            match piece {
                Piece::Glyph { texture, size } => {
                    // The glyphs of a font have different heights; they sit
                    // on the same baseline, so a short glyph is moved down.
                    let y = line.top() + (line.height() - size.y);
                    let rect = egui::Rect::from_min_size(egui::pos2(x, y), size);
                    painter.image(texture.id(), rect, uv, style.color);
                    x += size.x;
                }
                Piece::Text { galley } => {
                    let y = line.top() + (line.height() - galley.size().y).max(0.0);
                    let width = galley.size().x;
                    painter.galley(egui::pos2(x, y), galley, style.color);
                    x += width;
                }
            }
        }

        line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wil_font() -> StyFont {
        StyFont::from_path(Path::new("../data/wil.sty")).expect("wil.sty loads")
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
        let _ = ctx.run(egui::RawInput::default(), |_| {});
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
                font.glyph(&ctx, 6, ch)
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
}
