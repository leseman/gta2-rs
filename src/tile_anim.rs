//! Playback of the map's tile animations.
//!
//! The GMP `ANIM` chunk lists the tiles that animate - moving water,
//! flickering neon signs, rotating fans.  The engine registers every
//! animation with its `TileAnimManager` (`TileAnimManager.cpp`):
//!
//! * `TileAnim::InitFromGmpAnim_5BC190` copies the record and stores
//!   `anim_length - 1` as the last frame index;
//! * `TileAnim::Start_5BC1D0` shows the first frame and arms the timer with
//!   `frame_rate`;
//! * `TileAnim::PoolUpdate_5BC1F0` decrements the timer on every game
//!   frame and advances the animation when it reaches zero;
//! * `TileAnim::ApplyCurrentFrame_5BC150` **remaps** the base tile to the
//!   current frame's tile (`gtx_0x106C::SetTileRemap_5AA930`), so every
//!   use of the base tile in the map shows the same frame.
//!
//! The manager is updated from `Game::UpdateGame_4B9410`, i.e. once per
//! 30 Hz logic tick - the same tick the jump animation runs on.

use crate::map::TileAnimation;

/// The playback state of one tile animation.
///
/// Mirrors the engine's `TileAnim` struct.
#[derive(Debug, Clone)]
struct TileAnimState {
    /// The base tile - the tile in the map that is remapped to the frames.
    base: u16,
    /// How many logic ticks each frame is shown for.
    frame_rate: u32,
    /// How many more times the animation is played; 0 means forever.
    repeat_left: u32,
    /// The tiles that make up the animation.
    tiles: Vec<u16>,
    /// The frame that is currently shown.
    current_frame: usize,
    /// Ticks left before the next frame.
    frame_timer: u32,
    /// False once the animation has played `repeat` times.
    finished: bool,
}

/// The tile animations of a map, with their playback state.
#[derive(Debug, Clone, Default)]
pub struct TileAnimations {
    anims: Vec<TileAnimState>,
}

impl TileAnimations {
    /// Start every animation of the map on its first frame.
    pub fn new(anims: &[TileAnimation]) -> Self {
        let anims = anims
            .iter()
            .map(|anim| {
                let frame_rate = anim.frame_rate.max(1) as u32;
                TileAnimState {
                    base: anim.base,
                    frame_rate,
                    repeat_left: anim.repeat as u32,
                    tiles: anim.tiles.clone(),
                    current_frame: 0,
                    frame_timer: frame_rate,
                    finished: false,
                }
            })
            .collect();
        Self { anims }
    }

    /// True when the map has no tile animations.
    pub fn is_empty(&self) -> bool {
        self.anims.is_empty()
    }

    /// Advance every animation by one logic tick.
    ///
    /// `TileAnim::PoolUpdate_5BC1F0`: the timer runs down, and when it hits
    /// zero the next frame is shown and the timer is rearmed.  At the end
    /// of the animation it either repeats (the engine's `repeat` counter)
    /// or stops.
    pub fn update(&mut self) {
        for anim in &mut self.anims {
            if anim.finished || anim.tiles.len() <= 1 {
                continue;
            }
            anim.frame_timer = anim.frame_timer.saturating_sub(1);
            if anim.frame_timer > 0 {
                continue;
            }
            anim.frame_timer = anim.frame_rate;
            let last = anim.tiles.len() - 1;
            anim.current_frame += 1;
            if anim.current_frame > last {
                // The engine counts the plays down: `repeat == 0` means the
                // animation loops forever.  When the last play is over the
                // animation stops and the last frame stays on the tile.
                if anim.repeat_left > 0 {
                    anim.repeat_left -= 1;
                    if anim.repeat_left == 0 {
                        anim.finished = true;
                        anim.current_frame = last;
                        continue;
                    }
                }
                anim.current_frame = 0;
            }
        }
    }

    /// The tile that `tile` currently shows.
    ///
    /// The engine keeps a global tile mapping table that the animations
    /// write into (`gtx_0x106C::SetTileRemap_5AA930`); this is the same
    /// lookup, with the identity mapping for everything else.
    pub fn remap(&self, tile: u16) -> u16 {
        for anim in &self.anims {
            if anim.base == tile {
                let frame = anim.current_frame.min(anim.tiles.len().saturating_sub(1));
                return anim.tiles.get(frame).copied().unwrap_or(tile);
            }
        }
        tile
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anim(base: u16, frame_rate: u8, repeat: u8, tiles: &[u16]) -> TileAnimation {
        TileAnimation {
            base,
            frame_rate,
            repeat,
            tiles: tiles.to_vec(),
        }
    }

    #[test]
    fn the_first_frame_is_shown_until_the_frame_rate_expires() {
        let mut anims = TileAnimations::new(&[anim(10, 3, 0, &[10, 11, 12])]);
        assert_eq!(anims.remap(10), 10);
        anims.update();
        anims.update();
        assert_eq!(anims.remap(10), 10, "still the first frame after two ticks");
        anims.update();
        assert_eq!(anims.remap(10), 11, "the second frame after three ticks");
    }

    #[test]
    fn the_animation_loops_over_its_frames() {
        let mut anims = TileAnimations::new(&[anim(10, 1, 0, &[10, 11, 12])]);
        let mut seen = Vec::new();
        for _ in 0..7 {
            seen.push(anims.remap(10));
            anims.update();
        }
        assert_eq!(seen, vec![10, 11, 12, 10, 11, 12, 10]);
    }

    #[test]
    fn a_finite_animation_stops_at_its_last_frame() {
        // `repeat == 1`: the animation is played once and then stops.
        let mut anims = TileAnimations::new(&[anim(10, 1, 1, &[10, 11])]);
        anims.update();
        assert_eq!(anims.remap(10), 11);
        anims.update();
        assert_eq!(anims.remap(10), 11, "the animation has stopped");
        anims.update();
        assert_eq!(anims.remap(10), 11);
    }

    #[test]
    fn tiles_that_do_not_animate_are_left_alone() {
        let anims = TileAnimations::new(&[anim(10, 3, 0, &[10, 11])]);
        assert_eq!(anims.remap(42), 42);
        assert_eq!(anims.remap(10), 10);
    }
}
