//! The GTA2 game: the front end, the running game and the music.
//!
//! Implements the original game's front-end menu flow:
//!   * Main menu (vertical list): PLAYER / RESUME SAVED STATUS /
//!     VIEW HIGH SCORES / START PLAY IN AREA (areas 1..=3, with BONUS STAGE
//!     A..=I underneath)
//!   * PLAYER: left/right arrows scroll between save slots; Enter starts
//!     name editing (underscore cursor); Delete deletes the player
//!   * VIEW HIGH SCORES: shows top scores per area
//!   * START PLAY IN AREA: left/right scroll between areas; Enter starts
//!   * Enter name screen: text input with underscore cursor
//!
//! Player save slots live in `game_root/player/plyslot<N>.dat` (126 bytes each).
//! Format: bytes 0..15 = UTF-16LE player name (8 chars max, null-terminated),
//! byte 18..19 = u16 flag, rest unused.
//!
//! High scores live in `game_root/player/hiscores.hsc`:
//! UTF-16LE name (8 chars) + u32 score, repeated.
//!
//! Settings reload: SIGUSR1 from the manager re-reads gta2.toml + GXT.
//!
//! The manager passes `--settings <gta2.toml>` and `--game-root <dir>`.
//!
//! The game is split into the subsystems below: the app itself and the
//! input plumbing ([`app`]), the data the screens work with ([`state`]),
//! the front end ([`menu`]), the running game ([`gameplay`]), the cheat
//! codes ([`cheats`]), the music, the radio and the movie ([`audio`]).

mod app;
mod area_map;
mod audio;
mod cheats;
mod credits;
mod find_game;
mod frontend;
mod frontend_tga;
mod gameplay;
mod icon;
mod menu;
mod menu_font;
mod mixer;
mod paths;
mod sfx;
mod sfx_names;
mod state;

// The imports the submodules share.  They are re-exported so that a
// submodule's `use super::*;` picks them up.
pub(in crate::game) use crate::map::*;
pub(in crate::game) use crate::radio::RadioPlayer;
pub(in crate::game) use crate::renderer::{MapRenderer, PlayerInput, PlayerSprites, WeaponSound};
pub(in crate::game) use crate::save;
pub(in crate::game) use crate::scr::{ScrCar, ScrFile, ScrObject};
pub(in crate::game) use crate::sty::{SpritePalette, StyFile};
pub(in crate::game) use crate::sty_font::StyFont;
pub(in crate::game) use eframe::egui;
pub(in crate::game) use signal_hook::flag;
pub(in crate::game) use std::collections::HashMap;
pub(in crate::game) use std::io::Read;
pub(in crate::game) use std::path::{Path, PathBuf};
pub(in crate::game) use std::process::{Child, Command, Stdio};
pub(in crate::game) use std::sync::atomic::{AtomicBool, Ordering};
pub(in crate::game) use std::sync::Arc;
pub(in crate::game) use std::time::Instant;

// The submodules call each other's functions, so their items are
// re-exported here for the same reason.  The app's own `GameApp` is
// re-exported publicly below and shadows the copy in the glob.
#[allow(unused_imports)]
pub(in crate::game) use self::app::*;
#[allow(unused_imports)]
pub(in crate::game) use self::area_map::*;
#[allow(unused_imports)]
pub(in crate::game) use self::audio::*;
#[allow(unused_imports)]
pub(in crate::game) use self::cheats::*;
#[allow(unused_imports)]
pub(in crate::game) use self::find_game::*;
#[allow(unused_imports)]
pub(in crate::game) use self::frontend::*;
#[allow(unused_imports)]
pub(in crate::game) use self::frontend_tga::*;
#[allow(unused_imports)]
pub(in crate::game) use self::gameplay::*;
#[allow(unused_imports)]
pub(in crate::game) use self::menu::*;
#[allow(unused_imports)]
pub(in crate::game) use self::menu_font::*;
#[allow(unused_imports)]
pub(in crate::game) use self::mixer::*;

#[allow(unused_imports)]
pub(in crate::game) use self::paths::*;
#[allow(unused_imports)]
pub(in crate::game) use self::sfx::*;
#[allow(unused_imports)]
pub(in crate::game) use self::sfx_names::*;
#[allow(unused_imports)]
pub(in crate::game) use self::state::*;

/// The game app: the state, the menus and the running game.
pub use self::app::GameApp;

/// Find the directory that holds the game data.
///
/// See [`paths::probe_game_root`].
pub use self::paths::probe_game_root;

/// Find the game data of the rebuild.
///
/// The data of the original game is not part of this repository; the game
/// looks for it in the environment, in the settings file and in the usual
/// install directories.  See [`paths::resolve_game_root`].
pub use self::paths::resolve_game_root;

/// The icon of the window and of the dock.
///
/// See [`icon::app_icon`].
pub use self::icon::app_icon;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod preview;
