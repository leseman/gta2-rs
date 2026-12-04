//! The power-ups the player collects.
//!
//! The game has forty-five collectable objects: the models 200 to 244.  The
//! official scripting guide lists the collect types (`COLLECT_00` to
//! `COLLECT_44`) and the model of a collectable is its type plus 200: the
//! pistol is `COLLECT_00` and the model 200 (`pistol_weapon_200`), the
//! health pickup is `COLLECT_30` and the model 230
//! (`health_powerup_230`), the armour pickup is `COLLECT_31` and the model
//! 231 (`armor_powerup_231`).
//!
//! The health and the armour are not timers in the rebuild: they are pools
//! (the notes §28.1).  The power-ups of this module are the ones that last
//! for a while and wear off - the multiplier, the life, the get out of jail
//! card, the police bribe, the invulnerability, the double damage, the
//! double fire rate, the electrify, the respect, the invisibility and the
//! temporary gang powerup.

/// A power-up the player can have.
///
/// The names are the ones of the official scripting guide; the game calls
/// some of them a bit differently (the user calls the invulnerability
/// "invincibility" and the double fire rate "fast reload").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerUp {
    /// The score multiplier (`COLLECT_28`, the model 228).
    Multiplier,
    /// An extra life (`COLLECT_29`, the model 229).
    Life,
    /// The get out of jail free card (`COLLECT_32`, the model 232).
    GetOuttaJail,
    /// The police bribe (`COLLECT_33`, the model 233).
    CopBribe,
    /// The invulnerability (`COLLECT_34`, the model 234).
    ///
    /// The player cannot be hurt while it lasts.
    Invulnerability,
    /// The double damage (`COLLECT_35`, the model 235).
    ///
    /// The bullets of the player do double damage.
    DoubleDamage,
    /// The double fire rate (`COLLECT_36`, the model 236).
    ///
    /// The weapons of the player reload twice as fast.
    DoubleFireRate,
    /// The electrify (`COLLECT_37`, the model 237).
    Electrify,
    /// The respect (`COLLECT_38`, the model 238).
    Respect,
    /// The invisibility (`COLLECT_39`, the model 239).
    Invisibility,
    /// The temporary gang powerup (`COLLECT_40`, the model 240).
    ///
    /// The game only uses it in the multiplayer.
    TemporaryGang,
}

impl PowerUp {
    /// The number of the power-ups.
    pub const COUNT: usize = 11;

    /// The power-up of an object model, if the model is one.
    ///
    /// The models 230 (the health) and 231 (the armour) are the pools of the
    /// player and not timers, so they are not power-ups of this list.
    pub fn from_model(model: u16) -> Option<PowerUp> {
        Some(match model {
            228 => PowerUp::Multiplier,
            229 => PowerUp::Life,
            232 => PowerUp::GetOuttaJail,
            233 => PowerUp::CopBribe,
            234 => PowerUp::Invulnerability,
            235 => PowerUp::DoubleDamage,
            236 => PowerUp::DoubleFireRate,
            237 => PowerUp::Electrify,
            238 => PowerUp::Respect,
            239 => PowerUp::Invisibility,
            240 => PowerUp::TemporaryGang,
            _ => return None,
        })
    }

    /// The index of the power-up in the list of the timers.
    fn index(self) -> usize {
        match self {
            PowerUp::Multiplier => 0,
            PowerUp::Life => 1,
            PowerUp::GetOuttaJail => 2,
            PowerUp::CopBribe => 3,
            PowerUp::Invulnerability => 4,
            PowerUp::DoubleDamage => 5,
            PowerUp::DoubleFireRate => 6,
            PowerUp::Electrify => 7,
            PowerUp::Respect => 8,
            PowerUp::Invisibility => 9,
            PowerUp::TemporaryGang => 10,
        }
    }
}

/// How long a power-up lasts, in seconds.
///
/// The engine keeps the durations in its table of the power-up indices
/// (`Player::CollectPowerUp_564D60`: `power_up_indices::Armor_3` sets a
/// timer of 10), and the parameter of the pickup is the index in that
/// table.  The table is not in the notes yet, so the rebuild picks its own
/// duration for every power-up.
pub const POWERUP_DURATION: f32 = 30.0;

/// The power-ups the player has.
///
/// Every power-up has a timer that counts down; the power-up is over when
/// its timer is over.  A power-up can also be **infinite**: it never wears
/// off - the cheat codes of the game give the player an infinite power-up
/// (the notes §33.5).
#[derive(Debug, Clone, Copy, Default)]
pub struct PowerUps {
    /// The seconds the power-ups have left.
    timers: [f32; PowerUp::COUNT],
    /// The power-ups that never wear off.
    infinite: [bool; PowerUp::COUNT],
}

impl PowerUps {
    /// The player has no power-up.
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a power-up: its timer runs from now on.
    pub fn start(&mut self, powerup: PowerUp, duration: f32) {
        self.timers[powerup.index()] = duration;
    }

    /// The seconds the power-up has left.
    ///
    /// An infinite power-up has no timer: it is always there.
    pub fn timer(&self, powerup: PowerUp) -> f32 {
        self.timers[powerup.index()]
    }

    /// Is the power-up active?
    ///
    /// A power-up is active while its timer runs and when it never wears
    /// off.
    pub fn is_active(&self, powerup: PowerUp) -> bool {
        self.timer(powerup) > 0.0 || self.is_infinite(powerup)
    }

    /// The power-up never wears off.
    ///
    /// This is what the cheat codes do: the player keeps the power-up for
    /// the rest of the game (the notes §33.5).
    pub fn set_infinite(&mut self, powerup: PowerUp) {
        self.infinite[powerup.index()] = true;
    }

    /// The power-up wears off again.
    pub fn clear_infinite(&mut self, powerup: PowerUp) {
        self.infinite[powerup.index()] = false;
    }

    /// Does the power-up never wear off?
    pub fn is_infinite(&self, powerup: PowerUp) -> bool {
        self.infinite[powerup.index()]
    }

    /// Count the timers down.
    pub fn tick(&mut self, seconds: f32) {
        for timer in self.timers.iter_mut() {
            *timer = (*timer - seconds).max(0.0);
        }
    }

    /// Every timed power-up is gone.
    ///
    /// This is what the death does: the power-ups wear off and the player
    /// comes back from the hospital without them.  The power-ups that never
    /// wear off stay: they are not worn off, they are given by a cheat code
    /// (the notes §33.5).
    pub fn clear(&mut self) {
        self.timers = [0.0; PowerUp::COUNT];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The models of the power-ups are the collect types plus 200.
    #[test]
    fn the_models_of_the_powerups_are_the_collect_types_plus_200() {
        // The official scripting guide: `COLLECT_35` is the double damage
        // powerup, so its object model is the model 235.
        assert_eq!(PowerUp::from_model(235), Some(PowerUp::DoubleDamage));
        // `COLLECT_34` is the invulnerability, the model 234.
        assert_eq!(PowerUp::from_model(234), Some(PowerUp::Invulnerability));
        // `COLLECT_33` is the police bribe, the model 233.
        assert_eq!(PowerUp::from_model(233), Some(PowerUp::CopBribe));
        // `COLLECT_32` is the get out of jail free card, the model 232.
        assert_eq!(PowerUp::from_model(232), Some(PowerUp::GetOuttaJail));
    }

    /// The health and the armour are the pools of the player, not timers.
    #[test]
    fn the_health_and_the_armour_are_not_timers() {
        assert_eq!(PowerUp::from_model(230), None);
        assert_eq!(PowerUp::from_model(231), None);
    }

    /// The other models are not power-ups at all.
    #[test]
    fn the_other_models_are_not_powerups() {
        for model in [0, 199, 200, 227, 241, 244, 266] {
            assert_eq!(PowerUp::from_model(model), None, "the model {model}");
        }
    }

    /// A power-up wears off when its timer is over.
    #[test]
    fn a_powerup_wears_off() {
        let mut powerups = PowerUps::new();
        assert!(!powerups.is_active(PowerUp::DoubleDamage));
        powerups.start(PowerUp::DoubleDamage, 10.0);
        assert!(powerups.is_active(PowerUp::DoubleDamage));
        assert_eq!(powerups.timer(PowerUp::DoubleDamage), 10.0);
        powerups.tick(4.0);
        assert_eq!(powerups.timer(PowerUp::DoubleDamage), 6.0);
        powerups.tick(20.0);
        assert!(!powerups.is_active(PowerUp::DoubleDamage));
    }

    /// The death takes every power-up away.
    #[test]
    fn the_clear_takes_every_powerup_away() {
        let mut powerups = PowerUps::new();
        powerups.start(PowerUp::DoubleDamage, 10.0);
        powerups.start(PowerUp::Invulnerability, 10.0);
        powerups.start(PowerUp::GetOuttaJail, 10.0);
        powerups.clear();
        assert!(!powerups.is_active(PowerUp::DoubleDamage));
        assert!(!powerups.is_active(PowerUp::Invulnerability));
        assert!(!powerups.is_active(PowerUp::GetOuttaJail));
    }

    /// An infinite power-up never wears off.
    #[test]
    fn an_infinite_powerup_never_wears_off() {
        let mut powerups = PowerUps::new();
        powerups.set_infinite(PowerUp::DoubleDamage);
        assert!(powerups.is_infinite(PowerUp::DoubleDamage));
        assert!(powerups.is_active(PowerUp::DoubleDamage));
        assert_eq!(powerups.timer(PowerUp::DoubleDamage), 0.0);

        // The clock does not take it away.
        powerups.tick(1000.0);
        assert!(powerups.is_active(PowerUp::DoubleDamage));

        // The death does not take it away either.
        powerups.clear();
        assert!(powerups.is_active(PowerUp::DoubleDamage));

        // It can be taken away again.
        powerups.clear_infinite(PowerUp::DoubleDamage);
        assert!(!powerups.is_infinite(PowerUp::DoubleDamage));
        assert!(!powerups.is_active(PowerUp::DoubleDamage));
    }

    /// An infinite power-up does not touch the other power-ups.
    #[test]
    fn an_infinite_powerup_leaves_the_others_alone() {
        let mut powerups = PowerUps::new();
        powerups.set_infinite(PowerUp::Invulnerability);
        assert!(!powerups.is_active(PowerUp::DoubleDamage));
        assert!(!powerups.is_infinite(PowerUp::DoubleDamage));
    }
}
