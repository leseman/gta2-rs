//! The weapons (the engine's `Weapon`, `WeaponManager` and the player's
//! weapon slots).
//!
//! The engine keeps one `Weapon` object per weapon type for the player
//! (`Player::field_718_weapons`), each with its own amount of ammo, and the
//! weapon that is currently in the hands (`Player::field_788_curr_weapon_idx`,
//! -1 = unarmed).  The ammo is counted in rounds, but ten rounds make a
//! *clip*: the HUD shows the number of clips (`Weapon::get_ammo_4A4FB0`) and
//! every shot takes one clip away (`Weapon::decrement_ammo_4CCA30`).

/// The models of the bullets (`objects::` in `enums.hpp`).
pub mod bullet {
    /// `objects::rocket_bullet_128`.
    pub const ROCKET: u16 = 128;
    /// `objects::invisible_bullet_154` - the clone of the machine gun bullet.
    pub const INVISIBLE: u16 = 154;
    /// `objects::invisible_rocket_159`.
    pub const INVISIBLE_ROCKET: u16 = 159;
    /// `objects::shotgun_bullet_192`.
    pub const SHOTGUN: u16 = 192;
    /// `objects::invisible_shotgun_bullet_193`.
    pub const INVISIBLE_SHOTGUN: u16 = 193;
    /// `objects::flamethrower_bullet_195`.
    pub const FLAMETHROWER: u16 = 195;
    /// `objects::fire_truck_gun_bullet_199`.
    pub const FIRE_TRUCK_GUN: u16 = 199;
    /// `objects::moving_molotov_138` - the thrown molotov.
    pub const MOVING_MOLOTOV: u16 = 138;
    /// `objects::grenade_obj_183` - the thrown grenade.
    pub const GRENADE: u16 = 183;
    /// `objects::machine_gun_bullet_254`.
    pub const MACHINE_GUN: u16 = 254;
    /// `objects::pistol_bullet_265` - the clone of the machine gun bullet.
    pub const PISTOL: u16 = 265;
}

/// The angles of the shotgun's pellets, in degrees (`kAng12_706D5E` = 12°,
/// `kAng24_706D5C` = 24°).
const SHOTGUN_SPREAD: [f32; 5] = [-24.0, -12.0, 0.0, 12.0, 24.0];
/// The angles of the dual pistol's two bullets (± 12°).
const DUAL_PISTOL_SPREAD: [f32; 2] = [-12.0, 12.0];

/// How a weapon fires (`Weapon::pull_trigger_5E3670`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Firing {
    /// The weapon shoots bullets.
    Bullets {
        /// The object model of the bullet the weapon shoots.
        model: u16,
        /// The directions of the shots, relative to the ped's facing, in
        /// degrees.
        spread: &'static [f32],
        /// How far in front of the ped the bullet leaves, in tiles.
        ///
        /// The pistol throws its bullet a quarter of a tile ahead of the
        /// ped (`kFP16Quarter_706CF4`), the machine gun a whole tile
        /// (`kFpPoint1_706CF0`).
        muzzle: f32,
        /// The ticks between two shots (`Weapon::field_2_reload_timer`).
        reload: u8,
        /// Does a shot cost a round instead of a clip?
        ///
        /// The automatics take a single round (`Weapon::DecreaseAmmo_4CCA60`),
        /// the others a whole clip (`Weapon::decrement_ammo_4CCA30`).
        round_per_shot: bool,
    },
    /// The weapon beams (`Weapon::shocker_5E06B0`).
    ///
    /// The electro gun does not shoot a bullet and does not use any ammo:
    /// it shocks the peds around the player.
    Beam,
    /// The weapon is thrown (`Weapon::throwable_5DDFC0`).
    Thrown {
        /// The object model of the projectile.
        model: u16,
        /// Is it the grenade?  The grenade has a fuse, the molotov burns
        /// where it lands.
        grenade: bool,
    },
}

impl WeaponType {
    /// How the weapon fires, if it fires at all.
    ///
    /// The weapons of the vehicles and the ones the rebuild does not shoot
    /// with yet have no entry.
    pub fn firing(self) -> Option<Firing> {
        Some(match self {
            // `Weapon::pistol_5DD860`: one bullet, 20 ticks between the
            // shots, a clip per shot.
            Self::Pistol => Firing::Bullets {
                model: bullet::PISTOL,
                spread: &[0.0],
                muzzle: 0.25,
                reload: 20,
                round_per_shot: false,
            },
            // `Weapon::smg_5DDD20`: one bullet every third tick, a round per
            // shot.
            Self::Smg | Self::SilencedSmg => Firing::Bullets {
                model: bullet::MACHINE_GUN,
                spread: &[0.0],
                muzzle: 1.0,
                reload: 2,
                round_per_shot: true,
            },
            // `Weapon::shotgun_5DD290`: five pellets, 40 ticks between the
            // shots, a clip per shot.
            Self::Shotgun => Firing::Bullets {
                model: bullet::SHOTGUN,
                spread: &SHOTGUN_SPREAD,
                muzzle: 0.25,
                reload: 40,
                round_per_shot: false,
            },
            // `Weapon::dual_pistol_5DDA70`: two bullets, 10 ticks between
            // the shots, a clip per shot.
            Self::DualPistol => Firing::Bullets {
                model: bullet::PISTOL,
                spread: &DUAL_PISTOL_SPREAD,
                muzzle: 0.25,
                reload: 10,
                round_per_shot: false,
            },
            // `Weapon::rocket_5E3850`: one rocket, 50 ticks between the
            // shots, a clip per shot.
            Self::Rocket => Firing::Bullets {
                model: bullet::ROCKET,
                spread: &[0.0],
                muzzle: 0.0,
                reload: 50,
                round_per_shot: false,
            },
            // `Weapon::flamethrower_5DD0F0`: the flame is a bullet of its
            // own, a round per shot.
            Self::Flamethrower => Firing::Bullets {
                model: bullet::FLAMETHROWER,
                spread: &[0.0],
                muzzle: 0.25,
                reload: 1,
                round_per_shot: true,
            },
            // `Weapon::shocker_5E06B0`: the electro gun beams at the peds
            // around the player and uses no ammo.
            Self::ElectroGun => Firing::Beam,
            // `Weapon::throwable_5DDFC0`: the molotov and the grenade are
            // thrown.
            Self::Molotov => Firing::Thrown {
                model: bullet::MOVING_MOLOTOV,
                grenade: false,
            },
            Self::Grenade => Firing::Thrown {
                model: bullet::GRENADE,
                grenade: true,
            },
            _ => return None,
        })
    }
}

/// The charge of a throw at which the grenade explodes in the hand.
///
/// `Weapon::pull_trigger_5E3670`: the grenade explodes when the player
/// holds it for 96 ticks.
pub const GRENADE_MAX_CHARGE: i32 = 96;

/// The charge at which a throwable detonates in the hand.
///
/// The engine explodes the grenade in the hand when the player holds it for
/// 96 ticks - three seconds and a bit.  The rebuild uses 120 ticks (four
/// seconds) and does it for the molotov as well.
pub const THROW_IN_HAND_CHARGE: i32 = 120;

/// The furthest a throw can go, in tiles (blocks).
///
/// The engine throws much further - its speed is a `Fix16` of about one
/// tile per tick - but the rebuild limits the throws to four blocks.
pub const MAX_THROW_DISTANCE: f32 = 4.0;

/// The number of ticks a thrown object flies before it hits the ground.
///
/// The object leaves the hand half a tile above the feet and falls with the
/// gravity of a tile every 512 ticks.
pub const THROW_FLIGHT_TICKS: f32 = 22.0;

/// The speed of the strongest throw, in tiles per tick.
const MAX_THROW_SPEED: f32 = MAX_THROW_DISTANCE / THROW_FLIGHT_TICKS;

/// The strength of a throw (`Player::GetThrowStrength_4CCAD0`).
///
/// The strength is the number of ticks the button was held, at most 60.
pub fn throw_strength(charge: i32) -> i32 {
    charge.min(60)
}

/// The speed of a thrown projectile, in tiles per tick
/// (`Weapon::throwable_5DDFC0`).
///
/// The grenade is thrown a little faster than the molotov.  The speed of
/// the engine is scaled, so that the strongest throw reaches the maximum
/// distance of four blocks.
pub fn throw_speed(grenade: bool, strength: i32) -> f32 {
    let factor = strength as f32 / 60.0;
    // The formula of the engine: the speed of the grenade is a little
    // bigger than the one of the molotov.
    let engine_speed = if grenade {
        0.01 + factor * 1.02
    } else {
        0.02 + factor
    };
    // The strongest grenade throw is the fastest one of the engine
    // (1.03); the speed is scaled with it.
    engine_speed / 1.03 * MAX_THROW_SPEED
}

/// The fuse of a thrown grenade (`Weapon::throwable_5DDFC0`).
///
/// The longer the player holds the grenade, the shorter its fuse: the
/// timer counts `(96 - charge) / 8` steps in the engine.  The rebuild
/// counts the steps from the charge at which the throwable detonates in
/// the hand, so that a grenade that is thrown late still has a fuse.
pub fn throw_fuse(charge: i32) -> i32 {
    (THROW_IN_HAND_CHARGE - charge) / 8
}

/// One shot of a weapon.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shot {
    /// The object model of the bullet (`objects::`).
    pub model: u16,
    /// The direction of the shot, in degrees (the engine's `Ang16` / 4,
    /// 0 = south).
    pub angle: f32,
    /// How far in front of the ped the bullet leaves, in tiles.
    pub muzzle: f32,
}

/// The weapon types (`weapon_type` in `enums.hpp`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum WeaponType {
    /// `weapon_type::pistol`.
    Pistol = 0,
    /// `weapon_type::smg` - the machine gun.
    Smg = 1,
    /// `weapon_type::rocket` - the rocket launcher.
    Rocket = 2,
    /// `weapon_type::shocker` - the electro gun.
    ///
    /// The engine calls it the shocker, the game calls it the electro gun
    /// (the text of the GXT and the icon in the HUD, the user sprite 88).
    ElectroGun = 3,
    /// `weapon_type::molotov` - the molotov cocktail.
    Molotov = 4,
    /// `weapon_type::grenade`.
    Grenade = 5,
    /// `weapon_type::shotgun`.
    Shotgun = 6,
    /// The weapon type 7 was the electro baton
    /// (`weapon_type::electro_batton`) - a legacy weapon the game never
    /// used: no level places its pickup (the model 207) and the game
    /// never hands it out.  It is gone from the rebuild; the weapons
    /// after it keep their engine number, so the number 7 is a hole.
    ///
    /// `weapon_type::flamethrower`.
    Flamethrower = 8,
    /// `weapon_type::silence_smg` - the silenced machine gun.
    SilencedSmg = 9,
    /// `weapon_type::dual_pistol`.
    DualPistol = 10,
    /// `weapon_type::weapon_11` - the engine gives it no name.
    Weapon11 = 11,
    /// `weapon_type::weapon_12` - the engine gives it no name.
    Weapon12 = 12,
    /// `weapon_type::weapon_13` - the engine gives it no name.
    Weapon13 = 13,
    /// `weapon_type::weapon_14` - the engine gives it no name.
    Weapon14 = 14,
    /// `weapon_type::car_bomb`.
    CarBomb = 15,
    /// `weapon_type::oil_stain`.
    OilStain = 16,
    /// `weapon_type::car_mines`.
    CarMines = 17,
    /// `weapon_type::car_smg`.
    CarSmg = 18,
    /// `weapon_type::tank_main_gun`.
    TankMainGun = 19,
    /// `weapon_type::fire_truck_gun`.
    FireTruckGun = 20,
    /// `weapon_type::fire_truck_flamethrower`.
    FireTruckFlamethrower = 21,
    /// `weapon_type::army_gun_jeep`.
    ArmyGunJeep = 22,
    /// `weapon_type::weapon_0x17` - the engine gives it no name.
    Weapon23 = 23,
}

impl WeaponType {
    /// The weapon type of an index, if there is one.
    pub fn from_index(index: u8) -> Option<Self> {
        Some(match index {
            0 => Self::Pistol,
            1 => Self::Smg,
            2 => Self::Rocket,
            3 => Self::ElectroGun,
            4 => Self::Molotov,
            5 => Self::Grenade,
            6 => Self::Shotgun,
            8 => Self::Flamethrower,
            9 => Self::SilencedSmg,
            10 => Self::DualPistol,
            11 => Self::Weapon11,
            12 => Self::Weapon12,
            13 => Self::Weapon13,
            14 => Self::Weapon14,
            15 => Self::CarBomb,
            16 => Self::OilStain,
            17 => Self::CarMines,
            18 => Self::CarSmg,
            19 => Self::TankMainGun,
            20 => Self::FireTruckGun,
            21 => Self::FireTruckFlamethrower,
            22 => Self::ArmyGunJeep,
            23 => Self::Weapon23,
            _ => return None,
        })
    }

    /// The index of the weapon type.
    pub fn index(self) -> u8 {
        self as u8
    }

    /// The name of the weapon type.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pistol => "Pistol",
            Self::Smg => "Machine Gun",
            Self::Rocket => "Rocket Launcher",
            Self::ElectroGun => "Electro Gun",
            Self::Molotov => "Molotov",
            Self::Grenade => "Grenade",
            Self::Shotgun => "Shotgun",
            Self::Flamethrower => "Flamethrower",
            Self::SilencedSmg => "Silenced Machine Gun",
            Self::DualPistol => "Dual Pistol",
            Self::Weapon11 => "Weapon",
            Self::Weapon12 => "Weapon",
            Self::Weapon13 => "Weapon",
            Self::Weapon14 => "Weapon",
            Self::CarBomb => "Car Bomb",
            Self::OilStain => "Oil Stain",
            Self::CarMines => "Car Mines",
            Self::CarSmg => "Car Machine Gun",
            Self::TankMainGun => "Tank Gun",
            Self::FireTruckGun => "Fire Truck Gun",
            Self::FireTruckFlamethrower => "Fire Truck Flamethrower",
            Self::ArmyGunJeep => "Army Gun Jeep",
            Self::Weapon23 => "Weapon",
        }
    }

    /// Is it a weapon of a car (`WeaponManager::is_car_weapon_433820`)?
    ///
    /// The car weapons are the ones from `car_bomb` (15) on; the ped can
    /// only carry the first fifteen.
    pub fn is_car_weapon(self) -> bool {
        self.index() >= Self::CarBomb.index()
    }

    /// The HUD sprite of the weapon.
    ///
    /// `Hud_PlayerStats::DrawAmmo_5D6060` draws the *user* sprite
    /// `weapon + 85`, so the pistol is the user sprite 85 and the icon of
    /// the car bomb is the user sprite 100.
    pub fn hud_sprite(self) -> usize {
        self.index() as usize + 85
    }

    /// The default amount of ammo of the weapon: the number of clips a
    /// pickup of it gives (`default_ammo_5FF778`).
    ///
    /// The weapons the engine never hands out - the unnamed weapons 11 to
    /// 14 - have no default ammo.
    pub fn default_ammo(self) -> u8 {
        DEFAULT_AMMO[self.index() as usize]
    }
}

/// The number of weapon types.
pub const WEAPON_TYPE_COUNT: usize = 24;

/// The maximum number of clips a weapon can hold
/// (`max_ammo_capacity_5FF75C`).
///
/// Every weapon holds 99 clips - 990 rounds - except the car bomb, which
/// holds a single one.
pub const MAX_AMMO_CAPACITY: [u8; 28] = [
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 1, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99,
];

/// The maximum number of clips a weapon the player carries can hold.
///
/// Every weapon the ped can hold has a capacity of 99 clips
/// (`max_ammo_capacity_5FF75C`); only the car bomb, which the ped never
/// holds, is smaller.
pub const MAX_PED_AMMO_CLIPS: u8 = 99;

/// The number of clips a weapon pickup gives when it does not name one
/// (`default_ammo_5FF778`).
///
/// `Ped::AddWeaponWithAmmo_45DD30` uses this table when the pickup's
/// parameter is 100.
pub const DEFAULT_AMMO: [u8; 40] = [
    10, 10, 5, 20, 5, 5, 10, 20, 20, 10, 10, 0, 0, 0, 0, 1, 5, 5, 10, 50, 50, 20, 50, 1, 0, 0, 0,
    0, 0, 0, 0, 0, 80, 69, 82, 84, 251, 33, 9, 64,
];

/// The ammo value that means "the default amount of this weapon".
///
/// `Ped::AddWeaponWithAmmo_45DD30` treats 100 as "take the default", because
/// the maximum is 99.
pub const DEFAULT_AMMO_MARKER: u8 = 100;

/// The number of rounds in a clip.
pub const ROUNDS_PER_CLIP: u16 = 10;

/// A weapon with its ammo (`Weapon` in the engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weapon {
    /// The kind of the weapon (`Weapon::field_1C_weapon_type`).
    kind: WeaponType,
    /// The ammo in rounds (`Weapon::field_0_ammo`); 0xFFFF is infinite ammo.
    ammo: u16,
    /// The ticks until the weapon can fire again
    /// (`Weapon::field_2_reload_timer`).
    reload_timer: u8,
}

impl Weapon {
    /// A new weapon of that kind, without any ammo.
    ///
    /// The engine's player starts without ammo for every weapon
    /// (`Player::Player`), so this is the state a fresh weapon is in.
    pub fn new(kind: WeaponType) -> Self {
        Self {
            kind,
            ammo: 0,
            reload_timer: 0,
        }
    }

    /// The kind of the weapon.
    pub fn kind(&self) -> WeaponType {
        self.kind
    }

    /// The ammo in rounds.
    pub fn ammo(&self) -> u16 {
        self.ammo
    }

    /// The ammo in clips (`Weapon::get_ammo_4A4FB0`).
    ///
    /// The engine shows this number in the HUD; 255 means infinite ammo.
    pub fn clips(&self) -> u8 {
        if self.is_infinite_ammo() {
            return 0xFF;
        }
        ((self.ammo + ROUNDS_PER_CLIP - 1) / ROUNDS_PER_CLIP) as u8
    }

    /// Does the weapon have ammo (`Weapon::HasAmmo_4A4F80`)?
    pub fn has_ammo(&self) -> bool {
        self.is_infinite_ammo() || self.ammo > 0
    }

    /// Is the ammo infinite (`Weapon::is_infinite_ammo_4A4FA0`)?
    pub fn is_infinite_ammo(&self) -> bool {
        self.ammo == 0xFFFF
    }

    /// Give the weapon infinite ammo (`Weapon::set_infinite_ammo_4A4F90`).
    pub fn set_infinite_ammo(&mut self) {
        self.ammo = 0xFFFF;
    }

    /// Set the ammo to a number of clips (`Weapon::set_ammo_clips_5DCE20`).
    pub fn set_ammo_clips(&mut self, clips: u8) {
        self.ammo = clips as u16 * ROUNDS_PER_CLIP;
    }

    /// Add clips of ammo, up to the weapon's capacity
    /// (`Weapon::add_ammo_capped_5DCE40`).
    ///
    /// Returns false when the weapon is already full or has infinite ammo -
    /// the engine then does not collect the pickup.
    pub fn add_ammo_capped(&mut self, clips: u8) -> bool {
        let capacity = self.max_ammo_capacity() as u16 * ROUNDS_PER_CLIP;
        if self.is_infinite_ammo() {
            return false;
        }
        if self.ammo == capacity {
            return false;
        }
        let new_ammo = self.ammo + clips as u16 * ROUNDS_PER_CLIP;
        self.ammo = new_ammo.min(capacity);
        true
    }

    /// Take one clip away (`Weapon::decrement_ammo_4CCA30`).
    pub fn decrement_ammo(&mut self) {
        if self.is_infinite_ammo() {
            return;
        }
        self.ammo = self.ammo.saturating_sub(ROUNDS_PER_CLIP);
    }

    /// Take a single round away (`Weapon::DecreaseAmmo_4CCA60`).
    ///
    /// The automatics (the machine gun, the flamethrower) use a round per
    /// shot, the other weapons a whole clip.
    pub fn decrement_round(&mut self) {
        if self.is_infinite_ammo() {
            return;
        }
        self.ammo = self.ammo.saturating_sub(1);
    }

    /// The ticks until the weapon can fire again
    /// (`Weapon::field_2_reload_timer`).
    pub fn reload_timer(&self) -> u8 {
        self.reload_timer
    }

    /// Set the ticks until the weapon can fire again
    /// (`Weapon::field_2_reload_timer`).
    pub fn set_reload_timer(&mut self, ticks: u8) {
        self.reload_timer = ticks;
    }

    /// Fire the weapon (`Weapon::pull_trigger_5E3670`).
    ///
    /// Returns the shots - the bullet model and the direction of every
    /// bullet - and takes the ammo the shot costs.  The weapon needs a
    /// reload (`field_2_reload_timer`) before it fires again; while it is
    /// reloading the call only counts the timer down.
    ///
    /// The engine does not look at the ammo before it shoots: an empty
    /// weapon still fires, it just does not get any lighter.
    pub fn fire(&mut self, angle: f32) -> Vec<Shot> {
        if self.reload_timer > 0 {
            self.reload_timer -= 1;
            return Vec::new();
        }
        let Some(firing) = self.kind.firing() else {
            return Vec::new();
        };
        let (model, spread, muzzle, reload, round_per_shot) = match firing {
            Firing::Bullets {
                model,
                spread,
                muzzle,
                reload,
                round_per_shot,
            } => (model, spread, muzzle, reload, round_per_shot),
            // The electro gun beams at the peds around the player, and the
            // throwables leave the hand when the button is released.
            Firing::Beam | Firing::Thrown { .. } => return Vec::new(),
        };
        let shots = spread
            .iter()
            .map(|offset| Shot {
                model,
                angle: angle + offset,
                muzzle,
            })
            .collect();
        if round_per_shot {
            self.decrement_round();
        } else {
            self.decrement_ammo();
        }
        self.reload_timer = reload;
        shots
    }

    /// The capacity of the weapon in clips
    /// (`WeaponManager::get_max_ammo_capacity_5E3E70`).
    pub fn max_ammo_capacity(&self) -> u8 {
        MAX_AMMO_CAPACITY
            .get(self.kind.index() as usize)
            .copied()
            .unwrap_or(99)
    }
}

/// The weapons of the player (`Player::field_718_weapons`).
///
/// The engine keeps one weapon per type for the ped and remembers which one
/// is in the hands.
#[derive(Debug, Clone)]
pub struct PlayerWeapons {
    /// The weapons of the ped (the car weapons are not there).
    ///
    /// The list has one slot per weapon number of the engine, so the
    /// weapons are found by their number.  The slot of the electro baton
    /// (the number 7) is empty: the legacy weapon is not in the game.
    weapons: Vec<Option<Weapon>>,
    /// The weapon in the hands (`Player::field_788_curr_weapon_idx`).
    current: i16,
}

impl Default for PlayerWeapons {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerWeapons {
    /// The weapons of a fresh player: every weapon without ammo and
    /// nothing in the hands.
    pub fn new() -> Self {
        let weapons = (0..Self::ped_weapon_count())
            .map(|index| WeaponType::from_index(index as u8).map(Weapon::new))
            .collect();
        Self {
            weapons,
            current: -1,
        }
    }

    /// How many weapons the ped can carry.
    ///
    /// The engine allocates the weapons from `pistol` (0) to `car_bomb` (15)
    /// - the car weapons are the ones of the vehicles.
    pub fn ped_weapon_count() -> usize {
        WeaponType::CarBomb.index() as usize
    }

    /// The weapon of that kind.
    pub fn weapon(&self, kind: WeaponType) -> Option<&Weapon> {
        self.weapons.get(kind.index() as usize)?.as_ref()
    }

    /// The weapon in the hands.
    pub fn current(&self) -> Option<&Weapon> {
        match WeaponType::from_index(self.current as u8) {
            Some(kind) => self.weapon(kind),
            None => None,
        }
    }

    /// The weapon in the hands, ready to be changed.
    pub fn current_mut(&mut self) -> Option<&mut Weapon> {
        let kind = WeaponType::from_index(self.current as u8)?;
        self.weapons.get_mut(kind.index() as usize)?.as_mut()
    }

    /// Fire the weapon in the hands (`Weapon::pull_trigger_5E3670`).
    ///
    /// Returns the shots of the weapon; nothing happens when the player has
    /// no weapon in the hands.
    pub fn fire(&mut self, angle: f32) -> Vec<Shot> {
        let Some(mut weapon) = self.current_mut() else {
            return Vec::new();
        };
        let kind = weapon.kind;
        let shots = weapon.fire(angle);
        // A weapon whose ammo is below one is not carried any more
        // (`Weapon::HasAmmo_4A4F80`): firing the last rounds of a weapon
        // drops it from the list of the player's weapons.
        let keep = weapon.has_ammo();
        if !keep {
            self.remove(kind);
        }
        shots
    }

    /// The ticks until the weapon in the hands can fire again
    /// (`Weapon::field_2_reload_timer`).
    pub fn reload_timer(&self) -> u8 {
        self.current()
            .map(|weapon| weapon.reload_timer())
            .unwrap_or(0)
    }

    /// Remove a weapon from the list of the player's weapons.
    ///
    /// A weapon that has no ammo left is not carried any more: the engine
    /// keeps a weapon without ammo out of the player's list
    /// (`Weapon::HasAmmo_4A4F80`), so the rebuild drops it - and the ped is
    /// unarmed (`Player::GetCurrPlayerWeapon_5648F0`) when it was the one
    /// in the hands.
    pub fn remove(&mut self, kind: WeaponType) -> bool {
        let index = kind.index() as usize;
        let Some(slot) = self.weapons.get_mut(index) else {
            return false;
        };
        let Some(weapon) = slot.as_ref() else {
            // The weapon does not exist - the legacy weapon the game never
            // used has no slot.
            return false;
        };
        if weapon.has_ammo() {
            return false;
        }
        // The weapon keeps its slot, but it has no ammo any more.
        *slot = Some(Weapon::new(kind));
        if self.current == kind.index() as i16 {
            self.current = -1;
        }
        true
    }

    /// Lose every weapon of the player.
    ///
    /// The player is unarmed after a fatal accident: the hospital takes the
    /// weapons away, so every weapon is empty and nothing is in the hands.
    /// The slots of the weapons stay, so a later pickup fills them again.
    pub fn clear(&mut self) {
        for (index, slot) in self.weapons.iter_mut().enumerate() {
            let Some(kind) = WeaponType::from_index(index as u8) else {
                continue;
            };
            *slot = Some(Weapon::new(kind));
        }
        self.current = -1;
    }

    /// Set a weapon's ammo in rounds, used when restoring a save game.
    pub fn set_ammo_rounds(&mut self, kind: WeaponType, ammo: u16) {
        if let Some(weapon) = self
            .weapons
            .get_mut(kind.index() as usize)
            .and_then(|slot| slot.as_mut())
        {
            weapon.ammo = ammo;
        }
    }

    /// Select the weapon in the hands by index (-1 = unarmed), used when
    /// restoring a save game.  An index without ammo becomes unarmed.
    pub fn set_current_index(&mut self, index: i16) {
        self.current = if index >= 0
            && (index as usize) < Self::ped_weapon_count()
            && self
                .weapon_at(index)
                .is_some_and(|weapon| weapon.has_ammo())
        {
            index
        } else {
            -1
        };
    }

    /// Set the ticks until the weapon in the hands can fire again
    /// (`Weapon::field_2_reload_timer`).
    pub fn set_reload_timer(&mut self, ticks: u8) {
        if let Some(weapon) = self.current_mut() {
            weapon.set_reload_timer(ticks);
        }
    }

    /// The kind of the weapon in the hands.
    pub fn current_kind(&self) -> Option<WeaponType> {
        self.current().map(|weapon| weapon.kind())
    }

    /// The index of the weapon in the hands (-1 = unarmed).
    pub fn current_index(&self) -> i16 {
        self.current
    }

    /// Does the player have ammo for any weapon
    /// (`Player::HasAnyAmmo_564940`)?
    pub fn has_any_ammo(&self) -> bool {
        self.weapons.iter().flatten().any(|w| w.ammo > 0)
    }

    /// Give the player a weapon and its ammo
    /// (`Player::AddWeaponWithAmmo_564960`).
    ///
    /// The ammo is in clips.  When the player had no ammo at all, the weapon
    /// becomes the one in the hands - that is how the first weapon of the
    /// game is picked up.  Returns false when the weapon was already full,
    /// so the pickup stays on the ground.
    pub fn add_weapon_with_ammo(&mut self, kind: WeaponType, clips: u8) -> bool {
        let had_any_ammo = self.has_any_ammo();
        let index = kind.index() as usize;
        let Some(weapon) = self.weapons.get_mut(index).and_then(|slot| slot.as_mut()) else {
            return false;
        };
        if !weapon.add_ammo_capped(clips) {
            return false;
        }
        if !had_any_ammo {
            self.current = kind.index() as i16;
        }
        true
    }

    /// Give the player a weapon with the maximum amount of ammo it can hold.
    ///
    /// The maximum is 99 clips (`max_ammo_capacity_5FF75C`) for every weapon
    /// the ped can carry.  A weapon that already has infinite ammo keeps
    /// it - infinite is more than the maximum.  The weapon becomes the one
    /// in the hands when the player had no ammo at all, like a pickup does.
    pub fn set_max_ammo(&mut self, kind: WeaponType) -> bool {
        let had_any_ammo = self.has_any_ammo();
        let index = kind.index() as usize;
        let Some(weapon) = self.weapons.get_mut(index).and_then(|slot| slot.as_mut()) else {
            return false;
        };
        if !weapon.is_infinite_ammo() {
            weapon.set_ammo_clips(weapon.max_ammo_capacity());
        }
        if !had_any_ammo {
            self.current = index as i16;
        }
        true
    }

    /// Give the player a weapon with infinite ammo.
    ///
    /// The weapon never runs out (`Weapon::set_infinite_ammo_4A4F90`); the
    /// HUD shows the infinity sign for it.  The weapon becomes the one in
    /// the hands when the player had no ammo at all, like a pickup does.
    pub fn set_infinite_ammo(&mut self, kind: WeaponType) -> bool {
        let had_any_ammo = self.has_any_ammo();
        let index = kind.index() as usize;
        let Some(weapon) = self.weapons.get_mut(index).and_then(|slot| slot.as_mut()) else {
            return false;
        };
        weapon.set_infinite_ammo();
        if !had_any_ammo {
            self.current = index as i16;
        }
        true
    }

    /// Take the infinite ammo away: every weapon is full again.
    ///
    /// The cheat code `NOMORECHEATING` undoes the infinite ammo of
    /// `VOLTFEST` and `FLAMEON`; the weapon keeps its place in the list and
    /// gets the maximum amount of ammo it can hold.
    pub fn clear_infinite_ammo(&mut self) {
        for weapon in self.weapons.iter_mut().flatten() {
            if weapon.is_infinite_ammo() {
                weapon.set_ammo_clips(weapon.max_ammo_capacity());
            }
        }
    }

    /// Select the next weapon with ammo
    /// (`Player::SelectNextOrPrevWeapon_5649D0`).
    pub fn select_next(&mut self) {
        let count = Self::ped_weapon_count() as i16;
        if self.current < -1 || self.current >= count {
            self.current = 0;
        }
        loop {
            self.current += 1;
            if self.current == count {
                // Past the last weapon comes the unarmed state.
                self.current = -1;
                break;
            }
            if self.weapon_at(self.current).is_some_and(|w| w.has_ammo()) {
                break;
            }
        }
    }

    /// Select the previous weapon with ammo
    /// (`Player::SelectNextOrPrevWeapon_5649D0`).
    pub fn select_previous(&mut self) {
        let count = Self::ped_weapon_count() as i16;
        if self.current < -1 || self.current >= count {
            self.current = 0;
        }
        loop {
            self.current = if self.current == -1 {
                count - 1
            } else {
                self.current - 1
            };
            if self.current == -1 {
                break;
            }
            if self.weapon_at(self.current).is_some_and(|w| w.has_ammo()) {
                break;
            }
        }
    }

    /// The weapon with that index.
    fn weapon_at(&self, index: i16) -> Option<&Weapon> {
        if index < 0 {
            return None;
        }
        self.weapons.get(index as usize)?.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weapon types of the engine have the right names and numbers.
    #[test]
    fn the_weapon_types_have_the_engine_numbers() {
        assert_eq!(WeaponType::Pistol.index(), 0);
        assert_eq!(WeaponType::Smg.index(), 1);
        assert_eq!(WeaponType::Rocket.index(), 2);
        assert_eq!(WeaponType::DualPistol.index(), 10);
        assert_eq!(WeaponType::CarBomb.index(), 15);
        assert_eq!(WeaponType::from_index(23), Some(WeaponType::Weapon23));
        assert_eq!(WeaponType::from_index(24), None);
        assert_eq!(WeaponType::from_index(4), Some(WeaponType::Molotov));
    }

    /// The HUD sprites of the weapons are the user sprites 85 and up.
    #[test]
    fn the_hud_sprites_start_at_85() {
        assert_eq!(WeaponType::Pistol.hud_sprite(), 85);
        assert_eq!(WeaponType::Smg.hud_sprite(), 86);
        assert_eq!(WeaponType::CarBomb.hud_sprite(), 100);
    }

    /// The ammo is counted in clips of ten rounds.
    #[test]
    fn the_ammo_is_counted_in_clips() {
        let mut weapon = Weapon::new(WeaponType::Pistol);
        assert_eq!(weapon.clips(), 0);
        assert!(!weapon.has_ammo());

        weapon.set_ammo_clips(3);
        assert_eq!(weapon.ammo(), 30);
        assert_eq!(weapon.clips(), 3);
        assert!(weapon.has_ammo());

        weapon.decrement_ammo();
        assert_eq!(weapon.clips(), 2);
        assert_eq!(weapon.ammo(), 20);

        weapon.set_infinite_ammo();
        assert!(weapon.is_infinite_ammo());
        assert_eq!(weapon.clips(), 255);
        // An infinite weapon never runs out and never takes ammo.
        weapon.decrement_ammo();
        assert_eq!(weapon.ammo(), 0xFFFF);
        assert!(!weapon.add_ammo_capped(10));
    }

    /// The ammo is capped at the weapon's capacity.
    #[test]
    fn the_ammo_is_capped_at_the_capacity() {
        let mut weapon = Weapon::new(WeaponType::Pistol);
        assert!(weapon.add_ammo_capped(10));
        assert_eq!(weapon.clips(), 10);
        // The pistol holds 99 clips.
        assert!(weapon.add_ammo_capped(100));
        assert_eq!(weapon.clips(), 99);
        // A full weapon takes no more ammo, so the pickup is not collected.
        assert!(!weapon.add_ammo_capped(10));

        // The car bomb holds a single clip.
        let mut bomb = Weapon::new(WeaponType::CarBomb);
        assert!(bomb.add_ammo_capped(5));
        assert_eq!(bomb.clips(), 1);
        assert!(!bomb.add_ammo_capped(1));
    }

    /// Picking up the first weapon takes it in the hands.
    #[test]
    fn the_first_weapon_is_taken_in_the_hands() {
        let mut weapons = PlayerWeapons::new();
        assert_eq!(weapons.current_index(), -1, "the player starts unarmed");
        assert!(!weapons.has_any_ammo());

        assert!(weapons.add_weapon_with_ammo(WeaponType::Pistol, 10));
        assert_eq!(weapons.current_kind(), Some(WeaponType::Pistol));
        assert!(weapons.has_any_ammo());

        // A second weapon does not change the one in the hands.
        assert!(weapons.add_weapon_with_ammo(WeaponType::Smg, 20));
        assert_eq!(weapons.current_kind(), Some(WeaponType::Pistol));
        assert_eq!(weapons.weapon(WeaponType::Smg).map(|w| w.clips()), Some(20));
    }

    /// The weapons can be cycled through, but only the ones with ammo.
    #[test]
    fn the_weapons_are_cycled_through() {
        let mut weapons = PlayerWeapons::new();
        weapons.add_weapon_with_ammo(WeaponType::Pistol, 10);
        weapons.add_weapon_with_ammo(WeaponType::Shotgun, 5);
        // The first weapon is in the hands.
        assert_eq!(weapons.current_kind(), Some(WeaponType::Pistol));

        // Forward: the next weapon with ammo is the shotgun, then nothing.
        weapons.select_next();
        assert_eq!(weapons.current_kind(), Some(WeaponType::Shotgun));
        weapons.select_next();
        assert_eq!(weapons.current_kind(), None, "no weapon in the hands");

        // Backwards: the shotgun again.
        weapons.select_previous();
        assert_eq!(weapons.current_kind(), Some(WeaponType::Shotgun));
    }

    /// The pistol fires one bullet and takes a clip for it.
    #[test]
    fn the_pistol_fires_one_bullet_and_takes_a_clip() {
        let mut weapon = Weapon::new(WeaponType::Pistol);
        weapon.set_ammo_clips(3);
        let shots = weapon.fire(90.0);
        assert_eq!(shots.len(), 1, "the pistol fires one bullet");
        assert_eq!(shots[0].model, bullet::PISTOL);
        assert_eq!(shots[0].angle, 90.0);
        assert_eq!(weapon.clips(), 2, "the shot costs a clip");
        assert_eq!(weapon.reload_timer(), 20, "the pistol reloads");
    }

    /// The weapon does not fire again while it reloads.
    #[test]
    fn the_weapon_reloads_before_it_fires_again() {
        let mut weapon = Weapon::new(WeaponType::Pistol);
        weapon.set_ammo_clips(3);
        assert_eq!(weapon.fire(0.0).len(), 1, "the first shot");
        // The next 20 calls only count the reload timer down.
        for _ in 0..20 {
            assert!(weapon.fire(0.0).is_empty(), "the weapon is reloading");
        }
        assert_eq!(weapon.fire(0.0).len(), 1, "the weapon fires again");
    }

    /// The machine gun uses a round per shot, the shotgun five pellets.
    #[test]
    fn the_automatics_use_a_round_and_the_shotgun_five_pellets() {
        let mut smg = Weapon::new(WeaponType::Smg);
        smg.set_ammo_clips(1);
        let shots = smg.fire(0.0);
        assert_eq!(shots.len(), 1);
        assert_eq!(shots[0].model, bullet::MACHINE_GUN);
        assert_eq!(smg.ammo(), 9, "the machine gun uses a round");

        let mut shotgun = Weapon::new(WeaponType::Shotgun);
        shotgun.set_ammo_clips(2);
        let shots = shotgun.fire(0.0);
        assert_eq!(shots.len(), 5, "the shotgun fires five pellets");
        assert_eq!(shots[0].model, bullet::SHOTGUN);
        // The pellets spread over 24 degrees.
        assert_eq!(shots[0].angle, -24.0);
        assert_eq!(shots[2].angle, 0.0);
        assert_eq!(shots[4].angle, 24.0);
        assert_eq!(shotgun.clips(), 1, "the shotgun uses a clip");
    }

    /// The engine does not check the ammo before it shoots.
    #[test]
    fn an_empty_weapon_still_fires() {
        let mut weapon = Weapon::new(WeaponType::Pistol);
        let shots = weapon.fire(0.0);
        assert_eq!(shots.len(), 1, "the weapon fires");
        assert_eq!(weapon.clips(), 0, "but it has no ammo to lose");
    }

    /// The default ammo of a weapon comes from the engine's table.
    #[test]
    fn the_default_ammo_comes_from_the_engine_table() {
        assert_eq!(DEFAULT_AMMO[WeaponType::Pistol.index() as usize], 10);
        assert_eq!(DEFAULT_AMMO[WeaponType::Smg.index() as usize], 10);
        assert_eq!(DEFAULT_AMMO[WeaponType::Rocket.index() as usize], 5);
        assert_eq!(DEFAULT_AMMO[WeaponType::Shotgun.index() as usize], 10);
    }

    /// Every weapon the ped can hold takes 99 clips - the maximum the
    /// engine's table gives it.
    #[test]
    fn every_weapon_the_ped_holds_takes_99_clips() {
        for index in 0..PlayerWeapons::ped_weapon_count() as u8 {
            // The number 7 is the legacy weapon the game never used.
            let Some(kind) = WeaponType::from_index(index) else {
                continue;
            };
            let capacity = MAX_AMMO_CAPACITY[kind.index() as usize];
            assert_eq!(
                capacity, MAX_PED_AMMO_CLIPS,
                "{:?} takes {capacity} clips",
                kind
            );
        }
    }

    /// A weapon can be filled up to the maximum and given infinite ammo.
    #[test]
    fn a_weapon_can_be_filled_up_and_made_infinite() {
        let mut weapons = PlayerWeapons::new();
        assert!(weapons.set_max_ammo(WeaponType::Pistol));
        let pistol = weapons.weapon(WeaponType::Pistol).expect("the weapon");
        assert_eq!(pistol.clips(), MAX_PED_AMMO_CLIPS);
        assert_eq!(pistol.ammo(), 990, "the clips are ten rounds each");
        // The weapon becomes the one in the hands when the player had none.
        assert_eq!(weapons.current_kind(), Some(WeaponType::Pistol));

        assert!(weapons.set_infinite_ammo(WeaponType::Flamethrower));
        let flamethrower = weapons
            .weapon(WeaponType::Flamethrower)
            .expect("the weapon");
        assert!(flamethrower.is_infinite_ammo());
        assert_eq!(flamethrower.clips(), 0xFF);
    }

    /// The strength of a throw is the charge of the button, at most 60.
    #[test]
    fn the_throw_strength_is_the_charge_of_the_button() {
        assert_eq!(throw_strength(0), 0, "no charge, no throw");
        assert_eq!(throw_strength(30), 30, "the charge of the button");
        assert_eq!(throw_strength(96), 60, "the strength is capped at 60");
        assert_eq!(throw_strength(270), 60, "the charge is capped at 270");
    }

    /// The default amount of ammo of a weapon: the number of clips a pickup
    /// of it gives (`default_ammo_5FF778`).
    #[test]
    fn the_default_ammo_of_the_weapons() {
        assert_eq!(WeaponType::Pistol.default_ammo(), 10);
        assert_eq!(WeaponType::Smg.default_ammo(), 10);
        assert_eq!(WeaponType::Rocket.default_ammo(), 5);
        assert_eq!(WeaponType::ElectroGun.default_ammo(), 20);
        assert_eq!(WeaponType::Molotov.default_ammo(), 5);
        assert_eq!(WeaponType::Grenade.default_ammo(), 5);
        assert_eq!(WeaponType::Shotgun.default_ammo(), 10);
        assert_eq!(WeaponType::Flamethrower.default_ammo(), 20);
        assert_eq!(WeaponType::SilencedSmg.default_ammo(), 10);
        assert_eq!(WeaponType::DualPistol.default_ammo(), 10);
        // The unnamed weapons are never given out by the engine.
        assert_eq!(WeaponType::Weapon11.default_ammo(), 0);
        assert_eq!(WeaponType::Weapon12.default_ammo(), 0);
        assert_eq!(WeaponType::Weapon13.default_ammo(), 0);
        assert_eq!(WeaponType::Weapon14.default_ammo(), 0);
    }

    /// The electro baton is a legacy weapon the game never used: the
    /// weapon number 7 is a hole and the weapons after it keep their
    /// number.
    #[test]
    fn the_electro_baton_is_not_in_the_game() {
        assert_eq!(WeaponType::from_index(7), None, "there is no weapon 7");
        // The weapons after it keep their number of the engine.
        assert_eq!(WeaponType::Flamethrower.index(), 8);
        assert_eq!(WeaponType::SilencedSmg.index(), 9);
        assert_eq!(WeaponType::DualPistol.index(), 10);
        // The icon of the electro gun is the user sprite 88, the one of the
        // electro baton the user sprite 92.
        assert_eq!(WeaponType::ElectroGun.hud_sprite(), 88);
        assert_eq!(WeaponType::Shotgun.hud_sprite(), 91);
        assert_eq!(WeaponType::Flamethrower.hud_sprite(), 93);
    }

    /// A weapon whose ammo is below one is not carried any more: firing
    /// the last rounds of the held weapon drops it from the list, so the
    /// ped is unarmed.
    #[test]
    fn the_weapon_without_ammo_is_removed() {
        let mut weapons = PlayerWeapons::new();
        // The player holds a pistol with a single clip.
        assert!(weapons.add_weapon_with_ammo(WeaponType::Pistol, 1));
        assert_eq!(weapons.current_kind(), Some(WeaponType::Pistol));
        // The pistol fires a clip and loses it: the weapon is out.
        assert_eq!(weapons.fire(0.0).len(), 1, "the pistol fires");
        assert!(!weapons
            .weapon(WeaponType::Pistol)
            .expect("the pistol")
            .has_ammo());
        assert!(
            weapons.remove(WeaponType::Pistol),
            "the empty weapon is out"
        );
        assert_eq!(
            weapons.current_kind(),
            None,
            "the emptied weapon is not in the hands"
        );
        assert!(!weapons.has_any_ammo());
    }

    /// The throw of a weapon is faster the longer the player holds it, and
    /// the grenade leaves faster than the molotov.
    #[test]
    fn the_thrown_projectiles_are_faster_with_more_charge() {
        assert!(throw_speed(false, 0) < throw_speed(false, 60));
        assert!(throw_speed(true, 0) < throw_speed(true, 60));
        assert!(throw_speed(true, 60) > throw_speed(false, 60));
    }

    /// A throw does not go further than four blocks.
    #[test]
    fn a_throw_goes_four_blocks_at_the_most() {
        assert_eq!(MAX_THROW_DISTANCE, 4.0);
        // The strongest throw flies for `THROW_FLIGHT_TICKS` ticks, so it
        // covers the four blocks.
        let distance = throw_speed(true, 60) * THROW_FLIGHT_TICKS;
        assert!(
            (distance - MAX_THROW_DISTANCE).abs() < 0.001,
            "the strongest throw goes {distance} tiles"
        );
        // A weak throw stays near the ped.
        assert!(throw_speed(true, 1) * THROW_FLIGHT_TICKS < 0.5);
    }

    /// A throwable that is held for too long detonates in the hand.
    #[test]
    fn a_throwable_detonates_in_the_hand() {
        // Four seconds at thirty ticks a second.
        assert_eq!(THROW_IN_HAND_CHARGE, 120);
    }

    /// The fuse of the grenade is the time left when it is thrown, and the
    /// grenade explodes in the hand when it is held for too long.
    #[test]
    fn the_grenade_fuses_and_explodes_in_the_hand() {
        assert_eq!(GRENADE_MAX_CHARGE, 96, "the charge of the engine");
        assert_eq!(THROW_IN_HAND_CHARGE, 120, "four seconds");
        // The longer the player holds the grenade, the shorter its fuse.
        assert!(throw_fuse(0) > throw_fuse(60));
        assert_eq!(
            throw_fuse(THROW_IN_HAND_CHARGE),
            0,
            "a grenade held for too long explodes"
        );
        assert!(
            throw_fuse(0) > 0,
            "a grenade that is thrown at once has a fuse"
        );
    }
}
