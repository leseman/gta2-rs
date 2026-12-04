//! The screen that asks for the install of the original game.
//!
//! The data of GTA2 is copyrighted and cannot be part of this repository, so
//! the game has to find it in an install of the original game.  The probe in
//! [`crate::game::paths`] looks at the environment, at the settings file and
//! at the usual install directories; when none of them has the data - the
//! game was downloaded and the install is somewhere else, or the install was
//! moved - this screen asks where the game is.
//!
//! The answer is written to the settings file (`[game] game_root`), so the
//! question is asked once and not on every start.

use super::*;

/// The name of the folder with the data inside an install.
const DATA_DIR: &str = "data";

/// A file every install of GTA2 has in its data folder.
///
/// It is used to recognize a data folder that was picked instead of the
/// install that holds it.
const MAP_FILE: &str = "wil.gmp";

/// The names the original installer used for the install directory.
const INSTALL_DIR_NAMES: [&str; 2] = ["GTA2", "GTA 2"];

/// Does this directory hold the data of the original game?
pub(super) fn has_game_data(root: &Path) -> bool {
    root.join(DATA_DIR).is_dir()
}

/// The directory of the executable, if it can be found.
pub(super) fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
}

/// Expand a `~` at the start of a path to the home directory.
pub(super) fn expand_home(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if trimmed == "~" {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home);
        }
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Check that a path is an install of the original game.
///
/// The data folder itself is accepted as well: the install that holds it is
/// used then.  The error says what is wrong with the path.
pub(super) fn check_game_root(path: &str) -> Result<PathBuf, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("No folder is named yet.".to_string());
    }
    let path = expand_home(trimmed);
    if !path.is_dir() {
        return Err(format!("There is no folder at {}.", path.display()));
    }
    if has_game_data(&path) {
        return Ok(path);
    }
    // The data folder itself: the install is its parent.
    if path.join(MAP_FILE).is_file() {
        if let Some(parent) = path.parent() {
            return Ok(parent.to_path_buf());
        }
    }
    Err(format!(
        "{} has no {} folder - that is not an install of GTA2.",
        path.display(),
        DATA_DIR
    ))
}

/// The folders the game offers as a guess: the places the original game is
/// usually installed in.
pub(super) fn usual_install_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return dirs;
    };
    for name in INSTALL_DIR_NAMES {
        dirs.push(home.join("Documents").join(name));
        dirs.push(home.join("Games").join(name));
        dirs.push(home.join(name));
    }
    dirs
}

/// The path the "find the game" screen starts with.
///
/// The first of the usual install directories that has the data wins; if
/// none of them has it, the folder the game was started in is offered, so
/// the user can see where the game was looking.
pub(super) fn first_guess(game_root: &Path) -> String {
    for dir in usual_install_dirs() {
        if has_game_data(&dir) {
            return dir.display().to_string();
        }
    }
    game_root.display().to_string()
}

impl GameApp {
    /// Draw the screen that asks for the install of the original game.
    ///
    /// The path can be typed or picked with the dialog of the system.  When
    /// the folder holds the data, the game uses it from now on and remembers
    /// it in the settings file.
    pub(super) fn show_find_game(&mut self, ui: &mut egui::Ui) {
        // The context is a handle that can be cloned, so the ui can be
        // borrowed while it is drawn.
        let ctx = ui.ctx().clone();
        // The screen is a dialog of its own and not part of the 640x480
        // space of the front end, so it is drawn in the window itself.
        let available = ui.available_rect_before_wrap();
        let size = egui::vec2(560.0, 360.0).min(available.size());
        let panel = egui::Rect::from_center_size(available.center(), size);

        let mut use_folder = false;
        let mut browse = false;
        let mut quit = false;

        ui.scope_builder(egui::UiBuilder::new().max_rect(panel), |ui| {
            // The panel of the screen: a dark box with a red border.
            ui.painter_at(panel)
                .rect_filled(panel, 0.0, egui::Color32::from_rgb(16, 16, 16));
            ui.painter_at(panel).rect_stroke(
                panel,
                0.0,
                egui::Stroke::new(2.0, egui::Color32::from_rgb(180, 30, 30)),
                egui::StrokeKind::Inside,
            );
            let inner = panel.shrink(20.0);
            ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
                ui.vertical_centered(|ui| {
                    ui.label(
                        egui::RichText::new("THE GAME IS NOT THERE")
                            .size(22.0)
                            .strong()
                            .color(egui::Color32::WHITE),
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "The rebuild needs the data of the original game - the maps, \
                         the music and the pictures of the front end.  It is not part \
                         of this download, so the game has to be told where the \
                         original game is installed.",
                    )
                    .color(egui::Color32::LIGHT_GRAY)
                    .size(13.0),
                );
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("Folder of GTA2")
                        .color(egui::Color32::WHITE)
                        .strong(),
                );
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.find_game_path)
                        .desired_width(f32::INFINITY)
                        .hint_text("~/Games/GTA2"),
                );
                // The enter key in the text field uses the folder as well.
                if response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    use_folder = true;
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Browse…").clicked() {
                        browse = true;
                    }
                    if ui.button("Use this folder").clicked() {
                        use_folder = true;
                    }
                    if ui.button("Quit").clicked() {
                        quit = true;
                    }
                });

                // The usual install directories are offered as a shortcut.
                let usual = usual_install_dirs();
                if !usual.is_empty() {
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Try:")
                                .color(egui::Color32::DARK_GRAY)
                                .size(12.0),
                        );
                        for dir in usual {
                            if ui
                                .button(
                                    egui::RichText::new(dir.display().to_string())
                                        .size(12.0)
                                        .color(egui::Color32::GRAY),
                                )
                                .clicked()
                            {
                                self.find_game_path = dir.display().to_string();
                            }
                        }
                    });
                }

                if !self.find_game_status.is_empty() {
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new(&self.find_game_status)
                            .color(egui::Color32::from_rgb(255, 90, 90))
                            .size(13.0),
                    );
                }
            });
        });

        if browse {
            if let Some(dir) = pick_folder(&self.find_game_path) {
                self.find_game_path = dir.display().to_string();
                self.find_game_status.clear();
            }
        }
        if use_folder {
            match check_game_root(&self.find_game_path) {
                Ok(root) => self.apply_game_root(root),
                Err(reason) => self.find_game_status = reason,
            }
        }
        if quit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// Use an install of the original game from now on.
    ///
    /// The folder is remembered in the settings file, so the game does not
    /// ask for it again, and everything that was read from the old folder is
    /// read again from the new one.
    pub(super) fn apply_game_root(&mut self, root: PathBuf) {
        eprintln!("gta2: game_root = {}", root.display());
        self.game_root = root.clone();
        self.find_game_path = root.display().to_string();
        self.find_game_status.clear();

        // Remember the folder, so the game does not ask again.
        self.settings.game_root = Some(root.display().to_string());
        match self.settings.save(&self.settings_path) {
            Ok(()) => {}
            Err(e) => {
                // The game may have been started from a folder that cannot be
                // written to (a download folder, the root of a disk); the
                // settings then go next to the game itself.
                let fallback = exe_dir().map(|dir| dir.join("gta2.toml"));
                match fallback {
                    Some(path) if path != self.settings_path => match self.settings.save(&path) {
                        Ok(()) => {
                            self.settings_path = path.clone();
                            // The saves live next to the settings, so they
                            // move with them.
                            self.save_root = path
                                .parent()
                                .filter(|dir| !dir.as_os_str().is_empty())
                                .unwrap_or_else(|| Path::new("."))
                                .to_path_buf();
                            self.status = format!("the settings are now in {}", path.display());
                        }
                        Err(e) => self.status = format!("the folder could not be saved: {e}"),
                    },
                    _ => self.status = format!("the folder could not be saved: {e}"),
                }
            }
        }

        // Read the data of the new install: the texts, the players and the
        // high scores.
        self.reload_gxt();
        self.player_slots = load_player_slots(&self.game_root);
        self.high_scores = load_high_scores(&self.game_root, self.selected_high_score_area);
        self.menu_font = None;
        self.frontend_textures = FrontendTextures::new();
        self.movie.paths = intro_movie_paths(&self.game_root);
        self.movie.path = self.movie.paths.first().cloned().unwrap_or_default();
        self.movie.movie_index = 0;

        self.screen = Screen::Title;
        self.menu_selected = 0;
    }
}

/// Let the user pick a folder with the dialog of the system.
///
/// The dialog starts in the folder that is named in the text field, when
/// that folder exists.
fn pick_folder(start: &str) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().set_title("Select the folder of GTA2");
    let start = expand_home(start);
    if start.is_dir() {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory that holds a `data` directory.
    fn install(base: &Path, name: &str) -> PathBuf {
        let dir = base.join(name);
        std::fs::create_dir_all(dir.join(DATA_DIR)).expect("the install directory");
        dir
    }

    #[test]
    fn an_install_with_a_data_folder_is_accepted() {
        let base = std::env::temp_dir().join(format!("gta2-find-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = install(&base, "GTA2");
        assert_eq!(check_game_root(&dir.display().to_string()), Ok(dir));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn the_data_folder_itself_is_accepted_as_well() {
        let base = std::env::temp_dir().join(format!("gta2-find-data-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = install(&base, "GTA2");
        let data = dir.join(DATA_DIR);
        std::fs::write(data.join(MAP_FILE), b"x").expect("the map file");
        assert_eq!(check_game_root(&data.display().to_string()), Ok(dir));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_folder_without_the_data_is_refused() {
        let base = std::env::temp_dir().join(format!("gta2-find-empty-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("the base directory");
        let error = check_game_root(&base.display().to_string()).unwrap_err();
        assert!(error.contains(DATA_DIR), "{error}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_folder_that_is_not_there_is_refused() {
        let error = check_game_root("/this/folder/is/not/there").unwrap_err();
        assert!(error.contains("no folder"), "{error}");
    }

    #[test]
    fn an_empty_path_is_refused() {
        let error = check_game_root("   ").unwrap_err();
        assert!(error.contains("No folder"), "{error}");
    }

    #[test]
    fn a_tilde_is_the_home_directory() {
        let Some(home) = std::env::var_os("HOME") else {
            return;
        };
        assert_eq!(expand_home("~"), PathBuf::from(&home));
        assert_eq!(
            expand_home("~/Documents"),
            PathBuf::from(&home).join("Documents")
        );
    }

    /// The usual install directories are offered as a guess.
    #[test]
    fn the_usual_install_directories_are_offered() {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
            return;
        };
        let dirs = usual_install_dirs();
        for wanted in [
            home.join("Documents").join("GTA2"),
            home.join("Games").join("GTA2"),
            home.join("GTA2"),
        ] {
            assert!(dirs.contains(&wanted), "{wanted:?} is not offered");
        }
    }
}
