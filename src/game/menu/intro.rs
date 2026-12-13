//! The intro movie, the high scores, the name of the player and the credits.

use super::*;

impl GameApp {
    /// Build the credits roll text lines.
    ///
    /// The original game reads the roll from the GXT entry `credits` and
    /// parses the colour codes of the text at run time; the entry holds the
    /// whole roll of the original game.  When the entry is missing - the
    /// game data is not there, for example - a short roll is used instead,
    /// so the screen still shows something.
    pub(in crate::game) fn credits_data(&self) -> Vec<CreditsLine> {
        if let Some(text) = self.gxt.get("credits") {
            let lines = parse_credits(text);
            if !lines.is_empty() {
                return lines;
            }
        }
        Self::credits_fallback_data()
    }

    /// The short roll of the credits for a game without the GXT file.
    fn credits_fallback_data() -> Vec<CreditsLine> {
        const FALLBACK: &[(CreditsColor, &str)] = &[
            (CreditsColor::White, "A ROCKSTAR"),
            (CreditsColor::White, "PRODUCTION OF A"),
            (CreditsColor::White, "DMA DESIGN GAME"),
            (CreditsColor::White, ""),
            (CreditsColor::Cyan, "GTA2"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "GRAND THEFT AUTO 2"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "PRODUCERS"),
            (CreditsColor::Blue, "Phil Campbell"),
            (CreditsColor::Blue, "Gary Penn"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "DIRECTORS"),
            (CreditsColor::Blue, "DMA Design"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "PROGRAMMING"),
            (CreditsColor::Blue, "Adam Ryland"),
            (CreditsColor::Blue, "Mike Dailly"),
            (CreditsColor::Blue, "Steve Hammond"),
            (CreditsColor::Blue, "Gary Thornton"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "ART AND DESIGN"),
            (CreditsColor::Blue, "Steve Jackson"),
            (CreditsColor::Blue, "Jackie Malton"),
            (CreditsColor::Blue, "Tim Walker"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "SOUND AND MUSIC"),
            (CreditsColor::Blue, "Craig Conner"),
            (CreditsColor::Blue, "Lee Fraser"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "SPECIAL THANKS"),
            (CreditsColor::Blue, "Rockstar Games"),
            (CreditsColor::Blue, "Take-Two Interactive"),
            (CreditsColor::White, ""),
            (CreditsColor::Cyan, "GTA2"),
            (CreditsColor::White, ""),
            (CreditsColor::White, "(C) 1999"),
            (CreditsColor::White, "ROCKSTAR GAMES"),
        ];
        FALLBACK
            .iter()
            .map(|(color, text)| CreditsLine {
                color: *color,
                text: (*text).to_string(),
                space_before: 0.0,
            })
            .collect()
    }

    /// Start the credits roll.  Stops menu music, starts the credits music
    /// (A.wav), and resets scroll state.
    pub(in crate::game) fn start_credits(&mut self) {
        self.stop_menu_music();
        self.stop_ambient_music();
        self.credits_lines = self.credits_data();
        self.credits_scroll = 0.0;
        self.game_active = false;
        self.menu_stack.clear();
        self.screen = Screen::Credits;
        self.start_credits_music();
    }

    /// Draw the intro/main menu — vertical list matching the original GTA2.
    ///
    /// The rows are drawn with the bitmap font of the game, like the other
    /// menus: the selected row is red and has the arrows of the original
    /// around it.
    pub(in crate::game) fn show_intro(&mut self, ui: &mut egui::Ui) {
        // PLAYER — with left/right slot indicators
        let slot = &self.player_slots[self.selected_slot];
        let player_label = if slot.name.is_empty() {
            if slot.index == 0 {
                self.label("charctr", "PLAYER").to_string()
            } else {
                format!("Player {}", slot.index)
            }
        } else {
            slot.name.clone()
        };

        // RESUME SAVED STATUS — grayed out if no active player
        let resume_active = slot.active || !slot.name.is_empty();
        let resume_text = self.label("savepos", "RESUME SAVED STATUS").to_string();
        let hs_text = self.label("hi_scre", "VIEW HIGH SCORES").to_string();
        let area_text = self.label("strtlev", "START PLAY IN AREA").to_string();
        let bonus_text = self.bonus_stage_label();
        let area_num = (self.area_cursor + 1).to_string();
        let bonus_letter = BONUS_LETTERS[self.bonus_cursor].to_string();

        // The title, the five rows and the two values under their rows.
        let labels = vec![
            "GTA2".to_string(),
            player_label.clone(),
            resume_text.clone(),
            hs_text.clone(),
            area_text.clone(),
            area_num.clone(),
            bonus_text.clone(),
            bonus_letter.clone(),
            // The selected row has the arrows of the original around it, so
            // it has to fit into the window as well.
            format!("< {resume_text} >"),
            format!("< {area_text} >"),
            format!("< {bonus_text} >"),
        ];
        let scale = self.menu_font_scale(ui, &labels, 8, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, "GTA2", false, true, scale);
        });
        ui.add_space(MENU_TITLE_SPACE);

        // Highlight the currently selected menu item
        let player_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 0;

        let player_response = self.draw_menu_label(
            ui,
            &if player_selected {
                format!("< {player_label} >")
            } else {
                player_label.clone()
            },
            player_selected,
            true,
            scale,
        );
        if player_response.hovered() {
            self.intro_selected = 0;
        }
        if player_response.clicked() {
            self.play_sfx_id(SfxId::MenuSelect);
        }

        ui.add_space(MENU_ENTRY_SPACING);

        let resume_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 1;
        let resume_response =
            self.draw_menu_label(ui, &resume_text, resume_selected, resume_active, scale);
        if resume_response.hovered() {
            self.intro_selected = 1;
        }
        if resume_response.clicked() {
            self.play_sfx_id(SfxId::MenuSelect);
        }

        ui.add_space(MENU_ENTRY_SPACING);

        // VIEW HIGH SCORES
        let hs_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 2;
        let hs_response = self.draw_menu_label(ui, &hs_text, hs_selected, true, scale);
        if hs_response.hovered() {
            self.intro_selected = 2;
        }
        if hs_response.clicked() {
            self.play_sfx_id(SfxId::MenuSelect);
        }

        ui.add_space(MENU_ENTRY_SPACING);

        // START PLAY IN AREA — capped to areas 1..=3. Left/right scrolls only
        // between the 3 areas when this item is selected.
        let area_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 3;
        let area_response = self.draw_menu_label(
            ui,
            &if area_selected {
                format!("< {area_text} >")
            } else {
                area_text.clone()
            },
            area_selected,
            true,
            scale,
        );
        if area_response.hovered() {
            self.intro_selected = 3;
        }
        if area_response.clicked() {
            self.play_sfx_id(SfxId::MenuSelect);
        }
        // Area number 1..=3. Only 1, 2, 3 are available.
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &area_num, area_selected, true, scale);
        });

        ui.add_space(MENU_ENTRY_SPACING);

        // BONUS STAGE — separate menu item, options A..=I. Left/right scrolls
        // only between the 9 bonus stages when this item is selected.
        let bonus_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 4;
        let bonus_response = self.draw_menu_label(
            ui,
            &if bonus_selected {
                format!("< {bonus_text} >")
            } else {
                bonus_text.clone()
            },
            bonus_selected,
            true,
            scale,
        );
        if bonus_response.hovered() {
            self.intro_selected = 4;
        }
        if bonus_response.clicked() {
            self.play_sfx_id(SfxId::MenuSelect);
        }
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &bonus_letter, bonus_selected, true, scale);
        });

        ui.add_space(MENU_BOTTOM_SPACE);

        // Key legend at bottom — only when the player-selection entry is the
        // top/selected option (Enter edits the name, Delete deletes the player).
        if matches!(self.screen, Screen::Intro) && self.intro_selected == 0 {
            ui.label(
                egui::RichText::new(format!(
                    "{}: {}   {}: {}",
                    self.label("ent_i", "ENTER"),
                    self.label("edtname", "EDIT NAME"),
                    self.label("del_i", "DELETE"),
                    self.label("clrchar", "DELETE PLAYER")
                ))
                .weak()
                .small(),
            );
        }

        // Handle keyboard input for menu navigation
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            if self.intro_selected > 0 {
                self.intro_selected -= 1;
            }
            self.play_sfx_id(SfxId::MenuUp);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            if self.intro_selected < 4 {
                self.intro_selected += 1;
            }
            self.play_sfx_id(SfxId::MenuDown);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            match self.intro_selected {
                0 => {
                    // Scroll player slots left
                    if self.selected_slot > 0 {
                        self.selected_slot -= 1;
                    }
                }
                3 => {
                    // Scroll START PLAY IN AREA between areas 1..=3 only.
                    let prev = self.area_cursor;
                    self.area_cursor = (self.area_cursor + 2) % 3;
                    if self.area_cursor != prev {
                        self.high_scores = load_high_scores(&self.game_root, self.area_cursor);
                    }
                }
                4 => {
                    // Scroll BONUS STAGE between letters A..=I only.
                    self.bonus_cursor = (self.bonus_cursor + 8) % 9;
                    // bonus_cursor does not affect high scores.
                }
                _ => {}
            }
            self.play_sfx_id(SfxId::MenuLeft);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            match self.intro_selected {
                0 => {
                    // Scroll player slots right
                    if self.selected_slot < self.player_slots.len() - 1 {
                        self.selected_slot += 1;
                    }
                }
                3 => {
                    // Scroll START PLAY IN AREA between areas 1..=3 only.
                    let prev = self.area_cursor;
                    self.area_cursor = (self.area_cursor + 1) % 3;
                    if self.area_cursor != prev {
                        self.high_scores = load_high_scores(&self.game_root, self.area_cursor);
                    }
                }
                4 => {
                    // Scroll BONUS STAGE between letters A..=I only.
                    self.bonus_cursor = (self.bonus_cursor + 1) % 9;
                    // bonus_cursor does not affect high scores.
                }
                _ => {}
            }
            self.play_sfx_id(SfxId::MenuRight);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx_id(SfxId::MenuSelect);
            match self.intro_selected {
                0 => {
                    // PLAYER selected — enter name editing
                    let slot = &self.player_slots[self.selected_slot];
                    if slot.active || !slot.name.is_empty() {
                        // Edit existing name
                        self.edit_name = slot.name.clone();
                        self.screen = Screen::EditName;
                    } else {
                        // Empty slot — start new name
                        self.edit_name = String::new();
                        self.screen = Screen::EditName;
                    }
                }
                1 => {
                    // RESUME SAVED STATUS — not implemented yet
                }
                2 => {
                    // VIEW HIGH SCORES
                    self.screen = Screen::ViewHighScores;
                }
                3 => {
                    // START PLAY IN AREA — area_cursor: 0..=2 -> wil / ste / bil.
                    self.start_area(self.area_cursor);
                }
                4 => {
                    // BONUS STAGE — bonus_cursor: 0..=8 -> stages A..=I.
                    self.start_bonus(self.bonus_cursor);
                }
                _ => {}
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            if self.intro_selected == 0 {
                let slot = &self.player_slots[self.selected_slot];
                if slot.active || !slot.name.is_empty() {
                    // Delete player -> ask for confirmation first.
                    self.delete_confirm_slot = self.selected_slot;
                    self.delete_confirm_back = Screen::Intro;
                    self.delete_confirm_choice = 0; // start on "YEAH!"
                    self.screen = Screen::DeleteConfirm;
                    self.play_sfx_id(SfxId::MenuSelect);
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.screen = self.menu_stack.pop().unwrap_or(Screen::Title);
            self.menu_selected = 0;
        }
    }

    /// Draw the "View High Scores" screen — scrollable area selector.
    ///
    /// The title and the heading of the area are drawn with the bitmap font
    /// of the game; the list of the scores stays plain egui text.
    pub(in crate::game) fn show_high_scores(&mut self, ui: &mut egui::Ui) {
        let area_name = self.areas[self.selected_high_score_area].clone();
        let labels = vec![
            self.label("hi_scre", "VIEW HIGH SCORES"),
            area_name.clone(),
            self.label("hi_for", "HIGH SCORES FOR AREA"),
        ];
        let scale = self.menu_font_scale(ui, &labels, 3, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        ui.vertical_centered(|ui| {
            self.draw_menu_label(
                ui,
                &self.label("hi_scre", "VIEW HIGH SCORES"),
                false,
                true,
                scale,
            );
        });
        ui.add_space(MENU_TITLE_SPACE);

        // Area header with "HIGH SCORES FOR AREA" text
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &area_name, false, true, scale);
            ui.add_space(MENU_ENTRY_SPACING);
            self.draw_menu_label(
                ui,
                &self.label("hi_for", "HIGH SCORES FOR AREA"),
                false,
                true,
                scale,
            );
        });

        ui.add_space(24.0);

        // Score list - simple vertical list
        for score in &self.high_scores {
            ui.horizontal(|ui| {
                ui.label(&score.name);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(format!("{}", score.score)).monospace());
                });
            });
        }
        if self.high_scores.is_empty() {
            ui.label(format!("No scores for area {}", area_name));
        }

        ui.add_space(32.0);

        // Handle keyboard input
        if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
            if self.selected_high_score_area > 0 {
                self.selected_high_score_area -= 1;
                self.high_scores = load_high_scores(&self.game_root, self.selected_high_score_area);
            }
            self.play_sfx_id(SfxId::MenuLeft);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            if self.selected_high_score_area < self.areas.len() - 1 {
                self.selected_high_score_area += 1;
                self.high_scores = load_high_scores(&self.game_root, self.selected_high_score_area);
            }
            self.play_sfx_id(SfxId::MenuRight);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.screen = Screen::Intro;
        }
    }

    /// Draw the edit name screen.
    ///
    /// The title and the name that is typed are drawn with the bitmap font
    /// of the game; the key legend underneath stays plain egui text.
    pub(in crate::game) fn show_edit_name(&mut self, ui: &mut egui::Ui) {
        let slot_label = self.player_slots[self.selected_slot].label(&self.gxt);
        // Show name with underscore cursor
        let display = if self.edit_name.is_empty() {
            "_".to_string()
        } else {
            format!("{}_", self.edit_name)
        };
        let labels = vec![
            self.label("edtnm_i", "EDIT NAME"),
            slot_label.clone(),
            display.clone(),
            "Back".to_string(),
        ];
        let scale = self.menu_font_scale(ui, &labels, 3, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &self.label("edtnm_i", "EDIT NAME"), false, true, scale);
        });
        ui.add_space(MENU_TITLE_SPACE);

        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &slot_label, false, true, scale);
        });
        ui.add_space(MENU_ENTRY_SPACING);

        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &display, false, true, scale);
        });
        ui.add_space(MENU_ENTRY_SPACING);

        ui.label(
            egui::RichText::new(format!(
                "{}: {}   {}: {}",
                self.label("ent_i", "ENTER"),
                self.label("edtname", "ENTER NAME"),
                self.label("bspc_i", "BACKSPACE"),
                self.label("delch_i", "DELETE LETTER")
            ))
            .weak()
            .small(),
        );

        // Handle text input
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx_id(SfxId::MenuSelect);
            if !self.edit_name.is_empty() {
                let slot = &mut self.player_slots[self.selected_slot];
                slot.name = self.edit_name.clone();
                slot.active = true;
                save_player_slot(&self.game_root, slot);
            }
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Backspace)) {
            self.play_sfx_id(SfxId::MenuBackspace);
            self.edit_name.pop();
        }
        // Capture text input
        for text in ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        }) {
            for c in text.chars() {
                if self.edit_name.len() < 8 && (c.is_alphanumeric() || c == ' ') {
                    self.edit_name.push(c);
                }
            }
        }

        ui.add_space(32.0);
        let mut back = false;
        ui.vertical_centered(|ui| {
            back = self
                .draw_menu_label(ui, "Back", false, true, scale)
                .clicked();
        });
        if back {
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
    }

    /// Delete the pending player slot and return to the previous screen.
    /// The slot's save state + name are cleared (the slot data is emptied).
    pub(in crate::game) fn confirm_delete_player(&mut self) {
        let index = self.delete_confirm_slot;
        delete_player_slot(&self.game_root, index);
        self.player_slots = load_player_slots(&self.game_root);
        if self.selected_slot >= self.player_slots.len() {
            self.selected_slot = self.player_slots.len().saturating_sub(1);
        }
        self.screen = self.delete_confirm_back;
    }

    /// Draw the delete-player confirmation screen. Shows the localized
    /// "DELETE PLAYER" title, the "ARE YOU SURE?" question, and the two
    /// toggleable options: "YEAH!" (GTA2 key `yes`) deletes the player, while
    /// "NO WAY!" (GTA2 key `no`) simply brings us back to the previous screen.
    pub(in crate::game) fn show_delete_confirm(&mut self, ui: &mut egui::Ui) {
        let yes_label = self.label("yes", "YEAH!").to_string();
        let no_label = self.label("no", "NO WAY!").to_string();
        let labels = vec![
            self.label("clrchar", "DELETE PLAYER"),
            yes_label.clone(),
            no_label.clone(),
        ];
        let scale = self.menu_font_scale(ui, &labels, 3, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        ui.vertical_centered(|ui| {
            self.draw_menu_label(
                ui,
                &self.label("clrchar", "DELETE PLAYER"),
                false,
                true,
                scale,
            );
        });
        ui.add_space(MENU_TITLE_SPACE);

        ui.vertical_centered(|ui| {
            let yes = self.delete_confirm_choice == 0;
            self.draw_menu_label(ui, &yes_label, yes, true, scale);
            ui.add_space(MENU_ENTRY_SPACING);
            let no = self.delete_confirm_choice == 1;
            self.draw_menu_label(ui, &no_label, no, true, scale);
        });

        ui.add_space(MENU_BOTTOM_SPACE);

        // Toggle between the two options (up/down), Enter picks the highlighted.
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.delete_confirm_choice = 0;
            self.play_sfx_id(SfxId::MenuUp);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.delete_confirm_choice = 1;
            self.play_sfx_id(SfxId::MenuDown);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx_id(SfxId::MenuSelect);
            if self.delete_confirm_choice == 0 {
                // YEAH! -> delete the player and return to the previous screen
                self.confirm_delete_player();
            } else {
                // NO WAY! -> just return to the previous screen
                self.screen = self.delete_confirm_back;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.screen = self.delete_confirm_back;
        }
    }

    /// Draw the credits roll — color-coded lines scrolling upward over a
    /// black background, matching the original GTA2 end credits.  Escape
    /// skips the roll; once every line has scrolled off the top the game
    /// exits.
    pub(in crate::game) fn show_credits(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let screen_rect = ui.available_rect_before_wrap();

        let dt = self.frame_dt;
        self.credits_scroll += CREDITS_SCROLL_SPEED * dt;

        self.paint_credits(ui, self.credits_scroll);

        // The header of the credits is drawn on top of the roll, like the
        // original does.
        self.paint_credits_mask(ui);

        // Any key, mouse button or touch skips the rest of the roll and
        // quits the game.
        if ctx.input(skip_pressed) {
            self.stop_menu_music();
            self.stop_credits_music();
            std::process::exit(0);
        }

        // When the last line has scrolled completely off the top, exit.
        if credits_finished(
            self.credits_scroll,
            credits_roll_height(&self.credits_lines),
            screen_rect.height(),
        ) {
            self.stop_menu_music();
            self.stop_credits_music();
            std::process::exit(0);
        }

        // Keep repainting for smooth scrolling.
        ctx.request_repaint();
    }

    /// The style of a line of the credits roll.
    ///
    /// The roll is drawn with one font of the front end style file; the
    /// colour of a line is the palette the font is drawn with, the way the
    /// engine swaps the palette of the font for the colour of the line.
    ///
    /// The advance of a space and the height of a line are read from the
    /// style file, the way the engine reads them.
    fn credits_style(&mut self, color: CreditsColor) -> TextStyle {
        let mut style =
            TextStyle::new(CREDITS_FONT, 1.0, egui::Color32::WHITE, CREDITS_LINE_HEIGHT)
                .with_uppercase(true)
                .with_color_mode(ColorMode::Multiply)
                .with_palette(credits_palette(color));
        if let Some(font) = self.menu_font() {
            if let Some(advance) = font.space_advance(CREDITS_FONT) {
                style.space_advance = Some(advance);
            }
            if let Some(height) = font.line_height(CREDITS_FONT) {
                style.fallback = egui::FontId::proportional(height);
            }
        }
        style
    }

    /// Paint the credits lines for the given scroll offset.  Split out from
    /// `show_credits` so it can be exercised headlessly in tests.
    pub(in crate::game) fn paint_credits(&mut self, ui: &mut egui::Ui, scroll: f32) {
        // The roll stays inside the 640x480 design space of the front end,
        // so it does not run over the black bars of a window that has a
        // different shape.
        let screen_rect = frontend_rect(ui.available_rect_before_wrap());
        let painter = ui.painter_at(screen_rect);
        // The picture of the credits is the background of the roll; the
        // black is only needed when that picture is missing.
        if !self.frontend_picture_loaded(ui, "credits.tga") {
            painter.rect_filled(screen_rect, 0.0, egui::Color32::BLACK);
        }

        let first_y = credits_first_line_y(scroll, screen_rect.bottom());
        let line_height = CREDITS_LINE_HEIGHT;

        // The lines are copied out, so the font of the style file can be
        // borrowed while the roll is drawn.
        let lines = self.credits_lines.clone();
        let mut y = first_y;
        for line in lines.iter() {
            // The empty lines of the roll take the space of a line of text,
            // but they draw nothing.
            y += line.space_before;
            let visible = !line.text.is_empty()
                && y >= screen_rect.top() - line_height
                && y <= screen_rect.bottom() + line_height;
            if visible {
                let style = self.credits_style(line.color);
                let position = egui::pos2(screen_rect.center().x, y);
                let Some(font) = self.menu_font() else {
                    // Without the style file the roll falls back to the
                    // egui font.
                    painter.text(
                        position,
                        egui::Align2::CENTER_CENTER,
                        &line.text,
                        egui::FontId::proportional(16.0),
                        credits_fallback_color(line.color),
                    );
                    y += line_height;
                    continue;
                };
                font.draw_text(
                    &painter,
                    position,
                    egui::Align2::CENTER_CENTER,
                    &line.text,
                    &style,
                );
            }
            y += line_height;
        }
    }
}
