//! Video tab — rebuilt from the manager Screen page (notes §3, §3.4/§3.5).
//!
//! Currently implements the user-facing Lighting + Gamma items of the original
//! Screen page (dialog `0x99`, which also carries the combos/listbox/checkboxes
//! for the other display options; those are not rebuilt yet):
//!
//! * radios `0x51a` (translation key `"noon"`) → message-map handler
//!   `FUN_00408B83` writes `Screen\lighting = 0` [confirmed];
//!   radio `0x51d` (translation key `"dusk"`) → handler `FUN_00408B97` writes
//!   `Screen\lighting = 1` [confirmed].
//! * engine consumer `FUN_004CB1D0` (gta2.exe) **[confirmed]**: value != 0 ⇒
//!   the dusk/night lighting pass — `DAT_0067358C = 0x8000` (dynamic-lighting
//!   draw flag OR-ed into every renderer primitive draw) *and*
//!   `gbh_SetAmbient(1.0f)` via the renderer thunk (`d3ddll.dll` @
//!   `0xE01D50`: ambient = arg * 255.0) ⇒ dusk lighting;
//!   value == 0 ⇒ flat, full-bright (noon/daylight) rendering, no ambient
//!   re-program (`FUN_004C6DA0` skips the call when the flag is clear).
//! * gamma slider `0x532` → handler `FUN_00409B8E` stores
//!   `Screen\gamma = 0x1e - position` **[confirmed]** (notes §3.4); the registry
//!   keeps the *gamma value* itself (default `0xa`).
//! * frame-rate limiter checkbox → handler `FUN_00408B3C` toggles
//!   `Screen\max_frame_rate` **[confirmed]**; engine `FUN_00462A30` + \
//!   `FUN_0045A460` enforce a 33 ms frame interval (~30 FPS) when on.
//! * Screen Mode radios → top radio `0x518` (caption key `"fullscr"` =
//!   "Full Screen") → handler `FUN_004096F8` writes `Screen\start_mode = 0`;
//!   bottom radio `0x519` (caption key `"window"` = "Window") → handler
//!   `FUN_00409726` writes `Screen\start_mode = 1` **[confirmed]** (notes
//!   §3.11). So **1 = Window, 0 = Full Screen**; default when the key is
//!   absent = 1 (windowed) — `FUN_00408346` @ `0x40834c` reads with default
//!   1, and gta2.exe agrees: it reads the key (default 1) into global
//!   `0x595014` and its getter `0x4cb520` returns `start_mode == 1`
//!   ("is windowed"). The rebuild stores `start_mode = true` = Window.
//!
//! * screen resolution listbox → handler `FUN_00408974` writes the `full_*`
//!   pair when windowed (`start_mode = true`) or the `window_*` pair when full
//!   screen (`start_mode = false`) **[confirmed]**; engine applies the chosen
//!   pair with 640x480 defaults on failure (notes §3.12).
//!
//! **Deferred Screen booleans** (`special_recognition`, `do_play_movie`,
//! `exploding_on`) have no checkbox here by decision (notes §3.8–§3.10), but
//! the rebuild still persists them — the manager writes the default `1` for
//! each when the key is absent (`FUN_00408346` @ `0x408471` / `0x4083C3` /
//! `0x4084AC`), so `gta2.toml` always carries concrete values and the future
//! rebuilt `gta2.exe` never sees a missing key.
//!
//! * missing registry key ⇒ the manager writes the default `1` (dusk) —
//!   `FUN_00408346` writes `lighting = 1` at `0x4083FB`), so the rebuild's
//!   default for the toggle is "Dusk" too.

use crate::launcher;
use crate::settings::Settings;
use eframe::egui;
use std::path::Path;

/// Slider geometry (original gamma trackbar `0x532`: 20x68 dlg units).
const GAMMA_SLIDER: egui::Vec2 = egui::vec2(26.0, 68.0);

/// Screen resolutions offered in the rebuild's resolution combo (modern
/// hardware: no very low resolutions — starts at 800x600).
const RESOLUTION_OPTIONS: &[(u32, u32)] = &[
    (800, 600),
    (1024, 768),
    (1280, 720),
    (1366, 768),
    (1600, 900),
    (1680, 1050),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];

pub struct VideoTab {
    /// last headline for the status line
    pub status: String,
}

impl Default for VideoTab {
    fn default() -> Self { Self { status: String::new() } }
}

impl VideoTab {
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
            ui.heading("Video");
            ui.add_space(8.0);

            ui.strong("Lighting (Noon / Dusk)");
            ui.add_space(2.0);
            ui.weak(
                "Dusk switches the engine into its dusk/night lighting pass \
                 (dynamic lighting + ambient); Noon switches back to the flat, \
                 full-bright daylight look.",
            );
            ui.add_space(4.0);

            // `settings.video.lighting` == true means "Dusk"; the two radios
            // mirror the original manager pair exactly (0x51a = Noon writes
            // Screen\lighting = 0, 0x51d = Dusk writes Screen\lighting = 1).
            let dusk = settings.video.lighting; // true = dusk
            if ui.add(egui::RadioButton::new(!dusk, "Noon")).clicked() {
                settings.video.lighting = false;
                committed = true;
            }
            if ui.add(egui::RadioButton::new(dusk, "Dusk")).clicked() {
                settings.video.lighting = true;
                committed = true;
            }
            ui.add_space(6.0);

            // Gamma slider (original `0x532`, handler `FUN_00409B8E`:
            // stored gamma = 0x1e - position, displayed range 0..=30).
            // The rebuild keeps the *game-facing* gamma (0..=30, default 10)
            // as the stored value — same number the original registry holds —
            // and binds it straight to the slider for editing here.
            let mut gamma = settings.video.gamma;
            let slider = egui::Slider::new(&mut gamma, 0u32..=30)
                .vertical()
                .show_value(false)
                .text("");
            let resp = ui.add_sized(GAMMA_SLIDER, slider);
            if resp.drag_stopped() || (resp.changed() && !resp.dragged()) {
                if gamma > 30 {
                    gamma = 30; // TBM_SETPOS clamps the original the same way
                }
                settings.video.gamma = gamma;
                committed = true;
            }
            ui.add_space(2.0);
            ui.weak(format!("gamma = {gamma} / 30 — stored game-facing (Screen\\gamma), default 10"));

            ui.add_space(6.0);

            // Frame-rate limiter checkbox (original checkbox handler
            // `FUN_00408B3C` toggles `Screen\max_frame_rate`; engine
            // `FUN_00462A30` + `FUN_0045A460` enforce a frame interval of
            // 33 ms (0x21) ⇒ ~30 FPS when enabled, notes §3.7).
            let mut fr = settings.video.max_frame_rate;
            if ui.checkbox(&mut fr, "Frame Rate Limiter (max 30 FPS)").changed() {
                settings.video.max_frame_rate = fr;
                committed = true;
            }
            ui.add_space(10.0);

            // Screen Mode radios (original group at dlg right: top radio
            // `0x518` "Full Screen" writes start_mode = 0, bottom radio
            // `0x519` "Window" writes start_mode = 1 — notes §3.11). The
            // stored bool is inverted: true = Window (registry 1).
            ui.strong("Screen Mode");
            ui.add_space(4.0);
            let windowed = settings.video.start_mode;
            if ui.add(egui::RadioButton::new(!windowed, "Full Screen")).clicked() {
                settings.video.start_mode = false;
                committed = true;
            }
            if ui.add(egui::RadioButton::new(windowed, "Window")).clicked() {
                settings.video.start_mode = true;
                committed = true;
            }
            ui.add_space(6.0);

            // Screen resolution (original listbox `0x517`, handler
            // `FUN_00408974`: writes the `full_*` pair when windowed
            // (`start_mode = true`) or the `window_*` pair when full screen
            // (`start_mode = false`); engine applies the chosen pair with
            // 640x480 defaults on failure. Only modern resolutions offered
            // (no very low modes on modern hardware).
            ui.strong("Screen Resolution");
            ui.add_space(4.0);
            let (cur_w, cur_h) = if settings.video.start_mode {
                (settings.video.full_width, settings.video.full_height)
            } else {
                (settings.video.window_width, settings.video.window_height)
            };
            let options: Vec<String> = RESOLUTION_OPTIONS
                .iter()
                .map(|(w, h)| format!("{w}x{h}"))
                .collect();
            let mut selection = options
                .iter()
                .position(|o| o.as_str() == &format!("{cur_w}x{cur_h}"))
                .unwrap_or(0);
            let before = selection;
            let _response = egui::ComboBox::from_id_salt("video_resolution")
                .selected_text(options[selection].clone())
                .show_ui(ui, |ui| {
                    for (i, o) in options.iter().enumerate() {
                        if ui.selectable_label(i == selection, o.as_str()).clicked() {
                            selection = i;
                        }
                    }
                });
            if selection != before {
                let chosen = options[selection].clone();
                if let Some((ws, hs)) = chosen.split_once('x') {
                    if let (Ok(w), Ok(h)) = (ws.parse::<u32>(), hs.parse::<u32>()) {
                        if settings.video.start_mode {
                            settings.video.full_width = w;
                            settings.video.full_height = h;
                        } else {
                            settings.video.window_width = w;
                            settings.video.window_height = h;
                        }
                        committed = true;
                    }
                }
            }
            ui.add_space(6.0);

            // Launch Game: wine reg writes for the current settings + spawn
            // of the original gta2.exe (first end-to-end milestone, notes §9.1)
            ui.add_space(14.0);
            if ui.button("Launch Game").clicked() {
                match launcher::launch_or_signal(settings, game_root, game_bin, settings_path) {
                    Ok(Some(pid)) => self.status = format!("launched Rust GTA2 (pid {})", pid),
                    Ok(None) => self.status = "Rust GTA2 already running — signaled reload (settings updated)".into(),
                    Err(e) => self.status = format!("launch failed: {e}"),
                }
            }

            ui.label(egui::RichText::new(&self.status).weak());
        });

        if committed {
            self.persist(settings, settings_path);
        }
    }
}
