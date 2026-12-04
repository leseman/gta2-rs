//! The cheat codes.
//!
//! The codes are typed on the keyboard during the game; this module turns
//! the key events into the letters the player typed, matches them against
//! the codes and applies the effect of the code that completes.
//!
//! The codes are not case sensitive and they are matched in order: the
//! letters of a code have to follow each other, but a letter that does not
//! fit any code only starts the code over - the letters that follow it are
//! matched again from the start.
//!
//! Some of the codes change the game until they are undone: the dummy peds
//! get another look, the weapons get infinite ammo, the player gets a
//! power-up that never wears off.  The code `NOMORECHEATING` undoes them.

use super::*;
use crate::renderer::{DummyLook, PowerUp};

/// A cheat code the player can type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Cheat {
    /// `GODOFGTA` - every weapon with the maximum amount of ammo.
    GodOfGta,
    /// `DANISGOD` - add $200,000.
    DanisGod,
    /// `MUCHCASH` - add $500,000.
    MuchCash,
    /// `IAMDAVEJ` - the maximum score, $9,999,999.
    IamDaveJ,
    /// `DAVEMOON` - the pistol, the dual pistol and the machine gun with the
    /// maximum amount of ammo.
    DaveMoon,
    /// `VOLTFEST` - the electro gun with infinite ammo.
    VoltFest,
    /// `FLAMEON` - the flamethrower with infinite ammo.
    FlameOn,
    /// `BUCKFAST` - the dummy peds are muggers: red shirt, white sleeves.
    BuckFast,
    /// `NEKKID` - the dummy peds are naked: light skin.
    Nekkid,
    /// `LASVEGAS` - the dummy peds are elvises: white suit.
    LasVegas,
    /// `SCHURULZ` - the double damage power-up forever.
    Schurulz,
    /// `RSJABBER` - the invulnerability power-up forever.
    Rsjabber,
    /// `HUNSRUS` - the invisibility power-up forever.
    Hunsrus,
    /// `NOMORECHEATING` - the cheat codes that were entered before are
    /// undone.
    NoMoreCheating,
}

impl Cheat {
    /// All the cheat codes: the letters they are typed as (in lower case -
    /// the codes are not case sensitive) and the code itself.
    pub(super) const ALL: &'static [(&'static str, Cheat)] = &[
        ("godofgta", Cheat::GodOfGta),
        ("danisgod", Cheat::DanisGod),
        ("muchcash", Cheat::MuchCash),
        ("iamdavej", Cheat::IamDaveJ),
        ("davemoon", Cheat::DaveMoon),
        ("voltfest", Cheat::VoltFest),
        ("flameon", Cheat::FlameOn),
        ("buckfast", Cheat::BuckFast),
        ("nekkid", Cheat::Nekkid),
        ("lasvegas", Cheat::LasVegas),
        ("schurulz", Cheat::Schurulz),
        ("rsjabber", Cheat::Rsjabber),
        ("hunsrus", Cheat::Hunsrus),
        ("nomorecheating", Cheat::NoMoreCheating),
    ];
}

/// The cheat codes that are on.
///
/// Some of the codes change the game until they are undone: the dummy peds
/// get another look, the weapons get infinite ammo, the player gets a
/// power-up that never wears off.  The code `NOMORECHEATING` undoes them.
#[derive(Debug, Default, Clone)]
pub(super) struct CheatState {
    /// How the dummy peds are drawn, while a cheat code says so.
    dummy_look: Option<DummyLook>,
    /// The power-ups that never wear off.
    ///
    /// The player is a new one when they go to another area, so the codes
    /// are remembered here and given to the new player again.
    infinite_powerups: Vec<PowerUp>,
}

impl CheatState {
    /// How the dummy peds are drawn.
    pub(super) fn dummy_look(&self) -> Option<DummyLook> {
        self.dummy_look
    }

    /// The power-ups that never wear off.
    pub(super) fn infinite_powerups(&self) -> &[PowerUp] {
        &self.infinite_powerups
    }

    /// Give the player the power-ups that never wear off.
    ///
    /// The player entity is built again when the player goes to another
    /// area, so the power-ups of the cheat codes have to be given to the
    /// new player.
    pub(super) fn apply_to_player(&self, player: &mut crate::renderer::Player) {
        for powerup in self.infinite_powerups() {
            player.powerups.set_infinite(*powerup);
        }
    }

    /// A power-up never wears off.
    fn set_infinite(&mut self, powerup: PowerUp, player: &mut crate::renderer::Player) {
        if !self.infinite_powerups.contains(&powerup) {
            self.infinite_powerups.push(powerup);
        }
        player.powerups.set_infinite(powerup);
    }

    /// Apply the effect of the cheat code.
    ///
    /// The codes that change the player are applied to the player; the codes
    /// that change the world stay on until `NOMORECHEATING` undoes them.
    pub(super) fn apply(&mut self, cheat: Cheat, player: &mut crate::renderer::Player) {
        match cheat {
            Cheat::GodOfGta => {
                for index in 0..crate::weapons::PlayerWeapons::ped_weapon_count() as u8 {
                    let Some(kind) = crate::weapons::WeaponType::from_index(index) else {
                        continue;
                    };
                    // The weapons the engine never hands out (the unnamed
                    // weapons 11 to 14) stay out of the player's list.
                    if kind.default_ammo() == 0 {
                        continue;
                    }
                    player.weapons.set_max_ammo(kind);
                }
            }
            Cheat::DanisGod => {
                player.add_score(200_000);
            }
            Cheat::MuchCash => {
                player.add_score(500_000);
            }
            Cheat::IamDaveJ => {
                player.set_score(crate::renderer::MAX_SCORE);
            }
            Cheat::DaveMoon => {
                for kind in [
                    crate::weapons::WeaponType::Pistol,
                    crate::weapons::WeaponType::DualPistol,
                    crate::weapons::WeaponType::Smg,
                ] {
                    player.weapons.set_max_ammo(kind);
                }
            }
            Cheat::VoltFest => {
                player
                    .weapons
                    .set_infinite_ammo(crate::weapons::WeaponType::ElectroGun);
            }
            Cheat::FlameOn => {
                player
                    .weapons
                    .set_infinite_ammo(crate::weapons::WeaponType::Flamethrower);
            }
            Cheat::BuckFast => {
                self.dummy_look = Some(DummyLook::Mugger);
            }
            Cheat::Nekkid => {
                self.dummy_look = Some(DummyLook::Naked);
            }
            Cheat::LasVegas => {
                self.dummy_look = Some(DummyLook::Elvis);
            }
            Cheat::Schurulz => {
                // The double damage power-up that never wears off.
                self.set_infinite(PowerUp::DoubleDamage, player);
            }
            Cheat::Rsjabber => {
                // The invulnerability power-up that never wears off: the
                // health of the player does not change.
                self.set_infinite(PowerUp::Invulnerability, player);
            }
            Cheat::Hunsrus => {
                // The invisibility power-up that never wears off: the player
                // is drawn grey and the peds do not notice them.
                self.set_infinite(PowerUp::Invisibility, player);
            }
            Cheat::NoMoreCheating => {
                // The dummy peds are ordinary again and the weapons are full
                // instead of infinite.  The money the player has already
                // earned stays - it may have been spent already.
                self.dummy_look = None;
                player.weapons.clear_infinite_ammo();
                // The power-ups wear off again.
                for powerup in self.infinite_powerups.drain(..) {
                    player.powerups.clear_infinite(powerup);
                }
            }
        }
    }
}

/// The letters of the cheat code that is being typed.
#[derive(Debug, Default, Clone)]
pub(super) struct CheatBuffer {
    letters: String,
}

impl CheatBuffer {
    /// Feed a typed letter; returns the cheat code when one completes.
    ///
    /// The letters are matched against the codes in order and the codes are
    /// not case sensitive.  A letter that does not fit any code starts the
    /// code over with that letter, so a letter the player mistyped does not
    /// swallow the code that follows it.
    pub(super) fn push(&mut self, ch: char) -> Option<Cheat> {
        let ch = ch.to_ascii_lowercase();
        if !ch.is_ascii_alphabetic() {
            return None;
        }
        let candidate = format!("{}{}", self.letters, ch);
        // The start of a longer code: wait for the rest of it.
        if Cheat::ALL
            .iter()
            .any(|(code, _)| code.len() > candidate.len() && code.starts_with(&candidate))
        {
            self.letters = candidate;
            return None;
        }
        // The code is complete.
        if let Some((_, cheat)) = Cheat::ALL.iter().find(|(code, _)| *code == candidate) {
            self.letters.clear();
            return Some(*cheat);
        }
        // The letter does not fit: start the code over with it.
        self.letters = if Cheat::ALL.iter().any(|(code, _)| code.starts_with(ch)) {
            ch.to_string()
        } else {
            String::new()
        };
        None
    }
}

/// The lower case letter of a typed key, if the key is a letter - the cheat
/// codes are typed as letters.
pub(super) fn cheat_key_char(key: egui::Key) -> Option<char> {
    use egui::Key as K;
    let ch = match key {
        K::A => 'a',
        K::B => 'b',
        K::C => 'c',
        K::D => 'd',
        K::E => 'e',
        K::F => 'f',
        K::G => 'g',
        K::H => 'h',
        K::I => 'i',
        K::J => 'j',
        K::K => 'k',
        K::L => 'l',
        K::M => 'm',
        K::N => 'n',
        K::O => 'o',
        K::P => 'p',
        K::Q => 'q',
        K::R => 'r',
        K::S => 's',
        K::T => 't',
        K::U => 'u',
        K::V => 'v',
        K::W => 'w',
        K::X => 'x',
        K::Y => 'y',
        K::Z => 'z',
        _ => return None,
    };
    Some(ch)
}

/// The characters typed during this frame (from the egui key and text
/// events), in order, without repeats - the cheat codes are typed as
/// characters.
pub(super) fn typed_chars_this_frame(ui: &egui::Ui) -> Vec<char> {
    let mut chars = Vec::new();
    let mut last: Option<char> = None;
    for event in ui.input(|i| i.events.clone()) {
        let event_chars: Vec<char> = match event {
            egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                ..
            } => cheat_key_char(key).into_iter().collect(),
            egui::Event::Text(text) => text.chars().filter(|c| c.is_ascii_alphabetic()).collect(),
            _ => Vec::new(),
        };
        for ch in event_chars {
            // The same physical key press can arrive as a key event and as a
            // text event; only keep the first character of a press.
            if Some(ch) == last {
                continue;
            }
            last = Some(ch);
            chars.push(ch);
        }
    }
    chars
}
