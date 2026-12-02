//! The front end: the title screen, the player and save menus, the
//! options screens, the high scores, the credits and the results.
//!
//! Every screen is a method on `GameApp` that draws into an `egui::Ui`.

use super::*;
use crate::sty_font::TextStyle;

/// Bonus stage letters A..=I (shown underneath START PLAY IN AREA).
pub(super) const BONUS_LETTERS: &[char] = &['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I'];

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
pub(super) fn credits_finished(scroll: f32, line_count: usize, screen_height: f32) -> bool {
    let roll_height = line_count as f32 * CREDITS_LINE_HEIGHT;
    scroll > screen_height + CREDITS_LINE_HEIGHT + roll_height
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

    /// Build the credits roll text lines.
    pub(super) fn credits_data() -> Vec<(u8, String)> {
        vec![
            (
                Self::CREDIT_DEPT,
                "A ROCKSTAR PRODUCTION OF A DMA DESIGN GAME".to_string(),
            ),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_GAME, "GTA2".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_NORMAL, "GRAND THEFT AUTO 2".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "PRODUCERS".to_string()),
            (Self::CREDIT_DEV, "Phil Campbell".to_string()),
            (Self::CREDIT_DEV, "Gary Penn".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "DIRECTORS".to_string()),
            (Self::CREDIT_DEV, "DMA Design".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "PROGRAMMING".to_string()),
            (Self::CREDIT_DEV, "Adam Ryland".to_string()),
            (Self::CREDIT_DEV, "Mike Dailly".to_string()),
            (Self::CREDIT_DEV, "Steve Hammond".to_string()),
            (Self::CREDIT_DEV, "Gary Thornton".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "ART AND DESIGN".to_string()),
            (Self::CREDIT_DEV, "Steve Jackson".to_string()),
            (Self::CREDIT_DEV, "Jackie Malton".to_string()),
            (Self::CREDIT_DEV, "Tim Walker".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "SOUND AND MUSIC".to_string()),
            (Self::CREDIT_DEV, "Craig Conner".to_string()),
            (Self::CREDIT_DEV, "Lee Fraser".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_DEPT, "SPECIAL THANKS".to_string()),
            (Self::CREDIT_DEV, "Rockstar Games".to_string()),
            (Self::CREDIT_DEV, "Take-Two Interactive".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (Self::CREDIT_GAME, "GTA2".to_string()),
            (Self::CREDIT_NORMAL, "".to_string()),
            (
                Self::CREDIT_NORMAL,
                "\u{a9} 1999 Rockstar Games".to_string(),
            ),
        ]
    }

    /// Start the credits roll.  Stops menu music, starts the credits music
    /// (A.wav), and resets scroll state.
    pub(super) fn start_credits(&mut self) {
        self.stop_menu_music();
        self.stop_ambient_music();
        self.credits_lines = Self::credits_data();
        self.credits_scroll = 0.0;
        self.game_active = false;
        self.menu_stack.clear();
        self.screen = Screen::Credits;
        self.start_credits_music();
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
    fn menu_font_scale(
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
    fn draw_menu_label(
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
                self.play_sfx("sfx_menu_up.wav");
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
                self.play_sfx("sfx_menu_down.wav");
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
            MenuNav::Select(_) => self.play_sfx("sfx_menu_select.wav"),
            MenuNav::Back => self.play_sfx("sfx_menu_back.wav"),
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
        match self.draw_menu(ui, Some("GTA2"), &entries) {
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
            MenuEntry::disabled("Map"),
            MenuEntry::disabled("Stats"),
            MenuEntry::new("Briefs"),
            MenuEntry::new("Options"),
            MenuEntry::new("Quit game"),
        ];
        match self.draw_menu(ui, Some("PAUSED"), &entries) {
            MenuNav::Select(0) => self.resume_game(),
            MenuNav::Select(1) => self.menu_open(Screen::PausePlayMenu),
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
    pub(super) fn show_pause_play_menu(&mut self, ui: &mut egui::Ui) {
        let entries = [
            MenuEntry::new("Save game"),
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

    /// Briefs screen: mission dialogue the player can read back.
    ///
    /// Missions do not exist yet, so the list is empty and the screen shows
    /// a placeholder.  Mission dialogue will be appended to `self.briefs`.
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
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, |ui| {
                    for brief in &self.briefs {
                        ui.label(egui::RichText::new(&brief.mission).strong());
                        ui.add_space(4.0);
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
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
    }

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
    pub(super) fn show_audio_setup(&mut self, ui: &mut egui::Ui) {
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
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.audio_row = (self.audio_row + 1) % 5;
            self.play_sfx("sfx_menu_down.wav");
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
            self.play_sfx("sfx_menu_select.wav");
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
                    self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
    }

    /// Language setup: pick the language used for GXT-translated text.
    ///
    /// The list is driven by [`LANGUAGES`].  Some rebuild-specific text is
    /// hard-coded in English, so not every string changes with the language.
    pub(super) fn show_language_setup(&mut self, ui: &mut egui::Ui) {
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
    pub(super) fn show_display_setup(&mut self, ui: &mut egui::Ui) {
        // The screen is drawn with the bitmap font of the game, like the
        // other menus.
        let labels = vec![
            "DISPLAY SETUP".to_string(),
            "LIGHTING".to_string(),
            "BRIGHTNESS".to_string(),
            "RESTORE DEFAULTS".to_string(),
            "BACK".to_string(),
        ];
        // Title, the lighting selector, the brightness label and readout,
        // restore and back.
        let scale = self.menu_font_scale(ui, &labels, 6, 60.0);

        ui.add_space(MENU_TOP_SPACE);
        self.draw_centered_label(ui, "DISPLAY SETUP", false, true, scale);
        ui.add_space(MENU_TITLE_SPACE);

        // Four rows: Lighting selector (0), Brightness (1), Restore defaults (2), Back (3).
        let n_rows = 4;
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.menu_selected = if self.menu_selected == 0 {
                n_rows - 1
            } else {
                self.menu_selected - 1
            };
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.menu_selected = (self.menu_selected + 1) % n_rows;
            self.play_sfx("sfx_menu_down.wav");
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
        ui.add_space(4.0);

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
                egui::vec2(320.0, 18.0),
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
        ui.add_space(2.0);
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

        // Row 2: Restore defaults.
        let mut restore = {
            let response = self.draw_centered_label(
                ui,
                "RESTORE DEFAULTS",
                self.menu_selected == 2,
                true,
                scale,
            );
            if response.hovered() {
                self.menu_selected = 2;
            }
            response.clicked()
        };
        if self.menu_selected == 2 {
            restore |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if restore {
            self.settings.lighting_mode = LightingMode::TimeBased;
            self.settings.gamma = 10;
            self.apply_lighting_mode();
            self.save_settings();
            self.play_sfx("sfx_menu_select.wav");
            self.status = "Display settings restored to defaults".into();
            self.menu_selected = 0; // Reset cursor
        }

        // Row 3: Back.
        ui.add_space(28.0);
        let mut back = {
            let response =
                self.draw_centered_label(ui, "BACK", self.menu_selected == 3, true, scale);
            if response.hovered() {
                self.menu_selected = 3;
            }
            response.clicked()
        };
        if self.menu_selected == 3 {
            back |= ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
        }
        if back || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.save_settings();
            self.menu_back();
        }
    }

    /// New-game screen: choose an area (1..3) or a bonus stage (A..I).
    ///
    /// The screen is drawn with the bitmap font of the game, like the other
    /// menus: the area and the bonus stage are rows with the arrows of the
    /// original around them, and the number of the area and the letter of the
    /// bonus stage are shown underneath, as the original game does.
    pub(super) fn show_area_select(&mut self, ui: &mut egui::Ui) {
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
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.menu_selected = (self.menu_selected + 1) % 3;
            self.play_sfx("sfx_menu_down.wav");
        }
        if self.menu_selected == 0 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.area_cursor = (self.area_cursor + 1) % 3;
                self.play_sfx("sfx_menu_down.wav");
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.area_cursor = (self.area_cursor + 2) % 3;
                self.play_sfx("sfx_menu_up.wav");
            }
        } else if self.menu_selected == 1 {
            if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                self.bonus_cursor = (self.bonus_cursor + 1) % 9;
                self.play_sfx("sfx_menu_down.wav");
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                self.bonus_cursor = (self.bonus_cursor + 8) % 9;
                self.play_sfx("sfx_menu_up.wav");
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
            self.play_sfx("sfx_menu_down.wav");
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
            self.play_sfx("sfx_menu_select.wav");
            match i {
                0 => self.start_area(self.area_cursor),
                1 => self.start_bonus(self.bonus_cursor),
                _ => self.menu_back(),
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.menu_back();
        }
        ui.add_space(MENU_BOTTOM_SPACE);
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

    pub(super) fn show_save_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Save);
    }

    pub(super) fn show_load_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Load);
    }

    pub(super) fn show_delete_game(&mut self, ui: &mut egui::Ui) {
        self.show_save_list(ui, SaveListMode::Delete);
    }

    /// List the eight save slots.  Empty slots are greyed out for load and
    /// delete; for save they are selectable and create a new file.
    pub(super) fn show_save_list(&mut self, ui: &mut egui::Ui, mode: SaveListMode) {
        let title = match mode {
            SaveListMode::Load => "LOAD GAME",
            SaveListMode::Save => "SAVE GAME",
            SaveListMode::Delete => "DELETE GAME",
        };

        // (file exists, readable save, title shown in the list)
        let mut states: Vec<(bool, bool, String)> = Vec::with_capacity(save::SAVE_SLOT_COUNT);
        let mut entries: Vec<MenuEntry> = Vec::with_capacity(save::SAVE_SLOT_COUNT + 1);
        for slot in 0..save::SAVE_SLOT_COUNT {
            let state = match save::read_slot(&self.game_root, slot) {
                Ok(Some(save)) => (true, true, save.title()),
                Ok(None) => (false, false, "Empty".to_string()),
                Err(save::SaveError::UnsupportedFormat(_)) => {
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
            MenuNav::Select(i) if i < save::SAVE_SLOT_COUNT => {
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

    pub(super) fn show_quit_confirm(&mut self, ui: &mut egui::Ui) {
        if let Some(yes) = self.draw_confirm(ui, "QUIT GAME", "Are you sure you want to quit?") {
            if yes {
                self.game_active = false;
                self.start_credits();
            } else {
                self.menu_back();
            }
        }
    }

    pub(super) fn show_new_game_confirm(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn show_load_confirm(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn show_overwrite_confirm(&mut self, ui: &mut egui::Ui) {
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

    pub(super) fn show_save_delete_confirm(&mut self, ui: &mut egui::Ui) {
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

    /// Control settings screen — remap keyboard bindings.
    pub(super) fn show_control_settings(&mut self, ui: &mut egui::Ui) {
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
                self.play_sfx("sfx_menu_up.wav");
            }
            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                self.options_row = (self.options_row + 1) % n_rows;
                self.play_sfx("sfx_menu_down.wav");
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
                        self.play_sfx("sfx_menu_back.wav");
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
                        self.play_sfx("sfx_menu_select.wav");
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
                self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_back.wav");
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

    /// Draw the intro/main menu — vertical list matching the original GTA2.
    ///
    /// The rows are drawn with the bitmap font of the game, like the other
    /// menus: the selected row is red and has the arrows of the original
    /// around it.
    pub(super) fn show_intro(&mut self, ui: &mut egui::Ui) {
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
            self.play_sfx("sfx_menu_select.wav");
        }

        ui.add_space(MENU_ENTRY_SPACING);

        let resume_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 1;
        let resume_response =
            self.draw_menu_label(ui, &resume_text, resume_selected, resume_active, scale);
        if resume_response.hovered() {
            self.intro_selected = 1;
        }
        if resume_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
        }

        ui.add_space(MENU_ENTRY_SPACING);

        // VIEW HIGH SCORES
        let hs_selected = matches!(self.screen, Screen::Intro) && self.intro_selected == 2;
        let hs_response = self.draw_menu_label(ui, &hs_text, hs_selected, true, scale);
        if hs_response.hovered() {
            self.intro_selected = 2;
        }
        if hs_response.clicked() {
            self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            if self.intro_selected < 4 {
                self.intro_selected += 1;
            }
            self.play_sfx("sfx_menu_down.wav");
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
            self.play_sfx("sfx_menu_left.wav");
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
            self.play_sfx("sfx_menu_right.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx("sfx_menu_select.wav");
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
                    self.play_sfx("sfx_menu_select.wav");
                }
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.screen = self.menu_stack.pop().unwrap_or(Screen::Title);
            self.menu_selected = 0;
        }
    }

    /// Draw the "View High Scores" screen — scrollable area selector.
    ///
    /// The title and the heading of the area are drawn with the bitmap font
    /// of the game; the list of the scores stays plain egui text.
    pub(super) fn show_high_scores(&mut self, ui: &mut egui::Ui) {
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
            self.play_sfx("sfx_menu_left.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
            if self.selected_high_score_area < self.areas.len() - 1 {
                self.selected_high_score_area += 1;
                self.high_scores = load_high_scores(&self.game_root, self.selected_high_score_area);
            }
            self.play_sfx("sfx_menu_right.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.screen = Screen::Intro;
        }
    }

    /// Draw the edit name screen.
    ///
    /// The title and the name that is typed are drawn with the bitmap font
    /// of the game; the key legend underneath stays plain egui text.
    pub(super) fn show_edit_name(&mut self, ui: &mut egui::Ui) {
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
            self.play_sfx("sfx_menu_select.wav");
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
            self.play_sfx("sfx_menu_back.wav");
            self.edit_name.clear();
            self.screen = Screen::Intro;
        }
        if ui.input(|i| i.key_pressed(egui::Key::Backspace)) {
            self.play_sfx("sfx_menu_backspace.wav");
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
    pub(super) fn confirm_delete_player(&mut self) {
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
    pub(super) fn show_delete_confirm(&mut self, ui: &mut egui::Ui) {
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
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.delete_confirm_choice = 1;
            self.play_sfx("sfx_menu_down.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            self.play_sfx("sfx_menu_select.wav");
            if self.delete_confirm_choice == 0 {
                // YEAH! -> delete the player and return to the previous screen
                self.confirm_delete_player();
            } else {
                // NO WAY! -> just return to the previous screen
                self.screen = self.delete_confirm_back;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_back.wav");
            self.screen = self.delete_confirm_back;
        }
    }

    /// Draw the credits roll — color-coded lines scrolling upward over a
    /// black background, matching the original GTA2 end credits.  Escape
    /// skips the roll; once every line has scrolled off the top the game
    /// exits.
    pub(super) fn show_credits(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let screen_rect = ui.available_rect_before_wrap();

        let dt = self.frame_dt;
        self.credits_scroll += CREDITS_SCROLL_SPEED * dt;

        Self::paint_credits(ui, &self.credits_lines, self.credits_scroll);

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
            self.credits_lines.len(),
            screen_rect.height(),
        ) {
            self.stop_menu_music();
            self.stop_credits_music();
            std::process::exit(0);
        }

        // Keep repainting for smooth scrolling.
        ctx.request_repaint();
    }

    /// Paint the credits lines for the given scroll offset.  Split out from
    /// `show_credits` so it can be exercised headlessly in tests.
    pub(super) fn paint_credits(ui: &mut egui::Ui, lines: &[(u8, String)], scroll: f32) {
        let screen_rect = ui.available_rect_before_wrap();
        let painter = ui.painter_at(screen_rect);
        painter.rect_filled(screen_rect, 0.0, egui::Color32::BLACK);

        let first_y = credits_first_line_y(scroll, screen_rect.bottom());
        let line_height = CREDITS_LINE_HEIGHT;

        for (i, (category, text)) in lines.iter().enumerate() {
            // Empty entries are spacers: they advance the roll but draw nothing.
            if text.is_empty() {
                continue;
            }
            let y = first_y + i as f32 * line_height;
            if y < screen_rect.top() - line_height || y > screen_rect.bottom() + line_height {
                continue;
            }
            let color = match *category {
                Self::CREDIT_DEV => egui::Color32::from_rgb(120, 160, 255), // blue
                Self::CREDIT_DEPT => egui::Color32::from_rgb(120, 255, 120), // green
                Self::CREDIT_GAME => egui::Color32::YELLOW,
                _ => egui::Color32::WHITE,
            };
            painter.text(
                egui::pos2(screen_rect.center().x, y),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(16.0),
                color,
            );
        }
    }

    /// Draw the post-game results screen.  Areas show "PLAYER QUIT!", the
    /// area's top 3 high scores, a LAST/BEST statistics table, and three
    /// options.  Bonus stages show the stage letter, high scores, the score,
    /// and two options.
    pub(super) fn show_results(&mut self, ui: &mut egui::Ui) {
        ui.add_space(10.0);

        // Title.
        ui.vertical_centered(|ui| {
            let title = match self.current_play {
                PlayMode::Area(_) => self.label("plr_qut", "PLAYER QUIT!"),
                PlayMode::Bonus(stage) => format!(
                    "{} {}",
                    self.label("bonslev", "BONUS STAGE"),
                    BONUS_LETTERS[stage.min(8)]
                ),
            };
            ui.heading(egui::RichText::new(title).strong());
        });

        ui.add_space(12.0);

        // Top 3 high scores for this area/bonus stage.
        ui.vertical_centered(|ui| {
            ui.label(
                egui::RichText::new(self.label("hi_for", "HIGH SCORES FOR AREA"))
                    .color(egui::Color32::RED)
                    .strong(),
            );
        });
        ui.add_space(8.0);

        for rank in 0..3 {
            ui.horizontal(|ui| {
                ui.label(format!("{}.", rank + 1));
                match self.results_scores.get(rank) {
                    Some(score) => {
                        ui.label(&score.name);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new(format!("{}", score.score)).monospace());
                        });
                    }
                    None => {
                        ui.label("-");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(egui::RichText::new("0").monospace());
                        });
                    }
                }
            });
        }

        ui.add_space(14.0);
        ui.separator();
        ui.add_space(10.0);

        // Statistics table for areas, score line for bonus stages.
        match self.current_play {
            PlayMode::Area(_) => self.show_stats_table(ui),
            PlayMode::Bonus(_) => {
                let text = format!("{} {}", self.label("score", "SCORE"), self.current_score);
                ui.vertical_centered(|ui| {
                    ui.label(egui::RichText::new(text).heading());
                });
            }
        }

        ui.add_space(14.0);

        // Options.  Sized to fit the 640x480 frontend window along with the
        // high-score list and statistics table.
        for index in 0..self.result_option_count() {
            let enabled = self.result_option_enabled(index);
            let color = if !enabled {
                egui::Color32::DARK_GRAY
            } else if self.results_selected == index {
                egui::Color32::RED
            } else {
                egui::Color32::WHITE
            };
            let text = self.result_option_label(index);
            ui.vertical_centered(|ui| {
                ui.label(egui::RichText::new(text).color(color).size(18.0));
            });
            ui.add_space(4.0);
        }

        // Keyboard input.
        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.move_results_selection(-1);
            self.play_sfx("sfx_menu_up.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.move_results_selection(1);
            self.play_sfx("sfx_menu_down.wav");
        }
        if ui.input(|i| i.key_pressed(egui::Key::Enter))
            && self.result_option_enabled(self.results_selected)
        {
            self.play_sfx("sfx_menu_select.wav");
            let selected = self.results_selected;
            self.activate_result_option(selected);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.back_to_main_menu();
        }
    }

    /// LAST/BEST statistics table shown on the area results screen.
    pub(super) fn show_stats_table(&self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            egui::Grid::new("results_stats")
                .num_columns(3)
                .spacing([32.0, 2.0])
                .show(ui, |ui| {
                    ui.label("");
                    ui.label(egui::RichText::new(self.label("last", "LAST")).strong());
                    ui.label(egui::RichText::new(self.label("best", "BEST")).strong());
                    ui.end_row();

                    let rows = [
                        (
                            "carjack",
                            "VEHICLES HIJACKED",
                            self.stats_last.vehicles_hijacked,
                            self.stats_best.vehicles_hijacked,
                        ),
                        (
                            "car_cst",
                            "AUTO DAMAGE COST",
                            self.stats_last.auto_damage_cost,
                            self.stats_best.auto_damage_cost,
                        ),
                        (
                            "run_ovr",
                            "CIVILIANS RUN DOWN",
                            self.stats_last.civilians_run_down,
                            self.stats_best.civilians_run_down,
                        ),
                        (
                            "murder",
                            "CIVILIANS MURDERED",
                            self.stats_last.civilians_murdered,
                            self.stats_best.civilians_murdered,
                        ),
                        (
                            "cop_kl",
                            "LAWMEN KILLED",
                            self.stats_last.lawmen_killed,
                            self.stats_best.lawmen_killed,
                        ),
                        (
                            "gng_kl",
                            "GANG MEMBERS KILLED",
                            self.stats_last.gang_members_killed,
                            self.stats_best.gang_members_killed,
                        ),
                        (
                            "evsnrtg",
                            "FUGITIVE FACTOR",
                            self.stats_last.fugitive_factor,
                            self.stats_best.fugitive_factor,
                        ),
                    ];

                    for (key, fallback, last, best) in rows {
                        ui.label(self.label(key, fallback));
                        ui.label(egui::RichText::new(format!("{last}")).monospace());
                        ui.label(egui::RichText::new(format!("{best}")).monospace());
                        ui.end_row();
                    }
                });
        });
    }
}
