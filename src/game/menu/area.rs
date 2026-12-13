//! The screen that picks the area to play.

use super::*;

impl GameApp {
    /// New-game screen: choose an area (1..3) or a bonus stage (A..I).
    ///
    /// The screen is drawn with the bitmap font of the game, like the other
    /// menus: the area and the bonus stage are rows with the arrows of the
    /// original around them, and the number of the area and the letter of the
    /// bonus stage are shown underneath, as the original game does.
    pub(in crate::game) fn show_area_select(&mut self, ui: &mut egui::Ui) {
        let area_text = self.label("strtlev", "START PLAY IN AREA");
        let bonus_text = self.bonus_stage_label();
        let area_num = (self.area_cursor + 1).to_string();
        let bonus_letter = BONUS_LETTERS[self.bonus_cursor.min(8)].to_string();
        let labels = vec![
            "START NEW GAME".to_string(),
            area_text.clone(),
            area_num.clone(),
            bonus_text.clone(),
            bonus_letter.clone(),
            "Back".to_string(),
            // The rows have the arrows of the original game around them, so
            // they have to fit into the window as well.
            format!("< {area_text} >"),
            format!("< {bonus_text} >"),
        ];
        // Title, two rows with their value underneath, and the back row.
        let scale = self.menu_font_scale(ui, &labels, 6, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, "START NEW GAME", false, true, scale);
        });
        ui.add_space(MENU_TITLE_SPACE);

        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.menu_selected = if self.menu_selected == 0 {
                2
            } else {
                self.menu_selected - 1
            };
            self.play_sfx_id(SfxId::MenuUp);
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.menu_selected = (self.menu_selected + 1) % 3;
            self.play_sfx_id(SfxId::MenuDown);
        }
        if self.menu_selected == 0 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.area_cursor = (self.area_cursor + 1) % 3;
                self.play_sfx_id(SfxId::MenuDown);
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.area_cursor = (self.area_cursor + 2) % 3;
                self.play_sfx_id(SfxId::MenuUp);
            }
        } else if self.menu_selected == 1 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.bonus_cursor = (self.bonus_cursor + 1) % 9;
                self.play_sfx_id(SfxId::MenuDown);
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.bonus_cursor = (self.bonus_cursor + 8) % 9;
                self.play_sfx_id(SfxId::MenuUp);
            }
        }

        let mut activate = None;
        let mut step: Option<(usize, isize)> = None;

        // The area row: the arrows of the original game around the label.
        let area_selected = self.menu_selected == 0;
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                let left = self.draw_menu_label(ui, "<", area_selected, true, scale);
                if left.clicked() {
                    step = Some((0, -1));
                }
                let response = self.draw_menu_label(ui, &area_text, area_selected, true, scale);
                if response.hovered() {
                    self.menu_selected = 0;
                }
                if response.clicked() {
                    activate = Some(0);
                }
                let right = self.draw_menu_label(ui, ">", area_selected, true, scale);
                if right.clicked() {
                    step = Some((0, 1));
                }
            });
        });
        // The number of the area, underneath its row.
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &area_num, area_selected, true, scale);
        });
        ui.add_space(MENU_ENTRY_SPACING);

        // The bonus stage row, with the letter of the stage underneath.
        let bonus_selected = self.menu_selected == 1;
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                let left = self.draw_menu_label(ui, "<", bonus_selected, true, scale);
                if left.clicked() {
                    step = Some((1, -1));
                }
                let response = self.draw_menu_label(ui, &bonus_text, bonus_selected, true, scale);
                if response.hovered() {
                    self.menu_selected = 1;
                }
                if response.clicked() {
                    activate = Some(1);
                }
                let right = self.draw_menu_label(ui, ">", bonus_selected, true, scale);
                if right.clicked() {
                    step = Some((1, 1));
                }
            });
        });
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, &bonus_letter, bonus_selected, true, scale);
        });
        ui.add_space(MENU_ENTRY_SPACING);

        // Back.
        let back_selected = self.menu_selected == 2;
        let mut back_clicked = false;
        ui.vertical_centered(|ui| {
            let response = self.draw_menu_label(ui, "Back", back_selected, true, scale);
            if response.hovered() {
                self.menu_selected = 2;
            }
            back_clicked = response.clicked();
        });
        if back_clicked {
            activate = Some(2);
        }

        if let Some((row, dir)) = step {
            self.play_sfx_id(SfxId::MenuDown);
            if row == 0 {
                self.area_cursor = (self.area_cursor as isize + dir).rem_euclid(3) as usize;
            } else {
                self.bonus_cursor = (self.bonus_cursor as isize + dir).rem_euclid(9) as usize;
            }
        }

        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            activate = Some(self.menu_selected);
        }
        if let Some(i) = activate {
            self.play_sfx_id(SfxId::MenuSelect);
            match i {
                0 => self.start_area(self.area_cursor),
                1 => self.start_bonus(self.bonus_cursor),
                _ => self.menu_back(),
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx_id(SfxId::MenuBack);
            self.menu_back();
        }
        ui.add_space(MENU_BOTTOM_SPACE);
    }
}
