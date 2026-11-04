//! First end-to-end launch milestone: manager -> wine registry -> `gta2.exe`.
//!
//! The future rebuilt `gta2.exe` will read the persisted settings from
//! `gta2.toml` (see `settings.rs`). Until that binary exists, the first
//! playable milestone launches the **original** `gta2.exe` through wine,
//! pushing the current settings into the very same registry hive the
//! original game reads:
//!
//! ```text
//! HKCU\Software\DMA Design Ltd\GTA2\<Section>\<Value>
//! ```
//!
//! (notes/gta2-re.md §2 — sections 0..=5 map to Debug/Screen/Control/Network/
//! Sound/Option.)
//!
//! Launch sequence (mirrors the original manager's Play path
//! `FUN_004054c8` -> `ShellExecuteA` of `<cwd>\GTA2.EXE`, notes §9):
//!   1. `wine reg add <key> /v <name> /t <type> /d <data> /f` for every
//!      pending write derived from the current settings,
//!   2. `wine <game_root>/gta2.exe` with cwd = game root.

use crate::settings::Settings;
use std::path::{Path, PathBuf};

/// HKCU registry key root the original game (and manager) address.
pub const REG_ROOT: &str = r"HKCU\Software\DMA Design Ltd\GTA2";

/// One registry write = one `wine reg add` invocation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegWrite {
    /// Full key incl. root, e.g. `HKCU\Software\DMA Design Ltd\GTA2\Screen`
    pub key: String,
    /// Value name within `key`, e.g. `gamma`.
    pub name: String,
    /// Windows value type name understood by `wine reg add`
    /// (`REG_DWORD` / `REG_SZ`).
    pub value_type: &'static str,
    /// Decimal string for REG_DWORD; raw string for REG_SZ.
    pub data: String,
}

fn dword_write(section: &str, name: &str, value: u32) -> RegWrite {
    RegWrite {
        key: format!("{REG_ROOT}\\{section}"),
        name: name.to_string(),
        value_type: "REG_DWORD",
        data: value.to_string(),
    }
}

fn bool_write(section: &str, name: &str, value: bool) -> RegWrite {
    dword_write(section, name, u32::from(value))
}

fn string_write(section: &str, name: &str, value: &str) -> RegWrite {
    RegWrite {
        key: format!("{REG_ROOT}\\{section}"),
        name: name.to_string(),
        value_type: "REG_SZ",
        data: value.to_string(),
    }
}

/// Translate the persisted settings into the registry writes performed at
/// launch. v1 writes the game-facing set: Audio + Screen (including the
/// deferred Screen booleans and D3D/HAL keys, so a future rebuilt gta2.exe
/// never sees missing values). Control / Network / Option writes are
/// deliberately omitted from the launch path (none of them block startup;
/// the values are managed elsewhere).
pub fn reg_writes(s: &Settings) -> Vec<RegWrite> {
    let mut out = Vec::new();

    // [Sound] — `Sound\CDVol` / `Sound\SFXVol` (REG_DWORD, 0..=127) and the
    // `Sound\do_3d_sound` presence flag (dummy DWORD 0 when enabled; the
    // original deletes the value when the 3D-sound provider cannot start).
    out.push(dword_write("Sound", "CDVol", s.sound.cd_vol));
    out.push(dword_write("Sound", "SFXVol", s.sound.sfx_vol));
    if s.sound.do_3d_sound {
        out.push(dword_write("Sound", "do_3d_sound", 0));
    }

    // [Screen] — all values unconditional writes of the current settings.
    out.push(bool_write("Screen", "lighting", s.video.lighting));
    out.push(dword_write("Screen", "gamma", s.video.gamma));
    out.push(bool_write("Screen", "max_frame_rate", s.video.max_frame_rate));
    out.push(bool_write("Screen", "start_mode", s.video.start_mode));
    out.push(bool_write("Screen", "special_recognition", s.video.special_recognition));
    out.push(bool_write("Screen", "do_play_movie", s.video.do_play_movie));
    out.push(bool_write("Screen", "exploding_on", s.video.exploding_on));
    out.push(dword_write("Screen", "full_width", s.video.full_width));
    out.push(dword_write("Screen", "full_height", s.video.full_height));
    out.push(dword_write("Screen", "window_width", s.video.window_width));
    out.push(dword_write("Screen", "window_height", s.video.window_height));
    out.push(string_write("Screen", "rendername", &s.video.rendername));
    out.push(string_write("Screen", "videoname", &s.video.videoname));
    out.push(dword_write("Screen", "videodevice", s.video.videodevice));
    out.push(dword_write("Screen", "renderdevice", s.video.renderdevice));

    out
}

/// Resolve the game binary: `--game-bin PATH` > env `GTA2_GAME_BIN` >
/// default `<game_root>/gta2.exe` (the original Windows install's exe).
///
/// `cwd` is the manager's current working directory. Relative paths (e.g.
/// `./target/release/gta2`) are resolved against `cwd` at resolve time, so
/// they keep working even though the game is later spawned with
/// `current_dir = game_root`.
pub fn resolve_game_bin(
    argv: &[String],
    cwd: &Path,
    game_root: &Path,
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
        None => game_root.join("gta2.exe"),
    }
}

/// Build the wine command that launches a Windows binary.
fn wine_launch_command(bin: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new("wine");
    cmd.arg(bin);
    if let Some(parent) = bin.parent() {
        cmd.current_dir(parent);
    }
    cmd
}

/// Launch the game for the given settings. Windows `.exe` targets are run
/// through wine (with the `wine reg add` settings writes applied first);
/// any other binary (the Rust rebuild) is spawned directly, receiving the
/// settings file path via `--settings <path>`.
pub fn launch(
    s: &Settings,
    game_root: &Path,
    game_bin: &Path,
    settings_path: &Path,
) -> std::io::Result<std::process::Child> {
    if game_bin.extension().map(|e| e == "exe").unwrap_or(false) {
        for w in reg_writes(s) {
            let status = std::process::Command::new("wine")
                .args([
                    "reg",
                    "add",
                    &w.key,
                    "/v",
                    &w.name,
                    "/t",
                    w.value_type,
                    "/d",
                    &w.data,
                    "/f",
                ])
                .status()?;
            if !status.success() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    format!(
                        "wine reg add failed for {}/{} (type {})",
                        w.key, w.name, w.value_type
                    ),
                ));
            }
        }
        return wine_launch_command(game_bin).spawn();
    }
    launch_native(game_root, game_bin, settings_path)
}

/// Spawn a native (Rust) game binary directly, passing the settings file
/// and the game root (so the rebuilt game can locate `data/<lang>.gxt`).
fn launch_native(
    game_root: &Path,
    game_bin: &Path,
    settings_path: &Path,
) -> std::io::Result<std::process::Child> {
    let mut cmd = std::process::Command::new(game_bin);
    cmd.current_dir(game_root);
    cmd.arg("--settings");
    cmd.arg(settings_path);
    cmd.arg("--game-root");
    cmd.arg(game_root);
    cmd.spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reg_writes_cover_screen_and_sound_defaults() {
        let s = Settings::default();
        let writes = reg_writes(&s);
        // [Sound] defaults: CDVol/SFXVol = 0x7f (full); do_3d_sound is a
        // presence flag -> absent (== disabled) by default, so no write.
        assert!(writes.contains(&RegWrite {
            key: format!("{REG_ROOT}\\Sound"),
            name: "CDVol".into(),
            value_type: "REG_DWORD",
            data: "127".into(),
        }));
        assert!(writes.contains(&RegWrite {
            key: format!("{REG_ROOT}\\Sound"),
            name: "SFXVol".into(),
            value_type: "REG_DWORD",
            data: "127".into(),
        }));
        assert!(!writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Sound")
            && w.name == "do_3d_sound"));
        // enable -> presence write (dummy DWORD 0) is emitted
        let mut s_on = Settings::default();
        s_on.sound.do_3d_sound = true;
        assert!(reg_writes(&s_on).iter().any(|w| w.key == format!("{REG_ROOT}\\Sound")
            && w.name == "do_3d_sound"));
        // [Screen] defaults: dusk, gamma 10, limiter on, windowed, deferred on.
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "lighting" && w.value_type == "REG_DWORD" && w.data == "1"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "gamma" && w.value_type == "REG_DWORD" && w.data == "10"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "max_frame_rate" && w.value_type == "REG_DWORD" && w.data == "1"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "start_mode" && w.value_type == "REG_DWORD" && w.data == "1"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "special_recognition" && w.value_type == "REG_DWORD" && w.data == "1"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "do_play_movie" && w.value_type == "REG_DWORD" && w.data == "1"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "exploding_on" && w.value_type == "REG_DWORD" && w.data == "1"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "full_width" && w.value_type == "REG_DWORD" && w.data == "640"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "full_height" && w.value_type == "REG_DWORD" && w.data == "480"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "window_width" && w.value_type == "REG_DWORD" && w.data == "640"));
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "window_height" && w.value_type == "REG_DWORD" && w.data == "480"));
    }

    #[test]
    fn start_mode_fullscreen_writes_zero() {
        let mut s = Settings::default();
        s.video.start_mode = false; // full screen
        let writes = reg_writes(&s);
        assert!(writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "start_mode" && w.data == "0"));
        // full-screen mode writes the *window_* pair, windowed writes full_*
        let win = writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "window_width" && w.data == "640");
        let full = writes.iter().any(|w| w.key == format!("{REG_ROOT}\\Screen")
            && w.name == "full_width" && w.data == "640");
        assert!(win && full); // both pairs always written (mode-dependent selection done by the game)
    }

    #[test]
    fn no_3d_sound_write_when_disabled() {
        let s = Settings::default();
        assert!(!reg_writes(&s).iter().any(|w| w.name == "do_3d_sound")); // absent == off
        let mut s2 = Settings::default();
        s2.sound.do_3d_sound = false;
        assert!(!reg_writes(&s2).iter().any(|w| w.name == "do_3d_sound"));
        let mut s3 = Settings::default();
        s3.sound.do_3d_sound = true;
        assert!(reg_writes(&s3).iter().any(|w| w.name == "do_3d_sound"));
    }

    #[test]
    fn reg_root_path_shape() {
        // section subkeys live under the DMA Design Ltd root, like the
        // original: HKCU\Software\DMA Design Ltd\GTA2\Screen\gamma
        assert_eq!(REG_ROOT, r"HKCU\Software\DMA Design Ltd\GTA2");
        assert_eq!(
            format!("{REG_ROOT}\\Screen"),
            r"HKCU\Software\DMA Design Ltd\GTA2\Screen"
        );
    }

    #[test]
    fn resolve_game_bin_absolute_passes_through() {
        let abs = PathBuf::from("/abs/path/to/gta2");
        let got = resolve_game_bin(
            &["--game-bin".into(), abs.to_string_lossy().into()],
            Path::new("/some/cwd"),
            Path::new("/game/root"),
        );
        assert_eq!(got, abs);
    }

    #[test]
    fn resolve_game_bin_relative_resolved_against_cwd() {
        let got = resolve_game_bin(
            &["--game-bin".into(), "./target/release/gta2".into()],
            Path::new("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs"),
            Path::new("/game/root"),
        );
        assert_eq!(
            got,
            Path::new("/Users/leseman/Documents/GTA2-RE/gta2-manager-rs/target/release/gta2")
        );
    }

    #[test]
    fn resolve_game_bin_default_uses_game_root() {
        let got = resolve_game_bin(
            &[],
            Path::new("/some/cwd"),
            Path::new("/game/root"),
        );
        assert_eq!(got, Path::new("/game/root/gta2.exe"));
    }
}
