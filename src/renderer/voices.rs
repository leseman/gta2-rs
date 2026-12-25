//! The voices of the peds and of the announcer (`sound_obj`).
//!
//! Two disjoint systems of the engine:
//!
//! * **ped shouts**: every ped has one voice slot (`Ped::mVoiceEvent`).
//!   `Ped::SetVoiceEventIfNotOnFire` writes it (unless the ped burns),
//!   the per-tick sound pass (`sound_obj::HandlePedVoiceEvent_423080`,
//!   reG2 `Source/sound_obj.cpp:5959`) consumes it, picks a sample of
//!   the city bank by event and queues it heard within nine tiles.
//!   Law-enforcement and tank peds (`bTank`) are gated to the cop bark
//!   (17) and their death cry; the player only makes the special-action
//!   (20), pain (25), fall (26/27) and drown (28) sounds.
//! * **announcer vocals**: `root_sound::PlayVoice` stores one pending
//!   `voice_line`; the tick maps it to a streamed WAV of
//!   `data/audio/vocals/` ("BUSTED!", "WASTED!", ...).
//! * **pickup vocals**: `sound_obj::PlayPickupVoice` streams the WAV of
//!   the pickup the player just collected ("PISTOL!", "ARMOUR!", ...)
//!   into a separate one-slot queue the game drains with the announcer.
//!
//! The rebuild keeps the same shapes: a per-ped single-slot event, a
//! per-tick service that resolves events to bank entries with the
//! engine's sample ranges, volumes, distance falloff and cooldowns,
//! and a single pending announcer line drained by the game.
//!
//! **Simplifications**: the sample of an event is rolled with the ped
//! RNG instead of the engine's per-entity random table; the fall
//! sample of event 26 is picked by the ground block type instead of
//! the engine's block-spec table; the special-action voice (20) keeps
//! the burp/fart of the game code instead of going through the queue.

use super::peds::{EmergencyOccupant, PedKind, PedRng};
use super::*;

/// How far a ped voice is heard, in tiles
/// (`CalculateDistance(Fix16(81))` and `VolCalc(vol, Fix16(9), ...)` -
/// the loudness falls off over nine tiles).
pub(in crate::renderer) const PED_VOICE_DISTANCE: f32 = 9.0;

/// How long the global voice cooldown lasts after a shout of the
/// events 2 and 3 (`sound_obj::Cooldown`, `Source/sound_obj.cpp:6258`:
/// the counter is set to 6 on success and counts down one per call).
const VOICE_COOLDOWN_GLOBAL: u8 = 6;

/// The cooldown of the local statics of the events 1, 17 and 22
/// (`sPedVoice1Cooldown`, `sCopVoice17Cooldown`, `sPedVoice22Cooldown`
/// in `HandlePedVoiceEvent`: set to 3 on success, counted down only
/// when the same event comes again).
const VOICE_COOLDOWN_LOCAL: u8 = 3;

/// A ped voice to play: a sample of the city bank and its loudness
/// (0..63, the engine's volume after the falloff).
#[derive(Debug, Clone, Copy)]
pub struct PedVoiceSound {
    /// The entry of the sample in the bank of the city.
    pub entry: usize,
    /// The loudness of the engine, after the distance falloff.
    pub volume: u8,
}

impl Ped {
    /// `Ped::SetVoiceEventIfNotOnFire` (`Ped.hpp:634`): write the voice
    /// slot, unless the ped is on fire (the burning ped screams on its
    /// own loop instead).  A new event overwrites a pending one.
    pub(super) fn set_voice_event(&mut self, event: u8) {
        if !self.on_fire {
            self.voice_event = event;
        }
    }

    /// `Ped::TriggerVoiceEventRateLimited` (`Ped.hpp:720`): the pain
    /// shout (25), only when the ped's own random counter has moved
    /// more than five since the last one.  The rebuild stamps the
    /// logic tick instead of the RNG counter.
    pub(super) fn trigger_voice_event_rate_limited(&mut self, now: u32) {
        if now.wrapping_sub(self.voice_stamp) > 5 {
            self.voice_event = 25;
            self.voice_stamp = now;
        }
    }
}

impl Player {
    /// `Ped::SetVoiceEventIfNotOnFire` for the player ped.
    pub(super) fn set_voice_event(&mut self, event: u8) {
        if !self.on_fire {
            self.voice_event = event;
        }
    }

    /// `Ped::TriggerVoiceEventRateLimited` for the player ped.
    pub(super) fn trigger_voice_event_rate_limited(&mut self, now: u32) {
        if now.wrapping_sub(self.voice_stamp) > 5 {
            self.voice_event = 25;
            self.voice_stamp = now;
        }
    }
}

impl MapRenderer {
    /// One tick of the ped voices and the announcer ambient
    /// (`sound_obj::ProcessPed` -> `HandlePedVoiceEvent_423080` +
    /// `Ped::PoolUpdate` for the Elvis ambient timer, reG2
    /// `Source/Ped.cpp:4398`).
    ///
    /// Every ped's voice slot is taken and resolved to a bank sample
    /// with the engine's ranges, gates and volumes; the sounds join
    /// [`Self::ped_voices`] for the game to play.
    pub(in crate::renderer) fn service_ped_voices(&mut self, map: &GmpMap) {
        let Some(player_pos) = self.player.as_ref().map(|player| (player.x, player.y)) else {
            return;
        };
        // The ambient bark of the Elvises: a shared timer of 450-749
        // ticks; at zero a voice event 23 lands on a random follower
        // (`Ped::PoolUpdate`, `gElvisVoiceTimer`).
        if self.elvis_voice_timer <= 0 {
            let followers: Vec<usize> = self
                .peds
                .iter()
                .enumerate()
                .filter(|(_, ped)| {
                    ped.kind == PedKind::Elvis
                        && !ped.elvis_leader
                        && ped.health > 0
                        && ped.dead_timer == 0
                })
                .map(|(index, _)| index)
                .collect();
            if !followers.is_empty() {
                let pick = followers[self.ped_rng.int(followers.len() as u32) as usize];
                self.peds[pick].set_voice_event(23);
            }
            self.elvis_voice_timer = 450 + self.ped_rng.int(300) as i32;
        } else {
            self.elvis_voice_timer -= 1;
        }

        for index in 0..self.peds.len() {
            let (event, b_tank, is_elvis, x, y) = {
                let ped = &self.peds[index];
                let event = ped.voice_event;
                let b_tank = matches!(ped.kind, PedKind::Crew(_) | PedKind::Cop)
                    || matches!(
                        ped.kind,
                        PedKind::Emergency(
                            EmergencyOccupant::Cop
                                | EmergencyOccupant::Army
                                | EmergencyOccupant::Fbi
                        )
                    );
                (event, b_tank, ped.kind == PedKind::Elvis, ped.x, ped.y)
            };
            self.peds[index].voice_event = 0;
            let Some(sample) = self.resolve_ped_voice(map, event, b_tank, is_elvis, index, x, y)
            else {
                continue;
            };
            let volume = ped_voice_volume(event, sample, b_tank);
            let distance = ((x - player_pos.0).powi(2) + (y - player_pos.1).powi(2)).sqrt();
            if let Some(volume) = sound_volume(volume, distance, PED_VOICE_DISTANCE) {
                self.ped_voices.push(PedVoiceSound {
                    entry: sample,
                    volume,
                });
            }
        }

        // The player ped: only the special action (20), pain (25) and
        // the fall/drown events (26/27/28) are handled for him.
        let (event, x, y) = {
            let Some(player) = self.player.as_mut() else {
                return;
            };
            let event = std::mem::take(&mut player.voice_event);
            (event, player.x, player.y)
        };
        let sample = match event {
            20 => Some(309 + self.ped_rng.int(2) as usize),
            25 => Some(59),
            26 => Some(fall_sample(map, x, y)),
            27 => Some(41),
            28 => Some(68),
            _ => None,
        };
        if let Some(sample) = sample {
            let volume = ped_voice_volume(event, sample, false);
            let distance = ((x - player_pos.0).powi(2) + (y - player_pos.1).powi(2)).sqrt();
            if let Some(volume) = sound_volume(volume, distance, PED_VOICE_DISTANCE) {
                self.ped_voices.push(PedVoiceSound {
                    entry: sample,
                    volume,
                });
            }
        }
    }

    /// The sample of a ped voice event (`sound_obj::HandlePedVoiceEvent`
    /// switch + the Elvis override), with the cooldowns of the engine.
    ///
    /// The 321 of the engine (no sample) is `None`.  The cooldowns are
    /// the local statics of the handler: they count down only when
    /// their own event comes again, and the Elvis one counts down on
    /// every voice of an Elvis ped.
    #[allow(clippy::too_many_arguments)]
    fn resolve_ped_voice(
        &mut self,
        map: &GmpMap,
        event: u8,
        b_tank: bool,
        is_elvis: bool,
        index: usize,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        let mut sample: Option<usize> = None;
        let roll = |rng: &mut PedRng, range: usize, base: usize| -> usize {
            base + rng.int(range as u32) as usize
        };
        match event {
            1 => {
                if !b_tank {
                    if self.voice_cooldown_1 == 0 {
                        self.voice_cooldown_1 = VOICE_COOLDOWN_LOCAL;
                        sample = Some(roll(&mut self.ped_rng, 11, 210));
                    } else {
                        self.voice_cooldown_1 -= 1;
                    }
                }
            }
            2 => {
                if !b_tank && self.voice_cooldown() {
                    sample = Some(roll(&mut self.ped_rng, 3, 221));
                }
            }
            3 => {
                if !b_tank && self.voice_cooldown() {
                    sample = Some(roll(&mut self.ped_rng, 7, 221));
                }
            }
            4 => {
                sample = Some(roll(&mut self.ped_rng, 5, 228));
            }
            5 => {
                if !b_tank {
                    sample = Some(roll(&mut self.ped_rng, 6, 239));
                }
            }
            7 => {
                if !b_tank && self.logic_ticks.is_multiple_of(2) {
                    sample = Some(roll(&mut self.ped_rng, 5, 245));
                }
            }
            8 => {
                if !b_tank && !self.logic_ticks.is_multiple_of(2) {
                    sample = Some(250 + index % 7);
                }
            }
            12 => {
                if !b_tank {
                    sample = Some(roll(&mut self.ped_rng, 5, 272));
                }
            }
            13 => {
                if !b_tank {
                    sample = Some(roll(&mut self.ped_rng, 3, 277));
                }
            }
            14 => {
                if !b_tank {
                    sample = Some(roll(&mut self.ped_rng, 3, 280));
                }
            }
            15 => {
                if !b_tank {
                    sample = Some(roll(&mut self.ped_rng, 2, 283));
                }
            }
            17 => {
                if b_tank {
                    if self.voice_cooldown_17 == 0 {
                        self.voice_cooldown_17 = VOICE_COOLDOWN_LOCAL;
                        sample = Some(roll(&mut self.ped_rng, 14, 285));
                    } else {
                        self.voice_cooldown_17 -= 1;
                    }
                }
            }
            22 => {
                if !b_tank {
                    if self.voice_cooldown_22 == 0 {
                        self.voice_cooldown_22 = VOICE_COOLDOWN_LOCAL;
                        sample = Some(roll(&mut self.ped_rng, 4, 299));
                    } else {
                        self.voice_cooldown_22 -= 1;
                    }
                }
            }
            25 => {
                sample = Some(59);
            }
            // The fall and drown voices are handled for every ped (the
            // `voice == 26/27/28` tail of the handler, after the
            // player/non-player split).
            26 => {
                sample = Some(fall_sample(map, x, y));
            }
            27 => {
                sample = Some(41);
            }
            28 => {
                sample = Some(68);
            }
            _ => {}
        }
        // The Elvis override: any voice of an Elvis ped becomes the
        // ambient bark while its cooldown is ready.
        if is_elvis {
            if self.elvis_voice_cooldown == 0 {
                sample = Some(roll(&mut self.ped_rng, 6, 303));
                self.elvis_voice_cooldown = 275;
            }
            self.elvis_voice_cooldown -= 1;
        }
        sample
    }

    /// `sound_obj::Cooldown` (`Source/sound_obj.cpp:6258`): the global
    /// counter of the events 2 and 3 (and the dead 9-11).
    fn voice_cooldown(&mut self) -> bool {
        if self.voice_cooldown_global > 0 {
            self.voice_cooldown_global -= 1;
            false
        } else {
            self.voice_cooldown_global = VOICE_COOLDOWN_GLOBAL;
            true
        }
    }

    /// The ped voices of this tick (`take_*` of the other sound
    /// queues): the game plays them on the city bank.
    pub fn take_ped_voices(&mut self) -> Vec<PedVoiceSound> {
        std::mem::take(&mut self.ped_voices)
    }

    /// Queue an announcer line (`root_sound::PlayVoice`, reG2
    /// `Source/sound_obj.cpp:3255`): one pending slot, a later call
    /// overwrites an unplayed line.
    pub(in crate::renderer) fn play_voice_line(&mut self, line: u8) {
        self.pending_vocal = Some(line);
    }

    /// The pending announcer line as the WAV file to play
    /// (`sound_obj::ProcessType10_Vocals`: the `voice_line` maps to an
    /// index of `gVocNames_5FEA5C`), consumed once.
    pub fn take_pending_vocal(&mut self) -> Option<&'static str> {
        let line = self.pending_vocal.take()?;
        let roll = self.ped_rng.int(13) as usize;
        vocal_name(line, roll)
    }

    /// Play the vocal of a collected pickup (`sound_obj::
    /// PlayPickupVoice_412D90`, reG2 `Source/sound_obj.cpp:702`): the
    /// model maps to an index of `gVocNames_5FEA5C` and the WAV is
    /// streamed on the vocal channel.  One slot, like the announcer
    /// line: a later pickup overwrites an unplayed vocal.
    pub(in crate::renderer) fn play_pickup_voice(&mut self, model: u16) {
        if let Some(index) = pickup_vocal_index(model) {
            self.pending_pickup_vocal = VOC_NAMES.get(index).copied();
        }
    }

    /// The pending pickup vocal as the WAV file to play, consumed once.
    pub fn take_pickup_vocal(&mut self) -> Option<&'static str> {
        self.pending_pickup_vocal.take()
    }
}

/// The vocal index of a collected pickup model (`sound_obj::
/// PlayPickupVoice_412D90`): the `gVocNames_5FEA5C` index of the WAV
/// the engine streams when a ped or a car touches the pickup.  The
/// models the engine does not list (the electro baton 207, the unnamed
/// weapons 211-214 and 219-227 except 223, and 241-244) play nothing.
fn pickup_vocal_index(model: u16) -> Option<usize> {
    Some(match model {
        200 => 34, // pistolp.wav
        201 => 27, // macgun.wav
        202 => 35, // rocketl.wav
        203 => 29, // electro.wav
        204 => 32, // molotovs.wav
        205 => 31, // grenades.wav
        206 => 36, // shotgun.wav
        208 => 30, // flamet.wav
        209 => 37, // silentmg.wav
        210 => 28, // dualpist.wav
        215 => 39, // vehbomb2.wav
        216 => 33, // oilslick.wav
        217 => 41, // vehmines.wav
        218 => 40, // vehmacgun.wav
        223 => 38, // vehbomb.wav
        228 => 53, // multiplyer.wav
        229 => 52, // life.wav
        230 => 48, // health.wav
        231 => 42, // armour.wav
        232 => 47, // getoutjail.wav
        233 => 43, // copbribe.wav
        234 => 51, // invulnerability.wav
        235 => 44, // doubledamage.wav
        236 => 46, // fastreload.wav
        237 => 45, // electrofingers.wav
        238 => 54, // respect.wav
        239 => 50, // invisibility.wav
        240 => 49, // instantgang.wav
        _ => return None,
    })
}

/// The sample of the landing voice (26) at a place, by the ground
/// under it.
///
/// **A rebuild approximation**: the engine picks by the block spec
/// of the ped (spec 2/10 -> 202, 7 -> 206, 5/6/8/9 -> 194, 1/3 ->
/// 198, `sound_obj.cpp:6124`); the rebuild has no block-spec table
/// and picks by the ground block type.
fn fall_sample(map: &GmpMap, x: f32, y: f32) -> usize {
    use crate::map::BlockType;
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let kind = map
        .highest_block_at(xi, yi)
        .map(|(_, block)| block.block_type());
    match kind {
        Some(BlockType::Pavement) => 202,
        Some(BlockType::Road) => 198,
        Some(BlockType::Field) => 206,
        _ => 194,
    }
}

/// The loudness of a ped voice (`HandlePedVoiceEvent` tail: the
/// special action 25, the falls 50, the drown and the death cry 35,
/// the law 62, everyone else 40).
fn ped_voice_volume(event: u8, sample: usize, b_tank: bool) -> u8 {
    if sample == 309 || sample == 310 {
        25
    } else if event == 27 || event == 26 {
        50
    } else if event == 28 || event == 4 {
        35
    } else if b_tank {
        62
    } else {
        40
    }
}

/// The file name of an announcer line (`gVocNames_5FEA5C`,
/// `Source/cSampleManager.cpp:16`).
const VOC_NAMES: [&str; 98] = [
    "accuracyb.wav",
    "back2front.wav",
    "busted.wav",
    "carjacker.wav",
    "copkilla.wav",
    "elvis.wav",
    "expiditious.wav",
    "freeze.wav",
    "frenzyfail.wav",
    "frenzypassed.wav",
    "fryingtonite.wav",
    "gameover.wav",
    "genocide.wav",
    "gta.wav",
    "insanestunt.wav",
    "jobcomplete.wav",
    "jobfail.wav",
    "killfrenzy.wav",
    "medicalemer.wav",
    "respectis.wav",
    "shocking.wav",
    "somethingscookin.wav",
    "timesup.wav",
    "toasted.wav",
    "wasted.wav",
    "wipeout.wav",
    "bombarmed.wav",
    "macgun.wav",
    "dualpist.wav",
    "electro.wav",
    "flamet.wav",
    "grenades.wav",
    "molotovs.wav",
    "oilslick.wav",
    "pistolp.wav",
    "rocketl.wav",
    "shotgun.wav",
    "silentmg.wav",
    "vehbomb.wav",
    "vehbomb2.wav",
    "vehmacgun.wav",
    "vehmines.wav",
    "armour.wav",
    "copbribe.wav",
    "doubledamage.wav",
    "electrofingers.wav",
    "fastreload.wav",
    "getoutjail.wav",
    "health.wav",
    "instantgang.wav",
    "invisibility.wav",
    "invulnerability.wav",
    "life.wav",
    "multiplyer.wav",
    "respect.wav",
    "raceover.wav",
    "2ndlap.wav",
    "finallap.wav",
    "raceon.wav",
    "30peopledown.wav",
    "60peopledown.wav",
    "90peopledown.wav",
    "120peopledown.wav",
    "150peopledown.wav",
    "timeout.wav",
    "timeextended.wav",
    "timesup.wav",
    "sorrydidthathurt.wav",
    "nicework.wav",
    "choctastic.wav",
    "raspberryripple.wav",
    "youshotyourload.wav",
    "oohdidthathurt.wav",
    "deathtoicvans.wav",
    "crispycritter.wav",
    "youretoastbuddy.wav",
    "eatleaddeath.wav",
    "thatsgottahurt.wav",
    "sorryaboutthat.wav",
    "xinloimyman.wav",
    "damnsundaydrivers.wav",
    "suckitandsee.wav",
    "tastemywrath.wav",
    "hallelujah.wav",
    "damnation.wav",
    "laugh1.wav",
    "laugh2.wav",
    "laugh3.wav",
    "laugh4.wav",
    "laugh5.wav",
    "laugh6.wav",
    "laugh7.wav",
    "laugh8.wav",
    "laugh9.wav",
    "laugha.wav",
    "laughb.wav",
    "laughc.wav",
    "laughd.wav",
];

/// The WAV file of an announcer `voice_line`
/// (`sound_obj::ProcessType10_Vocals`, `Source/sound_obj.cpp:3267`).
///
/// Only the lines the game plays are mapped (the wasted, the busted,
/// the shocking and the kill-chain lines, and the taunts); the rest -
/// the mission and race lines - return `None` until their systems
/// land.  The laughs (31/32) roll one of the thirteen laughs (the
/// engine rolls `manRandomTable[0] % 13 + 85`, 99 = silent).
fn vocal_name(line: u8, roll: usize) -> Option<&'static str> {
    let index = match line {
        1 => 14,
        2 => 13,
        3 => 25,
        4 => 6,
        5 => 12,
        6 => 4,
        7 => 3,
        8 => 5,
        9 => 0,
        10 => 1,
        11 => 18,
        12 => 17,
        17 => 2,
        18 => 8,
        19 => 9,
        20 => 10,
        22 => 15,
        23 => 16,
        24 => 19,
        25 => 20,
        26 => 21,
        27 => 22,
        28 => 23,
        29 => 24,
        45..=62 => 22 + line as usize,
        31 | 32 => {
            let index = 85 + roll % 13;
            if index == 99 {
                return None;
            }
            index
        }
        _ => return None,
    };
    VOC_NAMES.get(index).copied()
}
