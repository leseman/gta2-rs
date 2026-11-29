//! The fonts of the game.
//!
//! The game uses the font of the original game (`MicrogrammaD-Bold.ttf`).
//! The font does not have every character of the game - the infinity sign
//! of the infinite ammo, for example - so the default egui fonts are kept
//! as the fallback behind it.

use super::*;

/// The name of the game's own font in the egui font definitions.
pub(super) const GAME_FONT: &str = "microgramma";

/// The file name of the game's font.
pub(super) const FONT_FILE: &str = "MicrogrammaD-Bold.ttf";

/// The fonts behind the game's own font: the characters the game font does
/// not have are drawn with them.
///
/// The default egui fonts are used - they are part of the binary already
/// and they have the infinity sign (U+221E) the game font is missing.
pub(super) const FALLBACK_FONTS: &[&str] =
    &["Ubuntu-Light", "NotoEmoji-Regular", "emoji-icon-font"];

/// Load the font of the game.
///
/// The font is looked for next to the executable, in the `gta2-rs`
/// directory and in the working directory.  Returns the egui font
/// definitions with the font registered as "microgramma".
pub fn load_font() -> Option<egui::FontDefinitions> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let candidates: Vec<PathBuf> = vec![
        exe_dir.join(FONT_FILE),
        exe_dir.join("gta2-rs").join(FONT_FILE),
        PathBuf::from(FONT_FILE),
        PathBuf::from("gta2-rs").join(FONT_FILE),
    ];

    for path in &candidates {
        if path.exists() {
            if let Ok(font_bytes) = std::fs::read(path) {
                eprintln!("gta2: loaded font from {}", path.display());
                return Some(font_definitions(font_bytes));
            }
        }
    }
    None
}

/// The egui font definitions with the game font and the fallbacks behind it.
pub(super) fn font_definitions(font_bytes: Vec<u8>) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        GAME_FONT.to_string(),
        Arc::new(egui::FontData::from_owned(font_bytes)),
    );
    // The game font first, the fallbacks behind it: egui takes the glyph of
    // a character from the first font of the family that has it.
    fonts.families.insert(
        egui::FontFamily::Proportional,
        std::iter::once(GAME_FONT.to_string())
            .chain(FALLBACK_FONTS.iter().map(|name| name.to_string()))
            .collect(),
    );
    fonts
}
