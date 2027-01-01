//! The player in the world: the pickups, the tick and the respawn.

use super::mesh::angle_difference;
use super::movement::{
    falls_ahead, land_player, try_move, try_move_with_ground, StepState, PLAYER_AIM_DEAD_ZONE,
    PLAYER_AIM_GAIN, PLAYER_SPEED_ACCEL, PLAYER_STRAFE_SPEED, PLAYER_STRAFE_STEP,
    PLAYER_TURN_SPEED, PLAYER_WALK_SPEED,
};
use super::peds::{
    angle_between, is_fighter, is_runner, ped_blocks_move_index, ped_repulsion_angle,
    set_ped_repulsion, KillCause, PedDeath, PED_LYING_TIME,
};
use super::*;

/// The pickups the player can collect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) enum Pickup {
    /// The health pickup (`health_powerup_230`).
    Health,
    /// The armour pickup (`armor_powerup_231`).
    Armour,
    /// A weapon pickup (the models 200 to 227).
    ///
    /// The weapon type is the model minus 200 and the ammo is the number of
    /// clips the pickup gives (`Ped::HandlePickupCollision_45DE80`).
    Weapon {
        /// The kind of the weapon.
        kind: crate::weapons::WeaponType,
        /// The number of clips the pickup gives.
        clips: u8,
    },
    /// A power-up (the models 228 to 240).
    ///
    /// The power-up lasts for a while and wears off; the death takes it
    /// away (the notes §28.9).
    PowerUp(PowerUp),
    /// A GTA2 token (`secret_token_266`).
    ///
    /// The engine collects it through the same pickup path
    /// (`Ped::HandlePickupCollision_45DE80`, `Ped.cpp:2364-2371`): the
    /// collected counter goes up and the token is removed.  It gives no
    /// effect to the player and shows no pickup text - those are the
    /// weapons and the power-ups.
    Token,
}

impl MapRenderer {
    /// Collect the pickups the player walks over.
    ///
    /// `Ped::HandlePickupCollision_45DE80` gives the player the pickup's
    /// effect and removes the object.  The rebuild understands the health
    /// and the armour pickup; the weapons come with the weapon manager.
    pub(in crate::renderer) fn collect_pickups(&mut self) {
        /// How close the player has to be to pick something up, in tiles.
        const TOUCH_RANGE: f32 = 0.5;

        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py) = (player.x, player.y);
        // Each candidate is the position in `script_objects`, the variable
        // of the object (the key of a collected GTA2 token), its model
        // and the pickup it is.
        let mut collected: Vec<(usize, usize, u16, Pickup)> = Vec::new();
        for (index, object) in self.script_objects.iter().enumerate() {
            let dx = object.x - px;
            let dy = object.y - py;
            if dx * dx + dy * dy > TOUCH_RANGE * TOUCH_RANGE {
                continue;
            }
            match object.model {
                // `health_powerup_230`: the ped is healed.
                230 => collected.push((index, object.var_index, object.model, Pickup::Health)),
                // `armor_powerup_231`: the ped gets the armour.
                231 => collected.push((index, object.var_index, object.model, Pickup::Armour)),
                // `secret_token_266`: the GTA2 token.  The engine collects
                // it through the same pickup path (`Char::OnObjectTouched`,
                // `char.cpp:6530` -> `Ped::HandlePickupCollision_45DE80`).
                266 => collected.push((index, object.var_index, object.model, Pickup::Token)),
                // The weapon pickups: the models 200 to 227
                // (`Ped::HandlePickupCollision_45DE80`).
                200..=227 => {
                    let Some(kind) =
                        crate::weapons::WeaponType::from_index((object.model - 200) as u8)
                    else {
                        continue;
                    };
                    collected.push((
                        index,
                        object.var_index,
                        object.model,
                        Pickup::Weapon {
                            kind,
                            clips: object.param,
                        },
                    ));
                }
                // The power-ups: the models 228 to 240.  The health (230)
                // and the armour (231) are the pools of the player and are
                // handled above; the rest are timers.
                _ => {
                    let Some(powerup) = PowerUp::from_model(object.model) else {
                        continue;
                    };
                    collected.push((
                        index,
                        object.var_index,
                        object.model,
                        Pickup::PowerUp(powerup),
                    ));
                }
            }
        }
        if collected.is_empty() {
            return;
        }
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let mut taken = Vec::new();
        let mut taken_models = Vec::new();
        // The variables of the GTA2 tokens taken this pass, for the
        // collected-token list and the jingle.
        let mut token_vars = Vec::new();
        for (index, var_index, model, pickup) in &collected {
            match pickup {
                Pickup::Health => player.add_health(MAX_HEALTH),
                Pickup::Armour => player.add_armour(MAX_HEALTH),
                Pickup::Weapon { kind, clips } => {
                    // `Ped::AddWeaponWithAmmo_45DD30`: the parameter 100
                    // means "the default amount of this weapon".
                    let clips = if *clips == crate::weapons::DEFAULT_AMMO_MARKER {
                        crate::weapons::DEFAULT_AMMO[kind.index() as usize]
                    } else {
                        *clips
                    };
                    // A weapon that is already full takes no ammo, so the
                    // pickup stays on the ground.
                    if !player.weapons.add_weapon_with_ammo(*kind, clips) {
                        continue;
                    }
                }
                // `Player::CollectPowerUp_564D60`: the power-up starts its
                // timer.
                Pickup::PowerUp(powerup) => {
                    player.powerups.start(*powerup, POWERUP_DURATION);
                }
                // The GTA2 token has no effect on the player; its bookkeeping
                // is below, once the borrow of the player ends.
                Pickup::Token => token_vars.push(*var_index),
            }
            taken.push(*index);
            // The token is not a weapon or a power-up: it plays no pickup
            // vocal and shows no pickup text (the engine only does those in
            // the `else` branch of `HandlePickupCollision`, `Ped.cpp:
            // 2373-2394`).
            if !matches!(pickup, Pickup::Token) {
                taken_models.push(*model);
            }
        }
        // The GTA2 tokens: the engine increments the collected counter and
        // marks each token collected (`Ped::HandlePickupCollision_45DE80`,
        // `Ped.cpp:2364-2371`); the game plays the jingle of the token
        // (`sound_obj::SelectObjectImpactSound`, `sound_obj.cpp:1106-1110`).
        if !token_vars.is_empty() {
            self.secret_tokens_collected += token_vars.len() as u32;
            self.collected_tokens.extend(token_vars.iter().copied());
            self.pending_token_sound = true;
        }
        // The vocal of every pickup taken (`sound_obj::
        // PlayPickupVoice_412D90`): the announcer streams the WAV that
        // belongs to the pickup ("PISTOL!", "ARMOUR!", ...).  A weapon
        // pickup that was not taken (above) stays silent.
        for model in &taken_models {
            self.play_pickup_voice(*model);
        }
        // And its name at the top centre of the screen
        // (`Hud_PickupText::ShowPickupText`).
        for model in &taken_models {
            self.queue_pickup_text(*model);
        }
        // The engine frees the object (`pPickUp->Dealloc_5291B0`).
        for index in taken.iter().rev() {
            self.script_objects.remove(*index);
        }
    }

    /// Apply the tank-style controls and keep the camera on the player.
    ///
    /// Forward/backward move along the facing direction, left/right rotate.
    /// The feet height is re-sampled from the map after moving, so the player
    /// follows slopes and kerbs like the engine's `FindGroundZForCoord`.
    ///
    /// Map collision is checked before the move is committed: a crossed cell
    /// boundary blocks when either adjacent face has the wall bit, diagonal
    /// walls are solid along their cut, and the destination ground may not be
    /// more than [`crate::map::MAX_STEP_UP`] above the player.  Each axis is
    /// tried separately so the player slides along walls instead of sticking.
    ///
    /// The walking speed follows `Char::state_0_54DDF0`: it ramps up by
    /// 1/256 of a tile per logic tick until it reaches
    /// `gRunOrJumpSpeed_6FD7D0` (4/64 of a tile per tick) and is cleared as
    /// soon as the move direction is zero.  The turn rate follows
    /// `Player::HandleControls_5668D0`: it ramps up to
    /// `kMaxTurnSpeed_6FE700` (12 degrees per logic tick) and is cleared when
    /// neither turn key is held.
    ///
    /// The jump button starts the jump animation (`Char::DoJump_5454D0`); it
    /// is ignored while the ped is already airborne.  The animation itself
    /// advances on the engine's 30 Hz logic tick, like the game's.
    /// Take the dead player to the hospital and bring them back to life.
    ///
    /// The player is taken to the restart zone (the hospital) nearest to the
    /// place where they died, comes back with a full health and without
    /// their weapons.  Returns true when the player was dead and has been
    /// brought back to life.
    ///
    /// The corpse stays on the ground for the death countdown first
    /// (`Player::Wasted`: `mDeathCountdown = 70`): while it runs the player
    /// is not taken anywhere, whichever path asks - on foot or in a car.
    ///
    /// The map without a restart zone is handled by bringing the player back
    /// to life where they are, so a death never leaves the player stuck.
    ///
    /// The accident costs the player eight hours of the day: the clock of
    /// the game jumps forward by eight hours (the notes §28.9).  The cars
    /// that were destroyed are back, too: the level's parked cars are there
    /// again.
    ///
    /// The wanted level is cleared with the death (`Player::Wasted` respawns
    /// the ped, and the respawn wipes the wanted points, `Ped.cpp:4507`):
    /// the hospital is a fresh start, as the arrest is.
    pub fn respawn_player(&mut self, gmp_map: &GmpMap) -> bool {
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        if !player.is_dead() || player.death_left > 0 {
            return false;
        }
        // The car the player sat in is left behind.
        let car_index = player.car_index();
        let (x, y, angle) = (player.x, player.y, player.angle);
        let (x, y) = gmp_map.restart_point(x, y).unwrap_or((x, y));
        let z = gmp_map.ground_z(x, y).unwrap_or(0.0);
        // The ped that walks to the door of a car does not walk into the
        // hospital: the walk to the car is over.
        self.cancel_player_car_transition();
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        player.revive(x, y, z, angle);
        if let Some(index) = car_index {
            self.stop_car(index);
        }
        // The camera follows the player, so it has to jump to the hospital.
        self.camera.center_x = x;
        self.camera.center_y = y;
        // The hospital costs the player eight hours of the day.
        self.clock = (self.clock + DEATH_HOURS * 60.0).rem_euclid(24.0 * 60.0);
        // The cars that were destroyed are back (the notes §28.9).
        self.restore_destroyed_cars();
        // The wanted level of the wasted player is cleared: the engine's
        // respawn puts the ped in the `ped2_respawned_29` state
        // (`Ped::RespawnPed`, `Ped.cpp:1300`), and the ped think tick wipes
        // the wanted points there (`Ped.cpp:4507`) - the same clear the
        // arrest makes (`Player::Busted` -> `ClearWantedPoints`,
        // `Player.cpp:2012`).  With the points gone, `service_police` ends
        // the pursuit and releases the crews on the next tick.
        self.wanted_points = 0;
        self.wanted_level = 0;
        self.wanted_cooldown = 0;
        true
    }

    /// Take the arrested player away: the restart point, a full health
    /// and no wanted level (`Player::Busted_5679E0` + `RespawnPlayer` +
    /// `ClearWantedPoints`).
    ///
    /// The twin of [`MapRenderer::respawn_player`]: the arrested ped
    /// lies for the countdown of 70 ticks first, and the wanted level is
    /// already cleared when the punch lands.  The engine loses a life
    /// here unless the ped carries a jail card; the rebuild has no lives
    /// and no jail card, so the arrest costs the same eight hours as the
    /// hospital.
    pub fn respawn_busted_player(&mut self, gmp_map: &GmpMap) -> bool {
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        if !player.is_busted() || player.busted_left > 0 {
            return false;
        }
        let (x, y, angle) = (player.x, player.y, player.angle);
        let (x, y) = gmp_map.restart_point(x, y).unwrap_or((x, y));
        let z = gmp_map.ground_z(x, y).unwrap_or(0.0);
        self.cancel_player_car_transition();
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        player.revive(x, y, z, angle);
        // The camera follows the player, so it has to jump with him.
        self.camera.center_x = x;
        self.camera.center_y = y;
        self.clock = (self.clock + DEATH_HOURS * 60.0).rem_euclid(24.0 * 60.0);
        self.restore_destroyed_cars();
        true
    }

    /// The punch of the player hits the peds around it
    /// (`Ped::HandleClosePedInteraction_46F720`, called by
    /// `Char::Attack_54DD70` when the punch animation reaches its contact
    /// frame).
    ///
    /// The ped takes 20 damage (`Ped.cpp:1681`); a ped whose health was
    /// already at 30 or below - or one roll in twenty - is knocked down
    /// from the front and lies on the ground (`Ped.cpp:1662`).  Returns
    /// true when a ped was hit.
    ///
    /// A punch that kills is a crime (`Ped::ReportCrimeForPed`): the wanted
    /// points of the ped are added and the recent crime timer starts, so a
    /// cop in sight engages the player even below the first star.  A punch
    /// that leaves the ped alive is no crime.
    pub(in crate::renderer) fn apply_player_punch(&mut self, px: f32, py: f32, pz: f32) -> bool {
        let mut hit_any = false;
        // The wanted points of the peds the punch kills, applied once the
        // loop is done (the wanted state lives on the renderer, which the
        // ped iteration borrows).
        let mut wanted_gain = 0i32;
        // The kills of the punch, for the kill score and the gang respect
        // (`Ped::UpdateStatsForKiller` at the death of the ped).
        let mut kills: Vec<super::peds::PedKill> = Vec::new();
        for ped in self.peds.iter_mut() {
            if ped.dead_timer > 0 {
                continue;
            }
            if (ped.x - px).abs() < PUNCH_REACH
                && (ped.y - py).abs() < PUNCH_REACH
                && ped.z >= pz - 0.5
                && ped.z < pz + 1.5
            {
                let health_before = ped.health;
                let kind = ped.kind;
                let has_gang = ped.gang.is_some();
                let gang = ped.gang.clone();
                let occupation = ped.occupation;
                let remap = ped.remap;
                // The blame of the hit (see `hit_by_player`).
                ped.hit_by_player = true;
                // The creditable blame of the punch (`punched_10`).
                ped.set_blame(KillCause::Weapon);
                // The pain shout of the victim, rate limited
                // (`Ped::TriggerVoiceEventRateLimited`).
                ped.trigger_voice_event_rate_limited(self.logic_ticks);
                ped.take_damage(20, PedDeath::Killed, Some(true), &mut self.ped_rng);
                // A punch that kills is a crime (`Ped::ReportCrimeForPed`):
                // the ped was alive before the hit and lies dead after it.
                if health_before > 0 && ped.health == 0 {
                    wanted_gain += Self::wanted_points_for_ped(kind, has_gang);
                    kills.push(super::peds::PedKill {
                        kind,
                        has_gang,
                        gang,
                        occupation,
                        remap,
                        cause: KillCause::Weapon,
                    });
                }
                if ped.dead_timer == 0
                    && ped.knockdown.is_none()
                    && (health_before <= 30 || self.ped_rng.int(20) < 2)
                {
                    ped.knock_down(true, PED_LYING_TIME, &mut self.ped_rng);
                }
                // The hit of the player (`Ped::ReactToAttacker_465B20`):
                // a runner flees him regardless of distance, a fighter
                // fights back.
                if ped.health > 0 {
                    if is_runner(ped) && ped.flee_from.is_none() {
                        ped.flee_from = Some((px, py));
                        ped.threat_flee = true;
                    } else if is_fighter(ped) {
                        ped.fight_back = true;
                        ped.fight_back_unseen = 0;
                    }
                }
                // Repulse the ped away from the player.
                let angle = angle_between((px, py), (ped.x, ped.y));
                set_ped_repulsion(ped, angle);
                hit_any = true;
            }
        }
        // The peds the player punched to death raise the wanted level and
        // the recent crime timer (`Ped::add_wanted_points`,
        // `Ped::SetRecentCrimeTimer`).
        if wanted_gain > 0 {
            self.add_wanted_points(wanted_gain);
            self.set_recent_crime();
        }
        // The kill score and the gang respect of the punched dead
        // (`Ped::UpdateStatsForKiller`: a punch is not a run-over, so the
        // respect change is the weapon one, five).
        for kill in kills {
            let gang = kill.gang.clone();
            self.award_ped_killed(kill);
            if let Some(gang) = gang {
                self.gangs
                    .apply_kill(&gang, crate::gangs::KILL_RESPECT_SHOT);
            }
        }
        hit_any
    }

    pub fn update_player(&mut self, mut input: PlayerInput, gmp_map: &GmpMap, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        // A dead player is taken to the hospital when the death countdown
        // is over (`Player::Wasted`: `mDeathCountdown = 70`); until then
        // the corpse lies on the ground where the player died.
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.is_dead() && player.death_left == 0)
        {
            self.respawn_player(gmp_map);
        }
        // An arrested player is taken away when his countdown is over
        // (`Player::Busted`: `mDeathCountdown = 70`).
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.is_busted() && player.busted_left == 0)
        {
            self.respawn_busted_player(gmp_map);
        }
        // A player that was knocked down (or died, was shoved by a car or
        // paralyzed by the shock) does not walk, punch or jump: the world
        // ticks on and the fall plays out
        // (`ped_state_2::lying_on_floor_22`, `ped_state_2::electrocuted_27`,
        // `Char::HandleCarImpact_5538A0`, `Char::UpdateDead_552E90`).
        if self.player.as_ref().is_some_and(|player| {
            player.down.is_some() || player.shoved.is_some() || player.electrocuted > 0
        }) {
            self.tick_world(gmp_map, dt, true);
            return;
        }

        // `SET_ALL_CONTROLS` off (`Player::DisableAllControls`): the
        // player's input reads as no input at all (on foot and driving),
        // while the world ticks on.
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.disable_all_controls)
        {
            input = PlayerInput::default();
        }

        // The ped at the door of a car owns the ped: while it walks to the
        // door of the car, while it climbs into a car or out of it, the
        // engine's ped does not walk, does not shoot and does not jump.
        // The renderer moves the ped and draws it
        // (`MapRenderer::service_player_car_transition`).
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.car_transition.is_some())
        {
            // `Player::DoPedControlInputs_566C80` (reG2 `Source/Player.cpp:1560`):
            // a movement key cancels the objective of the ped, so the player
            // can walk away while the ped walks to the door of the car.
            // `Ped::CancelEnterCarObjective_45C5C0` (reG2 `Source/Ped.cpp:1402`)
            // leaves the animation of the ped alone: it only cancels the walk
            // to the car.
            let walking = matches!(
                self.player
                    .as_ref()
                    .and_then(|player| player.car_transition),
                Some(CarTransition::Walking { .. })
            );
            if walking
                && (input.forward || input.backward || input.strafe_left || input.strafe_right)
            {
                self.cancel_player_car_transition();
            } else {
                self.tick_world(gmp_map, dt, true);
                // The camera follows the ped while it walks to the door of
                // the car, and the car while the ped climbs in or out
                // (`Camera::UpdateFollowPedCamera_436540`: the camera
                // follows the car the ped is getting into).
                self.follow_the_car_transition();
                return;
            }
        }

        // `Player::HandleControls_5668D0`: the attack button makes the ped
        // attack.  Without a weapon that is a punch
        // (`Char_Anim_state::Punching_4`); the engine only punches on the
        // ground - `Char::CheckCollisionsAndUpdateAnim_54DD70` is skipped
        // while the ped is jumping.
        //
        // The engine sets the flag before the ped is updated, so the punch
        // starts in the same tick.
        let in_car = self
            .player
            .as_ref()
            .is_some_and(|p| p.car_index().is_some());
        if let Some(player) = self.player.as_mut() {
            let attack = input.attack && !player.is_jumping() && !player.is_falling();
            // `Player::field_8D_attack_changed`: the rising edge of the
            // attack button.
            player.attack_edge = attack && !player.attack_held;
            player.attack_held = attack;
            player.attacking = attack;
            // `Player::SelectNextOrPrevWeapon_5649D0`: the weapon buttons
            // cycle through the weapons the player has ammo for - locked
            // while a kill frenzy holds its weapon (`mKfWeaponMode`).
            if player.kf_state.is_none() {
                if !in_car && input.next_weapon {
                    player.weapons.select_next();
                } else if !in_car && input.prev_weapon {
                    player.weapons.select_previous();
                }
            }
        }
        // In a car the weapon buttons cycle the car weapons instead
        // (locked during a frenzy likewise).
        let frenzy = self.player.as_ref().is_some_and(|p| p.kf_state.is_some());
        if !frenzy && in_car && input.next_weapon {
            self.cycle_car_weapon(true);
        } else if !frenzy && in_car && input.prev_weapon {
            self.cycle_car_weapon(false);
        }

        // A player in a car does not walk, aim, jump or fall: the car is
        // driven by the car input of the tick (`MapRenderer::set_car_input`
        // stores it, `drive_player_car` steps the car with it).  The world
        // ticks with the player services off - the path of the old
        // `update_world` - so the attack button only feeds the car weapons
        // (`service_car_weapons` reads `attacking` every tick) and the
        // punch animation never starts under the driver.
        if in_car {
            // The mouse aim is kept for the turret of a tank
            // (`service_car_weapons` turns it toward the aim).
            self.player_aim = input.aim;
            self.tick_world(gmp_map, dt, false);
            return;
        }

        // The game logic runs at 30 Hz (`Game::GetFrameDurationMs_4B8BB0`).
        // The tile animations advance on that tick, like the engine's
        // `Game::UpdateGame_4B9410` does, and so does the jump animation.
        //
        // The jump ends on that tick as well, so the ped's state before and
        // after the world tick tells whether it just landed.
        let was_jumping = self.player.as_ref().is_some_and(Player::is_jumping);
        self.tick_world(gmp_map, dt, true);
        let landed = was_jumping && !self.player.as_ref().is_some_and(Player::is_jumping);

        let Some(player) = self.player.as_mut() else {
            return;
        };

        if landed {
            // The player came down on a ped or on a parked car: the ped is
            // pushed aside and the player is moved out of the car.
            land_player(gmp_map, &mut self.peds, &self.parked_cars, player);
        }

        if input.jump {
            player.start_jump();
        }

        // The punch itself hits in `tick_world`, on the logic tick its
        // animation enters the contact frame (`MapRenderer::
        // apply_player_punch`): once per punch cycle, not per frame.

        // The mouse steers the ped: the wanted turn speed is proportional
        // to the angle that is still missing and limited by the engine's
        // maximum turn rate (`kMaxTurnSpeed_6FE700`), so the sprite eases
        // into the direction of the pointer.
        //
        // The left and right buttons do not turn the ped any more - they
        // step it sideways (a rebuild extension, see the notes §25).
        match input.aim {
            Some(aim) => {
                let error = angle_difference(aim, player.angle);
                player.turn_speed = if error.abs() < PLAYER_AIM_DEAD_ZONE {
                    0.0
                } else {
                    (error * PLAYER_AIM_GAIN).clamp(-PLAYER_TURN_SPEED, PLAYER_TURN_SPEED)
                };
                player.angle += player.turn_speed * dt;
            }
            None => player.turn_speed = 0.0,
        }
        player.angle = player.angle.rem_euclid(360.0);

        // The left and right buttons make the ped step to the side of its
        // facing - a rebuild extension (the notes §25).
        //
        // A press always covers a full step, even when the button is
        // released right away; holding it keeps the ped side-stepping.
        let step_left = input.strafe_left && !player.strafe_held.0;
        let step_right = input.strafe_right && !player.strafe_held.1;
        player.strafe_held = (input.strafe_left, input.strafe_right);

        // The direction the ped walks in.
        //
        // Forward and backward are along the facing, the left and right
        // buttons 90° to the side of it.  Holding several buttons adds the
        // directions and normalises the result, so the eight directions
        // all move at the same speed - like the original game's eight-way
        // movement (`(sin, cos)` of the `Ang16`).
        let (sin, cos) = player.angle.to_radians().sin_cos();
        let (mut mx, mut my) = (0.0f32, 0.0f32);
        if input.forward {
            mx += sin;
            my += cos;
        }
        if input.backward {
            mx -= sin;
            my -= cos;
        }
        if input.strafe_left {
            // The left step is the facing plus 90°, the right step the
            // facing minus 90° (the `Ang16` grows counter-clockwise).
            mx += cos;
            my -= sin;
        }
        if input.strafe_right {
            mx -= cos;
            my += sin;
        }
        let mut moving = mx != 0.0 || my != 0.0;
        if moving {
            let length = (mx * mx + my * my).sqrt();
            mx /= length;
            my /= length;
        }

        // A press of the left or right button starts a step.
        if (step_left || step_right)
            && player.step.is_none()
            && !player.is_falling()
            && !player.is_jumping()
        {
            let direction = if step_left { (cos, -sin) } else { (-cos, sin) };
            player.step = Some(StepState {
                direction,
                remaining: PLAYER_STRAFE_STEP,
            });
        }
        // A step that is still running keeps the ped moving, even when the
        // button was released already.
        if !moving {
            if let Some(step) = player.step {
                mx = step.direction.0;
                my = step.direction.1;
                moving = true;
            }
        }

        // Collect ped positions before moving the player, so the collision
        // check does not borrow `self.peds` mutably and immutably at once.
        let ped_positions: Vec<(f32, f32, f32)> =
            self.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();

        // `Char::ManageZCoordAndSlopes_548590` follows the ground with the
        // feet; the engine does that during the movement, so the height is
        // up to date when the fall check looks at it.
        //
        // A drop of more than a step is not followed: walking off a ledge
        // is the fall's job, and a jump flies over the gap below it.
        if !player.is_falling() {
            if let Some(z) = gmp_map.ground_z_near(player.x, player.y, player.z) {
                // Follow ground within step-up/step-down range (MAX_STEP_UP = 0.5 tiles)
                let dz = z - player.z;
                if dz >= -crate::map::MAX_STEP_UP && dz <= crate::map::MAX_STEP_UP {
                    player.z = z;
                }
            }
        }

        if player.is_falling() {
            // The fall state owns the ped: it drifts forward and drops (on
            // the logic tick, see `fall_step`).
        } else if player.is_jumping() {
            // A jumping ped keeps moving along its facing at the jump
            // speed: `Char::DoJump_5454D0` sets `field_38_velocity` to
            // `gRunOrJumpSpeed_6FD7D0` (4/64 of a tile per logic tick)
            // and `Char::state_0_54DDF0` holds it there for the whole
            // jump, no matter which way the player is steering.
            //
            // The jump ignores a missing ground - it is a leap over gaps -
            // but walls still stop the ped.  Whether the other side is
            // reached is decided when the jump ends: only then does the
            // engine look for ground and start a fall
            // (`Char::state_0_54DDF0`: "A jumping ped only starts falling
            // once the jump is over").
            let (sin, cos) = player.angle.to_radians().sin_cos();
            // The jump follows the direction the ped is walking in; when it
            // is standing still that is its facing.
            let (dx, dy) = if moving { (mx, my) } else { (sin, cos) };
            let step = PLAYER_WALK_SPEED * dt;
            // The jump flies over the parked cars: the sprite collision
            // check is skipped while the ped is jumping, so an empty list
            // of cars is passed here.
            let (x, y) = try_move_with_ground(
                gmp_map,
                &[],
                player.x,
                player.y,
                player.z,
                dx * step,
                dy * step,
                false,
            );
            // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the sprite
            // collision check is skipped while the ped is jumping, so the
            // jumping ped passes over the pedestrians, the parked cars and
            // the objects.  Only the walls stop it.
            player.x = x;
            player.y = y;
        } else {
            // The engine looks 3/16 of a tile ahead of the ped: when
            // there is no ground there the ped falls - even when it stands
            // still at the edge.  It looks along the direction the ped
            // walks, which is the facing when it stands still.
            let ahead = if moving { (mx, my) } else { (sin, cos) };
            if falls_ahead(gmp_map, player.x, player.y, player.z, ahead) {
                player.start_fall(ahead);
            }

            if moving {
                if !player.is_falling() {
                    // `Char::state_0_54DDF0` ramps the velocity up to
                    // `field_3C_run_or_jump_speed` by 1/256 of a tile per
                    // tick.
                    //
                    // The ped runs when it walks forward or back and
                    // side-steps when only the left or right button is
                    // held - the walk speed is also the threshold between
                    // the walk and the run animation.
                    let only_strafe = (input.strafe_left || input.strafe_right)
                        && !input.forward
                        && !input.backward;
                    let max_speed = if only_strafe {
                        PLAYER_STRAFE_SPEED
                    } else {
                        PLAYER_WALK_SPEED
                    };
                    player.speed = (player.speed + PLAYER_SPEED_ACCEL * dt).min(max_speed);
                    // A step always covers its full distance.
                    if player.step.is_some() {
                        player.speed = player.speed.max(PLAYER_STRAFE_SPEED);
                    }
                    let mut step = player.speed * dt;
                    // The step is exactly as long as it is.
                    if let Some(state) = player.step.as_mut() {
                        step = step.min(state.remaining);
                    }
                    let (x, y) = try_move(
                        gmp_map,
                        &self.parked_cars,
                        player.x,
                        player.y,
                        player.z,
                        mx * step,
                        my * step,
                    );
                    // `Char::HandlePedCollision_548BD0`: the player pushes the
                    // ped it walks into aside - the engine only repels the
                    // other ped, the player is not blocked by a pedestrian.
                    // The ped is pushed to the side, so the player's front
                    // is cleared (see `ped_repulsion_angle`).
                    if let Some(index) = ped_blocks_move_index(&ped_positions, None, x, y, player.z)
                    {
                        let angle = ped_repulsion_angle(
                            gmp_map,
                            &self.peds,
                            index,
                            (mx, my),
                            &self.parked_cars,
                            (player.x, player.y),
                        );
                        set_ped_repulsion(&mut self.peds[index], angle);
                    }
                    player.x = x;
                    player.y = y;
                    if let Some(state) = player.step.as_mut() {
                        state.remaining -= step;
                        if state.remaining <= 0.0 {
                            player.step = None;
                        }
                    }
                }
            } else {
                // The engine clears the velocity as soon as the move
                // direction is zero.
                player.speed = 0.0;
            }
        }

        // The same after the move: the feet follow the ground, but a
        // falling ped owns its own height.
        if !player.is_falling() {
            if let Some(z) = gmp_map.ground_z_near(player.x, player.y, player.z) {
                // Follow ground within step-up/step-down range (MAX_STEP_UP = 0.5 tiles)
                let dz = z - player.z;
                if dz >= -crate::map::MAX_STEP_UP && dz <= crate::map::MAX_STEP_UP {
                    player.z = z;
                }
            }
        }

        // The jump animation runs on the game's 30 Hz logic tick
        // (`Game::GetFrameDurationMs_4B8BB0` returns 33 ms); the tick itself
        // is driven at the top of this function, together with the tile
        // animations.

        // The camera follows the player (`Camera::UpdateFollowPedCamera_436540`).
        self.camera.follow_subject(player.x, player.y, player.z);

        // The pickups the player walks over.
        self.collect_pickups();
    }
}
