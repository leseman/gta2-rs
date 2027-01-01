//! The setup screens: the sound, the language, the display and the controls.

use super::*;

impl GameApp {
    /// Audio setup: music (the engine's "CD" volume), sound effects and the
    /// radio station.
    ///
    /// The volume values are stored in the engine's `0..=127` range (`[sound]
    /// cd_vol` / `[sound] sfx_vol`, 127 = full).  afplay keeps the gain it was
    /// started with, so a new music volume is applied by stopping the current
    /// track; the update loop restarts it at the new gain.
    ///
    /// While this screen is open the selected radio station plays instead of
    /// the menu music, so the player can hear what they are choosing.  Back
    /// stops the preview and the normal menu track resumes.
    pub(in crate::game) fn show_audio_setup(&mut self, ui: &mut egui::Ui) {
        // The screen is drawn with the bitmap font of the game, like the
        // other menus: the title, the two sliders, the radio station and the
        // two buttons are all lines of the menu font.
        let labels = vec![
            "AUDIO SETUP".to_string(),
            "MUSIC VOLUME".to_string(),
            "SOUND EFFECTS".to_string(),
            "RADIO STATION".to_string(),
            "RESTORE DEFAULTS".to_string(),
            "BACK".to_string(),
        ];
        // Title, two labels, two readouts, the station, restore and back.
        let scale = self.menu_font_scale(ui, &labels, 8, 80.0);

        ui.add_space(MENU_TOP_SPACE);
        self.draw_centered_label(ui, "AUDIO SETUP", false, true, scale);
        ui.add_space(MENU_TITLE_SPACE);

        // Row navigation, like the other menus (0 = music, 1 = SFX,
        // 2 = radio station, 3 = Restore defaults, 4 = Back).
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.audio_row = if self.audio_row == 0 {
                4
            } else {
                self.audio_row - 1
            };
            self.play_sfx_id(SfxId::MenuUp);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.audio_row = (self.audio_row + 1) % 5;
            self.play_sfx_id(SfxId::MenuDown);
        }

        // Left/Right nudge the selected slider or step through the stations.
        // Consuming the keys keeps the widgets from also handling them.
        let step = ui.input_mut(|i| {
            if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                -4
            } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                4
            } else {
                0
            }
        });
        if step != 0 {
            match self.audio_row {
                0 => {
                    self.settings.cd_vol = self
                        .settings
                        .cd_vol
                        .min(127)
                        .saturating_add_signed(step)
                        .min(127);
                    self.audio_music_dirty = true;
                }
                1 => {
                    self.settings.sfx_vol = self
                        .settings
                        .sfx_vol
                        .min(127)
                        .saturating_add_signed(step)
                        .min(127);
                    self.audio_sfx_dirty = true;
                }
                2 => self.cycle_radio_station(step.signum()),
                _ => {}
            }
        }

        let (music_value, music) = self.draw_volume_slider(
            ui,
            "MUSIC VOLUME",
            self.audio_row == 0,
            self.settings.cd_vol,
            127,
            scale,
        );
        self.settings.cd_vol = music_value;
        if music.hovered {
            self.audio_row = 0;
        }
        ui.add_space(12.0);
        let (sfx_value, sfx) = self.draw_volume_slider(
            ui,
            "SOUND EFFECTS",
            self.audio_row == 1,
            self.settings.sfx_vol,
            127,
            scale,
        );
        self.settings.sfx_vol = sfx_value;
        if sfx.hovered {
            self.audio_row = 1;
        }

        if music.changed {
            self.audio_music_dirty = true;
        }
        if sfx.changed {
            self.audio_sfx_dirty = true;
        }

        // Radio station selector, scrolled like the area/bonus selector.
        ui.add_space(12.0);
        let radio = {
            let name = self.settings.radio_station_name();
            self.draw_selector(ui, &name, self.audio_row == 2, scale)
        };
        if radio.hovered {
            self.audio_row = 2;
        }
        if radio.left_clicked {
            self.cycle_radio_station(-1);
        }
        if radio.right_clicked {
            self.cycle_radio_station(1);
        }

        // Restore defaults: full volume for both sliders (0x7f = 127).
        ui.add_space(16.0);
        let mut restore = {
            let response =
                self.draw_centered_label(ui, "RESTORE DEFAULTS", self.audio_row == 3, true, scale);
            if response.hovered() {
                self.audio_row = 3;
            }
            response.clicked()
        };
        if self.audio_row == 3 {
            // Consume Enter so a focused Back button does not also fire.
            restore |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }

        if restore {
            self.settings.cd_vol = DEFAULT_VOLUME;
            self.settings.sfx_vol = DEFAULT_VOLUME;
            self.audio_music_dirty = false;
            self.audio_sfx_dirty = false;
            self.restart_music_at_new_volume();
            self.play_sfx_id(SfxId::MenuSelect);
            self.save_settings();
        } else {
            // Apply and persist once the interaction ends: dragging or
            // holding an arrow key would otherwise restart the music on every
            // frame.
            let adjusting = music.dragged
                || sfx.dragged
                || ui.input(|i| {
                    i.key_down(egui::Key::ArrowLeft) || i.key_down(egui::Key::ArrowRight)
                });
            if !adjusting {
                let mut persist = false;
                if self.audio_music_dirty {
                    self.audio_music_dirty = false;
                    self.restart_music_at_new_volume();
                    persist = true;
                }
                if self.audio_sfx_dirty {
                    self.audio_sfx_dirty = false;
                    // Preview the new level with the menu select sound.
                    self.play_sfx_id(SfxId::MenuSelect);
                    persist = true;
                }
                if persist {
                    self.save_settings();
                }
            }
        }

        // Back: a normal row, navigable with the arrow keys and selected with
        // Enter, like every other menu.
        ui.add_space(12.0);
        let mut back = {
            let response = self.draw_centered_label(ui, "BACK", self.audio_row == 4, true, scale);
            if response.hovered() {
                self.audio_row = 4;
            }
            response.clicked()
        };
        if self.audio_row == 4 {
            back |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            let mut persist = false;
            if self.audio_music_dirty {
                self.audio_music_dirty = false;
                self.restart_music_at_new_volume();
                persist = true;
            }
            if self.audio_sfx_dirty {
                self.audio_sfx_dirty = false;
                persist = true;
            }
            if persist {
                self.save_settings();
            }
            self.play_sfx_id(SfxId::MenuBack);
            self.menu_back();
        }
    }

    /// Language setup: pick the language used for GXT-translated text.
    ///
    /// The list is driven by [`LANGUAGES`].  Some rebuild-specific text is
    /// hard-coded in English, so not every string changes with the language.
    pub(in crate::game) fn show_language_setup(&mut self, ui: &mut egui::Ui) {
        let mut entries: Vec<MenuEntry> = LANGUAGES
            .iter()
            .map(|(_, name)| MenuEntry::new(*name))
            .collect();
        entries.push(MenuEntry::new("Back"));

        match self.draw_menu(ui, Some("LANGUAGE SETUP"), &entries) {
            MenuNav::Select(i) if i < LANGUAGES.len() => {
                self.set_language(LANGUAGES[i].0);
            }
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    /// Display setup: choose the gameplay lighting and brightness.
    ///
    /// The lighting mode is a `< value >` selector (like the radio station
    /// selector) so more display options can be added here later.  Noon and
    /// Dusk are fixed; "Time based" follows the in-game clock (Noon
    /// 06:00–17:59, Dusk 18:00–05:59) and can switch mid-level because the
    /// renderer evaluates its lighting flag every frame.
    ///
    /// Brightness is a gamma-like correction applied to the lighting pass,
    /// allowing finer control than the binary Noon/Dusk switch.
    pub(in crate::game) fn show_display_setup(&mut self, ui: &mut egui::Ui) {
        // The screen is drawn with the bitmap font of the game, like the
        // other menus.
        let labels = vec![
            "DISPLAY SETUP".to_string(),
            "LIGHTING".to_string(),
            "BRIGHTNESS".to_string(),
            "FIELD OF VIEW".to_string(),
            "TEXT SPEED".to_string(),
            "MINIMAP".to_string(),
            "MINIMAP STYLE".to_string(),
            "MINIMAP ONLY".to_string(),
            "RESTORE DEFAULTS".to_string(),
            "BACK".to_string(),
        ];
        // Title, the lighting selector, the brightness label and readout,
        // the field-of-view label and readout, the text speed label and
        // readout, the minimap, style and only selectors (one line
        // each, like the lighting), restore and back: thirteen text
        // lines, plus the three sliders (3 x 12px) and their gaps
        // (3 x 3px) as the extra height the scale fit must reserve (45).
        // The reserve counts twelve lines: the selector rows space a
        // little wider than the formula's entry spacing, and counting
        // only eight lines sized the font too large and pushed BACK
        // past the window bottom (486.8 in a 480px window).
        let scale = self.menu_font_scale(ui, &labels, 12, 45.0);

        // The densest screen of the menus: with the minimap rows it no
        // longer fits the picture's text area at the smallest font
        // scale, so its top stands closer to the title and its sliders
        // thinner than the other screens'.
        ui.add_space(24.0);
        self.draw_centered_label(ui, "DISPLAY SETUP", false, true, scale);
        ui.add_space(14.0);

        // Nine rows: Lighting selector (0), Brightness (1), Field of view
        // (2), Text speed (3), Minimap (4), Minimap style (5), Minimap
        // only (6), Restore defaults (7), Back (8).
        let n_rows = 9;
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.menu_selected = if self.menu_selected == 0 {
                n_rows - 1
            } else {
                self.menu_selected - 1
            };
            self.play_sfx_id(SfxId::MenuUp);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.menu_selected = (self.menu_selected + 1) % n_rows;
            self.play_sfx_id(SfxId::MenuDown);
        }

        // Lighting selector (row 0).
        if self.menu_selected == 0 {
            // Left/Right step through the lighting modes.
            let step = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    -1
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    1
                } else {
                    0
                }
            });
            if step != 0 {
                let next = next_lighting_mode(self.settings.lighting_mode, step);
                self.set_lighting_mode(next);
            }
        }

        // Row 0: Lighting selector (like radio stations).
        let row = self.menu_selected;
        let selector = {
            let name = self.settings.lighting_mode.label();
            self.draw_selector(ui, name, row == 0, scale)
        };
        if selector.hovered {
            self.menu_selected = 0;
        }
        if selector.left_clicked {
            let next = next_lighting_mode(self.settings.lighting_mode, -1);
            self.set_lighting_mode(next);
        }
        if selector.right_clicked {
            let next = next_lighting_mode(self.settings.lighting_mode, 1);
            self.set_lighting_mode(next);
        }

        // Row 1: Brightness slider (horizontal, like the audio sliders).
        // In the original, "gamma" is effectively a brightness control (0=dark, 30=bright).
        // We'll expose it as "Brightness" for clarity, but persist it as "gamma" for compat.
        let brightness_selected = row == 1;
        self.draw_centered_label(ui, "BRIGHTNESS", brightness_selected, true, scale);
        ui.add_space(1.0);

        let mut hovered = false;
        let mut dragged = false;
        {
            // Red accent for the filled track and the handle.
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = egui::Color32::RED;
            visuals.widgets.hovered.bg_fill = egui::Color32::RED;
            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(255, 96, 96);
            visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;

            let mut value = self.settings.gamma.clamp(0, 30);
            let response = ui.add_sized(
                egui::vec2(320.0, 12.0),
                egui::Slider::new(&mut value, 0..=30).show_value(false),
            );
            let is_dragged = response.dragged();
            if response.changed() {
                self.settings.gamma = value;
                // Update brightness in renderer for live feedback.
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
                }
            }
            hovered = response.hovered();
            dragged = is_dragged;
        }
        ui.add_space(1.0);
        let percent = format!("{}%", self.settings.gamma * 100 / 30);
        self.draw_centered_label(ui, &percent, brightness_selected, true, scale);

        // Arrow keys for brightness when row 1 is selected.
        if !dragged && self.menu_selected == 1 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.settings.gamma = self.settings.gamma.saturating_sub(4);
                self.apply_brightness();
                self.save_settings();
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.settings.gamma = (self.settings.gamma + 4).min(30);
                self.apply_brightness();
                self.save_settings();
            }
        }

        // Restore defaults for brightness when row 1 is selected.
        if self.menu_selected == 1 && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.settings.gamma = 10;
            self.apply_brightness();
            self.save_settings();
        }
        if hovered {
            self.menu_selected = 1;
        }

        // Row 2: Field of view slider - the cap of the automatic field of
        // view, in multiples of the classic 640-wide view (stored in
        // tenths: 10 is the classic framing, 25 the default 2.5x).
        let fov_selected = row == 2;
        self.draw_centered_label(ui, "FIELD OF VIEW", fov_selected, true, scale);
        ui.add_space(1.0);

        let (fov_hovered, fov_dragged) = {
            // The same red accent as the brightness slider.
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = egui::Color32::RED;
            visuals.widgets.hovered.bg_fill = egui::Color32::RED;
            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(255, 96, 96);
            visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;

            let mut value = self.settings.field_of_view.clamp(10, 40);
            let response = ui.add_sized(
                egui::vec2(320.0, 12.0),
                egui::Slider::new(&mut value, 10..=40).show_value(false),
            );
            let dragged = response.dragged();
            if response.changed() {
                self.settings.field_of_view = value;
                // Live feedback when a map is loaded (the menu usually has
                // none; it applies on the next load).
                self.apply_field_of_view();
            }
            (response.hovered(), dragged)
        };
        ui.add_space(1.0);
        let fov_text = format!("{:.1}x", self.settings.field_of_view as f32 / 10.0);
        self.draw_centered_label(ui, &fov_text, fov_selected, true, scale);

        // Arrow keys for the field of view when row 2 is selected.
        if !fov_dragged && self.menu_selected == 2 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.settings.field_of_view = self.settings.field_of_view.saturating_sub(1);
                self.apply_field_of_view();
                self.save_settings();
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.settings.field_of_view = (self.settings.field_of_view + 1).min(40);
                self.apply_field_of_view();
                self.save_settings();
            }
        }

        // Restore the default field of view when row 2 is selected.
        if self.menu_selected == 2 && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.settings.field_of_view = 25;
            self.apply_field_of_view();
            self.save_settings();
        }
        if fov_hovered {
            self.menu_selected = 2;
        }

        // Row 3: Text speed slider (1 slow … 5 fast, default 3).
        let text_speed_selected = self.menu_selected == 3;
        self.draw_centered_label(ui, "TEXT SPEED", text_speed_selected, true, scale);
        ui.add_space(1.0);

        let mut hovered = false;
        let mut dragged = false;
        {
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = egui::Color32::RED;
            visuals.widgets.hovered.bg_fill = egui::Color32::RED;
            visuals.widgets.active.bg_fill = egui::Color32::from_rgb(255, 96, 96);
            visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
            visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;

            let mut value = self.settings.text_speed.clamp(1, 5);
            let response = ui.add_sized(
                egui::vec2(320.0, 12.0),
                egui::Slider::new(&mut value, 1..=5).show_value(false),
            );
            if response.changed() {
                self.settings.text_speed = value;
                self.apply_text_speed();
            }
            hovered = response.hovered();
            dragged = response.dragged();
        }
        ui.add_space(1.0);
        let speed_text = format!("{}", self.settings.text_speed);
        self.draw_centered_label(ui, &speed_text, text_speed_selected, true, scale);

        // Arrow keys for text speed when row 3 is selected.
        if !dragged && self.menu_selected == 3 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.settings.text_speed = self.settings.text_speed.saturating_sub(1);
                self.apply_text_speed();
                self.save_settings();
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.settings.text_speed = (self.settings.text_speed + 1).min(5);
                self.apply_text_speed();
                self.save_settings();
            }
        }

        // Restore the default text speed when row 3 is selected.
        if self.menu_selected == 3 && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.settings.text_speed = 3;
            self.apply_text_speed();
            self.save_settings();
        }
        if hovered {
            self.menu_selected = 3;
        }

        // Row 4: Minimap (< MINIMAP ON/OFF >, one line like the lighting
        // selector; the port's DISPLAY > MINIMAP).
        let minimap_selected = self.menu_selected == 4;
        let minimap_value = if self.settings.minimap {
            "MINIMAP ON"
        } else {
            "MINIMAP OFF"
        };
        let selector = self.draw_selector(ui, minimap_value, minimap_selected, scale);
        if selector.hovered {
            self.menu_selected = 4;
        }
        let minimap_toggled = selector.left_clicked || selector.right_clicked;
        let minimap_toggled = if minimap_selected {
            minimap_toggled
                || ui.input_mut(|i| {
                    i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                        || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                })
        } else {
            minimap_toggled
        };
        if minimap_toggled {
            self.settings.minimap = !self.settings.minimap;
            self.save_settings();
        }

        // Row 5: Minimap style (< MINIMAP STYLE SCANNER/RADAR >, inert
        // while the minimap is off, like the port's greyed row).
        let style_enabled = self.settings.minimap;
        let style_selected = self.menu_selected == 5;
        let style_value = if self.settings.minimap_skin == 0 {
            "MINIMAP STYLE SCANNER"
        } else {
            "MINIMAP STYLE RADAR"
        };
        let selector = self.draw_selector(ui, style_value, style_selected && style_enabled, scale);
        if selector.hovered {
            self.menu_selected = 5;
        }
        let style_stepped = style_enabled
            && (selector.left_clicked
                || selector.right_clicked
                || (style_selected
                    && ui.input_mut(|i| {
                        if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                            -1
                        } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                            1
                        } else {
                            0
                        }
                    }) != 0));
        if style_stepped {
            self.settings.minimap_skin = 1 - self.settings.minimap_skin.clamp(0, 1);
            self.save_settings();
        }

        // Row 6: Minimap only (< MINIMAP ONLY ON/OFF >: the game's
        // arrows hidden, the phones and targets on the minimap alone;
        // inert with the minimap off).
        let only_selected = self.menu_selected == 6;
        let only_value = if self.settings.minimap_only {
            "MINIMAP ONLY ON"
        } else {
            "MINIMAP ONLY OFF"
        };
        let selector = self.draw_selector(ui, only_value, only_selected && style_enabled, scale);
        if selector.hovered {
            self.menu_selected = 6;
        }
        let only_toggled = style_enabled
            && (selector.left_clicked
                || selector.right_clicked
                || (only_selected
                    && ui.input_mut(|i| {
                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                            || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                    })));
        if only_toggled {
            self.settings.minimap_only = !self.settings.minimap_only;
            self.save_settings();
        }

        // Row 7: Restore defaults.
        let mut restore = {
            let response = self.draw_centered_label(
                ui,
                "RESTORE DEFAULTS",
                self.menu_selected == 7,
                true,
                scale,
            );
            if response.hovered() {
                self.menu_selected = 7;
            }
            response.clicked()
        };
        if self.menu_selected == 7 {
            restore |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if restore {
            self.settings.lighting_mode = LightingMode::TimeBased;
            self.settings.gamma = 10;
            self.settings.field_of_view = 25;
            self.settings.text_speed = 3;
            self.settings.minimap = true;
            self.settings.minimap_only = false;
            self.settings.minimap_skin = 0;
            self.apply_lighting_mode();
            self.apply_field_of_view();
            self.apply_text_speed();
            self.save_settings();
            self.play_sfx_id(SfxId::MenuSelect);
            self.status = "Display settings restored to defaults".into();
            self.menu_selected = 0; // Reset cursor
        }

        // Row 8: Back.
        ui.add_space(8.0);
        let mut back = {
            let response =
                self.draw_centered_label(ui, "BACK", self.menu_selected == 8, true, scale);
            if response.hovered() {
                self.menu_selected = 8;
            }
            response.clicked()
        };
        if self.menu_selected == 8 {
            back |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.save_settings();
            self.menu_back();
        }
    }

    /// Control settings screen — remap keyboard bindings.
    pub(in crate::game) fn show_control_settings(&mut self, ui: &mut egui::Ui) {
        // Available remappable actions mapped to the game's Settings dik fields.
        // Each entry: (display name, field getter, field setter).
        let actions: &[(&str, &dyn Fn(&Settings) -> u16, &dyn Fn(&mut Settings, u16))] = &[
            (
                "Forward",
                &|s: &Settings| s.move_forward_dik,
                &|s: &mut Settings, v: u16| s.move_forward_dik = v,
            ),
            (
                "Backward",
                &|s: &Settings| s.move_backward_dik,
                &|s: &mut Settings, v: u16| s.move_backward_dik = v,
            ),
            (
                "Strafe Left",
                &|s: &Settings| s.turn_left_dik,
                &|s: &mut Settings, v: u16| s.turn_left_dik = v,
            ),
            (
                "Strafe Right",
                &|s: &Settings| s.turn_right_dik,
                &|s: &mut Settings, v: u16| s.turn_right_dik = v,
            ),
            (
                "Attack (Fire)",
                &|s: &Settings| s.attack_dik,
                &|s: &mut Settings, v: u16| s.attack_dik = v,
            ),
            (
                "Jump",
                &|s: &Settings| s.jump_dik,
                &|s: &mut Settings, v: u16| s.jump_dik = v,
            ),
            (
                "Prev Weapon",
                &|s: &Settings| s.prev_weapon_dik,
                &|s: &mut Settings, v: u16| s.prev_weapon_dik = v,
            ),
            (
                "Next Weapon",
                &|s: &Settings| s.next_weapon_dik,
                &|s: &mut Settings, v: u16| s.next_weapon_dik = v,
            ),
            (
                "Special",
                &|s: &Settings| s.special_dik,
                &|s: &mut Settings, v: u16| s.special_dik = v,
            ),
            (
                "Radio Prev",
                &|s: &Settings| s.radio_prev_dik,
                &|s: &mut Settings, v: u16| s.radio_prev_dik = v,
            ),
            (
                "Radio Next",
                &|s: &Settings| s.radio_next_dik,
                &|s: &mut Settings, v: u16| s.radio_next_dik = v,
            ),
        ];

        // The screen is drawn with the bitmap font of the game, like the
        // other menus.  All the texts of the screen have to fit into the
        // window, so they are collected before the size of the font is
        // known.
        let mut labels = vec![
            "CONTROL SETTINGS".to_string(),
            "RESTORE DEFAULTS".to_string(),
            "BACK".to_string(),
            "ARROW KEYS: NAVIGATE".to_string(),
            "ENTER: REMAP   ESC: BACK".to_string(),
            "PRESS A KEY - ESC TO CANCEL".to_string(),
        ];
        for (name, getter, _) in actions.iter() {
            let dik = getter(&self.settings);
            let key = self.dik_name(dik).unwrap_or_else(|| format!("{dik:#06x}"));
            labels.push(format!("{name}: {key}"));
        }
        // Title, the ten bindings, the two hint lines, restore and back.
        let scale = self.menu_font_scale(ui, &labels, 15, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        self.draw_centered_label(ui, "CONTROL SETTINGS", false, true, scale);
        ui.add_space(MENU_TITLE_SPACE);

        let n_actions = actions.len();
        // Navigable rows: the bindings, then Restore defaults, then Back.
        let restore_row = n_actions;
        let back_row = n_actions + 1;
        let n_rows = n_actions + 2;
        if self.options_row >= n_rows {
            self.options_row = 0;
        }

        // Arrow-key navigation (wraps, like the other menus).  While a key
        // capture is armed the arrows are remapped instead.
        if self.options_capture.is_none() {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                self.options_row = if self.options_row == 0 {
                    n_rows - 1
                } else {
                    self.options_row - 1
                };
                self.play_sfx_id(SfxId::MenuUp);
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                self.options_row = (self.options_row + 1) % n_rows;
                self.play_sfx_id(SfxId::MenuDown);
            }
        }

        // If a capture is armed, poll for key press
        if let Some(slot) = self.options_capture {
            ui.add_space(6.0);
            self.draw_centered_label(ui, "PRESS A KEY - ESC TO CANCEL", false, true, scale);
            ui.add_space(6.0);

            let events: Vec<egui::Event> = ui.input(|i| i.events.clone());
            for event in events {
                match event {
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    } => {
                        self.options_capture = None;
                        self.play_sfx_id(SfxId::MenuBack);
                        // Consume the key so the Back handler below does not
                        // also treat this Escape as "leave the screen".
                        ui.ctx().input_mut(|i| {
                            i.consume_key(egui::Modifiers::default(), egui::Key::Escape);
                        });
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
                        // Check duplicate against all current dik values
                        let all_diks: Vec<u16> =
                            actions.iter().map(|(_, g, _)| g(&self.settings)).collect();
                        if let Some(pos) = all_diks.iter().position(|&d| d == dik) {
                            if pos != slot {
                                let other_name = actions[pos].0;
                                // The status line is drawn with the bitmap
                                // font of the game, which has no em dash.
                                self.status = format!(
                                    "{} is already bound to {} - rejected",
                                    other_name,
                                    self.dik_name(dik).unwrap_or_default(),
                                );
                                continue; // stay armed
                            }
                        }
                        actions[slot].2(&mut self.settings, dik);
                        self.options_capture = None;
                        self.save_settings();
                        self.play_sfx_id(SfxId::MenuSelect);
                        self.status = format!(
                            "{}: {}",
                            actions[slot].0,
                            self.dik_name(dik).unwrap_or_default(),
                        );
                        return;
                    }
                    _ => {}
                }
            }
        } else {
            ui.add_space(6.0);
            self.draw_centered_label(ui, "ARROW KEYS: NAVIGATE", false, true, scale);
            self.draw_centered_label(ui, "ENTER: REMAP   ESC: BACK", false, true, scale);
            ui.add_space(6.0);
        }

        // List of actions with current bindings
        for (i, (name, getter, _)) in actions.iter().enumerate() {
            let selected = self.options_row == i;
            let dik = getter(&self.settings);
            let key = self.dik_name(dik).unwrap_or_else(|| format!("{dik:#06x}"));
            // The name and the key are drawn with the bitmap font of the
            // game, like the rest of the frontend.  The font has no square
            // brackets, so the key follows the name after a colon.
            let label_text = format!("{name}: {key}");
            let response = self.draw_centered_label(ui, &label_text, selected, true, scale);
            if response.hovered() {
                self.options_row = i;
            }
            // Mouse click on the row, or Enter while it is selected, arms the
            // key capture.  Checking the row's own response avoids a click on
            // another widget (Restore/Back) arming a binding by accident.
            let enter = selected
                && self.options_capture.is_none()
                && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (response.clicked() || enter) && self.options_capture.is_none() {
                self.options_capture = Some(i);
                self.play_sfx_id(SfxId::MenuSelect);
            }
        }

        // Restore defaults: a normal row, navigable with the arrow keys and
        // selected with Enter, styled like the other menus (no divider or
        // framed button).
        ui.add_space(20.0);
        let mut restore = {
            let response = self.draw_centered_label(
                ui,
                "RESTORE DEFAULTS",
                self.options_row == restore_row,
                true,
                scale,
            );
            if response.hovered() {
                self.options_row = restore_row;
            }
            response.clicked()
        };
        if self.options_row == restore_row {
            restore |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if restore {
            self.settings.move_forward_dik = 0xC8;
            self.settings.move_backward_dik = 0xD0;
            self.settings.turn_left_dik = 0xCB;
            self.settings.turn_right_dik = 0xCD;
            self.settings.attack_dik = 0x1D;
            self.settings.jump_dik = 0x39;
            self.settings.prev_weapon_dik = 0x2C;
            self.settings.next_weapon_dik = 0x2D;
            self.settings.radio_prev_dik = 0x1A;
            self.settings.radio_next_dik = 0x1B;
            self.save_settings();
            self.play_sfx_id(SfxId::MenuSelect);
            self.status = "Control bindings reset to defaults".into();
        }

        // Back: a normal row, navigable with the arrow keys and selected with
        // Enter.
        ui.add_space(12.0);
        let mut back = {
            let response =
                self.draw_centered_label(ui, "BACK", self.options_row == back_row, true, scale);
            if response.hovered() {
                self.options_row = back_row;
            }
            response.clicked()
        };
        if self.options_row == back_row {
            back |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.options_view = OptionsView::CategorySelect;
            self.options_row = 0;
            self.options_capture = None;
            self.menu_back();
        }

        ui.add_space(20.0);
        if !self.status.is_empty() {
            let status = self.status.clone();
            self.draw_centered_label(ui, &status, false, true, scale);
        }
    }
}
