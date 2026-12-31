//! The tests of the car shops and the car weapons.

use super::common::*;
use crate::renderer::peds::PED_GRAPHIC_CIVILIAN;
use crate::renderer::*;

/// A renderer whose player sits in a car on a shop of the given type,
/// with the given money.  The real style file: the shops need the
/// sprites and the remaps of the city.
fn shop_renderer(shop_type: u8, score: u32) -> Option<MapRenderer> {
    std::fs::read(crate::test_data::data_file("wil.sty")).ok()?;
    let mut renderer = test_renderer_with_sty();
    renderer.set_model_physics(vec![handling_of(13)]);
    let mut car = test_car(128.5, 128.5, 0.25, 0.5);
    car.z = 2.0;
    renderer.parked_cars.push(car);
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    renderer.player_mut().expect("the player").set_score(score);
    // The shop of the type sits under the car.
    let mut shop = test_script_object(130, 128.5, 128.5);
    shop.z = 2.0;
    shop.param = shop_type;
    renderer.script_objects.push(shop);
    Some(renderer)
}

/// Move the car of the player (and its physics) to a place.
fn move_car(renderer: &mut MapRenderer, x: f32, y: f32) {
    let car = &mut renderer.parked_cars[0];
    car.x = x;
    car.y = y;
    if let Some(physics) = car.physics.as_mut() {
        physics.place(x, y, car.rotation);
    }
    if let Some(player) = renderer.player.as_mut() {
        player.x = x;
        player.y = y;
    }
}

/// The car weapon of a kind on the car of the player.
fn car_weapon(
    renderer: &MapRenderer,
    kind: crate::weapons::WeaponType,
) -> Option<crate::weapons::Weapon> {
    let slot = kind.index() as usize - crate::weapons::WeaponType::CarBomb.index() as usize;
    renderer.parked_cars[0].car_weapons[slot]
}

/// The whole path through the player controls: buy the machine gun at
/// the shop, cycle to it with the next-weapon button through
/// `update_player`, and fire it with the attack button.  (Reported: the
/// bought weapons never appeared and could not be used.)
#[test]
fn a_bought_car_weapon_can_be_selected_and_fired_with_the_controls() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 30_000) else {
        return; // The game data is not there.
    };
    renderer.screen_rect = ped_screen();
    // Buy it by driving over the shop.
    renderer.tick_world(&map, 0.05, true);
    let weapon = car_weapon(&renderer, crate::weapons::WeaponType::CarSmg)
        .expect("the machine gun was bought");
    assert!(weapon.has_ammo(), "the bought weapon has ammo");
    // Buying selects the weapon at once (`add_car_weapon` calls
    // `SetWeapon`), and the brief of the purchase is queued.
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::CarSmg),
        "the bought weapon is selected at once"
    );
    assert_eq!(
        renderer.take_brief_text(),
        Some(("bdone".to_string(), 25_000, None)),
        "the brief of the purchase is queued"
    );
    // Cycling away and back through the controls works too.
    renderer.update_player(
        crate::renderer::PlayerInput {
            next_weapon: true,
            ..Default::default()
        },
        &map,
        0.05,
    );
    assert_eq!(
        renderer.selected_car_weapon, None,
        "cycling on wraps to the empty hands"
    );
    renderer.update_player(
        crate::renderer::PlayerInput {
            prev_weapon: true,
            ..Default::default()
        },
        &map,
        0.05,
    );
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::CarSmg),
        "cycling back selects the car machine gun again"
    );
    // The attack button fires it: bullets leave the car and the ammo drops.
    renderer.update_player(
        crate::renderer::PlayerInput {
            attack: true,
            ..Default::default()
        },
        &map,
        0.05,
    );
    for _ in 0..10 {
        renderer.update_player(
            crate::renderer::PlayerInput {
                attack: true,
                ..Default::default()
            },
            &map,
            0.05,
        );
    }
    assert!(
        !renderer.bullets.is_empty(),
        "the car machine gun fired bullets"
    );
    let weapon = car_weapon(&renderer, crate::weapons::WeaponType::CarSmg).expect("the weapon");
    assert!(weapon.ammo() < 100, "firing spent ammo: {}", weapon.ammo());

    // The punch animation never starts under the driver: the attack
    // button feeds the car weapons, not the fists.
    let player = renderer.player().expect("the player");
    assert!(
        !matches!(
            player.anim,
            crate::renderer::player::PlayerAnim::Punching(_)
        ),
        "the driver does not punch with the car weapon selected"
    );
    // The movement keys do not walk the ped in the car: the car is
    // driven by the car input, `update_player` only carries the attack
    // and the weapon buttons.
    let (x0, y0) = (player.x, player.y);
    renderer.update_player(
        crate::renderer::PlayerInput {
            forward: true,
            strafe_left: true,
            ..Default::default()
        },
        &map,
        0.05,
    );
    let player = renderer.player().expect("the player");
    assert!(
        (player.x - x0).abs() < 0.001 && (player.y - y0).abs() < 0.001,
        "the ped does not walk in the car: ({}, {}) -> ({}, {})",
        x0,
        y0,
        player.x,
        player.y
    );
}

/// A shop the player cannot afford answers with the brief "nspraya"
/// and sells nothing (`Car::ShowCantAffordMessage_443AB0`).
#[test]
fn a_shop_answers_cant_afford_when_the_money_is_short() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 1_000) else {
        return; // The game data is not there.
    };
    renderer.tick_world(&map, 0.05, true);
    assert!(
        car_weapon(&renderer, crate::weapons::WeaponType::CarSmg).is_none(),
        "nothing was bought"
    );
    assert_eq!(
        renderer.take_brief_text(),
        Some(("nspraya".to_string(), 25_000, None)),
        "the cant-afford brief is queued with the cost"
    );
    assert_eq!(
        renderer.player().expect("the player").score(),
        1_000,
        "the money was not taken"
    );
}

/// A weapon that is full is not bought again: the brief "arig"
/// (`Car::BuyCarWeapon_4438C0`).
#[test]
fn a_full_weapon_answers_already_rigged() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 100_000) else {
        return; // The game data is not there.
    };
    // Fill the machine gun to its capacity before the shop visit.
    let slot = crate::weapons::WeaponType::CarSmg.index() as usize
        - crate::weapons::WeaponType::CarBomb.index() as usize;
    let mut weapon = crate::weapons::Weapon::new(crate::weapons::WeaponType::CarSmg);
    weapon.add_ammo_capped(99);
    renderer.parked_cars[0].car_weapons[slot] = Some(weapon);
    renderer.tick_world(&map, 0.05, true);
    assert_eq!(
        renderer.take_brief_text(),
        Some(("arig".to_string(), -1, None)),
        "the already-rigged brief is queued"
    );
    assert_eq!(
        renderer.player().expect("the player").score(),
        100_000,
        "the money was not taken"
    );
}

/// Buying a car weapon charges its price and fills ten clips
/// (`Car::BuyCarWeapon_4438C0`).
#[test]
fn a_car_shop_sells_car_weapons() {
    let map = walkable_flat_map();
    // The machine gun shop (250) for 25000.
    let Some(mut renderer) = shop_renderer(250, 30_000) else {
        return; // The game data is not there.
    };
    renderer.tick_world(&map, 0.05, true);
    let weapon = car_weapon(&renderer, crate::weapons::WeaponType::CarSmg)
        .expect("the machine gun was bought");
    assert_eq!(weapon.ammo(), 100, "ten clips of a hundred rounds");
    assert_eq!(
        renderer.player().expect("the player").score(),
        5_000,
        "the price was charged"
    );
    assert_eq!(
        renderer.take_shop_sounds(),
        vec![64],
        "the shop sound plays"
    );

    // The bomb shop (254) for 5000: one bomb.
    let Some(mut renderer) = shop_renderer(254, 5_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    let weapon =
        car_weapon(&renderer, crate::weapons::WeaponType::CarBomb).expect("the bomb was bought");
    assert_eq!(weapon.ammo(), 10, "one clip of one bomb");
    assert_eq!(renderer.player().expect("the player").score(), 0);
}

/// A weapon that cannot be afforded is not sold
/// (`Car::BuyCarWeapon_4438C0`, the "nspraya" brief).
#[test]
fn a_car_shop_sells_nothing_the_player_cannot_afford() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(252, 100) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    assert!(
        car_weapon(&renderer, crate::weapons::WeaponType::CarMines).is_none(),
        "no mines were bought"
    );
    assert_eq!(
        renderer.player().expect("the player").score(),
        100,
        "the money stayed"
    );
    assert!(
        renderer.take_shop_sounds().is_empty(),
        "no shop sound plays"
    );
}

/// A respray repaints the car, repairs it and clears the wanted level
/// (`Car::ResprayOrChangePlates_443AE0`).
#[test]
fn a_respray_repaints_repairs_and_clears_the_wanted_level() {
    let map = walkable_flat_map();
    // The respray shop with the remap 10; the car (model 13) has remaps.
    let Some(mut renderer) = shop_renderer(10, 10_000) else {
        return;
    };
    let car = &renderer.parked_cars[0];
    assert_eq!(car.remap, 255, "the car has its own palette");
    renderer.set_wanted_level(2);
    renderer.damage_car(0, 5_000);
    assert!(
        renderer.parked_cars[0].damage.damage > 0,
        "the car is damaged"
    );

    renderer.tick_world(&map, 0.05, true);

    let car = &renderer.parked_cars[0];
    assert_eq!(car.remap, 10, "the car wears the shop colour");
    assert_eq!(car.damage.damage, 0, "the damage is repaired");
    assert_eq!(
        renderer.player().expect("the player").score(),
        5_000,
        "the respray was charged"
    );
    assert_eq!(renderer.wanted_level, 0, "the wanted level is gone");
    assert_eq!(renderer.wanted_points, 0, "the wanted points are gone");
    assert_eq!(
        renderer.take_shop_sounds(),
        vec![67],
        "the spray sound plays"
    );
}

/// The plates shop (253) and a respray shop of the car's own colour
/// only clean the plates: no repaint, but the wanted level goes and
/// the damage is repaired (`Car::ResprayOrCleanPlates_443BD0`).
#[test]
fn clean_plates_spray_does_not_repaint() {
    let map = walkable_flat_map();
    for shop_type in [253u8, 255] {
        let Some(mut renderer) = shop_renderer(shop_type, 10_000) else {
            return;
        };
        renderer.set_wanted_level(1);
        renderer.tick_world(&map, 0.05, true);
        assert_eq!(
            renderer.parked_cars[0].remap, 255,
            "shop {shop_type} does not repaint"
        );
        assert_eq!(
            renderer.wanted_level, 0,
            "shop {shop_type} clears the wanted level"
        );
        assert_eq!(
            renderer.take_shop_sounds(),
            vec![66],
            "shop {shop_type} plays the plates sound"
        );
    }
}

/// The car machine gun fires from the front corners of the car while
/// the attack button is held (`Weapon::car_smg_5E2940`).
#[test]
fn the_car_machine_gun_fires_from_the_car() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 30_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    // The bought machine gun is selected; hold the attack button.
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::CarSmg),
        "the machine gun is selected"
    );
    renderer.player_mut().expect("the player").attacking = true;
    renderer.tick_world(&map, 0.05, true);
    assert!(
        renderer.bullets.len() >= 2,
        "two bullets leave the front corners: {} in flight",
        renderer.bullets.len()
    );
    let weapon =
        car_weapon(&renderer, crate::weapons::WeaponType::CarSmg).expect("the machine gun");
    assert_eq!(weapon.ammo(), 99, "one round for the volley");
}

/// A mine dropped behind the car goes off under the next car or ped
/// that touches it (`Weapon::car_mine_5E2550`).
#[test]
fn a_dropped_mine_explodes_under_the_next_car() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(252, 60_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    renderer.player_mut().expect("the player").attacking = true;
    renderer.tick_world(&map, 0.05, true);
    assert_eq!(renderer.dropped.len(), 1, "the mine was dropped");
    let mine = &renderer.dropped[0];
    assert_eq!(
        mine.kind,
        crate::renderer::combat::DroppedKind::Mine,
        "it is a mine"
    );
    let (mx, my, mz) = (mine.x, mine.y, mine.z);

    // The car drives away; a ped walks over the mine.
    move_car(&mut renderer, 138.5, 128.5);
    renderer.peds.push(test_ped(mx, my, mz, 0.0));
    renderer.tick_world(&map, 0.05, true);

    assert!(renderer.dropped.is_empty(), "the mine went off");
    // The small blast (`Char::HandlePedObjectHit` with `mine_10`) throws
    // the ped into the lethal fall; the fall takes its ticks to finish
    // (and the corpse is cleaned up in the same span).
    for _ in 0..300 {
        if renderer.peds.first().is_none_or(|ped| ped.health == 0) {
            break;
        }
        renderer.tick_world(&map, 0.05, true);
    }
    assert!(
        renderer.peds.first().is_none_or(|ped| ped.health == 0),
        "the ped on the mine died"
    );
}

/// A mine under a car destroys the car with the direct 32000
/// (`Car::HandleCarHitByObject` case `mine_10`) - and the car's own item
/// blast follows at the car, with no small blast at the mine.
#[test]
fn a_dropped_mine_under_a_car_destroys_it() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(252, 60_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    renderer.player_mut().expect("the player").attacking = true;
    renderer.tick_world(&map, 0.05, true);
    assert_eq!(renderer.dropped.len(), 1, "the mine was dropped");
    let (mx, my) = (renderer.dropped[0].x, renderer.dropped[0].y);

    // Drive back over the mine.
    renderer.player_mut().expect("the player").attacking = false;
    move_car(&mut renderer, mx, my);
    renderer.tick_world(&map, 0.05, true);

    assert!(renderer.dropped.is_empty(), "the mine went off");
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car that touched the mine is destroyed"
    );
    assert!(
        renderer
            .blasts
            .iter()
            .any(|blast| blast.radius == 1.0 && blast.by_player),
        "the car's item blast credits the mine layer: {:?}",
        renderer.blasts
    );
    assert!(
        !renderer.blasts.iter().any(|blast| blast.radius == 0.5),
        "no small blast at the mine when the car is destroyed"
    );
}

/// An oil slick dropped behind the car spins out the car that drives
/// over it (`CarPhysics::SpinOutOnOil_559C30`).
#[test]
fn a_dropped_oil_slick_spins_the_car_out() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(251, 20_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    renderer.player_mut().expect("the player").attacking = true;
    renderer.tick_world(&map, 0.05, true);
    assert_eq!(renderer.dropped.len(), 1, "the oil was dropped");
    assert_eq!(
        renderer.dropped[0].kind,
        crate::renderer::combat::DroppedKind::Oil,
        "it is an oil slick"
    );
    let (ox, oy) = (renderer.dropped[0].x, renderer.dropped[0].y);

    // Drive back over the slick.
    renderer.player_mut().expect("the player").attacking = false;
    move_car(&mut renderer, ox, oy);
    renderer.tick_world(&map, 0.05, true);

    assert!(
        renderer.parked_cars[0]
            .physics
            .as_ref()
            .is_some_and(|p| p.oil_spin_timer > 0 && p.oil_spin_dir != 0),
        "the car spins on the oil"
    );
}

/// The car bomb is a **timed** bomb (`Weapon::car_bomb_5E...`,
/// `Car::FireCarBomb_441...`): one press attaches it and starts its
/// fuse, and it sets the car off when the fuse runs out - there is no
/// manual detonation in the engine
/// (`Object::TriggerCarExplosionIfApplicable`).
#[test]
fn the_car_bomb_is_a_timed_bomb() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(254, 10_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::CarBomb)
    );
    // Arm it: one press attaches the bomb and starts the fuse.
    renderer.player_mut().expect("the player").attacking = true;
    renderer.tick_world(&map, 0.05, true);
    assert!(renderer.parked_cars[0].bomb_armed, "the bomb is armed");
    assert!(
        (1..=120).contains(&renderer.parked_cars[0].bomb_timer),
        "the fuse is burning: {}",
        renderer.parked_cars[0].bomb_timer
    );
    assert!(
        !renderer.parked_cars[0].damage.is_destroyed(),
        "the car is whole while the fuse burns"
    );
    // The bomb goes off on its own when the fuse runs out.
    renderer.player_mut().expect("the player").attacking = false;
    for _ in 0..200 {
        renderer.tick_world(&map, 0.05, true);
        if renderer.parked_cars[0].damage.is_destroyed() {
            break;
        }
    }
    assert!(!renderer.parked_cars[0].bomb_armed, "the bomb is spent");
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car exploded when the fuse ran out"
    );
}

/// The bomb keeps ticking when the driver steps out: the engine
/// services the fuse in `Car::Update` of every car
/// (`Source/Car.cpp:6575`), not only of the car of the player - a
/// bombed car explodes on its own.
#[test]
fn the_car_bomb_keeps_ticking_after_the_driver_steps_out() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(254, 10_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    // Arm the bomb from the driver seat (it selected itself at the shop).
    renderer.player_mut().expect("the player").attacking = true;
    renderer.tick_world(&map, 0.05, true);
    assert!(renderer.parked_cars[0].bomb_armed, "the bomb is armed");
    // Step out of the car.
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(false, None);
    renderer.player_mut().expect("the player").attacking = false;
    // The fuse keeps burning on its own.
    for _ in 0..200 {
        renderer.tick_world(&map, 0.05, true);
        if renderer.parked_cars[0].damage.is_destroyed() {
            break;
        }
    }
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car explodes even without a driver"
    );
}

/// Cycling in a car goes through the car weapons of the car only, and
/// wraps into the empty hands.
#[test]
fn cycling_in_a_car_goes_through_its_car_weapons() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 30_000) else {
        return;
    };
    renderer.tick_world(&map, 0.05, true);
    // Only the machine gun was bought (and selected at once): cycle
    // wraps through it and the empty hands.
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::CarSmg)
    );
    renderer.cycle_car_weapon(true);
    assert_eq!(
        renderer.selected_car_weapon, None,
        "back to the empty hands"
    );
    renderer.cycle_car_weapon(false);
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::CarSmg),
        "and back through the machine gun"
    );
}

/// The car bomb goes off with the large blast (`Car::FireCarBomb` →
/// `TriggerExplosion` with `explosion_type::large_20`, radius 2.0),
/// credited to the player while he drives the car.
#[test]
fn the_car_bomb_blast_is_the_large_one() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    renderer.parked_cars[0].bomb_armed = true;
    renderer.parked_cars[0].bomb_timer = 0;

    renderer.service_car_bombs();

    assert!(renderer.parked_cars[0].damage.is_destroyed());
    assert_eq!(renderer.blasts.len(), 1, "the bomb left a blast");
    assert_eq!(renderer.blasts[0].radius, 2.0, "the large blast");
    assert!(renderer.blasts[0].by_player, "the driver is the bomber");
}

/// A tank gets its cannon, its flags and its gun at the setup
/// (`PutTankCannonOnRoof`, bulletproof/flameproof/no collision damage,
/// `add_car_weapon(tank_main_gun, 20)`), and the gun is selected for the
/// driver.
#[test]
fn a_tank_gets_its_cannon_flags_and_gun() {
    let Some(mut renderer) = shop_renderer(250, 10_000) else {
        return;
    };
    renderer.parked_cars[0].model = crate::cars::models::TANK;

    renderer.service_roof_weapons();

    let car = &renderer.parked_cars[0];
    assert!(car.turret.is_some(), "the cannon is on the roof");
    use crate::cars::damage::car_flag;
    assert_ne!(car.flags & car_flag::BULLETPROOF, 0, "bulletproof");
    assert_ne!(car.flags & car_flag::FLAMEPROOF, 0, "flameproof");
    assert_ne!(
        car.flags & car_flag::NO_COLLISION_DAMAGE,
        0,
        "no collision damage"
    );
    let slot = crate::weapons::WeaponType::TankMainGun.index() as usize
        - crate::weapons::WeaponType::CarBomb.index() as usize;
    assert!(
        car.car_weapons[slot].is_some_and(|w| w.has_ammo()),
        "the tank gun is carried with ammo"
    );
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::TankMainGun),
        "the gun is selected for the driver"
    );
}

/// The turret turns toward the mouse aim five degrees a tick and fires
/// only once it is on the aim: the shell is a rocket bullet along the
/// turret angle.
#[test]
fn the_turret_turns_toward_the_mouse_and_fires_when_aligned() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 10_000) else {
        return;
    };
    renderer.parked_cars[0].model = crate::cars::models::TANK;
    renderer.parked_cars[0].rotation = 0.0;
    renderer.player_aim = Some(90.0);
    renderer.player_mut().expect("the player").attacking = true;

    // The turret walks round from the heading (0) to the aim (90) at five
    // degrees a tick; no shell flies before it is aligned.
    for tick in 1..=17 {
        renderer.service_car_weapons(&map);
        assert_eq!(
            renderer.bullet_count(),
            0,
            "no shell on tick {tick} with the turret still turning"
        );
    }
    renderer.service_car_weapons(&map);
    assert_eq!(renderer.bullet_count(), 1, "the shell flies once aligned");
    let bullet = &renderer.bullets[0];
    assert_eq!(bullet.angle, 90.0, "along the turret angle");
    assert_eq!(
        bullet.model,
        crate::weapons::bullet::ROCKET,
        "a rocket bullet"
    );
    assert!(bullet.from_player, "the player's shell");
    assert_eq!(
        renderer.tank_turret_angle(0),
        90.0,
        "the turret is on the aim"
    );

    // The reload holds the next shell back.
    renderer.service_car_weapons(&map);
    assert_eq!(renderer.bullet_count(), 1, "the reload is running");
}

/// The shell of the tank gun kills like the rocket launcher: the blast
/// at the ped it hits throws him fatally, credited to the player.
#[test]
fn the_tank_shell_kills_with_its_blast() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 10_000) else {
        return;
    };
    renderer.parked_cars[0].model = crate::cars::models::TANK;
    renderer.parked_cars[0].rotation = 0.0;
    renderer.screen_rect = ped_screen();
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    // A ped three tiles east of the tank (the aim is east, angle 90).
    renderer.peds.push(test_ped(131.5, 128.5, 2.0, 0.0));
    renderer.player_aim = Some(90.0);
    renderer.player_mut().expect("the player").attacking = true;

    // Turn the turret onto the aim and fire.
    for _ in 0..30 {
        renderer.service_car_weapons(&map);
        if renderer.bullet_count() > 0 {
            break;
        }
    }
    assert_eq!(renderer.bullet_count(), 1, "the shell is away");
    renderer.player_mut().expect("the player").attacking = false;

    // The shell flies east and hits the ped: the rocket's blast.
    for _ in 0..30 {
        if !renderer.blasts.is_empty() {
            break;
        }
        renderer.update_bullets(&map);
    }
    assert!(!renderer.blasts.is_empty(), "the shell exploded on the ped");
    renderer.update_blasts();
    let shoved = renderer.peds[0].shoved.as_ref().expect("the ped is shoved");
    assert_eq!(
        shoved.outcome,
        crate::renderer::peds::ShoveOutcome::Fatal,
        "the blast kills the ped"
    );
    assert!(shoved.by_player, "the kill credits the player");
}

/// The gun jeep gets its machine gun on the roof and fires machine gun
/// bullets along the turret angle (`Weapon::army_gun_jeep`).
#[test]
fn the_gun_jeep_fires_its_machine_gun() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 10_000) else {
        return;
    };
    renderer.parked_cars[0].model = crate::cars::models::GUNJEEP;
    renderer.parked_cars[0].rotation = 0.0;
    renderer.player_aim = Some(90.0);
    renderer.player_mut().expect("the player").attacking = true;

    for _ in 0..30 {
        renderer.service_car_weapons(&map);
        if !renderer.bullets.is_empty() {
            break;
        }
    }
    assert!(!renderer.bullets.is_empty(), "the jeep gun fired");
    let bullet = &renderer.bullets[0];
    assert_eq!(bullet.model, crate::weapons::bullet::MACHINE_GUN);
    assert_eq!(bullet.angle, 90.0, "along the turret angle");
    assert!(bullet.from_player);
    assert_eq!(
        renderer.selected_car_weapon,
        Some(crate::weapons::WeaponType::ArmyGunJeep)
    );
}

/// The water cannon of the fire truck sprays along the turret angle and
/// puts the fire out of the peds and cars it covers.
#[test]
fn the_fire_truck_sprays_water_over_fires() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 10_000) else {
        return;
    };
    renderer.parked_cars[0].model = crate::cars::models::FIRETRUK;
    renderer.parked_cars[0].rotation = 0.0;
    renderer.parked_cars[0].x = 126.5;
    renderer.parked_cars[0].y = 128.5;
    // A burning car east of the truck and a burning ped beside it.
    renderer.parked_cars.push(test_car(131.5, 128.5, 0.25, 0.5));
    renderer.damage_car(1, crate::cars::damage::FIRE_DAMAGE as i32);
    assert!(renderer.parked_cars[1].fire.is_some(), "the car burns");
    let mut ped = test_ped(129.5, 128.5, 2.0, 0.0);
    ped.on_fire = true;
    renderer.peds.push(ped);

    renderer.player_aim = Some(90.0);
    renderer.player_mut().expect("the player").attacking = true;
    for _ in 0..40 {
        renderer.service_car_weapons(&map);
        if !renderer.peds[0].on_fire {
            break;
        }
    }
    assert!(!renderer.peds[0].on_fire, "the water put the ped out");
    assert!(
        renderer.parked_cars[1].fire.is_none(),
        "the water put the car out"
    );
    assert!(!renderer.flame_stream.is_empty(), "the spray is drawn");
}

/// A tank that is not the player's aims its turret at the player and
/// fires its shell at him (`Ped::FireAtPlayer`).
#[test]
fn an_ai_tank_fires_at_the_player() {
    let map = walkable_flat_map();
    let Some(mut renderer) = shop_renderer(250, 10_000) else {
        return;
    };
    // The player's car drives off east; a crewed tank stands west of it.
    move_car(&mut renderer, 135.5, 128.5);
    let mut tank = test_car(128.5, 128.5, 0.25, 0.5);
    tank.model = crate::cars::models::TANK;
    tank.driver = Some(crate::renderer::traffic::DriverPed::dummy_driver());
    renderer.parked_cars.push(tank);

    for _ in 0..150 {
        renderer.service_ai_roof_guns(&map);
        if renderer.bullets.iter().any(|b| !b.from_player) {
            break;
        }
    }
    let shell = renderer
        .bullets
        .iter()
        .find(|b| !b.from_player)
        .expect("the AI tank fired");
    assert_eq!(
        shell.model,
        crate::weapons::bullet::ROCKET,
        "a rocket shell"
    );
    assert!(
        (shell.angle - 90.0).abs() < 1.0,
        "along the turret, onto the player: {}",
        shell.angle
    );
}
