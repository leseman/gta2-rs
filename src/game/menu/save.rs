//! The saves: the list of the slots and the questions about them.

use super::*;

impl GameApp {
    pub(in crate::game) fn show_save_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Save);
    }

    pub(in crate::game) fn show_load_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Load);
    }

    pub(in crate::game) fn show_delete_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Delete);
    }

    /// List the eight save slots.  Empty slots are greyed out for load and
    /// delete; for save they are selectable and create a new file.
    pub(in crate::game) fn show_save_list(&mut self, ui: &mut egui::Ui, mode: SaveListMode) {
        let title = match mode {
            SaveListMode::Load => "LOAD GAME",
            SaveListMode::Save => "SAVE GAME",
            SaveListMode::Delete => "DELETE GAME",
        };

        // (file exists, readable save, title shown in the list)
        let mut states: Vec<(bool, bool, String)> =
            Vec::with_capacity(crate::save::SAVE_SLOT_COUNT);
        let mut entries: Vec<MenuEntry> = Vec::with_capacity(crate::save::SAVE_SLOT_COUNT + 1);
        for slot in 0..crate::save::SAVE_SLOT_COUNT {
            let state = match crate::save::read_slot(&self.save_root, slot) {
                Ok(Some(save)) => (true, true, save.title()),
                Ok(None) => (false, false, "Empty".to_string()),
                Err(crate::save::SaveError::UnsupportedFormat(_)) => {
                    (true, false, "Incompatible save".to_string())
                }
                Err(_) => (true, false, "Corrupt save".to_string()),
            };
            let enabled = match mode {
                SaveListMode::Save => true,
                SaveListMode::Load => state.1,
                SaveListMode::Delete => state.0,
            };
            entries.push(MenuEntry {
                label: state.2.clone(),
                enabled,
            });
            states.push(state);
        }
        entries.push(MenuEntry::new("Back"));

        match self.draw_menu(ui, Some(title), &entries) {
            MenuNav::Select(i) if i < crate::save::SAVE_SLOT_COUNT => {
                let (exists, valid, _) = states[i];
                match mode {
                    SaveListMode::Save => {
                        self.pending_save_slot = i;
                        if exists {
                            self.menu_open(Screen::OverwriteConfirm);
                        } else {
                            self.write_save_slot(i);
                            self.menu_back();
                        }
                    }
                    SaveListMode::Load => {
                        if valid {
                            self.pending_save_slot = i;
                            if self.game_active {
                                self.menu_open(Screen::LoadConfirm);
                            } else {
                                self.load_save_slot(i);
                            }
                        }
                    }
                    SaveListMode::Delete => {
                        if exists {
                            self.pending_save_slot = i;
                            self.menu_open(Screen::SaveDeleteConfirm);
                        }
                    }
                }
            }
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    pub(in crate::game) fn show_quit_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(ui, "QUIT GAME", "Are you sure you want to quit?") {
            if yes {
                self.game_active = false;
                self.start_credits();
            } else {
                self.menu_back();
            }
        }
    }

    pub(in crate::game) fn show_new_game_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "NEW GAME",
            "Are you sure you want to start a new game?\nProgress will be lost.",
        ) {
            if yes {
                // Replace the dialog instead of stacking it: ESC from the
                // area list should go back to the Play menu, not re-ask.
                self.screen = Screen::AreaSelect;
                self.menu_selected = 0;
            } else {
                self.menu_back();
            }
        }
    }

    pub(in crate::game) fn show_load_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "LOAD GAME",
            "Are you sure you want to load this game?\nProgress will be lost.",
        ) {
            if yes {
                self.load_save_slot(self.pending_save_slot);
            } else {
                self.menu_back();
            }
        }
    }

    pub(in crate::game) fn show_overwrite_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "SAVE GAME",
            "Are you sure you want to overwrite this save slot?",
        ) {
            if yes {
                self.write_save_slot(self.pending_save_slot);
            }
            self.menu_back();
        }
    }

    pub(in crate::game) fn show_save_delete_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(
            ui,
            "DELETE GAME",
            "Are you sure you want to delete this save?",
        ) {
            if yes {
                self.delete_save_slot(self.pending_save_slot);
            }
            self.menu_back();
        }
    }
}
