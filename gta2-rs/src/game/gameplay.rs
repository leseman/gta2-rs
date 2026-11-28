//! The running game: starting an area or a bonus stage, loading the
//! level and drawing the world the player is in.

use super::*;

/// Local ped sprite for the player's standing frame.
///
/// `PLAYER_PED` spawns `player_2` with `graphic_type character_1` (sprite base
/// 158) and `Char_Anim_state::Standing_2`, whose first frame is offset 53:
/// 158 + 53 + 0 = 211. Ped graphics start at index 1 of the `SPRB` bases.
pub(super) const PLAYER_STANDING_PED: usize = 211;

/// Number of frames in the standing animation.
///
/// `Char_Anim_state::Standing_2` shows `baseId + 53 + frame`
/// (`Char::UpdateAnimState_546360`), so the idle animation is
/// 158 + 53 + 0 ..= 158 + 53 + 3 = 211..=214.
pub(super) const PLAYER_STANDING_FRAMES: usize = 4;

/// Local ped sprite for the player's first walking frame.
///
/// `Char_Anim_state::Walking_0` shows `baseId + weapon_ofs + frame`, and
/// `weapon_ofs` is 0 without a weapon: the walking animation is
/// 158 + 0 + 0 ..= 158 + 0 + 5 = 158..=163.
///
/// (The engine's other walking set, `baseId + 143 + frame`, belongs to the
/// `field_10_char_state == 0` case - the ped aiming a weapon.)
pub(super) const PLAYER_WALK_PED: usize = 158;

/// Number of frames in the walking animation.
pub(super) const PLAYER_WALK_FRAMES: usize = 6;

/// Local ped sprite for the player's first running frame.
///
/// `Char_Anim_state::Running_1` shows `baseId + weapon_ofs + frame + 8`,
/// and `weapon_ofs` is 0 without a weapon: the running animation is
/// 158 + 0 + 8 + 0 ..= 158 + 0 + 8 + 5 = 166..=171.
///
/// (The engine's other running set, `baseId + 135 + frame`, belongs to the
/// `field_10_char_state == 0` case.)
pub(super) const PLAYER_RUN_PED: usize = 166;

/// Number of frames in the running animation.
pub(super) const PLAYER_RUN_FRAMES: usize = 6;

/// Local ped sprite for the player's first walking frame with a weapon.
///
/// `Char::UpdateAnimState_546360` adds the offset `weapon_ofs` = 37 to the
/// sprite id while the ped holds a weapon, so the walk is
/// 158 + 37 + 0 ..= 158 + 37 + 5 = 195..=200.
pub(super) const PLAYER_WALK_WEAPON_PED: usize = 195;

/// Local ped sprite for the player's first running frame with a weapon.
///
/// The engine adds 8 to the weapon offset while the ped runs, so the run is
/// 158 + 45 + 0 ..= 158 + 45 + 5 = 203..=208.
pub(super) const PLAYER_RUN_WEAPON_PED: usize = 203;

/// Local ped sprite of the player shooting while it stands still.
///
/// `Char_Anim_state::Standing_2` shows `baseId + 139` while the ped
/// attacks with a weapon: 158 + 139 = 297.
pub(super) const PLAYER_FIRE_PED: usize = 297;

/// Number of frames of the shooting pose.
pub(super) const PLAYER_FIRE_FRAMES: usize = 1;

/// Local ped sprite for the player's first standing punch frame.
///
/// `Char_Anim_state::Punching_4` shows `baseId + 115 + frame` while the
/// ped stands still, so the punch is 158 + 115 + 0 ..= 158 + 115 + 7 =
/// 273..=280.
pub(super) const PLAYER_PUNCH_PED: usize = 273;

/// Number of frames in the punch animation.
pub(super) const PLAYER_PUNCH_FRAMES: usize = 8;

/// Local ped sprite for the player's first moving punch frame.
///
/// `Char_Anim_state::Punching_4` shows `baseId + 123 + frame` while the
/// ped moves: 158 + 123 + 0 ..= 158 + 123 + 7 = 281..=288.
pub(super) const PLAYER_PUNCH_MOVE_PED: usize = 281;

/// Local ped sprite for the player's first jump frame.
///
/// `Char_Anim_state::Jumping_5` uses `baseId + 16 + frame`
/// (`Char::UpdateAnimState_546360`), so the jump animation is
/// 158 + 16 + 0 ..= 158 + 16 + 7 = 174..=181. The landing pose is
/// `baseId + 23` = 181, i.e. the last jump frame.
pub(super) const PLAYER_JUMP_PED: usize = 174;

/// Number of frames in the jump animation.
pub(super) const PLAYER_JUMP_FRAMES: usize = 8;

/// Local ped sprite for the player's first fall frame.
///
/// `Char_Anim_state::Normal_Fall_11` uses `baseId + 81 + frame`
/// (`Char::UpdateAnimState_546360`), so the fall animation is
/// 158 + 81 + 0 ..= 158 + 81 + 16 = 239..=255.
pub(super) const PLAYER_FALL_PED: usize = 239;

/// Number of frames in the fall animation.
pub(super) const PLAYER_FALL_FRAMES: usize = 17;

/// Default ped remap used by the player (`player_2`), per `SCRCMD_PLAYER_PED`.
pub(super) const PLAYER_REMAP: u8 = 25;

/// Load the renderer and GMP map for the given selection.
///
/// The level's `.scr` is also read because the GMP has no ambient field: the
/// script's `SET_AMBIENT` / `SET_SHADING_LEV` commands define the per-level
/// lighting baseline. `lighting` is the manager's Noon/Dusk setting.
pub(super) fn load_map(
    game_root: &Path,
    selection: MapSelection,
    lighting: bool,
) -> Result<(MapRenderer, GmpMap, Option<PlayerStart>), String> {
    let sty_path = data_file(game_root, &format!("{}.sty", selection.style));
    let gmp_path = data_file(game_root, &format!("{}.gmp", selection.map));
    let scr_path = data_file(game_root, &format!("{}.scr", selection.map));

    let sty_data = std::fs::read(&sty_path)
        .map_err(|e| format!("failed to read {}: {e}", sty_path.display()))?;
    let gmp_data = std::fs::read(&gmp_path)
        .map_err(|e| format!("failed to read {}: {e}", gmp_path.display()))?;

    let sty = StyFile::parse(&sty_data)
        .map_err(|e| format!("failed to parse {}: {e}", sty_path.display()))?;
    let gmp_map =
        parse_gmp(&gmp_data).map_err(|e| format!("failed to parse {}: {e}", gmp_path.display()))?;

    // Shipped levels always have a script; fall back to the engine's common
    // values if a custom map has none.
    let scr_data = std::fs::read(&scr_path).ok();
    let scr_lighting = scr_data.as_deref().and_then(parse_scr_lighting);
    let player_start = scr_data.as_deref().and_then(parse_scr_player_start);
    // The objects the level places (`SCRCMD_OBJ_DECSET_3D`): the pickups,
    // the phones and the secret tokens.
    let script_objects: Vec<ScrObject> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.objects())
        .unwrap_or_default();
    // The parked cars the level places (`SCRCMD_PARKED_CAR_DECSET_3D`).
    let parked_cars: Vec<ScrCar> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.cars())
        .unwrap_or_default();
    let ambient = scr_lighting.map(|s| s.ambient).unwrap_or(0.3);
    let shading_level = scr_lighting.map(|s| s.shading_level).unwrap_or(15);

    let pal_data = sty.extract_palette_data();
    let player_sprites = {
        let remap = player_start.map(|s| s.remap).unwrap_or(PLAYER_REMAP);
        sty.sprite_graphic_bases()
            .map(|bases| {
                let ped_base = bases[1] as usize;
                let frames = |first: usize, count: usize| {
                    (0..count)
                        .map(|frame| {
                            sty.parse_sprite(
                                &pal_data,
                                ped_base + first + frame,
                                SpritePalette::PedRemap(remap),
                            )
                        })
                        .collect::<Option<Vec<_>>>()
                        .unwrap_or_default()
                };
                // The engine's animations:
                //   Standing_2   baseId + 53  + frame   (4 frames)
                //   Walking_0    baseId + 143 + frame   (6 frames)
                //   Running_1    baseId + 135 + frame   (6 frames)
                //   Jumping_5    baseId + 16  + frame   (8 frames)
                //   Normal_Fall_11 baseId + 81 + frame  (17 frames)
                // with baseId = 158 for `character_1`.
                let standing = frames(PLAYER_STANDING_PED, PLAYER_STANDING_FRAMES);
                let walk = frames(PLAYER_WALK_PED, PLAYER_WALK_FRAMES);
                let run = frames(PLAYER_RUN_PED, PLAYER_RUN_FRAMES);
                let walk_weapon = frames(PLAYER_WALK_WEAPON_PED, PLAYER_WALK_FRAMES);
                let run_weapon = frames(PLAYER_RUN_WEAPON_PED, PLAYER_RUN_FRAMES);
                let fire = frames(PLAYER_FIRE_PED, PLAYER_FIRE_FRAMES);
                let punch = frames(PLAYER_PUNCH_PED, PLAYER_PUNCH_FRAMES);
                let punch_move = frames(PLAYER_PUNCH_MOVE_PED, PLAYER_PUNCH_FRAMES);
                let jump = frames(PLAYER_JUMP_PED, PLAYER_JUMP_FRAMES);
                let fall = frames(PLAYER_FALL_PED, PLAYER_FALL_FRAMES);
                PlayerSprites {
                    standing,
                    walk,
                    run,
                    walk_weapon,
                    run_weapon,
                    fire,
                    punch,
                    punch_move,
                    jump,
                    fall,
                }
            })
            .unwrap_or_default()
    };
    let mut renderer = MapRenderer::new(sty, pal_data)
        .map_err(|e| format!("failed to create renderer for {}: {e}", selection.style))?;
    renderer.set_lighting(&gmp_map.lights, ambient, shading_level, lighting);
    // The map's tile animations (`ANIM` chunk): the engine registers them
    // with its `TileAnimManager` when the map is loaded.
    renderer.set_tile_animations(&gmp_map.tile_animations);
    // The map's objects (`MOBJ` chunk): the engine spawns them as physics
    // objects that sit on the ground (`SpawnMapObjects_4DFB90`).
    renderer.set_map_objects(&gmp_map.map_objects);
    renderer.set_script_objects(&script_objects, &gmp_map);
    renderer.set_parked_cars(&parked_cars, &gmp_map);

    // Spawn the player at the scripted `PLAYER_PED` position (not the map
    // centre). `PLAYER_PED` is the authority for both position and facing.
    // Custom maps without a script fall back to the middle of the map.
    let (x, y, z, angle) = match player_start {
        Some(start) => {
            let [x, y, z] = start.position(&gmp_map);
            (x, y, z, start.rotation)
        }
        None => (
            128.0,
            128.0,
            gmp_map.ground_z(128.0, 128.0).unwrap_or(2.0),
            0.0,
        ),
    };
    renderer.set_player(x, y, z, angle, player_sprites, Some(&gmp_map));

    Ok((renderer, gmp_map, player_start))
}

impl GameApp {
    /// Start a normal area (0..=2).  Resets the run stats, drops any map that
    /// was loaded before, and lets show_playing load the selected map.
    pub(super) fn start_area(&mut self, area: usize) {
        self.area_cursor = area.min(2);
        self.current_play = PlayMode::Area(self.area_cursor);
        self.current_map = MapSelection::area(self.area_cursor);
        self.begin_run();
        self.game_active = true;
        self.menu_stack.clear();
        self.screen = Screen::Playing;
    }

    /// Start a bonus stage (0..=8, letters A..=I).
    pub(super) fn start_bonus(&mut self, stage: usize) {
        self.bonus_cursor = stage.min(8);
        self.current_play = PlayMode::Bonus(self.bonus_cursor);
        self.current_map = MapSelection::bonus(self.bonus_cursor);
        self.begin_run();
        self.game_active = true;
        self.menu_stack.clear();
        self.screen = Screen::Playing;
    }

    /// Reset the per-run state shared by areas and bonus stages.
    pub(super) fn begin_run(&mut self) {
        self.current_score = 0;
        self.stats_last = GameStats::default();
        self.map_renderer = None;
        self.gmp_map = None;
        self.map_load_attempted = false;
        self.player_start = None;
        // The car indices are per level, so the stations belong to the level
        // that is being left.
        self.stop_car_radio();
        self.car_radio_stations.clear();
        self.car_radio_station = 0;
        self.car_radio_display_station = None;
        self.radio_station_display_timer = 0.0;
        // The menu/credits tracks must never bleed into gameplay, and every
        // area or bonus stage runs over the same city ambience.
        self.stop_menu_music();
        self.stop_credits_music();
        self.start_ambient_music();
    }

    /// Return to the PLAY / OPTIONS / QUIT screen.
    pub(super) fn back_to_main_menu(&mut self) {
        self.play_sfx("sfx_menu_back.wav");
        self.stop_ambient_music();
        self.stop_car_radio();
        self.radio_station_display_timer = 0.0;
        self.car_radio_display_station = None;
        self.game_active = false;
        self.menu_stack.clear();
        self.screen = Screen::Title;
        self.title_selected = 0;
        self.menu_selected = 0;
    }

    /// Switch to the post-game results screen, loading the top high scores
    /// for the area or bonus stage that was just played.
    pub(super) fn enter_results(&mut self) {
        self.stop_ambient_music();
        self.stop_car_radio();
        self.results_scores = load_high_scores(&self.game_root, high_score_area(self.current_play));
        self.results_selected = self.first_enabled_result_option();
        self.screen = Screen::Results;
    }

    /// Whether a saved game exists that "RESUME SAVED STATUS" could load.
    /// Saving is not implemented yet, so there is never a saved status.
    pub(super) fn has_saved_status(&self) -> bool {
        false
    }

    pub(super) fn result_option_count(&self) -> usize {
        match self.current_play {
            PlayMode::Area(_) => 3,
            PlayMode::Bonus(_) => 2,
        }
    }

    pub(super) fn result_option_enabled(&self, index: usize) -> bool {
        match self.current_play {
            PlayMode::Area(_) => match index {
                0 => self.has_saved_status(),
                1 | 2 => true,
                _ => false,
            },
            PlayMode::Bonus(_) => index < 2,
        }
    }

    pub(super) fn first_enabled_result_option(&self) -> usize {
        (0..self.result_option_count())
            .find(|&i| self.result_option_enabled(i))
            .unwrap_or(0)
    }

    pub(super) fn result_option_label(&self, index: usize) -> String {
        match self.current_play {
            PlayMode::Area(_) => match index {
                0 => self.label("savepos", "RESUME SAVED STATUS"),
                1 => self.label("replay", "REPLAY PREVIOUS AREA"),
                _ => self.label("mainmen", "BACK TO MAIN MENU"),
            },
            PlayMode::Bonus(_) => match index {
                0 => self.label("repbons", "REPLAY BONUS STAGE"),
                _ => self.label("mainmen", "BACK TO MAIN MENU"),
            },
        }
    }

    /// Move the results selection by one enabled option, wrapping around.
    pub(super) fn move_results_selection(&mut self, delta: isize) {
        let count = self.result_option_count();
        if count == 0 {
            return;
        }
        let mut index = self.results_selected % count;
        for _ in 0..count {
            index = (index as isize + delta).rem_euclid(count as isize) as usize;
            if self.result_option_enabled(index) {
                self.results_selected = index;
                return;
            }
        }
    }

    pub(super) fn activate_result_option(&mut self, index: usize) {
        if !self.result_option_enabled(index) {
            return;
        }
        match self.current_play {
            PlayMode::Area(area) => match index {
                0 => {} // RESUME SAVED STATUS (disabled while there is no save)
                1 => self.start_area(previous_area(area)),
                _ => self.back_to_main_menu(),
            },
            PlayMode::Bonus(stage) => match index {
                0 => self.start_bonus(stage),
                _ => self.back_to_main_menu(),
            },
        }
    }

    /// Write the current player progress into a save slot.
    pub(super) fn write_save_slot(&mut self, slot: usize) {
        let (health, armour, score, clock, weapons, current_weapon) =
            if let Some(renderer) = self.map_renderer.as_ref() {
                let clock = renderer.clock;
                if let Some(player) = renderer.player() {
                    let (weapons, current_weapon) = capture_weapons(&player.weapons);
                    (
                        player.health,
                        player.armour,
                        player.score,
                        clock,
                        weapons,
                        current_weapon,
                    )
                } else {
                    (100, 0, 0, clock, Vec::new(), -1)
                }
            } else {
                (100, 0, 0, 0.0, Vec::new(), -1)
            };

        let save = save::SaveGame {
            format: save::SAVE_FORMAT,
            game_version: env!("CARGO_PKG_VERSION").to_string(),
            saved_at_unix: save::now_unix(),
            saved_at: save::now_display(),
            play: saved_play_mode(self.current_play),
            mission: None,
            health,
            armour,
            score,
            clock,
            weapons,
            current_weapon,
        };

        if let Err(e) = save::write_slot(&self.game_root, slot, &save) {
            eprintln!("gta2: could not save slot {}: {e}", slot + 1);
            self.status = format!("Could not save: {e}");
        }
    }

    /// Start the area/bonus stage stored in a save slot and queue the player
    /// state to be restored once the map has loaded.
    pub(super) fn load_save_slot(&mut self, slot: usize) {
        match save::read_slot(&self.game_root, slot) {
            Ok(Some(save)) => {
                self.pending_load = Some(save.clone());
                match save.play {
                    save::SavedPlayMode::Area(area) => self.start_area(area),
                    save::SavedPlayMode::Bonus(stage) => self.start_bonus(stage),
                }
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("gta2: could not load slot {}: {e}", slot + 1);
                self.status = format!("Could not load: {e}");
            }
        }
    }

    pub(super) fn delete_save_slot(&mut self, slot: usize) {
        if let Err(e) = save::delete_slot(&self.game_root, slot) {
            eprintln!("gta2: could not delete slot {}: {e}", slot + 1);
            self.status = format!("Could not delete: {e}");
        }
    }

    /// Draw the in-game (playing) screen.
    pub(super) fn show_playing(&mut self, ui: &mut egui::Ui) {
        let selection = self.current_map;

        // Load the map and renderer for the selected area/bonus stage on first
        // entry. `map_load_attempted` keeps a missing/broken map from being
        // re-read on every frame; starting a game resets it.
        if !self.map_load_attempted {
            self.map_load_attempted = true;
            match load_map(
                &self.game_root,
                self.current_map,
                self.settings.lighting_mode.dusk_at(0.0),
            ) {
                Ok((renderer, gmp_map, player_start)) => {
                    self.map_renderer = Some(renderer);
                    self.gmp_map = Some(gmp_map);
                    self.player_start = player_start;
                    // Set initial brightness from settings.
                    if let Some(renderer) = self.map_renderer.as_mut() {
                        renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
                    }
                }
                Err(e) => eprintln!("{e}"),
            }
        }

        // A loaded save restores progress once the map and the player
        // entity exist.  Position and car state are deliberately not
        // restored: the player respawns at the level start on foot.
        if self.pending_load.is_some() && self.map_renderer.is_some() {
            if let Some(save) = self.pending_load.take() {
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.clock = save.clock.clamp(0.0, 1439.0);
                    if let Some(player) = renderer.player_mut() {
                        player.health = save.health.clamp(1, 100);
                        player.armour = save.armour.min(100);
                        player.score = save.score;
                        player.weapons = restore_weapons(&save);
                        player.set_in_car(false, None);
                    }
                }
            }
        }

        // Movement uses the Manager-configured controls; the camera follows
        // the player. Zoom/height remain on -/= and PageUp/PageDown.
        //
        // The mouse steers the sprite: the ped turns towards the pointer on
        // the ground, like in a third person game.  The turn keys are used
        // when the pointer is outside the window.
        let aim = self
            .map_renderer
            .as_ref()
            .and_then(|renderer| mouse_aim(ui, renderer));
        let player_input = PlayerInput {
            forward: dik_down(ui, self.settings.move_forward_dik),
            backward: dik_down(ui, self.settings.move_backward_dik),
            strafe_left: dik_down(ui, self.settings.turn_left_dik),
            strafe_right: dik_down(ui, self.settings.turn_right_dik),
            // The engine reacts to the rising edge of the jump bit
            // (`Player::field_8A_hand_brake_or_jump_changed`), so only the
            // key-down frame counts.
            attack: dik_down(ui, self.settings.attack_dik)
                || ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)),
            jump: dik_pressed(ui, self.settings.jump_dik),
            // The weapon buttons cycle through the weapons the player has
            // ammo for (`Player::SelectNextOrPrevWeapon_5649D0`).
            next_weapon: dik_pressed(ui, self.settings.next_weapon_dik),
            prev_weapon: dik_pressed(ui, self.settings.prev_weapon_dik),
            aim,
        };
        let dt = self.frame_dt;
        // Set when the player enters or leaves a car this frame.  The radio
        // is started or stopped below, once the renderer borrow is released.
        let mut entered_car = false;
        let mut left_car = false;
        let lighting_mode = self.settings.lighting_mode;
        if let Some(gmp_map) = &self.gmp_map {
            if let Some(renderer) = self.map_renderer.as_mut() {
                renderer.handle_input(ui);

                // The clock of the day: one real second is one in-game minute,
                // so a full day takes 24 minutes.  The clock ticks regardless
                // of whether the player is on foot or in a car.
                renderer.tick_clock(dt);
                // Time-based lighting follows the clock; the fixed modes are
                // constant.  The renderer reads this flag every frame, so the
                // pass can switch between Noon and Dusk mid-level.
                renderer.lighting = lighting_mode.dusk_at(renderer.clock);
                // Apply brightness: gamma 10 (default) = 1.0, range 0..=30 maps
                // to brightness 0.5..1.5 (practical adjustment range).
                renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;

                // Car entry/exit: press Enter near a parked car to enter it;
                // press again to exit.
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    match renderer.toggle_car() {
                        Some(true) => entered_car = true,
                        Some(false) => left_car = true,
                        None => {}
                    }
                }

                // The world keeps running while the player sits in the car:
                // the pedestrians walk, the bullets fly and the tile
                // animations play.  Only the player's own controls are
                // switched off.
                let in_car = renderer.player().is_some_and(|p| p.in_car());
                if in_car {
                    renderer.update_world(gmp_map, dt);
                } else {
                    renderer.update_player(player_input, gmp_map, dt);
                }
            }
        }

        // The car radio takes over from the city ambience while the player
        // is driving, and the ambience comes back when they get out.
        self.on_car_state_change(entered_car, left_car);

        // Radio station switching.
        // Radio stations only work when inside a car.
        let in_car = self.current_car_index().is_some();
        if in_car {
            if dik_pressed(ui, self.settings.radio_prev_dik) {
                self.cycle_car_radio(-1);
            }
            if dik_pressed(ui, self.settings.radio_next_dik) {
                self.cycle_car_radio(1);
            }
        }

        // The cheat code GODOFGTA (not case sensitive) gives one clip of
        // every weapon - for testing the weapon behaviour.  The typed
        // letters are read from the egui key and text events; the code is
        // matched strictly in order, so any other key (a movement key for
        // instance) restarts the code.
        let typed_chars = typed_chars_this_frame(ui);
        for ch in typed_chars {
            if self.cheat_buffer_pos < CHEAT_SEQUENCE.len()
                && ch == CHEAT_SEQUENCE[self.cheat_buffer_pos]
            {
                self.cheat_buffer_pos += 1;
                if self.cheat_buffer_pos == CHEAT_SEQUENCE.len() {
                    // The cheat code is complete: give every weapon the
                    // default amount of ammo - the number of clips a pickup
                    // of it gives (`default_ammo_5FF778`) - and make the
                    // pistol the one in the hands when the player had none.
                    self.cheat_buffer_pos = 0;
                    if let Some(renderer) = self.map_renderer.as_mut() {
                        if let Some(player) = renderer.player_mut() {
                            for index in 0..crate::weapons::PlayerWeapons::ped_weapon_count() as u8
                            {
                                let Some(kind) = crate::weapons::WeaponType::from_index(index)
                                else {
                                    continue;
                                };
                                // The weapons the engine never gives out (the
                                // unnamed weapons 11 to 14) have no default
                                // ammo: they stay out of the list.
                                let clips = kind.default_ammo();
                                if clips > 0 {
                                    player.weapons.add_weapon_with_ammo(kind, clips);
                                }
                            }
                        }
                    }
                }
            } else {
                self.cheat_buffer_pos = 0;
            }
        }

        // Handle Escape to open the in-game pause menu.
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.play_sfx("sfx_menu_pause.wav");
            self.menu_stack.clear();
            self.menu_stack.push(Screen::Playing);
            self.screen = Screen::PauseMenu;
            self.menu_selected = 0;
        }

        // Render the map
        // Radio station info: shown when timer > 0 and player is in car.
        let in_car = self.current_car_index().is_some();
        let station_name = if in_car && self.radio_station_display_timer > 0.0 {
            let station_idx = self.car_radio_station;
            let idx = (station_idx % RADIO_SELECTION_COUNT) as usize;
            if idx == RADIO_OFF_IDX as usize {
                Some(RADIO_OFF_NAME)
            } else {
                RADIO_STATIONS.get(idx).copied().map(|(_, name)| name)
            }
        } else {
            None
        };

        if let Some(renderer) = self.map_renderer.as_mut() {
            if let Some(gmp_map) = &self.gmp_map {
                // Set up radio station display info.
                if let Some(ref name) = station_name {
                    renderer.radio_station_timer = self.radio_station_display_timer;
                    renderer.radio_station_name = Some(name.to_string());
                    // Decrement app's timer for next frame.
                    self.radio_station_display_timer =
                        (self.radio_station_display_timer - self.frame_dt).max(0.0);
                } else {
                    renderer.radio_station_timer = 0.0;
                    renderer.radio_station_name = None;
                }

                egui::CentralPanel::default().show(ui.ctx(), |ui| {
                    renderer.render(ui, gmp_map);
                    renderer.draw_hud(ui);
                });
                return;
            }
        }

        // Fallback placeholder
        ui.heading(&self.label("play", "Play"));
        ui.add_space(8.0);
        ui.label(format!(
            "Map not loaded. Check data/{}.sty and data/{}.gmp.",
            selection.style, selection.map
        ));
        ui.add_space(16.0);
        if ui.button("Return to menu").clicked() {
            self.screen = Screen::Intro;
        }
    }
}
