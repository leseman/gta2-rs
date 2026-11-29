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

use super::*;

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
    ];

    /// Apply the effect of the cheat to the player.
    pub(super) fn apply(self, player: &mut crate::renderer::Player) {
        match self {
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
                    .set_infinite_ammo(crate::weapons::WeaponType::ElectroBaton);
            }
            Cheat::FlameOn => {
                player
                    .weapons
                    .set_infinite_ammo(crate::weapons::WeaponType::Flamethrower);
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
