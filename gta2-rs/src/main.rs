//! Rebuilt GTA2 Manager — Welcome, Video, Audio and Control tabs.
//!
//! Behaviour mirrors the reverse-engineered `gta2manager.exe`:
//!   * Welcome page (dialog `0x8d`): language availability by presence of
//!     `data/bob_<c>.gxt`, text speed 1..=5 stored inverted (notes §12)
//!   * Video page (dialog `0x99`, notes §3): Noon/Dusk lighting radios
//!     (`0x51a`/`0x51d` → `Screen\lighting`)
//!   * Audio page ("Sound", dialog `0x8f`): CD/SFX volume sliders
//!     (0x7f = full) + 3D-sound checkbox (notes §5/§5b)
//!   * Control page (dialog `0x93`): 11 DIK binding slots, key capture,
//!     Default/Classic presets, save-guard semantics (notes §13)
//!   * Launch button on every settings page (Welcome / Video / Audio /
//!     Control): -> wine `gta2.exe` with settings via the wine registry
//!     (`launcher.rs`); first end-to-end milestone, notes §9.1
//!
//! Everything persists to `gta2.toml` (path overridable with `--settings`),
//! which the future rebuilt `gta2.exe` will read.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod controls;
mod launcher;
mod settings;
mod video;

use audio::AudioTab;
use controls::{ControlTab, UNSET};
use settings::{available_languages, game_root, settings_path, Settings, LANGUAGES};
use video::VideoTab;

use eframe::egui;

#[derive(Clone, Copy, PartialEq)]
enum Tab { Welcome, Options, Video, Audio, Control, Network }

/// Which sub-view is currently shown inside the Options tab.
enum OptionsView {
    /// Category selection: Control Settings, Back
    CategorySelect,
    /// Control mapping: list of bindings with arrow-key navigation
    ControlSettings,
}

const TABS: [(Tab, &str, bool); 6] = [
    (Tab::Welcome, "Welcome", true),
    (Tab::Options, "Options", true),
    (Tab::Video,   "Video",   true),     // implemented (notes §3)
    (Tab::Audio,   "Audio",   true),    // implemented (notes §5)
    (Tab::Control, "Control", true),    // implemented (notes §13)
    (Tab::Network, "Network", false),
];

struct ManagerApp {
    tab: Tab,
    settings: Settings,
    settings_path: std::path::PathBuf,
    game_root: std::path::PathBuf,
    game_bin: std::path::PathBuf,
    available: Vec<&'static settings::Language>,
    control: ControlTab,
    audio: AudioTab,
    video: VideoTab,
    status: String,
    options_view: OptionsView,
    options_row: usize,
    options_capture: Option<usize>,
}

impl ManagerApp {
    fn persist(&mut self) {
        match self.settings.save(&self.settings_path) {
            Ok(()) => {
                self.status = format!(
                    "saved → {}  (language='{}', text_speed={})",
                    self.settings_path.display(),
                    self.settings.language_code(),
                    self.settings.text_speed()
                );
            }
            Err(e) => self.status = format!("save FAILED: {e}"),
        }
    }

    fn launch(&mut self) {
        let result = launcher::launch_or_signal(
            &self.settings,
            &self.game_root,
            &self.game_bin,
            &self.settings_path,
        );
        self.status = match result {
            Ok(Some(pid)) => format!(
                "launched Rust GTA2 (pid {}) — cwd {}",
                pid,
                self.game_root.display()
            ),
            Ok(None) => format!(
                "Rust GTA2 already running — signaled reload (settings updated)"
            ),
            Err(e) => format!(
                "launch failed: {e} (game bin: {})",
                self.game_bin.display()
            ),
        };
    }

    fn show_tab_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("tabs").show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (tab, name, enabled) in TABS {
                    if ui
                        .add_enabled(
                            enabled,
                            egui::SelectableLabel::new(
                                self.tab == tab,
                                egui::RichText::new(name).strong(),
                            ),
                        )
                        .clicked() && enabled
                    {
                        self.tab = tab;
                        self.control.capture = None;
                    }
                }
            });
            ui.add_space(6.0);
            ui.separator();
        });
    }

    fn show_welcome(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Welcome");
            ui.add_space(8.0);

            ui.strong("Available languages");
            let old_code = self.settings.language_code();
            for lang in LANGUAGES {
                if !self.available.iter().any(|a| a.code == lang.code) {
                    continue;
                }
                let selected = old_code == lang.code;
                let clicked = ui.add(egui::RadioButton::new(selected, lang.label)).clicked()
                    && old_code != lang.code;
                if clicked {
                    self.settings.option.language = lang.code.to_string();
                    self.persist();
                }
            }
            if self.available.is_empty() {
                ui.label(egui::RichText::new(
                    "no data/bob_*.gxt found — run with --game <install dir>",
                ).weak());
            }

            ui.add_space(14.0);
            ui.strong("Text Speed");
            let speed = self.settings.text_speed();
            let mut slider = 6 - speed; // inverted like the original slider
            let r = egui::Slider::new(&mut slider, 1..=5)
                .show_value(false)
                .text(format!("speed {speed}"));
            let changed = ui.add(r).changed();
            if changed {
                self.settings.option.text_speed = 6 - slider;
                self.persist();
            }
            ui.label(format!("Text Speed : {speed}"));
            ui.weak("(1 = slowest, 5 = fastest; original registry value, defaulting to 3)");

            ui.add_space(14.0);
            if ui.button("Launch Game").clicked() {
                self.launch();
            }
            ui.add_space(12.0);
            ui.label(egui::RichText::new(&self.status).weak());
            ui.label(egui::RichText::new(format!("game root: {}", self.game_root.display())).weak());
        });
    }

    /// Helper: display name for a binding, showing "unset" for UNSET sentinel.
    fn key_name_or_unset(dik: u16) -> Option<String> {
        if dik == UNSET {
            Some("unset".into())
        } else {
            controls::key_name(dik)
        }
    }

    /// Options tab: category selection and control settings.
    fn show_options(&mut self, ctx: &egui::Context) {
        // Global Escape handler: go back one screen in Options
        if self.options_view != OptionsView::CategorySelect
            && ctx.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.options_view = OptionsView::CategorySelect;
            self.options_row = 0;
            self.options_capture = None;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            match self.options_view {
                OptionsView::CategorySelect => self.show_options_categories(ui),
                OptionsView::ControlSettings => self.show_control_settings(ctx, ui),
            }
        });
    }

    /// Category selection screen inside Options.
    fn show_options_categories(&mut self, ui: &mut egui::Ui) {
        ui.heading("Options");
        ui.add_space(8.0);

        let categories = ["Control Settings", "Back"];
        let n = categories.len();

        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            self.options_row = (self.options_row + n - 1) % n;
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            self.options_row = (self.options_row + 1) % n;
        }

        for (i, cat) in categories.iter().enumerate() {
            let selected = self.options_row == i;
            let clicked = if selected {
                ui.input(|i| i.key_pressed(egui::Key::Enter))
                    || ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
            } else {
                false
            };

            let btn = egui::Button::new(if selected {
                format!("▶ {cat}")
            } else {
                format!("  {cat}")
            });
            let response = ui.add(btn);
            if response.clicked() || (selected && clicked) {
                match *cat {
                    "Control Settings" => {
                        self.options_view = OptionsView::ControlSettings;
                        self.options_row = 0;
                        self.options_capture = None;
                    }
                    "Back" => {
                        self.tab = Tab::Welcome;
                        self.options_view = OptionsView::CategorySelect;
                        self.options_row = 0;
                        self.options_capture = None;
                    }
                    _ => {}
                }
            }
        }

        ui.add_space(12.0);
        ui.label(egui::RichText::new(
            "Arrow keys: navigate  Enter / Left Click: select  Esc: back",
        )
        .weak());
    }

    /// Control settings screen inside Options.
    fn show_control_settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.heading("Control Settings");
        ui.add_space(6.0);

        let slots = self.settings.control.slots();
        let n_actions = controls::ACTIONS.len();

        if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
            if self.options_row > 0 {
                self.options_row -= 1;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
            if self.options_row < n_actions - 1 {
                self.options_row += 1;
            }
        }

        if let Some(slot) = self.options_capture {
            ui.colored_label(
                egui::Color32::from_rgb(0xE5, 0xB0, 0x30),
                "Press a key… (Esc to cancel)",
            );
            ui.add_space(6.0);

            let events: Vec<egui::Event> = ctx.input(|i| i.events.clone());
            for event in events {
                match event {
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    } => {
                        self.options_capture = None;
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        ..
                    } => {
                        let Some(dik) = controls::egui_key_to_dik(key) else { continue };
                        if self.settings.control.is_duplicate(slot, dik) {
                            let other = self
                                .settings
                                .control
                                .slots()
                                .iter()
                                .position(|&s| s == dik)
                                .expect("duplicate implies a holder");
                            self.status = format!(
                                "Already bound: {} uses {} — rejected",
                                controls::ACTIONS[other],
                                controls::key_name(dik).unwrap_or_default(),
                            );
                            continue;
                        }
                        self.settings.control.set_slot(slot, dik);
                        self.options_capture = None;
                        self.persist();
                        self.status = format!(
                            "bound {} to {}",
                            controls::ACTIONS[slot],
                            controls::key_name(dik).unwrap_or_default(),
                        );
                        return;
                    }
                    _ => {}
                }
            }
            ui.add_space(12.0);
        } else {
            ui.weak("Arrow keys: navigate  Enter / Left Click: remap  Esc: back");
            ui.add_space(6.0);
        }

        for (i, action) in controls::ACTIONS.iter().enumerate() {
            let selected = self.options_row == i;
            let label = self.key_name_or_unset(slots[i]).unwrap_or_default();
            let btn_text = format!("{action: >16}:  [{label}]");
            let response = if selected {
                ui.add(
                    egui::Button::new(btn_text)
                        .fill(egui::Color32::from_rgb(0x30, 0x60, 0x90)),
                )
            } else {
                ui.add(egui::Button::new(btn_text))
            };

            let enter_or_click = if selected {
                ui.input(|i| i.key_pressed(egui::Key::Enter))
                    || ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
            } else {
                response.clicked()
            };
            if enter_or_click && self.options_capture.is_none() {
                self.options_capture = Some(i);
            }
        }

        ui.add_space(12.0);
        ui.separator();
        ui.add_space(6.0);

        if ui.button("Revert to Defaults").clicked() {
            self.settings.control.set_all(controls::DEFAULT_PRESET);
            self.persist();
            self.status = "Control bindings reset to defaults".into();
        }

        ui.add_space(6.0);

        if ui.button("Back").clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.options_view = OptionsView::CategorySelect;
            self.options_row = 0;
            self.options_capture = None;
        }

        ui.add_space(12.0);
        ui.label(egui::RichText::new(&self.status).weak());
    }

impl eframe::App for ManagerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.show_tab_bar(ctx);
        match self.tab {
            Tab::Welcome => self.show_welcome(ctx),
            Tab::Options => self.show_options(ctx),
            Tab::Control => {
                let path = self.settings_path.clone();
                // reborrow to keep the borrow checker happy inside closures
                let ManagerApp { settings, control, .. } = self;
                control.show(ctx, settings, &path, &self.game_root, &self.game_bin);
            }
            Tab::Video => {
                let path = self.settings_path.clone();
                let ManagerApp { settings, video, .. } = self;
                video.show(ctx, settings, &path, &self.game_root, &self.game_bin);
            }
            Tab::Audio => {
                let path = self.settings_path.clone();
                let ManagerApp { settings, audio, .. } = self;
                audio.show(ctx, settings, &path, &self.game_root, &self.game_bin);
            }
            Tab::Network => {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.label("not rebuilt yet — see notes/gta2-re.md");
                });
            }
        }
    }
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    // Directory of the manager executable. In the unified install layout
    // (gta2-unified/) the manager binary, the game binary, `gta2.toml` and the
    // game data all live side by side, so this is the natural default for the
    // settings file and game root. Overridable via --settings / --game /
    // --game-root / env vars.
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| std::path::PathBuf::from("."));

    let mut sp = settings_path(&argv);
    // Default settings file: `gta2.toml` next to the manager executable; fall
    // back to the historical `./gta2.toml` when it isn't there.
    if !argv.iter().any(|a| a == "--settings") && std::env::var("GTA2_MANAGER_SETTINGS").is_err() {
        let cand = exe_dir.join("gta2.toml");
        if cand.is_file() {
            sp = cand;
        }
    }
    // Resolve game root to absolute: the game is spawned with
    // current_dir = game_root (the GTA2 install folder), so a relative
    // "GTA2" would be looked up under itself and never found.
    let mut gr = if argv.iter().any(|a| a == "--game" || a == "--game-root")
        || std::env::var("GTA2_GAME_ROOT").is_ok()
    {
        game_root(&argv)
    } else {
        // Default: the manager executable's own directory (unified layout:
        // manager + game + data/ + gta2.toml side by side).
        settings::game_root_in(&argv, &exe_dir).0
    };
    if !gr.is_absolute() {
        gr = cwd.join(&gr);
    }

    if argv.iter().any(|a| a == "--dump") {
        let s = Settings::load(&sp);
        let here = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
        let (root, probed) = settings::game_root_in(&argv, &here);
        println!("settings file: {}", sp.display());
        println!("game root:     {}", root.display());
        for (cand, ok) in &probed {
            println!(
                "               probed {} {}",
                if *ok { "✓" } else { "✗" },
                cand.display()
            );
        }
        if !settings::looks_like_install(&root) {
            println!(
                "note: no data/ dir under the game root — link the install next to\n\
                 the manager (e.g. ln -s '/Users/leseman/Documents/GTA 2' GTA2),\n\
                 or pass --game <dir>"
            );
        }
        println!("language:      {}", s.language_code());
        println!("text_speed:    {}", s.text_speed());
        println!(
            "available:     {:?}",
            available_languages(&gr).iter().map(|l| l.label).collect::<Vec<_>>()
        );
        println!(
            "sound:         cd_vol={}, sfx_vol={}, do_3d_sound={} \
             (0..=127, 127 = full; flag is presence-based in the original registry)",
            s.sound.cd_vol, s.sound.sfx_vol, s.sound.do_3d_sound
        );
        println!(
            "video lighting: {} (true = Dusk / registry 1; false = Noon / registry 0)",
            s.video.lighting
        );
        println!("video gamma:     {} (Screen\\gamma; 0..=30, default 10, stored game-facing)", s.video.gamma);
        println!("video max_frame_rate: {} (Screen\\max_frame_rate; true = limiter on, default true)", s.video.max_frame_rate);
        println!(
            "video start_mode:      {} (Screen\\start_mode; true = Window, false = Full Screen, default true)",
            s.video.start_mode
        );
        println!(
            "video special_recognition: {} (Screen\\special_recognition; deferred, no UI yet, default true)",
            s.video.special_recognition
        );
        println!(
            "video do_play_movie:       {} (Screen\\do_play_movie; deferred, no UI yet, default true)",
            s.video.do_play_movie
        );
        println!(
            "video exploding_on:        {} (Screen\\exploding_on; deferred, no UI yet, default true)",
            s.video.exploding_on
        );
        println!(
            "video rendername:           {} (Screen\\rendername; DEFERRED D3D/HAL, default d3ddll.dll)",
            s.video.rendername
        );
        println!(
            "video videoname:           {} (Screen\\videoname; DEFERRED D3D/HAL, default d3ddll.dll)",
            s.video.videoname
        );
        println!(
            "video videodevice:          {} (Screen\\videodevice; DEFERRED D3D/HAL, card id default 1)",
            s.video.videodevice
        );
        println!(
            "video renderdevice:         {} (Screen\\renderdevice; DEFERRED D3D/HAL, card id default 1)",
            s.video.renderdevice
        );
        println!(
            "video full_width:          {} (Screen\\full_width; render size when windowed, default 640)",
            s.video.full_width
        );
        println!(
            "video full_height:         {} (Screen\\full_height; render height when windowed, default 480)",
            s.video.full_height
        );
        println!(
            "video window_width:        {} (Screen\\window_width; resolution when full screen, default 640)",
            s.video.window_width
        );
        println!(
            "video window_height:       {} (Screen\\window_height; resolution when full screen, default 480)",
            s.video.window_height
        );
        println!("control bindings ([control] \"0\"..\"10\", DIK codes):");
        for (i, name) in controls::ACTIONS.iter().enumerate() {
            let dik = s.control.slots()[i];
            println!(
                "  {i:2} {name:16} = {dik:5} {name2}",
                name2 = controls::key_name(dik).unwrap_or_else(|| "unset".into()),
            );
        }
        return;
    }

    let settings = Settings::load(&sp);
    let available = available_languages(&gr);
    let game_bin = launcher::resolve_game_bin(&argv, &cwd, &gr, &exe_dir);
    // Resolve settings path to absolute: the game is spawned with
    // current_dir = game_root (the GTA2 install folder), so a relative
    // "gta2.toml" would be looked for under game_root and never found.
    let settings_path = if sp.is_absolute() {
        sp.clone()
    } else {
        cwd.join(&sp)
    };

    let app = ManagerApp {
        tab: Tab::Welcome,
        settings,
        settings_path,
        game_root: gr,
        game_bin,
        available,
        control: ControlTab::new(),
        audio: AudioTab::new(),
        video: VideoTab::new(),
        status: String::new(),
        options_view: OptionsView::CategorySelect,
        options_row: 0,
        options_capture: None,
    };

    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("GTA2 Manager (Rust rebuild)")
            .with_inner_size([480.0, 560.0]),
        ..Default::default()
    };

    // Write a PID file next to the executable so the rebuilt game can detect
    // a running manager and bring it to the front (original behaviour:
    // Options in the game switches to the manager).
    let pid_file = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.join("gta2-manager.pid")));
    if let Some(ref pf) = pid_file {
        let _ = std::fs::write(pf, std::process::id().to_string());
    }

    let result = eframe::run_native("GTA2 Manager", native, Box::new(|_cc| Ok(Box::new(app))));

    // Clean up the PID file on exit.
    if let Some(ref pf) = pid_file {
        let _ = std::fs::remove_file(pf);
    }
    let _ = result;
}
