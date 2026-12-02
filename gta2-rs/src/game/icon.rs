//! The icon of the window and of the dock.
//!
//! The original game of 1999 showed the artwork of the GTA2 box on its
//! window; the rebuild uses the same artwork (`icon.png` in the root of the
//! crate).
//!
//! The artwork is baked into the binary, so the icon is there no matter
//! where the game is started from.

use super::*;

/// The artwork of the icon: a PNG file with the icon of the GTA2 box.
const ICON_PNG: &[u8] = include_bytes!("../../icon.png");

/// The icon of the window and of the dock.
///
/// Returns `None` when the artwork cannot be decoded; the game then starts
/// with the default icon of egui.
pub fn app_icon() -> Option<egui::IconData> {
    match eframe::icon_data::from_png_bytes(ICON_PNG) {
        Ok(icon) => Some(icon),
        Err(e) => {
            eprintln!("gta2: no window icon ({e})");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The icon of the window is the artwork of the GTA2 box: a square PNG
    /// of 1024 pixels with an alpha channel.
    #[test]
    fn the_window_icon_is_the_artwork_of_the_box() {
        let icon = app_icon().expect("the icon decodes");
        assert_eq!(icon.width, 1024);
        assert_eq!(icon.height, 1024);
        assert_eq!(icon.rgba.len(), 1024 * 1024 * 4);
        // The corners of the artwork are transparent, so the icon does not
        // have a square background.
        assert_eq!(icon.rgba[3], 0, "the top left corner is not transparent");
    }
}
