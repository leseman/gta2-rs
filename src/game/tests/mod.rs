//! The tests of the game binary.
//!
//! The tests are split into files by topic, so that no file grows too
//! large:
//!
//! * `common.rs` - the helpers the test files share: the app of the tests,
//!   the frames of the tests and the files of the temporary folders.
//! * `frontend.rs` - the front end: the menus, the screens and the pictures
//!   of the original.
//! * `intro.rs` - the intro movies and the credits of the original.
//! * `settings.rs` - the settings of the game and the options of the menus.
//! * `radio.rs` - the radio of the cars and the music of the game.
//! * `audio.rs` - the sound of the game and the files of the install.
//! * `cheats.rs` - the cheat codes of the game.
//! * `save.rs` - the saves of the game and the scripts of the levels.

mod audio;
mod cheats;
mod common;
mod frontend;
mod intro;
mod radio;
mod save;
mod settings;

// The helpers that the other modules of the game use.
pub(in crate::game) use common::game_root;
pub(in crate::game) use common::Frame;
