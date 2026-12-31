//! The player character: movement, animation and the physics helpers.
//!
//! `Player` mirrors the engine's `Player` struct (position, angle, health,
//! the jump and fall state machines).  The free functions in this module are
//! the movement helpers shared with the pedestrian code.
//!
//! The module is split into files, so that no file grows too large:
//!
//! * `player.rs` - the player itself: the struct, the sprites, the
//!   constants and the weapons it holds.
//! * `player/anim.rs` - the animation: the frames, the states and the
//!   timers of the animations.
//! * `player/car.rs` - the animation of the ped at the door of a car: the
//!   ped that climbs into a car and the ped that climbs out of it.
//! * `player/movement.rs` - the movement: the speeds, the collision with
//!   the world and the fall.
//! * `player/life.rs` - the life of the player: the health, the armour,
//!   the money and the hospital.
//! * `player/world.rs` - the player in the world: the pickups, the tick
//!   and the respawn.
//! * `player/render.rs` - the drawing of the player.

mod anim;
mod car;
mod life;
mod movement;
mod render;
mod world;

pub(in crate::renderer) use anim::*;
pub(in crate::renderer) use car::*;
pub(in crate::renderer) use movement::*;

use super::combat::Throw;
use super::powerups::{PowerUp, PowerUps};
use super::*;

/// Engine logic ticks per second.
///
/// `Game::GetFrameDurationMs_4B8BB0` returns 33 ms, so the game logic (and
/// with it every animation frame) runs at ~30 Hz.
pub(super) const GAME_TICK: f32 = 1.0 / 30.0;

/// The hours of the day the death costs the player.
///
/// The player comes back from the hospital eight hours later, so the clock
/// of the game jumps forward by eight hours (the notes §28.9).
pub(super) const DEATH_HOURS: f32 = 8.0;

/// How long the player is invulnerable after the respawn, in seconds.
///
/// The player comes back from the hospital into a world that is still
/// dangerous: the bullet that killed them may still be flying and the cars
/// do not stop for them.  The rebuild gives the player a short grace
/// period - for five seconds the attacks of the world do nothing (the
/// notes §28.10).
///
/// This is a **rebuild extension**: the original game does not document
/// such a period, and the notes have no field for it.
pub(super) const RESPAWN_INVINCIBILITY: f32 = 5.0;

/// The maximum health and armour of a ped.
pub(super) const MAX_HEALTH: u32 = 100;

/// The maximum score (money) the player can have: $9,999,999.
///
/// The original game shows the money in the HUD (`Hud_PlayerStats::DrawMoney`);
/// the rebuild caps it here, so that neither the cheats nor the pickups can
/// push it past the maximum.
pub const MAX_SCORE: u32 = 9_999_999;

/// The player's sprite frames.
///
/// The engine's `Char::UpdateAnimState_546360` picks the ped's sprite id
/// from the animation state and the frame counter: the standing pose is
/// `base + 53 + frame` and the jump animation is `base + 16 + frame`, with
/// the landing pose at `base + 23`.
#[derive(Debug, Clone, Default)]
pub struct PlayerSprites {
    /// The four standing frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Standing_2` shows the sprite
    /// `baseId + 53 + frame` - the local ped sprites 211..=214.
    pub standing: Vec<StySprite>,
    /// The six walking frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Walking_0` shows the sprite
    /// `baseId + weapon_ofs + frame`, with `weapon_ofs` = 0 without a weapon:
    /// the local ped sprites 158..=163.
    pub walk: Vec<StySprite>,
    /// The six running frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Running_1` shows the sprite
    /// `baseId + weapon_ofs + frame + 8`: the local ped sprites 166..=171.
    pub run: Vec<StySprite>,
    /// The walking frames of a ped with a weapon, in animation order.
    ///
    /// `Char::UpdateAnimState_546360` uses the offset `weapon_ofs` = 37
    /// while the ped holds a weapon, so the walk shows the sprite
    /// `baseId + 37 + frame` - the local ped sprites 195..=200.
    pub walk_weapon: Vec<StySprite>,
    /// The running frames of a ped with a weapon, in animation order.
    ///
    /// The engine adds 8 to the weapon offset while the ped runs, so the
    /// sprite is `baseId + 45 + frame` - the local ped sprites 203..=208.
    pub run_weapon: Vec<StySprite>,
    /// The frame of a ped that shoots while it stands still.
    ///
    /// `Char_Anim_state::Standing_2` shows the sprite `baseId + 139` while
    /// the ped attacks with a weapon - the local ped sprite 297.
    pub fire: Vec<StySprite>,
    /// The eight punch frames for a standing ped, in animation order.
    ///
    /// `Char_Anim_state::Punching_4` shows the sprite
    /// `baseId + 115 + frame` while the ped stands still - the local ped
    /// sprites 273..=280.
    pub punch: Vec<StySprite>,
    /// The eight punch frames for a moving ped, in animation order.
    ///
    /// `Char_Anim_state::Punching_4` shows the sprite
    /// `baseId + 123 + frame` while the ped moves - the local ped
    /// sprites 281..=288.
    pub punch_move: Vec<StySprite>,
    /// The eight jump frames, in animation order.
    pub jump: Vec<StySprite>,
    /// The seventeen fall frames, in animation order.
    ///
    /// The engine's `Char_Anim_state::Normal_Fall_11` shows the sprite
    /// `baseId + 81 + frame`, so the fall frames are the local ped sprites
    /// 239..=255.
    pub fall: Vec<StySprite>,
    /// The frames of the ped at the door of a car, in the order of the
    /// animation.
    ///
    /// `Char_Anim_state::Entering_Car_6` shows the sprites
    /// `baseId + 24 + frame` and `baseId + 28 + frame`,
    /// `Char_Anim_state::Exiting_Car_7` shows the sprites
    /// `baseId + 36 - frame` and then `baseId + 24 + frame`: the art of the
    /// ped at the door is the local ped sprites 182..=194.  The whole range
    /// from the base of the ped is loaded, because a door in the middle of
    /// the car uses the walking art of the ped (`baseId + frame`).
    pub car_door: Vec<StySprite>,
    /// The eight frames of the fall of a ped that was hit from the front
    /// (`Char_Anim_state::Knocked_Down_Hit_Front_15`: `baseId + 65 + frame`).
    pub knockdown_front: Vec<StySprite>,
    /// The eight frames of the fall of a ped that was hit from behind
    /// (`Char_Anim_state::Knocked_Down_Hit_Behind_16`:
    /// `baseId + 73 + frame`).
    pub knockdown_behind: Vec<StySprite>,
    /// The bodies of the dead player, one per
    /// [`crate::renderer::peds::Corpse`]; a `None` is a body the style file
    /// does not have.
    pub corpses: Vec<Option<StySprite>>,
    /// The five jolting frames of a ped that the shock paralyzes
    /// (`Char_Anim_state::Electrocuted_17`: `baseId + 151 + frame`).
    pub electrocuted: Vec<StySprite>,
}

/// The player character: a single top-down ped sprite drawn flat on the
/// ground, exactly like `Sprite::Draw_59EFF0` (the whole visual shape is
/// rotated in the XY plane and projected at the rounded z layer).
pub struct Player {
    /// World position in tiles.
    pub x: f32,
    pub y: f32,
    /// Feet height in tiles.
    pub z: f32,
    /// Facing direction in degrees: the engine's `Ang16` / 4 (0 = south,
    /// growing counter-clockwise, see [`angle_convention`]).
    pub angle: f32,
    /// The standing frames, in animation order.
    pub(super) standing: Vec<PlayerFrame>,
    /// The walking frames, in animation order.
    pub(super) walk: Vec<PlayerFrame>,
    /// The running frames, in animation order.
    pub(super) run: Vec<PlayerFrame>,
    /// The walking frames of a ped with a weapon.
    pub(super) walk_weapon: Vec<PlayerFrame>,
    /// The running frames of a ped with a weapon.
    pub(super) run_weapon: Vec<PlayerFrame>,
    /// The frame of a ped that shoots while it stands still.
    pub(super) fire: Vec<PlayerFrame>,
    /// The punch frames of a standing ped, in animation order.
    pub(super) punch: Vec<PlayerFrame>,
    /// The punch frames of a moving ped, in animation order.
    pub(super) punch_move: Vec<PlayerFrame>,
    /// The jump frames, in animation order.
    pub(super) jump: Vec<PlayerFrame>,
    /// The fall frames, in animation order.
    pub(super) fall_frames: Vec<PlayerFrame>,
    /// The frames of the ped at the door of a car, in the order of the
    /// animation.
    pub(super) car_door: Vec<PlayerFrame>,
    /// The fall of a ped that was hit from the front
    /// (`Char_Anim_state::Knocked_Down_Hit_Front_15`).
    pub(super) knockdown_front: Vec<PlayerFrame>,
    /// The fall of a ped that was hit from behind
    /// (`Char_Anim_state::Knocked_Down_Hit_Behind_16`).
    pub(super) knockdown_behind: Vec<PlayerFrame>,
    /// The bodies of the dead player, one per
    /// [`crate::renderer::peds::Corpse`].
    pub(super) corpses: Vec<Option<PlayerFrame>>,
    /// The jolting frames of a ped that the shock paralyzes
    /// (`Char_Anim_state::Electrocuted_17`).
    pub(super) electrocuted_frames: Vec<PlayerFrame>,
    /// Ticks the ped has been paralyzed by the shock
    /// (`ped_state_2::electrocuted_27`); zero when it is not.
    pub(super) electrocuted: u32,
    /// The player is on fire (`Ped::mBf21C.bOnFire`, `Ped::SetOnFire_45BE70`):
    /// it burns a tick until the water puts it out or it dies
    /// (`Ped::ManageBurning_45BE90`).
    pub(super) on_fire: bool,
    /// A ped that was knocked down or that died and falls or lies on the
    /// ground (`ped_state_2::lying_on_floor_22`, `Char::UpdateDead_552E90`).
    pub(super) down: Option<crate::renderer::peds::Knockdown>,
    /// A ped that a car hit and shoved (`Char::HandleCarImpact_5538A0`).
    pub(super) shoved: Option<crate::renderer::peds::Shoved>,
    /// The ticks the corpse stays before the hospital takes the player
    /// (`Player::Wasted`: `mDeathCountdown = 70`).
    pub(super) death_left: u32,
    /// Whether the police have arrested the player
    /// (`Ped::mBf21C.bBusted`, set by the punch of a crew ped,
    /// `Ped.cpp:9652`): he lies on the ground for the countdown and is
    /// then taken to the restart point (`Player::Busted_5679E0`).
    pub(super) busted: bool,
    /// The ticks the arrested player stays down before the restart takes
    /// him (`Player::Busted`: `mDeathCountdown = 70`).
    pub(super) busted_left: u32,
    /// The pending voice of the player ped (`Ped::mVoiceEvent`): only
    /// the special action (20), the pain (25) and the fall/drown
    /// voices (26/27/28) are handled for the player.
    pub(super) voice_event: u8,
    /// The logic tick of the last pain shout of the player
    /// (`Ped::mLastVoiceRng`).
    pub(super) voice_stamp: u32,
    /// Whether the current death is an electrocution
    /// (`PedDeath::Charred`): the announcer says "shocking" over it
    /// instead of "wasted" (`char.cpp:6227`).
    pub(super) died_electrocuted: bool,
    /// The random of the poses of the deaths and the knockdowns.
    pub(super) rng: crate::renderer::peds::PedRng,
    /// The current animation state.
    pub(super) anim: PlayerAnim,
    /// What to draw right now.
    pub(super) draw: PlayerDraw,
    /// Current walking speed in tiles per second (`Char::field_38_velocity`).
    pub(super) speed: f32,
    /// Current turn rate in degrees per second (`Ped::field_8_turn_speed`).
    pub(super) turn_speed: f32,
    /// The fall state (`None` when the ped is not falling).
    pub(super) fall: Option<FallState>,
    /// The height the ped fell from, in tiles.
    ///
    /// The height of the ped when the fall started; the drop is the
    /// distance to the ground it lands on, and the drop is what the fall
    /// damage depends on.
    pub(super) fall_start_z: f32,
    /// The sideways step in progress (`None` when the ped is not stepping).
    pub(super) step: Option<StepState>,
    /// The ped is attacking (`Ped::field_21C_bf.bAttacking`).
    ///
    /// Without a weapon the attack is a punch
    /// (`Char_Anim_state::Punching_4`).
    pub(super) attacking: bool,
    /// The ped's health (0..=100, `Ped::field_216_health`).
    pub health: u32,
    /// The shock of the ped on an electrified floor (`Ped::mShockCounter`).
    ///
    /// Three a tick while the ped stands on a floor of the electrified
    /// group (the railway tracks), one away otherwise; the ped is
    /// electrocuted when it reaches
    /// [`super::electric::ELECTROCUTION_THRESHOLD`].
    pub(super) shock: u32,
    /// The number of steps the ped has taken.
    ///
    /// A step is taken on frames 0 and 3 of the walking and running
    /// animations while the ped moves.  Cycles through 1..=4 in the
    /// renderer's event; which sound a step makes depends on the floor
    /// under the ped.
    pub(super) steps_taken: u32,
    /// The ped's armour (0..=100).
    ///
    /// In the original the armour is a power-up with a timer
    /// (`Player::CollectPowerUp_564D60`); the rebuild makes it a pool that
    /// absorbs the damage, like in GTA San Andreas.
    pub armour: u32,
    /// The player's money (`Player::AddScore_41DC40`).
    pub score: u32,
    /// The score multiplier (`ADD_MULTIPLIER`).  Score gained is multiplied
    /// by this; the rebuild stores it but does not yet apply it to scoring
    /// (documented simplification).
    pub score_multiplier: u32,
    /// The power-ups the player has collected.
    ///
    /// The death takes them all away (the notes §28.9).
    pub powerups: PowerUps,
    /// The seconds the grace period after the respawn has left.
    ///
    /// The player is invulnerable while this is over zero
    /// (`RESPAWN_INVINCIBILITY`).  It is a field of its own and not the
    /// invulnerability power-up: the death takes the power-ups away, but
    /// the grace period is given by the hospital (the notes §28.10).
    pub(super) respawn_invulnerability: f32,
    /// The weapons of the player (`Player::field_718_weapons`).
    pub weapons: crate::weapons::PlayerWeapons,
    /// The kill-frenzy weapon state (`Player::mKfWeaponKind` and friends):
    /// while a frenzy runs the player holds the frenzy weapon with
    /// infinite ammo and cannot switch weapons; `ClearKFWeapon` restores
    /// the weapon and ammo held before it.
    pub(super) kf_state: Option<KfWeaponState>,
    /// Whether entering vehicles is disabled (`Player::
    /// mDisableEnterVehicles`, `SET_ENTER_STATUS`): the enter key then
    /// does nothing (getting out still works).
    pub(super) disable_enter_vehicles: bool,
    /// Whether all controls are disabled (`Player::DisableAllControls`,
    /// `SET_ALL_CONTROLS`): the player's input reads as no input in
    /// `update_player` (on foot and driving alike) while it is set.
    pub(super) disable_all_controls: bool,
    /// The throw charge (`Player::field_50_throw_charge`).
    ///
    /// The charge grows while the attack button is held and the projectile
    /// leaves the hand when the button is released.
    pub throw_charge: i32,
    /// The attack button was pressed during this frame
    /// (`Player::field_8D_attack_changed`).
    pub(super) attack_edge: bool,
    /// The attack button was held in the last frame.
    pub(super) attack_held: bool,
    /// The current punch cycle already landed its hit, so the remaining
    /// ticks of the contact window do not hit again.
    pub(super) punch_hit_done: bool,
    /// The punch frame seen at the previous contact check, to spot the
    /// animation wrapping into the next cycle while the button is held.
    pub(super) punch_anim_frame: u8,
    /// The state of the left and right buttons in the last frame, so the
    /// rising edge - the start of a step - can be found.
    pub(super) strafe_held: (bool, bool),
    /// Whether the ped is inside a car (`ped_ocupation_enum::driving`).
    pub(super) in_car: bool,
    /// The index of the parked car the ped is inside (`None` when not in a car).
    pub(super) car_index: Option<usize>,
    /// The car the ped is getting into or out of.
    ///
    /// The ped is at the door of the car while the animation plays
    /// (`Char_Anim_state::Entering_Car_6` and
    /// `Char_Anim_state::Exiting_Car_7`).
    pub(super) car_transition: Option<CarTransition>,
}

/// The physics of a fall (`Char::field_90_fall_speed` and
/// `Char::field_94_fall_z_speed`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FallState {
    /// The vertical speed in tiles per logic tick.
    pub z_speed: f32,
    /// The horizontal speed in tiles per logic tick.
    pub speed: f32,
    /// The direction the ped drifts in while it falls.
    ///
    /// The engine drifts along the ped's facing (`Char::state_8_5520A0`),
    /// which is the direction it was walking in - the rebuild can strafe,
    /// so the drift follows the movement.
    pub direction: (f32, f32),
}

/// Upload the texture (and the grey texture) of every frame of a list.
///
/// Used by [`Player::prepare_textures`] at map load time.
fn prepare_player_frames(ctx: &egui::Context, frames: &mut [PlayerFrame]) {
    for frame in frames.iter_mut() {
        frame.prepare_texture(ctx, "player_sprite");
        frame.prepare_grey_texture(ctx);
    }
}

/// The state of the player's kill-frenzy weapon (`Player::SetKFWeapon` /
/// `SetKFCarWeapon` / `ClearKFWeapon`, `Player.cpp:253-340`): what the
/// player held before the frenzy, so its end restores it.
#[derive(Debug, Clone, Copy)]
pub(super) struct KfWeaponState {
    /// The frenzy weapon (`mKfWeaponKind`).
    pub kind: crate::weapons::WeaponType,
    /// The ped weapon in hand before the frenzy (`mPreKfWeaponKind`).
    pub pre_current: Option<crate::weapons::WeaponType>,
    /// The ped weapon's ammo (rounds) before the frenzy (`mPreKfAmmo`),
    /// for a ped frenzy weapon.
    pub pre_rounds: u16,
    /// The car weapon's clips before the frenzy and whether the car had
    /// the weapon at all (`mPreKfAmmo` and the pool allocation), for a
    /// car frenzy weapon.
    pub pre_clips: u8,
    pub pre_present: bool,
    /// The car of a car frenzy weapon, by its script variable when it has
    /// one (the engine compares car ids; the rebuild resolves the car by
    /// variable, falling back to the index it was given at).
    pub car_var: Option<u16>,
    pub car_index: usize,
}

impl Player {
    /// Whether the ped is inside a car.
    pub fn in_car(&self) -> bool {
        self.in_car
    }

    /// Enter or exit a car. When entering, sets `car_index` to the given
    /// index; when exiting, clears it.
    pub fn set_in_car(&mut self, in_car: bool, car_index: Option<usize>) {
        self.in_car = in_car;
        self.car_index = car_index;
    }

    /// The index of the parked car the ped is inside.
    pub fn car_index(&self) -> Option<usize> {
        self.car_index
    }

    /// Upload the texture of every sprite frame of the player.
    ///
    /// Called once at map load time (see
    /// [`crate::renderer::MapRenderer::prepare_textures`]) so the render
    /// loop does not have to upload a texture in the middle of a frame.
    /// The grey texture of the invisible player is uploaded as well, so the
    /// cheat and the invulnerability power-up do not pop in either.
    pub(in crate::renderer) fn prepare_textures(&mut self, ctx: &egui::Context) {
        prepare_player_frames(ctx, &mut self.standing);
        prepare_player_frames(ctx, &mut self.walk);
        prepare_player_frames(ctx, &mut self.run);
        prepare_player_frames(ctx, &mut self.walk_weapon);
        prepare_player_frames(ctx, &mut self.run_weapon);
        prepare_player_frames(ctx, &mut self.fire);
        prepare_player_frames(ctx, &mut self.punch);
        prepare_player_frames(ctx, &mut self.punch_move);
        prepare_player_frames(ctx, &mut self.jump);
        prepare_player_frames(ctx, &mut self.fall_frames);
        prepare_player_frames(ctx, &mut self.car_door);
        prepare_player_frames(ctx, &mut self.knockdown_front);
        prepare_player_frames(ctx, &mut self.knockdown_behind);
        for frame in self.corpses.iter_mut().flatten() {
            frame.prepare_texture(ctx, "player_sprite");
            frame.prepare_grey_texture(ctx);
        }
        prepare_player_frames(ctx, &mut self.electrocuted_frames);
    }

    pub fn new(x: f32, y: f32, z: f32, angle: f32, sprites: PlayerSprites) -> Self {
        Self {
            x,
            y,
            z,
            angle,
            shock: 0,
            standing: sprites.standing.into_iter().map(PlayerFrame::new).collect(),
            walk: sprites.walk.into_iter().map(PlayerFrame::new).collect(),
            run: sprites.run.into_iter().map(PlayerFrame::new).collect(),
            walk_weapon: sprites
                .walk_weapon
                .into_iter()
                .map(PlayerFrame::new)
                .collect(),
            run_weapon: sprites
                .run_weapon
                .into_iter()
                .map(PlayerFrame::new)
                .collect(),
            fire: sprites.fire.into_iter().map(PlayerFrame::new).collect(),
            punch: sprites.punch.into_iter().map(PlayerFrame::new).collect(),
            punch_move: sprites
                .punch_move
                .into_iter()
                .map(PlayerFrame::new)
                .collect(),
            jump: sprites.jump.into_iter().map(PlayerFrame::new).collect(),
            fall_frames: sprites.fall.into_iter().map(PlayerFrame::new).collect(),
            car_door: sprites.car_door.into_iter().map(PlayerFrame::new).collect(),
            knockdown_front: sprites
                .knockdown_front
                .into_iter()
                .map(PlayerFrame::new)
                .collect(),
            knockdown_behind: sprites
                .knockdown_behind
                .into_iter()
                .map(PlayerFrame::new)
                .collect(),
            corpses: sprites
                .corpses
                .into_iter()
                .map(|sprite| sprite.map(PlayerFrame::new))
                .collect(),
            electrocuted_frames: sprites
                .electrocuted
                .into_iter()
                .map(PlayerFrame::new)
                .collect(),
            electrocuted: 0,
            on_fire: false,
            down: None,
            shoved: None,
            death_left: 0,
            busted: false,
            busted_left: 0,
            voice_event: 0,
            voice_stamp: 0,
            died_electrocuted: false,
            rng: crate::renderer::peds::PedRng(0x2545_F491),
            anim: PlayerAnim::Standing(FrameAnim::new()),
            draw: PlayerDraw::Standing { frame: 0 },
            step: None,
            strafe_held: (false, false),
            attacking: false,
            health: MAX_HEALTH,
            armour: 0,
            steps_taken: 0,
            score: 0,
            score_multiplier: 1,
            powerups: PowerUps::new(),
            respawn_invulnerability: 0.0,
            weapons: crate::weapons::PlayerWeapons::new(),
            kf_state: None,
            disable_enter_vehicles: false,
            disable_all_controls: false,
            throw_charge: 0,
            attack_edge: false,
            attack_held: false,
            punch_hit_done: false,
            punch_anim_frame: 0,
            speed: 0.0,
            turn_speed: 0.0,
            fall: None,
            fall_start_z: 0.0,
            in_car: false,
            car_index: None,
            car_transition: None,
        }
    }

    pub fn position(&self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// True while the ped is airborne.
    pub fn is_jumping(&self) -> bool {
        matches!(self.anim, PlayerAnim::Jumping(_))
    }

    /// True while the ped is falling.
    pub fn is_falling(&self) -> bool {
        self.fall.is_some()
    }

    /// Does the ped hold a weapon that is thrown?
    ///
    /// The molotov and the grenade leave the hand when the attack button
    /// is released (`Weapon::ChuckThrowable_5E34B0`).
    pub fn has_throwable(&self) -> bool {
        matches!(
            self.weapons
                .current()
                .and_then(|weapon| weapon.kind().firing()),
            Some(crate::weapons::Firing::Thrown { .. })
        )
    }

    /// The throw charge grows while the button is held
    /// (`Player::IncrementThrowCharge_4CCAB0`).
    pub(super) fn charge_throw(&mut self) {
        if self.throw_charge >= 0 {
            self.throw_charge += 1;
        }
        if self.throw_charge > 270 {
            self.throw_charge = 270;
        }
    }

    /// The throw that leaves the hand (`Weapon::ChuckThrowable_5E34B0`).
    ///
    /// The engine only throws when the charge is bigger than zero, so a
    /// released button without a charge does nothing.
    pub(super) fn release_throw(&mut self) -> Option<Throw> {
        let kind = self.weapons.current().map(|weapon| weapon.kind())?;
        let (model, grenade) = match kind.firing()? {
            crate::weapons::Firing::Thrown { model, grenade } => (model, grenade),
            _ => return None,
        };
        let strength = crate::weapons::throw_strength(self.throw_charge);
        let charge = self.throw_charge;
        self.throw_charge = 0;
        if strength <= 0 {
            return None;
        }
        // The throw takes the ammo of the weapon, and the engine puts the
        // reload timer back - a thrown weapon is out of the hands for a
        // while (`Weapon::throwable_5DDFC0`).
        if let Some(weapon) = self.weapons.current_mut() {
            weapon.decrement_ammo();
            weapon.set_reload_timer(4);
        }
        // A thrown weapon whose ammo is below one leaves the list.
        let kind = self.weapons.current_kind();
        if let Some(weapon) = self.weapons.current_mut() {
            let keep = weapon.has_ammo();
            if !keep {
                if let Some(kind) = kind {
                    self.weapons.remove(kind);
                }
            }
        }
        Some(Throw {
            model,
            speed: crate::weapons::throw_speed(grenade, strength),
            fuse: if grenade {
                crate::weapons::throw_fuse(charge)
            } else {
                0
            },
            grenade,
            from_player: true,
        })
    }

    /// Does the ped hold a weapon in its hands?
    ///
    /// `Ped::GetWeaponFromPed_46F110` sets the flag `bNoWeapon` when the
    /// player has no weapon in the hands - only then the ped punches
    /// (`Char::CheckCollisionsAndUpdateAnim_54DD70`).
    pub fn has_weapon(&self) -> bool {
        self.weapons.current().is_some()
    }
}
