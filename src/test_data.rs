//! The game data for the tests.
//!
//! The data of the original game is not part of this repository - it is
//! copyrighted and cannot be published - so the tests have to be pointed at
//! an install of the game.  The game finds it the same way the game itself
//! does: the `GTA2_GAME_ROOT` environment variable, the `game_root` key of
//! the settings file, the directory of the repository and the usual install
//! directories.
//!
//! ```text
//! GTA2_GAME_ROOT=~/Documents/GTA2 cargo test
//! ```

use std::path::PathBuf;

/// The directory with the data of the original game.
pub(crate) fn game_root() -> PathBuf {
    crate::game::resolve_game_root(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")),
        std::path::Path::new("gta2.toml"),
    )
}

/// The `data` directory of the game.
pub(crate) fn data_dir() -> PathBuf {
    game_root().join("data")
}

/// A file of the game data, by its name in the `data` directory.
pub(crate) fn data_file(name: &str) -> PathBuf {
    data_dir().join(name)
}
