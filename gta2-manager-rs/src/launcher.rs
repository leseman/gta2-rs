//! Launch the rebuilt GTA2 (Rust) from the manager.
//!
//! Only the native Rust target is supported now — no wine, no `gta2.exe`.
//! The game binary receives `--settings <path>` and `--game-root <dir>`.
//!
//! A PID file next to the game executable (`gta2-game.pid`) lets the manager
//! detect a running instance. If the game is already open, launching again
//! sends it `SIGUSR1` so it reloads the (possibly changed) settings file,
//! instead of spawning a second instance.

use crate::settings::Settings;
use std::path::{Path, PathBuf};

/// Resolve the game binary: `--game-bin PATH` > env `GTA2_GAME_BIN` >
/// default `<exe_dir>/gta2` (the rebuilt Rust game next to the manager).
///
/// Relative paths from `--game-bin` / `GTA2_GAME_BIN` are resolved against
/// `cwd` at resolve time, so they keep working even though the game is later
/// spawned with `current_dir = game_root`.
pub fn resolve_game_bin(
    argv: &[String],
    cwd: &Path,
    game_root: &Path,
    exe_dir: &Path,
) -> PathBuf {
    let p = if let Some(i) = argv.iter().position(|a| a == "--game-bin") {
        argv.get(i + 1).cloned()
    } else if let Ok(p) = std::env::var("GTA2_GAME_BIN") {
        Some(p)
    } else {
        None
    };
    match p {
        Some(p) => {
            let pb = PathBuf::from(p);
            if !pb.is_absolute() {
                cwd.join(&pb)
            } else {
                pb
            }
        }
        None => {
            // Default: the `gta2` binary next to the manager executable.
            // This works regardless of the manager's cwd (e.g. when the
            // manager is launched from the game's Options, its cwd is the
            // game root, not the project root).
            let next_to_exe = exe_dir.join("gta2");
            if next_to_exe.exists() {
                next_to_exe
            } else {
                game_root.join("gta2")
            }
        }
    }
}

/// Path to the game's PID file, next to the game executable.
pub fn game_pid_file(game_bin: &Path) -> PathBuf {
    game_bin
        .parent()
        .unwrap_or(Path::new("."))
        .join("gta2-game.pid")
}

/// Read the game PID from the PID file, if present and the process is alive.
/// Stale PID files are removed.
pub fn game_running_pid(game_bin: &Path) -> Option<u32> {
    let pid_file = game_pid_file(game_bin);
    let contents = std::fs::read_to_string(&pid_file).ok()?;
    let pid: u32 = contents.trim().parse().ok()?;
    if is_process_alive(pid) {
        Some(pid)
    } else {
        let _ = std::fs::remove_file(&pid_file);
        None
    }
}

/// Check if a process is alive via `kill -0`.
fn is_process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Send SIGUSR1 to the running game to request a settings reload.
pub fn signal_game_reload(pid: u32) -> std::io::Result<()> {
    std::process::Command::new("kill")
        .args(["-USR1", &pid.to_string()])
        .status()
        .map(|_| ())
}

/// Launch the game, or signal an already-running instance to reload settings.
///
/// Returns `Ok(Some(pid))` if a new instance was spawned, `Ok(None)` if an
/// existing instance was signaled to reload, or `Err` on failure.
pub fn launch_or_signal(
    _s: &Settings,
    game_root: &Path,
    game_bin: &Path,
    settings_path: &Path,
) -> std::io::Result<Option<u32>> {
    // If the game is already running, signal it to reload settings from the
    // (possibly updated) settings file instead of spawning a second instance.
    if let Some(pid) = game_running_pid(game_bin) {
        signal_game_reload(pid)?;
        return Ok(None);
    }

    // Otherwise, spawn a new instance.
    let mut cmd = std::process::Command::new(game_bin);
    cmd.current_dir(game_root);
    cmd.arg("--settings");
    cmd.arg(settings_path);
    cmd.arg("--game-root");
    cmd.arg(game_root);
    let mut child = cmd.spawn()?;

    // A game that dies right after it was spawned is almost always a macOS
    // code-signing kill ("SIGKILL (Code Signature Invalid)"), which happens
    // when the binary was overwritten in place instead of being renamed
    // into place.  Report that instead of a pid that is already gone.
    std::thread::sleep(std::time::Duration::from_millis(250));
    if let Some(status) = child.try_wait()? {
        return Err(std::io::Error::new(
            std::io::ErrorKind::Other,
            format!(
                "the game exited immediately ({status}); on macOS check \
                 ~/Library/Logs/DiagnosticReports for a code-signing kill - \
                 reinstall the binary with ./install.sh"
            ),
        ));
    }
    Ok(Some(child.id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_game_bin_absolute_passes_through() {
        let abs = PathBuf::from("/abs/path/to/gta2");
        let got = resolve_game_bin(
            &["--game-bin".into(), abs.to_string_lossy().into()],
            Path::new("/some/cwd"),
            Path::new("/game/root"),
            Path::new("/exe/dir"),
        );
        assert_eq!(got, abs);
    }

    #[test]
    fn resolve_game_bin_relative_resolved_against_cwd() {
        let got = resolve_game_bin(
            &["--game-bin".into(), "./target/release/gta2".into()],
            Path::new("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs"),
            Path::new("/game/root"),
            Path::new("/exe/dir"),
        );
        assert_eq!(
            got,
            Path::new("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/target/release/gta2")
        );
    }

    #[test]
    fn resolve_game_bin_default_uses_game_root() {
        // exe_dir has no `gta2` binary, so fall back to game_root
        let got = resolve_game_bin(
            &[],
            Path::new("/some/cwd"),
            Path::new("/game/root"),
            Path::new("/exe/dir"),
        );
        assert_eq!(got, Path::new("/game/root/gta2"));
    }

    #[test]
    fn resolve_game_bin_default_uses_exe_dir() {
        // exe_dir has a `gta2` binary, so use it
        let tmp = std::env::temp_dir().join("gta2_test_exe_dir");
        std::fs::create_dir_all(&tmp).unwrap();
        let gta2 = tmp.join("gta2");
        std::fs::write(&gta2, "").unwrap();
        let got = resolve_game_bin(
            &[],
            Path::new("/some/cwd"),
            Path::new("/game/root"),
            &tmp,
        );
        assert_eq!(got, gta2);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
