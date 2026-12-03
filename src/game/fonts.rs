//! The fonts of the game.
//!
//! The game uses the font of the original game (`MicrogrammaD-Bold.ttf`).
//! The font does not have every character of the game - the infinity sign
//! of the infinite ammo, for example - so the default egui fonts are kept
//! as the fallback behind it.
//!
//! The font file is not part of this repository (it is not ours to publish),
//! so it is looked for in the game data and next to the executable.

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

/// The places the font of the game is looked for.
fn font_candidates(game_root: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![game_root.join(FONT_FILE)];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(FONT_FILE));
        }
    }
    candidates.push(PathBuf::from(FONT_FILE));
    candidates
}

/// Load the font of the game.
///
/// The font is looked for in the game data, next to the executable and in
/// the working directory.  Returns the egui font definitions with the font
/// registered as "microgramma".
pub fn load_font(game_root: &Path) -> Option<egui::FontDefinitions> {
    let path = font_path(game_root)?;
    let font_bytes = std::fs::read(&path).ok()?;
    eprintln!("gta2: loaded font from {}", path.display());
    Some(font_definitions(font_bytes))
}

/// The font file of the game, if it is there.
pub(super) fn font_path(game_root: &Path) -> Option<PathBuf> {
    font_candidates(game_root)
        .into_iter()
        .find(|path| path.is_file())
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
