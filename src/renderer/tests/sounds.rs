//! The sound objects of the level script.

use super::common::*;
use crate::renderer::PlayerInput;

/// A night club of the level script makes its sound.
///
/// `sound_obj::ProcessEffectOnlyObject_41E850` (reG2
/// `Source/sound_obj.cpp:4841`) plays the sound of a sound object for as
/// long as the object lives, with the loudness that falls off with the
/// distance to the player.
#[test]
fn the_sound_object_of_the_script_makes_its_sound() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // A night club next to the player (the kind 3 of the engine).
    renderer.set_script_sounds(&[crate::sounds::SoundObject {
        kind: 3,
        x: 132.5,
        y: 128.5,
        z: 2.0,
        instant: false,
    }]);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.update_world(&map, 1.0 / 30.0);
    let sounds = renderer.script_sounds();
    assert_eq!(sounds.len(), 1, "the night club makes a sound");
    assert_eq!(sounds[0].0, 0, "the sound belongs to the object");
    assert_eq!(sounds[0].1.entry, 141, "SFX_NIGHTCLUB_LOOP");
    // Four tiles of twelve and a half: the loudness falls off with the
    // square of the distance (`sound_obj::CalcVolume_41A3F0`).
    assert_eq!(
        sounds[0].1.volume, 42,
        "the sound is quieter when it is far"
    );
    assert!(!sounds[0].1.double_rate, "the night club is not doubled");

    // The sound goes on for as long as the level.
    renderer.update_world(&map, 1.0 / 30.0);
    assert_eq!(
        renderer.script_sounds().len(),
        1,
        "the sound of the object goes on"
    );
}

/// The sound of a sound object is gone when the player is too far away.
#[test]
fn the_sound_of_an_object_is_gone_when_the_player_is_far_away() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // A night club twenty tiles away: too far (it is heard up to twelve and
    // a half tiles).
    renderer.set_script_sounds(&[crate::sounds::SoundObject {
        kind: 3,
        x: 150.5,
        y: 128.5,
        z: 2.0,
        instant: false,
    }]);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.script_sounds().is_empty(),
        "the night club is too far away to be heard"
    );
}

/// The vat of the level bubbles now and then.
///
/// `gObjSoundDelayKind7` counts the ticks between two bubbles, and the sound
/// starts over when the counter runs out.
#[test]
fn the_vat_bubbles_now_and_then() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // A vat (the kind 7 of the engine) next to the player.
    renderer.set_script_sounds(&[crate::sounds::SoundObject {
        kind: 7,
        x: 129.5,
        y: 128.5,
        z: 2.0,
        instant: false,
    }]);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The counter runs for the first time: the vat starts with a bubble.
    renderer.update_world(&map, 1.0 / 30.0);
    let events = renderer.take_script_sound_events();
    assert_eq!(events.len(), 1, "the vat bubbles");
    assert_eq!(events[0].2.entry, 148, "SFX_BUBBLE_1");
    // One tile of five: the loudness falls off with the square of the distance.
    assert_eq!(
        events[0].2.volume, 19,
        "the bubble is quieter when it is far"
    );

    // The bubbles are the sounds that play now and then: they are not loops.
    assert!(
        renderer.script_sounds().is_empty(),
        "the bubble is a sound that plays now and then"
    );

    // The next bubbles come when the counter runs out again.
    let mut bubbles = 0;
    for _ in 0..(22 * 4) {
        renderer.update_world(&map, 1.0 / 30.0);
        bubbles += renderer.take_script_sound_events().len();
    }
    assert!(
        bubbles > 1,
        "the vat bubbles again and again: {bubbles} bubbles"
    );
}

/// A sound object that plays once switches off.
///
/// `PLAY_INSTANT` (`objects::sound_object_type_2_279`,
/// `Object_5C::NewWithPedRefIdx_5299F0`) removes the object as soon as it is
/// created, so the engine plays the sound once.  The sounds of the three
/// levels all play forever; the mission scripts also create sounds that play
/// once.
#[test]
fn a_sound_that_plays_once_switches_off() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // The yeeha bomb (the kind 27) plays once.
    renderer.set_script_sounds(&[crate::sounds::SoundObject {
        kind: 27,
        x: 129.5,
        y: 128.5,
        z: 2.0,
        instant: true,
    }]);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer.update_world(&map, 1.0 / 30.0);
    let events = renderer.take_script_sound_events();
    assert_eq!(events.len(), 1, "the sound that plays once plays once");
    assert_eq!(events[0].2.entry, 164, "SFX_YEEHA_BOMB");

    // The sound is not played again.
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(
        renderer.take_script_sound_events().is_empty(),
        "the sound that plays once does not play again"
    );
    assert!(
        renderer.script_sounds().is_empty(),
        "the sound that plays once is not a loop"
    );
}

/// A level without a script has no sound objects.
#[test]
fn a_level_without_a_script_has_no_sound_objects() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(renderer.script_sounds().is_empty());
    assert!(renderer.take_script_sound_events().is_empty());
}

/// The sound objects of the level follow the player: the player walks and
/// the sound of the level goes with them.
#[test]
fn the_sounds_of_the_level_are_heard_when_the_player_walks() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // A power plant (the kind 42) is heard up to five tiles.
    renderer.set_script_sounds(&[crate::sounds::SoundObject {
        kind: 42,
        x: 134.5,
        y: 128.5,
        z: 2.0,
        instant: false,
    }]);
    // The player looks to the east, where the power plant stands.
    renderer.set_player(
        128.5,
        128.5,
        2.0,
        90.0,
        jumping_player_sprites(),
        Some(&map),
    );

    // The player is six tiles away: the power plant is silent.
    renderer.update_world(&map, 1.0 / 30.0);
    assert!(renderer.script_sounds().is_empty(), "too far");

    // The player walks to the power plant: it is heard.
    for _ in 0..60 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            1.0 / 30.0,
        );
        if !renderer.script_sounds().is_empty() {
            break;
        }
    }
    let sounds = renderer.script_sounds();
    assert_eq!(sounds.len(), 1, "the power plant is heard up close");
    assert_eq!(sounds[0].1.entry, 176, "SFX_POWER_PLANT");
}
