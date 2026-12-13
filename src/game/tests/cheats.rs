//! The tests of the cheat codes of the game.

use super::common::*;
use crate::game::*;

/// Every cheat code is matched by its letters.
#[test]
fn the_cheat_codes_are_matched_by_their_letters() {
    for (code, expected) in Cheat::ALL {
        let mut buffer = CheatBuffer::default();
        assert_eq!(
            type_cheat(&mut buffer, code),
            Some(*expected),
            "the code {code} does not fire"
        );
        // The buffer is empty again: the next letter starts a new code.
        assert_eq!(buffer.push('x'), None);
    }
}

/// The cheat codes are not case sensitive.
#[test]
fn the_cheat_codes_are_not_case_sensitive() {
    let mut buffer = CheatBuffer::default();
    assert_eq!(
        type_cheat(&mut buffer, "GoDoFgTa"),
        Some(Cheat::GodOfGta),
        "the code fires whatever case it is typed in"
    );
}

/// A letter that does not fit a code starts the code over.
#[test]
fn a_wrong_letter_starts_the_cheat_code_over() {
    let mut buffer = CheatBuffer::default();
    assert_eq!(type_cheat(&mut buffer, "godxofgta"), None);
    assert_eq!(type_cheat(&mut buffer, "godofgta"), Some(Cheat::GodOfGta));
}

/// A cheat code typed in the game fires.
#[test]
fn a_cheat_code_typed_in_the_game_fires() {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    for key in [
        egui::Key::G,
        egui::Key::O,
        egui::Key::D,
        egui::Key::O,
        egui::Key::F,
        egui::Key::G,
        egui::Key::T,
        egui::Key::A,
    ] {
        // The key is pressed and released again: egui marks the press of a
        // key that is still down as a repeat, and a repeat is not a letter.
        input.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        input.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
    }

    let mut buffer = CheatBuffer::default();
    let mut fired = None;
    let mut output = ctx.run_ui(input, |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            for ch in typed_chars_this_frame(ui) {
                if let Some(cheat) = buffer.push(ch) {
                    fired = Some(cheat);
                }
            }
        });
    });
    output.textures_delta.clear();
    assert_eq!(fired, Some(Cheat::GodOfGta));
}

/// A cheat code that is recognised plays the sound of the front end.
///
/// The cheats of the rebuild are entered while the game is running, so the
/// sound is played there and not in the menus.
#[test]
fn a_cheat_code_that_is_recognised_plays_the_cheat_sound() {
    let mut app = test_app();
    let chars: Vec<char> = "godofgta".chars().collect();
    let fired = app.apply_typed_cheats(&chars);
    assert_eq!(fired, vec![Cheat::GodOfGta]);
    assert!(
        app.sfx
            .played()
            .contains(&PlayedSound::FrontEnd(SfxId::Cheat)),
        "the sound of the cheat is played"
    );
}

/// Letters that do not complete a cheat code do not play a sound.
#[test]
fn letters_that_do_not_complete_a_cheat_code_play_no_sound() {
    let mut app = test_app();
    let chars: Vec<char> = "godxofgta".chars().collect();
    let fired = app.apply_typed_cheats(&chars);
    assert!(fired.is_empty(), "the code does not fire");
    assert!(
        app.sfx.played().is_empty(),
        "no sound is played for a code that does not fire"
    );
}

/// The old names of the sounds lead to the sounds of the bank.
#[test]
fn the_old_names_of_the_sounds_lead_to_the_sounds() {
    for sound in SfxId::ALL {
        let app = test_app();
        app.play_sfx(sound.legacy_name());
        assert_eq!(
            app.sfx.played(),
            vec![PlayedSound::FrontEnd(*sound)],
            "{} does not lead to its sound",
            sound.legacy_name()
        );
    }
}

/// `GODOFGTA` gives every weapon the maximum amount of ammo.
#[test]
fn godofgta_gives_every_weapon_the_maximum_ammo() {
    use crate::weapons::{PlayerWeapons, WeaponType};

    let mut player = test_player();
    apply_cheat(Cheat::GodOfGta, &mut player);

    for index in 0..PlayerWeapons::ped_weapon_count() as u8 {
        let Some(kind) = WeaponType::from_index(index) else {
            continue;
        };
        let Some(weapon) = player.weapons.weapon(kind) else {
            continue;
        };
        if kind.default_ammo() == 0 {
            // The weapons the engine never hands out stay out of the list.
            assert_eq!(weapon.clips(), 0, "{:?} has no ammo", kind);
            continue;
        }
        assert_eq!(
            weapon.clips(),
            crate::weapons::MAX_PED_AMMO_CLIPS,
            "{:?} has the maximum ammo",
            kind
        );
    }
}

/// `DANISGOD` adds $200,000 and `MUCHCASH` adds $500,000.
#[test]
fn the_money_cheats_add_money() {
    let mut player = test_player();
    apply_cheat(Cheat::DanisGod, &mut player);
    assert_eq!(player.score(), 200_000);
    apply_cheat(Cheat::MuchCash, &mut player);
    assert_eq!(player.score(), 700_000);
}

/// `IAMDAVEJ` sets the score to the maximum.
#[test]
fn iamdavej_sets_the_maximum_score() {
    let mut player = test_player();
    apply_cheat(Cheat::IamDaveJ, &mut player);
    assert_eq!(player.score(), crate::renderer::MAX_SCORE);
    assert_eq!(player.score(), 9_999_999);
}

/// The money never goes past the maximum.
#[test]
fn the_money_never_goes_past_the_maximum() {
    let mut player = test_player();
    apply_cheat(Cheat::IamDaveJ, &mut player);
    apply_cheat(Cheat::MuchCash, &mut player);
    assert_eq!(player.score(), crate::renderer::MAX_SCORE);
}

/// `DAVEMOON` gives the pistol, the dual pistol and the machine gun the
/// maximum amount of ammo.
#[test]
fn davemoon_gives_three_weapons_the_maximum_ammo() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    apply_cheat(Cheat::DaveMoon, &mut player);

    for kind in [WeaponType::Pistol, WeaponType::DualPistol, WeaponType::Smg] {
        let weapon = player.weapons.weapon(kind).expect("the weapon");
        assert_eq!(
            weapon.clips(),
            crate::weapons::MAX_PED_AMMO_CLIPS,
            "{:?} has the maximum ammo",
            kind
        );
    }
    // The other weapons stay empty.
    let shotgun = player
        .weapons
        .weapon(WeaponType::Shotgun)
        .expect("the weapon");
    assert_eq!(shotgun.clips(), 0, "the shotgun is not given");
}

/// `VOLTFEST` gives the electro gun infinite ammo and `FLAMEON` the
/// flamethrower.
#[test]
fn the_infinite_ammo_cheats_give_infinite_ammo() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    apply_cheat(Cheat::VoltFest, &mut player);
    let gun = player
        .weapons
        .weapon(WeaponType::ElectroGun)
        .expect("the weapon");
    assert!(gun.is_infinite_ammo());
    assert_eq!(gun.clips(), 0xFF);

    apply_cheat(Cheat::FlameOn, &mut player);
    let flamethrower = player
        .weapons
        .weapon(WeaponType::Flamethrower)
        .expect("the weapon");
    assert!(flamethrower.is_infinite_ammo());
}

/// A weapon with infinite ammo keeps it when the ammo is filled up.
#[test]
fn a_full_ammo_cheat_keeps_the_infinite_ammo() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    apply_cheat(Cheat::VoltFest, &mut player);
    apply_cheat(Cheat::GodOfGta, &mut player);
    let gun = player
        .weapons
        .weapon(WeaponType::ElectroGun)
        .expect("the weapon");
    assert!(gun.is_infinite_ammo(), "infinite is more than the maximum");
}

/// The codes that change the dummy peds.
///
/// `BUCKFAST` makes them muggers, `NEKKID` naked and `LASVEGAS` elvises.
#[test]
fn the_cheat_codes_change_the_look_of_the_dummy_peds() {
    use crate::renderer::DummyLook;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    assert_eq!(cheats.dummy_look(), None, "there is no cheat at the start");

    cheats.apply(Cheat::BuckFast, &mut player);
    assert_eq!(cheats.dummy_look(), Some(DummyLook::Mugger));

    cheats.apply(Cheat::Nekkid, &mut player);
    assert_eq!(
        cheats.dummy_look(),
        Some(DummyLook::Naked),
        "the last code wins"
    );

    cheats.apply(Cheat::LasVegas, &mut player);
    assert_eq!(cheats.dummy_look(), Some(DummyLook::Elvis));
}

/// `SCHURULZ` gives the double damage power-up that never wears off,
/// `RSJABBER` the invulnerability and `HUNSRUS` the invisibility.
#[test]
fn the_powerup_cheats_give_the_powerups_forever() {
    use crate::renderer::PowerUp;

    let mut player = test_player();
    let mut cheats = CheatState::default();

    cheats.apply(Cheat::Schurulz, &mut player);
    assert!(
        player.powerups.is_infinite(PowerUp::DoubleDamage),
        "the double damage never wears off"
    );
    assert!(player.powerups.is_active(PowerUp::DoubleDamage));

    cheats.apply(Cheat::Rsjabber, &mut player);
    assert!(
        player.powerups.is_infinite(PowerUp::Invulnerability),
        "the invulnerability never wears off"
    );
    assert!(player.is_invulnerable(), "the player cannot be hurt");

    cheats.apply(Cheat::Hunsrus, &mut player);
    assert!(
        player.powerups.is_infinite(PowerUp::Invisibility),
        "the invisibility never wears off"
    );
    assert!(player.is_invisible(), "the player is invisible");
}

/// The power-up cheats stay on when the player goes to another area.
///
/// The player entity is built again for the new area, so the power-ups of
/// the cheat codes are given to the new player.
#[test]
fn the_powerup_cheats_stay_on_when_the_area_changes() {
    use crate::renderer::PowerUp;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::Schurulz, &mut player);
    cheats.apply(Cheat::Hunsrus, &mut player);

    // The player of the next area.
    let mut new_player = test_player();
    cheats.apply_to_player(&mut new_player);

    assert!(new_player.powerups.is_infinite(PowerUp::DoubleDamage));
    assert!(new_player.powerups.is_infinite(PowerUp::Invisibility));
    assert!(new_player.is_invisible());
}

/// `NOMORECHEATING` takes the power-ups of the cheat codes away.
#[test]
fn nomorecheating_takes_the_powerups_away() {
    use crate::renderer::PowerUp;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::Schurulz, &mut player);
    cheats.apply(Cheat::Rsjabber, &mut player);
    cheats.apply(Cheat::Hunsrus, &mut player);

    cheats.apply(Cheat::NoMoreCheating, &mut player);

    assert!(!player.powerups.is_infinite(PowerUp::DoubleDamage));
    assert!(!player.powerups.is_infinite(PowerUp::Invulnerability));
    assert!(!player.powerups.is_infinite(PowerUp::Invisibility));
    assert!(!player.is_invulnerable(), "the player can be hurt again");
    assert!(!player.is_invisible(), "the player is visible again");
}

/// `NOMORECHEATING` undoes the codes that were entered before.
#[test]
fn nomorecheating_undoes_the_cheat_codes() {
    use crate::weapons::WeaponType;

    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::BuckFast, &mut player);
    cheats.apply(Cheat::VoltFest, &mut player);

    {
        let gun = player
            .weapons
            .weapon(WeaponType::ElectroGun)
            .expect("the weapon");
        assert!(gun.is_infinite_ammo(), "the electro gun has infinite ammo");
    }

    cheats.apply(Cheat::NoMoreCheating, &mut player);

    assert_eq!(
        cheats.dummy_look(),
        None,
        "the dummy peds are ordinary again"
    );
    let gun = player
        .weapons
        .weapon(WeaponType::ElectroGun)
        .expect("the weapon");
    assert!(!gun.is_infinite_ammo(), "the infinite ammo is taken away");
    assert_eq!(
        gun.clips(),
        crate::weapons::MAX_PED_AMMO_CLIPS,
        "the weapon is full instead of infinite"
    );
}

/// The money the player has earned stays when the cheats are undone.
#[test]
fn the_money_stays_when_the_cheats_are_undone() {
    let mut player = test_player();
    let mut cheats = CheatState::default();
    cheats.apply(Cheat::MuchCash, &mut player);
    cheats.apply(Cheat::NoMoreCheating, &mut player);
    assert_eq!(player.score(), 500_000);
}

/// A cheat code typed during the game reaches the peds.
///
/// The letters are typed as key events, the way a player types them.
#[test]
fn a_cheat_code_typed_in_the_game_changes_the_peds() {
    use crate::renderer::DummyLook;

    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(3));
    // The map is not loaded in the test, so the game does not try to load it.
    app.map_load_attempted = true;

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    for key in [
        egui::Key::B,
        egui::Key::U,
        egui::Key::C,
        egui::Key::K,
        egui::Key::F,
        egui::Key::A,
        egui::Key::S,
        egui::Key::T,
    ] {
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
    }

    let mut output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.show_playing(ui));
    });
    output.textures_delta.clear();

    assert_eq!(
        app.cheats.dummy_look(),
        Some(DummyLook::Mugger),
        "the code changes the look of the dummy peds"
    );
    let renderer = app.map_renderer.as_ref().expect("the renderer");
    assert_eq!(
        renderer.dummy_look(),
        Some(DummyLook::Mugger),
        "the renderer gives the new look to the peds that come after"
    );
}

/// A power-up cheat code typed in the game reaches the player.
///
/// The letters are typed as key events, the way a player types them.
#[test]
fn a_powerup_cheat_code_typed_in_the_game_reaches_the_player() {
    use crate::renderer::PowerUp;

    let mut app = test_app();
    app.map_renderer = Some(renderer_in_car(3));
    // The map is not loaded in the test, so the game does not try to load it.
    app.map_load_attempted = true;

    let ctx = egui::Context::default();
    let mut raw = egui::RawInput::default();
    raw.screen_rect = Some(egui::Rect::from_min_max(
        egui::Pos2::ZERO,
        egui::pos2(VIEWPORT.x, VIEWPORT.y),
    ));
    for key in [
        egui::Key::S,
        egui::Key::C,
        egui::Key::H,
        egui::Key::U,
        egui::Key::R,
        egui::Key::U,
        egui::Key::L,
        egui::Key::Z,
    ] {
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
        raw.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Default::default(),
        });
    }

    let mut output = ctx.run_ui(raw, |ui| {
        egui::CentralPanel::default().show(ui, |ui| app.show_playing(ui));
    });
    output.textures_delta.clear();

    let renderer = app.map_renderer.as_ref().expect("the renderer");
    let player = renderer.player().expect("the player");
    assert!(
        player.powerups.is_infinite(PowerUp::DoubleDamage),
        "the double damage never wears off"
    );
}
