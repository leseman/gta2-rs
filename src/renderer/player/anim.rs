//! The animation of the player: the frames, the states and the timers.

use super::*;

/// Ticks a jump animation frame is shown (`field_71_frame_delay` = 2).
pub(in crate::renderer) const JUMP_FRAME_DELAY: u32 = 2;

/// Ticks the apex jump frame is shown (`field_71_frame_delay` = 3 there).
pub(in crate::renderer) const JUMP_APEX_DELAY: u32 = 3;

/// Scale step of the jump animation (`kFpPoint03_6FD9A8` = 0.03).
pub(in crate::renderer) const JUMP_SCALE_STEP: f32 = 0.03;

/// Sprite scale counter at the top of the jump (`field_54_jump_scale_counter`).
pub(in crate::renderer) const JUMP_SCALE_PEAK: u32 = 12;

/// The counter at which the engine stops scaling the sprite down again.
pub(in crate::renderer) const JUMP_SCALE_END: u32 = 24;

/// Ticks a standing animation frame is shown (the engine's timer > 8).
pub(in crate::renderer) const STANDING_FRAME_DELAY: u32 = 8;

/// Ticks a walking animation frame is shown (the engine's timer > 2).
pub(in crate::renderer) const WALK_FRAME_DELAY: u32 = 2;

/// Ticks a running animation frame is shown (the engine's timer > 1).
pub(in crate::renderer) const RUN_FRAME_DELAY: u32 = 1;

/// The number of frames in the standing animation.
pub(in crate::renderer) const STANDING_FRAMES: u8 = 4;

/// The number of frames in the walking animation.
pub(in crate::renderer) const WALK_FRAMES: u8 = 6;

/// Every which frame a footstep is taken (two steps per cycle: on the
/// frames 0 and 3 of a six frame walk or run).
pub(in crate::renderer) const FOOTSTEP_EVERY_FRAMES: u8 = 3;

/// The number of frames in the running animation.
pub(in crate::renderer) const RUN_FRAMES: u8 = 6;

/// Ticks a punch frame is shown (the engine's timer > 2).
pub(in crate::renderer) const PUNCH_FRAME_DELAY: u32 = 2;

/// The number of frames in the punch animation.
pub(in crate::renderer) const PUNCH_FRAMES: u8 = 8;

/// The frame the punch animation ends on when the attack stops.
///
/// `Char::CheckCollisionsAndUpdateAnim_54DD70` only leaves
/// `Char_Anim_state::Punching_4` when `field_68_animation_frame` is 6.
pub(in crate::renderer) const PUNCH_END_FRAME: u8 = 6;

/// The last frame of the punch's contact window.
///
/// The engine runs the close-ped interaction on **every** tick while the
/// ped punches (`Char::CheckCollisionsAndUpdateAnim_54DD70` calls
/// `Ped::HandleClosePedInteraction` each tick in `Punching_4`): the
/// damage lands while the animation frame is below 3, and from frame 3
/// on the ped only reacts.  The rebuild checks on every tick up to and
/// including this frame, but lands the damage only once per punch cycle
/// (see [`Player::punch_contact_now`]).
pub(in crate::renderer) const PUNCH_CONTACT_FRAME: u8 = 2;

/// The frame the jump animation ends on (`field_68_animation_frame` = 8).
///
/// The engine's `case 8` of the `Jumping_5` switch is the landing: it puts
/// the ped back into `Char_B4_state` 1 and shows the landing sprite.
pub(in crate::renderer) const JUMP_LANDING_FRAME: u8 = 8;

/// How long the jump may be extended when the landing spot is blocked.
///
/// The jump flies on until it finds an open spot; this limit makes sure
/// that a ped that cannot move (a wall in front of it) does not jump for
/// ever.
pub(in crate::renderer) const JUMP_MAX_EXTEND: u32 = 60; // 2 seconds at 30 Hz

/// The number of fall animation frames (`Char_Anim_state::Normal_Fall_11`).
///
/// The engine's fall runs from frame 0 to 16; frames 14 to 16 are the
/// "lethal fall" art, which the engine switches to when the ped is still
/// falling after 14 ticks.
pub(in crate::renderer) const FALL_LAST_FRAME: u8 = 16;

/// Ticks a fall animation frame is shown (`field_71_frame_delay` = 1).
pub(in crate::renderer) const FALL_FRAME_DELAY: u32 = 1;

/// The sprite scale for a jump animation counter.
///
/// The counter climbs while the ped rises and falls back on the way down.
/// GTA2 draws the ped flat on the ground, so this fake scale is what makes
/// the jump readable.
///
/// `Char::UpdateAnimState_546360` applies no scale at all once the counter
/// reaches 24, which leaves the ped at the size of counter 23.
pub(in crate::renderer) fn jump_scale(counter: u32) -> f32 {
    if counter < JUMP_SCALE_PEAK {
        1.0 + JUMP_SCALE_STEP * counter as f32
    } else {
        1.0 + JUMP_SCALE_STEP * (25 - counter.min(JUMP_SCALE_END - 1)) as f32
    }
}

/// One sprite frame of the player together with its uploaded texture.
pub(in crate::renderer) struct PlayerFrame {
    pub(in crate::renderer) sprite: StySprite,
    pub(in crate::renderer) texture: Option<egui::TextureHandle>,
    /// The grey texture of the invisible player.
    ///
    /// The invisible player is drawn grey (the notes §28.9), so the frame
    /// needs a second texture: the one of the ordinary player and the grey
    /// one of the invisible player.
    pub(in crate::renderer) grey_texture: Option<egui::TextureHandle>,
}

impl PlayerFrame {
    pub(in crate::renderer) fn new(sprite: StySprite) -> Self {
        Self {
            sprite,
            texture: None,
            grey_texture: None,
        }
    }

    /// Upload the texture of the frame if it is not uploaded yet.
    ///
    /// Called at map load time so the render loop does not have to upload
    /// the texture in the middle of a frame (see
    /// [`crate::renderer::MapRenderer::prepare_textures`]).
    pub(in crate::renderer) fn prepare_texture(&mut self, ctx: &egui::Context, name: &str) {
        if self.texture.is_none() {
            self.texture = crate::renderer::upload_sprite(ctx, name, &self.sprite);
        }
    }

    /// Upload the grey texture of the frame (the invisible player).
    ///
    /// The invisible player is drawn grey (the notes §28.9), so the frame
    /// carries a second texture next to the ordinary one.
    pub(in crate::renderer) fn prepare_grey_texture(&mut self, ctx: &egui::Context) {
        if self.grey_texture.is_none() {
            let grey = grey_pixels(&self.sprite);
            let width = self.sprite.width as usize;
            let height = self.sprite.height as usize;
            if width > 0 && height > 0 {
                let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &grey);
                self.grey_texture = Some(ctx.load_texture(
                    "player_sprite_grey",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
        }
    }
}

/// The grey pixels of a sprite: the invisible player is drawn grey.
///
/// The pixels keep their transparency and get the grey of their own
/// brightness, so the player looks like a grey silhouette.  The alpha of
/// the sprite is not touched: the shape of the player stays the same.
pub(in crate::renderer) fn grey_pixels(sprite: &StySprite) -> Vec<u8> {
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
pub(in crate::renderer) enum PlayerAnim {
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
    /// `Char_Anim_state::Entering_Car_6`.
    ///
    /// The ped climbs into a car.  The renderer moves the ped and draws it
    /// (`MapRenderer::service_player_car_transition`).
    EnteringCar,
    /// `Char_Anim_state::Exiting_Car_7`.
    ///
    /// The ped climbs out of a car.
    ExitingCar,
}

/// The frame counter of the simple animations (standing, walking, running).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::renderer) struct FrameAnim {
    /// The animation frame (`field_68_animation_frame`).
    pub(in crate::renderer) frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    pub(in crate::renderer) timer: u32,
}

impl FrameAnim {
    pub(in crate::renderer) fn new() -> Self {
        Self { frame: 0, timer: 0 }
    }

    /// Advance the frame counter by one logic tick; returns `true` when
    /// the frame changed.
    ///
    /// The engine's animation cases advance the frame when the frame timer
    /// is past the state's delay, and wrap the frame at the state's frame
    /// count.
    pub(in crate::renderer) fn tick(&mut self, delay: u32, frames: u8) -> bool {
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
pub(in crate::renderer) struct JumpAnim {
    /// The animation frame (`field_68_animation_frame`).
    pub(in crate::renderer) frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    pub(in crate::renderer) timer: u32,
    /// The sprite scale counter (`field_54_jump_scale_counter`).
    pub(in crate::renderer) scale_counter: u32,
    /// The scale applied on the previous tick.
    pub(in crate::renderer) scale: f32,
    /// Ticks the landing has been deferred.
    ///
    /// The jump is extended when it would come down on a blocked spot, so
    /// the player keeps flying until it reaches an open one (see the
    /// notes, §36).
    pub(in crate::renderer) extend: u32,
}

/// The fall animation's per-tick bookkeeping.
///
/// The engine's `Char_Anim_state::Normal_Fall_11` has a frame delay of 1
/// (so every frame is shown for two ticks) and runs from frame 0 to 16.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::renderer) struct FallAnim {
    /// The animation frame (`field_68_animation_frame`).
    pub(in crate::renderer) frame: u8,
    /// Ticks spent in the current frame (`field_70_frame_timer`).
    pub(in crate::renderer) timer: u32,
}

/// What the renderer draws for the player right now.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) enum PlayerDraw {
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
    /// A frame of the ped that climbs into a car.
    EnterCar {
        /// Index into the frame list of the ped at the door.
        frame: usize,
    },
    /// A frame of the ped that climbs out of a car.
    ExitCar {
        /// Index into the frame list of the ped at the door.
        frame: usize,
    },
    /// A frame of the fall of a ped that was knocked down
    /// (`Char_Anim_state::Knocked_Down_Hit_Front_15` from the front,
    /// `_Behind_16` from behind).
    Knockdown {
        /// Hit from the front: the frames at `baseId + 65`.
        front: bool,
        /// Index into the fall frame list.
        frame: usize,
    },
    /// The body of the dead ped (`Char_Anim_state::Lying_Pose_*`,
    /// `Charred_Corpse_21`).
    Corpse {
        /// Index into the corpses, the discriminant of
        /// [`crate::renderer::peds::Corpse`].
        corpse: usize,
    },
    /// A jolting frame of a ped that the shock paralyzes
    /// (`Char_Anim_state::Electrocuted_17`).
    Electrocuted {
        /// Index into the electrocuted frame list.
        frame: usize,
    },
}

impl Player {
    /// Start the jump animation (`Char::DoJump_5454D0`).
    ///
    /// The engine only starts a jump from the ground; a second press while
    /// airborne is ignored (`Player::DoPedControlInputs_566C80`).
    pub(in crate::renderer) fn start_jump(&mut self) {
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
    pub(in crate::renderer) fn tick_anim(&mut self, can_land: bool) {
        // A ped that the shock paralyzed jolts in place
        // (`Char_Anim_state::Electrocuted_17`, five frames, four ticks
        // each); the counter itself advances in
        // `Player::tick_electrocution`.
        if self.electrocuted > 0 {
            let frame = (((self.electrocuted - 1) / 4) as usize)
                % crate::renderer::peds::ELECTROCUTED_FRAMES;
            self.draw = match self.electrocuted_frames.get(frame) {
                Some(_) => PlayerDraw::Electrocuted { frame },
                None => PlayerDraw::Standing { frame: 0 },
            };
            return;
        }
        // A ped that a car shoved flies or slides in the lethal fall
        // (`Char_Anim_state::Lethal_Fall_12`); the shove itself advances in
        // `Player::tick_shove`.
        if self.shoved.is_some() {
            let frame = self.shoved.map_or(0, |shoved| shoved.frame as usize);
            self.draw = match self.fall_frames.get(frame) {
                Some(_) => PlayerDraw::Fall { frame },
                None => PlayerDraw::Standing { frame: 0 },
            };
            return;
        }
        // A ped that was knocked down or died does not walk, punch or jump:
        // it plays the fall and lies on the ground
        // (`ped_state_2::lying_on_floor_22`, and for a death the fall of
        // `Char::UpdateDead_552E90`).  A knockdown that did not kill the
        // ped gets up when its lying time is over.
        if self.down.is_some() {
            let mut down = self.down.take().expect("the knockdown");
            down.tick();
            let get_up = if down.fatal {
                false
            } else {
                if down.lying_left > 0 {
                    down.lying_left -= 1;
                }
                down.lying_left == 0
            };
            if get_up {
                // The ped gets up (`Char::UpdateStates`: the state walks
                // again).
                self.anim = PlayerAnim::Standing(FrameAnim::new());
                self.draw = PlayerDraw::Standing { frame: 0 };
            } else {
                self.draw = if down.settled() {
                    PlayerDraw::Corpse {
                        corpse: down.pose as usize,
                    }
                } else {
                    PlayerDraw::Knockdown {
                        front: down.front,
                        frame: down.frame as usize,
                    }
                };
                self.down = Some(down);
            }
            return;
        }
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
            // The ped at the door of a car owns its animation: the renderer
            // moves it and picks its frame (`MapRenderer::
            // service_player_car_transition`).
            PlayerAnim::EnteringCar | PlayerAnim::ExitingCar => {}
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
            // The ped at the door of a car: the renderer picks the frame
            // and the place of the ped (`MapRenderer::
            // service_player_car_transition`).
            PlayerAnim::EnteringCar | PlayerAnim::ExitingCar => {}
        }
    }

    /// Is a punch hit to be checked on this tick?
    ///
    /// The engine checks on every tick of the punch animation
    /// (`Char::CheckCollisionsAndUpdateAnim_54DD70`:
    /// `HandleClosePedInteraction` while punching), so a ped that walks
    /// into the fist mid-punch is hit too.  The rebuild checks on every
    /// tick up to [`PUNCH_CONTACT_FRAME`], but only until the cycle's
    /// hit has landed (`punch_hit_done`, set by the caller when
    /// `apply_player_punch` connects): one punch, one hit.  The punch
    /// plays out after the button is released, and a held button cycles
    /// the animation (the frame wraps), which re-arms the hit.
    pub(in crate::renderer) fn punch_contact_now(&mut self) -> bool {
        if self.has_weapon() {
            self.punch_hit_done = false;
            self.punch_anim_frame = 0;
            return false;
        }
        match &self.anim {
            PlayerAnim::Punching(anim) => {
                // The animation wrapped into the next cycle (frame went
                // 7 -> 0 while the button is held): re-arm the hit.
                if anim.frame < self.punch_anim_frame {
                    self.punch_hit_done = false;
                }
                self.punch_anim_frame = anim.frame;
                anim.frame <= PUNCH_CONTACT_FRAME && !self.punch_hit_done
            }
            _ => {
                self.punch_hit_done = false;
                self.punch_anim_frame = 0;
                false
            }
        }
    }

    /// The frame to draw and the scale the engine applies to it.
    pub(in crate::renderer) fn current_frame(&mut self) -> Option<(&mut PlayerFrame, f32)> {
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
            PlayerDraw::EnterCar { frame } => self.car_door.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::ExitCar { frame } => self.car_door.get_mut(frame).map(|f| (f, 1.0)),
            PlayerDraw::Knockdown { front, frame } => if front {
                self.knockdown_front.get_mut(frame)
            } else {
                self.knockdown_behind.get_mut(frame)
            }
            .map(|f| (f, 1.0)),
            PlayerDraw::Corpse { corpse } => self
                .corpses
                .get_mut(corpse)
                .and_then(|frame| frame.as_mut())
                .map(|f| (f, 1.0)),
            PlayerDraw::Electrocuted { frame } => {
                self.electrocuted_frames.get_mut(frame).map(|f| (f, 1.0))
            }
        }
    }

    /// The sprite the player is shown with right now.
    ///
    /// The bullets test their path against this sprite, so the collision
    /// and the drawing always use the same picture - the same way the
    /// pedestrians are hit (`MapRenderer::ped_sprite`).
    pub(in crate::renderer) fn current_sprite(&self) -> Option<&StySprite> {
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
            PlayerDraw::EnterCar { frame } => self.car_door.get(frame).map(|f| &f.sprite),
            PlayerDraw::ExitCar { frame } => self.car_door.get(frame).map(|f| &f.sprite),
            PlayerDraw::Knockdown { front, frame } => if front {
                self.knockdown_front.get(frame)
            } else {
                self.knockdown_behind.get(frame)
            }
            .map(|f| &f.sprite),
            PlayerDraw::Corpse { corpse } => self
                .corpses
                .get(corpse)
                .and_then(|frame| frame.as_ref())
                .map(|f| &f.sprite),
            PlayerDraw::Electrocuted { frame } => {
                self.electrocuted_frames.get(frame).map(|f| &f.sprite)
            }
        }
    }
}
