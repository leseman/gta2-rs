//! The player character: movement, animation and the physics helpers.
//!
//! `Player` mirrors the engine's `Player` struct (position, angle, health,
//! the jump and fall state machines).  The free functions in this module are
//! the movement helpers shared with the pedestrian code.

use super::combat::Throw;
use super::mesh::{angle_difference, draw_flat_sprite};
use super::peds::{
    angle_between, cars_block_move_index, ped_blocks_move_index, ped_repulsion_angle,
    set_ped_repulsion, Ped, PED_HALF_SIZE,
};
use super::powerups::{PowerUp, PowerUps};
use super::traffic::ParkedCarSprite;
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

/// The player's forward speed in tiles per second.
///
/// The player's ped is moved by `Char::state_0_54DDF0`, which ramps
/// `Char::field_38_velocity` up to `field_3C_run_or_jump_speed` =
/// `gRunOrJumpSpeed_6FD7D0` = `Fix16(4) * Fix16(1/64)`, i.e. 4/64 of a tile
/// per logic tick: 1.875 tiles/s at 30 Hz.  The same constant drives the
/// jump - `Char::DoJump_5454D0` sets the very same velocity.
pub(super) const PLAYER_WALK_SPEED: f32 = (4.0 / 64.0) / GAME_TICK;

/// Acceleration of the walking speed, in tiles per second squared.
///
/// `Char::state_0_54DDF0` raises the velocity by `kFpOne256th_6FD99C`
/// (1/256 of a tile) per logic tick.  The velocity itself is a distance per
/// tick, so the per-second acceleration is 1/256 tile per tick per tick,
/// i.e. 1/256 / tick^2: the ped needs 16 ticks (0.53 s) to reach the full
/// walking speed.
pub(super) const PLAYER_SPEED_ACCEL: f32 = (1.0 / 256.0) / (GAME_TICK * GAME_TICK);

/// Maximum turn rate in degrees per second.
///
/// `Player::HandleControls_5668D0` clamps `field_8_turn_speed` to
/// `kMaxTurnSpeed_6FE700` = 48 `Ang16` per logic tick.  `Ang16` counts 1440
/// units per full circle, so 48 `Ang16` are 12 degrees per tick.
pub(super) const PLAYER_TURN_SPEED: f32 = 48.0 * 0.25 / GAME_TICK;

/// How fast the mouse steering turns towards the pointer, in degrees per
/// second and degree of angle.
///
/// The wanted turn speed is the missing angle times this factor, limited by
/// [`PLAYER_TURN_SPEED`]: a 90 degree error turns at the engine's maximum
/// rate.
pub(super) const PLAYER_AIM_GAIN: f32 = 4.0;

/// The angle the mouse steering ignores, in degrees.
///
/// A dead zone keeps a jittery mouse from making the sprite twitch.
pub(super) const PLAYER_AIM_DEAD_ZONE: f32 = 0.5;

/// Ticks a jump animation frame is shown (`field_71_frame_delay` = 2).
pub(super) const JUMP_FRAME_DELAY: u32 = 2;

/// Ticks the apex jump frame is shown (`field_71_frame_delay` = 3 there).
pub(super) const JUMP_APEX_DELAY: u32 = 3;

/// Scale step of the jump animation (`kFpPoint03_6FD9A8` = 0.03).
pub(super) const JUMP_SCALE_STEP: f32 = 0.03;

/// Sprite scale counter at the top of the jump (`field_54_jump_scale_counter`).
pub(super) const JUMP_SCALE_PEAK: u32 = 12;

/// The counter at which the engine stops scaling the sprite down again.
pub(super) const JUMP_SCALE_END: u32 = 24;

/// The speed above which the ped runs instead of walking, in tiles per
/// second.
///
/// `k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per logic tick;
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` picks
/// `Char_Anim_state::Running_1` above it and `Char_Anim_state::Walking_0`
/// below it.
pub(super) const PLAYER_RUN_SPEED: f32 = (1.0 / 32.0) / GAME_TICK;

/// How far one sideways step goes, in tiles.
///
/// The step is a rebuild extension (the notes §25): the original game has
/// no such move.  A quarter of a tile is about the width of the ped.
pub(super) const PLAYER_STRAFE_STEP: f32 = 0.25;

/// How fast the ped side-steps, in tiles per second.
///
/// The engine's walking speed is the threshold between
/// `Char_Anim_state::Walking_0` and `Char_Anim_state::Running_1`
/// (`k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick), so the
/// ped plays its *walk* animation while it steps.
pub(super) const PLAYER_STRAFE_SPEED: f32 = PLAYER_RUN_SPEED;

/// The maximum health and armour of a ped.
pub(super) const MAX_HEALTH: u32 = 100;

/// The maximum score (money) the player can have: $9,999,999.
///
/// The original game shows the money in the HUD (`Hud_PlayerStats::DrawMoney`);
/// the rebuild caps it here, so that neither the cheats nor the pickups can
/// push it past the maximum.
pub const MAX_SCORE: u32 = 9_999_999;

/// Ticks a standing animation frame is shown (the engine's timer > 8).
pub(super) const STANDING_FRAME_DELAY: u32 = 8;

/// Ticks a walking animation frame is shown (the engine's timer > 2).
pub(super) const WALK_FRAME_DELAY: u32 = 2;

/// Ticks a running animation frame is shown (the engine's timer > 1).
pub(super) const RUN_FRAME_DELAY: u32 = 1;

/// The number of frames in the standing animation.
pub(super) const STANDING_FRAMES: u8 = 4;

/// The number of frames in the walking animation.
pub(super) const WALK_FRAMES: u8 = 6;

/// Every which frame a footstep is taken (two steps per cycle: on the
/// frames 0 and 3 of a six frame walk or run).
pub(super) const FOOTSTEP_EVERY_FRAMES: u8 = 3;

/// The number of frames in the running animation.
pub(super) const RUN_FRAMES: u8 = 6;

/// Ticks a punch frame is shown (the engine's timer > 2).
pub(super) const PUNCH_FRAME_DELAY: u32 = 2;

/// The number of frames in the punch animation.
pub(super) const PUNCH_FRAMES: u8 = 8;

/// The frame the punch animation ends on when the attack stops.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` only leaves
/// `Char_Anim_state::Punching_4` when `field_68_animation_frame` is 6.
pub(super) const PUNCH_END_FRAME: u8 = 6;

/// The frame a punch lands on.
///
/// A punch checks who is hit on the rising edge of the attack button;
/// while the button is held, every punch of a repeated punching
/// animation checks again.  Which frame the original contacts on has
/// to be checked; the rebuild picks the middle of the animation.
pub(super) const PUNCH_CONTACT_FRAME: u8 = 3;

/// The frame the jump animation ends on (`field_68_animation_frame` = 8).
///
/// The engine's `case 8` of the `Jumping_5` switch is the landing: it puts
/// the ped back into `Char_B4_state` 1 and shows the landing sprite.
pub(super) const JUMP_LANDING_FRAME: u8 = 8;

/// How long the jump may be extended when the landing spot is blocked.
///
/// The jump flies on until it finds an open spot; this limit makes sure
/// that a ped that cannot move (a wall in front of it) does not jump for
/// ever.
pub(super) const JUMP_MAX_EXTEND: u32 = 60; // 2 seconds at 30 Hz

/// The number of fall animation frames (`Char_Anim_state::Normal_Fall_11`).
///
/// The engine's fall runs from frame 0 to 16; frames 14 to 16 are the
/// "lethal fall" art, which the engine switches to when the ped is still
/// falling after 14 ticks.
pub(super) const FALL_LAST_FRAME: u8 = 16;

/// Ticks a fall animation frame is shown (`field_71_frame_delay` = 1).
pub(super) const FALL_FRAME_DELAY: u32 = 1;

/// How much the vertical speed grows per logic tick while falling.
///
/// `kFpPoint01_6FD9A0` (1/100 of a tile) - the engine's fall acceleration.
pub(super) const FALL_Z_ACCEL: f32 = 0.01;

/// The maximum vertical speed while falling, in tiles per logic tick.
///
/// `kFpPoint1_6FD824` (a tenth of a tile).
pub(super) const FALL_Z_SPEED_MAX: f32 = 0.1;

/// How close to the ground the ped has to be to land, in tiles.
///
/// The engine lands the ped when its height is within
/// `kFP16Eighth_6FDB04` (an eighth) above the ground.
pub(super) const FALL_LANDING_HEIGHT: f32 = 0.125;

/// The drop of a fall that does no damage, in tiles.
///
/// A step down and the jump are free: the jump is about a tile high, so
/// the jump and the kerbs never hurt.  The engine's own numbers for the
/// fall damage are not known (the fall animation has the frames 10 to 13
/// for the "took damage" art and the frames 14 to 16 for the "lethal
/// fall" art, but the damage itself is not in the notes), so the rebuild
/// picks its own values here.
pub(super) const FALL_SAFE_HEIGHT: f32 = 1.0;

/// The damage of a fall per tile over [`FALL_SAFE_HEIGHT`].
///
/// The lowest ground of a map is the street on the level 1 (the level 0 is
/// the sea, see the notes §28.6) and the highest is the roof on the level
/// 6, so the biggest fall of a map is five tiles - and it is fatal: the
/// damage reaches the maximum health of 100.
pub(super) const FALL_DAMAGE_PER_TILE: u32 = 25;

/// The damage of a fall of the given height.
///
/// The height is the drop in tiles - the distance between the place the
/// ped fell from and the place they land on.
pub(super) fn fall_damage(height: f32) -> u32 {
    if height <= FALL_SAFE_HEIGHT {
        return 0;
    }
    ((height - FALL_SAFE_HEIGHT) * FALL_DAMAGE_PER_TILE as f32).round() as u32
}

/// The sprite scale for a jump animation counter.
///
/// The counter climbs while the ped rises and falls back on the way down.
/// GTA2 draws the ped flat on the ground, so this fake scale is what makes
/// the jump readable.
///
/// `Char::UpdateAnimState_546360` applies no scale at all once the counter
/// reaches 24, which leaves the ped at the size of counter 23.
pub(super) fn jump_scale(counter: u32) -> f32 {
    if counter < JUMP_SCALE_PEAK {
        1.0 + JUMP_SCALE_STEP * counter as f32
    } else {
        1.0 + JUMP_SCALE_STEP * (25 - counter.min(JUMP_SCALE_END - 1)) as f32
    }
}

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
}

/// One sprite frame of the player together with its uploaded texture.
pub(super) struct PlayerFrame {
    pub(super) sprite: StySprite,
    pub(super) texture: Option<egui::TextureHandle>,
    /// The grey texture of the invisible player.
    ///
    /// The invisible player is drawn grey (the notes §28.9), so the frame
    /// needs a second texture: the one of the ordinary player and the grey
    /// one of the invisible player.
    pub(super) grey_texture: Option<egui::TextureHandle>,
}

impl PlayerFrame {
    pub(super) fn new(sprite: StySprite) -> Self {
        Self {
            sprite,
            texture: None,
            grey_texture: None,
        }
    }
}

/// The grey pixels of a sprite: the invisible player is drawn grey.
///
/// The pixels keep their transparency and get the grey of their own
/// brightness, so the player looks like a grey silhouette.  The alpha of
/// the sprite is not touched: the shape of the player stays the same.
pub(super) fn grey_pixels(sprite: &StySprite) -> Vec<u8> {
    let mut pixels = sprite.pixels.clone();
    for pixel in pixels.chunks_exact_mut(4) {
        // The brightness of the pixel (the luma of the colour).
        let grey = (pixel[0] as u32 * 299 + pixel[1] as u32 * 587 + pixel[2] as u32 * 114) / 1000;
        pixel[0] = grey as u8;
        pixel[1] = grey as u8;
        pixel[2] = grey as u8;
    }
    pixels
}

/// The player's animation state (`Char::field_6C_animation_state`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum PlayerAnim {
    /// `Char_Anim_state::Standing_2` - the idle animation.
    Standing(FrameAnim),
    /// `Char_Anim_state::Walking_0`.
    Walking(FrameAnim),
    /// `Char_Anim_state::Running_1`.
    Running(FrameAnim),
    /// `Char_Anim_state::Punching_4`.
    Punching(FrameAnim),
    /// `Char_Anim_state::Jumping_5`.
    Jumping(JumpAnim),
    /// `Char_Anim_state::Normal_Fall_11`.
    Falling(FallAnim),
}

/// The frame counter of the simple animations (standing, walking, running).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FrameAnim {
    /// The animation frame (`field_68_animation_frame`).
    pub(super) frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    pub(super) timer: u32,
}

impl FrameAnim {
    pub(super) fn new() -> Self {
        Self { frame: 0, timer: 0 }
    }

    /// Advance the frame counter by one logic tick; returns `true` when
    /// the frame changed.
    ///
    /// The engine's animation cases advance the frame when the frame timer
    /// is past the state's delay, and wrap the frame at the state's frame
    /// count.
    pub(super) fn tick(&mut self, delay: u32, frames: u8) -> bool {
        self.timer += 1;
        if self.timer > delay {
            self.timer = 0;
            self.frame = (self.frame + 1) % frames;
            return true;
        }
        false
    }
}

/// The jump animation's per-tick bookkeeping.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct JumpAnim {
    /// The animation frame (`field_68_animation_frame`).
    pub(super) frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    pub(super) timer: u32,
    /// The sprite scale counter (`field_54_jump_scale_counter`).
    pub(super) scale_counter: u32,
    /// The scale applied on the previous tick.
    pub(super) scale: f32,
    /// Ticks the landing has been deferred.
    ///
    /// The jump is extended when it would come down on a blocked spot, so
    /// the player keeps flying until it reaches an open one (see the
    /// notes, §36).
    pub(super) extend: u32,
}

/// The fall animation's per-tick bookkeeping.
///
/// The engine's `Char_Anim_state::Normal_Fall_11` has a frame delay of 1
/// (so every frame is shown for two ticks) and runs from frame 0 to 16.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FallAnim {
    /// The animation frame (`field_68_animation_frame`).
    pub(super) frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    pub(super) timer: u32,
}

/// What the renderer draws for the player right now.
#[derive(Debug, Clone, Copy)]
pub(super) enum PlayerDraw {
    /// A standing frame.
    Standing {
        /// Index into the standing frame list.
        frame: usize,
    },
    /// A walking frame.
    Walk {
        /// Index into the walking frame list.
        frame: usize,
    },
    /// A running frame.
    Run {
        /// Index into the running frame list.
        frame: usize,
    },
    /// A jump frame and the scale the engine applies to it.
    Jump {
        /// Index into the jump frame list.
        frame: usize,
        /// Scale factor for the drawn quad.
        scale: f32,
    },
    /// A fall frame.
    Fall {
        /// Index into the fall frame list.
        frame: usize,
    },
    /// A walking frame of a ped with a weapon.
    WalkWeapon {
        /// Index into the walking frame list.
        frame: usize,
    },
    /// A running frame of a ped with a weapon.
    RunWeapon {
        /// Index into the running frame list.
        frame: usize,
    },
    /// The frame of a ped that shoots.
    Fire {
        /// Index into the fire frame list.
        frame: usize,
    },
    /// A punch frame of a standing ped.
    Punch {
        /// Index into the punch frame list.
        frame: usize,
    },
    /// A punch frame of a moving ped.
    PunchMove {
        /// Index into the moving punch frame list.
        frame: usize,
    },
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
    /// The state of the left and right buttons in the last frame, so the
    /// rising edge - the start of a step - can be found.
    pub(super) strafe_held: (bool, bool),
    /// Whether the ped is inside a car (`ped_ocupation_enum::driving`).
    pub(super) in_car: bool,
    /// The index of the parked car the ped is inside (`None` when not in a car).
    pub(super) car_index: Option<usize>,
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
}

/// The pickups the player can collect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pickup {
    /// The health pickup (`health_powerup_230`).
    Health,
    /// The armour pickup (`armor_powerup_231`).
    Armour,
    /// A weapon pickup (the models 200 to 227).
    ///
    /// The weapon type is the model minus 200 and the ammo is the number of
    /// clips the pickup gives (`Ped::HandlePickupCollision_45DE80`).
    Weapon {
        /// The kind of the weapon.
        kind: crate::weapons::WeaponType,
        /// The number of clips the pickup gives.
        clips: u8,
    },
    /// A power-up (the models 228 to 240).
    ///
    /// The power-up lasts for a while and wears off; the death takes it
    /// away (the notes §28.9).
    PowerUp(PowerUp),
}

/// A sideways step (rebuild extension, the notes §25).
///
/// The left and right buttons make the ped step to the side of its
/// facing.  A press always covers a full step, even when the button is
/// released right away; holding it keeps the ped side-stepping.
#[derive(Debug, Clone, Copy)]
pub(super) struct StepState {
    /// The direction of the step.
    pub(super) direction: (f32, f32),
    /// The distance the step still has to cover, in tiles.
    pub(super) remaining: f32,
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

impl Player {
    pub fn new(x: f32, y: f32, z: f32, angle: f32, sprites: PlayerSprites) -> Self {
        Self {
            x,
            y,
            z,
            angle,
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
            anim: PlayerAnim::Standing(FrameAnim::new()),
            draw: PlayerDraw::Standing { frame: 0 },
            step: None,
            strafe_held: (false, false),
            attacking: false,
            health: MAX_HEALTH,
            armour: 0,
            steps_taken: 0,
            score: 0,
            powerups: PowerUps::new(),
            respawn_invulnerability: 0.0,
            weapons: crate::weapons::PlayerWeapons::new(),
            throw_charge: 0,
            attack_edge: false,
            attack_held: false,
            speed: 0.0,
            turn_speed: 0.0,
            fall: None,
            fall_start_z: 0.0,
            in_car: false,
            car_index: None,
        }
    }

    pub fn position(&self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }

    /// True while the ped is airborne.
    pub fn is_jumping(&self) -> bool {
        matches!(self.anim, PlayerAnim::Jumping(_))
    }

    /// Start the jump animation (`Char::DoJump_5454D0`).
    ///
    /// The engine only starts a jump from the ground; a second press while
    /// airborne is ignored (`Player::DoPedControlInputs_566C80`).
    pub(super) fn start_jump(&mut self) {
        if self.is_jumping() || self.is_falling() {
            return;
        }
        self.anim = PlayerAnim::Jumping(JumpAnim {
            frame: 0,
            timer: 0,
            scale_counter: 0,
            scale: 1.0,
            extend: 0,
        });
    }

    /// Advance the animation by one engine logic tick.
    ///
    /// Mirrors the `Char_Anim_state::Jumping_5` case of
    /// `Char::UpdateAnimState_546360`:
    ///
    /// * the frame timer is bumped first (the engine does that at the top
    ///   of `UpdateAnimState_546360`);
    /// * frame 8 is the landing: the ped goes back to
    ///   `Char_Anim_state::Standing_2` and shows the landing sprite
    ///   (`baseId + 23`) for a single tick, at the scale of the tick
    ///   before it;
    /// * the current frame's case then runs — frame 0 resets the scale
    ///   counter, frame 5 pins it to the apex value and lengthens the
    ///   frame delay to 3 ticks;
    /// * the scale counter is incremented and the scale computed from it
    ///   (`Sprite::ApplyScaleToDimensions_59E4C0`);
    /// * the sprite id for the tick is the frame *before* the counter
    ///   advances, so the last tick of a frame still shows the old art;
    /// * the frame counter advances once the frame timer passes the
    ///   frame delay, i.e. a frame is shown for `delay + 1` ticks.
    ///
    /// `can_land` is false when the spot the ped would come down on is
    /// blocked: the jump is then extended and the ped keeps flying until
    /// it reaches an open spot (a rebuild extension, see the notes §36).
    pub(super) fn tick_anim(&mut self, can_land: bool) {
        // `Char::UpdateAnimState_546360`: the throwable weapons use the
        // punch animation - the throw - when the attack button goes down.
        if self.attack_edge && self.has_throwable() {
            self.anim = PlayerAnim::Punching(FrameAnim::new());
        }
        // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the animation follows
        // the velocity - running when it is above
        // `k_CollisionRepulsionSpeed_6FD7BC` (1/32 of a tile per tick),
        // walking when it is slower and standing when the ped is still.
        // The jump and the fall own their animation.
        match self.anim {
            PlayerAnim::Jumping(_) | PlayerAnim::Falling(_) => {}
            // Running, walking or standing - the state follows the
            // velocity.  The engine shares its frame counter between the
            // states, so the animation continues where it left off.
            // `Char::CheckCollisionsAndUpdateAnim_54DD70`: an attack
            // without a weapon makes the ped punch
            // (`Char_Anim_state::Punching_4`).  The punch animation plays
            // out even when the button is released - the engine only
            // leaves the state when the frame reaches 6.
            PlayerAnim::Punching(anim) => {
                // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the punch
                // animation ends at frame 6 - and a ped that holds a weapon
                // shoots instead of punching.
                if anim.frame >= PUNCH_END_FRAME && (!self.attacking || self.has_weapon()) {
                    self.anim = if self.speed > 0.0 {
                        PlayerAnim::Walking(FrameAnim::new())
                    } else {
                        PlayerAnim::Standing(FrameAnim::new())
                    };
                }
            }
            PlayerAnim::Standing(anim) => {
                self.anim = if self.attacking && !self.has_weapon() {
                    PlayerAnim::Punching(FrameAnim::new())
                } else if self.speed > PLAYER_RUN_SPEED {
                    PlayerAnim::Running(FrameAnim::new())
                } else if self.speed > 0.0 {
                    PlayerAnim::Walking(FrameAnim::new())
                } else {
                    PlayerAnim::Standing(anim)
                };
            }
            PlayerAnim::Walking(anim) => {
                self.anim = if self.attacking && !self.has_weapon() {
                    PlayerAnim::Punching(FrameAnim::new())
                } else if self.speed > PLAYER_RUN_SPEED {
                    PlayerAnim::Running(FrameAnim::new())
                } else if self.speed > 0.0 {
                    PlayerAnim::Walking(anim)
                } else {
                    PlayerAnim::Standing(FrameAnim::new())
                };
            }
            PlayerAnim::Running(anim) => {
                self.anim = if self.attacking && !self.has_weapon() {
                    PlayerAnim::Punching(FrameAnim::new())
                } else if self.speed > PLAYER_RUN_SPEED {
                    PlayerAnim::Running(anim)
                } else if self.speed > 0.0 {
                    PlayerAnim::Walking(FrameAnim::new())
                } else {
                    PlayerAnim::Standing(FrameAnim::new())
                };
            }
        }

        match self.anim {
            PlayerAnim::Standing(mut anim) => {
                anim.tick(STANDING_FRAME_DELAY, STANDING_FRAMES);
                self.anim = PlayerAnim::Standing(anim);
                let frame = anim.frame as usize;
                // `Char_Anim_state::Standing_2`: a ped that attacks with a
                // weapon shows the shooting frame (`baseId + 139`).
                self.draw = if self.attacking && self.has_weapon() {
                    match self.fire.first() {
                        Some(_) => PlayerDraw::Fire { frame: 0 },
                        None => PlayerDraw::Standing { frame: 0 },
                    }
                } else {
                    match self.standing.get(frame) {
                        Some(_) => PlayerDraw::Standing { frame },
                        None => PlayerDraw::Standing { frame: 0 },
                    }
                };
            }
            PlayerAnim::Walking(mut anim) => {
                let frame_advanced = anim.tick(WALK_FRAME_DELAY, WALK_FRAMES);
                if frame_advanced
                    && anim.frame.is_multiple_of(FOOTSTEP_EVERY_FRAMES)
                    && self.speed > 0.0
                {
                    // A foot is on the ground.
                    self.steps_taken = self.steps_taken.wrapping_add(1);
                }
                self.anim = PlayerAnim::Walking(anim);
                let frame = anim.frame as usize;
                // `Char::UpdateAnimState_546360`: a ped that holds a weapon
                // walks with the frames at `baseId + 37`.
                self.draw = if self.has_weapon() {
                    match self.walk_weapon.get(frame) {
                        Some(_) => PlayerDraw::WalkWeapon { frame },
                        None => PlayerDraw::WalkWeapon { frame: 0 },
                    }
                } else {
                    match self.walk.get(frame) {
                        Some(_) => PlayerDraw::Walk { frame },
                        None => PlayerDraw::Walk { frame: 0 },
                    }
                };
            }
            PlayerAnim::Running(mut anim) => {
                let frame_advanced = anim.tick(RUN_FRAME_DELAY, RUN_FRAMES);
                if frame_advanced
                    && anim.frame.is_multiple_of(FOOTSTEP_EVERY_FRAMES)
                    && self.speed > 0.0
                {
                    // A foot is on the ground.
                    self.steps_taken = self.steps_taken.wrapping_add(1);
                }
                self.anim = PlayerAnim::Running(anim);
                let frame = anim.frame as usize;
                // The running frames with a weapon are eight higher.
                self.draw = if self.has_weapon() {
                    match self.run_weapon.get(frame) {
                        Some(_) => PlayerDraw::RunWeapon { frame },
                        None => PlayerDraw::RunWeapon { frame: 0 },
                    }
                } else {
                    match self.run.get(frame) {
                        Some(_) => PlayerDraw::Run { frame },
                        None => PlayerDraw::Run { frame: 0 },
                    }
                };
            }
            PlayerAnim::Punching(mut anim) => {
                anim.tick(PUNCH_FRAME_DELAY, PUNCH_FRAMES);
                self.anim = PlayerAnim::Punching(anim);
                let frame = anim.frame as usize;
                // The engine shows one sprite set while the ped stands
                // still and another one while it moves.
                if self.speed > 0.0 {
                    self.draw = match self.punch_move.get(frame) {
                        Some(_) => PlayerDraw::PunchMove { frame },
                        None => PlayerDraw::PunchMove { frame: 0 },
                    };
                } else {
                    self.draw = match self.punch.get(frame) {
                        Some(_) => PlayerDraw::Punch { frame },
                        None => PlayerDraw::Punch { frame: 0 },
                    };
                }
            }
            PlayerAnim::Jumping(mut jump) => {
                jump.timer += 1;
                if jump.frame >= JUMP_LANDING_FRAME {
                    if !can_land && jump.extend < JUMP_MAX_EXTEND {
                        // The jump is extended: the ped keeps flying over
                        // the blocked spot until it finds an open one.
                        jump.extend += 1;
                        jump.timer = 0;
                        self.anim = PlayerAnim::Jumping(jump);
                        return;
                    }
                    // The landing. The engine's sprite id (`baseId + 23`)
                    // is the same art as the last jump frame, so the
                    // scale of the previous tick is kept.
                    self.draw = match self.jump.len().checked_sub(1) {
                        Some(frame) => PlayerDraw::Jump {
                            frame,
                            scale: jump.scale,
                        },
                        None => PlayerDraw::Standing { frame: 0 },
                    };
                    self.anim = PlayerAnim::Standing(FrameAnim::new());
                    return;
                }
                // The frame delay of the *current* frame
                // (`field_71_frame_delay`): 2 ticks for the player, 3 on
                // the apex frame.
                let delay = match jump.frame {
                    0 => {
                        jump.scale_counter = 0;
                        JUMP_FRAME_DELAY
                    }
                    5 => {
                        jump.scale_counter = JUMP_SCALE_PEAK;
                        JUMP_APEX_DELAY
                    }
                    _ => JUMP_FRAME_DELAY,
                };
                jump.scale_counter += 1;
                let scale = jump_scale(jump.scale_counter);
                jump.scale = scale;
                // The engine picks the sprite id before the frame counter
                // advances, so the last tick of a frame still shows the
                // old art.
                let frame = jump.frame as usize;
                self.draw = match self.jump.get(frame) {
                    Some(_) => PlayerDraw::Jump { frame, scale },
                    None => PlayerDraw::Standing { frame: 0 },
                };
                if jump.timer > delay {
                    jump.timer = 0;
                    jump.frame += 1;
                }
                self.anim = PlayerAnim::Jumping(jump);
            }
            PlayerAnim::Falling(mut fall) => {
                // `Char_Anim_state::Normal_Fall_11`: the frame delay is 1
                // (every frame is shown for two ticks) and the sprite is
                // `baseId + 81 + frame`.
                fall.timer += 1;
                let frame = fall.frame as usize;
                self.draw = match self.fall_frames.get(frame) {
                    Some(_) => PlayerDraw::Fall { frame },
                    None => PlayerDraw::Standing { frame: 0 },
                };
                if fall.timer > FALL_FRAME_DELAY {
                    fall.timer = 0;
                    if fall.frame < FALL_LAST_FRAME {
                        fall.frame += 1;
                    }
                }
                self.anim = PlayerAnim::Falling(fall);
            }
        }
    }

    /// True while the ped is falling.
    pub fn is_falling(&self) -> bool {
        self.fall.is_some()
    }

    /// Start falling (`Char::state_0_54DDF0`).
    ///
    /// The engine switches to `Char_Anim_state::Normal_Fall_11` and keeps
    /// the horizontal speed the ped was walking with.
    pub(super) fn start_fall(&mut self, direction: (f32, f32)) {
        if self.is_falling() {
            return;
        }
        self.anim = PlayerAnim::Falling(FallAnim { frame: 0, timer: 0 });
        // The height the ped fell from: the damage of the fall depends on
        // the drop to the ground it lands on.
        self.fall_start_z = self.z;
        self.fall = Some(FallState {
            z_speed: 0.0,
            // The engine's velocities are distances per logic tick, so the
            // walking speed (tiles per second) is scaled down.
            speed: self.speed * GAME_TICK,
            direction,
        });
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

    /// The ped's health (0..=100).
    pub fn health(&self) -> u32 {
        self.health
    }

    /// The ped's armour (0..=100).
    pub fn armour(&self) -> u32 {
        self.armour
    }

    /// The player's money.
    pub fn score(&self) -> u32 {
        self.score
    }

    /// Heal the ped; the health never exceeds [`MAX_HEALTH`].
    pub fn add_health(&mut self, amount: u32) {
        self.health = (self.health + amount).min(MAX_HEALTH);
    }

    /// Give the ped armour; it never exceeds [`MAX_HEALTH`].
    pub fn add_armour(&mut self, amount: u32) {
        self.armour = (self.armour + amount).min(MAX_HEALTH);
    }

    /// Damage the ped.
    ///
    /// The armour absorbs the damage first (like in GTA San Andreas), then
    /// the health takes the rest.  `Ped::TakeDamage` in the original only
    /// knows the health.
    ///
    /// The invulnerability power-up makes the player immune: the damage
    /// does nothing at all.  The same is true for the grace period after
    /// the respawn (the notes §28.10).
    pub fn take_damage(&mut self, damage: u32) {
        if self.is_invulnerable() {
            return;
        }
        let absorbed = damage.min(self.armour);
        self.armour -= absorbed;
        self.health = self.health.saturating_sub(damage - absorbed);
    }

    /// Is the player protected from the attacks of the world?
    ///
    /// The player is protected while the invulnerability power-up lasts and
    /// for the short grace period after they come back from the hospital
    /// (`RESPAWN_INVINCIBILITY`).
    pub fn is_invulnerable(&self) -> bool {
        self.respawn_invulnerability > 0.0 || self.powerups.is_active(PowerUp::Invulnerability)
    }

    /// Is the player invisible?
    ///
    /// The invisibility power-up makes the player invisible: the peds of the
    /// world do not notice them (the notes §28.9).  The rebuild has no
    /// hostile peds yet, so only the look of the player changes: the sprite
    /// is drawn grey.
    pub fn is_invisible(&self) -> bool {
        self.powerups.is_active(PowerUp::Invisibility)
    }

    /// The seconds the grace period after the respawn has left.
    pub fn respawn_invulnerability(&self) -> f32 {
        self.respawn_invulnerability
    }

    /// Count the grace period down.
    pub(super) fn tick_respawn_invulnerability(&mut self, seconds: f32) {
        self.respawn_invulnerability = (self.respawn_invulnerability - seconds).max(0.0);
    }

    /// Is the ped dead?
    ///
    /// The ped dies when its health reaches zero (`Ped::TakeDamage_45CE50`).
    /// A dead player is taken to the hospital and comes back to life there.
    pub fn is_dead(&self) -> bool {
        self.health == 0
    }

    /// The damage of a fall.
    ///
    /// The armour does not help against a fall (the notes §28.5): the
    /// damage goes to the health.  The invulnerability power-up does help:
    /// the health of the player does not change at all while it lasts.
    pub(super) fn take_fall_damage(&mut self, damage: u32) {
        if self.powerups.is_active(PowerUp::Invulnerability) {
            return;
        }
        self.health = self.health.saturating_sub(damage);
    }

    /// The ped dies.
    ///
    /// The health goes to zero - the death is like any other death, so the
    /// player is taken to the hospital and comes back to life there.
    ///
    /// A protected player does not die: the invulnerability power-up and
    /// the grace period after the respawn save the player from the
    /// explosion of the car they are in (the notes §28.10).
    pub(super) fn kill(&mut self) {
        if self.is_invulnerable() {
            return;
        }
        self.health = 0;
    }

    /// The ped drowns.
    ///
    /// The water is an instant death: the health goes to zero.  The sea is
    /// not an attack, so it kills even the player that the grace period
    /// after the respawn protects (the notes §28.10).  The invulnerability
    /// power-up is stronger than the grace period: the health of the player
    /// does not change at all while it lasts.
    pub(super) fn drown(&mut self) {
        if self.powerups.is_active(PowerUp::Invulnerability) {
            return;
        }
        self.health = 0;
    }

    /// Bring the dead ped back to life at the given spot.
    ///
    /// The hospital puts the player back on their feet with a full health;
    /// the weapons are taken away, so the player comes back unarmed.  The
    /// armour and the power-ups are gone as well - in the original the
    /// armour is a power-up with a timer, so the accident takes it away
    /// (the notes §28.9).  The money stays: the player did not spend it.
    /// The power-ups that never wear off stay: they are given by a cheat
    /// code (the notes §33.5).
    ///
    /// The hospital gives the player a short grace period: for five
    /// seconds the attacks of the world do nothing (the notes §28.10).
    pub fn revive(&mut self, x: f32, y: f32, z: f32, angle: f32) {
        self.x = x;
        self.y = y;
        self.z = z;
        self.angle = angle;
        self.health = MAX_HEALTH;
        self.armour = 0;
        self.weapons.clear();
        self.powerups.clear();
        // The grace period after the respawn: the world is still dangerous
        // for a few seconds (the notes §28.10).
        self.respawn_invulnerability = RESPAWN_INVINCIBILITY;
        self.fall = None;
        self.step = None;
        self.anim = PlayerAnim::Standing(FrameAnim::new());
        self.draw = PlayerDraw::Standing { frame: 0 };
        self.speed = 0.0;
        self.turn_speed = 0.0;
        self.attacking = false;
        self.attack_edge = false;
        self.attack_held = false;
        self.strafe_held = (false, false);
        self.throw_charge = 0;
        // The player comes back on foot - the car is gone with the accident.
        self.set_in_car(false, None);
    }

    /// Add money.
    ///
    /// The money never goes past [`MAX_SCORE`].
    pub fn add_score(&mut self, score: u32) {
        self.score = self.score.saturating_add(score).min(MAX_SCORE);
    }

    /// Set the money.
    ///
    /// The money never goes past [`MAX_SCORE`].
    pub fn set_score(&mut self, score: u32) {
        self.score = score.min(MAX_SCORE);
    }

    /// Spend money; returns false when the player cannot afford it.
    ///
    /// The money never goes negative.
    pub fn spend_score(&mut self, score: u32) -> bool {
        if self.score < score {
            return false;
        }
        self.score -= score;
        true
    }

    /// The frame to draw and the scale the engine applies to it.
    pub(super) fn current_frame(&mut self) -> Option<(&mut PlayerFrame, f32)> {
        match self.draw {
            PlayerDraw::Standing { frame } => self.standing.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Walk { frame } => self.walk.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Run { frame } => self.run.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Jump { frame, scale } => self.jump.get_mut(frame).map(|f| (f, scale)),
            PlayerDraw::Fall { frame } => self.fall_frames.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::WalkWeapon { frame } => self.walk_weapon.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::RunWeapon { frame } => self.run_weapon.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Fire { frame } => self.fire.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Punch { frame } => self.punch.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::PunchMove { frame } => self.punch_move.get_mut(frame).map(|f| (f, 1.0)),
        }
    }

    /// The sprite the player is shown with right now.
    ///
    /// The bullets test their path against this sprite, so the collision
    /// and the drawing always use the same picture - the same way the
    /// pedestrians are hit (`MapRenderer::ped_sprite`).
    pub(super) fn current_sprite(&self) -> Option<&StySprite> {
        match self.draw {
            PlayerDraw::Standing { frame } => self.standing.get(frame).map(|f| &f.sprite),
            PlayerDraw::Walk { frame } => self.walk.get(frame).map(|f| &f.sprite),
            PlayerDraw::Run { frame } => self.run.get(frame).map(|f| &f.sprite),
            PlayerDraw::Jump { frame, .. } => self.jump.get(frame).map(|f| &f.sprite),
            PlayerDraw::Fall { frame } => self.fall_frames.get(frame).map(|f| &f.sprite),
            PlayerDraw::WalkWeapon { frame } => self.walk_weapon.get(frame).map(|f| &f.sprite),
            PlayerDraw::RunWeapon { frame } => self.run_weapon.get(frame).map(|f| &f.sprite),
            PlayerDraw::Fire { frame } => self.fire.get(frame).map(|f| &f.sprite),
            PlayerDraw::Punch { frame } => self.punch.get(frame).map(|f| &f.sprite),
            PlayerDraw::PunchMove { frame } => self.punch_move.get(frame).map(|f| &f.sprite),
        }
    }
}

/// Moves the player out of the parked car it landed on.
///
/// The jump ignores the parked cars, so the player can come down on top of
/// one.  The engine slides the ped along the obstacle it collided with
/// (`Char::ContinueMovementAfterCollision_54B8F0`); the rebuild moves the
/// player to the closest spot next to the car.
pub(super) fn push_player_out_of_car(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    peds: &[Ped],
    player: &mut Player,
) -> bool {
    let Some(car) = cars.iter().find(|car| {
        (player.x - car.x).abs() < car.half_w
            && (player.y - car.y).abs() < car.half_h
            && player.z >= car.z
            && player.z < car.z + 1.0
    }) else {
        return false;
    };
    // The closest way out of the box: the side the player is nearest to.
    let dx = (player.x - car.x) / car.half_w;
    let dy = (player.y - car.y) / car.half_h;
    let (mut nx, mut ny) = (player.x, player.y);
    if dx.abs() > dy.abs() {
        nx = if player.x >= car.x {
            car.x + car.half_w
        } else {
            car.x - car.half_w
        };
    } else {
        ny = if player.y >= car.y {
            car.y + car.half_h
        } else {
            car.y - car.half_h
        };
    }
    // A small margin, so the player is really outside the box.
    nx += if nx > player.x { 0.05 } else { -0.05 };
    ny += if ny > player.y { 0.05 } else { -0.05 };
    if map.wall_blocks_move(player.x, player.y, nx, ny, player.z) {
        return false;
    }
    if cars_block_move_index(cars, nx, ny, player.z).is_some() {
        return false;
    }
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    if ped_blocks_move_index(&positions, None, nx, ny, player.z).is_some() {
        return false;
    }
    player.x = nx;
    player.y = ny;
    true
}

/// Handles the player's landing.
///
/// `Char::HandlePedCollision_548BD0`: the ped that is in the way when the
/// player lands is pushed aside.  The rebuild pushes it to the side (see
/// [`ped_repulsion_angle`]), so the player's front is clear.
pub(super) fn land_player(
    map: &GmpMap,
    peds: &mut [Ped],
    cars: &[ParkedCarSprite],
    player: &mut Player,
) {
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    if let Some(index) = ped_blocks_move_index(&positions, None, player.x, player.y, player.z) {
        let (sin, cos) = player.angle.to_radians().sin_cos();
        let angle = ped_repulsion_angle(map, peds, index, (sin, cos), cars, (player.x, player.y));
        set_ped_repulsion(&mut peds[index], angle);
    }
    push_player_out_of_car(map, cars, peds, player);
}

/// Whether the player may occupy the destination at its current feet height.
///
/// Wall and diagonal checks come first, then the ground query: the
/// destination must have a walkable surface within the step-up limit.
///
/// `need_ground` is false for a jump: the engine's jump is a leap over
/// gaps, so the ped moves on even when there is nothing below it (and
/// falls afterwards if it does not reach the other side).
///
/// `cars` are the parked cars: a car blocks the way, like the walls do
/// (`Char::HandleGenericCollision_54A530` restores the position of a ped
/// that walks into a car).  The jump passes the cars, so it calls this
/// function with an empty list.
pub(super) fn can_move(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    from_x: f32,
    from_y: f32,
    to_x: f32,
    to_y: f32,
    z: f32,
    need_ground: bool,
) -> bool {
    if map.wall_blocks_move(from_x, from_y, to_x, to_y, z) {
        return false;
    }
    if cars_block_move_index(cars, to_x, to_y, z).is_some() {
        return false;
    }
    if !need_ground {
        return true;
    }
    // Check if there's ground at the target position within step-up range.
    // The original engine allows stepping up onto ground that is up to
    // MAX_STEP_UP above the current z.
    if let Some(target_z) = map.ground_z_near(to_x, to_y, z) {
        // Target ground is within step-down range (always allowed)
        // or within step-up range (MAX_STEP_UP above current z)
        return target_z <= z + crate::map::MAX_STEP_UP + 1e-4;
    }
    // No ground at target within step-up range
    false
}

/// Try a full move, then each axis on its own, so the player slides along a
/// wall instead of stopping dead when walking diagonally into it.
pub(super) fn try_move(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
) -> (f32, f32) {
    try_move_with_ground(map, cars, x, y, z, dx, dy, true)
}

/// [`try_move`] without the ground check (the jump).
#[allow(clippy::too_many_arguments)]
pub(super) fn try_move_with_ground(
    map: &GmpMap,
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    dx: f32,
    dy: f32,
    need_ground: bool,
) -> (f32, f32) {
    let clamp = |v: f32| v.clamp(0.0, 255.999);
    let nx = clamp(x + dx);
    let ny = clamp(y + dy);
    if can_move(map, cars, x, y, nx, ny, z, need_ground) {
        return (nx, ny);
    }
    if dx != 0.0 {
        let sx = clamp(x + dx);
        if can_move(map, cars, x, y, sx, y, z, need_ground) {
            return (sx, y);
        }
    }
    if dy != 0.0 {
        let sy = clamp(y + dy);
        if can_move(map, cars, x, y, x, sy, z, need_ground) {
            return (x, sy);
        }
    }
    (x, y)
}

/// Whether the ped has nothing to stand on and starts to fall.
///
/// `Char::state_0_54DDF0` looks at the block under the ped and 3/16 of a
/// tile ahead of it (in the direction it faces): when both are air the ped
/// is over a hole and falls.  The level checked is the one below the ped
/// when its height is integral, otherwise the one it is in (a ped on a
/// slope).
pub(super) fn falls_ahead(map: &GmpMap, x: f32, y: f32, z: f32, direction: (f32, f32)) -> bool {
    let level = if (z - z.floor()).abs() < 1e-4 {
        z.floor() as i32 - 1
    } else {
        z.floor() as i32
    };
    // The ground under the ped: without it the ped is over a hole.
    if map.has_ground_at(x.floor() as i32, y.floor() as i32, level) {
        return false;
    }
    // And 3/16 of a tile ahead of it, in the direction the ped walks.
    let ahead_x = (x + direction.0 * 3.0 / 16.0).floor() as i32;
    let ahead_y = (y + direction.1 * 3.0 / 16.0).floor() as i32;
    !map.has_ground_at(ahead_x, ahead_y, level)
}

/// One logic tick of the fall (`Char::state_8_5520A0`).
///
/// The ped keeps drifting forward with the speed it was walking with, its
/// vertical speed grows by 1/100 of a tile per tick (up to a tenth) and the
/// ped lands when it is within an eighth of a tile above the ground.
pub(super) fn fall_step(map: &GmpMap, cars: &[ParkedCarSprite], player: &mut Player) {
    let Some(fall) = player.fall else {
        return;
    };
    // The ped keeps drifting forward with the speed it was walking with.
    let nx = player.x + fall.direction.0 * fall.speed;
    let ny = player.y + fall.direction.1 * fall.speed;
    if !map.wall_blocks_move(player.x, player.y, nx, ny, player.z)
        && cars_block_move_index(cars, nx, ny, player.z).is_none()
    {
        player.x = nx;
        player.y = ny;
    }
    let ground_z = map.ground_z_below(player.x, player.y, player.z);
    if player.z < ground_z || player.z >= ground_z + FALL_LANDING_HEIGHT {
        // Still falling: speed up.
        let z_speed = (fall.z_speed + FALL_Z_ACCEL).min(FALL_Z_SPEED_MAX);
        player.z -= z_speed;
        player.fall = Some(FallState { z_speed, ..fall });
    } else {
        // Landed.
        player.z = ground_z;
        player.fall = None;
        player.anim = PlayerAnim::Standing(FrameAnim::new());
        player.draw = PlayerDraw::Standing { frame: 0 };
        // The fall hurts: the damage depends on the height of the drop.
        // The armour does not help against a fall (the notes §28.5).
        let drop = player.fall_start_z - ground_z;
        let damage = fall_damage(drop);
        if damage > 0 {
            player.take_fall_damage(damage);
        }
    }
}

impl MapRenderer {
    /// Collect the pickups the player walks over.
    ///
    /// `Ped::HandlePickupCollision_45DE80` gives the player the pickup's
    /// effect and removes the object.  The rebuild understands the health
    /// and the armour pickup; the weapons come with the weapon manager.
    pub(super) fn collect_pickups(&mut self) {
        /// How close the player has to be to pick something up, in tiles.
        const TOUCH_RANGE: f32 = 0.5;

        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py) = (player.x, player.y);
        let mut collected = Vec::new();
        for (index, object) in self.script_objects.iter().enumerate() {
            let dx = object.x - px;
            let dy = object.y - py;
            if dx * dx + dy * dy > TOUCH_RANGE * TOUCH_RANGE {
                continue;
            }
            match object.model {
                // `health_powerup_230`: the ped is healed.
                230 => collected.push((index, Pickup::Health)),
                // `armor_powerup_231`: the ped gets the armour.
                231 => collected.push((index, Pickup::Armour)),
                // The weapon pickups: the models 200 to 227
                // (`Ped::HandlePickupCollision_45DE80`).
                200..=227 => {
                    let Some(kind) =
                        crate::weapons::WeaponType::from_index((object.model - 200) as u8)
                    else {
                        continue;
                    };
                    collected.push((
                        index,
                        Pickup::Weapon {
                            kind,
                            clips: object.param,
                        },
                    ));
                }
                // The power-ups: the models 228 to 240.  The health (230)
                // and the armour (231) are the pools of the player and are
                // handled above; the rest are timers.
                _ => {
                    let Some(powerup) = PowerUp::from_model(object.model) else {
                        continue;
                    };
                    collected.push((index, Pickup::PowerUp(powerup)));
                }
            }
        }
        if collected.is_empty() {
            return;
        }
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let mut taken = Vec::new();
        for (index, pickup) in &collected {
            match pickup {
                Pickup::Health => player.add_health(MAX_HEALTH),
                Pickup::Armour => player.add_armour(MAX_HEALTH),
                Pickup::Weapon { kind, clips } => {
                    // `Ped::AddWeaponWithAmmo_45DD30`: the parameter 100
                    // means "the default amount of this weapon".
                    let clips = if *clips == crate::weapons::DEFAULT_AMMO_MARKER {
                        crate::weapons::DEFAULT_AMMO[kind.index() as usize]
                    } else {
                        *clips
                    };
                    // A weapon that is already full takes no ammo, so the
                    // pickup stays on the ground.
                    if !player.weapons.add_weapon_with_ammo(*kind, clips) {
                        continue;
                    }
                }
                // `Player::CollectPowerUp_564D60`: the power-up starts its
                // timer.
                Pickup::PowerUp(powerup) => {
                    player.powerups.start(*powerup, POWERUP_DURATION);
                }
            }
            taken.push(*index);
        }
        // The engine frees the object (`pPickUp->Dealloc_5291B0`).
        for index in taken.iter().rev() {
            self.script_objects.remove(*index);
        }
    }

    /// Apply the tank-style controls and keep the camera on the player.
    ///
    /// Forward/backward move along the facing direction, left/right rotate.
    /// The feet height is re-sampled from the map after moving, so the player
    /// follows slopes and kerbs like the engine's `FindGroundZForCoord`.
    ///
    /// Map collision is checked before the move is committed: a crossed cell
    /// boundary blocks when either adjacent face has the wall bit, diagonal
    /// walls are solid along their cut, and the destination ground may not be
    /// more than [`crate::map::MAX_STEP_UP`] above the player.  Each axis is
    /// tried separately so the player slides along walls instead of sticking.
    ///
    /// The walking speed follows `Char::state_0_54DDF0`: it ramps up by
    /// 1/256 of a tile per logic tick until it reaches
    /// `gRunOrJumpSpeed_6FD7D0` (4/64 of a tile per tick) and is cleared as
    /// soon as the move direction is zero.  The turn rate follows
    /// `Player::HandleControls_5668D0`: it ramps up to
    /// `kMaxTurnSpeed_6FE700` (12 degrees per logic tick) and is cleared when
    /// neither turn key is held.
    ///
    /// The jump button starts the jump animation (`Char::DoJump_5454D0`); it
    /// is ignored while the ped is already airborne.  The animation itself
    /// advances on the engine's 30 Hz logic tick, like the game's.
    /// Take the dead player to the hospital and bring them back to life.
    ///
    /// The player is taken to the restart zone (the hospital) nearest to the
    /// place where they died, comes back with a full health and without
    /// their weapons.  Returns true when the player was dead and has been
    /// brought back to life.
    ///
    /// The map without a restart zone is handled by bringing the player back
    /// to life where they are, so a death never leaves the player stuck.
    ///
    /// The accident costs the player eight hours of the day: the clock of
    /// the game jumps forward by eight hours (the notes §28.9).  The cars
    /// that were destroyed are back, too: the level's parked cars are there
    /// again.
    pub fn respawn_player(&mut self, gmp_map: &GmpMap) -> bool {
        let Some(player) = self.player.as_ref() else {
            return false;
        };
        if !player.is_dead() {
            return false;
        }
        // The car the player sat in is left behind.
        let car_index = player.car_index();
        let (x, y, angle) = (player.x, player.y, player.angle);
        let (x, y) = gmp_map.restart_point(x, y).unwrap_or((x, y));
        let z = gmp_map.ground_z(x, y).unwrap_or(0.0);
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        player.revive(x, y, z, angle);
        if let Some(index) = car_index {
            self.stop_car(index);
        }
        // The camera follows the player, so it has to jump to the hospital.
        self.camera.center_x = x;
        self.camera.center_y = y;
        // The hospital costs the player eight hours of the day.
        self.clock = (self.clock + DEATH_HOURS * 60.0).rem_euclid(24.0 * 60.0);
        // The cars that were destroyed are back (the notes §28.9).
        self.restore_destroyed_cars();
        true
    }

    pub fn update_player(&mut self, input: PlayerInput, gmp_map: &GmpMap, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);

        // A dead player is taken to the hospital and comes back to life
        // there, so the rest of the tick works with a living player again.
        self.respawn_player(gmp_map);

        // `Player::HandleControls_5668D0`: the attack button makes the ped
        // attack.  Without a weapon that is a punch
        // (`Char_Anim_state::Punching_4`); the engine only punches on the
        // ground - `Char::CheckCollisionsAndUpdateAnim_54DD70` is skipped
        // while the ped is jumping.
        //
        // The engine sets the flag before the ped is updated, so the punch
        // starts in the same tick.
        if let Some(player) = self.player.as_mut() {
            let attack = input.attack && !player.is_jumping() && !player.is_falling();
            // `Player::field_8D_attack_changed`: the rising edge of the
            // attack button.
            player.attack_edge = attack && !player.attack_held;
            player.attack_held = attack;
            player.attacking = attack;
            // `Player::SelectNextOrPrevWeapon_5649D0`: the weapon buttons
            // cycle through the weapons the player has ammo for.
            if input.next_weapon {
                player.weapons.select_next();
            } else if input.prev_weapon {
                player.weapons.select_previous();
            }
        }

        // The game logic runs at 30 Hz (`Game::GetFrameDurationMs_4B8BB0`).
        // The tile animations advance on that tick, like the engine's
        // `Game::UpdateGame_4B9410` does, and so does the jump animation.
        //
        // The jump ends on that tick as well, so the ped's state before and
        // after the world tick tells whether it just landed.
        let was_jumping = self.player.as_ref().is_some_and(Player::is_jumping);
        self.tick_world(gmp_map, dt, true);
        let landed = was_jumping && !self.player.as_ref().is_some_and(Player::is_jumping);

        let Some(player) = self.player.as_mut() else {
            return;
        };

        if landed {
            // The player came down on a ped or on a parked car: the ped is
            // pushed aside and the player is moved out of the car.
            land_player(gmp_map, &mut self.peds, &self.parked_cars, player);
        }

        if input.jump {
            player.start_jump();
        }

        // `Char::Attack_54DD70`: when unarmed, the attack is a punch.
        // The punch hits on the rising edge of the attack button and
        // damages peds within one tile in front of the player.  While
        // the button is held, every punch of the repeated punching
        // animation checks again (`PUNCH_CONTACT_FRAME`).
        let punch_trigger = if player.weapons.current().is_some() {
            false
        } else if player.attack_edge {
            true
        } else {
            match player.anim {
                PlayerAnim::Punching(anim) => player.attacking && anim.frame == PUNCH_CONTACT_FRAME,
                _ => false,
            }
        };
        if punch_trigger {
            // The punch reaches about one tile in front of the player.
            let (px, py) = (player.x, player.y);
            let mut hit_any = false;
            for ped in self.peds.iter_mut() {
                if ped.dead_timer > 0 {
                    continue;
                }
                if (ped.x - px).abs() < PED_HALF_SIZE + 0.1
                    && (ped.y - py).abs() < PED_HALF_SIZE + 0.1
                    && ped.z >= player.z - 0.5
                    && ped.z < player.z + 1.5
                {
                    ped.take_damage(25);
                    // Repulse the ped away from the player.
                    let angle = angle_between((player.x, player.y), (ped.x, ped.y));
                    set_ped_repulsion(ped, angle);
                    hit_any = true;
                }
            }
            if hit_any {
                // The sound of a punch that hits.
                self.weapon_sounds.push(WeaponSound::PunchHit);
            }
        }

        // The mouse steers the ped: the wanted turn speed is proportional
        // to the angle that is still missing and limited by the engine's
        // maximum turn rate (`kMaxTurnSpeed_6FE700`), so the sprite eases
        // into the direction of the pointer.
        //
        // The left and right buttons do not turn the ped any more - they
        // step it sideways (a rebuild extension, see the notes §25).
        match input.aim {
            Some(aim) => {
                let error = angle_difference(aim, player.angle);
                player.turn_speed = if error.abs() < PLAYER_AIM_DEAD_ZONE {
                    0.0
                } else {
                    (error * PLAYER_AIM_GAIN).clamp(-PLAYER_TURN_SPEED, PLAYER_TURN_SPEED)
                };
                player.angle += player.turn_speed * dt;
            }
            None => player.turn_speed = 0.0,
        }
        player.angle = player.angle.rem_euclid(360.0);

        // The left and right buttons make the ped step to the side of its
        // facing - a rebuild extension (the notes §25).
        //
        // A press always covers a full step, even when the button is
        // released right away; holding it keeps the ped side-stepping.
        let step_left = input.strafe_left && !player.strafe_held.0;
        let step_right = input.strafe_right && !player.strafe_held.1;
        player.strafe_held = (input.strafe_left, input.strafe_right);

        // The direction the ped walks in.
        //
        // Forward and backward are along the facing, the left and right
        // buttons 90° to the side of it.  Holding several buttons adds the
        // directions and normalises the result, so the eight directions
        // all move at the same speed - like the original game's eight-way
        // movement (`(sin, cos)` of the `Ang16`).
        let (sin, cos) = player.angle.to_radians().sin_cos();
        let (mut mx, mut my) = (0.0f32, 0.0f32);
        if input.forward {
            mx += sin;
            my += cos;
        }
        if input.backward {
            mx -= sin;
            my -= cos;
        }
        if input.strafe_left {
            // The left step is the facing plus 90°, the right step the
            // facing minus 90° (the `Ang16` grows counter-clockwise).
            mx += cos;
            my -= sin;
        }
        if input.strafe_right {
            mx -= cos;
            my += sin;
        }
        let mut moving = mx != 0.0 || my != 0.0;
        if moving {
            let length = (mx * mx + my * my).sqrt();
            mx /= length;
            my /= length;
        }

        // A press of the left or right button starts a step.
        if (step_left || step_right)
            && player.step.is_none()
            && !player.is_falling()
            && !player.is_jumping()
        {
            let direction = if step_left { (cos, -sin) } else { (-cos, sin) };
            player.step = Some(StepState {
                direction,
                remaining: PLAYER_STRAFE_STEP,
            });
        }
        // A step that is still running keeps the ped moving, even when the
        // button was released already.
        if !moving {
            if let Some(step) = player.step {
                mx = step.direction.0;
                my = step.direction.1;
                moving = true;
            }
        }

        // Collect ped positions before moving the player, so the collision
        // check does not borrow `self.peds` mutably and immutably at once.
        let ped_positions: Vec<(f32, f32, f32)> =
            self.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();

        // `Char::ManageZCoordAndSlopes_548590` follows the ground with the
        // feet; the engine does that during the movement, so the height is
        // up to date when the fall check looks at it.
        //
        // A drop of more than a step is not followed: walking off a ledge
        // is the fall's job, and a jump flies over the gap below it.
        if !player.is_falling() {
            if let Some(z) = gmp_map.ground_z_near(player.x, player.y, player.z) {
                // Follow ground within step-up/step-down range (MAX_STEP_UP = 0.5 tiles)
                let dz = z - player.z;
                if dz >= -crate::map::MAX_STEP_UP && dz <= crate::map::MAX_STEP_UP {
                    player.z = z;
                }
            }
        }

        if player.is_falling() {
            // The fall state owns the ped: it drifts forward and drops (on
            // the logic tick, see `fall_step`).
        } else if player.is_jumping() {
            // A jumping ped keeps moving along its facing at the jump
            // speed: `Char::DoJump_5454D0` sets `field_38_velocity` to
            // `gRunOrJumpSpeed_6FD7D0` (4/64 of a tile per logic tick)
            // and `Char::state_0_54DDF0` holds it there for the whole
            // jump, no matter which way the player is steering.
            //
            // The jump ignores a missing ground - it is a leap over gaps -
            // but walls still stop the ped.  Whether the other side is
            // reached is decided when the jump ends: only then does the
            // engine look for ground and start a fall
            // (`Char::state_0_54DDF0`: "A jumping ped only starts falling
            // once the jump is over").
            let (sin, cos) = player.angle.to_radians().sin_cos();
            // The jump follows the direction the ped is walking in; when it
            // is standing still that is its facing.
            let (dx, dy) = if moving { (mx, my) } else { (sin, cos) };
            let step = PLAYER_WALK_SPEED * dt;
            // The jump flies over the parked cars: the sprite collision
            // check is skipped while the ped is jumping, so an empty list
            // of cars is passed here.
            let (x, y) = try_move_with_ground(
                gmp_map,
                &[],
                player.x,
                player.y,
                player.z,
                dx * step,
                dy * step,
                false,
            );
            // `Char::CheckCollisionsAndUpdateAnim_54DD70`: the sprite
            // collision check is skipped while the ped is jumping, so the
            // jumping ped passes over the pedestrians, the parked cars and
            // the objects.  Only the walls stop it.
            player.x = x;
            player.y = y;
        } else {
            // The engine looks 3/16 of a tile ahead of the ped: when
            // there is no ground there the ped falls - even when it stands
            // still at the edge.  It looks along the direction the ped
            // walks, which is the facing when it stands still.
            let ahead = if moving { (mx, my) } else { (sin, cos) };
            if falls_ahead(gmp_map, player.x, player.y, player.z, ahead) {
                player.start_fall(ahead);
            }

            if moving {
                if !player.is_falling() {
                    // `Char::state_0_54DDF0` ramps the velocity up to
                    // `field_3C_run_or_jump_speed` by 1/256 of a tile per
                    // tick.
                    //
                    // The ped runs when it walks forward or back and
                    // side-steps when only the left or right button is
                    // held - the walk speed is also the threshold between
                    // the walk and the run animation.
                    let only_strafe = (input.strafe_left || input.strafe_right)
                        && !input.forward
                        && !input.backward;
                    let max_speed = if only_strafe {
                        PLAYER_STRAFE_SPEED
                    } else {
                        PLAYER_WALK_SPEED
                    };
                    player.speed = (player.speed + PLAYER_SPEED_ACCEL * dt).min(max_speed);
                    // A step always covers its full distance.
                    if player.step.is_some() {
                        player.speed = player.speed.max(PLAYER_STRAFE_SPEED);
                    }
                    let mut step = player.speed * dt;
                    // The step is exactly as long as it is.
                    if let Some(state) = player.step.as_mut() {
                        step = step.min(state.remaining);
                    }
                    let (x, y) = try_move(
                        gmp_map,
                        &self.parked_cars,
                        player.x,
                        player.y,
                        player.z,
                        mx * step,
                        my * step,
                    );
                    // `Char::HandlePedCollision_548BD0`: the player pushes the
                    // ped it walks into aside - the engine only repels the
                    // other ped, the player is not blocked by a pedestrian.
                    // The ped is pushed to the side, so the player's front
                    // is cleared (see `ped_repulsion_angle`).
                    if let Some(index) = ped_blocks_move_index(&ped_positions, None, x, y, player.z)
                    {
                        let angle = ped_repulsion_angle(
                            gmp_map,
                            &self.peds,
                            index,
                            (mx, my),
                            &self.parked_cars,
                            (player.x, player.y),
                        );
                        set_ped_repulsion(&mut self.peds[index], angle);
                    }
                    player.x = x;
                    player.y = y;
                    if let Some(state) = player.step.as_mut() {
                        state.remaining -= step;
                        if state.remaining <= 0.0 {
                            player.step = None;
                        }
                    }
                }
            } else {
                // The engine clears the velocity as soon as the move
                // direction is zero.
                player.speed = 0.0;
            }
        }

        // The same after the move: the feet follow the ground, but a
        // falling ped owns its own height.
        if !player.is_falling() {
            if let Some(z) = gmp_map.ground_z_near(player.x, player.y, player.z) {
                // Follow ground within step-up/step-down range (MAX_STEP_UP = 0.5 tiles)
                let dz = z - player.z;
                if dz >= -crate::map::MAX_STEP_UP && dz <= crate::map::MAX_STEP_UP {
                    player.z = z;
                }
            }
        }

        // The jump animation runs on the game's 30 Hz logic tick
        // (`Game::GetFrameDurationMs_4B8BB0` returns 33 ms); the tick itself
        // is driven at the top of this function, together with the tile
        // animations.

        // The camera follows the player (`Camera::UpdateFollowPedCamera_436540`).
        self.camera.follow_subject(player.x, player.y, player.z);

        // The pickups the player walks over.
        self.collect_pickups();
    }

    /// Draw the player sprite.
    ///
    /// The sprite is a flat top-down graphic rotated in the XY plane, like
    /// `Sprite::Draw_59EFF0`: the engine's visual shape is the sprite's pixel
    /// size converted with `PixelsToFix16` (1/64 tile per pixel), rotated by
    /// the sprite angle, and projected at `RoundZToLayer(z)`.
    ///
    /// If the player is inside a car, draws the car sprite instead.
    pub(super) fn render_player(&mut self, ui: &mut egui::Ui, screen: egui::Rect) {
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());

        if let Some(player) = self.player.as_mut() {
            // If the player is in a car, draw the car sprite instead.
            if player.in_car {
                if let Some(car_idx) = player.car_index {
                    if let Some(car) = self.parked_cars.get_mut(car_idx) {
                        // The picture of the car: a damaged car is drawn
                        // with the deltas of the style file over its
                        // picture (`DamageAreaFlags::ApplyDamageDeltas_48F820`).
                        let (x, y, z, rotation) = (car.x, car.y, car.z, car.rotation);
                        let (sprite, texture_slot) = car.picture();
                        let width = sprite.width as usize;
                        let height = sprite.height as usize;
                        if width == 0 || height == 0 {
                            return;
                        }

                        if texture_slot.is_none() {
                            let image = egui::ColorImage::from_rgba_unmultiplied(
                                [width, height],
                                &sprite.pixels,
                            );
                            *texture_slot = Some(ui.ctx().load_texture(
                                "car_sprite",
                                image,
                                egui::TextureOptions::NEAREST,
                            ));
                        }
                        let Some(texture) = texture_slot.as_ref().map(|t| t.id()) else {
                            return;
                        };

                        // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to
                        // 1/64-tile steps.
                        let z = (z * 64.0).round() / 64.0;
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            sprite,
                            x,
                            y,
                            z,
                            rotation,
                            1.0,
                        );
                        // The fire of the car is drawn over its picture.
                        super::mesh::draw_car_fire(ui, screen, &camera, screen_scale, z, car);
                        return;
                    }
                }
            }

            let (x, y, z, angle) = (player.x, player.y, player.z, player.angle);
            // The invisible player is drawn grey (the notes §28.9).
            let invisible = player.is_invisible();
            let Some((frame, anim_scale)) = player.current_frame() else {
                return;
            };
            let width = frame.sprite.width as usize;
            let height = frame.sprite.height as usize;
            if width == 0 || height == 0 {
                return;
            }

            if invisible {
                if frame.grey_texture.is_none() {
                    let image = egui::ColorImage::from_rgba_unmultiplied(
                        [width, height],
                        &grey_pixels(&frame.sprite),
                    );
                    frame.grey_texture = Some(ui.ctx().load_texture(
                        "player_sprite_grey",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
            } else if frame.texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &frame.sprite.pixels);
                frame.texture = Some(ui.ctx().load_texture(
                    "player_sprite",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let texture = if invisible {
                frame.grey_texture.as_ref().map(|t| t.id())
            } else {
                frame.texture.as_ref().map(|t| t.id())
            };
            let Some(texture) = texture else {
                return;
            };

            // `RoundZToLayer_4B9C70`: (z + 1/128) truncated to 1/64-tile
            // steps.
            let z = (z * 64.0).round() / 64.0;
            // The engine scales the sprite's visual shape during a jump
            // (`Sprite::ApplyScaleToDimensions_59E4C0`), which is what makes
            // the jump readable in the flat top-down view.
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &frame.sprite,
                x,
                y,
                z,
                angle,
                anim_scale,
            );
        }
    }
}
