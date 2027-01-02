//! The sound objects of the level script.
//!
//! A level script places sound objects in the world with `SOUND` and
//! `CREATE_SOUND` (`ScriptThread::Handle_SOUND_DECSET_505340`): the engine
//! turns them into objects of the model `objects::
//! sound_object_type_1_278`, and `sound_obj::ProcessEffectOnlyObject_41E850`
//! plays the sound of the object while it lives.
//!
//! The rules of the kinds live in `src/sounds.rs` (no audio code); this
//! module holds the state of the level: which objects the script placed, and
//! which of them the player hears on this tick.  `src/game/audio.rs` turns
//! that into sound.

use super::*;

/// The kinds of the sound objects that play now and then
/// (`gObjSoundDelayKind*` of `sound_obj::ProcessEffectOnlyObject_41E850`).
const DELAYED_KINDS: [u8; 11] = [7, 11, 12, 17, 20, 21, 24, 28, 32, 46, 52];

/// The sound objects of the level.
pub(in crate::renderer) struct ScriptSounds {
    /// The sound objects the script placed, in the order of the script.
    objects: Vec<crate::sounds::SoundObject>,
    /// The delay counters of the kinds that play now and then: the counter of
    /// the kind sits at the place of the kind in [`DELAYED_KINDS`].  The
    /// engine has **one counter for the whole level** - only one object of a
    /// kind plays at a time.
    delays: [u32; DELAYED_KINDS.len()],
    /// The sounds that played once (`PLAY_INSTANT`).
    played: Vec<bool>,
    /// The random of the delays and of the sounds that pick one of a range.
    rng: PedRng,
}

/// The sounds of the objects of the script of this tick.
pub(in crate::renderer) struct ScriptSoundsOfTick {
    /// The sounds that are loops: the object and its sound.
    pub(in crate::renderer) loops: Vec<(usize, ScriptSoundOfTick)>,
    /// The sounds that play now and then: the place and the sound.
    pub(in crate::renderer) events: Vec<(f32, f32, ScriptSoundOfTick)>,
}

/// One sound of the level that the player hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptSoundOfTick {
    /// The sound of the bank of the city.
    pub entry: u8,
    /// The rate of the sample is doubled (`if (kind == 45) msQueueSample.mRate
    /// += msQueueSample.mRate`).
    pub double_rate: bool,
    /// The loudness the player hears (0..63).
    pub volume: u8,
}

impl ScriptSounds {
    /// The sound objects of a level without a script.
    pub(super) fn new() -> ScriptSounds {
        ScriptSounds {
            objects: Vec::new(),
            delays: [0; DELAYED_KINDS.len()],
            played: Vec::new(),
            rng: PedRng(0x1A2B_3C4D),
        }
    }

    /// The sound objects the script places in the level.
    pub(super) fn set(&mut self, objects: &[crate::sounds::SoundObject]) {
        self.objects = objects.to_vec();
        self.played = vec![false; objects.len()];
        self.delays = [0; DELAYED_KINDS.len()];
    }

    /// Adds one sound object the script creates at runtime
    /// (`CREATE_SOUND`, `Handle_SOUND_DECSET`).
    pub(super) fn add(&mut self, object: crate::sounds::SoundObject) {
        self.objects.push(object);
        self.played.push(false);
    }

    /// The sounds of the objects of the level of this tick.
    ///
    /// The engine queues the sound of every object of the level on every
    /// tick, as long as the object stands near enough
    /// (`sound_obj::ProcessEffectOnlyObject_41E850`).  A sound that is a loop
    /// keeps playing; a sound that is a one-shot is queued again and again,
    /// so it never stops while the object lives.
    ///
    /// The kinds that play now and then (`gObjSoundDelayKind*`) have one
    /// delay counter for the whole level: the object that passes the check
    /// plays and the counter starts over.  The rebuild plays the object that
    /// is checked first - the first one of the script that is in range - and
    /// the sound is a one-shot, while the engine keeps its loop going until
    /// the counter runs out again.
    pub(super) fn of_tick(&mut self, player: (f32, f32)) -> ScriptSoundsOfTick {
        let mut loops = Vec::new();
        let mut events = Vec::new();
        for (index, object) in self.objects.iter().enumerate() {
            let Some(rule) = crate::sounds::rule(object.kind) else {
                // The engine has no sound for this kind.
                continue;
            };
            let distance = ((object.x - player.0).powi(2) + (object.y - player.1).powi(2)).sqrt();
            let Some(volume) = super::sound_volume(rule.volume, distance, rule.distance) else {
                // The object is too far away to be heard.
                continue;
            };
            let sound = ScriptSoundOfTick {
                entry: crate::sounds::random_entry(rule, self.rng.int(256)) as u8,
                double_rate: rule.double_rate,
                // The loudness the player hears.
                volume,
            };
            if object.instant {
                // `PLAY_INSTANT` (`objects::sound_object_type_2_279`): the
                // object is removed as soon as it is created
                // (`Object_5C::NewWithPedRefIdx_5299F0`), so the engine plays
                // the sound once.  The rebuild plays it once, at the start.
                if self.played.get(index).copied().unwrap_or(false) {
                    continue;
                }
                if let Some(slot) = self.played.get_mut(index) {
                    *slot = true;
                }
                events.push((object.x, object.y, sound));
                continue;
            }
            match rule.delay {
                None => loops.push((index, sound)),
                Some((first, last)) => {
                    let slot = DELAYED_KINDS
                        .iter()
                        .position(|delayed| *delayed == object.kind)
                        .unwrap_or(0);
                    if self.delays[slot] == 0 {
                        // The counter ran out: the object plays and the
                        // counter starts over.
                        self.delays[slot] = first + self.rng.int(last - first + 1);
                        events.push((object.x, object.y, sound));
                    } else {
                        self.delays[slot] -= 1;
                    }
                }
            }
        }
        ScriptSoundsOfTick { loops, events }
    }
}

impl MapRenderer {
    /// The sound objects the level script places (`SOUND` / `CREATE_SOUND`).
    pub fn set_script_sounds(&mut self, sounds: &[crate::sounds::SoundObject]) {
        self.script_sounds.set(sounds);
    }

    /// The gangs of the level (`GangPool` of the engine).
    ///
    /// `Map_0x370::AllocZones_4DFCA0` gives every gang zone of the map a
    /// gang, and `ScriptThread::ApplyGangInfo_504830` fills in the remap,
    /// the weapons and the car of the gang the script names.  The zones
    /// themselves are in the map, so the gangs only carry the names and the
    /// info.
    pub fn set_gangs(&mut self, gangs: crate::gangs::Gangs) {
        self.gangs = gangs;
    }

    /// The gangs of the level.
    pub fn gangs(&self) -> &crate::gangs::Gangs {
        &self.gangs
    }

    /// Install the script VM of the level and start it
    /// (`ScriptManager::StartLevelThread`: the declaration pass runs, then
    /// the level thread starts at `LEVELSTART`).
    pub fn set_script_manager(&mut self, mut manager: crate::script::ScriptManager) {
        manager.start_level();
        self.script_manager = Some(manager);
    }

    /// The script variable of the player's ped (the `PLAYER_PED` command
    /// index), under which the entity snapshot names the player.
    pub fn set_player_var_index(&mut self, index: usize) {
        self.player_var_index = index;
    }

    /// Queue a brief by its GXT key (the `svmiss` refusal of a save on a
    /// job, shown when the game resumes).
    pub fn queue_brief(&mut self, key: &str) {
        self.queue_brief_text(key, -1);
    }

    /// Whether a mission runs now (`ScriptManager::IsOnMission`): the save
    /// is refused while one does (`Handle_DO_SAVE_GAME`: the `svmiss` brief).
    pub fn is_on_mission(&self) -> bool {
        self.script_manager
            .as_ref()
            .is_some_and(|vm| vm.is_on_mission())
    }

    /// Whether a kill frenzy runs now (`ScriptManager::
    /// IsKillFrenzyActive`): the save is refused while one does, like
    /// while a mission does.
    pub fn is_kill_frenzy_active(&self) -> bool {
        self.script_manager
            .as_ref()
            .is_some_and(|vm| vm.is_kill_frenzy_active())
    }

    /// The mission the last `LAUNCH_MISSION` loaded, by name - the name
    /// the save shows as the mission of the slot.  The `.mis` suffix of
    /// the script file is stripped, the way the Briefs screen heads a
    /// mission.  `None` when no mission ran yet.
    pub fn last_mission_name(&self) -> Option<String> {
        self.script_manager
            .as_ref()
            .and_then(|vm| vm.last_mission_name())
            .map(|name| name.strip_suffix(".mis").unwrap_or(name).to_string())
    }

    /// The GXT id of the title of the last launched mission - the id of its
    /// first `DISPLAY_MESSAGE` (the "TUTORIAL!" of `wil_tra`, GXT id 1952).
    /// The save shows the text of this id as the mission of the slot.
    pub fn last_mission_title_gxt(&self) -> Option<u16> {
        self.script_manager
            .as_ref()
            .and_then(|vm| vm.last_mission_title_gxt())
    }

    /// The passed counters for the save: the passed missions (the total
    /// and the per-gang counters) and the kill frenzies passed, for the
    /// stats screen of the save (`ScriptManager::passed_state`).
    pub fn passed_state(&self) -> (Vec<i32>, i32) {
        self.script_manager
            .as_ref()
            .map_or_else(Default::default, |vm| vm.passed_state())
    }

    /// The saved passed counters read back into the VM
    /// (`ScriptManager::restore_passed_state`): the stats screen and the
    /// mission logic then see the progress of the save.
    pub fn restore_passed_state(&mut self, passed: &[i32], secrets: i32) {
        if let Some(vm) = self.script_manager.as_mut() {
            vm.restore_passed_state(passed, secrets);
        }
    }

    /// The saved script counters and the dead phones of the VM, for a save
    /// (`SaveScriptCounters` + the phone save bits).
    pub fn script_save_state(&self) -> (Vec<(u16, i16)>, Vec<u16>) {
        self.script_manager
            .as_ref()
            .map(|vm| (vm.save_counters(), vm.dead_phones()))
            .unwrap_or_default()
    }

    /// Restore the saved script state into the VM (`LoadScriptCounters` +
    /// `RestoreAnsweredPhones`): the counters read back and the dead phones
    /// morph to the dead phone (drained on the next `execute_scripts`).
    pub fn restore_script_state(&mut self, counters: &[(u16, i16)], dead_phones: &[u16]) {
        if let Some(vm) = self.script_manager.as_mut() {
            vm.load_counters(counters);
            vm.restore_dead_phones(dead_phones);
        }
    }

    /// The GTA2 token progress of the level for the save: the count
    /// collected (`GameSession::mSecretTokensCollected`, saved at
    /// `ScriptManager.cpp:378`) and the variables of the tokens
    /// collected.
    pub fn secret_token_state(&self) -> (u32, Vec<usize>) {
        (self.secret_tokens_collected, self.collected_tokens.clone())
    }

    /// The GTA2 tokens collected in this level - the count of the `pbon`
    /// section of the stats screen (`Hud.cpp:3458-3465`).
    pub fn secret_token_count(&self) -> u32 {
        self.secret_tokens_collected
    }

    /// The saved token state read back: the count and the collected
    /// variables; the tokens of the level whose variables are collected
    /// do not respawn (`Ped::HandlePickupCollision_45DE80` marks the
    /// engine's `mUncollectedTokens` slot of the token, `Ped.cpp:
    /// 2368`, and `Object_5C::CreateObject` does not create a collected
    /// token again, `Object_5C.cpp:3402-3408`).
    pub fn restore_secret_tokens(&mut self, count: u32, vars: &[usize]) {
        self.secret_tokens_collected = count;
        self.collected_tokens = vars.to_vec();
        self.script_objects
            .retain(|object| object.model != 266 || !vars.contains(&object.var_index));
    }

    /// The jingle of the GTA2 token collected this tick, consumed once
    /// (`sound_obj::SelectObjectImpactSound`, `sound_obj.cpp:1106-1110`:
    /// the engine plays the sample 34 of the bank as a 2D sound for the
    /// token).
    pub fn take_token_sound(&mut self) -> bool {
        std::mem::take(&mut self.pending_token_sound)
    }

    /// The job statistics of the pause screen (`Hud::DrawPauseSection`).
    pub fn job_stats(&self) -> Option<crate::script::JobStats> {
        self.script_manager.as_ref().map(|vm| vm.job_stats())
    }

    /// The entity snapshot the VM's checks read (`SCR_POINTER`
    /// resolved): every ped, car and object that carries a script
    /// variable, and the player under its `PLAYER_PED` variable.  A
    /// character's death is its health gone (the body still in the
    /// world); a car is wrecked when its damage is destroyed (the
    /// wrecked cars keep their variable in the destroyed pool).
    pub(super) fn script_entity_snapshot(&self) -> Vec<crate::script::ScriptEntity> {
        use crate::script::{EntityKind, ScriptEntity};
        let car_model_of = |var: usize| {
            self.parked_cars
                .iter()
                .chain(self.destroyed_cars.iter())
                .find(|c| c.var_index == var)
                .map(|c| c.model)
                .unwrap_or(0)
        };
        // The living members of every script ped group and whether they
        // all sit in a car (`PedGroup::IsAllMembersInSomeCar`): dead
        // members leave the group (`mRemoveDeadMembers`), so only the
        // living count.
        let mut group_facts: HashMap<u32, (u8, bool)> = HashMap::new();
        for ped in &self.peds {
            if ped.group == 0 || ped.group_leader || ped.health == 0 || ped.dead_timer != 0 {
                continue;
            }
            let entry = group_facts.entry(ped.group).or_insert((0, true));
            entry.0 = entry.0.saturating_add(1);
            if ped.in_car_var.is_none() {
                entry.1 = false;
            }
        }
        let mut entities = Vec::new();
        let parked_count = self.parked_cars.len();
        for (index, car) in self
            .parked_cars
            .iter()
            .chain(self.destroyed_cars.iter())
            .enumerate()
        {
            if car.var_index == usize::MAX {
                continue;
            }
            // The other end of the car's trailer link, when it has one
            // and the partner is named (`IS_TRAILER_ATT`); the links
            // index the parked cars, so destroyed cars have none here.
            let trailer_partner = (index < parked_count)
                .then(|| {
                    car.trailer_link.and_then(|link| {
                        let trailer = self.trailers.get(link)?;
                        let other = if trailer.cab == index {
                            trailer.trailer
                        } else if trailer.trailer == index {
                            trailer.cab
                        } else {
                            return None;
                        };
                        let var = self.parked_cars.get(other)?.var_index;
                        (var != usize::MAX).then_some(var as u16)
                    })
                })
                .flatten();
            entities.push(ScriptEntity {
                var: car.var_index as u16,
                kind: EntityKind::Car,
                x: car.x,
                y: car.y,
                z: car.z,
                dead: false,
                busted: false,
                stunned: false,
                in_car: None,
                car_model: car.model,
                model: car.model,
                wrecked: car.damage.is_destroyed(),
                trailer_partner,
                is_trailer: self
                    .car_info_of(car.model as u8)
                    .is_some_and(|info| info.is_trailer()),
                horn_emitting: car.horn.is_emitting(),
                car_remap: car.remap as u16,
                objective_status: 0,
                group_count: 0,
                group_all_in_car: false,
                spotted_player: false,
            });
        }
        // The cars loaded on a trailer (`PUT_CAR_ON_TRAILER`): their
        // picture rides on the trailer as cargo now, but the script
        // still names them (standing on the trailer they were loaded on).
        for &(src_var, dst_var, src_model) in &self.loaded_cargo {
            if let Some(dst) = self
                .parked_cars
                .iter()
                .find(|c| c.var_index == dst_var as usize)
            {
                entities.push(ScriptEntity {
                    var: src_var,
                    kind: EntityKind::Car,
                    x: dst.x,
                    y: dst.y,
                    z: dst.z,
                    dead: false,
                    busted: false,
                    stunned: false,
                    in_car: None,
                    car_model: src_model,
                    model: src_model,
                    wrecked: false,
                    trailer_partner: Some(dst_var),
                    is_trailer: false,
                    horn_emitting: false,
                    car_remap: 0,
                    objective_status: 0,
                    group_count: 0,
                    group_all_in_car: false,
                    spotted_player: false,
                });
            }
        }
        for ped in &self.peds {
            if ped.var_index == usize::MAX {
                continue;
            }
            entities.push(ScriptEntity {
                var: ped.var_index as u16,
                kind: EntityKind::Char,
                x: ped.x,
                y: ped.y,
                z: ped.z,
                dead: ped.health == 0,
                busted: false,
                // `IS_CHAR_STUNNED`: lying on the floor or nearly dead.
                stunned: ped.knockdown.is_some() || ped.health <= 25,
                in_car: ped.in_car_var.map(|v| v as u16),
                car_model: ped.in_car_var.map_or(0, car_model_of),
                car_remap: 0,
                model: 0,
                wrecked: false,
                trailer_partner: None,
                is_trailer: false,
                horn_emitting: false,
                objective_status: ped.objective_status,
                group_count: group_facts.get(&ped.group).map_or(0, |(count, _)| *count),
                group_all_in_car: group_facts.get(&ped.group).map_or(false, |(_, all)| *all),
                spotted_player: ped.spotted_player,
            });
        }
        if self.player_var_index != usize::MAX {
            if let Some(player) = self.player.as_ref() {
                let (in_car, car_model) = match player.car_index() {
                    Some(index) => match self.parked_cars.get(index) {
                        Some(car) => (Some(car.var_index as u16), car.model),
                        None => (None, 0),
                    },
                    None => (None, 0),
                };
                entities.push(ScriptEntity {
                    var: self.player_var_index as u16,
                    kind: EntityKind::Char,
                    x: player.x,
                    y: player.y,
                    z: player.z,
                    dead: player.is_dead(),
                    busted: player.is_busted(),
                    // `IS_CHAR_STUNNED` on the player: nearly dead.
                    stunned: player.health() <= 25,
                    in_car,
                    car_model,
                    car_remap: 0,
                    model: 0,
                    wrecked: false,
                    trailer_partner: None,
                    is_trailer: false,
                    horn_emitting: false,
                    objective_status: 0,
                    group_count: 0,
                    group_all_in_car: false,
                    spotted_player: false,
                });
            }
        }
        for object in &self.script_objects {
            if object.var_index == usize::MAX {
                continue;
            }
            entities.push(ScriptEntity {
                var: object.var_index as u16,
                kind: EntityKind::Object,
                x: object.x,
                y: object.y,
                z: object.z,
                dead: false,
                busted: false,
                stunned: false,
                in_car: None,
                car_model: 0,
                car_remap: 0,
                model: object.model,
                wrecked: false,
                trailer_partner: None,
                is_trailer: false,
                horn_emitting: false,
                objective_status: 0,
                group_count: 0,
                group_all_in_car: false,
                spotted_player: false,
            });
        }
        entities
    }

    /// Apply the char commands the VM queued this tick
    /// (`SET_CHAR_OBJ*` stores the objective on the ped - its pass
    /// state resets to not finished; `CHAR_INTO_CAR` spawns the ped
    /// inside the car; the score/wanted/respect ops apply to the
    /// player variable only, as the engine applies them to the player
    /// ped).  An objective on the player's variable has no ped to
    /// store on in the rebuild and is dropped.
    pub(super) fn apply_char_commands(&mut self, commands: Vec<crate::script::CharCommand>) {
        use crate::script::CharCommand;
        for command in commands {
            match command {
                CharCommand::SetObjective { var, objective } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        // guard_spot_24: the waiting logic holds the ped
                        // at the objective's coordinate.
                        if objective.id == 24 {
                            if let Some(crate::script::CharObjectiveTarget::Coord(x, y, _)) =
                                objective.target
                            {
                                ped.guard_spot = Some((x, y));
                            }
                        }
                        ped.objective = Some(objective);
                        ped.objective_status = 0;
                    }
                }
                CharCommand::CharIntoCar {
                    char_var,
                    car_var,
                    remap,
                    occupation,
                } => {
                    let Some((x, y, z, rotation)) = self
                        .parked_cars
                        .iter()
                        .find(|c| c.var_index == car_var as usize)
                        .map(|c| (c.x, c.y, c.z, c.rotation))
                    else {
                        continue;
                    };
                    self.spawn_script_char(
                        char_var as usize,
                        x,
                        y,
                        z,
                        rotation,
                        remap as i16,
                        occupation,
                    );
                    if let Some(ped) = self.peds.last_mut() {
                        ped.in_car_var = Some(car_var as usize);
                    }
                }
                CharCommand::AddScore { var, amount } => {
                    if var as usize == self.player_var_index {
                        if let Some(player) = self.player.as_mut() {
                            player.score = if amount >= 0 {
                                player.score.saturating_add(amount as u32)
                            } else {
                                player.score.saturating_sub(amount.unsigned_abs())
                            };
                        }
                    }
                }
                CharCommand::AddScoreMultiplier { var, amount } => {
                    if var as usize == self.player_var_index {
                        if let Some(player) = self.player.as_mut() {
                            player.score_multiplier =
                                player.score_multiplier.saturating_add(amount as u32);
                        }
                    }
                }
                CharCommand::ClearWanted { var } => {
                    if var as usize == self.player_var_index {
                        self.wanted_points = 0;
                        self.wanted_level = 0;
                        self.wanted_cooldown = 0;
                    }
                }
                CharCommand::ChangeGangRespect { var, gang, delta } => {
                    if var as usize == self.player_var_index {
                        self.gangs.adjust_respect(&gang, delta);
                    }
                }
                CharCommand::SetGangRespect { var, gang, value } => {
                    if var as usize == self.player_var_index {
                        self.gangs.set_respect(&gang, value);
                        if let Some(g) = self.gangs.by_name_mut(&gang) {
                            g.kill_affects_respect = true;
                        }
                    }
                }
                CharCommand::DoNothing { var } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.state = 7;
                        ped.timer = 1_000_000;
                        ped.flee_from = None;
                        ped.threat_flee = false;
                        ped.flee_always = false;
                        ped.fight_back = false;
                        ped.objective = None;
                        ped.objective_status = 0;
                    }
                }
                CharCommand::SetThreatReact { var, value } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.threat_reaction = value;
                    }
                }
                CharCommand::SetThreatSearch { var, value } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.threat_search = value;
                    }
                }
                CharCommand::AddToGang { var, gang } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.gang = Some(gang);
                    }
                }
                CharCommand::GivePedWeapon { var, weapon, ammo } => {
                    if var as usize == self.player_var_index {
                        // The player tracks ammo (`PlayerWeapons`); the
                        // engine's 100 marker means "the default amount".
                        if let Some(player) = self.player.as_mut() {
                            if let Some(kind) = crate::weapons::WeaponType::from_index(weapon) {
                                let clips = if ammo == crate::weapons::DEFAULT_AMMO_MARKER {
                                    crate::weapons::DEFAULT_AMMO[kind.index() as usize]
                                } else {
                                    ammo
                                };
                                player.weapons.add_weapon_with_ammo(kind, clips);
                            }
                        }
                    } else if let Some(ped) =
                        self.peds.iter_mut().find(|p| p.var_index == var as usize)
                    {
                        ped.weapon = Some(weapon);
                    }
                }
                CharCommand::SetKFWeapon { var, weapon } => {
                    // `Player::SetKFWeapon`: the frenzy weapon in hand with
                    // infinite ammo; the weapon and ammo held before it
                    // come back at `ClearKFWeapon`.
                    if var as usize == self.player_var_index {
                        if let Some(kind) = crate::weapons::WeaponType::from_index(weapon) {
                            if let Some(player) = self.player.as_mut() {
                                if player.kf_state.is_none() {
                                    let pre_current = player.weapons.current_kind();
                                    let pre_rounds =
                                        player.weapons.weapon(kind).map_or(0, |held| held.ammo());
                                    player.weapons.set_infinite_ammo(kind);
                                    player.weapons.set_current_index(kind.index() as i16);
                                    player.kf_state =
                                        Some(crate::renderer::player::KfWeaponState {
                                            kind,
                                            pre_current,
                                            pre_rounds,
                                            pre_clips: 0,
                                            pre_present: true,
                                            car_var: None,
                                            car_index: usize::MAX,
                                        });
                                }
                            }
                        }
                    }
                }
                CharCommand::SetKFCarWeapon { var, weapon } => {
                    // `Player::SetKFCarWeapon`: the frenzy car weapon of
                    // the car the player drives, with infinite ammo.
                    if var as usize == self.player_var_index {
                        if let Some(kind) = crate::weapons::WeaponType::from_index(weapon) {
                            let player_car =
                                self.player.as_ref().and_then(|player| player.car_index());
                            if let Some(index) = player_car {
                                let slot = kind.index() as usize
                                    - crate::weapons::WeaponType::CarBomb.index() as usize;
                                let car_var = self
                                    .parked_cars
                                    .get(index)
                                    .map_or(usize::MAX, |car| car.var_index);
                                if let Some(car) = self.parked_cars.get_mut(index) {
                                    if slot < car.car_weapons.len() {
                                        let pre_present = car.car_weapons[slot].is_some();
                                        let pre_clips = car.car_weapons[slot]
                                            .as_ref()
                                            .map_or(0, |held| held.clips());
                                        let entry =
                                            car.car_weapons[slot].get_or_insert_with(|| {
                                                crate::weapons::Weapon::new(kind)
                                            });
                                        entry.set_infinite_ammo();
                                        let pre_current = self
                                            .player
                                            .as_ref()
                                            .and_then(|p| p.weapons.current_kind());
                                        self.selected_car_weapon = Some(kind);
                                        if let Some(player) = self.player.as_mut() {
                                            player.kf_state =
                                                Some(crate::renderer::player::KfWeaponState {
                                                    kind,
                                                    pre_current,
                                                    pre_rounds: 0,
                                                    pre_clips,
                                                    pre_present,
                                                    car_var: (car_var != usize::MAX)
                                                        .then_some(car_var as u16),
                                                    car_index: index,
                                                });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                CharCommand::ClearKFWeapon { var } => {
                    // `Player::ClearKFWeapon`: the frenzy weapon goes back
                    // to the ammo it had (or is removed when it had none),
                    // and the weapon held before the frenzy returns.
                    if var as usize == self.player_var_index {
                        let state = self
                            .player
                            .as_mut()
                            .and_then(|player| player.kf_state.take());
                        if let Some(state) = state {
                            if state.car_index != usize::MAX || state.car_var.is_some() {
                                // Car frenzy weapon.
                                let index = state.car_var.and_then(|car_var| {
                                    self.parked_cars
                                        .iter()
                                        .position(|c| c.var_index == car_var as usize)
                                });
                                let index = index
                                    .filter(|&i| i < self.parked_cars.len())
                                    .unwrap_or(state.car_index);
                                let slot = state.kind.index() as usize
                                    - crate::weapons::WeaponType::CarBomb.index() as usize;
                                if let Some(car) = self.parked_cars.get_mut(index) {
                                    if slot < car.car_weapons.len() {
                                        if state.pre_present {
                                            if let Some(entry) = car.car_weapons[slot].as_mut() {
                                                entry.set_ammo_clips(state.pre_clips);
                                            }
                                        } else {
                                            car.car_weapons[slot] = None;
                                        }
                                    }
                                }
                                if self.selected_car_weapon == Some(state.kind) {
                                    self.selected_car_weapon = None;
                                }
                            } else {
                                // Ped frenzy weapon.
                                if let Some(player) = self.player.as_mut() {
                                    player.weapons.set_ammo_rounds(state.kind, state.pre_rounds);
                                }
                            }
                            if let Some(player) = self.player.as_mut() {
                                player.weapons.set_current_index(
                                    state.pre_current.map_or(-1, |kind| kind.index() as i16),
                                );
                            }
                        }
                    }
                }
                CharCommand::SetEnterVehicles { on, .. } => {
                    // `Handle_SET_ENTER_STATUS` reads the ped pointer and
                    // modifies the local player's controls regardless.
                    if let Some(player) = self.player.as_mut() {
                        player.disable_enter_vehicles = !on;
                    }
                }
                CharCommand::SetAllControls { on, .. } => {
                    if let Some(player) = self.player.as_mut() {
                        player.disable_all_controls = !on;
                    }
                }
                CharCommand::SetPedGraphic {
                    var,
                    graphic,
                    remap,
                } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.graphic = graphic;
                        ped.remap = remap;
                    }
                }
                CharCommand::AddGroup { var, count } => {
                    if count > 0 {
                        if let Some(index) =
                            self.peds.iter().position(|p| p.var_index == var as usize)
                        {
                            self.next_group_id += 1;
                            let group = self.next_group_id;
                            // The leader leads the new group.
                            self.peds[index].group = group;
                            self.peds[index].group_leader = true;
                            self.spawn_group_followers(index, count as usize, group);
                        }
                    }
                }
                CharCommand::AddCharToGroup {
                    group_var,
                    char_var,
                } => {
                    let Some(group) = self
                        .peds
                        .iter()
                        .find(|p| p.var_index == group_var as usize)
                        .map(|p| p.group)
                        .filter(|&g| g != 0)
                    else {
                        continue;
                    };
                    if let Some(ped) = self
                        .peds
                        .iter_mut()
                        .find(|p| p.var_index == char_var as usize)
                    {
                        ped.group = group;
                        ped.group_leader = false;
                    }
                }
                CharCommand::MakeLeader {
                    group_var,
                    new_leader_var,
                } => {
                    let Some(group) = self
                        .peds
                        .iter()
                        .find(|p| p.var_index == group_var as usize)
                        .map(|p| p.group)
                        .filter(|&g| g != 0)
                    else {
                        continue;
                    };
                    // The old leader joins the member list.
                    for ped in self.peds.iter_mut() {
                        if ped.group == group && ped.group_leader {
                            ped.group_leader = false;
                        }
                    }
                    if let Some(ped) = self
                        .peds
                        .iter_mut()
                        .find(|p| p.var_index == new_leader_var as usize)
                    {
                        ped.group = group;
                        ped.group_leader = true;
                    }
                }
                CharCommand::DestroyGroup { var } => {
                    let Some(group) = self
                        .peds
                        .iter()
                        .find(|p| p.var_index == var as usize)
                        .map(|p| p.group)
                        .filter(|&g| g != 0)
                    else {
                        continue;
                    };
                    for ped in self.peds.iter_mut() {
                        if ped.group == group {
                            ped.group = 0;
                            ped.group_leader = false;
                            // The members stand (no objective), as the
                            // engine's `DestroyGroup` leaves them.
                            ped.objective = None;
                            ped.objective_status = 0;
                        }
                    }
                    self.group_types.remove(&group);
                }
                CharCommand::SetGroupType { var, group_type } => {
                    if let Some(group) = self
                        .peds
                        .iter()
                        .find(|p| p.var_index == var as usize)
                        .map(|p| p.group)
                        .filter(|&g| g != 0)
                    {
                        self.group_types.insert(group, group_type);
                    }
                }
                CharCommand::AddPatrolPoint { var, x, y, z } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.patrol.push((x, y, z));
                        // The first point gives the ped its patrol
                        // objective (`Handle_ADD_PATROL_POINT`).
                        if ped.objective.as_ref().map_or(true, |o| o.id != 42) {
                            ped.objective = Some(crate::script::CharObjective {
                                id: 42,
                                target: None,
                                variant: 0,
                            });
                            ped.objective_status = 0;
                        }
                    }
                }
                CharCommand::SetDriveAggressive { var, on } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.drive_aggressive = on;
                    }
                }
                CharCommand::SetRunSpeed { var, speed } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.run_speed = speed;
                    }
                }
                CharCommand::SetOccupation { var, occupation } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.occupation = occupation;
                    }
                }
                CharCommand::SetFollowCar {
                    var,
                    objective,
                    car_var,
                    angle,
                    distance,
                } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.objective = Some(crate::script::CharObjective {
                            id: objective,
                            target: Some(crate::script::CharObjectiveTarget::Var(car_var)),
                            variant: 0,
                        });
                        ped.objective_status = 0;
                        ped.follow_car = Some((angle as f32, distance));
                    }
                }
                CharCommand::SetFavCar { var, model } => {
                    if let Some(ped) = self.peds.iter_mut().find(|p| p.var_index == var as usize) {
                        ped.gang_car_model = model;
                    }
                }
            }
        }
    }

    /// Apply the entity commands the VM queued this tick
    /// (`DELETE_ITEM`, `GIVE_WEAPON` on a car).  A deleted car leaves
    /// the world through [`MapRenderer::remove_car`] (the pool indices
    /// shift, as everywhere else); a deleted ped or object leaves its
    /// pool by its script variable.
    pub(super) fn apply_entity_commands(&mut self, commands: Vec<crate::script::EntityCommand>) {
        use crate::script::EntityCommand;
        for command in commands {
            match command {
                EntityCommand::Delete { var, kind } => match kind {
                    crate::script::CleanupKind::Car => {
                        if let Some(index) = self
                            .parked_cars
                            .iter()
                            .position(|c| c.var_index == var as usize)
                        {
                            self.remove_car(index);
                        }
                    }
                    crate::script::CleanupKind::Ped => {
                        self.peds.retain(|p| p.var_index != var as usize);
                    }
                    crate::script::CleanupKind::Object => {
                        self.script_objects.retain(|o| o.var_index != var as usize);
                    }
                },
                EntityCommand::ChangeCarLock { var, lock_type } => {
                    // Car_Door_Lock: the locked (1), permanently locked
                    // (4) and player-lockout (5) types block entering;
                    // the thief-lockout (2) and unlocked (3) types allow
                    // it; no_lock (0) and the unknown types change
                    // nothing (the engine's default).
                    let locked = matches!(lock_type, 1 | 4 | 5);
                    let unlocks = matches!(lock_type, 2 | 3);
                    if locked || unlocks {
                        if let Some(car) = self
                            .parked_cars
                            .iter_mut()
                            .find(|c| c.var_index == var as usize)
                        {
                            car.enterable = !locked;
                        }
                    }
                }
                EntityCommand::CarResistance {
                    var,
                    resistance,
                    on,
                } => {
                    use crate::cars::damage::car_flag;
                    let bit = match resistance {
                        crate::script::CarResistance::Bullet => car_flag::BULLETPROOF,
                        crate::script::CarResistance::Rocket => car_flag::ROCKETPROOF,
                        crate::script::CarResistance::Flame => car_flag::FLAMEPROOF,
                    };
                    if let Some(car) = self
                        .parked_cars
                        .iter_mut()
                        .find(|c| c.var_index == var as usize)
                    {
                        if on {
                            car.flags |= bit;
                        } else {
                            car.flags &= !bit;
                        }
                    }
                }
                EntityCommand::CarNoCollide { var, on } => {
                    use crate::cars::damage::car_flag;
                    if let Some(car) = self
                        .parked_cars
                        .iter_mut()
                        .find(|c| c.var_index == var as usize)
                    {
                        if on {
                            car.flags |= car_flag::NO_COLLISION_DAMAGE;
                        } else {
                            car.flags &= !car_flag::NO_COLLISION_DAMAGE;
                        }
                    }
                }
                EntityCommand::Explode { x, y, z, radius } => {
                    self.spawn_explosion(x, y, z);
                    self.spawn_blast(x, y, z, radius, false);
                }
                EntityCommand::ExplodeItem { var, radius } => {
                    // `Handle_EXPLODE_ITEM`: a car named by the variable
                    // explodes itself (the item explosion, whatever the
                    // command's type); a char, an object or a crane gets
                    // the explosion at its place.
                    if let Some(index) = self
                        .parked_cars
                        .iter()
                        .position(|c| c.var_index == var as usize)
                    {
                        self.explode_car_with_blast(index, super::combat::ITEM_BLAST_RADIUS, false);
                    } else {
                        let pos = self
                            .peds
                            .iter()
                            .find(|p| p.var_index == var as usize)
                            .map(|p| (p.x, p.y, p.z))
                            .or_else(|| {
                                if var as usize == self.player_var_index {
                                    self.player.as_ref().map(|p| (p.x, p.y, p.z))
                                } else {
                                    None
                                }
                            })
                            .or_else(|| {
                                self.script_objects
                                    .iter()
                                    .find(|o| o.var_index == var as usize)
                                    .map(|o| (o.x, o.y, o.z))
                            })
                            .or_else(|| {
                                self.cranes
                                    .iter()
                                    .find(|c| c.decl_index == var as usize)
                                    .map(|c| (c.x, c.y, c.ground_z))
                            });
                        if let Some((x, y, z)) = pos {
                            self.spawn_explosion(x, y, z);
                            self.spawn_blast(x, y, z, radius, false);
                        }
                    }
                }
                EntityCommand::CreateLight { light, .. } => {
                    self.spawn_script_light(&light);
                }
                EntityCommand::CreateSound { sound } => {
                    self.script_sounds.add(sound);
                }
                EntityCommand::CraneSwitch { bp, enabled } => {
                    if let Some(crane) = self.cranes.iter_mut().find(|c| c.decl_index == bp) {
                        crane.disabled = !enabled;
                    }
                }
                EntityCommand::GetCarFromCrane { crane_bp, car_var } => {
                    // The car on the hook of the crane (the engine leaves
                    // it there) is bound to the script variable.
                    if let Some(car_index) = self
                        .cranes
                        .iter()
                        .find(|c| c.decl_index == crane_bp)
                        .and_then(|c| c.hooked)
                    {
                        if let Some(car) = self.parked_cars.get_mut(car_index) {
                            car.var_index = car_var as usize;
                        }
                    }
                }
                EntityCommand::SetAmbient { level } => {
                    self.ambient = level;
                }
                EntityCommand::MakeMuggers { on } => {
                    self.make_all_muggers = on;
                }
                EntityCommand::ChangePolice { max_stars } => {
                    self.max_wanted_stars = max_stars;
                    // The cap takes effect at once: the wanted level is
                    // recomputed under it.
                    self.wanted_level = self.wanted_star_count();
                }
                EntityCommand::NoCharsOffBus { on } => {
                    self.transport.set_stop_getting_off_bus(on);
                }
                EntityCommand::MakeCarDummy { var } => {
                    if let Some(index) = self
                        .parked_cars
                        .iter()
                        .position(|c| c.var_index == var as usize)
                    {
                        self.make_car_dummy(index);
                    }
                }
                EntityCommand::PutCarOnTrailer {
                    car_var,
                    trailer_var,
                } => {
                    // `Handle_PUT_CAR_ON_TRAILER`: the car's sprite is
                    // attached on the trailer (or its cab).  The rebuild
                    // loads it as the flatbed cargo picture and takes the
                    // car out of the world; the snapshot still reports it
                    // standing on the trailer (`loaded_cargo`).
                    let src = self
                        .parked_cars
                        .iter()
                        .position(|c| c.var_index == car_var as usize);
                    let dst = self
                        .parked_cars
                        .iter()
                        .position(|c| c.var_index == trailer_var as usize);
                    if let (Some(src), Some(dst)) = (src, dst) {
                        if src != dst && !self.parked_cars[dst].damage.is_destroyed() {
                            let (model, remap) = {
                                let car = &self.parked_cars[src];
                                (car.model, car.remap)
                            };
                            let cargo = self.sty_file.car_sprite(model as u8).and_then(|index| {
                                self.sty_file.parse_sprite(
                                    &self.pal_data,
                                    index,
                                    if remap == 255 {
                                        crate::sty::SpritePalette::Own
                                    } else {
                                        crate::sty::SpritePalette::CarRemap(remap)
                                    },
                                )
                            });
                            if let Some(sprite) = cargo {
                                self.parked_cars[dst].cargo =
                                    Some(crate::renderer::traffic::AttachedSprite {
                                        sprite,
                                        texture: None,
                                    });
                                self.loaded_cargo.push((car_var, trailer_var, model));
                                self.remove_car(src);
                            }
                        }
                    }
                }
                EntityCommand::Door { var, kind } => {
                    if let Some(door) = self.doors.iter_mut().find(|d| d.var == var) {
                        match kind {
                            crate::script::DoorKind::Manual => door.manual = true,
                            crate::script::DoorKind::Auto => door.manual = false,
                            crate::script::DoorKind::Open => door.open = true,
                            crate::script::DoorKind::Close => door.open = false,
                            crate::script::DoorKind::Update => {}
                        }
                    }
                }
                EntityCommand::GiveCarWeapon {
                    var,
                    weapon,
                    ammo_clips,
                } => {
                    let Some(index) = self
                        .parked_cars
                        .iter()
                        .position(|c| c.var_index == var as usize)
                    else {
                        continue;
                    };
                    let Some(kind) = crate::weapons::WeaponType::from_index(weapon) else {
                        continue;
                    };
                    let slot = kind.index() as usize
                        - crate::weapons::WeaponType::CarBomb.index() as usize;
                    if slot < self.parked_cars[index].car_weapons.len() {
                        let entry = self.parked_cars[index].car_weapons[slot]
                            .get_or_insert_with(|| crate::weapons::Weapon::new(kind));
                        entry.add_ammo_capped(ammo_clips);
                    }
                }
            }
        }
    }

    /// Step the script VM on the logic tick
    /// (`ScriptManager::ExecuteScriptThreads`): sync the gangs' respect,
    /// run the threads (with the player's death/arrest state for the
    /// mission failure), queue the briefs and voices, morph the phones,
    /// and apply a finished mission's cleanup.
    pub(super) fn execute_scripts(&mut self, gmp_map: &GmpMap) {
        let respects: Vec<(String, i32)> = self
            .gangs
            .all()
            .iter()
            .map(|gang| (gang.name.clone(), gang.respect as i32))
            .collect();
        // The wasted/busted player at the death countdown of 2
        // (`IsWastedOrBustedNotObjective54` / `IsBustedObjective54`): the
        // mission failure trigger.
        let player_down = self.player.as_ref().is_some_and(|player| {
            (player.is_dead() && player.death_left == 2)
                || (player.is_busted() && player.busted_left == 2)
        });
        let entities = self.script_entity_snapshot();
        // The world rectangle on screen now, for `IS_ITEM_ONSCREEN`
        // (computed before the VM borrow: `view_bounds` reads the camera).
        let view_bounds = self
            .player
            .as_ref()
            .map(|player| self.view_bounds(player.z));
        let Some(vm) = self.script_manager.as_mut() else {
            return;
        };
        for (name, respect) in &respects {
            vm.set_gang_respect(name, *respect);
        }
        // The player's score for `CHECK_SCORE`.
        if let Some(player) = self.player.as_ref() {
            vm.set_player_score(player.score.min(i32::MAX as u32) as i32);
        }
        if let Some(bounds) = view_bounds {
            vm.set_view_bounds(bounds);
        }
        // The cranes carrying a car on their hook (`GET_CAR_FROM_CRANE`).
        let hooked_crane_bps: Vec<usize> = self
            .cranes
            .iter()
            .filter(|crane| crane.hooked.is_some())
            .map(|crane| crane.decl_index)
            .collect();
        vm.set_hooked_crane_bps(hooked_crane_bps);
        vm.set_entities(entities);
        // The thread triggers (`THREAD_DECLARE2`/`3`/`5`): a char boarding
        // its car or walking into its area spawns the declared thread
        // before the tick steps it.
        vm.service_thread_triggers();
        vm.tick_with_player_down(player_down);
        let briefs = vm.take_briefs();
        let messages = vm.take_messages();
        let morphs = vm.take_phone_morphs();
        let voices = vm.take_voices();
        let cleanup = vm.take_cleanup();
        let arrow_commands = vm.take_arrow_commands();
        let creations = vm.take_creations();
        let char_commands = vm.take_char_commands();
        let entity_commands = vm.take_entity_commands();
        let bonus_rewards = vm.take_bonus_rewards();
        for (key, heading) in briefs {
            self.queue_script_brief(&key, &heading);
        }
        for key in messages {
            self.pending_message_text.push_back(key);
        }
        for line in voices {
            self.play_voice_line(line);
        }
        for (var_index, morph) in morphs {
            let target = phone_morph_target(var_index, morph, self);
            if let Some((var, model)) = target {
                self.morph_script_object(var, model);
            }
        }
        if !cleanup.is_empty() {
            self.apply_mission_cleanup(&cleanup);
        }
        if !arrow_commands.is_empty() {
            self.apply_arrow_commands(arrow_commands);
        }
        for creation in &creations {
            self.spawn_creation(creation, gmp_map);
        }
        if !char_commands.is_empty() {
            self.apply_char_commands(char_commands);
        }
        if !entity_commands.is_empty() {
            self.apply_entity_commands(entity_commands);
        }
        // The score of the bonuses that reached their target
        // (`mpScores->mPlayer->AddScore(pFound->mReward)`).
        if !bonus_rewards.is_empty() {
            if let Some(player) = self.player.as_mut() {
                for reward in bonus_rewards {
                    player.add_score(reward.max(0) as u32);
                }
            }
        }
    }

    /// The ringing phones and the player's touch on them
    /// (`Char::OnObjectTouched` -> `Char::PhoneTouched` ->
    /// `ScriptManager::AnswerPhone`): a ringing phone within earshot rings
    /// every 130 ticks at most fifteen tiles away; the player walking into
    /// it answers it (the VM spawns its thread or marks it answered).
    pub(super) fn service_phones(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py, pz) = (player.x, player.y, player.z);
        let tick = self.logic_ticks;
        let mut answers: Vec<usize> = Vec::new();
        for (i, object) in self.script_objects.iter().enumerate() {
            if !is_ringing_phone(object.model) {
                continue;
            }
            let dx = object.x - px;
            let dy = object.y - py;
            let dist2 = dx * dx + dy * dy;
            if dist2 <= 15.0 * 15.0 && (tick as usize + i).is_multiple_of(130) {
                self.pending_phone_rings.push((object.x, object.y));
            }
            if dist2 <= 0.5 * 0.5 && (pz - object.z).abs() < 1.0 {
                answers.push(object.var_index);
            }
        }
        for var_index in answers {
            let answered = self
                .script_manager
                .as_mut()
                .is_some_and(|vm| vm.answer_phone(var_index as u16));
            if answered {
                self.morph_script_object(var_index, answered_model_of(var_index, self));
            }
        }
    }

    /// The ring of the nearest ringing phone within earshot since
    /// `take_phone_ring` was called: its loudness, like
    /// [`MapRenderer::take_crash_sound`].
    pub fn take_phone_ring(&mut self) -> Option<u8> {
        let rings = std::mem::take(&mut self.pending_phone_rings);
        rings
            .into_iter()
            .filter_map(|(x, y)| super::sound_volume(127, self.distance_to(x, y), 15.0))
            .max()
    }

    /// The gang of the zone at the tile (`Map_0x370::GetGangAtCoords_4DFB50`).
    pub(super) fn gang_at(&self, map: &GmpMap, x: i32, y: i32) -> Option<&crate::gangs::Gang> {
        self.gangs.at(map, x, y)
    }

    /// The sounds of the objects of the script of this tick.
    ///
    /// The loops are the state of the renderer, like the noise of the cars
    /// of the traffic; the sounds that play now and then are the events of
    /// the tick, like the doors.
    pub(super) fn script_sounds_of_tick(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (x, y) = (player.x, player.y);
        let sounds = self.script_sounds.of_tick((x, y));
        self.script_sound_list = sounds.loops;
        self.script_sound_events = sounds.events;
    }

    /// The sounds of the objects of the script of the level: the object and
    /// its sound.
    pub fn script_sounds(&self) -> &[(usize, ScriptSoundOfTick)] {
        &self.script_sound_list
    }

    /// The sounds of the objects of the script that play now and then, since
    /// this was called: the place and the sound.
    pub fn take_script_sound_events(&mut self) -> Vec<(f32, f32, ScriptSoundOfTick)> {
        std::mem::take(&mut self.script_sound_events)
    }
}

/// Whether the model is a ringing phone (`objects::blue_phone_164`,
/// `red_phone_177`, `yellow_phone_179`, `green_phone_181`): it rings while
/// it stands, and the player answers it by walking into it.
fn is_ringing_phone(model: u16) -> bool {
    matches!(model, 164 | 177 | 179 | 181)
}

/// The ringing model a not-ringing phone advances to when it is marked
/// done (`ObjectDefinition` next of the not-ringing phones:
/// `blue_phone_not_ringing_163 -> blue_phone_164`, and the clones).
fn ringing_model(not_ringing: u16) -> Option<u16> {
    match not_ringing {
        163 => Some(164),
        176 => Some(177),
        178 => Some(179),
        180 => Some(181),
        _ => None,
    }
}

/// The model a ringing phone becomes when it is answered
/// (`ObjectDefinition` impact of the ringing phones:
/// `blue_phone_164 -> blue_phone_answered_185`, and the red, yellow and
/// green clones likewise).
fn answered_model(ringing: u16) -> Option<u16> {
    match ringing {
        164 => Some(185),
        177 => Some(187),
        179 => Some(189),
        181 => Some(191),
        _ => None,
    }
}

/// The model a ringing phone stops ringing to (`STOP_PHONE_RING` queues
/// model 163 literally in the engine - the blue not-ringing phone -
/// whatever the colour of the phone).
fn stopped_model(_ringing: u16) -> u16 {
    163
}

/// The answered variant of the phone object at the variable `var_index`
/// (by its current model; an unchanged model when it does not ring).
fn answered_model_of(var_index: usize, renderer: &MapRenderer) -> u16 {
    renderer
        .script_objects
        .iter()
        .find(|o| o.var_index == var_index)
        .map(|o| answered_model(o.model).unwrap_or(o.model))
        .unwrap_or(0)
}

/// The morph target of a phone morph the VM queued: the model the phone at
/// the variable `var_index` becomes now (by its current model).
fn phone_morph_target(
    var_index: u16,
    morph: crate::script::PhoneMorph,
    renderer: &MapRenderer,
) -> Option<(usize, u16)> {
    let object = renderer
        .script_objects
        .iter()
        .find(|o| o.var_index == var_index as usize)?;
    let target = match morph {
        crate::script::PhoneMorph::Ringing => ringing_model(object.model)?,
        crate::script::PhoneMorph::Answered => answered_model(object.model)?,
        crate::script::PhoneMorph::Stopped => stopped_model(object.model),
        crate::script::PhoneMorph::Dead => 174,
    };
    Some((var_index as usize, target))
}
