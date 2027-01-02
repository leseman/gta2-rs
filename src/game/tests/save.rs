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
        passed_flags: Vec::new(),
        kill_frenzies_passed: 0,
        secret_tokens_collected: 0,
        collected_tokens: Vec::new(),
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

/// The mission title of a save is cut to fit the save slot: a title that
/// fits stays as it is, a long one is cut and an ellipsis is added.
#[test]
fn the_mission_title_is_cut_to_fit() {
    assert_eq!(truncate_mission_title("TUTORIAL!"), "TUTORIAL!");
    let long = "A Very Long Mission Title Indeed";
    let cut = truncate_mission_title(long);
    assert!(cut.ends_with('…'), "the long title is cut with an ellipsis");
    assert!(
        cut.chars().count() <= SAVE_MISSION_TITLE_MAX,
        "the cut title fits the slot"
    );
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

/// The levels place the GTA2 tokens, so the collectable token is a real
/// part of the game and not just of the tests.
///
/// The token is the object `secret_token_266` (`objects::` in
/// `enums.hpp`), placed by the level scripts like the other pickups.
#[test]
fn the_levels_place_the_gta2_tokens() {
    let mut scripts = Vec::new();
    collect_scripts(data_dir().as_path(), &mut scripts);
    assert!(!scripts.is_empty(), "the levels are there");
    let mut tokens = 0;
    for path in scripts {
        let data = std::fs::read(&path).expect("the level script");
        let Some(script) = crate::scr::ScrFile::parse(&data) else {
            continue;
        };
        tokens += script.objects().iter().filter(|o| o.model == 266).count();
    }
    assert!(
        tokens > 0,
        "the levels place the GTA2 tokens (found {tokens})"
    );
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

/// A temporary directory for the saves of a test.
fn save_tmp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gta2_test_save_{name}_{:x}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A tiny script image: the commands by their base-pointer index, each
/// `(index, kind, cmd_next, operands)`.  The table holds the engine's
/// 6000 base pointers; offset 0 is "no command" (`GetBasePointer`), so
/// the data starts with eight padding bytes.
fn tiny_script(commands: &[(usize, u16, i16, &[u8])]) -> (Vec<u16>, Vec<u8>) {
    let mut base_pointers = vec![0u16; 6000];
    let mut data = vec![0u8; 8];
    for &(index, kind, next, operands) in commands {
        base_pointers[index] = data.len() as u16;
        data.extend_from_slice(&(index as i16).to_le_bytes());
        data.extend_from_slice(&kind.to_le_bytes());
        data.extend_from_slice(&next.to_le_bytes());
        data.extend_from_slice(&0i16.to_le_bytes());
        data.extend_from_slice(operands);
    }
    (base_pointers, data)
}

/// A renderer whose VM stands on a mission: the `DECLARE_MISSION` (240)
/// of the tiny script binds the mission flag counter, and the counter
/// stands at 1, so `IsOnMission()` reads true.
fn on_mission_renderer() -> MapRenderer {
    // 1: DECLARE_MISSION: the flag counter is 2 (the operand at 0xA, the
    //    operand bytes 2..4).
    // 2: the storage of the counter 2; its s32 at +8 is the flag.
    let mut decl = vec![0u8; 4];
    decl[2..4].copy_from_slice(&2u16.to_le_bytes());
    let (base_pointers, mut data) = tiny_script(&[(1, 240, 2, &decl), (2, 21, -1, &[0, 0, 0, 0])]);
    let flag_off = base_pointers[2] as usize + 8;
    data[flag_off..flag_off + 4].copy_from_slice(&1i32.to_le_bytes());
    let mut renderer = crate::renderer::test_map_renderer();
    // `set_script_manager` runs the declaration pass (the flag binds)
    // and starts the level thread; the script has no LEVELSTART, so no
    // thread runs.
    renderer.set_script_manager(crate::script::ScriptManager::new(base_pointers, data));
    assert!(renderer.is_on_mission(), "the mission flag stands");
    renderer
}

/// A renderer whose VM runs a kill frenzy: the level thread of the tiny
/// script reaches its `START_BASIC_KF` (422), which arms the frenzy.
fn frenzy_renderer() -> MapRenderer {
    // 1: LEVELSTART: the level thread starts at 2.
    // 2: START_BASIC_KF: every operand defaults to 0; the frenzy starts
    //    and the thread ends.
    let (base_pointers, data) = tiny_script(&[(1, 59, 2, &[]), (2, 422, -1, &[0u8; 16])]);
    let mut vm = crate::script::ScriptManager::new(base_pointers, data);
    vm.start_level();
    for _ in 0..10 {
        if vm.active_thread_count() == 0 {
            break;
        }
        vm.tick();
    }
    assert!(vm.is_kill_frenzy_active(), "the kill frenzy runs");
    let mut renderer = crate::renderer::test_map_renderer();
    // `set_script_manager` starts the level again; the frenzy is already
    // armed, so the second start re-arms its trigger and keeps it.
    renderer.set_script_manager(vm);
    assert!(
        renderer.is_kill_frenzy_active(),
        "the kill frenzy runs in the renderer"
    );
    renderer
}

/// The save is refused while a mission runs (`Handle_DO_SAVE_GAME`: the
/// `svmiss` brief, no save); the pause menu greys the entry out
/// (`can_save_game`).
#[test]
fn the_save_is_refused_while_a_mission_runs() {
    let mut app = test_app();
    app.save_root = save_tmp_dir("mission");
    assert!(app.can_save_game(), "no job runs yet");
    app.map_renderer = Some(on_mission_renderer());
    assert!(!app.can_save_game(), "the mission refuses the save");
    app.write_save_slot(0);
    assert!(
        save::read_slot(&app.save_root, 0).unwrap().is_none(),
        "nothing was saved"
    );
    assert!(
        app.status.contains("Cannot save"),
        "the refusal is said: {}",
        app.status
    );
    let _ = std::fs::remove_dir_all(&app.save_root);
}

/// The save is refused while a kill frenzy runs, like while a mission
/// does.
#[test]
fn the_save_is_refused_while_a_kill_frenzy_runs() {
    let mut app = test_app();
    app.save_root = save_tmp_dir("frenzy");
    app.map_renderer = Some(frenzy_renderer());
    assert!(!app.can_save_game(), "the kill frenzy refuses the save");
    app.write_save_slot(0);
    assert!(
        save::read_slot(&app.save_root, 0).unwrap().is_none(),
        "nothing was saved"
    );
    let _ = std::fs::remove_dir_all(&app.save_root);
}

/// The save keeps the GTA2 tokens of the level: the count collected and
/// the variables of the collected tokens, besides the weapons and the
/// health.
#[test]
fn the_save_keeps_the_gta2_tokens() {
    let mut app = test_app();
    app.save_root = save_tmp_dir("tokens");
    let mut renderer = crate::renderer::test_map_renderer();
    renderer.restore_secret_tokens(3, &[4, 9, 11]);
    app.map_renderer = Some(renderer);
    assert!(app.can_save_game(), "no job runs");
    app.write_save_slot(0);

    let save = save::read_slot(&app.save_root, 0)
        .expect("the slot reads")
        .expect("the save exists");
    assert_eq!(save.secret_tokens_collected, 3, "the count is saved");
    assert_eq!(
        save.collected_tokens,
        vec![4, 9, 11],
        "the tokens are saved"
    );
    assert_eq!(save.health, 100, "the health is saved");
    let _ = std::fs::remove_dir_all(&app.save_root);
}
