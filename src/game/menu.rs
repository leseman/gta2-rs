//! The front end: the title screen, the player and save menus, the
//! options screens, the high scores and the credits.
//!
//! Every screen is a method on `GameApp` that draws into an `egui::Ui`.
//!
//! The module is split into files, so that no file grows too large:
//!
//! * `menu.rs` - the framework: the entries of a menu, the drawing of a
//!   menu and the screens that lead to the other ones.
//! * `menu/setup.rs` - the setup screens: the sound, the language, the
//!   display and the controls.
//! * `menu/area.rs` - the screen that picks the area to play.
//! * `menu/save.rs` - the saves: the list of the slots and the questions
//!   about them.
//! * `menu/intro.rs` - the intro movie, the high scores, the name of the
//!   player and the credits.

mod area;
mod intro;
mod save;
mod setup;

use super::*;
use crate::game::credits::{parse_credits, CreditsColor, CreditsLine};
use crate::sty_font::{ColorMode, TextStyle};

/// Bonus stage letters A..=I (shown underneath START PLAY IN AREA).
pub(super) const BONUS_LETTERS: &[char] = &['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I'];

/// The row of the map entry in the pause menu.
///
/// The left panel of the pause menu shows the map of the area while the
/// cursor is on this entry.
pub(super) const PAUSE_MAP_ROW: usize = 2;

/// One line in a frontend menu.
pub(super) struct MenuEntry {
    pub(super) label: String,
    pub(super) enabled: bool,
}

/// What the player did in a menu this frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum MenuNav {
    None,
    Select(usize),
    Back,
}

/// Which operation the eight-slot save list is performing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SaveListMode {
    Load,
    Save,
    Delete,
}

/// Which sub-view is currently shown inside the in-game Options menu.
pub(super) enum OptionsView {
    /// Category selection: Control Settings, Back
    CategorySelect,
    /// Control mapping: list of bindings with arrow-key navigation
    ControlSettings,
}

/// Languages offered in the language setup screen: `(GXT code, display name)`.
///
/// Each entry names the `<code>.gxt` file in `data/` used for translated
/// strings.  Some rebuild-specific text is hard-coded in English rather than
/// coming from the GXT, so not everything changes with the language.
pub(super) const LANGUAGES: &[(char, &str)] = &[
    ('e', "English"),
    ('f', "French"),
    ('g', "German"),
    ('i', "Italian"),
    ('s', "Spanish"),
];

/// The language used when the settings file does not name one.
pub(super) const DEFAULT_LANGUAGE: char = 'e';

/// Index of `language` in [`LANGUAGES`], or 0 (English) if it is unknown.
pub(super) fn language_index(language: char) -> usize {
    LANGUAGES
        .iter()
        .position(|(code, _)| *code == language)
        .unwrap_or(0)
}

/// Step the lighting mode by `delta`, wrapping through the three modes.
pub(super) fn next_lighting_mode(current: LightingMode, delta: i32) -> LightingMode {
    let count = LightingMode::ALL.len() as i32;
    let index = (current.index() as i32 + delta).rem_euclid(count);
    LightingMode::ALL[index as usize]
}

/// Percentage shown next to a volume slider (0..=127 -> 0..=100).
pub(super) fn volume_percent(volume: u32) -> u32 {
    (volume.min(127) as f32 * 100.0 / 127.0).round() as u32
}

/// What a volume slider did this frame.
#[derive(Default)]
pub(super) struct SliderOutcome {
    /// The value changed (mouse, keyboard or click-jump).
    pub(super) changed: bool,
    /// The pointer is over the slider.
    pub(super) hovered: bool,
    /// The slider is being dragged.
    pub(super) dragged: bool,
}

/// What a `< value >` selector did this frame.
#[derive(Default)]
pub(super) struct SelectorOutcome {
    /// The left arrow was clicked.
    pub(super) left_clicked: bool,
    /// The right arrow was clicked.
    pub(super) right_clicked: bool,
    /// The pointer is over the selector.
    pub(super) hovered: bool,
}

/// One horizontal volume slider, styled like the rest of the frontend (red
/// track fill).
///
/// The slider stays an egui widget, because it has to be draggable; the
/// label above it and the readout below it are drawn with the bitmap font of
/// the game.
pub(super) fn volume_slider(ui: &mut egui::Ui, volume: &mut u32, max: u32) -> SliderOutcome {
    let mut changed = false;
    let mut hovered = false;
    let mut dragged = false;

    // Red accent for the filled track and the handle.
    let visuals = ui.visuals_mut();
    visuals.selection.bg_fill = egui::Color32::RED;
    visuals.widgets.hovered.bg_fill = egui::Color32::RED;
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(255, 96, 96);
    visuals.widgets.hovered.fg_stroke.color = egui::Color32::WHITE;
    visuals.widgets.active.fg_stroke.color = egui::Color32::WHITE;

    let mut value = (*volume).min(max);
    let response = ui.add_sized(
        egui::vec2(320.0, 18.0),
        egui::Slider::new(&mut value, 0..=max).show_value(false),
    );
    *volume = value;
    changed = response.changed();
    hovered = response.hovered();
    dragged = response.dragged();

    SliderOutcome {
        changed,
        hovered,
        dragged,
    }
}

/// Y position of the first credits line for a given viewport.  The roll
/// begins just below the bottom edge and moves upward as `scroll` grows.
pub(super) fn credits_first_line_y(scroll: f32, screen_bottom: f32) -> f32 {
    screen_bottom + CREDITS_LINE_HEIGHT - scroll
}

/// True once the whole roll has scrolled off the top of the viewport.
pub(super) fn credits_finished(scroll: f32, roll_height: f32, screen_height: f32) -> bool {
    scroll > screen_height + CREDITS_LINE_HEIGHT + roll_height
}

/// The height of the whole credits roll, in points.
///
/// The empty lines of the roll take the space of a line of text each.
pub(super) fn credits_roll_height(lines: &[CreditsLine]) -> f32 {
    lines
        .iter()
        .map(|line| line.space_before + CREDITS_LINE_HEIGHT)
        .sum()
}

/// The size to draw the intro movie at.
///
/// The movie fills as much of the window as it can while keeping its own
/// aspect ratio, so a resized (e.g. maximised) window makes it bigger
/// without distorting it.  The result is centred in the window, so the
/// leftover space shows as black bars.
pub(super) fn movie_display_size(movie: egui::Vec2, available: egui::Vec2) -> egui::Vec2 {
    if movie.x <= 0.0 || movie.y <= 0.0 || available.x <= 0.0 || available.y <= 0.0 {
        return available;
    }
    let scale = (available.x / movie.x).min(available.y / movie.y);
    egui::vec2(movie.x * scale, movie.y * scale)
}

impl MenuEntry {
    pub(super) fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: true,
        }
    }

    pub(super) fn disabled(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            enabled: false,
        }
    }
}

/// All the texts of a menu: the title first, then the entries.
///
/// The width of the widest of them decides how far the menu font is scaled
/// down.
fn menu_labels(title: Option<&str>, entries: &[MenuEntry]) -> Vec<String> {
    let mut labels = Vec::with_capacity(entries.len() + 1);
    if let Some(title) = title {
        labels.push(title.to_string());
    }
    labels.extend(entries.iter().map(|entry| entry.label.clone()));
    labels
}

impl GameApp {
    /// Returns the translated "BONUS STAGE" label for the current language.
    /// Prefers the GXT "bonslev" entry; the code-level translations are only
    /// a fallback for a missing/broken GXT file.
    pub(super) fn bonus_stage_label(&self) -> String {
        if let Some(s) = self.gxt.get("bonslev") {
            return s.to_string();
        }
        match self.settings.language {
            'f' => "NIVEAU EN PRIME".to_string(), // French
            'g' => "BONUSLEVEL".to_string(),      // German
            'i' => "STADIO BONUS".to_string(),    // Italian
            's' => "ESCENARIO EXTRA".to_string(), // Spanish
            _ => "BONUS STAGE".to_string(),       // English default
        }
    }

    /// Open a sub-screen, remembering the current one for ESC/Back.
    pub(super) fn menu_open(&mut self, screen: Screen) {
        self.menu_stack.push(self.screen);
        self.screen = screen;
        self.menu_selected = 0;
    }

    /// Return to the screen that opened the current one.
    pub(super) fn menu_back(&mut self) {
        if self.screen == Screen::AudioSetup {
            self.stop_radio_preview();
        }
        self.screen = self.menu_stack.pop().unwrap_or(Screen::Title);
        self.menu_selected = 0;
    }

    /// Draw a vertical menu and return what the player picked.  Handles
    /// Up/Down (skipping disabled entries), Enter, Escape, mouse hover and
    /// left click.  Disabled entries are greyed out and cannot be selected.
    ///
    /// The labels are drawn with the bitmap font of the game - the big white
    /// font of the style file - and the selected entry is red.
    pub(super) fn draw_menu(
        &mut self,
        ui: &mut egui::Ui,
        title: Option<&str>,
        entries: &[MenuEntry],
    ) -> MenuNav {
        let lines = entries.len() + usize::from(title.is_some());
        let labels = menu_labels(title, entries);
        let scale = self.menu_font_scale(ui, &labels, lines, 0.0);
        ui.add_space(MENU_TOP_SPACE);
        self.draw_menu_scaled(ui, title, entries, scale)
    }

    /// The size the menu font is drawn with.
    ///
    /// The font of the game is big: the menu of the save slots has nine
    /// entries, which do not fit into 640x480 at their original size.  The
    /// font is scaled down until the menu fits into the window, and never
    /// scaled up.
    ///
    /// `labels` are all the texts of the screen - they have to fit into the
    /// width of the window - and `lines` is the number of lines of text, so
    /// the height of the screen is known.
    pub(super) fn menu_font_scale(
        &mut self,
        ui: &egui::Ui,
        labels: &[String],
        lines: usize,
        extra_height: f32,
    ) -> f32 {
        let line_height = self.menu_line_height();
        let height = ui.available_height()
            - MENU_TOP_SPACE
            - MENU_TITLE_SPACE
            - MENU_BOTTOM_SPACE
            - MENU_ENTRY_SPACING * lines.saturating_sub(1) as f32
            - extra_height;
        let mut scale = if lines == 0 {
            1.0
        } else {
            (height / (lines as f32 * line_height)).min(1.0)
        };

        // The widest label has to fit into the window as well, with a margin
        // on both sides, so the longest label does not touch the edge.
        let widest = self.menu_text_width(ui, labels);
        if widest > 0.0 {
            let room = (ui.available_width() - MENU_SIDE_MARGIN * 2.0).max(1.0);
            scale = scale.min(room / widest);
        }

        scale.clamp(MENU_MIN_FONT_SCALE, 1.0)
    }

    /// The height of a line of the menu font, in the pixels of the font.
    ///
    /// The engine reads the height of a line of text from the style file: it
    /// is the height of the glyph of `A`.  The constant is the fallback for
    /// when the style file is missing.
    fn menu_line_height(&mut self) -> f32 {
        self.menu_font()
            .and_then(|font| font.line_height(MENU_FONT))
            .unwrap_or(MENU_FONT_HEIGHT)
    }

    /// The style of a piece of menu text.
    ///
    /// The advance of a space and the height of a line are read from the
    /// style file, the way the engine reads them.
    fn menu_style(&mut self, scale: f32, selected: bool, enabled: bool) -> TextStyle {
        let mut style = menu_text_style(scale, selected, enabled);
        if let Some(font) = self.menu_font() {
            if let Some(advance) = font.space_advance(style.font) {
                style.space_advance = Some(advance);
            }
            if let Some(height) = font.line_height(style.font) {
                // The characters the font does not have are drawn with the
                // egui fallback, which has to be as tall as the glyphs.
                style.fallback = egui::FontId::proportional(height * scale);
            }
        }
        style
    }

    /// The width of the widest label of a menu, at the original size.
    fn menu_text_width(&mut self, ui: &egui::Ui, labels: &[String]) -> f32 {
        let style = self.menu_style(1.0, false, true);
        let Some(font) = self.menu_font() else {
            return 0.0;
        };
        let ctx = ui.ctx().clone();
        labels
            .iter()
            .map(|label| font.measure_text(&ctx, label, &style).x)
            .fold(0.0f32, f32::max)
    }

    /// Draw a label of the menu with the bitmap font of the game.
    ///
    /// The label is drawn with the white font of the front end style file,
    /// and the selected entry with its red one.  The response of the invisible
    /// widget behind the text is returned, so the mouse still works.
    pub(super) fn draw_menu_label(
        &mut self,
        ui: &mut egui::Ui,
        text: &str,
        selected: bool,
        enabled: bool,
        scale: f32,
    ) -> egui::Response {
        let style = self.menu_style(scale, selected, enabled);
        let ctx = ui.ctx().clone();
        let Some(font) = self.menu_font() else {
            // Without the style file the menu falls back to the egui font.
            let color = if !enabled {
                MENU_DISABLED_COLOR
            } else if selected {
                MENU_SELECTED_COLOR
            } else {
                egui::Color32::WHITE
            };
            return ui.add_enabled(
                enabled,
                egui::Button::new(egui::RichText::new(text).heading().color(color)).frame(false),
            );
        };
        let size = font.measure_text(&ctx, text, &style);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        font.draw_text(
            &ui.painter(),
            rect.left_top(),
            egui::Align2::LEFT_TOP,
            text,
            &style,
        );
        response
    }

    /// Draw a centred line of text with the bitmap font of the game.
    ///
    /// The text is centred in the `ui`; the response of the invisible widget
    /// behind the text is returned, so the mouse still works.
    fn draw_centered_label(
        &mut self,
        ui: &mut egui::Ui,
        text: &str,
        selected: bool,
        enabled: bool,
        scale: f32,
    ) -> egui::Response {
        let mut response = None;
        ui.vertical_centered(|ui| {
            response = Some(self.draw_menu_label(ui, text, selected, enabled, scale));
        });
        response.expect("the label was drawn")
    }

    /// Draw a `< value >` selector with the bitmap font of the game.
    ///
    /// The arrows are the ones of the original game; the value in the middle
    /// is drawn with the red font when the row is selected.
    fn draw_selector(
        &mut self,
        ui: &mut egui::Ui,
        value: &str,
        selected: bool,
        scale: f32,
    ) -> SelectorOutcome {
        let mut outcome = SelectorOutcome::default();
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                let left = self.draw_menu_label(ui, "<", selected, true, scale);
                if left.hovered() {
                    outcome.hovered = true;
                }
                if left.clicked() {
                    outcome.left_clicked = true;
                }

                let middle = self.draw_menu_label(ui, value, selected, true, scale);
                if middle.hovered() {
                    outcome.hovered = true;
                }

                let right = self.draw_menu_label(ui, ">", selected, true, scale);
                if right.hovered() {
                    outcome.hovered = true;
                }
                if right.clicked() {
                    outcome.right_clicked = true;
                }
            });
        });
        outcome
    }

    /// Draw a volume slider with its label and its readout in the bitmap font
    /// of the game.
    ///
    /// The slider itself stays an egui widget, because it has to be
    /// draggable; the percentage stands next to it, as in the original game.
    /// The new value is returned together with what the slider did, so the
    /// caller can store it.
    fn draw_volume_slider(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        selected: bool,
        volume: u32,
        max: u32,
        scale: f32,
    ) -> (u32, SliderOutcome) {
        self.draw_centered_label(ui, label, selected, true, scale);
        ui.add_space(4.0);
        let mut value = volume.min(max);
        let mut outcome = SliderOutcome::default();
        ui.vertical_centered(|ui| {
            ui.horizontal(|ui| {
                outcome = volume_slider(ui, &mut value, max);
                let percent = format!("{}%", volume_percent(value));
                self.draw_menu_label(ui, &percent, selected, true, scale);
            });
        });
        (value, outcome)
    }

    /// Draw a vertical menu with the menu font at the given size.
    fn draw_menu_scaled(
        &mut self,
        ui: &mut egui::Ui,
        title: Option<&str>,
        entries: &[MenuEntry],
        scale: f32,
    ) -> MenuNav {
        if let Some(title) = title {
            ui.vertical_centered(|ui| {
                self.draw_menu_label(ui, title, false, true, scale);
            });
            ui.add_space(MENU_TITLE_SPACE);
        }

        let n = entries.len();
        if n == 0 {
            return MenuNav::None;
        }
        if self.menu_selected >= n {
            self.menu_selected = n - 1;
        }
        // Never leave the cursor parked on a disabled entry.
        if !entries[self.menu_selected].enabled {
            if let Some(first) = entries.iter().position(|e| e.enabled) {
                self.menu_selected = first;
            }
        }

        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            let mut idx = self.menu_selected;
            for _ in 0..n {
                idx = if idx == 0 { n - 1 } else { idx - 1 };
                if entries[idx].enabled {
                    break;
                }
            }
            if idx != self.menu_selected {
                self.menu_selected = idx;
                self.play_sfx_id(SfxId::MenuUp);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            let mut idx = self.menu_selected;
            for _ in 0..n {
                idx = (idx + 1) % n;
                if entries[idx].enabled {
                    break;
                }
            }
            if idx != self.menu_selected {
                self.menu_selected = idx;
                self.play_sfx_id(SfxId::MenuDown);
            }
        }

        let mut nav = MenuNav::None;
        for (i, entry) in entries.iter().enumerate() {
            let selected = self.menu_selected == i;
            let text = entry.label.clone();

            let mut clicked = false;
            ui.vertical_centered(|ui| {
                // The label is drawn with the bitmap font of the game; the
                // invisible widget behind it reacts to the mouse.
                let response = self.draw_menu_label(ui, &text, selected, entry.enabled, scale);
                if entry.enabled && response.hovered() {
                    self.menu_selected = i;
                }
                clicked = entry.enabled && response.clicked();
            });
            if clicked {
                self.menu_selected = i;
                nav = MenuNav::Select(i);
            }
            ui.add_space(MENU_ENTRY_SPACING);
        }

        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            if entries.get(self.menu_selected).is_some_and(|e| e.enabled) {
                nav = MenuNav::Select(self.menu_selected);
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            nav = MenuNav::Back;
        }

        match nav {
            MenuNav::Select(_) => self.play_sfx_id(SfxId::MenuSelect),
            MenuNav::Back => self.play_sfx_id(SfxId::MenuBack),
            MenuNav::None => {}
        }
        ui.add_space(MENU_BOTTOM_SPACE);
        nav
    }

    /// Yes/No dialog.  Returns `Some(true)` for Yes, `Some(false)` for No or
    /// ESC, and `None` while it is still open.
    pub(super) fn draw_confirm(
        &mut self,
        ui: &mut egui::Ui,
        title: &str,
        question: &str,
    ) -> Option<bool> {
        let entries = [MenuEntry::new("Yes"), MenuEntry::new("No")];
        // The title and the two entries are lines of the menu font; the
        // question between them is plain egui text, because a sentence does
        // not fit into the width of the window in the font of the game.
        let labels = menu_labels(Some(title), &entries);
        let scale = self.menu_font_scale(ui, &labels, 3, MENU_QUESTION_SPACE);
        ui.add_space(MENU_TOP_SPACE);
        ui.vertical_centered(|ui| {
            self.draw_menu_label(ui, title, false, true, scale);
        });
        ui.add_space(MENU_TITLE_SPACE);
        ui.vertical_centered(|ui| {
            ui.label(question);
        });
        ui.add_space(MENU_QUESTION_SPACE);

        match self.draw_menu_scaled(ui, None, &entries, scale) {
            MenuNav::Select(0) => Some(true),
            MenuNav::Select(_) | MenuNav::Back => Some(false),
            MenuNav::None => None,
        }
    }

    /// Startup main menu.  This flow never touches a running game.
    pub(super) fn show_title(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new(self.label("play", "Play")),
            MenuEntry::new(self.label("options", "Options")),
            MenuEntry::new(self.label("quit", "Quit game")),
        ];
        // The logo of the game is part of the picture behind the menu, so
        // it is only written when that picture is missing.
        let title = if self.frontend_picture_loaded(ui, "1.tga") {
            None
        } else {
            Some("GTA2")
        };
        match self.draw_menu(ui, title, &entries) {
            MenuNav::Select(0) => {
                self.menu_stack.clear();
                self.menu_stack.push(Screen::Title);
                self.screen = Screen::PlayMenu;
                self.menu_selected = 0;
            }
            MenuNav::Select(1) => {
                self.menu_stack.clear();
                self.menu_stack.push(Screen::Title);
                self.screen = Screen::OptionsMenu;
                self.menu_selected = 0;
            }
            // Startup quit goes straight to the credits roll.
            MenuNav::Select(2) | MenuNav::Back => {
                self.game_active = false;
                self.start_credits();
            }
            _ => {}
        }
    }

    /// Startup Play submenu: start/load/delete a game.
    pub(super) fn show_play_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Start new game"),
            MenuEntry::new("Load game"),
            MenuEntry::new("Delete game"),
            MenuEntry::new("Back"),
        ];
        match self.draw_menu(ui, Some("PLAY"), &entries) {
            MenuNav::Select(0) => self.menu_open(Screen::AreaSelect),
            MenuNav::Select(1) => self.menu_open(Screen::LoadGame),
            MenuNav::Select(2) => self.menu_open(Screen::DeleteGame),
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    /// Pause menu, opened with ESC during gameplay.
    pub(super) fn show_pause_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Resume game"),
            MenuEntry::new("Play"),
            MenuEntry::new("Map"),
            MenuEntry::new("Stats"),
            MenuEntry::new("Briefs"),
            MenuEntry::new("Options"),
            MenuEntry::new("Quit game"),
        ];
        match self.draw_menu(ui, Some("PAUSED"), &entries) {
            MenuNav::Select(0) => self.resume_game(),
            MenuNav::Select(1) => self.menu_open(Screen::PausePlayMenu),
            // The map of the area is an addition of the rebuild: the
            // original game leaves the entry greyed out.
            MenuNav::Select(PAUSE_MAP_ROW) => self.menu_open(Screen::AreaMap),
            MenuNav::Select(3) => self.menu_open(Screen::Stats),
            MenuNav::Select(4) => self.menu_open(Screen::Briefs),
            MenuNav::Select(5) => self.menu_open(Screen::OptionsMenu),
            MenuNav::Select(6) => self.menu_open(Screen::QuitConfirm),
            // ESC at the pause root resumes the game.
            MenuNav::Select(_) | MenuNav::Back => self.resume_game(),
            MenuNav::None => {}
        }
    }

    /// Return to the running game, or to the title if no game is active.
    pub(super) fn resume_game(&mut self) {
        if self.game_active {
            self.screen = Screen::Playing;
            self.menu_selected = 0;
        } else {
            self.menu_stack.clear();
            self.screen = Screen::Title;
            self.menu_selected = 0;
        }
    }

    /// In-game Play submenu: save/start/load/delete.
    ///
    /// The save entry is greyed out while a mission or a kill frenzy
    /// runs: the engine refuses the save on a job (`Handle_DO_SAVE_GAME`:
    /// the `svmiss` brief), and a frenzy is a job of its own.
    pub(super) fn show_pause_play_menu(&mut self, ui: &mut egui::Ui) {
        let save_entry = if self.can_save_game() {
            MenuEntry::new("Save game")
        } else {
            MenuEntry::disabled("Save game")
        };
        let entries = [
            save_entry,
            MenuEntry::new("Start new game"),
            MenuEntry::new("Load game"),
            MenuEntry::new("Delete game"),
            MenuEntry::new("Back"),
        ];
        match self.draw_menu(ui, Some("PLAY"), &entries) {
            MenuNav::Select(0) => self.menu_open(Screen::SaveGame),
            MenuNav::Select(1) => self.menu_open(Screen::NewGameConfirm),
            MenuNav::Select(2) => self.menu_open(Screen::LoadGame),
            MenuNav::Select(3) => self.menu_open(Screen::DeleteGame),
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }

    /// Briefs screen: the dialogue the player can read back.
    ///
    /// The briefs of the scripts are recorded as the player meets them
    /// (`GameApp::record_brief`), under the heading of their mission or of
    /// the area; the car shop answers are not kept.  Until there is
    /// anything, the screen shows a placeholder.
    pub(super) fn show_briefs(&mut self, ui: &mut egui::Ui) {
        // The title and the back button are drawn with the bitmap font of
        // the game; the dialogue itself is plain text, because it is a
        // paragraph and not a menu label.
        let labels = vec!["BRIEFS".to_string(), "BACK".to_string()];
        let scale = self.menu_font_scale(ui, &labels, 2, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        self.draw_centered_label(ui, "BRIEFS", false, true, scale);
        ui.add_space(MENU_TITLE_SPACE);

        if self.briefs.is_empty() {
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new("No briefs yet.").weak());
            });
        } else {
            let max_height = (ui.available_height() - 70.0).max(80.0);
            // The briefs scroll when they outgrow the screen: the scroll
            // area keeps its own id, so the scroll position survives the
            // frames of the menu.
            egui::ScrollArea::vertical()
                .id_salt("briefs")
                .max_height(max_height)
                .show(ui, |ui| {
                    for brief in &self.briefs {
                        // The briefs are shown without their heading: the
                        // mission file name (`wil_tra`) or the area's name
                        // (`Downtown`) is not part of the dialogue, so the
                        // lines speak for themselves.
                        for line in &brief.lines {
                            ui.label(line);
                        }
                        ui.add_space(12.0);
                    }
                });
        }

        // Back at the bottom, like the other menus.
        let mut back = false;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            let response = self.draw_centered_label(ui, "BACK", false, true, scale);
            if response.clicked() {
                back = true;
            }
            ui.add_space(16.0);
        });
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter))
        {
            self.play_sfx_id(SfxId::MenuBack);
            self.menu_back();
        }
    }

    /// Stats screen: the jobs passed, under the pause menu's Stats entry
    /// (`Hud_PauseScreen::DrawPause`, `Hud.cpp:3320-3467` - the engine
    /// cycles the sections on a 45-frame timer; the rebuild lists them).
    ///
    /// The sections: the target score (`pscore`), the jobs passed per
    /// gang (`pgmiss`, with the gang names of the pool), the total jobs
    /// (`pmiss`), the kill frenzies (`psec`) and the collected tokens
    /// (`pbon`, of 50).  The gang name stands in for the engine's
    /// arrow-colour text.
    pub(super) fn show_stats(&mut self, ui: &mut egui::Ui) {
        let labels = vec!["STATS".to_string(), "BACK".to_string()];
        let scale = self.menu_font_scale(ui, &labels, 2, 0.0);

        ui.add_space(MENU_TOP_SPACE);
        self.draw_centered_label(ui, "STATS", false, true, scale);
        ui.add_space(MENU_TITLE_SPACE);

        // The GXT template of a key, with its %s and %d placeholders filled.
        let format = |template: String, gang: Option<&str>, numbers: &[i32]| {
            let mut text = template;
            if let Some(gang) = gang {
                text = text.replacen("%s", gang, 1);
            }
            for number in numbers {
                text = text.replacen("%d", &number.to_string(), 1);
            }
            text
        };
        let stats = self.map_renderer.as_ref().and_then(|r| r.job_stats());
        let gang_names: Vec<String> = self
            .map_renderer
            .as_ref()
            .map(|r| {
                r.gangs()
                    .all()
                    .iter()
                    .map(|gang| gang.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let lines: Vec<String> = match &stats {
            Some(stats) => {
                let mut lines = vec![format(
                    self.gxt
                        .get("pscore")
                        .unwrap_or("Target Score: %d")
                        .to_string(),
                    None,
                    &[stats.finish_score],
                )];
                for (i, name) in gang_names.iter().take(3).enumerate() {
                    lines.push(format(
                        self.gxt
                            .get("pgmiss")
                            .unwrap_or("%s Jobs Passed: %d/%d")
                            .to_string(),
                        Some(name),
                        &[stats.gang_passed[i], stats.gang_totals[i]],
                    ));
                }
                lines.push(format(
                    self.gxt
                        .get("pmiss")
                        .unwrap_or("Total Jobs Passed: %d/%d")
                        .to_string(),
                    None,
                    &[stats.passed, stats.total_missions],
                ));
                lines.push(format(
                    self.gxt
                        .get("psec")
                        .unwrap_or("Kill Frenzies Passed: %d/%d")
                        .to_string(),
                    None,
                    &[stats.secrets_passed, stats.total_secrets],
                ));
                // The GTA2 tokens collected in the level, of the 50 the
                // engine's hardcoded total (`Hud.cpp:3458-3465`).
                let tokens = self
                    .map_renderer
                    .as_ref()
                    .map_or(0, |r| r.secret_token_count()) as i32;
                lines.push(format(
                    self.gxt
                        .get("pbon")
                        .unwrap_or("Collected: %d/%d")
                        .to_string(),
                    None,
                    &[tokens, 50],
                ));
                lines
            }
            None => vec!["No jobs yet.".to_string()],
        };
        ui.vertical_centered(|ui| {
            for line in &lines {
                ui.label(line);
                ui.add_space(4.0);
            }
        });

        // Back at the bottom, like the other menus.
        let mut back = false;
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            let response = self.draw_centered_label(ui, "BACK", false, true, scale);
            if response.clicked() {
                back = true;
            }
            ui.add_space(16.0);
        });
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Enter))
        {
            self.play_sfx_id(SfxId::MenuBack);
            self.menu_back();
        }
    }

    /// Options categories.  Controller, audio, language and display setup are
    /// implemented; the rest are placeholders.
    pub(super) fn show_options_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Controller setup"),
            MenuEntry::new("Audio setup"),
            MenuEntry::new("Display setup"),
            MenuEntry::disabled("Graphics setup"),
            MenuEntry::new("Language setup"),
            MenuEntry::disabled("Player setup"),
            MenuEntry::new("Back"),
        ];
        match self.draw_menu(ui, Some("OPTIONS"), &entries) {
            MenuNav::Select(0) => {
                self.menu_open(Screen::ControlSettings);
                self.options_row = 0;
                self.options_capture = None;
            }
            MenuNav::Select(1) => {
                self.menu_open(Screen::AudioSetup);
                self.audio_row = 0;
            }
            MenuNav::Select(2) => {
                self.menu_open(Screen::DisplaySetup);
                self.menu_selected = 0; // Start on Lighting selector.
            }
            MenuNav::Select(4) => {
                self.menu_open(Screen::LanguageSetup);
                // Start the cursor on the language that is currently active.
                self.menu_selected = language_index(self.settings.language);
            }
            MenuNav::Select(_) | MenuNav::Back => self.menu_back(),
            MenuNav::None => {}
        }
    }
}
