//! The GTA2 script virtual machine.
//!
//! The level script and the mission scripts are programs of the engine's
//! script VM (`ScriptThread`, `ScriptManager` in reG2).  This module is the
//! VM: it walks the command graph of a [`crate::scr::ScrFile`], runs the
//! level thread from `LEVELSTART`, and keeps the mission state the scripts
//! bind (the mission flag, the passed flags, the totals).
//!
//! # The program image
//!
//! The VM owns a copy of the script image: the 6000 base pointers and the
//! 64 KiB of command data (`ScriptManager::mBasePointers`/`mScriptData`,
//! `ScriptManager.hpp:741-742`).  The data is **mutable**: a counter *is*
//! the `s32` at offset `0x8` of its command entry (`SCR_POINTER::mCounter`,
//! `ScriptThread.hpp:137-159`) - there is no separate variable table - and
//! the mission flags are `s32` aliases into the same data (kept here as
//! byte offsets).
//!
//! # Control flow is pre-lowered
//!
//! The SCR compiler lowers the structured control flow into the command
//! graph, so the VM only needs three transfer primitives:
//!
//! * `Next` follows the command's `mCmdNext` (`0xFFFF` ends the thread);
//! * `IF_JUMP` (98) is the only runtime branch - it jumps to its
//!   `else_endif_pointer` when the condition register matches its `is_or`
//!   flag (`ScriptThread.cpp:1795-1812`);
//! * `GOSUB` (78) / `RETURN` (68) push and pop a frame on the thread's
//!   Gosub stack.
//!
//! `IF` (74), `THEN` (75), `ELSE` (76), `WHILE` (69), `WHILE_EXEC` (70),
//! `GOTO` (77), `FUNCTION` (67), `AND` (72), `OR` (73) and the rest are
//! **not executed** - the engine steps over them with its `default: Next`
//! (`ScriptThread.cpp:7663`), and they exist for the decompiler only.  A
//! loop closes with a back-link in `mCmdNext`; a `WHILE_EXEC` block runs in
//! one frame because its commands carry `mReturnValue == 1` (the
//! `PoolUpdate` chain, `ScriptThread.cpp:7700-7719`).
//!
//! # Scope of this phase
//!
//! Phase 1 of the mission plan (`docs/missions-plan.md`): the VM core -
//! the thread pool, the stepping, the control flow and the variable core,
//! and the mission binding of the declaration pass.  The world-creation
//! opcodes (`CREATE_CHAR`, `CREATE_CAR`, `CREATE_OBJ`, ...) are skipped
//! with `default: Next`: the rebuild spawns the level's entities from the
//! declaration data (`gameplay.rs`), and the mission cleanup list comes
//! with the missions (Phase 3).  The VM is not ticked by the live game
//! yet - that is Phase 2 (phones and mission dispatch).

use crate::scr::{MissionScript, ScrFile, ScrStringEntry, MISSION_POINTERS};
use std::collections::{HashMap, HashSet};

/// The number of base pointers of the program image.
const BASE_POINTERS: usize = 6000;
/// `mNextCmd == 0xFFFF` ends a thread (`ScriptThread.hpp:1160`).
const THREAD_DONE: u16 = 0xFFFF;
/// The thread pool holds at most 8 threads (`Pool<ScriptThread, 8>`).
const MAX_THREADS: usize = 8;

/// `SCRCMD_LEVELSTART`.
const LEVELSTART: u16 = 59;
/// `SCRCMD_LEVELEND`.
const LEVELEND: u16 = 60;
/// `SCRCMD_CREATE_THREAD`.
const CREATE_THREAD: u16 = 61;
/// `SCRCMD_STOP_THREAD`.
const STOP_THREAD: u16 = 62;
/// `SCRCMD_START_EXEC`.
const START_EXEC: u16 = 63;
/// `SCRCMD_STOP_EXEC`.
const STOP_EXEC: u16 = 64;
/// `SCRCMD_RETURN` / `SCRCMD_MISSIONEND`.
const RETURN: u16 = 68;
const MISSIONEND: u16 = 273;
/// `SCRCMD_IF_JUMP`.
const IF_JUMP: u16 = 98;
/// `SCRCMD_NOT`.
const NOT: u16 = 71;
/// `SCRCMD_GOSUB`.
const GOSUB: u16 = 78;
/// `SCRCMD_DISPLAY_MESSAGE` - the message overlay.
const DISPLAY_MESSAGE: u16 = 117;
/// `SCRCMD_DISPLAY_BRIEF` - a brief at the normal priority.
const DISPLAY_BRIEF: u16 = 118;
/// `SCRCMD_DISPLAY_TIMER` - create a pager timer of the seconds at 0xA.
const DISPLAY_TIMER: u16 = 119;
/// `SCRCMD_CLEAR_TIMERS` - clear the pager the timer variable at 0x8 names.
const CLEAR_TIMERS: u16 = 120;
/// `SCRCMD_TIMER_DECLARE` - a timer variable declaration (no engine
/// handler: the engine steps over it, its slot starts at -1).
const TIMER_DECLARE: u16 = 233;
/// `SCRCMD_ONSCREEN_COUNTER_DEC` - an onscreen-counter variable
/// declaration (no engine handler, like `TIMER_DECLARE`).
const ONSCREEN_COUNTER_DEC: u16 = 413;
/// `SCRCMD_ADD_ONSCREEN_COUNTER` - bind a script counter to a pager.
const ADD_ONSCREEN_COUNTER: u16 = 414;
/// `SCRCMD_CLEAR_COUNTER` - remove the counter of a pager.
const CLEAR_COUNTER: u16 = 415;
/// `SCRCMD_CLEAR_CLOCK_ONLY` - remove only the timer of a pager.
const CLEAR_CLOCK_ONLY: u16 = 416;
/// `SCRCMD_ADD_TIME` - add seconds to a pager's timer.
const ADD_TIME: u16 = 433;
/// `SCRCMD_START_BASIC_KF` - start a kill frenzy (the template's head).
const START_BASIC_KF: u16 = 422;
/// `SCRCMD_DO_BASIC_KF` - run a kill frenzy until its bonus resolves.
const DO_BASIC_KF: u16 = 423;
/// `SCRCMD_NO_CHARS_OFF_BUS` - stop the bus passengers getting off.
const NO_CHARS_OFF_BUS: u16 = 370;
/// `SCRCMD_SET_ENTER_STATUS` - enable/disable entering vehicles.
const SET_ENTER_STATUS: u16 = 400;
/// `SCRCMD_SET_ALL_CONTROLS` - enable/disable all player controls.
const SET_ALL_CONTROLS: u16 = 407;
/// `SCRCMD_MAKE_CAR_DUMMY` - give a car a driver and AI control.
const MAKE_CAR_DUMMY: u16 = 100;
/// `SCRCMD_SETUP_MODEL_CHECK` - name the car model whose destruction
/// `MODEL_CHECK` watches (the model id at 0x8).
const SETUP_MODEL_CHECK: u16 = 299;
/// `SCRCMD_MODEL_CHECK` - true when a car of the named model blew up.
const MODEL_CHECK: u16 = 300;
/// `SCRCMD_PUT_CAR_ON_TRAILER` - attach a car's sprite on a trailer.
const PUT_CAR_ON_TRAILER: u16 = 316;
/// `SCRCMD_IS_TRAILER_ATT` - a car is a trailer part, or pulls the
/// trailer the second variable names.
const IS_TRAILER_ATT: u16 = 246;
/// `SCRCMD_LAUNCH_MISSION`.
const LAUNCH_MISSION: u16 = 274;
/// `SCRCMD_DISPLAY_BRIEF_NOW` - a brief at the now priority.
const DISPLAY_BRIEF_NOW: u16 = 279;
/// `SCRCMD_DISPLAY_BRIEF_SOON` - a brief at the soon priority.
const DISPLAY_BRIEF_SOON: u16 = 321;
/// `SCRCMD_PHONE_TEMPLATE` - "call the gang's phone booth".
const PHONE_TEMPLATE: u16 = 263;
/// `SCRCMD_DO_EASY_PHONE` - the simplified phone template.
const DO_EASY_PHONE: u16 = 329;
/// `SCRCMD_THREAD_DECLARE4` - the phone thread trigger.
const THREAD_DECLARE4: u16 = 213;
/// `SCRCMD_ENABLE_THREAD` - arm the thread trigger at the variable.
const ENABLE_THREAD: u16 = 215;
/// `SCRCMD_DISABLE_THREAD` - disarm the thread trigger at the variable.
const DISABLE_THREAD: u16 = 216;
/// `SCRCMD_ANSWER_PHONE`.
const ANSWER_PHONE: u16 = 168;
/// `SCRCMD_CHECK_PHONE`.
const CHECK_PHONE: u16 = 227;
/// `SCRCMD_CHECK_PHONETIMER`.
const CHECK_PHONETIMER: u16 = 228;
/// `SCRCMD_STOP_PHONE_RING`.
const STOP_PHONE_RING: u16 = 229;
/// `SCRCMD_SET_PHONE_DEAD`.
const SET_PHONE_DEAD: u16 = 245;
/// `SCRCMD_STORE_CAR_INFO`.
const STORE_CAR_INFO: u16 = 128;
/// `SCRCMD_CHAR_INVINCIBLE` (shares `SCRCMD_SET_CHAR_FLAGS` with 384/385/432).
const CHAR_INVINCIBLE: u16 = 363;
const SET_STAY_IN_CAR: u16 = 384;
const SET_USE_CAR_WEAPON: u16 = 385;
/// `SCRCMD_FINISH_MISSION`.
const FINISH_MISSION: u16 = 391;
/// `SCRCMD_DEATH_ARR_STATE`.
const DEATH_ARR_STATE: u16 = 432;
/// `SCRCMD_CHECK_DEATH_ARR`.
const CHECK_DEATH_ARR: u16 = 443;
/// `SCRCMD_FORCE_CLEANUP`.
const FORCE_CLEANUP: u16 = 444;
/// `SCRCMD_POINT_ARROW_AT` - aim the arrow at an entity.
const POINT_ARROW_AT: u16 = 113;
/// `SCRCMD_POINT_ARROW_3D` - aim the arrow at fixed coordinates.
const POINT_ARROW_3D: u16 = 114;
/// `SCRCMD_ARROW_COLOUR`.
const ARROW_COLOUR: u16 = 115;
/// `SCRCMD_REMOVE_ARROW`.
const REMOVE_ARROW: u16 = 116;
/// `SCRCMD_LEVEL_END_ARROW1` (POINT_ARROW_AT with the colour forced to 5).
const LEVEL_END_ARROW1: u16 = 440;
/// `SCRCMD_LEVEL_END_ARROW2` (POINT_ARROW_3D with the colour forced to 5).
const LEVEL_END_ARROW2: u16 = 441;
/// `SCRCMD_CREATE_CHAR_2D` / `SCRCMD_CREATE_CHAR_3D`.
const CREATE_CHAR_2D: u16 = 41;
const CREATE_CHAR_3D: u16 = 42;
/// `SCRCMD_CREATE_CAR_2D` .. `SCRCMD_CREATE_CAR_3D_STR`, and the gang
/// cars `SCRCMD_CREATE_GANG_CAR1` .. `_4` (394-397), which the engine
/// dispatches to the same `SCRCMD_CREATE_CAR` handler.
const CREATE_CAR: [u16; 8] = [43, 44, 45, 46, 394, 395, 396, 397];
/// `SCRCMD_CREATE_OBJ_2D` .. `SCRCMD_CREATE_OBJ_2D_STR`.
const CREATE_OBJ: [u16; 6] = [47, 48, 49, 50, 51, 52];
/// `SCRCMD_IS_CHAR_IN_CAR`.
const IS_CHAR_IN_CAR: u16 = 121;
/// `SCRCMD_IS_CHAR_IN_MODEL`.
const IS_CHAR_IN_MODEL: u16 = 122;
/// `SCRCMD_IS_CHAR_IN_ANY_CAR`.
const IS_CHAR_IN_ANY_CAR: u16 = 123;
/// `SCRCMD_HAS_CHAR_DIED`.
const HAS_CHAR_DIED: u16 = 127;
/// `SCRCMD_SET_CHAR_OBJ1` / `SCRCMD_SET_CHAR_OBJ2` / `SCRCMD_SET_CHAR_OBJ3`.
const SET_CHAR_OBJ1: u16 = 131;
const SET_CHAR_OBJ2: u16 = 132;
const SET_CHAR_OBJ3: u16 = 133;
/// `SCRCMD_IS_CHAR_OBJ_PASS`.
const IS_CHAR_OBJ_PASS: u16 = 134;
/// `SCRCMD_IS_CAR_WRECKED`.
const IS_CAR_WRECKED: u16 = 154;
/// `SCRCMD_CLEAR_BRIEFS`.
const CLEAR_BRIEFS: u16 = 317;
/// `SCRCMD_CHAR_INTO_CAR`.
const CHAR_INTO_CAR: u16 = 330;
/// `SCRCMD_ADD_SCORE1` - add a score immediate to the player.
const ADD_SCORE1: u16 = 141;
/// `SCRCMD_ADD_SCORE2` - add a counter's value as score.
const ADD_SCORE2: u16 = 342;
/// `SCRCMD_CLEAR_WANTED_LEVEL`.
const CLEAR_WANTED_LEVEL: u16 = 163;
/// `SCRCMD_SET_CHAR_RESPECT` - set a gang's respect outright.
const SET_CHAR_RESPECT: u16 = 225;
/// `SCRCMD_CHANGE_RESPECT` - move a gang's respect by a signed amount.
const CHANGE_RESPECT: u16 = 262;
/// `SCRCMD_CHANGE_GANG_RESP` - move a gang's respect by a byte amount.
const CHANGE_GANG_RESP: u16 = 393;
/// `SCRCMD_SET_THREAT_SEARCH` / `SCRCMD_SET_THREAT_REACT`.
const SET_THREAT_SEARCH: u16 = 151;
const SET_THREAT_REACT: u16 = 152;
/// `SCRCMD_CHAR_DO_NOTHING`.
const CHAR_DO_NOTHING: u16 = 360;
/// `SCRCMD_ADD_CHAR_TO_GANG` - the character joins the named gang.
const ADD_CHAR_TO_GANG: u16 = 258;
/// `SCRCMD_ADD_GROUP` - spawn followers around a character.
const ADD_GROUP: u16 = 153;
/// `SCRCMD_ADD_CHAR_TO_GROUP` - a character joins a group.
const ADD_CHAR_TO_GROUP: u16 = 235;
/// `SCRCMD_IS_GROUP_IN_CAR` - every member of a group sits in a car.
const IS_GROUP_IN_CAR: u16 = 254;
/// `SCRCMD_MAKE_LEADER` - a character leads the group of another.
const MAKE_LEADER: u16 = 259;
/// `SCRCMD_SET_GROUP_TYPE` - the formation type of a group.
const SET_GROUP_TYPE: u16 = 359;
/// `SCRCMD_DESTROY_GROUP` - the group of a character is destroyed.
const DESTROY_GROUP: u16 = 419;
/// `SCRCMD_CHECK_NUM_ALIVE` - a group has at least so many living members.
const CHECK_NUM_ALIVE: u16 = 234;
/// `SCRCMD_ADD_PATROL_POINT` - a waypoint of a character's patrol route.
const ADD_PATROL_POINT: u16 = 205;
/// `SCRCMD_SET_CHAR_SHOOT` - shares the threat handler, which has no case
/// for it: the engine steps over it (an explicit no-op keeps it out of the
/// opcode-gap report).
const SET_CHAR_SHOOT: u16 = 238;
/// `SCRCMD_CHAR_DRIVE_AGGR` - the character drives its car aggressively.
const CHAR_DRIVE_AGGR: u16 = 306;
/// `SCRCMD_CHAR_DRIVE_SPEED` - the character's run speed.
const CHAR_DRIVE_SPEED: u16 = 307;
/// `SCRCMD_SET_CHAR_OBJ_FOLLOW` - follow a car on foot with an offset.
const SET_CHAR_OBJ_FOLLOW: u16 = 315;
/// `SCRCMD_SET_CHAR_OCCUPATION` - the character's occupation.
const SET_CHAR_OCCUPATION: u16 = 410;
/// `SCRCMD_SPOTTED_PLAYER` - the character has spotted the player.
const SPOTTED_PLAYER: u16 = 251;
/// `SCRCMD_LOC_SECOND_CHAR` - the first character stands in the rectangle
/// around the second.
const LOC_SECOND_CHAR: u16 = 367;
/// `SCRCMD_LOC_SEC_CHAR_CAR` - the first character sits in a car inside
/// the rectangle around the second.
const LOC_SEC_CHAR_CAR: u16 = 381;
/// `SCRCMD_LOC_SEC_CHAR_ANY` - the first character stands inside the
/// rectangle around the second, however it stands.
const LOC_SEC_CHAR_ANY: u16 = 382;
/// `SCRCMD_GET_CAR_FROM_CRANE` - takes the car on the crane's hook.
const GET_CAR_FROM_CRANE: u16 = 188;
/// `SCRCMD_ENABLE_CRANE` / `SCRCMD_DISABLE_CRANE` - the crane of the
/// declaration starts/stops working.
const ENABLE_CRANE: u16 = 248;
const DISABLE_CRANE: u16 = 249;
/// `SCRCMD_CREATE_SOUND` - creates a sound object at runtime (the
/// `SOUND_DECSET` handler).
const CREATE_SOUND: u16 = 328;
/// `SCRCMD_SET_FAV_CAR` - the car model a gang member favours.
const SET_FAV_CAR: u16 = 408;
/// `SCRCMD_SET_AMBIENT` - the ambient light level of the level.
const SET_AMBIENT: u16 = 226;
/// `SCRCMD_MAKE_MUGGERS` - half of the spawned peds become muggers.
const MAKE_MUGGERS: u16 = 365;
/// `SCRCMD_CHANGE_POLICE` - the maximum wanted stars the police answer to.
const CHANGE_POLICE: u16 = 418;
/// `SCRCMD_DELETE_ITEM` - the entity at the variable is deallocated.
const DELETE_ITEM: u16 = 140;
/// `SCRCMD_GIVE_WEAPON1` - give a weapon (full ammo) to a char or car.
const GIVE_WEAPON1: u16 = 138;
/// `SCRCMD_GIVE_WEAPON2` - give a weapon with an ammo count.
const GIVE_WEAPON2: u16 = 266;
/// `SCRCMD_CAR_IN_AREA` - the car stands in the command's rectangle.
const CAR_IN_AREA: u16 = 270;
/// `SCRCMD_LOCATE_CHAR_ANY` / `_ONFOOT` / `_BY_CAR` - the character
/// stands in the command's rectangle (on foot / by car for the latter
/// two).
const LOCATE_CHAR_ANY: u16 = 145;
const LOCATE_CHAR_ONFOOT: u16 = 146;
const LOCATE_CHAR_BY_CAR: u16 = 147;
/// `SCRCMD_CHECK_OBJ_MODEL` - the object at the variable has the model.
const CHECK_OBJ_MODEL: u16 = 362;
/// `SCRCMD_CHECK_SCORE` - the player's score is over the target.
const CHECK_SCORE: u16 = 194;
/// `SCRCMD_IS_CHAR_IN_GANG` - the character stands in the named gang's
/// zone.
const IS_CHAR_IN_GANG: u16 = 232;
/// `SCRCMD_IS_CHAR_IN_ZONE` - the character stands in the named
/// navigation zone.
const IS_CHAR_IN_ZONE: u16 = 242;
/// `SCRCMD_IS_ITEM_ONSCREEN` - the item is in a player's view.
const IS_ITEM_ONSCREEN: u16 = 160;
/// `SCRCMD_ONSCREEN_ACCURACY` - the item is in a player's view (the same
/// `IsOnScreen` handler with the other accuracy flag).
const ONSCREEN_ACCURACY: u16 = 356;
/// `SCRCMD_DELAY_HERE` - wait here for the operand ticks.
const DELAY_HERE: u16 = 161;
/// `SCRCMD_DELAY` - wait, reporting true while the delay runs.
const DELAY: u16 = 162;
/// `SCRCMD_CHECK_RESPECT_GREATER` - the player's respect for a gang is
/// over the target.
const CHECK_RESPECT_GREATER: u16 = 198;
/// `SCRCMD_CHECK_RESPECT_LESS` - the player's respect for a gang is under
/// the target.
const CHECK_RESPECT_LESS: u16 = 199;
/// `SCRCMD_CHECK_RESPECT_IS` - the player's respect for a gang equals the
/// target.
const CHECK_RESPECT_IS: u16 = 231;
/// `SCRCMD_IS_CHAR_STUNNED` - the character is lying down or nearly dead.
const IS_CHAR_STUNNED: u16 = 125;
/// `SCRCMD_CHAR_ARRESTED` - the character is busted/arrested.  The engine
/// reads `mBf21C.bBusted`; the rebuild has no separate arrest state for
/// script peds, so it is mapped to the char being dead (incapacitated).
const IS_CHAR_ARRESTED: u16 = 355;
/// `SCRCMD_IS_CHAR_HORN` - the character's car horn is sounding.
const IS_CHAR_HORN: u16 = 243;
/// `SCRCMD_ADD_MULTIPLIER` - add to the player's score multiplier.
const ADD_MULTIPLIER: u16 = 282;
/// `SCRCMD_START_BONUS1`/`2`/`3`/`4` - allocate a bonus rule for the
/// player's bonus tracker.
const START_BONUS1: u16 = 288;
const START_BONUS2: u16 = 289;
const START_BONUS3: u16 = 290;
const START_BONUS4: u16 = 291;
/// `SCRCMD_CHECK_BONUS1`/`2`/`3` - read a bonus rule's result.
const CHECK_BONUS1: u16 = 292;
const CHECK_BONUS2: u16 = 293;
const CHECK_BONUS3: u16 = 294;
/// `SCRCMD_SET_NO_COLLIDE` / `SCRCMD_CLEAR_NO_COLLIDE` - set/clear the
/// car's no-collision-damage flag.
const SET_NO_COLLIDE: u16 = 173;
const CLEAR_NO_COLLIDE: u16 = 174;
/// `SCRCMD_SET_MODEL_WANTED` - the wanted car model (`none` for -1).
const SET_MODEL_WANTED: u16 = 442;
/// `SCRCMD_SET_CAR_DENSITY` - a zone's car density.
const SET_CAR_DENSITY: u16 = 103;
/// `SCRCMD_SET_GOOD_CAR` - a zone's good car ratio.
const SET_GOOD_CAR: u16 = 104;
/// `SCRCMD_SET_BAD_CAR` - a zone's bad car ratio.
const SET_BAD_CAR: u16 = 105;
/// `SCRCMD_SET_POLICE_CAR` - a zone's police car ratio.
const SET_POLICE_CAR: u16 = 106;
/// `SCRCMD_SET_PED_DENSITY` - a zone's ped density.
const SET_PED_DENSITY: u16 = 107;
/// `SCRCMD_SET_MUGGER` - a zone's mugger ratio.
const SET_MUGGER: u16 = 108;
/// `SCRCMD_SET_CARTHIEF` - a zone's car thief ratio.
const SET_CARTHIEF: u16 = 109;
/// `SCRCMD_CAR_SUNK` - the car is sunken (underwater).
const CAR_SUNK: u16 = 190;
/// Water level in tiles; a car is "sunk" if its z is below this.
const WATER_LEVEL: f32 = 2.0;
/// `SCRCMD_EXPLODE_NO_RING2` - creates an explosion without ringing sound.
const EXPLODE_NO_RING2: u16 = 406;
/// `SCRCMD_EXPLODE` - creates an explosion at a position.
const EXPLODE: u16 = 142;
/// `SCRCMD_EXPLODE_BUILDING` - creates a building explosion at a position.
const EXPLODE_BUILDING: u16 = 143;
/// `SCRCMD_EXPLODE_ITEM` - creates an item explosion at a position.
const EXPLODE_ITEM: u16 = 144;
/// `SCRCMD_EXPLODE_LARGE1` - creates a large explosion at a position.
const EXPLODE_LARGE1: u16 = 398;
/// `SCRCMD_EXPLODE_LARGE2` - creates a large explosion at a position.
const EXPLODE_LARGE2: u16 = 399;
/// `SCRCMD_EXPLODE_SMALL1` - creates a small explosion at a position.
const EXPLODE_SMALL1: u16 = 403;
/// `SCRCMD_EXPLODE_SMALL2` - creates a small explosion at a position.
const EXPLODE_SMALL2: u16 = 404;
/// `SCRCMD_EXPLODE_NO_RING1` - creates an explosion without ringing sound.
const EXPLODE_NO_RING1: u16 = 405;
/// `SCRCMD_BONUS_DECLARE` - has no engine handler (steps over with
/// `default: Next`).  Declared explicitly so it does not show as skipped
/// in the opcode-gap report.
const BONUS_DECLARE: u16 = 401;
/// `SCRCMD_LIGHT_DECSET2` - creates a light when a thread runs it.
const LIGHT_DECSET2: u16 = 301;
/// `SCRCMD_CREATE_LIGHT1` - creates a light when a thread runs it.
const CREATE_LIGHT1: u16 = 219;
/// `SCRCMD_OPEN_DOOR` - opens the door at the variable.
const OPEN_DOOR: u16 = 177;
/// `SCRCMD_CLOSE_DOOR` - closes the door at the variable.
const CLOSE_DOOR: u16 = 178;
/// `SCRCMD_SET_DOOR_AUTO` - the door at the variable opens/closes by itself.
const SET_DOOR_AUTO: u16 = 179;
/// `SCRCMD_SET_DOOR_MANUAL` - the door at the variable only opens when
/// scripted (`OPEN_DOOR`).
const SET_DOOR_MANUAL: u16 = 180;
/// `SCRCMD_UPDATE_DOOR` - updates the door at the variable (its open
/// target).
const UPDATE_DOOR: u16 = 265;
/// `SCRCMD_CHECK_CAR_MODEL` - the car's model matches.
const CHECK_CAR_MODEL: u16 = 157;
/// `SCRCMD_CHECK_CAR_REMAP` - the car's remap palette matches.
const CHECK_CAR_REMAP: u16 = 158;
/// `SCRCMD_CHECK_CAR_BOTH` - the car's model and remap both match.
const CHECK_CAR_BOTH: u16 = 159;
/// `SCRCMD_PED_GRAPHIC` - set the ped's graphic type and remap palette.
const PED_GRAPHIC: u16 = 364;
/// The zone types the zone checks read (`gmp_zone_type`): navigation,
/// gang, local navigation.
const ZONE_NAVIGATION: u8 = 1;
const ZONE_GANG: u8 = 14;
const ZONE_LOCAL_NAVIGATION: u8 = 15;
/// `SCRCMD_CAR_BULLETPROOF` / `_ROCKETPROOF` / `_FLAMEPROOF` - the car
/// takes (or stops taking) that damage (`car_flag`).
const CAR_BULLETPROOF: u16 = 311;
const CAR_ROCKETPROOF: u16 = 312;
const CAR_FLAMEPROOF: u16 = 313;
/// `SCRCMD_CHANGE_CAR_LOCK` - lock or unlock the car's doors.
const CHANGE_CAR_LOCK: u16 = 278;

/// The opcodes the engine itself steps over (`default: Next`): the
/// structured control flow the SCR compiler lowers into
/// `IF_JUMP`/`GOSUB`/`RETURN` (they exist for the decompiler only) and
/// `MISSIONSTART`, which the engine never dispatches.  The validation
/// run does not record them as gaps - the engine skips them too.
const ENGINE_NO_OPS: &[u16] = &[
    67,  // FUNCTION
    69,  // WHILE
    70,  // WHILE_EXEC
    72,  // AND
    73,  // OR
    74,  // IF
    75,  // THEN
    76,  // ELSE
    77,  // GOTO
    257, // DO_NOWT
    272, // MISSIONSTART
    233, // TIMER_DECLARE (a declaration; its slot starts at -1)
    413, // ONSCREEN_COUNTER_DEC (a declaration; its slot starts at -1)
];
/// The capacity of the mission cleanup list (`mEntries[50]`).
const MAX_CLEANUP_ENTRIES: usize = 50;
/// The capacity of the saved script counters (`mScriptCounter[300]`).
const MAX_SAVED_COUNTERS: usize = 300;

/// The header of a command (`SCR_CMD_HEADER`, `ScriptThread.hpp:32-38`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Header {
    /// `mCmdThis` - the command's own index in the base-pointer table.
    cmd_this: i16,
    /// `mType` - the opcode.
    kind: u16,
    /// `mCmdNext` - the index of the next command (`-1`/`0xFFFF` ends).
    cmd_next: i16,
    /// `mReturnValue` - `1` marks a command inside a `WHILE_EXEC` block.
    return_value: i16,
}

/// One frame of a thread's Gosub stack (`ScriptStackFrame`,
/// `ScriptStackFramePool.hpp:7-22`).
#[derive(Debug, Clone, Copy)]
struct Frame {
    /// The condition register at the call (`mCondResult`).
    cond_result: i32,
    /// The command to return to (the caller's `mCmdNext`).
    return_cmd: u16,
    /// Whether the frame is the one `launch_mission` pushed: popping it
    /// ends the mission and takes the thread out of it (the brief
    /// headings are tagged by that state).
    in_mission: bool,
}

/// A phone trigger (`ThreadTrigger`, `ScriptManager.hpp:491-499`): answering
/// the phone object wakes it - a `THREAD_DECLARE4` (213) spawns its thread,
/// an `ANSWER_PHONE` (168) command has its `mAnswered` set.
#[derive(Debug, Clone, Copy)]
struct PhoneTrigger {
    /// The variable index of the phone object (`mTargetId`, the object).
    obj_var: u16,
    /// The command index of the trigger (`mCmdLine`): the
    /// `THREAD_DECLARE4` or the `ANSWER_PHONE` command.
    cmd: u16,
    /// The start command of a `THREAD_DECLARE4` (`mThreadStartCmd`).
    start_cmd: Option<u16>,
}

/// A thread trigger of the other declarations: `THREAD_DECLARE2` (211)
/// spawns its thread when its char boards its car (`AddCarThread` /
/// `TriggerCarThread`), `THREAD_DECLARE3` (212) and `THREAD_DECLARE5`
/// (214) when its char walks into their rectangle on foot, and
/// `CHAR_AREA_ANY_MEANS` (434) when it arrives however it stands
/// (`CarThreadTriggers`, `Car.cpp:330`).  Firing disarms the trigger
/// (`fired_0`); `ENABLE_THREAD` (215) re-arms it, `DISABLE_THREAD` (216)
/// disarms it without firing.
#[derive(Debug, Clone, Copy)]
struct ThreadTrigger {
    /// The command index of the declaration.
    cmd: u16,
    /// The command the spawned thread starts at (`mThreadStartCmd`).
    start_cmd: u16,
    /// What fires the trigger.
    kind: ThreadTriggerKind,
    /// Whether the trigger is armed (`car_thread_trigger_state::armed_1`).
    armed: bool,
}

/// What fires a [`ThreadTrigger`], by its declaration's fields.
#[derive(Debug, Clone, Copy)]
enum ThreadTriggerKind {
    /// `THREAD_DECLARE2`: the char at `char_var` boards the car at
    /// `car_var`.
    CarEnter { char_var: u16, car_var: u16 },
    /// `THREAD_DECLARE3`/`THREAD_DECLARE5`: the char at `char_var` stands
    /// on foot inside the rectangle (centre and half extents, in tiles).
    AreaOnFoot {
        char_var: u16,
        x: f32,
        y: f32,
        half_w: f32,
        half_h: f32,
    },
    /// `CHAR_AREA_ANY_MEANS`: the char at `char_var` is inside the
    /// rectangle however it stands.
    AreaAnyMeans {
        char_var: u16,
        x: f32,
        y: f32,
        half_w: f32,
        half_h: f32,
    },
}

/// What a phone opcode asks the world to do with a phone object
/// (`PoolGiveAndMarkDone` / `PoolGiveAndQueueObjectType`): the VM queues it,
/// the renderer morphs the object (`morph_script_object`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneMorph {
    /// Ringing (`163 -> 164`): the declaration of the phone's trigger marks
    /// the placed phone done, and it advances to its ringing definition.
    Ringing,
    /// Answered (`164 -> 185`): the phone was picked up.
    Answered,
    /// Ringing stopped (`163`): `STOP_PHONE_RING` queues model 163 literally.
    Stopped,
    /// Dead (`174`): `SET_PHONE_DEAD`.
    Dead,
}

/// The job statistics of the pause screen (`Hud::DrawPauseSection`):
/// the passed counters and the totals the declaration pass bound.
#[derive(Debug, Clone, Copy, Default)]
pub struct JobStats {
    /// `mFinishScore` (the `pscore` section: "Target Score: %d").
    pub finish_score: i32,
    /// `*mPassedFlag` (the `pmiss` section: passed / total missions).
    pub passed: i32,
    /// `mTotalMissions`.
    pub total_missions: i32,
    /// `*m1/2/3PassedFlag` (the `pgmiss` sections, per gang slot).
    pub gang_passed: [i32; 3],
    /// `mGang1/2/3MissionsTotal`.
    pub gang_totals: [i32; 3],
    /// `*mSecretsPassed` (the `psec` section).
    pub secrets_passed: i32,
    /// `mTotalSecrets`.
    pub total_secrets: i32,
}

/// The kind of an entity in the mission cleanup list
/// (`cleanup_entry_type`, `MissionCleanupList.hpp:9-57`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CleanupKind {
    /// `car_1`.
    Car,
    /// `object_2`.
    Object,
    /// `ped_3`.
    Ped,
}

/// One tracked entity of the mission cleanup list
/// (`MissionCleanupEntry`): the variable index of the entity - the
/// base-pointer index of its declaring command, which the renderer
/// resolves back to the car or object - and whether the push was forced
/// (`FORCE_CLEANUP` bypasses the pickup filter of the auto-push).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CleanupEntry {
    /// The variable index of the entity.
    pub var: u16,
    /// The kind of the entity.
    pub kind: CleanupKind,
    /// Pushed by `FORCE_CLEANUP` (the pickup models are tracked too).
    pub forced: bool,
}

/// What a script arrow points at (`ArrowTrace`, `ScriptThread::
/// Handle_POINT_ARROW_AT`): a fixed coordinate, or a script variable the
/// renderer resolves to the entity's position each tick - a car or an
/// object by its variable, a ped by its variable (the rebuild spawns no
/// script peds yet, so ped targets resolve when Phase 5 does).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArrowTarget {
    /// Fixed coordinates in tiles (`POINT_ARROW_3D`, a crane's position,
    /// a conveyor's rectangle).
    Coord(f32, f32, f32),
    /// The car at the variable (the declaring command's index).
    Car(u16),
    /// The object at the variable.
    Object(u16),
    /// The ped at the variable.
    Ped(u16),
}

/// One command the script arrow opcodes ask the HUD to apply
/// (`Hud_Arrow_7C_Array::AllocArrow` and friends): the VM queues them
/// (data-oriented, like the cleanup list), the renderer owns the
/// 17-arrow pool and applies them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ArrowCommand {
    /// Lazily allocate the arrow of the variable (`AllocArrow` when the
    /// script slot at the variable is still null).
    Ensure(u16),
    /// Aim the arrow at the target (the primary trace).
    Point {
        /// The arrow variable (an `ARROW_DEC` command index).
        var: u16,
        /// What it points at.
        target: ArrowTarget,
    },
    /// Set the arrow colour (`SetArrowColour`).
    Colour {
        /// The arrow variable.
        var: u16,
        /// The colour code (1 yellow, 2 red, 3 green, 4 default, 5 the
        /// level-end flash).
        colour: u16,
    },
    /// Clear both targets of the arrow (`REMOVE_ARROW`): the slot stays
    /// allocated, as in the engine.
    Remove(u16),
}

/// One entity a `CREATE_*` opcode created (`SCRCMD_CREATE_CHAR`,
/// `SCRCMD_CREATE_CAR`, `SCRCMD_CREATE_OBJ`): the command carries its
/// declaration data inline (the `SCR_CHAR_DATA_DEC` / `SCR_CAR_DATA_DEC`
/// / `SCR_OBJ_DATA` layout) and the variable that receives the entity
/// at 0x8; the VM queues the parsed declaration and the renderer spawns
/// it under that variable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Creation {
    /// A character (`SCR_CHAR_DATA_DEC`).
    Char {
        /// The variable the ped is stored under.
        var: u16,
        x: f32,
        y: f32,
        /// 255.0 = snap to the ground (resolved by the renderer).
        z: f32,
        rotation_deg: f32,
        remap: i16,
        occupation: i16,
    },
    /// A car (`SCR_CAR_DATA_DEC`).
    Car {
        /// The variable the car is stored under (`mCarIdx`).
        var: u16,
        /// The car model (`mCarId`).
        model: u16,
        x: f32,
        y: f32,
        z: f32,
        rotation_deg: f32,
        /// The remap byte (255 = the car's own palette).
        remap: u8,
        trailer_id: i16,
    },
    /// An object (`SCR_OBJ_DATA`).
    Object {
        /// The variable the object is stored under.
        var: u16,
        model: u16,
        x: f32,
        y: f32,
        z: f32,
        rotation_deg: f32,
        param: u8,
    },
}

/// The kind of an entity in the snapshot the game syncs into the VM
/// (`SCR_POINTER` handles, by their declaring command's kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityKind {
    Char,
    Car,
    Object,
}

/// One zone of the map the VM's zone checks read (`GmpZone`): the game
/// syncs the map's zones once at level load, and `IS_CHAR_IN_GANG` /
/// `IS_CHAR_IN_ZONE` look the zone up at the character's place.
#[derive(Debug, Clone, PartialEq)]
pub struct VMZone {
    /// The `gmp_zone_type` value (1 = navigation, 14 = gang, 15 = local
    /// navigation).
    pub zone_type: u8,
    /// The rectangle in tiles: `x .. x + w`, `y .. y + h`.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    /// The zone name (the level script refers to zones by this name).
    pub name: String,
    /// `field_0_car_density` (`SET_CAR_DENSITY`, 103).
    pub car_density: i16,
    /// `field_2_goodcar_ratio` (`SET_GOOD_CAR`, 104).
    pub good_car_ratio: i16,
    /// `field_4_badcar_ratio` (`SET_BAD_CAR`, 105).
    pub bad_car_ratio: i16,
    /// `field_6_policecar_ratio` (`SET_POLICE_CAR`, 106).
    pub police_car_ratio: i16,
    /// `field_8_gangcar_ratio` (not scripted).
    pub gang_car_ratio: i16,
    /// `field_A_ped_density` (`SET_PED_DENSITY`, 107).
    pub ped_density: i16,
    /// `field_C_mugger_ratio` (per mille) (`SET_MUGGER`, 108).
    pub mugger_ratio: i16,
    /// `field_E_carthief_ratio` (per mille) (`SET_CARTHIEF`, 109).
    pub car_thief_ratio: i16,
}

impl Default for VMZone {
    fn default() -> Self {
        Self {
            zone_type: 0,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            name: String::new(),
            car_density: 500,
            good_car_ratio: 300,
            bad_car_ratio: 300,
            police_car_ratio: 100,
            gang_car_ratio: 0,
            ped_density: 500,
            mugger_ratio: 50,
            car_thief_ratio: 40,
        }
    }
}

impl VMZone {
    /// Whether the tile (`x`, `y`) is inside the zone
    /// (`gmp_map_zone::ContainsPoint_463020`).
    fn contains(&self, x: f32, y: f32) -> bool {
        let xi = x.floor() as i32;
        let yi = y.floor() as i32;
        xi >= self.x && yi >= self.y && xi < self.x + self.w && yi < self.y + self.h
    }
}

/// One entity of the snapshot (`SCR_POINTER` resolved): what the
/// `CHECK_*` opcodes read.  The game rebuilds it every tick from the
/// peds, cars and objects that carry a script variable (the player
/// under its `PLAYER_PED` variable), like the gang respect sync.
#[derive(Debug, Clone, Copy)]
pub struct ScriptEntity {
    /// The variable naming the entity.
    pub var: u16,
    pub kind: EntityKind,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// A char whose health is gone (`GetPedState() == dead_9`).
    pub dead: bool,
    /// A busted char (`Ped::mBf21C.bBusted`): only the player is ever
    /// busted; `DO_BASIC_KF` reads it beside `dead`.
    pub busted: bool,
    /// A char the script can check with `IS_CHAR_STUNNED`: lying on the
    /// floor (knocked down) or at 25 health or less (`GetPedState2() ==
    /// lying_on_floor_22 || get_health() <= 25`).  False for a car or
    /// object.
    pub stunned: bool,
    /// The car a char sits in, by its variable.
    pub in_car: Option<u16>,
    /// The model of that car (0 on foot).
    pub car_model: u16,
    /// The remap palette of that car (0 on foot / other entities).
    pub car_remap: u16,
    /// The entity's own model (`Object::mModel` / `Car::mCarId`): the
    /// object model for an object, the car model for a car, 0 for a
    /// char (`CHECK_OBJ_MODEL` reads it).
    pub model: u16,
    /// A car wrecked/despawned (`IS_CAR_WRECKED`).
    pub wrecked: bool,
    /// The script variable of the car's trailer partner (`IS_TRAILER_ATT`):
    /// the cab or trailer this car is linked to, or the trailer a loaded
    /// car stands on; `None` when it has none (or the partner is unnamed).
    pub trailer_partner: Option<u16>,
    /// Whether the car's model is a trailer (`IS_TRAILER_ATT`'s
    /// same-variable form, with `IsTrailerCab` covered by
    /// `trailer_partner`).
    pub is_trailer: bool,
    /// A car whose horn is currently sounding (`IS_CHAR_HORN`).
    pub horn_emitting: bool,
    /// The objective pass state: 0 not finished, 1 passed, 2 failed.
    pub objective_status: u8,
    /// The living members of the char's script ped group
    /// (`PedGroup::mCount34`: dead members leave the group,
    /// `mRemoveDeadMembers`); 0 for a char out of a group.  `CHECK_NUM_ALIVE`
    /// compares it against its target.
    pub group_count: u8,
    /// Whether every living member of the char's group sits in a car
    /// (`PedGroup::IsAllMembersInSomeCar`); meaningless without members.
    /// `IS_GROUP_IN_CAR` reads it (a char out of a group falls back to its
    /// own car).
    pub group_all_in_car: bool,
    /// A char whose threat search sees the player right now
    /// (`Ped::mBf21C.bSpottedPlayer`): `SPOTTED_PLAYER` reads it.  The
    /// rebuild sets it from the chase AI's line-of-sight check (the
    /// engine's `FindBestTargetPed_Mode5` search).
    pub spotted_player: bool,
}

/// What a char objective aims at (`SCR_CHAR_OBJECTIVE` /
/// `SCR_CHAR_OBJ3`): a second script variable, or fixed coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CharObjectiveTarget {
    Var(u16),
    Coord(f32, f32, f32),
}

/// One objective set on a char (`ScriptThread::SetCharObjective`, stored
/// on the ped; the objective AI that honours it comes later).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharObjective {
    /// The objective id (`objectives_enum`).
    pub id: i16,
    pub target: Option<CharObjectiveTarget>,
    /// The variant (`SET_CHAR_OBJ2::mVariant`, e.g. enter as passenger).
    pub variant: u16,
}

/// One command the char opcodes ask the world to apply
/// (`SET_CHAR_OBJ*`, `CHAR_INTO_CAR`, the score/wanted/respect ops):
/// queued like the creations, the renderer applies them.  The
/// player-targeted commands carry the char variable the script names;
/// the renderer only applies them to its player variable.
#[derive(Debug, Clone, PartialEq)]
pub enum CharCommand {
    SetObjective {
        var: u16,
        objective: CharObjective,
    },
    /// Spawn the ped in the car (`Handle_CHAR_INTO_CAR` allocates a new
    /// ped in the car under the char variable).
    CharIntoCar {
        char_var: u16,
        car_var: u16,
        remap: u8,
        occupation: i16,
    },
    /// `ADD_SCORE1`/`ADD_SCORE2`: add to the player's score.
    AddScore {
        var: u16,
        amount: i32,
    },
    /// `ADD_MULTIPLIER`: add to the player's score multiplier.
    AddScoreMultiplier {
        var: u16,
        amount: i32,
    },
    /// `CLEAR_WANTED_LEVEL`: clear the player's wanted level.
    ClearWanted {
        var: u16,
    },
    /// `CHANGE_RESPECT`/`CHANGE_GANG_RESP`: move a gang's respect.
    ChangeGangRespect {
        var: u16,
        gang: String,
        delta: i32,
    },
    /// `SET_CHAR_RESPECT`: set a gang's respect outright (and mark the
    /// gang kill-affected, like the engine).
    SetGangRespect {
        var: u16,
        gang: String,
        value: i32,
    },
    /// `CHAR_DO_NOTHING`: the ped stands and forgets its reactions.
    DoNothing {
        var: u16,
    },
    /// `SET_THREAT_REACT`: store the threat reaction on the ped.
    SetThreatReact {
        var: u16,
        value: i16,
    },
    /// `SET_THREAT_SEARCH`: store the threat search on the ped.
    SetThreatSearch {
        var: u16,
        value: i16,
    },
    /// `ADD_CHAR_TO_GANG`: the ped joins the named gang.
    AddToGang {
        var: u16,
        gang: String,
    },
    /// `GIVE_WEAPON1`/`GIVE_WEAPON2` on a character.  A ped carries the
    /// weapon (the rebuild's ped has no ammo counter, so `ammo` is unused);
    /// the player gains it through `PlayerWeapons` with `ammo` clips - the
    /// engine's `100` (`DEFAULT_AMMO_MARKER`) means "the default amount".
    GivePedWeapon {
        var: u16,
        weapon: u8,
        ammo: u8,
    },
    /// `START_BASIC_KF` on the player: the kill-frenzy weapon (a ped
    /// weapon) with infinite ammo, restored by `ClearKFWeapon`.
    SetKFWeapon {
        var: u16,
        weapon: u8,
    },
    /// `START_BASIC_KF` on the player: the kill-frenzy car weapon of the
    /// car the player drives, with infinite ammo.
    SetKFCarWeapon {
        var: u16,
        weapon: u8,
    },
    /// `DO_BASIC_KF` finished (or the player died/busted mid-frenzy):
    /// take the kill-frenzy weapon back (`Player::ClearKFWeapon`).
    ClearKFWeapon {
        var: u16,
    },
    /// `SET_ENTER_STATUS` (400): enable/disable entering vehicles.  The
    /// engine ignores the ped variable and modifies the local player's
    /// controls (`Handle_SET_ENTER_STATUS`); the renderer does the same.
    SetEnterVehicles {
        var: u16,
        on: bool,
    },
    /// `SET_ALL_CONTROLS` (407): enable/disable all of the local
    /// player's controls (the ped variable is likewise unused).
    SetAllControls {
        var: u16,
        on: bool,
    },
    /// `PED_GRAPHIC`: set the ped's graphic type and remap palette.
    SetPedGraphic {
        var: u16,
        graphic: u16,
        remap: u8,
    },
    /// `ADD_GROUP`: spawn `count` followers around the ped
    /// (`Ped::SpawnPedGroupFollowers`), as the members of its group.
    AddGroup {
        var: u16,
        count: i16,
    },
    /// `ADD_CHAR_TO_GROUP`: the ped at `char_var` joins the group of the
    /// ped at `group_var` (end of the member list).
    AddCharToGroup {
        group_var: u16,
        char_var: u16,
    },
    /// `MAKE_LEADER`: the ped at `new_leader_var` leads the group of the
    /// ped at `group_var`; the old leader joins the member list.
    MakeLeader {
        group_var: u16,
        new_leader_var: u16,
    },
    /// `DESTROY_GROUP`: the group of the ped at `var` is destroyed; the
    /// members stand (the engine's `PedGroup::DestroyGroup`).
    DestroyGroup {
        var: u16,
    },
    /// `SET_GROUP_TYPE`: the formation type of the group of the ped at
    /// `var` (0 = the members follow the leader, 1 = chain).
    SetGroupType {
        var: u16,
        group_type: i16,
    },
    /// `ADD_PATROL_POINT`: the ped at `var` gains a waypoint (whole
    /// tiles - the engine's `PatrolPoint` u8) and the patrol objective.
    AddPatrolPoint {
        var: u16,
        x: f32,
        y: f32,
        z: f32,
    },
    /// `CHAR_DRIVE_AGGR` (306): the ped drives its car aggressively
    /// (`Ped::mBf21C.bDriveAggressively`).  The engine reads it in the
    /// car AI of a driven car; the rebuild has no script-driven car AI,
    /// so the flag is stored on the ped.
    SetDriveAggressive {
        var: u16,
        on: bool,
    },
    /// `CHAR_DRIVE_SPEED` (307): the ped's run speed in tiles per tick
    /// (`Ped::mRunSpeed`, 0.8 by default).  The engine uses it as the
    /// driver's maximum speed in the car AI; stored like the aggression
    /// flag.
    SetRunSpeed {
        var: u16,
        speed: f32,
    },
    /// `SET_CHAR_OCCUPATION` (410): the ped's occupation
    /// (`Ped::set_occupation`).
    SetOccupation {
        var: u16,
        occupation: i16,
    },
    /// `SET_CHAR_OBJ_FOLLOW` (315): the ped follows the car at `car_var`
    /// on foot, keeping the point `distance` tiles from the car at
    /// `angle` degrees off its facing (`FollowCarOnFootWithOffset`); the
    /// objective id comes from the command (56 in the shipped missions).
    SetFollowCar {
        var: u16,
        objective: i16,
        car_var: u16,
        angle: u16,
        distance: f32,
    },
    /// `SET_FAV_CAR` (408): the car model the ped favours
    /// (`Ped::mGangCarModel`).  The engine uses it to spawn the gang
    /// member's car; the rebuild has no gang-car spawn, so the model is
    /// stored on the ped.
    SetFavCar {
        var: u16,
        model: u16,
    },
}

/// One command the entity opcodes ask the world to apply
/// (`DELETE_ITEM`, `GIVE_WEAPON` on a car, the car resistances): queued
/// like the creations, the renderer applies them to its cars, peds and
/// objects.
#[derive(Debug, Clone, PartialEq)]
pub enum EntityCommand {
    /// `DELETE_ITEM`: deallocate the entity of that kind at the
    /// variable (`DeallocOrDeleteItem`).
    Delete { var: u16, kind: CleanupKind },
    /// `GIVE_WEAPON1`/`GIVE_WEAPON2` on a car: the car carries the
    /// weapon with the ammo the command names (clips).
    GiveCarWeapon {
        var: u16,
        weapon: u8,
        ammo_clips: u8,
    },
    /// `CAR_BULLETPROOF`/`_ROCKETPROOF`/`_FLAMEPROOF`: the car takes
    /// (`on`) or stops taking that damage.
    CarResistance {
        var: u16,
        resistance: CarResistance,
        on: bool,
    },
    /// `SET_NO_COLLIDE`/`CLEAR_NO_COLLIDE`: the car takes (or stops
    /// taking) collision damage (`car_flag::NoCollisionDamage`).
    CarNoCollide { var: u16, on: bool },
    /// `CHANGE_CAR_LOCK`: lock or unlock the car's doors (`Car_Door_Lock`).
    ChangeCarLock { var: u16, lock_type: i16 },
    /// `SET_DOOR_MANUAL`/`SET_DOOR_AUTO`/`OPEN_DOOR`/`CLOSE_DOOR`/`UPDATE_DOOR`:
    /// the door at the variable is switched to manual/auto, opened/closed,
    /// or updated.
    Door { var: u16, kind: DoorKind },
    /// The `EXPLODE*` commands at a position (`Handle_EXPLODE`,
    /// `Handle_EXPLODE_BUILDING`): an explosion of the given blast radius
    /// (0.5 small, 1.0 item/no-ring, 2.0 large) at the position.  No
    /// shooter is credited (the engine passes ped id 0).
    Explode { x: f32, y: f32, z: f32, radius: f32 },
    /// The `EXPLODE_*1` / `EXPLODE_ITEM` commands on an item
    /// (`Handle_EXPLODE_ITEM`): an explosion of the given radius at the
    /// thing the variable names - at a car it is the car's own explosion
    /// (`HandleCarExplosion`), whatever the radius.
    ExplodeItem { var: u16, radius: f32 },
    /// `LIGHT_DECSET2`/`CREATE_LIGHT1`: creates a light (`CreateLight`),
    /// stored by the engine in the pointer at the variable (`mLightIdx`).
    /// The light's own `index` carries that variable for the runtime
    /// opcodes.
    CreateLight {
        var: u16,
        light: crate::scr::ScrLight,
    },
    /// `CREATE_SOUND` (328, the `SOUND_DECSET` handler): creates a sound
    /// object at runtime; the renderer adds it to the level's script
    /// sounds.  The engine stores the object in the pointer at the
    /// variable, which the rebuild's sounds are not addressable by.
    CreateSound { sound: crate::sounds::SoundObject },
    /// `ENABLE_CRANE`/`DISABLE_CRANE`: the crane of the declaration at
    /// `bp` starts/stops working (`Crane::mDisabled`).
    CraneSwitch { bp: usize, enabled: bool },
    /// `GET_CAR_FROM_CRANE` (188): the car on the hook of the crane at
    /// `crane_bp` is bound to the script variable `car_var` (the engine
    /// leaves the car on the hook).
    GetCarFromCrane { crane_bp: usize, car_var: u16 },
    /// `SET_AMBIENT` (226): the ambient light level of the level (0..1).
    /// The engine fades over `mTime` ticks; the rebuild sets it at once
    /// (documented simplification).
    SetAmbient { level: f32 },
    /// `MAKE_MUGGERS` (365): half of the spawned peds become muggers
    /// (`PedManager::mMakeAllMuggers`).
    MakeMuggers { on: bool },
    /// `CHANGE_POLICE` (418): the maximum wanted stars the police answer
    /// to (`Police::mMaxWantedStars`).
    ChangePolice { max_stars: u8 },
    /// `NO_CHARS_OFF_BUS` (370): the bus passengers do not alight while
    /// on (`PublicTransport::mStopGettingOffBus`).
    NoCharsOffBus { on: bool },
    /// `MAKE_CAR_DUMMY` (100): give the car at the variable a driver ped
    /// and AI control, so it drives by itself.
    MakeCarDummy { var: u16 },
    /// `PUT_CAR_ON_TRAILER` (316): attach the car's picture on the
    /// trailer (or its cab) at the second variable, as cargo.
    PutCarOnTrailer { car_var: u16, trailer_var: u16 },
}

/// How a script door behaves (`door_open_type` / `door_close_type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoorKind {
    /// `SET_DOOR_MANUAL`: the door only opens when scripted (`OPEN_DOOR`).
    Manual,
    /// `SET_DOOR_AUTO`: the door opens/closes by itself when approached.
    Auto,
    /// `OPEN_DOOR`: the door is opened.
    Open,
    /// `CLOSE_DOOR`: the door is closed.
    Close,
    /// `UPDATE_DOOR`: the door's open target is refreshed.
    Update,
}

/// A script door tracked by the renderer: its declaration (from
/// `DOOR_DECLARE_*`, synced at level load) and its open/closed and
/// auto/manual state, named by its variable.  A door starts closed and
/// automatic (`door_state::closed_1`, `mbAuto = true`) like the engine.
/// The door's tile animation (the open/close graphics) is not drawn yet -
/// the state tracking the door commands drive is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Door {
    /// The variable naming the door (the base pointer index of its
    /// declaration).
    pub var: u16,
    /// Whether the door is currently open.
    pub open: bool,
    /// Whether the door is manual (only opens when scripted) or automatic.
    pub manual: bool,
    /// Whether the declaration is a double door (the `D` opcodes).
    pub double: bool,
    /// The tile the door stands in.
    pub x: u8,
    pub y: u8,
    pub z: u8,
    /// The face of the door.
    pub face: u8,
    /// The graphics id of the door.
    pub gr_id: u8,
    /// `SCR_DOOR_OPENTYPES` of the declaration.
    pub open_type: u8,
    /// `SCR_DOOR_CLOSETYPES` of the declaration.
    pub close_type: u8,
    /// The open target of the declaration (a script car/char index, or a
    /// car model for the `one_model` open type).
    pub open_target: u16,
}

impl Door {
    /// A new door: closed and automatic, without declaration data.
    pub fn new(var: u16) -> Self {
        Self {
            var,
            open: false,
            manual: false,
            double: false,
            x: 0,
            y: 0,
            z: 0,
            face: 0,
            gr_id: 0,
            open_type: 0,
            close_type: 0,
            open_target: 0,
        }
    }

    /// The door of a declaration (`ScrDoor`), closed and automatic like
    /// the engine's freshly registered door.
    pub fn declared(door: &crate::scr::ScrDoor) -> Self {
        Self {
            var: door.index as u16,
            open: false,
            manual: false,
            double: door.double,
            x: door.x,
            y: door.y,
            z: door.z,
            face: door.face,
            gr_id: door.gr_id,
            open_type: door.open_type,
            close_type: door.close_type,
            open_target: door.open_target,
        }
    }
}

/// The filter values of a bonus rule (`BonusTracker`, `BonusRule`): the
/// numbers are the engine's enums, so the rules the scripts name compare
/// against the events the game raises one to one.
pub mod bonus_filters {
    /// `car_model_enum::none`: the rule names no car model.
    pub const CAR_MODEL_NONE: i32 = 87;
    /// `ped_ocupation_enum::no_occupation`: the rule names no occupation.
    pub const OCCUPATION_NONE: i32 = 51;
    /// `bonus_event_type::any_event`: the rule matches every event type.
    pub const ANY_EVENT: i16 = -1;
    /// The gang wildcard (`k_any_gang`).
    pub const ANY_GANG: i16 = -1;
    /// The remap wildcard (`k_any_remap`).
    pub const ANY_REMAP: i16 = -2;
    /// `ped_death_cause::any_23`: the rule matches every death cause.
    pub const DEATH_CAUSE_ANY: i32 = 23;
    /// `ped_death_cause::any_weapon_22`: the weapon-cause group.
    pub const DEATH_CAUSE_ANY_WEAPON: i32 = 22;
    /// `ped_death_cause::bullet_11`: what the rebuild's folded weapon
    /// cause reports (the group members score alike, so the fold keeps
    /// the group matching).
    pub const DEATH_CAUSE_BULLET: i32 = 11;
    /// `ped_death_cause::run_over_1`.
    pub const DEATH_CAUSE_RUN_OVER: i32 = 1;
    /// `ped_death_cause::run_over_by_stolen_car_3`.
    pub const DEATH_CAUSE_RUN_OVER_STOLEN: i32 = 3;
    /// `ped_death_cause::electrocuted_2`.
    pub const DEATH_CAUSE_ELECTROCUTED: i32 = 2;
    /// `ped_death_cause::drowned_5`.
    pub const DEATH_CAUSE_DROWNED: i32 = 5;
}

/// One event the game raises for the bonus tracker
/// (`BonusTracker::ProcessBonusEvent`): the type and the data of the ped
/// that was killed or the car that was destroyed, for the rules'
/// filters to match.
#[derive(Debug, Clone, Default)]
pub struct BonusEvent {
    /// `bonus_event_type`: ped_killed (0), car_destroyed (1).
    pub event_type: i16,
    /// The car model of the event's car (`car_model_enum::none` when
    /// there is none).
    pub car_model: i32,
    /// The occupation of the event's ped (`no_occupation` when there
    /// is none).
    pub occupation: i32,
    /// The gang of the event's ped or car, by name (the rebuild tracks
    /// gangs by name; the engine by pool index - the names are unique).
    pub gang: Option<String>,
    /// The remap of the event's ped or car.
    pub remap: i16,
    /// How the ped or car died (`ped_death_cause`).
    pub death_cause: i32,
    /// The model of the killer's car (`car_model_enum::none` when the
    /// killer was on foot).
    pub alt_car_model: i32,
}

/// One pager of the HUD (`Hud_Pager`, `Hud.hpp:289-330`): a countdown
/// timer and/or a script counter bound to it, drawn by the HUD.  The
/// pager array has four slots; `timer` is in ticks (30 per second) and
/// `-1` means the timer is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pager {
    /// The ticks left of the timer, or -1 when it is off.
    pub timer: i32,
    /// The base-pointer index of the script counter the pager shows,
    /// resolved live; `None` when the pager shows no counter.
    pub counter: Option<usize>,
}

impl Pager {
    /// An unused pager: timer off, no counter.
    pub const fn unused() -> Self {
        Self {
            timer: -1,
            counter: None,
        }
    }
    /// Whether the pager shows anything (a timer or a counter).
    pub fn is_active(&self) -> bool {
        self.timer >= 0 || self.counter.is_some()
    }
}

/// One pager of the HUD with its counter resolved to its current value
/// (`Hud_Pager` drawn by `Hud_Pager_C_Array::DrawPagers`): the renderer
/// draws these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PagerDisplay {
    /// The ticks left of the timer, or -1 when it is off.
    pub timer: i32,
    /// The value of the bound script counter, or `None` when the pager
    /// shows no counter.
    pub counter: Option<i32>,
}

/// One bonus rule of the player's bonus tracker (`BonusTracker::BonusRule`).
/// `AllocRule` creates one; `GetBonusResult` reads its state:
/// `unused_rule = -1`, `in_progress = -2`, `passed = -3`, `failed = -4`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BonusState {
    /// `bonus_event_type`: ped_killed (0), car_destroyed (1), ...
    pub event_type: i16,
    /// The car model the rule names (`car_model_enum::none` = any).
    pub car_model: i32,
    /// The occupation the rule names (`no_occupation` = any; the `46..=49`
    /// group values match occupation groups).
    pub occupation: i32,
    /// The gang the rule names, by its script string (`k_any_gang` = any).
    pub gang: Option<String>,
    /// The remap the rule names (`k_any_remap` = any).
    pub remap: i16,
    /// The death cause the rule names (`any_23` = any; the group values
    /// match cause groups).
    pub death_cause: i32,
    /// The alternate car model the rule names (`car_model_enum::none` = any).
    pub alt_car_model: i32,
    /// The ticks the rule stays alive (`-1` = no limit; the engine reads
    /// the command's u16, so `0xFFFF` is 65535, not unlimited).
    pub time_limit: i32,
    /// The tick the rule was allocated at (`mStartTime`).
    pub start_time: u32,
    /// `mCheckMode`: 1 - a non-matching event cancels the rule; 2 - it is
    /// ignored.
    pub check_mode: u8,
    /// How many matching events are needed to pass.
    pub target_count: i16,
    /// How many matching events have happened so far.
    pub current_count: i16,
    /// The score reward when the bonus passes.
    pub reward: i16,
    /// `bonus_result` state.
    pub state: i16,
}

impl BonusState {
    /// A new, unused rule.
    pub fn unused() -> Self {
        Self {
            event_type: bonus_filters::ANY_EVENT,
            car_model: bonus_filters::CAR_MODEL_NONE,
            occupation: bonus_filters::OCCUPATION_NONE,
            gang: None,
            remap: bonus_filters::ANY_REMAP,
            death_cause: 0,
            alt_car_model: bonus_filters::CAR_MODEL_NONE,
            time_limit: 0,
            start_time: 0,
            check_mode: 0,
            target_count: 0,
            current_count: 0,
            reward: 0,
            state: -1,
        }
    }
    /// An in-progress rule, from `AllocRule` (`StartBonus`): the engine
    /// stamps the start time and activates the rule.
    pub fn in_progress(
        event_type: i16,
        car_model: i32,
        occupation: i32,
        gang: Option<String>,
        remap: i16,
        death_cause: i32,
        alt_car_model: i32,
        time_limit: i32,
        check_mode: u8,
        target_count: i16,
        reward: i16,
        start_time: u32,
    ) -> Self {
        Self {
            event_type,
            car_model,
            occupation,
            gang,
            remap,
            death_cause,
            alt_car_model,
            time_limit,
            start_time,
            check_mode,
            target_count,
            current_count: 0,
            reward,
            state: -2,
        }
    }

    /// Does the event match this rule (`FindMatchingRule`)?  The filters
    /// compare with their wildcards and the occupation, death-cause and
    /// car-model groups.
    fn matches(&self, event: &BonusEvent) -> bool {
        if self.event_type != event.event_type && self.event_type != bonus_filters::ANY_EVENT {
            return false;
        }
        if self.occupation != event.occupation
            && self.occupation != bonus_filters::OCCUPATION_NONE
            && !Self::occupation_in_group(event.occupation, self.occupation)
        {
            return false;
        }
        if self.car_model != event.car_model
            && self.car_model != bonus_filters::CAR_MODEL_NONE
            && !Self::car_models_equivalent(event.car_model, self.car_model)
        {
            return false;
        }
        if self.gang.as_deref() != event.gang.as_deref() && self.gang.is_some() {
            return false;
        }
        if self.remap != event.remap && self.remap != bonus_filters::ANY_REMAP {
            return false;
        }
        if self.death_cause != event.death_cause
            && self.death_cause != bonus_filters::DEATH_CAUSE_ANY
            && !Self::death_cause_in_group(event.death_cause, self.death_cause)
        {
            return false;
        }
        self.alt_car_model == event.alt_car_model
            || self.alt_car_model == bonus_filters::CAR_MODEL_NONE
    }

    /// `BonusTracker::IsOccupationInGroup`: the occupation group values
    /// (`46..=49`) match the occupations of their group.
    fn occupation_in_group(occupation: i32, rule_occupation: i32) -> bool {
        match rule_occupation {
            // any_law_enforcement.
            46 => matches!(occupation, 24 | 25 | 26 | 27 | 29 | 30 | 31 | 36 | 37 | 39),
            // any_emergency_service_man.
            47 => matches!(
                occupation,
                23 | 24 | 25 | 26 | 27 | 29 | 30 | 31 | 36 | 37 | 38 | 39
            ),
            // any_gang_member.
            48 => matches!(occupation, 19 | 28 | 42),
            // any_elvis.
            49 => matches!(occupation, 22 | 44),
            _ => false,
        }
    }

    /// `BonusTracker::IsDeathCauseInGroup`: the rule's death cause names a
    /// group the event's cause belongs to (the explosion group of the
    /// thrown causes, the fire pair, the weapon group).
    fn death_cause_in_group(death_cause: i32, rule_death_cause: i32) -> bool {
        match rule_death_cause {
            // run_over_1 also matches run_over_by_stolen_car_3.
            1 => death_cause == 3,
            // The thrown causes also match the blast the victim was caught in.
            12 | 21 | 15 | 16 | 17 => death_cause == 4,
            // fire_hit_14 also matches fire_13.
            14 => death_cause == 13,
            // any_weapon_22 matches the blast, the punch, the bullet, the
            // fire and every thrown weapon.
            22 => matches!(death_cause, 4 | 10..=13 | 14 | 15 | 16 | 17 | 18 | 19),
            _ => false,
        }
    }

    /// `BonusTracker::AreCarModelsEquivalent`: the two cabs are the same
    /// car, and the law-enforcement cars are one group.
    fn car_models_equivalent(model_1: i32, model_2: i32) -> bool {
        use crate::cars::models;
        let is_taxi = |m: i32| m == models::TAXI as i32 || m == models::STYPECAB as i32;
        if is_taxi(model_1) && is_taxi(model_2) {
            return true;
        }
        let is_cop_car = |m: i32| {
            m == models::APC as i32
                || m == models::COPCAR as i32
                || m == models::GUNJEEP as i32
                || m == models::JEEP as i32
                || m == models::SWATVAN as i32
                || m == models::TANK as i32
                || m == models::EDSELFBI as i32
        };
        is_cop_car(model_1) && is_cop_car(model_2)
    }
}

/// The damage resistance a `CAR_*PROOF` opcode sets (`car_flag`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarResistance {
    /// `car_flag::Bulletproof`.
    Bullet,
    /// `car_flag::Rocketproof`.
    Rocket,
    /// `car_flag::Flameproof`.
    Flame,
}

/// One script thread (`ScriptThread`, `ScriptThread.hpp:892-1177`).
#[derive(Debug, Clone)]
struct Thread {
    /// Whether the slot is in use.
    active: bool,
    /// `mNextCmd` - the index of the command to run next (`0xFFFF` = done).
    next_cmd: u16,
    /// `mCondResult` - the one condition register of the thread.
    cond_result: i32,
    /// `mExecFlag` - the nesting depth of the EXEC blocks.
    exec_flag: i16,
    /// `mPhoneTimer` - the phone answer countdown (`-1` = none).
    phone_timer: i16,
    /// `mStopped` - `STOP_THREAD` frees the thread.
    stopped: bool,
    /// `mCmdInitialised` - the per-command one-shot latch (cleared by
    /// `Next`, kept by `JumpToCmd`).
    cmd_initialised: bool,
    /// `mFlags` - inherited by child threads, never read by the engine.
    flags: u8,
    /// `mGosubStack` - the per-thread Gosub stack.
    gosub: Vec<Frame>,
    /// `mInLevelStart` - gates the mission cleanup list (Phase 3).
    in_level_start: bool,
    /// `mThreadId` - the unique id, from 1 up.  The engine assigns it and
    /// `CREATE_THREAD` stores the thread handle in the declaration; it is
    /// read there once the triggers land (Phase 2).
    #[allow(dead_code)]
    thread_id: i16,
    /// `mStr[255]` - the name of the mission this thread launched
    /// (`launch_mission` stores it); the retry checkpoint reads it.
    mission_name: String,
    /// How deep the thread is in mission commands: `launch_mission` adds
    /// one, the `MISSIONEND`/`RETURN` that pops the launch frame takes one
    /// away.  A brief queued while it is above 0 belongs to the mission
    /// (`mission_name` heads it on the Briefs screen); a brief of the level
    /// script itself queues with no heading.  The engine has no such state -
    /// the heading is the rebuild's own grouping for the Briefs screen.
    mission_depth: u8,
}

impl Thread {
    fn empty() -> Self {
        Self {
            active: false,
            next_cmd: THREAD_DONE,
            cond_result: 0,
            exec_flag: 0,
            phone_timer: 0,
            stopped: false,
            cmd_initialised: false,
            flags: 0,
            gosub: Vec::new(),
            in_level_start: false,
            thread_id: 0,
            mission_name: String::new(),
            mission_depth: 0,
        }
    }
}

/// The script VM (`ScriptManager`).
#[derive(Debug)]
pub struct ScriptManager {
    /// `mBasePointers[6000]` - the offset of each command in the script
    /// data (`0` = unused).
    base_pointers: Vec<u16>,
    /// `mScriptData[65536]` - the command data; the counters live in it.
    script_data: Vec<u8>,
    /// The thread pool (`Pool<ScriptThread, 8>`).
    threads: Vec<Thread>,
    /// `mThreadId` of the next thread (from 1 up).
    next_thread_id: i16,
    // The mission bindings of the declaration pass - byte offsets of the
    // bound counter's `s32` in the script data (`ScriptManager.hpp:713-734`).
    /// `mMissionFlag` - `IsOnMission()`.
    mission_flag: Option<usize>,
    /// `mGang1/2/3MissionFlag`.
    gang_flags: [Option<usize>; 3],
    /// `mPassedFlag`, `m1/m2/m3PassedFlag`.
    passed_flags: [Option<usize>; 4],
    /// `mSecretsPassed` / `mSecretsFailed`.
    secrets_passed: Option<usize>,
    secrets_failed: Option<usize>,
    /// `mTotalMissions` / `mTotalSecrets` / `mGang1/2/3MissionsTotal`.
    total_missions: i32,
    total_secrets: i32,
    gang_totals: [i32; 3],
    /// `mFinishScore`.
    finish_score: i32,
    /// `mDeathArrState` / `mGang1/2/3DeathBase` / `mDeathArrestFlag` - the
    /// failure on death or arrest (`MissionFailOnDeathOrArrest`): the state
    /// arms the check, the bases form the failure message id, the flag
    /// latches the failure for `CHECK_DEATH_ARR`.
    death_arr_state: u8,
    death_bases: [i16; 3],
    death_arrest_flag: bool,
    // The dispatch data of the phone missions (Phase 2).  The game feeds
    // these to the VM: the string table resolves the gang and mission names
    // the script commands carry, the respect gates the launch, the brief
    // queue carries the text ids the scripts show, and the mission table
    // holds the mission scripts `LAUNCH_MISSION` overlays.
    /// The string table of the script (`FindStringById`).
    strings: Vec<ScrStringEntry>,
    /// The player's respect for each gang (`Gang::GetRespectForPlayer`),
    /// synced by the game; `PHONE_TEMPLATE` and `DO_EASY_PHONE` gate the
    /// launch on `respect / 20 >= mRespect`.
    gang_respect: Vec<(String, i32)>,
    /// The player's score (`Player::GetScore`), synced by the game;
    /// `CHECK_SCORE` compares it against the command's target.
    player_score: i32,
    /// The VM's tick (`BonusTracker::mCurTime`): it stamps the bonus
    /// rules' start times and services their time limits.
    tick: u32,
    /// The rewards of the bonuses that reached their target this tick
    /// (`mpScores->mPlayer->AddScore(pFound->mReward)`): the game adds
    /// them to the player's score.
    pending_bonus_rewards: Vec<i32>,
    /// The briefs the scripts queued this tick (`Hud_Brief::SetHudBrief`):
    /// the GXT keys (the decimal text ids) the game resolves and shows,
    /// each with the heading of the mission it belongs to (empty for the
    /// briefs of the level script itself).
    pending_briefs: Vec<(String, String)>,
    /// The mission messages (`Hud_Message`) queued this tick: the GXT
    /// keys the game resolves and shows centred on the big font.
    pending_messages: Vec<String>,
    /// The mission scripts the game preloaded (`LoadSubScripts`), by name.
    missions: HashMap<String, MissionScript>,
    /// The phone triggers (`mPhoneTriggers[20]`, `ScriptManager.hpp:705-707`):
    /// answered phones in the world.
    phone_triggers: Vec<PhoneTrigger>,
    /// The thread triggers of `THREAD_DECLARE2`/`3`/`5` and
    /// `CHAR_AREA_ANY_MEANS` (`mCarTriggers` / `CarThreadTriggers`),
    /// registered by the declaration pass and serviced against the entity
    /// snapshot every tick.
    thread_triggers: Vec<ThreadTrigger>,
    /// The phone morphs the opcodes queued this tick (`PoolGiveAndMarkDone`
    /// / `PoolGiveAndQueueObjectType` on a phone object).
    pending_phone_morphs: Vec<(u16, PhoneMorph)>,
    /// The mission cleanup list (`gMiss2_25C`): the entities the missions
    /// spawned at runtime, destroyed by `FINISH_MISSION`
    /// (`MissionCleanUp`, `ScriptManager.cpp:38-110`).
    cleanup_entries: Vec<CleanupEntry>,
    /// The cleanup requests `FINISH_MISSION` drained for the renderer.
    pending_cleanup: Vec<CleanupEntry>,
    /// The stored car variable (`gStoredCar`/`gStoredCarId` of the engine,
    /// as a script variable index - the rebuild resolves it to the parked
    /// car by its variable).
    stored_car_var: Option<u16>,
    /// The variables of the phones killed for good (`SET_PHONE_DEAD`): the
    /// save bits of the engine (`mCarAndScriptData.mFlags`), kept as the
    /// variable list in declaration order.
    dead_phone_vars: Vec<u16>,
    /// The script arrow commands queued this tick (Phase 4): the HUD
    /// arrow opcodes applied by the renderer.
    pending_arrow_commands: Vec<ArrowCommand>,
    /// The entities the `CREATE_*` opcodes created this tick (Phase 5):
    /// the renderer spawns them.
    pending_creations: Vec<Creation>,
    /// The entity snapshot synced by the game this tick (Phase 5): the
    /// `CHECK_*` opcodes read it.
    entities: Vec<ScriptEntity>,
    /// The map's zones, synced once at level load (Phase 5): the zone
    /// checks (`IS_CHAR_IN_GANG`, `IS_CHAR_IN_ZONE`) look them up at the
    /// character's place.
    zones: Vec<VMZone>,
    /// The world rectangle on screen now, synced every tick (Phase 5):
    /// `IS_ITEM_ONSCREEN` checks the entities against it.
    view_bounds: Option<(f32, f32, f32, f32)>,
    /// The pagers of the HUD (`Hud_Pager_C_Array`, four slots):
    /// `DISPLAY_TIMER` allocates a timer, `ADD_ONSCREEN_COUNTER` binds a
    /// script counter; the tick services the timers.
    pagers: [Pager; 4],
    /// Whether a kill frenzy is running (`ScriptManager::
    /// IsKillFrenzyActive`): `START_BASIC_KF` sets it, a resolved
    /// `DO_BASIC_KF` clears it; a second frenzy's start re-arms its
    /// trigger and returns instead.
    kill_frenzy_active: bool,
    /// The mission the last `LAUNCH_MISSION` loaded, by name - the name
    /// the save shows as the mission of the slot.  It outlives the
    /// mission's thread, so the save keeps the name after the mission
    /// ends (the thread's own `mission_name` does not).
    last_launched_mission: String,
    /// The GXT id of the title of the last launched mission - the id of
    /// its first `DISPLAY_MESSAGE` (117), the centred title the mission
    /// shows as it launches (the "TUTORIAL!" of `wil_tra`, GXT id 1952).
    /// The save shows the text of this id as the mission of the slot.  It
    /// is `None` until the mission's first message fires, and it is reset
    /// on every launch, so it tracks the mission that is running.
    mission_title_gxt: Option<u16>,
    /// The car model `MODEL_CHECK` watches (`CarManager::
    /// mModelToCheckDestroy`, `car_model_enum::none` = none named):
    /// `SETUP_MODEL_CHECK` stores the model id of its operand.
    model_to_check: i32,
    /// Whether a car of the watched model blew up since the last script
    /// pass (`CarManager::mModelCheckDestroyed`): the renderer notes it
    /// from `explode_car`, the tick clears it at its end (the engine
    /// clears it at the end of `ExecuteScriptThreads`).
    model_check_destroyed: bool,
    /// The bonus rules of the player's bonus tracker (`BonusTracker`):
    /// `START_BONUS*` allocates them, `CHECK_BONUS*` reads their state.
    /// Without game-event hooks every rule stays `in_progress`.
    bonuses: Vec<BonusState>,
    /// The declaration base pointers of the cranes that carry a car on
    /// their hook, synced by the game every tick: `GET_CAR_FROM_CRANE`
    /// reads it for its condition.
    hooked_crane_bps: Vec<usize>,
    /// The char commands queued this tick (`SET_CHAR_OBJ*`,
    /// `CHAR_INTO_CAR`): the renderer applies them to its peds.
    pending_char_commands: Vec<CharCommand>,
    /// The entity commands queued this tick (`DELETE_ITEM`,
    /// `GIVE_WEAPON` on a car): the renderer applies them.
    pending_entity_commands: Vec<EntityCommand>,
    /// The Phase 5 validation workflow (`docs/missions-plan.md`): when
    /// set, the VM records the opcodes it steps over unimplemented
    /// (`default: Next`) so a run of a real mission shows what it
    /// stumbles on.  Off by default - no production cost.
    log_skipped: bool,
    /// The opcodes skipped while `log_skipped`, drained by
    /// `take_skipped_opcodes`.
    skipped_opcodes: HashSet<u16>,
    /// The announcer voice lines queued this tick (`gRoot_sound.PlayVoice`):
    /// the renderer plays them through its vocal channel.
    pending_voices: Vec<u8>,
    /// The state of the little RNG (`gRng`, `ScriptManager.cpp`): the
    /// failure brief picks `get_uint8(5)`.  A fixed-seed LCG is enough -
    /// the engine's stream is not part of the save.
    rng_state: u32,
    /// The wanted car model (`SET_MODEL_WANTED`): the model the script
    /// wants the player to use (`none` for none).  Stored but not yet
    /// acted on by the rebuild (documented simplification).
    wanted_car_model: Option<u16>,
}

impl ScriptManager {
    /// A VM over a program image: the base pointers and the (mutable)
    /// script data.
    pub fn new(base_pointers: Vec<u16>, script_data: Vec<u8>) -> Self {
        Self {
            base_pointers,
            script_data,
            threads: (0..MAX_THREADS).map(|_| Thread::empty()).collect(),
            next_thread_id: 1,
            mission_flag: None,
            gang_flags: [None; 3],
            passed_flags: [None; 4],
            secrets_passed: None,
            secrets_failed: None,
            total_missions: 0,
            total_secrets: 0,
            gang_totals: [0; 3],
            finish_score: 0,
            death_arr_state: 0,
            death_bases: [0; 3],
            death_arrest_flag: false,
            strings: Vec::new(),
            gang_respect: Vec::new(),
            player_score: 0,
            tick: 0,
            pending_bonus_rewards: Vec::new(),
            pagers: [Pager::unused(); 4],
            kill_frenzy_active: false,
            last_launched_mission: String::new(),
            mission_title_gxt: None,
            model_to_check: 87, // car_model_enum::none
            model_check_destroyed: false,
            pending_briefs: Vec::new(),
            pending_messages: Vec::new(),
            missions: HashMap::new(),
            phone_triggers: Vec::new(),
            thread_triggers: Vec::new(),
            pending_phone_morphs: Vec::new(),
            cleanup_entries: Vec::new(),
            pending_cleanup: Vec::new(),
            stored_car_var: None,
            dead_phone_vars: Vec::new(),
            pending_arrow_commands: Vec::new(),
            pending_creations: Vec::new(),
            entities: Vec::new(),
            zones: Vec::new(),
            view_bounds: None,
            bonuses: Vec::new(),
            hooked_crane_bps: Vec::new(),
            pending_char_commands: Vec::new(),
            pending_entity_commands: Vec::new(),
            log_skipped: false,
            skipped_opcodes: HashSet::new(),
            pending_voices: Vec::new(),
            rng_state: 1,
            wanted_car_model: None,
        }
    }

    /// A VM over a level script: it copies the script image (the VM writes
    /// the counters into its own copy, like the engine's `mScriptData`) and
    /// takes the string table the dispatch resolves the names with.
    pub fn from_scr(scr: &ScrFile) -> Self {
        let mut vm = Self::new(scr.base_pointers(), scr.script_data().to_vec());
        vm.strings = scr.string_entries();
        vm
    }

    // --- the dispatch data (Phase 2) ---------------------------------------

    /// The string table of the script (`FindStringById` resolves the gang
    /// and mission names the phone commands carry).
    pub fn set_strings(&mut self, strings: Vec<ScrStringEntry>) {
        self.strings = strings;
    }

    /// The player's respect for the named gang (`Gang::GetRespectForPlayer`);
    /// the game syncs it from the gangs.
    pub fn set_gang_respect(&mut self, gang_name: &str, respect: i32) {
        match self.gang_respect.iter_mut().find(|(n, _)| n == gang_name) {
            Some(slot) => slot.1 = respect,
            None => self.gang_respect.push((gang_name.to_string(), respect)),
        }
    }

    /// The respect of the named gang (0 when the game never synced it).
    fn gang_respect_of(&self, gang_name: &str) -> i32 {
        self.gang_respect
            .iter()
            .find(|(n, _)| n == gang_name)
            .map(|(_, r)| *r)
            .unwrap_or(0)
    }

    /// The player's score (`Player::GetScore`); the game syncs it so
    /// `CHECK_SCORE` reads it.
    pub fn set_player_score(&mut self, score: i32) {
        self.player_score = score;
    }

    /// The map's zones (`GmpZone`); the game syncs them once at level
    /// load so the zone checks read them.
    pub fn set_map_zones(&mut self, zones: Vec<VMZone>) {
        self.zones = zones;
    }

    /// The world rectangle on screen now; the game syncs it every tick
    /// so `IS_ITEM_ONSCREEN` reads it.
    pub fn set_view_bounds(&mut self, bounds: (f32, f32, f32, f32)) {
        self.view_bounds = Some(bounds);
    }

    /// The declaration base pointers of the cranes carrying a car on their
    /// hook, synced by the game every tick: `GET_CAR_FROM_CRANE` reads it
    /// for its condition.
    pub fn set_hooked_crane_bps(&mut self, bps: Vec<usize>) {
        self.hooked_crane_bps = bps;
    }

    /// Process a bonus event (`BonusTracker::ProcessBonusEvent`).  The
    /// renderer calls this when a ped is killed or a car is destroyed;
    /// the event is matched against all active bonus rules (the filters
    /// of `FindMatchingRule`), and matching rules have their
    /// `current_count` incremented.  When the target is reached, the rule
    /// pays its reward (queued for the player) and transitions to
    /// `passed` (-3).  A rule in the exclusive check mode (1) is cancelled
    /// by the first event that does not match it.
    pub fn process_bonus_event(&mut self, event: &BonusEvent) {
        for bonus in &mut self.bonuses {
            if bonus.state != -2 {
                // Only process in-progress bonuses (-2).
                continue;
            }
            if !bonus.matches(event) {
                if bonus.check_mode == 1 {
                    // The exclusive rule is cancelled by the first event
                    // that does not match it (`Deactivate`; the progress
                    // stands below the target, so the check reads failed).
                    bonus.state = -4;
                }
                continue;
            }
            bonus.current_count += 1;
            if bonus.current_count >= bonus.target_count {
                bonus.state = -3; // passed
                self.pending_bonus_rewards.push(bonus.reward as i32);
            }
        }
    }

    /// `BonusTracker::Service`: the tick of the bonus rules.  A rule past
    /// its time limit loses its progress and deactivates (the check reads
    /// failed).
    fn service_bonuses(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        for bonus in &mut self.bonuses {
            if bonus.state != -2 {
                continue;
            }
            if bonus.time_limit != -1 {
                let elapsed = self.tick.wrapping_sub(bonus.start_time);
                if elapsed > bonus.time_limit as u32 {
                    bonus.current_count = 0;
                    bonus.state = -4;
                }
            }
        }
    }

    /// The rewards of the bonuses that passed this tick; the game adds
    /// them to the player's score (`mpScores->mPlayer->AddScore`).
    pub fn take_bonus_rewards(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.pending_bonus_rewards)
    }

    /// `Hud_Pager_C_Array::CreateTimer` (`Hud.cpp:2044`): the first pager
    /// whose timer is off and that shows no counter takes the timer
    /// (`30 * seconds` ticks).  Returns the pager id, or -1 when none is
    /// free.
    pub fn create_timer(&mut self, seconds: i32) -> i32 {
        for (id, pager) in self.pagers.iter_mut().enumerate() {
            if pager.timer < 0 && pager.counter.is_none() {
                pager.timer = 30 * seconds;
                return id as i32;
            }
        }
        -1
    }

    /// `Hud_Pager_C_Array::AddOnScreenCounter` (`Hud.cpp:2060`): bind the
    /// script counter at `counter_idx` to a pager - preferably one whose
    /// timer runs (so timer and counter draw together), otherwise the
    /// first pager without a counter.  Returns the pager id, or -1 when
    /// every pager already shows a counter (the engine would index -1;
    /// the rebuild draws nothing instead).
    pub fn add_on_screen_counter(&mut self, counter_idx: usize) -> i32 {
        let mut target: i32 = -1;
        for (id, pager) in self.pagers.iter().enumerate() {
            if pager.counter.is_none() && (pager.timer >= 0 || target == -1) {
                target = id as i32;
            }
        }
        if target >= 0 {
            self.pagers[target as usize].counter = Some(counter_idx);
        }
        target
    }

    /// `Hud_Pager_C_Array::ClearPager` (`Hud.cpp:2078`): the timer goes
    /// off and the counter unbinds (the engine also releases the pager's
    /// sound object; the rebuild has none).  An out-of-range id is
    /// ignored.
    pub fn clear_pager(&mut self, id: i32) {
        if let Some(pager) = self.pagers.get_mut(id as usize) {
            pager.timer = -1;
            pager.counter = None;
        }
    }

    /// `Hud_Pager_C_Array::ClearClockOnly` (`Hud.cpp:2095`): only the
    /// timer goes off; a bound counter stays.
    pub fn clear_clock_only(&mut self, id: i32) {
        if let Some(pager) = self.pagers.get_mut(id as usize) {
            pager.timer = -1;
        }
    }

    /// `Hud_Pager_C_Array::ClearCounterOnly` (`Hud.cpp:2110`): only the
    /// counter unbinds; the timer stays.
    pub fn clear_counter_only(&mut self, id: i32) {
        if let Some(pager) = self.pagers.get_mut(id as usize) {
            pager.counter = None;
        }
    }

    /// `Hud_Pager_C_Array::AddTime` (`Hud.cpp:2100`): add ticks to a
    /// pager's timer.
    pub fn add_pager_time(&mut self, id: i32, ticks: i32) {
        if let Some(pager) = self.pagers.get_mut(id as usize) {
            pager.timer += ticks;
        }
    }

    /// `Hud_Pager::Service` (`Hud.cpp:1860`), per tick: a running timer
    /// counts down, and when it expires the bound counter unbinds too.
    fn service_pagers(&mut self) {
        for pager in &mut self.pagers {
            if pager.timer < 0 {
                continue;
            }
            pager.timer -= 1;
            if pager.timer == -1 {
                pager.counter = None;
            }
        }
    }

    /// The pagers with their counters resolved to the counters' current
    /// values, for the HUD to draw (`DrawPagers`).
    pub fn pagers_display(&self) -> [PagerDisplay; 4] {
        self.pagers.map(|pager| PagerDisplay {
            timer: pager.timer,
            counter: pager.counter.map(|idx| self.read_counter(idx)),
        })
    }

    /// The zone of `zone_type` at the tile (`GetZoneAtPosOfType`).
    fn zone_at(&self, x: f32, y: f32, zone_type: u8) -> Option<&VMZone> {
        self.zones
            .iter()
            .find(|z| z.zone_type == zone_type && z.contains(x, y))
    }

    /// The engine's zone-name match (`_strnicmp(zone->mName, name,
    /// zone->mNameLength)`): the script's name starts with the zone's
    /// name, case-insensitive.
    fn zone_name_matches(zone_name: &str, name: &str) -> bool {
        name.to_lowercase().starts_with(&zone_name.to_lowercase())
    }

    /// The briefs the scripts queued (the GXT keys, decimal text ids, each
    /// with the heading of its mission); the game takes them, resolves them,
    /// shows them at the bottom of the screen and keeps them on the Briefs
    /// screen under their heading.
    pub fn take_briefs(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.pending_briefs)
    }

    /// The mission messages the scripts queued (`DISPLAY_MESSAGE`): the
    /// GXT keys the game resolves and shows centred on the big font.
    pub fn take_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_messages)
    }

    /// A mission script the game preloaded (`LoadSubScripts`), by name.
    pub fn add_mission(&mut self, name: &str, mission: MissionScript) {
        self.missions.insert(name.to_string(), mission);
    }

    /// The mission the last `LAUNCH_MISSION` loaded (`mStr` of the thread),
    /// for the tests and the retry checkpoint.
    pub fn launched_mission(&self) -> Option<&str> {
        self.threads
            .iter()
            .filter(|t| t.active)
            .map(|t| t.mission_name.as_str())
            .find(|name| !name.is_empty())
    }

    /// The name of the string table entry `id` (`FindStringById`,
    /// `ScriptManager.cpp:113-128`).
    fn find_string(&self, id: u16) -> Option<&str> {
        self.strings
            .iter()
            .find(|entry| entry.str_id as u16 == id)
            .map(|entry| entry.name.as_str())
    }

    /// The morphs the phone opcodes queued (`PoolGiveAndMarkDone` /
    /// `PoolGiveAndQueueObjectType`): the variable index of the phone and
    /// what it becomes.  The game takes them and morphs the objects.
    pub fn take_phone_morphs(&mut self) -> Vec<(u16, PhoneMorph)> {
        std::mem::take(&mut self.pending_phone_morphs)
    }

    /// Queue a morph of the phone at the variable `obj_var`.
    fn queue_morph(&mut self, obj_var: u16, morph: PhoneMorph) {
        self.pending_phone_morphs.push((obj_var, morph));
    }

    /// Whether a phone trigger stands for the phone variable `obj_var`.
    pub fn has_phone_trigger(&self, obj_var: u16) -> bool {
        self.phone_triggers.iter().any(|tr| tr.obj_var == obj_var)
    }

    /// `ScriptManager::AnswerPhone` (`ScriptManager.cpp:824-851`): the
    /// player touched the phone object at the variable `obj_var`.
    ///
    /// * a `THREAD_DECLARE4` trigger spawns its thread at the start command;
    /// * an `ANSWER_PHONE` trigger has its `mAnswered` set (the thread
    ///   polling with `CHECK_PHONE` wakes).
    ///
    /// Returns whether a trigger answered.
    pub fn answer_phone(&mut self, obj_var: u16) -> bool {
        let Some(trigger) = self
            .phone_triggers
            .iter()
            .find(|tr| tr.obj_var == obj_var)
            .copied()
        else {
            return false;
        };
        let Some(hdr) = self.header(trigger.cmd as usize) else {
            return false;
        };
        match hdr.kind {
            ANSWER_PHONE => {
                // `mAnswered` is the byte at 0x12 of the ANSWER_PHONE
                // command (`SCR_ANSWER_PHONE`, ScriptThread.hpp:712-720).
                if let Some(off) = self.base_pointer(trigger.cmd as usize) {
                    if off + 0x12 < self.script_data.len() {
                        self.script_data[off + 0x12] = 1;
                    }
                }
                true
            }
            THREAD_DECLARE4 => {
                // The port spawns the thread of the trigger (the original
                // spawns the mission thread this way too).
                if let Some(start) = trigger.start_cmd {
                    if let Some(t) = self.allocate_thread() {
                        self.init_thread(t, 0, start);
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// Find the trigger a phone opcode at `cmd_idx` answers by its object
    /// variable (the `mIndex` operand of the command).
    fn phone_trigger_of(&self, obj_var: u16) -> Option<PhoneTrigger> {
        self.phone_triggers
            .iter()
            .find(|tr| tr.obj_var == obj_var)
            .copied()
    }

    /// The `mAnswered` byte of the trigger command (`SCR_ANSWER_PHONE`
    /// at 0x12).
    fn answered_of(&self, trigger: &PhoneTrigger) -> u8 {
        self.base_pointer(trigger.cmd as usize)
            .and_then(|off| self.script_data.get(off + 0x12).copied())
            .unwrap_or(0)
    }

    // --- the program image -------------------------------------------------

    /// The offset of the command at the base-pointer index `idx`
    /// (`GetBasePointer`, `ScriptManager.cpp:710-718`: index 0 is NULL and
    /// an offset out of the data is NULL too).
    fn base_pointer(&self, idx: usize) -> Option<usize> {
        let off = *self.base_pointers.get(idx)? as usize;
        (off != 0 && off + 8 <= self.script_data.len()).then_some(off)
    }

    /// The header of the command at the base-pointer index `idx`.
    fn header(&self, idx: usize) -> Option<Header> {
        let off = self.base_pointer(idx)?;
        let d = &self.script_data[off..off + 8];
        Some(Header {
            cmd_this: i16::from_le_bytes([d[0], d[1]]),
            kind: u16::from_le_bytes([d[2], d[3]]),
            cmd_next: i16::from_le_bytes([d[4], d[5]]),
            return_value: i16::from_le_bytes([d[6], d[7]]),
        })
    }

    /// The `u16` operand at `cmd_off + delta`.
    fn u16_at(&self, cmd_off: usize, delta: usize) -> Option<u16> {
        let d = self.script_data.get(cmd_off + delta..cmd_off + delta + 2)?;
        Some(u16::from_le_bytes([d[0], d[1]]))
    }

    /// The `i16` operand at `cmd_off + delta`.
    fn i16_at(&self, cmd_off: usize, delta: usize) -> Option<i16> {
        self.u16_at(cmd_off, delta).map(|v| v as i16)
    }

    /// The `u8` operand at `cmd_off + delta`.
    fn u8_at(&self, cmd_off: usize, delta: usize) -> Option<u8> {
        self.script_data.get(cmd_off + delta).copied()
    }

    /// Write the `i16` operand at `cmd_off + delta` (the delay storage of
    /// `DELAY`/`DELAY_HERE` lives in the command's own `mSigned1`).
    fn write_i16_at(&mut self, cmd_off: usize, delta: usize, value: i16) {
        if cmd_off + delta + 2 <= self.script_data.len() {
            self.script_data[cmd_off + delta..cmd_off + delta + 2]
                .copy_from_slice(&value.to_le_bytes());
        }
    }

    /// The `s32` at `cmd_off + delta`.
    fn s32_at(&self, cmd_off: usize, delta: usize) -> Option<i32> {
        let d = self.script_data.get(cmd_off + delta..cmd_off + delta + 4)?;
        Some(i32::from_le_bytes([d[0], d[1], d[2], d[3]]))
    }

    /// The `Fix16` (16.14 fixed point) at `cmd_off + delta`, in tiles.
    fn fix16_at(&self, cmd_off: usize, delta: usize) -> Option<f32> {
        self.s32_at(cmd_off, delta).map(|raw| raw as f32 / 16384.0)
    }

    /// The byte offset of the counter `s32` of the command at the
    /// base-pointer index `idx` (`SCR_POINTER::mCounter` at offset `0x8`).
    fn counter_offset(&self, idx: usize) -> Option<usize> {
        self.base_pointer(idx)
            .and_then(|off| (off + 8 + 4 <= self.script_data.len()).then_some(off + 8))
    }

    /// The value of the counter at the base-pointer index `idx`.
    fn read_counter(&self, idx: usize) -> i32 {
        self.counter_offset(idx).map_or(0, |off| self.read_s32(off))
    }

    fn read_s32(&self, off: usize) -> i32 {
        if off + 4 > self.script_data.len() {
            return 0;
        }
        i32::from_le_bytes([
            self.script_data[off],
            self.script_data[off + 1],
            self.script_data[off + 2],
            self.script_data[off + 3],
        ])
    }

    /// Write the counter at the base-pointer index `idx`.
    fn write_counter(&mut self, idx: usize, value: i32) {
        if let Some(off) = self.counter_offset(idx) {
            self.script_data[off..off + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    // --- the level boot ----------------------------------------------------

    /// `ScriptManager::StartLevelThread` (`ScriptManager.cpp:512-530`):
    /// run the declaration pass once, then start the level thread at the
    /// `LEVELSTART` command.
    pub fn start_level(&mut self) {
        self.declaration_pass();
        let Some(idx) = (1..BASE_POINTERS).find_map(|idx| {
            self.header(idx)
                .filter(|h| h.kind == LEVELSTART)
                .map(|_| idx)
        }) else {
            // The engine ends with a fatal error when the script has no
            // LEVELSTART; the rebuild simply starts no thread.
            return;
        };
        if let Some(t) = self.allocate_thread() {
            self.init_thread(t, 0, idx as u16);
        }
    }

    /// The declaration pass (`ScriptThread::ExecOpCode`,
    /// `ScriptThread.cpp:1545-1729`), restricted to the mission binding:
    /// it scans the base pointers 1..5999 and binds the mission flag, the
    /// gang flags, the totals, the passed/failed flags, the finish score
    /// and the death bases.  The entity, zone, gang and crane declarations
    /// are read by the rebuild's own script layer (`scr.rs`), so the VM
    /// leaves them to it.
    fn declaration_pass(&mut self) {
        for idx in 1..BASE_POINTERS {
            let Some(hdr) = self.header(idx) else {
                continue;
            };
            let Some(off) = self.base_pointer(idx) else {
                continue;
            };
            // The flag operand is the index of the counter command the
            // flag aliases; the flag is the byte offset of its `s32`.  The
            // offset is computed first (the borrow ends) so the binding can
            // be stored.
            match hdr.kind {
                // DECLARE_MISSION (240) and DEC_GANG_1/2/3_FLAG (429-431):
                // the flag counter is `mUnsigned2` at 0xA.
                240 => {
                    if let Some(c) = self.u16_at(off, 0xA) {
                        if let Some(coff) = self.counter_offset(c as usize) {
                            self.mission_flag = Some(coff);
                        }
                    }
                }
                429..=431 => {
                    let g = (hdr.kind - 429) as usize;
                    if let Some(c) = self.u16_at(off, 0xA) {
                        if let Some(coff) = self.counter_offset(c as usize) {
                            self.gang_flags[g] = Some(coff);
                        }
                    }
                }
                // PASSED_FLAG (346), 1/2/3_PASSED_FLAG (347-349),
                // SECRETS_PASSED (389), SECRETS_FAILED (390): the counter
                // is `mUnsigned1` at 0x8.
                346..=349 => {
                    let p = (hdr.kind - 346) as usize;
                    if let Some(c) = self.u16_at(off, 0x8) {
                        if let Some(coff) = self.counter_offset(c as usize) {
                            self.passed_flags[p] = Some(coff);
                        }
                    }
                }
                389 => {
                    if let Some(c) = self.u16_at(off, 0x8) {
                        if let Some(coff) = self.counter_offset(c as usize) {
                            self.secrets_passed = Some(coff);
                        }
                    }
                }
                390 => {
                    if let Some(c) = self.u16_at(off, 0x8) {
                        if let Some(coff) = self.counter_offset(c as usize) {
                            self.secrets_failed = Some(coff);
                        }
                    }
                }
                // TOTAL_MISSIONS (344), TOTAL_SECRETS (345),
                // GANG_1/2/3_MISSION_TOTAL (386-388): the value is
                // `mSigned2` at 0xA.
                344 => self.total_missions = self.i16_at(off, 0xA).unwrap_or(0) as i32,
                345 => self.total_secrets = self.i16_at(off, 0xA).unwrap_or(0) as i32,
                386..=388 => {
                    let g = (hdr.kind - 386) as usize;
                    self.gang_totals[g] = self.i16_at(off, 0xA).unwrap_or(0) as i32;
                }
                // FINISH_SCORE (343): the value is `mS32` at 0x8.
                343 => self.finish_score = self.s32_at(off, 0x8).unwrap_or(0),
                // DEC_DEATH_BASE_1/2/3 (435-437): the value is
                // `mUnsigned3` at 0xC.
                435..=437 => {
                    let g = (hdr.kind - 435) as usize;
                    self.death_bases[g] = self.u16_at(off, 0xC).unwrap_or(0) as i16;
                }
                // THREAD_DECLARE4 (213): the phone thread trigger
                // (`Handle_THREAD_DECLARE4` -> `AddPhoneThread`).  The start
                // command is at 0xE, the phone variable at 0x12
                // (`SCR_THREAD`).  The engine registers it only when the char
                // and the phone resolve; the VM has no entity handles yet, so
                // it registers by the phone variable alone.
                213 => {
                    let start_cmd = self.u16_at(off, 0xE);
                    let obj_var = self.u16_at(off, 0x12).unwrap_or(0);
                    self.phone_triggers.push(PhoneTrigger {
                        obj_var,
                        cmd: idx as u16,
                        start_cmd,
                    });
                    // `PoolGiveAndMarkDone` on the phone: it advances to its
                    // ringing definition.
                    self.queue_morph(obj_var, PhoneMorph::Ringing);
                }
                // THREAD_DECLARE2 (211), THREAD_DECLARE3 (212),
                // THREAD_DECLARE5 (214) and CHAR_AREA_ANY_MEANS (434):
                // the car/area thread triggers
                // (`Handle_THREAD_DECLARE2` -> `AddCarThread`,
                // `Handle_THREAD_DECLARE3`/`5` -> `AddThreadTrigger`).
                // The engine registers each only when its char resolves;
                // the VM has no entity handles at declaration time, so it
                // registers by variable (like the phone trigger above)
                // and the tick service checks the snapshot.
                211 | 212 | 214 | 434 => {
                    if let Some(trigger) = self.declaration_trigger(idx) {
                        self.thread_triggers.push(trigger);
                    }
                }
                _ => {}
            }
        }
    }

    /// The thread trigger the declaration at `idx` registers
    /// (`Handle_THREAD_DECLARE2`/`3`/`5`, `CHAR_AREA_ANY_MEANS`): its start
    /// command at 0xE and its kind's fields (`SCR_THREAD` /
    /// `SCR_CHAR_AREA_ANY`).  Armed, as the engine registers it.
    fn declaration_trigger(&self, idx: usize) -> Option<ThreadTrigger> {
        let hdr = self.header(idx)?;
        let off = self.base_pointer(idx)?;
        let start_cmd = self.u16_at(off, 0xE)?;
        let kind = match hdr.kind {
            211 => ThreadTriggerKind::CarEnter {
                char_var: self.u16_at(off, 0x10)?,
                car_var: self.u16_at(off, 0x12)?,
            },
            212 => ThreadTriggerKind::AreaOnFoot {
                char_var: self.u16_at(off, 0x10)?,
                // The engine builds the rectangle from the tile: its
                // centre (+0.5) with half-tile extents.
                x: self.u8_at(off, 0x12)? as f32 + 0.5,
                y: self.u8_at(off, 0x13)? as f32 + 0.5,
                half_w: 0.25,
                half_h: 0.25,
            },
            214 => ThreadTriggerKind::AreaOnFoot {
                char_var: self.u16_at(off, 0x24)?,
                x: self.fix16_at(off, 0x10)?,
                y: self.fix16_at(off, 0x14)?,
                half_w: self.fix16_at(off, 0x1C)? / 2.0,
                half_h: self.fix16_at(off, 0x20)? / 2.0,
            },
            434 => ThreadTriggerKind::AreaAnyMeans {
                char_var: self.u16_at(off, 0x24)?,
                x: self.fix16_at(off, 0x10)?,
                y: self.fix16_at(off, 0x14)?,
                half_w: self.fix16_at(off, 0x1C)? / 2.0,
                half_h: self.fix16_at(off, 0x20)? / 2.0,
            },
            _ => return None,
        };
        Some(ThreadTrigger {
            cmd: idx as u16,
            start_cmd,
            kind,
            armed: true,
        })
    }

    /// Service the thread triggers against the entity snapshot
    /// (`CarThreadTriggers::CheckThreadTrigger` on the touch points, and
    /// `TriggerCarThread` when a char boards its car): an armed trigger
    /// whose char meets its condition fires - it disarms and its thread
    /// spawns (`SpawnThread(start, 0)`).  The height level of an area
    /// trigger is not matched, the locate-char simplification.
    pub fn service_thread_triggers(&mut self) {
        let inside = |x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32| {
            (x - cx).abs() <= hw && (y - cy).abs() <= hh
        };
        let mut fired: Vec<(u16, u16)> = Vec::new();
        for trigger in &self.thread_triggers {
            if !trigger.armed {
                continue;
            }
            let hit = match trigger.kind {
                ThreadTriggerKind::CarEnter { char_var, car_var } => self
                    .entity(char_var)
                    .is_some_and(|e| e.kind == EntityKind::Char && e.in_car == Some(car_var)),
                ThreadTriggerKind::AreaOnFoot {
                    char_var,
                    x,
                    y,
                    half_w,
                    half_h,
                } => self.entity(char_var).is_some_and(|e| {
                    e.kind == EntityKind::Char
                        && e.in_car.is_none()
                        && inside(e.x, e.y, x, y, half_w, half_h)
                }),
                ThreadTriggerKind::AreaAnyMeans {
                    char_var,
                    x,
                    y,
                    half_w,
                    half_h,
                } => self.entity(char_var).is_some_and(|e| {
                    e.kind == EntityKind::Char && inside(e.x, e.y, x, y, half_w, half_h)
                }),
            };
            if hit {
                fired.push((trigger.cmd, trigger.start_cmd));
            }
        }
        for (cmd, start_cmd) in fired {
            if let Some(trigger) = self.thread_triggers.iter_mut().find(|t| t.cmd == cmd) {
                trigger.armed = false;
            }
            if let Some(t) = self.allocate_thread() {
                self.init_thread(t, 0, start_cmd);
            }
        }
    }

    /// `IsOnMission()` (`ScriptManager.hpp:625-628`): the bound mission
    /// flag counter stands non-zero.
    pub fn is_on_mission(&self) -> bool {
        self.mission_flag.is_some_and(|off| self.read_s32(off) != 0)
    }

    /// Whether the declaration pass bound a mission flag (a script with a
    /// `DECLARE_MISSION`).
    pub fn mission_flag_bound(&self) -> bool {
        self.mission_flag.is_some()
    }

    /// The church save points of the script (`FindChurches` in the
    /// port's minimap, `port/src/minimap_data.cpp`): the areas of a
    /// `THREAD_DECLARE5` whose thread's first commands save the game
    /// (`DO_SAVE_GAME` among the first four of the thread chain), at
    /// the area's centre - the touch point of the trigger.
    pub fn church_positions(&self) -> Vec<(f32, f32)> {
        let mut churches = Vec::new();
        for idx in 1..self.base_pointers.len() {
            let Some(hdr) = self.header(idx) else {
                continue;
            };
            if hdr.kind != 214 {
                continue;
            }
            let Some(off) = self.base_pointer(idx) else {
                continue;
            };
            let (Some(x), Some(y), Some(start)) = (
                self.fix16_at(off, 0x10),
                self.fix16_at(off, 0x14),
                self.u16_at(off, 0xE),
            ) else {
                continue;
            };
            let mut next = start as i16;
            let mut saves = false;
            for _ in 0..4 {
                if next <= 0 {
                    break;
                }
                let Some(step) = self.header(next as usize) else {
                    break;
                };
                if step.kind == 438 {
                    saves = true;
                    break;
                }
                next = step.cmd_next;
            }
            if saves {
                churches.push((x, y));
            }
        }
        churches
    }

    /// The totals the declaration pass bound (the pause-screen statistics,
    /// Phase 3).
    pub fn totals(&self) -> (i32, i32, [i32; 3]) {
        (self.total_missions, self.total_secrets, self.gang_totals)
    }

    /// The job statistics of the pause screen (`Hud::DrawPauseSection`,
    /// `Hud.cpp:3355-3437`): the passed counters and the totals the
    /// declaration pass bound, read live from the script data.
    pub fn job_stats(&self) -> JobStats {
        let read = |slot: Option<usize>| slot.map_or(0, |off| self.read_s32(off));
        JobStats {
            finish_score: self.finish_score,
            passed: read(self.passed_flags[0]),
            total_missions: self.total_missions,
            gang_passed: [
                read(self.passed_flags[1]),
                read(self.passed_flags[2]),
                read(self.passed_flags[3]),
            ],
            gang_totals: self.gang_totals,
            secrets_passed: read(self.secrets_passed),
            total_secrets: self.total_secrets,
        }
    }

    /// Whether a kill frenzy runs now (`ScriptManager::
    /// IsKillFrenzyActive`): the save is refused while one does, like
    /// while a mission does.
    pub fn is_kill_frenzy_active(&self) -> bool {
        self.kill_frenzy_active
    }

    /// The mission the last `LAUNCH_MISSION` loaded, by name - the name
    /// the save shows as the mission of the slot.  `None` when no
    /// mission ran yet.
    pub fn last_mission_name(&self) -> Option<&str> {
        (!self.last_launched_mission.is_empty()).then_some(self.last_launched_mission.as_str())
    }

    /// The GXT id of the title of the last launched mission - the id of its
    /// first `DISPLAY_MESSAGE` (the "TUTORIAL!" of `wil_tra`, GXT id 1952).
    /// The save shows the text of this id as the mission of the slot.
    /// `None` when no mission ran yet or its first message has not fired.
    pub fn last_mission_title_gxt(&self) -> Option<u16> {
        self.mission_title_gxt
    }

    /// The passed counters for the save: `*mPassedFlag` of every slot
    /// (the total and the per-gang counters of the `pmiss`/`pgmiss`
    /// sections) and `*mSecretsPassed` (the kill frenzies of the `psec`
    /// section), read live from the script data the way [`Self::
    /// job_stats`] reads them.  An unbound counter saves as 0.
    pub fn passed_state(&self) -> (Vec<i32>, i32) {
        let read = |slot: Option<usize>| slot.map_or(0, |off| self.read_s32(off));
        (
            self.passed_flags.iter().map(|&slot| read(slot)).collect(),
            read(self.secrets_passed),
        )
    }

    /// The saved passed counters read back (the load side of [`Self::
    /// passed_state`]): every bound counter takes its saved value, the
    /// way `LoadScriptCounters` reads the saved counters back.  The
    /// stats screen and the mission logic then see the progress of the
    /// save.
    pub fn restore_passed_state(&mut self, passed: &[i32], secrets: i32) {
        // The slots are copied out first: the counters are written
        // through `&mut self` while the slots are read.
        let slots = self.passed_flags;
        for (slot, &value) in slots.iter().zip(passed.iter()) {
            if let Some(off) = slot {
                self.write_s32_at(*off, value);
            }
        }
        if let Some(off) = self.secrets_passed {
            self.write_s32_at(off, secrets);
        }
    }

    /// The saved script counters (`ScriptManager::SaveScriptCounters`,
    /// `ScriptManager.cpp:276-304`): for every `COUNTER_SAVE` (275) /
    /// `COUNTER_SET_SAVE` (276) command, its key (`mCmdThis`) and its
    /// current value (the `s32` at its slot, kept as `s16`).  At most 300
    /// (the engine's array - a script with more would overflow it there).
    pub fn save_counters(&self) -> Vec<(u16, i16)> {
        let mut saved = Vec::with_capacity(MAX_SAVED_COUNTERS);
        for idx in 1..BASE_POINTERS {
            if saved.len() >= MAX_SAVED_COUNTERS {
                break;
            }
            let Some(hdr) = self.header(idx) else {
                continue;
            };
            if hdr.kind == 275 || hdr.kind == 276 {
                saved.push((hdr.cmd_this as u16, self.read_counter(idx) as i16));
            }
        }
        saved
    }

    /// Restore the saved script counters (`LoadScriptCounters`): every
    /// saved pair whose key is a command of this script reads back into
    /// that command's counter slot.
    pub fn load_counters(&mut self, pairs: &[(u16, i16)]) {
        if pairs.is_empty() {
            return;
        }
        for idx in 1..BASE_POINTERS {
            let Some(hdr) = self.header(idx) else {
                continue;
            };
            if let Some(&(_, value)) = pairs.iter().find(|&&(key, _)| key == hdr.cmd_this as u16) {
                self.write_counter(idx, value as i32);
            }
        }
    }

    /// The variables of the phones killed for good (`SET_PHONE_DEAD`), in
    /// the order they died - the save bits of the engine
    /// (`mCarAndScriptData.mFlags` over `mPhoneIds`), kept as the list.
    pub fn dead_phones(&self) -> Vec<u16> {
        self.dead_phone_vars.clone()
    }

    /// Restore the phones killed for good (`RestoreAnsweredPhones`,
    /// `ScriptManager.cpp:320-332`): each morphs to the dead phone and its
    /// trigger is removed.
    pub fn restore_dead_phones(&mut self, vars: &[u16]) {
        for &var in vars {
            self.phone_triggers.retain(|tr| tr.obj_var != var);
            self.queue_morph(var, PhoneMorph::Dead);
            if !self.dead_phone_vars.contains(&var) {
                self.dead_phone_vars.push(var);
            }
        }
    }

    // --- the threads -------------------------------------------------------

    /// Take a free thread slot (`Pool::Allocate`).
    fn allocate_thread(&mut self) -> Option<usize> {
        let t = self.threads.iter().position(|th| !th.active)?;
        let id = self.next_thread_id;
        self.next_thread_id = self.next_thread_id.wrapping_add(1);
        self.threads[t] = Thread {
            active: true,
            thread_id: id,
            ..Thread::empty()
        };
        Some(t)
    }

    /// `InitThread` (`ScriptThread.cpp:7733-7743`).
    fn init_thread(&mut self, t: usize, flags: u8, start_cmd: u16) {
        let th = &mut self.threads[t];
        th.active = true;
        th.next_cmd = start_cmd;
        th.flags = flags;
        th.phone_timer = 0;
        th.cmd_initialised = false;
        th.exec_flag = 0;
        th.cond_result = 0;
        th.stopped = false;
        th.gosub.clear();
        th.mission_depth = 0;
    }

    /// The number of threads that run now.
    pub fn active_thread_count(&self) -> usize {
        self.threads.iter().filter(|th| th.active).count()
    }

    /// `ScriptManager::ExecuteScriptThreads` (`ScriptManager.cpp:720-737`):
    /// step every live thread once; a thread that reached the end of the
    /// script (or was stopped) is freed.
    pub fn tick(&mut self) {
        self.tick_inner(false);
    }

    /// One frame with the player's state
    /// (`ScriptManager::ExecuteScriptThreads`): `player_down` is the local
    /// player wasted or busted at the death countdown of 2 - the trigger of
    /// `MissionFailOnDeathOrArrest`.
    pub fn tick_with_player_down(&mut self, player_down: bool) {
        self.tick_inner(player_down);
    }

    fn tick_inner(&mut self, player_down: bool) {
        // `BonusTracker::Service`: the tick stamps the rules' start times
        // and expires the ones past their time limit.
        self.service_bonuses();
        // `Hud_Pager_C_Array::UpdatePagers`: the pagers' timers count down.
        self.service_pagers();
        let mut freed = Vec::new();
        for t in 0..MAX_THREADS {
            if !self.threads[t].active {
                continue;
            }
            if self.pool_update(t, player_down) {
                freed.push(t);
            }
        }
        for t in freed {
            self.threads[t].active = false;
            self.threads[t].gosub.clear();
            self.threads[t].mission_depth = 0;
        }
        // `ExecuteScriptThreads` clears the model-check flag at its end
        // (`ScriptManager.cpp:736`): a destruction noted between passes
        // is seen by this pass, then forgotten.
        self.model_check_destroyed = false;
    }

    /// The failure of the mission on the death or the arrest of the player
    /// (`ScriptThread::MissionFailOnDeathOrArrest_510860`,
    /// `ScriptThread.cpp:130-186`), checked on every `PoolUpdate` before the
    /// opcode runs: with the death/arrest state armed and the mission flag
    /// standing at 1, a wasted or busted player unwinds the thread to
    /// GOSUB depth 2 and one more frame, shows the failure brief (the gang
    /// death base plus a roll of 0..5, or 8001 without a gang mission) and
    /// the `mfail` message, plays the fail voice, clears the flag and
    /// latches `mDeathArrestFlag` (tested by `CHECK_DEATH_ARR`).
    ///
    /// The objective-54 split of the engine (a ped whose objective is
    /// `call_police_car_54` adds 5 to the message) is not modelled: the
    /// rebuild's player has no script objective, so the message offset is
    /// always 0.  The player graphic reset of the engine is not modelled
    /// either (the rebuild's player sprite set is fixed).
    fn mission_fail_check(&mut self, t: usize, player_down: bool) {
        if self.death_arr_state == 0 || !player_down {
            return;
        }
        let Some(flag_off) = self.mission_flag else {
            return;
        };
        if self.read_s32(flag_off) != 1 {
            return;
        }
        // The unwind: discard the frames down to depth 2, then pop one
        // more (Handle_RETURN).  The mission is over by force, so the
        // thread is out of it - the failure brief that follows is queued
        // without a mission heading.
        while self.threads[t].gosub.len() > 2 {
            self.threads[t].gosub.pop();
        }
        match self.threads[t].gosub.pop() {
            None => self.end_cmd(t),
            Some(frame) => {
                self.threads[t].cond_result = frame.cond_result;
                self.jump_to_cmd(t, frame.return_cmd);
            }
        }
        self.threads[t].mission_depth = 0;
        // The failure message id.
        let roll = self.rng_below(5);
        let gang = (0..3).find(|&g| self.gang_flags[g].is_some_and(|off| self.read_s32(off) == 1));
        let msg_id = match gang {
            Some(g) => self.death_bases[g] as i32 + roll,
            None => 8001,
        };
        self.pending_briefs.clear();
        self.push_brief(t, msg_id);
        // `ShowMessage(Find("mfail"), important_3)` (ScriptThread.cpp:179):
        // the failure notice is the centred message overlay, not a brief.
        self.pending_messages.push("mfail".to_string());
        self.pending_voices.push(23);
        self.write_s32_at(flag_off, 0);
        self.death_arrest_flag = true;
    }

    /// `gRng.get_uint8(n)` (`ScriptManager.cpp`): the engine's stream is not
    /// part of the save, so a small LCG of this VM is enough.
    fn rng_below(&mut self, n: u32) -> i32 {
        self.rng_state = self
            .rng_state
            .wrapping_mul(1_103_515_245)
            .wrapping_add(12_345);
        ((self.rng_state >> 16) % n) as i32
    }

    /// Write the `s32` at the raw script-data offset `off`.
    fn write_s32_at(&mut self, off: usize, value: i32) {
        if off + 4 <= self.script_data.len() {
            self.script_data[off..off + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    /// `ScriptThread::PoolUpdate` (`ScriptThread.cpp:7670-7731`): one
    /// frame of a thread.  Returns whether the thread is done (freed).
    fn pool_update(&mut self, t: usize, player_down: bool) -> bool {
        if self.threads[t].stopped {
            return true;
        }
        let Some(hdr) = self.header(self.threads[t].next_cmd as usize) else {
            // The engine logs "accessing nonexistant mission line" and
            // walks on; the rebuild ends the thread rather than panic.
            self.end_cmd(t);
            return true;
        };
        self.mission_fail_check(t, player_down);
        if hdr.kind == START_EXEC {
            // The EXEC region runs to completion in one frame
            // (`do { PreExecOpCode(); } while (mExecFlag > 0)`); the bound
            // keeps an unclosed region from spinning.
            for _ in 0..BASE_POINTERS {
                self.pre_exec(t);
                if self.threads[t].exec_flag <= 0 || self.threads[t].next_cmd == THREAD_DONE {
                    break;
                }
            }
        } else if hdr.return_value == 1 {
            // Inside a WHILE_EXEC block: the block commands (marked with
            // `mReturnValue == 1`) run in this one frame until the block
            // ends or the thread does.
            for _ in 0..BASE_POINTERS {
                let current = self.threads[t].next_cmd;
                let current_rv = self.header(current as usize).map_or(0, |h| h.return_value);
                self.pre_exec(t);
                if current_rv != 1 || self.threads[t].next_cmd == THREAD_DONE {
                    break;
                }
                if self.threads[t].exec_flag != 0 {
                    break;
                }
            }
        } else {
            // Normally one command per frame.
            self.pre_exec(t);
        }
        let reached_end = self.threads[t].next_cmd == THREAD_DONE;
        self.threads[t].exec_flag = 0;
        reached_end
    }

    /// `ScriptThread::PreExecOpCode` (`ScriptThread.cpp:6922-7668`): run
    /// the command at the thread's `mNextCmd`.  An opcode the VM does not
    /// implement is skipped with `Next` (the engine's `default:`).
    fn pre_exec(&mut self, t: usize) {
        if self.threads[t].stopped {
            return;
        }
        let next_cmd = self.threads[t].next_cmd;
        let Some(hdr) = self.header(next_cmd as usize) else {
            self.end_cmd(t);
            return;
        };
        let Some(off) = self.base_pointer(next_cmd as usize) else {
            self.end_cmd(t);
            return;
        };
        match hdr.kind {
            LEVELSTART => self.op_level_start(t),
            LEVELEND => self.op_level_end(t),
            CREATE_THREAD => self.op_create_thread(t, off),
            STOP_THREAD => self.op_stop_thread(t),
            IF_JUMP => self.op_if_jump(t, off),
            NOT => self.op_not(t),
            GOSUB => self.op_gosub(t, off, hdr),
            START_EXEC => self.op_start_exec(t),
            STOP_EXEC => self.op_stop_exec(t),
            RETURN | MISSIONEND => self.op_return(t),
            // S_PLUS_I, S_MINUS_I and the comparisons against an immediate.
            79 | 82 | 86 | 88 | 90 | 92 | 94 => self.op_s_op_i(t, off, hdr.kind),
            // I_PLUS_S, I_MINUS_S.
            80 | 83 => self.op_i_op_s(t, off, hdr.kind),
            // S_PLUS_S, S_MINUS_S and the comparisons of two counters.
            81 | 84 | 87 | 89 | 91 | 93 | 95 => self.op_s_op_s(t, off, hdr.kind),
            // S_IS_S_MINUS_S, S_IS_S_PLUS_S, S_IS_S_DIV_S, _MULT_S, _MOD_S.
            308 | 309 | 337 | 338 | 339 => self.op_s_is_s_op_s(t, off, hdr.kind),
            // S_IS_S_MINUS_I, _PLUS_I, _DIV_I, _MULT_I, _MOD_I.
            332..=336 => self.op_s_is_s_op_i(t, off, hdr.kind),
            // INCREMENT, DECREMENT.
            96 => self.op_increment(t, off, true),
            97 => self.op_increment(t, off, false),
            // SET_COUNTER_INT.
            340 => self.op_set_counter_int(t, off),
            // The phone mission dispatch and the briefs (Phase 2).
            LAUNCH_MISSION => self.op_launch_mission(t, off),
            PHONE_TEMPLATE => self.op_phone_template(t, off),
            DO_EASY_PHONE => self.op_do_easy_phone(t, off),
            ANSWER_PHONE => self.op_answer_phone(t, off),
            CHECK_PHONE => self.op_check_phone(t, off),
            CHECK_PHONETIMER => self.op_check_phonetimer(t, off),
            STOP_PHONE_RING => self.op_stop_phone_ring(t, off),
            SET_PHONE_DEAD => self.op_set_phone_dead(t, off),
            // The end of a mission (Phase 3).
            FINISH_MISSION => self.op_finish_mission(t),
            FORCE_CLEANUP => self.op_force_cleanup(t, off),
            STORE_CAR_INFO => self.op_store_car_info(t, off),
            CHAR_INVINCIBLE | SET_STAY_IN_CAR | SET_USE_CAR_WEAPON | DEATH_ARR_STATE => {
                self.op_set_char_flags(t, off, hdr.kind)
            }
            CHECK_DEATH_ARR => self.op_check_death_arr(t),
            // The guidance arrows (Phase 4).
            POINT_ARROW_3D | LEVEL_END_ARROW2 => self.op_point_arrow_3d(t, off, hdr.kind),
            POINT_ARROW_AT | LEVEL_END_ARROW1 => self.op_point_arrow_at(t, off, hdr.kind),
            ARROW_COLOUR => self.op_arrow_colour(t, off),
            REMOVE_ARROW => self.op_remove_arrow(t, off),
            // The entity creation (Phase 5).
            CREATE_CHAR_2D | CREATE_CHAR_3D => self.op_create_char(t, off),
            k if CREATE_CAR.contains(&k) => self.op_create_car(t, off),
            k if CREATE_OBJ.contains(&k) => self.op_create_obj(t, off),
            // The char/car checks and commands (Phase 5).
            HAS_CHAR_DIED => self.op_has_char_died(t, off),
            IS_CHAR_IN_CAR => self.op_is_char_in_car(t, off),
            IS_CHAR_IN_MODEL => self.op_is_char_in_model(t, off),
            IS_CHAR_IN_ANY_CAR => self.op_is_char_in_any_car(t, off),
            IS_CAR_WRECKED => self.op_is_car_wrecked(t, off),
            CHECK_CAR_MODEL => self.op_check_car_model(t, off),
            CHECK_CAR_REMAP => self.op_check_car_remap(t, off),
            CHECK_CAR_BOTH => self.op_check_car_both(t, off),
            CAR_SUNK => self.op_car_sunk(t, off),
            EXPLODE_NO_RING2 => self.op_explode_no_ring(t, off),
            EXPLODE | EXPLODE_BUILDING | EXPLODE_ITEM | EXPLODE_LARGE1 | EXPLODE_LARGE2
            | EXPLODE_SMALL1 | EXPLODE_SMALL2 | EXPLODE_NO_RING1 => {
                self.op_explode(t, off, hdr.kind)
            }
            OPEN_DOOR => self.op_open_door(t, off),
            CLOSE_DOOR => self.op_close_door(t, off),
            SET_DOOR_AUTO => self.op_set_door_auto(t, off),
            SET_DOOR_MANUAL => self.op_set_door_manual(t, off),
            UPDATE_DOOR => self.op_update_door(t, off),
            START_BONUS1 | START_BONUS2 | START_BONUS3 | START_BONUS4 => {
                self.op_start_bonus(t, off)
            }
            CHECK_BONUS1 | CHECK_BONUS2 | CHECK_BONUS3 => self.op_check_bonus(t, off),
            BONUS_DECLARE => self.next(t),
            LIGHT_DECSET2 | CREATE_LIGHT1 => self.op_create_light(t, off, hdr.kind),
            ENABLE_THREAD => self.op_enable_thread(t, off),
            DISABLE_THREAD => self.op_disable_thread(t, off),
            IS_CHAR_OBJ_PASS => self.op_is_char_obj_pass(t, off),
            SET_CHAR_OBJ1 => self.op_set_char_obj1(t, off),
            SET_CHAR_OBJ2 => self.op_set_char_obj2(t, off),
            SET_CHAR_OBJ3 => self.op_set_char_obj3(t, off),
            CHAR_INTO_CAR => self.op_char_into_car(t, off),
            CLEAR_BRIEFS => self.op_clear_briefs(t),
            DISPLAY_TIMER => self.op_display_timer(t, off),
            CLEAR_TIMERS => self.op_clear_timers(t, off),
            ADD_ONSCREEN_COUNTER => self.op_add_on_screen_counter(t, off),
            CLEAR_COUNTER => self.op_clear_counter(t, off, CLEAR_COUNTER),
            CLEAR_CLOCK_ONLY => self.op_clear_counter(t, off, CLEAR_CLOCK_ONLY),
            ADD_TIME => self.op_add_time(t, off),
            START_BASIC_KF => self.op_start_basic_kf(t, off),
            DO_BASIC_KF => self.op_do_basic_kf(t, off),
            SET_ENTER_STATUS => self.op_set_player_controls(t, off, SET_ENTER_STATUS),
            SET_ALL_CONTROLS => self.op_set_player_controls(t, off, SET_ALL_CONTROLS),
            NO_CHARS_OFF_BUS => self.op_no_chars_off_bus(t, off),
            MAKE_CAR_DUMMY => self.op_make_car_dummy(t, off),
            SETUP_MODEL_CHECK => self.op_setup_model_check(t, off),
            MODEL_CHECK => self.op_model_check(t, off),
            PUT_CAR_ON_TRAILER => self.op_put_car_on_trailer(t, off),
            IS_TRAILER_ATT => self.op_is_trailer_att(t, off),
            ADD_SCORE1 => self.op_add_score1(t, off),
            ADD_SCORE2 => self.op_add_score2(t, off),
            CLEAR_WANTED_LEVEL => self.op_clear_wanted(t, off),
            ADD_MULTIPLIER => self.op_add_score_multiplier(t, off),
            SET_MODEL_WANTED => self.op_set_model_wanted(t, off),
            SET_CHAR_RESPECT => self.op_set_char_respect(t, off),
            CHANGE_RESPECT => self.op_change_respect(t, off, false),
            CHANGE_GANG_RESP => self.op_change_respect(t, off, true),
            SET_THREAT_REACT => self.op_set_threat(t, off, true),
            SET_THREAT_SEARCH => self.op_set_threat(t, off, false),
            CHAR_DO_NOTHING => self.op_char_do_nothing(t, off),
            ADD_CHAR_TO_GANG => self.op_add_char_to_gang(t, off),
            PED_GRAPHIC => self.op_ped_graphic(t, off),
            ADD_GROUP => self.op_add_group(t, off),
            ADD_CHAR_TO_GROUP | MAKE_LEADER => self.op_char_group(t, off, hdr.kind),
            IS_GROUP_IN_CAR => self.op_is_group_in_car(t, off),
            SET_GROUP_TYPE => self.op_set_group_type(t, off),
            DESTROY_GROUP => self.op_destroy_group(t, off),
            CHECK_NUM_ALIVE => self.op_check_num_alive(t, off),
            ADD_PATROL_POINT => self.op_add_patrol_point(t, off),
            SET_CHAR_SHOOT => self.next(t),
            CHAR_DRIVE_AGGR => self.op_set_drive_aggressive(t, off),
            CHAR_DRIVE_SPEED => self.op_set_run_speed(t, off),
            SET_CHAR_OBJ_FOLLOW => self.op_set_char_obj_follow(t, off),
            SET_CHAR_OCCUPATION => self.op_set_char_occupation(t, off),
            SPOTTED_PLAYER => self.op_spotted_player(t, off),
            LOC_SECOND_CHAR | LOC_SEC_CHAR_CAR | LOC_SEC_CHAR_ANY => {
                self.op_loc_sec_char(t, off, hdr.kind)
            }
            GET_CAR_FROM_CRANE => self.op_get_car_from_crane(t, off),
            ENABLE_CRANE | DISABLE_CRANE => self.op_crane_switch(t, off, hdr.kind == ENABLE_CRANE),
            CREATE_SOUND => self.op_create_sound(t, off),
            SET_FAV_CAR => self.op_set_fav_car(t, off),
            SET_AMBIENT => self.op_set_ambient(t, off),
            MAKE_MUGGERS => self.op_make_muggers(t, off),
            CHANGE_POLICE => self.op_change_police(t, off),
            DELETE_ITEM => self.op_delete_item(t, off),
            GIVE_WEAPON1 => self.op_give_weapon(t, off, GIVE_WEAPON1),
            GIVE_WEAPON2 => self.op_give_weapon(t, off, GIVE_WEAPON2),
            CAR_IN_AREA => self.op_car_in_area(t, off),
            LOCATE_CHAR_ANY | LOCATE_CHAR_ONFOOT | LOCATE_CHAR_BY_CAR => {
                self.op_locate_char(t, off, hdr.kind)
            }
            CHECK_OBJ_MODEL => self.op_check_obj_model(t, off),
            CHECK_SCORE => self.op_check_score(t, off),
            IS_CHAR_IN_GANG => self.op_is_char_in_gang(t, off),
            IS_CHAR_IN_ZONE => self.op_is_char_in_zone(t, off),
            IS_ITEM_ONSCREEN | ONSCREEN_ACCURACY => self.op_is_item_onscreen(t, off),
            DELAY_HERE => self.op_delay_here(t, off),
            DELAY => self.op_delay(t, off),
            CHECK_RESPECT_GREATER | CHECK_RESPECT_LESS | CHECK_RESPECT_IS => {
                self.op_check_respect(t, off, hdr.kind)
            }
            IS_CHAR_STUNNED => self.op_is_char_stunned(t, off),
            IS_CHAR_ARRESTED => self.op_is_char_arrested(t, off),
            IS_CHAR_HORN => self.op_is_char_horn(t, off),
            CAR_BULLETPROOF | CAR_ROCKETPROOF | CAR_FLAMEPROOF => {
                self.op_car_resistance(t, off, hdr.kind)
            }
            SET_NO_COLLIDE | CLEAR_NO_COLLIDE => {
                self.op_car_no_collide(t, off, hdr.kind == SET_NO_COLLIDE)
            }
            CHANGE_CAR_LOCK => self.op_change_car_lock(t, off),
            SET_CAR_DENSITY => self.op_set_car_density(t, off),
            SET_GOOD_CAR => self.op_set_good_car(t, off),
            SET_BAD_CAR => self.op_set_bad_car(t, off),
            SET_POLICE_CAR => self.op_set_police_car(t, off),
            SET_PED_DENSITY => self.op_set_ped_density(t, off),
            SET_MUGGER => self.op_set_mugger(t, off),
            SET_CARTHIEF => self.op_set_carthief(t, off),
            DISPLAY_MESSAGE | DISPLAY_BRIEF | DISPLAY_BRIEF_NOW | DISPLAY_BRIEF_SOON => {
                self.op_display_message(t, off, hdr.kind)
            }
            // The world-creation opcodes and everything the VM does not
            // implement yet: the engine steps over them (`default: Next`).
            // The validation workflow records them when it is on.
            _ => {
                if self.log_skipped && !ENGINE_NO_OPS.contains(&hdr.kind) {
                    self.skipped_opcodes.insert(hdr.kind);
                }
                self.next(t)
            }
        }
    }

    /// Turn the skipped-opcode logging on or off (the Phase 5
    /// validation workflow).
    pub fn set_log_skipped(&mut self, log: bool) {
        self.log_skipped = log;
    }

    /// The opcodes the VM stepped over unimplemented since the last
    /// call (the Phase 5 validation workflow), sorted.
    pub fn take_skipped_opcodes(&mut self) -> Vec<u16> {
        let mut opcodes: Vec<u16> = self.skipped_opcodes.drain().collect();
        opcodes.sort_unstable();
        opcodes
    }

    /// Launch the named mission on a fresh thread (the retry
    /// checkpoint and the validation runs): the mission overlays and
    /// runs to its `MISSIONEND`/`RETURN`, which ends the thread.  False
    /// when the mission is not loaded or the pool is full.
    pub fn launch_mission_named(&mut self, name: &str) -> bool {
        if !self.missions.contains_key(name) {
            return false;
        }
        let Some(t) = self.allocate_thread() else {
            return false;
        };
        self.launch_mission(t, name);
        true
    }

    // --- the transfer primitives -------------------------------------------

    /// `ScriptThread::Next` (`ScriptThread.cpp:285-299`): follow the
    /// command's `mCmdNext`; `0xFFFF` ends the thread.  `Next` clears the
    /// one-shot latch.
    fn next(&mut self, t: usize) {
        let next_cmd = self.threads[t].next_cmd;
        let cmd_next = self
            .header(next_cmd as usize)
            .map_or(THREAD_DONE, |h| h.cmd_next as u16);
        if cmd_next != THREAD_DONE {
            self.threads[t].next_cmd = cmd_next;
            self.threads[t].cmd_initialised = false;
        } else {
            self.end_cmd(t);
        }
    }

    /// `ScriptThread::JumpToCmd` (`ScriptThread.cpp:301-312`): jump to a
    /// command index; `0xFFFF` ends the thread.  It does **not** clear the
    /// one-shot latch (unlike `Next`).
    fn jump_to_cmd(&mut self, t: usize, cmd: u16) {
        if cmd != THREAD_DONE {
            self.threads[t].next_cmd = cmd;
        } else {
            self.end_cmd(t);
        }
    }

    /// `ScriptThread::EndCmd` (`ScriptThread.cpp:314-318`).
    fn end_cmd(&mut self, t: usize) {
        self.threads[t].next_cmd = THREAD_DONE;
    }

    // --- the mission dispatch (Phase 2) ------------------------------------

    /// Queue a brief: the GXT key is the decimal text id the script carries
    /// (`Hud_Brief::SetHudBrief` stores it; the game resolves and shows it).
    /// The heading is the mission the thread is in, when it is in one - the
    /// Briefs screen groups the briefs under it; a brief of the level
    /// script itself queues with no heading and the game heads it with the
    /// area's name.
    fn push_brief(&mut self, t: usize, id: i32) {
        let heading = if self.threads[t].mission_depth > 0 {
            self.threads[t].mission_name.clone()
        } else {
            String::new()
        };
        self.pending_briefs.push((id.to_string(), heading));
    }

    /// Queue a brief and step to the next command (the shape every
    /// `PHONE_TEMPLATE`/`DO_EASY_PHONE` "show a brief" branch ends with).
    fn brief_and_next(&mut self, t: usize, id: i32) {
        self.push_brief(t, id);
        self.next(t);
    }

    /// `ScriptManager::LoadMissionScript` (`ScriptManager.cpp:634-666`):
    /// overlay a mission script into the live program image - its base
    /// pointers at `base_ptr_idx + i`, its command data at the first pointer
    /// (the combined offset the base script's commands leave free).
    fn overlay_mission(&mut self, mission: &MissionScript) {
        let base = mission.base_ptr_idx as usize;
        for (i, &ptr) in mission.pointers.iter().enumerate() {
            if base + i < BASE_POINTERS {
                self.base_pointers[base + i] = ptr;
            }
        }
        if let Some(&first) = mission.pointers.iter().find(|&&p| p != 0) {
            let off = first as usize;
            if off < self.script_data.len() {
                let len = mission.data.len().min(self.script_data.len() - off);
                self.script_data[off..off + len].copy_from_slice(&mission.data[..len]);
            }
        }
    }

    /// `ScriptThread::launch_mission` (`ScriptThread.cpp:7753-7779`): load
    /// the mission by name, overlay it, and GOSUB into its start command on
    /// this thread - the mission ends with `MISSIONEND`/`RETURN` back to the
    /// command after the launch.
    fn launch_mission(&mut self, t: usize, name: &str) {
        let Some(mission) = self.missions.get(name).cloned() else {
            // The mission is not loaded: the engine would never get here
            // (the script names a mission it has); step over the command.
            self.next(t);
            return;
        };
        self.threads[t].mission_name = name.to_string();
        self.last_launched_mission = name.to_string();
        // The title of the new mission is its first DISPLAY_MESSAGE, which
        // has not fired yet.
        self.mission_title_gxt = None;
        self.death_arrest_flag = false;
        self.overlay_mission(&mission);
        let return_cmd = self
            .header(self.threads[t].next_cmd as usize)
            .map_or(THREAD_DONE, |h| h.cmd_next as u16);
        let frame = Frame {
            cond_result: self.threads[t].cond_result,
            return_cmd,
            in_mission: true,
        };
        self.threads[t].mission_depth = self.threads[t].mission_depth.saturating_add(1);
        self.threads[t].gosub.push(frame);
        self.jump_to_cmd(t, mission.start_cmd);
    }

    /// Launch the mission named by the string id `mission_id` (or step over
    /// the command when the name does not resolve).
    fn launch_mission_by_id(&mut self, t: usize, mission_id: Option<u16>) {
        let name = mission_id
            .and_then(|id| self.find_string(id))
            .map(|s| s.to_string());
        match name {
            Some(name) => self.launch_mission(t, &name),
            None => self.next(t),
        }
    }

    /// `Handle_LAUNCH_MISSION` (`ScriptThread.cpp:5044-5049`): the command
    /// carries the string id of the mission name.
    fn op_launch_mission(&mut self, t: usize, off: usize) {
        let id = self.u16_at(off, 0x8);
        self.launch_mission_by_id(t, id);
    }

    /// `Handle_DISPLAY_MESSAGE` (`ScriptThread.cpp:2420-2567`): the text is
    /// the numeric GXT id at `mUnsigned1` (0x8).  The message overlay (117)
    /// is the centred title channel (`Hud_Message`); the three brief
    /// priorities (118/279/321) queue briefs instead.
    ///
    /// The voice of the text: the second operand (`mUnsigned2` at 0xA) is
    /// the type - 1 plays `jobcomplete_22`, 2 plays `jobfail_23` - and the
    /// special ids play their lines (the race lines 5501-5510, the time
    /// lines 5000/5015 and the taunts 5031/5032/5050-5063).
    fn op_display_message(&mut self, t: usize, off: usize, kind: u16) {
        let id = self.u16_at(off, 0x8).unwrap_or(0);
        let voice = match self.u8_at(off, 0xA).unwrap_or(0) {
            1 => Some(22),
            2 => Some(23),
            _ => match id {
                5501 => Some(33),
                5502 => Some(34),
                5503 => Some(35),
                5504 => Some(36),
                5505 => Some(37),
                5506 => Some(38),
                5507 => Some(39),
                5508 => Some(40),
                5509 => Some(41),
                5510 => Some(42),
                5000 => Some(43),
                5015 => Some(44),
                5031 => Some(45),
                5032 => Some(46),
                5050 => Some(47),
                5051 => Some(48),
                5052 => Some(49),
                5053 => Some(50),
                5054 => Some(51),
                5055 => Some(52),
                5056 => Some(53),
                5057 => Some(54),
                5058 => Some(55),
                5059 => Some(56),
                5060 => Some(57),
                5061 => Some(58),
                5062 => Some(59),
                5063 => Some(60),
                _ => None,
            },
        };
        if let Some(line) = voice {
            self.pending_voices.push(line);
        }
        // `DISPLAY_MESSAGE` (117) is the mission message overlay
        // (`Hud_Message::ShowMessage`): centred on the big font, not a
        // brief.  The other three opcodes are the brief priorities.
        if kind == DISPLAY_MESSAGE {
            // The first message of a mission is its title - the text the
            // save shows as the mission of the slot.
            if self.mission_title_gxt.is_none() {
                self.mission_title_gxt = Some(id);
            }
            self.pending_messages.push(id.to_string());
        } else {
            self.push_brief(t, id as i32);
        }
        self.next(t);
    }

    /// The announcer voice lines queued this tick
    /// (`gRoot_sound.PlayVoice`); the renderer plays them.
    pub fn take_voices(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.pending_voices)
    }

    /// The respect the phone commands gate on: the player's respect for the
    /// gang, over 20 (`Gang::GetRespectForPlayer(idx) / 20`).
    fn phone_respect(&self, gang_id: Option<u16>) -> i32 {
        let name = gang_id.and_then(|id| self.find_string(id)).unwrap_or("");
        self.gang_respect_of(name) / 20
    }

    /// `Handle_PHONE_TEMPLATE` (`ScriptThread.cpp:4872-5030`): "call the
    /// gang's phone booth".  The command carries the passed/failed/on-mission
    /// flag counters, the gang name, the respect it needs, the brief-id block
    /// and the two missions; the branch decides whether the mission launches
    /// or a brief from the block explains why it does not.
    fn op_phone_template(&mut self, t: usize, off: usize) {
        let brief_id = self.u16_at(off, 0x8).unwrap_or(0) as i32;
        let passed = self.read_counter(self.u16_at(off, 0xA).unwrap_or(0) as usize);
        let on0 = self.read_counter(self.u16_at(off, 0xC).unwrap_or(0) as usize);
        let mission2 = self.u16_at(off, 0xE);
        let failed = self.read_counter(self.u16_at(off, 0x10).unwrap_or(0) as usize);
        let on1 = self.read_counter(self.u16_at(off, 0x12).unwrap_or(0) as usize);
        let on2 = self.read_counter(self.u16_at(off, 0x14).unwrap_or(0) as usize);
        let on3 = self.read_counter(self.u16_at(off, 0x16).unwrap_or(0) as usize);
        let gang = self.u16_at(off, 0x18);
        let need = self.u16_at(off, 0x1A).unwrap_or(0) as i32;
        let mission1 = self.u16_at(off, 0x1C);

        let respect = self.phone_respect(gang);
        let idle = on0 == 0 && on1 == 0 && on2 == 0 && on3 == 0;

        // The previous mission passed or failed, and no mission is on: the
        // second mission of the booth, if the respect is enough.
        if (passed >= 1 || failed >= 1) && idle {
            if respect >= need {
                self.launch_mission_by_id(t, mission2);
            } else {
                self.brief_and_next(t, brief_id - 7);
            }
            return;
        }
        if on1 >= 1 {
            self.brief_and_next(t, brief_id - 5);
            return;
        }
        if on2 == 1 {
            self.brief_and_next(t, brief_id - 2);
            return;
        }
        if on3 == 1 {
            self.brief_and_next(t, brief_id - 1);
            return;
        }
        if passed == 1 {
            self.brief_and_next(t, brief_id);
            return;
        }
        if failed == 1 {
            self.brief_and_next(t, brief_id + 1);
            return;
        }
        if respect >= need {
            self.launch_mission_by_id(t, mission1);
            return;
        }
        if respect == 0 {
            self.brief_and_next(t, brief_id - 6);
            return;
        }
        if respect < 0 {
            self.brief_and_next(t, brief_id - 4);
            return;
        }
        self.brief_and_next(t, brief_id - 7);
    }

    /// `Handle_DO_EASY_PHONE` (`ScriptThread.cpp:5929-6027`): the simplified
    /// phone template - no second mission, the gang flags are the on-mission
    /// counters directly.
    fn op_do_easy_phone(&mut self, t: usize, off: usize) {
        let brief_id = self.u16_at(off, 0x8).unwrap_or(0) as i32;
        let passed = self.read_counter(self.u16_at(off, 0xA).unwrap_or(0) as usize);
        let failed = self.read_counter(self.u16_at(off, 0x10).unwrap_or(0) as usize);
        let on1 = self.read_counter(self.u16_at(off, 0x12).unwrap_or(0) as usize);
        let on2 = self.read_counter(self.u16_at(off, 0x14).unwrap_or(0) as usize);
        let on3 = self.read_counter(self.u16_at(off, 0x16).unwrap_or(0) as usize);
        let gang = self.u16_at(off, 0x18);
        let need = self.u16_at(off, 0x1A).unwrap_or(0) as i32;
        let mission1 = self.u16_at(off, 0x1C);

        let respect = self.phone_respect(gang);

        if on1 == 1 {
            self.brief_and_next(t, brief_id - 5);
            return;
        }
        if on2 == 1 {
            self.brief_and_next(t, brief_id - 2);
            return;
        }
        if on3 == 1 {
            self.brief_and_next(t, brief_id - 1);
            return;
        }
        if passed == 1 {
            self.brief_and_next(t, brief_id);
            return;
        }
        if failed == 1 {
            self.brief_and_next(t, brief_id + 1);
            return;
        }
        if respect >= need {
            self.launch_mission_by_id(t, mission1);
            return;
        }
        if respect == 0 {
            self.brief_and_next(t, brief_id - 6);
            return;
        }
        if respect < 0 {
            self.brief_and_next(t, brief_id - 4);
            return;
        }
        self.brief_and_next(t, brief_id - 7);
    }

    /// `Handle_ANSWER_PHONE` (`ScriptThread.cpp:3607-3632`): arm the phone
    /// trigger for this command and set the answer timer.  The phone object
    /// is the variable at 0x8, the ped at 0xC (the VM answers for the player
    /// alone, so the ped operand is not consulted), the timer at 0x10.
    fn op_answer_phone(&mut self, t: usize, off: usize) {
        let obj_var = self.u16_at(off, 0x8).unwrap_or(0);
        let timer = self.i16_at(off, 0x10).unwrap_or(0);
        let cmd_idx = self.threads[t].next_cmd;
        // `AddPhoneThread(ped, obj, this)` - re-registering replaces the
        // trigger of this command.
        self.phone_triggers
            .retain(|tr| !(tr.obj_var == obj_var && tr.cmd == cmd_idx));
        self.phone_triggers.push(PhoneTrigger {
            obj_var,
            cmd: cmd_idx,
            start_cmd: None,
        });
        self.threads[t].cond_result = 0;
        // `mAnswered = 0` (the byte at 0x12 of the command).
        if off + 0x12 < self.script_data.len() {
            self.script_data[off + 0x12] = 0;
        }
        self.threads[t].phone_timer = if timer > 0 { timer } else { -1 };
        // The phone stops ringing (`PoolGiveAndMarkDone`).
        self.queue_morph(obj_var, PhoneMorph::Answered);
        self.next(t);
    }

    /// `Handle_CHECK_PHONE` (`ScriptThread.cpp:3634-3650`): was the phone
    /// answered?  The object variable is at 0x8.
    fn op_check_phone(&mut self, t: usize, off: usize) {
        let obj_var = self.u16_at(off, 0x8).unwrap_or(0);
        let answered = self
            .phone_trigger_of(obj_var)
            .is_some_and(|tr| self.answered_of(&tr) == 1);
        if answered {
            self.phone_triggers.retain(|tr| tr.obj_var != obj_var);
            self.threads[t].cond_result = 1;
        } else {
            self.threads[t].cond_result = 0;
        }
        self.next(t);
    }

    /// `Handle_CHECK_PHONETIMER` (`ScriptThread.cpp:3652-3679`): count the
    /// answer timer down; it is true when the timer ran out unanswered (and
    /// the phone stops ringing).
    fn op_check_phonetimer(&mut self, t: usize, off: usize) {
        let obj_var = self.u16_at(off, 0x8).unwrap_or(0);
        match self.phone_trigger_of(obj_var) {
            None => self.threads[t].cond_result = 0,
            Some(trigger) => {
                if self.threads[t].phone_timer != -1 {
                    let answered = self.answered_of(&trigger);
                    if self.threads[t].phone_timer == 0 && answered == 0 {
                        self.threads[t].cond_result = 1;
                        self.queue_morph(obj_var, PhoneMorph::Answered);
                    } else {
                        self.threads[t].phone_timer -= 1;
                        self.threads[t].cond_result = 0;
                    }
                }
                // With no timer (`-1`) the engine leaves the condition as it
                // stands.
            }
        }
        self.next(t);
    }

    /// `Handle_STOP_PHONE_RING` (`ScriptThread.cpp:3681-3696`): remove the
    /// phone's trigger and queue the not-ringing phone (`163`, literally -
    /// the engine queues model 163 whatever the colour of the phone).
    fn op_stop_phone_ring(&mut self, t: usize, off: usize) {
        let obj_var = self.u16_at(off, 0x8).unwrap_or(0);
        self.phone_triggers.retain(|tr| tr.obj_var != obj_var);
        self.queue_morph(obj_var, PhoneMorph::Stopped);
        self.next(t);
    }

    /// `Handle_SET_PHONE_DEAD` (`ScriptThread.cpp:4201-4223`): morph the
    /// phone to the dead phone (174) and remove its trigger.  The save bit
    /// of the answered phones comes with the save (Phase 3).
    fn op_set_phone_dead(&mut self, t: usize, off: usize) {
        let obj_var = self.u16_at(off, 0x8).unwrap_or(0);
        self.queue_morph(obj_var, PhoneMorph::Dead);
        self.phone_triggers.retain(|tr| tr.obj_var != obj_var);
        if !self.dead_phone_vars.contains(&obj_var) {
            self.dead_phone_vars.push(obj_var);
        }
        self.next(t);
    }

    /// `Handle_FINISH_MISSION` (`ScriptThread.cpp:6462-6467`): the mission
    /// cleanup - the stored car first, then every tracked entity.
    /// `MissionCleanUp` does not reset the mission flag or the death state;
    /// the script manages those itself.
    fn op_finish_mission(&mut self, t: usize) {
        let mut drained = Vec::new();
        if let Some(var) = self.stored_car_var.take() {
            drained.push(CleanupEntry {
                var,
                kind: CleanupKind::Car,
                forced: true,
            });
        }
        drained.extend(std::mem::take(&mut self.cleanup_entries));
        self.pending_cleanup.extend(drained);
        self.next(t);
    }

    /// Take the cleanup requests `FINISH_MISSION` drained
    /// (`MissionCleanUp`): the renderer removes the entities.
    pub fn take_cleanup(&mut self) -> Vec<CleanupEntry> {
        std::mem::take(&mut self.pending_cleanup)
    }

    /// Track an entity for the mission cleanup
    /// (`MissionCleanupList::push_type_*`): the list holds 50 entries; a
    /// full list silently drops the push.
    fn push_cleanup(&mut self, var: u16, kind: CleanupKind, forced: bool) {
        if self.cleanup_entries.len() < MAX_CLEANUP_ENTRIES {
            self.cleanup_entries
                .push(CleanupEntry { var, kind, forced });
        }
    }

    /// `Handle_FORCE_CLEANUP` (`ScriptThread.cpp:6883-6897`): push the
    /// entity the command names onto the cleanup list - an object
    /// (forced, bypassing the pickup filter) or a sound object.
    fn op_force_cleanup(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        if let Some(hdr) = self.header(var as usize) {
            match hdr.kind {
                // `GetEntityTypeOfCommand` object_3: the OBJ_DEC* and
                // CREATE_OBJ_* families.
                15..=20 | 47..=52 => self.push_cleanup(var, CleanupKind::Object, true),
                // sound_10: SOUND, SOUND_DECSET, CREATE_SOUND.
                326..=328 => self.push_cleanup(var, CleanupKind::Object, false),
                _ => {}
            }
        }
        self.next(t);
    }

    /// `Handle_STORE_CAR_INFO` (`ScriptManager.cpp:152-222`): the car the
    /// script stores for the mission cleanup (`gStoredCar`).  The engine
    /// copies the char's current car into the second pointer and marks it
    /// `mission_car_8`; the rebuild has no char-to-car handles in the VM
    /// yet, so it keeps the car variable the command names.
    fn op_store_car_info(&mut self, t: usize, off: usize) {
        self.stored_car_var = self.u16_at(off, 0xA);
        self.next(t);
    }

    /// `SCRCMD_SET_CHAR_FLAGS` (`ScriptThread.cpp:6261-6310`): the char
    /// flags share one handler.  `DEATH_ARR_STATE` (432) writes the global
    /// death/arrest enable; the ped flags (363/384/385) need ped handles
    /// the VM does not have yet.
    ///
    /// The engine gates every case on the ped pointer resolving non-null -
    /// including 432.  The rebuild applies 432 ungated (the scripts name
    /// the player, whose ped always resolves in the engine; the VM has no
    /// ped handles to test).
    fn op_set_char_flags(&mut self, t: usize, off: usize, kind: u16) {
        if kind == DEATH_ARR_STATE {
            self.death_arr_state = self.u8_at(off, 0xA).unwrap_or(0);
        }
        self.next(t);
    }

    /// `Handle_CHECK_DEATH_ARR` (`ScriptThread.cpp:6869-6881`): the
    /// condition is the latched failure flag (not cleared by the check -
    /// the phone dispatch clears it on the next launch).
    fn op_check_death_arr(&mut self, t: usize) {
        self.threads[t].cond_result = self.death_arrest_flag as i32;
        self.next(t);
    }

    /// The script arrow commands queued this tick (`Hud_Arrow_7C_Array`):
    /// the renderer applies them to its arrow pool.
    pub fn take_arrow_commands(&mut self) -> Vec<ArrowCommand> {
        std::mem::take(&mut self.pending_arrow_commands)
    }

    /// `Handle_POINT_ARROW_3D` (`ScriptThread.cpp:2275-2291`), shared with
    /// `LEVEL_END_ARROW2` (441): aim the arrow at the fixed coordinates
    /// (the `Fix16_Vec` at 0x8, the arrow variable at 0x14); the level-end
    /// form then forces the colour to 5 (the flashing arrow).
    fn op_point_arrow_3d(&mut self, t: usize, off: usize, kind: u16) {
        let var = self.u16_at(off, 0x14).unwrap_or(0);
        let x = self.fix16_at(off, 0x8).unwrap_or(0.0);
        let y = self.fix16_at(off, 0xC).unwrap_or(0.0);
        let z = self.fix16_at(off, 0x10).unwrap_or(0.0);
        self.pending_arrow_commands.push(ArrowCommand::Ensure(var));
        self.pending_arrow_commands.push(ArrowCommand::Point {
            var,
            target: ArrowTarget::Coord(x, y, z),
        });
        if kind == LEVEL_END_ARROW2 {
            self.pending_arrow_commands
                .push(ArrowCommand::Colour { var, colour: 5 });
        }
        self.next(t);
    }

    /// `Handle_POINT_ARROW_AT` (`ScriptThread.cpp:2294-2355`), shared with
    /// `LEVEL_END_ARROW1` (440): aim the arrow at the entity the target
    /// variable names (at 0x8; the arrow variable at 0xC), classified by
    /// the kind of its declaring command (`GetEntityTypeOfCommand`): a car,
    /// a char (not the local player - its variable is the `PLAYER_PED`
    /// command 5), an object, or the fixed position of a crane/conveyor.
    /// The level-end form forces the colour to 5 after.
    fn op_point_arrow_at(&mut self, t: usize, off: usize, kind: u16) {
        let target_var = self.u16_at(off, 0x8).unwrap_or(0);
        let var = self.u16_at(off, 0xC).unwrap_or(0);
        self.pending_arrow_commands.push(ArrowCommand::Ensure(var));
        let target_off = self.base_pointer(target_var as usize);
        let target_kind = self.header(target_var as usize).map(|h| h.kind);
        let target = match (target_kind, target_off) {
            // char_1, except the player's own ped (the engine sets no
            // target for the local player).
            (Some(5), _) => None,
            (Some(6..=8 | 41 | 42), _) => Some(ArrowTarget::Ped(target_var)),
            // car_2.
            (Some(9..=13 | 43..=46 | 425..=428), _) => Some(ArrowTarget::Car(target_var)),
            // object_3.
            (Some(14..=20 | 47..=52), _) => Some(ArrowTarget::Object(target_var)),
            // crane_4: the target declaration's position (`mPos` at 0x10,
            // read as SCR_CRANE_TARGET_DEC whatever the variant, like the
            // engine), at the height 1.
            (Some(36..=39), Some(toff)) => {
                let x = self.fix16_at(toff, 0x10).unwrap_or(0.0);
                let y = self.fix16_at(toff, 0x14).unwrap_or(0.0);
                Some(ArrowTarget::Coord(x, y, 1.0))
            }
            // conveyor_5: the rectangle's position (`mRect.mPos` at 0xC).
            (Some(25..=27), Some(toff)) => {
                let x = self.fix16_at(toff, 0xC).unwrap_or(0.0);
                let y = self.fix16_at(toff, 0x10).unwrap_or(0.0);
                let z = self.fix16_at(toff, 0x14).unwrap_or(0.0);
                Some(ArrowTarget::Coord(x, y, z))
            }
            _ => None,
        };
        if let Some(target) = target {
            self.pending_arrow_commands
                .push(ArrowCommand::Point { var, target });
        }
        if kind == LEVEL_END_ARROW1 {
            self.pending_arrow_commands
                .push(ArrowCommand::Colour { var, colour: 5 });
        }
        self.next(t);
    }

    /// `Handle_ARROW_COLOUR` (`ScriptThread.cpp:2358-2368`): the arrow
    /// variable is `mIndex` at 0x8, the colour `mUnsigned2` at 0xA.  The
    /// arrow is allocated lazily even with no target yet.
    fn op_arrow_colour(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let colour = self.u16_at(off, 0xA).unwrap_or(0);
        self.pending_arrow_commands.push(ArrowCommand::Ensure(var));
        self.pending_arrow_commands
            .push(ArrowCommand::Colour { var, colour });
        self.next(t);
    }

    /// `Handle_REMOVE_ARROW` (`ScriptThread.cpp:2371-2381`): clear both
    /// targets of the arrow at the variable (0x8).  The allocation stays.
    fn op_remove_arrow(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_arrow_commands.push(ArrowCommand::Remove(var));
        self.next(t);
    }

    // --- the entity creation (Phase 5) -------------------------------------

    /// The creations the `CREATE_*` opcodes queued this tick; the
    /// renderer spawns them.
    pub fn take_creations(&mut self) -> Vec<Creation> {
        std::mem::take(&mut self.pending_creations)
    }

    /// Sync the entity snapshot the game built this tick
    /// (`SCR_POINTER` handles resolved): the `CHECK_*` opcodes read it.
    pub fn set_entities(&mut self, entities: Vec<ScriptEntity>) {
        self.entities = entities;
    }

    /// The snapshot entry of the variable `var`.
    fn entity(&self, var: u16) -> Option<&ScriptEntity> {
        self.entities.iter().find(|e| e.var == var)
    }

    /// The char commands queued this tick; the renderer applies them.
    pub fn take_char_commands(&mut self) -> Vec<CharCommand> {
        std::mem::take(&mut self.pending_char_commands)
    }

    /// `Handle_HAS_CHAR_DIED` (`ScriptThread.cpp:2737-2750`): the char
    /// at the variable (0x8) is dead.
    fn op_has_char_died(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let died = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.dead);
        self.threads[t].cond_result = died as i32;
        self.next(t);
    }

    /// `Handle_IS_CHAR_IN_CAR` (`ScriptThread.cpp:2753-2773`): the char
    /// (0x8) sits in the car at the second variable (0xA).
    fn op_is_char_in_car(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let car = self.u16_at(off, 0xA).unwrap_or(0);
        let inside = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.in_car == Some(car));
        self.threads[t].cond_result = inside as i32;
        self.next(t);
    }

    /// `Handle_IS_CHAR_IN_MODEL` (`ScriptThread.cpp:2776-2792`): the
    /// char (0x8) sits in a car of the model `mSigned2` (0xA).
    fn op_is_char_in_model(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let model = self.i16_at(off, 0xA).unwrap_or(0);
        let inside = self.entity(var).is_some_and(|e| {
            e.kind == EntityKind::Char && e.in_car.is_some() && e.car_model as i16 == model
        });
        self.threads[t].cond_result = inside as i32;
        self.next(t);
    }

    /// `Handle_IS_CHAR_IN_ANY_CAR` (`ScriptThread.cpp:2795-2809`): the
    /// char (0x8) sits in some car.
    fn op_is_char_in_any_car(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let inside = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.in_car.is_some());
        self.threads[t].cond_result = inside as i32;
        self.next(t);
    }

    /// `SCRCMD_IS_CAR_WRECKED` (`ScriptThread.cpp:4718-4728`): the car
    /// at the variable (0x8) is wrecked or gone (despawned/despawning
    /// counts, like the engine).
    fn op_is_car_wrecked(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let wrecked = match self.entity(var) {
            Some(e) => e.kind == EntityKind::Car && e.wrecked,
            None => true,
        };
        self.threads[t].cond_result = wrecked as i32;
        self.next(t);
    }

    /// `Handle_CHECK_CAR_MODEL` (`ScriptThread.cpp:3182-3199`): the car's
    /// model matches.
    fn op_check_car_model(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let model = self.i16_at(off, 0xA).unwrap_or(0) as u16;
        let matches = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Car && e.car_model == model);
        self.threads[t].cond_result = matches as i32;
        self.next(t);
    }

    /// `Handle_CHECK_CAR_REMAP` (`ScriptThread.cpp:3202-3221`): the car's
    /// remap palette matches.
    fn op_check_car_remap(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let remap = self.i16_at(off, 0xA).unwrap_or(0) as u16;
        let matches = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Car && e.car_remap == remap);
        self.threads[t].cond_result = matches as i32;
        self.next(t);
    }

    /// `Handle_CHECK_CAR_BOTH` (`ScriptThread.cpp:3222-3234`): the car's
    /// model and remap palette both match.
    fn op_check_car_both(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let model = self.i16_at(off, 0xA).unwrap_or(0) as u16;
        let remap = self.i16_at(off, 0xC).unwrap_or(0) as u16;
        let matches = self.entity(var).is_some_and(|e| {
            e.kind == EntityKind::Car && e.car_model == model && e.car_remap == remap
        });
        self.threads[t].cond_result = matches as i32;
        self.next(t);
    }

    /// `Handle_CAR_SUNK` (`ScriptThread.cpp`): the car at the variable is
    /// sunken (underwater). The rebuild checks if the car's z is below
    /// water level.
    fn op_car_sunk(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let sunk = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Car && e.z < WATER_LEVEL);
        self.threads[t].cond_result = sunk as i32;
        self.next(t);
    }

    /// `Handle_EXPLODE_NO_RING2` - creates an explosion at the command's
    /// position (`SCR_EXPLODE::mPos` @0x8) without ringing sound: the
    /// no-ring explosion (radius 1.0, like the item).
    fn op_explode_no_ring(&mut self, t: usize, off: usize) {
        let x = self.fix16_at(off, 0x8).unwrap_or(0.0);
        let y = self.fix16_at(off, 0xC).unwrap_or(0.0);
        let z = self.fix16_at(off, 0x10).unwrap_or(0.0);
        self.pending_entity_commands.push(EntityCommand::Explode {
            x,
            y,
            z,
            radius: 1.0,
        });
        self.next(t);
    }

    /// The `EXPLODE*` family (`Handle_EXPLODE`, `Handle_EXPLODE_BUILDING`
    /// and `Handle_EXPLODE_ITEM`, `ScriptThread.cpp:2881-2965` and
    /// `:4433-4498`): the position commands (`EXPLODE` the item,
    /// `EXPLODE_SMALL2` the small, `EXPLODE_LARGE2` the large,
    /// `EXPLODE_BUILDING` at a wall face - faces 1..=4, radius 0.5) create
    /// their explosion at the command's position (`SCR_EXPLODE::mPos`
    /// @0x8); the item commands (`EXPLODE_ITEM`, `EXPLODE_LARGE1`,
    /// `EXPLODE_SMALL1`, `EXPLODE_NO_RING1`) explode the thing the
    /// variable at 0x8 names.  The radii are the blast radii of
    /// `Explosion::GetBlastRadius`; the ringing difference of the no-ring
    /// types is not modelled (the rebuild plays the one explosion sound).
    fn op_explode(&mut self, t: usize, off: usize, kind: u16) {
        let position = |this: &Self| {
            (
                this.fix16_at(off, 0x8).unwrap_or(0.0),
                this.fix16_at(off, 0xC).unwrap_or(0.0),
                this.fix16_at(off, 0x10).unwrap_or(0.0),
            )
        };
        match kind {
            // The item commands on a variable.
            EXPLODE_ITEM | EXPLODE_LARGE1 | EXPLODE_SMALL1 | EXPLODE_NO_RING1 => {
                let radius = match kind {
                    EXPLODE_LARGE1 => 2.0,
                    EXPLODE_SMALL1 => 0.5,
                    // EXPLODE_ITEM and EXPLODE_NO_RING1.
                    _ => 1.0,
                };
                let var = self.u16_at(off, 0x8).unwrap_or(0);
                self.pending_entity_commands
                    .push(EntityCommand::ExplodeItem { var, radius });
            }
            // The building explosion: only the four wall faces explode.
            EXPLODE_BUILDING => {
                let face = self.u8_at(off, 0x14).unwrap_or(0);
                if (1..=4).contains(&face) {
                    let (x, y, z) = position(self);
                    self.pending_entity_commands.push(EntityCommand::Explode {
                        x,
                        y,
                        z,
                        radius: 0.5,
                    });
                }
            }
            // The position commands.
            _ => {
                let radius = match kind {
                    EXPLODE_LARGE2 => 2.0,
                    EXPLODE_SMALL2 => 0.5,
                    // EXPLODE itself.
                    _ => 1.0,
                };
                let (x, y, z) = position(self);
                self.pending_entity_commands
                    .push(EntityCommand::Explode { x, y, z, radius });
            }
        }
        self.next(t);
    }

    /// `SCRCMD_CREATE_LIGHT` (`ScriptThread.cpp:5200-5206`): create the
    /// light of the command (`SCR_CREATE_LIGHT`) and store it in the
    /// pointer at `mLightIdx` (0x8).  Queued for the renderer, which
    /// spawns the light.
    fn op_create_light(&mut self, t: usize, off: usize, kind: u16) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let light = crate::scr::ScrLight {
            kind,
            index: var as usize,
            x: self.fix16_at(off, 0xC).unwrap_or(0.0),
            y: self.fix16_at(off, 0x10).unwrap_or(0.0),
            z: self.fix16_at(off, 0x14).unwrap_or(0.0),
            argb: self.s32_at(off, 0x18).unwrap_or(0) as u32,
            radius: self.fix16_at(off, 0x1C).unwrap_or(0.0),
            intensity: self.u8_at(off, 0x20).unwrap_or(0),
            on_time: self.u8_at(off, 0x21).unwrap_or(0),
            off_time: self.u8_at(off, 0x22).unwrap_or(0),
            shape: self.u8_at(off, 0x23).unwrap_or(0),
        };
        self.pending_entity_commands
            .push(EntityCommand::CreateLight { var, light });
        self.next(t);
    }

    /// `Handle_ENABLE_THREAD` (`ScriptThread.cpp:3449`): arm the thread
    /// trigger of the declaration at the variable (0x8) - re-register it
    /// if the declaration pass never added it (the char did not resolve
    /// then), re-arm it if it fired or was disabled.  For a phone
    /// declaration (213) the phone trigger is re-registered (and the
    /// phone re-rung) when it is not there.
    fn op_enable_thread(&mut self, t: usize, off: usize) {
        let decl = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        match self.header(decl).map(|h| h.kind) {
            Some(211) | Some(212) | Some(214) | Some(434) => {
                if let Some(trigger) = self
                    .thread_triggers
                    .iter_mut()
                    .find(|t| t.cmd as usize == decl)
                {
                    trigger.armed = true;
                } else if let Some(trigger) = self.declaration_trigger(decl) {
                    self.thread_triggers.push(trigger);
                }
            }
            Some(213) => {
                if !self.phone_triggers.iter().any(|tr| tr.cmd as usize == decl) {
                    if let Some(off) = self.base_pointer(decl) {
                        let start_cmd = self.u16_at(off, 0xE);
                        let obj_var = self.u16_at(off, 0x12).unwrap_or(0);
                        self.phone_triggers.push(PhoneTrigger {
                            obj_var,
                            cmd: decl as u16,
                            start_cmd,
                        });
                        self.queue_morph(obj_var, PhoneMorph::Ringing);
                    }
                }
            }
            _ => {}
        }
        self.next(t);
    }

    /// `Handle_DISABLE_THREAD` (`ScriptThread.cpp:3442`): disarm the
    /// thread trigger of the declaration at the variable (0x8) without
    /// firing it - for a phone declaration (213) the phone trigger is
    /// removed (the engine also marks the phone done, which the rebuild
    /// does not model here).
    fn op_disable_thread(&mut self, t: usize, off: usize) {
        let decl = self.u16_at(off, 0x8).unwrap_or(0);
        match self.header(decl as usize).map(|h| h.kind) {
            Some(211) | Some(212) | Some(214) | Some(434) => {
                if let Some(trigger) = self.thread_triggers.iter_mut().find(|t| t.cmd == decl) {
                    trigger.armed = false;
                }
            }
            Some(213) => {
                self.phone_triggers.retain(|tr| tr.cmd != decl);
            }
            _ => {}
        }
        self.next(t);
    }

    /// `Handle_OPEN_DOOR`: the door at the variable (0x8) is opened.
    fn op_open_door(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands.push(EntityCommand::Door {
            var,
            kind: DoorKind::Open,
        });
        self.next(t);
    }

    /// `Handle_CLOSE_DOOR`: the door at the variable (0x8) is closed.
    fn op_close_door(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands.push(EntityCommand::Door {
            var,
            kind: DoorKind::Close,
        });
        self.next(t);
    }

    /// `Handle_SET_DOOR_AUTO`: the door at the variable (0x8) opens/closes
    /// by itself when approached.
    fn op_set_door_auto(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands.push(EntityCommand::Door {
            var,
            kind: DoorKind::Auto,
        });
        self.next(t);
    }

    /// `Handle_SET_DOOR_MANUAL`: the door at the variable (0x8) only opens
    /// when scripted (`OPEN_DOOR`).
    fn op_set_door_manual(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands.push(EntityCommand::Door {
            var,
            kind: DoorKind::Manual,
        });
        self.next(t);
    }

    /// `Handle_UPDATE_DOOR`: the door at the variable (0x8) is updated
    /// (its open target refreshed).
    fn op_update_door(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands.push(EntityCommand::Door {
            var,
            kind: DoorKind::Update,
        });
        self.next(t);
    }

    /// `StartBonus` (`ScriptThread.cpp:5344-5413`): allocate a bonus rule
    /// for the player's bonus tracker and store its rule index in the
    /// counter at `mPtr` (0x18).  The subtype picks the event type:
    /// 0/2 = car destroyed, 1/3 = ped killed.
    fn op_start_bonus(&mut self, t: usize, off: usize) {
        use bonus_filters::*;
        let subtype = self.script_data.get(off + 0xA).copied().unwrap_or(0) as i16;
        let event_type = if subtype == 0 || subtype == 2 { 1 } else { 0 };
        let remap = self.script_data.get(off + 0xB).copied().unwrap_or(0) as i8 as i16;
        let target_count = self.script_data.get(off + 0xC).copied().unwrap_or(0) as i8 as i16;
        let exclusive = self.script_data.get(off + 0xD).copied().unwrap_or(0);
        let id = self.u16_at(off, 0xE).unwrap_or(0);
        let time_limit = self.u16_at(off, 0x10).unwrap_or(0) as i32;
        let alt_car_model = self.i16_at(off, 0x12).unwrap_or(-1) as i32;
        let reward = self.u16_at(off, 0x14).unwrap_or(0) as i16;
        let death_cause = self.script_data.get(off + 0x1A).copied().unwrap_or(0) as i32;
        // `StartBonus` (`ScriptThread.cpp:5341`): subtype 0 filters by the
        // car model in `mId` (0xFFFF = any), 1 by the occupation in `mId`,
        // 2 and 3 by the gang named by the string in `mId`.  The exclusive
        // flag picks the check mode: a non-matching event cancels the rule
        // (1) or is ignored (2).
        let (car_model, occupation, gang) = match subtype {
            0 if id != 0xFFFF => (id as i32, OCCUPATION_NONE, None),
            1 => (CAR_MODEL_NONE, id as i32, None),
            2 | 3 => (
                CAR_MODEL_NONE,
                OCCUPATION_NONE,
                self.find_string(id)
                    .map(|name| name.to_string())
                    .filter(|name| !name.is_empty()),
            ),
            _ => (CAR_MODEL_NONE, OCCUPATION_NONE, None),
        };
        let check_mode = if exclusive != 1 { 2 } else { 1 };
        let rule = BonusState::in_progress(
            event_type,
            car_model,
            occupation,
            gang,
            remap,
            death_cause,
            alt_car_model,
            time_limit,
            check_mode,
            target_count,
            reward,
            self.tick,
        );
        let index = self.bonuses.len() as i16;
        self.bonuses.push(rule);
        let ptr = self.u16_at(off, 0x18).unwrap_or(0) as usize;
        if ptr < self.base_pointers.len() {
            self.write_counter(ptr, index as i32);
        }
        self.next(t);
    }

    /// `SCRCMD_CHECK_BONUS` (`ScriptThread.cpp:5428-5452`): read the bonus
    /// rule's result from the counter at the thread's command index and
    /// cache passed/failed back into it.
    fn op_check_bonus(&mut self, t: usize, _off: usize) {
        let idx = self.threads[t].next_cmd as usize;
        let result = self.get_bonus_result_at(idx);
        self.threads[t].cond_result = result;
        self.next(t);
    }

    /// `ScriptThread::GetBonusResult` (`ScriptThread.cpp:5456-5467`): the
    /// rule index sits in the counter at `idx`; a passed/failed result is
    /// cached back into that counter (the engine's tracker also resets
    /// the rule then - the rebuild keeps its state, which the cache
    /// short-circuits).
    fn get_bonus_result_at(&mut self, idx: usize) -> i32 {
        let mut result = self.read_counter(idx);
        if result != -3 && result != -4 {
            if let Some(bonus) = self.bonuses.get(result as usize) {
                result = bonus.state as i32;
                if result == -3 || result == -4 {
                    self.write_counter(idx, result);
                }
            }
        }
        result
    }

    /// `BonusTracker::GetProgressCount` of the rule whose index sits in
    /// the counter at `idx` (0 when there is none).
    fn bonus_progress_at(&self, idx: usize) -> i32 {
        let rule = self.read_counter(idx) as usize;
        self.bonuses
            .get(rule)
            .map_or(0, |bonus| bonus.current_count as i32)
    }

    /// `++*gScriptManager->mSecretsPassed` / `mSecretsFailed`: bump the
    /// s32 the declaration bound (the counter lives in the script data,
    /// so the save sees it like the engine's pointer does).
    fn inc_secrets(&mut self, passed: bool) {
        if let Some(off) = if passed {
            self.secrets_passed
        } else {
            self.secrets_failed
        } {
            let value = self.read_s32(off);
            self.write_s32_at(off, value + 1);
        }
    }

    /// `ScriptThread::EnableThread` / `DisableThread` of a thread
    /// trigger declaration (`THREAD_DECLARE2/3/5`, `CHAR_AREA_ANY_MEANS`):
    /// arm or disarm it, (re)registering it when arming.
    fn set_trigger_armed(&mut self, decl: u16, armed: bool) {
        if let Some(trigger) = self.thread_triggers.iter_mut().find(|t| t.cmd == decl) {
            trigger.armed = armed;
        } else if armed {
            if let Some(trigger) = self.declaration_trigger(decl as usize) {
                self.thread_triggers.push(trigger);
            }
        }
    }

    /// `Handle_IS_CHAR_OBJ_PASS` (`ScriptThread.cpp:2611-2632`): the
    /// char's objective passed (`objective_status == passed_1`).
    fn op_is_char_obj_pass(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let passed = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.objective_status == 1);
        self.threads[t].cond_result = passed as i32;
        self.next(t);
    }

    /// `Handle_SET_CHAR_OBJ1` (`ScriptThread.cpp:2602-2608`): set the
    /// char's objective (the variable at 0x8, the objective at 0xA).
    fn op_set_char_obj1(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let objective = CharObjective {
            id: self.i16_at(off, 0xA).unwrap_or(0),
            target: None,
            variant: 0,
        };
        self.pending_char_commands
            .push(CharCommand::SetObjective { var, objective });
        self.next(t);
    }

    /// `Handle_SET_CHAR_OBJ2` (`ScriptThread.cpp:3047-3101`): set the
    /// char's objective with a second variable as its target (0xC) and
    /// a variant (0xE); what the target names (a ped, a car, an object)
    /// follows from the objective id, as in the engine's switch.
    fn op_set_char_obj2(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let objective = CharObjective {
            id: self.i16_at(off, 0xA).unwrap_or(0),
            target: Some(CharObjectiveTarget::Var(self.u16_at(off, 0xC).unwrap_or(0))),
            variant: self.u16_at(off, 0xE).unwrap_or(0),
        };
        self.pending_char_commands
            .push(CharCommand::SetObjective { var, objective });
        self.next(t);
    }

    /// `Handle_SET_CHAR_OBJ3` (`ScriptThread.cpp:3104-3119`): set the
    /// char's objective with fixed coordinates (`mPos` at 0xC).
    fn op_set_char_obj3(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let objective = CharObjective {
            id: self.i16_at(off, 0xA).unwrap_or(0),
            target: Some(CharObjectiveTarget::Coord(
                self.fix16_at(off, 0xC).unwrap_or(0.0),
                self.fix16_at(off, 0x10).unwrap_or(0.0),
                self.fix16_at(off, 0x14).unwrap_or(0.0),
            )),
            variant: 0,
        };
        self.pending_char_commands
            .push(CharCommand::SetObjective { var, objective });
        self.next(t);
    }

    /// `Handle_CHAR_INTO_CAR` (`ScriptThread.cpp:6030-6067`): allocate
    /// a new ped in the car (the char variable at 0x8, the remap at 0xC,
    /// the occupation at 0xE, the car variable at 0x10); outside the
    /// level-start block the ped joins the cleanup list.
    fn op_char_into_car(&mut self, t: usize, off: usize) {
        let char_var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_char_commands.push(CharCommand::CharIntoCar {
            char_var,
            car_var: self.u16_at(off, 0x10).unwrap_or(0),
            remap: self.u8_at(off, 0xC).unwrap_or(0),
            occupation: self.i16_at(off, 0xE).unwrap_or(0),
        });
        if !self.threads[t].in_level_start {
            self.push_cleanup(char_var, CleanupKind::Ped, false);
        }
        self.next(t);
    }

    /// `Handle_CLEAR_BRIEFS` (`ScriptThread.cpp:5752-5757`): clear the
    /// queued briefs of the normal and now priorities (the rebuild's
    /// single brief channel goes with them).
    fn op_clear_briefs(&mut self, t: usize) {
        self.pending_briefs.clear();
        self.next(t);
    }

    /// The pager id stored in a timer/counter variable's slot
    /// (`SCR_POINTER::mIndex` at 0x8), or `None` while it still holds the
    /// declaration's -1 (`0xFFFF`).
    fn pager_id_of(&self, var: u16) -> Option<i32> {
        let raw = self.read_counter(var as usize) & 0xFFFF;
        (raw != 0xFFFF).then_some(raw)
    }

    /// `Handle_DISPLAY_TIMER` (`ScriptThread.cpp:2570-2578`): create a
    /// pager timer of the seconds at 0xA and store its id in the timer
    /// variable at 0x8.
    fn op_display_timer(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let seconds = self.i16_at(off, 0xA).unwrap_or(0) as i32;
        let id = self.create_timer(seconds);
        self.write_counter(var as usize, id);
        self.next(t);
    }

    /// `Handle_CLEAR_TIMERS` (`ScriptThread.cpp:3813-3824`): clear the
    /// pager of the timer variable at 0x8 (unless it is still the -1 of
    /// the declaration) and store 0 back into the variable.
    fn op_clear_timers(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        if let Some(id) = self.pager_id_of(var) {
            self.clear_pager(id);
        }
        self.write_counter(var as usize, 0);
        self.next(t);
    }

    /// `Handle_ADD_ONSCREEN_COUNTER` (`ScriptThread.cpp:6619-6628`):
    /// bind the counter at 0xA to a pager and store the pager's id in
    /// the onscreen-counter variable at 0x8.
    fn op_add_on_screen_counter(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let counter = self.u16_at(off, 0xA).unwrap_or(0) as usize;
        let id = self.add_on_screen_counter(counter);
        self.write_counter(var as usize, id);
        self.next(t);
    }

    /// `Handle_CLEAR_COUNTER` (`ScriptThread.cpp:6630-6649`), shared by
    /// `CLEAR_COUNTER` (415: the counter unbinds) and
    /// `CLEAR_CLOCK_ONLY` (416: the timer goes off): the pager of the
    /// variable at 0x8.
    fn op_clear_counter(&mut self, t: usize, off: usize, opcode: u16) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        if let Some(id) = self.pager_id_of(var) {
            if opcode == CLEAR_COUNTER {
                self.clear_counter_only(id);
            } else {
                self.clear_clock_only(id);
            }
        }
        self.next(t);
    }

    /// `Handle_ADD_TIME` (`ScriptThread.cpp:6843-6851`): add the seconds
    /// of the command's second parameter pair (0xC) to the timer of the
    /// pager the variable at 0x8 names.  No shipped mission uses it; the
    /// layout follows `SCR_FOUR_PARAMS`.
    fn op_add_time(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let seconds = self.s32_at(off, 0xC).unwrap_or(0);
        if let Some(id) = self.pager_id_of(var) {
            self.add_pager_time(id, 30 * seconds);
        }
        self.next(t);
    }

    /// `Handle_START_BASIC_KF` (`ScriptThread.cpp:6700-6747`): start the
    /// kill frenzy of the template head.  While another frenzy runs, this
    /// frenzy's trigger is re-armed and the thread returns (the frenzy
    /// starts when its trigger fires again); otherwise the trigger is
    /// disarmed, the "KILL FRENZY!" message and voice play, the skull
    /// object is deleted, the frenzy brief shows and the player takes
    /// the frenzy weapon.  The save mask of started frenzies
    /// (`mStartedBasicKfMask`) is not modelled (documented): a reload
    /// re-arms every trigger anyway.
    fn op_start_basic_kf(&mut self, t: usize, off: usize) {
        let trigger = self.u16_at(off, 0x8).unwrap_or(0);
        let brief_id = self.u16_at(off, 0xA).unwrap_or(0);
        let obj = self.u16_at(off, 0xC).unwrap_or(0);
        let player = self.u16_at(off, 0xE).unwrap_or(0);
        let weapon = self.u8_at(off, 0x10).unwrap_or(0);
        if self.kill_frenzy_active {
            self.set_trigger_armed(trigger, true);
            self.op_return(t);
            return;
        }
        self.kill_frenzy_active = true;
        self.set_trigger_armed(trigger, false);
        // `ShowMessage(Find("kfstart"), important_3)`
        // (ScriptThread.cpp:6706): the centred message overlay.
        self.pending_messages.push("kfstart".to_string());
        self.pending_voices.push(12); // voice_line::killfrenzy_12
        if self.entity_kind_of(obj) == Some(CleanupKind::Object) {
            self.pending_entity_commands.push(EntityCommand::Delete {
                var: obj,
                kind: CleanupKind::Object,
            });
        }
        self.push_brief(t, brief_id as i32);
        if weapon < 15 || weapon > 27 {
            // Ped weapons (weapon_type::car_bomb is 15); 28 is "none".
            if weapon != 28 {
                self.pending_char_commands.push(CharCommand::SetKFWeapon {
                    var: player,
                    weapon,
                });
            }
        } else {
            self.pending_char_commands
                .push(CharCommand::SetKFCarWeapon {
                    var: player,
                    weapon,
                });
        }
        self.next(t);
    }

    /// `Handle_DO_BASIC_KF` (`ScriptThread.cpp:6749-6834`): run the
    /// frenzy.  The first visit creates the pager timer (`mTimeLimit`
    /// seconds) and binds the countdown counter; later visits show the
    /// kills left (`mTargetTotal` minus the bonus progress) and stay on
    /// the command (no `Next`) until the bonus resolves - by reaching
    /// its target or by its time limit - paying the reward, or failing
    /// on the player's death/bust.
    fn op_do_basic_kf(&mut self, t: usize, off: usize) {
        let bonus = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        let timer = self.u16_at(off, 0xA).unwrap_or(0);
        let time_limit = self.s32_at(off, 0xC).unwrap_or(0);
        let onscreen = self.u16_at(off, 0x10).unwrap_or(0);
        let counter = self.u16_at(off, 0x12).unwrap_or(0);
        let target_total = self.u16_at(off, 0x14).unwrap_or(0) as i32;
        let player = self.u16_at(off, 0x18).unwrap_or(0);
        let reward_type = self.u16_at(off, 0x1A).unwrap_or(0);
        let reward_value = self.s32_at(off, 0x1C).unwrap_or(0);
        if !self.threads[t].cmd_initialised {
            let id = self.create_timer(time_limit);
            self.write_counter(timer as usize, id);
            let id = self.add_on_screen_counter(counter as usize);
            self.write_counter(onscreen as usize, id);
            self.threads[t].cmd_initialised = true;
            return;
        }
        if self.get_bonus_result_at(bonus) == -2 {
            // in_progress: the countdown shows the kills left.
            let left = target_total - self.bonus_progress_at(bonus);
            self.write_counter(counter as usize, left);
            let down = self
                .entity(player)
                .is_some_and(|e| e.kind == EntityKind::Char && (e.dead || e.busted));
            if down {
                let rule = self.read_counter(bonus) as usize;
                if let Some(bonus) = self.bonuses.get_mut(rule) {
                    bonus.state = -4; // DeactivateBonus: reads failed next
                }
                self.pending_char_commands
                    .push(CharCommand::ClearKFWeapon { var: player });
            }
            return;
        }
        // The bonus resolved: clear the pager and the frenzy weapon.
        if let Some(id) = self.pager_id_of(timer) {
            self.clear_pager(id);
        }
        self.write_counter(timer as usize, 0);
        self.pending_char_commands
            .push(CharCommand::ClearKFWeapon { var: player });
        self.kill_frenzy_active = false;
        if self.get_bonus_result_at(bonus) == -3 {
            // passed: "kfpass" (the message overlay), wanted cleared,
            // the secret counts, paid.
            self.pending_messages.push("kfpass".to_string());
            self.pending_char_commands
                .push(CharCommand::ClearWanted { var: player });
            self.inc_secrets(true);
            match reward_type {
                1 => {
                    self.pending_char_commands.push(CharCommand::AddScore {
                        var: player,
                        amount: reward_value,
                    });
                    self.pending_voices.push(19); // frenzypassed_19
                }
                2 => {
                    self.pending_char_commands
                        .push(CharCommand::AddScoreMultiplier {
                            var: player,
                            amount: reward_value,
                        });
                    self.pending_voices.push(19);
                }
                _ => {
                    // type 3 pays an extra life; the rebuild has no lives
                    // (the player respawns) - documented no-op.
                    self.pending_voices.push(19);
                }
            }
        } else {
            self.pending_messages.push("kffail".to_string());
            self.inc_secrets(false);
            self.pending_voices.push(18); // frenzyfail_18
        }
        self.next(t);
    }

    /// `Handle_SET_ENTER_STATUS` (`ScriptThread.cpp:6487-6517`), shared
    /// by `SET_ENTER_STATUS` (400) and `SET_ALL_CONTROLS` (407): the new
    /// state at 0xA (1 enables, anything else disables) of the local
    /// player's controls.  The ped variable at 0x8 is read by the engine
    /// and unused (the comment there notes the multiplayer desync).
    fn op_set_player_controls(&mut self, t: usize, off: usize, opcode: u16) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let on = self.u8_at(off, 0xA).unwrap_or(0) == 1;
        if opcode == SET_ENTER_STATUS {
            self.pending_char_commands
                .push(CharCommand::SetEnterVehicles { var, on });
        } else {
            self.pending_char_commands
                .push(CharCommand::SetAllControls { var, on });
        }
        self.next(t);
    }

    /// `Handle_NO_CHARS_OFF_BUS` (`ScriptThread.cpp:6407`,
    /// `SCR_SET_STATE`): status 1 stops the bus passengers getting off.
    fn op_no_chars_off_bus(&mut self, t: usize, off: usize) {
        let on = self.u8_at(off, 0xA).unwrap_or(0) == 1;
        self.pending_entity_commands
            .push(EntityCommand::NoCharsOffBus { on });
        self.next(t);
    }

    /// `Handle_MAKE_CAR_DUMMY` (`ScriptThread.cpp:2211-2224`): the car at
    /// the variable (0x8) gets a driver and AI control (the renderer
    /// spawns the dummy driver and starts its traffic AI).
    fn op_make_car_dummy(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands
            .push(EntityCommand::MakeCarDummy { var });
        self.next(t);
    }

    /// `Handle_SETUP_MODEL_CHECK` (`ScriptThread.cpp:5460`): name the
    /// car model to watch - the operand at 0x8 is the model id itself
    /// (`mModelToCheckDestroy = gBasePtr->mIndex`).
    fn op_setup_model_check(&mut self, t: usize, off: usize) {
        self.model_to_check = self.u16_at(off, 0x8).unwrap_or(0) as i32;
        self.next(t);
    }

    /// `Handle_MODEL_CHECK` (`ScriptThread.cpp:5465-5473`): true when a
    /// car of the watched model blew up since the last script pass.
    fn op_model_check(&mut self, t: usize, _off: usize) {
        self.threads[t].cond_result = self.model_check_destroyed as i32;
        self.next(t);
    }

    /// Note a car destruction for `MODEL_CHECK` (`Car.cpp:3635` and
    /// `:3879`: the exploding car's model against `mModelToCheckDestroy`).
    /// The renderer calls this from `explode_car`.
    pub fn note_car_model_destroyed(&mut self, model: i32) {
        if self.model_to_check != 87 && self.model_to_check == model {
            self.model_check_destroyed = true;
        }
    }

    /// `Handle_PUT_CAR_ON_TRAILER` (`ScriptThread.cpp:5713-5740,
    /// `SCR_PUT_CAR_ON_TRAILER`): attach the car at 0x8 on the trailer
    /// car at 0xA (its cab when it pulls one).
    fn op_put_car_on_trailer(&mut self, t: usize, off: usize) {
        let car_var = self.u16_at(off, 0x8).unwrap_or(0);
        let trailer_var = self.u16_at(off, 0xA).unwrap_or(0);
        self.pending_entity_commands
            .push(EntityCommand::PutCarOnTrailer {
                car_var,
                trailer_var,
            });
        self.next(t);
    }

    /// `Handle_IS_TRAILER_ATT` (`ScriptThread.cpp:4226-4255`): with both
    /// variables equal, true when the car is a trailer part (a trailer
    /// or a cab pulling one); else true when the car has the named
    /// trailer attached (`HasAttachedTrailer`).
    fn op_is_trailer_att(&mut self, t: usize, off: usize) {
        let car_var = self.u16_at(off, 0x8).unwrap_or(0);
        let other_var = self.u16_at(off, 0xA).unwrap_or(0);
        let car = self.entity(car_var);
        let result = if car_var == other_var {
            car.is_some_and(|e| {
                e.kind == EntityKind::Car && (e.is_trailer || e.trailer_partner.is_some())
            })
        } else {
            car.is_some_and(|e| e.kind == EntityKind::Car && e.trailer_partner == Some(other_var))
        };
        self.threads[t].cond_result = result as i32;
        self.next(t);
    }

    /// `SCRCMD_ADD_SCORE` (`ScriptThread.cpp:2819-2843`, the
    /// `ADD_SCORE1` form): the char at 0x8 gains the `s32` at 0xC of
    /// score when it is the player (the renderer checks).
    fn op_add_score1(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let amount = self.s32_at(off, 0xC).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::AddScore { var, amount });
        self.next(t);
    }

    /// `Handle_ADD_SCORE2` (`ScriptThread.cpp:2845-2861`): the score is
    /// the value of the counter the command names at 0xC, read live.
    fn op_add_score2(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let counter = self.u16_at(off, 0xC).unwrap_or(0) as usize;
        let amount = self.read_counter(counter);
        self.pending_char_commands
            .push(CharCommand::AddScore { var, amount });
        self.next(t);
    }

    /// `Handle_ADD_MULTIPLIER` (`ScriptThread.cpp:5237-5244`): add the
    /// command's amount (`mCounterIdx` @0x8) to the player's score
    /// multiplier.  The char var @0x8 must be the player.
    fn op_add_score_multiplier(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let amount = self.u16_at(off, 0xA).unwrap_or(0) as i32;
        self.pending_char_commands
            .push(CharCommand::AddScoreMultiplier { var, amount });
        self.next(t);
    }

    /// `Handle_CLEAR_WANTED_LEVEL` (`ScriptThread.cpp:3958-3963`): the
    /// char at 0x8 (the player, in every script) loses its wanted level.
    fn op_clear_wanted(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::ClearWanted { var });
        self.next(t);
    }

    /// `Handle_SET_MODEL_WANTED` (`ScriptThread.cpp:6853-6859`): set the
    /// wanted car model (`mSigned2` at 0xA), or `none` when -1.  Stored on
    /// the VM but not yet acted on (documented simplification).
    fn op_set_model_wanted(&mut self, t: usize, off: usize) {
        let model = self.i16_at(off, 0xA).unwrap_or(0);
        self.wanted_car_model = if model == -1 {
            None
        } else {
            Some(model as u16)
        };
        self.next(t);
    }

    /// The gang name of a respect command (`mIndex` at 0x8 is a string
    /// id) and its char variable (0xC).
    fn respect_operands(&self, off: usize) -> (String, u16) {
        let gang = self
            .u16_at(off, 0x8)
            .and_then(|id| self.find_string(id))
            .unwrap_or("")
            .to_string();
        let var = self.u16_at(off, 0xC).unwrap_or(0);
        (gang, var)
    }

    /// `Handle_CHANGE_RESPECT` (`ScriptThread.cpp:3484-3518`):
    /// `SET_CHAR_RESPECT` (225) sets the gang's respect to
    /// `20 * (u8)amount`; `CHANGE_RESPECT` (262) moves it by the signed
    /// `20 * amount`; `CHANGE_GANG_RESP` (393) moves it by
    /// `20 * (u8)amount` wrapped through the engine's `char` parameter
    /// (the shipped amounts are small, so the wrap never bites).
    fn op_set_char_respect(&mut self, t: usize, off: usize) {
        let (gang, var) = self.respect_operands(off);
        let amount = self.i16_at(off, 0xA).unwrap_or(0);
        let value = (20 * (amount as u8 as i32)) as i8 as i32;
        self.pending_char_commands
            .push(CharCommand::SetGangRespect { var, gang, value });
        self.next(t);
    }

    fn op_change_respect(&mut self, t: usize, off: usize, byte_amount: bool) {
        let (gang, var) = self.respect_operands(off);
        let amount = self.i16_at(off, 0xA).unwrap_or(0);
        let delta = if byte_amount {
            (20 * (amount as u8 as i32)) as i8 as i32
        } else {
            20 * amount as i32
        };
        self.pending_char_commands
            .push(CharCommand::ChangeGangRespect { var, gang, delta });
        self.next(t);
    }

    /// `Handle_SET_THREAT_REACT` / `Handle_SET_THREAT_SEARCH`
    /// (`ScriptThread.cpp:4027-4032`): store the value (0xA) on the ped
    /// at the char variable (0x8).
    fn op_set_threat(&mut self, t: usize, off: usize, react: bool) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let value = self.i16_at(off, 0xA).unwrap_or(0);
        self.pending_char_commands.push(if react {
            CharCommand::SetThreatReact { var, value }
        } else {
            CharCommand::SetThreatSearch { var, value }
        });
        self.next(t);
    }

    /// `Handle_CHAR_DO_NOTHING` (`ScriptThread.cpp:6194-6204`):
    /// `ForceDoNothing` on the ped at the variable (0x8).
    fn op_char_do_nothing(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::DoNothing { var });
        self.next(t);
    }

    /// `Handle_PED_GRAPHIC` (`ScriptThread.cpp:6247-6258`): set the ped's
    /// graphic type and remap palette (`SCR_SET_CHAR_GRAPHIC_TYPE`: var
    /// @0x8, graphic type @0xC, remap @0xA).  Visual in the rebuild -
    /// applied to the ped's sprite graphic/remap fields.
    fn op_ped_graphic(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let graphic = self.u16_at(off, 0xC).unwrap_or(0);
        let remap = self.u8_at(off, 0xA).unwrap_or(0);
        self.pending_char_commands.push(CharCommand::SetPedGraphic {
            var,
            graphic,
            remap,
        });
        self.next(t);
    }

    /// `Handle_ADD_CHAR_TO_GANG` (`ScriptThread.cpp:4419-4430`): the
    /// character at the variable (0x8) joins the named gang (string id
    /// at 0xA).
    fn op_add_char_to_gang(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let gang = self
            .u16_at(off, 0xA)
            .and_then(|id| self.find_string(id))
            .unwrap_or("")
            .to_string();
        self.pending_char_commands
            .push(CharCommand::AddToGang { var, gang });
        self.next(t);
    }

    /// `SCRCMD_THREAT_SEARCH_REACT_ADD_GROUP` (`ScriptThread.cpp:4024`,
    /// the `ADD_GROUP` branch): the character at the variable (0x8) gains
    /// `mObjective` (0xA) followers (`SpawnPedGroupFollowers`).
    fn op_add_group(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let count = self.i16_at(off, 0xA).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::AddGroup { var, count });
        self.next(t);
    }

    /// `SCRCMD_CHAR_GROUP` (`ScriptThread.cpp:4091-4113`): the two
    /// variables name the group's member and the ped acted on -
    /// `ADD_CHAR_TO_GROUP` (235) adds the ped at 0xA to the group of the
    /// ped at 0x8, `MAKE_LEADER` (259) makes the ped at 0xA the leader of
    /// that group (the old leader joins the member list).
    fn op_char_group(&mut self, t: usize, off: usize, kind: u16) {
        let group_var = self.u16_at(off, 0x8).unwrap_or(0);
        let char_var = self.u16_at(off, 0xA).unwrap_or(0);
        let command = if kind == MAKE_LEADER {
            CharCommand::MakeLeader {
                group_var,
                new_leader_var: char_var,
            }
        } else {
            CharCommand::AddCharToGroup {
                group_var,
                char_var,
            }
        };
        self.pending_char_commands.push(command);
        self.next(t);
    }

    /// `Handle_IS_GROUP_IN_CAR` (`ScriptThread.cpp:4377-4400`): every
    /// member of the group of the character at the variable (0x8) sits in
    /// a car; a character out of a group (or with no living members) is
    /// in a car himself.
    fn op_is_group_in_car(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let in_car = self.entity(var).is_some_and(|e| {
            e.kind == EntityKind::Char
                && if e.group_count == 0 {
                    e.in_car.is_some()
                } else {
                    e.group_all_in_car
                }
        });
        self.threads[t].cond_result = in_car as i32;
        self.next(t);
    }

    /// `Handle_SET_GROUP_TYPE` (`ScriptThread.cpp:6179-6192`): the
    /// formation type of the group of the character at the variable
    /// (0x8) - 0 = the members follow the leader, 1 = chain.
    fn op_set_group_type(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let group_type = self.i16_at(off, 0xC).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::SetGroupType { var, group_type });
        self.next(t);
    }

    /// `Handle_DESTROY_GROUP` (`ScriptThread.cpp:6657-6669`): the group
    /// of the character at the variable (0x8) is destroyed.
    fn op_destroy_group(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::DestroyGroup { var });
        self.next(t);
    }

    /// `Handle_CHECK_NUM_ALIVE` (`ScriptThread.cpp:4064-4080`): the group
    /// of the character at the variable (0x8) has at least `mObjective`
    /// (0xA) living members.
    fn op_check_num_alive(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let target = self.i16_at(off, 0xA).unwrap_or(0) as i32;
        let alive = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.group_count as i32 >= target);
        self.threads[t].cond_result = alive as i32;
        self.next(t);
    }

    /// `Handle_ADD_PATROL_POINT` (`ScriptThread.cpp:3581-3599`): the
    /// character at the variable (0x8) gains the waypoint at 0xC/0x10/0x14
    /// and the patrol objective.  The engine stores the points as whole
    /// `PatrolPoint` u8 tiles (`ToInt`), so the coordinates truncate and
    /// wrap to a byte.
    fn op_add_patrol_point(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let tile =
            |delta: usize| (self.fix16_at(off, delta).unwrap_or(0.0).trunc() as i32) as u8 as f32;
        self.pending_char_commands
            .push(CharCommand::AddPatrolPoint {
                var,
                x: tile(0xC),
                y: tile(0x10),
                z: tile(0x14),
            });
        self.next(t);
    }

    /// `Handle_CHAR_DRIVE_AGGR` (`ScriptThread.cpp:5632-5640`): the
    /// character at the variable (0x8) drives its car aggressively
    /// (`mStatus` at 0xA).
    fn op_set_drive_aggressive(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let on = self.u8_at(off, 0xA).unwrap_or(0) != 0;
        self.pending_char_commands
            .push(CharCommand::SetDriveAggressive { var, on });
        self.next(t);
    }

    /// `SCRCMD_SET_SPEED` (`ScriptThread.cpp:5642-5656`, the
    /// `CHAR_DRIVE_SPEED` branch): the character's run speed (`mValue`,
    /// Fix16 at 0xA).
    fn op_set_run_speed(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let speed = self.fix16_at(off, 0xA).unwrap_or(0.8);
        self.pending_char_commands
            .push(CharCommand::SetRunSpeed { var, speed });
        self.next(t);
    }

    /// `Handle_SET_CHAR_OCCUPATION` (`ScriptThread.cpp:2604-2612`): the
    /// character at the variable (0x8) takes the occupation (`mU32` at
    /// 0xC).
    fn op_set_char_occupation(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let occupation = self.i16_at(off, 0xC).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::SetOccupation { var, occupation });
        self.next(t);
    }

    /// `Handle_SPOTTED_PLAYER` (`ScriptThread.cpp:4319-4331`): the
    /// character at the variable (0x8) has spotted the player
    /// (`HasSpottedPlayer`).  The rebuild's threat search sets the flag
    /// from its line-of-sight check.
    fn op_spotted_player(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let spotted = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.spotted_player);
        self.threads[t].cond_result = spotted as i32;
        self.next(t);
    }

    /// `LocSecChar` (`ScriptThread.cpp:6328-6377`): the first character
    /// (0x8) stands inside the rectangle around the second (0xA) - the
    /// centre is the second character's place, the ranges (0xC/0x10,
    /// Fix16) the full width and height.  `LOC_SECOND_CHAR` (367) then
    /// asks the first to exist (the engine's `HasGameObject`),
    /// `LOC_SEC_CHAR_CAR` (381) that it sits in a car, and
    /// `LOC_SEC_CHAR_ANY` (382) nothing more.  The engine also matches the
    /// height level (`testZ.ToUInt8() == centerZ.ToUInt8`); like the
    /// locate-char checks the rebuild drops the level match.
    fn op_loc_sec_char(&mut self, t: usize, off: usize, kind: u16) {
        let char1 = self.u16_at(off, 0x8).unwrap_or(0);
        let char2 = self.u16_at(off, 0xA).unwrap_or(0);
        let half_w = self.fix16_at(off, 0xC).unwrap_or(0.0) / 2.0;
        let half_h = self.fix16_at(off, 0x10).unwrap_or(0.0) / 2.0;
        let in_rect = match (self.entity(char1), self.entity(char2)) {
            (Some(e1), Some(e2)) => (e1.x - e2.x).abs() <= half_w && (e1.y - e2.y).abs() <= half_h,
            _ => false,
        };
        let state_ok = match kind {
            LOC_SEC_CHAR_CAR => self
                .entity(char1)
                .is_some_and(|e| e.kind == EntityKind::Char && e.in_car.is_some()),
            // LOC_SECOND_CHAR: the engine asks `HasGameObject` - a
            // resolved character always has one; LOC_SEC_CHAR_ANY asks
            // nothing more.
            _ => true,
        };
        self.threads[t].cond_result = (in_rect && state_ok) as i32;
        self.next(t);
    }

    /// `Handle_GET_CAR_FROM_CRANE` (`ScriptThread.cpp:3723-3751`): the car
    /// on the hook of the crane at the variable (0xA) is bound to the car
    /// variable (0x8); the condition is whether the crane carries a car
    /// (the game syncs the hooked cranes every tick).  The engine leaves
    /// the car on the hook.
    fn op_get_car_from_crane(&mut self, t: usize, off: usize) {
        let car_var = self.u16_at(off, 0x8).unwrap_or(0);
        let crane_bp = self.u16_at(off, 0xA).unwrap_or(0) as usize;
        let hooked = self.hooked_crane_bps.contains(&crane_bp);
        if hooked {
            self.pending_entity_commands
                .push(EntityCommand::GetCarFromCrane { crane_bp, car_var });
        }
        self.threads[t].cond_result = hooked as i32;
        self.next(t);
    }

    /// `SCRCMD_ENABLE_DISABLE_CRANE`
    /// (`ScriptThread.cpp:SCRCMD_ENABLE_DISABLE_CRANE`): the crane of the
    /// declaration at the variable (0x8) starts (`ENABLE_CRANE`) or stops
    /// (`DISABLE_CRANE`) working (`Crane::mDisabled`).
    fn op_crane_switch(&mut self, t: usize, off: usize, enabled: bool) {
        let bp = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        self.pending_entity_commands
            .push(EntityCommand::CraneSwitch { bp, enabled });
        self.next(t);
    }

    /// `Handle_CREATE_SOUND` (`ScriptThread.cpp:5922-5927`, the
    /// `SOUND_DECSET` handler): creates a sound object at runtime - the
    /// position (Fix16 at 0xC), the sound id (0x18) and the play type
    /// (0x19; nonzero = `PLAY_INSTANT`).
    fn op_create_sound(&mut self, t: usize, off: usize) {
        let sound = crate::sounds::SoundObject {
            kind: self.u8_at(off, 0x18).unwrap_or(0),
            x: self.fix16_at(off, 0xC).unwrap_or(0.0),
            y: self.fix16_at(off, 0x10).unwrap_or(0.0),
            z: self.fix16_at(off, 0x14).unwrap_or(0.0),
            instant: self.u8_at(off, 0x19).unwrap_or(0) != 0,
        };
        self.pending_entity_commands
            .push(EntityCommand::CreateSound { sound });
        self.next(t);
    }

    /// `Handle_SET_FAV_CAR` (`ScriptThread.cpp:6519-6531`): the car model
    /// the character at the variable (0x8) favours (`mFavouriteCar` at
    /// 0xC) - `Ped::mGangCarModel`.
    fn op_set_fav_car(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let model = self.u16_at(off, 0xC).unwrap_or(0);
        self.pending_char_commands
            .push(CharCommand::SetFavCar { var, model });
        self.next(t);
    }

    /// `Handle_SET_AMBIENT` (`ScriptThread.cpp:7179`,
    /// `MapRenderer::SetAmbientLevel`): the ambient light level of the
    /// level (`mLevel`, Fix16 at 0x8, 0..1).  The engine fades over
    /// `mTime` ticks (0xC); the rebuild sets it at once (documented
    /// simplification).
    fn op_set_ambient(&mut self, t: usize, off: usize) {
        let level = self.fix16_at(off, 0x8).unwrap_or(0.0).clamp(0.0, 1.0);
        self.pending_entity_commands
            .push(EntityCommand::SetAmbient { level });
        self.next(t);
    }

    /// `Handle_MAKE_MUGGERS` (`ScriptThread.cpp:6313-6323`): half of the
    /// spawned peds become muggers (`PedManager::mMakeAllMuggers`) while
    /// `mStatus` (0xA) is 1.
    fn op_make_muggers(&mut self, t: usize, off: usize) {
        let on = self.u8_at(off, 0xA).unwrap_or(0) == 1;
        self.pending_entity_commands
            .push(EntityCommand::MakeMuggers { on });
        self.next(t);
    }

    /// `Handle_CHANGE_POLICE` (`ScriptThread.cpp:6503`,
    /// `Handle_DECLARE_POLICE`): the maximum wanted stars the police
    /// answer to (`Police::mMaxWantedStars`, `mWantedLevel` at 0xA).
    fn op_change_police(&mut self, t: usize, off: usize) {
        let max_stars = self.u16_at(off, 0xA).unwrap_or(6) as u8;
        self.pending_entity_commands
            .push(EntityCommand::ChangePolice { max_stars });
        self.next(t);
    }

    /// `Handle_SET_CHAR_OBJ_FOLLOW` (`ScriptThread.cpp:3122-3155`): the
    /// character's objective (as `SET_CHAR_OBJ*`, the id at 0xA), then the
    /// car it follows (0xC) and the offset point it keeps - the angle in
    /// degrees (0xE) and the distance (Fix16 at 0x10).
    fn op_set_char_obj_follow(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_char_commands.push(CharCommand::SetFollowCar {
            var,
            objective: self.i16_at(off, 0xA).unwrap_or(0),
            car_var: self.u16_at(off, 0xC).unwrap_or(0),
            angle: self.u16_at(off, 0xE).unwrap_or(0),
            distance: self.fix16_at(off, 0x10).unwrap_or(1.0),
        });
        self.next(t);
    }

    /// The kind of the entity the command at the variable declares, for
    /// `DELETE_ITEM` (`GetEntityTypeOfCommand`: char_1 / car_2 /
    /// object_3; the lights, sounds and the radio stations the engine
    /// also frees are not tracked by the rebuild).
    fn entity_kind_of(&self, var: u16) -> Option<CleanupKind> {
        match self.header(var as usize).map(|h| h.kind)? {
            // char_1: PLAYER_PED, CHAR_DEC, CHAR_DECSET_2D/3D, CREATE_CHAR.
            5..=8 | 41 | 42 => Some(CleanupKind::Ped),
            // car_2: CAR_DEC, CAR_DECSET*, PARKED_CAR_DECSET*, CREATE_CAR.
            9..=13 | 43..=46 | 425..=428 => Some(CleanupKind::Car),
            // object_3: OBJ_DEC, OBJ_DECSET*, CREATE_OBJ*.
            14..=20 | 47..=52 => Some(CleanupKind::Object),
            _ => None,
        }
    }

    /// `Handle_DELETE_ITEM` (`ScriptThread.cpp:2812-2816`,
    /// `DeallocOrDeleteItem`): deallocate the entity the command at the
    /// variable (0x8) declared - a car, a character or an object.
    fn op_delete_item(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        if let Some(kind) = self.entity_kind_of(var) {
            self.pending_entity_commands
                .push(EntityCommand::Delete { var, kind });
        }
        self.next(t);
    }

    /// `SCRCMD_GIVE_WEAPON` (`ScriptThread.cpp:2656-2681`): the engine
    /// decides char vs car with `GetEntityTypeOfCommand` on the command's
    /// declaration.  A char - the player or a ped - gains the weapon (0xA)
    /// with the ammo the command names: `GIVE_WEAPON1` the engine's `100`
    /// default marker, `GIVE_WEAPON2` the field at 0xC.  A car gains it with
    /// 50 ammo (always).  The target is resolved from the live entity first
    /// (the player and runtime-spawned chars are not declarations), with the
    /// declaration opcode as the fallback.
    fn op_give_weapon(&mut self, t: usize, off: usize, opcode: u16) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let weapon = self.u16_at(off, 0xA).unwrap_or(0) as u8;
        let kind = self
            .entity(var)
            .map(|e| e.kind)
            .or_else(|| match self.entity_kind_of(var) {
                Some(CleanupKind::Ped) => Some(EntityKind::Char),
                Some(CleanupKind::Car) => Some(EntityKind::Car),
                Some(CleanupKind::Object) => Some(EntityKind::Object),
                None => None,
            });
        match kind {
            Some(EntityKind::Car) => {
                self.pending_entity_commands
                    .push(EntityCommand::GiveCarWeapon {
                        var,
                        weapon,
                        ammo_clips: 50,
                    })
            }
            Some(EntityKind::Char) => {
                let ammo = if opcode == GIVE_WEAPON2 {
                    self.u16_at(off, 0xC).unwrap_or(0) as u8
                } else {
                    crate::weapons::DEFAULT_AMMO_MARKER
                };
                self.pending_char_commands
                    .push(CharCommand::GivePedWeapon { var, weapon, ammo });
            }
            _ => {}
        }
        self.next(t);
    }

    /// `Handle_CAR_IN_AREA` (`ScriptThread.cpp:2706-2734`): the car at
    /// the variable (0x8) stands in the command's rectangle - centre
    /// (0xC, 0x10), size (0x18, 0x1C).  The engine tests the car's
    /// rotated sprite against the rectangle; the rebuild tests the car's
    /// centre against the axis-aligned rectangle (a simplification).
    fn op_car_in_area(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let cx = self.fix16_at(off, 0xC).unwrap_or(0.0);
        let cy = self.fix16_at(off, 0x10).unwrap_or(0.0);
        let half_w = self.fix16_at(off, 0x18).unwrap_or(0.0) / 2.0;
        let half_h = self.fix16_at(off, 0x1C).unwrap_or(0.0) / 2.0;
        let inside = self.entity(var).is_some_and(|e| {
            e.kind == EntityKind::Car && (e.x - cx).abs() <= half_w && (e.y - cy).abs() <= half_h
        });
        self.threads[t].cond_result = inside as i32;
        self.next(t);
    }

    /// The entity commands queued this tick; the renderer applies them.
    pub fn take_entity_commands(&mut self) -> Vec<EntityCommand> {
        std::mem::take(&mut self.pending_entity_commands)
    }

    /// `Locate` (`ScriptThread.cpp:2967-3040`), the three locating
    /// forms: the character at the variable (0x8) stands in the
    /// command's rectangle (centre 0xC/0x10, size 0x18/0x1C) - `_ANY`
    /// however it stands, `_ONFOOT` on foot, `_BY_CAR` in a car.  The
    /// engine also matches the height level; the rebuild checks the
    /// rectangle and the standing state (the level match is a
    /// simplification it drops).
    fn op_locate_char(&mut self, t: usize, off: usize, kind: u16) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let cx = self.fix16_at(off, 0xC).unwrap_or(0.0);
        let cy = self.fix16_at(off, 0x10).unwrap_or(0.0);
        let half_w = self.fix16_at(off, 0x18).unwrap_or(0.0) / 2.0;
        let half_h = self.fix16_at(off, 0x1C).unwrap_or(0.0) / 2.0;
        let in_rect = self
            .entity(var)
            .is_some_and(|e| (e.x - cx).abs() <= half_w && (e.y - cy).abs() <= half_h);
        let state_ok = match kind {
            LOCATE_CHAR_ONFOOT => self
                .entity(var)
                .is_some_and(|e| e.kind == EntityKind::Char && e.in_car.is_none()),
            LOCATE_CHAR_BY_CAR => self
                .entity(var)
                .is_some_and(|e| e.kind == EntityKind::Char && e.in_car.is_some()),
            _ => true,
        };
        self.threads[t].cond_result = (in_rect && state_ok) as i32;
        self.next(t);
    }

    /// `Handle_CHECK_OBJ_MODEL` (`ScriptThread.cpp:6227-6241`): the
    /// object at the variable (0x8) has the model (`mU32` at 0xC).
    fn op_check_obj_model(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let model = self.u16_at(off, 0xC).unwrap_or(0);
        let matches = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Object && e.model == model);
        self.threads[t].cond_result = matches as i32;
        self.next(t);
    }

    /// `Handle_CHECK_SCORE` (`ScriptThread.cpp:3826-3844`): the player's
    /// score is over the command's target (`mTargetScore` at 0xC).  The
    /// engine resolves the character at 0x8 and checks it is the player;
    /// the rebuild's score is the player's (synced by the game), so the
    /// character variable is not consulted.
    fn op_check_score(&mut self, t: usize, off: usize) {
        let target = self.s32_at(off, 0xC).unwrap_or(0);
        self.threads[t].cond_result = (self.player_score > target) as i32;
        self.next(t);
    }

    /// `SCRCMD_CAR_WEAPON_KIND_PROOF` (`ScriptThread.cpp:5666-5710`):
    /// the car at the variable (0x8) takes (`mStatus == 1` at 0xA) or
    /// stops taking that damage.  The renderer sets or clears the
    /// `car_flag` bit; the car damage already honours them.
    fn op_car_resistance(&mut self, t: usize, off: usize, kind: u16) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let on = self.u8_at(off, 0xA).unwrap_or(0) == 1;
        let resistance = match kind {
            CAR_BULLETPROOF => CarResistance::Bullet,
            CAR_ROCKETPROOF => CarResistance::Rocket,
            _ => CarResistance::Flame,
        };
        self.pending_entity_commands
            .push(EntityCommand::CarResistance {
                var,
                resistance,
                on,
            });
        self.next(t);
    }

    /// `Handle_SET_NO_COLLIDE` / `Handle_CLEAR_NO_COLLIDE` (`ScriptThread.cpp:3899-3907`):
    /// set or clear the car's no-collision-damage flag (`car_flag::NoCollisionDamage`).
    fn op_car_no_collide(&mut self, t: usize, off: usize, on: bool) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_entity_commands
            .push(EntityCommand::CarNoCollide { var, on });
        self.next(t);
    }

    /// `Handle_CHANGE_CAR_LOCK` (`ScriptThread.cpp:5118-5164`): lock or
    /// unlock the car's doors.  The engine sets `Car_Door_Lock` (guarding
    /// the permanently locked car); the rebuild maps the lock to the
    /// car's enterability - the locked, permanently locked and
    /// player-lockout types block entering, the thief-lockout and
    /// unlocked types allow it, and `no_lock` (0) changes nothing.  The
    /// thief-vs-player distinction and the permanent guard are not
    /// modelled (the rebuild has no separate thief lockout).
    fn op_change_car_lock(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let lock_type = self.i16_at(off, 0xA).unwrap_or(0);
        self.pending_entity_commands
            .push(EntityCommand::ChangeCarLock { var, lock_type });
        self.next(t);
    }

    /// Read the zone string index (0x8) and value (0xC) from a `SET_*_ZONE`
    /// command, resolve the zone via the string table, and return its index
    /// in `self.zones` together with the value.
    fn zone_value(&self, off: usize) -> Option<(usize, i16)> {
        let zone_str_id = self.u16_at(off, 0x8)? as u16;
        let value = self.i16_at(off, 0xC)?;
        let zone_idx = self
            .strings
            .iter()
            .find(|entry| entry.str_id as u16 == zone_str_id)?
            .zone_idx as usize;
        Some((zone_idx, value))
    }

    /// `Handle_SET_CAR_DENSITY` (`ScriptThread.cpp:2236`): a zone's car
    /// density.
    fn op_set_car_density(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.car_density = value;
            }
        }
        self.next(t);
    }

    /// `Handle_SET_GOOD_CAR`: a zone's good car ratio.
    fn op_set_good_car(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.good_car_ratio = value;
            }
        }
        self.next(t);
    }

    /// `Handle_SET_BAD_CAR`: a zone's bad car ratio.
    fn op_set_bad_car(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.bad_car_ratio = value;
            }
        }
        self.next(t);
    }

    /// `Handle_SET_POLICE_CAR`: a zone's police car ratio.
    fn op_set_police_car(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.police_car_ratio = value;
            }
        }
        self.next(t);
    }

    /// `Handle_SET_PED_DENSITY`: a zone's ped density.
    fn op_set_ped_density(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.ped_density = value;
            }
        }
        self.next(t);
    }

    /// `Handle_SET_MUGGER`: a zone's mugger ratio.
    fn op_set_mugger(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.mugger_ratio = value;
            }
        }
        self.next(t);
    }

    /// `Handle_SET_CARTHIEF`: a zone's car thief ratio.
    fn op_set_carthief(&mut self, t: usize, off: usize) {
        if let Some((idx, value)) = self.zone_value(off) {
            if let Some(zone) = self.zones.get_mut(idx) {
                zone.car_thief_ratio = value;
            }
        }
        self.next(t);
    }

    /// `Handle_IS_CHAR_IN_GANG` (`ScriptThread.cpp:3864-3893`): the gang
    /// zone (type 14) at the character's place is the named gang.  The
    /// engine reads the player's current gang and a non-player's zone at
    /// its place; the rebuild looks the zone up at the character's place
    /// for both (the player's place is in the snapshot).
    fn op_is_char_in_gang(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let gang = self
            .u16_at(off, 0xA)
            .and_then(|id| self.find_string(id))
            .unwrap_or("")
            .to_string();
        let inside = self.entity(var).is_some_and(|e| {
            self.zone_at(e.x, e.y, ZONE_GANG)
                .is_some_and(|z| Self::zone_name_matches(&z.name, &gang))
        });
        self.threads[t].cond_result = inside as i32;
        self.next(t);
    }

    /// `Handle_IS_CHAR_IN_ZONE` (`ScriptThread.cpp:4163-4196`): the
    /// character stands in the named navigation (type 1) or local
    /// navigation (type 15) zone.
    fn op_is_char_in_zone(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let zone = self
            .u16_at(off, 0xA)
            .and_then(|id| self.find_string(id))
            .unwrap_or("")
            .to_string();
        let inside = self.entity(var).is_some_and(|e| {
            [ZONE_NAVIGATION, ZONE_LOCAL_NAVIGATION].iter().any(|&ty| {
                self.zone_at(e.x, e.y, ty)
                    .is_some_and(|z| Self::zone_name_matches(&z.name, &zone))
            })
        });
        self.threads[t].cond_result = inside as i32;
        self.next(t);
    }

    /// `IS_ITEM_ONSCREEN` (`ScriptThread.cpp:3240-3340`): the item (car,
    /// character or object) at the variable is in a player's view.  The
    /// engine projects the sprite; the rebuild checks the entity's place
    /// against the view rectangle synced this tick.
    fn op_is_item_onscreen(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let on_screen = match (self.entity(var), self.view_bounds) {
            (Some(e), Some((left, top, right, bottom))) => {
                e.x >= left && e.x <= right && e.y >= top && e.y <= bottom
            }
            _ => false,
        };
        self.threads[t].cond_result = on_screen as i32;
        self.next(t);
    }

    /// `Handle_DELAY_HERE` (`ScriptThread.cpp:3346-3363`): wait on this
    /// command for the operand ticks.  The countdown lives in the
    /// command's own `mSigned1` (0x8, the `mIndex` union): -1 arms it from
    /// `mUnsigned2` (0xA), each further tick decrements it, and reaching
    /// zero resets it to -1 and steps on.  Until then the thread stays.
    fn op_delay_here(&mut self, t: usize, off: usize) {
        let stored = self.i16_at(off, 0x8).unwrap_or(-1);
        if stored == -1 {
            let duration = self.i16_at(off, 0xA).unwrap_or(0);
            self.write_i16_at(off, 0x8, duration);
        } else {
            let left = stored - 1;
            if left == 0 {
                self.write_i16_at(off, 0x8, -1);
                self.next(t);
            } else {
                self.write_i16_at(off, 0x8, left);
            }
        }
    }

    /// `Handle_DELAY` (`ScriptThread.cpp:3366-3390`): like `DELAY_HERE`
    /// but the thread always steps on; the condition reports true while
    /// the delay runs (including the arming tick) and false on the tick
    /// it reaches zero, so a loop on the condition waits the delay out.
    fn op_delay(&mut self, t: usize, off: usize) {
        let stored = self.i16_at(off, 0x8).unwrap_or(-1);
        let delaying = if stored == -1 {
            let duration = self.i16_at(off, 0xA).unwrap_or(0);
            self.write_i16_at(off, 0x8, duration);
            true
        } else {
            let left = stored - 1;
            if left == 0 {
                self.write_i16_at(off, 0x8, -1);
                false
            } else {
                self.write_i16_at(off, 0x8, left);
                true
            }
        };
        self.threads[t].cond_result = delaying as i32;
        self.next(t);
    }

    /// `RespectOperator` (`ScriptThread.cpp:3520-3575`): the player's
    /// respect for the gang named at 0xC, over 20, compared against the
    /// target at 0xA (the char at 0x8 is the player whose respect the
    /// game syncs).  `IS` (231) equals, `LESS` (199) under, `GREATER`
    /// (198) over.
    fn op_check_respect(&mut self, t: usize, off: usize, kind: u16) {
        let gang = self
            .u16_at(off, 0xC)
            .and_then(|id| self.find_string(id))
            .unwrap_or("")
            .to_string();
        let target = self.i16_at(off, 0xA).unwrap_or(0) as i32;
        let respect = self.gang_respect_of(&gang) / 20;
        let cond = match kind {
            CHECK_RESPECT_IS => respect == target,
            CHECK_RESPECT_LESS => respect < target,
            _ => respect > target,
        };
        self.threads[t].cond_result = cond as i32;
        self.next(t);
    }

    /// `Handle_IS_CHAR_STUNNED` (`ScriptThread.cpp:4347-4361`): the
    /// character at the variable (0x8) is lying on the floor or at 25
    /// health or less; the snapshot carries the state.
    fn op_is_char_stunned(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let stunned = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.stunned);
        self.threads[t].cond_result = stunned as i32;
        self.next(t);
    }

    /// `Handle_CHAR_ARRESTED` (`ScriptThread.cpp:5555-5567`): the character
    /// at the variable is busted/arrested.  The engine reads `bBusted`; the
    /// rebuild has no separate arrest state for script peds, so it is mapped
    /// to the char being dead/incapacitated (`IS_CHAR_STUNNED` covers the
    /// knocked-down state).
    fn op_is_char_arrested(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let arrested = self
            .entity(var)
            .is_some_and(|e| e.kind == EntityKind::Char && e.dead);
        self.threads[t].cond_result = arrested as i32;
        self.next(t);
    }

    /// `Handle_IS_CHAR_HORN` (`ScriptThread.cpp:4127-4138`): the character
    /// at the variable (0x8) is in a car whose horn is sounding.  The
    /// snapshot carries the horn state of cars.
    fn op_is_char_horn(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let honking = self
            .entity(var)
            .and_then(|e| e.in_car)
            .and_then(|car_var| self.entity(car_var))
            .is_some_and(|e| e.kind == EntityKind::Car && e.horn_emitting);
        self.threads[t].cond_result = honking as i32;
        self.next(t);
    }

    /// Track a created object for the mission cleanup
    /// (`push_type_2_non_pickup_object`): the pickup models (64..=108
    /// and 200..=244) are tracked only when forced.
    fn push_cleanup_object(&mut self, var: u16, model: u16, forced: bool) {
        if forced || !((64..=108).contains(&model) || (200..=244).contains(&model)) {
            self.push_cleanup(var, CleanupKind::Object, forced);
        }
    }

    /// `SCRCMD_CREATE_CHAR` (`ScriptThread.cpp:2580-2589`): spawn the
    /// ped the command's own `SCR_CHAR_DATA_DEC` data declares, stored
    /// under the variable at 0x8; outside the level-start block the ped
    /// joins the mission cleanup list.
    fn op_create_char(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_creations.push(Creation::Char {
            var,
            x: self.fix16_at(off, 0xC).unwrap_or(0.0),
            y: self.fix16_at(off, 0x10).unwrap_or(0.0),
            z: self.fix16_at(off, 0x14).unwrap_or(0.0),
            rotation_deg: self.u16_at(off, 0x18).unwrap_or(0) as f32,
            remap: self.i16_at(off, 0x1A).unwrap_or(0),
            occupation: self.i16_at(off, 0x1C).unwrap_or(0),
        });
        if !self.threads[t].in_level_start {
            self.push_cleanup(var, CleanupKind::Ped, false);
        }
        self.next(t);
    }

    /// `SCRCMD_CREATE_CAR` (`ScriptThread.cpp:2190-2208`): spawn the car
    /// the command's own `SCR_CAR_DATA_DEC` data declares, stored under
    /// the variable `mCarIdx` at 0x8; outside the level-start block the
    /// car joins the mission cleanup list.
    fn op_create_car(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        self.pending_creations.push(Creation::Car {
            var,
            model: self.i16_at(off, 0x1C).unwrap_or(0) as u16,
            x: self.fix16_at(off, 0xC).unwrap_or(0.0),
            y: self.fix16_at(off, 0x10).unwrap_or(0.0),
            z: self.fix16_at(off, 0x14).unwrap_or(0.0),
            rotation_deg: self.u16_at(off, 0x18).unwrap_or(0) as f32,
            remap: self.u8_at(off, 0x1A).unwrap_or(0),
            trailer_id: self.i16_at(off, 0x1E).unwrap_or(-1),
        });
        if !self.threads[t].in_level_start {
            self.push_cleanup(var, CleanupKind::Car, false);
        }
        self.next(t);
    }

    /// `SCRCMD_CREATE_OBJ` (`ScriptThread.cpp:2162-2187`): spawn the
    /// object the command's own `SCR_OBJ_DATA` declares, stored under
    /// the variable at 0x8 (a gang phone model also takes its HUD
    /// arrow - the renderer places it when the object appears);
    /// outside the level-start block the object joins the cleanup list
    /// unless it is a pickup model.
    fn op_create_obj(&mut self, t: usize, off: usize) {
        let var = self.u16_at(off, 0x8).unwrap_or(0);
        let model = self.u16_at(off, 0x18).unwrap_or(0);
        self.pending_creations.push(Creation::Object {
            var,
            model,
            x: self.fix16_at(off, 0xC).unwrap_or(0.0),
            y: self.fix16_at(off, 0x10).unwrap_or(0.0),
            z: self.fix16_at(off, 0x14).unwrap_or(0.0),
            rotation_deg: self.u16_at(off, 0x1A).unwrap_or(0) as f32,
            param: self.u8_at(off, 0x1C).unwrap_or(0),
        });
        if !self.threads[t].in_level_start {
            self.push_cleanup_object(var, model, false);
        }
        self.next(t);
    }

    // --- the opcodes -------------------------------------------------------

    /// `Handle_LEVELSTART` (`ScriptThread.cpp:1731-1737`).
    fn op_level_start(&mut self, t: usize) {
        self.threads[t].in_level_start = true;
        // "Respect is everything" (`voice_line::respectis_24`).
        self.pending_voices.push(24);
        self.next(t);
    }

    /// `Handle_LEVELEND` (`ScriptThread.cpp:1739-1744`).
    fn op_level_end(&mut self, t: usize) {
        self.threads[t].in_level_start = false;
        self.end_cmd(t);
    }

    /// `Handle_CREATE_THREAD` (`ScriptThread.cpp:1746-1757`): spawn a
    /// thread at the start command.  The engine stores the thread handle
    /// in the declaration (for the triggers); the VM spawns it - the
    /// handle comes with the phone triggers (Phase 2).
    fn op_create_thread(&mut self, t: usize, off: usize) {
        let flags = self.threads[t].flags;
        if let Some(start) = self.u16_at(off, 0x8) {
            if let Some(child) = self.allocate_thread() {
                self.init_thread(child, flags, start);
            }
        }
        self.next(t);
    }

    /// `Handle_STOP_THREAD` (`ScriptThread.cpp:1790`).
    fn op_stop_thread(&mut self, t: usize) {
        self.threads[t].stopped = true;
        self.next(t);
    }

    /// `Handle_IF_JUMP` (`ScriptThread.cpp:1795-1812`): jump taken when
    /// (`is_or` and the condition) or (!`is_or` and not the condition).
    fn op_if_jump(&mut self, t: usize, off: usize) {
        let is_or = self.u8_at(off, 0x8).unwrap_or(0) == 1;
        let target = self.u16_at(off, 0xA).unwrap_or(THREAD_DONE);
        let cond = self.threads[t].cond_result != 0;
        if (is_or && cond) || (!is_or && !cond) {
            self.jump_to_cmd(t, target);
        } else {
            self.next(t);
        }
    }

    /// `Handle_NOT` (`ScriptThread.cpp:2109-2114`): the condition is the
    /// negation (== 0, not a bitwise not).
    fn op_not(&mut self, t: usize) {
        let cond = self.threads[t].cond_result == 0;
        self.threads[t].cond_result = cond as i32;
        self.next(t);
    }

    /// `Handle_GOSUB` (`ScriptThread.cpp:1814-1823`): push the return
    /// frame (the condition survives the call) and jump to the target.
    fn op_gosub(&mut self, t: usize, off: usize, hdr: Header) {
        let target = self.u16_at(off, 0x8).unwrap_or(THREAD_DONE);
        let frame = Frame {
            cond_result: self.threads[t].cond_result,
            return_cmd: hdr.cmd_next as u16,
            in_mission: false,
        };
        self.threads[t].gosub.push(frame);
        self.jump_to_cmd(t, target);
    }

    /// `Handle_RETURN` / `Handle_MISSIONEND` (`ScriptThread.cpp:1825-1840`):
    /// pop the frame and return; an empty stack ends the thread.
    fn op_return(&mut self, t: usize) {
        match self.threads[t].gosub.pop() {
            None => self.end_cmd(t),
            Some(frame) => {
                if frame.in_mission {
                    // The mission is over: the thread is back in the level
                    // script, so its briefs are level briefs from here.
                    self.threads[t].mission_depth = self.threads[t].mission_depth.saturating_sub(1);
                }
                let return_cmd = frame.return_cmd;
                self.threads[t].cond_result = frame.cond_result;
                self.jump_to_cmd(t, return_cmd);
            }
        }
    }

    /// `Handle_START_EXEC` (`ScriptThread.cpp:2116-2128`).
    fn op_start_exec(&mut self, t: usize) {
        if self.threads[t].exec_flag <= 0 {
            self.threads[t].exec_flag += 1;
        }
        self.next(t);
    }

    /// `Handle_STOP_EXEC` (`ScriptThread.cpp:2130-2141`).
    fn op_stop_exec(&mut self, t: usize) {
        if self.threads[t].exec_flag >= 0 {
            self.threads[t].exec_flag -= 1;
        }
        self.next(t);
    }

    /// The counter operand of `S_OP_I` (79, 82) and the comparisons
    /// (86-94): the counter at 0x8 against the immediate at 0xA.
    fn op_s_op_i(&mut self, t: usize, off: usize, kind: u16) {
        let counter = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        let value = self.i16_at(off, 0xA).unwrap_or(0) as i32;
        let left = self.read_counter(counter);
        let result = match kind {
            79 => Op::Value(left + value),
            82 => Op::Value(left - value),
            86 => Op::Bool(left < value),
            88 => Op::Bool(left <= value),
            90 => Op::Bool(left > value),
            92 => Op::Bool(left >= value),
            _ => Op::Bool(left == value), // 94 S_EQUAL_I
        };
        self.set_cond(t, result);
        self.next(t);
    }

    /// `I_OP_S` (80, 83): the immediate at 0x8 against the counter at 0xA.
    fn op_i_op_s(&mut self, t: usize, off: usize, kind: u16) {
        let value = self.i16_at(off, 0x8).unwrap_or(0) as i32;
        let counter = self.u16_at(off, 0xA).unwrap_or(0) as usize;
        let right = self.read_counter(counter);
        let result = if kind == 80 {
            Op::Value(value + right)
        } else {
            Op::Value(value - right)
        };
        self.set_cond(t, result);
        self.next(t);
    }

    /// `S_OP_S` (81, 84) and the comparisons of two counters (87-95).
    fn op_s_op_s(&mut self, t: usize, off: usize, kind: u16) {
        let left = self.read_counter(self.u16_at(off, 0x8).unwrap_or(0) as usize);
        let right = self.read_counter(self.u16_at(off, 0xA).unwrap_or(0) as usize);
        let result = match kind {
            81 => Op::Value(left + right),
            84 => Op::Value(left - right),
            87 => Op::Bool(left < right),
            89 => Op::Bool(left <= right),
            91 => Op::Bool(left > right),
            93 => Op::Bool(left >= right),
            _ => Op::Bool(left == right), // 95 S_EQUAL_S
        };
        self.set_cond(t, result);
        self.next(t);
    }

    /// `S_IS_S_OP_S` (308, 309, 337-339): the destination counter (0x8) is
    /// the first operand (0xA) +-*/% the second (0xC).
    fn op_s_is_s_op_s(&mut self, t: usize, off: usize, kind: u16) {
        let dest = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        let first = self.read_counter(self.u16_at(off, 0xA).unwrap_or(0) as usize);
        let second = self.read_counter(self.u16_at(off, 0xC).unwrap_or(0) as usize);
        let value = match kind {
            308 => first - second,
            309 => first + second,
            337 => div(first, second),
            338 => first.wrapping_mul(second),
            _ => rem(first, second), // 339
        };
        self.write_counter(dest, value);
        self.next(t);
    }

    /// `S_IS_S_OP_I` (332-336): the destination counter (0x8) is the
    /// operand counter (0xA) +-*/% the immediate (0xC).
    fn op_s_is_s_op_i(&mut self, t: usize, off: usize, kind: u16) {
        let dest = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        let operand = self.read_counter(self.u16_at(off, 0xA).unwrap_or(0) as usize);
        let value = self.i16_at(off, 0xC).unwrap_or(0) as i32;
        let result = match kind {
            332 => operand - value,
            333 => operand + value,
            334 => div(operand, value),
            335 => operand.wrapping_mul(value),
            _ => rem(operand, value), // 336
        };
        self.write_counter(dest, result);
        self.next(t);
    }

    /// `Handle_INCREMENT` (96) / `Handle_DECREMENT` (97).
    fn op_increment(&mut self, t: usize, off: usize, increment: bool) {
        let counter = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        let value = self.read_counter(counter);
        self.write_counter(counter, if increment { value + 1 } else { value - 1 });
        self.next(t);
    }

    /// `SCRCMD_SET_COUNTER` - `SET_COUNTER_INT` (340): the counter (0x8) is
    /// the immediate (0xA).
    fn op_set_counter_int(&mut self, t: usize, off: usize) {
        let counter = self.u16_at(off, 0x8).unwrap_or(0) as usize;
        let value = self.i16_at(off, 0xA).unwrap_or(0) as i32;
        self.write_counter(counter, value);
        self.next(t);
    }

    /// Store the result of an operation: an arithmetic value goes into the
    /// condition register as it is (so an `IF` after it tests non-zero), a
    /// comparison stores 1 or 0.
    fn set_cond(&mut self, t: usize, result: Op) {
        self.threads[t].cond_result = match result {
            Op::Value(v) => v,
            Op::Bool(b) => b as i32,
        };
    }
}

/// The result of an operation: an arithmetic value or a comparison.
enum Op {
    Value(i32),
    Bool(bool),
}

/// C-style integer division; the engine faults on a zero divisor (the
/// original x86), the rebuild defines it as 0 so a script cannot crash the
/// game.
fn div(a: i32, b: i32) -> i32 {
    if b == 0 {
        0
    } else {
        a.wrapping_div(b)
    }
}

/// C-style integer remainder; a zero divisor defines 0 (as [`div`]).
fn rem(a: i32, b: i32) -> i32 {
    if b == 0 {
        0
    } else {
        a.wrapping_rem(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A builder of a synthetic script image: the commands are laid out at
    /// increasing offsets, each at its own base-pointer index.
    ///
    /// A counter is the `s32` at offset `0x8` of its command entry, so a
    /// counter command reserves those four bytes ([`Builder::counter`]) -
    /// the other commands point at it by its base-pointer index.
    struct Builder {
        base_pointers: Vec<u16>,
        script_data: Vec<u8>,
        next_offset: usize,
    }

    impl Builder {
        fn new() -> Self {
            Self {
                base_pointers: vec![0; BASE_POINTERS],
                script_data: vec![0; 65536],
                // Offset 0 is the reserved NULL base pointer (the engine's
                // `GetBasePointer` returns NULL for it), so the commands
                // start behind it.
                next_offset: 8,
            }
        }

        /// Place a command at the base-pointer index `idx`: the header
        /// (`cmd_this = idx`, `kind`, `cmd_next`, `return_value = 0`) and
        /// the operand bytes behind it.
        fn command(&mut self, idx: usize, kind: u16, cmd_next: i16, operands: &[u8]) {
            let off = self.next_offset;
            assert!(off + 8 + operands.len() <= self.script_data.len());
            self.script_data[off..off + 2].copy_from_slice(&(idx as i16).to_le_bytes());
            self.script_data[off + 2..off + 4].copy_from_slice(&kind.to_le_bytes());
            self.script_data[off + 4..off + 6].copy_from_slice(&cmd_next.to_le_bytes());
            self.script_data[off + 6..off + 8].copy_from_slice(&0i16.to_le_bytes());
            self.script_data[off + 8..off + 8 + operands.len()].copy_from_slice(operands);
            self.base_pointers[idx] = off as u16;
            self.next_offset = off + 8 + operands.len();
        }

        /// A counter command (`COUNTER`, 21) at `idx`: its `s32` slot at
        /// offset `0x8` is the counter's storage, starts at 0.
        fn counter(&mut self, idx: usize, cmd_next: i16) {
            self.command(idx, 21, cmd_next, &0i32.to_le_bytes());
        }

        /// `SET_COUNTER_INT` (340): the counter at `counter` := `value`.
        fn set_counter(&mut self, idx: usize, counter: usize, value: i16, cmd_next: i16) {
            let mut operands = Vec::with_capacity(4);
            operands.extend_from_slice(&(counter as u16).to_le_bytes());
            operands.extend_from_slice(&value.to_le_bytes());
            self.command(idx, 340, cmd_next, &operands);
        }

        /// `INCREMENT` (96) / `DECREMENT` (97) of the counter `counter`.
        fn inc_dec(&mut self, idx: usize, counter: usize, increment: bool, cmd_next: i16) {
            self.command(
                idx,
                if increment { 96 } else { 97 },
                cmd_next,
                &(counter as u16).to_le_bytes(),
            );
        }

        /// A comparison of the counter `counter` against the immediate
        /// `value` (opcode `kind`, e.g. 94 `S_EQUAL_I`).
        fn compare_i(&mut self, idx: usize, kind: u16, counter: usize, value: i16, cmd_next: i16) {
            let mut operands = Vec::with_capacity(4);
            operands.extend_from_slice(&(counter as u16).to_le_bytes());
            operands.extend_from_slice(&value.to_le_bytes());
            self.command(idx, kind, cmd_next, &operands);
        }

        /// `IF_JUMP` (98): jump to `target` when the condition matches
        /// `is_or`; otherwise fall through to `cmd_next`.
        fn if_jump(&mut self, idx: usize, is_or: u8, target: u16, cmd_next: i16) {
            let mut operands = vec![0u8; 4];
            operands[0] = is_or;
            operands[2..4].copy_from_slice(&target.to_le_bytes());
            self.command(idx, IF_JUMP, cmd_next, &operands);
        }

        fn build(self) -> (Vec<u16>, Vec<u8>) {
            (self.base_pointers, self.script_data)
        }
    }

    /// A VM over a synthetic script.
    fn vm_from(builder: Builder) -> ScriptManager {
        let (base_pointers, script_data) = builder.build();
        ScriptManager::new(base_pointers, script_data)
    }

    /// Start a thread at `start` and run it until it ends (bounded).
    fn run(vm: &mut ScriptManager, start: u16, frames: usize) {
        if let Some(t) = vm.allocate_thread() {
            vm.init_thread(t, 0, start);
        }
        for _ in 0..frames {
            if vm.active_thread_count() == 0 {
                break;
            }
            vm.tick();
        }
    }

    /// The counter opcodes move the counters: `SET_COUNTER_INT` stores the
    /// immediate, `INCREMENT` and `DECREMENT` move it by one.
    #[test]
    fn the_counter_opcodes_move_the_counters() {
        let mut b = Builder::new();
        b.set_counter(1, 2, 5, 2); // counter 2 := 5
        b.counter(2, 3); // the storage of counter 2
        b.inc_dec(3, 2, true, 4); // ++counter 2
        b.inc_dec(4, 2, false, 5); // --counter 2
        b.command(5, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(2), 5, "5 + 1 - 1");
    }

    /// `SET_COUNTER_INT` writes the counter of its operand.
    #[test]
    fn set_counter_int_writes_the_counter() {
        let mut b = Builder::new();
        b.set_counter(1, 2, 42, 2);
        b.counter(2, 3);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(2), 42);
    }

    /// A comparison puts its result in the condition register and `IF_JUMP`
    /// branches on it: the `is_or == 0` link jumps when the condition is
    /// false, so a true condition falls through to the next command.
    ///
    /// The counters live in their own `COUNTER` commands (at the high
    /// indices 100 and 101, off the running path); the program commands
    /// point at them by index.
    #[test]
    fn if_jump_branches_on_the_condition() {
        let mut b = Builder::new();
        b.set_counter(1, 100, 6, 2); // counter 100 := 6
        b.compare_i(2, 94, 100, 6, 3); // counter 100 == 6 -> true
        b.if_jump(3, 0, 5, 4); // is_or=0: jump to 5 when false; true falls through
        b.set_counter(4, 101, 111, 5); // the fall-through sets the marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1); // the storage of counter 100
        b.counter(101, -1); // the storage of counter 101
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(101), 111, "the true condition fell through");
    }

    /// The `is_or == 1` link of `IF_JUMP` jumps when the condition is true.
    #[test]
    fn if_jump_with_is_or_jumps_on_true() {
        let mut b = Builder::new();
        b.set_counter(1, 100, 0, 2); // counter 100 := 0
        b.compare_i(2, 94, 100, 1, 3); // counter 100 == 1 -> false
        b.if_jump(3, 1, 5, 4); // is_or=1: jump to 5 when true; false falls through
        b.set_counter(4, 101, 222, 5); // the fall-through sets the marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(
            vm.read_counter(101),
            222,
            "the false condition fell through"
        );
    }

    /// `NOT` negates the condition register (`== 0`, not a bitwise not):
    /// a false comparison becomes true and the `IF_JUMP` takes it.
    #[test]
    fn not_negates_the_condition() {
        let mut b = Builder::new();
        b.set_counter(1, 100, 0, 2); // counter 100 := 0
        b.compare_i(2, 94, 100, 1, 3); // counter 100 == 1 -> false
        b.command(3, NOT, 4, &[]); // -> true
        b.if_jump(4, 1, 6, 5); // is_or=1: jump to 6 (the end) when true
        b.set_counter(5, 101, 444, 6); // the marker, reached only when false
        b.command(6, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(101), 0, "the NOT made the jump taken");
    }

    /// `GOSUB` calls and `RETURN` comes back: the subroutine runs and the
    /// thread continues after the call, with the condition preserved.
    #[test]
    fn gosub_calls_and_return_comes_back() {
        let mut b = Builder::new();
        b.command(1, GOSUB, 2, &4u16.to_le_bytes()); // GOSUB to 4
        b.set_counter(2, 6, 88, 3); // after the return: counter 6 := 88
        b.command(3, LEVELEND, -1, &[]);
        b.set_counter(4, 7, 77, 5); // the subroutine: counter 7 := 77
        b.command(5, RETURN, -1, &[]);
        b.counter(6, -1); // the storage of counter 6
        b.counter(7, -1); // the storage of counter 7
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(7), 77, "the subroutine ran");
        assert_eq!(vm.read_counter(6), 88, "the thread returned and continued");
    }

    /// A loop closes with a back-link in `mCmdNext`: the counter runs up to
    /// a bound and the `IF_JUMP` leaves the loop.
    #[test]
    fn a_loop_runs_until_its_condition_ends_it() {
        let mut b = Builder::new();
        b.set_counter(1, 2, 0, 2); // counter 2 := 0
        b.counter(2, 3);
        b.inc_dec(3, 2, true, 4); // ++counter 2   (the loop head)
        b.compare_i(4, 86, 2, 5, 5); // counter 2 < 5 -> condition
        b.if_jump(5, 1, 3, 6); // is_or=1: jump to the head while true
        b.set_counter(6, 3, 999, 7); // the loop ended: counter 3 := 999
        b.counter(7, 8); // the storage of counter 3
        b.command(8, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(2), 5, "the loop ran to its bound");
        assert_eq!(vm.read_counter(3), 999, "the loop ended and the tail ran");
    }

    /// The declaration pass binds the mission flag: `DECLARE_MISSION` (240)
    /// aliases the flag counter, `IsOnMission()` reads it, and the script
    /// sets it with the counter opcodes.
    #[test]
    fn the_mission_flag_is_bound_and_read() {
        let mut b = Builder::new();
        // DECLARE_MISSION: the flag counter is `mUnsigned2` at 0xA.
        let mut operands = vec![0u8; 4];
        operands[2..4].copy_from_slice(&2u16.to_le_bytes());
        b.command(1, 240, 2, &operands);
        b.counter(2, 3); // the storage of the mission flag (counter 2)
        b.set_counter(3, 2, 1, 4); // the script sets the flag
        b.command(4, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        vm.declaration_pass();
        assert!(vm.mission_flag_bound(), "DECLARE_MISSION bound the flag");
        assert!(!vm.is_on_mission(), "the flag starts at 0");
        run(&mut vm, 3, 10);
        assert!(vm.is_on_mission(), "the script set the mission flag");
    }

    /// The passed counters of the save: `PASSED_FLAG` (346) and
    /// `SECRETS_PASSED` (389) bind the counters the stats screen reads,
    /// and `passed_state`/`restore_passed_state` carry them through the
    /// save - the counters reset with the level, the save reads them
    /// back.
    #[test]
    fn the_passed_counters_round_trip_through_the_save() {
        let mut b = Builder::new();
        // 1: PASSED_FLAG: the counter is `mUnsigned1` at 0x8 - counter 4.
        let mut p = vec![0u8; 4];
        p[0..2].copy_from_slice(&4u16.to_le_bytes());
        b.command(1, 346, 2, &p);
        // 2: SECRETS_PASSED: counter 5.
        let mut s = vec![0u8; 4];
        s[0..2].copy_from_slice(&5u16.to_le_bytes());
        b.command(2, 389, 3, &s);
        // 3: the end of the declaration chain.
        b.command(3, LEVELEND, -1, &[]);
        // The storage of the counters 4 and 5.
        b.counter(4, 5);
        b.counter(5, 6);
        b.command(6, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        vm.declaration_pass();

        // Two jobs and one kill frenzy passed.
        vm.write_counter(4, 2);
        vm.write_counter(5, 1);
        let (passed, secrets) = vm.passed_state();
        assert_eq!(passed, vec![2, 0, 0, 0], "the total and the gang slots");
        assert_eq!(secrets, 1, "the kill frenzies passed");

        // The counters reset with the level; the save reads them back.
        vm.write_counter(4, 0);
        vm.write_counter(5, 0);
        assert_eq!(vm.job_stats().passed, 0, "the counters reset");
        vm.restore_passed_state(&passed, secrets);
        assert_eq!(vm.job_stats().passed, 2, "the missions read back");
        assert_eq!(
            vm.job_stats().secrets_passed,
            1,
            "the kill frenzies read back"
        );
    }

    /// The totals of the declaration pass are read back.
    #[test]
    fn the_totals_are_bound() {
        let mut b = Builder::new();
        // TOTAL_MISSIONS (344): the value is `mSigned2` at 0xA.
        let mut t = vec![0u8; 4];
        t[2..4].copy_from_slice(&22i16.to_le_bytes());
        b.command(1, 344, 2, &t);
        let mut g = vec![0u8; 4];
        g[2..4].copy_from_slice(&7i16.to_le_bytes());
        b.command(2, 386, 3, &g); // GANG_1_MISSION_TOTAL
        b.command(3, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        vm.declaration_pass();
        let (total, secrets, gangs) = vm.totals();
        assert_eq!(total, 22);
        assert_eq!(secrets, 0);
        assert_eq!(gangs[0], 7);
    }

    /// A division by zero defines 0 instead of trapping (the engine faults
    /// on the original x86; a script must not crash the game).
    #[test]
    fn a_division_by_zero_does_not_trap() {
        let mut b = Builder::new();
        b.set_counter(1, 2, 0, 2); // the divisor: counter 2 := 0
        b.counter(2, 3);
        b.set_counter(3, 3, 100, 4); // the dividend: counter 3 := 100
        b.counter(4, 5);
        // S_IS_S_DIV_S (337): counter 4 := counter 3 / counter 2.
        let mut operands = Vec::with_capacity(6);
        operands.extend_from_slice(&4u16.to_le_bytes()); // dest
        operands.extend_from_slice(&3u16.to_le_bytes()); // first
        operands.extend_from_slice(&2u16.to_le_bytes()); // second
        b.command(5, 337, 6, &operands);
        b.counter(6, 7); // the storage of counter 4
        b.command(7, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 100);
        assert_eq!(vm.read_counter(4), 0, "100 / 0 defines 0");
    }

    /// `ANSWER_PHONE` (168) arms the trigger and `CHECK_PHONE` (227) wakes
    /// on the answer: the thread waits, the answer marks the command, the
    /// check is true, the trigger is consumed.
    #[test]
    fn answer_phone_and_check_phone() {
        let mut b = Builder::new();
        // 1: ANSWER_PHONE (obj var 10, timer -1), next 2.
        let mut operands = vec![0u8; 10];
        operands[0..2].copy_from_slice(&10u16.to_le_bytes()); // mObjIdx @0x8
        operands[8..10].copy_from_slice(&(-1i16).to_le_bytes()); // mTimer @0x10
        b.command(1, ANSWER_PHONE, 2, &operands);
        // 2: CHECK_PHONE (obj var 10), next 3.
        b.command(2, CHECK_PHONE, 3, &10u16.to_le_bytes());
        // 3: IF_JUMP is_or=0 -> 2 while false (loop), else fall to 4.
        b.if_jump(3, 0, 2, 4);
        // 4: the answer came: counter 11 := 1.
        b.set_counter(4, 11, 1, 5);
        b.counter(11, 5);
        b.command(5, LEVELEND, -1, &[]);
        b.command(10, 15, -1, &[]); // the phone object variable (unused by the VM)
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        run(&mut vm, 1, 3); // 168 arms, then CHECK_PHONE spins (unanswered)
        assert_eq!(vm.read_counter(11), 0, "not answered yet");
        assert!(vm.answer_phone(10), "the phone answered");
        // Tick the waiting thread (no new thread: ANSWER_PHONE would
        // re-arm and clear the answer).
        for _ in 0..50 {
            if vm.active_thread_count() == 0 {
                break;
            }
            vm.tick();
        }
        assert_eq!(vm.read_counter(11), 1, "CHECK_PHONE saw the answer");
        assert!(!vm.has_phone_trigger(10), "the trigger is consumed");
        let morphs = vm.take_phone_morphs();
        assert!(
            morphs.contains(&(10, PhoneMorph::Answered)),
            "the phone morphs to answered: {morphs:?}"
        );
    }

    /// `CHECK_PHONETIMER` (228) counts the answer timer down and is true
    /// on timeout unanswered (and the phone stops ringing).
    #[test]
    fn check_phonetimer_times_out_unanswered() {
        let mut b = Builder::new();
        // 1: ANSWER_PHONE (obj var 10, timer 3), next 2.
        let mut operands = vec![0u8; 10];
        operands[0..2].copy_from_slice(&10u16.to_le_bytes());
        operands[8..10].copy_from_slice(&3i16.to_le_bytes());
        b.command(1, ANSWER_PHONE, 2, &operands);
        // 2: CHECK_PHONETIMER (obj var 10), next 3.
        b.command(2, CHECK_PHONETIMER, 3, &10u16.to_le_bytes());
        // 3: IF_JUMP is_or=0 -> 2 while false (loop), else fall to 4.
        b.if_jump(3, 0, 2, 4);
        // 4: timed out: counter 11 := 1.
        b.set_counter(4, 11, 1, 5);
        b.counter(11, 5);
        b.command(5, LEVELEND, -1, &[]);
        b.command(10, 15, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        run(&mut vm, 1, 50);
        assert_eq!(vm.read_counter(11), 1, "the timer ran out unanswered");
        assert!(
            vm.take_phone_morphs().contains(&(10, PhoneMorph::Answered)),
            "the phone stops ringing on timeout"
        );
    }

    /// `SET_PHONE_DEAD` (245) morphs the phone to the dead phone and
    /// removes its trigger.
    #[test]
    fn set_phone_dead_removes_the_trigger() {
        let mut b = Builder::new();
        let mut operands = vec![0u8; 10];
        operands[0..2].copy_from_slice(&10u16.to_le_bytes());
        operands[8..10].copy_from_slice(&(-1i16).to_le_bytes());
        b.command(1, ANSWER_PHONE, 2, &operands);
        b.command(2, SET_PHONE_DEAD, 3, &10u16.to_le_bytes());
        b.command(3, LEVELEND, -1, &[]);
        b.command(10, 15, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        run(&mut vm, 1, 10);
        assert!(!vm.has_phone_trigger(10), "the trigger is removed");
        assert!(!vm.answer_phone(10), "the dead phone no longer answers");
        assert!(vm.take_phone_morphs().contains(&(10, PhoneMorph::Dead)));
    }

    /// A `THREAD_DECLARE4` (213) trigger spawns its thread when the phone
    /// is answered.
    #[test]
    fn answering_a_thread_declare4_phone_spawns_its_thread() {
        let mut b = Builder::new();
        // 1: THREAD_DECLARE4: start cmd 5 (@0xE), phone var 10 (@0x12).
        let mut operands = vec![0u8; 12];
        operands[6..8].copy_from_slice(&5u16.to_le_bytes()); // mThreadStartCmd @0xE
        operands[10..12].copy_from_slice(&10u16.to_le_bytes()); // mCarOrPhoneIdx @0x12
        b.command(1, THREAD_DECLARE4, 2, &operands);
        b.command(2, LEVELEND, -1, &[]);
        // 5: the phone thread: counter 11 := 1, then end.
        b.set_counter(5, 11, 1, 6);
        b.counter(11, 6);
        b.command(6, LEVELEND, -1, &[]);
        b.command(10, 15, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        vm.declaration_pass();
        assert!(
            vm.has_phone_trigger(10),
            "the declaration registered the phone"
        );
        assert!(vm.answer_phone(10), "the phone answered");
        for _ in 0..10 {
            if vm.active_thread_count() == 0 {
                break;
            }
            vm.tick();
        }
        assert_eq!(vm.read_counter(11), 1, "the phone thread ran");
    }

    /// The three level scripts boot and run their level thread from
    /// `LEVELSTART` without panicking, and their `DECLARE_MISSION` binds
    /// the mission flag.
    #[test]
    fn the_level_scripts_run_their_level_thread() {
        for level in ["ste", "wil", "bil"] {
            let data = std::fs::read(crate::test_data::data_dir().join(format!("{level}.scr")))
                .unwrap_or_else(|e| panic!("{level}.scr: {e}"));
            let scr = ScrFile::parse(&data).unwrap_or_else(|| panic!("{level} parses"));
            let mut vm = ScriptManager::from_scr(&scr);
            vm.start_level();
            assert!(
                vm.mission_flag_bound(),
                "{level}: the declaration pass bound the mission flag"
            );
            assert!(!vm.is_on_mission(), "{level}: the mission flag starts at 0");
            assert!(
                vm.active_thread_count() >= 1,
                "{level}: the level thread started"
            );
            // Run the level thread; it must not panic and must not spin
            // forever (the LEVELSTART block ends at LEVELEND).
            for _ in 0..4000 {
                if vm.active_thread_count() == 0 {
                    break;
                }
                vm.tick();
            }
        }
    }

    /// The Phase 5 validation run (`docs/missions-plan.md`): launch each
    /// shipped mission of a level on a fresh VM and report the opcodes
    /// the VM steps over unimplemented.  It prints the gaps per mission
    /// (the level comes from `GTA2_MISSION_LEVEL`, `ste` by default) and
    /// asserts nothing - the gap set shrinks as the long tail lands, and
    /// this is the discovery tool that drives it.
    #[test]
    fn report_the_mission_opcode_gaps() {
        let level = std::env::var("GTA2_MISSION_LEVEL").unwrap_or_else(|_| "ste".to_string());
        let data = std::fs::read(crate::test_data::data_dir().join(format!("{level}.scr")))
            .unwrap_or_else(|e| panic!("{level}.scr: {e}"));
        let scr = ScrFile::parse(&data).unwrap_or_else(|| panic!("{level} parses"));
        let mission_names: Vec<String> = scr
            .string_entries()
            .iter()
            .filter(|e| e.kind == crate::scr::STRING_KIND_MISSION)
            .map(|e| e.name.clone())
            .collect();
        let mut report = String::new();
        report.push_str(&format!(
            "== {level}: {} missions ==\n",
            mission_names.len()
        ));
        for name in &mission_names {
            // A fresh VM per mission: launching overlays the mission into
            // the program image, so two missions must not share one.
            let mut vm = ScriptManager::from_scr(&scr);
            for mname in &mission_names {
                let path = crate::test_data::data_dir()
                    .join(&level)
                    .join(mname.replace(".mis", ".scr"));
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Some(mission) = crate::scr::MissionScript::parse(&bytes) {
                        vm.add_mission(mname, mission);
                    }
                }
            }
            vm.start_level();
            // Let the level thread run to completion (it sets the stage).
            for _ in 0..4000 {
                if vm.active_thread_count() == 0 {
                    break;
                }
                vm.tick();
            }
            vm.set_log_skipped(true);
            if !vm.launch_mission_named(name) {
                report.push_str(&format!("  {name}: NOT LOADED\n"));
                continue;
            }
            // Run the mission for a good while.
            for _ in 0..6000 {
                if vm.active_thread_count() == 0 {
                    break;
                }
                vm.tick();
            }
            let skips = vm.take_skipped_opcodes();
            let named: Vec<String> = skips
                .iter()
                .map(|k| format!("{}({k})", crate::scr::opcode_name(*k)))
                .collect();
            let state = if vm.active_thread_count() == 0 {
                "ended"
            } else {
                "running"
            };
            report.push_str(&format!(
                "  {name}: {} skips, {state}  [{}]\n",
                skips.len(),
                named.join(", ")
            ));
        }
        // The test harness swallows stdout here, so the report goes to a
        // file the discovery run reads back - but only when
        // `GTA2_MISSION_GAPS_OUT` names it; the default run is the
        // silent smoke test that every mission launches and steps
        // without panicking.
        if let Ok(path) = std::env::var("GTA2_MISSION_GAPS_OUT") {
            let _ = std::fs::write(&path, &report);
            println!("{report}");
            println!("report written to {path}");
        }
    }

    // --- the mission dispatch (Phase 2) ------------------------------------

    /// The 22 operand bytes of `SCR_PHONE_TEMPLATE` (0x8..0x1E): the brief
    /// id, the passed/failed/on-mission flag counters, the two mission
    /// string ids, the gang name, the respect it needs.
    #[allow(clippy::too_many_arguments)]
    fn phone_operands(
        brief_id: u16,
        passed: u16,
        on0: u16,
        mission2: u16,
        failed: u16,
        on1: u16,
        on2: u16,
        on3: u16,
        gang: u16,
        need: u16,
        mission1: u16,
    ) -> Vec<u8> {
        let mut o = Vec::with_capacity(22);
        for v in [
            brief_id, passed, on0, mission2, failed, on1, on2, on3, gang, need, mission1,
        ] {
            o.extend_from_slice(&v.to_le_bytes());
        }
        o
    }

    /// A minimal mission script: one `SET_COUNTER_INT` at `base_idx` that
    /// sets the counter `counter` to `value` and ends; its data sits at the
    /// combined offset `data_offset` (clear of the level script's commands).
    fn test_mission(base_idx: u16, data_offset: u16, counter: u16, value: i16) -> MissionScript {
        let mut data = Vec::with_capacity(12);
        data.extend_from_slice(&(base_idx as i16).to_le_bytes());
        data.extend_from_slice(&340u16.to_le_bytes()); // SET_COUNTER_INT
        data.extend_from_slice(&(-1i16).to_le_bytes()); // next: end
        data.extend_from_slice(&0i16.to_le_bytes());
        data.extend_from_slice(&counter.to_le_bytes());
        data.extend_from_slice(&value.to_le_bytes());
        let mut pointers = vec![0u16; 1536];
        pointers[0] = data_offset;
        MissionScript {
            base_ptr_idx: base_idx,
            start_cmd: base_idx,
            data_len: data.len() as u32,
            pointers,
            data,
        }
    }

    /// `DISPLAY_BRIEF` (118) queues the GXT key (the decimal text id).
    #[test]
    fn display_brief_queues_the_gxt_key() {
        let mut b = Builder::new();
        // 1: DISPLAY_BRIEF, text id 2353, next 2.
        b.command(1, 118, 2, &2353u16.to_le_bytes());
        // 2: LEVELEND.
        b.command(2, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        run(&mut vm, 1, 10);
        // The heading is empty: the brief belongs to the level script, not
        // to a running mission.
        assert_eq!(vm.take_briefs(), vec![("2353".to_string(), String::new())]);
    }

    /// `DO_EASY_PHONE` launches the mission when the player's respect for
    /// the gang is enough (`respect / 20 >= mRespect`): the mission overlays
    /// and runs, setting its counter.
    #[test]
    fn easy_phone_launches_the_mission_with_enough_respect() {
        let mut b = Builder::new();
        // 1: the storage of counter 1 (the mission's target).
        b.counter(1, 2);
        // 2: the storage of counter 2 (the phone's flags, all 0).
        b.counter(2, 10);
        // 10: DO_EASY_PHONE: brief 100, flags counter 2, gang 1, need 2,
        //     mission1 = string id 2 ("test_mission").
        let operands = phone_operands(100, 2, 0, 0, 2, 2, 2, 2, 1, 2, 2);
        b.command(10, DO_EASY_PHONE, 11, &operands);
        // 11: LEVELEND.
        b.command(11, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        // Respect 100 -> 100 / 20 = 5 >= 2: the mission launches.
        let mut vm = dispatch_vm_with(100, base_pointers, script_data);
        run(&mut vm, 1, 50);
        assert_eq!(
            vm.read_counter(1),
            777,
            "the mission ran and set its counter"
        );
    }

    /// The mission the last `LAUNCH_MISSION` loaded is kept for the save,
    /// and it outlives the mission's thread: the save shows the name
    /// after the mission ended too.
    #[test]
    fn the_last_launched_mission_outlives_its_thread() {
        let mut b = Builder::new();
        b.counter(1, 2);
        b.counter(2, 10);
        let operands = phone_operands(100, 2, 0, 0, 2, 2, 2, 2, 1, 2, 2);
        b.command(10, DO_EASY_PHONE, 11, &operands);
        b.command(11, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = dispatch_vm_with(100, base_pointers, script_data);
        assert_eq!(vm.last_mission_name(), None, "no mission ran yet");
        run(&mut vm, 1, 50);
        assert_eq!(
            vm.last_mission_name(),
            Some("test_mission"),
            "the launched mission is kept"
        );
        assert_eq!(
            vm.launched_mission(),
            None,
            "the mission thread has ended, but the name stays"
        );
    }

    /// The title of a mission is its first `DISPLAY_MESSAGE` (117) - the
    /// centred title the mission shows as it launches, and the text the save
    /// shows as the mission of the slot.  The GXT id is kept for the save,
    /// and it outlives the mission's thread.
    #[test]
    fn the_mission_title_is_its_first_display_message() {
        // The mission of the test starts with DISPLAY_MESSAGE (117) of the
        // GXT id 1952 (the "TUTORIAL!" of `wil_tra`), then sets its counter.
        fn title_mission(
            base_idx: u16,
            data_offset: u16,
            counter: u16,
            value: i16,
        ) -> MissionScript {
            let mut data = Vec::with_capacity(24);
            // DISPLAY_MESSAGE: gxt id at 0x8, type at 0xA; its next is the
            // base-pointer index of the command behind it.
            data.extend_from_slice(&(base_idx as i16).to_le_bytes());
            data.extend_from_slice(&117u16.to_le_bytes());
            data.extend_from_slice(&(base_idx as i16 + 1).to_le_bytes());
            data.extend_from_slice(&0i16.to_le_bytes());
            data.extend_from_slice(&1952u16.to_le_bytes()); // the GXT id
            data.extend_from_slice(&0u16.to_le_bytes()); // the type
                                                         // SET_COUNTER_INT: the mission's target.
            data.extend_from_slice(&(base_idx as i16 + 1).to_le_bytes());
            data.extend_from_slice(&340u16.to_le_bytes());
            data.extend_from_slice(&(-1i16).to_le_bytes());
            data.extend_from_slice(&0i16.to_le_bytes());
            data.extend_from_slice(&counter.to_le_bytes());
            data.extend_from_slice(&value.to_le_bytes());
            let mut pointers = vec![0u16; 1536];
            pointers[0] = data_offset;
            pointers[1] = data_offset + 12;
            MissionScript {
                base_ptr_idx: base_idx,
                start_cmd: base_idx,
                data_len: data.len() as u32,
                pointers,
                data,
            }
        }

        let mut b = Builder::new();
        b.counter(1, 2);
        b.counter(2, 10);
        let operands = phone_operands(100, 2, 0, 0, 2, 2, 2, 2, 1, 2, 2);
        b.command(10, DO_EASY_PHONE, 11, &operands);
        b.command(11, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = dispatch_vm_with(100, base_pointers, script_data);
        vm.add_mission("test_mission", title_mission(200, 1000, 1, 777));
        assert_eq!(vm.last_mission_title_gxt(), None, "no mission ran yet");
        run(&mut vm, 1, 50);
        assert_eq!(
            vm.last_mission_title_gxt(),
            Some(1952),
            "the mission's first DISPLAY_MESSAGE is its title"
        );
        assert_eq!(vm.read_counter(1), 777, "the mission ran to its end");
    }

    /// `DO_EASY_PHONE` shows a brief instead of launching when the respect
    /// is not enough: zero respect queues the `mBriefId - 6` brief.
    #[test]
    fn easy_phone_shows_a_brief_without_enough_respect() {
        let mut b = Builder::new();
        b.counter(1, 2);
        b.counter(2, 10);
        let operands = phone_operands(100, 2, 0, 0, 2, 2, 2, 2, 1, 2, 2);
        b.command(10, DO_EASY_PHONE, 11, &operands);
        b.command(11, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        // Respect 0 -> 0 / 20 = 0 < 2: the "zero respect" brief (100 - 6).
        let mut vm = dispatch_vm_with(0, base_pointers, script_data);
        run(&mut vm, 1, 50);
        assert_eq!(
            vm.take_briefs(),
            vec![("94".to_string(), String::new())],
            "the zero-respect brief"
        );
        assert_eq!(vm.read_counter(1), 0, "the mission did not launch");
    }

    /// `PHONE_TEMPLATE` launches the booth's second mission when the first
    /// one passed and the respect is enough.
    #[test]
    fn phone_template_launches_mission2_after_passed() {
        let mut b = Builder::new();
        // The storage of the counters: 1 (the mission's target), 2 (unused),
        // 3 (the passed flag), 5 (the on-mission and failed flags).
        b.counter(1, 2);
        b.counter(2, 3);
        b.counter(3, 4);
        b.counter(5, 10);
        // 4: the passed flag (counter 3) := 1, on the running path.
        b.set_counter(4, 3, 1, 10);
        // 10: PHONE_TEMPLATE: brief 200, passed counter 3, on0 counter 5,
        //     mission2 = string id 2, failed counter 5, on1/2/3 counter 5,
        //     gang 1, need 2, mission1 = string id 2.
        let operands = phone_operands(200, 3, 5, 2, 5, 5, 5, 5, 1, 2, 2);
        b.command(10, PHONE_TEMPLATE, 11, &operands);
        b.command(11, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = dispatch_vm_with(100, base_pointers, script_data);
        run(&mut vm, 1, 50);
        assert_eq!(
            vm.read_counter(1),
            777,
            "the passed booth launched its second mission"
        );
    }

    /// A dispatch VM with the given gang respect over a built script.
    fn dispatch_vm_with(
        respect: i32,
        base_pointers: Vec<u16>,
        script_data: Vec<u8>,
    ) -> ScriptManager {
        let mut vm = ScriptManager::new(base_pointers, script_data);
        vm.set_strings(vec![
            ScrStringEntry {
                str_id: 1,
                zone_idx: 0,
                kind: 17,
                name: "testgang".to_string(),
            },
            ScrStringEntry {
                str_id: 2,
                zone_idx: 0,
                kind: 21,
                name: "test_mission".to_string(),
            },
        ]);
        vm.set_gang_respect("testgang", respect);
        vm.add_mission("test_mission", test_mission(200, 1000, 1, 777));
        vm
    }

    /// The mission failure on the death of the player
    /// (`MissionFailOnDeathOrArrest`): with the death state armed and the
    /// mission flag standing, the thread unwinds, the failure brief shows
    /// (the gang death base plus the roll), the fail voice plays, the flag
    /// clears and `CHECK_DEATH_ARR` latches.
    #[test]
    fn the_mission_fails_on_the_death_of_the_player() {
        // Layout: declarations at 1-5, the thread path at 10-21, the counter
        // storages at 100-103 (the mission flag, the gang1 flag, the
        // not-failed marker, the mission body's counter).
        let build = || {
            let mut b = Builder::new();
            // 1: DECLARE_MISSION (240): the flag counter is 100 (@0xA).
            let mut decl = vec![0u8; 4];
            decl[2..4].copy_from_slice(&100u16.to_le_bytes());
            b.command(1, 240, 2, &decl);
            // 3: DEC_GANG_1_FLAG (429): the gang flag counter is 101.
            let mut gdecl = vec![0u8; 4];
            gdecl[2..4].copy_from_slice(&101u16.to_le_bytes());
            b.command(3, 429, 4, &gdecl);
            // 5: DEC_DEATH_BASE_1 (435): the death base is @0xC.
            let mut base = vec![0u8; 6];
            base[4..6].copy_from_slice(&8000u16.to_le_bytes());
            b.command(5, 435, 6, &base);
            // 10: DEATH_ARR_STATE (432): status 1 @0xA, varname 100 @0x8.
            let mut state = vec![0u8; 4];
            state[0..2].copy_from_slice(&100u16.to_le_bytes());
            state[2] = 1;
            b.command(10, 432, 11, &state);
            // 11: the mission flag on (counter 100 := 1).
            b.set_counter(11, 100, 1, 12);
            // 12: the gang1 flag on (counter 101 := 1).
            b.set_counter(12, 101, 1, 13);
            // 13: GOSUB 20 (return at 14).
            b.command(13, GOSUB, 14, &20u16.to_le_bytes());
            // 14: CHECK_DEATH_ARR (443).
            b.command(14, CHECK_DEATH_ARR, 15, &[]);
            // 15: IF_JUMP is_or=1 -> 17 when the failure latched.
            b.if_jump(15, 1, 17, 16);
            // 16: the not-failed marker (counter 102 := 55).
            b.set_counter(16, 102, 55, 17);
            b.command(17, LEVELEND, -1, &[]);
            // 20: inside the mission: counter 103 := 66, then RETURN.
            b.set_counter(20, 103, 66, 21);
            b.command(21, RETURN, -1, &[]);
            // The counter storages.
            b.counter(100, -1);
            b.counter(101, -1);
            b.counter(102, -1);
            b.counter(103, -1);
            let (base_pointers, script_data) = b.build();
            ScriptManager::new(base_pointers, script_data)
        };

        // Without the death: the thread runs through; the marker is set.
        let mut vm = build();
        vm.declaration_pass();
        run(&mut vm, 10, 50);
        assert_eq!(vm.read_counter(102), 55, "no failure without the death");
        assert_eq!(vm.read_counter(103), 66, "the mission body ran");

        // With the death (from the third frame): the mission fails.
        let mut vm = build();
        vm.declaration_pass();
        if let Some(t) = vm.allocate_thread() {
            vm.init_thread(t, 0, 10);
        }
        vm.tick_with_player_down(false); // 432 arms the state
        vm.tick_with_player_down(false); // the mission flag goes on
        vm.tick_with_player_down(false); // the gang flag goes on
        vm.tick_with_player_down(true); // the player is down: the failure
        assert!(!vm.is_on_mission(), "the mission flag is cleared");
        // The failure brief: the gang1 death base (8000) plus the first
        // roll of the VM's RNG (3); the "mfail" notice is the centred
        // message overlay (`ShowMessage`, ScriptThread.cpp:179).
        assert_eq!(
            vm.take_briefs(),
            vec![("8003".to_string(), String::new())],
            "the failure brief"
        );
        assert_eq!(
            vm.take_messages(),
            vec!["mfail".to_string()],
            "the failure message"
        );
        assert_eq!(vm.take_voices(), vec![23], "the fail voice");
        // CHECK_DEATH_ARR reads the latched flag.
        run(&mut vm, 14, 10);
        assert_eq!(vm.read_counter(102), 0, "CHECK_DEATH_ARR saw the failure");
    }

    /// `FORCE_CLEANUP` (444) tracks the named object (forced: pickup models
    /// too) and `FINISH_MISSION` (391) drains the list with the stored car
    /// first.
    #[test]
    fn finish_mission_drains_the_cleanup_list() {
        let mut b = Builder::new();
        // 1: FORCE_CLEANUP of the object at variable 10 (an OBJ_DECSET).
        b.command(1, FORCE_CLEANUP, 2, &10u16.to_le_bytes());
        // 2: STORE_CAR_INFO: the stored car variable is @0xA (11).
        let mut operands = vec![0u8; 4];
        operands[2..4].copy_from_slice(&11u16.to_le_bytes());
        b.command(2, STORE_CAR_INFO, 3, &operands);
        // 3: FINISH_MISSION.
        b.command(3, FINISH_MISSION, 4, &[]);
        b.command(4, LEVELEND, -1, &[]);
        b.command(10, 16, -1, &[]); // OBJ_DECSET_3D (the object)
        b.command(11, 10, -1, &[]); // CAR_DECSET_2D (the car)
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_cleanup(),
            vec![
                CleanupEntry {
                    var: 11,
                    kind: CleanupKind::Car,
                    forced: true,
                },
                CleanupEntry {
                    var: 10,
                    kind: CleanupKind::Object,
                    forced: true,
                },
            ],
            "the stored car first, then the forced cleanup"
        );
        assert!(vm.take_cleanup().is_empty(), "the list is drained");
    }

    /// The saved counters round-trip: a `COUNTER_SAVE` command's counter is
    /// saved by its `mCmdThis` key and restored into a fresh VM.
    #[test]
    fn the_saved_counters_round_trip() {
        let build = || {
            let mut b = Builder::new();
            // 1: the saved counter itself (kind 275, its slot is the value).
            b.command(1, 275, 2, &0i32.to_le_bytes());
            // 2: counter 1 := 42.
            b.set_counter(2, 1, 42, 3);
            b.command(3, LEVELEND, -1, &[]);
            vm_from(b)
        };
        let mut vm = build();
        run(&mut vm, 1, 10);
        let saved = vm.save_counters();
        assert_eq!(saved, vec![(1, 42)]);

        let mut restored = build();
        assert_eq!(restored.read_counter(1), 0);
        restored.load_counters(&saved);
        assert_eq!(restored.read_counter(1), 42, "the counter reads back");
    }

    /// `RestoreAnsweredPhones`: a restored dead phone loses its trigger and
    /// morphs dead.
    #[test]
    fn restored_dead_phones_morph_dead() {
        let mut b = Builder::new();
        // 1: THREAD_DECLARE4 for the phone at variable 10, start 5.
        let mut operands = vec![0u8; 12];
        operands[6..8].copy_from_slice(&5u16.to_le_bytes());
        operands[10..12].copy_from_slice(&10u16.to_le_bytes());
        b.command(1, THREAD_DECLARE4, 2, &operands);
        b.command(2, LEVELEND, -1, &[]);
        b.command(10, 15, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        vm.declaration_pass();
        assert!(vm.has_phone_trigger(10));
        vm.restore_dead_phones(&[10]);
        assert!(!vm.has_phone_trigger(10), "the trigger is removed");
        assert_eq!(vm.dead_phones(), vec![10]);
        assert!(
            vm.take_phone_morphs().contains(&(10, PhoneMorph::Dead)),
            "the phone morphs dead"
        );
        assert!(
            vm.take_phone_morphs().is_empty(),
            "the morph is drained once"
        );
    }

    /// `POINT_ARROW_3D` (114) aims at fixed coordinates and
    /// `LEVEL_END_ARROW2` (441) forces the colour 5 after.
    #[test]
    fn point_arrow_3d_and_level_end_arrow2() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let operands = |var: u16| {
            let mut o = Vec::with_capacity(14);
            o.extend_from_slice(&fix(10.5));
            o.extend_from_slice(&fix(20.25));
            o.extend_from_slice(&fix(3.0));
            o.extend_from_slice(&var.to_le_bytes());
            o
        };
        let mut b = Builder::new();
        b.command(1, 114, 2, &operands(50));
        b.command(2, 441, 3, &operands(51));
        b.command(3, LEVELEND, -1, &[]);
        b.command(50, 23, -1, &[0u8; 4]); // ARROW_DEC
        b.command(51, 23, -1, &[0u8; 4]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_arrow_commands(),
            vec![
                ArrowCommand::Ensure(50),
                ArrowCommand::Point {
                    var: 50,
                    target: ArrowTarget::Coord(10.5, 20.25, 3.0),
                },
                ArrowCommand::Ensure(51),
                ArrowCommand::Point {
                    var: 51,
                    target: ArrowTarget::Coord(10.5, 20.25, 3.0),
                },
                ArrowCommand::Colour { var: 51, colour: 5 },
            ]
        );
    }

    /// `POINT_ARROW_AT` (113) classifies its target by the kind of the
    /// target's command: an object, a car, a char - but not the player's
    /// own ped (`PLAYER_PED`, 5), which gets no target; the level-end
    /// form (440) forces the colour 5.
    #[test]
    fn point_arrow_at_classifies_its_target() {
        let operands = |target: u16, arrow: u16| {
            let mut o = Vec::with_capacity(6);
            o.extend_from_slice(&target.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes());
            o.extend_from_slice(&arrow.to_le_bytes());
            o
        };
        let mut b = Builder::new();
        b.command(1, 113, 2, &operands(60, 70)); // object -> arrow 70
        b.command(2, 113, 3, &operands(61, 71)); // car -> arrow 71
        b.command(3, 113, 4, &operands(62, 72)); // char -> arrow 72
        b.command(4, 113, 5, &operands(63, 73)); // the player: no target
        b.command(5, 440, 6, &operands(60, 74)); // level end -> arrow 74
        b.command(6, LEVELEND, -1, &[]);
        b.command(60, 16, -1, &[0u8; 4]); // OBJ_DECSET_3D
        b.command(61, 426, -1, &[0u8; 4]); // PARKED_CAR_DECSET_3D
        b.command(62, 8, -1, &[0u8; 4]); // CHAR_DECSET_3D
        b.command(63, 5, -1, &[0u8; 4]); // PLAYER_PED
        for var in 70..=74 {
            b.command(var, 23, -1, &[0u8; 4]); // ARROW_DEC
        }
        let mut vm = vm_from(b);
        run(&mut vm, 1, 20);
        assert_eq!(
            vm.take_arrow_commands(),
            vec![
                ArrowCommand::Ensure(70),
                ArrowCommand::Point {
                    var: 70,
                    target: ArrowTarget::Object(60),
                },
                ArrowCommand::Ensure(71),
                ArrowCommand::Point {
                    var: 71,
                    target: ArrowTarget::Car(61),
                },
                ArrowCommand::Ensure(72),
                ArrowCommand::Point {
                    var: 72,
                    target: ArrowTarget::Ped(62),
                },
                ArrowCommand::Ensure(73),
                ArrowCommand::Ensure(74),
                ArrowCommand::Point {
                    var: 74,
                    target: ArrowTarget::Object(60),
                },
                ArrowCommand::Colour { var: 74, colour: 5 },
            ]
        );
    }

    /// A crane target aims at the crane declaration's position (height
    /// 1), a conveyor at its rectangle's position.
    #[test]
    fn point_arrow_at_a_crane_and_a_conveyor() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let operands = |target: u16, arrow: u16| {
            let mut o = Vec::with_capacity(6);
            o.extend_from_slice(&target.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes());
            o.extend_from_slice(&arrow.to_le_bytes());
            o
        };
        let mut b = Builder::new();
        b.command(1, 113, 2, &operands(60, 70));
        b.command(2, 113, 3, &operands(61, 71));
        b.command(3, LEVELEND, -1, &[]);
        // 60: CRANE_TARGET_DEC (38): mPos at 0x10 (operand offset 8).
        let mut crane = vec![0u8; 16];
        crane[8..12].copy_from_slice(&fix(30.0));
        crane[12..16].copy_from_slice(&fix(40.0));
        b.command(60, 38, -1, &crane);
        // 61: CONVEYOR_DECSET1 (26): mRect.mPos at 0xC (operand offset 4).
        let mut conveyor = vec![0u8; 16];
        conveyor[4..8].copy_from_slice(&fix(5.0));
        conveyor[8..12].copy_from_slice(&fix(6.0));
        conveyor[12..16].copy_from_slice(&fix(2.0));
        b.command(61, 26, -1, &conveyor);
        b.command(70, 23, -1, &[0u8; 4]);
        b.command(71, 23, -1, &[0u8; 4]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_arrow_commands(),
            vec![
                ArrowCommand::Ensure(70),
                ArrowCommand::Point {
                    var: 70,
                    target: ArrowTarget::Coord(30.0, 40.0, 1.0),
                },
                ArrowCommand::Ensure(71),
                ArrowCommand::Point {
                    var: 71,
                    target: ArrowTarget::Coord(5.0, 6.0, 2.0),
                },
            ]
        );
    }

    // --- the entity creation (Phase 5) ------------------------------------

    fn fix(v: f32) -> [u8; 4] {
        ((v * 16384.0) as i32).to_le_bytes()
    }

    /// `CREATE_CHAR_3D` (42) creates the ped its own data declares under
    /// the variable at 0x8; outside the level-start block the ped joins
    /// the cleanup list, inside it does not.
    #[test]
    fn create_char_queues_the_ped_and_tracks_it_outside_level_start() {
        let operands = |var: u16| {
            let mut o = Vec::with_capacity(22);
            o.extend_from_slice(&var.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes());
            o.extend_from_slice(&fix(10.5));
            o.extend_from_slice(&fix(20.25));
            o.extend_from_slice(&fix(255.0));
            o.extend_from_slice(&90u16.to_le_bytes());
            o.extend_from_slice(&3i16.to_le_bytes());
            o.extend_from_slice(&7i16.to_le_bytes());
            o
        };
        let expected = Creation::Char {
            var: 50,
            x: 10.5,
            y: 20.25,
            z: 255.0,
            rotation_deg: 90.0,
            remap: 3,
            occupation: 7,
        };
        // Outside LEVELSTART: tracked for the cleanup (drained by
        // FINISH_MISSION).
        let mut b = Builder::new();
        b.command(1, 42, 2, &operands(50));
        b.command(2, FINISH_MISSION, 3, &[]);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(vm.take_creations(), vec![expected]);
        assert_eq!(
            vm.take_cleanup(),
            vec![CleanupEntry {
                var: 50,
                kind: CleanupKind::Ped,
                forced: false,
            }]
        );
        // Inside LEVELSTART..LEVELEND: not tracked.
        let mut b = Builder::new();
        b.command(1, LEVELSTART, 2, &[]);
        b.command(2, 42, 3, &operands(50));
        b.command(3, FINISH_MISSION, 4, &[]);
        b.command(4, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(vm.take_creations(), vec![expected]);
        assert!(vm.take_cleanup().is_empty(), "level-start peds are kept");
    }

    /// `CREATE_CAR_3D` (44) creates the car its data declares and tracks
    /// it for the cleanup.
    #[test]
    fn create_car_queues_the_car_and_tracks_it() {
        let mut o = Vec::with_capacity(24);
        o.extend_from_slice(&51u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&fix(30.0));
        o.extend_from_slice(&fix(40.0));
        o.extend_from_slice(&fix(2.0));
        o.extend_from_slice(&180u16.to_le_bytes());
        o.extend_from_slice(&(-1i16).to_le_bytes());
        o.extend_from_slice(&37i16.to_le_bytes());
        o.extend_from_slice(&(-1i16).to_le_bytes());
        let mut b = Builder::new();
        b.command(1, 44, 2, &o);
        b.command(2, FINISH_MISSION, 3, &[]);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_creations(),
            vec![Creation::Car {
                var: 51,
                model: 37,
                x: 30.0,
                y: 40.0,
                z: 2.0,
                rotation_deg: 180.0,
                remap: 255,
                trailer_id: -1,
            }]
        );
        assert_eq!(
            vm.take_cleanup(),
            vec![CleanupEntry {
                var: 51,
                kind: CleanupKind::Car,
                forced: false,
            }]
        );
    }

    /// `CREATE_OBJ_3D` (48) creates its object; a pickup model is not
    /// tracked for the cleanup, an ordinary model is.
    #[test]
    fn create_obj_tracks_only_non_pickup_models() {
        let operands = |var: u16, model: u16| {
            let mut o = Vec::with_capacity(21);
            o.extend_from_slice(&var.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes());
            o.extend_from_slice(&fix(1.0));
            o.extend_from_slice(&fix(2.0));
            o.extend_from_slice(&fix(3.0));
            o.extend_from_slice(&model.to_le_bytes());
            o.extend_from_slice(&45u16.to_le_bytes());
            o.push(2);
            o
        };
        let mut b = Builder::new();
        b.command(1, 48, 2, &operands(52, 200)); // a pistol pickup
        b.command(2, 48, 3, &operands(53, 121)); // an ordinary object
        b.command(3, FINISH_MISSION, 4, &[]);
        b.command(4, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_creations(),
            vec![
                Creation::Object {
                    var: 52,
                    model: 200,
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    rotation_deg: 45.0,
                    param: 2,
                },
                Creation::Object {
                    var: 53,
                    model: 121,
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                    rotation_deg: 45.0,
                    param: 2,
                },
            ]
        );
        assert_eq!(
            vm.take_cleanup(),
            vec![CleanupEntry {
                var: 53,
                kind: CleanupKind::Object,
                forced: false,
            }],
            "the pickup model is not tracked"
        );
    }

    // --- the char/car checks and commands (Phase 5) ------------------------

    fn entity(var: u16, kind: EntityKind) -> ScriptEntity {
        ScriptEntity {
            var,
            kind,
            x: 0.0,
            y: 0.0,
            z: 2.0,
            dead: false,
            busted: false,
            stunned: false,
            horn_emitting: false,
            in_car: None,
            car_model: 0,
            car_remap: 0,
            model: 0,
            wrecked: false,
            trailer_partner: None,
            is_trailer: false,
            objective_status: 0,
            group_count: 0,
            group_all_in_car: false,
            spotted_player: false,
        }
    }

    /// The `CHECK_*` opcodes read the synced snapshot: died, in car (in
    /// that car, in any car, in a model), car wrecked (a missing car
    /// counts), objective passed.
    #[test]
    fn the_checks_read_the_entity_snapshot() {
        let check = |idx: usize,
                     kind: u16,
                     operands: &[u8],
                     marker: usize,
                     next: usize,
                     b: &mut Builder| {
            b.command(idx, kind, (idx + 1) as i16, operands);
            b.if_jump(idx + 1, 1, (idx + 2) as u16, next as i16);
            b.set_counter(idx + 2, marker, 1, next as i16);
        };
        let two = |a: u16, b2: u16| {
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&a.to_le_bytes());
            o.extend_from_slice(&b2.to_le_bytes());
            o
        };
        let build = || {
            let mut b = Builder::new();
            check(1, HAS_CHAR_DIED, &50u16.to_le_bytes(), 100, 4, &mut b);
            check(4, IS_CHAR_IN_CAR, &two(50, 60), 101, 7, &mut b);
            check(7, IS_CHAR_IN_ANY_CAR, &50u16.to_le_bytes(), 102, 10, &mut b);
            check(10, IS_CHAR_IN_MODEL, &two(50, 37), 103, 13, &mut b);
            check(13, IS_CAR_WRECKED, &60u16.to_le_bytes(), 104, 16, &mut b);
            check(16, IS_CAR_WRECKED, &61u16.to_le_bytes(), 105, 19, &mut b);
            check(19, IS_CHAR_OBJ_PASS, &50u16.to_le_bytes(), 106, 22, &mut b);
            b.command(22, LEVELEND, -1, &[]);
            for marker in 100..=106 {
                b.counter(marker, -1);
            }
            vm_from(b)
        };
        // Snapshot A: everything true (car 61 absent = despawned, counts).
        let mut vm = build();
        let mut char_a = entity(50, EntityKind::Char);
        char_a.dead = true;
        char_a.in_car = Some(60);
        char_a.car_model = 37;
        char_a.objective_status = 1;
        let mut car60 = entity(60, EntityKind::Car);
        car60.wrecked = true;
        vm.set_entities(vec![char_a, car60]);
        run(&mut vm, 1, 40);
        for marker in 100..=106 {
            assert_eq!(vm.read_counter(marker), 1, "marker {marker} in snapshot A");
        }
        // Snapshot B: everything false.
        let mut vm = build();
        let car61 = entity(61, EntityKind::Car);
        vm.set_entities(vec![
            entity(50, EntityKind::Char),
            entity(60, EntityKind::Car),
            car61,
        ]);
        run(&mut vm, 1, 40);
        for marker in 100..=106 {
            assert_eq!(vm.read_counter(marker), 0, "marker {marker} in snapshot B");
        }
    }

    /// `SET_CHAR_OBJ1/2/3` queue the objective, `CHAR_INTO_CAR` queues
    /// the ped spawn in the car (and tracks it), `CLEAR_BRIEFS` drops
    /// the queued briefs.
    #[test]
    fn char_commands_queue_objectives_and_the_car_ped() {
        let mut b = Builder::new();
        b.command(1, DISPLAY_BRIEF, 2, &2353u16.to_le_bytes());
        b.command(2, CLEAR_BRIEFS, 3, &[]);
        // SET_CHAR_OBJ1: var 50, objective 26.
        let mut obj1 = Vec::with_capacity(4);
        obj1.extend_from_slice(&50u16.to_le_bytes());
        obj1.extend_from_slice(&26i16.to_le_bytes());
        b.command(3, SET_CHAR_OBJ1, 4, &obj1);
        // SET_CHAR_OBJ2: var 50, objective 35, target var 60, variant 1.
        let mut obj2 = Vec::with_capacity(8);
        obj2.extend_from_slice(&50u16.to_le_bytes());
        obj2.extend_from_slice(&35i16.to_le_bytes());
        obj2.extend_from_slice(&60u16.to_le_bytes());
        obj2.extend_from_slice(&1u16.to_le_bytes());
        b.command(4, SET_CHAR_OBJ2, 5, &obj2);
        // SET_CHAR_OBJ3: var 50, objective 16, pos (1, 2, 3).
        let mut obj3 = Vec::with_capacity(16);
        obj3.extend_from_slice(&50u16.to_le_bytes());
        obj3.extend_from_slice(&16i16.to_le_bytes());
        obj3.extend_from_slice(&fix(1.0));
        obj3.extend_from_slice(&fix(2.0));
        obj3.extend_from_slice(&fix(3.0));
        b.command(5, SET_CHAR_OBJ3, 6, &obj3);
        // CHAR_INTO_CAR: char var 50, remap 9, occupation 4, car var 60.
        let mut into = vec![0u8; 10];
        into[0..2].copy_from_slice(&50u16.to_le_bytes());
        into[4] = 9;
        into[6..8].copy_from_slice(&4i16.to_le_bytes());
        into[8..10].copy_from_slice(&60u16.to_le_bytes());
        b.command(6, CHAR_INTO_CAR, 7, &into);
        b.command(7, FINISH_MISSION, 8, &[]);
        b.command(8, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 20);
        assert!(
            vm.take_briefs().is_empty(),
            "CLEAR_BRIEFS dropped the brief"
        );
        assert_eq!(
            vm.take_char_commands(),
            vec![
                CharCommand::SetObjective {
                    var: 50,
                    objective: CharObjective {
                        id: 26,
                        target: None,
                        variant: 0,
                    },
                },
                CharCommand::SetObjective {
                    var: 50,
                    objective: CharObjective {
                        id: 35,
                        target: Some(CharObjectiveTarget::Var(60)),
                        variant: 1,
                    },
                },
                CharCommand::SetObjective {
                    var: 50,
                    objective: CharObjective {
                        id: 16,
                        target: Some(CharObjectiveTarget::Coord(1.0, 2.0, 3.0)),
                        variant: 0,
                    },
                },
                CharCommand::CharIntoCar {
                    char_var: 50,
                    car_var: 60,
                    remap: 9,
                    occupation: 4,
                },
            ]
        );
        assert_eq!(
            vm.take_cleanup(),
            vec![CleanupEntry {
                var: 50,
                kind: CleanupKind::Ped,
                forced: false,
            }],
            "the car ped is tracked"
        );
    }

    /// The score/wanted/respect/threat ops queue their commands with
    /// the engine's operand reading (`ADD_SCORE2` reads its counter
    /// live; the respect amounts are pre-scaled by 20).
    #[test]
    fn score_wanted_respect_and_threat_commands_queue() {
        let four = |a: u16, b: i16, c: u16| {
            let mut o = Vec::with_capacity(6);
            o.extend_from_slice(&a.to_le_bytes());
            o.extend_from_slice(&b.to_le_bytes());
            o.extend_from_slice(&c.to_le_bytes());
            o
        };
        let mut b = Builder::new();
        b.set_counter(1, 90, 777, 2); // the score counter
                                      // 2: ADD_SCORE1: var 50, amount -250 (s32 at 0xC).
        let mut score1 = vec![0u8; 8];
        score1[0..2].copy_from_slice(&50u16.to_le_bytes());
        score1[4..8].copy_from_slice(&(-250i32).to_le_bytes());
        b.command(2, ADD_SCORE1, 3, &score1);
        // 3: ADD_SCORE2: var 50, counter 90 (at 0xC).
        b.command(3, ADD_SCORE2, 4, &four(50, 0, 90));
        b.command(4, CLEAR_WANTED_LEVEL, 5, &50u16.to_le_bytes());
        // Respect ops: gang string 1, amount, char var 50.
        b.command(5, CHANGE_RESPECT, 6, &four(1, 2, 50));
        b.command(6, CHANGE_GANG_RESP, 7, &four(1, 1, 50));
        b.command(7, SET_CHAR_RESPECT, 8, &four(1, 3, 50));
        b.command(8, SET_THREAT_REACT, 9, &four(50, 3, 0));
        b.command(9, SET_THREAT_SEARCH, 10, &four(50, 2, 0));
        b.command(10, CHAR_DO_NOTHING, 11, &50u16.to_le_bytes());
        b.command(11, LEVELEND, -1, &[]);
        b.counter(90, -1);
        let (base_pointers, script_data) = b.build();
        let mut vm = dispatch_vm_with(0, base_pointers, script_data);
        run(&mut vm, 1, 20);
        assert_eq!(
            vm.take_char_commands(),
            vec![
                CharCommand::AddScore {
                    var: 50,
                    amount: -250
                },
                CharCommand::AddScore {
                    var: 50,
                    amount: 777
                },
                CharCommand::ClearWanted { var: 50 },
                CharCommand::ChangeGangRespect {
                    var: 50,
                    gang: "testgang".to_string(),
                    delta: 40,
                },
                CharCommand::ChangeGangRespect {
                    var: 50,
                    gang: "testgang".to_string(),
                    delta: 20,
                },
                CharCommand::SetGangRespect {
                    var: 50,
                    gang: "testgang".to_string(),
                    value: 60,
                },
                CharCommand::SetThreatReact { var: 50, value: 3 },
                CharCommand::SetThreatSearch { var: 50, value: 2 },
                CharCommand::DoNothing { var: 50 },
            ]
        );
    }

    /// The objectives the missions lean on queue their commands with
    /// the engine's operand reading: guard spot (OBJ3 coords), goto a
    /// character (OBJ2 variable), wait (OBJ1 id).
    #[test]
    fn the_objectives_queue_their_commands() {
        let mut b = Builder::new();
        // SET_CHAR_OBJ3: var 50, objective 24, pos (7.5, 8.25, 2.0).
        let mut obj3 = Vec::with_capacity(16);
        obj3.extend_from_slice(&50u16.to_le_bytes());
        obj3.extend_from_slice(&24i16.to_le_bytes());
        obj3.extend_from_slice(&fix(7.5));
        obj3.extend_from_slice(&fix(8.25));
        obj3.extend_from_slice(&fix(2.0));
        b.command(1, SET_CHAR_OBJ3, 2, &obj3);
        // SET_CHAR_OBJ2: var 50, objective 20, target var 60.
        let mut obj2 = vec![0u8; 8];
        obj2[0..2].copy_from_slice(&50u16.to_le_bytes());
        obj2[2..4].copy_from_slice(&20i16.to_le_bytes());
        obj2[4..6].copy_from_slice(&60u16.to_le_bytes());
        b.command(2, SET_CHAR_OBJ2, 3, &obj2);
        // SET_CHAR_OBJ1: var 50, objective 26.
        let mut obj1 = vec![0u8; 4];
        obj1[0..2].copy_from_slice(&50u16.to_le_bytes());
        obj1[2..4].copy_from_slice(&26i16.to_le_bytes());
        b.command(3, SET_CHAR_OBJ1, 4, &obj1);
        b.command(4, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_char_commands(),
            vec![
                CharCommand::SetObjective {
                    var: 50,
                    objective: CharObjective {
                        id: 24,
                        target: Some(CharObjectiveTarget::Coord(7.5, 8.25, 2.0)),
                        variant: 0,
                    },
                },
                CharCommand::SetObjective {
                    var: 50,
                    objective: CharObjective {
                        id: 20,
                        target: Some(CharObjectiveTarget::Var(60)),
                        variant: 0,
                    },
                },
                CharCommand::SetObjective {
                    var: 50,
                    objective: CharObjective {
                        id: 26,
                        target: None,
                        variant: 0,
                    },
                },
            ]
        );
    }

    /// `ADD_CHAR_TO_GANG` resolves the gang name; `DELETE_ITEM`
    /// classifies the entity the variable declares; `GIVE_WEAPON1`
    /// routes a character to its ped and a car to its car weapon.
    #[test]
    fn gang_delete_and_weapon_commands_queue() {
        let mut b = Builder::new();
        // The declarations: a character at 50, a car at 60, an object at
        // 70 (the entity kind DELETE_ITEM and GIVE_WEAPON classify by).
        b.command(50, 8, -1, &[0u8; 4]); // CHAR_DECSET_3D
        b.command(60, 426, -1, &[0u8; 4]); // PARKED_CAR_DECSET_3D
        b.command(70, 16, -1, &[0u8; 4]); // OBJ_DECSET_3D
        let two = |a: u16, b: u16| {
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&a.to_le_bytes());
            o.extend_from_slice(&b.to_le_bytes());
            o
        };
        b.command(1, ADD_CHAR_TO_GANG, 2, &two(50, 1)); // char 50, gang string 1
        b.command(2, DELETE_ITEM, 3, &70u16.to_le_bytes()); // object 70
        b.command(3, GIVE_WEAPON1, 4, &two(50, 0)); // char 50, weapon 0
        b.command(4, GIVE_WEAPON1, 5, &two(60, 15)); // car 60, weapon 15 (bomb)
        b.command(5, LEVELEND, -1, &[]);
        let (base_pointers, script_data) = b.build();
        let mut vm = dispatch_vm_with(0, base_pointers, script_data);
        run(&mut vm, 1, 20);
        assert_eq!(
            vm.take_char_commands(),
            vec![
                CharCommand::AddToGang {
                    var: 50,
                    gang: "testgang".to_string(),
                },
                CharCommand::GivePedWeapon {
                    var: 50,
                    weapon: 0,
                    ammo: crate::weapons::DEFAULT_AMMO_MARKER,
                },
            ]
        );
        assert_eq!(
            vm.take_entity_commands(),
            vec![
                EntityCommand::Delete {
                    var: 70,
                    kind: CleanupKind::Object,
                },
                EntityCommand::GiveCarWeapon {
                    var: 60,
                    weapon: 15,
                    ammo_clips: 50,
                },
            ]
        );
    }

    /// `CAR_IN_AREA` (270) is true when the car at the variable stands
    /// in the command's rectangle and false otherwise.
    #[test]
    fn car_in_area_checks_the_snapshot() {
        let mut b = Builder::new();
        // CAR_IN_AREA: var 60, centre (10, 20), size (8, 8) - the
        // rectangle x [6, 14], y [16, 24].
        let mut o = Vec::with_capacity(24);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&fix(10.0));
        o.extend_from_slice(&fix(20.0));
        o.extend_from_slice(&fix(2.0));
        o.extend_from_slice(&fix(8.0));
        o.extend_from_slice(&fix(8.0));
        b.command(1, CAR_IN_AREA, 2, &o);
        b.if_jump(2, 1, 4, 3); // is_or=1: jump to 4 when inside
        b.set_counter(3, 100, 111, 5); // outside marker
        b.set_counter(4, 101, 222, 5); // inside marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let (base_pointers, script_data) = b.build();

        let run_with = |x: f32, y: f32| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            let mut car = entity(60, EntityKind::Car);
            car.x = x;
            car.y = y;
            vm.set_entities(vec![car]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(12.0, 22.0), (0, 222), "inside the rectangle");
        assert_eq!(run_with(20.0, 20.0), (111, 0), "outside the rectangle");
    }

    /// The locating forms check the character against the command's
    /// rectangle and its standing state; `CHECK_OBJ_MODEL` checks the
    /// object's model.
    #[test]
    fn locate_char_and_check_obj_model() {
        // The rectangle operand: var, unused, centre x/y/z, size x/y.
        let rect = |var: u16, cx: f32, cy: f32, sx: f32, sy: f32| {
            let mut o = Vec::with_capacity(24);
            o.extend_from_slice(&var.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes());
            o.extend_from_slice(&fix(cx));
            o.extend_from_slice(&fix(cy));
            o.extend_from_slice(&fix(2.0));
            o.extend_from_slice(&fix(sx));
            o.extend_from_slice(&fix(sy));
            o
        };
        let mut b = Builder::new();
        // 1: LOCATE_CHAR_ANY (ped 50, rect around (10, 20)).
        b.command(1, LOCATE_CHAR_ANY, 2, &rect(50, 10.0, 20.0, 8.0, 8.0));
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 101, 1, 5); // ANY false
        b.set_counter(4, 100, 1, 5); // ANY true
                                     // 5: LOCATE_CHAR_ONFOOT (ped 50, on foot).
        b.command(5, LOCATE_CHAR_ONFOOT, 6, &rect(50, 10.0, 20.0, 8.0, 8.0));
        b.if_jump(6, 1, 8, 7);
        b.set_counter(7, 103, 1, 9); // ONFOOT false
        b.set_counter(8, 102, 1, 9); // ONFOOT true
                                     // 9: LOCATE_CHAR_BY_CAR (ped 50, on foot -> false).
        b.command(9, LOCATE_CHAR_BY_CAR, 10, &rect(50, 10.0, 20.0, 8.0, 8.0));
        b.if_jump(10, 1, 12, 11);
        b.set_counter(11, 105, 1, 13); // BY_CAR false (expected)
        b.set_counter(12, 104, 1, 13); // BY_CAR true
                                       // 13: CHECK_OBJ_MODEL (object 60, model 121).
        let mut model_operands = vec![0u8; 8];
        model_operands[0..2].copy_from_slice(&60u16.to_le_bytes());
        model_operands[4..6].copy_from_slice(&121u16.to_le_bytes());
        b.command(13, CHECK_OBJ_MODEL, 14, &model_operands);
        b.if_jump(14, 1, 16, 15);
        b.set_counter(15, 107, 1, 17); // OBJ_MODEL false
        b.set_counter(16, 106, 1, 17); // OBJ_MODEL true
        b.command(17, LEVELEND, -1, &[]);
        for m in 100..=107 {
            b.counter(m, -1);
        }
        let (base_pointers, script_data) = b.build();
        let mut vm = ScriptManager::new(base_pointers, script_data);
        // The ped at (10, 20) on foot; the object 60 of model 121.
        let mut ped = entity(50, EntityKind::Char);
        ped.x = 10.0;
        ped.y = 20.0;
        let mut obj = entity(60, EntityKind::Object);
        obj.model = 121;
        vm.set_entities(vec![ped, obj]);
        run(&mut vm, 1, 30);
        assert_eq!(vm.read_counter(100), 1, "the ped is in the rectangle");
        assert_eq!(vm.read_counter(101), 0);
        assert_eq!(vm.read_counter(102), 1, "the ped is on foot");
        assert_eq!(vm.read_counter(103), 0);
        assert_eq!(vm.read_counter(104), 0, "the ped is not by car");
        assert_eq!(vm.read_counter(105), 1);
        assert_eq!(vm.read_counter(106), 1, "the object's model matches");
        assert_eq!(vm.read_counter(107), 0);
    }

    /// `CREATE_GANG_CAR2` (395) spawns a car like `CREATE_CAR` (the
    /// engine dispatches both to one handler), and the `CAR_*PROOF`
    /// opcodes queue the resistance the renderer sets on the car flag.
    #[test]
    fn gang_car_and_resistance_commands_queue() {
        let mut o = Vec::with_capacity(24);
        o.extend_from_slice(&60u16.to_le_bytes()); // car variable @0x8
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&fix(30.0));
        o.extend_from_slice(&fix(40.0));
        o.extend_from_slice(&fix(2.0));
        o.extend_from_slice(&180u16.to_le_bytes()); // rotation @0x18
        o.extend_from_slice(&(-1i16).to_le_bytes()); // remap @0x1A
        o.extend_from_slice(&37i16.to_le_bytes()); // car id @0x1C
        o.extend_from_slice(&(-1i16).to_le_bytes()); // trailer @0x1E
        let mut b = Builder::new();
        b.command(1, 395, 2, &o); // CREATE_GANG_CAR2
        let mut on = vec![0u8; 4];
        on[0..2].copy_from_slice(&60u16.to_le_bytes());
        on[2] = 1; // status 1: take the damage
        b.command(2, CAR_BULLETPROOF, 3, &on);
        let mut off = vec![0u8; 4];
        off[0..2].copy_from_slice(&60u16.to_le_bytes());
        off[2] = 0; // status 0: stop taking it
        b.command(3, CAR_FLAMEPROOF, 4, &off);
        b.command(4, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_creations(),
            vec![Creation::Car {
                var: 60,
                model: 37,
                x: 30.0,
                y: 40.0,
                z: 2.0,
                rotation_deg: 180.0,
                remap: 255,
                trailer_id: -1,
            }]
        );
        assert_eq!(
            vm.take_entity_commands(),
            vec![
                EntityCommand::CarResistance {
                    var: 60,
                    resistance: CarResistance::Bullet,
                    on: true,
                },
                EntityCommand::CarResistance {
                    var: 60,
                    resistance: CarResistance::Flame,
                    on: false,
                },
            ]
        );
    }

    /// `IS_CHAR_STUNNED` (125) is true when the snapshot marks the
    /// character stunned (lying down or nearly dead).
    #[test]
    fn is_char_stunned_reads_the_snapshot() {
        let mut b = Builder::new();
        b.command(1, IS_CHAR_STUNNED, 2, &50u16.to_le_bytes());
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 111, 5); // false marker
        b.set_counter(4, 101, 222, 5); // true marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let (base_pointers, script_data) = b.build();
        let run_with = |stunned: bool| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            let mut ped = entity(50, EntityKind::Char);
            ped.stunned = stunned;
            vm.set_entities(vec![ped]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(true), (0, 222), "a stunned char is stunned");
        assert_eq!(run_with(false), (111, 0), "a healthy char is not");
    }

    /// `IS_CHAR_ARRESTED` (355) is true when the char is dead/incapacitated
    /// (the engine's arrest state has no direct rebuild equivalent).
    #[test]
    fn is_char_arrested_reads_the_snapshot() {
        let mut b = Builder::new();
        b.command(1, IS_CHAR_ARRESTED, 2, &50u16.to_le_bytes());
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 111, 5); // false marker
        b.set_counter(4, 101, 222, 5); // true marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let (base_pointers, script_data) = b.build();
        let run_with = |dead: bool| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            let mut ped = entity(50, EntityKind::Char);
            ped.dead = dead;
            vm.set_entities(vec![ped]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(true), (0, 222), "a dead char counts as arrested");
        assert_eq!(run_with(false), (111, 0), "a healthy char is not arrested");
    }

    /// `IS_CHAR_HORN` (243) is true when the char's car horn is sounding.
    #[test]
    fn is_char_horn_reads_the_snapshot() {
        let mut b = Builder::new();
        b.command(1, IS_CHAR_HORN, 2, &50u16.to_le_bytes());
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 111, 5); // false marker
        b.set_counter(4, 101, 222, 5); // true marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let (base_pointers, script_data) = b.build();
        let run_with = |horn: bool| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            let mut car = entity(60, EntityKind::Car);
            car.horn_emitting = horn;
            let mut ped = entity(50, EntityKind::Char);
            ped.in_car = Some(60);
            vm.set_entities(vec![car, ped]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(true), (0, 222), "the char's car horn is sounding");
        assert_eq!(run_with(false), (111, 0), "the char's car horn is silent");
    }

    /// `CHECK_CAR_MODEL` (157) / `CHECK_CAR_REMAP` (158) / `CHECK_CAR_BOTH`
    /// (159) read the car's model and remap from the snapshot.
    #[test]
    fn check_car_model_and_remap() {
        let run_with = |car_model: u16,
                        car_remap: u16,
                        want_model: u16,
                        want_remap: u16,
                        want_both_model: u16,
                        want_both_remap: u16| {
            // cmd 1: CHECK_CAR_MODEL (var 60, model @0xA).
            let mut model_o = Vec::with_capacity(4);
            model_o.extend_from_slice(&60u16.to_le_bytes());
            model_o.extend_from_slice(&want_model.to_le_bytes());
            // cmd 3: CHECK_CAR_REMAP (var 60, remap @0xA).
            let mut remap_o = Vec::with_capacity(4);
            remap_o.extend_from_slice(&60u16.to_le_bytes());
            remap_o.extend_from_slice(&want_remap.to_le_bytes());
            // cmd 5: CHECK_CAR_BOTH (var 60, model @0xA, remap @0xC).
            let mut both_o = Vec::with_capacity(6);
            both_o.extend_from_slice(&60u16.to_le_bytes());
            both_o.extend_from_slice(&want_both_model.to_le_bytes());
            both_o.extend_from_slice(&want_both_remap.to_le_bytes());
            let mut b = Builder::new();
            b.command(1, CHECK_CAR_MODEL, 2, &model_o);
            // is_or=0: jump to target=4 if cond==false; fall through to 3 if true.
            b.if_jump(2, 0, 4, 3);
            // cmd 3: model matches → counter 100 = 1 → jump to 5.
            b.set_counter(3, 100, 1, 5);
            // cmd 4: model doesn't match → counter 101 = 1 → jump to 5.
            b.set_counter(4, 101, 1, 5);
            b.command(5, CHECK_CAR_REMAP, 6, &remap_o);
            // is_or=0: jump to target=8 if cond==false; fall through to 7 if true.
            b.if_jump(6, 0, 8, 7);
            // cmd 7: remap matches → counter 102 = 1 → jump to 9.
            b.set_counter(7, 102, 1, 9);
            // cmd 8: remap doesn't match → counter 103 = 1 → jump to 9.
            b.set_counter(8, 103, 1, 9);
            b.command(9, CHECK_CAR_BOTH, 10, &both_o);
            // is_or=0: jump to target=13 if cond==false; fall through to 11 if true.
            b.if_jump(10, 0, 13, 11);
            // cmd 11: both matches → counter 104 = 1 → jump to 12.
            b.set_counter(11, 104, 1, 12);
            // cmd 12: LEVELEND.
            b.command(12, LEVELEND, -1, &[]);
            // cmd 13: both doesn't match → counter 105 = 1 → jump to 14.
            b.set_counter(13, 105, 1, 14);
            // cmd 14: LEVELEND.
            b.command(14, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            b.counter(102, -1);
            b.counter(103, -1);
            b.counter(104, -1);
            b.counter(105, -1);
            let (base_pointers, script_data) = b.build();
            let mut vm = ScriptManager::new(base_pointers, script_data);
            let mut car = entity(60, EntityKind::Car);
            car.car_model = car_model;
            car.car_remap = car_remap;
            vm.set_entities(vec![car]);
            run(&mut vm, 1, 20);
            (
                vm.read_counter(100),
                vm.read_counter(101),
                vm.read_counter(102),
                vm.read_counter(103),
                vm.read_counter(104),
                vm.read_counter(105),
            )
        };
        // model 37 remap 5: all match.
        // model 37 remap 5: all match.
        assert_eq!(run_with(37, 5, 37, 5, 37, 5), (1, 0, 1, 0, 1, 0));
        // model matches, remap doesn't match, both doesn't match.
        assert_eq!(run_with(37, 9, 37, 5, 37, 5), (1, 0, 0, 1, 0, 1));
        // model doesn't match, remap matches, both doesn't match.
        assert_eq!(run_with(99, 5, 37, 5, 37, 5), (0, 1, 1, 0, 0, 1));
    }

    /// `SCRCMD_CAR_SUNK` (190): the car at the variable is sunken if its z
    /// is below water level.
    #[test]
    fn car_sunk_reads_snapshot() {
        let mut b = Builder::new();
        b.command(1, CAR_SUNK, 2, &60u16.to_le_bytes());
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 1, 5);
        b.set_counter(4, 101, 1, 5);
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let (base_pointers, script_data) = b.build();
        let run_with = |sunk: bool| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            let mut car = entity(60, EntityKind::Car);
            car.z = if sunk { 1.0 } else { 3.0 };
            vm.set_entities(vec![car]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(true), (0, 1), "sunken car is sunk");
        assert_eq!(run_with(false), (1, 0), "non-sunken car is not sunk");
    }

    /// `EXPLODE_NO_RING2` (406) queues an Explode command for the renderer.
    #[test]
    fn explode_no_ring_queues() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = Vec::with_capacity(12);
        o.extend_from_slice(&fix(10.5));
        o.extend_from_slice(&fix(20.25));
        o.extend_from_slice(&fix(3.0));
        let mut b = Builder::new();
        b.command(1, EXPLODE_NO_RING2, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::Explode {
                x: 10.5,
                y: 20.25,
                z: 3.0,
                radius: 1.0,
            }]
        );
    }

    /// `LIGHT_DECSET2` (301) queues a CreateLight command for the
    /// renderer: the light variable at 0x8 and the `SCR_CREATE_LIGHT`
    /// fields behind it.
    #[test]
    fn light_decset2_queues_create_light() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = Vec::with_capacity(28);
        o.extend_from_slice(&60u16.to_le_bytes()); // mLightIdx @0x8
        o.extend_from_slice(&0u16.to_le_bytes()); // unused @0xA
        o.extend_from_slice(&fix(10.5)); // x @0xC
        o.extend_from_slice(&fix(20.25)); // y @0x10
        o.extend_from_slice(&fix(3.0)); // z @0x14
        o.extend_from_slice(&0x00FF8040u32.to_le_bytes()); // argb @0x18
        o.extend_from_slice(&fix(4.5)); // radius @0x1C
        o.push(200); // intensity @0x20
        o.push(10); // on time @0x21
        o.push(20); // off time @0x22
        o.push(1); // shape @0x23
        let mut b = Builder::new();
        b.command(1, LIGHT_DECSET2, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::CreateLight {
                var: 60,
                light: crate::scr::ScrLight {
                    kind: LIGHT_DECSET2,
                    index: 60,
                    x: 10.5,
                    y: 20.25,
                    z: 3.0,
                    argb: 0x00FF8040,
                    radius: 4.5,
                    intensity: 200,
                    on_time: 10,
                    off_time: 20,
                    shape: 1,
                },
            }]
        );
    }

    /// The operands of a `THREAD_DECLARE5` (214) at start command 20 for
    /// the char at variable 60, over the rectangle centred (10, 10) with
    /// size 4x4.
    fn declare5_operands() -> Vec<u8> {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = vec![0u8; 30];
        o[6..8].copy_from_slice(&20u16.to_le_bytes()); // start @0xE
        o[8..12].copy_from_slice(&fix(10.0)); // x @0x10
        o[12..16].copy_from_slice(&fix(10.0)); // y @0x14
        o[20..24].copy_from_slice(&fix(4.0)); // w @0x1C
        o[24..28].copy_from_slice(&fix(4.0)); // h @0x20
        o[28..30].copy_from_slice(&60u16.to_le_bytes()); // char @0x24
        o
    }

    /// `THREAD_DECLARE2` (211) registers a car thread trigger: it fires
    /// once, when its char boards its car, and spawns its thread.
    #[test]
    fn thread_declare2_fires_when_the_char_boards_its_car() {
        let mut o = vec![0u8; 12];
        o[6..8].copy_from_slice(&20u16.to_le_bytes()); // start @0xE
        o[8..10].copy_from_slice(&60u16.to_le_bytes()); // char @0x10
        o[10..12].copy_from_slice(&61u16.to_le_bytes()); // car @0x12
        let mut b = Builder::new();
        b.command(1, LEVELSTART, 2, &[]);
        b.command(2, LEVELEND, -1, &[]);
        b.command(10, 211, -1, &o);
        b.inc_dec(20, 100, true, 21);
        b.command(21, LEVELEND, -1, &[]);
        b.counter(100, -1);
        let mut vm = vm_from(b);
        vm.start_level();
        let mut chr = entity(60, EntityKind::Char);
        vm.set_entities(vec![chr]);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(vm.read_counter(100), 0, "on foot the trigger does not fire");
        chr.in_car = Some(61);
        vm.set_entities(vec![chr]);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(vm.read_counter(100), 1, "boarding the car fires the thread");
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(
            vm.read_counter(100),
            1,
            "a fired trigger does not fire again"
        );
    }

    /// `THREAD_DECLARE5` (214) registers an area trigger: it fires when
    /// its char stands on foot inside the rectangle - not outside it, and
    /// not in a car.
    #[test]
    fn thread_declare5_fires_when_the_char_enters_on_foot() {
        let mut b = Builder::new();
        b.command(1, LEVELSTART, 2, &[]);
        b.command(2, LEVELEND, -1, &[]);
        b.command(10, 214, -1, &declare5_operands());
        b.inc_dec(20, 100, true, 21);
        b.command(21, LEVELEND, -1, &[]);
        b.counter(100, -1);
        let mut vm = vm_from(b);
        vm.start_level();
        let mut chr = entity(60, EntityKind::Char);
        chr.x = 100.0;
        chr.y = 100.0;
        vm.set_entities(vec![chr]);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(
            vm.read_counter(100),
            0,
            "outside the rectangle nothing fires"
        );
        chr.x = 11.0;
        chr.y = 11.0;
        chr.in_car = Some(61);
        vm.set_entities(vec![chr]);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(
            vm.read_counter(100),
            0,
            "in a car the on-foot trigger does not fire"
        );
        chr.in_car = None;
        vm.set_entities(vec![chr]);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(
            vm.read_counter(100),
            1,
            "on foot inside the rectangle it fires"
        );
    }

    /// `DISABLE_THREAD` (216) disarms a trigger without firing it, until
    /// `ENABLE_THREAD` (215) arms it again.
    #[test]
    fn disable_and_enable_thread_disarm_and_rearm_a_trigger() {
        let mut b = Builder::new();
        b.command(1, LEVELSTART, 2, &[]);
        b.command(2, DISABLE_THREAD, 3, &10u16.to_le_bytes());
        b.command(3, LEVELEND, -1, &[]);
        b.command(4, ENABLE_THREAD, 5, &10u16.to_le_bytes());
        b.command(5, LEVELEND, -1, &[]);
        b.command(10, 214, -1, &declare5_operands());
        b.inc_dec(20, 100, true, 21);
        b.command(21, LEVELEND, -1, &[]);
        b.counter(100, -1);
        let mut vm = vm_from(b);
        vm.start_level();
        for _ in 0..5 {
            vm.tick();
        }
        let mut chr = entity(60, EntityKind::Char);
        chr.x = 11.0;
        chr.y = 11.0;
        vm.set_entities(vec![chr]);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(
            vm.read_counter(100),
            0,
            "the disabled trigger does not fire"
        );
        run(&mut vm, 4, 10);
        vm.service_thread_triggers();
        for _ in 0..5 {
            vm.tick();
        }
        assert_eq!(vm.read_counter(100), 1, "the re-enabled trigger fires");
    }

    /// The group commands queue their CharCommands with the operands the
    /// engine reads: `ADD_GROUP` (var @0x8, count @0xA), `ADD_CHAR_TO_GROUP`
    /// / `MAKE_LEADER` (group var @0x8, char var @0xA), `SET_GROUP_TYPE`
    /// (var @0x8, type @0xC), `DESTROY_GROUP` (var @0x8).
    #[test]
    fn group_commands_queue_the_engine_operands() {
        let queue_one = |kind: u16, operands: &[u8]| -> CharCommand {
            let mut b = Builder::new();
            b.command(1, kind, 2, operands);
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            let mut commands = vm.take_char_commands();
            assert_eq!(commands.len(), 1, "exactly one command queued");
            commands.pop().expect("the command")
        };
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&3i16.to_le_bytes());
        assert_eq!(
            queue_one(ADD_GROUP, &o),
            CharCommand::AddGroup { var: 60, count: 3 }
        );
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&61u16.to_le_bytes());
        assert_eq!(
            queue_one(ADD_CHAR_TO_GROUP, &o),
            CharCommand::AddCharToGroup {
                group_var: 60,
                char_var: 61
            }
        );
        assert_eq!(
            queue_one(MAKE_LEADER, &o),
            CharCommand::MakeLeader {
                group_var: 60,
                new_leader_var: 61
            }
        );
        let mut o = Vec::with_capacity(6);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&1i16.to_le_bytes());
        assert_eq!(
            queue_one(SET_GROUP_TYPE, &o),
            CharCommand::SetGroupType {
                var: 60,
                group_type: 1
            }
        );
        let mut o = Vec::with_capacity(2);
        o.extend_from_slice(&60u16.to_le_bytes());
        assert_eq!(
            queue_one(DESTROY_GROUP, &o),
            CharCommand::DestroyGroup { var: 60 }
        );
    }

    /// The driving-orders group queues its CharCommands with the operands
    /// the engine reads: `CHAR_DRIVE_AGGR` (ped @0x8, status @0xA),
    /// `CHAR_DRIVE_SPEED` (ped @0x8, Fix16 speed @0xA), `SET_CHAR_OCCUPATION`
    /// (ped @0x8, occupation @0xC) and `SET_CHAR_OBJ_FOLLOW` (char @0x8,
    /// objective @0xA, car @0xC, angle degrees @0xE, Fix16 distance @0x10).
    #[test]
    fn driving_orders_queue_the_engine_operands() {
        let queue_one = |kind: u16, operands: &[u8]| -> CharCommand {
            let mut b = Builder::new();
            b.command(1, kind, 2, operands);
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            let mut commands = vm.take_char_commands();
            assert_eq!(commands.len(), 1, "exactly one command queued");
            commands.pop().expect("the command")
        };
        let mut o = Vec::with_capacity(3);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.push(1); // status
        assert_eq!(
            queue_one(CHAR_DRIVE_AGGR, &o),
            CharCommand::SetDriveAggressive { var: 60, on: true }
        );
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = Vec::with_capacity(6);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&fix(1.25));
        assert_eq!(
            queue_one(CHAR_DRIVE_SPEED, &o),
            CharCommand::SetRunSpeed {
                var: 60,
                speed: 1.25
            }
        );
        let mut o = Vec::with_capacity(6);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&39i16.to_le_bytes());
        assert_eq!(
            queue_one(SET_CHAR_OCCUPATION, &o),
            CharCommand::SetOccupation {
                var: 60,
                occupation: 39
            }
        );
        let mut o = Vec::with_capacity(12);
        o.extend_from_slice(&60u16.to_le_bytes()); // char @0x8
        o.extend_from_slice(&56i16.to_le_bytes()); // objective @0xA
        o.extend_from_slice(&61u16.to_le_bytes()); // car @0xC
        o.extend_from_slice(&270u16.to_le_bytes()); // angle @0xE
        o.extend_from_slice(&fix(1.0)); // distance @0x10
        assert_eq!(
            queue_one(SET_CHAR_OBJ_FOLLOW, &o),
            CharCommand::SetFollowCar {
                var: 60,
                objective: 56,
                car_var: 61,
                angle: 270,
                distance: 1.0,
            }
        );
    }

    /// `SET_CHAR_SHOOT` (238) has no case in the engine's shared threat
    /// handler: it steps over the command (an explicit no-op).
    #[test]
    fn set_char_shoot_steps_over() {
        let mut b = Builder::new();
        b.command(1, SET_CHAR_SHOOT, 2, &60u16.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert!(vm.take_char_commands().is_empty(), "nothing is queued");
        assert_eq!(vm.read_counter(100), 0);
    }

    /// `SPOTTED_PLAYER` (251) reads the character's spotted-player flag
    /// from the snapshot.
    #[test]
    fn spotted_player_reads_the_flag() {
        let run_with = |spotted: bool| {
            let mut b = Builder::new();
            b.command(1, SPOTTED_PLAYER, 2, &60u16.to_le_bytes());
            // is_or=1: jump to 4 on true, fall through to 3 on false.
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            let mut chr = entity(60, EntityKind::Char);
            chr.spotted_player = spotted;
            vm.set_entities(vec![chr]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(true), (0, 1), "the flag set is true");
        assert_eq!(run_with(false), (1, 0), "the flag clear is false");
    }

    /// `LOC_SECOND_CHAR`/`LOC_SEC_CHAR_CAR`/`LOC_SEC_CHAR_ANY`
    /// (367/381/382): the first character (0x8) stands inside the
    /// rectangle around the second (0xA) - the centre, the ranges (0xC/
    /// 0x10, full width and height, halved).  `_CAR` additionally asks the
    /// first to sit in a car.
    #[test]
    fn loc_sec_char_checks_the_rectangle_around_the_second_char() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let run_with = |kind: u16, x1: f32, y1: f32, in_car: bool| {
            let mut o = Vec::with_capacity(12);
            o.extend_from_slice(&60u16.to_le_bytes()); // char1 @0x8
            o.extend_from_slice(&61u16.to_le_bytes()); // char2 @0xA
            o.extend_from_slice(&fix(4.0)); // full width @0xC
            o.extend_from_slice(&fix(4.0)); // full height @0x10
            let mut b = Builder::new();
            b.command(1, kind, 2, &o);
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            let mut c1 = entity(60, EntityKind::Char);
            c1.x = x1;
            c1.y = y1;
            if in_car {
                c1.in_car = Some(70);
            }
            let mut c2 = entity(61, EntityKind::Char);
            c2.x = 10.0;
            c2.y = 10.0;
            vm.set_entities(vec![c1, c2]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        // Inside the 4x4 rectangle around (10, 10): (11.5, 10) is in.
        assert_eq!(run_with(LOC_SECOND_CHAR, 11.5, 10.0, false), (0, 1));
        // Outside: (20, 10) is out.
        assert_eq!(run_with(LOC_SECOND_CHAR, 20.0, 10.0, false), (1, 0));
        // _CAR: inside but on foot is false, in a car is true.
        assert_eq!(run_with(LOC_SEC_CHAR_CAR, 11.5, 10.0, false), (1, 0));
        assert_eq!(run_with(LOC_SEC_CHAR_CAR, 11.5, 10.0, true), (0, 1));
        // _ANY: inside is true regardless of the car.
        assert_eq!(run_with(LOC_SEC_CHAR_ANY, 11.5, 10.0, false), (0, 1));
        // A missing centre character is never in the rectangle.
        let mut b = Builder::new();
        let mut o = Vec::with_capacity(12);
        o.extend_from_slice(&60u16.to_le_bytes());
        o.extend_from_slice(&61u16.to_le_bytes());
        o.extend_from_slice(&fix(4.0));
        o.extend_from_slice(&fix(4.0));
        b.command(1, LOC_SEC_CHAR_ANY, 2, &o);
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 1, 5);
        b.set_counter(4, 101, 1, 5);
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let mut vm = vm_from(b);
        let c1 = entity(60, EntityKind::Char);
        vm.set_entities(vec![c1]);
        run(&mut vm, 1, 10);
        assert_eq!(
            (vm.read_counter(100), vm.read_counter(101)),
            (1, 0),
            "a missing centre fails the check"
        );
    }

    /// `CREATE_SOUND` (328) queues a CreateSound command with the position,
    /// the sound id and the play type the command carries.
    #[test]
    fn create_sound_queues_the_sound() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = Vec::with_capacity(20);
        o.extend_from_slice(&60u16.to_le_bytes()); // var @0x8
        o.extend_from_slice(&0u16.to_le_bytes()); // unused @0xA
        o.extend_from_slice(&fix(10.5)); // x @0xC
        o.extend_from_slice(&fix(20.25)); // y @0x10
        o.extend_from_slice(&fix(3.0)); // z @0x14
        o.push(7); // sound id @0x18
        o.push(1); // play type @0x19 (instant)
        let mut b = Builder::new();
        b.command(1, CREATE_SOUND, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::CreateSound {
                sound: crate::sounds::SoundObject {
                    kind: 7,
                    x: 10.5,
                    y: 20.25,
                    z: 3.0,
                    instant: true,
                },
            }]
        );
    }

    /// `ENABLE_CRANE`/`DISABLE_CRANE` (248/249) queue a CraneSwitch command
    /// for the declaration at the variable (0x8).
    #[test]
    fn crane_switches_queue_the_declaration() {
        let queue_one = |kind: u16| -> EntityCommand {
            let mut b = Builder::new();
            b.command(1, kind, 2, &42u16.to_le_bytes());
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            let mut commands = vm.take_entity_commands();
            assert_eq!(commands.len(), 1, "exactly one command queued");
            commands.pop().expect("the command")
        };
        assert_eq!(
            queue_one(ENABLE_CRANE),
            EntityCommand::CraneSwitch {
                bp: 42,
                enabled: true
            }
        );
        assert_eq!(
            queue_one(DISABLE_CRANE),
            EntityCommand::CraneSwitch {
                bp: 42,
                enabled: false
            }
        );
    }

    /// `GET_CAR_FROM_CRANE` (188): the condition reads the synced hooked
    /// cranes; a hooked crane also queues the bind of its car to the car
    /// variable, an empty hook queues nothing.
    #[test]
    fn get_car_from_crane_reads_the_hooked_cranes() {
        let run_with = |hooked: bool| {
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&60u16.to_le_bytes()); // car var @0x8
            o.extend_from_slice(&42u16.to_le_bytes()); // crane bp @0xA
            let mut b = Builder::new();
            b.command(1, GET_CAR_FROM_CRANE, 2, &o);
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            vm.set_hooked_crane_bps(if hooked { vec![42] } else { vec![] });
            run(&mut vm, 1, 10);
            (
                vm.read_counter(100),
                vm.read_counter(101),
                vm.take_entity_commands(),
            )
        };
        // Hooked: the check is true and the car binds to variable 60.
        assert_eq!(
            run_with(true),
            (
                0,
                1,
                vec![EntityCommand::GetCarFromCrane {
                    crane_bp: 42,
                    car_var: 60
                }]
            )
        );
        // Not hooked: the check is false and nothing is queued.
        assert_eq!(run_with(false), (1, 0, vec![]));
    }

    /// `SET_FAV_CAR` (408) queues the car model the character favours.
    #[test]
    fn set_fav_car_queues_the_model() {
        let mut o = Vec::with_capacity(6);
        o.extend_from_slice(&60u16.to_le_bytes()); // ped @0x8
        o.extend_from_slice(&0u16.to_le_bytes()); // unused @0xA
        o.extend_from_slice(&37u16.to_le_bytes()); // model @0xC
        let mut b = Builder::new();
        b.command(1, SET_FAV_CAR, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_char_commands(),
            vec![CharCommand::SetFavCar { var: 60, model: 37 }]
        );
    }

    /// `SET_AMBIENT` (226) queues the ambient level (the Fix16 at 0x8 over
    /// 16384, clamped to 0..1).
    #[test]
    fn set_ambient_queues_the_level() {
        let mut o = Vec::with_capacity(6);
        o.extend_from_slice(&((0.5f32 * 16384.0) as i32).to_le_bytes()); // level @0x8
        o.extend_from_slice(&10u16.to_le_bytes()); // mTime @0xC (unused)
        let mut b = Builder::new();
        b.command(1, SET_AMBIENT, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::SetAmbient { level: 0.5 }]
        );
    }

    /// `MAKE_MUGGERS` (365) queues the flag from `mStatus` (0xA): 1 turns
    /// it on, anything else off.
    #[test]
    fn make_muggers_queues_the_flag() {
        let queue_one = |status: u8| -> EntityCommand {
            let mut o = Vec::with_capacity(3);
            o.extend_from_slice(&0u16.to_le_bytes()); // varname @0x8
            o.push(status); // mStatus @0xA
            let mut b = Builder::new();
            b.command(1, MAKE_MUGGERS, 2, &o);
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            let mut commands = vm.take_entity_commands();
            assert_eq!(commands.len(), 1, "exactly one command queued");
            commands.pop().expect("the command")
        };
        assert_eq!(queue_one(1), EntityCommand::MakeMuggers { on: true });
        assert_eq!(queue_one(0), EntityCommand::MakeMuggers { on: false });
    }

    /// `CHANGE_POLICE` (418) queues the maximum wanted stars from
    /// `mWantedLevel` (0xA).
    #[test]
    fn change_police_queues_the_cap() {
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&0u16.to_le_bytes()); // unused @0x8
        o.extend_from_slice(&3u16.to_le_bytes()); // mWantedLevel @0xA
        let mut b = Builder::new();
        b.command(1, CHANGE_POLICE, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::ChangePolice { max_stars: 3 }]
        );
    }

    /// `ADD_PATROL_POINT` (205) truncates the Fix16 coordinates to whole
    /// tiles and wraps them to a byte, like the engine's `PatrolPoint` u8
    /// (`ToInt`).
    #[test]
    fn add_patrol_point_truncates_the_tile() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = Vec::with_capacity(20);
        o.extend_from_slice(&60u16.to_le_bytes()); // var @0x8
        o.extend_from_slice(&0u16.to_le_bytes()); // unused @0xA
        o.extend_from_slice(&fix(237.5)); // x @0xC -> 237
        o.extend_from_slice(&fix(19.25)); // y @0x10 -> 19
        o.extend_from_slice(&fix(2.75)); // z @0x14 -> 2
        let mut b = Builder::new();
        b.command(1, ADD_PATROL_POINT, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_char_commands(),
            vec![CharCommand::AddPatrolPoint {
                var: 60,
                x: 237.0,
                y: 19.0,
                z: 2.0,
            }]
        );
    }

    /// `CHECK_NUM_ALIVE` (234) compares the group's living member count
    /// (the snapshot's `group_count`) against its target.
    #[test]
    fn check_num_alive_reads_the_group_count() {
        let run_with = |group_count: u8, target: i16| {
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&60u16.to_le_bytes());
            o.extend_from_slice(&target.to_le_bytes());
            let mut b = Builder::new();
            b.command(1, CHECK_NUM_ALIVE, 2, &o);
            // is_or=1: jump to 4 on true, fall through to 3 on false.
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            let mut chr = entity(60, EntityKind::Char);
            chr.group_count = group_count;
            vm.set_entities(vec![chr]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        // 5 living members: at least 5 true, at least 6 false.
        assert_eq!(run_with(5, 5), (0, 1));
        assert_eq!(run_with(5, 6), (1, 0));
        // Out of a group: the count is 0.
        assert_eq!(run_with(0, 1), (1, 0));
    }

    /// `IS_GROUP_IN_CAR` (254): a char with members is in a car when every
    /// member is (`group_all_in_car`); a char out of a group (or with no
    /// living members) falls back to his own car.
    #[test]
    fn is_group_in_car_reads_the_group_facts() {
        let run_with = |group_count: u8, all_in_car: bool, own_car: bool| {
            let mut b = Builder::new();
            b.command(1, IS_GROUP_IN_CAR, 2, &60u16.to_le_bytes());
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            let mut chr = entity(60, EntityKind::Char);
            chr.group_count = group_count;
            chr.group_all_in_car = all_in_car;
            chr.in_car = if own_car { Some(70) } else { None };
            vm.set_entities(vec![chr]);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        // Members all in a car: true even when the leader is on foot.
        assert_eq!(run_with(2, true, false), (0, 1));
        // A member on foot: false.
        assert_eq!(run_with(2, false, true), (1, 0));
        // No group: the char's own car decides.
        assert_eq!(run_with(0, false, true), (0, 1));
        assert_eq!(run_with(0, false, false), (1, 0));
    }

    /// `DELAY_HERE` (161) holds the thread on its command for the operand
    /// ticks, then steps on (and resets its storage to -1).
    #[test]
    fn delay_here_waits_on_the_command() {
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&(-1i16).to_le_bytes()); // storage @0x8
        o.extend_from_slice(&2i16.to_le_bytes()); // duration @0xA
        let mut b = Builder::new();
        b.command(1, DELAY_HERE, 2, &o);
        b.set_counter(2, 100, 7, 3);
        b.command(3, LEVELEND, -1, &[]);
        b.counter(100, -1);
        let mut vm = vm_from(b);
        let t = vm.allocate_thread().expect("a thread slot");
        vm.init_thread(t, 0, 1);
        vm.tick();
        vm.tick();
        vm.tick();
        assert_eq!(vm.read_counter(100), 0, "still waiting after three ticks");
        vm.tick();
        vm.tick();
        assert_eq!(
            vm.read_counter(100),
            7,
            "the delay elapsed and the thread moved on"
        );
        let off = vm.base_pointer(1).expect("the delay command");
        assert_eq!(
            i16::from_le_bytes([vm.script_data[off + 8], vm.script_data[off + 9]]),
            -1,
            "the delay storage resets to -1"
        );
    }

    /// `DELAY` (162) always steps on but reports true while the delay
    /// runs and false when it elapses, so a loop on the condition waits
    /// the delay out (the engine's idiom).
    #[test]
    fn delay_reports_true_until_it_elapses() {
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&(-1i16).to_le_bytes());
        o.extend_from_slice(&1i16.to_le_bytes());
        let mut b = Builder::new();
        b.command(1, DELAY, 2, &o);
        b.if_jump(2, 1, 1, 3);
        b.set_counter(3, 100, 7, 4);
        b.command(4, LEVELEND, -1, &[]);
        b.counter(100, -1);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 12);
        assert_eq!(vm.read_counter(100), 7, "the loop left on the false tick");
    }

    /// `CHECK_RESPECT_GREATER`/`LESS`/`IS` (198/199/231) compare the
    /// player's respect for the named gang, over 20, against the target.
    #[test]
    fn check_respect_compares_the_synced_respect() {
        let run_with = |kind: u16, respect: i32, target: i16| {
            let mut o = Vec::with_capacity(6);
            o.extend_from_slice(&50u16.to_le_bytes()); // char @0x8
            o.extend_from_slice(&target.to_le_bytes()); // target @0xA
            o.extend_from_slice(&1u16.to_le_bytes()); // gang string id @0xC
            let mut b = Builder::new();
            b.command(1, kind, 2, &o);
            // is_or=1: jump to 4 on true, fall through to 3 on false.
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            vm.set_strings(vec![crate::scr::ScrStringEntry {
                str_id: 1,
                zone_idx: 0,
                kind: 17,
                name: "testgang".to_string(),
            }]);
            vm.set_gang_respect("testgang", respect);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        // Respect 100 is 5 over 20: greater than 3, less than 9, is 5.
        assert_eq!(run_with(CHECK_RESPECT_GREATER, 100, 3), (0, 1));
        assert_eq!(run_with(CHECK_RESPECT_GREATER, 40, 3), (1, 0));
        assert_eq!(run_with(CHECK_RESPECT_LESS, 100, 9), (0, 1));
        assert_eq!(run_with(CHECK_RESPECT_IS, 100, 5), (0, 1));
        assert_eq!(run_with(CHECK_RESPECT_IS, 100, 4), (1, 0));
    }

    /// `ONSCREEN_ACCURACY` (356) is the `IsOnScreen` check like
    /// `IS_ITEM_ONSCREEN` (160), against the synced view bounds.
    #[test]
    fn onscreen_accuracy_reads_the_view_bounds() {
        let run_case = |x: f32, y: f32| {
            let mut b = Builder::new();
            b.command(1, ONSCREEN_ACCURACY, 2, &60u16.to_le_bytes());
            b.if_jump(2, 1, 4, 3);
            b.set_counter(3, 100, 1, 5);
            b.set_counter(4, 101, 1, 5);
            b.command(5, LEVELEND, -1, &[]);
            b.counter(100, -1);
            b.counter(101, -1);
            let mut vm = vm_from(b);
            let mut chr = entity(60, EntityKind::Char);
            chr.x = x;
            chr.y = y;
            vm.set_entities(vec![chr]);
            vm.set_view_bounds((0.0, 0.0, 10.0, 10.0));
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_case(5.0, 5.0), (0, 1), "inside the view is on screen");
        assert_eq!(run_case(50.0, 5.0), (1, 0), "outside the view is not");
    }

    /// `EXPLODE` (142) and its kin queue an Explode command for the
    /// renderer, keyed by the position at 0x8/0xC/0x10.
    #[test]
    fn explode_queues_explode_command() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let mut o = Vec::with_capacity(12);
        o.extend_from_slice(&fix(5.0));
        o.extend_from_slice(&fix(6.25));
        o.extend_from_slice(&fix(1.0));
        let mut b = Builder::new();
        b.command(1, EXPLODE, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::Explode {
                x: 5.0,
                y: 6.25,
                z: 1.0,
                radius: 1.0,
            }]
        );
    }

    /// The `EXPLODE_LARGE2` queues the large radius (2.0); the item
    /// commands (`EXPLODE_SMALL1`) queue the variable with their radius;
    /// `EXPLODE_BUILDING` queues the small radius only at a wall face
    /// (1..=4 at 0x14), and nothing at an unknown face.
    #[test]
    fn explode_variants_queue_their_radius() {
        let fix = |v: f32| ((v * 16384.0) as i32).to_le_bytes();
        let supers = |mut o: Vec<u8>| {
            o.extend_from_slice(&fix(5.0));
            o.extend_from_slice(&fix(6.25));
            o.extend_from_slice(&fix(1.0));
            o
        };

        // EXPLODE_LARGE2 at a position: the large radius.
        let mut b = Builder::new();
        b.command(1, EXPLODE_LARGE2, 2, &supers(Vec::new()));
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::Explode {
                x: 5.0,
                y: 6.25,
                z: 1.0,
                radius: 2.0,
            }]
        );

        // EXPLODE_SMALL1 on the variable at 0x8: the small radius, keyed
        // by the variable.
        let mut b = Builder::new();
        b.command(1, EXPLODE_SMALL1, 2, &42u16.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::ExplodeItem {
                var: 42,
                radius: 0.5,
            }]
        );

        // EXPLODE_BUILDING: face 2 explodes (radius 0.5), face 9 does not.
        let mut wall = supers(Vec::new());
        wall.extend_from_slice(&[0, 0, 0, 0]);
        let mut o = wall.clone();
        o[12] = 2;
        let mut b = Builder::new();
        b.command(1, EXPLODE_BUILDING, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::Explode {
                x: 5.0,
                y: 6.25,
                z: 1.0,
                radius: 0.5,
            }]
        );

        let mut o = wall;
        o[12] = 9;
        let mut b = Builder::new();
        b.command(1, EXPLODE_BUILDING, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert!(
            vm.take_entity_commands().is_empty(),
            "an unknown wall face does not explode"
        );
    }

    /// `SET_DOOR_MANUAL` (180) / `SET_DOOR_AUTO` (179) / `OPEN_DOOR` (177)
    /// / `CLOSE_DOOR` (178) / `UPDATE_DOOR` (265) queue a Door command for
    /// the renderer, keyed by the door variable at 0x8.
    #[test]
    fn door_opcodes_queue_door_commands() {
        let run_with = |opcode: u16, kind: crate::script::DoorKind| {
            let mut b = Builder::new();
            b.command(1, opcode, 2, &60u16.to_le_bytes());
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            assert_eq!(
                vm.take_entity_commands(),
                vec![crate::script::EntityCommand::Door { var: 60, kind }]
            );
        };
        run_with(OPEN_DOOR, crate::script::DoorKind::Open);
        run_with(CLOSE_DOOR, crate::script::DoorKind::Close);
        run_with(SET_DOOR_AUTO, crate::script::DoorKind::Auto);
        run_with(SET_DOOR_MANUAL, crate::script::DoorKind::Manual);
        run_with(UPDATE_DOOR, crate::script::DoorKind::Update);
    }

    /// `START_BONUS1` (288) allocates a bonus rule and stores its index in
    /// the counter at `mPtr` (0x18).  The filters (the car model of the
    /// subtype-0 rule, the remap, the death cause and the time limit) are
    /// stored for the event matching.
    #[test]
    fn start_bonus_allocates_rule() {
        let mut operands = [0u8; 28];
        operands[2] = 0; // subtype 0 = car destroyed
        operands[3] = 7; // remap 7
        operands[4] = 5; // target_count 5
        operands[8..10].copy_from_slice(&1000u16.to_le_bytes()); // time limit 1000
        operands[12..14].copy_from_slice(&100i16.to_le_bytes()); // reward 100
        operands[16..18].copy_from_slice(&1u16.to_le_bytes()); // mPtr = counter index 1
        operands[18] = 3; // death cause 3 (run over by the stolen car)
        let mut b = Builder::new();
        b.counter(1, 2); // counter storage at base pointer index 1, next -> 2
        b.command(2, START_BONUS1, 3, &operands);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(vm.read_counter(1), 0, "counter stores bonus rule index 0");
        assert_eq!(vm.bonuses.len(), 1, "one bonus rule allocated");
        assert_eq!(vm.bonuses[0].state, -2, "rule is in_progress");
        assert_eq!(vm.bonuses[0].event_type, 1, "car destroyed event type");
        assert_eq!(vm.bonuses[0].target_count, 5, "target count 5");
        assert_eq!(vm.bonuses[0].reward, 100, "reward 100");
        assert_eq!(vm.bonuses[0].remap, 7, "the remap filter");
        assert_eq!(vm.bonuses[0].death_cause, 3, "the death cause filter");
        assert_eq!(vm.bonuses[0].time_limit, 1000, "the time limit");
    }

    /// A bonus rule past its time limit expires (`BonusTracker::Service`):
    /// the progress is lost and the check reads failed.
    #[test]
    fn start_bonus_expires_past_the_time_limit() {
        let mut operands = [0u8; 28];
        operands[2] = 0; // subtype 0 = car destroyed
        operands[4] = 5; // target_count 5
        operands[8..10].copy_from_slice(&5u16.to_le_bytes()); // time limit 5 ticks
        operands[12..14].copy_from_slice(&100i16.to_le_bytes()); // reward 100
        let mut b = Builder::new();
        b.command(2, START_BONUS1, 3, &operands);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 2, 10);
        // The thread ends at LEVELEND, but the tracker services on: the
        // ticks past the rule's five-tick limit expire it.
        for _ in 0..20 {
            vm.tick();
        }
        assert_eq!(vm.bonuses[0].state, -4, "the rule expired (failed)");
    }

    /// `DISPLAY_MESSAGE` (117) routes to the mission message channel (not
    /// the briefs), while `DISPLAY_BRIEF` (118) stays a brief.
    #[test]
    fn display_message_goes_to_its_own_channel() {
        let mut b = Builder::new();
        b.command(1, DISPLAY_MESSAGE, 2, &1952u16.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_messages(),
            vec!["1952".to_string()],
            "the message channel takes it"
        );
        assert!(vm.take_briefs().is_empty(), "no brief is queued");

        let mut b = Builder::new();
        b.command(1, DISPLAY_BRIEF, 2, &2353u16.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert!(vm.take_messages().is_empty());
        assert_eq!(vm.take_briefs(), vec![("2353".to_string(), String::new())]);
    }

    /// The heading of a queued brief: the name of the mission the thread is
    /// in, and empty for the briefs of the level script itself.  The
    /// Briefs screen groups the briefs under the heading, so the mission's
    /// briefs gather under their mission and the level's under the area.
    #[test]
    fn a_brief_queued_inside_a_mission_carries_its_heading() {
        // The level thread launches the mission and queues one brief of its
        // own after the mission returned.
        let mut b = Builder::new();
        b.command(1, LAUNCH_MISSION, 2, &5u16.to_le_bytes());
        b.command(2, DISPLAY_BRIEF, 3, &9999u16.to_le_bytes());
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        vm.set_strings(vec![ScrStringEntry {
            str_id: 5,
            zone_idx: 0,
            kind: 21,
            name: "test.mis".to_string(),
        }]);

        // The mission: one brief of its own (2353), then MISSIONEND back to
        // the level script.  Its commands sit in a free stretch of the
        // script data, behind the level's.
        let mission_start = 1024usize;
        let end_offset = mission_start + 10;
        let mut mission = Vec::new();
        mission.extend_from_slice(&100i16.to_le_bytes()); // cmd_this
        mission.extend_from_slice(&DISPLAY_BRIEF.to_le_bytes());
        mission.extend_from_slice(&101i16.to_le_bytes()); // cmd_next
        mission.extend_from_slice(&0i16.to_le_bytes()); // return_value
        mission.extend_from_slice(&2353u16.to_le_bytes()); // the brief id
        mission.extend_from_slice(&101i16.to_le_bytes()); // cmd_this
        mission.extend_from_slice(&MISSIONEND.to_le_bytes());
        mission.extend_from_slice(&(-1i16).to_le_bytes()); // cmd_next
        mission.extend_from_slice(&0i16.to_le_bytes()); // return_value

        let mut pointers = vec![0u16; MISSION_POINTERS];
        pointers[0] = mission_start as u16;
        pointers[1] = end_offset as u16;
        vm.add_mission(
            "test.mis",
            MissionScript {
                base_ptr_idx: 100,
                start_cmd: 100,
                data_len: mission.len() as u32,
                pointers,
                data: mission,
            },
        );

        run(&mut vm, 1, 30);
        let briefs = vm.take_briefs();
        assert_eq!(
            briefs,
            vec![
                ("2353".to_string(), "test.mis".to_string()),
                ("9999".to_string(), String::new()),
            ],
            "the mission's brief is headed with the mission; the level's own brief is not"
        );
    }

    /// The exclusive bonus (check mode 1) is cancelled by the first event
    /// that does not match it (`FindMatchingRule` deactivates it).
    #[test]
    fn exclusive_bonus_cancelled_by_a_non_matching_event() {
        let mut operands = [0u8; 28];
        operands[2] = 0; // subtype 0 = car destroyed
        operands[4] = 5; // target_count 5
        operands[5] = 1; // exclusive: check mode 1
        operands[8..10].copy_from_slice(&1000u16.to_le_bytes()); // time limit
        let mut b = Builder::new();
        b.command(2, START_BONUS1, 3, &operands);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 2, 10);
        // A ped killed (event 0) does not match the car-destroyed rule.
        vm.process_bonus_event(&crate::script::BonusEvent {
            event_type: 0,
            ..Default::default()
        });
        assert_eq!(vm.bonuses[0].state, -4, "the exclusive rule cancelled");
    }

    /// `DISPLAY_TIMER` (119) allocates a pager of `30 * seconds` ticks
    /// and stores its id in the timer variable; `CLEAR_TIMERS` (120)
    /// clears that pager and stores 0 back.  The timer variable's slot
    /// starts at the declaration's -1.
    #[test]
    fn display_timer_allocates_and_clear_timers_clears() {
        let mut b = Builder::new();
        // 10: the timer variable (TIMER_DECLARE: slot -1).
        b.command(10, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&10u16.to_le_bytes()); // timer var @0x8
        o.extend_from_slice(&5i16.to_le_bytes()); // seconds @0xA
        b.command(1, DISPLAY_TIMER, 2, &o);
        b.command(2, CLEAR_TIMERS, 3, &10u16.to_le_bytes());
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 1);
        assert_eq!(
            vm.read_counter(10),
            0,
            "the pager id is stored in the timer var"
        );
        let display = vm.pagers_display();
        assert_eq!(display[0].timer, 150, "5 seconds are 150 ticks");
        assert_eq!(display[0].counter, None, "no counter bound");
        // The thread stands at CLEAR_TIMERS: one more tick runs it.
        vm.tick();
        assert_eq!(vm.read_counter(10), 0, "CLEAR_TIMERS stores 0 back");
        assert_eq!(vm.pagers_display()[0].timer, -1, "the pager is cleared");
    }

    /// `CLEAR_TIMERS` on a timer variable that still holds the
    /// declaration's -1 clears nothing (and does not panic).
    #[test]
    fn clear_timers_on_an_unstarted_timer_is_a_no_op() {
        let mut b = Builder::new();
        b.command(10, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        b.command(1, CLEAR_TIMERS, 2, &10u16.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(vm.read_counter(10), 0, "0 is stored back");
        assert!(
            vm.pagers_display()
                .iter()
                .all(|d| d.timer < 0 && d.counter.is_none()),
            "no pager is active"
        );
    }

    /// `ADD_ONSCREEN_COUNTER` (414) prefers the pager whose timer runs,
    /// so timer and counter draw together; `CLEAR_COUNTER` (415) unbinds
    /// only the counter and `CLEAR_CLOCK_ONLY` (416) only the timer.
    #[test]
    fn onscreen_counter_combines_with_the_timer() {
        let build = |tail: &[(u16, Vec<u8>)]| -> ScriptManager {
            let mut b = Builder::new();
            b.command(10, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
            b.command(30, ONSCREEN_COUNTER_DEC, -1, &0xFFFFu32.to_le_bytes());
            b.counter(20, -1); // the script counter
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&10u16.to_le_bytes());
            o.extend_from_slice(&60i16.to_le_bytes()); // 60 seconds
            b.command(1, DISPLAY_TIMER, 2, &o);
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&30u16.to_le_bytes()); // onscreen var @0x8
            o.extend_from_slice(&20u16.to_le_bytes()); // counter var @0xA
            b.command(2, ADD_ONSCREEN_COUNTER, 3, &o);
            let mut next = 3;
            for (opcode, operand) in tail {
                b.command(next, *opcode, (next + 1) as i16, operand);
                next += 1;
            }
            b.command(next, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            vm.write_counter(20, 42);
            vm
        };
        // Combined: the counter joins the timer's pager.
        let mut vm = build(&[]);
        run(&mut vm, 1, 10);
        assert_eq!(vm.read_counter(30), 0, "the onscreen var stores pager 0");
        let display = vm.pagers_display();
        assert!(display[0].timer > 0, "the timer runs");
        assert_eq!(
            display[0].counter,
            Some(42),
            "the counter is bound and live"
        );
        // CLEAR_COUNTER unbinds only the counter.
        let mut vm = build(&[(CLEAR_COUNTER, 30u16.to_le_bytes().to_vec())]);
        run(&mut vm, 1, 10);
        let display = vm.pagers_display();
        assert!(display[0].timer > 0, "the timer stays");
        assert_eq!(display[0].counter, None, "the counter unbinds");
        // CLEAR_CLOCK_ONLY turns only the timer off.
        let mut vm = build(&[(CLEAR_CLOCK_ONLY, 30u16.to_le_bytes().to_vec())]);
        run(&mut vm, 1, 10);
        let display = vm.pagers_display();
        assert_eq!(display[0].timer, -1, "the timer is off");
        assert_eq!(display[0].counter, Some(42), "the counter stays");
    }

    /// `CreateTimer` takes a pager without a counter: a counter-only
    /// pager stays separate from a later timer.
    #[test]
    fn timer_does_not_join_a_counter_only_pager() {
        let mut b = Builder::new();
        b.command(10, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        b.command(30, ONSCREEN_COUNTER_DEC, -1, &0xFFFFu32.to_le_bytes());
        b.counter(20, -1);
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&30u16.to_le_bytes());
        o.extend_from_slice(&20u16.to_le_bytes());
        b.command(1, ADD_ONSCREEN_COUNTER, 2, &o);
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&10u16.to_le_bytes());
        o.extend_from_slice(&5i16.to_le_bytes());
        b.command(2, DISPLAY_TIMER, 3, &o);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        vm.write_counter(20, 7);
        run(&mut vm, 1, 10);
        assert_eq!(vm.read_counter(30), 0, "the counter took pager 0");
        assert_eq!(vm.read_counter(10), 1, "the timer took pager 1");
        let display = vm.pagers_display();
        assert_eq!(display[0].counter, Some(7), "pager 0 shows the counter");
        assert_eq!(display[0].timer, -1, "pager 0 has no timer");
        assert!(display[1].timer > 0, "pager 1 runs the timer");
    }

    /// A timer that expires unbinds the pager's counter too
    /// (`Hud_Pager::Service`), and `ADD_TIME` (433) extends the timer.
    #[test]
    fn pager_timer_expires_and_add_time_extends() {
        let mut b = Builder::new();
        b.command(10, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        b.command(30, ONSCREEN_COUNTER_DEC, -1, &0xFFFFu32.to_le_bytes());
        b.counter(20, -1);
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&10u16.to_le_bytes());
        o.extend_from_slice(&1i16.to_le_bytes()); // 1 second = 30 ticks
        b.command(1, DISPLAY_TIMER, 2, &o);
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&30u16.to_le_bytes());
        o.extend_from_slice(&20u16.to_le_bytes());
        b.command(2, ADD_ONSCREEN_COUNTER, 3, &o);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        vm.write_counter(20, 3);
        run(&mut vm, 1, 10);
        assert_eq!(vm.pagers_display()[0].counter, Some(3), "bound");
        for _ in 0..40 {
            vm.tick();
        }
        let display = vm.pagers_display();
        assert_eq!(display[0].timer, -1, "the timer expired");
        assert_eq!(display[0].counter, None, "the counter unbound with it");
        // ADD_TIME: 5s displayed, +2s added.
        let mut b = Builder::new();
        b.command(10, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&10u16.to_le_bytes());
        o.extend_from_slice(&5i16.to_le_bytes());
        b.command(1, DISPLAY_TIMER, 2, &o);
        let mut o = Vec::with_capacity(12);
        o.extend_from_slice(&10u16.to_le_bytes()); // timer var @0x8
        o.extend_from_slice(&0u16.to_le_bytes()); // unused @0xA
        o.extend_from_slice(&2u32.to_le_bytes()); // seconds @0xC
        b.command(2, ADD_TIME, 3, &o);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 2);
        assert_eq!(
            vm.pagers_display()[0].timer,
            150 - 1 + 60,
            "two seconds added (one tick serviced between)"
        );
    }

    /// The operands of `START_BASIC_KF` (422) at 0x8..0x12.
    fn kf_start_operands(trigger: u16, brief: u16, obj: u16, player: u16, weapon: u16) -> Vec<u8> {
        let mut o = Vec::with_capacity(10);
        for value in [trigger, brief, obj, player, weapon] {
            o.extend_from_slice(&value.to_le_bytes());
        }
        o
    }

    /// `START_BASIC_KF` (422) starts the frenzy: the trigger disarms, the
    /// message and voice play, the skull object is deleted, the brief
    /// shows and the player takes the frenzy weapon.
    #[test]
    fn start_basic_kf_starts_the_frenzy() {
        let mut b = Builder::new();
        b.command(60, 16, -1, &[0u8; 4]); // OBJ_DECSET_3D (the skull)
        b.command(50, 21, -1, &0i32.to_le_bytes()); // the trigger variable
        b.command(1, START_BASIC_KF, 2, &kf_start_operands(50, 1901, 60, 1, 4));
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert!(vm.kill_frenzy_active, "the frenzy is active");
        // The brief is the mission's own (`SetHudBrief`, the script's
        // brief id); "KILL FRENZY!" is the message overlay.
        assert_eq!(vm.take_briefs(), vec![("1901".to_string(), String::new())]);
        assert_eq!(
            vm.take_messages(),
            vec!["kfstart".to_string()],
            "the KILL FRENZY! message"
        );
        assert_eq!(vm.take_voices(), vec![12], "the kill-frenzy voice");
        assert_eq!(
            vm.take_char_commands(),
            vec![CharCommand::SetKFWeapon { var: 1, weapon: 4 }]
        );
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::Delete {
                var: 60,
                kind: CleanupKind::Object,
            }],
            "the skull object is deleted"
        );
    }

    /// While a frenzy runs, `START_BASIC_KF` re-arms its trigger and
    /// returns without starting anything.
    #[test]
    fn start_basic_kf_while_active_rearms_and_returns() {
        let mut b = Builder::new();
        b.command(60, 16, -1, &[0u8; 4]);
        b.command(1, START_BASIC_KF, 2, &kf_start_operands(50, 1901, 60, 1, 4));
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        vm.kill_frenzy_active = true;
        vm.thread_triggers.push(ThreadTrigger {
            cmd: 50,
            start_cmd: 2,
            kind: ThreadTriggerKind::AreaOnFoot {
                char_var: 1,
                x: 0.0,
                y: 0.0,
                half_w: 1.0,
                half_h: 1.0,
            },
            armed: false,
        });
        run(&mut vm, 1, 10);
        assert!(
            vm.thread_triggers[0].armed,
            "the trigger is re-armed for later"
        );
        assert!(vm.take_briefs().is_empty(), "nothing starts");
        assert!(vm.take_char_commands().is_empty());
    }

    /// The operands of `DO_BASIC_KF` (423).
    fn kf_do_operands(
        bonus: u16,
        timer: u16,
        time_limit: i32,
        onscreen: u16,
        counter: u16,
        target: u16,
        player: u16,
        reward_type: u16,
        reward_value: i32,
    ) -> Vec<u8> {
        // Builder operands start at the command's 0x8, so every field
        // offset is relative to that.
        let mut o = vec![0u8; 0x18];
        o[0x0..0x2].copy_from_slice(&bonus.to_le_bytes());
        o[0x2..0x4].copy_from_slice(&timer.to_le_bytes());
        o[0x4..0x8].copy_from_slice(&time_limit.to_le_bytes());
        o[0x8..0xA].copy_from_slice(&onscreen.to_le_bytes());
        o[0xA..0xC].copy_from_slice(&counter.to_le_bytes());
        o[0xC..0xE].copy_from_slice(&target.to_le_bytes());
        o[0xE..0x10].copy_from_slice(&1901u16.to_le_bytes()); // brief (unused)
        o[0x10..0x12].copy_from_slice(&player.to_le_bytes());
        o[0x12..0x14].copy_from_slice(&reward_type.to_le_bytes());
        o[0x14..0x18].copy_from_slice(&reward_value.to_le_bytes());
        o
    }

    /// A `DO_BASIC_KF` (423) frenzy: the first visit creates the pager
    /// timer and binds the countdown counter, later visits show the
    /// kills left, and reaching the target pays the reward, clears the
    /// wanted level and ends the frenzy.
    #[test]
    fn do_basic_kf_passes_and_pays() {
        let mut b = Builder::new();
        b.command(71, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        b.command(72, ONSCREEN_COUNTER_DEC, -1, &0xFFFFu32.to_le_bytes());
        b.counter(73, -1); // the countdown counter
        b.counter(70, -1); // the bonus variable
        b.command(
            1,
            DO_BASIC_KF,
            1,
            &kf_do_operands(70, 71, 60, 72, 73, 2, 1, 1, 500),
        );
        let mut vm = vm_from(b);
        vm.bonuses.push(BonusState::in_progress(
            0,
            bonus_filters::CAR_MODEL_NONE,
            bonus_filters::OCCUPATION_NONE,
            None,
            bonus_filters::ANY_REMAP,
            bonus_filters::DEATH_CAUSE_ANY,
            bonus_filters::CAR_MODEL_NONE,
            -1,
            2,
            2,
            0,
            0,
        ));
        vm.write_counter(70, 0);
        vm.kill_frenzy_active = true;
        run(&mut vm, 1, 3);
        assert_eq!(vm.read_counter(73), 2, "two kills left to go");
        let display = vm.pagers_display()[0];
        assert!(display.timer > 0, "the pager timer runs");
        assert_eq!(display.counter, Some(2), "the pager shows the countdown");
        assert_eq!(vm.read_counter(71), 0, "the timer variable holds pager 0");
        // Two kills pass the bonus.
        for _ in 0..2 {
            vm.process_bonus_event(&crate::script::BonusEvent {
                event_type: 0,
                ..Default::default()
            });
        }
        vm.take_bonus_rewards();
        vm.tick();
        assert_eq!(
            vm.take_messages(),
            vec!["kfpass".to_string()],
            "the frenzy-passed message"
        );
        assert_eq!(vm.take_voices(), vec![19], "the frenzy-passed voice");
        assert_eq!(
            vm.take_char_commands(),
            vec![
                CharCommand::ClearKFWeapon { var: 1 },
                CharCommand::ClearWanted { var: 1 },
                CharCommand::AddScore {
                    var: 1,
                    amount: 500
                },
            ]
        );
        assert!(!vm.kill_frenzy_active, "the frenzy ends");
        let display = vm.pagers_display()[0];
        assert_eq!(display.timer, -1, "the pager is cleared");
        assert_eq!(display.counter, None);
    }

    /// A frenzy whose player dies fails: the weapon is taken back, the
    /// fail message and voice play, and no reward is paid.
    #[test]
    fn do_basic_kf_fails_when_the_player_dies() {
        let mut b = Builder::new();
        b.command(71, TIMER_DECLARE, -1, &0xFFFFu32.to_le_bytes());
        b.command(72, ONSCREEN_COUNTER_DEC, -1, &0xFFFFu32.to_le_bytes());
        b.counter(73, -1);
        b.counter(70, -1);
        b.command(
            1,
            DO_BASIC_KF,
            1,
            &kf_do_operands(70, 71, 60, 72, 73, 5, 1, 3, 1),
        );
        let mut vm = vm_from(b);
        vm.bonuses.push(BonusState::in_progress(
            0,
            bonus_filters::CAR_MODEL_NONE,
            bonus_filters::OCCUPATION_NONE,
            None,
            bonus_filters::ANY_REMAP,
            bonus_filters::DEATH_CAUSE_ANY,
            bonus_filters::CAR_MODEL_NONE,
            -1,
            2,
            5,
            0,
            0,
        ));
        vm.write_counter(70, 0);
        vm.kill_frenzy_active = true;
        let mut corpse = entity(1, EntityKind::Char);
        corpse.dead = true;
        vm.set_entities(vec![corpse]);
        run(&mut vm, 1, 4);
        assert_eq!(
            vm.take_messages(),
            vec!["kffail".to_string()],
            "the frenzy-failed message"
        );
        assert_eq!(vm.take_voices(), vec![18], "the frenzy-fail voice");
        let commands = vm.take_char_commands();
        assert!(
            commands.contains(&CharCommand::ClearKFWeapon { var: 1 }),
            "the frenzy weapon is taken back: {commands:?}"
        );
        assert!(
            !commands
                .iter()
                .any(|c| matches!(c, CharCommand::AddScore { .. })),
            "no reward is paid"
        );
        assert!(!vm.kill_frenzy_active, "the frenzy ends");
    }

    /// `SET_ENTER_STATUS` (400) and `SET_ALL_CONTROLS` (407) queue their
    /// on/off state (the byte at 0xA); `NO_CHARS_OFF_BUS` (370) queues
    /// the bus flag (status 1 on).
    #[test]
    fn player_control_and_bus_commands_queue() {
        let controls = |opcode: u16, state: u8| -> Vec<crate::script::CharCommand> {
            let mut o = Vec::with_capacity(3);
            o.extend_from_slice(&1u16.to_le_bytes()); // player var @0x8
            o.push(state); // new state @0xA
            let mut b = Builder::new();
            b.command(1, opcode, 2, &o);
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            vm.take_char_commands()
        };
        assert_eq!(
            controls(SET_ENTER_STATUS, 0),
            vec![CharCommand::SetEnterVehicles { var: 1, on: false }]
        );
        assert_eq!(
            controls(SET_ENTER_STATUS, 1),
            vec![CharCommand::SetEnterVehicles { var: 1, on: true }]
        );
        assert_eq!(
            controls(SET_ALL_CONTROLS, 0),
            vec![CharCommand::SetAllControls { var: 1, on: false }]
        );
        // NO_CHARS_OFF_BUS rides an entity command.
        let queue_one = |status: u8| -> EntityCommand {
            let mut o = Vec::with_capacity(3);
            o.extend_from_slice(&1u16.to_le_bytes());
            o.push(status);
            let mut b = Builder::new();
            b.command(1, NO_CHARS_OFF_BUS, 2, &o);
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            run(&mut vm, 1, 10);
            let mut commands = vm.take_entity_commands();
            assert_eq!(commands.len(), 1, "exactly one command queued");
            commands.pop().expect("the command")
        };
        assert_eq!(queue_one(1), EntityCommand::NoCharsOffBus { on: true });
        assert_eq!(queue_one(0), EntityCommand::NoCharsOffBus { on: false });
    }

    /// `SETUP_MODEL_CHECK` (299) names the car model (the operand is the
    /// model id); a destruction of that model is then seen by
    /// `MODEL_CHECK` (300) on the next pass and forgotten after it
    /// (`ExecuteScriptThreads` clears the flag at its end).
    #[test]
    fn model_check_sees_the_named_model_destroyed_once() {
        let mut b = Builder::new();
        b.command(1, SETUP_MODEL_CHECK, 2, &12u16.to_le_bytes()); // COPCAR
        b.command(2, MODEL_CHECK, 3, &[]);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        let t = vm.allocate_thread().expect("a thread");
        vm.init_thread(t, 0, 1);
        vm.tick();
        assert_eq!(vm.model_to_check, 12, "the model id is stored");
        vm.note_car_model_destroyed(52);
        assert!(!vm.model_check_destroyed, "another model does not count");
        vm.note_car_model_destroyed(12);
        vm.tick();
        assert_eq!(vm.threads[t].cond_result, 1, "MODEL_CHECK sees it");
        assert!(
            !vm.model_check_destroyed,
            "the flag clears at the end of the pass"
        );
    }

    /// `MAKE_CAR_DUMMY` (100) queues the car variable for conversion.
    #[test]
    fn make_car_dummy_queues_the_car() {
        let mut b = Builder::new();
        b.command(1, MAKE_CAR_DUMMY, 2, &1660u16.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::MakeCarDummy { var: 1660 }]
        );
    }

    /// `PUT_CAR_ON_TRAILER` (316) queues the car and trailer variables.
    #[test]
    fn put_car_on_trailer_queues_both_cars() {
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&1661u16.to_le_bytes()); // car @0x8
        o.extend_from_slice(&1660u16.to_le_bytes()); // trailer @0xA
        let mut b = Builder::new();
        b.command(1, PUT_CAR_ON_TRAILER, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::PutCarOnTrailer {
                car_var: 1661,
                trailer_var: 1660,
            }]
        );
    }

    /// `IS_TRAILER_ATT` (246): the same-variable form reads the
    /// trailer-part facts; the pair form reads the linked partner.
    #[test]
    fn is_trailer_att_reads_the_snapshot() {
        let check = |mut car: ScriptEntity, other: u16| -> i32 {
            car.var = 60;
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&60u16.to_le_bytes()); // car @0x8
            o.extend_from_slice(&other.to_le_bytes()); // trailer @0xA
            let mut b = Builder::new();
            b.command(1, IS_TRAILER_ATT, 2, &o);
            b.command(2, LEVELEND, -1, &[]);
            let mut vm = vm_from(b);
            vm.set_entities(vec![car]);
            let t = vm.allocate_thread().expect("a thread");
            vm.init_thread(t, 0, 1);
            vm.tick();
            vm.threads[t].cond_result
        };
        let mut trailer = entity(60, EntityKind::Car);
        trailer.is_trailer = true;
        assert_eq!(check(trailer, 60), 1, "a trailer car itself");
        let mut cab = entity(60, EntityKind::Car);
        cab.trailer_partner = Some(61);
        assert_eq!(check(cab.clone(), 60), 1, "a cab pulling a trailer");
        assert_eq!(check(cab.clone(), 61), 1, "its trailer is attached");
        assert_eq!(check(cab, 62), 0, "another trailer is not");
        let plain = entity(60, EntityKind::Car);
        assert_eq!(check(plain, 60), 0, "an ordinary car is no trailer part");
    }

    /// `CHECK_BONUS1` (292) reads the bonus rule's state from the counter
    /// and caches passed/failed back into it.
    #[test]
    fn check_bonus_reads_result() {
        let mut b = Builder::new();
        // CHECK_BONUS at index 1: rule index 0 sits at offset 0x8 (the
        // operands).  `read_counter(1)` reads exactly that slot.
        b.command(1, CHECK_BONUS1, 2, &0u32.to_le_bytes());
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        // Pre-seed bonus rule 0 as passed.
        vm.bonuses.push(crate::script::BonusState {
            event_type: 1,
            car_model: crate::script::bonus_filters::CAR_MODEL_NONE,
            occupation: crate::script::bonus_filters::OCCUPATION_NONE,
            gang: None,
            remap: crate::script::bonus_filters::ANY_REMAP,
            death_cause: 0,
            alt_car_model: crate::script::bonus_filters::CAR_MODEL_NONE,
            time_limit: -1,
            start_time: 0,
            check_mode: 0,
            target_count: 5,
            current_count: 5,
            reward: 100,
            state: -3, // passed
        });
        run(&mut vm, 1, 10);
        assert_eq!(vm.read_counter(1), -3, "counter caches passed result");
    }

    /// `SET_CAR_DENSITY` (103) sets a zone's car density via the string
    /// table's zone index.
    #[test]
    fn set_car_density_sets_zone_field() {
        let mut operands = [0u8; 6];
        operands[0..2].copy_from_slice(&1u16.to_le_bytes()); // zone string id 1
        operands[4..6].copy_from_slice(&250i16.to_le_bytes()); // value 250
        let mut b = Builder::new();
        b.command(1, SET_CAR_DENSITY, 2, &operands);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        vm.zones.push(crate::script::VMZone {
            zone_type: crate::script::ZONE_NAVIGATION,
            x: 0,
            y: 0,
            w: 100,
            h: 100,
            name: "testzone".to_string(),
            ..Default::default()
        });
        vm.set_strings(vec![crate::scr::ScrStringEntry {
            str_id: 1,
            zone_idx: 0,
            kind: 17,
            name: "testzone".to_string(),
        }]);
        run(&mut vm, 1, 10);
        assert_eq!(vm.zones[0].car_density, 250, "car density set to 250");
        assert_eq!(vm.zones[0].good_car_ratio, 300, "other fields untouched");
    }

    /// `SET_PED_DENSITY` (107) sets a zone's ped density.
    #[test]
    fn set_ped_density_sets_zone_field() {
        let mut operands = [0u8; 6];
        operands[0..2].copy_from_slice(&1u16.to_le_bytes()); // zone string id 1
        operands[4..6].copy_from_slice(&100i16.to_le_bytes()); // value 100
        let mut b = Builder::new();
        b.command(1, SET_PED_DENSITY, 2, &operands);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        vm.zones.push(crate::script::VMZone {
            zone_type: crate::script::ZONE_NAVIGATION,
            x: 0,
            y: 0,
            w: 100,
            h: 100,
            name: "testzone".to_string(),
            ..Default::default()
        });
        vm.set_strings(vec![crate::scr::ScrStringEntry {
            str_id: 1,
            zone_idx: 0,
            kind: 17,
            name: "testzone".to_string(),
        }]);
        run(&mut vm, 1, 10);
        assert_eq!(vm.zones[0].ped_density, 100, "ped density set to 100");
    }

    /// `ADD_MULTIPLIER` (282) queues AddScoreMultiplier for the renderer.
    #[test]
    fn add_score_multiplier_queues() {
        // SCR_TWO_PARAMS: mUnsigned1 = char var @0x8, amount @0xA.
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&50u16.to_le_bytes()); // player variable @0x8
        o.extend_from_slice(&5i16.to_le_bytes()); // amount @0xA
        let mut b = Builder::new();
        b.command(1, ADD_MULTIPLIER, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_char_commands(),
            vec![CharCommand::AddScoreMultiplier { var: 50, amount: 5 }]
        );
    }

    /// `SET_MODEL_WANTED` (442) sets the wanted car model (`none` for -1).
    #[test]
    fn set_model_wanted_queues() {
        let mut b = Builder::new();
        // model 37 @0xA.
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&50u16.to_le_bytes()); // char variable @0x8
        o.extend_from_slice(&37i16.to_le_bytes()); // model @0xA
        b.command(1, SET_MODEL_WANTED, 2, &o);
        // model -1 clears it @0xA.
        let mut o2 = Vec::with_capacity(4);
        o2.extend_from_slice(&50u16.to_le_bytes());
        o2.extend_from_slice(&(-1i16).to_le_bytes());
        b.command(2, SET_MODEL_WANTED, 3, &o2);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 1);
        assert_eq!(vm.wanted_car_model, Some(37));
        run(&mut vm, 1, 10);
        assert_eq!(vm.wanted_car_model, None);
    }

    /// `SET_NO_COLLIDE` (173) / `CLEAR_NO_COLLIDE` (174) set/clear the
    /// car's no-collision-damage flag.
    #[test]
    fn car_no_collide_queues() {
        let on = vec![60u16.to_le_bytes(), 1u16.to_le_bytes()].concat();
        let off = vec![60u16.to_le_bytes(), 0u16.to_le_bytes()].concat();
        let mut b = Builder::new();
        b.command(1, SET_NO_COLLIDE, 2, &on);
        b.command(2, CLEAR_NO_COLLIDE, 3, &off);
        b.command(3, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![
                EntityCommand::CarNoCollide { var: 60, on: true },
                EntityCommand::CarNoCollide { var: 60, on: false },
            ]
        );
    }

    /// `PED_GRAPHIC` (364) queues SetPedGraphic for the renderer.
    #[test]
    fn ped_graphic_queues() {
        // SCR_SET_CHAR_GRAPHIC_TYPE: mVarname@0x8, mRemap@0xA, mGraphicType@0xC.
        let mut o = Vec::with_capacity(8);
        o.extend_from_slice(&60u16.to_le_bytes()); // char variable @0x8
        o.extend_from_slice(&7i16.to_le_bytes()); // remap @0xA
        o.extend_from_slice(&158u16.to_le_bytes()); // graphic type @0xC
        let mut b = Builder::new();
        b.command(1, PED_GRAPHIC, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_char_commands(),
            vec![CharCommand::SetPedGraphic {
                var: 60,
                graphic: 158,
                remap: 7,
            }]
        );
    }

    /// `CHANGE_CAR_LOCK` (278) queues the lock type for the renderer.
    #[test]
    fn change_car_lock_queues() {
        let mut o = Vec::with_capacity(4);
        o.extend_from_slice(&60u16.to_le_bytes()); // car variable @0x8
        o.extend_from_slice(&1i16.to_le_bytes()); // lock_type 1 (locked) @0xA
        let mut b = Builder::new();
        b.command(1, CHANGE_CAR_LOCK, 2, &o);
        b.command(2, LEVELEND, -1, &[]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_entity_commands(),
            vec![EntityCommand::ChangeCarLock {
                var: 60,
                lock_type: 1
            }]
        );
    }

    /// `CHECK_SCORE` (194) is true when the player's synced score is
    /// strictly over the command's target.
    #[test]
    fn check_score_compares_the_player_score() {
        let mut o = Vec::with_capacity(8);
        o.extend_from_slice(&50u16.to_le_bytes()); // char variable (ignored)
        o.extend_from_slice(&0u16.to_le_bytes());
        o.extend_from_slice(&100i32.to_le_bytes()); // target
        let mut b = Builder::new();
        b.command(1, CHECK_SCORE, 2, &o);
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 111, 5); // false marker
        b.set_counter(4, 101, 222, 5); // true marker
        b.command(5, LEVELEND, -1, &[]);
        b.counter(100, -1);
        b.counter(101, -1);
        let (base_pointers, script_data) = b.build();
        let run_with = |score: i32| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            vm.set_player_score(score);
            run(&mut vm, 1, 10);
            (vm.read_counter(100), vm.read_counter(101))
        };
        assert_eq!(run_with(150), (0, 222), "150 is over 100");
        assert_eq!(run_with(50), (111, 0), "50 is not over 100");
        assert_eq!(run_with(100), (111, 0), "100 is not over 100 (strict)");
    }

    /// The zone and on-screen checks read the map context the game
    /// syncs: the zones (`IS_CHAR_IN_GANG`, `IS_CHAR_IN_ZONE`) and the
    /// view rectangle (`IS_ITEM_ONSCREEN`).
    #[test]
    fn the_zone_and_onscreen_checks_read_the_map_context() {
        let operands = |a: u16, b: u16| {
            let mut o = Vec::with_capacity(4);
            o.extend_from_slice(&a.to_le_bytes());
            o.extend_from_slice(&b.to_le_bytes());
            o
        };
        let mut b = Builder::new();
        // 1: IS_CHAR_IN_GANG (char 50, gang string 1).
        b.command(1, IS_CHAR_IN_GANG, 2, &operands(50, 1));
        b.if_jump(2, 1, 4, 3);
        b.set_counter(3, 100, 1, 5); // gang false marker
        b.set_counter(4, 101, 1, 5); // gang true marker
                                     // 5: IS_CHAR_IN_ZONE (char 50, zone string 2).
        b.command(5, IS_CHAR_IN_ZONE, 6, &operands(50, 2));
        b.if_jump(6, 1, 8, 7);
        b.set_counter(7, 102, 1, 9); // zone false marker
        b.set_counter(8, 103, 1, 9); // zone true marker
                                     // 9: IS_ITEM_ONSCREEN (char 50).
        b.command(9, IS_ITEM_ONSCREEN, 10, &50u16.to_le_bytes());
        b.if_jump(10, 1, 12, 11);
        b.set_counter(11, 104, 1, 13); // onscreen false marker
        b.set_counter(12, 105, 1, 13); // onscreen true marker
        b.command(13, LEVELEND, -1, &[]);
        for m in 100..=105 {
            b.counter(m, -1);
        }
        let (base_pointers, script_data) = b.build();

        let run_case = |cx: f32, cy: f32| {
            let mut vm = ScriptManager::new(base_pointers.clone(), script_data.clone());
            vm.set_strings(vec![
                ScrStringEntry {
                    str_id: 1,
                    zone_idx: 0,
                    kind: 17,
                    name: "yakuzagang".to_string(),
                },
                ScrStringEntry {
                    str_id: 2,
                    zone_idx: 0,
                    kind: 10,
                    name: "downtown".to_string(),
                },
            ]);
            vm.set_map_zones(vec![
                VMZone {
                    zone_type: 14,
                    x: 10,
                    y: 10,
                    w: 4,
                    h: 4,
                    name: "yakuzagang".to_string(),
                    ..Default::default()
                },
                VMZone {
                    zone_type: 1,
                    x: 0,
                    y: 0,
                    w: 20,
                    h: 20,
                    name: "downtown".to_string(),
                    ..Default::default()
                },
            ]);
            vm.set_view_bounds((0.0, 0.0, 20.0, 20.0));
            let mut ped = entity(50, EntityKind::Char);
            ped.x = cx;
            ped.y = cy;
            vm.set_entities(vec![ped]);
            run(&mut vm, 1, 40);
            (
                vm.read_counter(100),
                vm.read_counter(101),
                vm.read_counter(102),
                vm.read_counter(103),
                vm.read_counter(104),
                vm.read_counter(105),
            )
        };
        // Inside the gang and navigation zones, on screen: all true.
        assert_eq!(run_case(11.0, 11.0), (0, 1, 0, 1, 0, 1));
        // Outside the zones and off screen: all false.
        assert_eq!(run_case(50.0, 50.0), (1, 0, 1, 0, 1, 0));
    }

    /// `ARROW_COLOUR` (115) allocates lazily and sets the colour;
    /// `REMOVE_ARROW` (116) clears the targets only.
    #[test]
    fn arrow_colour_and_remove_arrow() {
        let mut b = Builder::new();
        let mut colour_operands = Vec::with_capacity(4);
        colour_operands.extend_from_slice(&70u16.to_le_bytes());
        colour_operands.extend_from_slice(&3u16.to_le_bytes());
        b.command(1, 115, 2, &colour_operands);
        b.command(2, 116, 3, &70u16.to_le_bytes());
        b.command(3, LEVELEND, -1, &[]);
        b.command(70, 23, -1, &[0u8; 4]);
        let mut vm = vm_from(b);
        run(&mut vm, 1, 10);
        assert_eq!(
            vm.take_arrow_commands(),
            vec![
                ArrowCommand::Ensure(70),
                ArrowCommand::Colour { var: 70, colour: 3 },
                ArrowCommand::Remove(70),
            ]
        );
    }
}
