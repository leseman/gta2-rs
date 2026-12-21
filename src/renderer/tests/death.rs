//! The tests of the death of the player, the hospital and the respawn.

use super::common::*;
use crate::renderer::player::{PlayerDraw, DEATH_HOURS, GAME_TICK, RESPAWN_INVINCIBILITY};
use crate::renderer::powerups::{PowerUp, POWERUP_DURATION};
use crate::renderer::*;

/// The clock of the day runs at one in-game minute per real second.
#[test]
fn the_clock_runs_a_minute_per_second() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    assert_eq!(renderer.clock, 0.0, "the clock starts at midnight");
    for _ in 0..30 {
        renderer.tick_clock(GAME_TICK);
    }
    assert!(
        (renderer.clock - 1.0).abs() < 0.01,
        "one second is one in-game minute: {}",
        renderer.clock
    );
}

/// The armour absorbs the damage before the health does.
#[test]
fn the_armour_absorbs_the_damage() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert_eq!(player.health(), 100, "the ped starts healthy");
    assert_eq!(player.armour(), 0, "the ped starts without armour");

    player.take_damage(30, None);
    assert_eq!(player.health(), 70, "without armour the health takes it");
    assert_eq!(player.armour(), 0);

    player.add_armour(50);
    player.take_damage(30, None);
    assert_eq!(player.armour(), 20, "the armour absorbs the damage");
    assert_eq!(player.health(), 70, "the health is untouched");

    player.add_armour(100);
    assert_eq!(player.armour(), 100, "the armour never exceeds the maximum");
    player.add_health(100);
    assert_eq!(player.health(), 100, "the health never exceeds the maximum");
}

/// A dead player is taken to the hospital and comes back to life there.
#[test]
fn a_dead_player_is_taken_to_the_hospital() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // The accident: the health is gone and the player is dead.
    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    assert!(renderer.player().expect("player").is_dead());

    // The corpse stays where the player died while the death countdown
    // runs (`Player::Wasted`: `mDeathCountdown = 70`).
    for _ in 0..10 {
        renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    }
    let player = renderer.player().expect("player");
    assert!(player.is_dead(), "the corpse is still on the ground");
    assert!(player.is_down(), "the player lies down");
    assert_eq!((player.x, player.y), (50.0, 50.0), "the player died here");

    // When the countdown is over the hospital takes the player.
    for _ in 0..100 {
        if !renderer.player().expect("player").is_dead() {
            break;
        }
        renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    }

    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player is alive again");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    // The player is inside the restart zone of the map.
    assert!(
        (122..130).contains(&(player.x.floor() as i32))
            && (91..100).contains(&(player.y.floor() as i32)),
        "the player is at {},{} - outside the hospital",
        player.x,
        player.y
    );
    assert_eq!(player.z, 2.0, "the player stands on the ground");
    // The camera follows the player to the hospital.
    assert_eq!(
        (renderer.camera.center_x, renderer.camera.center_y),
        (player.x, player.y)
    );
}

/// The hospital takes the weapons away.
#[test]
fn the_player_loses_the_weapons_at_the_hospital() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    let player = renderer.player_mut().expect("player");
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 5),
        "the pistol is picked up"
    );
    assert!(player.weapons.has_any_ammo(), "the player is armed");

    player.take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    let player = renderer.player().expect("player");
    assert!(
        !player.weapons.has_any_ammo(),
        "the player comes back from the hospital unarmed"
    );
    assert!(
        player.weapons.current().is_none(),
        "nothing is in the hands of the player"
    );
}

/// The wanted level is cleared when the player is wasted: the hospital
/// respawn wipes the wanted points (`Ped::RespawnPed` -> `ped2_respawned_29`
/// -> the think tick clears them, `Ped.cpp:4507`), the same clear the
/// arrest makes.
#[test]
fn a_wasted_player_loses_the_wanted_level() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.set_wanted_level(3);
    assert_eq!(renderer.wanted_level, 3, "the player is wanted");
    assert!(renderer.wanted_points > 0, "the wanted points are there");

    // The accident: the health is gone and the player is dead.
    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    assert!(renderer.player().expect("player").is_dead());
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    assert_eq!(renderer.wanted_level, 0, "the wanted level is gone");
    assert_eq!(renderer.wanted_points, 0, "the wanted points are gone");
    assert_eq!(renderer.wanted_cooldown, 0, "the cool-down is reset");
}

/// The death takes the pickups away: the armour, the weapons and the
/// power-ups.
///
/// The health and the armour are power-ups in the original - the armour is
/// a power-up with a timer (`Player::CollectPowerUp_564D60`) - so the
/// accident takes them away.  The money stays: the player did not spend it.
#[test]
fn the_death_takes_the_pickups_away() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    let player = renderer.player_mut().expect("player");
    player.add_armour(60);
    player.add_score(500);
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 5),
        "the pistol is picked up"
    );
    player
        .powerups
        .start(PowerUp::DoubleDamage, POWERUP_DURATION);
    player
        .powerups
        .start(PowerUp::GetOuttaJail, POWERUP_DURATION);

    // The accident: the armour takes the first of the damage, so the
    // player needs more than the health to die.
    player.take_damage(100 + 60, None);
    assert!(renderer.player().expect("player").is_dead());
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    assert_eq!(player.armour(), 0, "the armour is gone");
    assert!(!player.weapons.has_any_ammo(), "the weapons are gone");
    assert!(
        !player.powerups.is_active(PowerUp::DoubleDamage),
        "the double damage is gone"
    );
    assert!(
        !player.powerups.is_active(PowerUp::GetOuttaJail),
        "the get out of jail card is gone"
    );
    assert_eq!(player.score(), 500, "the money stays");
}

/// The accident costs the player eight hours of the day.
#[test]
fn the_death_costs_the_player_eight_hours() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.clock = 600.0;

    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    assert_eq!(
        renderer.clock,
        600.0 + DEATH_HOURS * 60.0,
        "the clock of the game is eight hours later"
    );
}

/// The clock of the day wraps around when the death is late in the day.
#[test]
fn the_death_costs_the_player_eight_hours_at_night() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));
    renderer.clock = 23.0 * 60.0;

    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    assert_eq!(
        renderer.clock,
        7.0 * 60.0,
        "the clock of the game is seven in the morning"
    );
}

/// A living player is not moved anywhere.
#[test]
fn a_living_player_stays_where_they_are() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    assert!(!renderer.respawn_player(&map), "the player is alive");
    assert_eq!(renderer.player_position(), Some([50.0, 50.0, 2.0]));
}

/// The player is invulnerable for a short while after the respawn.
///
/// The world is still dangerous when the player comes back from the
/// hospital: the bullet that killed them may still be flying and the cars
/// do not stop for them.  The rebuild gives the player five seconds of
/// grace (the notes §28.10).
#[test]
fn the_player_is_invulnerable_after_the_respawn() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    let player = renderer.player().expect("player");
    assert!(
        player.is_invulnerable(),
        "the player is protected after the respawn"
    );
    assert_eq!(
        player.respawn_invulnerability(),
        RESPAWN_INVINCIBILITY,
        "the grace period is five seconds long"
    );

    // The bullets do nothing to the player.
    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player cannot be hurt"
    );
}

/// The grace period after the respawn wears off.
#[test]
fn the_grace_period_after_the_respawn_wears_off() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer
        .player_mut()
        .expect("player")
        .take_damage(100, None);
    // The death countdown is over (the timing has its own tests).
    renderer.player_mut().expect("player").death_left = 0;
    renderer.respawn_player(&map);

    // The world ticks for a little longer than the grace period.
    for _ in 0..51 {
        renderer.update_player(PlayerInput::default(), &map, 0.1);
    }

    let player = renderer.player().expect("player");
    assert!(!player.is_invulnerable(), "the grace period is over");
    renderer.player_mut().expect("player").take_damage(25, None);
    assert_eq!(
        renderer.player().expect("player").health(),
        75,
        "the player can be hurt again"
    );
}

/// The money never goes negative.
#[test]
fn the_money_never_goes_negative() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert_eq!(player.score(), 0, "the player starts with no money");
    player.add_score(250);
    assert_eq!(player.score(), 250);
    assert!(player.spend_score(100), "the player can afford it");
    assert_eq!(player.score(), 150);
    assert!(!player.spend_score(1000), "the player cannot afford it");
    assert_eq!(player.score(), 150, "the money is unchanged");
}

/// The money never goes past the maximum.
#[test]
fn the_money_never_goes_past_the_maximum() {
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert_eq!(MAX_SCORE, 9_999_999, "the maximum is $9,999,999");

    player.add_score(MAX_SCORE);
    assert_eq!(player.score(), MAX_SCORE);
    player.add_score(MAX_SCORE);
    assert_eq!(player.score(), MAX_SCORE, "the money is capped");

    player.set_score(MAX_SCORE + 1);
    assert_eq!(player.score(), MAX_SCORE, "the money is capped");
    player.set_score(100);
    assert_eq!(player.score(), 100, "the money can be set lower");
}

/// A player killed from the front plays the fall and then lies as its
/// corpse (`Char::UpdateDead_552E90`, like the peds).
#[test]
fn a_player_killed_from_the_front_falls_and_lies_down() {
    use crate::renderer::peds::Corpse;

    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // Two pistol bullets from the south travelling north into the
    // south-facing player: from the front (180 degrees).
    for _ in 0..2 {
        let mut bullet = test_ped_bullet(128.5, 128.7, 2.0, 180.0, crate::weapons::bullet::PISTOL);
        bullet.speed = 0.2;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    let player = renderer.player().expect("player");
    assert!(player.is_dead(), "the bullets killed the player");
    let down = player.down.expect("the death fall");
    assert!(
        down.fatal && down.front,
        "the fall from the front: {down:?}"
    );
    assert!(
        matches!(down.pose, Corpse::Lying19 | Corpse::Lying13),
        "the pose of the front fall: {:?}",
        down.pose
    );

    // The fall plays out and the player lies as its corpse, still dead.
    for _ in 0..45 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let player = renderer.player().expect("player");
    assert!(player.is_dead(), "the countdown is not over yet");
    assert!(
        matches!(player.draw, PlayerDraw::Corpse { .. }),
        "the corpse is drawn: {:?}",
        player.draw
    );
}

/// A player that was knocked down by a punch gets up again after his
/// lying time (`mLyingOnFloorTimer = 20` for the player).
#[test]
fn a_knocked_down_player_gets_up_again() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    renderer
        .player_mut()
        .expect("player")
        .knock_down(true, crate::renderer::peds::PLAYER_LYING_TIME);
    assert!(renderer.player().expect("player").is_down());

    // While down the player does not move.
    for _ in 0..10 {
        renderer.update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let player = renderer.player().expect("player");
    assert_eq!(
        (player.x, player.y),
        (128.5, 128.5),
        "no walking while down"
    );
    assert!(player.is_down(), "still down");

    // After the lying time the player is up and walks again.
    for _ in 0..25 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    assert!(
        !renderer.player().expect("player").is_down(),
        "the player got up"
    );
}
