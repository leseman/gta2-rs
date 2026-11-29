//! Where the game data lives.
//!
//! The game is started from a directory that may or may not be the install
//! itself, so the install has to be found first.  The probe looks at the
//! directory the game was started in and at the two names the original's
//! Windows installer used for its shortcuts.

use std::path::{Path, PathBuf};

/// The names the original installer used for the game's install directory.
const INSTALL_DIR_NAMES: [&str; 2] = ["GTA2", "GTA 2"];

/// Find the directory that holds the game data.
///
/// The candidates are `base` itself and `base/GTA2` and `base/GTA 2`; the
/// first one that has a `data/` directory wins.  If none of them does, `base`
/// is used, so that the caller can report a sensible path in its error
/// message.
pub fn probe_game_root(base: &Path) -> PathBuf {
    if base.join("data").is_dir() {
        return base.to_path_buf();
    }
    for name in INSTALL_DIR_NAMES {
        let candidate = base.join(name);
        if candidate.join("data").is_dir() {
            return candidate;
        }
    }
    base.to_path_buf()
}
