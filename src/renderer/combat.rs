//! Weapons in flight: bullets, thrown objects and explosions.
//!
//! `Bullet`, `Throw`, `ThrownObject` and `Explosion` are the engine's
//! projectile and explosion records; this module owns their update and
//! render steps.

use super::mesh::{
    angle_difference, draw_beam, draw_flat_sprite, draw_flat_sprite_beam, segment_hit_sprite,
    sprite_layer,
};
use super::peds::angle_between;
use super::peds::is_fighter;
use super::peds::is_runner;
use super::peds::KillCause;
use super::peds::Ped;
use super::peds::PedDeath;
use super::peds::{ShoveOutcome, Shoved};
use super::peds::{FLAME_STREAM_FRAMES, FLAME_STREAM_LIFE};
use super::*;

/// Does the bullet hit a wall between its position and the new one?
///
/// The bullet crosses the face of the tile it enters, so the test is the
/// bullet bit (bit 11) of that face: a wall the peds cannot pass but the
/// bullets can (a fence) lets them through.
pub(super) fn bullet_hits_wall(map: &GmpMap, bullet: &Bullet, nx: f32, ny: f32) -> bool {
    shot_hits_wall(map, bullet.x, bullet.y, nx, ny, bullet.level)
}

/// Where does the bullet hit the picture of a ped?
///
/// `Ped::HandlePedHitByObject_45D000` tests the bullet against the ped.
/// The ped is a flat sprite in the ground plane (`Sprite::Draw_59EFF0`),
/// so only the opaque pixels of that sprite are solid: the bullet hits
/// when its path crosses the picture of the ped, not when it passes
/// somewhere near it.  The whole path of the bullet is swept, because the
/// bullets move a fifth of a tile per tick and the pedestrians are smaller
/// than that.
///
/// The bullet has to be on the same floor as the ped: its height is
/// between the ped's feet and a tile above them.
///
/// The result is the fraction of the path of the bullet (0 at the spot the
/// bullet is on, 1 at the spot it would reach) where the picture is hit,
/// so a bullet that crosses two peds takes the one it meets first.
pub(super) fn bullet_hit_ped(
    bullet: &Bullet,
    ped: &Ped,
    sprite: &StySprite,
    nx: f32,
    ny: f32,
) -> Option<f32> {
    bullet_hit_sprite(bullet, sprite, ped.x, ped.y, ped.angle, ped.z, nx, ny)
}

/// Where does the bullet hit the picture of a car?
///
/// The car is a flat sprite in the ground plane (`Sprite::Draw_59EFF0`),
/// the same way the pedestrians and the player are, so only the opaque
/// pixels of the picture of the car are solid.
pub(super) fn bullet_hit_car(
    bullet: &Bullet,
    car: &ParkedCarSprite,
    nx: f32,
    ny: f32,
) -> Option<f32> {
    bullet_hit_sprite(
        bullet,
        &car.sprite,
        car.x,
        car.y,
        car.rotation,
        car.z,
        nx,
        ny,
    )
}

/// Where does the bullet hit the picture of a ped at (x, y)?
///
/// The bullet has to be on the same floor as the ped: its height is
/// between the ped's feet and a tile above them.  The picture of the ped
/// is a flat sprite in the ground plane (`Sprite::Draw_59EFF0`), so only
/// the opaque pixels of it are solid.
fn bullet_hit_sprite(
    bullet: &Bullet,
    sprite: &StySprite,
    x: f32,
    y: f32,
    angle: f32,
    z: f32,
    nx: f32,
    ny: f32,
) -> Option<f32> {
    if bullet.z < z || bullet.z >= z + 1.0 {
        return None;
    }
    segment_hit_sprite(sprite, x, y, angle, bullet.x, bullet.y, nx, ny)
}

/// Does a shot from (x0, y0) to (x1, y1) cross a wall that stops bullets?
///
/// `Map_0x370::SpriteHitsBlockFacesInArea_4E1A30` scans the sprite's
/// bounding box, so both faces of every tile boundary the shot crosses are
/// tested: a wall may be drawn on either of the two blocks that share it.
pub(super) fn shot_hits_wall(map: &GmpMap, x0: f32, y0: f32, x1: f32, y1: f32, level: i32) -> bool {
    let (x0, y0) = (x0.floor() as i32, y0.floor() as i32);
    let (x1, y1) = (x1.floor() as i32, y1.floor() as i32);
    // The bullet left the map.
    if !(0..256).contains(&x1) || !(0..256).contains(&y1) {
        return true;
    }
    if x0 == x1 && y0 == y1 {
        return false;
    }
    let mut hit = false;
    if x1 != x0 {
        let (left, right) = if x1 > x0 { (x0, x1) } else { (x1, x0) };
        for y in [y0, y1] {
            hit |= map.face_blocks_bullet_at(left, y, level, FaceSide::Right)
                || map.face_blocks_bullet_at(right, y, level, FaceSide::Left);
        }
    }
    if y1 != y0 {
        let (top, bottom) = if y1 > y0 { (y0, y1) } else { (y1, y0) };
        for x in [x0, x1] {
            hit |= map.face_blocks_bullet_at(x, top, level, FaceSide::Bottom)
                || map.face_blocks_bullet_at(x, bottom, level, FaceSide::Top);
        }
    }
    hit
}

/// Does the bullet hit an object that uses the bullet walls?
///
/// `Object::GetMovementRegionSize_5222B0` gives the objects with the
/// `uses_bullet_walls` flag a region of two tiles, so the bullets collide
/// with them.
pub(super) fn bullet_hits_object(
    renderer: &MapRenderer,
    bullet: &Bullet,
    nx: f32,
    ny: f32,
) -> bool {
    let (x0, y0) = (bullet.x.floor() as i32, bullet.y.floor() as i32);
    let (x1, y1) = (nx.floor() as i32, ny.floor() as i32);
    if x0 == x1 && y0 == y1 {
        return false;
    }
    renderer.script_objects.iter().any(|object| {
        let Some(definition) = crate::objects::code_object(object.model) else {
            return false;
        };
        if !definition.template.bullet_walls {
            return false;
        }
        let (ox, oy) = (object.x.floor() as i32, object.y.floor() as i32);
        (ox == x1 && oy == y1) || (ox == x0 && oy == y0)
    })
}

/// A bullet in flight.
///
/// `Ped::HandlePedHitByObject_45D000` gives non-player peds 25 damage per
/// bullet hit (50 for the pistol, which has damage_amplifier 2).  The
/// rebuild uses the same values, keyed by the bullet's object model.
pub(super) fn bullet_ped_damage(model: u16) -> u32 {
    match model {
        crate::weapons::bullet::PISTOL => 50,
        _ => 25,
    }
}

/// Whether a bullet object gives no kill credit (`IsNoKillCreditObject`,
/// `Car.cpp:4004`): the invisible carriers and the flamethrower shot
/// never blame their shooter for a death.
pub(super) fn bullet_gives_kill_credit(model: u16) -> bool {
    use crate::weapons::bullet;
    !matches!(
        model,
        bullet::INVISIBLE
            | bullet::INVISIBLE_ROCKET
            | bullet::INVISIBLE_SHOTGUN
            | bullet::FLAMETHROWER
            | bullet::FIRE_TRUCK_GUN
    )
}

/// Who the bullet hits.
pub(super) enum BulletHit {
    /// A pedestrian (the index in the list of the pedestrians).
    Ped(usize),
    /// The player.
    Player,
    /// A car (the index in the list of the cars).
    Car(usize),
}

/// A bullet in flight.
///
/// The engine makes the bullets physics objects (`Weapon::spawn_bullet_5DCF60`);
/// they move with their speed until they hit something.
pub(super) struct Bullet {
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The direction in degrees (the engine's `Ang16` / 4, 0 = south).
    pub(super) angle: f32,
    /// The speed in tiles per tick (the object's `field_24_speed`).
    pub(super) speed: f32,
    /// The block level the bullet flies at.
    pub(super) level: i32,
    /// The ticks the bullet still flies
    /// (`ObjectDefinition::field_65_next_definition_timer`).
    pub(super) lifetime: i32,
    /// The object model of the bullet (`objects::`).
    pub(super) model: u16,
    /// The spot the bullet was fired from - the rocket launcher draws its
    /// beam from there to the rocket.
    pub(super) origin_x: f32,
    pub(super) origin_y: f32,
    /// The graphic.
    pub(super) sprite: StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
    /// Does the player own this bullet?
    ///
    /// The player is not hit by their own bullet: the rocket launcher
    /// spawns its rocket on the spot of the player, so without this the
    /// player would shoot themselves in the back.
    pub(super) from_player: bool,
}

/// A throw that leaves the player's hand (`Weapon::throwable_5DDFC0`).
pub(super) struct Throw {
    /// The object model of the projectile.
    pub(super) model: u16,
    /// The speed in tiles per tick.
    pub(super) speed: f32,
    /// The fuse of the grenade: the timer steps until it explodes.
    pub(super) fuse: i32,
    /// Is it the grenade?  The molotov burns where it lands.
    pub(super) grenade: bool,
    /// Does the player throw it?  The engine records the thrower as the
    /// damage owner of the object (`SetPendingDamageOwner`), so the
    /// blast of the grenade credits him.
    pub(super) from_player: bool,
}

/// A thrown object: the molotov or the grenade.
///
/// The engine makes them moving objects (`Weapon::throwable_5DDFC0`): they
/// fly with the speed of the throw, fall with the gravity, spin through
/// their sprites and - the grenade - explode when its fuse is over.
pub(super) struct ThrownObject {
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The horizontal speed in tiles per tick.
    pub(super) vx: f32,
    pub(super) vy: f32,
    /// The vertical speed in tiles per tick.
    pub(super) vz: f32,
    /// The direction of the throw in degrees.
    pub(super) angle: f32,
    /// The object model (`objects::`).
    pub(super) model: u16,
    /// The graphics of the object - the spinning grenade has four.
    pub(super) sprites: Vec<StySprite>,
    /// The uploaded textures.
    pub(super) textures: Vec<Option<egui::TextureHandle>>,
    /// The frame of the animation.
    pub(super) frame: usize,
    /// The ticks the frame is shown.
    pub(super) frame_counter: u8,
    /// The ticks a frame is shown (`field_64_next_frame_max`).
    pub(super) frame_max: u8,
    /// The fuse of the grenade: the timer steps until it explodes.
    pub(super) fuse: i32,
    /// Is it the grenade?  The molotov burns where it lands.
    pub(super) grenade: bool,
    /// Does the player throw it?  The blast of its explosion credits him
    /// (`SetPendingDamageOwner`).
    pub(super) from_player: bool,
    /// The spot the object was thrown from - a throw does not go further
    /// than four blocks (`weapons::MAX_THROW_DISTANCE`).
    pub(super) origin_x: f32,
    pub(super) origin_y: f32,
}

/// The static form of the animating oil slick.  The engine's oil
/// definition 8 (`objects::animating_oil_8`) turns into definition 9
/// when its animation finishes (`Object::UpdateAnimation` ->
/// `TickObject(mNextDefinitionIdx)`, reG2 `Source/Object_5C.cpp:1625`),
/// so the settled slick is the static sprite of map object 9.
const OIL_SETTLED_MODEL: u16 = 9;

/// What a dropped object is: a mine or an oil slick
/// (`objects::mine_10`, `objects::animating_oil_8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DroppedKind {
    /// A mine dropped behind the car (`Weapon::car_mine_5E2550`).
    Mine,
    /// An oil slick dropped behind the car (`Weapon::oil_stain_5E1E80`).
    Oil,
}

/// An object dropped from a car: a mine or an oil slick.
///
/// The engine makes them physics objects
/// (`gObject_5C->NewPhysicsObj`): the mine waits where it lands until
/// a car or a ped touches it, the oil slick spins out every car that
/// drives over it.  They are serviced in `shop.rs`.
pub(super) struct DroppedObject {
    /// What the object is.
    pub(super) kind: DroppedKind,
    /// The position in tiles.
    pub(super) x: f32,
    /// The position in tiles.
    pub(super) y: f32,
    /// The height in tiles.
    pub(super) z: f32,
    /// The direction of the car that dropped it, in degrees.
    pub(super) angle: f32,
    /// The graphics of the object; the oil slick animates.
    pub(super) sprites: Vec<StySprite>,
    /// The uploaded textures.
    pub(super) textures: Vec<Option<egui::TextureHandle>>,
    /// The frame of the animation.
    pub(super) frame: usize,
    /// The ticks the frame is shown.
    pub(super) frame_counter: u8,
    /// The ticks a frame is shown (`field_64_next_frame_max`).
    pub(super) frame_max: u8,
}

/// An explosion (`Explosion` in the engine).
///
/// The explosion of the engine is a particle system; the rebuild draws the
/// fireball of the explosion sprites and the fire of a molotov.
pub(super) struct Explosion {
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The frame of the animation.
    pub(super) frame: usize,
    /// The ticks until the next frame.
    pub(super) timer: u32,
    /// Is it the fire of a molotov (instead of the fireball)?
    ///
    /// The fire of a molotov burns for a while (`Explosion::EmitFireTrail_5`),
    /// the fireball only lives as long as its frames.
    pub(super) fire: bool,
    /// The ticks the effect lives.
    pub(super) life: i32,
    /// The graphics of the frames.
    pub(super) sprites: Vec<StySprite>,
    /// The uploaded textures.
    pub(super) textures: Vec<Option<egui::TextureHandle>>,
}

/// The timer the engine's explosion starts at (`explosion_timer::start_100`
/// for the small, the item and the large explosion).
pub(super) const BLAST_TIMER_START: i32 = 100;
/// The blast hurts while the timer is above it
/// (`explosion_timer::damage_phase_50`, `Explosion.cpp:828-831`).
pub(super) const BLAST_DAMAGE_PHASE: i32 = 50;
/// The ring of the blast only knocks a ped down while the timer is under
/// it (`Explosion.cpp:480-486`).
pub(super) const BLAST_RING_TIMER: i32 = 70;
/// The height window of the blast, in tiles (`GetBlastHeight`:
/// `kFpPoint2`).
pub(super) const BLAST_HEIGHT: f32 = 0.2;
/// The horizontal speed of the ped the blast pushes, in tiles per tick
/// (`impact_x`: `kFpPoint09` for the inner two rings, `kFpPoint1 +
/// kFpPoint05` for the outer one).
pub(super) const BLAST_HORIZONTAL: f32 = 0.09;
pub(super) const BLAST_RING_HORIZONTAL: f32 = 0.15;
/// The vertical speed the blast launches the ped with, in tiles per tick
/// (`impact_z`: `kFpPoint3` inside half the radius, `kFpPoint1` out to the
/// radius, none on the ring).
pub(super) const BLAST_INNER_FORCE: f32 = 0.3;
pub(super) const BLAST_MID_FORCE: f32 = 0.1;
/// The damage the blast deals to the player it launches into the air, per
/// tile of its radius (**a rebuild extension**): the engine only knocks
/// the player down (`char.cpp:6819-6911`: the recoverable knockdown on the
/// ring, `knocked_down_25` out to the radius, the fatal knockdown inside
/// half of it) and deals no health damage - a rocket at the player's feet
/// kills him with the fall, a rocket a step away only lays him down.  The
/// rebuild hurts the player the blast throws: the rocket (radius 2.0)
/// costs half his health (2.0 × 25), the grenade a fifth (0.75 × 25 ≈ 19).
/// The ring knock is not a launch (no vertical force) and stays unhurt.
pub(super) const BLAST_PLAYER_DAMAGE_PER_TILE: f32 = 25.0;
/// The damage the blast does to a car in its radius
/// (`Explosion.cpp:534`: `AccumulateDamage(32000)`).
pub(super) const BLAST_CAR_DAMAGE: i32 = 32000;
/// The first tick of the car damage window: the engine applies the car
/// damage while the timer is in (80, 90) and in (50, 60)
/// (`Explosion.cpp:510`); counting down from 100 the first of them is 89.
pub(super) const BLAST_CAR_WINDOW: i32 = 89;
/// The blast radius of the small explosion (`GetBlastRadius`:
/// `kFP16Half`) - the explosion of the rocket, of the grenade and of the
/// mine (`explosion_type.hpp:22`).
pub(super) const SMALL_BLAST_RADIUS: f32 = 0.5;
/// The blast radius of the second small explosion (`GetBlastRadius`:
/// `kFP16ThreeQuarters`) - the explosion of the thrown grenade
/// (explosive item 40 → `explosion_type::small_33`).
pub(super) const SMALL_33_BLAST_RADIUS: f32 = 0.75;
/// The blast radius of the item explosion (`GetBlastRadius`: `kFP16One`) -
/// the explosion of a car that is destroyed (`Car::HandleCarExplosion`
/// with `explosion_type::item_19` when the damage reaches 32000).
pub(super) const ITEM_BLAST_RADIUS: f32 = 1.0;
/// The blast radius of the large explosion (`GetBlastRadius`: `kFP16Two`)
/// - the explosion of the car bomb (`Car::TriggerExplosion` with
/// `explosion_type::large_20`).
pub(super) const LARGE_BLAST_RADIUS: f32 = 2.0;

/// The blast damage of an explosion (`Explosion::ApplyBlastDamage`,
/// `Explosion.cpp:418-569`).
///
/// The engine's explosion carries a timer that counts 100 down to 0; while
/// it is above 50 the blast hurts everything around it: the peds of the
/// collection box (twice the radius wide, `kFP16Two`) within the height
/// window of a fifth of a tile are launched - fatally inside the radius,
/// recoverably on the ring - and the cars of the radius take 32000.  The
/// fireball picture ([`Explosion`]) lives its own short life; the blast is
/// kept apart from it so the two do not hold each other up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Blast {
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The engine's `mTimer`: it counts down from [`BLAST_TIMER_START`].
    pub(super) timer: i32,
    /// The blast radius in tiles (`GetBlastRadius`).
    pub(super) radius: f32,
    /// The player fired the weapon that made the blast: the ped that dies
    /// in it credits the player (the gang respect and the kill score go
    /// through the shove of the blast).
    pub(super) by_player: bool,
}

/// One segment of an electric arc (`ParticleManager::
/// EmitElectricArcParticle_540320`): a particle of the sprites 175..178
/// of the object 112, turned along the segment.
pub(super) struct ArcSegment {
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The direction of the segment in degrees.
    pub(super) angle: f32,
    /// The graphic of the segment.
    pub(super) sprite: StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
}

/// One segment of the flame stream of the flamethrower
/// (`ParticleManager::EmitFlameStreamSegment_53F4C0`): a particle of the
/// sprites 73..78 of the object 112, rising and dying
/// (`Particle_4C` state 31).
pub(super) struct FlameSegment {
    /// The position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The direction of the shot in degrees.
    pub(super) angle: f32,
    /// The frame of the flame (0..6).
    pub(super) frame: usize,
    /// The ticks the segment lives.
    pub(super) life: u32,
    /// The graphic of the frame (decoded at the draw).
    pub(super) sprite: Option<StySprite>,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
}

/// The HUD icon of a weapon.
pub(super) struct WeaponIcon {
    /// The decoded graphic.
    pub(super) sprite: StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
}

/// The fire of a damaged car (`Car::SpawnDamageFireEffect_43B870`).
///
/// The engine attaches the fire to the sprite of the car, so it follows the
/// car while it drives.  The fire of the first stage (the damage of 16000)
/// is the small flame, the fire of the second stage (the damage of 25000)
/// is the big one (`Car::GetFireExplosionType_43BB90`,
/// `explosion_type::car_fire_level1_12` and `car_fire_level2_13`).
pub(super) struct CarFire {
    /// The stage of the fire: 1 = the small flame, 2 = the big fire,
    /// 3 = the fire of the wreck.
    pub(super) level: u8,
    /// The place of the fire in the frame of the car.
    ///
    /// The engine attaches the fire to the sprite of the car, so the place
    /// is a point of the picture of the car.
    pub(super) offset: (f32, f32),
    /// The frame of the animation.
    pub(super) frame: usize,
    /// The ticks until the next frame.
    pub(super) timer: u32,
    /// The graphics of the frames.
    pub(super) sprites: Vec<StySprite>,
    /// The uploaded textures.
    pub(super) textures: Vec<Option<egui::TextureHandle>>,
}

impl MapRenderer {
    /// The HUD icon of a weapon.
    ///
    /// `Hud_PlayerStats::DrawAmmo_5D6060` draws the *user* sprite
    /// `weapon + 85` - the pistol is the user sprite 85 - so the icons come
    /// from the user sprites of the style file of the level.
    pub fn weapon_icon(
        &mut self,
        kind: crate::weapons::WeaponType,
        ctx: &egui::Context,
    ) -> Option<egui::TextureHandle> {
        let index = kind.index() as usize;
        if index >= self.weapon_icons.len() {
            return None;
        }
        if self.weapon_icons[index].is_none() {
            let bases = self.sty_file.sprite_graphic_bases()?;
            let user_base = bases[4] as usize;
            let sprite = self.sty_file.parse_sprite(
                &self.pal_data,
                user_base + kind.hud_sprite(),
                crate::sty::SpritePalette::Own,
            )?;
            self.weapon_icons[index] = Some(WeaponIcon {
                sprite,
                texture: None,
            });
        }
        let icon = self.weapon_icons[index].as_mut()?;
        if icon.texture.is_none() {
            let width = icon.sprite.width as usize;
            let height = icon.sprite.height as usize;
            if width == 0 || height == 0 {
                return None;
            }
            let image =
                egui::ColorImage::from_rgba_unmultiplied([width, height], &icon.sprite.pixels);
            icon.texture =
                Some(ctx.load_texture("weapon_icon", image, egui::TextureOptions::NEAREST));
        }
        icon.texture.clone()
    }

    /// Spawn a bullet (`Weapon::spawn_bullet_5DCF60`).
    ///
    /// The bullets of the player, the pistol bullet and the invisible
    /// bullet, are clones of the machine gun bullet and use its sprites
    /// (`ObjectDefinitions::CloneRemappedDefinitions_533C90`); the shotgun
    /// pellets have no sprite of their own and get the tracer as well.
    ///
    /// The bullet belongs to the player, so it does not hit the player.
    pub fn spawn_bullet(&mut self, shot: &crate::weapons::Shot, x: f32, y: f32, z: f32) {
        self.spawn_bullet_owned(shot, x, y, z, true);
    }

    /// Spawn a bullet that a ped shot (`Weapon::spawn_bullet_5DCF60`).
    ///
    /// The bullets of the peds are the same objects as the ones of the
    /// player (`Ped::ManageWeapon_46F390` pulls the trigger of the weapon
    /// of the ped); only the ownership differs, because the engine lets a
    /// bullet of a ped hit the player and the peds of the other gangs.
    pub fn spawn_ped_bullet(&mut self, shot: &crate::weapons::Shot, x: f32, y: f32, z: f32) {
        self.spawn_bullet_owned(shot, x, y, z, false);
    }

    /// The flame stream of the flamethrower (`Weapon::flamethrower_5DD0F0`).
    ///
    /// The gun spawns an invisible bullet a tile a tick
    /// (`flamethrower_bullet_195`); the flame stream follows it: the
    /// segments of `EmitFlameStreamSegment_53F4C0` are the sprites
    /// 73..78 of the object 112, rising and dying (`Particle_4C` state
    /// 31).  The shot dies on the first wall it meets
    /// (`sbAllowFlameSegment`), so the stream stops at it; the stream is
    /// the beam that burns the peds it covers - the engine's flame stream
    /// sets them on fire (`fire_hitting_194` → `Ped::SetOnFire_45BE70`).
    fn emit_flame_stream(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        reach: f32,
        from_player: bool,
    ) {
        let (sin, cos) = angle.to_radians().sin_cos();
        // The segments of the stream: every tenth of a tile, the frame of
        // the flame cycles as it goes.  `x`, `y` is the nozzle of the gun
        // (the muzzle the shot leaves), so the beam starts at the nozzle and
        // the dense segments overlap into one fluent stream.
        let mut frame = self.ped_rng.int(FLAME_STREAM_FRAMES as u32) as usize;
        let mut at = 0.0f32;
        while at <= reach + 0.01 {
            let sx = x + sin * at;
            let sy = y + cos * at;
            self.flame_stream.push(FlameSegment {
                x: sx,
                y: sy,
                z: z + 0.1,
                angle,
                frame: frame % FLAME_STREAM_FRAMES,
                life: FLAME_STREAM_LIFE,
                sprite: None,
                texture: None,
            });
            // The peds in the flame burn
            // (`fire_hitting_194` → `Ped::SetOnFire_45BE70`).
            self.burn_peds_in(sx, sy, z + 0.1, from_player);
            frame += 1;
            at += 0.1;
        }
    }

    /// Set the peds within half a tile of the flame segment on fire.
    fn burn_peds_in(&mut self, x: f32, y: f32, z: f32, from_player: bool) {
        for ped in self.peds.iter_mut() {
            if ped.dead_timer > 0 || ped.on_fire {
                continue;
            }
            if (ped.x - x).abs() <= 0.5 && (ped.y - y).abs() <= 0.5 && (ped.z - z).abs() <= 1.0 {
                ped.set_on_fire();
                // The blame of the flame (`fire_hit_14`, in the weapon
                // group of the score table): the shot itself gives no
                // credit, the fire it starts does.
                if from_player {
                    ped.set_blame(KillCause::Weapon);
                }
            }
        }
    }

    /// Spawn a bullet and say who shot it.
    pub(super) fn spawn_bullet_owned(
        &mut self,
        shot: &crate::weapons::Shot,
        x: f32,
        y: f32,
        z: f32,
        from_player: bool,
    ) {
        let sprite_model = crate::objects::bullet_sprite_model(shot.model);
        let Some(definition) = crate::objects::code_object(sprite_model) else {
            return;
        };
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return;
        };
        let index = bases[2] as usize + definition.base_sprite as usize;
        let Some(sprite) =
            self.sty_file
                .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
        else {
            return;
        };
        // The flame shot of the flamethrower (`flamethrower_bullet_195`)
        // has no sprite of its own in the style file and is invisible in
        // the engine - the flame stream (`EmitFlameStreamSegment_53F4C0`)
        // is what shows - and it flies at a tile a tick and dies after a
        // tick (`Object::UpdateMovement_522560`, the lifetime of 1).
        let is_flame = shot.model == crate::weapons::bullet::FLAMETHROWER;
        let (speed, lifetime) = if is_flame {
            (1.0, 1)
        } else {
            (
                definition.template.speed,
                definition.template.lifetime as i32,
            )
        };
        let sprite = if is_flame {
            // The invisible flame shot shows nothing.
            StySprite {
                width: 0,
                height: 0,
                pixels: Vec::new(),
            }
        } else {
            sprite
        };
        self.bullets.push(Bullet {
            x,
            y,
            z,
            angle: shot.angle,
            speed,
            level: crate::map::collision_level(z),
            lifetime,
            model: shot.model,
            origin_x: x,
            origin_y: y,
            sprite,
            texture: None,
            from_player,
        });
    }

    /// One of the sprites of the explosions.
    ///
    /// The object 112 holds the sprites of the explosions: the fireball
    /// starts at sprite 20 (`Explosion::UpdateExplosion_18_19_20_32_33`),
    /// the fire of a molotov at sprite 96 (`Explosion::EmitFireTrail_5`).
    pub(super) fn explosion_sprite(&self, offset: usize) -> Option<StySprite> {
        let definition = crate::objects::code_object(112)?;
        let bases = self.sty_file.sprite_graphic_bases()?;
        let index = bases[2] as usize + definition.base_sprite as usize + offset;
        self.sty_file
            .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
    }

    /// Throw an object (`Weapon::throwable_5DDFC0`).
    ///
    /// The projectile leaves the ped half a tile above its feet
    /// (`kFP16Half_706DA8`) and flies with the speed of the throw.
    pub(super) fn spawn_thrown(&mut self, throw: &Throw, x: f32, y: f32, z: f32, angle: f32) {
        let sprites = self.code_object_sprites(throw.model);
        if sprites.is_empty() {
            return;
        }
        let definition = crate::objects::code_object(throw.model);
        let frame_max = definition.map(|d| d.template.frame_max).unwrap_or(0);
        let (sin, cos) = angle.to_radians().sin_cos();
        self.thrown.push(ThrownObject {
            x,
            y,
            z,
            vx: sin * throw.speed,
            vy: cos * throw.speed,
            vz: 0.0,
            angle,
            model: throw.model,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
            frame: 0,
            frame_counter: 0,
            frame_max,
            fuse: throw.fuse,
            grenade: throw.grenade,
            from_player: throw.from_player,
            origin_x: x,
            origin_y: y,
        });
    }

    /// Drop an object from a car (`Weapon::car_mine_5E2550`,
    /// `Weapon::oil_stain_5E1E80`): a mine or an oil slick at the place
    /// behind the car, on the ground there.
    ///
    /// The mine and the oil slick are **map objects** (`objects::
    /// mine_10`, `objects::animating_oil_8`), not code objects: their
    /// sprites live in the map object range of the style file
    /// (`ObjectDefinitions::CreateMapObjectDefinitions_533300`).
    pub(super) fn spawn_dropped(
        &mut self,
        kind: DroppedKind,
        model: u16,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
    ) {
        let mut sprites: Vec<StySprite> = match self.sty_file.map_object_sprite(model as u8) {
            Some(index) => {
                let count = self
                    .sty_file
                    .map_object_sprite_count(model as u8)
                    .unwrap_or(1)
                    .max(1);
                (0..count)
                    .filter_map(|frame| {
                        self.sty_file.parse_sprite(
                            &self.pal_data,
                            index + frame,
                            crate::sty::SpritePalette::Own,
                        )
                    })
                    .collect()
            }
            None => self.code_object_sprites(model),
        };
        // The engine's animating oil (`objects::animating_oil_8`) settles
        // into its static form when its animation finishes: the oil
        // definition 8 turns into definition 9
        // (`Object::UpdateAnimation` -> `TickObject(mNextDefinitionIdx)`,
        // reG2 `Source/Object_5C.cpp:1625`).  The settled sprite is the
        // final frame the slick shows, so the oil does not pulsate.
        if kind == DroppedKind::Oil {
            if let Some(settled) = self
                .sty_file
                .map_object_sprite(OIL_SETTLED_MODEL as u8)
                .and_then(|index| {
                    self.sty_file.parse_sprite(
                        &self.pal_data,
                        index,
                        crate::sty::SpritePalette::Own,
                    )
                })
            {
                sprites.push(settled);
            }
        }
        if sprites.is_empty() {
            return;
        }
        let frame_max = if sprites.len() > 1 { 2 } else { 0 };
        self.dropped.push(DroppedObject {
            kind,
            x,
            y,
            z,
            angle,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
            frame: 0,
            frame_counter: 0,
            frame_max,
        });
    }

    /// Emit one particle of an electric arc
    /// (`ParticleManager::EmitElectricArcParticle_540320`): one of the
    /// sprites 175..178 of the object 112, turned along the segment.
    fn emit_arc_segment(&mut self, x: f32, y: f32, z: f32, angle: f32) {
        let offset = 175 + self.ped_rng.int(4) as usize;
        let Some(sprite) = self.explosion_sprite(offset) else {
            return;
        };
        self.electro_arcs.push(ArcSegment {
            x,
            y,
            z,
            angle,
            sprite,
            texture: None,
        });
    }

    /// An electric arc from (x0, y0) to (x1, y1)
    /// (`DrawElectricArc_4CCBD0`): quarter-tile segments with a random
    /// kink first, then straight for the rest of the way.
    pub(super) fn push_arc(&mut self, x0: f32, y0: f32, z0: f32, x1: f32, y1: f32, z1: f32) {
        let z = z0.max(z1);
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        let base_angle = angle_between((0.0, 0.0), (dx, dy));
        let seg_len = 0.25;
        let count = (len / seg_len) as usize;
        let (mut cx, mut cy) = (x0, y0);
        for _ in 0..count {
            // The kink of the engine: a random turn of up to a radian,
            // scaled by the roll.
            let spread = (self.ped_rng.int(4) + 1) * 32;
            let jitter = (self.ped_rng.int(spread) as i32 - (spread / 2) as i32) as f32 / 64.0;
            let step_angle = (base_angle.to_radians() + jitter)
                .to_degrees()
                .rem_euclid(360.0);
            let (sin, cos) = step_angle.to_radians().sin_cos();
            let (nx, ny) = (cx + sin * seg_len, cy + cos * seg_len);
            self.emit_arc_segment((cx + nx) / 2.0, (cy + ny) / 2.0, z, step_angle);
            cx = nx;
            cy = ny;
        }
        // Straight for the rest of the way.
        let rx = x1 - cx;
        let ry = y1 - cy;
        let rest = (rx * rx + ry * ry).sqrt();
        if rest > 0.01 {
            let (sin, cos) = base_angle.to_radians().sin_cos();
            let steps = (rest / seg_len).ceil() as usize;
            for _ in 0..steps {
                let left = (x1 - cx).hypot(y1 - cy);
                if left < 0.01 {
                    break;
                }
                let step = seg_len.min(left);
                let (nx, ny) = (cx + sin * step, cy + cos * step);
                self.emit_arc_segment((cx + nx) / 2.0, (cy + ny) / 2.0, z, base_angle);
                cx = nx;
                cy = ny;
            }
        }
    }

    /// The electro gun fires (`Weapon::shocker_5E06B0`): jolts of
    /// electric charge among the peds and cars nearby, chained from the
    /// first hit.
    pub(super) fn apply_electrogun(&mut self, map: &GmpMap, x: f32, y: f32, z: f32, angle: f32) {
        // The arc starts at the muzzle of the gun
        // (`DrawElectricArc_4CCBD0`): a little ahead of the shooter.
        let (sin, cos) = angle.to_radians().sin_cos();
        let mx = x + (-0.03 * cos + 0.22 * sin);
        let my = y + (0.03 * sin + 0.22 * cos);
        let mut hit_peds: Vec<usize> = Vec::new();
        let mut hit_cars: Vec<usize> = Vec::new();
        self.chain_shock(
            map,
            mx,
            my,
            z,
            angle,
            2.0,
            true,
            &mut hit_peds,
            &mut hit_cars,
        );
    }

    /// One hop of the chain of the electro gun
    /// (`Weapon::ChainShockTargets_5DFB60`): every ped and car in the
    /// square of `reach` tiles around (x, y), inside the cone of 45
    /// degrees around `angle` with a clear probe path, takes the shock -
    /// and, at the first hop only, chains to the neighbours of each hit.
    #[allow(clippy::too_many_arguments)]
    fn chain_shock(
        &mut self,
        map: &GmpMap,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        reach: f32,
        first: bool,
        hit_peds: &mut Vec<usize>,
        hit_cars: &mut Vec<usize>,
    ) {
        // The peds first, nearest first (the engine takes them closest
        // first from its sprite list).
        let mut candidates: Vec<(usize, f32)> = self
            .peds
            .iter()
            .enumerate()
            .filter(|(_, ped)| {
                (ped.x - x).abs() <= reach
                    && (ped.y - y).abs() <= reach
                    && (ped.z - z).abs() <= 1.0
                    && ped.dead_timer == 0
            })
            .map(|(index, ped)| (index, (ped.x - x).powi(2) + (ped.y - y).powi(2)))
            .collect();
        candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        for (index, _) in candidates {
            if hit_peds.contains(&index) {
                continue;
            }
            let (tx, ty, tz) = {
                let ped = &self.peds[index];
                (ped.x, ped.y, ped.z)
            };
            let to_target = angle_between((x, y), (tx, ty));
            let diff = (to_target - angle).rem_euclid(360.0);
            if (45.0..=315.0).contains(&diff) {
                continue;
            }
            if shot_hits_wall(map, x, y, tx, ty, crate::map::collision_level(z)) {
                continue;
            }
            self.push_arc(x, y, z, tx, ty, tz);
            hit_peds.push(index);
            if first {
                self.chain_shock(map, tx, ty, tz, to_target, 1.0, false, hit_peds, hit_cars);
            }
            let ped = &mut self.peds[index];
            ped.shock_by_player = true;
            // The blame of the shock (`electrocuted_2`): consumed when the
            // ped dies of it in `tick_peds`.
            ped.set_blame(KillCause::Electrocuted);
            ped.shock = ped.shock.saturating_add(5);
        }
        // Then the cars: an arc and the damage of the shock
        // (`AccumulateDamage(300)` in the engine).
        let mut candidates: Vec<(usize, f32)> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter(|(_, car)| {
                (car.x - x).abs() <= reach
                    && (car.y - y).abs() <= reach
                    && (car.z - z).abs() <= 1.0
                    && !car.is_wreck
            })
            .map(|(index, car)| (index, (car.x - x).powi(2) + (car.y - y).powi(2)))
            .collect();
        candidates.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
        for (index, _) in candidates {
            if hit_cars.contains(&index) {
                continue;
            }
            let (tx, ty, tz) = {
                let car = &self.parked_cars[index];
                (car.x, car.y, car.z)
            };
            let to_target = angle_between((x, y), (tx, ty));
            let diff = (to_target - angle).rem_euclid(360.0);
            if (45.0..=315.0).contains(&diff) {
                continue;
            }
            if shot_hits_wall(map, x, y, tx, ty, crate::map::collision_level(z)) {
                continue;
            }
            self.push_arc(x, y, z, tx, ty, tz);
            hit_cars.push(index);
            if first {
                self.chain_shock(map, tx, ty, tz, to_target, 1.0, false, hit_peds, hit_cars);
            }
            self.damage_car_hit_by_player(index, 300, Some((tx, ty)), true);
        }
    }

    /// An explosion (`Object_5C::CreateExplosion_52A3D0`).
    ///
    /// The fireball is the particle of the explosion `small_18`: its sprite
    /// is the sprite 20 of the object 112 plus its frame, and it grows from
    /// a single pixel to the big fireball (`Particle_4C::PoolUpdate`).
    pub(super) fn spawn_explosion(&mut self, x: f32, y: f32, z: f32) {
        // The sound of an explosion; which explosion type the original
        // plays which sound for still has to be checked.  The picture
        // here is `small_18`; the rebuild plays `SFX_SML_EXPLOSION`.
        self.weapon_sounds.push(WeaponSound::Explosion);
        let sprites: Vec<StySprite> = (0..16)
            .filter_map(|frame| self.explosion_sprite(20 + frame))
            .collect();
        if sprites.is_empty() {
            return;
        }
        self.explosions.push(Explosion {
            x,
            y,
            z,
            frame: 0,
            timer: 0,
            fire: false,
            life: 16,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
        });
    }

    /// The fire of a molotov (`Explosion::EmitFireTrail_5`).
    ///
    /// The molotov burns where it lands: the engine emits the small flame
    /// sprites 96 to 99 of the object 112 over and over again.
    pub(super) fn spawn_fire(&mut self, x: f32, y: f32, z: f32) {
        // The sound of a thrown molotov landing; which sound the
        // original plays on impact has to be checked.  The rebuild
        // plays `SFX_SML_EXPLOSION`.
        self.weapon_sounds.push(WeaponSound::Explosion);
        let sprites: Vec<StySprite> = (0..4)
            .filter_map(|frame| self.explosion_sprite(96 + frame))
            .collect();
        if sprites.is_empty() {
            return;
        }
        self.explosions.push(Explosion {
            x,
            y,
            z,
            frame: 0,
            timer: 0,
            fire: true,
            // The fire burns for three seconds.
            life: 90,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
        });
    }

    /// The fire of a damaged car (`Car::SpawnDamageFireEffect_43B870`).
    ///
    /// The engine attaches the fire to the sprite of the car, so it follows
    /// the car while it drives.  The fire is a trail of particles: the
    /// small flame (`Explosion::EmitFireTrail_3_12`) and the big fire
    /// (`Explosion::EmitFireTrail_13_14`) are the same flames - the
    /// particles of the object 112 with the sprites 148 to 162
    /// (`Particle_4C::UpdateDirectedBurstSweep_state_4` and
    /// `Particle_4C::UpdateDirectedBurst_state_13_14_36`).  The fire of the
    /// wreck (`Explosion::EmitFireTrail_4`) is the smoke of the sprites 97
    /// to 103 (`Particle_4C::UpdateCircularBurst_state_5`).
    ///
    /// `fire` is the stage of the fire: 1 = the small flame, 2 = the big
    /// fire, 3 = the fire of the wreck.
    ///
    /// `offset` is the place of the fire in the frame of the car: the
    /// engine puts the fire at the place of the hit
    /// (`Car::SpawnDamageFireEffect` uses the place of the hit when it is
    /// not the null point) and at the window of the car otherwise.
    pub(super) fn spawn_car_fire(&mut self, index: usize, fire: u8, offset: Option<(f32, f32)>) {
        let sprites: Vec<StySprite> = if fire >= 3 {
            (97..104)
                .filter_map(|frame| self.explosion_sprite(frame))
                .collect()
        } else {
            (148..163)
                .filter_map(|frame| self.explosion_sprite(frame))
                .collect()
        };
        if sprites.is_empty() {
            return;
        }
        let Some(car) = self.parked_cars.get(index) else {
            return;
        };
        let offset = offset.unwrap_or_else(|| self.default_fire_offset(car.model, fire));
        // `Car::SpawnDamageFireEffect`: the cycle of the fires of the car
        // manager moves on with every fire that starts.
        self.fire_effect_cycle = (self.fire_effect_cycle + 1) & 3;
        let Some(car) = self.parked_cars.get_mut(index) else {
            return;
        };
        car.fire = Some(CarFire {
            level: fire,
            offset,
            frame: 0,
            timer: 0,
            textures: (0..sprites.len()).map(|_| None).collect(),
            sprites,
        });
        // The fire of the car is an explosion of the world, and the
        // explosion makes the sound of a burning car
        // (`sound_obj::HandleExplosionSound`).  The fire of the engine lives
        // as long as the car (`explosion_timer::forever_9999`), so the sound
        // is not an event but a state: `car_burning_sounds_of_tick` reports
        // it while the car burns.
    }

    /// The place of the fire of a car that burns without a hit at it.
    ///
    /// `Car::SpawnDamageFireEffect_43B870` (reG2 `Source/Car.cpp:2970`):
    /// the small flame sits at the rear window of the car, the big fire at
    /// the front window on the other side of the car.  Which side the fire
    /// is on depends on the fire cycle of the car manager
    /// (`gCarManager_6C->mFireEffectCycle`), that counts from 0 to 3 and
    /// moves on with every fire that starts.
    ///
    /// The fire of the wreck sits in the middle of the wreck
    /// (`Car::SpawnFire_43BBC0`).
    fn default_fire_offset(&self, model: u16, fire: u8) -> (f32, f32) {
        let info = self
            .sty_file
            .car_info()
            .and_then(|infos| infos.into_iter().find(|info| info.model == model as u8));
        // The windows of the car in pixels (`CARI`), one pixel is a 64th of
        // a tile (`gPixelsToFix16`).
        let (rear, front, half_width) = match &info {
            Some(info) => (
                // `SignedPixelsToFix16_440860`: the offsets are signed.
                info.rear_window_offset as f32 / 64.0,
                info.front_window_offset as f32 / 64.0,
                // `Get_half_width`: 0.4 times the width of the car in
                // pixels.
                0.4 * info.w as f32 / 64.0,
            ),
            None => (0.0, 0.0, 0.0),
        };
        // The cycle of the fires of the car manager (0 to 3).
        let cycle = self.fire_effect_cycle;
        match fire {
            // The small flame: the rear window of the car.  The fire is
            // on the side of the car when the cycle is 0 or 2, in the
            // middle of the car otherwise.
            1 => {
                let x = if cycle != 0 && cycle != 2 {
                    0.0
                } else {
                    half_width
                };
                (x, rear)
            }
            // The big fire: the other side of the car, at the front
            // window when the cycle is 1 or 2 and at the rear window
            // otherwise.
            2 => {
                let y = if cycle != 0 && cycle != 3 {
                    front
                } else {
                    rear
                };
                (-half_width, y)
            }
            // The fire of the wreck: the middle of the wreck.
            _ => (0.0, 0.0),
        }
    }

    /// The segments of the flame stream rise and die
    /// (`Particle_4C` state 31: the substates step every tick, the sprite
    /// rises and the segment is gone after the frames).
    pub(super) fn update_flame_stream(&mut self) {
        self.flame_stream.retain_mut(|segment| {
            segment.life = segment.life.saturating_sub(1);
            segment.z += 0.015625;
            segment.life > 0
        });
    }

    /// Draw the fire over a burning ped or player (`Char::
    /// DrawFlamesAndStartScreamTimer_545430`).
    ///
    /// The engine attaches the `fire_197` object to the ped; the rebuild
    /// draws the flames of the explosion sprites 96..99 of the object 112
    /// over the picture of the ped.  The four sprites and their textures
    /// are decoded and uploaded once and then shared by every fire, and
    /// the frame changes from call to call so the flame flickers.
    pub(super) fn draw_ped_fire_at(&mut self, ui: &mut egui::Ui, x: f32, y: f32, z: f32) {
        if self.ped_fire_sprites.is_empty() {
            self.ped_fire_sprites = (0..4)
                .filter_map(|frame| self.explosion_sprite(96 + frame))
                .collect();
            self.ped_fire_textures = vec![None; self.ped_fire_sprites.len()];
        }
        let count = self.ped_fire_sprites.len();
        if count == 0 {
            return;
        }
        let frame = (self.ped_rng.int(4) as usize) % count;
        let width = self.ped_fire_sprites[frame].width as usize;
        let height = self.ped_fire_sprites[frame].height as usize;
        if width == 0 || height == 0 {
            return;
        }
        if self.ped_fire_textures[frame].is_none() {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [width, height],
                &self.ped_fire_sprites[frame].pixels,
            );
            self.ped_fire_textures[frame] = Some(ui.ctx().load_texture(
                "ped_fire",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
        let Some(texture) = self.ped_fire_textures[frame].clone() else {
            return;
        };
        let camera = self.camera;
        let screen = self.screen_rect;
        let screen_scale = self.screen_scale(screen.width());
        let z = (z * 64.0).round() / 64.0;
        for (dx, dy) in [(0.0, 0.0), (-0.1, -0.08), (0.1, -0.08), (0.0, 0.12)] {
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture.id(),
                &self.ped_fire_sprites[frame],
                x + dx,
                y + dy,
                z,
                0.0,
                2.0,
            );
        }
    }

    /// Advance the fire of the damaged cars.
    ///
    /// The engine emits the fire as a trail of particles
    /// (`Explosion::EmitFireTrail_3_12`), so the flames change every few
    /// ticks.
    pub(super) fn update_car_fires(&mut self) {
        for car in &mut self.parked_cars {
            let Some(fire) = car.fire.as_mut() else {
                continue;
            };
            if fire.timer > 0 {
                fire.timer -= 1;
                continue;
            }
            fire.frame = (fire.frame + 1) % fire.sprites.len().max(1);
            fire.timer = if fire.level >= 2 { 1 } else { 2 };
        }
    }

    /// Move the thrown objects and let the grenades explode.
    pub(super) fn update_thrown(&mut self, gmp_map: &GmpMap) {
        let mut landed = Vec::new();
        for (index, object) in self.thrown.iter_mut().enumerate() {
            object.x += object.vx;
            object.y += object.vy;
            // The gravity (`-kFpOne512th_706F64`).
            object.vz -= 1.0 / 512.0;
            object.z += object.vz;

            // The animation of the object: the frame changes every
            // `next_frame_max` ticks (`Object::UpdateAnimation_5257D0`).
            object.frame_counter += 1;
            if object.frame_counter > object.frame_max {
                object.frame_counter = 0;
                object.frame = (object.frame + 1) % object.sprites.len().max(1);
            }
            // The fuse of the grenade (`Weapon::throwable_5DDFC0`) counts
            // down each tick; the molotov has no fuse - it burns where it
            // lands.
            if object.grenade {
                object.fuse -= 1;
            }

            // The ground and the walls stop the projectile.
            let ground = gmp_map.ground_z(object.x, object.y);
            let hit_wall = shot_hits_wall(
                gmp_map,
                object.x - object.vx,
                object.y - object.vy,
                object.x,
                object.y,
                crate::map::collision_level(object.z),
            );
            // The grenade explodes when its fuse is over; the molotov burns
            // where it lands; the wall or the ground end the throw.
            let exploded = object.grenade && object.fuse <= 0;
            // A throw does not go further than four blocks
            // (`weapons::MAX_THROW_DISTANCE`).
            let too_far = {
                let dx = object.x - object.origin_x;
                let dy = object.y - object.origin_y;
                dx * dx + dy * dy
                    > crate::weapons::MAX_THROW_DISTANCE * crate::weapons::MAX_THROW_DISTANCE
            };
            if exploded || too_far || hit_wall || ground.is_some_and(|g| object.z <= g) {
                landed.push((index, ground));
            }
        }
        for (index, ground) in landed.iter().rev() {
            let object = self.thrown.remove(*index);
            let z = ground.unwrap_or(object.z);
            if object.grenade {
                // The grenade explodes (`Object_5C::CreateExplosion_52A3D0`):
                // explosive item 40, the second small explosion
                // (`explosion_type::small_33`, radius 0.75), credited to
                // the thrower (`SetPendingDamageOwner`).
                self.spawn_explosion(object.x, object.y, z);
                self.spawn_blast(
                    object.x,
                    object.y,
                    z,
                    SMALL_33_BLAST_RADIUS,
                    object.from_player,
                );
            } else {
                // The molotov burns where it lands
                // (`Explosion::EmitFireTrail_5`).
                self.spawn_fire(object.x, object.y, z);
            }
        }
    }

    /// Advance the explosions.
    ///
    /// The particle of the explosion changes its frame
    /// (`Particle_4C::PoolUpdate`): the first frames and the last ones are
    /// shown every other tick, the ones in the middle every tick.  The
    /// fireball rises a tile every 64 frames.
    pub(super) fn update_explosions(&mut self) {
        for explosion in &mut self.explosions {
            if explosion.timer > 0 {
                explosion.timer -= 1;
                continue;
            }
            explosion.frame += 1;
            if explosion.fire {
                // The fire of a molotov burns the frames of the flames
                // over and over again.
                explosion.frame %= explosion.sprites.len().max(1);
                explosion.timer = 2;
            } else {
                // The timer of the engine: the frames in the middle of the
                // animation are shown every tick, the others every other
                // one.
                explosion.timer = if explosion.frame < 6 || explosion.frame > 10 {
                    1
                } else {
                    0
                };
                // The fireball rises a tile every 64 frames
                // (`kFpPoint1_6FD2E8`).
                explosion.z += 1.0 / 64.0;
            }
            explosion.life -= 1;
        }
        self.explosions.retain(|explosion| explosion.life > 0);
    }

    /// A blast of an explosion: the engine's timer counts down from
    /// [`BLAST_TIMER_START`] and the blast hurts while it is above
    /// [`BLAST_DAMAGE_PHASE`].  The fireball picture is spawned beside it
    /// (`spawn_explosion`); the blast is the damage side of it.
    pub(super) fn spawn_blast(&mut self, x: f32, y: f32, z: f32, radius: f32, by_player: bool) {
        self.blasts.push(Blast {
            x,
            y,
            z,
            timer: BLAST_TIMER_START,
            radius,
            by_player,
        });
    }

    /// Advance the blasts and apply the damage of the ones still in the
    /// damage phase (`Explosion::UpdateExplosion_18_19_20_32_33` →
    /// `ApplyBlastDamage`, `Explosion.cpp:722-847`).
    pub(super) fn update_blasts(&mut self) {
        for blast in &mut self.blasts {
            blast.timer -= 1;
        }
        // The blasts are Copy: the sweep mutates the peds, the cars and
        // the player, so it runs over a snapshot.
        let blasts = self.blasts.clone();
        for blast in &blasts {
            if blast.timer > BLAST_DAMAGE_PHASE {
                self.apply_blast_damage(blast);
            }
        }
        self.blasts.retain(|blast| blast.timer > BLAST_DAMAGE_PHASE);
    }

    /// The damage the blast deals to the player it launches into the air
    /// (**a rebuild extension**, [`BLAST_PLAYER_DAMAGE_PER_TILE`]): the
    /// radius of the blast times the damage per tile, rounded - the rocket
    /// (2.0) costs 50, the grenade (0.75) 19.
    fn blast_player_damage(radius: f32) -> u32 {
        (radius * BLAST_PLAYER_DAMAGE_PER_TILE).round() as u32
    }

    /// One tick of the blast damage (`Explosion::ApplyBlastDamage`).
    ///
    /// The collection box of the engine is twice the radius wide and a
    /// fifth of a tile high (`kFP16Two`, `GetBlastHeight`); within it the
    /// peds are launched away from the blast - inside half the radius
    /// fatally and high (`kFpPoint3`, type 2), out to the radius fatally
    /// and lower (`kFpPoint1`, type 1: a ped dies, the player only lies
    /// down), and on the ring while the timer is under 70 recoverably
    /// (`kFpPoint1 + kFpPoint05`, type 0).  A ped the blast collects is
    /// headed with the cause of the blast first (`mKillerId`,
    /// `mDeathCause`), the way the engine does before the distance
    /// decides.  The cars of the radius take the 32000 of the engine on
    /// the first tick of the damage window - the engine applies it twice
    /// (the windows (50, 60) and (80, 90)) but a car that takes 32000 is
    /// destroyed by the first, so one application is the whole of it.
    fn apply_blast_damage(&mut self, blast: &Blast) {
        let box_radius = 2.0 * blast.radius;
        for ped in &mut self.peds {
            // The engine skips the dead peds and the ones already down
            // (`immobilized_8`), so a blast hits a ped once.
            if ped.health == 0
                || ped.dead_timer != 0
                || ped.shoved.is_some()
                || ped.knockdown.is_some()
                || ped.falling.is_some()
            {
                continue;
            }
            let dx = ped.x - blast.x;
            let dy = ped.y - blast.y;
            if (ped.z - blast.z).abs() > BLAST_HEIGHT {
                continue;
            }
            // `Fix16::MaxAbsDistance`: the Chebyshev distance.
            let distance = dx.abs().max(dy.abs());
            if distance > box_radius {
                continue;
            }
            ped.set_blame(KillCause::Weapon);
            let knock = if distance < 0.5 * blast.radius {
                Some((BLAST_HORIZONTAL, BLAST_INNER_FORCE, ShoveOutcome::Fatal))
            } else if distance <= blast.radius {
                Some((BLAST_HORIZONTAL, BLAST_MID_FORCE, ShoveOutcome::Fatal))
            } else if blast.timer < BLAST_RING_TIMER {
                Some((BLAST_RING_HORIZONTAL, 0.0, ShoveOutcome::Recover))
            } else {
                None
            };
            let Some((horizontal, vertical, outcome)) = knock else {
                continue;
            };
            let (dir_x, dir_y) = if distance > 1e-4 {
                (dx / distance, dy / distance)
            } else {
                (0.0, 0.0)
            };
            ped.shoved = Some(Shoved::new(
                horizontal * dir_x,
                horizontal * dir_y,
                vertical,
                outcome,
                blast.by_player,
            ));
        }
        // The player (`char.cpp:6819-6911`): the invulnerable get the
        // recoverable knockdown, inside half the radius the fatal one, out
        // to the radius the lying down (`knocked_down_25`).
        if let Some(player) = self.player.as_mut() {
            if !player.is_dead()
                && player.shoved.is_none()
                && !player.is_down()
                && player.car_index().is_none()
            {
                let dx = player.x - blast.x;
                let dy = player.y - blast.y;
                if (player.z - blast.z).abs() <= BLAST_HEIGHT {
                    let distance = dx.abs().max(dy.abs());
                    if distance <= box_radius {
                        let knock = if player.is_invulnerable() {
                            Some((BLAST_RING_HORIZONTAL, 0.0, ShoveOutcome::Recover))
                        } else if distance < 0.5 * blast.radius {
                            Some((BLAST_HORIZONTAL, BLAST_INNER_FORCE, ShoveOutcome::Fatal))
                        } else if distance <= blast.radius {
                            Some((BLAST_HORIZONTAL, BLAST_MID_FORCE, ShoveOutcome::Down))
                        } else if blast.timer < BLAST_RING_TIMER {
                            Some((BLAST_RING_HORIZONTAL, 0.0, ShoveOutcome::Recover))
                        } else {
                            None
                        };
                        if let Some((horizontal, vertical, outcome)) = knock {
                            // The blast hurts the player it launches into
                            // the air (**a rebuild extension**,
                            // `BLAST_PLAYER_DAMAGE_PER_TILE`): the engine
                            // only knocks him down
                            // (`char.cpp:6819-6911`).  The ring knock has no
                            // vertical force - the player was not launched -
                            // and stays unhurt.  A kill ends it here: the
                            // dead player is not thrown.
                            if vertical > 0.0 {
                                player.take_damage(Self::blast_player_damage(blast.radius), None);
                            }
                            if !player.is_dead() {
                                let (dir_x, dir_y) = if distance > 1e-4 {
                                    (dx / distance, dy / distance)
                                } else {
                                    (0.0, 0.0)
                                };
                                player.shove_by_car(Shoved::new(
                                    horizontal * dir_x,
                                    horizontal * dir_y,
                                    vertical,
                                    outcome,
                                    blast.by_player,
                                ));
                            }
                        }
                    }
                }
            }
        }
        // The cars of the radius (`Explosion.cpp:510-548`): the trains
        // are skipped, and a rocketproof or flameproof car is immune to
        // every explosion but the large one
        // (`Car::IsImmuneToExplosionType`).
        if blast.timer == BLAST_CAR_WINDOW {
            use crate::cars::damage::car_flag;
            let hits: Vec<usize> = (0..self.parked_cars.len())
                .filter(|&index| {
                    let car = &self.parked_cars[index];
                    (car.z - blast.z).abs() <= BLAST_HEIGHT
                        && (car.x - blast.x).abs().max((car.y - blast.y).abs()) <= blast.radius
                        && !crate::cars::models::is_train_model(car.model)
                        && !(blast.radius < LARGE_BLAST_RADIUS
                            && car.flags & (car_flag::ROCKETPROOF | car_flag::FLAMEPROOF) != 0)
                })
                .collect();
            for index in hits {
                self.damage_car_hit_by_player(
                    index,
                    BLAST_CAR_DAMAGE,
                    Some((blast.x, blast.y)),
                    blast.by_player,
                );
            }
        }
    }

    /// Move the bullets and remove the ones that hit a wall or a ped.
    ///
    /// The engine's bullets are physics objects: they move with the speed
    /// of their definition until they hit something.  A wall stops a bullet
    /// when its face has the bullet bit (bit 11) - a fence does not.
    ///
    /// A bullet that hits a ped damages it (`Ped::TakeDamage_45CE50`) and
    /// is removed.  The pistol does 50 damage, other bullets 25
    /// (`bullet_ped_damage`).
    ///
    /// The player is hit the same way: the bullet has to cross the picture
    /// of the player, the armour takes the damage first and the health the
    /// rest (`Player::take_damage`).  The player is not hit by their own
    /// bullet.
    ///
    /// The cars are hit as well: the bullet takes the health of the car
    /// away, and a car without health explodes (see
    /// `MapRenderer::damage_car`).
    pub(super) fn update_bullets(&mut self, gmp_map: &GmpMap) {
        let mut dead = Vec::new();
        // The places where the rockets hit something, with the blame of
        // the shot: a rocket that hits a ped or the player explodes at the
        // place of the char (`Char::HandlePedObjectHit`, `char.cpp:6576-6588`),
        // the others at the impact.
        let mut impacts: Vec<((f32, f32, f32), bool)> = Vec::new();
        // The cars that are hit, the damage they take and the blame of
        // the shot (the last bullet to hit the car is its exploder).
        let mut car_hits: Vec<(usize, i32, (f32, f32), bool)> = Vec::new();
        // The stopped cars the player shot at, whose drivers get scared
        // out (`Ped::HandleShootingAtCar`): done after the loop, because
        // the bullet iteration borrows the renderer.
        let mut scared_cars: Vec<usize> = Vec::new();
        // The flame streams of the flamethrower shots of this tick, each
        // with the muzzle it starts at and whether a wall stopped it.
        let mut flames: Vec<(f32, f32, f32, f32, bool, bool)> = Vec::new();
        // The wanted points of the peds the player shoots down, applied once
        // the bullet loop is done (the wanted state lives on the renderer,
        // which the bullet iteration borrows).
        let mut wanted_gain = 0i32;
        // The kills of the player in the bullets of this tick, for the
        // kill score (`Ped::UpdateStatsForKiller`).
        let mut kills: Vec<super::peds::PedKill> = Vec::new();
        for (index, bullet) in self.bullets.iter().enumerate() {
            let (sin, cos) = bullet.angle.to_radians().sin_cos();
            let nx = bullet.x + sin * bullet.speed;
            let ny = bullet.y + cos * bullet.speed;
            let hit_wall = bullet_hits_wall(gmp_map, bullet, nx, ny);
            let hit_object = bullet_hits_object(self, bullet, nx, ny);
            // The flamethrower: the flame stream is the beam of the gun and
            // it is emitted every tick the shot flies, whatever the shot
            // hits.  The shot (`flamethrower_bullet_195`) is the invisible
            // carrier; the stream is the flame
            // (`EmitFlameStreamSegment_53F4C0`).  The shot dies on the
            // first wall it meets, so the beam stops at it.  The shot leaves
            // the hand at the nozzle (`player + shot.muzzle`, its `origin`),
            // so the stream starts there - the beam grows out of the gun.
            if bullet.model == crate::weapons::bullet::FLAMETHROWER {
                flames.push((
                    bullet.origin_x,
                    bullet.origin_y,
                    bullet.z,
                    bullet.angle,
                    hit_wall,
                    bullet.from_player,
                ));
            }
            // The damage the bullet does.  The bullets of the player do
            // double damage while the double damage power-up is active.
            let damage = self.bullet_damage(bullet);
            // `Ped::HandlePedHitByObject_45D000`: a bullet that hits a ped
            // damages it and is removed.
            match self.bullet_hit(bullet, nx, ny) {
                Some(BulletHit::Ped(ped_index)) => {
                    // `Ped::ApplyGangRespectForKill_46F680`: a member of a
                    // gang the player shoots down costs the respect of its
                    // gang five times the respect change of a kill.
                    let gang = self.peds[ped_index].gang.clone();
                    let has_gang = gang.is_some();
                    let kind = self.peds[ped_index].kind;
                    let occupation = self.peds[ped_index].occupation;
                    let remap = self.peds[ped_index].remap;
                    let health = self.peds[ped_index].health;
                    // `Ped::HandlePedHitByObject_45D000`: the hit comes from
                    // the front when the direction of the bullet is more
                    // than 90 degrees from the facing of the ped - a ped
                    // that a bullet kills plays the fall of that side
                    // before it lies down.
                    let front =
                        angle_difference(bullet.angle, self.peds[ped_index].angle).abs() > 90.0;
                    // The blame of the hit (`Ped::mKillerId`, consumed at
                    // the death of the ped): the lite flag for the Elvis
                    // scatter, and the creditable blame when the bullet
                    // object gives kill credit (`GetDeathCauseForObjectModel`
                    // - every bullet cause is in the weapon group of the
                    // score table).
                    self.peds[ped_index].hit_by_player = bullet.from_player;
                    if bullet.from_player && bullet_gives_kill_credit(bullet.model) {
                        self.peds[ped_index].set_blame(KillCause::Weapon);
                    }
                    self.peds[ped_index].take_damage(
                        damage,
                        PedDeath::Killed,
                        Some(front),
                        &mut self.ped_rng,
                    );
                    // The flame shot sets the ped on fire
                    // (`Ped::HandlePedHitByObject_45D000` → the flame stream
                    // particle `fire_hitting_194`, `Ped::SetOnFire_45BE70`).
                    if bullet.model == crate::weapons::bullet::FLAMETHROWER {
                        self.peds[ped_index].set_on_fire();
                    }
                    if bullet.from_player && health > 0 && self.peds[ped_index].health == 0 {
                        if let Some(gang) = &gang {
                            self.gangs.apply_kill(gang, crate::gangs::KILL_RESPECT_SHOT);
                        }
                        wanted_gain += Self::wanted_points_for_ped(kind, has_gang);
                        if bullet_gives_kill_credit(bullet.model) {
                            kills.push(super::peds::PedKill {
                                kind,
                                has_gang,
                                gang: gang.clone(),
                                occupation,
                                remap,
                                cause: super::peds::KillCause::Weapon,
                            });
                        }
                    }
                    // The hit of the player (`Ped::ReactToAttacker_465B20`):
                    // a runner flees him regardless of distance, a fighter
                    // fights back.
                    if bullet.from_player && self.peds[ped_index].health > 0 {
                        if is_runner(&self.peds[ped_index])
                            && self.peds[ped_index].flee_from.is_none()
                        {
                            if let Some(player) = self.player.as_ref() {
                                self.peds[ped_index].flee_from = Some((player.x, player.y));
                                self.peds[ped_index].threat_flee = true;
                            }
                        } else if is_fighter(&self.peds[ped_index]) {
                            self.peds[ped_index].fight_back = true;
                            self.peds[ped_index].fight_back_unseen = 0;
                        }
                    }
                    dead.push(index);
                    if bullet.model == crate::weapons::bullet::ROCKET {
                        let ped = &self.peds[ped_index];
                        impacts.push(((ped.x, ped.y, ped.z), bullet.from_player));
                    }
                }
                Some(BulletHit::Player) => {
                    if let Some(player) = self.player.as_mut() {
                        // The same front/behind of the hit as for the peds
                        // (`Ped::HandlePedHitByObject_45D000`): a player
                        // that a bullet kills falls before it lies down.
                        let front = angle_difference(bullet.angle, player.angle).abs() > 90.0;
                        player.take_damage(damage, Some(front));
                        // The flame shot sets the player on fire
                        // (`Ped::SetOnFire_45BE70`).
                        if bullet.model == crate::weapons::bullet::FLAMETHROWER {
                            player.set_on_fire();
                        }
                    }
                    dead.push(index);
                    if bullet.model == crate::weapons::bullet::ROCKET {
                        let pos = self
                            .player
                            .as_ref()
                            .map(|player| (player.x, player.y, player.z))
                            .unwrap_or((bullet.x, bullet.y, bullet.z));
                        impacts.push((pos, bullet.from_player));
                    }
                }
                Some(BulletHit::Car(car_index)) => {
                    // `Car::HandleCarHitByObject_43F130`: the damage a
                    // bullet does to a car is not the damage it does to a
                    // ped - the rocket destroys the car and the machine gun
                    // does 800.
                    let damage = self.car_damage(bullet, car_index);
                    car_hits.push((car_index, damage, (bullet.x, bullet.y), bullet.from_player));
                    // A shot at a stopped car scares its driver out
                    // (`Ped::HandleShootingAtCar`); the driver is done
                    // after the loop.
                    if bullet.from_player {
                        scared_cars.push(car_index);
                    }
                    dead.push(index);
                    if bullet.model == crate::weapons::bullet::ROCKET {
                        impacts.push(((bullet.x, bullet.y, bullet.z), bullet.from_player));
                    }
                }
                None => {
                    if hit_wall || hit_object {
                        dead.push(index);
                        if bullet.model == crate::weapons::bullet::ROCKET {
                            impacts.push(((bullet.x, bullet.y, bullet.z), bullet.from_player));
                        }
                    }
                }
            }
        }
        // The peds the player shot raise the wanted level
        // (`Ped::add_wanted_points` via the crime of the shot).
        if wanted_gain > 0 {
            self.add_wanted_points(wanted_gain);
        }
        // The kill score of the shot dead (`Ped::UpdateStatsForKiller`).
        for kill in kills {
            self.award_ped_killed(kill);
        }
        // The drivers of the stopped cars the player shot at get scared
        // out and run from him (`Ped::HandleShootingAtCar_46FC90`).  This
        // happens before the damage, so the car indices are still the
        // ones of the bullet loop.
        if !scared_cars.is_empty() {
            let shooter = self
                .player
                .as_ref()
                .map(|player| (player.x, player.y))
                .unwrap_or((0.0, 0.0));
            for car_index in scared_cars {
                self.scare_driver_out_of_car(car_index, shooter);
            }
        }
        // The cars take their damage.  A car without health explodes and is
        // gone, so the cars are handled from the last to the first: the
        // removal of a car shifts the cars behind it.
        let mut car_damage: Vec<(usize, i32, (f32, f32), bool)> = Vec::new();
        for (car_index, damage, hit, by_player) in car_hits {
            match car_damage
                .iter_mut()
                .find(|(index, _, _, _)| *index == car_index)
            {
                Some((_, total, _, blame)) => {
                    *total += damage;
                    *blame = by_player;
                }
                None => car_damage.push((car_index, damage, hit, by_player)),
            }
        }
        car_damage.sort_by_key(|(index, _, _, _)| std::cmp::Reverse(*index));
        for (car_index, damage, hit, by_player) in car_damage {
            self.damage_car_hit_by_player(car_index, damage, Some(hit), by_player);
        }
        // The rocket explodes where it hits (`Object::HandleImpactNoSprite_528BA0`:
        // the rocket and the molotov create an explosion, the explosion of
        // the rocket is the small one - `explosion_type::small_18`).  The
        // blast of it hurts the peds and the cars around the impact
        // (`Explosion::ApplyBlastDamage`).
        for ((x, y, z), by_player) in impacts {
            self.spawn_explosion(x, y, z);
            self.spawn_blast(x, y, z, SMALL_BLAST_RADIUS, by_player);
        }
        for index in dead.iter().rev() {
            self.bullets.remove(*index);
        }
        for bullet in &mut self.bullets {
            let (sin, cos) = bullet.angle.to_radians().sin_cos();
            bullet.x += sin * bullet.speed;
            bullet.y += cos * bullet.speed;
            // The engine turns the object into its next definition when the
            // timer is over; the bullets have no next definition, so they
            // disappear.
            bullet.lifetime -= 1;
            if bullet.lifetime <= 0 {
                bullet.speed = 0.0;
            }
        }
        for (sx, sy, sz, angle, hit_wall, from_player) in flames {
            let mut reach = crate::renderer::peds::FLAME_RANGE;
            if hit_wall {
                // The shot died on a wall: the beam stops before it.
                reach -= 0.2;
            }
            if reach > 0.0 {
                self.emit_flame_stream(sx, sy, sz, angle, reach, from_player);
            }
        }
        self.bullets.retain(|bullet| bullet.lifetime > 0);
    }

    /// The damage a bullet does.
    ///
    /// The bullets of the player do double damage while the double damage
    /// power-up is active (`Player::CollectPowerUp_564D60`).
    fn bullet_damage(&self, bullet: &Bullet) -> u32 {
        let damage = bullet_ped_damage(bullet.model);
        let double = bullet.from_player
            && self
                .player
                .as_ref()
                .is_some_and(|player| player.powerups.is_active(PowerUp::DoubleDamage));
        if double {
            damage * 2
        } else {
            damage
        }
    }

    /// The damage a bullet does to a car.
    ///
    /// `Car::HandleCarHitByObject_43F130` (reG2 `Source/Car.cpp:4091`): the
    /// rocket and the molotov destroy the car, the flame does a little
    /// damage, the pistol does more than the machine gun and every other
    /// bullet does the same as the machine gun.  The double damage power-up
    /// doubles the damage (`GetDamageMultiplier_45CF90`).
    fn car_damage(&self, bullet: &Bullet, car_index: usize) -> i32 {
        let double = bullet.from_player
            && self
                .player
                .as_ref()
                .is_some_and(|player| player.powerups.is_active(PowerUp::DoubleDamage));
        let multiplier = if double { 2 } else { 1 };
        let flags = self
            .parked_cars
            .get(car_index)
            .map(|car| car.flags)
            .unwrap_or(0);
        crate::cars::damage::weapon_damage(bullet.model, flags, multiplier)
    }

    /// Who does the bullet hit, if anybody?
    ///
    /// The bullet hits the pedestrian when its path crosses the sprite of
    /// the pedestrian - the picture the player sees.  The first pedestrian
    /// in the way takes the hit.  The player is a target as well: the
    /// bullet has to cross the picture of the player.  The cars are targets
    /// too: the bullet that hits a car damages it.
    ///
    /// The one that is met first along the path of the bullet takes the
    /// hit, so a bullet that flies between a pedestrian and the player
    /// hits the one it meets first.
    pub(super) fn bullet_hit(&self, bullet: &Bullet, nx: f32, ny: f32) -> Option<BulletHit> {
        let mut hit: Option<(f32, BulletHit)> = None;
        // The player: the player is not hit by their own bullet.  A player
        // that sits in a car or a coach is not a target either: the bullet
        // meets the car (`bullet_hit_car` below), like the other damage
        // paths that all skip a ped in a vehicle.
        if !bullet.from_player {
            if let Some(player) = self.player.as_ref() {
                if player.car_index().is_none() {
                    if let Some(sprite) = player.current_sprite() {
                        if let Some(at) = bullet_hit_sprite(
                            bullet,
                            sprite,
                            player.x,
                            player.y,
                            player.angle,
                            player.z,
                            nx,
                            ny,
                        ) {
                            hit = Some((at, BulletHit::Player));
                        }
                    }
                }
            }
        }
        for (index, ped) in self.peds.iter().enumerate() {
            // A taxi customer riding in a taxi is inside the car: the
            // bullet meets the car, not the hidden passenger.
            if ped.taxi_car.is_some() {
                continue;
            }
            let Some(sprite) = self.ped_sprite(ped) else {
                continue;
            };
            let Some(at) = bullet_hit_ped(bullet, ped, sprite, nx, ny) else {
                continue;
            };
            if hit.as_ref().is_none_or(|(first, _)| at < *first) {
                hit = Some((at, BulletHit::Ped(index)));
            }
        }
        for (index, car) in self.parked_cars.iter().enumerate() {
            let Some(at) = bullet_hit_car(bullet, car, nx, ny) else {
                continue;
            };
            if hit.as_ref().is_none_or(|(first, _)| at < *first) {
                hit = Some((at, BulletHit::Car(index)));
            }
        }
        hit.map(|(_, hit)| hit)
    }

    /// How many bullets are in flight.
    pub fn bullet_count(&self) -> usize {
        self.bullets.len()
    }

    /// How many objects the player threw (the molotov, the grenade).
    pub fn thrown_count(&self) -> usize {
        self.thrown.len()
    }

    /// How many explosions happened.
    pub fn explosion_count(&self) -> usize {
        self.explosions.len()
    }

    /// The state of the bullets in flight, for the debug tools: the
    /// position, the object model and the spot the bullet was fired from.
    pub fn bullets_debug(&self) -> Vec<(f32, f32, f32, u16, f32, f32)> {
        self.bullets
            .iter()
            .map(|bullet| {
                (
                    bullet.x,
                    bullet.y,
                    bullet.z,
                    bullet.model,
                    bullet.origin_x,
                    bullet.origin_y,
                )
            })
            .collect()
    }

    /// The state of the thrown objects, for the debug tools: position, the
    /// grenade flag and the fuse.
    pub fn thrown_debug(&self) -> Vec<(f32, f32, f32, bool, i32)> {
        self.thrown
            .iter()
            .map(|object| (object.x, object.y, object.z, object.grenade, object.fuse))
            .collect()
    }

    /// Draw the thrown objects and the explosions of block layer `layer`.
    pub(super) fn render_thrown(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.thrown.is_empty()
            && self.dropped.is_empty()
            && self.explosions.is_empty()
            && self.electro_arcs.is_empty()
            && self.flame_stream.is_empty()
        {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());

        for object in &mut self.thrown {
            if sprite_layer(gmp_map, object.x, object.y, object.z) != layer {
                continue;
            }
            let Some(sprite) = object.sprites.get(object.frame) else {
                continue;
            };
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            let texture = object.textures.get_mut(object.frame).and_then(|slot| {
                if slot.is_none() {
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
                    *slot = Some(ui.ctx().load_texture(
                        "thrown_object",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
                slot.as_ref().map(|t| t.id())
            });
            let Some(texture) = texture else {
                continue;
            };
            let z = (object.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                sprite,
                object.x,
                object.y,
                z,
                object.angle,
                1.0,
            );
        }

        for object in &mut self.dropped {
            if sprite_layer(gmp_map, object.x, object.y, object.z) != layer {
                continue;
            }
            let Some(sprite) = object.sprites.get(object.frame) else {
                continue;
            };
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            let texture = object.textures.get_mut(object.frame).and_then(|slot| {
                if slot.is_none() {
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
                    *slot = Some(ui.ctx().load_texture(
                        "dropped_object",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
                slot.as_ref().map(|t| t.id())
            });
            let Some(texture) = texture else {
                continue;
            };
            let z = (object.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                sprite,
                object.x,
                object.y,
                z,
                object.angle,
                1.0,
            );
        }

        for explosion in &mut self.explosions {
            if sprite_layer(gmp_map, explosion.x, explosion.y, explosion.z) != layer {
                continue;
            }
            let Some(sprite) = explosion.sprites.get(explosion.frame) else {
                continue;
            };
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            let texture = explosion
                .textures
                .get_mut(explosion.frame)
                .and_then(|slot| {
                    if slot.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [width, height],
                            &sprite.pixels,
                        );
                        *slot = Some(ui.ctx().load_texture(
                            "explosion",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    slot.as_ref().map(|t| t.id())
                });
            let Some(texture) = texture else {
                continue;
            };
            let z = (explosion.z * 64.0).round() / 64.0;
            if explosion.fire {
                // The fire of a molotov is a few flames next to each other
                // (`Explosion::EmitFireTrail_5` emits the flame sprites in
                // all directions).
                for (dx, dy) in [
                    (0.0, 0.0),
                    (-0.15, -0.1),
                    (0.15, -0.1),
                    (-0.1, 0.15),
                    (0.12, 0.12),
                ] {
                    draw_flat_sprite(
                        ui,
                        screen,
                        &camera,
                        screen_scale,
                        texture,
                        sprite,
                        explosion.x + dx,
                        explosion.y + dy,
                        z,
                        0.0,
                        2.0,
                    );
                }
            } else {
                // The small explosion of the engine is not scaled
                // (`Particle_4C::PoolUpdate`, the state 18).
                draw_flat_sprite(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    texture,
                    sprite,
                    explosion.x,
                    explosion.y,
                    z,
                    0.0,
                    1.0,
                );
            }
        }

        // The flame stream of the flamethrower
        // (`EmitFlameStreamSegment`): the sprites 73..78 of the object
        // 112, rising and dying.
        for index in 0..self.flame_stream.len() {
            let layer_ok = {
                let segment = &self.flame_stream[index];
                sprite_layer(gmp_map, segment.x, segment.y, segment.z) == layer
            };
            if !layer_ok {
                continue;
            }
            if self.flame_stream[index].sprite.is_none() {
                let frame = self.flame_stream[index].frame;
                self.flame_stream[index].sprite = self.explosion_sprite(73 + frame);
            }
            let Some(sprite) = self.flame_stream[index].sprite.as_ref() else {
                continue;
            };
            let width = sprite.width as usize;
            let height = sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if self.flame_stream[index].texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
                self.flame_stream[index].texture = Some(ui.ctx().load_texture(
                    "flame_stream",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = self.flame_stream[index].texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let Some(sprite) = self.flame_stream[index].sprite.as_ref() else {
                continue;
            };
            let (sx, sy, sz, sangle) = {
                let segment = &self.flame_stream[index];
                (segment.x, segment.y, segment.z, segment.angle)
            };
            let z = (sz * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                sprite,
                sx,
                sy,
                z,
                sangle,
                1.5,
            );
        }

        // The jolts of the electro gun (`EmitElectricArcParticle`):
        // segments of the object 112 turned along the arc.
        for arc in &mut self.electro_arcs {
            if sprite_layer(gmp_map, arc.x, arc.y, arc.z) != layer {
                continue;
            }
            let width = arc.sprite.width as usize;
            let height = arc.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if arc.texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &arc.sprite.pixels);
                arc.texture = Some(ui.ctx().load_texture(
                    "electro_arc",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = arc.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let z = (arc.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &arc.sprite,
                arc.x,
                arc.y,
                z,
                arc.angle,
                1.0,
            );
        }
    }

    /// Draw the bullets of block layer `layer`.
    ///
    /// The bullets are objects in the engine, so they are drawn like the
    /// other objects: a flat sprite at their position, rotated by the
    /// direction of the shot.
    pub(super) fn render_bullets(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.bullets.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        for bullet in &mut self.bullets {
            if sprite_layer(gmp_map, bullet.x, bullet.y, bullet.z) != layer {
                continue;
            }
            // The rocket launcher draws a beam from the launcher to the
            // rocket, so that the shot is visible.
            if bullet.model == crate::weapons::bullet::ROCKET {
                draw_beam(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    (bullet.origin_x, bullet.origin_y, bullet.z),
                    (bullet.x, bullet.y, bullet.z),
                    egui::Color32::from_rgb(255, 190, 60),
                );
            }
            // The flame thrower draws a flame beam; the flame shots are
            // pieces of it, not single flames flying like bullets.  The
            // flame sprite is extended to represent the beam.
            if bullet.model == crate::weapons::bullet::FLAMETHROWER {
                let width = bullet.sprite.width as usize;
                let height = bullet.sprite.height as usize;
                if width == 0 || height == 0 {
                    continue;
                }
                if bullet.texture.is_none() {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [width, height],
                        &bullet.sprite.pixels,
                    );
                    bullet.texture = Some(ui.ctx().load_texture(
                        "bullet",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
                let Some(texture) = bullet.texture.as_ref().map(|t| t.id()) else {
                    continue;
                };
                let z = (bullet.z * 64.0).round() / 64.0;
                draw_flat_sprite_beam(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    texture,
                    &bullet.sprite,
                    (bullet.origin_x, bullet.origin_y),
                    (bullet.x, bullet.y),
                    z,
                );
                continue;
            }
            let width = bullet.sprite.width as usize;
            let height = bullet.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if bullet.texture.is_none() {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &bullet.sprite.pixels,
                );
                bullet.texture = Some(ui.ctx().load_texture(
                    "bullet",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = bullet.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let z = (bullet.z * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &bullet.sprite,
                bullet.x,
                bullet.y,
                z,
                bullet.angle,
                1.0,
            );
        }
    }
}
