//! The background pictures of the front end.
//!
//! The original game draws its menus on top of the Targa pictures in
//! `data/frontend`.  A normal menu screen is not one picture but two: a
//! left panel of 278x480 pixels that is swapped while the cursor moves and
//! a right background of 362x480 pixels that stays the same.  A few screens
//! - the high scores and the credits - use one picture of 640x480 pixels
//! instead.
//!
//! All of the front end is laid out in a fixed space of 640x480 pixels.
//! That space is fitted into the window here, without changing its shape,
//! so the space around it shows as black bars.

use super::*;

/// The width of the design space of the front end.
pub(super) const DESIGN_WIDTH: f32 = 640.0;

/// The height of the design space of the front end.
pub(super) const DESIGN_HEIGHT: f32 = 480.0;

/// The width of the left panel of a menu screen.
pub(super) const LEFT_PANEL_WIDTH: f32 = 278.0;

/// The x of the texts of a menu.
///
/// The original draws the entries of a menu on the black right half of the
/// picture behind them, starting at `x = 300`.
pub(super) const MENU_TEXT_X: f32 = 300.0;

/// The y where the texts of a menu start.
///
/// The logo of the game is part of the picture and reaches down to
/// `y = 130`, so the texts start below it.
pub(super) const MENU_TEXT_TOP: f32 = 130.0;

/// The place of the header of the credits, which is drawn on top of the
/// roll: the picture is 451x144 pixels and sits at `(85, 0)`.
pub(super) const CREDITS_MASK_X: f32 = 85.0;
pub(super) const CREDITS_MASK_Y: f32 = 0.0;
pub(super) const CREDITS_MASK_WIDTH: f32 = 451.0;
pub(super) const CREDITS_MASK_HEIGHT: f32 = 144.0;

/// The rectangle the front end is drawn in.
///
/// The 640x480 design space is fitted into the window without changing its
/// shape, so the space around it shows as black bars.  A window that is
/// wider than 4:3 gets bars on the sides, a taller one bars above and
/// below.
pub(super) fn frontend_rect(available: egui::Rect) -> egui::Rect {
    if available.width() <= 0.0 || available.height() <= 0.0 {
        return available;
    }
    let scale = (available.width() / DESIGN_WIDTH).min(available.height() / DESIGN_HEIGHT);
    let size = egui::vec2(DESIGN_WIDTH * scale, DESIGN_HEIGHT * scale);
    egui::Rect::from_center_size(available.center(), size)
}

/// The factor the design space is scaled by.
pub(super) fn design_scale(rect: egui::Rect) -> f32 {
    rect.width() / DESIGN_WIDTH
}

/// A point of the design space on the screen.
pub(super) fn design_pos(rect: egui::Rect, x: f32, y: f32) -> egui::Pos2 {
    let scale = design_scale(rect);
    egui::pos2(rect.left() + x * scale, rect.top() + y * scale)
}

/// A rectangle of the design space on the screen.
pub(super) fn design_rect(rect: egui::Rect, x: f32, y: f32, width: f32, height: f32) -> egui::Rect {
    let scale = design_scale(rect);
    egui::Rect::from_min_max(
        egui::pos2(rect.left() + x * scale, rect.top() + y * scale),
        egui::pos2(
            rect.left() + (x + width) * scale,
            rect.top() + (y + height) * scale,
        ),
    )
}

/// Draw a picture over a rectangle.
pub(super) fn paint_picture(ui: &egui::Ui, texture: &egui::TextureHandle, rect: egui::Rect) {
    egui::Image::new((texture.id(), rect.size())).paint_at(ui, rect);
}

/// Draw a left panel and a right background side by side.
///
/// The two pictures meet at `x = 278` of the design space.  Both are scaled
/// by the same factor, so the seam stays where it is.
pub(super) fn paint_two(
    ui: &egui::Ui,
    left: &egui::TextureHandle,
    right: &egui::TextureHandle,
    rect: egui::Rect,
) {
    let (left_rect, right_rect) = two_rects(rect);
    paint_picture(ui, left, left_rect);
    paint_picture(ui, right, right_rect);
}

/// The two halves of a menu screen.
fn two_rects(rect: egui::Rect) -> (egui::Rect, egui::Rect) {
    let scale = design_scale(rect);
    let split = rect.left() + LEFT_PANEL_WIDTH * scale;
    let left = egui::Rect::from_min_max(rect.left_top(), egui::pos2(split, rect.bottom()));
    let right = egui::Rect::from_min_max(egui::pos2(split, rect.top()), rect.right_bottom());
    (left, right)
}

/// The pictures that make the background of a screen.
pub(super) enum FrontendBackground {
    /// A left panel and a right background, side by side.
    Two {
        /// The picture of the left panel (278x480).
        left: &'static str,
        /// The picture of the right background (362x480).
        right: &'static str,
    },
    /// One picture over the whole screen (640x480).
    Full(&'static str),
}

/// The textures of the pictures of the front end.
///
/// Every picture is read and uploaded once and then kept, so moving the
/// cursor through a menu does not read any file again.
pub(super) struct FrontendTextures {
    /// The texture manager of the egui context the textures belong to.
    manager: Option<Arc<egui::epaint::mutex::RwLock<egui::epaint::TextureManager>>>,
    /// The textures, by file name.  `None` means the file is missing or
    /// broken; that is remembered too, so the file is not looked for again
    /// and again.
    textures: HashMap<String, Option<egui::TextureHandle>>,
}

impl FrontendTextures {
    /// A cache without any pictures in it.
    pub(super) fn new() -> Self {
        Self {
            manager: None,
            textures: HashMap::new(),
        }
    }

    /// Read a picture and upload it, unless it is already there.
    pub(super) fn ensure(&mut self, ctx: &egui::Context, game_root: &Path, name: &str) {
        // The textures belong to the egui context that uploaded them; when
        // the context is replaced they have to be uploaded again.
        let manager = ctx.tex_manager();
        let same_context = match &self.manager {
            Some(old) => Arc::ptr_eq(old, &manager),
            None => false,
        };
        if !same_context {
            self.manager = Some(manager);
            self.textures.clear();
        }
        if self.textures.contains_key(name) {
            return;
        }
        let texture = load_picture(ctx, game_root, name);
        self.textures.insert(name.to_string(), texture);
    }

    /// The texture of a picture, if the picture could be read.
    pub(super) fn get(&self, name: &str) -> Option<&egui::TextureHandle> {
        self.textures.get(name).and_then(|texture| texture.as_ref())
    }
}

/// Read a picture of the front end and upload it into the egui context.
///
/// The pictures live in the `frontend` folder of the data directory.  A
/// missing or broken file is not an error: the menu simply keeps its plain
/// background.
fn load_picture(ctx: &egui::Context, game_root: &Path, name: &str) -> Option<egui::TextureHandle> {
    let path = data_file(game_root, &format!("frontend/{name}"));
    let bytes = std::fs::read(&path).ok()?;
    let image = decode_tga(&bytes)?;
    let picture =
        egui::ColorImage::from_rgba_unmultiplied([image.width, image.height], &image.rgba);
    Some(ctx.load_texture(
        format!("frontend/{name}"),
        picture,
        egui::TextureOptions::NEAREST,
    ))
}

impl super::app::GameApp {
    /// The pictures that make the background of the current screen.
    ///
    /// The original game swaps the left panel while the cursor moves, so
    /// the picture of the panel depends on what is selected.
    pub(super) fn frontend_background(&self) -> Option<FrontendBackground> {
        match self.screen {
            // A dialog is drawn on the background of the screen it was
            // opened from.
            Screen::QuitConfirm
            | Screen::NewGameConfirm
            | Screen::LoadConfirm
            | Screen::OverwriteConfirm
            | Screen::SaveDeleteConfirm
            | Screen::DeleteConfirm => {
                let parent = match self.screen {
                    // The delete dialog remembers its screen, because it
                    // does not go through the menu stack.
                    Screen::DeleteConfirm => self.delete_confirm_back,
                    _ => *self.menu_stack.last()?,
                };
                self.background_of(parent)
            }
            screen => self.background_of(screen),
        }
    }

    /// The pictures that make the background of a screen.
    fn background_of(&self, screen: Screen) -> Option<FrontendBackground> {
        match screen {
            Screen::Title => Some(FrontendBackground::Two {
                left: match self.menu_selected {
                    1 => "1_options.tga",
                    2 => "1_quit.tga",
                    _ => "1_play.tga",
                },
                right: "1.tga",
            }),
            Screen::Intro => Some(FrontendBackground::Two {
                left: self.intro_left_panel(),
                right: "2.tga",
            }),
            // Start new game and delete game work on the player, the other
            // rows of the play menu work on the saved games.
            Screen::PlayMenu | Screen::MainMenu => Some(FrontendBackground::Two {
                left: match self.menu_selected {
                    0 | 2 => "2_name.tga",
                    _ => "2_restart.tga",
                },
                right: "2.tga",
            }),
            Screen::PausePlayMenu => Some(FrontendBackground::Two {
                left: match self.menu_selected {
                    1 | 3 => "2_name.tga",
                    _ => "2_restart.tga",
                },
                right: "2.tga",
            }),
            Screen::PauseMenu => Some(FrontendBackground::Two {
                left: match self.menu_selected {
                    0 | 6 => "2_restart.tga",
                    1 => "2_name.tga",
                    2 => self.area_left_panel(),
                    3 | 4 => "2_league.tga",
                    5 => "1_options.tga",
                    _ => "2_restart.tga",
                },
                right: "2.tga",
            }),
            Screen::Briefs => Some(FrontendBackground::Two {
                left: "2_league.tga",
                right: "2.tga",
            }),
            Screen::AreaSelect => Some(FrontendBackground::Two {
                // The screen has three rows: the area, the bonus stage and
                // the way back.  The area shows the picture of its city and
                // the bonus stage the picture of its group of stages, the
                // way back wears the picture of the restart of the game.
                left: match self.menu_selected {
                    1 => self.bonus_left_panel(),
                    2 => "2_restart.tga",
                    _ => self.area_left_panel(),
                },
                right: "2.tga",
            }),
            Screen::EditName => Some(FrontendBackground::Two {
                left: "2_name.tga",
                right: "2.tga",
            }),
            Screen::LoadGame | Screen::SaveGame | Screen::DeleteGame => {
                Some(FrontendBackground::Two {
                    left: "2_restart.tga",
                    right: "2.tga",
                })
            }
            // The options are an addition of the rebuild: the original left
            // them to the manager of the game.
            Screen::OptionsMenu
            | Screen::ControlSettings
            | Screen::AudioSetup
            | Screen::LanguageSetup
            | Screen::DisplaySetup => Some(FrontendBackground::Two {
                left: "1_options.tga",
                right: "1.tga",
            }),
            Screen::ViewHighScores => Some(FrontendBackground::Full("3_tables.tga")),
            Screen::Credits => Some(FrontendBackground::Full("credits.tga")),
            // The game and the pause screen keep the frame of the game.
            Screen::Playing | Screen::Pause => None,
            // The map of the area draws itself on a black background.
            Screen::AreaMap => None,
            // The screen that asks for the install has no picture: the
            // pictures of the front end are in the data that is missing.
            Screen::FindGame => None,
            // The dialogs are handled by `frontend_background` above.
            Screen::QuitConfirm
            | Screen::NewGameConfirm
            | Screen::LoadConfirm
            | Screen::OverwriteConfirm
            | Screen::SaveDeleteConfirm
            | Screen::DeleteConfirm => None,
        }
    }

    /// The picture of the left panel of the play page.
    ///
    /// The five rows of the play page are the player, the saved games, the
    /// high scores, the areas and the bonus stages; each of them has its
    /// own picture.
    fn intro_left_panel(&self) -> &'static str {
        match self.intro_selected {
            0 => "2_name.tga",
            1 => "2_restart.tga",
            2 => "2_league.tga",
            3 => self.area_left_panel(),
            4 => self.bonus_left_panel(),
            _ => "2_name.tga",
        }
    }

    /// The picture of the left panel of the area that is selected.
    fn area_left_panel(&self) -> &'static str {
        match self.area_cursor {
            0 => "2_level1.tga",
            1 => "2_level2.tga",
            2 => "2_level3.tga",
            _ => "2_level1.tga",
        }
    }

    /// The picture of the left panel of the bonus stage that is selected.
    ///
    /// The original has three pictures for the nine bonus stages: the
    /// stages A to C share the first one, D to F the second and G to I the
    /// third.
    fn bonus_left_panel(&self) -> &'static str {
        match self.bonus_cursor {
            0..=2 => "2_bonus1.tga",
            3..=5 => "2_bonus2.tga",
            _ => "2_bonus3.tga",
        }
    }

    /// Make sure a picture of the front end is loaded.
    ///
    /// Returns whether it could be read.
    pub(super) fn frontend_picture_loaded(&mut self, ui: &egui::Ui, name: &str) -> bool {
        self.frontend_textures
            .ensure(ui.ctx(), &self.game_root, name);
        self.frontend_textures.get(name).is_some()
    }

    /// The area the texts of a menu are drawn in.
    ///
    /// The original draws the entries of a menu on the black right half of
    /// the picture behind them, below the logo of the game; the left half
    /// of the picture is the artwork.  Without a picture behind the menu
    /// the texts use the whole screen.
    pub(super) fn menu_area(&self, ui: &egui::Ui) -> Option<egui::Rect> {
        let background = self.frontend_background()?;
        // The roll of the credits is the only screen that uses the whole
        // picture; every other screen has a black right half.
        let name = match background {
            FrontendBackground::Two { right, .. } => right,
            FrontendBackground::Full(name) if name != "credits.tga" => name,
            FrontendBackground::Full(_) => return None,
        };
        // Only when the picture is really there.
        if self.frontend_textures.get(name).is_none() {
            return None;
        }
        let rect = frontend_rect(ui.available_rect_before_wrap());
        let scale = design_scale(rect);
        Some(egui::Rect::from_min_max(
            egui::pos2(
                rect.left() + MENU_TEXT_X * scale,
                rect.top() + MENU_TEXT_TOP * scale,
            ),
            rect.right_bottom(),
        ))
    }

    /// Draw something in the area of the texts of a menu.
    ///
    /// The original draws the texts of a menu on the black right half of
    /// the picture behind them, so the artwork on the left half stays
    /// clear.  Without a picture behind the menu the whole screen is used.
    pub(super) fn with_menu_ui<R>(
        &mut self,
        ui: &mut egui::Ui,
        f: impl FnOnce(&mut Self, &mut egui::Ui) -> R,
    ) -> R {
        match self.menu_area(ui) {
            Some(area) => {
                let mut menu_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(area)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                f(self, &mut menu_ui)
            }
            None => f(self, ui),
        }
    }

    /// Draw the background of the current screen.
    ///
    /// The window is filled with black first, so the bars around the
    /// 640x480 design space stay black.  When a picture is missing the
    /// background is left alone and the menu keeps its plain look.
    pub(super) fn paint_frontend_background(&mut self, ui: &mut egui::Ui) {
        let Some(background) = self.frontend_background() else {
            return;
        };
        let available = ui.available_rect_before_wrap();
        let rect = frontend_rect(available);

        match background {
            FrontendBackground::Full(name) => {
                self.frontend_textures
                    .ensure(ui.ctx(), &self.game_root, name);
                let Some(texture) = self.frontend_textures.get(name) else {
                    return;
                };
                ui.painter_at(available)
                    .rect_filled(available, 0.0, egui::Color32::BLACK);
                paint_picture(ui, texture, rect);
            }
            FrontendBackground::Two { left, right } => {
                self.frontend_textures
                    .ensure(ui.ctx(), &self.game_root, left);
                self.frontend_textures
                    .ensure(ui.ctx(), &self.game_root, right);
                let left_texture = self.frontend_textures.get(left);
                let right_texture = self.frontend_textures.get(right);
                if left_texture.is_none() && right_texture.is_none() {
                    return;
                }
                ui.painter_at(available)
                    .rect_filled(available, 0.0, egui::Color32::BLACK);
                let (left_rect, right_rect) = two_rects(rect);
                // While the cursor is on the map entry of the pause menu,
                // the left panel shows the map of the area.
                let map_texture =
                    if self.screen == Screen::PauseMenu && self.menu_selected == PAUSE_MAP_ROW {
                        self.area_map
                            .as_mut()
                            .map(|area_map| area_map.texture(ui.ctx()))
                    } else {
                        None
                    };
                // A picture that is missing leaves a plain black panel.
                match (map_texture, left_texture) {
                    (Some(texture), _) => paint_area_map(ui, &texture, left_rect),
                    (None, Some(texture)) => paint_picture(ui, texture, left_rect),
                    (None, None) => {
                        ui.painter_at(left_rect)
                            .rect_filled(left_rect, 0.0, egui::Color32::BLACK);
                    }
                }
                match right_texture {
                    Some(texture) => paint_picture(ui, texture, right_rect),
                    None => {
                        ui.painter_at(right_rect).rect_filled(
                            right_rect,
                            0.0,
                            egui::Color32::BLACK,
                        );
                    }
                }
            }
        }
    }

    /// Draw the header of the credits on top of the roll.
    ///
    /// The original draws the picture after the text, so the header hides
    /// the lines that scroll behind it.
    pub(super) fn paint_credits_mask(&mut self, ui: &egui::Ui) {
        if !self.frontend_picture_loaded(ui, "mask3.tga") {
            return;
        }
        let Some(texture) = self.frontend_textures.get("mask3.tga") else {
            return;
        };
        let rect = frontend_rect(ui.available_rect_before_wrap());
        let mask = design_rect(
            rect,
            CREDITS_MASK_X,
            CREDITS_MASK_Y,
            CREDITS_MASK_WIDTH,
            CREDITS_MASK_HEIGHT,
        );
        paint_picture(ui, texture, mask);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_design_space_fills_a_window_of_the_same_size() {
        let available = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
        let rect = frontend_rect(available);
        assert_eq!(rect, available, "the design space fills the window");
        assert_eq!(design_scale(rect), 1.0);
    }

    #[test]
    fn a_wide_window_gets_bars_on_the_sides() {
        let available = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
        let rect = frontend_rect(available);
        // The height is the limit, so the picture is 1440x1080.
        assert_eq!(rect.width(), 1440.0);
        assert_eq!(rect.height(), 1080.0);
        let ratio = rect.width() / rect.height();
        assert!((ratio - 4.0 / 3.0).abs() < 0.001, "the shape is kept");
        // The bars are on the left and the right.
        assert_eq!(rect.left(), 240.0);
        assert_eq!(rect.right(), 1680.0);
    }

    #[test]
    fn a_tall_window_gets_bars_above_and_below() {
        let available = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 960.0));
        let rect = frontend_rect(available);
        assert_eq!(rect.width(), 640.0);
        assert_eq!(rect.height(), 480.0);
        assert_eq!(rect.top(), 240.0);
        assert_eq!(rect.bottom(), 720.0);
    }

    #[test]
    fn the_positions_of_the_design_space_follow_the_scale() {
        let available = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 960.0));
        let rect = frontend_rect(available);
        assert_eq!(design_scale(rect), 2.0);
        assert_eq!(design_pos(rect, 0.0, 0.0), egui::pos2(0.0, 0.0));
        assert_eq!(design_pos(rect, 320.0, 240.0), egui::pos2(640.0, 480.0));
        assert_eq!(design_pos(rect, 278.0, 0.0), egui::pos2(556.0, 0.0));
    }

    #[test]
    fn the_two_halves_of_a_menu_meet_at_the_seam() {
        let available = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
        let rect = frontend_rect(available);
        let (left, right) = two_rects(rect);
        assert_eq!(left.left(), 0.0);
        assert_eq!(left.width(), 278.0);
        assert_eq!(left.height(), 480.0);
        assert_eq!(right.left(), 278.0);
        assert_eq!(right.width(), 362.0);
        assert_eq!(right.height(), 480.0);
        assert_eq!(left.right(), right.left(), "the halves touch");
    }

    #[test]
    fn the_halves_keep_their_seam_when_the_window_is_bigger() {
        let available = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920.0, 1080.0));
        let rect = frontend_rect(available);
        let (left, right) = two_rects(rect);
        assert_eq!(left.right(), right.left());
        // The seam is at 278 of the 640 pixels of the design space.
        assert_eq!(right.left() - rect.left(), 278.0 * 2.25);
    }
}
