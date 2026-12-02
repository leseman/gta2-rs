//! The bitmap font of the front end menus.
//!
//! The menus of the original game are drawn with the big white font of the
//! frontend style file - font 4 of `fstyle.sty` - and the selected entry of a
//! menu is drawn with **font 5** of the same file, which holds the very same
//! glyphs in red.
//!
//! This is how the original engine does it: the frontend style file
//! `data\fstyle.sty` is loaded at start-up, and the engine keeps two font
//! numbers for the menus - the white one and the red one.  When it draws a
//! menu entry it compares the entry with the selected index of the page and
//! draws the entry with the red font if they match.  There is no recolouring
//! at run time: the text is always drawn with the colours of the palette of
//! the font.
//!
//! (Reverse engineered from `gta2.exe`: the frontend style file is loaded at
//! `0x456bc7`, the loader writes the two font numbers at `0x4bfcf7` and
//! `0x4bfd00`, and the renderer of the menu pages swaps the font for the
//! selected entry at `0x457d8f`.)

use super::*;
use crate::sty_font::{ColorMode, StyFont, TextStyle};

/// The white font of the frontend style file the menus are drawn with.
pub(super) const MENU_FONT: usize = 4;

/// The red font of the frontend style file.
///
/// It holds the same glyphs as [`MENU_FONT`], but in red, and the engine draws
/// the selected entry of a menu with it.
pub(super) const MENU_SELECTED_FONT: usize = 5;

/// The style file of the front end.
///
/// The original game loads `data\fstyle.sty` for the menus of the front end;
/// the style file of the city (`wil.sty`, `ste.sty`, `bil.sty`) holds the
/// fonts of the city itself, not the ones of the menus.
pub(super) const MENU_STYLE_FILE: &str = "fstyle.sty";

/// The white font of the credits roll.
///
/// The credits of the original game are drawn with three fonts of the front
/// end style file: the white one for the text, the blue one for the names of
/// the team and the red one for the headings of the sections.
pub(super) const CREDITS_FONT: usize = 13;

/// The blue font of the credits roll - the names of the team.
pub(super) const CREDITS_NAME_FONT: usize = 11;

/// The red font of the credits roll - the headings of the sections.
pub(super) const CREDITS_HEADING_FONT: usize = 12;

/// The height of a line of the menu font, in the pixels of the unscaled font.
///
/// This is the fallback for when the style file is missing; the real value is
/// read from the style file (see [`StyFont::line_height`]).
pub(super) const MENU_FONT_HEIGHT: f32 = 22.0;

/// The width of a space of the menu font, in the pixels of the unscaled font.
///
/// This is the fallback for when the style file is missing; the real value is
/// read from the style file (see [`StyFont::space_advance`]).
pub(super) const MENU_SPACE_ADVANCE: f32 = 13.0;

/// The colour of an entry that cannot be chosen.
pub(super) const MENU_DISABLED_COLOR: egui::Color32 = egui::Color32::from_gray(120);

/// The red of the selected entry, for the egui fallback only.
///
/// With the style file the selected entry is drawn with the red font of the
/// file (font 5), which carries its own red.  This is the red of that font,
/// used when the style file is missing and the menu falls back to egui.
pub(super) const MENU_SELECTED_COLOR: egui::Color32 = egui::Color32::from_rgb(255, 16, 0);

/// The space above the title of a menu.
pub(super) const MENU_TOP_SPACE: f32 = 40.0;

/// The space between the title of a menu and its first entry.
pub(super) const MENU_TITLE_SPACE: f32 = 28.0;

/// The space between two entries of a menu.
pub(super) const MENU_ENTRY_SPACING: f32 = 8.0;

/// The space below the last entry of a menu.
pub(super) const MENU_BOTTOM_SPACE: f32 = 40.0;

/// The margin on both sides of the menu text.
///
/// The longest label of a menu is scaled down until it fits between the
/// margins, so it does not touch the edge of the window.
pub(super) const MENU_SIDE_MARGIN: f32 = 12.0;

/// The smallest size the menu font is scaled down to.
pub(super) const MENU_MIN_FONT_SCALE: f32 = 0.5;

/// The space a question of a dialog takes, with the space below it.
///
/// The question of a dialog is plain egui text: a whole sentence does not
/// fit into the width of the window in the font of the game.
pub(super) const MENU_QUESTION_SPACE: f32 = 24.0;

/// The style of a piece of menu text.
///
/// The menus of the game are written in upper case, and the selected entry is
/// drawn with the red font of the style file instead of the white one.
pub(super) fn menu_text_style(scale: f32, selected: bool, enabled: bool) -> TextStyle {
    let font = if selected {
        MENU_SELECTED_FONT
    } else {
        MENU_FONT
    };
    let color = if enabled {
        egui::Color32::WHITE
    } else {
        MENU_DISABLED_COLOR
    };
    TextStyle::new(font, scale, color, MENU_FONT_HEIGHT * scale)
        .with_uppercase(true)
        .with_color_mode(ColorMode::Multiply)
        .with_space_advance(MENU_SPACE_ADVANCE)
}

/// Load the menu font of the front end style file.
///
/// The original game always draws its menus with `data\fstyle.sty`, no matter
/// which city is loaded.
pub(super) fn load_menu_font(game_root: &Path) -> Option<StyFont> {
    let path = data_file(game_root, MENU_STYLE_FILE);
    match StyFont::from_path(&path) {
        Ok(font) => Some(font),
        Err(e) => {
            eprintln!("gta2: no menu font ({e}); the menus fall back to the egui font");
            None
        }
    }
}
