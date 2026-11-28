//! Controls tab — rebuilt from `gta2manager.exe` (notes/gta2-re.md §13).
//!
//! Mirrors the original Controls page (dialog `0x93`), extended with radio
//! station controls for the Rust rebuild:
//!   * 13 binding slots in binding-table order: forward, back, left, right,
//!     attack, enter, jump, prev, next, special, spec2, radio_prev, radio_next
//!   * key capture: click a row → the next pressed key becomes the binding
//!     (dup-check `FUN_004011da` rejects keys held by another slot)
//!   * preset buttons Default/Classic/Controller (`0x4017aa` / `0x40162f` /
//!     `0x401941`) — Controller mixes joystick-flagged values (notes §13.5)
//!   * save-guard semantics of `FUN_00401209`: nothing is persisted while a
//!     slot is unset (`0xFFFF`), and out-of-table writes are no-ops
//!   * key names replicate `FUN_00402BE2` (scan table `0x4473F0`, switch
//!     tables `0x402EAA`/`0x402EE2`) with English manager strings; F1..F10
//!     are *invalid* in the original (range `0x3B..0x44` resolves to no
//!     name) and are rejected for captures exactly like the original.

use crate::launcher;
use crate::settings::{Settings, UNSET};
use eframe::egui;
use std::path::Path;

/// Binding-table row order (original 11 + rebuild radio controls).
///
/// The original's "Turn Left"/"Turn Right" are renamed: in the rebuild
/// the mouse steers the ped and the two buttons step it sideways
/// (rebuild extension, see the notes §25).
pub const ACTIONS: [&str; 13] = [
    "Forward",                // forward
    "Backward",               // back
    "Strafe Left",            // left (the original: "Turn Left")
    "Strafe Right",           // right (the original: "Turn Right")
    "Attack (Fire)",          // attack
    "Enter Car",              // enter
    "Jump",                   // jump
    "Previous Weapon",        // prev
    "Next Weapon",            // next
    "Special",                // special
    "Special 2",              // spec2
    "Previous Radio Station", // radio_prev (rebuild)
    "Next Radio Station",     // radio_next (rebuild)
];

/// Default preset (`gta2_install.reg` slots 0..10) extended with radio keys.
/// Values are DirectInput scancodes: Up Down Left Right LCtrl Return Space
/// Z X Tab LAlt, plus [ ] for radio prev/next.
pub const DEFAULT_PRESET: [u16; 13] = [
    0xC8, 0xD0, 0xCB, 0xCD, 0x1D, 0x1C, 0x39, 0x2C, 0x2D, 0x0F, 0x38, 0x1A, 0x1B,
];

/// Classic preset (handler `0x40162f`, original 11 slots) extended with radio.
/// U I Z X Space W P LShift Tab S A, plus [ ].
pub const CLASSIC_PRESET: [u16; 13] = [
    0x16, 0x17, 0x2C, 0x2D, 0x39, 0x11, 0x19, 0x2A, 0x0F, 0x1F, 0x1E, 0x1A, 0x1B,
];

/// Controller preset (handler `0x401941`, original 11 slots) extended with radio.
/// Movement + attack/enter use joystick flags; rest keyboard; radio uses [ ].
pub const CONTROLLER_PRESET: [u16; 13] = [
    0x80E2, 0x80E3, 0x80E0, 0x80E1, 0x8000, 0x8001, 0x39, 0xCB, 0xCD, 0x1D, 0x2A, 0x1A, 0x1B,
];

/// Names for scans 1..=0x3A (table `0x4473F0`, index = scan) **[confirmed]**.
/// Row 0 is zero in the table (key 0 invalid).
#[rustfmt::skip]
const SCAN_TABLE: [&str; 0x3B] = [
    /* 0x00 */ "",          "Esc",     "1",       "2",       "3",       "4",       "5",
    /* 0x07 */ "6",         "7",       "8",       "9",       "0",       "-",       "=",
    /* 0x0E */ "Backspace", "Tab",     "Q",       "W",       "E",       "R",       "T",
    /* 0x15 */ "Y",         "U",       "I",       "O",       "P",       "[",       "]",
    /* 0x1C */ "Enter",     "L Ctrl",  "A",       "S",       "D",       "F",       "G",
    /* 0x23 */ "H",         "J",       "K",       "L",       ";",       "'",       "`",
    /* 0x2A */ "L Shift",   "\\",      "Z",       "X",       "C",       "V",       "B",
    /* 0x31 */ "N",         "M",       ",",       ".",       "/",       "R Shift", "Num *",
    /* 0x38 */ "L Alt",     "Space",   "Caps Lock",
];

/// Scans `0x46..=0x53` (first switch, jump table `0x402EAA`) **[confirmed]**.
const SWITCH1: [&str; 14] = [
    "Scroll Lock",
    "Num 7",
    "Num 8",
    "Num 9",
    "Num -",
    "Num 4",
    "Num 5",
    "Num 6",
    "Num +",
    "Num 1",
    "Num 2",
    "Num 3",
    "Num 0",
    "Num .",
];

/// Extended range `0x79..=0xD3`: encodes the byte-map at `0x402F52`
/// (value = case index into jump table `0x402EE2`; `0x27` = invalid).
/// **[confirmed]** — e.g. `0xB8 → 16 → 0x402E7C (`kralt`), `0xC7 → 17 →
/// khome`; the mapping was verified against DIK_*. See notes §13.6.
#[rustfmt::skip]
const EXTENDED: [u16; 0x5B] = {
    let mut t = [0x27u16; 0x5B];
    t[0x79 - 0x79] = 0;   // kconv
    t[0x7B - 0x79] = 1;   // knoconv
    t[0x7D - 0x79] = 2;   // kyen
    t[0x8D - 0x79] = 3;   // knp=
    t[0x90 - 0x79] = 4;   // kcircum
    t[0x91 - 0x79] = 5;   // kat
    t[0x92 - 0x79] = 6;   // k;
    t[0x93 - 0x79] = 7;   // k_
    t[0x94 - 0x79] = 8;   // kkanji
    t[0x95 - 0x79] = 9;   // kstop
    t[0x96 - 0x79] = 10;  // kax
    t[0x97 - 0x79] = 11;  // kunlab
    t[0x9C - 0x79] = 12;  // knpent
    t[0x9D - 0x79] = 13;  // krctrl
    t[0xB3 - 0x79] = 14;  // knp,
    t[0xB5 - 0x79] = 15;  // knp/
    t[0xB8 - 0x79] = 16;  // kralt  (jump-table entry 16 targets 0x402E7C on purpose)
    t[0xC7 - 0x79] = 17;  // khome
    t[0xC8 - 0x79] = 18;  // kup
    t[0xC9 - 0x79] = 19;  // kprior
    t[0xCB - 0x79] = 20;  // kleft
    t[0xCD - 0x79] = 21;  // kright
    t[0xCF - 0x79] = 22;  // kend
    t[0xD0 - 0x79] = 23;  // kdown
    t[0xD1 - 0x79] = 24;  // knext
    t[0xD2 - 0x79] = 25;  // kinsert
    t[0xD3 - 0x79] = 26;  // kdelete
    t
};

const EXTENDED_CASES: [&str; 27] = [
    "Conv",
    "Non-Convert",
    "Yen",
    "Num =",
    "Circumflex",
    "@",
    ";",
    "_",
    "Kanji",
    "Stop",
    "Ax",
    "Unused",
    "Num Enter",
    "R Ctrl",
    "Num ,",
    "Num /",
    "R Alt",
    "Home",
    "Arrow Up",
    "Page Up",
    "Arrow Left",
    "Arrow Right",
    "End",
    "Arrow Down",
    "Page Down",
    "Insert",
    "Delete",
];

/// Display name for a binding value, replicating `FUN_00402BE2`
/// (keyboard path) plus the joystick branch (`jbtn` / "Joystick Button %d",
/// `0xE0..0xE3` axis tokens). Returns `None` for values the manager treats
/// as invalid (F1..F10, scan 0, unknown scans).
pub fn key_name(key: u16) -> Option<String> {
    let k = key & 0x7FFF;
    if key & 0x8000 != 0 {
        // joystick branch (page-type bytes 0x14..0x16)
        if k < 0x20 {
            return Some(format!("Joystick Button {k}"));
        }
        return match k.wrapping_sub(0xE0) {
            0 => Some("Joystick Left".into()),
            1 => Some("Joystick Right".into()),
            2 => Some("Joystick Up".into()),
            3 => Some("Joystick Down".into()),
            _ => None,
        };
    }
    if k == 0 || k > 0xD3 {
        return None;
    }
    // keyboard path (page type 0x13)
    if k <= 0x3A {
        let n = SCAN_TABLE[k as usize];
        return if n.is_empty() { None } else { Some(n.into()) };
    }
    if (0x3B..=0x45).contains(&k) {
        return None; // F1..F10 etc: no token in the original manager
    }
    if (0x46..=0x53).contains(&k) {
        return Some(SWITCH1[(k - 0x46) as usize].into());
    }
    if (0x54..=0x6F).contains(&k) {
        return None;
    }
    if k == 0x70 {
        return Some("Kana".into()); // kkana
    }
    if (0x71..=0x78).contains(&k) {
        return None;
    }
    // 0x79..=0xD3
    match EXTENDED[k as usize - 0x79] {
        0x27 => None,
        i => EXTENDED_CASES.get(i as usize).map(|&s| s.into()),
    }
}

/// egui key → DirectInput scancode, for capture. Returns `None` for keys the
/// manager cannot represent (F1..F10 are invalid in the original too).
pub fn egui_key_to_dik(key: egui::Key) -> Option<u16> {
    use egui::Key as K;
    Some(match key {
        K::Escape => 0x01,
        K::Num1 => 0x02,
        K::Num2 => 0x03,
        K::Num3 => 0x04,
        K::Num4 => 0x05,
        K::Num5 => 0x06,
        K::Num6 => 0x07,
        K::Num7 => 0x08,
        K::Num8 => 0x09,
        K::Num9 => 0x0A,
        K::Num0 => 0x0B,
        K::Minus => 0x0C,
        K::Equals => 0x0D,
        K::Backspace => 0x0E,
        K::Tab => 0x0F,
        K::Q => 0x10,
        K::W => 0x11,
        K::E => 0x12,
        K::R => 0x13,
        K::T => 0x14,
        K::Y => 0x15,
        K::U => 0x16,
        K::I => 0x17,
        K::O => 0x18,
        K::P => 0x19,
        K::OpenBracket => 0x1A,
        K::CloseBracket => 0x1B,
        K::Enter => 0x1C, // DIK_RETURN (keypad Enter is 0x9C)
        K::A => 0x1E,
        K::S => 0x1F,
        K::D => 0x20,
        K::F => 0x21,
        K::G => 0x22,
        K::H => 0x23,
        K::J => 0x24,
        K::K => 0x25,
        K::L => 0x26,
        K::M => 0x32,
        K::Semicolon => 0x27,
        K::Quote => 0x28,
        K::Backtick => 0x29, // kgrave
        // Modifiers (Shift/Ctrl/Alt) surface as egui Modifiers events, not
        // egui::Key presses, so L Shift (0x2A)/L Ctrl (0x1D)/L Alt (0x38)
        // are not capturable under egui; the original would capture them.
        K::Backslash => 0x2B,
        K::Z => 0x2C,
        K::X => 0x2D,
        K::C => 0x2E,
        K::V => 0x2F,
        K::B => 0x30,
        K::N => 0x31,
        K::Comma => 0x33,
        K::Period => 0x34,
        K::Slash => 0x35,
        K::Space => 0x39,
        K::Home => 0xC7,
        K::ArrowUp => 0xC8,
        K::PageUp => 0xC9,
        K::ArrowLeft => 0xCB,
        K::ArrowRight => 0xCD,
        K::End => 0xCF,
        K::ArrowDown => 0xD0,
        K::PageDown => 0xD1,
        K::Insert => 0xD2,
        K::Delete => 0xD3,
        _ => return None, // Copy/Cut/Paste, F-keys (invalid in the original), …
    })
}

pub struct ControlTab {
    /// Index into [`ACTIONS`] of the cell being re-bound while armed.
    pub capture: Option<usize>,
    pub status: String,
}

impl Default for ControlTab {
    fn default() -> Self {
        Self::new()
    }
}

impl ControlTab {
    pub fn new() -> Self {
        ControlTab {
            capture: None,
            status: String::new(),
        }
    }

    /// Persist, honouring the save guard (`FUN_00401209`): skip while any
    /// slot is `0xFFFF`.
    fn persist(&mut self, settings: &Settings, settings_path: &std::path::Path) {
        if !settings.control.all_set() {
            self.status = "not saving — some actions are unbound (save guard FUN_00401209)".into();
            return;
        }
        match settings.save(settings_path) {
            Ok(()) => self.status = format!("saved → {}", settings_path.display()),
            Err(e) => self.status = format!("save FAILED: {e}"),
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        settings: &mut Settings,
        settings_path: &std::path::Path,
        game_root: &Path,
        game_bin: &Path,
    ) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Control");
            ui.add_space(6.0);

            if self.capture.is_some() {
                ui.colored_label(
                    egui::Color32::from_rgb(0xE5, 0xB0, 0x30),
                    "Press a key… (Esc to cancel)",
                );
            } else {
                ui.weak("Click a Key cell to bind it. Duplicates are rejected.");
            }
            ui.add_space(6.0);

            let slots = settings.control.slots();
            for (i, action) in ACTIONS.iter().enumerate() {
                ui.add_space(2.0);
                let label = match key_name(slots[i]) {
                    Some(n) => n,
                    None if slots[i] == UNSET => "unset".to_string(),
                    None => format!("(unknown {:#06x})", slots[i]),
                };
                let capture = self.capture == Some(i);
                let mut btn = egui::Button::new(format!("{action: >16}:  [{label}]"));
                if capture {
                    btn = btn.stroke(egui::Stroke::new(
                        2.0_f32,
                        egui::Color32::from_rgb(0xE5, 0xB0, 0x30),
                    ));
                }
                if ui.add(btn).clicked() {
                    // key-cell click (thunk family → FUN_00401369): arm capture
                    self.capture = Some(i);
                    self.status.clear();
                }
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                // `0x525` Default Keyboard (message-map → 0x4017aa)
                if ui.button("Default Keyboard").clicked() {
                    settings.control.set_all(DEFAULT_PRESET);
                    self.persist(settings, settings_path);
                    self.status = "Default Keyboard applied".into();
                }
                // `0x526` Classic Keyboard (→ 0x40162f)
                if ui.button("Classic Keyboard").clicked() {
                    settings.control.set_all(CLASSIC_PRESET);
                    self.persist(settings, settings_path);
                    self.status = "Classic Keyboard applied".into();
                }
                // `0x54B` Controller (→ 0x401941): joystick-flagged
                // movement/buttons + keyboard for the rest; applied with no
                // DirectInput device check, exactly like the original
                if ui.button("Controller").clicked() {
                    settings.control.set_all(CONTROLLER_PRESET);
                    self.persist(settings, settings_path);
                    self.status = "Controller applied".into();
                }
            });

            ui.add_space(12.0);
            if ui.button("Launch Game").clicked() {
                match launcher::launch_or_signal(settings, game_root, game_bin, settings_path) {
                    Ok(Some(pid)) => self.status = format!("launched Rust GTA2 (pid {})", pid),
                    Ok(None) => {
                        self.status =
                            "Rust GTA2 already running — signaled reload (settings updated)".into()
                    }
                    Err(e) => self.status = format!("launch failed: {e}"),
                }
            }

            ui.add_space(12.0);
            ui.label(egui::RichText::new(&self.status).weak());
        });

        // capture tick (`FUN_00401d89`, timer id 10) — egui equivalent
        self.poll_capture(ctx, settings, settings_path);
    }

    /// Poll raw input events while a capture is armed: Esc cancels, any
    /// bindable non-repeating key press commits (or is rejected as a
    /// duplicate of another slot — `FUN_004011da`, in which case the
    /// capture stays armed, as in the original).
    fn poll_capture(
        &mut self,
        ctx: &egui::Context,
        settings: &mut Settings,
        settings_path: &std::path::Path,
    ) {
        let Some(slot) = self.capture else { return };
        let events: Vec<egui::Event> = ctx.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Key {
                    key: egui::Key::Escape,
                    pressed: true,
                    ..
                } => {
                    self.capture = None;
                    self.status = "capture cancelled".into();
                    return;
                }
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    ..
                } => {
                    let Some(dik) = egui_key_to_dik(key) else {
                        continue;
                    };
                    if settings.control.is_duplicate(slot, dik) {
                        let other = settings
                            .control
                            .slots()
                            .iter()
                            .position(|&s| s == dik)
                            .expect("duplicate implies a holder");
                        self.status = format!(
                            "Already bound: {} uses {} — rejected",
                            ACTIONS[other],
                            key_name(dik).unwrap_or_default(),
                        );
                        continue; // stay armed (the manager does too)
                    }
                    // setter FUN_0040157e: commit + immediate save
                    settings.control.set_slot(slot, dik);
                    self.capture = None;
                    self.persist(settings, settings_path);
                    self.status = format!(
                        "bound {} to {}",
                        ACTIONS[slot],
                        key_name(dik).unwrap_or_default(),
                    );
                    return;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_preset_names_resolve() {
        for &dik in DEFAULT_PRESET.iter() {
            assert!(key_name(dik).is_some(), "default dik {dik:#x}");
        }
    }

    #[test]
    fn classic_preset_names_resolve() {
        for &dik in CLASSIC_PRESET.iter() {
            assert!(key_name(dik).is_some(), "classic dik {dik:#x}");
        }
    }

    #[test]
    fn controller_preset_matches_handler_0x401941() {
        // Exact stored registry values for the original 11 slots (handler
        // 0x401941), extended with rebuild radio defaults ([ and ]).
        assert_eq!(
            CONTROLLER_PRESET,
            [
                0x80E2, 0x80E3, 0x80E0, 0x80E1, // stick up/down/left/right
                0x8000, 0x8001, // buttons 0/1
                0x39, 0xCB, 0xCD, 0x1D, 0x2A, // Space, Arrows L/R, LCtrl, LShift
                0x1A, 0x1B
            ] // radio prev/next
        );
        for &v in CONTROLLER_PRESET.iter() {
            assert!(v != UNSET);
            assert!(key_name(v).is_some(), "controller value {v:#06x}");
        }
    }

    #[test]
    fn key_table_matches_original_tokens() {
        // spot checks against notes §13.6
        assert_eq!(key_name(0x01).as_deref(), Some("Esc"));
        assert_eq!(key_name(0x16).as_deref(), Some("U"));
        assert_eq!(key_name(0x2C).as_deref(), Some("Z"));
        assert_eq!(key_name(0x39).as_deref(), Some("Space"));
        assert_eq!(key_name(0x38).as_deref(), Some("L Alt"));
        assert_eq!(key_name(0x3A).as_deref(), Some("Caps Lock"));
        // F1..F10 (0x3B..0x44) resolve to nothing in the original manager
        for k in [0x3Bu16, 0x3F, 0x44] {
            assert_eq!(key_name(k), None, "F-key {k:#x} must be invalid");
        }
        assert_eq!(key_name(0x46).as_deref(), Some("Scroll Lock"));
        assert_eq!(key_name(0x4F).as_deref(), Some("Num 1"));
        assert_eq!(key_name(0x53).as_deref(), Some("Num ."));
        assert_eq!(key_name(0x54), None);
        assert_eq!(key_name(0x70).as_deref(), Some("Kana"));
        assert_eq!(key_name(0x78), None);
        assert_eq!(key_name(0x79).as_deref(), Some("Conv"));
        assert_eq!(key_name(0x9C).as_deref(), Some("Num Enter"));
        assert_eq!(key_name(0x9D).as_deref(), Some("R Ctrl"));
        assert_eq!(key_name(0xB5).as_deref(), Some("Num /"));
        assert_eq!(key_name(0xB8).as_deref(), Some("R Alt")); // DIK_RMENU!
        assert_eq!(key_name(0xC7).as_deref(), Some("Home"));
        assert_eq!(key_name(0xC8).as_deref(), Some("Arrow Up"));
        assert_eq!(key_name(0xD1).as_deref(), Some("Page Down"));
        assert_eq!(key_name(0xD2).as_deref(), Some("Insert"));
        assert_eq!(key_name(0xD3).as_deref(), Some("Delete"));
        assert_eq!(key_name(0), None);
        assert_eq!(key_name(0xD4), None);
    }

    #[test]
    fn joystick_names_match_original_format() {
        assert_eq!(
            key_name(0x0000 | 0x8000).as_deref(),
            Some("Joystick Button 0")
        );
        assert_eq!(
            key_name(0x0001 | 0x8000).as_deref(),
            Some("Joystick Button 1")
        );
        assert_eq!(key_name(0x00E0 | 0x8000).as_deref(), Some("Joystick Left"));
        assert_eq!(key_name(0x00E1 | 0x8000).as_deref(), Some("Joystick Right"));
        assert_eq!(key_name(0x00E2 | 0x8000).as_deref(), Some("Joystick Up"));
        assert_eq!(key_name(0x00E3 | 0x8000).as_deref(), Some("Joystick Down"));
        assert_eq!(key_name(0x00E4 | 0x8000), None);
        assert_eq!(key_name(0x0021 | 0x8000), None); // > 0x1F invalid
    }

    #[test]
    fn egui_key_mapping_spot_checks() {
        assert_eq!(egui_key_to_dik(egui::Key::A), Some(0x1E));
        assert_eq!(egui_key_to_dik(egui::Key::Num0), Some(0x0B));
        assert_eq!(egui_key_to_dik(egui::Key::ArrowUp), Some(0xC8));
        assert_eq!(egui_key_to_dik(egui::Key::Space), Some(0x39));
        assert_eq!(egui_key_to_dik(egui::Key::F1), None); // invalid as in original
    }
}
