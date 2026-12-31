//! The car shops and the car weapons (`Car::HandleShops_443C40`).
//!
//! A car shop is an object of the model `car_shop_130` the level script
//! places (`SCRCMD_OBJ_DECSET`); its parameter is the shop type
//! (`car_shop_type`): 250 the car machine gun, 251 the oil stain, 252
//! the mines, 253 the plates only, 254 the car bomb - and any other
//! value the remap of a respray.  When the car of the player touches
//! the shop, the engine buys: a car weapon (`Car::BuyCarWeapon_4438C0`)
//! with the price of `Car::GetCarWeaponCost_443A50`, or a respray respray
//! or clean plates (`Car::ResprayOrChangePlates_443AE0`): the car is
//! repainted (or only its plates changed, when the shop colour is the
//! car's own), the damage is repaired and the wanted points of the
//! driver are cleared.
//!
//! The car weapons belong to the car (`WeaponManager::add_car_weapon`):
//! buying one selects it at once (`SetWeapon` in `add_car_weapon_5E3D50`),
//! and the weapon buttons cycle the weapons the car carries
//! (`Player::SelectNextOrPrevWeapon_5649D0`); the attack button fires the
//! selected one (`service_car_weapons`): the machine gun shoots from the
//! front corners, the mines and the oil stain drop behind, and the bomb
//! is a timed bomb - one press attaches it and its fuse runs out.
//!
//! The shops answer with a brief at the top centre of the screen
//! (`Hud_Brief::SetHudBriefWithCost`: "bdone" for a purchase, "sdone"
//! and "cdone" for a respray and a plate change, "nspraya" when the
//! money is short, "arig" when the weapon is full - shown through the
//! pickup text channel of the rebuild) and with the shop sound of
//! `sound_obj::PlayCarShopEventSound_413C50` (the samples 62..67).
//!
//! **Rebuild simplifications**: the briefs ride the pickup text channel
//! (one slot, no priorities, no faces); the crime of the machine gun
//! fire does not add wanted points yet; the bomb beep while armed
//! (`sound_obj::HandleCarBombSound`) is not modelled; the free
//! shopping of the engine after the kill frenzies
//! (`CarManager::mDoFreeShopping`) does not exist.

use super::combat::{DroppedKind, DroppedObject, LARGE_BLAST_RADIUS};
use super::*;
use crate::weapons::{Weapon, WeaponType};

/// The object model of a car shop (`objects::car_shop_130`).
const SHOP_OBJECT_MODEL: u16 = 130;
/// The shop type of the car machine gun (`car_shop_type::car_smg_250`).
const SHOP_SMG: u8 = 250;
/// The shop type of the oil stain (`car_shop_type::oil_stain_251`).
const SHOP_OIL: u8 = 251;
/// The shop type of the mines (`car_shop_type::mines_252`).
const SHOP_MINES: u8 = 252;
/// The shop type of the plates only (`car_shop_type::change_plates_253`).
const SHOP_PLATES: u8 = 253;
/// The shop type of the car bomb (`car_shop_type::car_bomb_254`).
const SHOP_BOMB: u8 = 254;

/// The price of the car bomb (`Car::GetCarWeaponCost_443A50`).
const COST_CAR_BOMB: u32 = 5000;
/// The price of the oil stain.
const COST_OIL_STAIN: u32 = 10000;
/// The price of the car machine gun.
const COST_CAR_SMG: u32 = 25000;
/// The price of the car mines.
const COST_CAR_MINES: u32 = 50000;
/// The price of a respray or a plate change
/// (`Car::ResprayOrChangePlates_443AE0`).
const COST_RESPRAY: u32 = 5000;

/// The ticks between two machine gun volleys of the car
/// (`Weapon::car_smg_5E2940`: `mReloadTimer = 2`).
const CAR_SMG_RELOAD: u8 = 2;
/// The object model of the cannon on the roof of a tank
/// (`objects::tank_cannon_148`).
const TANK_CANNON_MODEL: u16 = 148;
/// The length of the cannon barrel in tiles (`sTankCannonLength`:
/// 30/64): the shell leaves the muzzle a barrel length ahead of the
/// centre of the car, turned by the turret angle.
const TANK_CANNON_LENGTH: f32 = 30.0 / 64.0;
/// The offset of the cannon attachment forward of the centre of the car
/// in tiles (`kTankCannonOffsetY`).
const TANK_CANNON_OFFSET_Y: f32 = 0.125;
/// How far the turret turns in one tick, in degrees
/// (`kTankTurretRotSpeed` = Ang16(0x14) = 5 degrees: the manual speed,
/// which the mouse aim of the driver uses in the rebuild).
const TANK_TURRET_ROT_SPEED: f32 = 5.0;
/// The ticks between two shells of the tank gun
/// (`Weapon::tank_main_gun`: `mReloadTimer = 50`).
const TANK_GUN_RELOAD: u8 = 50;
/// The ticks between two drops of a mine or an oil stain: the reload
/// times of the weapon definitions, not ported one by one.
const DROP_RELOAD: u8 = 15;
/// The ticks the armed car bomb counts down before it sets the car off
/// (`mNextDefinitionTimer` 120 of the `car_bomb_132` template: the bomb
/// is a timed bomb, `Object::TriggerCarExplosionIfApplicable` explodes
/// the car when the animation of the attached bomb finishes).
const CAR_BOMB_FUSE_TICKS: u32 = 120;

/// The object model of a dropped mine (`objects::mine_10`).
const MINE_OBJECT_MODEL: u16 = 10;
/// The object model of a dropped oil slick (`objects::animating_oil_8`).
const OIL_OBJECT_MODEL: u16 = 8;

/// The car weapons of a car, in the order of their weapon numbers
/// (15..18): the bomb, the oil stain, the mines, the machine gun.
const CAR_WEAPON_KINDS: [WeaponType; 4] = [
    WeaponType::CarBomb,
    WeaponType::OilStain,
    WeaponType::CarMines,
    WeaponType::CarSmg,
];

/// The slot of a car weapon kind in `ParkedCarSprite::car_weapons`.
fn car_weapon_slot(kind: WeaponType) -> usize {
    kind.index() as usize - WeaponType::CarBomb.index() as usize
}

/// The price of a car weapon (`Car::GetCarWeaponCost_443A50`).
fn car_weapon_cost(kind: WeaponType) -> u32 {
    match kind {
        WeaponType::CarBomb => COST_CAR_BOMB,
        WeaponType::OilStain => COST_OIL_STAIN,
        WeaponType::CarSmg => COST_CAR_SMG,
        WeaponType::CarMines => COST_CAR_MINES,
        _ => 0,
    }
}

/// The shop sound of a purchase (`sound_obj::PlayCarShopEventSound_413C50`):
/// the bank samples 62..67.
fn shop_sound(kind: WeaponType) -> u8 {
    match kind {
        WeaponType::CarMines => 62,
        WeaponType::OilStain => 63,
        WeaponType::CarSmg => 64,
        WeaponType::CarBomb => 65,
        _ => 65,
    }
}

impl MapRenderer {
    /// Touch the car shops with the car of the player
    /// (`Car::HandleShops_443C40`, called on the touch of the shop
    /// object): once per entry, like the touch of the engine.
    pub(super) fn service_shops(&mut self) {
        let Some(car_index) = self.player.as_ref().and_then(|p| p.car_index()) else {
            self.shop_touch = None;
            return;
        };
        let Some(car) = self.parked_cars.get(car_index) else {
            self.shop_touch = None;
            return;
        };
        let (cx, cy, cz, half_w, half_h) = (car.x, car.y, car.z, car.half_w, car.half_h);
        let reach = half_w.max(half_h) + 0.5;
        let touched = self
            .script_objects
            .iter()
            .find(|object| {
                object.model == SHOP_OBJECT_MODEL
                    && (object.z - cz).abs() < 1.0
                    && (object.x - cx).abs() < reach
                    && (object.y - cy).abs() < reach
            })
            .map(|object| (object.x, object.y, object.param));
        match touched {
            Some(key) => {
                if self.shop_touch != Some(key) {
                    self.shop_touch = Some(key);
                    self.handle_shop(car_index, key.2);
                }
            }
            None => {
                self.shop_touch = None;
            }
        }
    }

    /// One shop for the car of the player (`Car::HandleShops_443C40`):
    /// the parameter picks the weapon or the respray.
    fn handle_shop(&mut self, car_index: usize, shop_type: u8) {
        match shop_type {
            SHOP_SMG => self.buy_car_weapon(car_index, WeaponType::CarSmg),
            SHOP_OIL => self.buy_car_weapon(car_index, WeaponType::OilStain),
            SHOP_MINES => self.buy_car_weapon(car_index, WeaponType::CarMines),
            SHOP_BOMB => self.buy_car_weapon(car_index, WeaponType::CarBomb),
            remap => self.respray_or_clean_plates(car_index, remap),
        }
    }

    /// Buy one car weapon for the car (`Car::BuyCarWeapon_4438C0`):
    /// ten clips (the bomb: one), unless the weapon is already full.
    fn buy_car_weapon(&mut self, car_index: usize, kind: WeaponType) {
        let slot = car_weapon_slot(kind);
        // A full weapon is not bought again (the brief "arig").
        if let Some(weapon) = self.parked_cars[car_index].car_weapons[slot] {
            if weapon.ammo() >= weapon.max_ammo_capacity() as u16 * crate::weapons::ROUNDS_PER_CLIP
            {
                self.queue_brief_text("arig", -1);
                return;
            }
        }
        let cost = car_weapon_cost(kind);
        let Some(player) = self.player.as_mut() else {
            return;
        };
        if !player.spend_score(cost) {
            // Cannot afford it (the brief "nspraya" with the cost).
            self.queue_brief_text("nspraya", cost as i32);
            return;
        }
        // `gWeapon_8->add_car_weapon(weapon_kind, ammo_capacity, car)`
        // with the capacity capped at ten clips.
        let clips = (crate::weapons::MAX_AMMO_CAPACITY[kind.index() as usize]).min(10);
        let entry =
            self.parked_cars[car_index].car_weapons[slot].get_or_insert_with(|| Weapon::new(kind));
        entry.add_ammo_capped(clips);
        // The brief of the purchase ("bdone" with the cost) and the
        // weapon is selected at once (`add_car_weapon` calls
        // `SetWeapon` on the driver player).
        self.queue_brief_text("bdone", cost as i32);
        self.selected_car_weapon = Some(kind);
        self.shop_sounds.push(shop_sound(kind));
    }

    /// Respray the car or change only its plates
    /// (`Car::ResprayOrCleanPlates_443BD0`): a shop whose remap is the
    /// car's own colour (or the plates shop) only cleans the plates.
    fn respray_or_clean_plates(&mut self, car_index: usize, remap: u8) {
        if !self.allow_respray(car_index) {
            return;
        }
        let car = &self.parked_cars[car_index];
        let has_remaps = self
            .car_info_of(car.model as u8)
            .is_some_and(|info| !info.remaps.is_empty());
        if remap == SHOP_PLATES || !has_remaps || car.remap == remap {
            self.respray_or_change_plates(car_index, SHOP_PLATES);
        } else {
            self.respray_or_change_plates(car_index, remap);
        }
    }

    /// `Car::AllowResprayOrPlates_443...` (reG2 `Source/Car.cpp:2176`):
    /// no trains, no emergency vehicles, no FBI cars, no army models.
    ///
    /// **A rebuild simplification**: the gang icon of the engine is not
    /// checked (the rebuild has no gang-attached car sprites).
    fn allow_respray(&self, car_index: usize) -> bool {
        let Some(car) = self.parked_cars.get(car_index) else {
            return false;
        };
        !crate::cars::models::is_train_model(car.model)
            && !self
                .car_info_of(car.model as u8)
                .is_some_and(|info| info.is_emergency())
            && car.model != crate::cars::models::EDSELFBI
            && car.model != crate::cars::models::TANK
            && car.model != crate::cars::models::GUNJEEP
    }

    /// Pay for the respray or the plate change
    /// (`Car::ResprayOrChangePlates_443AE0`): repaint (unless plates
    /// only), repair all damage and clear the wanted points.
    fn respray_or_change_plates(&mut self, car_index: usize, remap: u8) {
        let Some(player) = self.player.as_mut() else {
            return;
        };
        if !player.spend_score(COST_RESPRAY) {
            // Cannot afford it (the brief "nspraya" with the cost).
            self.queue_brief_text("nspraya", COST_RESPRAY as i32);
            return;
        }
        // The brief of the service ("sdone" for the respray, "cdone"
        // for the plates only, both with the cost).
        if remap != SHOP_PLATES {
            self.queue_brief_text("sdone", COST_RESPRAY as i32);
            self.parked_cars[car_index].remap = remap;
            // A respray takes the gang icon off the car
            // (`Car::ResprayOrChangePlates_443AE0`: `ClearGangIconSprite`).
            self.parked_cars[car_index].gang_icon = None;
            self.shop_sounds.push(67);
        } else {
            self.queue_brief_text("cdone", COST_RESPRAY as i32);
            self.shop_sounds.push(66);
        }
        self.repair_car(car_index);
        self.wanted_points = 0;
        self.wanted_level = 0;
        self.wanted_cooldown = 0;
    }

    /// Cycle the selected car weapon (`Player::SelectNextOrPrevWeapon_5649D0`
    /// on a car weapon): through the weapons the car carries and the
    /// empty hands.
    pub(super) fn cycle_car_weapon(&mut self, next: bool) {
        let Some(car_index) = self.player.as_ref().and_then(|p| p.car_index()) else {
            return;
        };
        if self.parked_cars.get(car_index).is_none() {
            return;
        }
        // The tank gun is the only car weapon of a tank: nothing to cycle.
        if self.parked_cars[car_index].model == crate::cars::models::TANK {
            self.selected_car_weapon = Some(WeaponType::TankMainGun);
            return;
        }
        let owned: Vec<Option<WeaponType>> = CAR_WEAPON_KINDS
            .iter()
            .map(|&kind| {
                let slot = car_weapon_slot(kind);
                let car = &self.parked_cars[car_index];
                let usable = car.car_weapons[slot].is_some_and(|w| w.has_ammo())
                    || (kind == WeaponType::CarBomb && car.bomb_armed);
                usable.then_some(kind)
            })
            .collect();
        let current = self.selected_car_weapon;
        let position = |kind: Option<WeaponType>| match kind {
            None => -1i32,
            Some(kind) => CAR_WEAPON_KINDS
                .iter()
                .position(|&k| k == kind)
                .map(|i| i as i32)
                .unwrap_or(-1),
        };
        let mut pos = position(current);
        loop {
            pos = if next {
                if pos >= 3 {
                    -1
                } else {
                    pos + 1
                }
            } else if pos <= -1 {
                3
            } else {
                pos - 1
            };
            if pos == -1 {
                self.selected_car_weapon = None;
                return;
            }
            if let Some(kind) = owned[pos as usize] {
                self.selected_car_weapon = Some(kind);
                return;
            }
        }
    }

    /// The car weapon the player has selected on the car he drives and
    /// its slot, when he carries one with ammo (or the armed bomb).
    fn selected_car_weapon_of(&self, car_index: usize) -> Option<(WeaponType, usize)> {
        let kind = self.selected_car_weapon?;
        let slot = car_weapon_slot(kind);
        let car = self.parked_cars.get(car_index)?;
        let usable = car.car_weapons[slot].is_some_and(|w| w.has_ammo())
            || (kind == WeaponType::CarBomb && car.bomb_armed);
        usable.then_some((kind, slot))
    }

    /// Give a tank its cannon, flags and gun (`Car::SetupCar` for the
    /// tank model and `Car::PutTankCannonOnRoof_440B10`): the cannon
    /// sprite on the roof, bulletproof and flameproof with no collision
    /// damage, and the tank main gun with its twenty clips.  Runs once
    /// per tank, lazily on the
    /// first tick it is seen - a style file without the cannon sprite
    /// retries next tick.
    pub(super) fn ensure_tank_cannon(&mut self, index: usize) {
        if self
            .parked_cars
            .get(index)
            .is_none_or(|car| car.model != crate::cars::models::TANK || car.turret.is_some())
        {
            return;
        }
        if let Some(sprite) = self
            .code_object_sprites(TANK_CANNON_MODEL)
            .into_iter()
            .next()
        {
            self.parked_cars[index].turret = Some(crate::renderer::traffic::AttachedSprite {
                sprite,
                texture: None,
            });
        }
        use crate::cars::damage::car_flag;
        let car = &mut self.parked_cars[index];
        car.flags |= car_flag::BULLETPROOF | car_flag::FLAMEPROOF | car_flag::NO_COLLISION_DAMAGE;
        let slot = car_weapon_slot(WeaponType::TankMainGun);
        if car.car_weapons[slot].is_none() {
            // `add_car_weapon(tank_main_gun, 20, car)`: twenty clips.
            let mut weapon = Weapon::new(WeaponType::TankMainGun);
            weapon.add_ammo_capped(20);
            car.car_weapons[slot] = Some(weapon);
        }
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.car_index() == Some(index))
        {
            self.selected_car_weapon = Some(WeaponType::TankMainGun);
        }
    }

    /// Set up the cannon of every tank in the world that has none yet
    /// (called once per logic tick from `tick_world`).
    pub(super) fn service_tank_cannons(&mut self) {
        let tanks: Vec<usize> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter(|(_, car)| car.model == crate::cars::models::TANK && car.turret.is_none())
            .map(|(index, _)| index)
            .collect();
        for index in tanks {
            self.ensure_tank_cannon(index);
        }
    }

    /// Turn the turret of a tank toward a world aim angle
    /// (`Car::RotateRoofObjectTowardTarget_440C10`): at most
    /// [`TANK_TURRET_ROT_SPEED`] degrees this tick.  True when the turret
    /// is on the aim (within one step, the offset settles onto it).
    fn rotate_turret_toward(&mut self, index: usize, aim: f32) -> bool {
        let car = &mut self.parked_cars[index];
        let target_offset = super::mesh::angle_difference(aim, car.rotation);
        let delta = super::mesh::angle_difference(target_offset, car.turret_offset);
        if delta.abs() <= TANK_TURRET_ROT_SPEED {
            car.turret_offset = target_offset.rem_euclid(360.0);
            true
        } else {
            car.turret_offset =
                (car.turret_offset + delta.signum() * TANK_TURRET_ROT_SPEED).rem_euclid(360.0);
            false
        }
    }

    /// The world angle of the cannon of a tank: the heading of the car
    /// plus the turn of the turret (`mSprite->mRotation` of the attached
    /// cannon).
    pub(super) fn tank_turret_angle(&self, index: usize) -> f32 {
        let car = &self.parked_cars[index];
        (car.rotation + car.turret_offset).rem_euclid(360.0)
    }

    /// Service the tank gun of the car of the player: the turret turns
    /// toward the mouse aim, and while the attack button is held and the
    /// turret is on the aim the cannon fires its shell
    /// (`Weapon::tank_main_gun_5E...` - a rocket bullet from the muzzle,
    /// with the blast of the rocket on its hit).
    fn service_tank_gun(&mut self, car_index: usize) {
        self.ensure_tank_cannon(car_index);
        let Some(aim) = self.player_aim else {
            return;
        };
        let aligned = self.rotate_turret_toward(car_index, aim);
        let attacking = self.player.as_ref().is_some_and(|p| p.attacking);
        if !attacking || !aligned {
            return;
        }
        let slot = car_weapon_slot(WeaponType::TankMainGun);
        let ready = self.parked_cars[car_index].car_weapons[slot]
            .as_ref()
            .is_some_and(|weapon| weapon.reload_timer() == 0 && weapon.has_ammo());
        if !ready {
            return;
        }
        self.fire_tank_gun(car_index, slot);
    }

    /// Fire the tank gun (`Weapon::tank_main_gun`): a rocket bullet from
    /// the muzzle of the cannon - the barrel length ahead of the centre
    /// along the turret angle, a little forward of the centre along the
    /// heading (`sTankCannonLength`, `kFpOneEighth`) - with the reload
    /// of 50 ticks and a round of ammo for the shell.
    fn fire_tank_gun(&mut self, car_index: usize, slot: usize) {
        let (x, y, z, rotation) = {
            let car = &self.parked_cars[car_index];
            (car.x, car.y, car.z, car.rotation)
        };
        let turret_angle = self.tank_turret_angle(car_index);
        let (sin, cos) = turret_angle.to_radians().sin_cos();
        let (fsin, fcos) = rotation.to_radians().sin_cos();
        let bx = x + fsin * TANK_CANNON_OFFSET_Y + sin * TANK_CANNON_LENGTH;
        let by = y + fcos * TANK_CANNON_OFFSET_Y + cos * TANK_CANNON_LENGTH;
        self.spawn_bullet_owned(
            &crate::weapons::Shot {
                model: crate::weapons::bullet::ROCKET,
                angle: turret_angle,
                muzzle: 0.0,
            },
            bx,
            by,
            z,
            true,
        );
        if let Some(weapon) = self.parked_cars[car_index].car_weapons[slot].as_mut() {
            weapon.decrement_round();
            weapon.set_reload_timer(TANK_GUN_RELOAD);
        }
        self.weapon_sounds
            .push(WeaponSound::Fire(WeaponType::TankMainGun));
        self.add_threat(x, y, crate::renderer::threats::bullet_threat_voice(128));
    }

    /// Fire the selected car weapon while the attack button is held
    /// (`Ped::ManageWeapon_46F390` on a car weapon): the machine gun
    /// shoots, the mines and the oil stain drop, the bomb is armed
    /// and set off.  The reload timers count down every tick.
    pub(super) fn service_car_weapons(&mut self, map: &GmpMap) {
        let Some(car_index) = self.player.as_ref().and_then(|p| p.car_index()) else {
            return;
        };
        // The car of the player is gone from the world (the test that
        // seats the player in a car that is not there): no car weapon.
        if self.parked_cars.get(car_index).is_none() {
            return;
        }
        // The reload timers of the weapons of this car count down.
        for slot in self.parked_cars[car_index].car_weapons.iter_mut() {
            if let Some(weapon) = slot.as_mut() {
                let timer = weapon.reload_timer();
                if timer > 0 {
                    weapon.set_reload_timer(timer - 1);
                }
            }
        }
        // The tank gun is not a bought car weapon: it is the car's own
        // weapon (`add_car_weapon(tank_main_gun, 20)` at the spawn of the
        // tank), aimed with the mouse like the guns on foot.  Its turret
        // turns toward the aim every tick, aligned or not, and the shell
        // goes off only once the turret has come onto the aim
        // (`RotateRoofObjectTowardTarget_440C10`).
        if self.parked_cars[car_index].model == crate::cars::models::TANK {
            self.service_tank_gun(car_index);
            return;
        }
        let attacking = self.player.as_ref().is_some_and(|p| p.attacking);
        if !attacking {
            return;
        }
        let Some((kind, slot)) = self.selected_car_weapon_of(car_index) else {
            return;
        };
        if self.parked_cars[car_index].car_weapons[slot].is_some_and(|w| w.reload_timer() > 0) {
            return;
        }
        match kind {
            WeaponType::CarSmg => self.fire_car_smg(car_index, slot),
            WeaponType::CarMines => self.drop_from_car(car_index, slot, true, map),
            WeaponType::OilStain => self.drop_from_car(car_index, slot, false, map),
            WeaponType::CarBomb => self.fire_car_bomb(car_index, slot),
            _ => {}
        }
    }

    /// The armed car bombs count their fuses down - on **every** car of
    /// the world, whether the player drives it or not: the engine
    /// services `mExploderTimer` in `Car::Update`
    /// (`Source/Car.cpp:6575`), and the car goes off when the fuse of
    /// the attached bomb runs out (`Object::
    /// TriggerCarExplosionIfApplicable`).  Arming a bomb and stepping
    /// out leaves the car to explode on its own.
    pub(super) fn service_car_bombs(&mut self) {
        for index in 0..self.parked_cars.len() {
            if !self.parked_cars[index].bomb_armed {
                continue;
            }
            if self.parked_cars[index].bomb_timer > 0 {
                self.parked_cars[index].bomb_timer -= 1;
            }
            if self.parked_cars[index].bomb_timer == 0 {
                self.parked_cars[index].bomb_armed = false;
                // The car bomb is the large explosion
                // (`Car::FireCarBomb` → `TriggerExplosion` with
                // `explosion_type::large_20`), credited to the driver at
                // the detonation - the player only while he still drives
                // the car.
                let by_player = self
                    .player
                    .as_ref()
                    .is_some_and(|player| player.car_index() == Some(index));
                self.explode_car_with_blast(index, LARGE_BLAST_RADIUS, by_player);
            }
        }
    }

    /// The machine gun of the car (`Weapon::car_smg_5E2940`): two
    /// bullets from the front corners along the heading, one round of
    /// ammo for the volley.
    fn fire_car_smg(&mut self, car_index: usize, slot: usize) {
        let car = &self.parked_cars[car_index];
        let (x, y, z, angle, half_w, half_h) =
            (car.x, car.y, car.z, car.rotation, car.half_w, car.half_h);
        let (sin, cos) = angle.to_radians().sin_cos();
        // The gun offsets of the engine: a little inside the front
        // corners (`kFpMinusThreeSixtyFourths + width / 2`,
        // `kFpOne64th + height / 2`).
        let side = half_w - 3.0 / 64.0;
        let forward = half_h + 1.0 / 64.0;
        for lateral in [side, -side] {
            // Local (lateral, forward) turned by the heading: the
            // forward unit is (sin, cos), the side unit (cos, -sin).
            let bx = x + cos * lateral + sin * forward;
            let by = y - sin * lateral + cos * forward;
            self.spawn_bullet_owned(
                &crate::weapons::Shot {
                    model: crate::weapons::bullet::MACHINE_GUN,
                    angle,
                    muzzle: 0.0,
                },
                bx,
                by,
                z,
                true,
            );
        }
        if let Some(weapon) = self.parked_cars[car_index].car_weapons[slot].as_mut() {
            weapon.decrement_round();
            weapon.set_reload_timer(CAR_SMG_RELOAD);
        }
        self.weapon_sounds
            .push(WeaponSound::Fire(WeaponType::CarSmg));
        self.add_threat(x, y, crate::renderer::threats::bullet_threat_voice(254));
    }

    /// Drop a mine or an oil slick behind the car
    /// (`Weapon::car_mine_5E2550`, `Weapon::oil_stain_5E1E80`): behind
    /// the rear bumper, on the ground there; the oil alternates sides
    /// by the parity of the clips.
    fn drop_from_car(&mut self, car_index: usize, slot: usize, mine: bool, map: &GmpMap) {
        let car = &self.parked_cars[car_index];
        let (x, y, z, angle, half_h) = (car.x, car.y, car.z, car.rotation, car.half_h);
        let (sin, cos) = angle.to_radians().sin_cos();
        // Behind the car: the mine a hair further than the slick.
        let behind = if mine {
            half_h + 9.0 / 32.0 + 1.0 / 64.0
        } else {
            half_h + 3.0 / 16.0
        };
        let lateral = if mine {
            0.0
        } else {
            let clips = self.parked_cars[car_index].car_weapons[slot]
                .map(|w| w.clips())
                .unwrap_or(0);
            if !clips.is_multiple_of(2) {
                -5.0 / 32.0
            } else {
                5.0 / 32.0
            }
        };
        let px = x - sin * behind + cos * lateral;
        let py = y - cos * behind - sin * lateral;
        // `CanPlaceOilOrMine`: the ground in the band of the car.
        let ground = map.ground_z_below(px, py, z + 0.5);
        if ground <= 0.0 || ground > z + 0.5 {
            return;
        }
        let (kind, model) = if mine {
            (DroppedKind::Mine, MINE_OBJECT_MODEL)
        } else {
            (DroppedKind::Oil, OIL_OBJECT_MODEL)
        };
        self.spawn_dropped(kind, model, px, py, ground, angle);
        if let Some(weapon) = self.parked_cars[car_index].car_weapons[slot].as_mut() {
            weapon.decrement_ammo();
            weapon.set_reload_timer(DROP_RELOAD);
        }
    }

    /// Arm the car bomb (`Weapon::car_bomb_5E...`,
    /// `Car::FireCarBomb_441...`): the bomb is attached to the car and
    /// is a **timed** bomb - it counts [`CAR_BOMB_FUSE_TICKS`] down and
    /// sets the car off when the fuse runs out; there is no manual
    /// detonation in the engine.  Arming it spends one clip of the
    /// weapon.
    fn fire_car_bomb(&mut self, car_index: usize, slot: usize) {
        if self.parked_cars[car_index].bomb_armed {
            // The bomb is already ticking; it goes off on its own.
            return;
        }
        if let Some(weapon) = self.parked_cars[car_index].car_weapons[slot].as_mut() {
            if !weapon.has_ammo() {
                return;
            }
            // One clip: the bomb is a single device.
            weapon.decrement_ammo();
        }
        let car = &mut self.parked_cars[car_index];
        car.bomb_armed = true;
        car.bomb_timer = CAR_BOMB_FUSE_TICKS;
        self.weapon_sounds
            .push(WeaponSound::Fire(WeaponType::CarBomb));
    }

    /// Service the dropped mines and oil slicks: a mine goes off on
    /// the car or ped that touches it, an oil slick spins out every
    /// car that drives over it (`CarPhysics::SpinOutOnOil_559C30`).
    pub(super) fn service_dropped(&mut self, _map: &GmpMap) {
        // The oil slicks animate.
        for object in &mut self.dropped {
            if object.kind == DroppedKind::Oil && object.sprites.len() > 1 {
                object.frame_counter += 1;
                if object.frame_counter > object.frame_max {
                    object.frame_counter = 0;
                    object.frame = (object.frame + 1) % object.sprites.len();
                }
            }
        }
        // The oil slicks spin the cars over them out.
        let oils: Vec<(f32, f32, f32)> = self
            .dropped
            .iter()
            .filter(|o| o.kind == DroppedKind::Oil)
            .map(|o| (o.x, o.y, o.z))
            .collect();
        if !oils.is_empty() {
            for index in 0..self.parked_cars.len() {
                let car = &self.parked_cars[index];
                // The contact of the car with the slick: the slick is
                // small, and the car that dropped it leaves it behind -
                // the box of the car with a hair of margin.
                let over = oils.iter().any(|&(ox, oy, oz)| {
                    (car.z - oz).abs() < 1.0
                        && (car.x - ox).abs() < car.half_w + 0.15
                        && (car.y - oy).abs() < car.half_h + 0.15
                });
                if !over {
                    continue;
                }
                let fresh = self.parked_cars[index]
                    .physics
                    .as_ref()
                    .is_some_and(|p| p.oil_spin_timer == 0);
                if fresh {
                    let dir = if self.ped_rng.int(2) > 0 { 1 } else { 2 };
                    if let Some(physics) = self.parked_cars[index].physics.as_mut() {
                        if physics.oil_spin_dir == 0 {
                            physics.oil_spin_dir = dir;
                        }
                        physics.oil_spin_timer = 30;
                    }
                    self.damage_car_hit(index, 30, None);
                }
            }
        }
        // The mines go off on what touches them.
        let mut detonations: Vec<(f32, f32, f32)> = Vec::new();
        let mut kept: Vec<DroppedObject> = Vec::new();
        for object in self.dropped.drain(..) {
            if object.kind != DroppedKind::Mine {
                kept.push(object);
                continue;
            }
            // The mine is small: the box of the car with a hair of
            // margin.  The car that dropped it leaves it behind and does
            // not touch it again unless it drives back over it.
            let touched = self.parked_cars.iter().any(|car| {
                (car.z - object.z).abs() < 1.0
                    && (car.x - object.x).abs() < car.half_w + 0.15
                    && (car.y - object.y).abs() < car.half_h + 0.15
            }) || self.peds.iter().any(|ped| {
                (ped.z - object.z).abs() < 1.0
                    && ped.health > 0
                    && ped.dead_timer == 0
                    && (ped.x - object.x).powi(2) + (ped.y - object.y).powi(2) < 0.45f32.powi(2)
            }) || self.player.as_ref().is_some_and(|player| {
                !player.is_dead()
                    && player.car_index().is_none()
                    && (player.z - object.z).abs() < 1.0
                    && (player.x - object.x).powi(2) + (player.y - object.y).powi(2)
                        < 0.45f32.powi(2)
            });
            if touched {
                detonations.push((object.x, object.y, object.z));
            } else {
                kept.push(object);
            }
        }
        self.dropped = kept;
        for (x, y, z) in detonations {
            self.spawn_explosion(x, y, z);
            // The engine's mine (`Car::HandleCarHitByObject` case
            // `mine_10`, `Char::HandlePedObjectHit`): the car that touches
            // it takes the direct 32000 (unless rocketproof) - destroyed,
            // its own item blast follows at the car; surviving, it gets
            // the small explosion (`small_18`) at the mine.  A ped that
            // touches it gets the small explosion at himself.  The
            // dropped mines are the player's, so the blast credits him
            // (`SetDamageOwner` at the drop).
            let mut destroyed_any = false;
            let mut small_blast = false;
            for index in 0..self.parked_cars.len() {
                let car = &self.parked_cars[index];
                let touches = (car.z - z).abs() < 1.0
                    && (car.x - x).abs() < car.half_w + 0.15
                    && (car.y - y).abs() < car.half_h + 0.15;
                if !touches {
                    continue;
                }
                if car.flags & crate::cars::damage::car_flag::ROCKETPROOF != 0 {
                    small_blast = true;
                    continue;
                }
                self.damage_car_hit_by_player(index, 32000, Some((x, y)), true);
                if self.parked_cars[index].damage.is_destroyed() {
                    destroyed_any = true;
                } else {
                    small_blast = true;
                }
            }
            // A ped (or the player on foot) on the mine: the small
            // explosion at the ped.
            let ped_touches = self.peds.iter().any(|ped| {
                (ped.z - z).abs() < 1.0
                    && ped.health > 0
                    && ped.dead_timer == 0
                    && (ped.x - x).powi(2) + (ped.y - y).powi(2) < 0.45f32.powi(2)
            }) || self.player.as_ref().is_some_and(|player| {
                !player.is_dead()
                    && player.car_index().is_none()
                    && (player.z - z).abs() < 1.0
                    && (player.x - x).powi(2) + (player.y - y).powi(2) < 0.45f32.powi(2)
            });
            if ped_touches {
                small_blast = true;
            }
            if small_blast && !destroyed_any {
                self.spawn_blast(x, y, z, super::combat::SMALL_BLAST_RADIUS, true);
            }
        }
    }
}
