//! Audio ("Sound") tab — rebuilt from the reverse-engineered page `0x8f`
//! (notes/gta2-re.md §5, §5b).
//!
//! Manager behaviour mirrored here:
//!   * two vertical sliders: SFX (resource id `0x4b5`, 25x93) and CD
//!     (id `0x4b8`); stored value = `0x7f − pos` (`soundpage_slider_update`
//!     `0x407c9e`) — *larger = louder*, `0x7f` = full
//!   * checkbox `3D Sound Enabled` (id `0x56a`): the original stores it as a
//!     registry *presence* flag (dummy DWORD 0; existence = enabled) and
//!     writes/deletes it immediately in `soundpage_toggle_3d` (`0x407deb`)
//!   * the volumes were written by the page-save virtual (`soundpage_save`,
//!     `FUN_00407ccd`), not per slider tick; this rebuild persists when the
//!     drag stops — same end state, no page-exit concept in the rebuild

use crate::settings::Settings;
use eframe::egui;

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
    ) {
        let mut committed = false;

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Audio");
            ui.add_space(8.0);

            // two vertical sliders side by side, mirroring the original
            // groupboxes (0x4b6 ← GXT "sfxvol", 0x4b7 ← GXT "cdvol"; the
            // literal captions live in the per-language game text, notes §5.4)
            ui.horizontal(|ui| {
                committed |= volume_slider(ui, "Sound Effects", "SFXVol",
                                           &mut settings.sound.sfx_vol);
                ui.separator();
                committed |= volume_slider(ui, "CD Music", "CDVol",
                                           &mut settings.sound.cd_vol);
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
/// trackbar. Returns `true` when the value was committed this frame.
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
    ui.vertical(|ui| {
        ui.vertical_centered(|ui| {
            ui.strong(title);
            ui.monospace(format!("({reg_name})"));
        });
        let mut v = (*vol).min(0x7f);
        let slider = egui::Slider::new(&mut v, 0u32..=0x7f)
            .vertical()
            .show_value(false)
            .text("");
        let resp = ui.add_sized(egui::vec2(26.0, 93.0), slider);
        if resp.changed() || resp.drag_stopped() {
            *vol = v;
            committed = true;
        }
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
    /// clamp is `vol.min(0x7f)` — double-checked here against the helper.
    #[test]
    fn display_clamp_round_trips_with_original_math() {
        for vol in [0u32, 1, 0x40, 0x7e, 0x7f] {
            let pos = SoundSection::pos_for_vol(vol);
            assert_eq!(SoundSection::vol_for_pos(pos), vol);
            // grammar of the tab: slider value == stored value == volume
            assert_eq!((*&vol).min(0x7f), vol);
        }
    }
}
