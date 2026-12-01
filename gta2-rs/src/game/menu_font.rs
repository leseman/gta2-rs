//! The bitmap font of the front end menus.
//!
//! The menus of the original game are drawn with the big white font of the
//! style file of the city - font 6 of `wil.sty`, `ste.sty` and `bil.sty`,
//! which hold the very same glyphs.  The selected entry of a menu is drawn
//! in red.

use super::*;
use crate::sty_font::{ColorMode, StyFont, TextStyle};

/// The font of the style file the menus are drawn with.
pub(super) const MENU_FONT: usize = 6;

/// The height of a line of the menu font, in the pixels of the unscaled font.
///
/// Every glyph of the font is this tall: the box of a glyph includes the
/// shadow underneath the letters.
pub(super) const MENU_FONT_HEIGHT: f32 = 42.0;

/// The width of a space of the menu font, in the pixels of the unscaled font.
///
/// The fonts have no space glyph, so the engine advances the pen by a fixed
/// amount instead.  This is the width the community font generator uses for
/// this font (it calls it `pcwide`); the widths it lists for the other
/// characters are the widths of the sprite data of the style file.
pub(super) const MENU_SPACE_ADVANCE: f32 = 22.0;

/// The red of the selected entry of a menu.
///
/// It is the red of the "2" of the GTA2 logo of the original game
/// (`data/frontend/old 1.tga`).
pub(super) const MENU_SELECTED_COLOR: egui::Color32 = egui::Color32::from_rgb(189, 8, 24);

/// The colour of an entry that cannot be chosen.
pub(super) const MENU_DISABLED_COLOR: egui::Color32 = egui::Color32::from_gray(120);

/// The space above the title of a menu.
pub(super) const MENU_TOP_SPACE: f32 = 40.0;

/// The space between the title of a menu and its first entry.
pub(super) const MENU_TITLE_SPACE: f32 = 28.0;

/// The space between two entries of a menu.
pub(super) const MENU_ENTRY_SPACING: f32 = 8.0;

/// The space below the last entry of a menu.
pub(super) const MENU_BOTTOM_SPACE: f32 = 40.0;

/// The smallest size the menu font is scaled down to.
pub(super) const MENU_MIN_FONT_SCALE: f32 = 0.5;

/// The space a question of a dialog takes, with the space below it.
///
/// The question of a dialog is plain egui text: a whole sentence does not
/// fit into the width of the window in the font of the game.
pub(super) const MENU_QUESTION_SPACE: f32 = 24.0;

/// The style of a piece of menu text.
///
/// The menus of the game are written in upper case, and the selected entry
/// is red: the white body of a glyph becomes red and the red shadow of the
/// glyph stays a shadow.
pub(super) fn menu_text_style(scale: f32, selected: bool, enabled: bool) -> TextStyle {
    let color = if !enabled {
        MENU_DISABLED_COLOR
    } else if selected {
        MENU_SELECTED_COLOR
    } else {
        egui::Color32::WHITE
    };
    TextStyle::new(MENU_FONT, scale, color, MENU_FONT_HEIGHT * scale)
        .with_uppercase(true)
        .with_color_mode(if selected {
            ColorMode::Recolor
        } else {
            ColorMode::Multiply
        })
        .with_space_advance(MENU_SPACE_ADVANCE)
}

/// Load the menu font of the style file of a city.
///
/// The style files of the three cities hold the same fonts, so the font of
/// the menu does not change with the city.
pub(super) fn load_menu_font(game_root: &Path, style: &str) -> Option<StyFont> {
    let path = data_file(game_root, &format!("{style}.sty"));
    match StyFont::from_path(&path) {
        Ok(font) => Some(font),
        Err(e) => {
            eprintln!("gta2: no menu font ({e}); the menus fall back to the egui font");
            None
        }
    }
}
