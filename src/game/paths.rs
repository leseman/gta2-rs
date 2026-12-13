//! Where the game data lives.
//!
//! The game is started from a directory that may or may not be the install
//! itself, so the install has to be found first.  The probe looks at the
//! directory the game was started in and at the two names the original's
//! Windows installer used for its shortcuts.
//!
//! The data of the original game is **not** part of this repository - it is
//! copyrighted and cannot be published - so the rebuild looks for it in
//! several places.  The first one that has a `data/` directory wins:
//!
//! 1. the `GTA2_GAME_ROOT` environment variable,
//! 2. the `game_root` key of the settings file (`gta2.toml`),
//! 3. the directory the game was started in,
//! 4. `~/Documents/GTA2`, `~/Games/GTA2` and `~/GTA2`, the places the
//!    original game is usually installed in.

use super::*;

/// The names the original installer used for the game's install directory.
const INSTALL_DIR_NAMES: [&str; 2] = ["GTA2", "GTA 2"];

/// The environment variable that points at the game data.
pub const GAME_ROOT_ENV: &str = "GTA2_GAME_ROOT";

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

/// Find the game data of the rebuild.
///
/// See the module documentation for the order of the places that are
/// looked at.  `base` is the directory the game was started in and
/// `settings_path` is the settings file, which may name the install
/// itself.
pub fn resolve_game_root(base: &Path, settings_path: &Path) -> PathBuf {
    // The environment variable wins over everything else: it is the way to
    // point the game at an install that is somewhere else.
    let env_root = std::env::var_os(GAME_ROOT_ENV).map(PathBuf::from);
    resolve_game_root_with(base, settings_path, env_root)
}

/// Find the game data of the rebuild, with the environment variable given
/// by the caller.
///
/// The environment variable is a parameter so that the tests of the order of
/// the places do not depend on the environment of the shell that runs them.
fn resolve_game_root_with(base: &Path, settings_path: &Path, env_root: Option<PathBuf>) -> PathBuf {
    if let Some(root) = env_root {
        if root.join("data").is_dir() {
            return root;
        }
    }
    // The settings file may name the install.
    if let Some(root) = game_root_from_settings(settings_path) {
        if root.join("data").is_dir() {
            return root;
        }
    }
    // The directory the game was started in.
    let local = probe_game_root(base);
    if local.join("data").is_dir() {
        return local;
    }
    // The usual install directories of the original game.
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for name in INSTALL_DIR_NAMES {
            for candidate in [
                home.join("Documents").join(name),
                home.join("Games").join(name),
                home.join(name),
            ] {
                if candidate.join("data").is_dir() {
                    return candidate;
                }
            }
        }
    }
    local
}

/// The install named in the settings file.
fn game_root_from_settings(settings_path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(settings_path).ok()?;
    // `toml::from_str` reads a whole document; `Value::from_str` reads a
    // single value (since toml 1.0).
    let doc: toml::Value = toml::from_str(&text).ok()?;
    let game = doc.get("game")?.as_table()?;
    let root = game.get("game_root")?.as_str()?;
    if root.is_empty() {
        return None;
    }
    Some(PathBuf::from(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory that holds a `data` directory.
    fn install(base: &Path, name: &str) -> PathBuf {
        let dir = base.join(name);
        std::fs::create_dir_all(dir.join("data")).expect("the install directory");
        dir
    }

    #[test]
    fn the_probe_finds_the_install_next_to_the_game() {
        let base = std::env::temp_dir().join(format!("gta2-probe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let install = install(&base, "GTA2");
        assert_eq!(probe_game_root(&base), install);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_probe_falls_back_to_the_base() {
        let base = std::env::temp_dir().join(format!("gta2-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("the base directory");
        assert_eq!(probe_game_root(&base), base);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The install named in the settings file is used.
    ///
    /// The environment variable is not given to the resolver, so that the
    /// test does not depend on the shell that runs it.
    #[test]
    fn the_settings_file_can_name_the_install() {
        let base = std::env::temp_dir().join(format!("gta2-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let install = install(&base, "elsewhere");
        let settings = base.join("gta2.toml");
        std::fs::write(
            &settings,
            format!("[game]\ngame_root = \"{}\"\n", install.display()),
        )
        .expect("the settings file");
        assert_eq!(
            resolve_game_root_with(&base, &settings, None),
            install,
            "the install of the settings file is not used"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The environment variable wins over the settings file.
    #[test]
    fn the_environment_variable_wins_over_the_settings_file() {
        let base = std::env::temp_dir().join(format!("gta2-env-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let settings_install = install(&base, "elsewhere");
        let env_install = install(&base, "from-the-environment");
        let settings = base.join("gta2.toml");
        std::fs::write(
            &settings,
            format!("[game]\ngame_root = \"{}\"\n", settings_install.display()),
        )
        .expect("the settings file");
        assert_eq!(
            resolve_game_root_with(&base, &settings, Some(env_install.clone())),
            env_install,
            "the install of the environment variable is not used"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
