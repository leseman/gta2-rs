//! The cheat codes.
//!
//! The codes are typed on the keyboard; this module turns the key events
//! into the letters the player typed.

use super::*;

/// The cheat code that gives one clip of every weapon (`GODOFGTA`), as the
/// lower case characters it is typed as (not case sensitive).
pub(super) const CHEAT_SEQUENCE: &[char] = &['g', 'o', 'd', 'o', 'f', 'g', 't', 'a'];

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
