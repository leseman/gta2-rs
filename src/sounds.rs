//! The sound objects of the level scripts.
//!
//! A level script places sound objects in the world with `SOUND` and
//! `CREATE_SOUND` (`ScriptThread::Handle_SOUND_DECSET_505340`):
//!
//! ```text
//! SOUND sound7 = (120.500, 22.500, 6.0) NIGHT_CLUB PLAY_FOREVER
//! ```
//!
//! The engine turns the command into an object of the model
//! `objects::sound_object_type_1_278` (`PLAY_FOREVER`) or
//! `sound_object_type_2_279` (`PLAY_INSTANT`,
//! `Object_5C::NewWithPedRefIdx_5299F0`), and `sound_obj::
//! ProcessEffectOnlyObject_41E850` plays the sound of the object kind
//! (`SCR_SOUND_DECSET::mSoundId`) while the object lives.
//!
//! Every sound of the world is played with a loudness that falls off with the
//! distance to the player (`sound_obj::VolCalc_419070` and `sound_obj::
//! CalcVolume_41A3F0`), so the loudness that the table below holds is the
//! loudness at the place of the sound, and the sound is gone at the distance
//! the table holds.
//!
//! The rules are the engine's; this module holds no audio code.

/// The number of the sound of the bank of a city, 0-based: the table is the
/// one of `Opencode/SDT player/names/samples.txt`.
pub type Sample = usize;

/// One sound object of a level script (`SCR_SOUND_DECSET`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundObject {
    /// The sound object type (`SCR_SOUND_DECSET::mSoundId`).
    ///
    /// The names of the scripting document (`GTA2 Scripting.doc`) are the
    /// ones of the table of [`rule`]: 1 = WIND, 2 = SKID, 3 = NIGHT_CLUB,
    /// 4 = BAR, ...  The engine knows more kinds than the document lists.
    pub kind: u8,
    /// The position in tiles.
    pub x: f32,
    pub y: f32,
    /// The height in tiles.
    pub z: f32,
    /// `PLAY_INSTANT` instead of `PLAY_FOREVER` (`mPlayType`).
    ///
    /// A sound that plays once switches its object off
    /// (`objects::sound_object_type_2_279`); the sound of the engine plays
    /// for as long as the object lives, which is the rest of the tick.
    pub instant: bool,
}

/// What one sound object type plays (`sound_obj::ProcessEffectOnlyObject`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoundRule {
    /// The sound of the bank of the city (`msQueueSample.mSampIdx`).
    pub entry: Sample,
    /// The loudness of the engine at the place of the sound
    /// (`msQueueSample.mnEmittingVolume`).
    pub volume: u8,
    /// How far the sound is heard (tiles, the square root of the distance the
    /// engine checks with `CalculateDistance`).
    pub distance: f32,
    /// Whether the sound is a loop (`msQueueSample.mLoopCount`).
    ///
    /// A sound that is not a loop is a one-shot that the engine queues again
    /// and again, so it starts over when it is over - a drone that never
    /// stops while the object lives.
    pub looped: bool,
    /// Whether the rate of the sample is doubled (`if (kind == 45)
    /// msQueueSample.mRate += msQueueSample.mRate`).
    pub double_rate: bool,
    /// The ticks between two plays, when the sound only plays now and then
    /// (`gObjSoundDelayKind*`).
    ///
    /// The delay of the engine is **one counter for the whole level**: only
    /// one object of a kind plays at a time.
    pub delay: Option<(u32, u32)>,
    /// The sounds that are picked at random when it plays
    /// (`manRandomTable[0] & 3 + 181` and its friends).
    pub random: Option<(Sample, Sample)>,
}

/// The rule of one sound object type, or `None` when the engine has no sound
/// for it (the kinds 1, 2, 6, 18, 22 and 25 of the document fall through the
/// switch of `sound_obj::ProcessEffectOnlyObject_41E850`).
pub fn rule(kind: u8) -> Option<SoundRule> {
    /// A loop that is played for as long as the object lives.
    const LOOP: bool = true;
    /// A one-shot that is queued again and again: a drone.
    const DRONE: bool = false;
    let rule = match kind {
        // The document calls the kind 3 the night club.
        3 => SoundRule {
            entry: 141, // SFX_NIGHTCLUB_LOOP
            volume: 90,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        4 => SoundRule {
            entry: 142, // SFX_BAR_LOOP
            volume: 70,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        5 => SoundRule {
            entry: 192, // SFX_ELECTRIC_HUM
            volume: 50,
            distance: 9.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        7 => SoundRule {
            entry: 148, // SFX_BUBBLE_1
            volume: 30,
            distance: 5.0,
            looped: LOOP,
            double_rate: false,
            delay: Some((10, 22)),
            random: None,
        },
        8 => SoundRule {
            entry: 143, // SFX_CHURCH_LOOP
            volume: 60,
            distance: 10.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        9 => SoundRule {
            entry: 144, // SFX_TEMPLE_LOOP
            volume: 60,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        10 | 14 => SoundRule {
            entry: 149, // SFX_INDUSTRIAL_MACH
            volume: 50,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        11 => SoundRule {
            entry: 228,
            volume: 50,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: Some((40, 50)),
            random: Some((228, 238)),
        },
        12 => SoundRule {
            entry: 181,
            volume: 40,
            distance: 7.5,
            looped: LOOP,
            double_rate: false,
            delay: Some((30, 120)),
            random: Some((181, 184)),
        },
        13 => SoundRule {
            entry: 146, // SFX_BANK_ALARM
            volume: 50,
            distance: 11.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        15 => SoundRule {
            entry: 174, // SFX_PORTALOO
            volume: 40,
            distance: 10.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        16 => SoundRule {
            entry: 185, // SFX_WATER_STREAM
            volume: 50,
            distance: 7.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        17 => SoundRule {
            entry: 151, // SFX_CRICKET_1
            volume: 50,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: Some((20, 40)),
            random: None,
        },
        19 => SoundRule {
            entry: 147, // SFX_PRISON_ALARM
            volume: 70,
            distance: 22.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        20 => SoundRule {
            entry: 152,
            volume: 90,
            distance: 7.5,
            looped: LOOP,
            double_rate: false,
            delay: Some((4, 14)),
            random: Some((152, 156)),
        },
        21 => SoundRule {
            entry: 157,
            volume: 50,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: Some((90, 130)),
            random: Some((157, 160)),
        },
        23 => SoundRule {
            entry: 161, // SFX_GANG_PRISON_RIOT
            volume: 90,
            distance: 17.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        24 => SoundRule {
            entry: 152,
            volume: 90,
            distance: 7.5,
            looped: LOOP,
            double_rate: false,
            delay: Some((5, 12)),
            random: Some((152, 156)),
        },
        26 => SoundRule {
            entry: 163, // SFX_CLOCK_TOWER
            volume: 40,
            distance: 5.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        27 => SoundRule {
            entry: 164, // SFX_YEEHA_BOMB
            volume: 100,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        28 => SoundRule {
            entry: 165, // SFX_BOWLING_ALLEY
            volume: 105,
            distance: 12.5,
            looped: LOOP,
            double_rate: false,
            delay: Some((0, 46)),
            random: None,
        },
        30 => SoundRule {
            entry: 166, // SFX_FAN
            volume: 50,
            distance: 2.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        32 => SoundRule {
            entry: 233,
            volume: 80,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: Some((233, 238)),
        },
        33 => SoundRule {
            entry: 57, // SFX_COUNTDOWN
            volume: 40,
            distance: 5.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        34 => SoundRule {
            entry: 167, // SFX_BOMB_TICK_SHIT
            volume: 50,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        35 => SoundRule {
            entry: 168, // SFX_DEJECTED_MUMBLE
            volume: 50,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        36 => SoundRule {
            entry: 169, // SFX_KRISHNA_CHANT
            volume: 60,
            distance: 5.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        37 => SoundRule {
            entry: 170, // SFX_CRYING
            volume: 60,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        38 => SoundRule {
            entry: 171, // SFX_ROCKET_LAUNCH_FAIL
            volume: 60,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        39 => SoundRule {
            entry: 181,
            volume: 60,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: Some((181, 184)),
        },
        40 => SoundRule {
            entry: 172, // SFX_POISONED
            volume: 60,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        41 => SoundRule {
            entry: 175, // SFX_POWER_PLANT
            volume: 70,
            distance: 10.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        42 => SoundRule {
            entry: 176, // SFX_MUMBLE
            volume: 40,
            distance: 5.0,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        43 => SoundRule {
            entry: 162, // SFX_JAZZ_LOOP
            volume: 70,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        44 => SoundRule {
            entry: 177, // SFX_COUNTRY_CLUB
            volume: 70,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        45 => SoundRule {
            entry: 192, // SFX_ELECTRIC_HUM
            volume: 40,
            distance: 2.5,
            looped: DRONE,
            double_rate: true,
            delay: None,
            random: None,
        },
        46 => SoundRule {
            entry: 303,
            volume: 60,
            distance: 12.5,
            looped: LOOP,
            double_rate: false,
            delay: Some((30, 120)),
            random: Some((303, 308)),
        },
        47 => SoundRule {
            entry: 178, // SFX_BAR_LOOP_2
            volume: 70,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        48 => SoundRule {
            entry: 179, // SFX_STRIP_CLUB
            volume: 90,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        49 => SoundRule {
            entry: 180, // SFX_TEMPLE_2
            volume: 60,
            distance: 12.5,
            looped: DRONE,
            double_rate: false,
            delay: None,
            random: None,
        },
        50 | 51 => SoundRule {
            entry: 173, // SFX_GARAGE_DOOR
            volume: 75,
            distance: 10.0,
            looped: LOOP,
            double_rate: false,
            delay: None,
            random: None,
        },
        52 => SoundRule {
            entry: 154,
            volume: 90,
            distance: 12.5,
            looped: LOOP,
            double_rate: false,
            delay: Some((45, 75)),
            random: Some((154, 156)),
        },
        _ => return None,
    };
    Some(rule)
}

/// The samples of the sounds of a kind, when it picks one at random.
///
/// The engine picks the sample of a kind that has a range of them
/// (`msQueueSample.mSampIdx = manRandomTable[0] & 3 + 181`): the rebuild
/// picks one of the same range with the random of the renderer.
pub fn random_entry(rule: SoundRule, roll: u32) -> Sample {
    match rule.random {
        Some((first, last)) => first + (roll as usize) % (last - first + 1),
        None => rule.entry,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every sound object type of the three levels has a rule: the sounds of
    /// the scripts are the sounds of the engine.
    #[test]
    fn the_levels_only_use_sound_types_that_have_a_rule() {
        for kind in [
            3u8, 4, 5, 7, 8, 9, 10, 11, 12, 14, 15, 16, 17, 26, 27, 28, 30, 41, 42, 43, 44, 45, 46,
            47, 48, 49, 51,
        ] {
            assert!(
                rule(kind).is_some(),
                "the kind {kind} has no rule in the engine"
            );
        }
    }

    /// The kinds of the document that the engine has no sound for.
    #[test]
    fn the_document_lists_kinds_without_a_sound() {
        // WIND (1), SKID (2), WORKSHOP (6), PRISON (18), PRISON_YARD (22)
        // and SHOPPING_MALL (25) fall through the switch of the engine.
        for kind in [1u8, 2, 6, 18, 22, 25] {
            assert!(rule(kind).is_none(), "the kind {kind} makes no sound");
        }
    }

    /// The night club is the loudest sound of the level and it is heard far.
    #[test]
    fn the_night_club_is_loud_and_is_heard_far() {
        let rule = rule(3).expect("the night club");
        assert_eq!(rule.entry, 141, "SFX_NIGHTCLUB_LOOP");
        assert_eq!(rule.volume, 90);
        assert_eq!(rule.distance, 12.5);
        assert!(!rule.looped, "the drone is a one-shot that never stops");
    }

    /// The vat bubbles now and then.
    #[test]
    fn the_vat_bubbles_now_and_then() {
        let rule = rule(7).expect("the vat");
        assert_eq!(rule.entry, 148, "SFX_BUBBLE_1");
        assert_eq!(rule.delay, Some((10, 22)));
        assert!(rule.looped, "the bubble is a loop that starts over");
    }

    /// The cricket and the elvis pick one of the sounds of their range.
    #[test]
    fn the_kinds_with_a_range_pick_one_of_their_sounds() {
        let cricket = rule(17).expect("the crickets");
        assert_eq!(random_entry(cricket, 0), 151);
        let elvis = rule(46).expect("the elvis");
        assert!(random_entry(elvis, 0) >= 303 && random_entry(elvis, 5) <= 308);
        let farm = rule(12).expect("the funny farm");
        assert!(random_entry(farm, 3) >= 181 && random_entry(farm, 3) <= 184);
    }

    /// The electric hum of the kind 45 sounds an octave higher.
    #[test]
    fn the_electric_hum_of_the_kind_45_is_doubled() {
        assert!(rule(45).expect("the hum").double_rate);
        assert!(!rule(5).expect("the generator").double_rate);
    }
}
