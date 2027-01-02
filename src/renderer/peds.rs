//! The pedestrian population.
//!
//! `Ped` mirrors the engine's `PedManager`: the peds spawn on the edges of
//! the view, walk the pavements, avoid each other and the cars, and can be
//! pushed aside by the player.

use super::combat::{shot_hits_wall, Throw};
use super::mesh::{angle_difference, draw_flat_sprite, sprite_layer};
use super::player::{
    FrameAnim, PlayerFrame, RUN_FRAMES, RUN_FRAME_DELAY, STANDING_FRAMES, STANDING_FRAME_DELAY,
    WALK_FRAMES, WALK_FRAME_DELAY,
};
use super::threats::{nearest_threat, THREAT_RANGE, THREAT_SAFE_DISTANCE};
use super::traffic::ai::angle_face;
use super::traffic::{DriverPed, ParkedCarSprite, TrafficState};
use super::*;
use crate::weapons::Firing;

/// The maximum number of dummies on the map
/// (`PedManager::field_0_max_dummy_chars`).
pub(super) const MAX_DUMMY_CHARS: usize = 50;

/// Ticks an off-screen pedestrian survives (`gPedOffscreenDespawnTime_678656`).
pub(super) const PED_OFFSCREEN_DESPAWN: u32 = 40;

/// The scale of the spawn jitter (`gSpawnJitterScale_678618`): 1/64 tile.
pub(super) const SPAWN_JITTER_SCALE: f32 = 1.0 / 64.0;

/// The local sprite base of each ped graphic type (`ped_graphic_type`).
///
/// `Char::field_26C_graphic_type` selects one of the three 158-sprite ped
/// sets: the civilians (0), the named characters (158) and the cops (316).
pub(super) const PED_GRAPHIC_CIVILIAN: u16 = 0;

pub(super) const PED_GRAPHIC_CHARACTER: u16 = 158;

pub(super) const PED_GRAPHIC_COP: u16 = 316;

/// The remap of the mugger (`ped_remap_mugger`): the red shirt with the
/// white sleeves.
pub(super) const PED_REMAP_MUGGER: u8 = 17;

/// `ped_remap_enum::ped_remap_fireman`.
pub(super) const PED_REMAP_FIREMAN: u8 = 14;

/// `ped_remap_enum::ped_remap_medic`.
pub(super) const PED_REMAP_MEDIC: u8 = 16;

/// `ped_remap_enum::ped_remap_army`.
pub(super) const PED_REMAP_ARMY: u8 = 4;

/// `ped_remap_enum::ped_remap_zaibatsu`.
pub(super) const PED_REMAP_ZAIBATSU: u8 = 8;

/// The remap of the naked ped: the whole body is one light skin tone.
///
/// The remap is the only thing that makes a ped naked: the shirt of the
/// sprite is drawn with the colour of the skin in this palette.
pub(super) const PED_REMAP_NAKED: u8 = 26;

/// The remap of the elvis (`ped_remap_elvis`): the white suit.
pub(super) const PED_REMAP_ELVIS: u8 = 12;

/// The remap of the car thief (`ped_remap_green_shorts`).
pub(super) const PED_REMAP_CAR_THIEF: u8 = 15;

/// `ped_remap_enum::ped_remap_red_head_redneck`.
pub(super) const PED_REMAP_RED_HEAD_REDNECK: u8 = 5;

/// `ped_remap_enum::ped_remap_blond_head_redneck`.
pub(super) const PED_REMAP_BLOND_HEAD_REDNECK: u8 = 6;

/// The remaps of the driver of a car that the player took
/// (`PedManager::SpawnRunAwayGuy`).
///
/// The engine gives the ped one of four civilian remaps: the blue dummy,
/// the light blue dummy, the t-shirt and shorts dummy and the short
/// sleeve one.
pub(super) const PED_REMAP_RUNAWAY: [u8; 4] = [18, 19, 20, 21];

/// How the dummy peds are drawn because of a cheat code.
///
/// The original game has the codes `BUCKFAST` (the dummy peds are muggers),
/// `NEKKID` (they are naked) and `LASVEGAS` (they are elvises).  There they
/// are entered before the game starts; the rebuild types them during the
/// game, so they change the peds that come after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DummyLook {
    /// `BUCKFAST` - the dummy peds are muggers: red shirt, white sleeves.
    Mugger,
    /// `NEKKID` - the dummy peds are naked: light skin.
    Naked,
    /// `LASVEGAS` - the dummy peds are elvises: white suit.
    Elvis,
}

impl DummyLook {
    /// The sprite set (graphic and remap) the peds get.
    pub fn sprite(self) -> (u16, u8) {
        match self {
            DummyLook::Mugger => (PED_GRAPHIC_CIVILIAN, PED_REMAP_MUGGER),
            DummyLook::Naked => (PED_GRAPHIC_CIVILIAN, PED_REMAP_NAKED),
            DummyLook::Elvis => (PED_GRAPHIC_CHARACTER, PED_REMAP_ELVIS),
        }
    }
}

/// The local sprite index of the walking animation within a ped set
/// (`Char_Anim_state::Walking_0`: `baseId + weapon_ofs + frame`).
pub(super) const PED_WALK_PED: usize = 0;

/// The local sprite index of the running animation
/// (`Char_Anim_state::Running_1`: `baseId + weapon_ofs + frame + 8`).
pub(super) const PED_RUN_PED: usize = 8;

/// The local sprite index of the standing animation
/// (`Char_Anim_state::Standing_2`: `baseId + 53 + frame`).
pub(super) const PED_STANDING_PED: usize = 53;

/// The sprite id offset of a ped that holds a weapon
/// (`Char::UpdateAnimState_546360`: `weapon_ofs = 37` while the ped has
/// a selected weapon, reG2 `Source/char.cpp:789`): the walk with the
/// gun is at 37, the run with the gun at 37 + 8, so an armed gang
/// member runs with its gun in its hands.
pub(super) const PED_WEAPON_OFS: usize = 37;

/// The local sprite index of the standing ped firing its weapon
/// (`Char_Anim_state::Standing_2` while attacking: `baseId + 139`,
/// reG2 `Source/char.cpp:840`).
pub(super) const PED_STANDING_FIRE_PED: usize = 139;

/// The local sprite index of the first frame of the fall of a ped that
/// was hit from the front (`Char_Anim_state::Knocked_Down_Hit_Front_15`:
/// `baseId + 65 + frame`, eight frames).
pub(super) const PED_KNOCKDOWN_FRONT_PED: usize = 65;

/// The local sprite index of the first frame of the fall of a ped that
/// was hit from behind (`Char_Anim_state::Knocked_Down_Hit_Behind_16`:
/// `baseId + 73 + frame`, eight frames).
pub(super) const PED_KNOCKDOWN_BEHIND_PED: usize = 73;

/// How many frames the fall of a knocked-down ped has
/// (`Char::UpdateAnimState_546360`, the cases 15 and 16 run the frames
/// 0..=7 and settle at the eighth).
pub(super) const KNOCKDOWN_FRAMES: usize = 8;

/// The local sprite index of the first frame of a ped that the shock
/// paralyzes (`Char_Anim_state::Electrocuted_17`: `baseId + 151 + frame`,
/// five frames).
pub(super) const PED_ELECTROCUTED_PED: usize = 151;

/// How many frames the electrocuted animation has.
pub(super) const ELECTROCUTED_FRAMES: usize = 5;

/// The ticks a character stays paralyzed by the shock before it dies
/// (`ped_state_2::electrocuted_27`: `mTimer > 100` kills it).
pub(super) const ELECTROCUTED_DEATH_TICKS: u32 = 100;

/// How far the stream of the flamethrower reaches, in tiles.
///
/// The flame shots fly at a tile a tick and die after a tick
/// (`flamethrower_bullet_195`), so the stream reaches one tile in front
/// of the gun; the muzzle sits a quarter tile ahead of the ped
/// (`kFP16Quarter_706CF4`).  The rebuild lets the shots reach a little
/// further so that the flame is a beam and not a spot at the muzzle.
pub(super) const FLAME_RANGE: f32 = 1.25;

/// The ticks a segment of the flame stream lives.
pub(super) const FLAME_STREAM_LIFE: u32 = 4;

/// How many frames the flame stream has
/// (`ParticleManager::EmitFlameStreamSegment_53F4C0`: the particles are
/// the sprites 73..78 of the object 112).
pub(super) const FLAME_STREAM_FRAMES: usize = 6;

/// The local sprite index of the body of a ped that was killed
/// (`Char_Anim_state::Lying_Pose_13` / `Lying_On_Floor_10`: `baseId + 72`,
/// the last frame of the fall from the front, and the pose the fall
/// settles into half of the time).
pub(super) const PED_LYING_13_PED: usize = 72;

/// The local sprite index of the body of a ped that was killed
/// (`Char_Anim_state::Lying_Pose_14`: `baseId + 80`).
pub(super) const PED_LYING_14_PED: usize = 80;

/// The local sprite index of the body of a ped that was killed
/// (`Char_Anim_state::Lying_Pose_19`: `baseId + 156`).
pub(super) const PED_LYING_19_PED: usize = 156;

/// The local sprite index of the body of a ped that was killed
/// (`Char_Anim_state::Lying_Pose_20`: `baseId + 157`).
pub(super) const PED_LYING_20_PED: usize = 157;

/// The local sprite index of the charred corpse of a ped that was
/// electrocuted or burned (`Char_Anim_state::Charred_Corpse_21`:
/// `baseId + 155`).
pub(super) const PED_CHARRED_PED: usize = 155;

/// The body a dead ped leaves behind (`Char_Anim_state`, the poses
/// `Char::UpdateDead_552E90` picks from).
///
/// `Char::UpdateDead_552E90` runs once when a ped dies: the ped that was
/// *knocked down* first (`Char_B4_state::Hit_From_Front_33` and
/// `Hit_From_Behind_34`) plays the fall of `Knocked_Down_Hit_Front_15`
/// (`baseId + 65 + frame`) or `Knocked_Down_Hit_Behind_16` (`baseId + 73 +
/// frame`, the ped turned by 180 degrees) and ends in a lying pose, and
/// every other death picks one of the three poses at random
/// (`gRng.get_int(3)`).  The electrocuted and the burned ped stay as the
/// charred corpse (`Ped::Kill`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Corpse {
    /// `Char_Anim_state::Lying_Pose_14` (`baseId + 80`).
    Lying14 = 0,
    /// `Char_Anim_state::Lying_Pose_19` (`baseId + 156`).
    Lying19 = 1,
    /// `Char_Anim_state::Lying_Pose_20` (`baseId + 157`).
    Lying20 = 2,
    /// `Char_Anim_state::Charred_Corpse_21` (`baseId + 155`).
    Charred = 3,
    /// `Char_Anim_state::Lying_Pose_13` (`baseId + 72`): the pose the fall
    /// from the front settles into half of the time.
    Lying13 = 4,
}

impl Corpse {
    /// The bodies of the game, in the order of their discriminant.
    pub(super) const ALL: [Corpse; 5] = [
        Corpse::Lying14,
        Corpse::Lying19,
        Corpse::Lying20,
        Corpse::Charred,
        Corpse::Lying13,
    ];

    /// How many of the bodies a kill picks from
    /// (`Char::UpdateDead_552E90`: `gRng.get_int(3)`).
    ///
    /// The three poses at the front of [`Corpse::ALL`] are the ones a
    /// killed ped leaves behind; the charred corpse is not one of them, it
    /// belongs to the electrocution.
    pub(super) const KILL_POSES: usize = 3;

    /// The local sprite index of the body
    /// (`Char::UpdateAnimState_546360`).
    pub(super) fn sprite(self) -> usize {
        match self {
            Corpse::Lying14 => PED_LYING_14_PED,
            Corpse::Lying19 => PED_LYING_19_PED,
            Corpse::Lying20 => PED_LYING_20_PED,
            Corpse::Charred => PED_CHARRED_PED,
            Corpse::Lying13 => PED_LYING_13_PED,
        }
    }

    /// The pose the fall of a knocked-down ped settles into
    /// (`Char::UpdateAnimState_546360`, the cases 15 and 16).
    ///
    /// * hit from the front (`Knocked_Down_Hit_Front_15`, `gRng.get_int(2)`):
    ///   `Lying_Pose_19` or `Lying_Pose_13`;
    /// * hit from behind (`Knocked_Down_Hit_Behind_16`, `gRng.get_int(3)` -
    ///   the ped is turned by 180 degrees first, so the fall plays the
    ///   other way round): `Lying_Pose_14`, `Lying_Pose_19` or
    ///   `Lying_Pose_20`.
    pub(super) fn fall_pose(front: bool, rng: &mut PedRng) -> Corpse {
        if front {
            // `switch (gRng.get_int(2))`: 0 → Lying_Pose_19, 1 → Lying_Pose_13.
            if rng.int(2) == 0 {
                Corpse::Lying19
            } else {
                Corpse::Lying13
            }
        } else {
            Corpse::ALL[rng.int(3) as usize]
        }
    }
}

/// How a ped died, for the body the engine leaves behind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PedDeath {
    /// A shot, a punch, a fall, a run over or the water: the body is one of
    /// the three lying poses, picked at random
    /// (`Char::UpdateDead_552E90`).
    Killed,
    /// The ped was electrocuted: it stays as the charred corpse
    /// (`Char_Anim_state::Charred_Corpse_21`, `char.cpp:6233`).
    Charred,
    /// The ped burned to death: `Ped::Kill` leaves it as the charred
    /// corpse when it dies on fire (`Ped.cpp:11671`).
    Burned,
}

impl Corpse {
    /// The body a ped that died this way leaves behind.
    pub(super) fn of_death(death: PedDeath, rng: &mut PedRng) -> Corpse {
        match death {
            PedDeath::Killed => Corpse::ALL[rng.int(Corpse::KILL_POSES as u32) as usize],
            PedDeath::Charred | PedDeath::Burned => Corpse::Charred,
        }
    }
}

/// How the ped died, for the kill score (`Ped::mDeathCause`,
/// `ped_death_cause.hpp`): the engine tells the causes apart because the
/// score of a kill depends on the way the victim died
/// (`PlayerScoreTracker::AwardPedKilledScore_592660`).  The rebuild folds
/// the weapon causes the score table treats alike (punched, bullet, bomb,
/// fire, grenade, molotov, rocket and shotgun) into [`KillCause::Weapon`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KillCause {
    /// A weapon of the player: a punch, a bullet, a rocket or the fire
    /// set by the flamethrower (`punched_10`, `bullet_11`, `fire_13` and
    /// the rest of the weapon group).
    Weapon,
    /// Run over by the car of the player (`run_over_1`).
    RunOver,
    /// Run over by the car that was stolen from the victim itself
    /// (`run_over_by_stolen_car_3`, `CarPhysics.cpp:2840`): the score of
    /// the run-over times ten.
    RunOverStolenCar,
    /// Electrocuted (`electrocuted_2`): the score of the weapon times five.
    Electrocuted,
    /// Drowned (`drowned_5`): a flat fifty points, and only when the ped
    /// had a killer (`Char::DrownPed` writes the cause the ped carries).
    Drowned,
}

impl KillCause {
    /// The engine's `ped_death_cause` of the kill (`Ped::mDeathCause`),
    /// for the bonus events (the bonus rules filter by the death cause
    /// and its groups).  The rebuild folds the weapon causes the score
    /// table treats alike into [`KillCause::Weapon`]; the fold keeps the
    /// bonus tracker's weapon group matching (`any_weapon_22`), while a
    /// rule that names one weapon cause of the group matches the fold's
    /// `bullet_11` representative - a documented simplification.
    pub(super) fn engine_death_cause(self) -> i32 {
        match self {
            KillCause::Weapon => crate::script::bonus_filters::DEATH_CAUSE_BULLET,
            KillCause::RunOver => crate::script::bonus_filters::DEATH_CAUSE_RUN_OVER,
            KillCause::RunOverStolenCar => {
                crate::script::bonus_filters::DEATH_CAUSE_RUN_OVER_STOLEN
            }
            KillCause::Electrocuted => crate::script::bonus_filters::DEATH_CAUSE_ELECTROCUTED,
            KillCause::Drowned => crate::script::bonus_filters::DEATH_CAUSE_DROWNED,
        }
    }
}

/// The data of a kill credited to the player (`AwardPedKilledScore`):
/// the victim's kind and gang for the kill score, and its gang,
/// occupation and remap for the bonus events (the bonus rules filter
/// by them).
#[derive(Debug, Clone)]
pub(in crate::renderer) struct PedKill {
    pub kind: PedKind,
    pub has_gang: bool,
    pub gang: Option<String>,
    pub occupation: i16,
    pub remap: u8,
    pub cause: KillCause,
}

impl PedKill {
    /// The occupation the bonus event reports (`pVictim->get_occupation`):
    /// the script's occupation when the ped carries one, otherwise the
    /// occupation its kind names - the zone-spawned cops, the crews and
    /// the emergency occupants do not carry a script occupation.
    fn bonus_occupation(&self) -> i32 {
        use crate::renderer::traffic::CrewKind;
        if self.occupation != 0 {
            return self.occupation as i32;
        }
        match self.kind {
            PedKind::Cop | PedKind::Crew(CrewKind::Police) => 24, // police
            PedKind::Crew(CrewKind::Swat) => 25,                  // swat
            PedKind::Crew(CrewKind::Fbi) => 26,                   // fbi
            PedKind::Crew(CrewKind::Army) => 27,                  // army_army
            PedKind::Emergency(EmergencyOccupant::Cop) => 24,
            PedKind::Emergency(EmergencyOccupant::Fireman) => 38, // fireman
            PedKind::Emergency(EmergencyOccupant::Paramedic) => 23,
            PedKind::Emergency(EmergencyOccupant::Army) => 27,
            PedKind::Elvis => 22,                               // elvis
            PedKind::RobbedDriver => 10,                        // robbed_driver_10
            _ => crate::script::bonus_filters::OCCUPATION_NONE, // no_occupation
        }
    }

    /// The bonus event of the kill (`ProcessBonusEvent(ped_killed_0, ...)`):
    /// the victim's occupation, gang and remap, and the cause of its death
    /// mapped to the engine's death causes.  The killer's car is not
    /// tracked here (the alternate model stays `none`) - a documented
    /// simplification.
    fn bonus_event(&self) -> crate::script::BonusEvent {
        crate::script::BonusEvent {
            event_type: 0, // ped_killed
            car_model: crate::script::bonus_filters::CAR_MODEL_NONE,
            occupation: self.bonus_occupation(),
            gang: self.gang.clone(),
            remap: self.remap as i16,
            death_cause: self.cause.engine_death_cause(),
            alt_car_model: crate::script::bonus_filters::CAR_MODEL_NONE,
        }
    }
}

/// The ticks the blame of a hit lives (`Ped::mKillerIdTimer = 50`): a ped
/// that dies while its timer runs is credited to the hit that set it, and
/// the timer counts down one a tick (`Ped::UpdateKillerIdTimer_469030`),
/// except while the ped flies the lethal fall (`knocked_fatal_26`).
pub(super) const BLAME_TICKS: u32 = 50;

/// The class of a victim for the kill score (`PlayerScoreTracker::
/// AwardPedKilledScore_592660`: the occupation of the victim, with a
/// member of a gang of its own row).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum VictimClass {
    /// The law: the walking cop, the police crews, the paramedics and the
    /// firemen (`ped_ocupation_enum::police`, `walking_guard_29`,
    /// `paramedic_23`, `fireman`).
    Cop,
    /// The SWAT (`swat`, `walking_swat_guard_30`).
    Swat,
    /// The FBI (`fbi`).
    Fbi,
    /// The army (`army_army`, `walking_army_guard_31`, the tank crews).
    Army,
    /// An Elvis of the chain: a flat hundred points whatever the cause.
    Elvis,
    /// The mugger (`mugger`).
    Mugger,
    /// The car thief (`car_thief`).
    CarThief,
    /// A member of a gang that is not the killer's gang.
    Gang,
    /// Anybody else: the civilians.
    Civilian,
}

/// The class of a victim for the kill score.
pub(super) fn victim_class(kind: PedKind, has_gang: bool) -> VictimClass {
    match kind {
        PedKind::Cop | PedKind::Crew(crate::renderer::traffic::CrewKind::Police) => {
            VictimClass::Cop
        }
        PedKind::Emergency(
            EmergencyOccupant::Cop | EmergencyOccupant::Fireman | EmergencyOccupant::Paramedic,
        ) => VictimClass::Cop,
        PedKind::Crew(crate::renderer::traffic::CrewKind::Swat) => VictimClass::Swat,
        PedKind::Crew(crate::renderer::traffic::CrewKind::Fbi)
        | PedKind::Emergency(EmergencyOccupant::Fbi) => VictimClass::Fbi,
        PedKind::Crew(crate::renderer::traffic::CrewKind::Army)
        | PedKind::Emergency(EmergencyOccupant::Army) => VictimClass::Army,
        PedKind::Elvis => VictimClass::Elvis,
        PedKind::Mugger => VictimClass::Mugger,
        PedKind::CarThief => VictimClass::CarThief,
        _ if has_gang => VictimClass::Gang,
        _ => VictimClass::Civilian,
    }
}

/// The base score of a kill (`PlayerScoreTracker::AwardPedKilledScore`,
/// `PlayerScoreTracker.cpp:631`): by the class of the victim and the
/// cause of its death, before the kill-chain multiplier (and the mission
/// multiplier, which the rebuild does not model - always one).
pub(super) fn kill_score(class: VictimClass, cause: KillCause) -> u32 {
    // An Elvis is a flat hundred whatever killed him (`score = 100` set by
    // the occupation, before the cause table).
    if class == VictimClass::Elvis {
        return 100;
    }
    match cause {
        KillCause::Weapon => match class {
            VictimClass::Gang => 50,
            VictimClass::Cop => 200,
            VictimClass::Army => 500,
            VictimClass::Swat => 300,
            VictimClass::Fbi => 400,
            VictimClass::Mugger | VictimClass::CarThief => 40,
            VictimClass::Civilian | VictimClass::Elvis => 20,
        },
        KillCause::RunOver => match class {
            VictimClass::Gang => 20,
            VictimClass::Cop => 100,
            VictimClass::Army => 250,
            VictimClass::Swat => 150,
            VictimClass::Fbi => 200,
            VictimClass::Mugger | VictimClass::CarThief => 20,
            VictimClass::Civilian | VictimClass::Elvis => 10,
        },
        KillCause::Electrocuted => match class {
            VictimClass::Gang => 200,
            VictimClass::Cop => 500,
            VictimClass::Army => 1250,
            VictimClass::Swat => 750,
            VictimClass::Fbi => 1000,
            VictimClass::Mugger | VictimClass::CarThief => 100,
            VictimClass::Civilian | VictimClass::Elvis => 50,
        },
        KillCause::RunOverStolenCar => match class {
            VictimClass::Gang => 200,
            VictimClass::Cop => 1000,
            VictimClass::Army => 2500,
            VictimClass::Swat => 1500,
            VictimClass::Fbi => 2000,
            VictimClass::Mugger | VictimClass::CarThief => 200,
            VictimClass::Civilian | VictimClass::Elvis => 100,
        },
        // The blast cause (`explosion_4`, a flat twenty) never arises:
        // the rebuild's explosions are only drawn and damage no ped.
        KillCause::Drowned => 50,
    }
}

/// How long a pedestrian stays lying on the ground after a knockdown that
/// did not kill it (`Char::UpdateStates`, `ped_state_2::lying_on_floor_22`:
/// `mLyingOnFloorTimer = 60` for a ped that is not the player).
pub(super) const PED_LYING_TIME: u32 = 60;

/// How long the player stays lying on the ground after a knockdown
/// (`mLyingOnFloorTimer = 20` for `ped_type::player_2`).
pub(super) const PLAYER_LYING_TIME: u32 = 20;

/// The car speed bands of a car-ped impact (`Char::HandleCarImpact_5538A0`,
/// in tiles per logic tick): under `CAR_PUSH_SPEED` the ped is pushed and
/// recovers, a dummy ped dies from `CAR_PUSH_SPEED` on, and from
/// `CAR_KILL_SPEED` on every ped dies.
pub(super) const CAR_PUSH_SPEED: f32 = 0.1;

/// The middle band of a car-ped impact (`kFpPoint2_6FD82C`).
pub(super) const CAR_MID_SPEED: f32 = 0.2;

/// From this car speed every ped that is hit dies (`kFpPoint3_6FD830`).
pub(super) const CAR_KILL_SPEED: f32 = 0.3;

/// The least impact speed of a car-ped hit (`sRunOrJumpSpeed` = 4/64 of a
/// tile): the engine floors the impact velocity to it before it spawns
/// the pushed object.
pub(super) const CAR_MIN_IMPACT_SPEED: f32 = 4.0 / 64.0;

/// How long the forced stop of a traffic car lasts after it hit a ped
/// (`CarAI::mForcedStopTimer = 100` for a dummy driver).
pub(super) const CAR_FORCED_STOP_TICKS: u32 = 100;

/// How much the fall speed of a shoved ped grows per tick, in tiles per
/// logic tick squared (`kFpPoint01_6FD9A0`, the falling update of
/// `char.cpp`).
pub(super) const SHOVE_GRAVITY: f32 = 0.01;

/// How much of its horizontal speed a shoved ped keeps per tick (the
/// friction of the `ped_pushed_110` object).
pub(super) const SHOVE_FRICTION: f32 = 0.9;

/// The local sprite index of the first frame of the lethal fall
/// (`Char_Anim_state::Lethal_Fall_12` / `Normal_Fall_11`:
/// `baseId + 81 + frame`, seventeen frames).
pub(super) const PED_FALL_PED: usize = 81;

/// How many frames the fall of a ped that a car hit has.
pub(super) const FALL_FRAMES: usize = 17;

/// What happens to a ped (or the player) that a car shoved when the shove
/// ends (`Char::HandleCarImpact_5538A0` picks the next state).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShoveOutcome {
    /// The ped slides with the car and gets up at once
    /// (`ped_state_2::knocked_recover_24`).
    Recover,
    /// The ped lands and lies on the ground (`knocked_down_25` into
    /// `lying_on_floor_22`), then gets up.
    Down,
    /// The ped lands and dies (`knocked_fatal_26` into `Ped::Kill`).
    Fatal,
}

/// A ped (or the player) that a car hit and shoved along
/// (`Char::HandleCarImpact_5538A0` attaches the ped to a `ped_pushed_110`
/// moving object) - it flies or slides in the lethal fall
/// (`Char_Anim_state::Lethal_Fall_12`, `baseId + 81 + frame`) and ends as
/// its [`ShoveOutcome`] says.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Shoved {
    /// The horizontal velocity, in tiles per logic tick.
    pub(super) vx: f32,
    /// The horizontal velocity, in tiles per logic tick.
    pub(super) vy: f32,
    /// The vertical velocity, in tiles per logic tick (positive up).
    pub(super) vz: f32,
    /// The frame of the fall, 0..17 (17 frames, capped at the last one).
    pub(super) frame: u8,
    /// Ticks in the current fall frame (`field_70_frame_timer`).
    pub(super) frame_timer: u32,
    /// How long the shove has run (the engine gives it up after 300 ticks
    /// and kills the ped - `mTimeout`).
    pub(super) age: u32,
    /// What happens when the shove stops.
    pub(super) outcome: ShoveOutcome,
    /// The car was driven by the player: a death costs the respect of the
    /// gang of the ped (`Ped::ApplyGangRespectForKill_46F680`, the run
    /// over).
    pub(super) by_player: bool,
    /// The highest point of the flight (tiles): the fall damage of the
    /// landing measures the drop from here (`Player::tick_shove`, **a
    /// rebuild extension** - the engine deals no fall damage for a shove).
    /// The shoves of the peds never read it; the launch of the blast
    /// tracks it.
    pub(super) peak_z: f32,
}

impl Shoved {
    /// A shove with the given velocities.
    pub(super) fn new(vx: f32, vy: f32, vz: f32, outcome: ShoveOutcome, by_player: bool) -> Self {
        Self {
            vx,
            vy,
            vz,
            frame: 0,
            frame_timer: 0,
            age: 0,
            outcome,
            by_player,
            // The flight has not started: the first tick of the shove
            // measures its height (`Player::tick_shove`).
            peak_z: f32::MIN,
        }
    }

    /// Advance the fall by one logic tick
    /// (`Char::UpdateAnimState_546360`, the cases 11 and 12: the frame
    /// delay is 1, every frame shows for two ticks, capped at the last
    /// frame).
    pub(super) fn tick(&mut self) {
        self.age += 1;
        if (self.frame as usize) < FALL_FRAMES - 1 {
            self.frame_timer += 1;
            if self.frame_timer > 1 {
                self.frame_timer = 0;
                self.frame += 1;
            }
        }
    }
}

/// A ped that walked off a ledge and is falling
/// (`ped_state_2::falling_19`, `Char::UpdateWalking_54C7E0` start_falling
/// and the falling case of `Char::UpdateStates`, reG2
/// `Source/char.cpp:3480` and `:6021`): it keeps the horizontal speed it
/// walked with, its vertical speed grows by `FALL_Z_ACCEL` a tick to
/// `FALL_Z_SPEED_MAX`, and it plays the fall frames (`baseId + 81`,
/// every two ticks, capped at frame 16 like [`Shoved::tick`]).  Frames
/// 10 to 13 of the fall hurt (`TakeDamage(4)` a tick,
/// `Source/char.cpp:1529`); reaching frame 14 turns the fall lethal -
/// the ped dies where it lands (`Source/char.cpp:1551`, `:6049`).
#[derive(Debug, Clone, Copy)]
pub(super) struct Falling {
    /// The vertical speed, in tiles per logic tick (downward).
    pub(super) z_speed: f32,
    /// The horizontal drift speed it walked off with, in tiles per
    /// logic tick (`mFallSpeed = mVelocity`).
    pub(super) horiz_speed: f32,
    /// The frame of the fall, 0..17.
    pub(super) frame: u8,
    /// Ticks in the current fall frame (`mFrameTimer`).
    pub(super) frame_timer: u32,
}

impl Falling {
    /// A fall starting from a walk or run at `horiz_speed` tiles a tick.
    pub(super) fn new(horiz_speed: f32) -> Self {
        Self {
            z_speed: 0.0,
            horiz_speed,
            frame: 0,
            frame_timer: 0,
        }
    }

    /// Advance the fall animation by one logic tick (the frame delay is
    /// 1: a frame shows for two ticks, capped at the last one).
    pub(super) fn tick_frame(&mut self) {
        if self.frame < 16 {
            self.frame_timer += 1;
            if self.frame_timer > 1 {
                self.frame_timer = 0;
                self.frame += 1;
            }
        }
    }
}

/// The ticks the corpse of the player stays on the ground before the
/// player comes back at the hospital (`Player::Wasted`:
/// `mDeathCountdown = 70`).
pub(super) const PLAYER_DEATH_TICKS: u32 = 70;

/// A ped that was knocked down: it plays the fall
/// (`Char_Anim_state::Knocked_Down_Hit_Front_15` or `_Behind_16`), lies in
/// the pose the fall settles into, and - when the hit did not kill it -
/// gets up again after `lying_left` ticks
/// (`ped_state_2::lying_on_floor_22`, `Char::UpdateStates`).
///
/// A fatal knockdown (a lethal hit from the front or from behind) is the
/// same fall inside `Char::UpdateDead_552E90`: the ped slides backwards
/// while it falls and stays as the pose - its `corpse`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Knockdown {
    /// Hit from the front (`Char_B4_state::Hit_From_Front_33`): the fall
    /// plays the frames `baseId + 65 + frame` and settles into
    /// `Lying_Pose_19` or `Lying_Pose_13`.  From behind
    /// (`Hit_From_Behind_34`): the ped is turned by 180 degrees first, the
    /// fall plays `baseId + 73 + frame` and settles into one of the three
    /// poses of a kill.
    pub(super) front: bool,
    /// The frame of the fall, 0..8; 8 is the settled pose.
    pub(super) frame: u8,
    /// Ticks in the current fall frame (`Char::field_70_frame_timer`).
    pub(super) frame_timer: u32,
    /// The ticks left lying on the ground before getting up; unused for a
    /// fatal knockdown.
    pub(super) lying_left: u32,
    /// The hit killed the ped: the fall ends in the corpse and there is no
    /// getting up.
    pub(super) fatal: bool,
    /// The pose the fall settles into (`Corpse::fall_pose`).
    pub(super) pose: Corpse,
}

impl Knockdown {
    /// A knockdown that starts to fall from `front`.
    pub(super) fn new(front: bool, lying_left: u32, fatal: bool, pose: Corpse) -> Self {
        Self {
            front,
            frame: 0,
            frame_timer: 0,
            lying_left,
            fatal,
            pose,
        }
    }

    /// The fall has settled into the pose.
    pub(super) fn settled(&self) -> bool {
        self.frame as usize >= KNOCKDOWN_FRAMES
    }

    /// Advance the fall by one logic tick
    /// (`Char::UpdateAnimState_546360`, the cases 15 and 16).
    ///
    /// The frame advances when the frame timer passes the frame delay -
    /// 4 ticks for the frames 0..6, 3 ticks from frame 6 (`FrameDelay`):
    /// a frame is shown for 5 ticks, the last two for 4.
    pub(super) fn tick(&mut self) {
        if self.settled() {
            return;
        }
        self.frame_timer += 1;
        let delay = if self.frame > 5 { 3 } else { 4 };
        if self.frame_timer > delay {
            self.frame_timer = 0;
            self.frame += 1;
        }
    }
}

/// The pedestrian variants `SpawnPedestrianAt_46E380` can create.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PedKind {
    /// An ordinary civilian (`ped_type::dummy_3`, `graphic_type::civilian_0`).
    Dummy,
    /// A member of the gang of the zone (`ped_class::gang_member_1`,
    /// `ped_type::special_ped_4`, `graphic_type::character_1`) or, after four
    /// of them are alive, a gang dummy (`ped_class::gang_dummy_0`): the same
    /// remap and the same art.  The engine only arms the first four
    /// (`gNumberArmedGangMembers < 4`); the rebuild arms those four and lets
    /// the unarmed gang dummies fight with their fists.
    ///
    /// A tile outside every gang zone gives the ordinary dummy
    /// (`ped_graphic_type::civilian_0`, one of the four dummy colours).
    Gang,
    /// The one mugger of the level (`ped_remap_mugger`, civilian art).
    Mugger,
    /// The one car thief of the level (`ped_remap_green_shorts`).
    CarThief,
    /// The leader of an elvis chain
    /// (`ped_remap_elvis`, `graphic_type::character_1`) followed by
    /// `ELVIS_FOLLOWERS` elvises.
    Elvis,
    /// The one walking cop (`graphic_type::cop_2`, `ped_remap_blue_police`).
    Cop,
    /// A customer of the bus (`ped_ocupation_enum::bus_customer_8`).
    ///
    /// A pedestrian that stands at a bus stop decides once in ten to take the
    /// bus (`Ped::EnterPublicTransport_45EE70`); it walks to its stop and
    /// waits there until it gets into the bus or the bus drives on.  It wears
    /// the look of an ordinary pedestrian.
    BusCustomer,
    /// A customer of the train (`ped_ocupation_enum::train_customer_9`).
    ///
    /// A pedestrian that stands on the platform of a train station decides
    /// once in ten to take the train (`Ped::EnterPublicTransport_45EE70`,
    /// the objective `wait_for_train_29`); it waits on the platform and
    /// walks to the door of the coach when the train boards its passengers
    /// (`enter_train_37`).  It wears the look of an ordinary pedestrian.
    TrainCustomer,
    /// A pedestrian that wants a taxi (`ped_ocupation_enum::
    /// taxi_customer_7`, `Ped::TaxiCustomer_AI`, reG2 `Source/Ped.cpp:
    /// 3154`): it walks until a free taxi - a taxi with a driver, its
    /// engine on, no passenger and no fire (`TaxiList::PushTaxi`,
    /// reG2 `Source/Car.cpp:6110`) - comes within two tiles, hails it
    /// (the taxi halts), walks to it and rides in it until the taxi
    /// stands for 150 ticks, burns, loses its driver or is destroyed.
    /// It wears the look of the ordinary pedestrian it was.
    TaxiCustomer,
    /// The driver of a car that the player took away from him
    /// (`PedManager::SpawnRunAwayGuy`).
    ///
    /// The engine spawns a civilian with the occupation
    /// `ped_ocupation_enum::robbed_driver_10` and the threat reaction
    /// `threat_reaction_enum::run_away_3`: the driver gets out of the car
    /// and runs away from the thief.
    RobbedDriver,
    /// The driver of an emergency vehicle that the player took
    /// ([`EmergencyOccupant`]).
    Emergency(EmergencyOccupant),
    /// A member of a police crew on foot
    /// (`ped_ocupation_enum::police` and following): the crew of a
    /// pursuing car that left its car to hunt the criminal on foot
    /// (`objectives_enum::kill_char_on_foot_20`), or that the player took
    /// the car away from.  He hunts the player, shoots at him and busts
    /// him on the punch (`Ped.cpp:9652`).
    Crew(crate::renderer::traffic::CrewKind),
}

/// The crew of an emergency vehicle.
///
/// The emergency vehicles of the engine do not have a dummy driver: the
/// police put a police crew into their cars (`Police::SpawnCrewInCar`:
/// the occupation `ped_ocupation_enum::police`), the fire brigade puts a
/// firefighter into the fire engine (`Firefighter::Update`: the occupation
/// `ped_ocupation_enum::fireman`) and the ambulance service puts a
/// paramedic into the ambulance (`AmbulanceTask::SpawnParamedicCrew`: the
/// occupation `ped_ocupation_enum::paramedic_23`).  The rebuild gives the
/// driver of such a car the same look, so the player sees a cop, a
/// firefighter or a paramedic leave the vehicle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EmergencyOccupant {
    /// A police officer (`ped_ocupation_enum::police`): the remap
    /// `ped_remap_blue_police` and the art of the cops
    /// (`ped_graphic_type::cop_2`).
    Cop,
    /// A firefighter (`ped_ocupation_enum::fireman`): the remap
    /// `ped_remap_fireman` and the civilian art
    /// (`ped_graphic_type::civilian_0`).
    ///
    /// The engine sets only the occupation of the fireman
    /// (`Firefighters.cpp:171`) and leaves the art of the ped at its
    /// default; the rebuild gives the ped the remap of the engine
    /// (`ped_remap_enum::ped_remap_fireman`), so the player sees a
    /// fireman leave the fire engine (a rebuild extension).
    Fireman,
    /// A paramedic (`ped_ocupation_enum::paramedic_23`): the remap
    /// `ped_remap_medic` and the civilian art
    /// (`ped_graphic_type::civilian_0`).
    Paramedic,
    /// A soldier (`ped_remap_army` and the art of the cops
    /// `ped_graphic_type::cop_2`): the crew of the APC, the jeeps, the SWAT
    /// van and the tank.
    ///
    /// The engine gives the stolen APC, jeep and tank a driver in the army
    /// colours (`char.cpp:1062`: `ped_graphic_type::cop_2` and
    /// `ped_remap_army`).
    Army,
    /// An agent of the FBI (`ped_ocupation_enum::fbi`): the remap
    /// `ped_remap_zaibatsu` and the art of the characters
    /// (`ped_graphic_type::character_1`); `Police::SpawnCrewInCar` gives
    /// the FBI crew that look.
    Fbi,
}

impl EmergencyOccupant {
    /// The sprite set (graphic type and remap) of the occupant.
    ///
    /// The engine's emergency peds: `Ped::mGraphicType` and `Ped::mRemap`.
    pub fn sprite(self) -> (u16, u8) {
        match self {
            EmergencyOccupant::Cop => (PED_GRAPHIC_COP, 0),
            EmergencyOccupant::Fireman => (PED_GRAPHIC_CIVILIAN, PED_REMAP_FIREMAN),
            EmergencyOccupant::Paramedic => (PED_GRAPHIC_CIVILIAN, PED_REMAP_MEDIC),
            EmergencyOccupant::Army => (PED_GRAPHIC_COP, PED_REMAP_ARMY),
            EmergencyOccupant::Fbi => (PED_GRAPHIC_CHARACTER, PED_REMAP_ZAIBATSU),
        }
    }
}

/// The occupant of an emergency vehicle, by the model of the vehicle.
///
/// The emergency vehicles of the engine (`sound_obj::
/// IsPoliceOrServiceVehicle_57F090`): the police car, the fire engine, the
/// ambulance, the SWAT van, the FBI car and the military vehicles.
pub(super) fn emergency_occupant(model: u16) -> Option<EmergencyOccupant> {
    use crate::cars::models;
    match model {
        models::COPCAR => Some(EmergencyOccupant::Cop),
        models::FIRETRUK => Some(EmergencyOccupant::Fireman),
        models::MEDICAR => Some(EmergencyOccupant::Paramedic),
        models::SWATVAN | models::APC | models::GUNJEEP | models::JEEP | models::TANK => {
            Some(EmergencyOccupant::Army)
        }
        models::EDSELFBI => Some(EmergencyOccupant::Fbi),
        _ => None,
    }
}

/// The elvis chain: the leader plus the number of followers
/// (`SpawnPedChainGroupAt_46DB90` spawns 12 elvises with 5 followers).
pub(super) const ELVIS_FOLLOWERS: usize = 5;

/// How far behind the leader each follower trails, in tiles
/// (`kFpPoint1_678480 * (i + 1)` = 0.1, 0.2, ... tiles).
pub(super) const ELVIS_FOLLOW_OFFSET: f32 = 0.1;

/// Within this Chebyshev distance of the ped ahead, an Elvis follower
/// stands still (`Ped::FollowTargetStateMachine`: below 3/16 tile the
/// follower stops, `Ped.cpp:9303`).
pub(super) const ELVIS_STAND_DISTANCE: f32 = 3.0 / 16.0;

/// At most one elvis leader may be alive at a time
/// (`gNumberElvisLeadersSpawned_6787CC`).
pub(super) const MAX_ELVIS_LEADERS: usize = 1;

/// The elvis roll is `rng(50) == 25`, i.e. a 1-in-50 chance of elvis
/// instead of a dummy once the elvis ratio range is hit.
pub(super) const ELVIS_CHAIN_CHANCE_DEN: u32 = 50;

pub(super) const ELVIS_CHAIN_CHANCE_NUM: u32 = 25;

/// Ticks a dead body stays on the ground before being removed.
pub(super) const PED_BODY_TIME: u32 = 400; // ~13 seconds at 30 Hz

/// Half of the collision box of a ped - and of the player.
///
/// The engine's dummy peds get a collision shape of `gDummyW` x `gDummyW`
/// tiles (`kFpPoint2_678488` = 0.2) and the player the same size
/// (`gCharB4_WorldCollisionOffset_6FD8D8`), so two peds bump into each
/// other when their centres are less than 0.2 tiles apart.
pub(super) const PED_HALF_SIZE: f32 = 0.1;

/// The reach of a punch: the centres of the puncher and the ped must be
/// closer than a quarter tile in both axes (`Ped::FindNearbyPed`:
/// `MaxAbsDistance < kFpQuarter`, reG2 `Source/Ped.cpp:6763`).
pub(super) const PUNCH_REACH: f32 = 0.25;

/// How far a ped looks ahead of itself before it walks into a tile.
///
/// `Char::UpdateWalking_54C7E0` moves the ped by a `radius` of three thirty
/// seconds of a tile (`kFpThreeThirtySeconds` = 3/32) along its heading and
/// asks `Char::CanMoveToTile_54C580` for the tile that point is in: the
/// step is refused when the front of the ped would already stand in a tile
/// that it cannot enter.  A ped whose centre is at a wall would otherwise
/// have half of its body inside the wall, because the ped is 0.2 tiles
/// wide (`gDummyW`, `kFpPoint2_678488`).
pub(super) const PED_WALL_PADDING: f32 = 3.0 / 32.0;

/// How far the driver of a car that the player took runs away from the
/// car (`threat_reaction_enum::run_away_3`).
///
/// The engine runs while the threat is near; the rebuild runs until the
/// driver is this far away from the car.
pub(super) const PED_FLEE_DISTANCE: f32 = 4.0;

/// The ticks the driver of a car that the player took keeps his behaviour
/// while he runs away.
pub(super) const PED_FLEE_TICKS: u32 = 100;

/// The speed of the repulsion, in tiles per logic tick.
///
/// `k_CollisionRepulsionSpeed_6FD7BC` (1/32 of a tile).
pub(super) const PED_REPULSION_SPEED: f32 = 1.0 / 32.0;

/// The ticks a repulsion lasts (`Char::field_6A_repulsion_timer` = 4).
pub(super) const PED_REPULSION_TIME: u32 = 4;

/// How far a gang member searches for the player it is angry about, in
/// tiles.
///
/// The engine gives the members of a gang the threat search
/// `threat_search_enum::line_of_sight_1` (`Char_Pool.cpp:916`): they see
/// the player when a wall does not stand between the two.  The distance is
/// a choice of the rebuild, so that a gang does not shoot at the player
/// over the whole map.
pub(super) const GANG_ATTACK_RANGE: f32 = 12.0;

/// The ticks a gang member keeps hunting the player before it may choose a
/// new behaviour (`Ped::set_objective_timer`).
///
/// The hunt itself lasts while the player stays in the line of sight of the
/// ped, so this is only the longest the ped walks without a new decision.
pub(super) const GANG_CHASE_TICKS: u32 = 30;

/// The ticks between two throws of a gang member.
///
/// The engine lets the reload of the thrown weapon decide
/// (`Weapon::field_2_reload_timer`, 4 ticks for the player's
/// `ChuckThrowable_5E34B0`); the rebuild gives the ped a slower rhythm so
/// that the molotovs and the grenades of a gang are not a wall of fire.
pub(super) const GANG_THROW_DELAY: u32 = 40;

/// The ticks between two punches of a gang member that reached the player.
///
/// The engine's punch cycle is the punch animation
/// (`Char_Anim_state::Punching_4`, eight frames); the rebuild peds have no
/// punch animation of their own, so the delay is the rhythm only.
pub(super) const GANG_PUNCH_DELAY: u32 = 20;

/// The ticks a fighter fights back without seeing its target before it
/// gives up (`Ped::mTargetUnseenCounter`, the give-up of the fighters:
/// the unseen counter passes fifteen, reG2 `Source/Ped.cpp:5731`).
pub(in crate::renderer) const FIGHT_GIVEUP_TICKS: u32 = 15;

/// The speed a car may have for a car thief to enter it, in tiles per
/// logic tick (`Ped::CarThief_AI`: the entry needs the car slower than
/// `kFpPoint2`, reG2 `Source/Ped.cpp:3039`).  A faster car is only
/// followed.
const THIEF_ENTER_SPEED: f32 = 0.2;

/// How far a car thief looks for a car to steal, in tiles
/// (`CarManager::GetNearestEnterableCarFromCoord`).
const THIEF_SEEK_RANGE: f32 = 16.0;

/// How far a car thief follows its target car before it gives up, in
/// tiles.
const THIEF_LOSE_RANGE: f32 = 24.0;

/// How near a free taxi must come before a taxi customer hails it, in
/// tiles (Chebyshev; `Ped::TaxiCustomer_AI` hails the taxi of
/// `TaxiList::GetTaxiNear` when the distance is under `kFpTwo`,
/// reG2 `Source/Ped.cpp:3177`).
const TAXI_HAIL_RANGE: f32 = 2.0;

/// The ticks a taxi must stand still before its passenger gets out and
/// flees the driver (`Ped::TaxiCustomer_AI`: the objective timer of
/// `time_waited_in_car_31` counts the stopped ticks - a moving taxi
/// resets it - and at 150 the customer takes the objective
/// `flee_char_always_once_car_stopped_6`, reG2 `Source/Ped.cpp:3281`).
const TAXI_STOP_EXIT_TICKS: u32 = 150;

/// The distance at which a mugger punches its victim, in tiles
/// (Chebyshev; the engine's melee reaches a quarter of a tile,
/// `Ped.cpp:9531` - the rebuild gives the mugger a little more room so
/// it can reach a walking player).
const MUG_PUNCH_RANGE: f32 = 0.6;

/// How far a mugger looks for the player to mug, in tiles.
const MUG_SEEK_RANGE: f32 = 12.0;

/// The ticks between two punches of a mugger (`Ped::mMugCount` grows
/// with every landed punch).
const MUG_PUNCH_DELAY: u32 = 20;

/// The money a mugger takes with every punch, in dollars
/// (`Ped::AddScore(-10)`, `Ped.cpp:9573`).
const MUG_STEAL: u32 = 10;

/// The punches of a full mugging: the tenth punch passes the objective
/// (`mMugCount > 9`, `Ped.cpp:9575`).
const MUG_PUNCHES: u32 = 10;

/// Is the car a car thief may steal?  The engine validates the nearest
/// car it finds (`Ped::CarThief_AI`, reG2 `Source/Ped.cpp:3039`): not
/// the player's, not a train, not a police car, not a bus, no
/// passengers - and a car of the dummy driver type
/// (`ped_type::dummy_3`): the traffic cars and the gang cars that drive
/// with an AI driver (`Car::SpawnDriverPed`).  A parked car of the level
/// script is a different type (`ped_type::special_ped_4`,
/// `ScriptThread::SCRCMD_PARKED_CAR_DECSET`): **the engine's thief
/// never steals a parked car** - it jacks the cars that drive by.  In
/// the rebuild a car that drives with an AI driver is a car with a
/// [`crate::renderer::traffic::TrafficState`].
fn is_thief_target(car: &ParkedCarSprite) -> bool {
    use crate::cars::models;
    car.traffic.is_some()
        && !car.damage.is_destroyed()
        && !models::is_train_model(car.model)
        && !models::is_police_or_service_vehicle(car.model)
        && car.model != models::BUS
}

/// The speed of a car, in tiles per logic tick; a car without physics
/// stands still.
fn car_speed(car: &ParkedCarSprite) -> f32 {
    car.physics.as_ref().map_or(0.0, |physics| physics.speed())
}

/// The index of the nearest car a thief considers within `range` tiles
/// (`CarManager::GetNearestEnterableCarFromCoord_444FA0`, the Manhattan
/// distance of the engine), or `None`.  The search keeps the filters of
/// the engine's search: not the car of the player, not wrecked
/// (`IsMaxDamage`), not too fast, in range.  Whether the thief may
/// steal the car is **not** decided here: the engine looks at the
/// nearest car and validates it afterwards (`Ped::CarThief_AI`,
/// [`is_thief_target`]) - a car it may not steal makes the thief do
/// nothing this tick, it does not step over it to a car behind it.
fn nearest_thief_target(
    cars: &[ParkedCarSprite],
    player_car: Option<usize>,
    x: f32,
    y: f32,
    range: f32,
) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (index, car) in cars.iter().enumerate() {
        if player_car == Some(index) || car.damage.is_destroyed() {
            continue;
        }
        // A car on a crane hook is out of the grid of the engine
        // (`Crane::HookPickupCar_47EF80`): the thief does not see it.
        if car.on_crane_hook.is_some() {
            continue;
        }
        if car_speed(car) >= THIEF_ENTER_SPEED {
            continue;
        }
        let distance = ((car.x - x).powi(2) + (car.y - y).powi(2)).sqrt();
        if distance > range {
            continue;
        }
        if best.is_none_or(|(best_dist, _)| distance < best_dist) {
            best = Some((distance, index));
        }
    }
    best.map(|(_, index)| index)
}

/// How many gang members the engine arms at a time.
///
/// `gNumberArmedGangMembers` counts the living armed gang members and a
/// gang member spawns armed only while that count is under four
/// (`Char_Pool.cpp:282`); the gang members beyond it are unarmed
/// `gang_dummy_0`s.  The rebuild arms the first four and lets the unarmed
/// ones fight with their fists.
pub(super) const MAX_ARMED_GANG_MEMBERS: usize = 4;

/// A ped that jumps over an obstacle in its way (`Char::DoJump_5454D0`,
/// the jump-over of `Char::HandleGenericCollision`, reG2 `Source/char.cpp:
/// 2198-2214`).
///
/// A ped that walks into a parked car jumps over it instead of turning
/// aside: the jump carries it over the car in the direction it walked in,
/// with a hop of its feet over the bonnet, and it lands on the ground
/// beyond.  The engine conditions the jump on the jump-over mode of the ped
/// (`ped_jump_over_mode::can_jump_2`) and on its jump-over timer; the
/// rebuild lets every walking ped jump over the car that blocks it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Jump {
    /// The direction of the jump, in degrees - the direction the ped walked
    /// in when the car blocked it.
    angle: f32,
    /// The ground height the jump started from.
    z0: f32,
    /// The ticks left in the jump.
    ticks: u32,
    /// The whole length of the jump, in ticks; the arc is computed from it.
    total: u32,
}

impl Jump {
    fn new(angle: f32, z0: f32) -> Self {
        Self {
            angle,
            z0,
            ticks: PED_JUMP_TICKS,
            total: PED_JUMP_TICKS,
        }
    }
}

/// The length of a ped's jump over an obstacle, in logic ticks.  The ped
/// flies at [`PED_JUMP_SPEED`] a tick, so the jump covers
/// `PED_JUMP_SPEED * PED_JUMP_TICKS` tiles - far enough to clear a parked
/// car.
const PED_JUMP_TICKS: u32 = 24;

/// The speed of a ped's jump, in tiles per logic tick: `gRunOrJumpSpeed_
/// 6FD7D0` (4/64 of a tile), the speed `Char::DoJump_5454D0` gives the jump.
const PED_JUMP_SPEED: f32 = 4.0 / 64.0;

/// The height of the peak of the jump's hop above the ground, in tiles: the
/// feet of the ped rise over the bonnet of the car it jumps over.
const PED_JUMP_HEIGHT: f32 = 0.9;

/// A pedestrian walking around the map (`Ped` + `Char`).
///
/// This is the dummy half of the engine's pedestrians: it walks, stands and
/// plays the ped animations.  The objectives, threat handling and combat are
/// not implemented yet.
#[derive(Debug, Clone)]
pub(super) struct Ped {
    /// World position in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// Feet height in tiles.
    pub(super) z: f32,
    /// Facing direction in degrees (the engine's `Ang16` / 4, 0 = south).
    pub(super) angle: f32,
    /// The sprite set (`Char::field_26C_graphic_type`).
    pub(super) graphic: u16,
    /// The remap palette (`Ped::field_26A_remap`).
    pub(super) remap: u8,
    /// The variant, for the "one at a time" limits.
    pub(super) kind: PedKind,
    /// Whether this ped is an elvis chain leader (followers trail behind it).
    pub(super) elvis_leader: bool,
    /// The ped's health (0..=100, `Ped::field_216_health`).
    ///
    /// A ped dies when health reaches 0.  The body stays on the ground for
    /// `PED_BODY_TIME` ticks before being removed.
    pub(super) health: u32,
    /// The bus stop the customer of the bus waits at.
    ///
    /// `Ped::EnterPublicTransport_45EE70` gives the ped the objective
    /// `enter_bus_30`; the rebuild keeps the place of its stop here and
    /// `MapRenderer::service_bus_customer` walks the ped to it.
    pub(super) bus_stop: Option<usize>,
    /// The train station the customer of the train waits at: its index in
    /// the train stations of the level.
    ///
    /// `Ped::EnterPublicTransport_45EE70` gives the ped the objective
    /// `wait_for_train_29` at the platform; the rebuild keeps the station
    /// here and the tick walks the ped to the platform, and to the door
    /// of the coach while the train takes its passengers in.
    pub(super) train_station: Option<usize>,
    /// The spot a roadblock guard stands at
    /// (`objectives_enum::guard_spot_24`, `Police::SpawnRoadblockGuard_56F5C0`).
    ///
    /// A guard walks back to his spot when he is pushed off it and stands
    /// there; the police service removes him with his roadblock.  The
    /// shooting and the arrest of the guard come with the police on foot
    /// (phase 4, the notes §39).
    pub(super) guard_spot: Option<(f32, f32)>,
    /// The car a crew ped came from (`EmergencyCrew::mCar`): the car he
    /// returns to when the criminal escapes him on foot
    /// (`enter_car_as_driver_35`).  `None` for every other ped, and for a
    /// crew ped whose car is gone.
    pub(super) crew_car: Option<usize>,
    /// The ambulance duty of a paramedic (`AmbulanceTask::SpawnParamedicCrew`,
    /// reG2 `Source/AmbulanceService.cpp:4FA820`): the place of the corpse
    /// the paramedic walks to and revives.  `None` for every other ped;
    /// the ambulance service (`super::ambulance`) assigns and clears it.
    pub(super) ambulance: Option<super::ambulance::AmbulanceDuty>,
    /// The car a car thief walks to steal
    /// (`Ped::CarThief_AI`, the objective `enter_car_as_driver_35`): the
    /// index of the nearest eligible car in the world.  `None` for every
    /// other ped, and for a thief without a target.
    pub(super) steal_target: Option<usize>,
    /// The taxi a taxi customer hailed and walks to
    /// (`Ped::TaxiCustomer_AI`, the objective
    /// `enter_car_as_driver_35` with `mEnterCarAsPassenger`): the index
    /// of the car in the world.  The taxi is halted while the customer
    /// walks to it.  `None` for every other ped, and for a customer
    /// that has not hailed a taxi yet.
    pub(super) taxi_target: Option<usize>,
    /// The taxi a taxi customer rides in (`Ped::TaxiCustomer_AI`, the
    /// objective `time_waited_in_car_31`): the index of the car in the
    /// world.  While it stands the ped is inside the car: it is not
    /// drawn, does not walk and follows the car.  `None` for every
    /// other ped.
    pub(super) taxi_car: Option<usize>,
    /// The ticks the taxi of a riding customer has stood still in a row
    /// (`Ped::mObjectiveTimer` of the objective
    /// `time_waited_in_car_31`; a moving taxi resets it): at
    /// [`TAXI_STOP_EXIT_TICKS`] the customer gets out and flees the
    /// driver.
    pub(super) taxi_stopped: u32,
    /// The punches a mugger has landed on its victim this mugging
    /// (`Ped::mMugCount`): the mugging is passed when the count is over
    /// nine (the tenth punch, `Ped.cpp:9575`), and the mugger then
    /// flees and becomes an ordinary pedestrian.
    pub(super) mug_count: u32,
    /// The shock of the ped (`Ped::mShockCounter`).
    ///
    /// Three a tick on an electrified floor, five a tick from the
    /// electro gun of the player; one away a tick otherwise
    /// (`Ped::ManageShocking_45BC70`).  At
    /// [`super::electric::ELECTROCUTION_THRESHOLD`] the ped is paralyzed
    /// (`ped_state_2::electrocuted_27`).
    pub(super) shock: u32,
    /// Ticks the ped has been paralyzed by the shock
    /// (`ped_state_2::electrocuted_27`, `mTimer`); zero when it is not.
    /// After [`ELECTROCUTED_DEATH_TICKS`] the ped dies as the charred
    /// corpse.
    pub(super) electrocuted: u32,
    /// The shock of the ped came from the electro gun of the player: its
    /// death costs the respect of its gang like a shot
    /// (`Ped::ApplyGangRespectForKill_46F680`).
    pub(super) shock_by_player: bool,
    /// The ped is on fire (`Ped::mBf21C.bOnFire`, `Ped::SetOnFire_45BE70`):
    /// it burns a tick, panics and flees, and dies as the charred corpse.
    pub(super) on_fire: bool,
    /// Ticks the dead body remains on the ground before being deallocated.
    /// Zero when the ped is alive.
    pub(super) dead_timer: u32,
    /// The body the ped leaves behind when it dies
    /// ([`Corpse`], `Char::UpdateDead_552E90`); `None` while it lives.
    pub(super) corpse: Option<Corpse>,
    /// A ped that was knocked down and is falling or lying on the ground
    /// (`ped_state_2::lying_on_floor_22`, the fall of
    /// `Char::UpdateDead_552E90` for a fatal hit).
    pub(super) knockdown: Option<Knockdown>,
    /// A ped that a car hit and shoved along
    /// (`ped_state_2::knocked_recover_24` / `knocked_down_25` /
    /// `knocked_fatal_26` with its `ped_pushed_110` object).
    pub(super) shoved: Option<Shoved>,
    /// A ped that walked off a ledge and is falling
    /// (`ped_state_2::falling_19`, `Char_Anim_state::Normal_Fall_11` /
    /// `Lethal_Fall_12`).
    pub(super) falling: Option<Falling>,
    /// A ped that jumps over a parked car in its way ([`Jump`],
    /// `Char::DoJump_5454D0`); `None` when it is not jumping.
    pub(super) jump: Option<Jump>,
    /// The current animation frame (`Char::field_68_animation_frame`).
    pub(super) anim: FrameAnim,
    /// `Char::field_10_char_state`: 1 = walk, 3 = brisk walk, 4 = run,
    /// 7 = stand still.
    pub(super) state: u8,
    /// Ticks left in the current idle behaviour (`Char::field_46_timer`).
    pub(super) timer: u32,
    /// The last rotation jitter (`Char::field_42_rotation_jitter`), used to
    /// alternate its direction.
    pub(super) jitter: f32,
    /// The ticks the ped is pushed away (`Char::field_6A_repulsion_timer`).
    ///
    /// A ped that was bumped into is pushed away from the player for a
    /// few ticks: it walks at the repulsion speed
    /// (`k_CollisionRepulsionSpeed_6FD7BC`) in `repulsion_angle` and does
    /// not change its behaviour while it is pushed.
    pub(super) repulsion: u32,
    /// The direction the ped is pushed to (`Char::field_74_repulsion_rotation`).
    pub(super) repulsion_angle: f32,
    /// Ticks the ped has been off screen (`Ped::field_20E_offscreen_counter`).
    pub(super) offscreen: u32,
    /// The place the ped runs away from
    /// (`threat_reaction_enum::run_away_3`).
    ///
    /// The driver of a car that the player took runs away from the car.
    /// The field is `None` for an ordinary pedestrian.
    pub(super) flee_from: Option<(f32, f32)>,
    /// Whether the ped flees the player for ever
    /// (`objectives_enum::flee_char_on_foot_always_3`): set on the whole
    /// Elvis chain when a member is killed by the player - the engine's
    /// `PedGroup::DisbandGroupDueToAttack` scatters the group at the
    /// killer, with no pass condition but the target's death.
    pub(super) flee_always: bool,
    /// Whether the last damaging hit came from the player.
    ///
    /// The rebuild's blame-lite (`Ped::mKillerId` in the engine, set at
    /// hit time and consumed at death - the full blame with death
    /// causes comes with the kill score, the notes §40): the Elvis
    /// scatter reads it at the death of a member.
    pub(super) hit_by_player: bool,
    /// The blame of the last creditable hit of the player
    /// (`Ped::mKillerId` + `Ped::mDeathCause`): the cause of the hit,
    /// set at hit time when the object gives kill credit
    /// (`IsNoKillCreditObject` objects never set it) and consumed at the
    /// death of the ped for the kill score (`Ped::UpdateStatsForKiller`).
    /// Only the player is tracked: in the single-player game only his
    /// kills score.
    pub(super) blame: Option<KillCause>,
    /// The ticks the blame lives (`Ped::mKillerIdTimer`): counted down
    /// each tick (except in the lethal fall) and cleared with the blame
    /// when it runs out.
    pub(super) blame_ticks: u32,
    /// The car that was stolen from this ped, by its index in the pool of
    /// the cars (`Ped::mStolenCar`, set when a thief takes the car of the
    /// driver, `char.cpp:1064`): being run over by that very car is the
    /// stolen-car kill.  `None` for a ped nobody stole a car from.
    pub(super) stolen_car: Option<usize>,
    /// Whether the ped flees a threat on foot (a shot or a hit) rather
    /// than running from a car it was robbed of: a threat flee is safe
    /// again more than [`super::threats::THREAT_SAFE_DISTANCE`] tiles
    /// away (`flee_char_on_foot_till_safe_2`), the car flee at
    /// [`PED_FLEE_DISTANCE`].
    pub(super) threat_flee: bool,
    /// Whether the ped fights back against the player who hit it
    /// (`Ped::ReactToAttacker_465B20`): a fighter that the player
    /// damages chases and attacks him - a shot when it carries a gun, a
    /// punch otherwise - whatever the respect of its gang.  It gives up
    /// when the player is unseen for [`FIGHT_GIVEUP_TICKS`] ticks.
    pub(super) fight_back: bool,
    /// The ticks the player has been unseen while the ped fights back
    /// (`Ped::mTargetUnseenCounter`, the give-up of the fighters).
    pub(super) fight_back_unseen: u32,
    /// The pending voice of the ped (`Ped::mVoiceEvent`): one slot,
    /// overwritten by a new shout, taken by the sound pass of the tick
    /// (`sound_obj::HandlePedVoiceEvent`).
    pub(super) voice_event: u8,
    /// The logic tick of the last pain shout
    /// (`Ped::mLastVoiceRng`): the gate of `TriggerVoiceEventRateLimited`.
    pub(super) voice_stamp: u32,
    /// The gang the ped belongs to (`Ped::mpGang`); `None` for a ped that
    /// is not a member of a gang.
    ///
    /// The respect of that gang for the player decides whether the ped
    /// hunts the player down (`Gang::IsRespectNegativeForPlayer_4BEF10`).
    pub(super) gang: Option<String>,
    /// The weapon the ped carries (`Ped::mSelectedWeapon`): the
    /// [`crate::weapons::WeaponType`] number the gang gave it at its spawn
    /// (`Char_Pool.cpp`: `ForceWeapon(mpGang->GetCurrentWeapon())`).
    ///
    /// The engine arms only the first four gang members that are alive
    /// (`gNumberArmedGangMembers < 4`, `Char_Pool.cpp:282`) and hands each
    /// of them a pistol on top of the weapon of its gang
    /// (`GiveWeapon(weapon_type::pistol)`), so the members of the almas of
    /// `ste`, whose weapon number is none, still carry one.  The gang
    /// members beyond the four are unarmed (`None`) and fight with their
    /// fists; a ped that is not in a gang is unarmed as well.
    pub(super) weapon: Option<u8>,
    /// The ticks until the ped shoots again
    /// (`Weapon::field_2_reload_timer` of the weapon in its hands).
    pub(super) fire_timer: u32,
    /// The script variable of the ped: the index of the declaring
    /// command (`SCR_CHAR_DATA_DEC`/`CREATE_CHAR`) that spawned it, the
    /// index the script names it by - the arrows, the checks and the
    /// mission cleanup resolve by it.  `usize::MAX` for a ped no script
    /// command names (the street population): those despawn off screen,
    /// a script ped never does.
    pub(super) var_index: usize,
    /// The occupation the script gave the ped
    /// (`SCR_CHAR_DATA_DEC::mOccupation`): the ped type of the engine
    /// (`Ped::set_occupation`) - a gang member, a driver, ...  Zero for
    /// a ped the script never named.  Read by the tests; the behaviour
    /// it selects comes with the char objectives.
    #[allow(dead_code)]
    pub(super) occupation: i16,
    /// The objective the script set on the ped (`SET_CHAR_OBJ1/2/3`):
    /// stored, not yet honoured by the ped's behaviour (the objective
    /// AI comes with the char commands of Phase 5).
    pub(super) objective: Option<crate::script::CharObjective>,
    /// The pass state of the objective (`Ped::mObjectiveStatus`):
    /// 0 = not finished, 1 = passed, 2 = failed - read by
    /// `IS_CHAR_OBJ_PASS`/`IS_CHAR_OBJ_FAIL` through the snapshot.
    pub(super) objective_status: u8,
    /// The car the ped sits in, by its script variable
    /// (`CHAR_INTO_CAR`): the ped rides with the car and is not drawn
    /// standing.  `None` on foot.
    pub(super) in_car_var: Option<usize>,
    /// The script ped group the ped belongs to (`Ped::mPedGroup`), by the
    /// id the renderer hands out (`ADD_GROUP`); 0 = no group.  The id is
    /// stable while the ped pool shifts, so the membership survives the
    /// removal of other peds.
    pub(super) group: u32,
    /// Whether the ped leads its group (`PedGroup::mPedLeader`).
    pub(super) group_leader: bool,
    /// The patrol route the script built (`ADD_PATROL_POINT`,
    /// `Ped::PushPatrolPoint`): the waypoints in whole tiles and the index
    /// of the one the ped walks to next (the route loops).
    pub(super) patrol: Vec<(f32, f32, f32)>,
    pub(super) patrol_index: usize,
    /// Whether the ped drives its car aggressively
    /// (`Ped::mBf21C.bDriveAggressively`, `CHAR_DRIVE_AGGR`).  The engine
    /// reads it in the car AI of a driven car; the rebuild has no
    /// script-driven car AI, so the flag is stored (documented
    /// simplification).
    #[allow(dead_code)]
    pub(super) drive_aggressive: bool,
    /// The ped's run speed in tiles per tick (`Ped::mRunSpeed`, 0.8 by
    /// default, `CHAR_DRIVE_SPEED`).  The engine uses it as the driver's
    /// maximum speed in the car AI; stored like the aggression flag.
    #[allow(dead_code)]
    pub(super) run_speed: f32,
    /// The offset point of the car the ped follows on foot
    /// (`SET_CHAR_OBJ_FOLLOW`, `Ped::mFollowCarOffsetAngle`/`
    /// mFollowCarOffsetDistance`): the angle in degrees off the car's
    /// facing and the distance in tiles.  Read by the follow-car objective
    /// (56).
    pub(super) follow_car: Option<(f32, f32)>,
    /// Whether the ped has spotted the player right now
    /// (`Ped::mBf21C.bSpottedPlayer`): `SPOTTED_PLAYER` reads it through
    /// the snapshot.  The engine sets it in the threat search
    /// (`FindBestTargetPed_Mode5`); the rebuild sets it from the chase
    /// AI's line-of-sight check and clears it on death.
    pub(super) spotted_player: bool,
    /// The car model the ped favours (`Ped::mGangCarModel`,
    /// `SET_FAV_CAR`).  The engine spawns the gang member's car with it;
    /// the rebuild has no gang-car spawn, so the model is stored.
    #[allow(dead_code)]
    pub(super) gang_car_model: u16,
    /// The threat reaction the script set (`SET_THREAT_REACT`,
    /// `Ped::mThreatReaction`): stored; the behaviour it selects comes
    /// with the threat AI.
    #[allow(dead_code)]
    pub(super) threat_reaction: i16,
    /// The threat search the script set (`SET_THREAT_SEARCH`,
    /// `Ped::mThreatSearch`): stored like the reaction.
    #[allow(dead_code)]
    pub(super) threat_search: i16,
}

/// The animation frames of one ped sprite set and remap.
pub(super) struct PedSpriteSet {
    pub(super) walk: Vec<PlayerFrame>,
    pub(super) run: Vec<PlayerFrame>,
    pub(super) standing: Vec<PlayerFrame>,
    /// The walk with the weapon in the ped's hands
    /// (`baseId + 37 + frame`).
    pub(super) walk_weapon: Vec<PlayerFrame>,
    /// The run with the weapon in the ped's hands
    /// (`baseId + 37 + frame + 8`).
    pub(super) run_weapon: Vec<PlayerFrame>,
    /// The one frame of the standing ped firing its weapon
    /// (`baseId + 139`).
    pub(super) standing_fire: Vec<PlayerFrame>,
    /// The bodies of the dead peds, one per [`Corpse`]; a `None` is a body
    /// the style file does not have.
    pub(super) corpses: Vec<Option<PlayerFrame>>,
    /// The fall of a ped that was hit from the front
    /// (`Char_Anim_state::Knocked_Down_Hit_Front_15`, `baseId + 65 + frame`).
    pub(super) knockdown_front: Vec<PlayerFrame>,
    /// The fall of a ped that was hit from behind
    /// (`Char_Anim_state::Knocked_Down_Hit_Behind_16`,
    /// `baseId + 73 + frame`).
    pub(super) knockdown_behind: Vec<PlayerFrame>,
    /// The lethal fall of a ped that a car hit
    /// (`Char_Anim_state::Lethal_Fall_12`, `baseId + 81 + frame`).
    pub(super) fall: Vec<PlayerFrame>,
    /// The jolting frames of a ped that the shock paralyzed
    /// (`Char_Anim_state::Electrocuted_17`, `baseId + 151 + frame`).
    pub(super) electrocuted: Vec<PlayerFrame>,
}

/// Upload the texture of every frame of a list.
///
/// Used by [`PedSpriteSet::prepare_textures`] at map load time.
fn prepare_ped_frames(ctx: &egui::Context, frames: &mut [PlayerFrame]) {
    for frame in frames.iter_mut() {
        frame.prepare_texture(ctx, "ped_sprite");
    }
}

impl PedSpriteSet {
    /// Load the walk, run, standing, body and knockdown frames of a ped
    /// graphic and remap.
    pub(super) fn load(
        sty: &StyFile,
        pal_data: &Option<crate::sty::PaletteData>,
        graphic: u16,
        remap: u8,
    ) -> Self {
        let Some(bases) = sty.sprite_graphic_bases() else {
            return Self {
                walk: Vec::new(),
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
            };
        };
        let base = bases[1] as usize + graphic as usize;
        let frames = |first: usize, count: usize| {
            (0..count)
                .map(|frame| {
                    sty.parse_sprite(
                        pal_data,
                        base + first + frame,
                        crate::sty::SpritePalette::PedRemap(remap),
                    )
                    .map(PlayerFrame::new)
                })
                .collect::<Option<Vec<_>>>()
                .unwrap_or_default()
        };
        Self {
            walk: frames(PED_WALK_PED, WALK_FRAMES as usize),
            run: frames(PED_RUN_PED, RUN_FRAMES as usize),
            standing: frames(PED_STANDING_PED, STANDING_FRAMES as usize),
            walk_weapon: frames(PED_WALK_PED + PED_WEAPON_OFS, WALK_FRAMES as usize),
            run_weapon: frames(PED_RUN_PED + PED_WEAPON_OFS, RUN_FRAMES as usize),
            standing_fire: frames(PED_STANDING_FIRE_PED, 1),
            // The bodies are one frame each, so a frame that the style file
            // does not have leaves a `None` behind and the rest keep their
            // place.
            corpses: Corpse::ALL
                .iter()
                .map(|corpse| frames(corpse.sprite(), 1).into_iter().next())
                .collect(),
            knockdown_front: frames(PED_KNOCKDOWN_FRONT_PED, KNOCKDOWN_FRAMES),
            knockdown_behind: frames(PED_KNOCKDOWN_BEHIND_PED, KNOCKDOWN_FRAMES),
            fall: frames(PED_FALL_PED, FALL_FRAMES),
            electrocuted: frames(PED_ELECTROCUTED_PED, ELECTROCUTED_FRAMES),
        }
    }

    /// Upload the texture of every frame of the sprite set.
    ///
    /// Called at map load time for the combinations the level can spawn (see
    /// [`MapRenderer::prepare_ped_textures`]) so the render loop does not
    /// have to upload a texture in the middle of a frame when a pedestrian
    /// of that look first comes into view.
    fn prepare_textures(&mut self, ctx: &egui::Context) {
        prepare_ped_frames(ctx, &mut self.walk);
        prepare_ped_frames(ctx, &mut self.run);
        prepare_ped_frames(ctx, &mut self.standing);
        prepare_ped_frames(ctx, &mut self.walk_weapon);
        prepare_ped_frames(ctx, &mut self.run_weapon);
        prepare_ped_frames(ctx, &mut self.standing_fire);
        for frame in self.corpses.iter_mut().flatten() {
            frame.prepare_texture(ctx, "ped_sprite");
        }
        prepare_ped_frames(ctx, &mut self.knockdown_front);
        prepare_ped_frames(ctx, &mut self.knockdown_behind);
        prepare_ped_frames(ctx, &mut self.fall);
        prepare_ped_frames(ctx, &mut self.electrocuted);
    }

    /// The frames of the animation the ped is showing and the index of the
    /// current frame.
    ///
    /// A ped that holds a weapon shows the weapon frames
    /// (`weapon_ofs = 37`, reG2 `Source/char.cpp:789`): the walk and the
    /// run with the gun in its hands, and the firing frame while it
    /// stands and fires (`baseId + 139` while attacking,
    /// `Source/char.cpp:840` - here while its reload timer runs, set by
    /// the shot it just fired).  A set without the weapon frames falls
    /// back to the unarmed frames.
    ///
    /// A dead ped does not animate: its body is one frame ([`Corpse`]), so
    /// the walk frames of the list are not used for it.
    pub(super) fn frames(&self, ped: &Ped) -> (&[PlayerFrame], usize) {
        let index = ped.frame_index();
        if ped.weapon.is_some() {
            match ped.animation() {
                PedAnimation::Walking if !self.walk_weapon.is_empty() => {
                    return (&self.walk_weapon, index);
                }
                PedAnimation::Running if !self.run_weapon.is_empty() => {
                    return (&self.run_weapon, index);
                }
                PedAnimation::Standing if ped.fire_timer > 0 && !self.standing_fire.is_empty() => {
                    return (&self.standing_fire, 0);
                }
                _ => {}
            }
        }
        let frames = match ped.animation() {
            PedAnimation::Walking => &self.walk,
            PedAnimation::Running => &self.run,
            PedAnimation::Standing => &self.standing,
        };
        (frames, index)
    }

    /// The frames of the animation the ped is showing, ready to be changed.
    pub(super) fn frames_mut(&mut self, ped: &Ped) -> (&mut Vec<PlayerFrame>, usize) {
        let index = ped.frame_index();
        if ped.weapon.is_some() {
            match ped.animation() {
                PedAnimation::Walking if !self.walk_weapon.is_empty() => {
                    return (&mut self.walk_weapon, index);
                }
                PedAnimation::Running if !self.run_weapon.is_empty() => {
                    return (&mut self.run_weapon, index);
                }
                PedAnimation::Standing if ped.fire_timer > 0 && !self.standing_fire.is_empty() => {
                    return (&mut self.standing_fire, 0);
                }
                _ => {}
            }
        }
        match ped.animation() {
            PedAnimation::Walking => (&mut self.walk, index),
            PedAnimation::Running => (&mut self.run, index),
            PedAnimation::Standing => (&mut self.standing, index),
        }
    }

    /// The frame the ped is shown with: the fall or the lying pose of a
    /// knocked-down ped ([`Knockdown`]), the body of a dead ped
    /// ([`Corpse`]) or the frame of its animation.
    pub(super) fn frame(&self, ped: &Ped) -> Option<&PlayerFrame> {
        if let Some(shoved) = ped.shoved {
            return self.fall.get(shoved.frame as usize);
        }
        if ped.electrocuted > 0 {
            // `Char_Anim_state::Electrocuted_17`: five frames, four ticks
            // each (`mFrameTimer > 3` advances).
            let frame = (((ped.electrocuted - 1) / 4) as usize) % ELECTROCUTED_FRAMES;
            return self.electrocuted.get(frame);
        }
        if let Some(down) = ped.knockdown {
            if !down.settled() {
                let frames = if down.front {
                    &self.knockdown_front
                } else {
                    &self.knockdown_behind
                };
                return frames.get(down.frame as usize);
            }
            return self.corpses.get(down.pose as usize)?.as_ref();
        }
        if let Some(corpse) = ped.corpse {
            return self.corpses.get(corpse as usize)?.as_ref();
        }
        if let Some(falling) = &ped.falling {
            return self.fall.get(falling.frame as usize);
        }
        let (frames, index) = self.frames(ped);
        frames.get(index)
    }

    /// The frame the ped is shown with, ready to be uploaded.
    pub(super) fn frame_mut(&mut self, ped: &Ped) -> Option<&mut PlayerFrame> {
        if let Some(shoved) = ped.shoved {
            return self.fall.get_mut(shoved.frame as usize);
        }
        if ped.electrocuted > 0 {
            let frame = (((ped.electrocuted - 1) / 4) as usize) % ELECTROCUTED_FRAMES;
            return self.electrocuted.get_mut(frame);
        }
        if let Some(down) = ped.knockdown {
            if !down.settled() {
                let frames = if down.front {
                    &mut self.knockdown_front
                } else {
                    &mut self.knockdown_behind
                };
                return frames.get_mut(down.frame as usize);
            }
            return self.corpses.get_mut(down.pose as usize)?.as_mut();
        }
        if let Some(corpse) = ped.corpse {
            return self.corpses.get_mut(corpse as usize)?.as_mut();
        }
        if let Some(falling) = &ped.falling {
            return self.fall.get_mut(falling.frame as usize);
        }
        let (frames, index) = self.frames_mut(ped);
        frames.get_mut(index)
    }
}

/// The animation a pedestrian is showing (`Char_Anim_state`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PedAnimation {
    Walking,
    Running,
    Standing,
}

/// A small deterministic RNG for the pedestrian spawner.
///
/// The engine uses its own `Rng` (`gRng_6F6784`); the rebuild only needs the
/// same range of values, not the same sequence.
pub(super) struct PedRng(pub(super) u32);

impl PedRng {
    pub(super) fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// `Rng::get_int_4F7AE0`: a value in `0..max`.
    pub(super) fn int(&mut self, max: u32) -> u32 {
        if max == 0 {
            0
        } else {
            self.next() % max
        }
    }
}

/// The world rectangle the camera can see at height `z`.
pub(super) fn camera_view_bounds(
    camera: &MapCamera,
    screen: egui::Rect,
    z: f32,
) -> (f32, f32, f32, f32) {
    let cam_height = camera.depth + 8.0;
    let scale = screen.width() * camera.zoom / (cam_height - z).max(0.001);
    let half_w = screen.width() * 0.5 / scale;
    let half_h = screen.height() * 0.5 / scale;
    (
        camera.center_x - half_w,
        camera.center_y - half_h,
        camera.center_x + half_w,
        camera.center_y + half_h,
    )
}

/// The spawn side the camera owner's facing selects
/// (`SpawnDummies_46EB60` + `Ang16::GetAngleFace_4F78F0`).
pub(super) fn angle_spawn_side(angle: f32) -> i32 {
    // 0 = south, 90 = east, 180 = north, 270 = west.
    let angle = angle.rem_euclid(360.0);
    if angle < 45.0 || angle >= 315.0 {
        3 // south: the bottom edge
    } else if angle < 135.0 {
        2 // east: the right edge
    } else if angle < 225.0 {
        1 // north: the top edge
    } else {
        0 // west: the left edge
    }
}

/// The walking speed of a ped state, in tiles per logic tick.
///
/// `Char::TickMovementStateMachine_54C900`: state 1 walks at 1/64, state 3
/// at `k_CollisionRepulsionSpeed` (1/32) and state 4 at 3/64 of a tile.
pub(super) fn ped_speed(state: u8) -> f32 {
    match state {
        3 => 1.0 / 32.0,
        4 => 3.0 / 64.0,
        _ => 1.0 / 64.0,
    }
}

/// The feet height of a ped spawned on the pavement block at level
/// `zpos` (from [`GmpMap::find_pavement_z`]).
///
/// For a flat block that is `zpos + 1`; for a gradient slope it is the
/// slope surface at the spawn point, which can be almost a whole level
/// lower.  Spawning at `zpos + 1` on a slope drops the fresh ped into
/// the falling state on its first walk tick.
fn pavement_spawn_z(map: &GmpMap, x: f32, y: f32, zpos: i32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    map.block_at(xi, yi, zpos)
        .and_then(|block| walkable_top(block, zpos, x - xi as f32, y - yi as f32))
        .unwrap_or(zpos as f32 + 1.0)
}

/// The height a ped can walk to at (x, y), or `None` when there is nothing
/// to stand on.
///
/// The height a ped can walk to at (x, y), or `None` when there is nothing
/// to stand on.
///
/// Pedestrians only walk on pavement (`BlockType::Pavement`); grass, roads,
/// slopes and other surfaces are not walkable for ordinary pedestrians.
///
/// When a ped ends up on non-pavement ground (pushed there by another ped
/// or the player), `allow_escape` lets them walk onto any surface to
/// navigate back to pavement.  Without it they would freeze in place.
pub(super) fn ped_ground(
    map: &GmpMap,
    x: f32,
    y: f32,
    from_z: f32,
    allow_escape: bool,
) -> Option<f32> {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
        return None;
    }
    let column = map.columns[yi as usize * 256 + xi as usize].as_ref()?;
    let x_off = x - xi as f32;
    let y_off = y - yi as f32;
    let limit = from_z + crate::map::MAX_STEP_UP;

    for (i, &block_id) in column.block_ids.iter().enumerate().rev() {
        if block_id == 0 {
            continue;
        }
        let Some(block) = map.blocks.get(block_id as usize) else {
            continue;
        };
        // Pedestrians only walk on pavement.  When escaping from
        // non-pavement ground, they can walk onto any surface to find
        // pavement again.
        if block.block_type() != BlockType::Pavement && !allow_escape {
            continue;
        }
        let level = column.offset as i32 + i as i32;
        let Some(top) = walkable_top(block, level, x_off, y_off) else {
            continue;
        };
        if top <= limit + 1e-4 {
            return Some(top);
        }
    }
    None
}

/// Whether the block at the ped's feet is pavement.
///
/// Checks the block at the ped's current level, not just the topmost block
/// of the column (a roof above pavement must not hide the pavement below).
/// A ped standing at integral z (e.g. z=1.0) stands on the block below
/// their feet (level z-1); a ped at non-integral z stands on the block
/// containing them (level z.floor()).
pub(super) fn is_on_pavement(map: &GmpMap, x: f32, y: f32, z: f32) -> bool {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    if !(0..256).contains(&xi) || !(0..256).contains(&yi) {
        return false;
    }
    let column = match map.columns[yi as usize * 256 + xi as usize].as_ref() {
        Some(c) => c,
        None => return false,
    };
    // A ped at integral height (z=1.0) stands on the block below (level 0);
    // a ped at non-integral height (z=1.5) stands on the block at z.floor().
    let level = if (z - z.floor()).abs() < 1e-4 {
        z.floor() as i32 - 1
    } else {
        z.floor() as i32
    };
    let idx = level - column.offset as i32;
    if idx < 0 || idx >= column.block_ids.len() as i32 {
        return false;
    }
    let block_id = column.block_ids[idx as usize];
    if block_id == 0 {
        return false;
    }
    let Some(block) = map.blocks.get(block_id as usize) else {
        return false;
    };
    block.block_type() == BlockType::Pavement
}

/// Is the ped a runner (`threat_reaction_enum::run_away_3`, the default
/// reaction of the street peds): the dummies, the bus and train
/// customers, the mugger, the car thief, the robbed drivers and the
/// Elvises flee a threat; an unarmed gang dummy does too.  The armed
/// gang members, the walking cop and the police crews are fighters
/// (`react_as_normal_2` / `react_as_emergency_1`), not runners - they
/// stand their ground and fight (the notes §40).
pub(in crate::renderer) fn is_runner(ped: &Ped) -> bool {
    match ped.kind {
        PedKind::Dummy
        | PedKind::BusCustomer
        | PedKind::TrainCustomer
        | PedKind::TaxiCustomer
        | PedKind::Mugger
        | PedKind::CarThief
        | PedKind::RobbedDriver
        | PedKind::Elvis => true,
        PedKind::Gang => ped.weapon.is_none(),
        PedKind::Cop | PedKind::Emergency(_) | PedKind::Crew(_) => false,
    }
}

/// Is the ped a fighter (`threat_reaction_enum::react_as_normal_2` /
/// `react_as_emergency_1`): one that stands its ground and fights back
/// when the player hits it (`Ped::ReactToAttacker_465B20`) instead of
/// fleeing?  An armed gang member (`react_as_normal_2`) and the walking
/// cop (`react_as_emergency_1`) are fighters; the unarmed gang dummies
/// are runners.  The police crews hunt on their own (the police
/// pursuit), so they need no grudge of their own.
pub(in crate::renderer) fn is_fighter(ped: &Ped) -> bool {
    match ped.kind {
        PedKind::Gang => ped.weapon.is_some(),
        PedKind::Cop => true,
        PedKind::Emergency(_)
        | PedKind::Crew(_)
        | PedKind::Dummy
        | PedKind::BusCustomer
        | PedKind::TrainCustomer
        | PedKind::TaxiCustomer
        | PedKind::Mugger
        | PedKind::CarThief
        | PedKind::RobbedDriver
        | PedKind::Elvis => false,
    }
}

/// `Char::SelectRandomIdleBehavior_54C580`: pick the next idle behaviour.
///
/// The engine switches on its global character counter: 0-8 walk, 9-14 walk
/// briskly, 15 runs and 20 stands still.  The rebuild draws the same choices
/// from the RNG, which gives the crowd the same mix of walkers, runners and
/// people waiting around.
pub(super) fn ped_choose_behavior(ped: &mut Ped, rng: &mut PedRng) {
    let (state, timer) = match rng.int(21) {
        0..=8 => (1u8, rng.int(400)),
        9..=14 => (3u8, rng.int(200)),
        15 => (4u8, rng.int(200)),
        20 => (7u8, rng.int(200)),
        _ => (1u8, rng.int(400)),
    };
    let standing = state == 7;
    let was_standing = ped.state == 7;
    if standing != was_standing {
        // The walk and stand animations have different frame counts, so
        // restart the cycle when the pose changes.
        ped.anim = FrameAnim::new();
    }
    ped.state = state;
    ped.timer = timer;
}

/// One tick of a knocked-down ped (`ped_state_2::lying_on_floor_22`, and
/// for a fatal hit `Char::UpdateDead_552E90`): it plays the fall and lies
/// on the ground; a fatal fall slides the body backwards while it falls,
/// inside the map; a knockdown that did not kill the ped gets up when its
/// lying time is over.  Returns true when the ped had a knockdown (its
/// tick is spent: it does not walk, choose a new behaviour or shoot).
pub(super) fn tick_ped_knockdown(ped: &mut Ped) -> bool {
    if ped.knockdown.is_none() {
        return false;
    }
    let mut down = ped.knockdown.take().expect("the knockdown");
    let was_settled = down.settled();
    down.tick();
    // The landing voice (`Char::UpdateImmobilized`: the non-lethal fall
    // lands with the event 26, the lethal one screams with 27).
    if down.settled() && !was_settled {
        if down.fatal {
            ped.set_voice_event(27);
        } else {
            ped.set_voice_event(26);
        }
    }
    if down.fatal {
        ped.dead_timer = ped.dead_timer.saturating_sub(1);
        // `Char::UpdateDead_552E90`: while the body falls it slides
        // backwards at the repulsion speed (inside the map).
        if !down.settled()
            && ped.x.floor() > 1.0
            && ped.x.floor() < 254.0
            && ped.y.floor() > 1.0
            && ped.y.floor() < 254.0
        {
            let (sin, cos) = ped.angle.to_radians().sin_cos();
            ped.x -= sin * PED_REPULSION_SPEED;
            ped.y -= cos * PED_REPULSION_SPEED;
        }
        if down.settled() {
            ped.corpse = Some(down.pose);
        }
    } else if down.lying_left > 0 {
        down.lying_left -= 1;
        if down.lying_left == 0 {
            // The ped gets up (`Char::UpdateStates`: the state walks
            // again).
            ped.state = 1;
            ped.timer = 30;
            return true;
        }
    }
    ped.knockdown = Some(down);
    true
}

/// One tick of a ped that the shock paralyzed (`ped_state_2::
/// electrocuted_27`): it jolts in place, and after the death ticks it
/// dies as the charred corpse - with the gang respect and the kill score
/// of the shock when the player shocked it.  Returns true when the ped
/// is electrocuted (its tick is spent).
pub(super) fn tick_ped_electrocuted(
    ped: &mut Ped,
    rng: &mut PedRng,
    gangs: &mut crate::gangs::Gangs,
    delayed_kills: &mut Vec<PedKill>,
) -> bool {
    if ped.electrocuted == 0 {
        return false;
    }
    ped.electrocuted += 1;
    if ped.electrocuted > ELECTROCUTED_DEATH_TICKS {
        let by_player = ped.shock_by_player;
        let gang = ped.gang.clone();
        let occupation = ped.occupation;
        let remap = ped.remap;
        let (kind, blame) = (ped.kind, ped.blame);
        ped.die(PedDeath::Charred, None, rng);
        if by_player {
            if let Some(gang) = &gang {
                gangs.apply_kill(gang, crate::gangs::KILL_RESPECT_SHOT);
            }
            if let Some(cause) = blame {
                delayed_kills.push(PedKill {
                    kind,
                    has_gang: gang.is_some(),
                    gang,
                    occupation,
                    remap,
                    cause,
                });
            }
        }
    }
    true
}

/// One tick of a ped that walked off a ledge and is falling
/// (`ped_state_2::falling_19`, reG2 `Source/char.cpp:6021`): it drifts
/// forward with the speed it walked off with, its vertical speed grows
/// by `FALL_Z_ACCEL` a tick to `FALL_Z_SPEED_MAX`, and it lands within
/// `FALL_LANDING_HEIGHT` of the ground - the same numbers as the fall
/// of the player.  Frames
/// 10 to 13 of the fall animation hurt (4 damage a tick,
/// `Source/char.cpp:1533`); a fall that reaches frame 14 is lethal and
/// the ped dies where it lands (`Source/char.cpp:6049`).  Its tick is
/// spent.  Returns true when the ped is falling.
pub(super) fn tick_ped_falling(
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    rng: &mut PedRng,
) -> bool {
    use super::player::{FALL_LANDING_HEIGHT, FALL_Z_ACCEL, FALL_Z_SPEED_MAX};
    let Some(mut fall) = ped.falling else {
        return false;
    };
    fall.tick_frame();
    // The drift forward with the speed it walked off with, where the
    // next tile can be stepped on.
    let (sin, cos) = ped.angle.to_radians().sin_cos();
    let nx = ped.x + sin * fall.horiz_speed;
    let ny = ped.y + cos * fall.horiz_speed;
    if !map.wall_blocks_move(ped.x, ped.y, nx, ny, ped.z)
        && cars_block_move_index(parked_cars, nx, ny, ped.z).is_none()
    {
        ped.x = nx;
        ped.y = ny;
    }
    let ground = map.ground_z_below(ped.x, ped.y, ped.z);
    if ped.z < ground || ped.z >= ground + FALL_LANDING_HEIGHT {
        // Still falling: speed up, and the middle frames of the fall
        // animation hurt.
        fall.z_speed = (fall.z_speed + FALL_Z_ACCEL).min(FALL_Z_SPEED_MAX);
        ped.z -= fall.z_speed;
        if (10..=13).contains(&fall.frame) {
            ped.health = ped.health.saturating_sub(4);
        }
        ped.falling = Some(fall);
        return true;
    }
    // Landed.
    ped.z = ground;
    let lethal = fall.frame >= 14 || ped.health == 0;
    ped.falling = None;
    if lethal {
        // The lethal fall: the ped dies where it lands (voice 27, then
        // the death cry of `Ped::Kill` in `die`).
        ped.die(PedDeath::Killed, None, rng);
    } else {
        // The landing grunt (`SetVoiceEventIfNotOnFire(26)`,
        // `Source/char.cpp:6094`); the ped resumes its walking.
        ped.set_voice_event(26);
    }
    true
}

/// One tick of a ped that a car shoved (`Char::HandleCarImpact_5538A0`
/// attaches it to a `ped_pushed_110` object): it flies or slides in the
/// lethal fall, does not walk or choose a new behaviour, and when the
/// shove stops it recovers, lies down or dies as the impact decided -
/// with the gang respect and the kill score of the run-over when the
/// car was the player's.  Its tick is spent.
pub(super) fn tick_ped_shoved(
    ped: &mut Ped,
    map: &GmpMap,
    rng: &mut PedRng,
    gangs: &mut crate::gangs::Gangs,
    delayed_kills: &mut Vec<PedKill>,
) {
    // The blame of the shove (see `hit_by_player`).
    if ped.shoved.as_ref().is_some_and(|shoved| shoved.by_player) {
        ped.hit_by_player = true;
    }
    let mut shoved = ped.shoved.take().expect("the shove");
    shoved.tick();
    ped.x += shoved.vx;
    ped.y += shoved.vy;
    // The fall speed grows by `kFpPoint01` (0.01) a tick.
    shoved.vz -= SHOVE_GRAVITY;
    ped.z += shoved.vz;
    let ground = map.ground_z(ped.x, ped.y).unwrap_or(ped.z);
    let on_ground = ped.z <= ground;
    if on_ground {
        ped.z = ground;
        if shoved.vz < 0.0 {
            shoved.vz = 0.0;
        }
    }
    // The pushed object slows down.
    shoved.vx *= SHOVE_FRICTION;
    shoved.vy *= SHOVE_FRICTION;
    let speed = (shoved.vx * shoved.vx + shoved.vy * shoved.vy).sqrt();
    if (on_ground && speed < 0.005) || shoved.age > 300 {
        match shoved.outcome {
            ShoveOutcome::Recover => {
                // The ped gets up at once (`knocked_recover_24` restores
                // it).
            }
            ShoveOutcome::Down => {
                // It lands and lies on the floor (`knocked_down_25` into
                // `lying_on_floor_22`, the pose `Lying_On_Floor_10`).
                ped.knockdown = Some(Knockdown {
                    front: true,
                    frame: KNOCKDOWN_FRAMES as u8,
                    frame_timer: 0,
                    lying_left: PED_LYING_TIME,
                    fatal: false,
                    pose: Corpse::Lying13,
                });
            }
            ShoveOutcome::Fatal => {
                let by_player = shoved.by_player;
                let gang = ped.gang.clone();
                let occupation = ped.occupation;
                let remap = ped.remap;
                let (kind, blame) = (ped.kind, ped.blame);
                ped.die(PedDeath::Killed, None, rng);
                if by_player {
                    if let Some(gang) = &gang {
                        gangs.apply_kill(gang, crate::gangs::KILL_RESPECT_RUN_OVER);
                    }
                    // The kill score of the lethal fall: the blame of
                    // the impact (the timer froze in the fall).
                    delayed_kills.push(PedKill {
                        kind,
                        has_gang: gang.is_some(),
                        gang,
                        occupation,
                        remap,
                        cause: blame.unwrap_or(KillCause::RunOver),
                    });
                }
            }
        }
    } else {
        ped.shoved = Some(shoved);
    }
}

/// One tick of a ped that is on fire (`Ped::ManageBurning_45BE90`): it
/// burns a tick, panics and flees the one that set it on fire
/// (`flee_on_foot_till_safe_1`), one damage a tick, and the death of it
/// is the burned corpse.  The fire goes out in the water.  `player` is
/// the place of the player on foot (the one it flees), when he is;
/// `player_on_foot` (the player exists and is not in a car) decides the
/// gang respect of the burning death.  Returns true when the ped burned
/// to death this tick (its tick is spent); a ped still burning falls
/// through to the movement below, which moves it away.
pub(super) fn tick_ped_burning(
    ped: &mut Ped,
    in_water: bool,
    player: Option<(f32, f32)>,
    player_on_foot: bool,
    rng: &mut PedRng,
    burned_out: &mut Vec<(Option<String>, bool)>,
    delayed_kills: &mut Vec<PedKill>,
) -> bool {
    if !ped.on_fire || ped.shoved.is_some() || ped.knockdown.is_some() {
        return false;
    }
    // The burning ped panics and flees the one that set it on fire.
    let away = match player {
        Some((px, py)) => angle_between((ped.x, ped.y), (px, py)) + 180.0,
        None => ped.angle + 180.0,
    };
    ped.state = 4; // the run
    ped.angle = away;
    // The burning ped does not choose a new behaviour while it flees
    // (`Ped::set_objective_timer`): the run below moves it.
    ped.timer = PED_FLEE_TICKS;
    // `Char::DrownPed` puts out the fire of a ped that stands in the
    // water; the water check of the tick runs before the loop.
    if in_water {
        ped.on_fire = false;
    }
    // The fire keeps hitting the ped: its blame stays fresh while it
    // burns (a burning ped takes a hundred ticks to die, past the blame
    // timer).
    if ped.on_fire && ped.blame.is_some() {
        ped.blame_ticks = BLAME_TICKS;
    }
    ped.health = ped.health.saturating_sub(1);
    if ped.health == 0 {
        let gang = ped.gang.clone();
        let occupation = ped.occupation;
        let remap = ped.remap;
        let (kind, blame) = (ped.kind, ped.blame);
        ped.die(PedDeath::Burned, None, rng);
        burned_out.push((gang.clone(), player_on_foot));
        // The kill score of the burning dead, when the fire was the
        // player's (the blame of the flame).
        if let Some(cause) = blame {
            delayed_kills.push(PedKill {
                kind,
                has_gang: gang.is_some(),
                gang,
                occupation,
                remap,
                cause,
            });
        }
        // A ped that burned to death lies on the ground as a body.
        return true;
    }
    // The fleeing ped runs: it falls through to the movement code,
    // which moves it away from the one that set it alight.
    false
}

/// The place a waiting ped walks to and waits at: a roadblock guard its
/// spot (`guard_spot_24`, `Police::SpawnRoadblockGuard_56F5C0`), a bus
/// customer its stop (`enter_bus_30`), a train customer its platform
/// (`wait_for_train_29` - while its train takes passengers in, the door
/// of the coach, `enter_train_37`).  A ped that flees a threat does not
/// wait (the flee wins): `None` for it and for every other ped.
pub(super) fn ped_waiting_target(
    ped: &Ped,
    transport: &crate::renderer::transport::Transport,
    parked_cars: &[ParkedCarSprite],
) -> Option<(f32, f32)> {
    if ped.flee_from.is_some() {
        return None;
    }
    if let Some(spot) = ped.guard_spot {
        return Some(spot);
    }
    if let Some(stop_index) = ped.bus_stop {
        return Some(transport.stops()[stop_index].waiting_place());
    }
    if let Some(station_index) = ped.train_station {
        let station = &transport.train_stations()[station_index];
        // The customer waits on the platform of its station
        // (`Ped::EnterPublicTransport_45EE70`, `wait_for_train_29`).
        let mut target = (
            station.platform.x as f32 + station.platform.w as f32 / 2.0,
            station.platform.y as f32 + station.platform.h as f32 / 2.0,
        );
        // While its train takes passengers in (the platform state 2),
        // it walks to the door of the coach instead
        // (`enter_train_37`, `Ped::WaitForTrain_46D030`).
        if station.platform_state == 2 {
            if let Some(train) = transport
                .trains()
                .iter()
                .find(|train| train.station == station_index)
            {
                if let Some(coach) = train
                    .carriages
                    .get(1)
                    .and_then(|index| parked_cars.get(*index))
                {
                    if coach.model == crate::cars::models::TRAIN {
                        target = super::transport::door_point_beside_coach(coach, ped.x, ped.y);
                    }
                }
            }
        }
        return Some(target);
    }
    None
}

/// One walk step along the ped's current facing (`Char::
/// UpdateWalking_54C7E0` as the waiting branch walks it): the place is
/// taken only when the tile ahead is free of walls and cars.
pub(super) fn step_ped_along(ped: &mut Ped, map: &GmpMap, parked_cars: &[ParkedCarSprite]) {
    let step = ped_speed(ped.state);
    let (sin, cos) = ped.angle.to_radians().sin_cos();
    let nx = ped.x + sin * step;
    let ny = ped.y + cos * step;
    let ahead_x = nx + sin * PED_WALL_PADDING;
    let ahead_y = ny + cos * PED_WALL_PADDING;
    if !map.wall_blocks_move(ped.x, ped.y, ahead_x, ahead_y, ped.z)
        && cars_block_move_index(parked_cars, nx, ny, ped.z).is_none()
    {
        ped.x = nx;
        ped.y = ny;
    }
}

/// Walk the ped toward (`tx`, `ty`) at the speed of `state`
/// (`Char::UpdateWalking_54C7E0`): face the place and step if free.
pub(super) fn step_ped_toward(
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    tx: f32,
    ty: f32,
    state: u8,
) {
    ped.state = state;
    ped.angle = angle_between((ped.x, ped.y), (tx, ty));
    step_ped_along(ped, map, parked_cars);
}

/// The outcome of one tick of a script objective: whether the ped's
/// tick is spent on it, and a punch landed this tick (applied after
/// the walk, like the mugger's, because the walk borrows the peds):
/// `punch_ped` is the script variable of the punched ped.
#[derive(Debug, Default)]
pub(super) struct ObjectiveOutcome {
    pub(super) handled: bool,
    pub(super) punch_ped: Option<usize>,
    pub(super) punch_player: bool,
}

/// One tick of the objective the script set on a ped
/// (`Ped::SetObjective`, `Char` objective state machines): the
/// objectives the rebuild honours today -
///
/// * `wait_on_foot_26` / `guard_area_25` / `no_obj_0`: stand (never
///   passes);
/// * `guard_spot_24`: the spot is stored on the ped at set time and
///   the waiting logic holds it - not handled here;
/// * `goto_area_on_foot_12` / `walk_to_point_17`: walk to the
///   coordinate, passes on arrival;
/// * `goto_char_on_foot_16`: walk to the target ped, passes close,
///   fails when the target is gone;
/// * `kill_char_on_foot_20` / `kill_char_any_means_19` /
///   `punch_char_23`: chase the target ped and punch it in range
///   (the weapon fire of a script ped comes with the threat AI),
///   passes when it is dead;
/// * `flee_char_on_foot_till_safe_2` / `flee_char_on_foot_always_3`:
///   run from the target ped (the till-safe one passes out of
///   [`THREAT_SAFE_DISTANCE`]);
/// * `enter_car_as_driver_35`: walk to the car and get in (driver or
///   passenger by the variant), passes in the car;
/// * `leave_car_36`: get out where the car stands, passes on foot;
/// * `wait_in_car_27` / `follow_car_in_car_55`: stay in the car
///   (never passes here; the driving AI comes later);
/// * `destroy_object_58`: walk to the object, passes when it is gone
///   (damaging objects comes with the weapons).
///
/// Every other objective is not handled - the ped falls through to
/// its ordinary behaviour and the pass state stands.
///
/// `targets` is the pre-walk snapshot of the script peds
/// `(variable, x, y, z, dead)`; `objects` the script objects'
/// `(variable, x, y)`; the player resolves by `player_var_index`.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_script_objective(
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    targets: &[(usize, f32, f32, f32, bool)],
    objects: &[(usize, f32, f32)],
    player_var_index: usize,
    player_pos: Option<(f32, f32, f32)>,
    player_dead: bool,
) -> ObjectiveOutcome {
    let mut outcome = ObjectiveOutcome::default();
    let Some(objective) = ped.objective else {
        return outcome;
    };
    if ped.health == 0 {
        return outcome;
    }
    let stand = |ped: &mut Ped| {
        ped.state = 7;
        ped.timer = 1_000_000;
    };
    let resolve_ped = |var: u16| -> Option<(f32, f32, f32, bool)> {
        if var as usize == player_var_index {
            player_pos.map(|(x, y, z)| (x, y, z, player_dead))
        } else {
            targets
                .iter()
                .find(|(v, ..)| *v == var as usize)
                .map(|(_, x, y, z, dead)| (*x, *y, *z, *dead))
        }
    };
    let distance_to = |tx: f32, ty: f32| ((ped.x - tx).powi(2) + (ped.y - ty).powi(2)).sqrt();
    match objective.id {
        // no_obj_0, guard_area_25, wait_on_foot_26: stand, never passes.
        0 | 25 | 26 => {
            stand(ped);
            outcome.handled = true;
        }
        // guard_spot_24: held by the waiting logic (the spot was
        // stored when the objective was set).
        24 => {}
        // goto_area_on_foot_12, walk_to_point_17: walk to the
        // coordinate; passes within half a tile.
        12 | 17 => {
            if let Some(crate::script::CharObjectiveTarget::Coord(x, y, _)) = objective.target {
                if distance_to(x, y) < 0.5 {
                    stand(ped);
                    ped.objective_status = 1;
                } else {
                    step_ped_toward(ped, map, parked_cars, x, y, 3);
                }
                outcome.handled = true;
            }
        }
        // goto_char_on_foot_16: walk to the target ped; passes close,
        // fails when the target is gone.
        16 => {
            if let Some(crate::script::CharObjectiveTarget::Var(var)) = objective.target {
                match resolve_ped(var) {
                    Some((tx, ty, _, dead)) if !dead => {
                        if distance_to(tx, ty) < 0.75 {
                            stand(ped);
                            ped.objective_status = 1;
                        } else {
                            step_ped_toward(ped, map, parked_cars, tx, ty, 3);
                        }
                    }
                    _ => {
                        stand(ped);
                        ped.objective_status = 2;
                    }
                }
                outcome.handled = true;
            }
        }
        // kill_char_any_means_19, kill_char_on_foot_20, punch_char_23:
        // chase and punch the target ped; passes when it is dead.
        19 | 20 | 23 => {
            if let Some(crate::script::CharObjectiveTarget::Var(var)) = objective.target {
                match resolve_ped(var) {
                    Some((tx, ty, _, dead)) if !dead => {
                        if distance_to(tx, ty) <= 0.9 {
                            ped.angle = angle_between((ped.x, ped.y), (tx, ty));
                            stand(ped);
                            if ped.fire_timer > 0 {
                                ped.fire_timer -= 1;
                            } else {
                                ped.fire_timer = 15;
                                if var as usize == player_var_index {
                                    outcome.punch_player = true;
                                } else {
                                    // The script variable of the punched
                                    // ped; the caller finds its pool slot.
                                    outcome.punch_ped = Some(var as usize);
                                }
                            }
                        } else {
                            step_ped_toward(ped, map, parked_cars, tx, ty, 4);
                        }
                    }
                    Some(_) => {
                        stand(ped);
                        ped.objective_status = 1;
                    }
                    None => {
                        stand(ped);
                        ped.objective_status = 2;
                    }
                }
                outcome.handled = true;
            }
        }
        // flee_char_on_foot_till_safe_2, flee_char_on_foot_always_3:
        // run from the target ped.
        2 | 3 => {
            if let Some(crate::script::CharObjectiveTarget::Var(var)) = objective.target {
                if let Some((tx, ty, _, _)) = resolve_ped(var) {
                    if objective.id == 2 && distance_to(tx, ty) > THREAT_SAFE_DISTANCE {
                        stand(ped);
                        ped.objective_status = 1;
                    } else {
                        ped.state = 4;
                        ped.angle = angle_between((tx, ty), (ped.x, ped.y));
                        step_ped_along(ped, map, parked_cars);
                    }
                    outcome.handled = true;
                }
            }
        }
        // enter_car_as_driver_35: walk to the car and get in.
        35 => {
            if let Some(crate::script::CharObjectiveTarget::Var(car_var)) = objective.target {
                match parked_cars.iter().find(|c| c.var_index == car_var as usize) {
                    Some(car) => {
                        let (cx, cy) = (car.x, car.y);
                        if distance_to(cx, cy) < 1.2 {
                            ped.in_car_var = Some(car_var as usize);
                            stand(ped);
                            ped.objective_status = 1;
                        } else {
                            step_ped_toward(ped, map, parked_cars, cx, cy, 3);
                        }
                    }
                    None => {
                        stand(ped);
                        ped.objective_status = 2;
                    }
                }
                outcome.handled = true;
            }
        }
        // leave_car_36: get out where the car stands; passes on foot.
        36 => {
            if let Some(car_var) = ped.in_car_var {
                if let Some(car) = parked_cars.iter().find(|c| c.var_index == car_var) {
                    let (cx, cy, cz) = (car.x, car.y, car.z);
                    ped.in_car_var = None;
                    ped.x = cx;
                    ped.y = cy;
                    ped.z = cz;
                } else {
                    ped.in_car_var = None;
                }
            }
            stand(ped);
            ped.objective_status = 1;
            outcome.handled = true;
        }
        // wait_in_car_27: stay in the car (never passes here).
        27 => {
            if ped.in_car_var.is_some() {
                outcome.handled = true;
            }
        }
        // patrol_on_foot_42: walk the patrol route the script built
        // (`ADD_PATROL_POINT`), looping back to the first point; a route
        // without points stands.  The engine walks it with the pathfinder;
        // the rebuild walks straight at the point (the level match of the
        // points is the locate-char simplification).
        42 => {
            if ped.patrol.is_empty() {
                stand(ped);
            } else {
                let (tx, ty, _) = ped.patrol[ped.patrol_index % ped.patrol.len()];
                if distance_to(tx, ty) < 0.5 {
                    ped.patrol_index = (ped.patrol_index + 1) % ped.patrol.len();
                } else {
                    step_ped_toward(ped, map, parked_cars, tx, ty, 3);
                }
            }
            outcome.handled = true;
        }
        // follow_car_in_car_55: stay in the target car (the driving
        // AI comes later).
        55 => {
            if let Some(crate::script::CharObjectiveTarget::Var(car_var)) = objective.target {
                if ped.in_car_var == Some(car_var as usize) {
                    outcome.handled = true;
                }
            }
        }
        // follow_car_on_foot_with_offset_56: walk after the car, keeping
        // the offset point `FollowCarOnFootWithOffset` computes - the
        // distance out of the car at the angle off its facing; fails when
        // the car is gone (the engine fails it on the despawn).
        56 => {
            if let Some(crate::script::CharObjectiveTarget::Var(car_var)) = objective.target {
                match parked_cars.iter().find(|c| c.var_index == car_var as usize) {
                    Some(car) => {
                        let (angle_deg, dist) = ped.follow_car.unwrap_or((0.0, 1.0));
                        // The engine: `ang = car_rotation - offset_angle`,
                        // then the point at `sin`/`cos` of it - the same
                        // convention as the walk (0 degrees = +y, south).
                        let ang = (car.rotation - angle_deg).to_radians();
                        let tx = car.x + ang.sin() * dist;
                        let ty = car.y + ang.cos() * dist;
                        step_ped_toward(ped, map, parked_cars, tx, ty, 3);
                    }
                    None => {
                        stand(ped);
                        ped.objective_status = 2;
                    }
                }
                outcome.handled = true;
            }
        }
        // destroy_object_58: walk to the object; passes when it is gone.
        58 => {
            if let Some(crate::script::CharObjectiveTarget::Var(var)) = objective.target {
                match objects.iter().find(|(v, ..)| *v == var as usize) {
                    Some(&(_, tx, ty)) => {
                        if distance_to(tx, ty) > 0.9 {
                            step_ped_toward(ped, map, parked_cars, tx, ty, 3);
                        } else {
                            stand(ped);
                        }
                    }
                    None => {
                        stand(ped);
                        ped.objective_status = 1;
                    }
                }
                outcome.handled = true;
            }
        }
        _ => {}
    }
    outcome
}

/// One tick of the Elvis chain follow (`PedGroup::UpdateFormation` for a
/// chain group, `follow_char_9`): every follower follows the ped ahead
/// of him with the tiered speeds and stands within 3/16 tile of him
/// (`Ped::FollowTargetStateMachine`, `Ped.cpp:9175`); a scattered chain
/// flees the player for ever instead (`flee_char_on_foot_always_3`).
/// `player` is the place of the living player, when there is one.
/// Returns true when the ped is following or fleeing (it does not
/// wander).
pub(super) fn tick_ped_elvis_follow(
    ped: &mut Ped,
    ped_index: usize,
    elvis_pred: &[Option<usize>],
    ped_positions: &[(f32, f32, f32)],
    player: Option<(f32, f32)>,
) -> bool {
    if ped.kind != PedKind::Elvis || ped.dead_timer != 0 || ped.health == 0 {
        return false;
    }
    if ped.flee_always {
        return match player {
            Some((px, py)) => {
                ped.state = 4; // the run
                ped.angle = angle_between((px, py), (ped.x, ped.y));
                ped.timer = GANG_CHASE_TICKS;
                true
            }
            None => {
                ped.flee_always = false;
                false
            }
        };
    }
    if ped.elvis_leader {
        return false;
    }
    let Some(pred_index) = elvis_pred[ped_index] else {
        return false;
    };
    let (tx, ty, tz) = ped_positions[pred_index];
    let dist = (ped.x - tx).abs().max((ped.y - ty).abs());
    // The ped ahead is on another level (he climbed away): no follow
    // this tick.
    if (ped.z - tz).abs() >= 1.0 {
        return false;
    }
    if dist < ELVIS_STAND_DISTANCE {
        ped.state = 7; // stands behind him
        ped.timer = GANG_CHASE_TICKS;
    } else if ped.timer <= 1 {
        // The tiers of the engine (>1/2 run, >5/16 brisk, else walk),
        // re-aimed only when the behaviour timer runs out, so a veer
        // around an obstacle keeps its course (like the crew hunt).
        ped.state = if dist > 0.5 {
            4
        } else if dist > 5.0 / 16.0 {
            3
        } else {
            1
        };
        ped.angle = angle_between((ped.x, ped.y), (tx, ty));
        ped.timer = GANG_CHASE_TICKS;
    }
    true
}

/// One tick of the follow of a script ped group (`PedGroup::
/// UpdateFormation`: the members walk after their leader - the member
/// before it in a chain): the same tiered speeds as the Elvis follow,
/// standing within [`ELVIS_STAND_DISTANCE`] of the target.  `group_pred`
/// names the follow target of every member by its pool index.  Returns
/// true while the ped follows (it does not wander).
pub(super) fn tick_ped_group_follow(
    ped: &mut Ped,
    ped_index: usize,
    group_pred: &[Option<usize>],
    ped_positions: &[(f32, f32, f32)],
) -> bool {
    if ped.group == 0 || ped.group_leader || ped.dead_timer != 0 || ped.health == 0 {
        return false;
    }
    let Some(pred_index) = group_pred.get(ped_index).copied().flatten() else {
        return false;
    };
    let (tx, ty, tz) = ped_positions[pred_index];
    let dist = (ped.x - tx).abs().max((ped.y - ty).abs());
    // The target is on another level: no follow this tick.
    if (ped.z - tz).abs() >= 1.0 {
        return false;
    }
    if dist < ELVIS_STAND_DISTANCE {
        ped.state = 7; // stands behind the target
        ped.timer = GANG_CHASE_TICKS;
    } else if ped.timer <= 1 {
        ped.state = if dist > 0.5 {
            4
        } else if dist > 5.0 / 16.0 {
            3
        } else {
            1
        };
        ped.angle = angle_between((ped.x, ped.y), (tx, ty));
        ped.timer = GANG_CHASE_TICKS;
    }
    true
}

/// One tick of the car thief (`Ped::CarThief_AI`, `Ped.cpp:2997`): it
/// looks for the nearest car (not the player's, not wrecked, not moving,
/// in range) and validates it - not a police car, train or bus, and a
/// car that drives with an AI driver, so never a parked car of the level
/// script ([`is_thief_target`]) - walks to it and jacks it (the jack is
/// collected in `carjacks` for after the walk).  A nearest car the thief
/// may not steal makes it do nothing this tick.  Returns true while the
/// thief is at it.
pub(super) fn tick_ped_car_thief(
    ped_index: usize,
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    player_car: Option<usize>,
    carjacks: &mut Vec<(usize, usize)>,
) -> bool {
    if ped.kind != PedKind::CarThief || ped.health == 0 || ped.dead_timer != 0 {
        return false;
    }
    match ped.steal_target {
        Some(car_index) => {
            let valid = parked_cars.get(car_index).is_some_and(|car| {
                player_car != Some(car_index)
                    && is_thief_target(car)
                    && car_speed(car) < THIEF_ENTER_SPEED
            });
            if !valid {
                ped.steal_target = None;
                return false;
            }
            let Some(car) = parked_cars.get(car_index) else {
                return false;
            };
            let (cx, cy) = (car.x, car.y);
            let distance = ((ped.x - cx).powi(2) + (ped.y - cy).powi(2)).sqrt();
            let reach = car.half_w.max(car.half_h) + 0.5;
            if distance <= reach {
                // At the car: jack it (deferred to after the walk).
                carjacks.push((ped_index, car_index));
                ped.steal_target = None;
                return true;
            }
            if distance > THIEF_LOSE_RANGE {
                ped.steal_target = None;
                return false;
            }
            // Walk to the car - straight at it when that step is open,
            // else around the walls in the way ([`chase_path_angle`]):
            // aiming through a wall every tick left the thief jittering
            // against it while its car stood on the other side.  The
            // behaviour timer stays alive so it does not pick a new
            // behaviour mid-walk.
            ped.state = 4; // the run
            ped.angle = direct_or_routed(ped, map, parked_cars, (cx, cy));
            ped.timer = GANG_CHASE_TICKS;
            true
        }
        None => {
            // The engine validates the nearest car only: a car the thief
            // may not steal - the parked car of the level script, a
            // police car - makes the thief do nothing this tick; it does
            // not step over it to a car behind it.
            if let Some(index) =
                nearest_thief_target(parked_cars, player_car, ped.x, ped.y, THIEF_SEEK_RANGE)
                    .filter(|index| is_thief_target(&parked_cars[*index]))
            {
                ped.steal_target = Some(index);
            }
            false
        }
    }
}

/// The taxi customer gets out of the taxi (`leave_car_36`, then
/// `flee_on_foot_till_safe_1`, reG2 `Source/Ped.cpp:3288`): it steps out
/// beside the car - the passenger side first, the other when no ground
/// stands there - and runs from the car until it is safe, an ordinary
/// pedestrian again.
fn taxi_leave(ped: &mut Ped, map: &GmpMap, car: &ParkedCarSprite) {
    let rad = car.rotation.to_radians();
    let (sin, cos) = rad.sin_cos();
    let side = car.half_w + 0.35;
    // To the right of the heading first (`-cos`, `sin` at 0 degrees is
    // west, the right hand of a car facing south), then the left.
    let mut spot = (car.x, car.y);
    for (cx, cy) in [
        (car.x - cos * side, car.y + sin * side),
        (car.x + cos * side, car.y - sin * side),
    ] {
        if ped_ground(map, cx, cy, car.z, true).is_some() {
            spot = (cx, cy);
            break;
        }
    }
    ped.x = spot.0;
    ped.y = spot.1;
    ped.z = car.z;
    ped.taxi_car = None;
    ped.taxi_stopped = 0;
    ped.kind = PedKind::Dummy;
    ped.flee_from = Some((car.x, car.y));
    ped.threat_flee = true;
    ped.state = 4; // the run
    ped.timer = PED_FLEE_TICKS;
}

/// One tick of a taxi customer (`Ped::TaxiCustomer_AI`, reG2
/// `Source/Ped.cpp:3154`).
///
/// Without a taxi it walks until a free taxi (`free_taxis`, the
/// `TaxiList`) comes within two tiles (Chebyshev), then it hails it:
/// the taxi halts (`Car::HaltAIDriving`), the customer walks to it
/// (the objective `enter_car_as_driver_35` as a passenger, door 3) and
/// boards when he reaches it, and the taxi drives on.  While he walks
/// to it, a taxi that is taken, driven by the player or rolls more
/// than two tiles away makes him give up and the taxi drive on
/// (the failed `enter_car_as_driver_35`).  In the taxi he is hidden
/// and follows the car (the objective `time_waited_in_car_31`): a
/// burning taxi (the damage level three and over) forces him out, a
/// taxi without a driver lets him out, and a taxi that stands for
/// [`TAXI_STOP_EXIT_TICKS`] ticks lets him out fleeing the driver
/// (a moving taxi resets the count); a destroyed taxi kills him (the
/// explosion itself kills him; the check here is the backstop).
/// The halts and resumes are recorded for after the walk, like the
/// carjacks.  Returns whether the customer is busy (it does not
/// wander).
///
/// **Rebuild simplifications**: the engine waits forty ticks after
/// the decision before looking for a taxi (`mObjectiveTimer`); the
/// rebuild looks at once - the hail is already gated on a free taxi
/// within two tiles.  The engine tries the passenger door (door 3);
/// the rebuild walks to the car and boards within its reach, like
/// the car thief.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_ped_taxi_customer(
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    player_car: Option<usize>,
    free_taxis: &[usize],
    taxi_claims: &mut Vec<usize>,
    taxi_halts: &mut Vec<(usize, bool)>,
    rng: &mut PedRng,
) -> bool {
    if ped.kind != PedKind::TaxiCustomer || ped.health == 0 || ped.dead_timer != 0 {
        return false;
    }
    // Riding in the taxi: inside the car, following it.
    if let Some(car_index) = ped.taxi_car {
        let Some(car) = parked_cars.get(car_index) else {
            // The taxi is gone (its removal killed the customer).
            ped.taxi_car = None;
            return false;
        };
        ped.x = car.x;
        ped.y = car.y;
        ped.z = car.z;
        if car.damage.is_destroyed() {
            // A destroyed taxi kills its passenger (the explosion
            // itself kills him; a car that burned down to its wreck
            // takes him here).
            ped.taxi_car = None;
            ped.take_damage(10000, PedDeath::Killed, None, rng);
            return false;
        }
        // A burning taxi forces the passenger out (`bForcedOutOfTaxi`,
        // reG2 `Source/Ped.cpp:3279`: the damage level three and
        // over), and so does a taxi without a driver (reG2
        // `Source/Ped.cpp:3294`: the driver was taken out and nobody
        // drives it).
        if car.damage.is_burning() || (car.driver.is_none() && player_car != Some(car_index)) {
            taxi_leave(ped, map, car);
            return false;
        }
        // The stopped count: a moving taxi resets it
        // (`mObjectiveTimer = 0`, reG2 `Source/Ped.cpp:3272`); at
        // [`TAXI_STOP_EXIT_TICKS`] stopped ticks the customer gets out
        // and flees the driver (reG2 `Source/Ped.cpp:3286`).  The
        // rebuild reads the speed the way the traffic does - under a
        // hundredth of a tile a tick stands still, where the engine
        // tests its fixed-point velocity for zero.
        if car_speed(car) < 0.01 {
            ped.taxi_stopped += 1;
        } else {
            ped.taxi_stopped = 0;
        }
        if ped.taxi_stopped >= TAXI_STOP_EXIT_TICKS {
            taxi_leave(ped, map, car);
            return false;
        }
        return true;
    }
    // Hail: look for a free taxi within two tiles
    // (`TaxiList::GetTaxiNear` under `kFpTwo`, reG2
    // `Source/Ped.cpp:3175`).
    if ped.taxi_target.is_none() {
        let mut best: Option<(f32, usize)> = None;
        for &car_index in free_taxis {
            if taxi_claims.contains(&car_index) || player_car == Some(car_index) {
                continue;
            }
            let Some(car) = parked_cars.get(car_index) else {
                continue;
            };
            if (ped.z - car.z).abs() >= 1.0 {
                continue;
            }
            let chebyshev = (ped.x - car.x).abs().max((ped.y - car.y).abs());
            if chebyshev < TAXI_HAIL_RANGE
                && best
                    .as_ref()
                    .is_none_or(|(distance, _)| chebyshev < *distance)
            {
                best = Some((chebyshev, car_index));
            }
        }
        let Some((_, car_index)) = best else {
            return false;
        };
        ped.taxi_target = Some(car_index);
        // The taxi halts while the customer walks to it
        // (`Car::HaltAIDriving`, reG2 `Source/Ped.cpp:3190`); the cry
        // of the hail is the voice event 5 (reG2 `Source/Ped.cpp:3183`).
        taxi_halts.push((car_index, true));
        ped.set_voice_event(5);
    }
    // Walk to the hailed taxi and board it.
    let car_index = ped.taxi_target.expect("the hailed taxi");
    let Some(car) = parked_cars.get(car_index) else {
        // The taxi is gone: the customer walks on.
        ped.taxi_target = None;
        return false;
    };
    let chebyshev = (ped.x - car.x).abs().max((ped.y - car.y).abs());
    // A taxi that is taken (a customer boarded it, it burns, its AI
    // driver is gone), driven by the player, or more than two tiles
    // away ends the hail: the customer gives up and the taxi drives
    // on (the failed `enter_car_as_driver_35`, reG2
    // `Source/Ped.cpp:3241`).
    if !free_taxis.contains(&car_index)
        || taxi_claims.contains(&car_index)
        || player_car == Some(car_index)
        || chebyshev > TAXI_HAIL_RANGE
    {
        ped.taxi_target = None;
        ped.kind = PedKind::Dummy;
        taxi_halts.push((car_index, false));
        return false;
    }
    let distance = ((ped.x - car.x).powi(2) + (ped.y - car.y).powi(2)).sqrt();
    let reach = car.half_w.max(car.half_h) + 0.5;
    if distance <= reach && car_speed(car) < THIEF_ENTER_SPEED {
        // At the taxi, stopped enough: board it and let it drive on
        // (`ResumeAIDriving`, reG2 `Source/Ped.cpp:3227`); the voice
        // event 6 is the boarding (reG2 `Source/Ped.cpp:3226`).
        ped.taxi_car = Some(car_index);
        ped.taxi_target = None;
        ped.taxi_stopped = 0;
        taxi_claims.push(car_index);
        taxi_halts.push((car_index, false));
        ped.set_voice_event(6);
        return true;
    }
    // Walk to the taxi - straight at it when that step is open, else
    // around the walls in the way ([`direct_or_routed`]), like the car
    // thief; the behaviour timer stays alive so it does not pick a new
    // behaviour mid-walk.
    ped.state = 4; // the run
    ped.angle = direct_or_routed(ped, map, parked_cars, (car.x, car.y));
    ped.timer = GANG_CHASE_TICKS;
    true
}

/// One tick of the flee of a ped that runs away from a threat (a shot or
/// a hit) or from the car it was robbed of: it runs until it is safe
/// again - a threat flee is safe more than [`THREAT_SAFE_DISTANCE`]
/// tiles (Chebyshev) from the threat (`flee_char_on_foot_till_safe_2`),
/// the car flee at `PED_FLEE_DISTANCE` - then it walks like every other
/// pedestrian.
///
/// The way out is the first step of the shortest walkable way to a safe
/// tile ([`flee_escape_angle`]): the engine's ped keeps its flee facing
/// and veers around walls until it is safe, and a greedy step-by-step
/// choice does not.  On the stairs of `ste.gmp` at (117, 134) the
/// shooter north-east of the ped makes the direct way south and the
/// side way east, both into walls - a ped re-aiming every tick crept
/// back and forth in the corner for hundreds of ticks, its angle
/// flipping between the two, and never got safe or cooled down.  The
/// shortest way out is west, down the stairs, so the ped runs down
/// them instead.
///
/// When no safe tile is in reach, the ped takes the free, walkable way
/// that gains the most distance from the threat this tick.
pub(super) fn tick_ped_flee(ped: &mut Ped, map: &GmpMap, parked_cars: &[ParkedCarSprite]) {
    let Some((cx, cy)) = ped.flee_from else {
        return;
    };
    let safe = if ped.threat_flee {
        (ped.x - cx).abs().max((ped.y - cy).abs()) > THREAT_SAFE_DISTANCE
    } else {
        ((ped.x - cx).powi(2) + (ped.y - cy).powi(2)).sqrt() > PED_FLEE_DISTANCE
    };
    if safe {
        ped.flee_from = None;
        ped.threat_flee = false;
        return;
    }
    ped.state = 4; // the run
    let step = ped_speed(4);
    // The way out: the first step of the shortest walkable way to a
    // safe tile, when that step is open from where the ped stands.
    let mut chosen = flee_escape_angle(ped, map, parked_cars, (cx, cy))
        .and_then(|angle| open_near_angle(ped, map, parked_cars, angle));
    if chosen.is_none() {
        // No safe tile in reach: the free, walkable way that gains the
        // most distance from the threat.  The direct way is tried first
        // and only a strictly better way replaces it.
        let away = angle_between((cx, cy), (ped.x, ped.y));
        let mut best_gain = f32::MIN;
        chosen = Some(away);
        for offset in [0.0, 45.0, -45.0, 90.0, -90.0, 135.0, -135.0, 180.0] {
            let candidate = away + offset;
            let (sin, cos) = candidate.to_radians().sin_cos();
            let nx = ped.x + sin * step;
            let ny = ped.y + cos * step;
            let ahead_x = nx + sin * PED_WALL_PADDING;
            let ahead_y = ny + cos * PED_WALL_PADDING;
            let open = !map.wall_blocks_move(ped.x, ped.y, ahead_x, ahead_y, ped.z)
                && cars_block_move_index(parked_cars, nx, ny, ped.z).is_none()
                && ped_ground(map, nx, ny, ped.z, true).is_some();
            if !open {
                continue;
            }
            let gain = ((nx - cx).powi(2) + (ny - cy).powi(2)).sqrt();
            if gain > best_gain {
                best_gain = gain;
                chosen = Some(candidate);
            }
        }
    }
    ped.angle = chosen.expect("the flee always chooses a way");
    // The fleeing ped does not choose a new behaviour while it runs away.
    ped.timer = PED_FLEE_TICKS;
}

/// The direction of the first step of the shortest walkable way from the
/// ped to a tile that is safe from the threat at (`cx`, `cy`) - beyond
/// [`THREAT_SAFE_DISTANCE`] (Chebyshev) for a threat flee, beyond
/// [`PED_FLEE_DISTANCE`] for the car flee - or `None` when no safe tile
/// is within twelve tiles or the ped's own tile is already safe.
///
/// A tile step is walkable when the centre-to-centre move crosses no
/// wall (`GmpMap::wall_blocks_move`), the far tile has walkable
/// ground from the near tile's height ([`ped_ground`], escaping onto
/// any surface) and no car stands on the far tile.  `None` also when
/// the ped stands on a safe tile centre but is itself not safe yet
/// (at its edge): the caller then takes the way that gains distance
/// until it leaves the tile.
fn flee_escape_angle(
    ped: &Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    threat: (f32, f32),
) -> Option<f32> {
    let (cx, cy) = threat;
    tile_path_angle(
        ped,
        map,
        parked_cars,
        &|tx, ty| {
            let (ccx, ccy) = (tx as f32 + 0.5, ty as f32 + 0.5);
            if ped.threat_flee {
                (ccx - cx).abs().max((ccy - cy).abs()) > THREAT_SAFE_DISTANCE
            } else {
                ((ccx - cx).powi(2) + (ccy - cy).powi(2)).sqrt() > PED_FLEE_DISTANCE
            }
        },
        Some(threat),
        12,
    )
}

/// The direction of the first step of the shortest walkable way from the
/// ped to the tile of the target at (`tx`, `ty`) - the way a hunting ped
/// (cop, crew, hostile gang member) runs around the walls between it
/// and its target instead of jittering against them, or `None` when no
/// such way is within sixteen tiles or the ped already stands on the
/// target tile.  A tile step is walkable as in [`flee_escape_angle`],
/// stepping onto any surface: a hunter crosses roads and tracks after
/// its target.
fn chase_path_angle(
    ped: &Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    target: (f32, f32),
) -> Option<f32> {
    let goal = (target.0.floor() as i32, target.1.floor() as i32);
    tile_path_angle(ped, map, parked_cars, &|tx, ty| (tx, ty) == goal, None, 16)
}

/// The first step of the cheapest walkable way from the ped's tile to a
/// tile satisfying `is_goal`, within `radius` tiles - a Dijkstra search
/// over the tile grid.  A step costs one, plus two more when
/// `avoid_from` is given and the step takes the ped closer to that
/// place than the tile it leaves.  `None` when no goal tile is in reach
/// or the ped's own tile already satisfies the goal.
fn tile_path_angle(
    ped: &Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    is_goal: &dyn Fn(i32, i32) -> bool,
    avoid_from: Option<(f32, f32)>,
    radius: i32,
) -> Option<f32> {
    let (sx, sy) = (ped.x.floor() as i32, ped.y.floor() as i32);
    if is_goal(sx, sy) {
        return None;
    }
    let start_top = ped_ground(map, sx as f32 + 0.5, sy as f32 + 0.5, ped.z, true).unwrap_or(ped.z);
    let size = (2 * radius + 1) as usize;
    let index = |x: i32, y: i32| -> Option<usize> {
        let dx = x - sx + radius;
        let dy = y - sy + radius;
        if dx < 0 || dy < 0 || dx as usize >= size || dy as usize >= size {
            None
        } else {
            Some(dy as usize * size + dx as usize)
        }
    };
    // The parent of each reached tile, the height walked on in it and
    // the cost of the way there.  The way out is the cheapest: a step
    // costs one, plus two more when it takes the ped closer to the
    // place it avoids - so the fleeing ped runs down the stairs west,
    // away from the shooter, instead of east past him along the
    // platform to the south safe tile that is a step nearer.
    let distance = |tx: i32, ty: i32| match avoid_from {
        Some((ax, ay)) => ((tx as f32 + 0.5 - ax).powi(2) + (ty as f32 + 0.5 - ay).powi(2)).sqrt(),
        None => 0.0,
    };
    let mut reached: Vec<Option<(usize, f32, f32)>> = vec![None; size * size];
    let start = index(sx, sy)?;
    reached[start] = Some((start, start_top, 0.0));
    // The heap holds (cost, tile) reversed; the costs are whole numbers
    // (one per step, three toward the threat), scaled so the tile index
    // is the tiebreak of the reversed pair.
    let mut heap: std::collections::BinaryHeap<std::cmp::Reverse<(u32, usize)>> =
        std::collections::BinaryHeap::new();
    heap.push(std::cmp::Reverse((0, start)));
    let mut goal = None;
    while let Some(std::cmp::Reverse((scaled, here))) = heap.pop() {
        let Some(&(_, here_top, here_cost)) = reached.get(here).and_then(|r| r.as_ref()) else {
            continue;
        };
        if (here_cost * 16.0) as u32 != scaled {
            continue;
        }
        let (x, y) = (
            sx + (here % size) as i32 - radius,
            sy + (here / size) as i32 - radius,
        );
        if here != start && is_goal(x, y) {
            goal = Some(here);
            break;
        }
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (tx, ty) = (x + dx, y + dy);
            if !(0..256).contains(&tx) || !(0..256).contains(&ty) {
                continue;
            }
            let Some(next) = index(tx, ty) else {
                continue;
            };
            let (scx, scy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dcx, dcy) = (tx as f32 + 0.5, ty as f32 + 0.5);
            if map.wall_blocks_move(scx, scy, dcx, dcy, here_top) {
                continue;
            }
            let Some(top) = ped_ground(map, dcx, dcy, here_top, true) else {
                continue;
            };
            // A tile whose centre a car stands on is no way through:
            // the ped runs around the car, not into it - except the
            // goal tile of a chase (the tile of the car or the player
            // hunted), which the ped must reach.
            if cars_block_move_index(parked_cars, dcx, dcy, top).is_some()
                && (avoid_from.is_some() || !is_goal(tx, ty))
            {
                continue;
            }
            let step_cost = if distance(tx, ty) < distance(x, y) {
                3.0
            } else {
                1.0
            };
            let cost = here_cost + step_cost;
            if reached[next].is_some_and(|(_, _, known)| cost >= known) {
                continue;
            }
            reached[next] = Some((here, top, cost));
            heap.push(std::cmp::Reverse(((cost * 16.0) as u32, next)));
        }
    }
    let mut step_idx = goal?;
    // Walk back from the goal to the tile right after the ped's own.
    while reached[step_idx].expect("the goal is reached").0 != start {
        step_idx = reached[step_idx].expect("the goal is reached").0;
    }
    if step_idx == start {
        return None;
    }
    let gx = sx + (step_idx % size) as i32 - radius;
    let gy = sy + (step_idx / size) as i32 - radius;
    Some(angle_between(
        (ped.x, ped.y),
        (gx as f32 + 0.5, gy as f32 + 0.5),
    ))
}

/// The open way nearest to the wanted direction `desired`: the wanted
/// direction when it is open ([`chase_step_open`]), else the first open
/// direction turning away from it in 22.5 degree steps - the veer of
/// the engine's walker around a wall corner, where the straight line
/// to the next tile centre crosses the solid half of a diagonal wall
/// tile the ped stands beside.  `None` when every way is blocked.
fn open_near_angle(
    ped: &Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    desired: f32,
) -> Option<f32> {
    for offset in [
        0.0, 22.5, -22.5, 45.0, -45.0, 67.5, -67.5, 90.0, -90.0, 135.0, -135.0, 180.0,
    ] {
        let angle = desired + offset;
        if chase_step_open(ped, map, parked_cars, angle) {
            return Some(angle);
        }
    }
    None
}

/// Whether a running ped may step in the direction `angle` from where
/// it stands: no wall ahead, no car on the step, and walkable ground on
/// any surface (a hunting or fleeing ped crosses roads and tracks after
/// its target - the pavement rule of the wander is for walking about).
fn chase_step_open(ped: &Ped, map: &GmpMap, parked_cars: &[ParkedCarSprite], angle: f32) -> bool {
    chase_step_open_at(map, parked_cars, ped.x, ped.y, ped.z, angle)
}

/// Whether a running ped may step in the direction `angle` from
/// (`x`, `y`) at height `z` - see [`chase_step_open`].
fn chase_step_open_at(
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
    angle: f32,
) -> bool {
    let step = ped_speed(4);
    let (sin, cos) = angle.to_radians().sin_cos();
    let nx = x + sin * step;
    let ny = y + cos * step;
    !map.wall_blocks_move(
        x,
        y,
        nx + sin * PED_WALL_PADDING,
        ny + cos * PED_WALL_PADDING,
        z,
    ) && cars_block_move_index(parked_cars, nx, ny, z).is_none()
        && ped_ground(map, nx, ny, z, true).is_some()
}

/// Whether walking straight at the target stays open: twelve steps
/// re-aimed at the target from wherever each step lands.  Less
/// lookahead is not enough at a pocket mouth - the first steps in are
/// open, the wall is a few steps on, and a ped that only routes when
/// the very next step is blocked ping-pongs in and out of the pocket
/// forever (seen at (113, 140) of `ste.gmp`, three steps deep).
fn chase_direct_stays_open(
    ped: &Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    target: (f32, f32),
) -> bool {
    let step = ped_speed(4);
    let (mut x, mut y, mut z) = (ped.x, ped.y, ped.z);
    for _ in 0..12 {
        let angle = angle_between((x, y), target);
        if !chase_step_open_at(map, parked_cars, x, y, z, angle) {
            return false;
        }
        let (sin, cos) = angle.to_radians().sin_cos();
        x += sin * step;
        y += cos * step;
        z = ped_ground(map, x, y, z, true).unwrap_or(z);
    }
    true
}

/// The way a hunting ped runs to its target: straight at it when that
/// way stays open, else the first step of the shortest walkable way
/// (near-open turned, [`open_near_angle`]), else straight at it and
/// let the walk veer.
fn direct_or_routed(
    ped: &Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    target: (f32, f32),
) -> f32 {
    let direct = angle_between((ped.x, ped.y), target);
    if chase_direct_stays_open(ped, map, parked_cars, target) {
        return direct;
    }
    chase_path_angle(ped, map, parked_cars, target)
        .and_then(|angle| open_near_angle(ped, map, parked_cars, angle))
        .unwrap_or(direct)
}

/// The way to the nearest pavement within `radius` tiles of the ped, for a
/// ped that stands off the pavement and heads back to it; `None` when there
/// is no pavement in reach (the ped keeps wandering).
///
/// A ped that ran onto a road or a field to escape a car or a shot (the
/// flee of [`move_ped`] lets it leave the pavement) walks back to the
/// nearest pavement once the danger is gone, instead of wandering at
/// random on the road.  The scan checks the centre of every tile in the
/// square at the ped's own height, so on a slope it finds the pavement at
/// the ped's level.
fn nearest_pavement_angle(ped: &Ped, map: &GmpMap, radius: i32) -> Option<f32> {
    let px = ped.x.floor() as i32;
    let py = ped.y.floor() as i32;
    let mut best: Option<(i32, f32, f32)> = None;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let (tx, ty) = (px + dx, py + dy);
            if !(0..256).contains(&tx) || !(0..256).contains(&ty) {
                continue;
            }
            let (cx, cy) = (tx as f32 + 0.5, ty as f32 + 0.5);
            if !is_on_pavement(map, cx, cy, ped.z) {
                continue;
            }
            let dist = dx * dx + dy * dy;
            if best.is_none_or(|(b, _, _)| dist < b) {
                best = Some((dist, cx, cy));
            }
        }
    }
    let (_, x, y) = best?;
    Some(angle_between((ped.x, ped.y), (x, y)))
}

/// One tick of a crew ped on foot hunting the criminal
/// (`objectives_enum::kill_char_on_foot_20`): he runs at the player,
/// shoots at him when the law fires on him (`Ped::ManageWeapon_46F390`,
/// the line of sight; the weapon choice of the police,
/// `Ped::ChooseAttackWeapon_46F490`: an armed attacker, or a criminal
/// in a moving car - a crew ped holds his fire on an unarmed criminal
/// on foot like the walking cop, and busts him on the punch
/// (`Ped.cpp:9652`); too far away on foot, or
/// the criminal speeding away in a car, he goes back to his car
/// (`enter_car_as_driver_35`), and a slow car close by loses its driver
/// to him (`pull_driver_out_32`).  The boarding, the pull-out and the
/// arrest are collected for after the walk.  Returns true while it
/// hunts (it does not wander).
///
/// **Rebuild simplifications**: the engine waits thirty ticks of a fast
/// criminal car before re-entering; the rebuild returns at once.  A
/// crew whose car was taken from it has no car to return to and hunts
/// on foot until it despawns.
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_ped_crew_hunt(
    ped_index: usize,
    ped: &mut Ped,
    map: &GmpMap,
    player: &Player,
    parked_cars: &[ParkedCarSprite],
    wanted_points: i16,
    rng: &mut PedRng,
    gang_shots: &mut Vec<(crate::weapons::Shot, f32, f32, f32)>,
    crew_board: &mut Vec<usize>,
    pull_out_from: &mut Option<usize>,
    arrest_front: &mut Option<bool>,
) -> bool {
    if !matches!(ped.kind, PedKind::Crew(_)) {
        return false;
    }
    let hunting = !ped.on_fire
        && ped.health > 0
        && ped.dead_timer == 0
        && wanted_points > 0
        && !player.is_dead()
        && !player.is_busted();
    if !hunting {
        return false;
    }
    let (px, py, pz) = (player.x, player.y, player.z);
    let max_abs = (ped.x - px).abs().max((ped.y - py).abs());
    let same_level = (ped.z - pz).abs() < 1.0;
    // The car the crew came from, while it still carries the pursuit (a
    // taken car has no task any more).
    let own_car = ped.crew_car.and_then(|index| {
        parked_cars.get(index).and_then(|car| {
            car.traffic
                .as_ref()
                .and_then(|traffic| traffic.pursuit)
                .map(|_| (index, car.x, car.y, car.z))
        })
    });
    let (target, shoot_at) = match player.car_index() {
        None => {
            if let Some((_, cx, cy, _)) = own_car.filter(|_| max_abs > 8.0) {
                // Too far to hunt on foot: back to the car.
                (Some((cx, cy)), None)
            } else {
                // The punch that busts him (`Ped.cpp:9652`): at arm's
                // reach on the same level, the criminal goes down
                // `busted` instead of taking the damage - also when
                // another cop's punch put him down this same tick (the
                // arrest takes over the fall, `begin_busted`).
                if same_level
                    && max_abs <= 1.0
                    && !player.is_jumping()
                    && player.car_transition.is_none()
                {
                    let front = angle_difference(ped.angle, player.angle).abs() > 90.0;
                    *arrest_front = Some(front);
                }
                (Some((px, py)), Some((px, py)))
            }
        }
        Some(car_index) => {
            let (car_speed, car_x, car_y, car_z) = parked_cars
                .get(car_index)
                .map(|car| {
                    (
                        car.physics.as_ref().map_or(0.0, |physics| physics.speed()),
                        car.x,
                        car.y,
                        car.z,
                    )
                })
                .unwrap_or((0.0, px, py, pz));
            let car_dist = ((ped.x - car_x).powi(2) + (ped.y - car_y).powi(2)).sqrt();
            if car_speed <= 0.1 && car_dist <= 1.6 && (ped.z - car_z).abs() < 1.0 {
                // `pull_driver_out_32`: the slow car loses its driver to
                // the crew ped beside it.
                *pull_out_from = Some(car_index);
                (Some((car_x, car_y)), None)
            } else if let Some((_, cx, cy, _)) = own_car {
                // The criminal speeds away: back to the car.
                (Some((cx, cy)), None)
            } else {
                (Some((px, py)), Some((px, py)))
            }
        }
    };
    let mut crew_active = false;
    if let Some((tx, ty)) = target {
        // Boarding their own car (the target is the car of the ped and
        // he stands at it): the ped climbs in and is gone; the car
        // drives again when the last member is back (deferred to after
        // the walk).
        let boarding = own_car.is_some_and(|(index, cx, cy, _)| {
            ped.crew_car == Some(index)
                && (tx - cx).abs() < 0.01
                && (ty - cy).abs() < 0.01
                && ((ped.x - cx).powi(2) + (ped.y - cy).powi(2)).sqrt() <= 1.2
        });
        if boarding {
            crew_board.push(ped_index);
            ped.state = 7;
        } else {
            ped.state = 4; // the run
                           // The ped re-aims at his target only when his
                           // behaviour timer runs out: a veer around an
                           // obstacle (the walk below turns him by a
                           // quarter circle) then keeps its course for
                           // the ticks it needs to get around the car he
                           // came out of, instead of aiming at the
                           // criminal through it every tick.
            if ped.timer <= 1 {
                // Straight at the target when that step is open, else
                // around the walls in the way ([`chase_path_angle`]) -
                // a crew ped re-aiming through a wall every thirty
                // ticks jitters against it on the stairs and tracks.
                ped.angle = direct_or_routed(ped, map, parked_cars, (tx, ty));
                ped.timer = GANG_CHASE_TICKS;
            }
        }
        crew_active = true;
    }
    // The shooting (`Ped::ManageWeapon_46F390`): the reload of the weapon
    // decides, the aim wanders a little (`Ped::ApplyAimJitter_46F1E0`),
    // and a wall between the two ends the shots (the line of sight).
    // The police fire on an armed attacker, or on a criminal in a car
    // that moves (`Ped::ChooseAttackWeapon_46F490`, the police case:
    // the car faster than `kFpPoint01`); on an unarmed criminal on foot
    // the crew ped holds his fire and busts him on the punch, like the
    // walking cop (`tick_ped_chase_player`).
    let crew_may_fire = match player.car_index() {
        Some(car_index) => parked_cars
            .get(car_index)
            .and_then(|car| car.physics.as_ref())
            .is_some_and(|physics| physics.speed() > 0.01),
        None => player.attacking && player.weapons.current().is_some(),
    };
    if ped.fire_timer > 0 {
        ped.fire_timer -= 1;
    } else if let Some((tx, ty)) = shoot_at.filter(|_| crew_may_fire) {
        let distance = ((ped.x - tx).powi(2) + (ped.y - ty).powi(2)).sqrt();
        if distance <= 10.0
            && (ped.z - pz).abs() < 1.0
            && !shot_hits_wall(
                map,
                ped.x,
                ped.y,
                tx,
                ty,
                crate::map::collision_level(ped.z),
            )
        {
            let mut aim = angle_between((ped.x, ped.y), (tx, ty));
            match rng.int(5) {
                1 => aim -= 10.0,
                2 => aim += 10.0,
                3 => aim -= 16.0,
                4 => aim += 16.0,
                _ => {}
            }
            let aim = aim.rem_euclid(360.0);
            let firing = ped
                .weapon
                .and_then(crate::weapons::WeaponType::from_index)
                .and_then(|kind| kind.firing());
            if let Some(crate::weapons::Firing::Bullets {
                model,
                muzzle,
                reload,
                ..
            }) = firing
            {
                let (sin, cos) = aim.to_radians().sin_cos();
                gang_shots.push((
                    crate::weapons::Shot {
                        model,
                        angle: aim,
                        muzzle,
                    },
                    ped.x + sin * muzzle,
                    ped.y + cos * muzzle,
                    ped.z,
                ));
                ped.fire_timer = reload as u32;
            }
        }
    }
    crew_active
}

/// The victim of a mugger: the player or a pedestrian.  The engine's
/// mugger mugs the last ped processed on foot, any pedestrian
/// (`Ped::GetLastProcessedPedOnFoot`, `Ped.cpp:2921`); the rebuild
/// approximates it with the nearest one.
enum MugVictim {
    Player,
    /// The index of the ped and its place.
    Ped(usize, f32, f32),
}

/// A mugger's punch on a pedestrian, recorded during the walk and
/// applied after it (the walk borrows the peds).
#[derive(Clone, Copy)]
pub(super) struct MuggerPunch {
    /// The ped that is punched.
    pub(super) target: usize,
    /// The place of the mugger that throws the punch - the victim runs
    /// from here.
    pub(super) from_x: f32,
    pub(super) from_y: f32,
}

/// A member of a gang's punch on the member of another gang, recorded
/// during the walk and applied after it (the walk borrows the peds).
/// The victim does not run from the punch: it is a member of a gang,
/// and its own hunt answers the attack.
#[derive(Clone, Copy)]
pub(super) struct GangPunch {
    /// The ped that is punched.
    pub(super) target: usize,
}

/// What a member of a gang hunts: a member of another gang on foot, or
/// a car whose driver is a member of another gang (`Car::
/// IsThreatToSearchingPed_43AAE0`, reG2 `Source/Car.cpp:2392`: a car is
/// a threat through its driver).  The shot at a car is aimed at its
/// place - the bullet takes the car it meets (`bullet_hit_car`).
#[derive(Clone, Copy)]
enum GangTarget {
    /// The index of the ped in the list of the pedestrians.
    Ped(usize),
    /// A car of another gang.
    Car,
}

/// The nearest member of another gang in the line of sight of the ped,
/// within [`GANG_ATTACK_RANGE`] tiles and on its level: a member of
/// another gang on foot, or - when the ped carries a weapon - a car
/// whose driver is a member of another gang.
///
/// Every gang is hostile to every other gang (`Gang::Init_4BED70`,
/// reG2 `Source/Gang.cpp:84`), so the check is the gang of the ped
/// against the gang of the target ([`crate::gangs::Gangs::
/// is_hostile_to_gang`]); members of the same gang and civilians
/// without a gang are no threats (`Ped::IsPedAThreat_465D00`, reG2
/// `Source/Ped.cpp:1832`).  The engine's threat search
/// (`threat_search_enum::line_of_sight_1`, `Char_Pool.cpp:916`) walks
/// its rings and tests every candidate with `IsPedAThreat`; the rebuild
/// takes the nearest one, a simplification of the engine's pick.
fn gang_hunt_target(
    ped: &Ped,
    ped_index: usize,
    gangs: &crate::gangs::Gangs,
    gang_targets: &[(usize, String, f32, f32, f32)],
    gang_cars: &[(usize, String, f32, f32, f32)],
    map: &GmpMap,
) -> Option<(f32, f32, f32, GangTarget)> {
    let mine = ped.gang.as_deref()?;
    let level = crate::map::collision_level(ped.z);
    let mut best: Option<(f32, f32, f32, f32, GangTarget)> = None;
    let mut consider = |x: f32, y: f32, z: f32, kind: GangTarget| {
        let distance = ((ped.x - x).powi(2) + (ped.y - y).powi(2)).sqrt();
        if distance > GANG_ATTACK_RANGE || (ped.z - z).abs() >= 1.0 {
            return;
        }
        if shot_hits_wall(map, ped.x, ped.y, x, y, level) {
            return;
        }
        if best
            .as_ref()
            .is_none_or(|(best_distance, _, _, _, _)| distance < *best_distance)
        {
            best = Some((distance, x, y, z, kind));
        }
    };
    // The members of the other gangs on foot.
    for &(index, ref their, tx, ty, tz) in gang_targets {
        if index == ped_index || !gangs.is_hostile_to_gang(mine, their) {
            continue;
        }
        consider(tx, ty, tz, GangTarget::Ped(index));
    }
    // The cars of the other gangs: an unarmed member cannot hurt a car
    // and leaves it alone.
    if ped.weapon.is_some() {
        for &(_, ref their, cx, cy, cz) in gang_cars {
            if !gangs.is_hostile_to_gang(mine, their) {
                continue;
            }
            consider(cx, cy, cz, GangTarget::Car);
        }
    }
    best.map(|(_, x, y, z, kind)| (x, y, z, kind))
}

/// One tick of the hunt of a member of a gang against the members of
/// the other gangs (`Ped::IsPedAThreat_465D00`, reG2 `Source/Ped.cpp:
/// 1838`, with the threat search of the gang members,
/// `threat_search_enum::line_of_sight_1`, `Char_Pool.cpp:916`).
///
/// Every gang is hostile to every other gang: `Gang::Init_4BED70`
/// (reG2 `Source/Gang.cpp:84`) sets `mHostileToGang` to true for every
/// gang of the pool and nothing ever changes it, so a member of a gang
/// treats every member of another gang - and every car whose driver is
/// a member of another gang (`Car::IsThreatToSearchingPed_43AAE0`,
/// reG2 `Source/Car.cpp:2392`: a car is a threat through its driver) -
/// as a threat, and hunts it on the line of sight: he runs at it
/// ([`direct_or_routed`]), punches it at arm's reach (ten damage,
/// `Ped.cpp:9587`) and shoots it when he carries a weapon
/// (`Ped::ManageWeapon_46F390`, the aim wanders by up to 16 degrees,
/// `Ped::ApplyAimJitter_46F1E0`).  Members of the same gang are never
/// a threat to each other (`Ped.cpp:1832`: the same gang goes to
/// `ret_if_active_player`), and neither is a civilian without a gang.
/// The hunt of the player ([`tick_ped_chase_player`]) comes first: a
/// member that fights the player does not also hunt the other gangs,
/// and a member that flees does not hunt.
///
/// **Rebuild simplifications**: the engine's threat search caps the
/// attackers of a special ped at four (`mAttackersCount >= 4`, reG2
/// `Source/Ped.cpp:1849`); the rebuild lets every member of a gang
/// join the hunt.  The victim does not run from the punch: it is a
/// member of a gang, and its own hunt answers the attack.  Returns
/// whether the ped is hunting (it does not wander).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_ped_gang_hunt(
    ped: &mut Ped,
    ped_index: usize,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    gangs: &crate::gangs::Gangs,
    gang_targets: &[(usize, String, f32, f32, f32)],
    gang_cars: &[(usize, String, f32, f32, f32)],
    rng: &mut PedRng,
    gang_shots: &mut Vec<(crate::weapons::Shot, f32, f32, f32)>,
    gang_throws: &mut Vec<(Throw, f32, f32, f32, f32)>,
    gang_punches: &mut Vec<GangPunch>,
) -> bool {
    if ped.health == 0 || ped.dead_timer != 0 || ped.on_fire || ped.flee_from.is_some() {
        return false;
    }
    let Some((tx, ty, tz, kind)) =
        gang_hunt_target(ped, ped_index, gangs, gang_targets, gang_cars, map)
    else {
        return false;
    };
    // The run at the target: straight at it when that step is open,
    // else around the walls in the way ([`direct_or_routed`]).
    ped.state = 4;
    ped.angle = direct_or_routed(ped, map, parked_cars, (tx, ty));
    // The ped does not choose a new behaviour while it hunts
    // (`Ped::set_objective_timer`).
    ped.timer = GANG_CHASE_TICKS;
    // At arm's reach the punch instead of the shot
    // (`Ped::Attack_54DD70`): ten damage on the member of the other
    // gang, collected for after the walk like the mugger's punch.
    let in_punch_range = match kind {
        GangTarget::Ped(_) => {
            (ped.x - tx).abs() < PUNCH_REACH
                && (ped.y - ty).abs() < PUNCH_REACH
                && tz >= ped.z - 0.5
                && tz < ped.z + 1.5
        }
        GangTarget::Car => false,
    };
    if ped.fire_timer > 0 {
        ped.fire_timer -= 1;
    } else if in_punch_range {
        if let GangTarget::Ped(index) = kind {
            gang_punches.push(GangPunch { target: index });
        }
        ped.fire_timer = GANG_PUNCH_DELAY;
    } else if let Some(weapon) = ped.weapon {
        // The shot or the throw (`Ped::ManageWeapon_46F390` with
        // `ped_fire_mode::random_shots_0`): a shot is skipped now and
        // then, and the aim wanders by up to 16 degrees
        // (`Ped::ApplyAimJitter_46F1E0`).
        let jitter = rng.int(5) as i32;
        let mut aim = angle_between((ped.x, ped.y), (tx, ty));
        if jitter == 1 {
            aim -= 10.0;
        } else if jitter == 2 {
            aim += 10.0;
        } else if jitter == 3 {
            aim -= 16.0;
        } else if jitter == 4 {
            aim += 16.0;
        }
        let aim = aim.rem_euclid(360.0);
        let firing = crate::weapons::WeaponType::from_index(weapon)
            .and_then(|weapon_type| weapon_type.firing());
        match firing {
            Some(Firing::Bullets {
                model,
                muzzle,
                reload,
                ..
            }) => {
                let (sin, cos) = aim.to_radians().sin_cos();
                gang_shots.push((
                    crate::weapons::Shot {
                        model,
                        angle: aim,
                        muzzle,
                    },
                    ped.x + sin * muzzle,
                    ped.y + cos * muzzle,
                    ped.z,
                ));
                ped.fire_timer = reload as u32;
            }
            // The throwables leave the hand half a tile above the feet
            // (`Weapon::ChuckThrowable_5E34B0`), with the strength of a
            // full charge like the shots of the gang members of
            // [`tick_ped_chase_player`].
            Some(Firing::Thrown { model, grenade }) => {
                let charge = crate::weapons::THROW_IN_HAND_CHARGE;
                gang_throws.push((
                    Throw {
                        model,
                        speed: crate::weapons::throw_speed(
                            grenade,
                            crate::weapons::throw_strength(charge),
                        ),
                        fuse: if grenade {
                            crate::weapons::throw_fuse(charge)
                        } else {
                            0
                        },
                        grenade,
                        from_player: false,
                    },
                    ped.x,
                    ped.y,
                    ped.z + 0.5,
                    aim,
                ));
                ped.fire_timer = GANG_THROW_DELAY;
            }
            // The electro gun beams at the peds around; a member that
            // carries one does not shoot at the target.
            _ => {}
        }
    }
    true
}

/// One tick of the mugger (`Ped::Mugger_AI`, `Ped.cpp:2908`): it hunts
/// the nearest ped on foot - the player or a pedestrian - and lands ten
/// punches.  On the player every punch takes `MUG_STEAL` dollars
/// (`Ped::AddScore(-10)`, `Ped.cpp:9573`); the tenth punch passes the
/// objective (`mMugCount > 9`, `Ped.cpp:9575`), the mugger flees its
/// victim and becomes an ordinary pedestrian once it is safe
/// (`wait_on_foot_26` -> `flee_on_foot_till_safe_1` -> dummy,
/// `Ped.cpp:2964`).  On a pedestrian the punch is a beating - ten
/// damage (`Ped.cpp:9587`) - and the ped runs from the mugger, which
/// goes on to the next victim.
///
/// The mugger keeps its mugger kind while it flees: the one mugger of
/// the level (`gNumberMuggersSpawned`, `Char_Pool.cpp:233`) is not
/// freed for a second mugger to rob the player again, and it retires
/// to a dummy at the top of the tick once the flee has ended.
///
/// **Rebuild simplifications**: the mugger hunts the nearest ped on
/// foot; the engine hunts the last ped processed on foot
/// (`Ped::GetLastProcessedPedOnFoot`, `Ped.cpp:2921`), an arbitrary one.
/// A punched ped runs from the mugger; the engine's fighters also fight
/// their attacker, and the rebuild's fight-back is aimed at the player
/// only.  Returns true while it mugs or chases (it does not wander).
pub(super) fn tick_ped_mugger(
    ped: &mut Ped,
    ped_index: usize,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    mug_targets: &[(usize, f32, f32, f32)],
    player: &mut Player,
    mugger_punch: &mut Option<MuggerPunch>,
) -> bool {
    if ped.kind != PedKind::Mugger
        || ped.health == 0
        || ped.dead_timer != 0
        || ped.flee_from.is_some()
    {
        return false;
    }
    // A mugger that has landed its full mugging (the count is over nine)
    // and is no longer fleeing - it is safe - retires to an ordinary
    // pedestrian and never mugs again (`flee_on_foot_till_safe_1` sets
    // the dummy occupation, `Ped.cpp:2973`).
    if ped.mug_count > MUG_PUNCHES - 1 {
        ped.kind = PedKind::Dummy;
        ped.mug_count = 0;
        return false;
    }
    // The way to the victim: straight at him when that step is open,
    // else around the walls in the way ([`chase_path_angle`]) - aiming
    // through a wall every tick left the mugger jittering against it
    // while its victim stood on the other side.
    let chase_angle =
        |ped: &Ped, tx: f32, ty: f32| -> f32 { direct_or_routed(ped, map, parked_cars, (tx, ty)) };
    // The victim: the nearest ped on foot within the seek range - the
    // player or a pedestrian (`Ped::GetLastProcessedPedOnFoot`).
    let mut victim: Option<(f32, MugVictim)> = None;
    let player_on_foot = !player.is_dead() && !player.is_busted() && player.car_index().is_none();
    if player_on_foot
        && (ped.z - player.z).abs() < 1.0
        && (ped.x - player.x).abs().max((ped.y - player.y).abs()) <= MUG_SEEK_RANGE
    {
        let dist = ((ped.x - player.x).powi(2) + (ped.y - player.y).powi(2)).sqrt();
        if victim.as_ref().is_none_or(|(d, _)| dist < *d) {
            victim = Some((dist, MugVictim::Player));
        }
    }
    for &(index, tx, ty, tz) in mug_targets {
        if index == ped_index || (ped.z - tz).abs() >= 1.0 {
            continue;
        }
        if (ped.x - tx).abs().max((ped.y - ty).abs()) > MUG_SEEK_RANGE {
            continue;
        }
        let dist = ((ped.x - tx).powi(2) + (ped.y - ty).powi(2)).sqrt();
        if victim.as_ref().is_none_or(|(d, _)| dist < *d) {
            victim = Some((dist, MugVictim::Ped(index, tx, ty)));
        }
    }
    let Some((_, victim)) = victim else {
        // No victim in reach: the mugging is over.
        ped.mug_count = 0;
        return false;
    };
    match victim {
        MugVictim::Player => {
            let (px, py, pz) = (player.x, player.y, player.z);
            let max_abs = (ped.x - px).abs().max((ped.y - py).abs());
            let same_level = (ped.z - pz).abs() < 1.0;
            if same_level && max_abs <= MUG_PUNCH_RANGE {
                // At arm's reach: the punch.
                if ped.fire_timer > 0 {
                    ped.fire_timer -= 1;
                } else {
                    player.spend_score(MUG_STEAL);
                    // The pain shout of the victim
                    // (`SetVoiceEventIfNotOnFire(7)`, `Ped.cpp:1651`).
                    player.set_voice_event(7);
                    // The bark of the mugger (`SetVoiceEventIfNotOnFire(8)`,
                    // `Ped.cpp:1650`).
                    ped.set_voice_event(8);
                    ped.fire_timer = MUG_PUNCH_DELAY;
                    ped.mug_count += 1;
                    if ped.mug_count > MUG_PUNCHES - 1 {
                        // The mugging is complete: the mugger flees its
                        // victim (`wait_on_foot_26` ->
                        // `flee_on_foot_till_safe_1`, `Ped.cpp:2964`).  It
                        // keeps its mugger kind while it runs and retires
                        // to a dummy once safe.
                        ped.flee_from = Some((px, py));
                        ped.threat_flee = true;
                    }
                }
                // The mugger stands and punches.
                ped.state = 7;
                ped.angle = angle_between((ped.x, ped.y), (px, py));
                ped.timer = GANG_CHASE_TICKS;
                return true;
            }
            if same_level && max_abs <= MUG_SEEK_RANGE {
                // Chase the player.
                ped.state = 4; // the run
                ped.angle = chase_angle(ped, px, py);
                ped.timer = GANG_CHASE_TICKS;
                return true;
            }
            // Out of reach: the mugging is over.
            ped.mug_count = 0;
            false
        }
        MugVictim::Ped(index, tx, ty) => {
            let max_abs = (ped.x - tx).abs().max((ped.y - ty).abs());
            if max_abs <= MUG_PUNCH_RANGE {
                // At arm's reach: the punch on the ped.  The beating
                // (`Ped.cpp:9587`: ten damage on a non-player) and the
                // reaction of the victim are applied after the walk,
                // because the walk borrows the peds.
                if ped.fire_timer > 0 {
                    ped.fire_timer -= 1;
                } else {
                    *mugger_punch = Some(MuggerPunch {
                        target: index,
                        from_x: ped.x,
                        from_y: ped.y,
                    });
                    // The bark of the mugger (`Ped.cpp:1650`).
                    ped.set_voice_event(8);
                    ped.fire_timer = MUG_PUNCH_DELAY;
                }
                // The mugger stands and punches.
                ped.state = 7;
                ped.angle = angle_between((ped.x, ped.y), (tx, ty));
                ped.timer = GANG_CHASE_TICKS;
                return true;
            }
            // Chase the ped.
            ped.state = 4; // the run
            ped.angle = chase_angle(ped, tx, ty);
            ped.timer = GANG_CHASE_TICKS;
            true
        }
    }
}

/// Who fights the player this tick, and the fight (`Ped::
/// IsPedAThreat_465D00`): a member of a gang that is angry about him, a
/// fighter the player hit (`Ped::ReactToAttacker_465B20`), or the
/// walking cop after a criminal (wanted points, a recent crime, or an
/// armed attack - a bare punch that leaves the ped alive is none of
/// those).  The engine searches in a line of sight, so a wall between
/// the two ends the hunt - but it first spots the player in its area
/// search (`FindBestTargetPed_Mode5`, three rings, no line of sight),
/// so a hunter within a few tiles engages and runs the way around the
/// wall to him.  While it hunts, the ped runs at the player - around
/// the walls in its way ([`chase_path_angle`]), across roads and
/// tracks - and punches him at arm's reach or shoots him (`Ped::
/// ManageWeapon_46F390`) - a cop holding fire on an unarmed criminal.
/// A cop's punch busts the criminal instead of hurting him
/// (`Ped::MeleeAttackStateMachine`, `Ped.cpp:9652` - the emergency
/// punch knocks him down and sets `bBusted` at any health); the cop
/// never beats the player to death with the fists.  The arrest is
/// collected in `arrest_front` like the crew
/// ped's arrest.  The shots and throws
/// are collected for after the walk, and a cop engaging below the first
/// star raises the wanted level to it (`Ped.cpp:6270`, collected in
/// `cop_wanted_bump`).  Returns whether the ped is hunting (it does not
/// wander).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_ped_chase_player(
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    player: &mut Player,
    hostile: &[String],
    wanted_level: u8,
    recent_crime: u32,
    logic_ticks: u32,
    rng: &mut PedRng,
    gang_shots: &mut Vec<(crate::weapons::Shot, f32, f32, f32)>,
    gang_throws: &mut Vec<(Throw, f32, f32, f32, f32)>,
    cop_wanted_bump: &mut bool,
    arrest_front: &mut Option<bool>,
    pull_out_from: &mut Option<usize>,
) -> bool {
    let sees_player = {
        let distance = ((ped.x - player.x).powi(2) + (ped.y - player.y).powi(2)).sqrt();
        distance <= GANG_ATTACK_RANGE
            && (ped.z - player.z).abs() < 1.0
            && !shot_hits_wall(
                map,
                ped.x,
                ped.y,
                player.x,
                player.y,
                crate::map::collision_level(ped.z),
            )
    };
    // The spotted-player flag (`Ped::mBf21C.bSpottedPlayer`, read by
    // `SPOTTED_PLAYER`): the engine's threat search sets it when its
    // line-of-sight check finds the player - the same check as above.
    ped.spotted_player = sees_player;
    // The grudge of a fight-back expires when the player is unseen for
    // `FIGHT_GIVEUP_TICKS` ticks or dead.
    if ped.fight_back {
        if sees_player {
            ped.fight_back_unseen = 0;
        } else {
            ped.fight_back_unseen += 1;
        }
        if ped.fight_back_unseen > FIGHT_GIVEUP_TICKS || player.is_dead() {
            ped.fight_back = false;
        }
    }
    let hostile_gang = ped
        .gang
        .as_ref()
        .is_some_and(|name| hostile.iter().any(|gang| gang == name));
    // The player is making an armed attack: he attacks while he holds a
    // gun (`Weapon::CountsAsArmedAttack`, `Weapon.cpp:191`).  A punch is
    // not one - the engine tells the two apart when the law decides
    // whether the player is a threat (`Ped::IsPedAThreat_465D00`,
    // `Ped.cpp:6238`).
    let player_armed_attack = player.attacking && player.weapons.current().is_some();
    // A cop engages the player when the law does (`Ped.cpp:6241`).
    let cop_engaged =
        ped.kind == PedKind::Cop && (wanted_level >= 1 || recent_crime > 0 || player_armed_attack);
    let wants_chase = !ped.on_fire && (hostile_gang || ped.fight_back || cop_engaged);
    let (px, py, pz) = (player.x, player.y, player.z);
    let direct = angle_between((ped.x, ped.y), (px, py));
    // The way to the player: straight at him when that step is open,
    // else around the walls in the way ([`chase_path_angle`]).  The
    // routed way also acquires the player without a line of sight -
    // the engine's area search spots him within a few tiles
    // (`FindBestTargetPed_Mode5`) - so a hunter below the platform
    // stairs runs up them to the criminal instead of ignoring him
    // behind the platform wall.  Farther away with no line of sight
    // there is no hunt.
    let mut routed = None;
    let direct_stays_open = chase_direct_stays_open(ped, map, parked_cars, (px, py));
    if wants_chase && (!sees_player || !direct_stays_open) {
        let chebyshev = (ped.x - px).abs().max((ped.y - py).abs());
        let level_diff = (ped.z - pz).abs();
        if sees_player || (chebyshev <= 4.0 && level_diff <= 1.5) {
            routed = chase_path_angle(ped, map, parked_cars, (px, py))
                .and_then(|angle| open_near_angle(ped, map, parked_cars, angle));
        }
    }
    let chasing = wants_chase && (sees_player || routed.is_some());
    if !chasing {
        if ped.fire_timer > 0 {
            ped.fire_timer -= 1;
        }
        return false;
    }
    // A cop on foot pulls the driver out of a slow car beside him
    // (`objectives_enum::pull_driver_out_32`, `Ped::
    // PullDriverOutOfCarStateMachine_46A290`): at the car, on the level,
    // with the car barely moving (the law's speed limit of the state
    // machine, a tenth of a tile per tick).  Without it the cop runs at
    // the centre of the car and jitters against its side - he can neither
    // punch a driver nor (unarmed criminal) shoot.  Collected for after
    // the walk, like the crew ped's pull-out.
    if ped.kind == PedKind::Cop && ped.guard_spot.is_none() {
        if let Some(car_index) = player.car_index() {
            if let Some(car) = parked_cars.get(car_index) {
                let speed = car.physics.as_ref().map_or(0.0, |physics| physics.speed());
                let dist = ((ped.x - car.x).powi(2) + (ped.y - car.y).powi(2)).sqrt();
                if speed <= 0.1 && dist <= 1.6 && (ped.z - car.z).abs() < 1.0 {
                    *pull_out_from = Some(car_index);
                }
            }
        }
    }
    // A cop that runs the criminal down raises the wanted level to the
    // first star (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6270`).
    if ped.kind == PedKind::Cop && wanted_level < 1 {
        *cop_wanted_bump = true;
    }
    ped.state = 4; // the run
    ped.angle = routed.unwrap_or(direct);
    // The ped does not choose a new behaviour while it hunts
    // (`Ped::set_objective_timer`).
    ped.timer = GANG_CHASE_TICKS;
    // At arm's reach the ped punches instead of shooting
    // (`Ped::Attack_54DD70`): 10 damage, and the player goes down like a
    // ped that was punched - when its health was already at 30 or below,
    // or one roll in twenty (`Ped.cpp:1662`, the rule of the punch).
    let in_punch_range = (ped.x - px).abs() < PUNCH_REACH
        && (ped.y - py).abs() < PUNCH_REACH
        && pz >= ped.z - 0.5
        && pz < ped.z + 1.5;
    // A cop holds his fire on an unarmed criminal: he runs him down to
    // arrest him, not shoots him - the engine tells an armed attack
    // from a punch (`Ped::IsPedAThreat_465D00`).  A cop fires only when
    // the player fires; gangs and gang fighters shoot as usual.
    let cop_may_fire = ped.kind != PedKind::Cop || player_armed_attack;
    // `Ped::ManageWeapon_46F390`: the ped shoots at the player when the
    // reload of its weapon is over (`Weapon::field_2_reload_timer`).
    if ped.fire_timer > 0 {
        ped.fire_timer -= 1;
    } else if in_punch_range {
        if !player.is_dead() && !player.is_jumping() && player.car_index().is_none() {
            let front = angle_difference(direct, player.angle).abs() > 90.0;
            // The arrest of the engine (`Ped::MeleeAttackStateMachine`,
            // `Ped.cpp:9652`): the punch of an emergency ped
            // (`react_as_emergency_1`) knocks the criminal down and
            // busts him instead of hurting him - at any health, and on
            // one already down by another cop's punch this tick.  A cop
            // never beats the player to death with the fists.
            if ped.kind == PedKind::Cop {
                *arrest_front = Some(front);
            } else if !player.is_down() {
                let health_before = player.health();
                // The pain shout of the player, rate limited (`Ped.cpp:9614`).
                player.trigger_voice_event_rate_limited(logic_ticks);
                player.take_damage(10, Some(front));
                if !player.is_dead()
                    && !player.is_down()
                    && (health_before <= 30 || rng.int(20) < 2)
                {
                    player.knock_down(front, PLAYER_LYING_TIME);
                }
            }
        }
        ped.fire_timer = GANG_PUNCH_DELAY;
    } else if let Some(weapon) = ped.weapon.filter(|_| cop_may_fire && sees_player) {
        // `Ped::ApplyAimJitter_46F1E0` with `ped_fire_mode::random_shots_0`,
        // the mode of the gang members: a shot is skipped now and then,
        // and the aim wanders by up to 16 degrees.  The aim is at the
        // player, not along the way around the wall the ped runs.
        let jitter = rng.int(5) as i32;
        let mut aim = direct;
        if jitter == 1 {
            aim -= 10.0;
        } else if jitter == 2 {
            aim += 10.0;
        } else if jitter == 3 {
            aim -= 16.0;
        } else if jitter == 4 {
            aim += 16.0;
        }
        let aim = aim.rem_euclid(360.0);
        // The shot of the engine (`Weapon::pull_trigger_5E3670` of the
        // weapon of the ped).
        let firing = crate::weapons::WeaponType::from_index(weapon).and_then(|kind| kind.firing());
        match firing {
            Some(Firing::Bullets {
                model,
                muzzle,
                reload,
                ..
            }) => {
                let (sin, cos) = aim.to_radians().sin_cos();
                gang_shots.push((
                    crate::weapons::Shot {
                        model,
                        angle: aim,
                        muzzle,
                    },
                    ped.x + sin * muzzle,
                    ped.y + cos * muzzle,
                    ped.z,
                ));
                ped.fire_timer = reload as u32;
            }
            // The throwables leave the hand half a tile above the feet
            // (`Weapon::ChuckThrowable_5E34B0`); the engine throws them
            // with the strength of a full charge, which is what the
            // rebuild does here.
            Some(Firing::Thrown { model, grenade }) => {
                let charge = crate::weapons::THROW_IN_HAND_CHARGE;
                gang_throws.push((
                    Throw {
                        model,
                        speed: crate::weapons::throw_speed(
                            grenade,
                            crate::weapons::throw_strength(charge),
                        ),
                        fuse: if grenade {
                            crate::weapons::throw_fuse(charge)
                        } else {
                            0
                        },
                        grenade,
                        from_player: false,
                    },
                    ped.x,
                    ped.y,
                    ped.z + 0.5,
                    aim,
                ));
                ped.fire_timer = GANG_THROW_DELAY;
            }
            // The electro gun beams at the peds around the player; a
            // gang member that carries one hunts the player without
            // shooting at him.
            _ => {}
        }
    }
    // The walk below moves the ped: at the run speed, to the player, and
    // it does not wander while it hunts.
    chasing
}

/// Which behaviours are driving the ped this tick: a hunting ped walks
/// straight at its quarry instead of wandering (the rotation jitter of
/// the walk).
#[derive(Debug, Clone, Copy)]
pub(super) struct ActiveBehaviours {
    /// The gang/cop hunt of [`tick_ped_chase_player`].
    pub(super) chasing: bool,
    /// The crew hunt of [`tick_ped_crew_hunt`].
    pub(super) crew: bool,
    /// The Elvis follow of [`tick_ped_elvis_follow`].
    pub(super) elvis: bool,
    /// The script ped group follow of [`tick_ped_group_follow`].
    pub(super) group: bool,
    /// The car thief of [`tick_ped_car_thief`].
    pub(super) thief: bool,
    /// The mugger of [`tick_ped_mugger`].
    pub(super) mugger: bool,
    /// The walk back to the pavement of a ped that ran onto the road or a
    /// field to escape: it walks straight at the pavement instead of
    /// wandering (the rotation jitter of the walk).
    pub(super) returning: bool,
}

/// The tail of the ped tick: the behaviour timer, the random rotation
/// jitter (`Char::ApplyRandomRotationJitter_54C6C0` - one tick in 32
/// turns the ped by up to 45 degrees, alternating so it does not spiral;
/// a hunting ped walks straight, a fleeing ped keeps its way out), and
/// the walk itself (`Char::UpdateWalking_54C7E0`): a wall or a car in
/// the way veers the ped to a free side, another ped is pushed away
/// (collected in `pushes`), the player is slowed around or turned away
/// from, and no ground at the destination veers again.  A standing ped
/// that is not repelled does not move.
#[allow(clippy::too_many_arguments)]
pub(super) fn move_ped(
    ped_index: usize,
    ped: &mut Ped,
    map: &GmpMap,
    parked_cars: &[ParkedCarSprite],
    ped_positions: &[(f32, f32, f32)],
    pushes: &mut Vec<(usize, f32)>,
    player: Option<&Player>,
    rng: &mut PedRng,
    repelled: bool,
    actives: ActiveBehaviours,
) {
    // The jump takes the tick of the ped: it flies over the obstacle in
    // the direction of the jump (`Char::state_0_54DDF0`: a jumping ped
    // keeps moving along its facing, no matter which way it steers).  The
    // parked cars do not block it - the ped is over them - the walls do.
    if let Some(mut jump) = ped.jump.take() {
        let (sin, cos) = jump.angle.to_radians().sin_cos();
        let ahead_x = ped.x + sin * (PED_JUMP_SPEED + PED_WALL_PADDING);
        let ahead_y = ped.y + cos * (PED_JUMP_SPEED + PED_WALL_PADDING);
        if !map.wall_blocks_move(ped.x, ped.y, ahead_x, ahead_y, ped.z) {
            ped.x += sin * PED_JUMP_SPEED;
            ped.y += cos * PED_JUMP_SPEED;
        }
        if jump.ticks <= 1 {
            // The jump is over: the ped lands on the ground.
            ped.z = map.ground_z(ped.x, ped.y).unwrap_or(jump.z0);
        } else {
            jump.ticks -= 1;
            // The hop of the feet over the obstacle: a sine arc from the
            // ground up to the peak and back down.
            let progress = 1.0 - (jump.ticks as f32 / jump.total as f32);
            ped.z = jump.z0 + PED_JUMP_HEIGHT * (std::f32::consts::PI * progress).sin();
            ped.jump = Some(jump);
        }
        return;
    }
    if ped.timer > 0 {
        ped.timer -= 1;
    }
    if ped.timer == 0 && !repelled {
        ped_choose_behavior(ped, rng);
    }
    if ped.state == 7 && !repelled {
        return;
    }
    if !repelled
        && !actives.chasing
        && !actives.crew
        && !actives.elvis
        && !actives.group
        && !actives.thief
        && !actives.mugger
        && !actives.returning
        && ped.flee_from.is_none()
        && rng.int(32) > 22
    {
        let mut jitter = (rng.int(16) as f32 - 8.0) * 45.0 / 8.0;
        if jitter != 0.0 && jitter * ped.jitter > 0.0 {
            jitter = -jitter;
        }
        ped.jitter = jitter;
        ped.angle = (ped.angle + jitter).rem_euclid(360.0);
    }
    // The repulsion replaces the ped's own movement: it walks at the
    // repulsion speed in the repulsion direction.
    let step = if repelled {
        PED_REPULSION_SPEED
    } else {
        ped_speed(ped.state)
    };
    let move_angle = if repelled {
        ped.repulsion_angle
    } else {
        ped.angle
    };
    let (sin, cos) = move_angle.to_radians().sin_cos();
    let nx = ped.x + sin * step;
    let ny = ped.y + cos * step;
    // `Char::UpdateWalking_54C7E0`: the front of the ped
    // (`PED_WALL_PADDING` ahead of the place it walks to) decides
    // whether the tile ahead may be entered, so the body of the ped
    // stays out of the walls - the same check as `ped_can_walk`.
    let ahead_x = nx + sin * PED_WALL_PADDING;
    let ahead_y = ny + cos * PED_WALL_PADDING;
    if map.wall_blocks_move(ped.x, ped.y, ahead_x, ahead_y, ped.z) {
        if repelled {
            // The engine does not veer while it is pushed.
            return;
        }
        // Blocked by a wall: veer to a free side
        // (`Char_B4_state::Veer_Right_From_Wall_8` and its left
        // counterpart turn the ped by a quarter circle).
        let turn = if rng.int(2) == 0 { 90.0 } else { -90.0 };
        ped.angle = (ped.angle + turn).rem_euclid(360.0);
        ped.timer = ped.timer.min(30);
        return;
    }
    if cars_block_move_index(parked_cars, nx, ny, ped.z).is_some() {
        if repelled {
            // The engine does not veer while it is pushed.
            return;
        }
        // Blocked by a parked car: the ped jumps over it instead of
        // turning aside (`Char::DoJump_5454D0`, the jump-over of
        // `Char::HandleGenericCollision`, reG2 `Source/char.cpp:2198-
        // 2214`).  A scripted ped whose objective keeps pulling it into
        // the car would otherwise veer and be pulled back for ever; the
        // jump carries it over.  A ped that is already jumping is left
        // to its jump.
        if ped.jump.is_none() {
            ped.jump = Some(Jump::new(move_angle, ped.z));
        }
        return;
    }
    // Blocked by another ped?  The engine pushes that ped away
    // (`Char::HandlePedCollision_548BD0`), so the moving ped can take
    // its place.
    if let Some(blocking_index) =
        ped_blocks_move_index(ped_positions, Some(ped_index), nx, ny, ped.z)
    {
        // The other ped is pushed away from the mover, with the engine's
        // 16° turn (`TurnBy16Deg_548BD0`).
        let (bx, by, _) = ped_positions[blocking_index];
        let angle = angle_between((bx, by), (ped.x, ped.y)) + 180.0 + 16.0;
        pushes.push((blocking_index, angle.rem_euclid(360.0)));
    }
    // The ped walks into the player?  `Char::HandlePedCollision_548BD0`
    // (the dummy's side of the collision): a moving player makes the
    // ped slow down to a crawl, a standing one makes it turn away from
    // him (`ped_type::dummy_3` against `player_2`, `char.cpp:2084`: the
    // rotation is the angle from the player to the ped).  The frame of
    // the collision is the two half sizes: a ped hunting the player
    // stops at arm's reach (the punch reaches `PUNCH_REACH`, further
    // than the frame) instead of walking into his centre - the turn
    // alone was not enough, because the step still happened below and
    // the hunter re-aimed at the centre every tick, so the cop ended
    // up standing inside the player.
    if let Some(player) = player {
        if (nx - player.x).abs() < 2.0 * PED_HALF_SIZE
            && (ny - player.y).abs() < 2.0 * PED_HALF_SIZE
            && player.z >= ped.z
            && player.z < ped.z + 1.0
        {
            // An Elvis that bumps into the player (`CollideWithElvis`
            // voice event 22, `char.cpp:1911`).
            if ped.kind == PedKind::Elvis {
                ped.set_voice_event(22);
            }
            if player.speed > 0.0 {
                // The ped slows down to a crawl.
                let slow = 1.0 / 128.0;
                let (was_sin, was_cos) = move_angle.to_radians().sin_cos();
                ped.x += was_sin * slow;
                ped.y += was_cos * slow;
                return;
            }
            // The ped turns away from the player, so it walks out of
            // his frame again (issue #8: turning towards him paced the
            // ped back and forth inside the hitbox for ever, because
            // every tick in the frame re-aimed it at the centre).  A
            // step that takes the ped closer to the player is taken
            // back instead: the frame is solid.  A step that takes it
            // away - the escape above - still happens.
            ped.angle = angle_between((player.x, player.y), (ped.x, ped.y));
            if !repelled {
                let now = ((ped.x - player.x).powi(2) + (ped.y - player.y).powi(2)).sqrt();
                let next = ((nx - player.x).powi(2) + (ny - player.y).powi(2)).sqrt();
                if next < now {
                    return;
                }
            }
        }
    }
    // Whether the ped may walk onto any surface instead of only the
    // pavement.  A ped that is not on the pavement (pushed onto grass or
    // a road) may navigate back to it, a fleeing ped may run off the
    // pavement to escape (a car that drives onto the pavement blocks
    // it, and a ped that could only ever step on the pavement would be
    // stuck against the car, jittering in place instead of running
    // away), and a ped hunting the player - a cop, a crew ped, a gang
    // member whose respect went negative - crosses roads and tracks
    // after him instead of jittering at the pavement edge.
    let allow_escape = !is_on_pavement(map, ped.x, ped.y, ped.z)
        || ped.flee_from.is_some()
        || actives.chasing
        || actives.crew
        || actives.thief
        || actives.mugger
        || actives.elvis;
    if let Some(z) = ped_ground(map, nx, ny, ped.z, allow_escape) {
        // Off a ledge: the ground falls away by more than the landing
        // height - the ped starts falling (`start_falling`,
        // `Source/char.cpp:3479`) instead of being placed on the lower
        // ground, and falls in the fall animation until it lands.
        if ped.falling.is_none() && ped.z - z > super::player::FALL_LANDING_HEIGHT {
            ped.falling = Some(Falling::new(step));
            return;
        }
        ped.x = nx;
        ped.y = ny;
        ped.z = z;
        if repelled {
            // The engine turns the ped to the repulsion direction while
            // it is pushed and restores the facing after it.
            ped.angle = move_angle;
        }
    } else {
        // No ground at the destination: veer.
        let turn = if rng.int(2) == 0 { 90.0 } else { -90.0 };
        ped.angle = (ped.angle + turn).rem_euclid(360.0);
        ped.timer = ped.timer.min(30);
    }
}

/// `Ped::TakeDamage_45CE50`: subtract damage from the ped's health.
///
/// The ped dies when health reaches 0.  The body stays on the ground for
/// `PED_BODY_TIME` ticks before being removed, and it shows one of the
/// bodies of [`Corpse`] instead of a walking frame
/// (`Char::UpdateDead_552E90`).  `fall` says whether the killing hit came
/// from the front or from behind (`Char_B4_state::Hit_From_Front_33` /
/// `Hit_From_Behind_34`, set by `Ped::HandlePedHitByObject_45D000` and by
/// the punch): a fatal hit like that plays the fall before the body lies
/// down, and `None` (the water, the shock) leaves the body at once.
impl Ped {
    /// Record the blame of a hit of the player (`Ped::mKillerId`,
    /// `Ped::mDeathCause`, `Ped::mKillerIdTimer = 50` at the hit sites):
    /// the last creditable hit wins, and a hit after the timer ran out
    /// (the blame was cleared) blames anew.
    pub(super) fn set_blame(&mut self, cause: KillCause) {
        self.blame = Some(cause);
        self.blame_ticks = BLAME_TICKS;
    }

    /// Count the blame timer down one tick (`Ped::UpdateKillerIdTimer_469030`):
    /// except in the lethal fall (`knocked_fatal_26`), where it freezes.
    /// When it runs out the blame is cleared with it.
    pub(super) fn tick_blame(&mut self) {
        if self.blame.is_some()
            && !self
                .shoved
                .as_ref()
                .is_some_and(|shoved| shoved.outcome == ShoveOutcome::Fatal)
        {
            self.blame_ticks = self.blame_ticks.saturating_sub(1);
            if self.blame_ticks == 0 {
                self.blame = None;
            }
        }
    }

    pub fn take_damage(
        &mut self,
        damage: u32,
        death: PedDeath,
        fall: Option<bool>,
        rng: &mut PedRng,
    ) {
        self.health = self.health.saturating_sub(damage);
        if self.health == 0 {
            self.die(death, fall, rng);
        }
    }

    /// Set the ped on fire (`Ped::SetOnFire_45BE70`).
    ///
    /// The flames come from the `fire_197` object the engine attaches to
    /// the ped (`Char::DrawFlamesAndStartScreamTimer_545430`); the rebuild
    /// draws them over the picture of the ped.
    pub(super) fn set_on_fire(&mut self) {
        self.on_fire = true;
    }

    /// Knock the ped down without killing it
    /// (`ped_state_2::lying_on_floor_22`): it plays the fall, lies for
    /// `lying_left` ticks and gets up again.
    ///
    /// A ped that is already down or dead keeps the fall (or the body) it
    /// has.  A hit from behind turns the ped by 180 degrees first
    /// (`Char::UpdateStates`: `mRotation = mRotation + kAng180_6FD936`).
    pub(super) fn knock_down(&mut self, front: bool, lying_left: u32, rng: &mut PedRng) {
        if self.dead_timer > 0
            || self.knockdown.is_some()
            || self.shoved.is_some()
            || self.electrocuted > 0
        {
            return;
        }
        if !front {
            self.angle = (self.angle + 180.0).rem_euclid(360.0);
        }
        self.knockdown = Some(Knockdown::new(
            front,
            lying_left,
            false,
            Corpse::fall_pose(front, rng),
        ));
    }

    /// Kill the ped and leave its body on the ground.
    ///
    /// `Char::UpdateDead_552E90` runs once, when the ped dies: a hit from
    /// the front or from behind plays the fall and ends in the pose of
    /// [`Corpse::fall_pose`], every other death picks one of the three
    /// lying poses at random (`gRng.get_int(3)`) and the electrocution
    /// leaves the charred corpse.  The body stays for `PED_BODY_TIME`
    /// ticks.  A ped that is already dead keeps the body it has.
    pub(super) fn die(&mut self, death: PedDeath, fall: Option<bool>, rng: &mut PedRng) {
        if self.dead_timer > 0 {
            return;
        }
        // The death cry (`Ped::Kill` sets the voice event 4,
        // `Ped.cpp:11694`).
        self.set_voice_event(4);
        self.health = 0;
        self.dead_timer = PED_BODY_TIME;
        self.shoved = None;
        self.electrocuted = 0;
        // A dead ped has spotted nothing (`Ped::mBf21C.bSpottedPlayer`).
        self.spotted_player = false;
        match (death, fall) {
            (PedDeath::Killed, Some(front)) => {
                if !front {
                    self.angle = (self.angle + 180.0).rem_euclid(360.0);
                }
                self.knockdown = Some(Knockdown::new(
                    front,
                    0,
                    true,
                    Corpse::fall_pose(front, rng),
                ));
            }
            // The charred corpse of `die(PedDeath::Burned, None)` is set
            // by `of_death` (`Ped::Kill` on a ped on fire).
            (PedDeath::Killed, None) => {
                // A ped that was lying knocked down and dies another way
                // (the water) keeps no fall: the body is there at once.
                self.knockdown = None;
                self.corpse = Some(Corpse::of_death(death, rng));
            }
            // The electrocuted and the burned ped stay as the charred
            // corpse whatever the fall says.
            (PedDeath::Charred | PedDeath::Burned, _) => {
                self.knockdown = None;
                self.corpse = Some(Corpse::Charred);
            }
        }
    }

    /// The animation the ped is showing.
    ///
    /// The state of the ped picks the animation (`Char_Anim_state`): the
    /// state 4 is the run, the state 7 stands still and everything else
    /// walks.  A dead ped does not animate at all: the frame it shows is
    /// its body, one of the [`Corpse`] poses
    /// (`Char::UpdateDead_552E90`), which `PedSpriteSet::frame` gives.
    pub(super) fn animation(&self) -> PedAnimation {
        if self.dead_timer > 0 {
            return PedAnimation::Walking;
        }
        match self.state {
            4 => PedAnimation::Running,
            7 => PedAnimation::Standing,
            _ => PedAnimation::Walking,
        }
    }

    /// The index of the frame the ped is showing.
    ///
    /// The dead ped does not walk any more, so its index is 0; the body of
    /// a dead ped is one frame, which [`PedSpriteSet::frame`] gives.
    pub(super) fn frame_index(&self) -> usize {
        if self.dead_timer > 0 {
            0
        } else {
            self.anim.frame as usize
        }
    }
}

/// Does the position overlap with any ped's collision box?
///
/// Used for player-ped and ped-ped collision: a ped blocks another ped when
/// their collision boxes overlap at the same height.
///
/// The engine's dummy peds get a collision shape of `gDummyW` x `gDummyW`
/// tiles (`kFpPoint2_678488` = 0.2) and the player the same size
/// (`gCharB4_WorldCollisionOffset_6FD8D8`), so two peds bump into each
/// other when their centres are less than 0.2 tiles apart.
///
/// `exclude` is the index of the ped that is moving (it should not collide
/// with itself).  Returns the index of the blocking ped, if any.
pub(super) fn ped_blocks_move_index(
    ped_positions: &[(f32, f32, f32)],
    exclude: Option<usize>,
    x: f32,
    y: f32,
    z: f32,
) -> Option<usize> {
    let half = PED_HALF_SIZE;
    ped_positions
        .iter()
        .enumerate()
        .find_map(|(i, (px, py, pz))| {
            if exclude.map_or(false, |e| e == i) {
                None
            } else if (x - px).abs() < half && (y - py).abs() < half && z >= *pz && z < pz + 1.0 {
                Some(i)
            } else {
                None
            }
        })
}

/// Does a position overlap with any parked car's collision box?
///
/// Used for player-ped and ped-car collision: a car blocks movement when
/// its 0.8 x 0.8 tile collision box (from CARI `w`/`h` pixels / 128)
/// overlaps the moving entity's position.
pub(super) fn cars_block_move_index(
    cars: &[ParkedCarSprite],
    x: f32,
    y: f32,
    z: f32,
) -> Option<usize> {
    cars.iter()
        .enumerate()
        .find_map(|(i, car)| point_in_car_box(car, x, y, z, 0.0).then_some(i))
}

/// Is the point (x, y, z) inside the collision box of the car, grown by
/// `inflate` on every side?
///
/// The box of the car turns with it (`Sprite::Draw_59EFF0` rotates the
/// picture by the rotation): the point is tested in the frame of the car -
/// `half_w` across it, `half_h` along it.  A car that stands across the
/// street blocks its length, not its width.
pub(super) fn point_in_car_box(
    car: &ParkedCarSprite,
    x: f32,
    y: f32,
    z: f32,
    inflate: f32,
) -> bool {
    if z < car.z || z >= car.z + 1.0 {
        return false;
    }
    let (sin, cos) = car.rotation.to_radians().sin_cos();
    let dx = x - car.x;
    let dy = y - car.y;
    let along = dx * sin + dy * cos;
    let across = dx * cos - dy * sin;
    along.abs() < car.half_h + inflate && across.abs() < car.half_w + inflate
}

/// The direction from one point to another, in degrees.
///
/// `Fix16::atan2_fixed_405320(y, x)` returns the angle whose direction
/// vector is `(sin, cos)` - the arguments are swapped compared to the
/// standard `atan2`.
pub(super) fn angle_between(from: (f32, f32), to: (f32, f32)) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    dx.atan2(dy).to_degrees().rem_euclid(360.0)
}

/// Sets the repulsion of a ped.
///
/// `Char::field_6A_repulsion_timer` and `Char::field_74_repulsion_rotation`:
/// a ped that is bumped into turns to the repulsion direction and walks at
/// the repulsion speed (`k_CollisionRepulsionSpeed_6FD7BC`) until the timer
/// runs out.
pub(super) fn set_ped_repulsion(ped: &mut Ped, angle: f32) {
    ped.repulsion = PED_REPULSION_TIME;
    ped.repulsion_angle = angle;
}

/// Can the ped at `index` walk `distance` tiles in the given direction?
///
/// The repulsion moves the ped a few ticks, so the way has to be free: no
/// wall, no parked car and no other ped in the way.
pub(super) fn ped_can_walk(
    map: &GmpMap,
    peds: &[Ped],
    index: usize,
    dx: f32,
    dy: f32,
    distance: f32,
    cars: &[ParkedCarSprite],
) -> bool {
    let (px, py, pz) = (peds[index].x, peds[index].y, peds[index].z);
    let nx = px + dx * distance;
    let ny = py + dy * distance;
    if !(0.0..=255.0).contains(&nx) || !(0.0..=255.0).contains(&ny) {
        return false;
    }
    // `Char::UpdateWalking_54C7E0`: the front of the ped
    // (`PED_WALL_PADDING` ahead of its centre) decides whether the tile
    // ahead may be entered, so the ped keeps its body out of the walls.
    let ahead_x = nx + dx * PED_WALL_PADDING;
    let ahead_y = ny + dy * PED_WALL_PADDING;
    if !(0.0..=255.0).contains(&ahead_x) || !(0.0..=255.0).contains(&ahead_y) {
        return false;
    }
    if map.wall_blocks_move(px, py, ahead_x, ahead_y, pz) {
        return false;
    }
    if cars_block_move_index(cars, nx, ny, pz).is_some() {
        return false;
    }
    let positions: Vec<(f32, f32, f32)> = peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
    ped_blocks_move_index(&positions, Some(index), nx, ny, pz).is_none()
}

/// The direction a ped is pushed to when the player walks into it.
///
/// The engine pushes the ped directly away from the player
/// (`Char::HandlePedCollision_548BD0` sets the ped's repulsion rotation to
/// the direction away from the player), but the rebuild pushes it to the
/// side of the player's path, so the player's front is cleared instead of
/// the ped being shoved down the street (a rebuild extension, see the
/// notes, §36).
///
/// The ped is pushed to the side it is already walking to, so it keeps its
/// direction.  When that side is blocked, the other one is used; when both
/// are blocked, the ped is pushed away from the player, like the engine
/// does it.
pub(super) fn ped_repulsion_angle(
    map: &GmpMap,
    peds: &[Ped],
    index: usize,
    direction: (f32, f32),
    cars: &[ParkedCarSprite],
    player: (f32, f32),
) -> f32 {
    let (dx, dy) = direction;
    if dx == 0.0 && dy == 0.0 {
        return peds[index].angle;
    }
    // The two sides of the direction: the left one is the direction plus
    // 90° (the `Ang16` grows counter-clockwise), the right one the
    // direction minus 90°.
    let sides = [(dy, -dx), (-dy, dx)];
    // The ped is pushed to the side it is already walking to, so it does
    // not have to turn around.
    let (sin, cos) = peds[index].angle.to_radians().sin_cos();
    let first = if sides[0].0 * sin + sides[0].1 * cos >= sides[1].0 * sin + sides[1].1 * cos {
        0
    } else {
        1
    };
    // The distance the repulsion covers: four ticks at the repulsion
    // speed.
    let reach = PED_REPULSION_SPEED * PED_REPULSION_TIME as f32;
    for side in [first, 1 - first] {
        if ped_can_walk(map, peds, index, sides[side].0, sides[side].1, reach, cars) {
            return angle_between((0.0, 0.0), sides[side]);
        }
    }
    // Both sides are blocked: push the ped away from the player.
    angle_between((peds[index].x, peds[index].y), player) + 180.0
}

impl MapRenderer {
    /// One logic tick of the pedestrian population (`PedManager`).
    ///
    /// The spawner follows `PedManager::Dummies_470330` /
    /// `SpawnDummies_46EB60`: pedestrians appear along the edge of the view,
    /// on pavement only, up to the zone's `ped_density / 25` on screen and
    /// the engine's maximum of 50 dummies.
    /// The cars that drive into the peds and the player
    /// (`Char::HandleCarImpact_5538A0`).
    ///
    /// The speed of the car decides, in tiles per logic tick:
    ///
    /// * under [`CAR_PUSH_SPEED`] (0.1): the ped is pushed aside and
    ///   recovers (`knocked_recover_24`);
    /// * a dummy ped dies from 0.1 on at once; the other peds are flung
    ///   in the lethal fall - fatal when the car is driven by the player
    ///   (`knocked_fatal_26`), recoverable after lying on the floor when
    ///   a traffic car drives (`knocked_down_25`);
    /// * from [`CAR_MID_SPEED`] (0.2) every ped dies; the player is
    ///   flung down by a traffic car up to [`CAR_KILL_SPEED`] (0.3) and
    ///   dies from there on.
    ///
    /// A ped (or the player) that is already lying dies under every band.
    /// A traffic car that hits stops for [`CAR_FORCED_STOP_TICKS`] ticks
    /// (`CarAI::mForcedStopTimer`).
    pub(super) fn service_car_ped_impacts(&mut self) {
        let player_car = self.player.as_ref().and_then(|player| player.car_index());
        let mut forced_stops: Vec<usize> = Vec::new();
        // The wanted points of the peds the player runs over, applied once
        // the loops are done (the wanted state lives on the renderer, which
        // the ped iteration borrows).
        let mut wanted_gain = 0i32;
        // The kills of the run-over, for the kill score.
        let mut kills: Vec<PedKill> = Vec::new();
        for (index, car) in self.parked_cars.iter().enumerate() {
            let traffic = car.traffic.is_some();
            // A train that drives punches through the peds it meets (the
            // engine's trains do not stop for anything), so its cars take
            // part in the impacts with the speed of the train.  A player
            // riding in a coach is a passenger, not the driver: a death
            // under the train is not his.
            let train = self.transport.is_train_car(index);
            let by_player = Some(index) == player_car && !train;
            if !by_player && !traffic && !train {
                continue;
            }
            // The velocity of the car (`CarPhysics::mLinvel1`).
            let (vx, vy) = match &car.physics {
                Some(physics) => physics.linvel,
                None => {
                    let speed = car
                        .traffic
                        .as_ref()
                        .map(|state| state.speed)
                        .unwrap_or_else(|| self.transport.train_car_speed(index));
                    let (sin, cos) = car.rotation.to_radians().sin_cos();
                    (sin * speed, cos * speed)
                }
            };
            let speed = (vx * vx + vy * vy).sqrt();
            if speed < 0.005 {
                continue;
            }
            let impact_angle = angle_between((0.0, 0.0), (vx, vy));
            // The least impact speed (`sRunOrJumpSpeed`).
            let floored = speed.max(CAR_MIN_IMPACT_SPEED);
            let mut hit_anyone = false;
            for ped in self.peds.iter_mut() {
                if ped.dead_timer > 0 || ped.shoved.is_some() {
                    continue;
                }
                if !point_in_car_box(car, ped.x, ped.y, ped.z, PED_HALF_SIZE) {
                    continue;
                }
                hit_anyone = true;
                // The blame of the impact (`CarPhysics.cpp:2834`): the
                // driver of the car, and the stolen-car cause when the
                // victim runs under the car that was stolen from him
                // (`run_over_by_stolen_car_3`).
                let cause = if ped.stolen_car == Some(index) {
                    KillCause::RunOverStolenCar
                } else {
                    KillCause::RunOver
                };
                if by_player {
                    ped.set_blame(cause);
                }
                // A lying ped dies under a car at every speed.
                if ped.knockdown.is_some() {
                    let gang = ped.gang.clone();
                    let has_gang = gang.is_some();
                    let kind = ped.kind;
                    let occupation = ped.occupation;
                    let remap = ped.remap;
                    ped.die(PedDeath::Killed, None, &mut self.ped_rng);
                    if by_player {
                        if let Some(gang) = &gang {
                            self.gangs
                                .apply_kill(gang, crate::gangs::KILL_RESPECT_RUN_OVER);
                        }
                        wanted_gain += Self::wanted_points_for_ped(kind, has_gang);
                        kills.push(PedKill {
                            kind,
                            has_gang,
                            gang,
                            occupation,
                            remap,
                            cause,
                        });
                    }
                    continue;
                }
                // A slow car pushes the ped aside and it gets up again -
                // but a train runs the ped over at any speed: its gears are
                // slower than the push band, yet a train does not stop for
                // anything and a ped under it does not get up.  From the
                // push band on an ordinary dummy (`ped_type::dummy_3`) dies,
                // and every ped dies from the mid band on.
                let dummy = matches!(ped.kind, PedKind::Dummy | PedKind::BusCustomer);
                if speed < CAR_PUSH_SPEED && !train {
                    let dir = floored / speed;
                    ped.electrocuted = 0;
                    ped.shoved = Some(Shoved::new(
                        vx * dir,
                        vy * dir,
                        0.0,
                        ShoveOutcome::Recover,
                        by_player,
                    ));
                } else if train || dummy || speed >= CAR_MID_SPEED {
                    let gang = ped.gang.clone();
                    let has_gang = gang.is_some();
                    let kind = ped.kind;
                    let occupation = ped.occupation;
                    let remap = ped.remap;
                    ped.die(PedDeath::Killed, None, &mut self.ped_rng);
                    if by_player {
                        if let Some(gang) = &gang {
                            self.gangs
                                .apply_kill(gang, crate::gangs::KILL_RESPECT_RUN_OVER);
                        }
                        wanted_gain += Self::wanted_points_for_ped(kind, has_gang);
                        kills.push(PedKill {
                            kind,
                            has_gang,
                            gang,
                            occupation,
                            remap,
                            cause,
                        });
                    }
                } else {
                    // Flung in the lethal fall, at half the impact speed
                    // (`SPAWN_KNOCKDOWN_OBJ(vecLen / 2)`), turned along
                    // the direction of the hit.
                    let dir = (floored * 0.5) / speed;
                    ped.angle = impact_angle;
                    ped.electrocuted = 0;
                    ped.shoved = Some(Shoved::new(
                        vx * dir,
                        vy * dir,
                        0.05,
                        if by_player {
                            ShoveOutcome::Fatal
                        } else {
                            ShoveOutcome::Down
                        },
                        by_player,
                    ));
                }
            }
            // The player on foot.  A jumping ped is not hit by a car at all
            // (`char.cpp` `HandleGenericCollision` returns early for the
            // jumping state): the jump is extended while the ped is over a
            // car and lands beside it, so a coach that reaches the jumping
            // ped does not shove it along the track carriage after carriage.
            if !by_player {
                if let Some(player) = self.player.as_mut() {
                    if player.car_index().is_none()
                        && player.shoved.is_none()
                        && !player.is_dead()
                        && !player.is_jumping()
                        && !player.is_falling()
                        && point_in_car_box(car, player.x, player.y, player.z, PED_HALF_SIZE)
                    {
                        hit_anyone = true;
                        if player.is_down() {
                            player.begin_death(PedDeath::Killed, None);
                        } else if player.is_invulnerable() {
                            // The invulnerability power-up and the grace
                            // period after the respawn hold the train off:
                            // the ped is shoved aside, unhurt.
                            let dir = floored / speed;
                            player.shove_by_car(Shoved::new(
                                vx * dir,
                                vy * dir,
                                0.0,
                                ShoveOutcome::Recover,
                                false,
                            ));
                        } else if train || speed >= CAR_KILL_SPEED {
                            // A train runs the player over at any speed -
                            // its gears are slower than the push band of an
                            // ordinary car, but a train does not stop for
                            // anything.  A car in the top band kills too.
                            player.begin_death(PedDeath::Killed, None);
                        } else if speed < CAR_PUSH_SPEED {
                            let dir = floored / speed;
                            player.shove_by_car(Shoved::new(
                                vx * dir,
                                vy * dir,
                                0.0,
                                ShoveOutcome::Recover,
                                false,
                            ));
                        } else {
                            // Flung down by a traffic car (the player
                            // cannot be hit by his own car).
                            let dir = (floored * 0.5) / speed;
                            let vz = if speed < CAR_MID_SPEED { 0.05 } else { 0.1 };
                            player.angle = impact_angle;
                            player.shove_by_car(Shoved::new(
                                vx * dir,
                                vy * dir,
                                vz,
                                ShoveOutcome::Down,
                                false,
                            ));
                        }
                    }
                }
            }
            if hit_anyone && traffic {
                forced_stops.push(index);
            }
        }
        for index in forced_stops {
            if let Some(state) = &mut self.parked_cars[index].traffic {
                state.forced_stop = CAR_FORCED_STOP_TICKS;
            }
        }
        // The peds the player ran over raise the wanted level and the
        // recent crime timer (`Ped::add_wanted_points`,
        // `Ped::SetRecentCrimeTimer` via the crime of the run-over).
        if wanted_gain > 0 {
            self.add_wanted_points(wanted_gain);
            self.set_recent_crime();
        }
        // The kill score of the run-over dead.
        for kill in kills {
            self.award_ped_killed(kill);
        }
    }

    /// The player killed a ped: the kill score (`PlayerScoreTracker::
    /// AwardPedKilledScore_592660`, called from `Ped::
    /// UpdateStatsForKiller_46F720` when the ped dies with the player
    /// blamed).
    ///
    /// The base score of the victim class and cause ([`kill_score`]) is
    /// paid times the kill-chain multiplier, which then goes up one (to
    /// five); the chain, the Elvis chain and the total of the kills pay
    /// their bonuses at twenty, six and a thousand.  The engine measures
    /// the chain window in `gpRng` draws (`rng - mLastKillTime > 15`,
    /// `PlayerScoreTracker.cpp:477`); **a rebuild simplification** uses
    /// fifteen logic ticks, the rebuild having no global draw counter.
    /// The mission multiplier of the engine (`Player::AddScore` times
    /// `mMultipliers`) is not modelled either: it stays one.
    pub(in crate::renderer) fn award_ped_killed(&mut self, kill: PedKill) {
        const CHAIN_WINDOW: u32 = 15;
        let now = self.logic_ticks;
        // The bonus event of the kill, built before the kill data is
        // destructured into the score path.
        let bonus_event = kill.bonus_event();
        let PedKill {
            kind,
            has_gang,
            cause,
            ..
        } = kill;
        if now.wrapping_sub(self.last_kill_tick) > CHAIN_WINDOW {
            self.kill_chain = 1;
            self.kill_score_mult = 1;
        } else {
            self.kill_chain += 1;
        }
        self.total_kills += 1;
        self.last_kill_tick = now;
        let class = victim_class(kind, has_gang);
        if class == VictimClass::Elvis {
            if now.wrapping_sub(self.last_elvis_kill_tick) > CHAIN_WINDOW {
                self.elvis_chain = 1;
            } else {
                self.elvis_chain += 1;
            }
            self.last_elvis_kill_tick = now;
        }
        let score = kill_score(class, cause);
        if score > 0 {
            let total = self.kill_score_mult * score;
            if let Some(player) = self.player.as_mut() {
                player.add_score(total);
            }
            if self.kill_score_mult < 5 {
                self.kill_score_mult += 1;
            }
        }
        // The chain bonuses (`PlayerScoreTracker::Service_591C70`), with
        // their announcer lines (`voice_line::expiditious_4`, `elvis_8`,
        // `genocide_5`).
        if self.kill_chain >= 20 {
            self.kill_chain = 0;
            if let Some(player) = self.player.as_mut() {
                player.add_score(100_000);
            }
            self.play_voice_line(4);
        }
        if self.elvis_chain >= 6 {
            self.elvis_chain = 0;
            if let Some(player) = self.player.as_mut() {
                player.add_score(30_000);
            }
            self.play_voice_line(8);
        }
        if self.total_kills >= 1000 {
            self.total_kills = 0;
            if let Some(player) = self.player.as_mut() {
                player.add_score(30_000);
            }
            self.play_voice_line(5);
        }

        // Process ped killed bonus event (`ProcessBonusEvent(ped_killed_0,
        // ...)`): the victim's occupation, gang and remap and the cause of
        // its death, for the rules' filters.
        if let Some(script_manager) = self.script_manager.as_mut() {
            script_manager.process_bonus_event(&bonus_event);
        }
    }

    /// The free taxis of the world (`TaxiList`, reG2 `Source/TaxiList.cpp`):
    /// the indices of the cars that are taxis with a driver whose engine
    /// runs and that carry no passenger and do not burn - the list
    /// `Car::Update` pushes them on every tick (reG2 `Source/Car.cpp:
    /// 6104`: a taxi light, a driver, the engine on, no passengers and
    /// the damage level under three).  A taxi the player drove off with
    /// is not free: its driver is the player and its AI is gone.
    fn free_taxis(&self) -> Vec<usize> {
        let taxi_models: std::collections::HashSet<u8> = self
            .sty_file
            .car_info()
            .unwrap_or_default()
            .into_iter()
            .filter(|info| info.is_taxi())
            .map(|info| info.model)
            .collect();
        let player_car = self.player.as_ref().and_then(|player| player.car_index());
        self.parked_cars
            .iter()
            .enumerate()
            .filter(|(index, car)| {
                Some(*index) != player_car
                    && taxi_models.contains(&(car.model as u8))
                    && car.is_driven_ai_car()
                    && car.damage.level < 3
                    && !self.peds.iter().any(|ped| ped.taxi_car == Some(*index))
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// A taxi halted for a customer that is gone (despawned, dead)
    /// drives on again (`Car::ResumeAIDriving`, reG2 `Source/Car.cpp:
    /// 2612`): the halt stands only while a living customer walks to
    /// the taxi.
    fn service_taxi_halts(&mut self) {
        for (index, car) in self.parked_cars.iter_mut().enumerate() {
            let Some(traffic) = car.traffic.as_mut() else {
                continue;
            };
            if !traffic.taxi_halted {
                continue;
            }
            let hailed = self
                .peds
                .iter()
                .any(|ped| ped.taxi_target == Some(index) && ped.health > 0 && ped.dead_timer == 0);
            if !hailed {
                traffic.taxi_halted = false;
            }
        }
    }

    /// The decision of the ordinary pedestrians to take a taxi
    /// (`Ped::Occupation_AI`, the dummy case, reG2 `Source/Ped.cpp:
    /// 3779`): a dummy takes the public transport first (the bus and
    /// train cases of `Ped::EnterPublicTransport` - the bus customer's
    /// own service), and only on a roll under two in a thousand, with
    /// a free taxi in the world, does it become a taxi customer
    /// instead.  The engine rolls for every dummy whose objective is
    /// empty and lets at most one customer take a taxi a tick
    /// (`gNewTaxiCustomersThisTick`); the rebuild has no empty
    /// objective, so it rolls once a tick for the first pedestrian
    /// that would take the taxi - the same order of rarity.  An
    /// off-screen dummy takes the public transport instead
    /// (`mOffscreenCounter`); the sixty tiles are the bus customer's
    /// range (`service_bus_customers`).
    fn service_taxi_decisions(&mut self, free_taxis: &[usize]) {
        if free_taxis.is_empty() {
            return;
        }
        let Some((px, py)) = self.player.as_ref().map(|player| (player.x, player.y)) else {
            return;
        };
        let candidate = self.peds.iter_mut().find(|ped| {
            ped.kind == PedKind::Dummy
                && ped.health > 0
                && ped.dead_timer == 0
                && ped.flee_from.is_none()
                && ped.objective.is_none()
                && ped.group == 0
                && ped.var_index == usize::MAX
                && ped.in_car_var.is_none()
                && (ped.x - px).powi(2) + (ped.y - py).powi(2) < 3600.0
        });
        if let Some(ped) = candidate {
            if self.ped_rng.int(1000) < 2 {
                ped.kind = PedKind::TaxiCustomer;
            }
        }
    }

    pub(super) fn tick_peds(&mut self, map: &GmpMap) {
        if self.player.is_none() {
            return;
        }
        self.spawn_peds(map);
        // The water drowns the pedestrians that stand in it
        // (`Char::DrownPed`): they are not supposed to walk into the water -
        // the movement is blocked by it - but a ped that is pushed into it,
        // or that a bug or a script puts there, dies like the player does.
        let drowned: Vec<usize> = self
            .peds
            .iter()
            .enumerate()
            .filter(|(_, ped)| ped.dead_timer == 0 && self.is_water(map, ped.x, ped.y, ped.z))
            .map(|(index, _)| index)
            .collect();
        for index in drowned {
            // The water is an instant death: the health goes to zero, so the
            // body is left behind like after every other death
            // (`PED_BODY_TIME`).
            let (kind, gang, blame, occupation, remap) = {
                let ped = &self.peds[index];
                (
                    ped.kind,
                    ped.gang.clone(),
                    ped.blame,
                    ped.occupation,
                    ped.remap,
                )
            };
            self.peds[index].die(PedDeath::Killed, None, &mut self.ped_rng);
            // The drowning voice (`Char::DrownPed` event 28 - written
            // after the death cry of `die`, which it overwrites).
            self.peds[index].set_voice_event(28);
            // A drowning with a killer is credited with the drowned cause
            // (`Char::DrownPed` writes `drowned_5`): the kill score and
            // the gang respect of the death.
            if blame.is_some() {
                self.award_ped_killed(PedKill {
                    kind,
                    has_gang: gang.is_some(),
                    gang: gang.clone(),
                    occupation,
                    remap,
                    cause: KillCause::Drowned,
                });
                if let Some(gang) = gang {
                    self.gangs
                        .apply_kill(&gang, crate::gangs::KILL_RESPECT_SHOT);
                }
            }
        }

        // Collect ped positions before moving any of them, so that the
        // collision check does not borrow `self.peds` mutably and immutably
        // at the same time.
        let ped_positions: Vec<(f32, f32, f32)> =
            self.peds.iter().map(|ped| (ped.x, ped.y, ped.z)).collect();
        // The snapshot the script objectives resolve their targets
        // through: the script peds (variable, place, dead) and the
        // script objects' places, taken before any ped moves.
        let objective_targets: Vec<(usize, f32, f32, f32, bool)> = self
            .peds
            .iter()
            .filter(|ped| ped.var_index != usize::MAX)
            .map(|ped| (ped.var_index, ped.x, ped.y, ped.z, ped.health == 0))
            .collect();
        let objective_objects: Vec<(usize, f32, f32)> = self
            .script_objects
            .iter()
            .filter(|o| o.var_index != usize::MAX)
            .map(|o| (o.var_index, o.x, o.y))
            .collect();
        let (objective_player, objective_player_dead) = match self.player.as_ref() {
            Some(player) => (Some((player.x, player.y, player.z)), player.is_dead()),
            None => (None, false),
        };
        // The punches of the script objectives this tick, applied
        // after the walk like the mugger's.
        let mut objective_punches: Vec<usize> = Vec::new();
        let mut objective_punch_player = false;
        // The living peds the mugger can mug - the index and the place of
        // each - for the victim search of the mugger below; the mugger
        // records its punch on a ped and the beating is applied after the
        // walk, because the walk borrows the peds.
        let mug_targets: Vec<(usize, f32, f32, f32)> = self
            .peds
            .iter()
            .enumerate()
            // A taxi customer riding in a taxi is inside the car, not a
            // victim on the street.
            .filter(|(_, ped)| ped.health > 0 && ped.dead_timer == 0 && ped.taxi_car.is_none())
            .map(|(index, ped)| (index, ped.x, ped.y, ped.z))
            .collect();
        let mut mugger_punch: Option<MuggerPunch> = None;
        // The living members of a gang - the index, the gang and the
        // place of each - and the cars whose driver is a member of a
        // gang, for the hunt of the members of a gang against the
        // members of the other gangs below (the walk borrows the peds,
        // so the targets are a snapshot); the punches of the hunt are
        // applied after the walk, like the mugger's.
        let gang_targets: Vec<(usize, String, f32, f32, f32)> = self
            .peds
            .iter()
            .enumerate()
            .filter(|(_, ped)| ped.health > 0 && ped.dead_timer == 0 && ped.taxi_car.is_none())
            .filter_map(|(index, ped)| Some((index, ped.gang.clone()?, ped.x, ped.y, ped.z)))
            .collect();
        let gang_cars: Vec<(usize, String, f32, f32, f32)> = self
            .parked_cars
            .iter()
            .enumerate()
            .filter_map(|(index, car)| {
                let gang = car.driver.as_ref()?.gang.clone()?;
                Some((index, gang, car.x, car.y, car.z))
            })
            .collect();
        let mut gang_punches: Vec<GangPunch> = Vec::new();
        // The free taxis of the world (`TaxiList::GetTaxiNear` pool)
        // and the taxis claimed by a boarding this tick: the hail of
        // the taxi customers below looks through them (the walk borrows
        // the peds); the halts and resumes the customers record are
        // applied after the walk like the carjacks.
        let free_taxis = self.free_taxis();
        self.service_taxi_halts();
        self.service_taxi_decisions(&free_taxis);
        let mut taxi_claims: Vec<usize> = Vec::new();
        let mut taxi_halts: Vec<(usize, bool)> = Vec::new();
        // Peds to push out of the way after the movement loop, since we
        // cannot mutably borrow `self.peds` while iterating it.
        let mut pushes: Vec<(usize, f32)> = Vec::new();
        // The gangs that are angry about the player
        // (`Gang::IsRespectNegativeForPlayer_4BEF10`): their members hunt
        // the player down and shoot at him.
        let hostile = self.gangs.hostile_names();
        // The shots and the throws the gang members of this tick make.  They
        // are spawned after the walk, because the walk borrows the peds.
        let mut gang_shots: Vec<(crate::weapons::Shot, f32, f32, f32)> = Vec::new();
        let mut gang_throws: Vec<(Throw, f32, f32, f32, f32)> = Vec::new();
        // The crew peds that climb back into their car this tick
        // (`enter_car_as_driver_35`), the car a crew ped pulls the player
        // out of (`pull_driver_out_32`) and the arrest of the player
        // (`Ped.cpp:9652`): all three are done after the walk, because
        // they borrow the whole renderer.
        let mut crew_board: Vec<usize> = Vec::new();
        let mut pull_out_from: Option<usize> = None;
        let mut arrest_front: Option<bool> = None;
        // A cop that runs the criminal down raises the wanted level to the
        // first star (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6270`): done
        // after the walk, because it borrows the whole renderer.
        let mut cop_wanted_bump = false;
        // An Elvis killed by the player scatters the chain
        // (`PedGroup::DisbandGroupDueToAttack`): done after the walk.
        let mut scatter_elvis = false;
        // The cars a car thief jacks this tick, with the thief ped that
        // gets into them (`Ped::CarThief_AI`): the steal and the removal
        // of the thief are done after the walk, because they borrow the
        // whole renderer.
        let mut carjacks: Vec<(usize, usize)> = Vec::new();
        // The Elvis chain (`PedGroup` type `chain_1`, each member
        // follows the one before it): the index of the ped ahead of
        // every ped, for the follow below.  A chain without its leader
        // alive has no follow (the group is disbanded in the engine) -
        // the leader is the first Elvis in the pool order.
        let mut elvis_pred: Vec<Option<usize>> = vec![None; self.peds.len()];
        {
            let mut prev: Option<usize> = None;
            let mut leader_alive = false;
            for (index, ped) in self.peds.iter().enumerate() {
                if ped.kind == PedKind::Elvis && ped.health > 0 && ped.dead_timer == 0 {
                    match prev {
                        None => leader_alive = ped.elvis_leader,
                        Some(p) if leader_alive => elvis_pred[index] = Some(p),
                        _ => {}
                    }
                    if leader_alive {
                        prev = Some(index);
                    }
                }
            }
        }
        // The script ped groups (`ADD_GROUP`): the follow target of every
        // living member - the leader, or the member before it in a chain
        // (`SET_GROUP_TYPE` 1), in pool order (the engine's member-list
        // order).  A group without its leader in the pool has no follow.
        let mut group_pred: Vec<Option<usize>> = vec![None; self.peds.len()];
        {
            let mut leader_of: HashMap<u32, usize> = HashMap::new();
            let mut members_of: HashMap<u32, Vec<usize>> = HashMap::new();
            for (index, ped) in self.peds.iter().enumerate() {
                if ped.group == 0 || ped.health == 0 || ped.dead_timer != 0 {
                    continue;
                }
                if ped.group_leader {
                    leader_of.entry(ped.group).or_insert(index);
                } else {
                    members_of.entry(ped.group).or_default().push(index);
                }
            }
            for (group, members) in &members_of {
                let leader = leader_of.get(group).copied();
                let chain = self.group_types.get(group).copied().unwrap_or(0) == 1;
                for (i, &member) in members.iter().enumerate() {
                    group_pred[member] = if chain && i > 0 {
                        members.get(i - 1).copied()
                    } else {
                        leader
                    };
                }
            }
        }
        // The peds that die of the burning, with the gang of their respect
        // (`Ped::ApplyGangRespectForKill_46F680`).
        let mut burned_out: Vec<(Option<String>, bool)> = Vec::new();
        // The kills the walk finalizes late (the lethal fall, the shock,
        // the burning), for the kill score: applied after the walk,
        // because the award borrows the whole renderer.
        let mut delayed_kills: Vec<PedKill> = Vec::new();
        // The water the peds stand in before the walk
        // (`Char::DrownPed` puts out the fire).
        let drowned: Vec<bool> = self
            .peds
            .iter()
            .map(|ped| ped.dead_timer == 0 && self.is_water(map, ped.x, ped.y, ped.z))
            .collect();
        // The threats of the earlier ticks expire, and the list of this
        // tick is captured for the runner trigger below (the loop
        // borrows `self.peds`, so the threats are read through this
        // reference).
        self.expire_threats();
        let threats = &self.threats;
        for (ped_index, ped) in self.peds.iter_mut().enumerate() {
            // The blame timer counts down (`Ped::UpdateKillerIdTimer`).
            ped.tick_blame();
            // A ped that a car shoved flies or slides in the lethal fall:
            // its tick is spent.
            if ped.shoved.is_some() {
                tick_ped_shoved(
                    ped,
                    map,
                    &mut self.ped_rng,
                    &mut self.gangs,
                    &mut delayed_kills,
                );
                continue;
            }
            // A ped that walked off a ledge is falling: its tick is
            // spent falling until it lands.
            if ped.falling.is_some() {
                ped.repulsion = ped.repulsion.saturating_sub(1);
                tick_ped_falling(ped, map, &self.parked_cars, &mut self.ped_rng);
                continue;
            }
            // A member of the Elvis chain killed by the player scatters
            // the chain (`PedGroup::DisbandGroupDueToAttack`, reG2
            // `Source/PedGroup.cpp:340`): checked here, before the
            // knockdown below swallows the tick of a fresh corpse.
            if ped.kind == PedKind::Elvis && ped.health == 0 && ped.hit_by_player {
                scatter_elvis = true;
            }
            // A ped that was knocked down plays the fall and lies on the
            // ground: its tick is spent.
            if tick_ped_knockdown(ped) {
                continue;
            }
            // A ped that the shock paralyzed jolts in place: its tick is
            // spent.
            if tick_ped_electrocuted(ped, &mut self.ped_rng, &mut self.gangs, &mut delayed_kills) {
                continue;
            }
            // A dead ped stays on the ground as a body; its body timer counts
            // down until it is removed.  It does not animate, move, or
            // choose new behaviour.
            if ped.dead_timer > 0 {
                ped.dead_timer -= 1;
                continue;
            }
            // The ped that is on fire burns a tick, panics and flees;
            // a still-burning ped falls through to the movement below.
            let fleeing_from = self.player.as_ref().and_then(|player| {
                (!player.is_dead() && player.car_index().is_none()).then_some((player.x, player.y))
            });
            let player_on_foot = self
                .player
                .as_ref()
                .is_some_and(|player| player.car_index().is_none());
            if tick_ped_burning(
                ped,
                drowned[ped_index],
                fleeing_from,
                player_on_foot,
                &mut self.ped_rng,
                &mut burned_out,
                &mut delayed_kills,
            ) {
                continue;
            }
            // A paramedic on an ambulance duty walks to its patient and
            // revives it (`AmbulanceTask::HandleObjectiveState`, the
            // objective `goto_char_on_foot_16`, reG2
            // `Source/AmbulanceService.cpp:4FAAC0`): the duty spends the
            // ped's tick - it does not wander, flee or fight while it
            // serves the dead.
            if ped.ambulance.is_some() {
                super::ambulance::tick_ped_ambulance_duty(ped, map, &self.parked_cars);
                continue;
            }
            // A runner flees the closest threat within `THREAT_RANGE`
            // tiles: a shot fired or a fast car (`Ped::Threat_Reaction_AI`,
            // the runner branch, reG2 `Source/Ped.cpp:5547`).  It runs
            // from the place of the threat until it is safe again (the
            // flee block below); the voice of the threat is the flee
            // shout (1 = car, 2 = another weapon, 3 = a gun).
            if is_runner(ped) && ped.flee_from.is_none() {
                if let Some(threat) =
                    nearest_threat(threats, self.logic_ticks, ped.x, ped.y, THREAT_RANGE)
                {
                    ped.flee_from = Some((threat.x, threat.y));
                    ped.threat_flee = true;
                    ped.set_voice_event(threat.voice);
                    ped.state = 4; // the run
                    ped.timer = PED_FLEE_TICKS;
                }
            }
            match ped.state {
                4 => ped.anim.tick(RUN_FRAME_DELAY, RUN_FRAMES),
                7 => ped.anim.tick(STANDING_FRAME_DELAY, STANDING_FRAMES),
                _ => ped.anim.tick(WALK_FRAME_DELAY, WALK_FRAMES),
            };
            // The objective the script set on this ped
            // (`Ped::SetObjective`): honoured here when not repelled;
            // a handled objective spends the ped's tick.
            if ped.var_index != usize::MAX && ped.objective.is_some() && ped.repulsion == 0 {
                let outcome = tick_script_objective(
                    ped,
                    map,
                    &self.parked_cars,
                    &objective_targets,
                    &objective_objects,
                    self.player_var_index,
                    objective_player,
                    objective_player_dead,
                );
                if outcome.punch_player {
                    objective_punch_player = true;
                }
                if let Some(var) = outcome.punch_ped {
                    objective_punches.push(var);
                }
                if outcome.handled {
                    continue;
                }
            }
            // `Char::field_6A_repulsion_timer`: a ped that was bumped into
            // is pushed away for a few ticks.  The engine turns it to the
            // repulsion direction, walks it at the repulsion speed and does
            // not let it change its behaviour while it is pushed.
            let repelled = ped.repulsion > 0;
            if repelled {
                ped.repulsion -= 1;
            }
            // A ped that was bumped into is pushed even at its waiting
            // post: the engine temporarily puts a standing ped with a
            // repulsion timer into the walking state so it walks the
            // repulsion off (`Char` update, reG2 `Source/char.cpp:5644`),
            // and only then resumes standing.  Without this the timer
            // would run out here while the ped stands still and the
            // player walks straight through a customer waiting for the
            // train (or a guard at its spot).  Once the push is over the
            // waiting logic below holds the ped at its post again -
            // walking back to it first if it went past the hold radius.
            let waiting_target = if repelled {
                None
            } else {
                ped_waiting_target(ped, &self.transport, &self.parked_cars)
            };
            if let Some((stop_x, stop_y)) = waiting_target {
                let distance = ((ped.x - stop_x).powi(2) + (ped.y - stop_y).powi(2)).sqrt();
                if distance < 0.4 {
                    // The customer stands and waits
                    // (`ped_state_1::standing`).
                    ped.state = 7;
                    continue;
                }
                // The customer walks to its stop.
                ped.state = 3; // walking
                ped.angle = angle_between((ped.x, ped.y), (stop_x, stop_y));
                let step = ped_speed(ped.state);
                let (sin, cos) = ped.angle.to_radians().sin_cos();
                let nx = ped.x + sin * step;
                let ny = ped.y + cos * step;
                // The walk is the ped's own (`Char::UpdateWalking_54C7E0`):
                // a wall or a car in the way stops the customer for this
                // tick instead of letting it walk through.
                let ahead_x = nx + sin * PED_WALL_PADDING;
                let ahead_y = ny + cos * PED_WALL_PADDING;
                if !map.wall_blocks_move(ped.x, ped.y, ahead_x, ahead_y, ped.z)
                    && cars_block_move_index(&self.parked_cars, nx, ny, ped.z).is_none()
                {
                    ped.x = nx;
                    ped.y = ny;
                }
                continue;
            }
            // A crew ped on foot hunts the criminal: while it hunts
            // it does not wander.
            let crew_active = {
                let player = self.player.as_ref().expect("the player is there");
                tick_ped_crew_hunt(
                    ped_index,
                    ped,
                    map,
                    player,
                    &self.parked_cars,
                    self.wanted_points,
                    &mut self.ped_rng,
                    &mut gang_shots,
                    &mut crew_board,
                    &mut pull_out_from,
                    &mut arrest_front,
                )
            };
            // The Elvis chain follow (a scattered chain flees the
            // player for ever): while it follows or flees it does not
            // wander.
            let elvis_player = self
                .player
                .as_ref()
                .and_then(|player| (!player.is_dead()).then_some((player.x, player.y)));
            let elvis_active =
                tick_ped_elvis_follow(ped, ped_index, &elvis_pred, &ped_positions, elvis_player);
            // A member of a script ped group walks after its leader (or
            // the member before it in a chain).
            let group_active = tick_ped_group_follow(ped, ped_index, &group_pred, &ped_positions);
            // The car thief walks to its car and jacks it (after the
            // walk).
            let player_car = self.player.as_ref().and_then(|player| player.car_index());
            let thief_active = tick_ped_car_thief(
                ped_index,
                ped,
                map,
                &self.parked_cars,
                player_car,
                &mut carjacks,
            );
            // The mugger hunts the nearest ped on foot.
            let mugger_active = tick_ped_mugger(
                ped,
                ped_index,
                map,
                &self.parked_cars,
                &mug_targets,
                self.player.as_mut().expect("the player is there"),
                &mut mugger_punch,
            );
            // Who fights the player, and the fight.
            let mut chasing = tick_ped_chase_player(
                ped,
                map,
                &self.parked_cars,
                self.player.as_mut().expect("the player is there"),
                &hostile,
                self.wanted_level,
                self.recent_crime,
                self.logic_ticks,
                &mut self.ped_rng,
                &mut gang_shots,
                &mut gang_throws,
                &mut cop_wanted_bump,
                &mut arrest_front,
                &mut pull_out_from,
            );
            // The hunt of a member of a gang against the members of the
            // other gangs (`Ped::IsPedAThreat_465D00`, reG2
            // `Source/Ped.cpp:1838`): every gang is hostile to every
            // other gang (`Gang::Init_4BED70`, reG2 `Source/Gang.cpp:
            // 84`), and the member hunts the nearest member of another
            // gang - and the car of another gang, whose driver is a
            // member of it (`Car::IsThreatToSearchingPed_43AAE0`, reG2
            // `Source/Car.cpp:2392`) - when the player does not call
            // for it.
            if !chasing {
                chasing = tick_ped_gang_hunt(
                    ped,
                    ped_index,
                    map,
                    &self.parked_cars,
                    &self.gangs,
                    &gang_targets,
                    &gang_cars,
                    &mut self.ped_rng,
                    &mut gang_shots,
                    &mut gang_throws,
                    &mut gang_punches,
                );
            }
            // The taxi customer (`Ped::TaxiCustomer_AI`, reG2
            // `Source/Ped.cpp:3154`): hail a free taxi, ride in it, get
            // out when it stands, burns or loses its driver.
            let taxi_active = tick_ped_taxi_customer(
                ped,
                map,
                &self.parked_cars,
                player_car,
                &free_taxis,
                &mut taxi_claims,
                &mut taxi_halts,
                &mut self.ped_rng,
            );
            if ped.taxi_car.is_some() {
                // Riding in the taxi: the place followed the car in the
                // tick above; the customer does not walk or wander.
                continue;
            }
            let chasing = chasing || taxi_active;
            // The flee of a threat (or of the robbed car) until safe.
            tick_ped_flee(ped, map, &self.parked_cars);
            // A ped that stands off the pavement - it ran there to escape a
            // car or a shot - heads back to the nearest pavement once the
            // danger is gone, instead of wandering at random on the road.
            // It walks straight at it (no wander jitter) until it is back.
            let mut returning = false;
            if ped.flee_from.is_none()
                && !crew_active
                && !elvis_active
                && !group_active
                && !thief_active
                && !mugger_active
                && !chasing
                && !is_on_pavement(map, ped.x, ped.y, ped.z)
            {
                if let Some(angle) = nearest_pavement_angle(ped, map, 5) {
                    ped.angle = angle;
                    ped.state = 1; // walk
                    ped.timer = PED_FLEE_TICKS; // hold the walk until it arrives
                    returning = true;
                }
            }
            // The behaviour timer, the wander jitter and the walk.
            move_ped(
                ped_index,
                ped,
                map,
                &self.parked_cars,
                &ped_positions,
                &mut pushes,
                self.player.as_ref(),
                &mut self.ped_rng,
                repelled,
                ActiveBehaviours {
                    chasing,
                    crew: crew_active,
                    elvis: elvis_active,
                    group: group_active,
                    thief: thief_active,
                    mugger: mugger_active,
                    returning,
                },
            );
        }

        // Apply the deferred repulses now that the movement loop has ended.
        for (index, angle) in pushes {
            set_ped_repulsion(&mut self.peds[index], angle);
        }
        // The mugger's punch on a pedestrian (`Ped.cpp:9587`: the
        // mugger's punch on a non-player is a beating of ten damage): the
        // victim cries out and, when it is a runner and still on its feet,
        // runs from the mugger.  Applied after the walk, because the walk
        // borrows the peds.
        if let Some(punch) = mugger_punch {
            if let Some(victim) = self.peds.get_mut(punch.target) {
                if victim.health > 0 && victim.dead_timer == 0 {
                    // The pain shout of the victim
                    // (`Ped::TriggerVoiceEventRateLimited`).
                    victim.trigger_voice_event_rate_limited(self.logic_ticks);
                    victim.take_damage(10, PedDeath::Killed, Some(true), &mut self.ped_rng);
                    if victim.health > 0 && is_runner(victim) && victim.flee_from.is_none() {
                        victim.flee_from = Some((punch.from_x, punch.from_y));
                        victim.threat_flee = true;
                    }
                }
            }
        }
        // The punches of the members of a gang on the members of the
        // other gangs (`Ped.cpp:9587`: the punch on a non-player is a
        // beating of ten damage).  The victim does not run from the
        // puncher: it is a member of a gang, and its own hunt answers
        // the attack.  Applied after the walk, because the walk borrows
        // the peds.
        for punch in gang_punches {
            if let Some(victim) = self.peds.get_mut(punch.target) {
                if victim.health > 0 && victim.dead_timer == 0 {
                    // The pain shout of the victim
                    // (`Ped::TriggerVoiceEventRateLimited`).
                    victim.trigger_voice_event_rate_limited(self.logic_ticks);
                    victim.take_damage(10, PedDeath::Killed, Some(true), &mut self.ped_rng);
                }
            }
        }
        // The punches of the script objectives land.
        for var in &objective_punches {
            if let Some(victim) = self.peds.iter_mut().find(|p| p.var_index == *var) {
                if victim.health > 0 && victim.dead_timer == 0 {
                    victim.take_damage(10, PedDeath::Killed, Some(true), &mut self.ped_rng);
                }
            }
        }
        if objective_punch_player {
            if let Some(player) = self.player.as_mut() {
                player.take_damage(10, None);
            }
        }
        // The shots of the gang members of this tick leave their muzzle.
        for (shot, x, y, z) in gang_shots {
            self.spawn_ped_bullet(&shot, x, y, z);
            // The shot puts its shooter on the list of the threatening
            // peds, so the street peds near the shooter run from him.
            self.add_threat(x, y, super::threats::bullet_threat_voice(shot.model));
        }
        // The thrown objects of the gang members leave their hand.
        for (throw, x, y, z, angle) in gang_throws {
            self.spawn_thrown(&throw, x, y, z, angle);
        }
        // A member of a gang that burned to death costs the respect of
        // its gang like a shot (`Ped::ApplyGangRespectForKill_46F680`).
        for (gang, by_player) in burned_out {
            if by_player {
                if let Some(gang) = gang {
                    self.gangs
                        .apply_kill(&gang, crate::gangs::KILL_RESPECT_SHOT);
                }
            }
        }
        // The kill score of the deaths the walk finalized late (the
        // lethal fall, the shock, the burning).
        for kill in delayed_kills {
            self.award_ped_killed(kill);
        }

        // A member of the Elvis chain died by the player's hand: the
        // chain scatters (`PedGroup::DisbandGroupDueToAttack` - every
        // member flees the killer for ever, the leader included; there
        // is no promotion).
        if scatter_elvis {
            for ped in self.peds.iter_mut() {
                if ped.kind == PedKind::Elvis && ped.health > 0 {
                    ped.flee_always = true;
                }
            }
        }

        // The halts and resumes of the taxi customers
        // (`Car::HaltAIDriving` / `Car::ResumeAIDriving`, reG2
        // `Source/Car.cpp:2612`): applied after the walk, because the
        // walk borrows the peds.
        for (car_index, halted) in taxi_halts {
            if let Some(traffic) = self
                .parked_cars
                .get_mut(car_index)
                .and_then(|car| car.traffic.as_mut())
            {
                traffic.taxi_halted = halted;
            }
        }
        // The car thieves jack their cars (`Ped::CarThief_AI`): the
        // driver is thrown out as a fleeing robbed driver, and the car
        // drives off with the thief inside.  The thief ped is gone - it
        // is in its car now.
        if !carjacks.is_empty() {
            for (_, car_index) in &carjacks {
                self.steal_car(map, *car_index);
            }
            let mut thieves: Vec<usize> = carjacks.iter().map(|(thief, _)| *thief).collect();
            thieves.sort_unstable_by(|a, b| b.cmp(a));
            for thief in thieves {
                if thief < self.peds.len() {
                    self.peds.remove(thief);
                }
            }
        }

        // The crew peds that reached their car climb in
        // (`enter_car_as_driver_35`): they leave the world, and a car
        // whose crew is all back in drives again (`crew_out` off).  From
        // the back, so the indices of the peds before them do not move.
        if !crew_board.is_empty() {
            let mut boarded_cars: Vec<usize> = Vec::new();
            for &index in &crew_board {
                if let Some(car_index) = self.peds.get(index).and_then(|ped| ped.crew_car) {
                    if !boarded_cars.contains(&car_index) {
                        boarded_cars.push(car_index);
                    }
                }
            }
            crew_board.sort_unstable_by(|a, b| b.cmp(a));
            for index in crew_board {
                if index < self.peds.len() {
                    self.peds.remove(index);
                }
            }
            for car_index in boarded_cars {
                let crew_left = self.peds.iter().any(|ped| {
                    ped.crew_car == Some(car_index)
                        && ped.health > 0
                        && matches!(ped.kind, PedKind::Crew(_))
                });
                if !crew_left {
                    if let Some(task) = self
                        .parked_cars
                        .get_mut(car_index)
                        .and_then(|car| car.traffic.as_mut())
                        .and_then(|traffic| traffic.pursuit.as_mut())
                    {
                        task.crew_out = false;
                    }
                }
            }
        }
        // A crew ped pulled the criminal out of his slow car
        // (`pull_driver_out_32`), and a crew ped at arm's reach busts him
        // on the punch (`Ped.cpp:9652`).
        if let Some(car_index) = pull_out_from {
            self.pull_player_from_car(map, car_index);
        }
        if let Some(front) = arrest_front {
            self.bust_player(front);
        }
        // A cop that engaged the criminal below the first star raises the
        // wanted level to it (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6270`).
        if cop_wanted_bump {
            self.raise_wanted_to_first_star();
        }

        // `Ped::StateMachineTick_4626B0`: a dummy that stays off screen for
        // `gPedOffscreenDespawnTime_678656` ticks is deallocated.
        let camera = self.camera;
        let screen = self.screen_rect;
        for ped in self.peds.iter_mut() {
            let (left, top, right, bottom) = camera_view_bounds(&camera, screen, ped.z);
            let on_screen = ped.x >= left && ped.x <= right && ped.y >= top && ped.y <= bottom;
            if on_screen {
                ped.offscreen = 0;
            } else {
                ped.offscreen += 1;
            }
        }
        // A roadblock guard and a crew ped with a car to return to are
        // special peds of the police service
        // (`Police::SpawnRoadblockGuard_56F5C0`, the crews), not dummies
        // of the street: they stay however long they stand unseen, and
        // the police service takes them away with their block or car.
        self.peds.retain(|ped| {
            ped.dead_timer > 0
                || ((ped.guard_spot.is_some()
                    || ped.crew_car.is_some()
                    // A taxi customer riding in a taxi stays with the
                    // taxi however long it drives unseen: the taxi
                    // takes him when the despawn rules take the taxi
                    // (`Ped::TaxiCustomer_AI`: a despawning taxi kills
                    // its passenger).
                    || ped.taxi_car.is_some()
                    // A script-created ped (`ped_type::script_created_5`)
                    // is no dummy of the street: it stays however long
                    // it stands unseen, until the mission cleans it up.
                    || ped.var_index != usize::MAX
                    // A member of a script ped group (`ADD_GROUP`) stays
                    // with its group; a destroyed group leaves it a dummy
                    // of the street, which despawns like the rest.
                    || ped.group != 0
                    || ped.offscreen < PED_OFFSCREEN_DESPAWN)
                    && ped.health > 0)
        });
    }

    /// Populate the visible area with pedestrians at the start of the
    /// area, spread over the pavement inside the view.
    ///
    /// Only used when the camera is zoomed out past the classic
    /// framing: there the edge spawner of [`Self::spawn_peds`] would
    /// leave the wide view empty for many seconds while the whole pool
    /// walks in from its far edge - every ped visibly converging on the
    /// player at the start of the game.  At the classic framing the
    /// edge is only a few tiles away and the engine's gradual fill is
    /// not noticeable, so it is kept as is.
    fn seed_peds_in_view(&mut self, map: &GmpMap, view: (f32, f32, f32, f32)) {
        let (left, top, right, bottom) = view;
        // A bounded number of tries: pavement is only part of the view,
        // and the density gate stops the seeding there anyway.
        for _ in 0..240 {
            if self.peds.len() >= MAX_DUMMY_CHARS {
                return;
            }
            let fx = self.ped_rng.int(10_000) as f32 / 10_000.0;
            let fy = self.ped_rng.int(10_000) as f32 / 10_000.0;
            let x = left + fx * (right - left);
            let y = top + fy * (bottom - top);
            if !(x > 1.0 && x < 254.0 && y > 1.0 && y < 254.0) {
                continue;
            }
            let xi = x.floor() as i32;
            let yi = y.floor() as i32;
            let zone = map.zone_info_at(xi, yi);
            let on_screen = self
                .peds
                .iter()
                .filter(|ped| self.point_on_screen(ped.x, ped.y, ped.z))
                .count();
            if on_screen >= (zone.ped_density.max(0) as usize) / 25 {
                continue;
            }
            let Some(zpos) = map.find_pavement_z(xi, yi) else {
                continue;
            };
            if map.slope_b4_to_d0_at(xi, yi, zpos + 1) {
                continue;
            }
            let z = pavement_spawn_z(map, x, y, zpos);
            let angle = self.ped_rng.int(360) as f32;
            self.spawn_pedestrian(map, x, y, z, angle);
        }
    }

    /// `PedManager::SpawnDummies_46EB60`: spawn pedestrians along the edge of
    /// the view.
    pub(super) fn spawn_peds(&mut self, map: &GmpMap) {
        if self.peds.len() >= MAX_DUMMY_CHARS {
            return;
        }
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (player_angle, player_z) = (player.angle, player.z);
        // `Dummies_470330`: while the camera owner moves, the spawn side is
        // locked to the direction it faces and only one ped spawns per tick;
        // a standing owner lets the spawner walk around the whole view.
        let moving = player.speed > 0.0 || player.step.is_some();
        let (view_left, view_top, view_right, view_bottom) = self.view_bounds(player_z);
        if view_right <= view_left || view_bottom <= view_top {
            return;
        }

        // The first spawn opportunity of the area: at a wider-than-
        // classic field of view, populate the visible area at once
        // (see `seed_peds_in_view`) instead of letting the whole pool
        // walk in from the far edge of the wide view.
        if !self.peds_seeded {
            self.peds_seeded = true;
            if self.camera.zoom < super::camera::ENGINE_DEFAULT_ZOOM {
                self.seed_peds_in_view(map, (view_left, view_top, view_right, view_bottom));
            }
        }

        let tile_left = (view_left - 0.5).trunc() as i32;
        let tile_right = (view_right + 0.5).trunc() as i32;
        let tile_top = (view_top - 0.5).trunc() as i32;
        let tile_bottom = (view_bottom + 0.5).trunc() as i32;
        if tile_right <= tile_left || tile_bottom <= tile_top {
            return;
        }

        let mut side = self.ped_spawn_side;
        if moving {
            side = angle_spawn_side(player_angle);
        }
        let count = if moving { 1 } else { 2 };

        for _ in 0..count {
            let bound_max = match side {
                0 | 2 => tile_bottom - tile_top,
                _ => tile_right - tile_left,
            };
            if self.ped_spawn_index > bound_max {
                self.ped_spawn_index = 0;
                if !moving {
                    side = (side + 1) % 4;
                }
            }

            // The engine's spawn rotations (`gSpawnRotation*_678*`): a ped
            // spawns on an edge facing into the view.  `Ang16` counts
            // quarter degrees, so 360 / 0 / 1080 / 720 are 90 / 0 / 270 / 180
            // degrees in this rebuild's convention (0 = south).
            let (mut x, mut y, angle) = match side {
                0 => (
                    tile_left as f32,
                    (tile_top + self.ped_spawn_index) as f32,
                    90.0,
                ),
                1 => (
                    (tile_left + self.ped_spawn_index) as f32,
                    tile_top as f32,
                    0.0,
                ),
                2 => (
                    tile_right as f32,
                    (tile_top + self.ped_spawn_index) as f32,
                    270.0,
                ),
                _ => (
                    (tile_left + self.ped_spawn_index) as f32,
                    tile_bottom as f32,
                    180.0,
                ),
            };
            // `GetSpawnJitter`: 1/64 tile times a random 8..39.
            x += SPAWN_JITTER_SCALE * (self.ped_rng.int(32) + 8) as f32;
            y += SPAWN_JITTER_SCALE * (self.ped_rng.int(32) + 8) as f32;
            self.ped_spawn_index += 1;

            if !(x > 1.0 && x < 254.0 && y > 1.0 && y < 254.0) {
                continue;
            }
            let xi = x.floor() as i32;
            let yi = y.floor() as i32;
            let zone = map.zone_info_at(xi, yi);
            let on_screen = self
                .peds
                .iter()
                .filter(|ped| self.point_on_screen(ped.x, ped.y, ped.z))
                .count();
            if on_screen >= (zone.ped_density.max(0) as usize) / 25 {
                continue;
            }
            let Some(zpos) = map.find_pavement_z(xi, yi) else {
                continue;
            };
            let z = pavement_spawn_z(map, x, y, zpos);
            if self.point_on_screen(x, y, z) {
                continue;
            }
            if map.slope_b4_to_d0_at(xi, yi, zpos + 1) {
                continue;
            }
            self.spawn_pedestrian(map, x, y, z, angle);
        }
        self.ped_spawn_side = side;
    }

    /// `SpawnPedestrianAt_46E380`: pick the kind of pedestrian from the
    /// zone's ratios and give it its sprite set.
    pub(super) fn spawn_pedestrian(&mut self, map: &GmpMap, x: f32, y: f32, z: f32, angle: f32) {
        let kind = self.choose_ped_kind(map, x, y);
        if matches!(kind, PedKind::Elvis)
            && self
                .peds
                .iter()
                .any(|ped| ped.kind == PedKind::Elvis && ped.elvis_leader)
        {
            // The engine deallocates the new ped when an elvis leader is
            // already alive (`goto delloc_ret_2`).
            return;
        }
        if matches!(kind, PedKind::Mugger | PedKind::CarThief | PedKind::Cop)
            // `MAKE_MUGGERS` turns the ped over after this check, so the
            // one-alive cap does not bind the muggers it makes.
            && !(self.make_all_muggers && kind == PedKind::Mugger)
            && self.peds.iter().any(|ped| ped.kind == kind)
        {
            // The engine deallocates the new ped when the one of this kind
            // is already alive (`goto delloc_ret_2`).
            return;
        }
        // `SpawnPedestrianAt_46E380`: the members of a gang walk where the
        // zone of their gang is, they wear the remap of their gang and the
        // art of the characters; the rednecks are half of them blond.  A tile
        // outside every gang zone gives the ordinary dummy instead.
        //
        // `k_spawn_gang_member` (`Char_Pool.cpp:281`) also arms them - but
        // only the first four that are alive (`gNumberArmedGangMembers < 4`):
        // the weapon of their gang at that moment (`ForceWeapon(mpGang->
        // GetCurrentWeapon())`) and a pistol on top of it
        // (`GiveWeapon(weapon_type::pistol)`).  The rest are unarmed.
        let (gang, gang_name, gang_weapon) = match kind {
            PedKind::Gang => {
                let gang = self.gang_at(map, x.floor() as i32, y.floor() as i32);
                let name = gang.map(|gang| gang.name.clone());
                // The engine's gang zone always names a gang of the pool;
                // the dummy colour is the fallback of the rebuild.
                let mut remap = name
                    .as_ref()
                    .and_then(|name| self.gangs.by_name(name))
                    .map(|gang| gang.remap)
                    .unwrap_or(PED_REMAP_RED_HEAD_REDNECK);
                if remap == PED_REMAP_RED_HEAD_REDNECK && self.ped_rng.int(2) == 0 {
                    remap = PED_REMAP_BLOND_HEAD_REDNECK;
                }
                // The engine arms only the first four gang members that are
                // alive (`gNumberArmedGangMembers < 4`, `Char_Pool.cpp:282`);
                // the gang members beyond them are unarmed `gang_dummy_0`s
                // and fight with their fists.  An armed member carries the
                // weapon of his gang, or a pistol when the gang has no
                // weapon of the game.
                let armed = self
                    .peds
                    .iter()
                    .filter(|p| p.gang.is_some() && p.weapon.is_some() && p.dead_timer == 0)
                    .count();
                let weapon = if armed < MAX_ARMED_GANG_MEMBERS {
                    Some(
                        name.as_ref()
                            .and_then(|name| self.gangs.by_name(name))
                            .and_then(|gang| gang.current_weapon())
                            .unwrap_or(crate::weapons::WeaponType::Pistol as u8),
                    )
                } else {
                    None
                };
                (Some(remap), name, weapon)
            }
            // The walking cop carries a pistol (`Ped::SpawnWalkingGuard`
            // gives the cop `weapon_type::pistol`), so it can fight the
            // criminal it hunts.
            PedKind::Cop => (None, None, Some(crate::weapons::WeaponType::Pistol.index())),
            _ => (None, None, None),
        };
        let (graphic, remap, leader) = match kind {
            PedKind::Dummy => match self.dummy_look {
                // A cheat code gives the dummy peds another look; the peds
                // that are already on the screen keep theirs.
                Some(look) => {
                    let (graphic, remap) = look.sprite();
                    (graphic, remap, false)
                }
                None => {
                    // `SpawnPedestrianAt_46E380`: a random civilian remap; the
                    // first four values are the dummy colours at 18..21 and the
                    // rest the dummy shirts at 31..51.
                    let mut remap = self.ped_rng.int(25) as u8;
                    if remap < 4 {
                        remap += 18;
                    } else {
                        remap += 27;
                    }
                    (PED_GRAPHIC_CIVILIAN, remap, false)
                }
            },
            PedKind::Mugger => (PED_GRAPHIC_CIVILIAN, PED_REMAP_MUGGER, false),
            PedKind::CarThief => (PED_GRAPHIC_CIVILIAN, PED_REMAP_CAR_THIEF, false),
            PedKind::Elvis => (PED_GRAPHIC_CHARACTER, PED_REMAP_ELVIS, true),
            PedKind::Cop => (PED_GRAPHIC_COP, 0, false),
            // A customer of the bus looks like an ordinary pedestrian: the
            // engine keeps its type `dummy_3` and its civilian art, and only
            // its occupation is `bus_customer_8`.
            PedKind::BusCustomer => {
                let mut remap = self.ped_rng.int(25) as u8;
                if remap < 4 {
                    remap += 18;
                } else {
                    remap += 27;
                }
                (PED_GRAPHIC_CIVILIAN, remap, false)
            }
            // A customer of the train looks like an ordinary pedestrian
            // as well (`train_customer_9`).
            PedKind::TrainCustomer => {
                let mut remap = self.ped_rng.int(25) as u8;
                if remap < 4 {
                    remap += 18;
                } else {
                    remap += 27;
                }
                (PED_GRAPHIC_CIVILIAN, remap, false)
            }
            // A customer of the taxi looks like an ordinary pedestrian
            // as well (`taxi_customer_7`): the look stays what the
            // dummy had.
            PedKind::TaxiCustomer => {
                let mut remap = self.ped_rng.int(25) as u8;
                if remap < 4 {
                    remap += 18;
                } else {
                    remap += 27;
                }
                (PED_GRAPHIC_CIVILIAN, remap, false)
            }
            // The remap of the gang and the art of the characters; the gang
            // dummies after four of them wear the same.
            PedKind::Gang => (
                PED_GRAPHIC_CHARACTER,
                gang.unwrap_or(PED_REMAP_RED_HEAD_REDNECK),
                false,
            ),
            // The spawner of the dummy peds never makes a robbed driver;
            // the driver of a car that the player took is made by
            // `spawn_robbed_driver`.
            PedKind::RobbedDriver => (
                PED_GRAPHIC_CIVILIAN,
                PED_REMAP_RUNAWAY[self.ped_rng.int(4) as usize],
                false,
            ),
            // The crew of an emergency vehicle; the spawner of the ambient
            // peds never makes one.
            PedKind::Emergency(occupant) => {
                let (graphic, remap) = occupant.sprite();
                (graphic, remap, false)
            }
            // A crew ped on foot is made by the police service, never by
            // the spawner of the ambient peds.
            PedKind::Crew(_) => (PED_GRAPHIC_COP, 0, false),
        };
        self.ensure_ped_sprites(graphic, remap);

        if leader {
            // `SpawnPedChainGroupAt_46DB90`: the leader snaps to the centre
            // of its tile (`0.5 + floor(x)`, `0.5 + floor(y)`) and is
            // followed by `ELVIS_FOLLOWERS` elvises trailing north-west at
            // `0.1 * (i + 1)` tiles each, all with the elvis remap.
            self.spawn_elvis_chain(x, y, z, angle, graphic, remap);
            return;
        }

        self.peds.push(Ped {
            x,
            y,
            z,
            angle,
            graphic,
            remap,
            kind,
            elvis_leader: false,
            health: 100,
            shock: 0,
            electrocuted: 0,
            shock_by_player: false,
            on_fire: false,
            bus_stop: None,
            train_station: None,
            guard_spot: None,
            crew_car: None,
            ambulance: None,
            steal_target: None,
            taxi_target: None,
            taxi_car: None,
            taxi_stopped: 0,
            mug_count: 0,
            dead_timer: 0,
            corpse: None,
            knockdown: None,
            shoved: None,
            falling: None,
            jump: None,
            anim: FrameAnim::new(),
            state: 1,
            timer: self.ped_rng.int(400),
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 1,
            flee_from: None,
            flee_always: false,
            hit_by_player: false,
            blame: None,
            blame_ticks: 0,
            stolen_car: None,
            threat_flee: false,
            fight_back: false,
            fight_back_unseen: 0,
            voice_event: 0,
            voice_stamp: 0,
            gang: gang_name,
            weapon: gang_weapon,
            fire_timer: 0,
            var_index: usize::MAX,
            occupation: 0,
            objective: None,
            objective_status: 0,
            threat_reaction: 0,
            threat_search: 0,
            in_car_var: None,
            group: 0,
            group_leader: false,
            patrol: Vec::new(),
            patrol_index: 0,
            drive_aggressive: false,
            run_speed: 0.8,
            follow_car: None,
            spotted_player: false,
            gang_car_model: 0,
        });
    }

    /// `PedManager::SpawnRunAwayGuy`: the driver of a car that the player
    /// took gets out of the car and runs away from the thief.
    ///
    /// The engine gives the ped one of four civilian remaps and the
    /// occupation `ped_ocupation_enum::robbed_driver_10`; the threat
    /// reaction `threat_reaction_enum::run_away_3` makes him run away from
    /// the car.
    ///
    /// `car` is the place of the car the driver comes from.
    ///
    /// `occupant` is the crew of an emergency vehicle
    /// ([`EmergencyOccupant`]); `None` is the ordinary driver of an
    /// ordinary car.
    ///
    /// `stolen_car` is the car that was taken from the driver, by its
    /// index in the pool (`Ped::SetStolenCar`, `char.cpp:1064`): the
    /// car the thief drove off with, so being run over by it scores the
    /// stolen-car kill.  A scared driver (shot out of his car) keeps
    /// `None`.
    ///
    /// `gang` is the gang of the driver, when the car is the car of a gang
    /// (`Ped::mpGang`): the stepped-out driver is the member of the gang,
    /// not an ordinary civilian - the remap and the weapon of his gang and
    /// the art of the characters (`PedManager::SpawnGangDriver_50AF90`).
    /// Killing him moves the respect of his gang.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_robbed_driver(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        car: (f32, f32),
        occupant: Option<EmergencyOccupant>,
        stolen_car: Option<usize>,
        gang: Option<String>,
    ) {
        // `PedManager::SpawnRunAwayGuy` (`robbed_driver_10`); the driver of
        // an emergency vehicle is the crew of that vehicle: the police
        // (`police`, `ped_remap_blue_police`, `cop_2`), the fire brigade
        // (`fireman`, `ped_remap_fireman`, `civilian_0`), the ambulance
        // service (`paramedic_23`, `ped_remap_medic`, `civilian_0`), the
        // army (`ped_remap_army`, `cop_2`) and the FBI (`fbi`,
        // `ped_remap_zaibatsu`, `character_1`).
        //
        // The driver of the car of a gang is a member of the gang
        // (`PedManager::SpawnGangDriver_50AF90`): the art of the characters
        // (`ped_graphic_type::character_1`), the remap of the gang (the
        // rednecks are half of them the blond head variant) and the weapon
        // of the gang at that moment, or a pistol.
        let (kind, graphic, remap, ped_gang, weapon) = match occupant {
            Some(occupant) => {
                let (graphic, remap) = occupant.sprite();
                (PedKind::Emergency(occupant), graphic, remap, None, None)
            }
            None => match &gang {
                Some(name) => {
                    let mut remap = self
                        .gangs
                        .by_name(name)
                        .map(|gang| gang.remap)
                        .unwrap_or(PED_REMAP_RED_HEAD_REDNECK);
                    if remap == PED_REMAP_RED_HEAD_REDNECK && self.ped_rng.int(2) == 0 {
                        remap = PED_REMAP_BLOND_HEAD_REDNECK;
                    }
                    // `ForceWeapon(pGang->GetCurrentWeapon())` and
                    // `GiveWeapon(weapon_type::pistol)`: the gang member
                    // carries the weapon of his gang, or a pistol when the
                    // gang has no weapon of the game.
                    let weapon = Some(
                        self.gangs
                            .by_name(name)
                            .and_then(|gang| gang.current_weapon())
                            .unwrap_or(crate::weapons::WeaponType::Pistol as u8),
                    );
                    (
                        PedKind::RobbedDriver,
                        PED_GRAPHIC_CHARACTER,
                        remap,
                        Some(name.clone()),
                        weapon,
                    )
                }
                None => (
                    PedKind::RobbedDriver,
                    PED_GRAPHIC_CIVILIAN,
                    PED_REMAP_RUNAWAY[self.ped_rng.int(4) as usize],
                    None,
                    None,
                ),
            },
        };
        self.ensure_ped_sprites(graphic, remap);
        self.peds.push(Ped {
            x,
            y,
            z,
            angle,
            graphic,
            remap,
            kind,
            elvis_leader: false,
            health: 100,
            shock: 0,
            electrocuted: 0,
            shock_by_player: false,
            on_fire: false,
            bus_stop: None,
            train_station: None,
            guard_spot: None,
            crew_car: None,
            ambulance: None,
            steal_target: None,
            taxi_target: None,
            taxi_car: None,
            taxi_stopped: 0,
            mug_count: 0,
            dead_timer: 0,
            corpse: None,
            knockdown: None,
            shoved: None,
            falling: None,
            jump: None,
            anim: FrameAnim::new(),
            // The driver runs (`Char::field_10_char_state`: 4 = run).
            state: 4,
            timer: PED_FLEE_TICKS,
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 1,
            flee_from: Some(car),
            flee_always: false,
            hit_by_player: false,
            blame: None,
            blame_ticks: 0,
            stolen_car,
            threat_flee: false,
            fight_back: false,
            fight_back_unseen: 0,
            voice_event: 0,
            voice_stamp: 0,
            // The member of the gang the driver belongs to; an ordinary
            // driver is a civilian without a gang.
            gang: ped_gang,
            weapon,
            fire_timer: 0,
            var_index: usize::MAX,
            occupation: 0,
            objective: None,
            objective_status: 0,
            threat_reaction: 0,
            threat_search: 0,
            in_car_var: None,
            group: 0,
            group_leader: false,
            patrol: Vec::new(),
            patrol_index: 0,
            drive_aggressive: false,
            run_speed: 0.8,
            follow_car: None,
            spotted_player: false,
            gang_car_model: 0,
        });
    }

    /// A car thief jacks its car (`Ped::CarThief_AI`, the objective
    /// `enter_car_as_driver_35`): the driver that stands in it is thrown
    /// out as a fleeing robbed driver (`PedManager::SpawnRunAwayGuy`),
    /// and the car's AI keeps driving it with the thief at the wheel
    /// (`InitCarAIControl` + `ResumeAIDriving`).
    ///
    /// The engine's thief jacks the cars that drive with a dummy driver
    /// (`ped_type::dummy_3` - the traffic cars); it never steals a
    /// parked car of the level script (`is_thief_target`), so the parked
    /// car below is a fallback the targeting does not reach: a parked
    /// car that is jacked anyway gets the AI of a traffic car and drives
    /// off with the thief at the wheel.
    ///
    /// **Rebuild simplifications**: the thrown-out driver always flees
    /// (the engine rolls 87.5% flee, 7.5% reclaim the car and 2.5% shoot
    /// the thief - `Ped::RobbedDriver_AI`); the thief drives like any
    /// other traffic car (the engine drives it aggressively,
    /// `bDriveAggressively`); and the thief does not abandon the car
    /// again after 600 ticks (`time_waited_in_car_31`).
    pub(in crate::renderer) fn steal_car(&mut self, map: &GmpMap, car_index: usize) {
        let Some(car) = self.parked_cars.get(car_index) else {
            return;
        };
        let (car_x, car_y, car_z, car_rotation, model, has_driver, was_parked, driver_gang) = (
            car.x,
            car.y,
            car.z,
            car.rotation,
            car.model,
            car.driver.is_some(),
            car.traffic.is_none(),
            // The driver of the car of a gang is a member of the gang
            // (`Car::AddGangDriver_4304A0`); he is thrown out as one.
            car.driver.as_ref().and_then(|driver| driver.gang.clone()),
        );
        // The driver is thrown out at the door of the car and runs away.
        if has_driver {
            let door = self
                .usable_car_door(map, car_index)
                .and_then(|door| self.car_door_position(car_index, door));
            let (px, py) = match door {
                Some((door_x, door_y)) => (door_x, door_y),
                None => {
                    let (sin, cos) = car_rotation.to_radians().sin_cos();
                    let distance = car.half_w.max(car.half_h) + PED_HALF_SIZE;
                    (car_x - cos * distance, car_y + sin * distance)
                }
            };
            self.spawn_robbed_driver(
                px,
                py,
                car_z,
                (car_rotation - 90.0).rem_euclid(360.0),
                (car_x, car_y),
                None,
                Some(car_index),
                driver_gang,
            );
        }
        // A parked car drives off with the thief at the wheel; the
        // physics is built by the traffic on the next tick.
        if was_parked {
            let direction = angle_face(car_rotation);
            let max_speed = self.model_physics.max_speed(model as u8).unwrap_or(0.25);
            let (_band, speed) = self.traffic_speed_of(max_speed);
            let car = &mut self.parked_cars[car_index];
            car.traffic = Some(TrafficState::new(direction, speed, 0.0));
            car.driver = Some(DriverPed::dummy_driver());
            car.engine_status = crate::cars::engine::EngineStatus::On;
        }
    }

    /// `Ped::HandleShootingAtCar_46FC90` (reG2 `Source/Ped.cpp:11804`):
    /// a shot at a stopped car with a dummy driver scares the driver out
    /// of it.  The driver gets out and runs from the shooter
    /// (`Ped::SpawnDriverRunAway`).
    ///
    /// **Rebuild simplifications**: the driver appears beside the car
    /// (the engine pulls them out through a door), and the car is left
    /// without a driver (its AI is cleared, so it stands where it was).
    pub(in crate::renderer) fn scare_driver_out_of_car(
        &mut self,
        car_index: usize,
        shooter: (f32, f32),
    ) {
        let (car_x, car_y, car_z, angle, half_w, half_h, driver_gang) = {
            let Some(car) = self.parked_cars.get(car_index) else {
                return;
            };
            // Only a car that drives by itself with a driver, standing
            // still, scares its driver (the engine tests the velocity
            // for exactly zero).
            if car.traffic.is_none() || car.driver.is_none() {
                return;
            }
            let stopped = car
                .physics
                .as_ref()
                .is_none_or(|physics| physics.speed() < 0.005);
            if !stopped || crate::cars::models::is_train_model(car.model) {
                return;
            }
            (
                car.x,
                car.y,
                car.z,
                car.rotation,
                car.half_w,
                car.half_h,
                // The driver of the car of a gang is a member of the gang
                // (`Car::AddGangDriver_4304A0`); he runs out as one.
                car.driver.as_ref().and_then(|driver| driver.gang.clone()),
            )
        };
        // The car is left behind: its driver is gone.
        if let Some(car) = self.parked_cars.get_mut(car_index) {
            car.traffic = None;
            car.driver = None;
        }
        // The driver stands beside the car and runs from the shooter.
        let (sin, cos) = angle.to_radians().sin_cos();
        let distance = half_w.max(half_h) + PED_HALF_SIZE;
        let px = car_x - cos * distance;
        let py = car_y + sin * distance;
        self.spawn_robbed_driver(
            px,
            py,
            car_z,
            (angle - 90.0).rem_euclid(360.0),
            (car_x, car_y),
            None,
            None,
            driver_gang,
        );
        // The scared driver runs from the shooter, not from the car.
        if let Some(ped) = self.peds.last_mut() {
            ped.flee_from = Some(shooter);
            ped.threat_flee = true;
        }
    }

    /// Spawn a script-created character (`SCRCMD_CHAR_DECSET_2D_3D` /
    /// `SCRCMD_CREATE_CHAR`): a `character_1` ped at the declaration,
    /// health 100, standing on foot (`objectives_enum::wait_on_foot_26`)
    /// under its script variable.  It is a dummy of the street with a
    /// huge stand timer for now - the objectives the script sets come
    /// with the char commands; it never despawns off screen.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn spawn_script_char(
        &mut self,
        var_index: usize,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        remap: i16,
        occupation: i16,
    ) {
        self.peds.push(Ped {
            x,
            y,
            z,
            angle,
            graphic: PED_GRAPHIC_CHARACTER,
            remap: remap as u8,
            kind: PedKind::Dummy,
            elvis_leader: false,
            health: 100,
            shock: 0,
            electrocuted: 0,
            shock_by_player: false,
            on_fire: false,
            bus_stop: None,
            train_station: None,
            guard_spot: None,
            crew_car: None,
            ambulance: None,
            steal_target: None,
            taxi_target: None,
            taxi_car: None,
            taxi_stopped: 0,
            mug_count: 0,
            dead_timer: 0,
            corpse: None,
            knockdown: None,
            shoved: None,
            falling: None,
            jump: None,
            anim: FrameAnim::new(),
            state: 7,
            timer: 1_000_000,
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 0,
            flee_from: None,
            flee_always: false,
            hit_by_player: false,
            blame: None,
            blame_ticks: 0,
            stolen_car: None,
            threat_flee: false,
            fight_back: false,
            fight_back_unseen: 0,
            voice_event: 0,
            voice_stamp: 0,
            gang: None,
            weapon: None,
            fire_timer: 0,
            var_index,
            occupation,
            objective: None,
            objective_status: 0,
            threat_reaction: 0,
            threat_search: 0,
            in_car_var: None,
            group: 0,
            group_leader: false,
            patrol: Vec::new(),
            patrol_index: 0,
            drive_aggressive: false,
            run_speed: 0.8,
            follow_car: None,
            spotted_player: false,
            gang_car_model: 0,
        });
    }

    /// `Ped::SpawnPedGroupFollowers` (`Ped.cpp:11000`): spawn `count` peds
    /// around the leader of the group at `leader_index` - the same graphic,
    /// remap, kind and occupation, a sixth of a tile apart on x and y each
    /// (`kFpOneSixth * i`) - as the members of the group `group`.  The
    /// engine caps a group at nine members and at the ped pool.
    pub(super) fn spawn_group_followers(&mut self, leader_index: usize, count: usize, group: u32) {
        let Some((x, y, z, graphic, remap, kind, occupation)) =
            self.peds.get(leader_index).map(|ped| {
                (
                    ped.x,
                    ped.y,
                    ped.z,
                    ped.graphic,
                    ped.remap,
                    ped.kind,
                    ped.occupation,
                )
            })
        else {
            return;
        };
        for i in 0..count.min(9) {
            if self.peds.len() >= MAX_DUMMY_CHARS {
                break;
            }
            let offset = (i as f32) / 6.0;
            self.peds.push(Ped {
                x: x + offset,
                y: y + offset,
                z,
                angle: 0.0,
                graphic,
                remap,
                kind,
                elvis_leader: false,
                health: 100,
                shock: 0,
                electrocuted: 0,
                shock_by_player: false,
                on_fire: false,
                bus_stop: None,
                train_station: None,
                guard_spot: None,
                crew_car: None,
                ambulance: None,
                steal_target: None,
                taxi_target: None,
                taxi_car: None,
                taxi_stopped: 0,
                mug_count: 0,
                dead_timer: 0,
                corpse: None,
                knockdown: None,
                shoved: None,
                falling: None,
                jump: None,
                anim: FrameAnim::new(),
                state: 7,
                timer: 1_000_000,
                jitter: 0.0,
                repulsion: 0,
                repulsion_angle: 0.0,
                offscreen: 0,
                flee_from: None,
                flee_always: false,
                hit_by_player: false,
                blame: None,
                blame_ticks: 0,
                stolen_car: None,
                threat_flee: false,
                fight_back: false,
                fight_back_unseen: 0,
                voice_event: 0,
                voice_stamp: 0,
                gang: None,
                weapon: None,
                fire_timer: 0,
                var_index: usize::MAX,
                occupation,
                objective: None,
                objective_status: 0,
                threat_reaction: 0,
                threat_search: 0,
                in_car_var: None,
                group,
                group_leader: false,
                patrol: Vec::new(),
                patrol_index: 0,
                drive_aggressive: false,
                run_speed: 0.8,
                follow_car: None,
                spotted_player: false,
                gang_car_model: 0,
            });
        }
    }

    /// `SpawnPedChainGroupAt_46DB90`: spawn an elvis chain — a leader snapped
    /// to the tile centre followed by `ELVIS_FOLLOWERS` elvises trailing
    /// north-west at `0.1 * (i + 1)` tiles each.
    pub(super) fn spawn_elvis_chain(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        graphic: u16,
        remap: u8,
    ) {
        let lx = x.floor() + 0.5;
        let ly = y.floor() + 0.5;
        self.peds.push(Ped {
            x: lx,
            y: ly,
            z,
            angle,
            graphic,
            remap,
            kind: PedKind::Elvis,
            elvis_leader: true,
            health: 100,
            shock: 0,
            electrocuted: 0,
            shock_by_player: false,
            on_fire: false,
            bus_stop: None,
            train_station: None,
            guard_spot: None,
            crew_car: None,
            ambulance: None,
            steal_target: None,
            taxi_target: None,
            taxi_car: None,
            taxi_stopped: 0,
            mug_count: 0,
            dead_timer: 0,
            corpse: None,
            knockdown: None,
            shoved: None,
            falling: None,
            jump: None,
            anim: FrameAnim::new(),
            state: 1,
            timer: self.ped_rng.int(400),
            jitter: 0.0,
            repulsion: 0,
            repulsion_angle: 0.0,
            offscreen: 1,
            flee_from: None,
            flee_always: false,
            hit_by_player: false,
            blame: None,
            blame_ticks: 0,
            stolen_car: None,
            threat_flee: false,
            fight_back: false,
            fight_back_unseen: 0,
            voice_event: 0,
            voice_stamp: 0,
            gang: None,
            weapon: None,
            fire_timer: 0,
            var_index: usize::MAX,
            occupation: 0,
            objective: None,
            objective_status: 0,
            threat_reaction: 0,
            threat_search: 0,
            in_car_var: None,
            group: 0,
            group_leader: false,
            patrol: Vec::new(),
            patrol_index: 0,
            drive_aggressive: false,
            run_speed: 0.8,
            follow_car: None,
            spotted_player: false,
            gang_car_model: 0,
        });
        for i in 0..ELVIS_FOLLOWERS {
            self.peds.push(Ped {
                x: lx - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0),
                y: ly - ELVIS_FOLLOW_OFFSET * (i as f32 + 1.0),
                z,
                angle,
                graphic,
                remap,
                kind: PedKind::Elvis,
                elvis_leader: false,
                health: 100,
                shock: 0,
                electrocuted: 0,
                shock_by_player: false,
                on_fire: false,
                bus_stop: None,
                train_station: None,
                guard_spot: None,
                crew_car: None,
                ambulance: None,
                steal_target: None,
                taxi_target: None,
                taxi_car: None,
                taxi_stopped: 0,
                mug_count: 0,
                dead_timer: 0,
                corpse: None,
                knockdown: None,
                shoved: None,
                falling: None,
                jump: None,
                anim: FrameAnim::new(),
                state: 1,
                // The timer is out: the follower aims at the ped ahead
                // of him on the first tick.
                timer: 0,
                jitter: 0.0,
                repulsion: 0,
                repulsion_angle: 0.0,
                offscreen: 1,
                flee_from: None,
                flee_always: false,
                hit_by_player: false,
                blame: None,
                blame_ticks: 0,
                stolen_car: None,
                threat_flee: false,
                fight_back: false,
                fight_back_unseen: 0,
                voice_event: 0,
                voice_stamp: 0,
                gang: None,
                weapon: None,
                fire_timer: 0,
                var_index: usize::MAX,
                occupation: 0,
                objective: None,
                objective_status: 0,
                threat_reaction: 0,
                threat_search: 0,
                in_car_var: None,
                group: 0,
                group_leader: false,
                patrol: Vec::new(),
                patrol_index: 0,
                drive_aggressive: false,
                run_speed: 0.8,
                follow_car: None,
                spotted_player: false,
                gang_car_model: 0,
            });
        }
    }

    /// Pick the kind of pedestrian from the zone's per-mille ratios.
    ///
    /// `SpawnPedestrianAt_46E380` rolls one value in 0..1000 and compares it
    /// with the ratios of the zone the ped appears in
    /// (`Map_0x370::GetZoneInfoAt_4DF830`).  The share of the gang only
    /// makes a gang member when the tile stands in a gang zone
    /// (`GetZoneAtPosOfType(..., gmp_zone_type::Gang_14)`); everywhere else it
    /// is the ordinary dummy.
    pub(super) fn choose_ped_kind(&mut self, map: &GmpMap, x: f32, y: f32) -> PedKind {
        // `PedManager::mMakeAllMuggers` (`MAKE_MUGGERS`): half of the
        // spawned peds become muggers whatever the zone's ratios say
        // (`Char_Pool.cpp:458`, `!gRng.get_int(2)`).  The engine turns the
        // ped over after the one-alive check, so the cap does not apply -
        // the spawn rule below lifts it for these muggers.
        if self.make_all_muggers && self.ped_rng.int(2) == 0 {
            return PedKind::Mugger;
        }
        let zone = map.zone_info_at(x.floor() as i32, y.floor() as i32);
        let rng_val = self.ped_rng.int(1000) as i32;
        let mugger = zone.mugger_ratio.max(0) as i32;
        let car_thief = zone.car_thief_ratio.max(0) as i32;
        let elvis = zone.elvis_ratio.max(0) as i32;
        let gang = zone.gang_char_ratio.max(0) as i32;
        let cop = zone.police_ped_ratio.max(0) as i32;
        if rng_val < mugger {
            PedKind::Mugger
        } else if rng_val < mugger + car_thief {
            PedKind::CarThief
        } else if rng_val < mugger + car_thief + elvis {
            // `SpawnPedestrianAt_46E380`: 1 in 50 chance of elvis
            // (`rng(50) == 25`), otherwise an ordinary dummy.
            if self.ped_rng.int(ELVIS_CHAIN_CHANCE_DEN) == ELVIS_CHAIN_CHANCE_NUM {
                PedKind::Elvis
            } else {
                PedKind::Dummy
            }
        } else if rng_val < mugger + car_thief + elvis + gang {
            // The zone of the tile names the gang; a tile outside every
            // gang zone gives the ordinary dummy.
            if self
                .gang_at(map, x.floor() as i32, y.floor() as i32)
                .is_some()
            {
                PedKind::Gang
            } else {
                PedKind::Dummy
            }
        } else if rng_val < mugger + car_thief + elvis + gang + cop {
            PedKind::Cop
        } else {
            PedKind::Dummy
        }
    }

    /// Decode a ped sprite set once per `(graphic, remap)`.
    pub(super) fn ensure_ped_sprites(&mut self, graphic: u16, remap: u8) {
        if self.ped_sprites.contains_key(&(graphic, remap)) {
            return;
        }
        let set = PedSpriteSet::load(&self.sty_file, &self.pal_data, graphic, remap);
        self.ped_sprites.insert((graphic, remap), set);
    }

    /// Upload the textures of the pedestrian sprite sets the level can spawn.
    ///
    /// A pedestrian's sprite set is decoded when the first ped of its
    /// `(graphic, remap)` combination spawns, and its frame textures used to
    /// be uploaded when that ped was first drawn - which made the frame time
    /// spike and the ped pop in.  Uploading them here, for every combination
    /// the level's gangs, the special peds and the random civilian remaps can
    /// produce, keeps the render loop from doing it.
    ///
    /// The combination a ped gets is the one of `Ped::SpawnPedestrianAt_46E380`
    /// (`spawn_pedestrian`): the gangs wear the remap of their gang with the
    /// character art, the special peds and the emergency crews have fixed
    /// combinations, and an ordinary civilian wears one of the dummy colours
    /// `18..=21` or the dummy shirts `31..=51`.
    pub(in crate::renderer) fn prepare_ped_textures(&mut self, ctx: &egui::Context) {
        // The combinations of the gangs of the level; collected first so the
        // borrow of `self.gangs` ends before the sprite sets are uploaded.
        let mut combos: Vec<(u16, u8)> = self
            .gangs
            .all()
            .iter()
            .map(|gang| (PED_GRAPHIC_CHARACTER, gang.remap))
            .collect();

        // The special peds, the emergency crews and the cheat looks.
        combos.push((PED_GRAPHIC_CIVILIAN, PED_REMAP_MUGGER));
        combos.push((PED_GRAPHIC_CIVILIAN, PED_REMAP_CAR_THIEF));
        combos.push((PED_GRAPHIC_CIVILIAN, PED_REMAP_FIREMAN));
        combos.push((PED_GRAPHIC_CIVILIAN, PED_REMAP_MEDIC));
        combos.push((PED_GRAPHIC_CHARACTER, PED_REMAP_ELVIS));
        combos.push((PED_GRAPHIC_CHARACTER, PED_REMAP_ZAIBATSU));
        combos.push((PED_GRAPHIC_CHARACTER, PED_REMAP_RED_HEAD_REDNECK));
        combos.push((PED_GRAPHIC_CHARACTER, PED_REMAP_BLOND_HEAD_REDNECK));
        combos.push((PED_GRAPHIC_COP, 0));
        combos.push((PED_GRAPHIC_COP, PED_REMAP_ARMY));
        for look in [DummyLook::Mugger, DummyLook::Naked, DummyLook::Elvis] {
            combos.push(look.sprite());
        }

        // The random civilian remaps: the dummy colours of the run-aways and
        // the dummy shirts (`SpawnPedestrianAt_46E380`).
        for remap in PED_REMAP_RUNAWAY {
            combos.push((PED_GRAPHIC_CIVILIAN, remap));
        }
        for remap in 31..=51u8 {
            combos.push((PED_GRAPHIC_CIVILIAN, remap));
        }

        // Decode and upload every combination once.
        combos.sort_unstable();
        combos.dedup();
        for (graphic, remap) in combos {
            self.ensure_ped_sprites(graphic, remap);
            if let Some(set) = self.ped_sprites.get_mut(&(graphic, remap)) {
                set.prepare_textures(ctx);
            }
        }
    }

    /// The sprite the ped is shown with right now.
    ///
    /// The bullets test their path against this sprite, so the collision
    /// and the drawing always use the same picture.
    pub(super) fn ped_sprite(&self, ped: &Ped) -> Option<&StySprite> {
        let set = self.ped_sprites.get(&(ped.graphic, ped.remap))?;
        set.frame(ped).map(|frame| &frame.sprite)
    }

    /// Draw the pedestrians of block layer `layer`.
    ///
    /// A ped is a flat top-down sprite like the player's, rotated by its
    /// facing and drawn at `RoundZToLayer(z)`.  The frames come from the
    /// shared sprite set of its graphic and remap, so a whole crowd shares
    /// one texture per frame.
    pub(super) fn render_peds(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.peds.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        for index in 0..self.peds.len() {
            let (px, py, pz, on_fire, graphic, remap) = {
                let ped = &self.peds[index];
                // A ped sitting in a car (`CHAR_INTO_CAR`) is inside it,
                // not drawn standing where the car stands - a taxi
                // customer riding in a taxi is inside it the same way.
                if ped.in_car_var.is_some() || ped.taxi_car.is_some() {
                    continue;
                }
                (
                    ped.x,
                    ped.y,
                    ped.z,
                    ped.on_fire && ped.dead_timer == 0,
                    ped.graphic,
                    ped.remap,
                )
            };
            if sprite_layer(gmp_map, px, py, pz) != layer {
                continue;
            }
            // The fire of a ped that burns is drawn over its picture
            // (`Char::DrawFlamesAndStartScreamTimer_545430`).
            if on_fire {
                self.draw_ped_fire_at(ui, px, py, pz + 0.3);
            }
            let Some(set) = self.ped_sprites.get_mut(&(graphic, remap)) else {
                continue;
            };
            let Some(frame) = set.frame_mut(&self.peds[index]) else {
                continue;
            };
            let width = frame.sprite.width as usize;
            let height = frame.sprite.height as usize;
            if width == 0 || height == 0 {
                continue;
            }
            if frame.texture.is_none() {
                let image =
                    egui::ColorImage::from_rgba_unmultiplied([width, height], &frame.sprite.pixels);
                frame.texture = Some(ui.ctx().load_texture(
                    "ped_sprite",
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = frame.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            let angle = self.peds[index].angle;
            let z = (pz * 64.0).round() / 64.0;
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &frame.sprite,
                px,
                py,
                z,
                angle,
                1.0,
            );
        }
    }
}
