//! Settings model + persistence for the rebuilt GTA2 manager.
//!
//! File-based replacement of the original manager's registry scheme
//! (`HKCU\Software\DMA Design Ltd\GTA2`), stored as TOML so the future
//! rebuilt `gta2.exe` can read a single well-defined file.
//!
//! Original semantics (reverse-engineered, see notes/gta2-re.md §12, §13):
//!   * `[option] language`   — REG_SZ single char in {e,f,g,s,j,i,r} ('e' default)
//!   * `[option] text_speed` — REG_DWORD 1..=5, default 3
//!                               (the manager stores the inverted "slider"
//!                                position; we persist the raw game-facing
//!                                value directly, 1=slowest .. 5=fastest)
//!   * `[control]  "0".."10"` — REG_DWORD uint16 DirectInput scancodes
//!                               (GNU binding slots, notes §13.3/§13.8);
//!                               `"11"` is installer-only (RShift 0x36),
//!                               never rewritten by the manager, kept for
//!                               the future game. 0xFFFF = unset sentinel.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Language {
    /// Language index as used by the original manager (1..7).
    pub index: u8,
    /// single-char code as stored in `Option\Language`
    pub code: char,
    /// display label (English manager build)
    pub label: &'static str,
    /// availability file checked by the original manager
    pub bob_file: &'static str,
}

/// The seven languages of the original Welcome page, in layout/display order.
/// (order follows FUN_00404329 index + FUN_0040423f char mapping)
pub const LANGUAGES: [Language; 7] = [
    Language {
        index: 1,
        code: 'e',
        label: "English",
        bob_file: "data/bob_e.gxt",
    },
    Language {
        index: 2,
        code: 'f',
        label: "French",
        bob_file: "data/bob_f.gxt",
    },
    Language {
        index: 3,
        code: 'g',
        label: "German",
        bob_file: "data/bob_g.gxt",
    },
    Language {
        index: 4,
        code: 's',
        label: "Spanish",
        bob_file: "data/bob_s.gxt",
    },
    Language {
        index: 5,
        code: 'j',
        label: "Japanese",
        bob_file: "data/bob_j.gxt",
    },
    Language {
        index: 6,
        code: 'i',
        label: "Italian",
        bob_file: "data/bob_i.gxt",
    },
    Language {
        index: 7,
        code: 'r',
        label: "<dummy>",
        bob_file: "data/bob_r.gxt",
    },
];

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct OptionSection {
    /// single char code, default 'e' (Option\Language REG_SZ)
    #[serde(default = "default_language")]
    pub language: String,
    /// 1..=5 (Option\text_speed REG_DWORD), default 3
    #[serde(default = "default_text_speed")]
    pub text_speed: u32,
}

fn default_language() -> String {
    "e".into()
}
fn default_text_speed() -> u32 {
    3
}

impl Default for OptionSection {
    fn default() -> Self {
        OptionSection {
            language: default_language(),
            text_speed: default_text_speed(),
        }
    }
}

/// Control bindings: DirectInput scancodes, mirroring `HKCU\...\GTA2\Control`
/// values in the manager's binding-table order.
///
/// Mutable action slots (13): forward, back, left, right, attack, enter, jump,
/// prev, next, special, spec2, radio_prev, radio_next — stored as TOML keys
/// `"0".."10"`, `"12"`, `"13"`. `0x8000` bit = joystick input (notes §13.4).
/// `0xFFFF` = unset.
///
/// `"11"` (`DIK_RSHIFT`) is written only by the installer — the manager never
/// touches it — so we keep it out of the mutable set but persist it byte-identical.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ControlSection {
    #[serde(rename = "0", default = "d0")]
    pub s0: u16,
    #[serde(rename = "1", default = "d1")]
    pub s1: u16,
    #[serde(rename = "2", default = "d2")]
    pub s2: u16,
    #[serde(rename = "3", default = "d3")]
    pub s3: u16,
    #[serde(rename = "4", default = "d4")]
    pub s4: u16,
    #[serde(rename = "5", default = "d5")]
    pub s5: u16,
    #[serde(rename = "6", default = "d6")]
    pub s6: u16,
    #[serde(rename = "7", default = "d7")]
    pub s7: u16,
    #[serde(rename = "8", default = "d8")]
    pub s8: u16,
    #[serde(rename = "9", default = "d9")]
    pub s9: u16,
    #[serde(rename = "10", default = "d10")]
    pub s10: u16,
    #[serde(rename = "11", default = "d11")]
    pub s11: u16, // installer-only (DIK_RSHIFT)
    #[serde(rename = "12", default = "d12")]
    pub s12: u16, // radio prev
    #[serde(rename = "13", default = "d13")]
    pub s13: u16, // radio next
}

fn d0() -> u16 {
    0x00C8
} // forward  DIK_UP
fn d1() -> u16 {
    0x00D0
} // back     DIK_DOWN
fn d2() -> u16 {
    0x00CB
} // left     DIK_LEFT
fn d3() -> u16 {
    0x00CD
} // right    DIK_RIGHT
fn d4() -> u16 {
    0x001D
} // attack   DIK_LCONTROL
fn d5() -> u16 {
    0x001C
} // enter    DIK_RETURN
fn d6() -> u16 {
    0x0039
} // jump     DIK_SPACE
fn d7() -> u16 {
    0x002C
} // prev     DIK_Z
fn d8() -> u16 {
    0x002D
} // next     DIK_X
fn d9() -> u16 {
    0x000F
} // special  DIK_TAB
fn d10() -> u16 {
    0x0038
} // spec2    DIK_LALT
fn d11() -> u16 {
    0x0036
} // (installer only) DIK_RSHIFT
fn d12() -> u16 {
    0x001A
} // radio prev DIK_LBRACKET '['
fn d13() -> u16 {
    0x001B
} // radio next DIK_RBRACKET ']'

pub const UNSET: u16 = 0xFFFF;

impl Default for ControlSection {
    fn default() -> Self {
        ControlSection {
            s0: d0(),
            s1: d1(),
            s2: d2(),
            s3: d3(),
            s4: d4(),
            s5: d5(),
            s6: d6(),
            s7: d7(),
            s8: d8(),
            s9: d9(),
            s10: d10(),
            s11: d11(),
            s12: d12(),
            s13: d13(),
        }
    }
}

impl ControlSection {
    /// Mutable action slots in binding-table order (13 actions).
    /// Indices 0..=10 map to TOML `"0".."10"`, 11->`"12"`, 12->`"13"`.
    /// Installer-only `"11"` (RShift) is excluded.
    pub fn slots(&self) -> [u16; 13] {
        [
            self.s0, self.s1, self.s2, self.s3, self.s4, self.s5, self.s6, self.s7, self.s8,
            self.s9, self.s10, self.s12, self.s13,
        ]
    }

    pub fn set_slot(&mut self, idx: usize, value: u16) {
        match idx {
            0 => self.s0 = value,
            1 => self.s1 = value,
            2 => self.s2 = value,
            3 => self.s3 = value,
            4 => self.s4 = value,
            5 => self.s5 = value,
            6 => self.s6 = value,
            7 => self.s7 = value,
            8 => self.s8 = value,
            9 => self.s9 = value,
            10 => self.s10 = value,
            11 => self.s12 = value,
            12 => self.s13 = value,
            _ => {} // out of table = dead cell (the manager no-ops too)
        }
    }

    /// Duplicate rule of `FUN_004011da`: some *other* slot already holds `key`.
    pub fn is_duplicate(&self, idx: usize, key: u16) -> bool {
        let slots = self.slots();
        (0..13).any(|i| i != idx && slots[i] == key)
    }

    /// Save guard of `FUN_00401209`: only persist when no slot is unset.
    pub fn all_set(&self) -> bool {
        self.slots().iter().all(|&v| v != UNSET)
    }

    /// Write the whole mutable set at once (used by presets).
    pub fn set_all(&mut self, values: [u16; 13]) {
        for (i, v) in values.into_iter().enumerate() {
            self.set_slot(i, v);
        }
    }
}

/// `[sound]` mirrors `HKCU\Software\DMA Design Ltd\GTA2\Sound` (notes §5, §5b):
///
/// * `cd_vol` / `sfx_vol` — REG_DWORD `CDVol`/`SFXVol`, 0..=0x7f, **larger =
///   louder** (installer seeds 0x7f = full when it creates the section, so
///   127 is the fresh-install default). The original UI's vertical sliders
///   hold `pos`, with `vol = 0x7f − pos` (`soundpage_slider_update`,
///   `0x407c9e`) — over-range values clamp at load display
///   (`pos = 0x7f − vol` negatives clamp to 0 in Win32 SetPos).
/// * `do_3d_sound` — *presence flag* in the original (registry stores a dummy
///   DWORD 0; existence = enabled; the game deletes the value when the
///   "Microsoft DirectSound3D hardware support" provider cannot start, notes
///   §5b). A plain bool here: absent / `false` == off.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SoundSection {
    /// Sound\CDVol REG_DWORD (0..=127; 127 = full)
    #[serde(default = "default_vol")]
    pub cd_vol: u32,
    /// Sound\SFXVol REG_DWORD (0..=127; 127 = full)
    #[serde(default = "default_vol")]
    pub sfx_vol: u32,
    /// Sound\do_3d_sound presence flag
    #[serde(default)]
    pub do_3d_sound: bool,
}

fn default_vol() -> u32 {
    0x7f
}

impl Default for SoundSection {
    fn default() -> Self {
        SoundSection {
            cd_vol: default_vol(),
            sfx_vol: default_vol(),
            do_3d_sound: false,
        }
    }
}

impl SoundSection {
    /// The original manager's slider mathematics (`soundpage_slider_update`,
    /// `0x407c9e`): `vol = 0x7f − pos`; the inverse used when *loading* is
    /// `pos = 0x7f − vol` clamped at 0 (`TBM_SETPOS` clamps range).
    ///
    /// Kept as the documented original math (tests assert them); the egui
    /// slider binds the volume value directly, so the rebuild never needs
    /// the conversion at runtime.
    #[allow(dead_code)]
    pub fn pos_for_vol(vol: u32) -> u32 {
        0x7fu32.saturating_sub(vol)
    }
    #[allow(dead_code)]
    pub fn vol_for_pos(pos: u32) -> u32 {
        0x7fu32.saturating_sub(pos)
    }
}

/// `[video]` mirrors the manager Screen page keys (`HKCU\Software\DMA Design
/// Ltd\GTA2\Screen`, notes §3) — the Noon/Dusk lighting toggle (`Screen\lighting`),
/// the gamma slider (`Screen\gamma`), the frame-rate limiter
/// (`Screen\max_frame_rate`), the windowed/full-screen radios
/// (`Screen\start_mode`), plus the deferred Screen booleans
/// `Screen\special_recognition`, `Screen\do_play_movie` and
/// `Screen\exploding_on` (persisted here even though the rebuild ships no UI
/// control for them yet).
///
/// The bool stored here is the *game-facing* toggle: `true` = "Dusk" (the
/// engine applies the dusk/night lighting pass, i.e. the original registry
/// value `1`), `false` = "Noon" (flat, full-bright daylight rendering, registry
/// value `0`).  This mirrors the manager normalisation (`member = (regvalue ==
/// 1)`, `FUN_00408346` writes the default `1` when the key is absent), so a
/// missing key ⇒ the dusk default, exactly like a fresh original install.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct VideoSection {
    /// Screen\lighting: true = Dusk (registry value 1, engine lighting on),
    /// false = Noon (registry value 0, engine flat-day).
    #[serde(default = "default_lighting")]
    pub lighting: bool,
    /// Screen\gamma REG_DWORD: the gamma value itself (0..=30, default 10),
    /// as used by `FUN_00409E63` (notes §3.4). The Win32 slider stored the
    /// inverted position (`gamma = 0x1e - pos`) but the *registry* holds the
    /// gamma value, which is what we persist here.
    #[serde(default = "default_gamma")]
    pub gamma: u32,
    /// Screen\max_frame_rate: frame-rate limiter enabled. The manager writes
    /// the default `1` when the key is absent (notes §3 / §3.7); the engine
    /// then caps the frame interval at 33 ms (`FUN_0045A460` → `0x21`) via
    /// `FUN_00462A30` (`timeGetTime` deadline) — i.e. ~30 FPS.
    #[serde(default = "default_max_frame_rate")]
    pub max_frame_rate: bool,
    /// Screen\\special_recognition — **DEFERRED** (no checkbox in the rebuild's
    /// UI yet; user asked to defer the feature, but the value must still be
    /// written so a future rebuilt gta2.exe never sees a missing key).
    /// Manager default when absent = `1` (notes §3): the toggle is on by
    /// default in the original.
    #[serde(default = "default_special_recognition")]
    pub special_recognition: bool,
    /// Screen\\do_play_movie — **DEFERRED** (no checkbox in the rebuild's UI
    /// yet; user asked to defer the feature, but the value must still be
    /// written so a future rebuilt gta2.exe never sees a missing key).
    /// Manager default when absent = `1` (notes §3): the intro/play movie is
    /// played by default in the original.
    #[serde(default = "default_do_play_movie")]
    pub do_play_movie: bool,
    /// Screen\\exploding_on — **DEFERRED** (no checkbox in the rebuild's UI
    /// yet; user asked to defer the feature, but the value must still be
    /// written so a future rebuilt gta2.exe never sees a missing key).
    /// Manager default when absent = `1` (notes §3): exploding score popups
    /// are on by default. Engine: `FUN_004CB1D0` @ `0x4cb268` reads the key
    /// (default 1) into `DAT_005EAD5D = (val != 1)` — an inverted
    /// "exploding disabled" flag; consumer `0x45a605` skips its call when the
    /// flag is set.
    #[serde(default = "default_exploding_on")]
    pub exploding_on: bool,
    /// Screen\start_mode: windowed vs full screen. **`true` = Window
    /// (registry value 1), `false` = Full Screen (0)** — note the inverted
    /// mapping. Manager: radios `0x518` "Full Screen" (`FUN_004096F8` writes
    /// **0**) and `0x519` "Window" (`FUN_00409726` writes **1**), captions
    /// from `data\bob_e.gxt` keys `fullscr`/`window` (notes §3.11). Default
    /// when the key is absent = **1** (windowed) — `FUN_00408346` `0x40834c`
    /// reads with default `1`; the engine agrees: gta2.exe `0x4cb347` reads
    /// the key (default 1) into global `0x595014` and its getter `0x4cb520`
    /// returns `start_mode == 1` ("is windowed").
    #[serde(default = "default_start_mode")]
    pub start_mode: bool,
    /// Screen\rendername — **DEFERRED** (D3D/HAL + resolutions, notes §3.12).
    /// No UI control in the rebuild yet (the renderer choice is legacy for
    /// modern hardware — only Direct3D / software are reachable); the value
    /// is still persisted unconditionally so the future rebuilt gta2.exe
    /// never sees a missing key. Engine dispatches on this string against the
    /// thunk DLL names (`d3ddll.dll` / `3dfx.dll` / `softdll.dll`); default is
    /// Direct3D.
    #[serde(default = "default_rendername")]
    pub rendername: String,
    /// Screen\videoname — **DEFERRED** (D3D/HAL + resolutions, notes §3.12).
    /// Persisted unconditionally (default Direct3D, see `default_rendername`).
    #[serde(default = "default_videoname")]
    pub videoname: String,
    /// Screen\videodevice — **DEFERRED** (D3D/HAL + resolutions, notes §3.12).
    /// Registry DWORD renderer-card id (default 1).
    #[serde(default = "default_videodevice")]
    pub videodevice: u32,
    /// Screen\renderdevice — **DEFERRED** (D3D/HAL + resolutions, notes §3.12).
    /// Registry DWORD renderer-card id (default 1).
    #[serde(default = "default_renderdevice")]
    pub renderdevice: u32,
    /// Screen\full_width — render-surface size used by the engine when
    /// windowed (`start_mode = true`); written by the resolution listbox
    /// (`FUN_00408974`). Default 640 (engine default).
    #[serde(default = "default_full_width")]
    pub full_width: u32,
    /// Screen\full_height — render-surface height used when windowed
    /// (`start_mode = true`); default 480 (engine default).
    #[serde(default = "default_full_height")]
    pub full_height: u32,
    /// Screen\window_width — resolution used when full screen
    /// (`start_mode = false`); written by the resolution listbox. Default 640.
    #[serde(default = "default_window_width")]
    pub window_width: u32,
    /// Screen\window_height — resolution used when full screen
    /// (`start_mode = false`); default 480.
    #[serde(default = "default_window_height")]
    pub window_height: u32,
}

fn default_lighting() -> bool {
    true
}
fn default_gamma() -> u32 {
    10
}
fn default_max_frame_rate() -> bool {
    true
}
fn default_special_recognition() -> bool {
    true
}
fn default_do_play_movie() -> bool {
    true
}
fn default_exploding_on() -> bool {
    true
}
fn default_start_mode() -> bool {
    true
}
fn default_rendername() -> String {
    "d3ddll.dll".to_string()
}
fn default_videoname() -> String {
    "d3ddll.dll".to_string()
}
fn default_videodevice() -> u32 {
    1
}
fn default_renderdevice() -> u32 {
    1
}
fn default_full_width() -> u32 {
    640
}
fn default_full_height() -> u32 {
    480
}
fn default_window_width() -> u32 {
    640
}
fn default_window_height() -> u32 {
    480
}

impl Default for VideoSection {
    fn default() -> Self {
        VideoSection {
            lighting: default_lighting(),
            gamma: default_gamma(),
            max_frame_rate: default_max_frame_rate(),
            special_recognition: default_special_recognition(),
            do_play_movie: default_do_play_movie(),
            exploding_on: default_exploding_on(),
            start_mode: default_start_mode(),
            rendername: default_rendername(),
            videoname: default_videoname(),
            videodevice: default_videodevice(),
            renderdevice: default_renderdevice(),
            full_width: default_full_width(),
            full_height: default_full_height(),
            window_width: default_window_width(),
            window_height: default_window_height(),
        }
    }
}

impl VideoSection {}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Settings {
    /// `[option]` — missing section ⇒ installer defaults, like control/sound.
    #[serde(default)]
    pub option: OptionSection,
    /// `[control]` — missing section ⇒ installer defaults below.
    #[serde(default)]
    pub control: ControlSection,
    /// `[sound]` — missing section ⇒ installer defaults below.
    #[serde(default)]
    pub sound: SoundSection,
    /// `[video]` — missing section ⇒ installer defaults below.
    #[serde(default)]
    pub video: VideoSection,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            option: OptionSection::default(),
            control: ControlSection::default(),
            sound: SoundSection::default(),
            video: VideoSection::default(),
        }
    }
}
impl Settings {
    /// Load from `path`; missing file => compiled-in defaults (same values the
    /// manager's on-create registry seeding uses).
    pub fn load(path: &std::path::Path) -> Settings {
        match std::fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<Settings>(&text) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!(
                        "[settings] parse error in {}: {e}; using defaults",
                        path.display()
                    );
                    Settings::default()
                }
            },
            Err(_) => Settings::default(),
        }
    }

    /// Persist atomically (write + rename-ish via `tempfile` naming is
    /// intentionally simple here; the value set is tiny).
    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = toml::to_string_pretty(self).expect("serialise settings");
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// The game-facing language code, normalised like `FUN_00411468` does
    /// (unknown codes fall back to 'e').
    pub fn language_code(&self) -> char {
        let c = self
            .option
            .language
            .chars()
            .next()
            .unwrap_or('e')
            .to_ascii_lowercase();
        if "efgsjir".contains(c) {
            c
        } else {
            'e'
        }
    }

    /// Text speed clamped to the range the original slider allowed (1..=5,
    /// out-of-range values are replaced by the manager's default 3).
    pub fn text_speed(&self) -> u32 {
        let v = self.option.text_speed;
        if (1..=5).contains(&v) {
            v
        } else {
            3
        }
    }
}

/// Resolve the settings file path:
/// 1. `--settings PATH` CLI arg
/// 2. env `GTA2_MANAGER_SETTINGS`
/// 3. default: `gta2.toml` next to the current working dir
pub fn settings_path(argv: &[String]) -> PathBuf {
    if let Some(i) = argv.iter().position(|a| a == "--settings") {
        if let Some(p) = argv.get(i + 1) {
            return PathBuf::from(p);
        }
    }
    if let Ok(p) = std::env::var("GTA2_MANAGER_SETTINGS") {
        return PathBuf::from(p);
    }
    PathBuf::from("gta2.toml")
}

/// Does `path` look like a GTA2 install (has a `data/` dir)?
pub fn looks_like_install(path: &std::path::Path) -> bool {
    path.join("data").is_dir()
}

/// Resolve the game root using the real environment (`GTA2_GAME_ROOT`).
pub fn game_root_in(argv: &[String], here: &std::path::Path) -> (PathBuf, Vec<(PathBuf, bool)>) {
    let env = std::env::var("GTA2_GAME_ROOT").ok();
    game_root_in_env(argv, here, env.as_deref())
}

/// Resolve the game root, probing candidates. The original manager only ever
/// used the cwd; the rebuild extends this so an *all-files-symlink*'d install
/// (e.g. `GTA2 -> /Users/leseman/Documents/GTA 2`) just works:
///
/// 1. `--game PATH` (authoritative, used as-is)
/// 2. env override (the `GTA2_GAME_ROOT` value, passed as `env` here)
/// 3. cwd, then `cwd/GTA2`, then `cwd/GTA 2` — first one containing `data/`
///    wins; if none does, cwd is the fallback
///
/// Returns the chosen root plus every candidate probed with its
/// `looks_like_install` verdict (for `--dump` diagnostics).
pub fn game_root_in_env(
    argv: &[String],
    here: &std::path::Path,
    env: Option<&str>,
) -> (PathBuf, Vec<(PathBuf, bool)>) {
    // --game-root takes precedence over --game
    for flag in ["--game-root", "--game"] {
        if let Some(i) = argv.iter().position(|a| a == flag) {
            if let Some(p) = argv.get(i + 1) {
                let p = PathBuf::from(p);
                let ok = looks_like_install(&p);
                let probed = vec![(p.clone(), ok)];
                return (p, probed);
            }
        }
    }
    if let Some(p) = env {
        let p = PathBuf::from(p);
        let ok = looks_like_install(&p);
        let probed = vec![(p.clone(), ok)];
        return (p, probed);
    }
    let cands = [here.to_path_buf(), here.join("GTA2"), here.join("GTA 2")];
    let mut probed = Vec::new();
    for c in cands {
        let ok = looks_like_install(&c);
        probed.push((c.clone(), ok));
        if ok {
            return (c, probed);
        }
    }
    (here.to_path_buf(), probed)
}

/// Resolve the game root (relative to cwd unless overridden).
pub fn game_root(argv: &[String]) -> PathBuf {
    game_root_in(argv, std::path::Path::new(".")).0
}

/// Which languages the install provides (presence of data\bob_<c>.gxt).
pub fn available_languages(root: &std::path::Path) -> Vec<&'static Language> {
    LANGUAGES
        .iter()
        .filter(|l| root.join(l.bob_file).is_file())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_save_load() {
        let dir = std::env::temp_dir().join(format!("gta2mgr-{:x}", std::process::id()));
        let path = dir.join("gta2.toml");
        let mut s = Settings::default();
        s.option.language = "f".into();
        s.option.text_speed = 5;
        s.control.set_slot(4, 0x12);
        s.save(&path).unwrap();
        let loaded = Settings::load(&path);
        assert_eq!(loaded.language_code(), 'f');
        assert_eq!(loaded.text_speed(), 5);
        assert_eq!(loaded.control.slots()[4], 0x12);
        // installer-only slot survives a full roundtrip untouched
        assert_eq!(loaded.control.s11, 0x0036);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn normalisation_matches_original() {
        let mut s = Settings::default();
        s.option.language = "zz".into();
        s.option.text_speed = 99;
        assert_eq!(s.language_code(), 'e');
        assert_eq!(s.text_speed(), 3);
        s.option.text_speed = 1;
        assert_eq!(s.text_speed(), 1);
    }

    #[test]
    fn control_defaults_match_gta2_install_reg() {
        // gta2_install.reg Control section, value order "0".."11" (original),
        // plus rebuild defaults for radio station controls ("12","13").
        let reg = [
            0xC8, 0xD0, 0xCB, 0xCD, 0x1D, 0x1C, 0x39, 0x2C, 0x2D, 0x0F, 0x38, 0x36,
        ];
        let c = ControlSection::default();
        assert_eq!(&c.slots()[..11], &reg[..11]);
        assert_eq!(c.s11, reg[11]);
        assert_eq!(c.s12, 0x001A); // radio prev '['
        assert_eq!(c.s13, 0x001B); // radio next ']'
    }

    #[test]
    fn duplicate_rule_mimics_fun_4011da() {
        let mut c = ControlSection::default();
        // another slot holds 0xC8 (slot 0) -> duplicate
        assert!(c.is_duplicate(3, 0xC8));
        // same slot is fine
        assert!(!c.is_duplicate(0, 0xC8));
        c.set_slot(0, 0x16);
        assert!(!c.is_duplicate(0, 0xC8)); // freed
        assert!(c.is_duplicate(5, 0x16)); // new holder
    }

    #[test]
    fn set_out_of_table_slot_noops_like_manager() {
        let mut c = ControlSection::default();
        let before = c.slots();
        c.set_slot(13, 0x36); // beyond 13 mutable slots = dead cell
        assert_eq!(c.slots(), before);
        assert_eq!(c.s11, 0x0036);
    }

    #[test]
    fn partial_control_section_uses_defaults() {
        let ini = "[option]\nlanguage = 's'\ntext_speed = 2\n";
        let s = toml::from_str::<Settings>(ini).unwrap();
        assert_eq!(s.control.slots()[0], 0xC8); // defaults filled in
        assert_eq!(s.control.s11, 0x0036);
    }

    #[test]
    fn game_root_flag_is_authoritative() {
        let dir = std::env::temp_dir().join(format!("gta2mgr-g{:x}", std::process::id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let argv = vec!["prog".into(), "--game".into(), dir.display().to_string()];
        let (root, probed) = game_root_in_env(&argv, std::path::Path::new("/elsewhere"), None);
        assert_eq!(root, dir);
        assert_eq!(probed, vec![(dir.clone(), true)]);
        std::fs::remove_dir_all(&dir).unwrap();

        // authoritative even when it does *not* look like an install
        let argv = vec!["prog".into(), "--game".into(), "/no/such/dir".into()];
        let (root, probed) = game_root_in_env(&argv, std::path::Path::new("/elsewhere"), None);
        assert_eq!(root, PathBuf::from("/no/such/dir"));
        assert_eq!(probed, vec![(PathBuf::from("/no/such/dir"), false)]);
    }

    #[test]
    fn game_root_flag_long_is_authoritative() {
        let dir = std::env::temp_dir().join(format!("gta2mgr-gr{:x}", std::process::id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let argv = vec![
            "prog".into(),
            "--game-root".into(),
            dir.display().to_string(),
        ];
        let (root, probed) = game_root_in_env(&argv, std::path::Path::new("/elsewhere"), None);
        assert_eq!(root, dir);
        assert_eq!(probed, vec![(dir.clone(), true)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn game_root_env_is_authoritative() {
        let dir = std::env::temp_dir().join(format!("gta2mgr-e{:x}", std::process::id()));
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let argv: Vec<String> = vec!["prog".into()];
        let (root, probed) = game_root_in_env(
            &argv,
            std::path::Path::new("/elsewhere"),
            Some(dir.to_str().unwrap()),
        );
        assert_eq!(root, dir);
        assert_eq!(probed, vec![(dir.clone(), true)]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn game_root_probe_prefers_cwd_then_link_names() {
        let base = std::env::temp_dir().join(format!("gta2mgr-p{:x}", std::process::id()));

        // cwd itself is an install -> wins immediately, nothing else probed
        std::fs::create_dir_all(base.join("a/data")).unwrap();
        let (root, probed) = game_root_in_env(&[], &base.join("a"), None);
        assert_eq!(root, base.join("a"));
        assert_eq!(probed.len(), 1);
        assert_eq!(probed[0], (base.join("a"), true));

        // cwd is empty -> cwd/GTA2 (the symlink case) wins second
        std::fs::create_dir_all(base.join("b/GTA2/data")).unwrap();
        let (root, probed) = game_root_in_env(&[], &base.join("b"), None);
        assert_eq!(root, base.join("b/GTA2"));
        assert_eq!(probed.len(), 2);
        assert_eq!(probed[1], (base.join("b/GTA2"), true));

        // none of the first two look like installs here -> `GTA 2` (space) is
        // the third probe and wins there (documents that link-name too)
        std::fs::create_dir_all(base.join("c/GTA 2/data")).unwrap();
        let (root, probed) = game_root_in_env(&[], &base.join("c"), None);
        assert_eq!(root, base.join("c/GTA 2"));
        assert_eq!(probed.len(), 3);
        assert_eq!(probed[2], (base.join("c/GTA 2"), true));

        // fallback: nothing matches -> cwd, all three verdicts recorded
        std::fs::create_dir_all(base.join("d")).unwrap();
        let (root, probed) = game_root_in_env(&[], &base.join("d"), None);
        assert_eq!(root, base.join("d"));
        assert_eq!(probed.len(), 3);
        assert!(probed.iter().all(|(_, ok)| !ok));

        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn sound_defaults_match_installer_seeding() {
        // reg_open_section create=1 seeds CDVol/SFXVol = 0x7f and does NOT
        // create do_3d_sound (absent = unchecked, notes §5.3)
        let s = SoundSection::default();
        assert_eq!(s.cd_vol, 0x7f);
        assert_eq!(s.sfx_vol, 0x7f);
        assert!(!s.do_3d_sound);
    }

    #[test]
    fn sound_slider_inversion_mirrors_407c9e() {
        // member = 0x7f - pos and pos = 0x7f - member (round-trip), incl.
        // clamping of over-range values the way TBM_SETPOS clamps at min
        for pos in [0u32, 1, 0x20, 0x7e, 0x7f] {
            assert_eq!(
                SoundSection::pos_for_vol(SoundSection::vol_for_pos(pos)),
                pos
            );
        }
        assert_eq!(SoundSection::vol_for_pos(0), 0x7f); // slider top = full
        assert_eq!(SoundSection::vol_for_pos(0x7f), 0); // slider bottom = silent
        assert_eq!(SoundSection::pos_for_vol(0x80), 0); // >0x7f clamps to top
    }

    #[test]
    fn partial_sound_section_uses_installer_defaults() {
        // parsing the section type itself: headerless fields
        let s: SoundSection = toml::from_str("sfx_vol = 40\n").unwrap();
        assert_eq!(s.sfx_vol, 40);
        assert_eq!(s.cd_vol, 0x7f); // missing value -> installer default
        assert!(!s.do_3d_sound);
        // the gta2.toml-level shape:
        let s2: Settings = toml::from_str("[sound]\ndo_3d_sound = true\n").unwrap();
        assert!(s2.sound.do_3d_sound);
        assert_eq!(s2.sound.cd_vol, 0x7f);
    }

    #[test]
    fn video_lighting_defaults_to_dusk() {
        // absent Screen\lighting key ⇒ manager writes default 1 ⇒ dusk
        assert!(VideoSection::default().lighting);
        assert!(Settings::default().video.lighting);
    }

    #[test]
    fn video_lighting_partial_section_uses_default() {
        let s: Settings = toml::from_str("[video]\nlighting = false\n").unwrap();
        assert!(!s.video.lighting);
        let s2: Settings = toml::from_str("").unwrap();
        assert!(s2.video.lighting);
    }

    #[test]
    fn video_gamma_defaults_to_10_and_parses() {
        // absent Screen\gamma key => manager writes default 10 (FUN_00409E63)
        let v = VideoSection::default();
        assert_eq!(v.gamma, 10);
        let v: VideoSection = toml::from_str("gamma = 5\n").unwrap();
        assert_eq!(v.gamma, 5);
        let s: Settings = toml::from_str("[video]\ngamma = 5\n").unwrap();
        assert_eq!(s.video.gamma, 5);
        let s2: Settings = toml::from_str("").unwrap();
        assert_eq!(s2.video.gamma, 10);
    }

    #[test]
    fn video_start_mode_defaults_to_windowed() {
        // absent Screen\start_mode key => manager default 1 = Window
        // (FUN_00408346 @ 0x40834c reads with default 1; engine getter
        // 0x4cb520 is literally "start_mode == 1" = is-windowed).
        // NOTE the inverted mapping: true = Window (1), false = Full Screen (0).
        let v = VideoSection::default();
        assert!(v.start_mode);
        let v: VideoSection = toml::from_str("start_mode = false\n").unwrap();
        assert!(!v.start_mode); // Full Screen
        let s2: Settings = toml::from_str("").unwrap();
        assert!(s2.video.start_mode); // windowed default
    }

    #[test]
    fn video_max_frame_rate_defaults_to_enabled() {
        // absent Screen\max_frame_rate key => manager writes default 1 (on)
        let v = VideoSection::default();
        assert!(v.max_frame_rate);
        let s: Settings = toml::from_str("[video]\nmax_frame_rate = false\n").unwrap();
        assert!(!s.video.max_frame_rate);
        let s2: Settings = toml::from_str("").unwrap();
        assert!(s2.video.max_frame_rate);
    }

    #[test]
    fn video_deferred_flags_default_on_and_parse() {
        // Screen\special_recognition, Screen\do_play_movie and
        // Screen\exploding_on: deferred in the rebuild (no UI checkbox), but
        // persisted — manager writes the default 1 for all three when the key
        // is absent (notes §3, handlers 0x408C9F / 0x408CF5 / 0x408CCA).
        let v = VideoSection::default();
        assert!(v.special_recognition);
        assert!(v.do_play_movie);
        assert!(v.exploding_on);
        let v: VideoSection = toml::from_str("special_recognition = false\n").unwrap();
        assert!(!v.special_recognition);
        assert!(v.do_play_movie);
        assert!(v.exploding_on);
        let v: VideoSection = toml::from_str("do_play_movie = false\n").unwrap();
        assert!(!v.do_play_movie);
        assert!(v.special_recognition);
        assert!(v.exploding_on);
        let v: VideoSection = toml::from_str("exploding_on = false\n").unwrap();
        assert!(!v.exploding_on);
        assert!(v.special_recognition);
        assert!(v.do_play_movie);
        // missing keys at the Settings level fill in the manager defaults
        let s2: Settings = toml::from_str("").unwrap();
        assert!(s2.video.special_recognition);
        assert!(s2.video.do_play_movie);
        assert!(s2.video.exploding_on);
        // the deferred D3D/HAL keys fill in their defaults too (notes 3.12)
        assert_eq!(s2.video.rendername, "d3ddll.dll");
        assert_eq!(s2.video.videoname, "d3ddll.dll");
        assert_eq!(s2.video.videodevice, 1);
        assert_eq!(s2.video.renderdevice, 1);
        assert_eq!(s2.video.full_width, 640);
        assert_eq!(s2.video.full_height, 480);
        assert_eq!(s2.video.window_width, 640);
        assert_eq!(s2.video.window_height, 480);
    }

    #[test]
    fn video_deferred_flags_always_serialised() {
        // the point of the deferred fields: even with no UI control the saved
        // file must carry concrete values (a missing key is what the original
        // manager "repairs" on load — the rebuilt game should never need to).
        let dir = std::env::temp_dir().join(format!("gta2mgr-d{:x}", std::process::id()));
        let path = dir.join("gta2.toml");
        Settings::default().save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("special_recognition = true"));
        assert!(text.contains("do_play_movie = true"));
        assert!(text.contains("exploding_on = true"));
        assert!(text.contains("rendername = \"d3ddll.dll\""));
        assert!(text.contains("videoname = \"d3ddll.dll\""));
        assert!(text.contains("videodevice = 1"));
        assert!(text.contains("renderdevice = 1"));
        assert!(text.contains("full_width = 640"));
        assert!(text.contains("full_height = 480"));
        assert!(text.contains("window_width = 640"));
        assert!(text.contains("window_height = 480"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn video_lighting_roundtrips_through_settings_file() {
        let dir = std::env::temp_dir().join(format!("gta2mgr-v{:x}", std::process::id()));
        let path = dir.join("gta2.toml");
        let mut s = Settings::default();
        s.video.lighting = false;
        s.save(&path).unwrap();
        assert!(!Settings::load(&path).video.lighting);
        s.video.lighting = true;
        s.save(&path).unwrap();
        assert!(Settings::load(&path).video.lighting);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
