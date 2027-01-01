//! The tests of the gangs: the respect, the weapons of its members and
//! the bars of the HUD.

use super::common::*;
use crate::gangs::{Gang, Gangs, HOSTILE_RESPECT};
use crate::renderer::peds::{PedKind, PED_GRAPHIC_CIVILIAN};
use crate::renderer::*;

/// The yakuza of `wil` as their script gives them: the remap 13, the
/// pistol (the weapon 0) at every level of respect and the respect change
/// of one.
fn yakuza() -> Gang {
    Gang {
        name: "yakuzagang".to_string(),
        remap: 13,
        weapons: [0; 3],
        arrow_colour: 2,
        kill_respect: 1,
        kill_affects_respect: true,
        info_phone: (0.0, 0.0, 0.0),
        car_model: 37,
        car_remap: 15,
        respect: 0,
        kill_reactions: [0; 10],
    }
}

/// A member of a gang carries the weapon its respect gives it
/// (`Char_Pool.cpp`: `ForceWeapon(mpGang->GetCurrentWeapon())`).
#[test]
fn a_member_of_a_gang_carries_the_weapon_of_its_respect() {
    let map = gang_map();
    let mut renderer = test_renderer_with_sty();
    // The rednecks of `ste`: pistol, machine gun, molotov.
    let mut gang = yakuza();
    gang.name = "redngang".to_string();
    gang.weapons = [0, 1, 4];
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    let mut map = map;
    // The zone of the map names the gang, so the zone of the test is the
    // zone of the rednecks.
    for zone in map.zones.iter_mut() {
        if zone.zone_type == crate::map::GANG_ZONE_TYPE {
            zone.name = "redngang".to_string();
        }
    }

    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);
    let ped = renderer.peds.first().expect("the ped is spawned");
    assert!(matches!(ped.kind, PedKind::Gang), "a member of the gang");
    assert_eq!(ped.gang.as_deref(), Some("redngang"));
    assert_eq!(ped.weapon, Some(0), "the pistol of a friendly gang");

    // The gang becomes angry: the members that spawn after that carry the
    // machine gun.
    renderer.set_gangs(Gangs::of_list(vec![Gang {
        name: "redngang".to_string(),
        remap: 5,
        weapons: [0, 1, 4],
        arrow_colour: 4,
        kill_respect: 1,
        kill_affects_respect: true,
        info_phone: (0.0, 0.0, 0.0),
        car_model: 41,
        car_remap: 3,
        respect: -60,
        kill_reactions: [0; 10],
    }]));
    renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);
    let ped = renderer.peds.last().expect("the ped is spawned");
    assert_eq!(ped.weapon, Some(1), "the machine gun of an angry gang");
}

/// The player shoots a member of a gang down: the respect of the gang goes
/// down by five (`Ped::ApplyGangRespectForKill_46F680`).
#[test]
fn a_shot_member_of_a_gang_costs_respect() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_list(vec![yakuza()]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // A member of the yakuza two tiles east of the player.
    renderer.peds.push(test_ped(12.0, 10.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);

    // The bullet of the player flies east through the ped
    // (`MapRenderer::update_bullets`); the pistol does 50 damage, so the
    // ped lives through the first of them.
    let mut bullet = test_bullet(11.8, 10.0);
    bullet.from_player = true;
    bullet.model = crate::weapons::bullet::PISTOL;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);
    let ped = renderer.peds.last().expect("the ped");
    assert_eq!(ped.health, 50, "the pistol does 50 damage");
    assert_eq!(
        renderer.gangs.by_name("yakuzagang").unwrap().respect,
        0,
        "the ped still lives, so the respect stays"
    );
    // The second shot kills the ped and costs the respect.
    let mut bullet = test_bullet(11.8, 10.0);
    bullet.from_player = true;
    bullet.model = crate::weapons::bullet::PISTOL;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);
    assert!(
        renderer.peds.last().expect("the ped").dead_timer > 0,
        "the ped is dead"
    );
    assert_eq!(
        renderer.gangs.by_name("yakuzagang").unwrap().respect,
        -5,
        "the shot kill costs five times the respect change"
    );
}

/// A gang that is angry about the player hunts him down and shoots at him
/// (`Ped::Occupation_AI` → `armed_gang_member_19`, the objective
/// `kill_char_on_foot_20`).
#[test]
fn an_angry_gang_hunts_the_player_and_shoots_at_him() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut gang = yakuza();
    gang.respect = HOSTILE_RESPECT;
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // A member of the yakuza three tiles east of the player, walking west.
    renderer.peds.push(test_ped(13.0, 10.0, 2.0, 180.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    let start = (ped.x, ped.y);
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    let ped = renderer.peds.last().expect("the ped");
    assert!(
        ped.x < start.0,
        "the member walks to the player: {} -> {}",
        start.0,
        ped.x
    );
    assert_eq!(ped.state, 4, "the member runs");
    assert!(
        renderer.bullet_count() > bullets,
        "the member shoots at the player"
    );
}

/// A gang that is friendly lets its members walk
/// (`Gang::IsRespectNegativeForPlayer_4BEF10`).
#[test]
fn a_friendly_gang_lets_its_members_walk() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_list(vec![yakuza()]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    renderer.peds.push(test_ped(13.0, 10.0, 2.0, 180.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    let start = ped.x;
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    let ped = renderer.peds.last().expect("the ped");
    assert_ne!(ped.state, 4, "the member does not run at the player");
    assert_eq!(
        renderer.bullet_count(),
        bullets,
        "the member does not shoot"
    );
    assert!(ped.x <= start, "the member keeps walking west");
}

/// The members of two gangs hunt each other on sight (`Ped::
/// IsPedAThreat_465D00`, reG2 `Source/Ped.cpp:1838`): every gang is
/// hostile to every other gang (`Gang::Init_4BED70`, reG2
/// `Source/Gang.cpp:84`), so the members of the yakuza and of the
/// loonies run at each other and shoot.
#[test]
fn the_members_of_two_gangs_hunt_each_other() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut loonies = yakuza();
    loonies.name = "looniegang".to_string();
    renderer.set_gangs(Gangs::of_list(vec![yakuza(), loonies]));
    // The player stands far away: the gangs do not hunt him.
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // A member of the yakuza and a member of the loonies, four tiles
    // apart on the flat map, with a clear line between them.
    renderer.peds.push(test_ped(128.5, 126.5, 2.0, 0.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    renderer.peds.push(test_ped(128.5, 130.5, 2.0, 180.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("looniegang".to_string());
    ped.weapon = Some(0);
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    for ped in renderer.peds.iter() {
        assert_eq!(
            ped.state, 4,
            "the member runs at the member of the other gang"
        );
    }
    assert!(
        renderer.bullet_count() > bullets,
        "the members shoot at each other"
    );
}

/// The members of the same gang leave each other alone
/// (`Ped::IsPedAThreat_465D00`, reG2 `Source/Ped.cpp:1832`: the same
/// gang is no threat to itself).
#[test]
fn the_members_of_the_same_gang_leave_each_other_alone() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_list(vec![yakuza()]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // Two members of the yakuza, four tiles apart.
    renderer.peds.push(test_ped(128.5, 126.5, 2.0, 0.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    renderer.peds.push(test_ped(128.5, 130.5, 2.0, 180.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    for ped in renderer.peds.iter() {
        assert_ne!(ped.state, 4, "the member does not run at his own gang");
    }
    assert_eq!(
        renderer.bullet_count(),
        bullets,
        "the members do not shoot at each other"
    );
}

/// A member of a gang hunts the car of another gang: a car is a threat
/// through its driver (`Car::IsThreatToSearchingPed_43AAE0`, reG2
/// `Source/Car.cpp:2392`), so the armed member of the yakuza runs at
/// the car of the loonies and shoots at it.
#[test]
fn a_gang_member_hunts_the_car_of_another_gang() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut loonies = yakuza();
    loonies.name = "looniegang".to_string();
    renderer.set_gangs(Gangs::of_list(vec![yakuza(), loonies]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // An armed member of the yakuza...
    renderer.peds.push(test_ped(128.5, 126.5, 2.0, 0.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    // ...and the car of the loonies four tiles south of him, with its
    // gang driver.
    let mut car = test_car(128.5, 130.5, 0.35, 1.1);
    car.driver = Some(crate::renderer::traffic::DriverPed::gang_driver(
        "looniegang".to_string(),
    ));
    renderer.parked_cars.push(car);
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    let ped = renderer.peds.first().expect("the ped");
    assert_eq!(ped.state, 4, "the member runs at the car");
    assert!(
        renderer.bullet_count() > bullets,
        "the member shoots at the car of the other gang"
    );
}

/// The car of a civilian driver is no threat to a member of a gang
/// (`Ped::IsPedAThreat_465D00`: the driver of an ordinary car has no
/// gang, and a gang member does not hunt him on sight).
#[test]
fn a_gang_member_ignores_a_civilian_car() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_list(vec![yakuza()]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // An armed member of the yakuza...
    renderer.peds.push(test_ped(128.5, 126.5, 2.0, 0.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    // ...and an ordinary car with a civilian driver four tiles south.
    let mut car = test_car(128.5, 130.5, 0.35, 1.1);
    car.driver = Some(crate::renderer::traffic::DriverPed::dummy_driver());
    renderer.parked_cars.push(car);
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    let ped = renderer.peds.first().expect("the ped");
    assert_ne!(ped.state, 4, "the member does not run at the civilian");
    assert_eq!(
        renderer.bullet_count(),
        bullets,
        "the member does not shoot at the civilian"
    );
}

/// Two unarmed members of different gangs that meet punch each other
/// (`Ped.cpp:9587`: the punch on a non-player is a beating of ten
/// damage): both take the damage of the punch of the other.
#[test]
fn the_unarmed_members_of_two_gangs_punch_each_other() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut loonies = yakuza();
    loonies.name = "looniegang".to_string();
    renderer.set_gangs(Gangs::of_list(vec![yakuza(), loonies]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // Two unarmed members a fifth of a tile apart - within the reach of
    // the punch (`PUNCH_REACH`).
    renderer.peds.push(test_ped(128.5, 126.5, 2.0, 0.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    renderer.peds.push(test_ped(128.5, 126.7, 2.0, 180.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("looniegang".to_string());

    renderer.tick_peds(&map);

    for ped in renderer.peds.iter() {
        assert_eq!(
            ped.health, 90,
            "the member took the punch of the member of the other gang"
        );
    }
}

/// The bars of respect of the gangs are drawn on the top left of the
/// screen (`Hud_GangRespectBars::DrawGangRespectBars_5CFA70`).
#[test]
fn the_bars_of_respect_are_drawn_on_the_top_left() {
    let mut gang = yakuza();
    gang.respect = -40;
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_list(vec![
        gang,
        // A gang without a respect change is not in the pager
        // (`GangPool::FirstGang_4BECA0`).
        Gang {
            name: "poligang".to_string(),
            remap: 0,
            weapons: [0; 3],
            arrow_colour: 3,
            kill_respect: 0,
            kill_affects_respect: true,
            info_phone: (0.0, 0.0, 0.0),
            car_model: 70,
            car_remap: 0,
            respect: 0,
            kill_reactions: [0; 10],
        },
    ]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    renderer.screen_rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 480.0));
    let figures = renderer.hud_figures.len();

    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| renderer.draw_gang_respect_bars(ui));
    });
    // The pictures of a frame are applied by the renderer; this frame is
    // only run to build the figures, so its pictures are dropped with it.
    output.textures_delta.clear();

    // The arrow of the yakuza, the bar with its segments and the signs of
    // the missions are user sprites of the style file of `wil`, so they are
    // decoded and drawn; the police have no bar at all.
    assert!(
        renderer.hud_figures.len() > figures,
        "the figures of the pager are decoded: {} -> {}",
        figures,
        renderer.hud_figures.len()
    );
}

/// The pager keeps the places of the engine
/// (`Hud_GangRespectBars::DrawGangRespectBars_5CFA70`).
///
/// The places are stored from the left edge of the column, so the test
/// checks them against the x of the engine: the arrow at 16, the bar at 64,
/// the segments at 69 and 59 and the plus sign at 93.
#[test]
fn the_pager_keeps_the_places_of_the_engine() {
    use crate::renderer::gang_hud::{
        GANG_LEFT, GANG_NEGATIVE_FIRST, GANG_POSITIVE_FIRST, GANG_SEGMENT_STEP,
    };
    assert_eq!(GANG_LEFT, 16.0, "the arrow of the gang");
    assert_eq!(GANG_LEFT + GANG_POSITIVE_FIRST, 69.0, "the first segment");
    assert_eq!(
        GANG_LEFT + GANG_NEGATIVE_FIRST,
        59.0,
        "the first segment of the negative side"
    );
    assert_eq!(
        GANG_LEFT + GANG_POSITIVE_FIRST + 3.0 * GANG_SEGMENT_STEP,
        84.0,
        "the last segment of the positive side"
    );
    assert_eq!(
        GANG_LEFT + GANG_NEGATIVE_FIRST - 3.0 * GANG_SEGMENT_STEP,
        44.0,
        "the last segment of the negative side"
    );
}

/// The figures of the pager are drawn **centred** on their place
/// (`DrawFigure`: the corners are `x +/- half_w` and `y +/- half_h`), as
/// the engine draws them.  Drawing them with the top left at the place
/// instead shifted every sprite by half of its size - the 71x16 empty bar
/// by 35 pixels to the right - which threw the bar, the plus sign and the
/// rows off the meter (issue #10).
#[test]
fn the_figures_of_the_pager_are_centred_on_their_place() {
    use crate::renderer::gang_hud::gang_figure_rect;
    // The empty bar: 71x16, centred on the engine's x 64, so it spans
    // 28.5..99.5 - the whole track of the meter.
    let bar = gang_figure_rect(64.0, 13.0, 71, 16);
    assert!((bar.left() - 28.5).abs() < 0.01, "bar left {}", bar.left());
    assert!(
        (bar.right() - 99.5).abs() < 0.01,
        "bar right {}",
        bar.right()
    );
    assert!((bar.top() - 5.0).abs() < 0.01, "bar top {}", bar.top());
    assert!(
        (bar.bottom() - 21.0).abs() < 0.01,
        "bar bottom {}",
        bar.bottom()
    );
    // The plus sign: 10x10, centred on the engine's x 93 - at the *end* of
    // the bar (its right is 99.5), not in the middle of it.
    let plus = gang_figure_rect(93.0, 12.0, 10, 10);
    assert!(
        (plus.left() - 88.0).abs() < 0.01,
        "plus left {}",
        plus.left()
    );
    assert!(
        (plus.right() - 98.0).abs() < 0.01,
        "plus right {}",
        plus.right()
    );
    assert!(
        plus.right() <= bar.right(),
        "the plus sign sits at the end of the bar, not past it"
    );
}

/// A member of a gang that is angry about the player punches him when it
/// reaches him (`Ped::Attack_54DD70`): 10 damage, and a player at low
/// health goes down (`Ped.cpp:1662`).
#[test]
fn a_hostile_gang_member_punches_the_player_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut gang = yakuza();
    gang.respect = HOSTILE_RESPECT;
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // At 25 health the punch knocks the player down for sure.
    renderer.player_mut().expect("player").take_damage(75, None);
    assert_eq!(renderer.player().expect("player").health(), 25);
    // A member of the yakuza right beside the player, facing him.
    renderer.peds.push(test_ped(10.15, 10.0, 2.0, 270.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);

    renderer.tick_peds(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.health(), 15, "the punch does 10 damage");
    assert!(player.is_down(), "the player is knocked down");

    // The player lies for his lying time (20 ticks) and gets up again.
    let mut up = false;
    for _ in 0..40 {
        renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
        if !renderer.player().expect("player").is_down() {
            up = true;
            break;
        }
    }
    assert!(up, "the player got up again");
}

/// A member of a gang that is angry about the player does not punch him
/// while he is already down.
#[test]
fn a_hostile_gang_member_does_not_punch_a_player_that_is_down() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut gang = yakuza();
    gang.respect = HOSTILE_RESPECT;
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    renderer
        .player_mut()
        .expect("player")
        .knock_down(true, crate::renderer::peds::PLAYER_LYING_TIME);
    renderer.peds.push(test_ped(10.15, 10.0, 2.0, 270.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = Some(0);
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.health(), 100, "no punch on a lying player");
    assert!(player.is_down(), "the player is still down");
    assert_eq!(
        renderer.bullet_count(),
        bullets,
        "the ped does not shoot either"
    );
}

/// The engine arms only the first four gang members that are alive
/// (`gNumberArmedGangMembers < 4`, `Char_Pool.cpp:282`); the gang members
/// beyond them are unarmed `gang_dummy_0`s.
#[test]
fn only_the_first_four_gang_members_are_armed() {
    let map = gang_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_list(vec![yakuza()]));
    // `gang_map` gives the whole ped share of the gang zone to the gang
    // (`gang_char_ratio` 1000), so every spawn there is a gang member and the
    // test is about the armed count alone.
    for _ in 0..6 {
        renderer.spawn_pedestrian(&map, 128.5, 128.5, 2.0, 0.0);
    }
    let armed = renderer.peds.iter().filter(|p| p.weapon.is_some()).count();
    let unarmed = renderer
        .peds
        .iter()
        .filter(|p| p.gang.is_some() && p.weapon.is_none())
        .count();
    assert_eq!(armed, 4, "the engine arms only four gang members");
    assert_eq!(unarmed, 2, "the rest fight with their fists");
}

/// A weaponless member of a gang that is angry about the player fights with
/// his fists: he punches the player and does not shoot.
#[test]
fn a_weaponless_gang_member_fights_with_his_fists() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    let mut gang = yakuza();
    gang.respect = HOSTILE_RESPECT;
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.set_player(10.0, 10.0, 2.0, 0.0, PlayerSprites::default(), None);
    // A weaponless member of the yakuza right beside the player, facing him.
    renderer.peds.push(test_ped(10.15, 10.0, 2.0, 270.0));
    let ped = renderer.peds.last_mut().expect("the ped");
    ped.kind = PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    ped.weapon = None;
    let bullets = renderer.bullet_count();

    renderer.tick_peds(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.health(), 90, "the punch does 10 damage");
    assert_eq!(
        renderer.bullet_count(),
        bullets,
        "the weaponless member does not shoot"
    );
}

/// The cars of the traffic of a gang wear the icon of their gang
/// (`Car::AttachGangIcon_440660` from
/// `CarManager::SpawnCarOnRoadNetwork_444A70`): the picture of the object
/// `arrow_colour + 286` attached to the centre of the car.
#[test]
fn the_cars_of_a_gang_wear_the_icon_of_their_gang() {
    let mut map = road_map();
    // The gang zone at the place of the player: the engine takes the gang
    // of a traffic car at `mPlayer->get_gang_curr_location()`.
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::GANG_ZONE_TYPE,
        x: 96,
        y: 112,
        w: 16,
        h: 16,
        name: "yakuzagang".to_string(),
    });
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13];
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    let gang = yakuza();
    let car_model = gang.car_model as u16;
    let icon_model = gang.arrow_colour as u16 + 286;
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.traffic_counter = 100;
    // Every car of this zone is a car of the gang.
    let zone = crate::map::ZoneInfo {
        good_car_ratio: 0,
        bad_car_ratio: 0,
        police_car_ratio: 0,
        gang_car_ratio: 1000,
        ..Default::default()
    };
    assert!(renderer.spawn_traffic(&map, &zone));

    let car = renderer.parked_cars.last().expect("the gang car");
    assert_eq!(car.model, car_model);
    let icon = car
        .gang_icon
        .as_ref()
        .expect("the car of the gang wears its icon");
    // The icon is the picture of the object `arrow_colour + 286` (the
    // yakuza icon 288 for the arrow colour 2 of the yakuza).
    let expected = renderer.code_object_sprites(icon_model);
    assert!(!expected.is_empty(), "the icon object has sprites");
    assert_eq!(icon.sprite.width, expected[0].width);
    assert_eq!(icon.sprite.height, expected[0].height);
    assert_eq!(icon.sprite.pixels, expected[0].pixels);
}

/// The car of the traffic of a gang wears the remap of its gang
/// (`Car::SetCarRemap_43A780` / `Sprite::SetRemap_59ea00` from
/// `CarManager::SpawnCarOnRoadNetwork_444A70`): the picture is decoded
/// with the gang's car remap palette, not the car's own palette.
#[test]
fn the_car_of_a_gang_wears_the_remap_of_its_gang() {
    let mut map = road_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::GANG_ZONE_TYPE,
        x: 96,
        y: 112,
        w: 16,
        h: 16,
        name: "yakuzagang".to_string(),
    });
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13];
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    let gang = yakuza();
    let car_remap = gang.car_remap as u8;
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.traffic_counter = 100;
    let zone = crate::map::ZoneInfo {
        good_car_ratio: 0,
        bad_car_ratio: 0,
        police_car_ratio: 0,
        gang_car_ratio: 1000,
        ..Default::default()
    };
    assert!(renderer.spawn_traffic(&map, &zone));

    let car = renderer.parked_cars.last().expect("the gang car");
    // The car carries the gang remap, not its own palette (255).
    assert_eq!(
        car.remap, car_remap,
        "the car of the gang carries the gang remap"
    );
    // The picture is the one of the gang remap palette.
    let bases = renderer.sty_file.sprite_graphic_bases().unwrap_or([0; 6]);
    let sprite_index = renderer
        .car_info_of(car.model as u8)
        .map(|info| info.sprite as usize + bases[0] as usize)
        .expect("the car has its info");
    let expected = renderer
        .sty_file
        .parse_sprite(
            &renderer.pal_data,
            sprite_index,
            crate::sty::SpritePalette::CarRemap(car_remap),
        )
        .expect("the sprite of the gang remap decodes");
    assert_eq!(
        car.sprite.pixels, expected.pixels,
        "the picture of the car is the one of the gang remap"
    );
    // And it is not the one of the car's own palette.
    let own = renderer
        .sty_file
        .parse_sprite(
            &renderer.pal_data,
            sprite_index,
            crate::sty::SpritePalette::Own,
        )
        .expect("the sprite of the own palette decodes");
    assert_ne!(
        car.sprite.pixels, own.pixels,
        "the car of the gang is not its own palette"
    );
}

/// A car that is not of a gang wears no icon: the engine attaches the icon
/// only to the car of the traffic of a gang.
#[test]
fn a_car_that_is_not_of_a_gang_wears_no_icon() {
    let map = road_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13];
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    renderer.traffic_counter = 100;
    // No gang zone and no gang at the player: the car spawns without an icon.
    assert!(renderer.spawn_traffic(&map, &crate::map::ZoneInfo::default()));
    let car = renderer.parked_cars.last().expect("the traffic car");
    assert!(car.gang_icon.is_none());
}

/// The driver of the car of a gang is a member of that gang
/// (`Car::AddGangDriver_4304A0` -> `PedManager::SpawnGangDriver_50AF90`:
/// the occupation `gang_driver_42`); the car of an ordinary car has the
/// civilian dummy driver.
#[test]
fn the_driver_of_a_gang_car_is_a_member_of_the_gang() {
    let mut map = road_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::GANG_ZONE_TYPE,
        x: 96,
        y: 112,
        w: 16,
        h: 16,
        name: "yakuzagang".to_string(),
    });
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13];
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    let gang = yakuza();
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.traffic_counter = 100;
    let zone = crate::map::ZoneInfo {
        good_car_ratio: 0,
        bad_car_ratio: 0,
        police_car_ratio: 0,
        gang_car_ratio: 1000,
        ..Default::default()
    };
    assert!(renderer.spawn_traffic(&map, &zone));
    let car = renderer.parked_cars.last().expect("the gang car");
    let driver = car.driver.as_ref().expect("the driver");
    assert_eq!(driver.gang.as_deref(), Some("yakuzagang"));
    assert_eq!(driver.occupation, 42, "the occupation of a gang driver");

    // The car of an ordinary car has the civilian dummy driver.  The first
    // car stands on the one road position the spawner can reach on the
    // test map (the walk covers the edges of the view, and the left edge
    // walks the road against its arrow), so it is taken away for the
    // second spawn.
    renderer.parked_cars.clear();
    renderer.traffic_counter = 100;
    assert!(renderer.spawn_traffic(&map, &crate::map::ZoneInfo::default()));
    let car = renderer.parked_cars.last().expect("the traffic car");
    assert_eq!(car.driver.as_ref().expect("the driver").gang, None);
}

/// The player who takes the car of a gang takes it away from a member of
/// the gang (`Car::AddGangDriver_4304A0`): the stepped-out driver wears
/// the remap and the weapon of his gang and flees as the robber driver.
#[test]
fn hijacking_a_gang_car_steps_out_a_member_of_the_gang() {
    let mut map = road_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::GANG_ZONE_TYPE,
        x: 96,
        y: 112,
        w: 16,
        h: 16,
        name: "yakuzagang".to_string(),
    });
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13];
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    let gang = yakuza();
    let expected_remap = gang.remap;
    let expected_weapon = gang.current_weapon();
    renderer.set_gangs(Gangs::of_list(vec![gang]));
    renderer.traffic_counter = 100;
    let zone = crate::map::ZoneInfo {
        good_car_ratio: 0,
        bad_car_ratio: 0,
        police_car_ratio: 0,
        gang_car_ratio: 1000,
        ..Default::default()
    };
    assert!(renderer.spawn_traffic(&map, &zone));
    let index = renderer.parked_cars.len() - 1;
    let peds_before = renderer.peds.len();
    assert!(renderer.hijack_car(index, &map));
    let ped = renderer.peds.last().expect("the stepped-out driver");
    assert_eq!(renderer.peds.len(), peds_before + 1);
    assert_eq!(ped.gang.as_deref(), Some("yakuzagang"));
    assert_eq!(ped.remap, expected_remap, "the remap of the gang");
    assert_eq!(ped.weapon, expected_weapon, "the weapon of the gang");
    assert_eq!(ped.kind, PedKind::RobbedDriver, "the driver flees");
}

/// The player walking into a ringing gang phone answers it: the phone
/// morphs to its answered variant and its thread spawns
/// (`Char::PhoneTouched` -> `ScriptManager::AnswerPhone` ->
/// `THREAD_DECLARE4` spawns the mission thread, which reaches the gang
/// phone's `PHONE_TEMPLATE`).
#[test]
fn walking_into_a_ringing_phone_answers_it() {
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).unwrap();
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_script_objects(&scr.objects(), &map);
    // A phone of the level, placed not-ringing (blue 163, red 176, yellow
    // 178, green 180); its trigger morphs it to ringing at level start.
    let phone = renderer
        .script_objects
        .iter()
        .find(|o| matches!(o.model, 163 | 176 | 178 | 180))
        .expect("wil has a phone");
    let (px, py, pz) = (phone.x, phone.y, phone.z);
    let var_index = phone.var_index;
    let ringing_model = phone.model;
    renderer.set_player(px, py, pz, 0.0, jumping_player_sprites(), None);
    // The VM over wil, with its mission scripts preloaded (as the game
    // loads them), started at the level thread.
    let mut vm = crate::script::ScriptManager::from_scr(&scr);
    for entry in scr
        .string_entries()
        .iter()
        .filter(|e| e.kind == crate::scr::STRING_KIND_MISSION)
    {
        let path = crate::test_data::data_dir()
            .join("wil")
            .join(entry.name.replace(".mis", ".scr"));
        if let Ok(bytes) = std::fs::read(&path) {
            if let Some(mission) = crate::scr::MissionScript::parse(&bytes) {
                vm.add_mission(&entry.name, mission);
            }
        }
    }
    renderer.set_script_manager(vm);
    // The player stands on the phone: a few world ticks ring it (its
    // trigger morphed it) and answer it.
    let mut answered_model = None;
    for _ in 0..60 {
        renderer.update_world(&map, 1.0 / 30.0);
        if let Some(object) = renderer
            .script_objects
            .iter()
            .find(|o| o.var_index == var_index)
        {
            if matches!(object.model, 185 | 187 | 189 | 191) {
                answered_model = Some(object.model);
                break;
            }
        }
    }
    let answered = answered_model.expect("the phone answered");
    assert!(
        matches!(answered, 185 | 187 | 189 | 191),
        "the phone placed as {ringing_model} became its answered variant {answered}"
    );
    // The phone thread keeps running (one command per tick): let it reach
    // the phone template and queue its brief.
    for _ in 0..300 {
        renderer.update_world(&map, 1.0 / 30.0);
        if renderer.take_brief_text().is_some() {
            return;
        }
    }
    panic!("the phone thread queued its brief");
}

/// A renderer over wil with its gangs and script objects in, the player
/// standing at (`px`, `py`), a small screen (a couple of tiles of view,
/// so no other gang's phone is on screen) and the camera centred on the
/// player: the fixture of the arrow tests.
fn arrow_fixture(px: f32, py: f32, pz: f32) -> (MapRenderer, crate::map::GmpMap) {
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).unwrap();
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_script_objects(&scr.objects(), &map);
    let gangs = Gangs::of_level(
        &map.zones,
        &scr.gangs(),
        &scr.gang_kill_reactions(),
        &scr.strings(),
    );
    renderer.set_gangs(gangs);
    renderer.place_automatic_arrows(&map);
    renderer.set_player(px, py, pz, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(320.0, 240.0));
    (renderer, map)
}

/// Tick the world a few times with the camera kept on the player, so the
/// arrows service against a known view.
fn tick_arrows(renderer: &mut MapRenderer, map: &crate::map::GmpMap, ticks: usize) {
    let (px, py) = renderer.player().map(|p| (p.x, p.y)).unwrap_or((0.0, 0.0));
    for _ in 0..ticks {
        renderer.camera.center_x = px;
        renderer.camera.center_y = py;
        renderer.update_world(map, 1.0 / 30.0);
    }
}

/// The gang phone arrow of the yellow phones shows only with the respect
/// the colour needs (40) and inside the gang's territory
/// (`Hud_Arrow::CheckVisibility`, `place_gang_phone`).
#[test]
fn gang_phone_arrow_gates_on_the_respect_of_the_gang() {
    // A yellow phone of wil and its gang.
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).unwrap();
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let yellow = scr
        .objects()
        .iter()
        .find(|o| o.model == 178)
        .copied()
        .expect("wil has a yellow phone");
    let (mut renderer, map) = arrow_fixture(yellow.x, yellow.y, yellow.z);
    let gang_name = renderer
        .gangs
        .at(&map, yellow.x as i32, yellow.y as i32)
        .expect("the phone stands in a gang zone")
        .name
        .clone();
    let gang_idx = renderer
        .gangs
        .all()
        .iter()
        .position(|g| g.name == gang_name)
        .unwrap();
    let arrow_idx = renderer
        .hud_arrows
        .iter()
        .position(|a| a.gang_of() == Some(gang_idx) && a.colour_of() == 1)
        .expect("the yellow phone got its arrow");
    // The respect starts at 0: the yellow arrow (needs 40) stays hidden.
    tick_arrows(&mut renderer, &map, 5);
    assert!(
        !renderer.hud_arrows[arrow_idx].is_visible(),
        "no respect, no yellow arrow"
    );
    renderer.gangs.by_name_mut(&gang_name).unwrap().respect = 40;
    tick_arrows(&mut renderer, &map, 5);
    assert!(
        renderer.hud_arrows[arrow_idx].is_visible(),
        "40 of respect shows the yellow arrow"
    );
}

/// When every phone of a gang dies (model 174), the gang's info-phone
/// arrow is orphaned and cleared with them
/// (`ClearOrphanInfoPhoneArrows`).
#[test]
fn a_dead_gang_phone_takes_its_info_phone_arrow_with_it() {
    // The first gang of wil with a kill-respect change and a phone.
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).unwrap();
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let gangs = Gangs::of_level(
        &map.zones,
        &scr.gangs(),
        &scr.gang_kill_reactions(),
        &scr.strings(),
    );
    let objects = scr.objects();
    let (gang_idx, gang_name, at) = gangs
        .all()
        .iter()
        .enumerate()
        .find_map(|(i, gang)| {
            if gang.kill_respect == 0 {
                return None;
            }
            let phone = objects.iter().find(|o| {
                (176..=181).contains(&o.model)
                    && gangs
                        .at(&map, o.x as i32, o.y as i32)
                        .is_some_and(|g| g.name == gang.name)
            })?;
            Some((i, gang.name.clone(), (phone.x, phone.y, phone.z)))
        })
        .expect("a wil gang with an info phone and a phone");
    let (mut renderer, map) = arrow_fixture(at.0, at.1, at.2);
    let info_idx = renderer
        .hud_arrows
        .iter()
        .position(|a| a.gang_of() == Some(gang_idx) && a.current_is_info_phone())
        .expect("the gang got its info-phone arrow");
    assert!(
        renderer.hud_arrows[info_idx].has_target(),
        "the info arrow aims at the info phone"
    );
    // Every phone of the gang dies.
    let vars: Vec<usize> = renderer
        .script_objects
        .iter()
        .filter(|o| {
            (176..=181).contains(&o.model)
                && renderer
                    .gangs
                    .at(&map, o.x as i32, o.y as i32)
                    .is_some_and(|g| g.name == gang_name)
        })
        .map(|o| o.var_index)
        .collect();
    assert!(!vars.is_empty(), "the gang has phones");
    for object in renderer.script_objects.iter_mut() {
        if vars.contains(&object.var_index) {
            object.model = 174;
        }
    }
    tick_arrows(&mut renderer, &map, 5);
    assert!(
        !renderer.hud_arrows[info_idx].has_target(),
        "the orphaned info arrow is cleared"
    );
}

/// A script arrow points around the player: off screen it rides the
/// ring at the slot's minimum radius, and `REMOVE_ARROW` clears it (the
/// slot stays allocated).
#[test]
fn a_script_arrow_rings_around_the_player_until_removed() {
    use crate::script::{ArrowCommand, ArrowTarget};
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer();
    renderer.set_player(100.0, 100.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    renderer.apply_arrow_commands(vec![
        ArrowCommand::Ensure(300),
        ArrowCommand::Point {
            var: 300,
            target: ArrowTarget::Coord(140.0, 100.0, 2.0),
        },
    ]);
    tick_arrows(&mut renderer, &map, 40);
    let slot = renderer.script_arrow_slots[&300];
    let arrow = &renderer.hud_arrows[slot];
    assert!(arrow.has_target() && arrow.is_visible(), "the arrow shows");
    let (x, y) = arrow.screen_pos_of();
    let offset = ((x - 400.0).powi(2) + (y - 300.0).powi(2)).sqrt();
    assert!(
        (20.0..=120.0).contains(&offset),
        "off screen the arrow rides the ring ({offset} px from the centre)"
    );
    assert!(x > 400.0, "east of the player, toward the target");
    renderer.apply_arrow_commands(vec![ArrowCommand::Remove(300)]);
    tick_arrows(&mut renderer, &map, 2);
    assert!(
        !renderer.hud_arrows[slot].has_target(),
        "REMOVE_ARROW clears the targets"
    );
}

/// A script character spawned from its declaration
/// (`SCRCMD_CHAR_DECSET_2D_3D` at level load, `SCRCMD_CREATE_CHAR` at
/// runtime) stands in the world under its variable: an arrow can point
/// at it, and the mission cleanup takes it out again.  (The shipped
/// level scripts declare almost no characters - mission scripts create
/// theirs with `CREATE_CHAR`.)
#[test]
fn script_chars_spawn_and_resolve_for_arrows_and_cleanup() {
    use crate::script::{ArrowCommand, ArrowTarget, CleanupEntry, CleanupKind, Creation};
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    // The declaration-pass path (`set_script_chars`).
    renderer.set_script_chars(
        &[crate::scr::ScrChar {
            index: 4242,
            x: 50.0,
            y: 60.0,
            z: 255.0,
            rotation_deg: 90.0,
            remap: 3,
            occupation: 7,
        }],
        &map,
    );
    // The runtime path (`CREATE_CHAR` drained by `execute_scripts`).
    renderer.spawn_creation(
        &Creation::Char {
            var: 4243,
            x: 52.0,
            y: 60.0,
            z: 255.0,
            rotation_deg: 0.0,
            remap: 5,
            occupation: 2,
        },
        &map,
    );
    for var in [4242usize, 4243] {
        let ped = renderer
            .peds
            .iter()
            .find(|p| p.var_index == var)
            .expect("the script character spawned");
        assert_eq!(ped.health, 100, "a script ped starts at full health");
        assert_eq!(ped.graphic, crate::renderer::peds::PED_GRAPHIC_CHARACTER);
        assert_ne!(ped.z, 255.0, "the height snapped to the ground");
    }
    assert_eq!(
        renderer
            .peds
            .iter()
            .find(|p| p.var_index == 4242)
            .unwrap()
            .occupation,
        7
    );
    // The player stands far away; the arrow at the ped rides its ring.
    renderer.set_player(10.0, 10.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect =
        egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0));
    renderer.apply_arrow_commands(vec![
        ArrowCommand::Ensure(310),
        ArrowCommand::Point {
            var: 310,
            target: ArrowTarget::Ped(4242),
        },
    ]);
    tick_arrows(&mut renderer, &map, 10);
    let slot = renderer.script_arrow_slots[&310];
    assert!(
        renderer.hud_arrows[slot].has_target() && renderer.hud_arrows[slot].is_visible(),
        "the arrow resolves the script ped and shows"
    );
    // The mission cleanup takes the ped out.
    renderer.apply_mission_cleanup(&[CleanupEntry {
        var: 4242,
        kind: CleanupKind::Ped,
        forced: false,
    }]);
    assert!(
        renderer.peds.iter().all(|p| p.var_index != 4242),
        "the cleanup removed the script ped"
    );
    assert!(
        renderer.peds.iter().any(|p| p.var_index == 4243),
        "the other script ped stays"
    );
}

/// The entity snapshot the VM checks read, and the char commands the
/// renderer applies: a ped's death and car ride show in the snapshot,
/// `CHAR_INTO_CAR` spawns the ped in the car, and `SET_CHAR_OBJ1`
/// stores the objective on the ped.
#[test]
fn the_snapshot_and_char_commands_track_the_script_peds() {
    use crate::script::{CharCommand, CharObjective, EntityKind};
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_script_chars(
        &[crate::scr::ScrChar {
            index: 4242,
            x: 50.0,
            y: 60.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 3,
            occupation: 7,
        }],
        &map,
    );
    renderer.test_car(37);
    renderer.parked_cars[0].var_index = 60;
    let snapshot = renderer.script_entity_snapshot();
    let ped = snapshot.iter().find(|e| e.var == 4242).expect("the ped");
    assert_eq!(ped.kind, EntityKind::Char);
    assert!(!ped.dead && ped.in_car.is_none(), "alive and on foot");
    let car = snapshot.iter().find(|e| e.var == 60).expect("the car");
    assert_eq!(car.kind, EntityKind::Car);
    assert!(!car.wrecked);
    // CHAR_INTO_CAR: a new ped inside the car at the car's place.
    renderer.apply_char_commands(vec![CharCommand::CharIntoCar {
        char_var: 4244,
        car_var: 60,
        remap: 9,
        occupation: 4,
    }]);
    let rider = renderer
        .peds
        .iter()
        .find(|p| p.var_index == 4244)
        .expect("the ped spawned in the car");
    assert_eq!(rider.in_car_var, Some(60));
    assert_eq!((rider.x, rider.y), (128.5, 128.5), "at the car");
    let snapshot = renderer.script_entity_snapshot();
    let rider = snapshot.iter().find(|e| e.var == 4244).expect("the rider");
    assert_eq!(rider.in_car, Some(60));
    assert_eq!(rider.car_model, 37);
    // SET_CHAR_OBJ1 stores the objective and resets its pass state.
    renderer.apply_char_commands(vec![CharCommand::SetObjective {
        var: 4242,
        objective: CharObjective {
            id: 26,
            target: None,
            variant: 0,
        },
    }]);
    let ped = renderer.peds.iter().find(|p| p.var_index == 4242).unwrap();
    assert_eq!(ped.objective.map(|o| o.id), Some(26));
    assert_eq!(ped.objective_status, 0);
    // Death shows in the snapshot.
    renderer
        .peds
        .iter_mut()
        .find(|p| p.var_index == 4242)
        .unwrap()
        .health = 0;
    let snapshot = renderer.script_entity_snapshot();
    assert!(snapshot.iter().find(|e| e.var == 4242).unwrap().dead);
}

/// The score/wanted/respect ops and `CHAR_DO_NOTHING`, applied by the
/// renderer: the score moves on the player variable only, the wanted
/// level clears, the gang respect moves (clamped), and the ped stands
/// down.
#[test]
fn score_wanted_respect_and_do_nothing_apply() {
    use crate::script::{CharCommand, CharObjective};
    let scr_data = std::fs::read(crate::test_data::data_file("wil.scr")).unwrap();
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let scr = crate::scr::ScrFile::parse(&scr_data).expect("wil.scr parses");
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_gangs(Gangs::of_level(
        &map.zones,
        &scr.gangs(),
        &scr.gang_kill_reactions(),
        &scr.strings(),
    ));
    renderer.player_var_index = 50;
    renderer.set_player(10.0, 10.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.player_mut().unwrap().score = 1000;
    renderer.wanted_points = 500;
    renderer.wanted_level = 3;
    let gang_name = renderer.gangs.all()[0].name.clone();
    renderer.apply_char_commands(vec![
        CharCommand::AddScore {
            var: 50,
            amount: 250,
        },
        CharCommand::AddScore {
            var: 51,
            amount: 250,
        }, // not the player: dropped
        CharCommand::ClearWanted { var: 50 },
        CharCommand::ChangeGangRespect {
            var: 50,
            gang: gang_name.clone(),
            delta: 40,
        },
    ]);
    assert_eq!(renderer.player().unwrap().score, 1250);
    assert_eq!((renderer.wanted_points, renderer.wanted_level), (0, 0));
    assert_eq!(renderer.gangs.by_name(&gang_name).unwrap().respect, 40);
    renderer.apply_char_commands(vec![
        CharCommand::AddScore {
            var: 50,
            amount: -5000,
        },
        CharCommand::ChangeGangRespect {
            var: 50,
            gang: gang_name.clone(),
            delta: 1000,
        },
        CharCommand::SetGangRespect {
            var: 50,
            gang: gang_name.clone(),
            value: -20,
        },
    ]);
    assert_eq!(
        renderer.player().unwrap().score,
        0,
        "the score saturates at 0"
    );
    let gang = renderer.gangs.by_name(&gang_name).unwrap();
    assert_eq!(gang.respect, -20);
    assert!(gang.kill_affects_respect, "SET_CHAR_RESPECT marks the gang");
    // DO_NOTHING stands a reacting ped down; the threat settings store.
    renderer.set_script_chars(
        &[crate::scr::ScrChar {
            index: 4242,
            x: 50.0,
            y: 60.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 3,
            occupation: 7,
        }],
        &map,
    );
    {
        let ped = renderer
            .peds
            .iter_mut()
            .find(|p| p.var_index == 4242)
            .unwrap();
        ped.flee_from = Some((0.0, 0.0));
        ped.state = 1;
        ped.objective = Some(CharObjective {
            id: 26,
            target: None,
            variant: 0,
        });
        ped.objective_status = 1;
    }
    renderer.apply_char_commands(vec![
        CharCommand::SetThreatReact {
            var: 4242,
            value: 3,
        },
        CharCommand::SetThreatSearch {
            var: 4242,
            value: 2,
        },
        CharCommand::DoNothing { var: 4242 },
    ]);
    let ped = renderer.peds.iter().find(|p| p.var_index == 4242).unwrap();
    assert_eq!(ped.threat_reaction, 3);
    assert_eq!(ped.threat_search, 2);
    assert_eq!(ped.state, 7, "standing");
    assert!(ped.flee_from.is_none() && ped.objective.is_none());
    assert_eq!(ped.objective_status, 0);
}

/// The gang/weapon/delete entity commands, applied by the renderer:
/// `ADD_CHAR_TO_GANG` joins the ped to its gang, `GIVE_WEAPON` arms it
/// (or the car), and `DELETE_ITEM` takes the entity out of its pool.
#[test]
fn the_entity_commands_apply() {
    use crate::script::{CharCommand, CleanupKind, EntityCommand};
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    // A script character, a car and an object, each under its variable.
    renderer.set_script_chars(
        &[crate::scr::ScrChar {
            index: 4242,
            x: 50.0,
            y: 60.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 3,
            occupation: 7,
        }],
        &map,
    );
    renderer.test_car(37);
    renderer.parked_cars[0].var_index = 60;
    renderer.set_script_objects(
        &[crate::scr::ScrObject {
            index: 70,
            model: 163,
            x: 55.0,
            y: 65.0,
            z: 2.0,
            rotation_deg: 0.0,
            param: 0,
        }],
        &map,
    );
    assert!(
        renderer.script_objects.iter().any(|o| o.var_index == 70),
        "the object was placed"
    );

    // The character joins its gang and is armed.
    renderer.apply_char_commands(vec![
        CharCommand::AddToGang {
            var: 4242,
            gang: "yakuzagang".to_string(),
        },
        CharCommand::GivePedWeapon {
            var: 4242,
            weapon: 0,
            ammo: 0,
        },
    ]);
    let ped = renderer.peds.iter().find(|p| p.var_index == 4242).unwrap();
    assert_eq!(ped.gang.as_deref(), Some("yakuzagang"));
    assert_eq!(ped.weapon, Some(0));

    // The car is given its weapon (the bomb, slot 0).
    renderer.apply_entity_commands(vec![EntityCommand::GiveCarWeapon {
        var: 60,
        weapon: 15,
        ammo_clips: 50,
    }]);
    assert!(
        renderer.parked_cars[0].car_weapons[0].is_some(),
        "the car got its weapon"
    );

    // The car resistances set and clear the car_flag bits.
    use crate::script::CarResistance;
    renderer.apply_entity_commands(vec![EntityCommand::CarResistance {
        var: 60,
        resistance: CarResistance::Bullet,
        on: true,
    }]);
    assert!(
        renderer.parked_cars[0].flags & crate::cars::damage::car_flag::BULLETPROOF != 0,
        "the car is bulletproof"
    );
    renderer.apply_entity_commands(vec![EntityCommand::CarResistance {
        var: 60,
        resistance: CarResistance::Bullet,
        on: false,
    }]);
    assert_eq!(
        renderer.parked_cars[0].flags & crate::cars::damage::car_flag::BULLETPROOF,
        0,
        "the bulletproof flag is cleared again"
    );

    // CHANGE_CAR_LOCK locks the car (locked_1 blocks entering) and
    // unlocks it again (unlocked_3).
    renderer.apply_entity_commands(vec![EntityCommand::ChangeCarLock {
        var: 60,
        lock_type: 1,
    }]);
    assert!(
        !renderer.parked_cars[0].enterable,
        "the locked car cannot be entered"
    );
    renderer.apply_entity_commands(vec![EntityCommand::ChangeCarLock {
        var: 60,
        lock_type: 3,
    }]);
    assert!(
        renderer.parked_cars[0].enterable,
        "the unlocked car can be entered"
    );

    // DELETE_ITEM takes each entity out of its pool.
    renderer.apply_entity_commands(vec![
        EntityCommand::Delete {
            var: 70,
            kind: CleanupKind::Object,
        },
        EntityCommand::Delete {
            var: 60,
            kind: CleanupKind::Car,
        },
        EntityCommand::Delete {
            var: 4242,
            kind: CleanupKind::Ped,
        },
    ]);
    assert!(
        renderer.script_objects.iter().all(|o| o.var_index != 70),
        "the object is gone"
    );
    assert!(
        renderer.parked_cars.iter().all(|c| c.var_index != 60),
        "the car is gone"
    );
    assert!(
        renderer.peds.iter().all(|p| p.var_index != 4242),
        "the ped is gone"
    );
}

/// PED_GRAPHIC sets the ped's graphic type and remap palette, applied by
/// the renderer (`apply_char_commands`).
#[test]
fn ped_graphic_applies() {
    use crate::script::CharCommand;
    let gmp_data = std::fs::read(crate::test_data::data_file("wil.gmp")).unwrap();
    let map = crate::map::parse_gmp(&gmp_data).expect("wil.gmp parses");
    let mut renderer = test_renderer_with_sty();
    renderer.set_script_chars(
        &[crate::scr::ScrChar {
            index: 4242,
            x: 50.0,
            y: 60.0,
            z: 2.0,
            rotation_deg: 0.0,
            remap: 3,
            occupation: 7,
        }],
        &map,
    );
    renderer.apply_char_commands(vec![CharCommand::SetPedGraphic {
        var: 4242,
        graphic: PED_GRAPHIC_CIVILIAN,
        remap: 9,
    }]);
    let ped = renderer.peds.iter().find(|p| p.var_index == 4242).unwrap();
    assert_eq!(ped.graphic, PED_GRAPHIC_CIVILIAN);
    assert_eq!(ped.remap, 9);
}

/// `ADD_MULTIPLIER` adds to the player's score multiplier, applied only
/// for the player's variable.
#[test]
fn add_score_multiplier_applies() {
    use crate::script::CharCommand;
    let mut renderer = test_renderer_with_sty();
    renderer.player_var_index = 50;
    renderer.set_player(10.0, 10.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.player_mut().unwrap().score_multiplier = 1;

    renderer.apply_char_commands(vec![CharCommand::AddScoreMultiplier { var: 50, amount: 3 }]);
    assert_eq!(
        renderer.player().unwrap().score_multiplier,
        4,
        "the multiplier was added"
    );

    // A non-player variable is ignored.
    renderer.apply_char_commands(vec![CharCommand::AddScoreMultiplier {
        var: 51,
        amount: 10,
    }]);
    assert_eq!(
        renderer.player().unwrap().score_multiplier,
        4,
        "a non-player variable is ignored"
    );
}

/// `SET_NO_COLLIDE` (173) / `CLEAR_NO_COLLIDE` (174) set/clear the car's
/// no-collision-damage flag, applied by the renderer.
#[test]
fn car_no_collide_applies() {
    use crate::script::EntityCommand;
    let mut renderer = test_renderer();
    let mut car = test_car(128.5, 128.5, 0.3, 0.3);
    car.model = 37;
    car.var_index = 60;
    renderer.parked_cars.push(car);

    renderer.apply_entity_commands(vec![EntityCommand::CarNoCollide { var: 60, on: true }]);
    assert!(
        renderer.parked_cars[0].flags & crate::cars::damage::car_flag::NO_COLLISION_DAMAGE != 0,
        "the car is no-collide"
    );

    renderer.apply_entity_commands(vec![EntityCommand::CarNoCollide { var: 60, on: false }]);
    assert_eq!(
        renderer.parked_cars[0].flags & crate::cars::damage::car_flag::NO_COLLISION_DAMAGE,
        0,
        "the no-collide flag is cleared again"
    );
}

/// `EXPLODE_NO_RING2` creates an explosion at the given position,
/// applied by the renderer - with its blast (radius 1.0).
#[test]
fn explode_no_ring_applies() {
    use crate::script::EntityCommand;
    let mut renderer = test_renderer_with_sty();
    renderer.apply_entity_commands(vec![EntityCommand::Explode {
        x: 10.5,
        y: 20.25,
        z: 2.0,
        radius: 1.0,
    }]);
    // An explosion was spawned at the given position.
    assert_eq!(renderer.explosions.len(), 1);
    let explosion = &renderer.explosions[0];
    assert!((explosion.x - 10.5).abs() < 0.001);
    assert!((explosion.y - 20.25).abs() < 0.001);
    assert!((explosion.z - 2.0).abs() < 0.001);
    assert_eq!(renderer.blasts.len(), 1, "the explosion left a blast");
    assert_eq!(renderer.blasts[0].radius, 1.0);
}

/// `EXPLODE_*1` on a car variable explodes the car itself (the item
/// blast, whatever the command's type).
#[test]
fn explode_item_on_a_car_explodes_the_car() {
    use crate::script::EntityCommand;
    let mut renderer = test_renderer_with_sty();
    let mut car = test_car(10.5, 20.25, 0.25, 0.5);
    car.var_index = 42;
    renderer.parked_cars.push(car);
    renderer.apply_entity_commands(vec![EntityCommand::ExplodeItem {
        var: 42,
        radius: 0.5,
    }]);
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the named car exploded"
    );
    assert_eq!(renderer.blasts.len(), 1, "the car left its blast");
    assert_eq!(renderer.blasts[0].radius, 1.0, "the item blast");
    assert!(!renderer.blasts[0].by_player, "no shooter is credited");
}

/// `SET_DOOR_MANUAL`/`OPEN_DOOR`/`CLOSE_DOOR`/`SET_DOOR_AUTO` applied by the
/// renderer toggle the door's state, keyed by its variable.
#[test]
fn door_commands_apply_to_doors() {
    use crate::script::{Door, DoorKind, EntityCommand};
    let mut renderer = test_renderer_with_sty();
    renderer.doors.push(Door::new(60));

    renderer.apply_entity_commands(vec![EntityCommand::Door {
        var: 60,
        kind: DoorKind::Manual,
    }]);
    assert!(renderer.doors[0].manual, "the door is manual");
    assert!(!renderer.doors[0].open, "the door is still closed");

    renderer.apply_entity_commands(vec![EntityCommand::Door {
        var: 60,
        kind: DoorKind::Open,
    }]);
    assert!(renderer.doors[0].open, "the door is now open");

    renderer.apply_entity_commands(vec![EntityCommand::Door {
        var: 60,
        kind: DoorKind::Close,
    }]);
    assert!(!renderer.doors[0].open, "the door is closed again");

    renderer.apply_entity_commands(vec![EntityCommand::Door {
        var: 60,
        kind: DoorKind::Auto,
    }]);
    assert!(!renderer.doors[0].manual, "the door is automatic again");
}

/// The doors the level script declares (`DOOR_DECLARE_*`) are placed by
/// the renderer, closed and automatic, named by their declaration index -
/// the variable the door commands address.
#[test]
fn script_doors_are_placed() {
    use crate::scr::ScrDoor;
    use crate::script::DoorKind;
    let mut renderer = test_renderer_with_sty();
    renderer.set_script_doors(&[ScrDoor {
        kind: crate::scr::SCRCMD_DOOR_DECLARE_D1,
        index: 42,
        double: true,
        x: 100,
        y: 120,
        z: 2,
        face: 1,
        gr_id: 3,
        open_type: 0,
        close_type: 1,
        close_delay: 50,
        check_x: 99.5,
        check_y: 119.5,
        check_z: 2.0,
        check_w: 2.0,
        check_h: 1.0,
        flip: 0,
        reversed: 0,
        open_target: 0,
    }]);
    assert_eq!(renderer.doors.len(), 1);
    let door = &renderer.doors[0];
    assert_eq!(door.var, 42, "the door is named by its declaration index");
    assert!(door.double, "a D1 is a double door");
    assert_eq!((door.x, door.y, door.z), (100, 120, 2));
    assert!(!door.open, "the door starts closed");
    assert!(!door.manual, "the door starts automatic");

    // The door commands of the scripts find it by that variable.
    renderer.apply_entity_commands(vec![crate::script::EntityCommand::Door {
        var: 42,
        kind: DoorKind::Open,
    }]);
    assert!(renderer.doors[0].open, "OPEN_DOOR opens the placed door");
}

/// The lights the level script declares in the declaration pass join the
/// static lights (and their grid), and a `LIGHT_DECSET2` the VM queues at
/// runtime spawns another one.
#[test]
fn script_lights_are_placed_and_spawned() {
    use crate::scr::ScrLight;
    use crate::script::EntityCommand;
    let light = |x: f32, y: f32| ScrLight {
        kind: crate::scr::SCRCMD_CREATE_LIGHT2,
        index: 0,
        x,
        y,
        z: 2.0,
        argb: 0x00FF8040,
        radius: 5.0,
        intensity: 255,
        on_time: 0,
        off_time: 0,
        shape: 0,
    };
    let mut renderer = test_renderer_with_sty();
    let before = renderer.lights.len();
    renderer.set_script_lights(&[light(10.0, 20.0)]);
    assert_eq!(
        renderer.lights.len(),
        before + 1,
        "the declared light is placed"
    );
    let placed = &renderer.lights[before];
    assert_eq!(
        placed.color,
        [1.0, 128.0 / 255.0, 64.0 / 255.0],
        "the argb colour is scaled to channels"
    );
    assert_eq!(placed.intensity, 1.0, "the intensity is scaled to 0..1");
    assert!(
        renderer
            .light_grid
            .query(10.0, 20.0)
            .contains(&(before as u32)),
        "the grid finds the placed light at its place"
    );

    // A light created by a mission thread (`LIGHT_DECSET2`) joins them.
    renderer.apply_entity_commands(vec![EntityCommand::CreateLight {
        var: 60,
        light: light(30.0, 40.0),
    }]);
    assert_eq!(
        renderer.lights.len(),
        before + 2,
        "the created light is spawned"
    );
    assert!(
        renderer
            .light_grid
            .query(30.0, 40.0)
            .contains(&((before + 1) as u32)),
        "the grid finds the spawned light at its place"
    );
}

/// `ADD_GROUP` (153): the ped at the variable leads a new group and gains
/// its followers - the same look, a sixth of a tile apart on x and y each,
/// as members of the group.
#[test]
fn add_group_spawns_followers() {
    use crate::script::CharCommand;
    let mut renderer = test_renderer_with_sty();
    let mut leader = test_ped(10.0, 20.0, 2.0, 0.0);
    leader.var_index = 60;
    renderer.peds.push(leader);

    renderer.apply_char_commands(vec![CharCommand::AddGroup { var: 60, count: 3 }]);

    assert_eq!(renderer.peds.len(), 4, "the leader plus three followers");
    let group = renderer.peds[0].group;
    assert_ne!(group, 0, "the leader leads a group");
    assert!(renderer.peds[0].group_leader, "the leader leads");
    for (i, ped) in renderer.peds.iter().enumerate().skip(1) {
        assert_eq!(ped.group, group, "follower {i} is in the group");
        assert!(!ped.group_leader, "follower {i} is a member");
        assert_eq!(ped.var_index, usize::MAX, "a follower is no script ped");
        // The engine trails them a sixth of a tile apart on x and y each,
        // the first at the leader (`kFpOneSixth * i` from i = 0).
        let expected = ((i - 1) as f32) / 6.0;
        assert!(
            (ped.x - (10.0 + expected)).abs() < 0.001 && (ped.y - (20.0 + expected)).abs() < 0.001,
            "follower {i} sits a sixth of a tile from the leader: {:?}",
            (ped.x, ped.y)
        );
    }
}

/// A member of a script ped group walks after its follow target (the
/// leader, or the member before it in a chain) with the tiered speeds, and
/// stands within the stand distance; the leader and a ped out of a group
/// do not follow.
#[test]
fn group_members_follow_the_leader() {
    use crate::renderer::peds::tick_ped_group_follow;
    let mut member = test_ped(10.0, 10.0, 2.0, 0.0);
    member.group = 7;
    // The follow re-aims when the behaviour timer runs out.
    member.timer = 0;
    let target_pos = [(14.0, 10.0, 2.0)];
    let pred = [Some(0usize)];

    // Far from the target: it runs after it.
    let active = tick_ped_group_follow(&mut member, 0, &pred, &target_pos);
    assert!(active, "the member follows");
    assert_eq!(member.state, 4, "the member runs");

    // Close: it stands behind the target.
    member.x = 13.95;
    let active = tick_ped_group_follow(&mut member, 0, &pred, &target_pos);
    assert!(active, "the member still follows up close");
    assert_eq!(member.state, 7, "the member stands");

    // The leader does not follow.
    let mut leader = test_ped(10.0, 10.0, 2.0, 0.0);
    leader.group = 7;
    leader.group_leader = true;
    assert!(!tick_ped_group_follow(&mut leader, 0, &pred, &target_pos));

    // A ped out of a group does not follow.
    let mut dummy = test_ped(10.0, 10.0, 2.0, 0.0);
    assert!(!tick_ped_group_follow(&mut dummy, 0, &pred, &target_pos));
}

/// `DESTROY_GROUP` (419): the members leave the group and stand (no
/// objective), as the engine's `DestroyGroup` leaves them.
#[test]
fn destroy_group_clears_membership() {
    use crate::script::{CharCommand, CharObjective};
    let mut renderer = test_renderer_with_sty();
    let mut leader = test_ped(10.0, 20.0, 2.0, 0.0);
    leader.var_index = 60;
    leader.objective = Some(CharObjective {
        id: 26,
        target: None,
        variant: 0,
    });
    renderer.peds.push(leader);
    renderer.apply_char_commands(vec![CharCommand::AddGroup { var: 60, count: 2 }]);
    assert_eq!(renderer.peds.len(), 3);
    // A member with its own script objective.
    let mut extra = test_ped(30.0, 40.0, 2.0, 0.0);
    extra.var_index = 61;
    extra.objective = Some(CharObjective {
        id: 17,
        target: None,
        variant: 0,
    });
    renderer.peds.push(extra);
    renderer.apply_char_commands(vec![CharCommand::AddCharToGroup {
        group_var: 60,
        char_var: 61,
    }]);
    assert_eq!(renderer.peds[3].group, renderer.peds[0].group);

    renderer.apply_char_commands(vec![CharCommand::DestroyGroup { var: 60 }]);

    for ped in &renderer.peds {
        assert_eq!(ped.group, 0, "no ped is in a group after the destroy");
        assert!(!ped.group_leader, "no ped leads after the destroy");
    }
    assert!(
        renderer.peds[0].objective.is_none() && renderer.peds[3].objective.is_none(),
        "the members stand (no objective)"
    );
    assert!(renderer.group_types.is_empty(), "the group type is dropped");
}

/// `ADD_PATROL_POINT` (205): the waypoint joins the ped's route and the
/// first point gives it the patrol objective (42); further points keep the
/// objective.
#[test]
fn add_patrol_point_sets_the_objective_and_stores_the_point() {
    use crate::script::CharCommand;
    let mut renderer = test_renderer_with_sty();
    let mut ped = test_ped(10.0, 20.0, 2.0, 0.0);
    ped.var_index = 60;
    renderer.peds.push(ped);

    renderer.apply_char_commands(vec![
        CharCommand::AddPatrolPoint {
            var: 60,
            x: 12.0,
            y: 22.0,
            z: 2.0,
        },
        CharCommand::AddPatrolPoint {
            var: 60,
            x: 14.0,
            y: 24.0,
            z: 2.0,
        },
    ]);

    let ped = &renderer.peds[0];
    assert_eq!(
        ped.objective.map(|o| o.id),
        Some(42),
        "the first point gives the patrol objective"
    );
    assert_eq!(
        ped.patrol,
        vec![(12.0, 22.0, 2.0), (14.0, 24.0, 2.0)],
        "the waypoints join the route in order"
    );
    assert_eq!(ped.patrol_index, 0, "the route starts at its first point");
}

/// The patrol objective (42) walks the ped at its waypoint and loops the
/// route: at the point the index advances, and the route loops back.
#[test]
fn the_patrol_objective_walks_the_route() {
    use crate::script::CharObjective;
    let map = pavement_field_map();
    let parked_cars: Vec<ParkedCarSprite> = Vec::new();
    let mut ped = test_ped(10.0, 10.0, 2.0, 0.0);
    ped.var_index = 60;
    ped.objective = Some(CharObjective {
        id: 42,
        target: None,
        variant: 0,
    });
    ped.patrol = vec![(10.0, 10.0, 2.0), (14.0, 10.0, 2.0)];
    ped.patrol_index = 0;
    let targets: Vec<(usize, f32, f32, f32, bool)> = Vec::new();
    let objects: Vec<(usize, f32, f32)> = Vec::new();

    // At the first point: the index advances to the second.
    let outcome = crate::renderer::peds::tick_script_objective(
        &mut ped,
        &map,
        &parked_cars,
        &targets,
        &objects,
        usize::MAX,
        None,
        false,
    );
    assert!(outcome.handled, "the patrol objective is handled");
    assert_eq!(
        ped.patrol_index, 1,
        "the route advanced to the second point"
    );

    // Walking at the second point: the index stays until it arrives.
    let far = crate::renderer::peds::tick_script_objective(
        &mut ped,
        &map,
        &parked_cars,
        &targets,
        &objects,
        usize::MAX,
        None,
        false,
    );
    assert!(far.handled, "the patrol objective is handled");
    assert_eq!(ped.patrol_index, 1, "the second point is not reached yet");

    // At the second point: the route loops back to the first.
    ped.x = 14.0;
    ped.y = 10.0;
    let back = crate::renderer::peds::tick_script_objective(
        &mut ped,
        &map,
        &parked_cars,
        &targets,
        &objects,
        usize::MAX,
        None,
        false,
    );
    assert!(back.handled, "the patrol objective is handled");
    assert_eq!(
        ped.patrol_index, 0,
        "the route loops back to its first point"
    );
}

/// `SET_CHAR_OBJ_FOLLOW` (315) stores the objective and the offset point
/// on the ped, and the follow-car objective (56) walks the ped at the
/// point `distance` out of the car at `angle` off its facing - and fails
/// when the car is gone.
#[test]
fn the_follow_car_objective_walks_the_offset_point() {
    use crate::script::{CharCommand, CharObjectiveTarget};
    let map = pavement_field_map();
    let mut renderer = test_renderer_with_sty();
    let mut ped = test_ped(10.0, 10.0, 2.0, 0.0);
    ped.var_index = 60;
    renderer.peds.push(ped);
    let mut car = test_car(12.0, 12.0, 0.5, 0.5);
    car.var_index = 61;
    car.rotation = 0.0;
    renderer.parked_cars.push(car);

    // The command: objective 56 on car 61, 90 degrees off, 1 tile out.
    renderer.apply_char_commands(vec![CharCommand::SetFollowCar {
        var: 60,
        objective: 56,
        car_var: 61,
        angle: 90,
        distance: 1.0,
    }]);
    let ped = &renderer.peds[0];
    assert_eq!(
        ped.objective.map(|o| o.id),
        Some(56),
        "the objective is set"
    );
    assert_eq!(
        ped.objective.as_ref().and_then(|o| o.target),
        Some(CharObjectiveTarget::Var(61)),
        "the target is the car"
    );
    assert_eq!(ped.follow_car, Some((90.0, 1.0)), "the offset is stored");

    // The objective walks at the offset point: 90 degrees off a car facing
    // 0 (south, +y), the point is a tile east of it (13, 12).
    let targets: Vec<(usize, f32, f32, f32, bool)> = Vec::new();
    let objects: Vec<(usize, f32, f32)> = Vec::new();
    let parked = &renderer.parked_cars;
    let ped = &mut renderer.peds[0];
    let outcome = crate::renderer::peds::tick_script_objective(
        ped,
        &map,
        parked,
        &targets,
        &objects,
        usize::MAX,
        None,
        false,
    );
    assert!(outcome.handled, "the follow objective is handled");
    assert_eq!(ped.state, 3, "the ped walks after the car");
    assert!(
        ped.angle > 0.0,
        "the ped turns towards the offset point east of it"
    );

    // The car gone: the objective fails.
    renderer.parked_cars.clear();
    let parked = &renderer.parked_cars;
    let ped = &mut renderer.peds[0];
    let outcome = crate::renderer::peds::tick_script_objective(
        ped,
        &map,
        parked,
        &targets,
        &objects,
        usize::MAX,
        None,
        false,
    );
    assert!(outcome.handled, "the follow objective is handled");
    assert_eq!(ped.objective_status, 2, "the car gone fails the objective");
}

/// The driving orders store their values on the ped: `CHAR_DRIVE_AGGR`
/// (306), `CHAR_DRIVE_SPEED` (307) and `SET_CHAR_OCCUPATION` (410).
#[test]
fn the_driving_orders_store_on_the_ped() {
    use crate::script::CharCommand;
    let mut renderer = test_renderer_with_sty();
    let mut ped = test_ped(10.0, 20.0, 2.0, 0.0);
    ped.var_index = 60;
    renderer.peds.push(ped);

    renderer.apply_char_commands(vec![
        CharCommand::SetDriveAggressive { var: 60, on: true },
        CharCommand::SetRunSpeed {
            var: 60,
            speed: 1.25,
        },
        CharCommand::SetOccupation {
            var: 60,
            occupation: 39,
        },
    ]);

    let ped = &renderer.peds[0];
    assert!(ped.drive_aggressive, "the ped drives aggressively");
    assert_eq!(ped.run_speed, 1.25, "the run speed is stored");
    assert_eq!(ped.occupation, 39, "the occupation is stored");
}

/// `SET_FAV_CAR` (408) stores the car model on the ped.
#[test]
fn the_set_fav_car_applies() {
    use crate::script::CharCommand;
    let mut renderer = test_renderer_with_sty();
    let mut ped = test_ped(10.0, 20.0, 2.0, 0.0);
    ped.var_index = 60;
    renderer.peds.push(ped);

    renderer.apply_char_commands(vec![CharCommand::SetFavCar { var: 60, model: 37 }]);

    assert_eq!(renderer.peds[0].gang_car_model, 37, "the model is stored");
}

/// `CREATE_SOUND` (328) adds the sound object to the level's script
/// sounds, where it plays for a player near it.
#[test]
fn the_create_sound_applies() {
    use crate::script::EntityCommand;
    use crate::sounds::SoundObject;
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.apply_entity_commands(vec![EntityCommand::CreateSound {
        sound: SoundObject {
            kind: 3,
            x: 132.5,
            y: 128.5,
            z: 2.0,
            instant: false,
        },
    }]);
    renderer.update_world(&map, 1.0 / 30.0);
    assert_eq!(
        renderer.script_sounds().len(),
        1,
        "the created sound plays for the nearby player"
    );
}

/// `ENABLE_CRANE`/`DISABLE_CRANE` (248/249) switch the crane of the
/// declaration on and off.
#[test]
fn the_crane_switch_applies() {
    use crate::scr::ScrCrane;
    use crate::script::EntityCommand;
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_cranes(
        &[ScrCrane {
            kind: crate::scr::SCRCMD_CRANE_TARGET_DEC,
            index: 42,
            x: 128.5,
            y: 128.5,
            home_rotation_deg: 0.0,
            home_crane: None,
            target: None,
            second: None,
        }],
        None,
        &[],
        &[],
        &[],
        &[],
        &map,
    );
    assert_eq!(renderer.cranes.len(), 1, "the crane is placed");
    assert!(!renderer.cranes[0].disabled, "it starts working");

    renderer.apply_entity_commands(vec![EntityCommand::CraneSwitch {
        bp: 42,
        enabled: false,
    }]);
    assert!(renderer.cranes[0].disabled, "DISABLE_CRANE stops it");

    renderer.apply_entity_commands(vec![EntityCommand::CraneSwitch {
        bp: 42,
        enabled: true,
    }]);
    assert!(!renderer.cranes[0].disabled, "ENABLE_CRANE starts it again");
}

/// `GET_CAR_FROM_CRANE` (188) binds the car on the crane's hook to the
/// script variable; the engine leaves the car on the hook.
#[test]
fn the_get_car_from_crane_applies() {
    use crate::scr::ScrCrane;
    use crate::script::EntityCommand;
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_cranes(
        &[ScrCrane {
            kind: crate::scr::SCRCMD_CRANE_TARGET_DEC,
            index: 42,
            x: 128.5,
            y: 128.5,
            home_rotation_deg: 0.0,
            home_crane: None,
            target: None,
            second: None,
        }],
        None,
        &[],
        &[],
        &[],
        &[],
        &map,
    );
    let mut car = test_car(128.5, 128.5, 0.5, 0.5);
    car.var_index = usize::MAX;
    renderer.parked_cars.push(car);
    // The car stands on the crane's hook.
    renderer.cranes[0].hooked = Some(0);

    renderer.apply_entity_commands(vec![EntityCommand::GetCarFromCrane {
        crane_bp: 42,
        car_var: 60,
    }]);

    assert_eq!(
        renderer.parked_cars[0].var_index, 60,
        "the hooked car is bound to the variable"
    );
    assert_eq!(
        renderer.cranes[0].hooked,
        Some(0),
        "the car stays on the hook"
    );
}

/// `SET_AMBIENT` (226) sets the ambient light level of the level.
#[test]
fn the_set_ambient_applies() {
    use crate::script::EntityCommand;
    let mut renderer = test_renderer_with_sty();
    renderer.apply_entity_commands(vec![EntityCommand::SetAmbient { level: 0.7 }]);
    assert!(
        (renderer.ambient - 0.7).abs() < 0.001,
        "the ambient is set at once"
    );
}

/// `MAKE_MUGGERS` (365) sets the flag and half of the spawned peds become
/// muggers, whatever the zone's ratios say.
#[test]
fn the_make_muggers_applies() {
    use crate::script::EntityCommand;
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.apply_entity_commands(vec![EntityCommand::MakeMuggers { on: true }]);
    assert!(renderer.make_all_muggers, "the flag is set");
    let mut muggers = 0;
    for _ in 0..200 {
        if renderer.choose_ped_kind(&map, 128.5, 128.5) == PedKind::Mugger {
            muggers += 1;
        }
    }
    assert!(
        muggers > 50,
        "about half of the peds are muggers: {muggers}/200"
    );
}

/// `CHANGE_POLICE` (418) caps the wanted stars the police answer to, and
/// the wanted level follows at once.
#[test]
fn the_change_police_applies() {
    use crate::script::EntityCommand;
    let mut renderer = test_renderer_with_sty();
    // The player is at the maximum wanted level.
    renderer.wanted_points = 12000;
    renderer.wanted_level = renderer.wanted_star_count();
    assert_eq!(renderer.wanted_star_count(), 6, "six stars at 12000 points");
    renderer.apply_entity_commands(vec![EntityCommand::ChangePolice { max_stars: 3 }]);
    assert_eq!(renderer.max_wanted_stars, 3, "the cap is set");
    assert_eq!(renderer.wanted_star_count(), 3, "the star count is capped");
    assert_eq!(
        renderer.wanted_level, 3,
        "the wanted level is capped at once"
    );
}

/// `GIVE_WEAPON` on the player's variable arms the player through
/// `PlayerWeapons` - the player is not in `self.peds`, so a lookup that
/// only searched the peds dropped it (the tutorial's "there is a pistol
/// inside" never armed the player).
#[test]
fn give_weapon_on_the_player_arms_the_player() {
    let mut renderer = test_renderer_with_sty();
    renderer.player = Some(crate::renderer::player::Player::new(
        128.5,
        128.5,
        2.0,
        0.0,
        jumping_player_sprites(),
    ));
    renderer.player_var_index = 50;
    renderer.apply_char_commands(vec![crate::script::CharCommand::GivePedWeapon {
        var: 50,
        weapon: 0,
        ammo: 10,
    }]);
    let player = renderer.player.as_ref().unwrap();
    assert_eq!(
        player.weapons.current_kind(),
        Some(crate::weapons::WeaponType::Pistol),
        "the player carries the pistol the command named"
    );
    assert!(
        player
            .weapons
            .current()
            .is_some_and(|weapon| weapon.has_ammo()),
        "the pistol has the ammo the command named"
    );
}

/// `START_BASIC_KF`'s weapon (`SetKFWeapon`): the player holds the
/// frenzy weapon with infinite ammo, and `ClearKFWeapon` at the frenzy's
/// end restores the weapon and ammo held before it.
#[test]
fn kf_weapon_is_infinite_and_clears_back() {
    let mut renderer = test_renderer_with_sty();
    renderer.player = Some(crate::renderer::player::Player::new(
        128.5,
        128.5,
        2.0,
        0.0,
        jumping_player_sprites(),
    ));
    renderer.player_var_index = 50;
    // The player holds the pistol with three clips.
    renderer
        .player
        .as_mut()
        .unwrap()
        .weapons
        .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 3);
    renderer.apply_char_commands(vec![crate::script::CharCommand::SetKFWeapon {
        var: 50,
        weapon: 1, // the SMG: the frenzy weapon of ste's tank frenzy is a
                   // car weapon; a ped weapon (1) exercises the same path
    }]);
    {
        let player = renderer.player.as_ref().unwrap();
        assert_eq!(
            player.weapons.current_kind(),
            Some(crate::weapons::WeaponType::Smg),
            "the frenzy weapon is in hand"
        );
        assert!(
            player
                .weapons
                .weapon(crate::weapons::WeaponType::Smg)
                .is_some_and(|weapon| weapon.is_infinite_ammo()),
            "with infinite ammo"
        );
        assert!(player.kf_state.is_some(), "the frenzy state is kept");
    }
    renderer.apply_char_commands(vec![crate::script::CharCommand::ClearKFWeapon { var: 50 }]);
    let player = renderer.player.as_ref().unwrap();
    assert!(player.kf_state.is_none(), "the frenzy state is gone");
    assert_eq!(
        player.weapons.current_kind(),
        Some(crate::weapons::WeaponType::Pistol),
        "the pistol from before the frenzy is back in hand"
    );
    assert!(
        !player
            .weapons
            .weapon(crate::weapons::WeaponType::Smg)
            .is_some_and(|weapon| weapon.is_infinite_ammo()),
        "the infinite ammo is gone"
    );
    assert!(
        player
            .weapons
            .weapon(crate::weapons::WeaponType::Pistol)
            .is_some_and(|weapon| weapon.has_ammo()),
        "the pistol kept its three clips"
    );
}

/// `SET_ALL_CONTROLS` off zeroes the player's input (`update_player`
/// does not move the player); on again it walks.  `SET_ENTER_STATUS`
/// flips the enter-vehicles flag, and `NO_CHARS_OFF_BUS` sets the bus
/// flag.
#[test]
fn all_controls_off_freezes_the_player_input() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.player = Some(crate::renderer::player::Player::new(
        128.5,
        128.5,
        2.0,
        90.0,
        jumping_player_sprites(),
    ));
    renderer.player_var_index = 50;
    let forward = PlayerInput {
        forward: true,
        ..Default::default()
    };
    let position = |r: &MapRenderer| {
        let player = r.player.as_ref().unwrap();
        (player.x, player.y)
    };
    // Controls on (the default): the player walks.
    let before = position(&renderer);
    renderer.update_player(forward, &map, GAME_TICK);
    assert_ne!(position(&renderer), before, "the player walks");
    // All controls off: the same input does nothing.
    renderer.apply_char_commands(vec![crate::script::CharCommand::SetAllControls {
        var: 50,
        on: false,
    }]);
    assert!(renderer.player.as_ref().unwrap().disable_all_controls);
    let before = position(&renderer);
    renderer.update_player(forward, &map, GAME_TICK);
    assert_eq!(position(&renderer), before, "the player stands still");
    // On again: walks.
    renderer.apply_char_commands(vec![crate::script::CharCommand::SetAllControls {
        var: 50,
        on: true,
    }]);
    renderer.update_player(forward, &map, GAME_TICK);
    assert_ne!(position(&renderer), before, "the player walks again");
    // The enter-vehicles flag follows its command.
    renderer.apply_char_commands(vec![crate::script::CharCommand::SetEnterVehicles {
        var: 50,
        on: false,
    }]);
    assert!(renderer.player.as_ref().unwrap().disable_enter_vehicles);
    renderer.apply_char_commands(vec![crate::script::CharCommand::SetEnterVehicles {
        var: 50,
        on: true,
    }]);
    assert!(!renderer.player.as_ref().unwrap().disable_enter_vehicles);
    // The bus flag.
    renderer.apply_entity_commands(vec![crate::script::EntityCommand::NoCharsOffBus {
        on: true,
    }]);
    assert!(renderer.transport.stop_getting_off_bus());
}

/// `MAKE_CAR_DUMMY` (100) gives the script car a dummy driver, traffic
/// AI, physics and a started engine, so it drives off by itself.
#[test]
fn make_car_dummy_gives_the_car_a_driver_and_ai() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_parked_cars(
        &[crate::scr::ScrCar {
            index: 1660,
            model: crate::cars::models::MESSER,
            x: 128.0,
            y: 128.0,
            z: 2.0,
            rotation_deg: 90.0,
            remap: 0,
            trailer_id: -1,
            alarm: false,
        }],
        &map,
    );
    let car = &renderer.parked_cars[0];
    assert!(
        car.driver.is_none() && car.traffic.is_none(),
        "parked first"
    );
    renderer.apply_entity_commands(vec![crate::script::EntityCommand::MakeCarDummy {
        var: 1660,
    }]);
    let car = &renderer.parked_cars[0];
    assert!(car.driver.is_some(), "the dummy driver is in");
    assert_eq!(
        car.driver.as_ref().unwrap().occupation,
        4,
        "a dummy driver_4"
    );
    assert!(car.traffic.is_some(), "the AI control is initialised");
    assert!(car.physics.is_some(), "the traffic physics is built");
    assert!(car.engine_status.is_on(), "the engine runs");
}

/// `PUT_CAR_ON_TRAILER` (316): the car's picture rides on the trailer as
/// cargo, the car leaves the world, and the snapshot still reports it
/// standing on the trailer.
#[test]
fn put_car_on_trailer_loads_the_car_as_cargo() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_parked_cars(
        &[
            crate::scr::ScrCar {
                index: 1,
                model: crate::cars::models::MEDICAR,
                x: 120.0,
                y: 128.0,
                z: 2.0,
                rotation_deg: 90.0,
                remap: 0,
                trailer_id: -1,
                alarm: false,
            },
            crate::scr::ScrCar {
                index: 2,
                model: crate::cars::models::PICKUP,
                x: 136.0,
                y: 128.0,
                z: 2.0,
                rotation_deg: 90.0,
                remap: 0,
                trailer_id: -1,
                alarm: false,
            },
        ],
        &map,
    );
    renderer.apply_entity_commands(vec![crate::script::EntityCommand::PutCarOnTrailer {
        car_var: 1,
        trailer_var: 2,
    }]);
    assert_eq!(
        renderer.parked_cars.len(),
        1,
        "the loaded car left the world"
    );
    let trailer = &renderer.parked_cars[0];
    assert_eq!(trailer.var_index, 2, "the trailer remains");
    assert!(trailer.cargo.is_some(), "the car rides on it as cargo");
    let snapshot = renderer.script_entity_snapshot();
    let loaded = snapshot
        .iter()
        .find(|e| e.var == 1)
        .expect("the loaded car is still named");
    assert_eq!(loaded.trailer_partner, Some(2), "standing on the trailer");
    assert!(snapshot.iter().any(|e| e.var == 2), "the trailer is named");
}

/// The icon of a gang draws only its logo over the car: the engine
/// clears the pixels of palette index 1 - the red background of the
/// icon - from the sprites of the definitions 287 to 293 when the
/// definitions are built (`ObjectDefinitions::
/// ClearColour1PixelsOfDefinitions287To293`, reG2
/// `Source/ObjectDefinitions.cpp:1091`), via
/// `sprite_index::ClearPixelsOfColour_5ABAA0` (reG2
/// `Source/gtx_0x106C.cpp:1279`), which writes the transparent index 0
/// over every pixel of that colour.
#[test]
fn the_gang_icons_draw_only_their_logo() {
    let mut renderer = test_renderer_with_sty();
    let sprg = renderer.sty_file.get_section(b"SPRG").expect("SPRG");
    let sprx = renderer.sty_file.get_section(b"SPRX").expect("SPRX");
    let bases = renderer.sty_file.sprite_graphic_bases().expect("bases");
    for model in 287u16..=293 {
        let icons = renderer.code_object_sprites(model);
        let [icon] = icons.as_slice() else {
            panic!("the icon {model} has one sprite");
        };
        // The raw palette indices of the sprite in the style file.
        let definition = crate::objects::code_object(model).expect("the icon");
        let global = bases[2] as usize + definition.base_sprite as usize;
        let entry = global * 8;
        let data_ptr = u32::from_le_bytes([
            sprx.data[entry],
            sprx.data[entry + 1],
            sprx.data[entry + 2],
            sprx.data[entry + 3],
        ]) as usize;
        let width = sprx.data[entry + 4] as usize;
        let height = sprx.data[entry + 5] as usize;
        let mut raw_transparent = 0usize;
        let mut raw_background = 0usize;
        for y in 0..height {
            for x in 0..width {
                match sprg.data[data_ptr + y * 256 + x] {
                    0 => raw_transparent += 1,
                    1 => raw_background += 1,
                    _ => {}
                }
            }
        }
        assert!(
            raw_background > 0,
            "the icon {model} has a background to clear in wil.sty"
        );
        // Every pixel of the background is transparent in the picture,
        // so only the logo of the gang draws over the car.
        let drawn_transparent = icon.pixels.chunks(4).filter(|p| p[3] == 0).count();
        assert_eq!(
            drawn_transparent,
            raw_transparent + raw_background,
            "the icon {model} draws only its logo"
        );
    }
}
