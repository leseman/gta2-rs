//! The tests of the saves of the game and of the scripts of the levels.

use super::common::*;
use crate::game::*;

#[test]
fn weapons_round_trip_through_save() {
    use crate::weapons::{PlayerWeapons, WeaponType};

    let mut weapons = PlayerWeapons::new();
    weapons.add_weapon_with_ammo(WeaponType::Pistol, 2);
    weapons.add_weapon_with_ammo(WeaponType::Shotgun, 3);
    weapons.select_next();

    let (saved, current) = capture_weapons(&weapons);
    let mut save = save::SaveGame {
        format: save::SAVE_FORMAT,
        game_version: "test".into(),
        saved_at_unix: 0,
        saved_at: String::new(),
        play: save::SavedPlayMode::Area(0),
        mission: None,
        health: 100,
        armour: 0,
        score: 0,
        clock: 0.0,
        weapons: saved,
        current_weapon: current,
        script_counters: Vec::new(),
        dead_phones: Vec::new(),
    };

    let restored = restore_weapons(&save);
    assert_eq!(
        restored.weapon(WeaponType::Pistol).unwrap().ammo(),
        weapons.weapon(WeaponType::Pistol).unwrap().ammo()
    );
    assert_eq!(
        restored.weapon(WeaponType::Shotgun).unwrap().ammo(),
        weapons.weapon(WeaponType::Shotgun).unwrap().ammo()
    );
    assert_eq!(restored.current_index(), weapons.current_index());
    assert_eq!(restored.weapon(WeaponType::Smg).unwrap().ammo(), 0);

    // A save with no weapons loads as unarmed.
    save.weapons.clear();
    let empty = restore_weapons(&save);
    assert_eq!(empty.current_index(), -1);
}

/// The electro baton is a legacy weapon: no level places its pickup.
///
/// The weapon pickups are the models 200 to 227 (`Ped::HandlePickupCollision_45DE80`),
/// the weapon is the model minus 200.  The model 207 - the electro baton -
/// is in none of the levels, so the game never hands the weapon out.
#[test]
fn no_level_places_the_electro_baton() {
    let mut scripts = Vec::new();
    collect_scripts(data_dir().as_path(), &mut scripts);
    assert!(!scripts.is_empty(), "the levels are there");
    for path in scripts {
        let data = std::fs::read(&path).expect("the level script");
        let Some(script) = crate::scr::ScrFile::parse(&data) else {
            continue;
        };
        for object in script.objects() {
            assert_ne!(
                object.model,
                207,
                "{} places the electro baton",
                path.display()
            );
        }
    }
}

/// The infinity sign of the infinite ammo is drawn with the standard font.
///
/// The bitmap font of the original game does not have the character, so
/// the characters it is missing are drawn with the standard font of egui.
#[test]
fn the_standard_font_has_the_infinity_sign() {
    let ctx = egui::Context::default();
    let font_id = egui::FontId::proportional(20.0);
    // The fonts are built in the first frame.
    let mut has_sign = false;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ctx| {
        has_sign = ctx.fonts_mut(|f| f.has_glyph(&font_id, '\u{221e}'));
    });
    output.textures_delta.clear();
    assert!(
        has_sign,
        "the infinity sign can be drawn with the standard font"
    );

    // The bitmap font of the game does not have the sign itself - that is
    // why the standard font is needed behind it.  The style file of the
    // original game is not part of the repository, so the test is skipped
    // when the game is not installed.
    let root = game_root();
    let Some(mut font) = load_menu_font(&root) else {
        eprintln!("the game is not installed; the test is skipped");
        return;
    };
    assert!(
        !font.has_glyph(&ctx, 0, '\u{221e}'),
        "the bitmap font of the game has the infinity sign after all"
    );
}
