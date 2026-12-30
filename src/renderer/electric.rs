//! The electrified floors of the level.
//!
//! The style file gives every tile a *surface group* (the `SPEC` section),
//! and the group 5 is the **electrified floor** - the railway tracks of the
//! maps.  A character that stands on such a floor takes a shock every tick
//! (`Char::Update_54C1A0`):
//!
//! ```cpp
//! if (gGtx_0x106C->IsElectrifiedFloorType(pBlock->mLid & block_face::tile_idx_mask) &&
//!     mCharState != Char_B4_state::Jumping_15)
//! {
//!     if (!mpPed->mBf21C.bLeftVehicle)
//!     {
//!         mpPed->mShockCounter += 3;
//!     }
//! }
//! ```
//!
//! `Ped::mElectrocutionThreshold` is 100, so a character that stays on the
//! tracks is electrocuted after thirty-three ticks - a little more than a
//! second.  While the counter stands below the threshold it goes away again,
//! one a tick, so a character that only crosses the tracks in a hurry comes
//! away with nothing.
//!
//! The shock is a *floor* rule and not a zone rule: the maps put the tiles of
//! the tracks in the group 5 of their style, and the zones of the type 6
//! (`railway_station_platform`, `trak...`) only mark where the trains stop.

use super::combat::shot_hits_wall;
use super::peds::PedDeath;
use super::*;

/// The surface group of the electrified floors (`tile_spec::electrified_floor`).
pub(in crate::renderer) const SPEC_ELECTRIFIED_GROUP: u8 = 5;

/// The shock that electrocutes a character (`Ped::mElectrocutionThreshold`).
pub(in crate::renderer) const ELECTROCUTION_THRESHOLD: u32 = 100;

/// The shock a tick on an electrified floor gives (`mShockCounter += 3`).
const SHOCK_PER_TICK: u32 = 3;

/// The shock that goes away in a tick off the floor.
const SHOCK_DECAY: u32 = 1;

/// How far the shock of an electrocuted character reaches
/// (`ShockPedsAroundSprite` with `kFpHalf`).
const SHOCK_RANGE: f32 = 0.5;

/// How far the sound of an electrocution is heard (tiles).
///
/// `sound_obj::HandlePedVoiceEvent` (reG2 `Source/sound_obj.cpp:5863`): the
/// loudness falls off over `Fix16(286720, 0)` - seventeen and a half tiles -
/// and the sound is gone at the same distance
/// (`CalculateDistance(Fix16(5017600, 0))` is seventeen and a half squared).
pub(in crate::renderer) const ELECTROCUTION_SOUND_DISTANCE: f32 = 17.5;

/// The loudness of the sound of an electrocution (`vol = 40`).
pub(in crate::renderer) const ELECTROCUTION_VOLUME: u8 = 40;

/// The place of an electrocution and its sound.
pub struct Electrocution {
    /// The place in tiles.
    pub x: f32,
    pub y: f32,
    /// The loudness the player hears (0..63).
    pub volume: u8,
}

/// The damage a shock gives to the characters around (`pChar->mpPed->
/// TakeDamage(3)`).
const CHAIN_DAMAGE: u32 = 3;

impl MapRenderer {
    /// The characters that walk on the electrified floors take a shock.
    ///
    /// `Char::Update_54C1A0` looks at the block the character stands on and
    /// `Ped::ManageShocking_45BC70` watches the counter: at the threshold
    /// the character is paralyzed in the electrocuted state
    /// (`ped_state_2::electrocuted_27`) and dies as the charred corpse
    /// when the paralysis has run its ticks (`Char::UpdateStates`); the
    /// counter drains one a tick either way, so a character that only
    /// crosses the tracks comes away with nothing.  The player is
    /// paralyzed the same way (`Player::tick_electrocution`).
    ///
    /// The shock only reaches a character on **foot**: a driver sits in a
    /// car and the car does not take the shock (`bLeftVehicle` and the
    /// walking update of `char.cpp:5615`).
    pub(super) fn service_electric_floors(&mut self, gmp_map: &GmpMap) {
        // The pedestrians: the engine ticks them all, wherever they stand.
        let mut shocks: Vec<(usize, bool)> = Vec::new();
        for (index, ped) in self.peds.iter().enumerate() {
            if ped.dead_timer > 0 {
                continue;
            }
            let shocked =
                self.is_electrified(gmp_map, ped.x, ped.y, ped.z) && !self.ped_in_car(index);
            shocks.push((index, shocked));
        }
        for (index, shocked) in shocks {
            let mut entry = false;
            {
                let ped = &mut self.peds[index];
                if shocked {
                    ped.shock = ped.shock.saturating_add(SHOCK_PER_TICK);
                }
                // `Ped::ManageShocking_45BC70`: at the threshold the ped
                // is paralyzed (`electrocuted_27`), and the counter
                // drains one a tick either way.
                if ped.shock >= ELECTROCUTION_THRESHOLD {
                    if ped.electrocuted == 0 {
                        ped.electrocuted = 1;
                        entry = true;
                    }
                    if ped.shock > 0 {
                        ped.shock -= SHOCK_DECAY;
                    }
                } else if ped.shock > 0 {
                    ped.shock -= SHOCK_DECAY;
                }
            }
            if !entry {
                continue;
            }
            // The characters around the electrocuted one take the damage of
            // the shock with it (`ShockPedsAroundSprite_4D5AC0`).
            let (x, y, z) = {
                let ped = &self.peds[index];
                (ped.x, ped.y, ped.z)
            };
            self.push_electrocution(x, y);
            for other in 0..self.peds.len() {
                if other == index {
                    continue;
                }
                let near = {
                    let ped = &self.peds[other];
                    (ped.x - x).powi(2) + (ped.y - y).powi(2) + (ped.z - z).powi(2)
                        <= SHOCK_RANGE * SHOCK_RANGE
                };
                if near {
                    self.peds[other].take_damage(
                        CHAIN_DAMAGE,
                        PedDeath::Charred,
                        None,
                        &mut self.ped_rng,
                    );
                }
            }
            // The ped is paralyzed now (`ped_state_2::electrocuted_27`);
            // `tick_peds` counts it down to the charred corpse.
        }

        // The player: the shock only reaches them on foot.
        let player_shocked = match self.player.as_ref() {
            Some(player) if player.car_index().is_none() && !player.is_jumping() => {
                self.is_electrified(gmp_map, player.x, player.y, player.z)
            }
            _ => false,
        };
        let Some(player) = self.player.as_mut() else {
            return;
        };
        // The floor gives the shock; the counter, the paralysis and the
        // death are `Player::tick_electrocution`
        // (`Ped::ManageShocking_45BC70` for the player too).
        if player_shocked {
            player.shock = player.shock.saturating_add(SHOCK_PER_TICK);
        }
    }

    /// The electrify power-up (`Ped::ManageShocking_45BC70`): while the
    /// player carries it, the peds that touch him take the shock
    /// (`ShockPedsAroundSprite` with `kFpHalf` - an arc and 3 damage a
    /// tick, `TakeDamage(3)`).
    pub(super) fn service_electro_fingers(&mut self, gmp_map: &GmpMap) {
        use crate::renderer::powerups::PowerUp;

        let Some((px, py, pz)) = self.player.as_ref().and_then(|player| {
            (player.powerups.is_active(PowerUp::Electrify) && player.car_index().is_none())
                .then_some((player.x, player.y, player.z))
        }) else {
            return;
        };
        // Collect first: the arc and the damage need the renderer.
        let mut targets: Vec<usize> = Vec::new();
        for (index, ped) in self.peds.iter().enumerate() {
            if ped.dead_timer > 0 || ped.shoved.is_some() {
                continue;
            }
            if (ped.x - px).abs() > 0.5 || (ped.y - py).abs() > 0.5 || (ped.z - pz).abs() > 1.0 {
                continue;
            }
            if shot_hits_wall(
                gmp_map,
                px,
                py,
                ped.x,
                ped.y,
                crate::map::collision_level(pz),
            ) {
                continue;
            }
            targets.push(index);
        }
        let mut kills: Vec<crate::renderer::peds::PedKill> = Vec::new();
        for index in targets {
            let gang = self.peds[index].gang.clone();
            let kind = self.peds[index].kind;
            let occupation = self.peds[index].occupation;
            let remap = self.peds[index].remap;
            let health_before = self.peds[index].health;
            let (tx, ty, tz) = {
                let ped = &self.peds[index];
                (ped.x, ped.y, ped.z)
            };
            self.push_arc(px, py, pz, tx, ty, tz);
            // The blame of the shock (`electrocuted_2`).
            self.peds[index].set_blame(crate::renderer::peds::KillCause::Electrocuted);
            self.peds[index].take_damage(3, PedDeath::Killed, None, &mut self.ped_rng);
            if health_before > 0 && self.peds[index].health == 0 {
                kills.push(crate::renderer::peds::PedKill {
                    kind,
                    has_gang: gang.is_some(),
                    gang: gang.clone(),
                    occupation,
                    remap,
                    cause: crate::renderer::peds::KillCause::Electrocuted,
                });
                if let Some(gang) = gang {
                    self.gangs
                        .apply_kill(&gang, crate::gangs::KILL_RESPECT_SHOT);
                }
            }
        }
        // The kill score of the electrocuted dead.
        for kill in kills {
            self.award_ped_killed(kill);
        }
    }

    /// Remember the place of an electrocution, with the loudness the player
    /// hears at the distance of the place.
    pub(super) fn push_electrocution(&mut self, x: f32, y: f32) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let distance = ((x - player.x).powi(2) + (y - player.y).powi(2)).sqrt();
        if let Some(volume) =
            super::sound_volume(ELECTROCUTION_VOLUME, distance, ELECTROCUTION_SOUND_DISTANCE)
        {
            self.electrocutions.push(Electrocution { x, y, volume });
        }
    }

    /// Whether the floor at the point is an electrified floor.
    ///
    /// The block under the point gives its lid tile, and the group of the
    /// tile says whether the floor is electrified
    /// (`gtx_0x106C::IsElectrifiedFloorType_5AA860`).
    pub(in crate::renderer) fn is_electrified(&self, map: &GmpMap, x: f32, y: f32, z: f32) -> bool {
        let Some(block) = map.block_under(x, y, z) else {
            return false;
        };
        self.sty_file.tile_groups.group(face_tile(block.lid)) == SPEC_ELECTRIFIED_GROUP
    }

    /// Whether the ped sits in a car (the engine's `mCar`).
    fn ped_in_car(&self, index: usize) -> bool {
        // The pedestrians of the rebuild never sit in a car: the peds of the
        // cars are the drivers and the passengers, which are not peds of the
        // street yet.  The check is there for the day they are.
        let _ = index;
        false
    }
}

/// The electrocutions of the level since
/// [`MapRenderer::take_electrocutions`] was called.
pub type Electrocutions = Vec<Electrocution>;
