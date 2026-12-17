//! The sound objects of the level script.
//!
//! A level script places sound objects in the world with `SOUND` and
//! `CREATE_SOUND` (`ScriptThread::Handle_SOUND_DECSET_505340`): the engine
//! turns them into objects of the model `objects::
//! sound_object_type_1_278`, and `sound_obj::ProcessEffectOnlyObject_41E850`
//! plays the sound of the object while it lives.
//!
//! The rules of the kinds live in `src/sounds.rs` (no audio code); this
//! module holds the state of the level: which objects the script placed, and
//! which of them the player hears on this tick.  `src/game/audio.rs` turns
//! that into sound.

use super::*;

/// The kinds of the sound objects that play now and then
/// (`gObjSoundDelayKind*` of `sound_obj::ProcessEffectOnlyObject_41E850`).
const DELAYED_KINDS: [u8; 11] = [7, 11, 12, 17, 20, 21, 24, 28, 32, 46, 52];

/// The sound objects of the level.
pub(in crate::renderer) struct ScriptSounds {
    /// The sound objects the script placed, in the order of the script.
    objects: Vec<crate::sounds::SoundObject>,
    /// The delay counters of the kinds that play now and then: the counter of
    /// the kind sits at the place of the kind in [`DELAYED_KINDS`].  The
    /// engine has **one counter for the whole level** - only one object of a
    /// kind plays at a time.
    delays: [u32; DELAYED_KINDS.len()],
    /// The sounds that played once (`PLAY_INSTANT`).
    played: Vec<bool>,
    /// The random of the delays and of the sounds that pick one of a range.
    rng: PedRng,
}

/// The sounds of the objects of the script of this tick.
pub(in crate::renderer) struct ScriptSoundsOfTick {
    /// The sounds that are loops: the object and its sound.
    pub(in crate::renderer) loops: Vec<(usize, ScriptSoundOfTick)>,
    /// The sounds that play now and then: the place and the sound.
    pub(in crate::renderer) events: Vec<(f32, f32, ScriptSoundOfTick)>,
}

/// One sound of the level that the player hears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScriptSoundOfTick {
    /// The sound of the bank of the city.
    pub entry: u8,
    /// The rate of the sample is doubled (`if (kind == 45) msQueueSample.mRate
    /// += msQueueSample.mRate`).
    pub double_rate: bool,
    /// The loudness the player hears (0..63).
    pub volume: u8,
}

impl ScriptSounds {
    /// The sound objects of a level without a script.
    pub(super) fn new() -> ScriptSounds {
        ScriptSounds {
            objects: Vec::new(),
            delays: [0; DELAYED_KINDS.len()],
            played: Vec::new(),
            rng: PedRng(0x1A2B_3C4D),
        }
    }

    /// The sound objects the script places in the level.
    pub(super) fn set(&mut self, objects: &[crate::sounds::SoundObject]) {
        self.objects = objects.to_vec();
        self.played = vec![false; objects.len()];
        self.delays = [0; DELAYED_KINDS.len()];
    }

    /// The sounds of the objects of the level of this tick.
    ///
    /// The engine queues the sound of every object of the level on every
    /// tick, as long as the object stands near enough
    /// (`sound_obj::ProcessEffectOnlyObject_41E850`).  A sound that is a loop
    /// keeps playing; a sound that is a one-shot is queued again and again,
    /// so it never stops while the object lives.
    ///
    /// The kinds that play now and then (`gObjSoundDelayKind*`) have one
    /// delay counter for the whole level: the object that passes the check
    /// plays and the counter starts over.  The rebuild plays the object that
    /// is checked first - the first one of the script that is in range - and
    /// the sound is a one-shot, while the engine keeps its loop going until
    /// the counter runs out again.
    pub(super) fn of_tick(&mut self, player: (f32, f32)) -> ScriptSoundsOfTick {
        let mut loops = Vec::new();
        let mut events = Vec::new();
        for (index, object) in self.objects.iter().enumerate() {
            let Some(rule) = crate::sounds::rule(object.kind) else {
                // The engine has no sound for this kind.
                continue;
            };
            let distance = ((object.x - player.0).powi(2) + (object.y - player.1).powi(2)).sqrt();
            let Some(volume) = super::sound_volume(rule.volume, distance, rule.distance) else {
                // The object is too far away to be heard.
                continue;
            };
            let sound = ScriptSoundOfTick {
                entry: crate::sounds::random_entry(rule, self.rng.int(256)) as u8,
                double_rate: rule.double_rate,
                // The loudness the player hears.
                volume,
            };
            if object.instant {
                // `PLAY_INSTANT` (`objects::sound_object_type_2_279`): the
                // object is removed as soon as it is created
                // (`Object_5C::NewWithPedRefIdx_5299F0`), so the engine plays
                // the sound once.  The rebuild plays it once, at the start.
                if self.played.get(index).copied().unwrap_or(false) {
                    continue;
                }
                if let Some(slot) = self.played.get_mut(index) {
                    *slot = true;
                }
                events.push((object.x, object.y, sound));
                continue;
            }
            match rule.delay {
                None => loops.push((index, sound)),
                Some((first, last)) => {
                    let slot = DELAYED_KINDS
                        .iter()
                        .position(|delayed| *delayed == object.kind)
                        .unwrap_or(0);
                    if self.delays[slot] == 0 {
                        // The counter ran out: the object plays and the
                        // counter starts over.
                        self.delays[slot] = first + self.rng.int(last - first + 1);
                        events.push((object.x, object.y, sound));
                    } else {
                        self.delays[slot] -= 1;
                    }
                }
            }
        }
        ScriptSoundsOfTick { loops, events }
    }
}

impl MapRenderer {
    /// The sound objects the level script places (`SOUND` / `CREATE_SOUND`).
    pub fn set_script_sounds(&mut self, sounds: &[crate::sounds::SoundObject]) {
        self.script_sounds.set(sounds);
    }

    /// The gangs of the level (`GangPool` of the engine).
    ///
    /// `Map_0x370::AllocZones_4DFCA0` gives every gang zone of the map a
    /// gang, and `ScriptThread::ApplyGangInfo_504830` fills in the remap,
    /// the weapons and the car of the gang the script names.  The zones
    /// themselves are in the map, so the gangs only carry the names and the
    /// info.
    pub fn set_gangs(&mut self, gangs: crate::gangs::Gangs) {
        self.gangs = gangs;
    }

    /// The gangs of the level.
    pub fn gangs(&self) -> &crate::gangs::Gangs {
        &self.gangs
    }

    /// The gang of the zone at the tile (`Map_0x370::GetGangAtCoords_4DFB50`).
    pub(super) fn gang_at(&self, map: &GmpMap, x: i32, y: i32) -> Option<&crate::gangs::Gang> {
        self.gangs.at(map, x, y)
    }

    /// The sounds of the objects of the script of this tick.
    ///
    /// The loops are the state of the renderer, like the noise of the cars
    /// of the traffic; the sounds that play now and then are the events of
    /// the tick, like the doors.
    pub(super) fn script_sounds_of_tick(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (x, y) = (player.x, player.y);
        let sounds = self.script_sounds.of_tick((x, y));
        self.script_sound_list = sounds.loops;
        self.script_sound_events = sounds.events;
    }

    /// The sounds of the objects of the script of the level: the object and
    /// its sound.
    pub fn script_sounds(&self) -> &[(usize, ScriptSoundOfTick)] {
        &self.script_sound_list
    }

    /// The sounds of the objects of the script that play now and then, since
    /// this was called: the place and the sound.
    pub fn take_script_sound_events(&mut self) -> Vec<(f32, f32, ScriptSoundOfTick)> {
        std::mem::take(&mut self.script_sound_events)
    }
}
