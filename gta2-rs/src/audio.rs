//! Audio ("Sound") tab — rebuilt from the reverse-engineered page `0x8f`
//! (notes/gta2-re.md §5, §5b).
//!
//! Manager behaviour mirrored here:
//!   * two vertical sliders: SFX (resource id `0x4b5`, 25x93) and CD
//!     (id `0x4b8`); stored value = `0x7f − pos` (`soundpage_slider_update`
//!     `0x407c9e`) — *larger = louder*, `0x7f` = full
//!   * groupboxes around the sliders (ids `0x4b6`/`0x4b7`, 96 wide; captions
//!     come from the language DLL — literal GXT text unknown, notes §5.4)
//!   * checkbox `3D Sound Enabled` (id `0x56a`): the original stores it as a
//!     registry *presence* flag (dummy DWORD 0; existence = enabled) and
//!     writes/deletes it immediately in `soundpage_toggle_3d` (`0x407deb`)
//!   * the volumes were written by the page-save virtual (`soundpage_save`,
//!     `FUN_00407ccd`), not per slider tick; this rebuild persists when the
//!     drag ends (or on keyboard/scroll changes) — same end state, no
//!     page-exit concept in the rebuild

use crate::launcher;
use crate::settings::Settings;
use eframe::egui;
use std::path::Path;

/// Reserved rect for one slider slot, inside the `ui.horizontal` row.
///
/// This fixes the "only one slider visible" bug: a `Ui` child panel inside a
/// horizontal layout claims the *full remaining width* (its real width is not
/// known until its children have been laid out, and the horizontal cursor is
/// advanced past the panel edge before it is). `allocate_ui` pins the slot
/// rect in advance, so both sliders get a deterministic column.
const SLOT: egui::Vec2 = egui::vec2(112.0, 175.0);

/// Mirror of the original trackbar geometry (resource ids `0x4b5`/`0x4b8`:
/// 25x93 at 8pt `MS Sans Serif` scale — here in egui pixels).
const SLIDER_SIZE: egui::Vec2 = egui::vec2(26.0, 93.0);

pub struct AudioTab {
    /// last headline for the status line
    pub status: String,
}

impl Default for AudioTab {
    fn default() -> Self { Self { status: String::new() } }
}

impl AudioTab {
    pub fn new() -> Self { Self::default() }

    fn persist(&mut self, settings: &mut Settings, settings_path: &std::path::Path) {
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
        let mut committed = false;

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Audio");
            ui.add_space(8.0);

            // Two sliders side by side, each in its own reserved slot +
            // groupbox frame (original groupboxes 0x4b6/0x4b7, 96 wide,
            // captions ← GXT "sfxvol"/"cdvol"; the literal strings live in
            // the per-language game text, so plain captions are used here).
            ui.horizontal(|ui| {
                ui.allocate_ui(SLOT, |ui| {
                    ui.group(|ui| {
                        ui.set_min_width(ui.available_width());
                        committed |= volume_slider(
                            ui,
                            "Sound Effects",
                            "SFXVol",
                            &mut settings.sound.sfx_vol,
                        );
                    });
                });
                ui.separator();
                ui.allocate_ui(SLOT, |ui| {
                    ui.group(|ui| {
                        ui.set_min_width(ui.available_width());
                        committed |= volume_slider(
                            ui,
                            "CD Music",
                            "CDVol",
                            &mut settings.sound.cd_vol,
                        );
                    });
                });
                // the original dialog also carries speaker artwork beside the
                // CD slider (custom control class `ic`, id `0x74`, 116x97) —
                // not reconstructed
            });

            ui.add_space(12.0);

            // checkbox 0x56a — the original writes/deletes the value
            // immediately (notes §5.2); so do we
            let mut d3 = settings.sound.do_3d_sound;
            if ui.checkbox(&mut d3, "3D Sound Enabled").changed() {
                settings.sound.do_3d_sound = d3;
                committed = true;
            }
            ui.add_space(4.0);
            ui.weak("Original: asks the Miles sound system for the");
            ui.weak("\"Microsoft DirectSound3D hardware support\" provider (needs");
            ui.weak(">= 8 3D voices); without one the game stays plain 2D and");
            ui.weak("deletes the flag again (notes §5b). This manager only stores");
            ui.weak("it — the future gta2.exe rebuild implements the spatial");
            ui.weak("audio in software, so modern sound cards are not a limit.");

            ui.add_space(14.0);
            if ui.button("Launch Game").clicked() {
                match launcher::launch_or_signal(settings, game_root, game_bin, settings_path) {
                    Ok(Some(pid)) => self.status = format!("launched Rust GTA2 (pid {})", pid),
                    Ok(None) => self.status = "Rust GTA2 already running — signaled reload (settings updated)".into(),
                    Err(e) => self.status = format!("launch failed: {e}"),
                }
            }

            if !self.status.is_empty() {
                ui.label(egui::RichText::new(&self.status).weak());
            }
        });

        if committed {
            self.persist(settings, settings_path);
        }
    }
}

/// One volume slider. It edits the *volume* directly (`0` = silent,
/// `0x7f` = full = installer default); the original's `pos = 0x7f − vol`
/// inversion lives in `SoundSection::{vol_for_pos, pos_for_vol}` because egui
/// sliders map value→height the other way round than a Win32 vertical
/// trackbar (largest value at the top in both, though — see notes §5.1).
///
/// Returns `true` when the value was committed this frame. During a mouse
/// drag the commit fires once, on the release frame (`drag_stopped`); pure
/// keyboard/scroll changes commit immediately (they never set `dragged`).
///
/// Over-range stored values (> 0x7f) survive load unchanged (like the
/// original's unclamped read) but are clamped to 127 when edited here.
fn volume_slider(
    ui: &mut egui::Ui,
    title: &str,
    reg_name: &str,
    vol: &mut u32,
) -> bool {
    let mut committed = false;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.strong(title);
        ui.monospace(format!("({reg_name})"));
        ui.add_space(2.0);

        let mut v = (*vol).min(0x7f);
        let slider = egui::Slider::new(&mut v, 0u32..=0x7f)
            .vertical()
            .show_value(false)
            .text("");
        let resp = ui.add_sized(SLIDER_SIZE, slider);

        if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
            *vol = v;
            committed = true;
        }

        ui.add_space(2.0);
        ui.monospace(format!("vol = {v:3} / 127"));
    });
    committed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SoundSection;

    /// The original loads `pos = 0x7f − vol` (`TBM_SETPOS` clamps negatives
    /// to min=0); our egui slider shows volume directly, so the display
    /// clamp is `vol.min(0x7f)` — checked against the helper round-trip.
    #[test]
    fn display_clamp_round_trips_with_original_math() {
        for vol in [0u32, 1, 0x40, 0x7e, 0x7f] {
            assert_eq!(SoundSection::vol_for_pos(SoundSection::pos_for_vol(vol)), vol);
            assert_eq!(vol.min(0x7f), vol);
        }
    }
}
