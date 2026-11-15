//! The weapons (the engine's `Weapon`, `WeaponManager` and the player's
//! weapon slots).
//!
//! The engine keeps one `Weapon` object per weapon type for the player
//! (`Player::field_718_weapons`), each with its own amount of ammo, and the
//! weapon that is currently in the hands (`Player::field_788_curr_weapon_idx`,
//! -1 = unarmed).  The ammo is counted in rounds, but ten rounds make a
//! *clip*: the HUD shows the number of clips (`Weapon::get_ammo_4A4FB0`) and
//! every shot takes one clip away (`Weapon::decrement_ammo_4CCA30`).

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
    /// `weapon_type::shocker` - the shocker.
    Shocker = 3,
    /// `weapon_type::molotov` - the molotov cocktail.
    Molotov = 4,
    /// `weapon_type::grenade`.
    Grenade = 5,
    /// `weapon_type::shotgun`.
    Shotgun = 6,
    /// `weapon_type::electro_batton` - the electro baton.
    ElectroBaton = 7,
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
            3 => Self::Shocker,
            4 => Self::Molotov,
            5 => Self::Grenade,
            6 => Self::Shotgun,
            7 => Self::ElectroBaton,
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
            Self::Shocker => "Shocker",
            Self::Molotov => "Molotov",
            Self::Grenade => "Grenade",
            Self::Shotgun => "Shotgun",
            Self::ElectroBaton => "Electro Baton",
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
}

impl Weapon {
    /// A new weapon of that kind, without any ammo.
    ///
    /// The engine's player starts without ammo for every weapon
    /// (`Player::Player`), so this is the state a fresh weapon is in.
    pub fn new(kind: WeaponType) -> Self {
        Self { kind, ammo: 0 }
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
    weapons: Vec<Weapon>,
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
            .filter_map(|index| WeaponType::from_index(index as u8))
            .map(Weapon::new)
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
        self.weapons.get(kind.index() as usize)
    }

    /// The weapon in the hands.
    pub fn current(&self) -> Option<&Weapon> {
        match WeaponType::from_index(self.current as u8) {
            Some(kind) => self.weapon(kind),
            None => None,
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
        self.weapons.iter().take(Self::ped_weapon_count()).any(|w| w.ammo > 0)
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
        let Some(weapon) = self.weapons.get_mut(index) else {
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
        self.weapons.get(index as usize)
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
        assert_eq!(
            weapons.weapon(WeaponType::Smg).map(|w| w.clips()),
            Some(20)
        );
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

    /// The default ammo of a weapon comes from the engine's table.
    #[test]
    fn the_default_ammo_comes_from_the_engine_table() {
        assert_eq!(DEFAULT_AMMO[WeaponType::Pistol.index() as usize], 10);
        assert_eq!(DEFAULT_AMMO[WeaponType::Smg.index() as usize], 10);
        assert_eq!(DEFAULT_AMMO[WeaponType::Rocket.index() as usize], 5);
        assert_eq!(DEFAULT_AMMO[WeaponType::Shotgun.index() as usize], 10);
    }
}
