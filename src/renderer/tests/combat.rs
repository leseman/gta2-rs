//! The tests of the weapons: the bullets and the power-ups.

use super::common::*;
use crate::renderer::combat::{
    bullet_hit_ped, bullet_hits_wall, bullet_ped_damage, Bullet, BulletHit, Throw,
    ITEM_BLAST_RADIUS, LARGE_BLAST_RADIUS, SMALL_33_BLAST_RADIUS, SMALL_BLAST_RADIUS,
};
use crate::renderer::peds::{PedDeath, PedRng, PedSpriteSet, ShoveOutcome, PED_GRAPHIC_CIVILIAN};
use crate::renderer::player::{PlayerDraw, PlayerFrame, GAME_TICK};
use crate::renderer::powerups::{PowerUp, POWERUP_DURATION};
use crate::renderer::*;

/// A ped with a weapon shoots instead of punching.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` only uses the punch
/// animation (`Char_Anim_state::Punching_4`) when the ped has no
/// weapon; with a weapon it shows the shooting frame
/// (`Char_Anim_state::Standing_2` -> `baseId + 139`).
#[test]
fn a_ped_with_a_weapon_shoots_instead_of_punching() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);

    // Without a weapon the ped punches.
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        matches!(
            renderer.player.as_ref().unwrap().draw,
            PlayerDraw::Punch { .. }
        ),
        "without a weapon the ped punches"
    );

    // With a weapon it shoots.
    let mut renderer = test_renderer();
    renderer.set_player(10.0, 20.0, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .unwrap()
        .weapons
        .add_weapon_with_ammo(crate::weapons::WeaponType::Pistol, 10);
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..Default::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        matches!(
            renderer.player.as_ref().unwrap().draw,
            PlayerDraw::Fire { .. }
        ),
        "with a weapon the ped shoots"
    );
}

/// The bullets stop at a wall, but they pass a fence.
///
/// The faces of the map blocks carry a wall bit (bit 10) and a bullet
/// bit (bit 11); only the second one stops a bullet.
#[test]
fn the_bullets_stop_at_a_bullet_wall() {
    let bullet = Bullet {
        x: 10.5,
        y: 20.5,
        z: 2.0,
        angle: 90.0,
        speed: 0.2,
        level: 1,
        lifetime: 25,
        model: 254,
        origin_x: 10.5,
        origin_y: 20.5,
        sprite: StySprite {
            width: 2,
            height: 3,
            pixels: vec![255; 2 * 3 * 4],
        },
        texture: None,
        from_player: false,
    };

    // A wall that stops the bullets: the wall bit and the bullet bit.
    let mut map = walkable_flat_map();
    map.blocks[1].left = 0x0C00;
    assert!(
        bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the wall stops the bullet"
    );

    // A fence: the wall bit without the bullet bit.
    let mut map = walkable_flat_map();
    map.blocks[1].left = 0x0400;
    assert!(
        !bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the bullet passes the fence"
    );

    // The bullet stays in its tile.
    let map = walkable_flat_map();
    assert!(
        !bullet_hits_wall(&map, &bullet, 10.9, 20.5),
        "the bullet is still in the same tile"
    );
}

/// A bullet shot along the y axis stops at the wall in front of it - the
/// destination tile's top face (`wall_blocks_crossing` names the face the
/// destination enters by `Top` when the move goes towards bigger y).
#[test]
fn the_bullet_shot_along_the_y_axis_stops_at_the_wall() {
    let bullet = Bullet {
        x: 10.5,
        y: 20.5,
        z: 2.0,
        angle: 0.0,
        speed: 1.0,
        level: 1,
        lifetime: 25,
        model: 254,
        origin_x: 10.5,
        origin_y: 20.5,
        sprite: StySprite {
            width: 2,
            height: 3,
            pixels: vec![255; 2 * 3 * 4],
        },
        texture: None,
        from_player: false,
    };

    // Moving towards bigger y: the destination's top face.
    let mut map = walkable_flat_map();
    map.blocks[1].top = 0x0C00;
    assert!(
        bullet_hits_wall(&map, &bullet, 10.5, 21.5),
        "the wall in front of the bullet (top face) stops it"
    );

    // Moving towards smaller y: the destination's bottom face.
    let mut map = walkable_flat_map();
    map.blocks[1].bottom = 0x0C00;
    assert!(
        bullet_hits_wall(&map, &bullet, 10.5, 19.5),
        "the wall in front of the bullet (bottom face) stops it"
    );
}

/// The bullets fly over a half wall: `GetEffectiveBlock_4DFE60` returns
/// air for a partial block (slope bits `0xD4..=0xF4`), whatever its
/// faces say.
#[test]
fn the_bullets_fly_over_a_half_wall() {
    let bullet = test_bullet(10.5, 20.5);
    let mut map = walkable_flat_map();
    set_block(
        &mut map,
        11,
        20,
        1,
        BlockInfo {
            left: 0x0C00,
            right: 0x0C00,
            top: 0x0C00,
            bottom: 0x0C00,
            lid: 0,
            arrows: 0,
            slope_type: 0xE0, // partial block
        },
    );
    assert!(
        !bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the half wall is air for the bullets"
    );
}

/// A gradient slope lets the bullets fly along the ramp: the engine skips
/// the faces across the gradient (`IsNorthOrSouthGradSlope_4634B0`), but
/// the face of the tall edge still stops them.
#[test]
fn the_bullets_fly_along_a_slope() {
    let bullet = test_bullet(10.5, 20.5);

    // A slope that runs north-south: its east and west faces are open.
    let mut map = walkable_flat_map();
    set_block(&mut map, 11, 20, 1, slope_block(0x04));
    assert!(
        !bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the bullets fly along the ramp, not into its side"
    );

    // The tall edge of the same slope stops them.
    let bullet = test_bullet(11.5, 19.5);
    assert!(
        bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the tall edge of the slope stops the bullets"
    );
}

/// A diagonal wall is solid for the bullets: `GetEffectiveBlock_4DFE60`
/// replaces it with a block whose four faces all collide.
#[test]
fn a_diagonal_wall_stops_the_bullets() {
    let bullet = test_bullet(10.5, 20.5);
    let mut map = walkable_flat_map();
    set_block(
        &mut map,
        11,
        20,
        1,
        BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0xC4, // diagonal wall
        },
    );
    assert!(
        bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the diagonal wall stops the bullets on every face"
    );
}

/// A wall counts from either side: the engine scans the bounding box, so
/// the face of the block the bullet leaves is tested too.
#[test]
fn a_wall_stops_the_bullets_from_either_side() {
    let bullet = test_bullet(10.5, 20.5);
    let mut map = walkable_flat_map();
    set_block(
        &mut map,
        10,
        20,
        1,
        BlockInfo {
            left: 1,
            right: 0x0C00,
            top: 3,
            bottom: 4,
            lid: 5,
            arrows: 0,
            slope_type: 0x02,
        },
    );
    assert!(
        bullet_hits_wall(&map, &bullet, 11.5, 20.5),
        "the wall is drawn on the block the bullet leaves"
    );
}

/// The bullets hit the real pedestrian sprites - not a box around them.
///
/// The pedestrian sprite of the game is about a quarter of a tile wide and
/// only a part of it is opaque, so the hit area of the bullets is the
/// picture of the pedestrian and nothing else.
#[test]
fn the_bullets_hit_the_real_ped_sprites() {
    let data = match std::fs::read(crate::test_data::data_file("wil.sty")) {
        Ok(data) => data,
        Err(_) => return,
    };
    let sty = crate::sty::StyFile::parse(&data).unwrap();
    let pal = sty.extract_palette_data();
    let set = PedSpriteSet::load(&sty, &pal, PED_GRAPHIC_CIVILIAN, 27);
    let frame = set.walk.first().expect("a walk frame");
    let sprite = &frame.sprite;
    let width = sprite.width as usize;
    let height = sprite.height as usize;

    // The first opaque pixel of the picture and the first transparent one.
    let mut solid = None;
    let mut empty = None;
    for y in 0..height {
        for x in 0..width {
            let alpha = sprite.pixels[(y * width + x) * 4 + 3];
            if alpha > 0 && solid.is_none() {
                solid = Some((x, y));
            }
            if alpha == 0 && empty.is_none() {
                empty = Some((x, y));
            }
        }
    }
    let (solid, empty) = (
        solid.expect("an opaque pixel"),
        empty.expect("a transparent pixel"),
    );

    // The world position of a pixel of the sprite: the sprite is centred on
    // the pedestrian and one pixel is 1/64 of a tile.
    let pixel_position = |px: usize, py: usize| -> (f32, f32) {
        let lx = (px as f32 + 0.5) / 64.0 - width as f32 / 128.0;
        let ly = (py as f32 + 0.5) / 64.0 - height as f32 / 128.0;
        (10.0 + lx, 20.0 + ly)
    };

    let ped = test_ped(10.0, 20.0, 2.0, 0.0);
    let (sx, sy) = pixel_position(solid.0, solid.1);
    let bullet = test_ped_bullet(sx, sy, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, &ped, sprite, sx, sy).is_some(),
        "the bullet goes through the solid pixel ({solid:?})"
    );

    let (ex, ey) = pixel_position(empty.0, empty.1);
    let bullet = test_ped_bullet(ex, ey, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, &ped, sprite, ex, ey).is_none(),
        "the bullet goes through the transparent pixel ({empty:?})"
    );
}

/// A bullet that hits a ped damages it and is removed.
///
/// `Ped::HandlePedHitByObject_45D000`: non-player peds take 25 damage per
/// bullet hit (50 for the pistol, damage_amplifier 2).
#[test]
fn a_bullet_that_hits_a_ped_damages_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    let sprite = test_ped_sprite_set(16, 18);
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), sprite);

    // A machine gun bullet (model 254) at the ped's position does 25 damage.
    let bullet = test_ped_bullet(128.5, 128.5, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    let ped_sprite = renderer.ped_sprite(&renderer.peds[0]).expect("the sprite");
    let hit = bullet_hit_ped(&bullet, &renderer.peds[0], ped_sprite, 128.5, 128.7);
    assert!(hit.is_some(), "the bullet should hit the ped");

    // Apply damage directly to verify the amount.
    let mut ped = renderer.peds[0].clone();
    let mut rng = PedRng(7);
    ped.take_damage(
        bullet_ped_damage(crate::weapons::bullet::MACHINE_GUN),
        PedDeath::Killed,
        None,
        &mut rng,
    );
    assert_eq!(ped.health, 100 - 25, "a machine gun bullet does 25 damage");

    // A pistol bullet (model 265) does 50 damage.
    ped.take_damage(
        bullet_ped_damage(crate::weapons::bullet::PISTOL),
        PedDeath::Killed,
        None,
        &mut rng,
    );
    assert_eq!(ped.health, 100 - 25 - 50, "a pistol bullet does 50 damage");
}

/// A bullet that passes beside a ped misses it.
///
/// The ped is a small sprite - a quarter of a tile across - and only its
/// opaque pixels are solid.  The rebuild used to test the bullet against a
/// box of 1.4 tiles around the ped, so every shot in the neighbourhood hit.
#[test]
fn a_bullet_that_passes_beside_a_ped_misses_it() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    let ped = &renderer.peds[0];
    let sprite = renderer.ped_sprite(ped).expect("the sprite");

    // The sprite is 16x18 pixels, so 0.25 x 0.28 tiles: a bullet a fifth
    // of a tile beside the ped passes it.
    for offset in [0.2, 0.3, 0.5] {
        let bullet = test_ped_bullet(
            128.5 + offset,
            128.5,
            2.0,
            0.0,
            crate::weapons::bullet::MACHINE_GUN,
        );
        assert!(
            bullet_hit_ped(&bullet, ped, sprite, 128.5 + offset, 128.7).is_none(),
            "a bullet {offset} tiles beside the ped must miss it"
        );
    }
}

/// A bullet that flies over a ped hits it.
///
/// The bullets move a fifth of a tile per tick and the pedestrians are
/// smaller than that, so the whole path of the bullet is swept against the
/// sprite - not only the spot the bullet is on.
#[test]
fn a_fast_bullet_that_crosses_a_ped_hits_it() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    let ped = &renderer.peds[0];
    let sprite = renderer.ped_sprite(ped).expect("the sprite");

    // The bullet starts north of the ped and ends south of it: its path
    // crosses the sprite.
    let bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, ped, sprite, 128.5, 128.8).is_some(),
        "the bullet flies over the ped and must hit it"
    );
}

/// Only the opaque pixels of the ped are solid.
///
/// The transparent parts of the sprite - the space around the pedestrian -
/// let the bullets through.
#[test]
fn only_the_opaque_pixels_of_the_ped_are_solid() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));

    // A sprite of 16x16 pixels where only the left half is opaque.
    let mut pixels = vec![0u8; 16 * 16 * 4];
    for y in 0..16 {
        for x in 0..8 {
            let dst = (y * 16 + x) * 4;
            pixels[dst] = 255;
            pixels[dst + 1] = 255;
            pixels[dst + 2] = 255;
            pixels[dst + 3] = 255;
        }
    }
    renderer.ped_sprites.insert(
        (PED_GRAPHIC_CIVILIAN, 27),
        PedSpriteSet {
            walk: vec![PlayerFrame::new(StySprite {
                width: 16,
                height: 16,
                pixels,
            })],
            run: Vec::new(),
            standing: Vec::new(),
            walk_weapon: Vec::new(),
            run_weapon: Vec::new(),
            standing_fire: Vec::new(),
            corpses: Vec::new(),
            knockdown_front: Vec::new(),
            knockdown_behind: Vec::new(),
            fall: Vec::new(),
            electrocuted: Vec::new(),
        },
    );
    let ped = &renderer.peds[0];
    let sprite = renderer.ped_sprite(ped).expect("the sprite");

    // Through the solid half of the sprite.
    let bullet = test_ped_bullet(128.44, 128.5, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, ped, sprite, 128.44, 128.7).is_some(),
        "the bullet goes through the solid half"
    );

    // Through the transparent half of the sprite.
    let bullet = test_ped_bullet(128.56, 128.5, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        bullet_hit_ped(&bullet, ped, sprite, 128.56, 128.7).is_none(),
        "the bullet goes through the transparent half"
    );
}

/// The ped that is hit is the one the bullet flies over.
#[test]
fn the_bullet_hits_the_ped_it_flies_over() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(120.5, 120.5, 2.0, 0.0));
    renderer.peds.push(test_ped(122.5, 120.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies from the north over the second ped.
    let bullet = test_ped_bullet(122.5, 120.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    assert!(
        matches!(
            renderer.bullet_hit(&bullet, 122.5, 120.8),
            Some(BulletHit::Ped(1))
        ),
        "the second ped is in the way"
    );
}

/// A bullet that flies over a pedestrian damages it and is gone.
///
/// The whole path of the bullet is tested, so the pedestrian is hit even
/// when the bullet is already past it when the tick comes.
#[test]
fn a_bullet_damages_the_ped_it_flies_over() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 126.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies south over the pedestrian.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 75, "the pedestrian took the hit");
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// A bullet that flies beside a pedestrian goes on.
#[test]
fn a_bullet_beside_a_ped_goes_on() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 126.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies south half a tile beside the pedestrian.
    let mut bullet = test_ped_bullet(129.0, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 100, "the pedestrian was not hit");
    assert_eq!(renderer.bullet_count(), 1, "the bullet flies on");
}

/// A bullet that flies over the player damages it and is gone.
///
/// The player is a target like every pedestrian: the bullet has to cross
/// the picture of the player.  A machine gun bullet does 25 damage, a
/// pistol bullet 50 (`bullet_ped_damage`).
#[test]
fn a_bullet_that_flys_over_the_player_damages_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The bullet flies south over the player.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        75,
        "the player took the hit"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The armour takes the damage of the bullet before the health does.
///
/// The armour is a pool in the rebuild (like in GTA San Andreas), so it
/// absorbs the damage of the bullet first and the health takes the rest.
#[test]
fn the_armour_takes_the_damage_before_the_health() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.player_mut().expect("player").add_armour(20);

    // A machine gun bullet does 25 damage: the armour takes 20 of it and
    // the health the 5 that are left.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    let player = renderer.player().expect("player");
    assert_eq!(player.armour(), 0, "the armour took the first hit");
    assert_eq!(player.health(), 95, "the health took the rest");
}

/// The player is not hit by their own bullet.
///
/// The rocket launcher spawns its rocket on the spot of the player, so
/// the player would shoot themselves in the back without this.
#[test]
fn the_player_is_not_hit_by_their_own_bullet() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The bullet flies south over the player - but it is the player's own.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player was not hit by their own bullet"
    );
    assert_eq!(renderer.bullet_count(), 1, "the bullet flies on");
}

/// A bullet that passes beside the player misses it.
///
/// The player is a small sprite - a quarter of a tile across - and only
/// its opaque pixels are solid, the same way the pedestrians are hit.
#[test]
fn a_bullet_that_passes_beside_the_player_misses_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);

    // The sprite of the player is 18x16 pixels, so 0.28 x 0.25 tiles: a
    // bullet a fifth of a tile beside the player passes it.
    let mut bullet = test_ped_bullet(128.7, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the bullet passed beside the player"
    );
    assert_eq!(renderer.bullet_count(), 1, "the bullet flies on");
}

/// The bullet takes the one it meets first.
///
/// A bullet that crosses a pedestrian and the player takes the one that
/// is nearer to the spot the bullet started from.
#[test]
fn the_bullet_takes_the_one_it_meets_first() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // The pedestrian stands between the bullet and the player.
    renderer.peds.push(test_ped(128.5, 128.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    // The bullet flies south and crosses both of them.
    let mut bullet = test_ped_bullet(128.5, 127.7, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.8;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 75, "the pedestrian took the hit");
    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the pedestrian was in the way"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The invulnerability power-up makes the player immune.
#[test]
fn the_invulnerability_powerup_makes_the_player_immune() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::Invulnerability, POWERUP_DURATION);

    // The bullet flies south over the player.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player cannot be hurt"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The double damage power-up doubles the damage of the bullets of the
/// player.
#[test]
fn the_double_damage_powerup_doubles_the_damage_of_the_bullets() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::DoubleDamage, POWERUP_DURATION);

    // The bullet of the player flies south and crosses the pedestrian.
    let mut bullet = test_ped_bullet(128.5, 127.7, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.8;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.peds[0].health, 50,
        "the pedestrian took 50 damage instead of 25"
    );
}

/// The double fire rate power-up halves the time the weapon needs before
/// it fires again.
#[test]
fn the_double_fire_rate_powerup_halves_the_reload_timer() {
    let map = walkable_flat_map();
    let input = PlayerInput {
        attack: true,
        ..PlayerInput::default()
    };

    // Without the power-up the machine gun needs two ticks between the
    // shots.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Smg, 5),
        "the machine gun is picked up"
    );
    renderer.update_player(input, &map, 1.0 / 30.0);
    let player = renderer.player().expect("player");
    assert_eq!(
        player.weapons.current().expect("the weapon").reload_timer(),
        2,
        "the weapon is reloading"
    );

    // With the double fire rate the reload is one tick shorter.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    let player = renderer.player_mut().expect("player");
    assert!(
        player
            .weapons
            .add_weapon_with_ammo(crate::weapons::WeaponType::Smg, 5),
        "the machine gun is picked up"
    );
    player
        .powerups
        .start(PowerUp::DoubleFireRate, POWERUP_DURATION);
    renderer.update_player(input, &map, 1.0 / 30.0);
    let player = renderer.player().expect("player");
    assert_eq!(
        player.weapons.current().expect("the weapon").reload_timer(),
        1,
        "the weapon reloads twice as fast"
    );
}

/// The player collects the power-ups the level script places.
///
/// The power-ups are the objects 228 to 240; the model 235 is the double
/// damage powerup (`COLLECT_35` in the official scripting guide).
#[test]
fn the_player_collects_the_powerups() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .script_objects
        .push(test_script_object(235, 128.5, 128.5));

    renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);

    let player = renderer.player().expect("player");
    assert!(
        player.powerups.is_active(PowerUp::DoubleDamage),
        "the player has the double damage"
    );
    assert!(renderer.script_objects.is_empty(), "the power-up is gone");

    // Collecting the pickup plays its vocal (`sound_obj::
    // PlayPickupVoice_412D90`: the double damage is the vocal 44).
    assert_eq!(
        renderer.take_pickup_vocal(),
        Some("doubledamage.wav"),
        "the pickup vocal is queued for the game to play"
    );
    assert_eq!(
        renderer.take_pickup_vocal(),
        None,
        "the vocal is consumed once"
    );

    // And its name is queued for the top centre of the screen: the GXT
    // key `c35` of the double damage (`Hud_PickupText::ShowPickupText`:
    // the model minus 200, formatted `c%02d`).
    assert_eq!(
        renderer.take_pickup_text_key().as_deref(),
        Some("c35"),
        "the pickup text key is queued for the game to resolve"
    );
    assert_eq!(
        renderer.take_pickup_text_key(),
        None,
        "the key is consumed once"
    );

    // Shown, the name stays for 90 logic ticks and then counts down to
    // nothing (`Hud_PickupText::DecrementTimer`).
    renderer.show_pickup_text("Double Damage");
    assert_eq!(renderer.pickup_text_timer, 90);
    for _ in 0..89 {
        renderer.tick_pickup_text();
    }
    assert_eq!(renderer.pickup_text_timer, 1);
    renderer.tick_pickup_text();
    assert_eq!(renderer.pickup_text_timer, 0);
    renderer.tick_pickup_text();
    assert_eq!(
        renderer.pickup_text_timer, 0,
        "the timer does not underflow"
    );
}

/// A power-up wears off when its timer is over.
#[test]
fn a_powerup_wears_off() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::DoubleDamage, 0.05);

    // The power-up lasts for a twentieth of a second, so it is over after
    // the logic ticks of the update.
    renderer.update_player(PlayerInput::default(), &map, 0.2);

    assert!(
        !renderer
            .player()
            .expect("player")
            .powerups
            .is_active(PowerUp::DoubleDamage),
        "the power-up is over"
    );
}

/// An infinite power-up never wears off.
///
/// This is what the cheat codes do: the player keeps the power-up for the
/// rest of the game.
#[test]
fn an_infinite_powerup_never_wears_off() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::DoubleDamage);

    // The clock of the game runs and the power-up is still there.
    renderer.update_player(PlayerInput::default(), &map, 60.0);

    assert!(
        renderer
            .player()
            .expect("player")
            .powerups
            .is_active(PowerUp::DoubleDamage),
        "the double damage never wears off"
    );
}

/// The infinite invulnerability makes the player immune.
#[test]
fn the_infinite_invulnerability_makes_the_player_immune() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::Invulnerability);

    // The bullet flies south over the player.
    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.2;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player cannot be hurt"
    );
    assert_eq!(renderer.bullet_count(), 0, "the bullet is gone");
}

/// The invulnerability keeps the player out of the water.
///
/// The health of the player does not change at all while the
/// invulnerability lasts.
#[test]
fn the_invulnerability_keeps_the_player_out_of_the_water() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::Invulnerability);

    renderer.player_mut().expect("player").drown();

    assert_eq!(
        renderer.player().expect("player").health(),
        100,
        "the player does not drown"
    );
}

/// The infinite double damage doubles the damage of the bullets of the
/// player.
#[test]
fn the_infinite_double_damage_doubles_the_damage_of_the_bullets() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.0, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .set_infinite(PowerUp::DoubleDamage);

    // The bullet of the player flies south and crosses the pedestrian.
    let mut bullet = test_ped_bullet(128.5, 127.7, 2.0, 0.0, crate::weapons::bullet::MACHINE_GUN);
    bullet.speed = 0.8;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(
        renderer.peds[0].health, 50,
        "the pedestrian took 50 damage instead of 25"
    );
}

/// A player that is killed by a bullet is taken to the hospital.
///
/// The death of the player is not a special case: the health goes to zero
/// and the next tick takes the player to the hospital.
#[test]
fn a_player_killed_by_a_bullet_is_taken_to_the_hospital() {
    let map = hospital_map();
    let mut renderer = test_renderer();
    renderer.set_player(50.0, 50.0, 2.0, 0.0, jumping_player_sprites(), Some(&map));

    // Four pistol bullets are enough to kill the player.
    for _ in 0..4 {
        let mut bullet = test_ped_bullet(50.0, 49.7, 2.0, 0.0, crate::weapons::bullet::PISTOL);
        bullet.speed = 0.2;
        renderer.bullets.push(bullet);
        renderer.update_bullets(&map);
    }
    assert!(
        renderer.player().expect("player").is_dead(),
        "the bullets killed the player"
    );
    // The killing bullet travels south into the back of the south-facing
    // player: the angle between the bullet and the facing is 0, not more
    // than 90 degrees, so the fall is from behind
    // (`Ped::HandlePedHitByObject_45D000`).
    let down = renderer
        .player()
        .expect("player")
        .down
        .expect("the death fall");
    assert!(down.fatal && !down.front, "the fall from behind: {down:?}");

    // The corpse stays for the death countdown, then the hospital.
    for _ in 0..100 {
        if !renderer.player().expect("player").is_dead() {
            break;
        }
        renderer.update_player(PlayerInput::default(), &map, 1.0 / 30.0);
    }
    let player = renderer.player().expect("player");
    assert!(!player.is_dead(), "the player is alive again");
    assert_eq!(player.health(), 100, "the player comes back healthy");
    assert!(
        (122..130).contains(&(player.x.floor() as i32))
            && (91..100).contains(&(player.y.floor() as i32)),
        "the player is at {},{} - outside the hospital",
        player.x,
        player.y
    );
}

/// Explosions - rocket, grenade, car - and a thrown molotov landing
/// report a sound.
#[test]
fn an_explosion_is_reported() {
    let mut renderer = test_renderer();
    renderer.spawn_explosion(1.0, 1.0, 1.0);
    assert!(renderer
        .take_weapon_sounds()
        .contains(&WeaponSound::Explosion));

    let mut renderer = test_renderer();
    renderer.spawn_fire(1.0, 1.0, 1.0);
    assert!(
        renderer
            .take_weapon_sounds()
            .contains(&WeaponSound::Explosion),
        "a thrown molotov landing"
    );
}

/// The electro gun makes a sound when it is pulled, although it
/// shocks no shots.
#[test]
fn the_electro_gun_makes_a_sound() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(10.5, 10.5, 2.0, 0.0, PlayerSprites::default(), None);
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::ElectroGun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::ElectroGun.index() as i16);
    }
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    let sounds = renderer.take_weapon_sounds();
    assert!(
        sounds.contains(&WeaponSound::Fire(crate::weapons::WeaponType::ElectroGun)),
        "the electro gun was pulled: {sounds:?}"
    );
    // Held down, the crackle runs on every tick, hit or miss (the engine
    // queues sample 318 as a releasing sound on every pull).
    for _ in 0..2 {
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
    }
    let held = renderer
        .take_weapon_sounds()
        .into_iter()
        .filter(|sound| *sound == WeaponSound::Fire(crate::weapons::WeaponType::ElectroGun))
        .count();
    assert_eq!(held, 2, "one crackle a tick while the gun is held");
}

/// The electro gun jolts the peds in front of the player within two
/// tiles, and chains to the neighbors of a hit ped
/// (`Weapon::ChainShockTargets_5DFB60`).
#[test]
fn the_electrogun_jolts_the_peds_in_front_and_chains() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // The player faces east (90 degrees).
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::ElectroGun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::ElectroGun.index() as i16);
    }
    // One ped in front of the gun, one behind the first (in the chain),
    // one behind the player (outside the cone).
    renderer.peds.push(test_ped(129.5, 128.5, 2.0, 0.0));
    renderer.peds.push(test_ped(130.2, 128.6, 2.0, 0.0));
    renderer.peds.push(test_ped(127.5, 128.5, 2.0, 0.0));

    for _ in 0..10 {
        // Keep the peds where they are: the test is about the cone.
        for (index, ped) in renderer.peds.iter_mut().enumerate() {
            ped.state = 7;
            ped.timer = 400;
            let _ = index;
        }
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        renderer.take_weapon_sounds();
    }
    assert!(
        renderer.peds[0].shock >= 30,
        "the ped in front takes the shock: {}",
        renderer.peds[0].shock
    );
    assert!(
        renderer.peds[1].shock >= 30,
        "the chain reaches the second ped: {}",
        renderer.peds[1].shock
    );
    assert_eq!(
        renderer.peds[2].shock, 0,
        "the ped behind the player is outside the cone"
    );
    assert!(
        !renderer.electro_arcs.is_empty(),
        "the arcs of the jolts are drawn"
    );
}

/// A ped that the electro gun holds on its jolts is paralyzed at the
/// threshold and dies as the charred corpse; a gang member's death costs
/// the shot respect.
#[test]
fn the_electrogun_paralyzes_and_kills_a_gang_member() {
    use crate::renderer::peds::Corpse;

    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::ElectroGun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::ElectroGun.index() as i16);
    }
    // A member of the yakuza in front of the gun, standing still.
    renderer.set_gangs(crate::gangs::Gangs::of_list(vec![crate::gangs::Gang {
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
    }]));
    let mut ped = test_ped(129.5, 128.5, 2.0, 270.0);
    ped.kind = crate::renderer::peds::PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    renderer.peds.push(ped);

    // Hold the gun on him: the shock climbs five a tick (one away), the
    // hundred paralyzes him, and the paralysis ends in the charred corpse.
    let mut paralyzed = false;
    for _ in 0..300 {
        renderer.peds[0].state = 7;
        renderer.peds[0].timer = 400;
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        renderer.take_weapon_sounds();
        if renderer.peds[0].electrocuted > 0 {
            paralyzed = true;
            assert_eq!(
                renderer.peds[0].health, 100,
                "the paralyzed ped is not dead yet"
            );
            break;
        }
    }
    assert!(paralyzed, "the ped is paralyzed by the shock");
    for _ in 0..200 {
        if renderer.peds[0].health == 0 {
            break;
        }
        renderer.peds[0].state = 7;
        renderer.peds[0].timer = 400;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let ped = &renderer.peds[0];
    assert_eq!(ped.health, 0, "the ped died of the shock");
    assert_eq!(ped.corpse, Some(Corpse::Charred), "the charred corpse");
    assert_eq!(
        renderer.gangs.by_name("yakuzagang").unwrap().respect,
        -5,
        "the electrocution costs the shot respect"
    );
}

/// The electrify power-up shocks the peds that touch the player
/// (`Ped::ManageShocking_45BC70`, `ShockPedsAroundSprite`).
#[test]
fn the_electrify_powerup_shocks_peds_that_touch_the_player() {
    use crate::renderer::powerups::PowerUp;

    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer
        .player_mut()
        .expect("player")
        .powerups
        .start(PowerUp::Electrify, 30.0);
    renderer.peds.push(test_ped(128.9, 128.5, 2.0, 270.0));

    for _ in 0..10 {
        renderer.peds[0].state = 7;
        renderer.peds[0].timer = 400;
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    let ped = &renderer.peds[0];
    assert!(
        ped.health < 100,
        "the touching ped takes the shock: health {}",
        ped.health
    );
    assert!(
        !renderer.electro_arcs.is_empty(),
        "the arc of the touch is drawn"
    );
}

/// The flamethrower burns the peds in front of it
/// (`Weapon::flamethrower_5DD0F0` → `Ped::SetOnFire_45BE70`).
#[test]
fn the_flamethrower_sets_the_peds_on_fire() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    // The player faces east (90 degrees).
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::Flamethrower, 20);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::Flamethrower.index() as i16);
    }
    renderer.peds.push(test_ped(129.4, 128.5, 2.0, 270.0));
    // A ped out of the range: no fire.
    renderer.peds.push(test_ped(134.5, 128.5, 2.0, 270.0));

    for _ in 0..20 {
        renderer.peds[0].state = 7;
        renderer.peds[0].timer = 400;
        renderer.peds[1].state = 7;
        renderer.peds[1].timer = 400;
        renderer.update_player(
            PlayerInput {
                attack: true,
                ..PlayerInput::default()
            },
            &map,
            GAME_TICK,
        );
        renderer.take_weapon_sounds();
        if renderer.peds[0].on_fire {
            break;
        }
    }
    assert!(
        renderer.peds[0].on_fire,
        "the ped in the flame stream burns"
    );
    assert!(
        !renderer.peds[1].on_fire,
        "the ped out of the range does not burn"
    );
    // The flame beam is drawn every tick the gun fires, even when the
    // shot hits the close ped and dies on it: the stream does not depend
    // on the shot surviving the hit.
    assert!(
        !renderer.flame_stream.is_empty(),
        "the flame beam is drawn even when the shot hits the ped: {}",
        renderer.flame_stream.len()
    );
}

/// The ped that burns panics and flees, burns a tick a time and dies as
/// the charred corpse (`Ped::ManageBurning_45BE90`).
#[test]
fn a_burning_ped_flees_and_dies() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(126.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    // A member of the yakuza on fire, east of the player.
    renderer.set_gangs(crate::gangs::Gangs::of_list(vec![crate::gangs::Gang {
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
    }]));
    let mut ped = test_ped(128.5, 128.5, 2.0, 270.0);
    ped.kind = crate::renderer::peds::PedKind::Gang;
    ped.gang = Some("yakuzagang".to_string());
    renderer.peds.push(ped);
    renderer.peds[0].set_on_fire();
    let start_x = renderer.peds[0].x;

    // The ped runs away from the player: east, away from the player at
    // 128.5... it flees, so its x grows, and it burns a tick a time.
    for _ in 0..20 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
    }
    assert!(
        renderer.peds[0].x > start_x,
        "the burning ped flees the player: x {} -> {}",
        start_x,
        renderer.peds[0].x
    );
    assert_eq!(
        renderer.peds[0].health,
        100 - 20,
        "the ped burns a tick a time"
    );
    // The ped dies as the charred corpse, and the gang loses the shot
    // respect.  A ped on fire burns for a hundred ticks in all, but it has
    // fled off the screen by then and the engine deallocates a ped that
    // stays off screen for `gPedOffscreenDespawnTime_678656` ticks
    // (`Ped::StateMachineTick_4626B0`); little health is left so the burn to
    // death is reached before the despawn.
    renderer.peds[0].health = 5;
    for _ in 0..20 {
        renderer.update_player(PlayerInput::default(), &map, GAME_TICK);
        if renderer.peds[0].health == 0 {
            break;
        }
    }
    let ped = &renderer.peds[0];
    assert_eq!(ped.health, 0, "the ped burned to death");
    assert_eq!(ped.corpse, Some(crate::renderer::peds::Corpse::Charred));
    assert_eq!(
        renderer.gangs.by_name("yakuzagang").unwrap().respect,
        -5,
        "the fire death costs the shot respect"
    );
}

/// The flame stream is drawn: the sprites 73..78 of the object 112 rise
/// and die (`EmitFlameStreamSegment_53F4C0`).
#[test]
fn the_flame_stream_is_drawn() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.screen_rect = ped_screen();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::Flamethrower, 20);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::Flamethrower.index() as i16);
    }
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    // The flame shot died after a tick: the stream lives on.
    assert!(
        !renderer.flame_stream.is_empty(),
        "the flame stream was emitted: {}",
        renderer.flame_stream.len()
    );
    let layer = crate::renderer::mesh::sprite_layer(&map, 129.0, 128.5, 2.0);
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render_thrown(ui, ped_screen(), &map, layer);
        });
    });
    let pictures = frame_pictures(&output);
    let manager = ctx.tex_manager();
    let manager = manager.read();
    let uploaded = pictures
        .keys()
        .filter_map(|id| manager.meta(*id).map(|meta| meta.name.clone()))
        .collect::<Vec<_>>();
    output.textures_delta.clear();
    assert!(
        uploaded.iter().any(|name| name == "flame_stream"),
        "the flame stream texture was uploaded: {uploaded:?}"
    );
}

/// The arcs of the electro gun are drawn.
///
/// `render_thrown` used to return early when nothing was thrown and
/// nothing exploded - which is exactly the electro gun's case - so the
/// jolts were emitted but never painted.
#[test]
fn the_arcs_of_the_electrogun_are_drawn() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.screen_rect = ped_screen();
    renderer.set_player(128.5, 128.5, 2.0, 90.0, jumping_player_sprites(), None);
    if let Some(player) = renderer.player.as_mut() {
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::ElectroGun, 30);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::ElectroGun.index() as i16);
    }
    renderer.peds.push(test_ped(129.5, 128.5, 2.0, 270.0));
    renderer.update_player(
        PlayerInput {
            attack: true,
            ..PlayerInput::default()
        },
        &map,
        GAME_TICK,
    );
    assert!(
        !renderer.electro_arcs.is_empty(),
        "the jolt emitted its arc segments"
    );
    renderer.take_weapon_sounds();

    let layer = crate::renderer::mesh::sprite_layer(&map, 129.0, 128.5, 2.0);
    let ctx = egui::Context::default();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        egui::CentralPanel::default().show(ui, |ui| {
            renderer.render_thrown(ui, ped_screen(), &map, layer);
        });
    });
    let pictures = frame_pictures(&output);
    let manager = ctx.tex_manager();
    let manager = manager.read();
    let uploaded = pictures
        .keys()
        .filter_map(|id| manager.meta(*id).map(|meta| meta.name.clone()))
        .collect::<Vec<_>>();
    // The pictures of a frame are applied by the renderer; this frame is
    // only run to draw the arc, so its pictures are dropped with it.
    output.textures_delta.clear();
    assert!(
        uploaded.iter().any(|name| name == "electro_arc"),
        "the arc segment texture was uploaded: {uploaded:?}"
    );
}

/// The flame shot of the flamethrower is invisible: the flame stream
/// (`apply_flamethrower` draws it) is what shows, not the bullet.
#[test]
fn a_flamethrower_shot_is_invisible() {
    let mut renderer = test_renderer_with_sty();
    renderer.spawn_bullet(
        &crate::weapons::Shot {
            model: crate::weapons::bullet::FLAMETHROWER,
            angle: 0.0,
            muzzle: 0.0,
        },
        10.0,
        10.0,
        2.0,
    );
    let Some(bullet) = renderer.bullets.first() else {
        panic!("the flame shot was not spawned");
    };
    // The bullet itself shows nothing; the stream shows the flames
    // (`apply_flamethrower`).
    assert_eq!(bullet.sprite.width, 0, "the shot is invisible");
    assert_eq!(bullet.sprite.height, 0);
    // The shot flies a tile a tick and dies after a tick
    // (`flamethrower_bullet_195`).
    assert_eq!(bullet.lifetime, 1, "the shot dies after a tick");
    assert!(bullet.speed > 0.0);
}

/// The rocket kills the ped it hits: the direct-hit damage (25) alone
/// does not kill the 100-health ped - the engine's kill is the blast
/// (`Explosion::ApplyBlastDamage`), which throws the ped into the lethal
/// fall.  The blast is spawned at the place of the ped, not at the
/// pre-move position of the bullet (`char.cpp:6576-6588`).
#[test]
fn the_rocket_kills_the_ped_it_hits() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 126.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer
        .ped_sprites
        .insert((PED_GRAPHIC_CIVILIAN, 27), test_ped_sprite_set(16, 18));

    let mut bullet = test_ped_bullet(128.5, 128.2, 2.0, 0.0, crate::weapons::bullet::ROCKET);
    bullet.speed = 0.2;
    bullet.from_player = true;
    renderer.bullets.push(bullet);
    renderer.update_bullets(&map);

    assert_eq!(renderer.peds[0].health, 75, "the direct hit does 25");
    assert_eq!(renderer.blasts.len(), 1, "the rocket left a blast");
    let blast = renderer.blasts[0];
    assert!(blast.by_player, "the blast carries the blame");
    assert_eq!(
        (blast.x, blast.y, blast.z),
        (128.5, 128.5, 2.0),
        "the blast is at the place of the ped"
    );

    // The next blast tick throws the ped into the lethal fall.
    renderer.update_blasts();
    let shoved = renderer.peds[0].shoved.expect("the ped is shoved");
    assert_eq!(shoved.outcome, ShoveOutcome::Fatal, "the blast kills");
    assert!(shoved.by_player, "the kill credits the player");
}

/// The blast kills several peds at once: the cluster within the radius
/// all die in the fatal fall, the ring is only knocked down (and only
/// once the timer is under 70), and beyond the collection box (twice the
/// radius) nothing happens.
#[test]
fn the_blast_kills_the_cluster_around_it() {
    let mut renderer = test_renderer();
    // Around (128.5, 128.5): two inside the fatal half (0.25), one
    // between the halves and the radius (0.4), one on the ring (0.8) and
    // one beyond the box (1.5).
    renderer.peds.push(test_ped(128.5, 128.6, 2.0, 0.0));
    renderer.peds.push(test_ped(128.6, 128.5, 2.0, 0.0));
    renderer.peds.push(test_ped(128.5, 128.9, 2.0, 0.0));
    renderer.peds.push(test_ped(129.3, 128.5, 2.0, 0.0));
    renderer.peds.push(test_ped(130.0, 128.5, 2.0, 0.0));
    renderer.spawn_blast(128.5, 128.5, 2.0, SMALL_BLAST_RADIUS, true);

    // The first tick: the inner peds die, the ring is not yet knocked
    // down (the timer is over 70).
    renderer.update_blasts();
    for index in 0..3 {
        let shoved = renderer.peds[index]
            .shoved
            .as_ref()
            .unwrap_or_else(|| panic!("ped {index} is shoved"));
        assert_eq!(shoved.outcome, ShoveOutcome::Fatal, "ped {index} dies");
    }
    assert!(
        renderer.peds[3].shoved.is_none(),
        "the ring ped waits for the timer"
    );
    assert!(
        renderer.peds[4].shoved.is_none(),
        "the far ped is untouched"
    );

    // The timer counts down; under 70 the ring is pushed aside,
    // recoverably.
    for _ in 0..30 {
        renderer.update_blasts();
    }
    assert_eq!(
        renderer.peds[3].shoved.as_ref().expect("the ring").outcome,
        ShoveOutcome::Recover
    );
    assert!(
        renderer.peds[4].shoved.is_none(),
        "the far ped is untouched"
    );
}

/// The blast and the player (`char.cpp:6819-6911`): out to the radius he
/// lies down (`knocked_down_25`, recoverable); inside half the radius the
/// knockdown is fatal.
#[test]
fn the_blast_knocks_the_player_down() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    // A blast a fifth of a tile away: the radius band (0.25..0.5).
    renderer.spawn_blast(128.5, 128.9, 2.0, SMALL_BLAST_RADIUS, true);
    renderer.update_blasts();
    let shoved = renderer
        .player()
        .expect("player")
        .shoved
        .clone()
        .expect("the shove");
    assert_eq!(shoved.outcome, ShoveOutcome::Down, "the player lies down");

    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    // A blast right next to him: inside half the radius, fatal.
    renderer.spawn_blast(128.5, 128.65, 2.0, SMALL_BLAST_RADIUS, true);
    renderer.update_blasts();
    let shoved = renderer
        .player()
        .expect("player")
        .shoved
        .clone()
        .expect("the shove");
    assert_eq!(shoved.outcome, ShoveOutcome::Fatal, "the blast kills");
}

/// The blast hurts the player it launches into the air (**a rebuild
/// extension**, `BLAST_PLAYER_DAMAGE_PER_TILE`): the engine only knocks
/// him down (`char.cpp:6819-6911`), the rebuild costs him health - the
/// small blast (0.5) 13, the rocket (2.0) 50.  The ring knock is no
/// launch (no vertical force) and stays unhurt.
#[test]
fn the_blast_hurts_the_player_it_launches() {
    // The mid band (0.25..0.5) of the small blast: launched, 13 damage.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.spawn_blast(128.5, 128.9, 2.0, SMALL_BLAST_RADIUS, true);
    renderer.update_blasts();
    let player = renderer.player().expect("player");
    assert_eq!(player.health, 87, "the small blast costs 13");
    assert!(player.shoved.is_some(), "the player is launched");

    // The rocket (2.0) in the mid band (1.0..2.0): 50 damage.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.spawn_blast(128.5, 129.5, 2.0, LARGE_BLAST_RADIUS, true);
    renderer.update_blasts();
    let player = renderer.player().expect("player");
    assert_eq!(player.health, 50, "the rocket costs 50");
    assert!(player.shoved.is_some(), "the player is launched");

    // The ring (0.5..1.0) of the small blast: no launch, no damage.
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.spawn_blast(128.5, 129.2, 2.0, SMALL_BLAST_RADIUS, true);
    // The ring waits for the timer under 70.
    for _ in 0..31 {
        renderer.update_blasts();
    }
    let player = renderer.player().expect("player");
    assert_eq!(player.health, 100, "the ring does not hurt");
    assert_eq!(
        player.shoved.as_ref().expect("the ring knock").outcome,
        ShoveOutcome::Recover
    );
}

/// The blast hurts the car in its radius: the 32000 of the engine on the
/// first tick of the damage window destroy it.
#[test]
fn the_blast_destroys_the_car_in_its_radius() {
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.spawn_blast(128.5, 128.5, 2.0, SMALL_BLAST_RADIUS, false);
    // The window opens at the timer 89 (the engine's (80, 90)).
    for _ in 0..11 {
        renderer.update_blasts();
    }
    assert!(
        renderer.parked_cars[0].damage.is_destroyed(),
        "the car is destroyed by the blast"
    );

    // A car beyond the radius is unhurt.
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(130.5, 128.5, 0.25, 0.5));
    renderer.spawn_blast(128.5, 128.5, 2.0, SMALL_BLAST_RADIUS, false);
    for _ in 0..11 {
        renderer.update_blasts();
    }
    assert!(
        !renderer.parked_cars[0].damage.is_destroyed(),
        "the far car is unhurt"
    );
}

/// Destroying a car by the player's blast raises the wanted level
/// (`Car::HandleCarExplosion_43D840`: on screen, at least the first
/// star, else 200 more).
#[test]
fn destroying_a_car_by_blast_raises_the_wanted_level() {
    let mut renderer = test_renderer();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.parked_cars.push(test_car(130.5, 128.5, 0.25, 0.5));
    renderer.spawn_blast(130.5, 128.5, 2.0, SMALL_BLAST_RADIUS, true);
    for _ in 0..11 {
        renderer.update_blasts();
    }
    assert!(renderer.parked_cars[0].damage.is_destroyed());
    assert_eq!(
        renderer.wanted_points, 600,
        "the first destroyed car makes the first star"
    );

    // A second car destroyed over the first star adds 200.
    renderer.parked_cars.push(test_car(130.5, 130.5, 0.25, 0.5));
    renderer.spawn_blast(130.5, 130.5, 2.0, SMALL_BLAST_RADIUS, true);
    for _ in 0..11 {
        renderer.update_blasts();
    }
    assert!(renderer.parked_cars[1].damage.is_destroyed());
    assert_eq!(renderer.wanted_points, 800, "the second adds 200");
}

/// The blast ends when its timer leaves the damage phase: it stops
/// hurting and is dropped.
#[test]
fn the_blast_expires() {
    let mut renderer = test_renderer();
    renderer.peds.push(test_ped(128.5, 128.5, 2.0, 0.0));
    renderer.spawn_blast(128.5, 128.5, 2.0, SMALL_BLAST_RADIUS, true);
    for _ in 0..60 {
        renderer.update_blasts();
    }
    assert!(renderer.blasts.is_empty(), "the blast is over");
}

/// A destroyed car explodes with the item blast (radius 1.0,
/// `Car::HandleCarExplosion` with `explosion_type::item_19` at the damage
/// of 32000): the peds inside the radius die in the lethal fall, the ped
/// on the ring is only knocked down once the timer is under 70, and the
/// ped beyond the collection box (twice the radius) is untouched.
#[test]
fn a_destroyed_car_blast_kills_the_peds_around_it() {
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    // Inside the radius, on the ring, and beyond the box.
    renderer.peds.push(test_ped(129.3, 128.5, 2.0, 0.0));
    renderer.peds.push(test_ped(130.0, 128.5, 2.0, 0.0));
    renderer.peds.push(test_ped(131.0, 128.5, 2.0, 0.0));

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert_eq!(renderer.blasts.len(), 1, "the car left a blast");
    assert_eq!(renderer.blasts[0].radius, ITEM_BLAST_RADIUS);

    renderer.update_blasts();
    assert_eq!(
        renderer.peds[0]
            .shoved
            .as_ref()
            .expect("the inner ped")
            .outcome,
        ShoveOutcome::Fatal,
        "the ped in the radius dies"
    );
    assert!(
        renderer.peds[1].shoved.is_none(),
        "the ring ped waits for the timer"
    );
    assert!(
        renderer.peds[2].shoved.is_none(),
        "the far ped is untouched"
    );

    for _ in 0..30 {
        renderer.update_blasts();
    }
    assert_eq!(
        renderer.peds[1]
            .shoved
            .as_ref()
            .expect("the ring ped")
            .outcome,
        ShoveOutcome::Recover,
        "the ring ped is knocked down, not killed"
    );
    assert!(
        renderer.peds[2].shoved.is_none(),
        "the far ped is untouched"
    );
}

/// The blast of a destroyed car damages the cars around it: the car in
/// the radius explodes in its turn (the chain the engine's
/// `ApplyBlastDamage` makes), leaving a blast of its own.
#[test]
fn a_destroyed_car_blast_chain_explodes_the_neighbour() {
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.parked_cars.push(test_car(129.0, 128.5, 0.25, 0.5));
    renderer.parked_cars.push(test_car(132.5, 128.5, 0.25, 0.5));

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    assert!(renderer.parked_cars[0].damage.is_destroyed());
    assert!(!renderer.parked_cars[1].damage.is_destroyed());

    // The car damage window opens at the blast timer of 89.
    for _ in 0..11 {
        renderer.update_blasts();
    }
    assert!(
        renderer.parked_cars[1].damage.is_destroyed(),
        "the neighbour exploded in the blast"
    );
    assert!(
        !renderer.parked_cars[2].damage.is_destroyed(),
        "the far car is unhurt"
    );
    assert_eq!(
        renderer.blasts.len(),
        2,
        "the first blast is still burning, and the neighbour left its own"
    );
    assert_eq!(
        renderer.blasts.last().expect("the neighbour blast").radius,
        ITEM_BLAST_RADIUS
    );
}

/// The blast of a destroyed car credits the shooter: a car the player
/// destroys leaves a blast blamed on the player, so the peds it kills
/// count for him.
#[test]
fn a_destroyed_car_blast_credits_the_player() {
    let mut renderer = test_renderer();
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.peds.push(test_ped(129.0, 128.5, 2.0, 0.0));

    renderer.damage_car_hit_by_player(
        0,
        crate::cars::damage::MAX_DAMAGE as i32,
        Some((128.5, 128.5)),
        true,
    );
    assert!(renderer.blasts[0].by_player, "the blast carries the blame");

    renderer.update_blasts();
    let shoved = renderer.peds[0].shoved.as_ref().expect("the ped is shoved");
    assert_eq!(shoved.outcome, ShoveOutcome::Fatal);
    assert!(
        shoved.by_player,
        "the shove of the blast credits the player"
    );
}

/// The blast of a destroyed car and the player on foot: out to the item
/// radius (1.0) he lies down recoverably - the wider blast than the
/// rocket's small one reaches further.
#[test]
fn a_destroyed_car_blast_knocks_the_player_down() {
    let mut renderer = test_renderer();
    renderer.set_player(129.3, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));

    renderer.damage_car(0, crate::cars::damage::MAX_DAMAGE as i32);
    renderer.update_blasts();

    let player = renderer.player().expect("player");
    let shoved = player.shoved.clone().expect("the player is shoved");
    assert_eq!(
        shoved.outcome,
        ShoveOutcome::Down,
        "the player lies down in the radius band"
    );
}

/// The grenade explodes with the second small blast
/// (`explosion_type::small_33`, radius 0.75 - explosive item 40 of the
/// grenade definition): the ped at 0.6 tiles, outside the rocket's small
/// radius, dies in it, credited to the thrower.
#[test]
fn the_grenade_explosion_kills_the_peds_around_it() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.peds.push(test_ped(129.1, 128.5, 2.0, 0.0));

    renderer.spawn_thrown(
        &Throw {
            model: crate::weapons::bullet::GRENADE,
            speed: 0.0,
            fuse: 1,
            grenade: true,
            from_player: true,
        },
        128.5,
        128.5,
        2.0,
        0.0,
    );
    renderer.update_thrown(&map);

    assert_eq!(renderer.blasts.len(), 1, "the grenade left a blast");
    assert_eq!(renderer.blasts[0].radius, SMALL_33_BLAST_RADIUS);
    assert!(renderer.blasts[0].by_player, "the blast carries the blame");

    renderer.update_blasts();
    let shoved = renderer.peds[0].shoved.as_ref().expect("the ped is shoved");
    assert_eq!(shoved.outcome, ShoveOutcome::Fatal, "the ped dies");
    assert!(shoved.by_player, "the kill credits the thrower");
}

/// A grenade held too long explodes in the hand with the small blast
/// (`Weapon.cpp:616-630`: `explosion_type::small_18` at the player,
/// radius 0.5) - at the player's own feet, fatally.
#[test]
fn a_grenade_held_too_long_explodes_in_the_hand() {
    let map = walkable_flat_map();
    let mut renderer = test_renderer_with_sty();
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    {
        let player = renderer.player_mut().expect("player");
        player
            .weapons
            .set_ammo_rounds(crate::weapons::WeaponType::Grenade, 1);
        player
            .weapons
            .set_current_index(crate::weapons::WeaponType::Grenade.index() as i16);
        player.attacking = true;
        player.throw_charge = crate::weapons::THROW_IN_HAND_CHARGE - 1;
    }

    renderer.tick_world(&map, crate::renderer::player::GAME_TICK, true);

    assert_eq!(renderer.blasts.len(), 1, "the grenade left a blast");
    assert_eq!(renderer.blasts[0].radius, SMALL_BLAST_RADIUS);
    let player = renderer.player().expect("player");
    assert_eq!(
        player.shoved.clone().expect("the player is shoved").outcome,
        ShoveOutcome::Fatal,
        "the blast at his feet kills him"
    );
}
