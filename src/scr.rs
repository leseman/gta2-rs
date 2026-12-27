//! The GTA2 level script (`.scr`).
//!
//! A script file holds the level's declarations (the objects, the cars, the
//! characters, the missions) and the mission logic.  The layout is the one
//! of `ScriptManager::Load_512330`:
//!
//! ```text
//! u16 base_pointers[6000];   // the offsets of the commands in the script data
//! u8  script_data[65536];
//! u16 string_table_size;
//! u8  strings[5118];
//! ```
//!
//! Every command starts with the eight byte header of `SCR_CMD_HEADER`
//! (`s16 cmd_this, u16 type, s16 cmd_next, s16 return_value`); the payload
//! behind it depends on the opcode.  The declarations sit at the base
//! pointers, so walking those pointers finds them - the engine does the
//! same when it runs the level start.
//!
//! The opcodes are the `SCRCMD` enum of `ScriptManager.hpp`.

/// The number of base pointers in a script file.
const BASE_POINTERS: usize = 6000;
/// The offset of the script data in the file.
const SCRIPT_DATA_OFFSET: usize = BASE_POINTERS * 2;
/// The length of the script data.
const SCRIPT_DATA_LEN: usize = 65536;
/// The length of the string table.
const STRING_TABLE_LEN: usize = 5118;

/// `SCRCMD_PLAYER_PED` - the player's spawn.
pub const SCRCMD_PLAYER_PED: u16 = 5;
/// `SCRCMD_OBJ_DECSET_3D` - an object placed in the level.
pub const SCRCMD_OBJ_DECSET_3D: u16 = 16;
/// `SCRCMD_OBJ_DECSET_3D_INT` - an object with an extra integer.
pub const SCRCMD_OBJ_DECSET_3D_INT: u16 = 18;
/// `SCRCMD_OBJ_DECSET_3D_STR` - an object with an extra string.
pub const SCRCMD_OBJ_DECSET_3D_STR: u16 = 20;
/// `SCRCMD_SET_AMBIENT` - the ambient light level.
pub const SCRCMD_SET_AMBIENT: u16 = 226;
/// `SCRCMD_SET_SHADING_LEV` - the face shading level.
pub const SCRCMD_SET_SHADING_LEV: u16 = 373;
/// `SCRCMD_PARKED_CAR_DECSET_3D` - a parked car placed in the level.
pub const SCRCMD_PARKED_CAR_DECSET_2D: u16 = 425;
/// `SCRCMD_PARKED_CAR_DECSET_3D` - a parked car placed in the level.
pub const SCRCMD_PARKED_CAR_DECSET_3D: u16 = 426;
/// `SCRCMD_PARKED_CAR_DECSET_2D_STR` - a parked car with a string name.
pub const SCRCMD_PARKED_CAR_DECSET_2D_STR: u16 = 427;
/// `SCRCMD_PARKED_CAR_DECSET_3D_STR` - a parked car with a string name.
pub const SCRCMD_PARKED_CAR_DECSET_3D_STR: u16 = 428;
/// `SCRCMD_GIVE_CAR_ALARM` - the car of the command gets an alarm.
///
/// `ScriptManager.hpp:347`: the opcode is 310.  The command names the car
/// by the index of its declaration in the table of the base pointers.
pub const SCRCMD_GIVE_CAR_ALARM: u16 = 310;
/// `SCRCMD_LEVELSTART` - the level start block starts.
///
/// `ScriptManager.hpp:59`.  The engine runs the commands of the block when
/// the level starts (`ScriptThread::Handle_LEVELSTART_5069C0`).
pub const SCRCMD_LEVELSTART: u16 = 59;
/// `SCRCMD_LEVELEND` - the level start block ends.
pub const SCRCMD_LEVELEND: u16 = 60;
/// `SCRCMD_SOUND` - a sound object is declared without being created.
///
/// `ScriptManager.hpp:363`: the opcode is 326.
pub const SCRCMD_SOUND: u16 = 326;
/// `SCRCMD_SOUND_DECSET` - a sound object is declared and created.
///
/// `ScriptManager.hpp:364`: the opcode is 327.  `SOUND name = (X, Y, Z)
/// type playtype` compiles to it, and the engine creates the object for the
/// level while it reads the declarations (`ScriptThread::ExecOpCode`).
pub const SCRCMD_SOUND_DECSET: u16 = 327;
/// `SCRCMD_CREATE_SOUND` - a sound object is created while the script runs.
///
/// `ScriptManager.hpp:365`: the opcode is 328.  `name = CREATE_SOUND (...)`
/// compiles to it, and the engine creates the object when the thread of the
/// script reaches the command (`ScriptThread::Handle_CREATE_SOUND_50ED80`).
pub const SCRCMD_CREATE_SOUND: u16 = 328;
/// `SCRCMD_MAP_ZONE_SET` - the info of a zone of the map is set.
///
/// `ScriptManager.hpp:138`: the opcode is 102.  The command names the zone
/// by the index of its name in the table of the strings (`mCmdThis` is that
/// index), and `ScriptThread::Handle_MAP_ZONE_SET_504150` writes the values
/// into the record of the zone (`Map_0x370::SetZoneInfo_4DF0F0`).  A value of
/// -1 leaves the record alone.
pub const SCRCMD_MAP_ZONE_SET: u16 = 102;
/// `SCRCMD_SET_GANG_INFO1` / `SCRCMD_SET_GANG_INFO2` - a gang of the level.
///
/// `ScriptManager.hpp:259` and `:359`: the opcodes are 223 and 322.  The two
/// commands are the same command (a level script may give a gang its info
/// twice - the missions of `ste.scr` do).
/// `ScriptThread::ApplyGangInfo_504830` fills in the remap, the weapons, the
/// car and the arrow colour of the gang the command names.
pub const SCRCMD_SET_GANG_INFO1: u16 = 223;
/// `SCRCMD_SET_GANG_INFO2` - the same command as [`SCRCMD_SET_GANG_INFO1`].
pub const SCRCMD_SET_GANG_INFO2: u16 = 322;
/// `SCRCMD_SET_GANG_RESPECT` - how the gangs gain respect for a kill of a
/// member of another gang.
///
/// `ScriptManager.hpp:261`: the opcode is 224.  The handler
/// (`ScriptThread::SCRCMD_SET_GANG_KILL_REACTION_50AC20`) stores the value
/// in the kill reactions of one gang, indexed by the other
/// (`Gang::SetGangKillReaction_4BEF50`), and marks both gangs as affected
/// by kills (`Gang::SetKillAffectsRespect`).
pub const SCRCMD_SET_GANG_RESPECT: u16 = 224;
/// `SCRCMD_SET_STATION` - the wagons of the train of a station.
///
/// `ScriptManager.hpp:322`: the opcode is 285.  `ScriptThread::
/// SCRCMD_SET_STATION_EMPTY_STATION_505030` reads the payload
/// (`SCR_SET_STATION`, `ScriptThread.hpp:265`): the platform zone by the
/// index of its string, then the numbers of the passenger coaches, the
/// freight wagons and the boxcars of the train.
pub const SCRCMD_SET_STATION: u16 = 285;
/// `SCRCMD_SET_EMPTY_STATION` - the same command as [`SCRCMD_SET_STATION`].
///
/// `ScriptManager.hpp:323`: the opcode is 286.  The engine handles both
/// opcodes with the one handler.
pub const SCRCMD_SET_EMPTY_STATION: u16 = 286;
/// `SCRCMD_CONVEYOR_DECSET1` / `SCRCMD_CONVEYOR_DECSET2` - a conveyor belt.
///
/// `ScriptManager.hpp:62` and `:63`: the opcodes are 26 and 27.  The two
/// commands are the same command; `ScriptThread::
/// SCRCMD_CONVEYOR_DECSET1_2_5043A0` turns the rectangle of the command into
/// a touch point of the model `objects::conveyor_139` and gives it the
/// speed of the belt.
pub const SCRCMD_CONVEYOR_DECSET1: u16 = 26;
pub const SCRCMD_CONVEYOR_DECSET2: u16 = 27;
/// `SCRCMD_GENERATOR_DECSET1` to `SCRCMD_GENERATOR_DECSET4` - a generator.
///
/// `ScriptManager.hpp:65` to `:68`: the opcodes are 29 to 32.  The four
/// commands are the same command; `ScriptThread::SCRCMD_GENERATOR_DECSET_
/// 504420` creates the generator at the position of the command with the
/// object model, the delay range and the ammo of it.
pub const SCRCMD_GENERATOR_DECSET1: u16 = 29;
pub const SCRCMD_GENERATOR_DECSET2: u16 = 30;
pub const SCRCMD_GENERATOR_DECSET3: u16 = 31;
pub const SCRCMD_GENERATOR_DECSET4: u16 = 32;
/// `SCRCMD_CRANE_BASIC_DEC` - a crane with two targets.
///
/// `ScriptManager.hpp:73`: the opcode is 37.  `ScriptThread::
/// SCRCMD_CRANE_5041C0` creates the crane at the position of the command and
/// gives it the first target (`mTargetPos`, `mTargetRotation`) and the second
/// target (`mSecondPos`, `mSecondRotation`).  No level script of the game
/// uses it - the cranes of the levels are pairs of [`SCRCMD_CRANE_TARGET_DEC`]
/// - but the engine handles it.
pub const SCRCMD_CRANE_BASIC_DEC: u16 = 37;
/// `SCRCMD_CRANE_TARGET_DEC` - a crane with one target.
///
/// `ScriptManager.hpp:74`: the opcode is 38.  `ScriptThread::
/// SCRCMD_CRANE_5041C0` creates the crane at the position of the command;
/// `mHomeCranetype` picks the target: 0 gives it as the first target (the
/// crane picks up any car, `Crane::SetTarget1`), 1 as the second target (the
/// crane picks up the cars with a crushed engine, `Crane::SetTarget2`).  The
/// `mHomecrane` of the second declaration names the first one: the two cranes
/// of a pair stand near each other and hand their cargo over
/// (`Crane::SetHomeCrane`).
pub const SCRCMD_CRANE_TARGET_DEC: u16 = 38;
/// `SCRCMD_CRANE2TARGET_DEC` - a crane without a target.
///
/// `ScriptManager.hpp:75`: the opcode is 39.  `ScriptThread::
/// SCRCMD_CRANE_5041C0` creates the crane but reads neither of its target
/// fields - the two `if`s of the handler test the opcodes 38 and 37 only -
/// so the crane stands still: it never picks a car up.  The level scripts
/// place them as the scenery of a construction site; their target fields
/// hold junk (the targets of `ste.scr` name positions off the map).
pub const SCRCMD_CRANE2TARGET_DEC: u16 = 39;
/// `SCRCMD_CRUSHER_BASIC` - a crusher.
///
/// `ScriptManager.hpp:76`: the opcode is 40.  `ScriptThread::
/// Handle_CRUSHER_BASIC_5045A0` creates the crusher at the position of the
/// command (`CrusherPool::CreateCrusher_488820`): the invisible central spot
/// (`objects::crusher_central_spot_143`, its param the index of the crusher)
/// touches a car to crush it, under the first target of the crane beside it.
pub const SCRCMD_CRUSHER_BASIC: u16 = 40;
/// `SCRCMD_DESTRUCTOR_DECSET1` / `SCRCMD_DESTRUCTOR_DECSET2` - a destructor.
///
/// `ScriptManager.hpp:70` and `:71`: the opcodes are 34 and 35.  The two
/// commands are the same command; `ScriptThread::
/// SCRCMD_DESTRUCTOR_DECSET_504530` turns the rectangle of the command into
/// a touch point of the model `objects::destructor_141` at the ends of the
/// conveyor belts: a car without a driver that touches it despawns
/// (`Car::OnObjectTouched`, reG2 `Source/Car.cpp:3985`: `DespawnSoon`).
pub const SCRCMD_DESTRUCTOR_DECSET1: u16 = 34;
pub const SCRCMD_DESTRUCTOR_DECSET2: u16 = 35;
/// `SCRCMD_DECLARE_CARLIST` - the car list of the crane power-ups.
///
/// `ScriptManager.hpp:390`: the opcode is 353.  `ScriptThread::
/// Handle_DECLARE_CARLIST_505750` points the car list of the script manager
/// at the payload of the command: nineteen car models.  When a car touches an
/// armed crane power-up trigger, the generator takes the type of the power-up
/// from the place of the car model in this list
/// (`ScriptManager::SetGeneratorTypeForCar_511A70`).
pub const SCRCMD_DECLARE_CARLIST: u16 = 353;
/// `SCRCMD_DO_CRANE_POWERUP` - the power-up of a crane.
///
/// `ScriptManager.hpp:477`: the opcode is 439.  `ScriptThread::
/// Handle_DO_CRANE_POWERUP_5060D0` gives the crane the index of this command;
/// when the crane releases a car it arms the trigger of the generator at the
/// position of the command (`ScriptManager::AddCranePowerupTrigger_511B10`).
/// The command runs in the level start chain, right before `LEVELSTART`.
pub const SCRCMD_DO_CRANE_POWERUP: u16 = 439;
/// `SCRCMD_ENABLE_CRANE` - the crane of the command starts working.
///
/// `ScriptManager.hpp:285`: the opcode is 248.  `ScriptThread::
/// SCRCMD_ENABLE_DISABLE_CRANE_50C230` clears the disabled flag of the crane
/// the command names by the index of its declaration.  The level start chain
/// of `bil.scr` enables the crane of the opcode 39 at (13.5, 211.5).
pub const SCRCMD_ENABLE_CRANE: u16 = 248;
/// `SCRCMD_DISABLE_CRANE` - the crane of the command stands still.
///
/// `ScriptManager.hpp:286`: the opcode is 249.  The handler is
/// [`SCRCMD_ENABLE_CRANE`]'s with the other flag.  The level start chains of
/// `ste.scr` (the crane at (197.5, 245.5), used by the missions only) and of
/// `bil.scr` (the crane at (135.5, 5.5)) disable their crane before the
/// level starts.
pub const SCRCMD_DISABLE_CRANE: u16 = 249;

/// The eight byte header every script command starts with
/// (`SCR_CMD_HEADER`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrHeader {
    /// The index of the command in the script.
    pub cmd_this: i16,
    /// The opcode.
    pub kind: u16,
    /// The offset of the next command, relative to this one.
    pub cmd_next: i16,
    /// The return value slot.
    pub return_value: i16,
}

/// One command of a script file.
#[derive(Debug, Clone, Copy)]
pub struct ScrCommand<'a> {
    /// The index of the base pointer the command was found at.
    pub index: usize,
    /// The offset of the command in the script data.
    pub offset: usize,
    /// The command's header.
    pub header: ScrHeader,
    /// The command's bytes, starting at the header.
    pub bytes: &'a [u8],
}

impl<'a> ScrCommand<'a> {
    /// The opcode of the command.
    pub fn kind(&self) -> u16 {
        self.header.kind
    }

    /// Read a `Fix16` (16.14 fixed point) at `offset` in the command.
    fn fix16(&self, offset: usize) -> Option<f32> {
        let b = self.bytes.get(offset..offset + 4)?;
        let raw = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        Some(raw as f32 / 16384.0)
    }

    /// Read a `u16` at `offset` in the command.
    fn u16_at(&self, offset: usize) -> Option<u16> {
        let b = self.bytes.get(offset..offset + 2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    /// Read an `i16` at `offset` in the command.
    fn i16_at(&self, offset: usize) -> Option<i16> {
        let b = self.bytes.get(offset..offset + 2)?;
        Some(i16::from_le_bytes([b[0], b[1]]))
    }

    /// Read an `i8` at `offset` in the command.
    fn i8_at(&self, offset: usize) -> Option<i8> {
        let b = self.bytes.get(offset)?;
        Some(*b as i8)
    }

    /// The object this command places (`SCR_OBJ_DATA`).
    ///
    /// `SCRCMD_OBJ_DECSET_3D` and its `INT`/`STR` variants all start with
    /// the same data: the position (`Fix16`, 16.14 fixed point), the object
    /// model, the rotation in degrees and the parameter (the shop type of a
    /// shop, the item parameter of a pickup).  `ScriptThread::
    /// SCRCMD_OBJ_DECSET_5038D0` reads them.
    pub fn object(&self) -> Option<ScrObject> {
        match self.kind() {
            SCRCMD_OBJ_DECSET_3D | SCRCMD_OBJ_DECSET_3D_INT | SCRCMD_OBJ_DECSET_3D_STR => {}
            _ => return None,
        }
        Some(ScrObject {
            model: self.u16_at(0x18)?,
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
            z: self.fix16(0x14)?,
            rotation_deg: self.u16_at(0x1A)? as f32,
            param: *self.bytes.get(0x1C)?,
        })
    }

    /// The parked car this command places (`SCR_CAR_DATA_DEC`).
    ///
    /// `SCRCMD_PARKED_CAR_DECSET_3D` and its `2D`/`STR` variants all start
    /// with the same data: the position (`Fix16`, 16.14 fixed point), the
    /// car model, the rotation in degrees and the remap palette.
    /// `ScriptThread::SCRCMD_PARKED_CAR_DECSET_503F80` reads them.
    ///
    /// The rotation field holds degrees: the engine turns it into an `Ang16`
    /// with `rotation.ConvertAndMultiply(&kDegreesToAng16_6F8044, &rot)`,
    /// and `kDegreesToAng16_6F8044` is `Ang16(0x4)` - four `Ang16` units per
    /// degree.
    pub fn car(&self) -> Option<ScrCar> {
        match self.kind() {
            SCRCMD_PARKED_CAR_DECSET_2D
            | SCRCMD_PARKED_CAR_DECSET_3D
            | SCRCMD_PARKED_CAR_DECSET_2D_STR
            | SCRCMD_PARKED_CAR_DECSET_3D_STR => {}
            _ => return None,
        }
        Some(ScrCar {
            model: self.u16_at(0x1C)?,
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
            z: self.fix16(0x14)?,
            rotation_deg: self.u16_at(0x18)? as f32,
            remap: *self.bytes.get(0x1A)?,
            // `mTrailerId`: -1 = no trailer, -2 = mini car, otherwise the
            // model of the trailer.
            trailer_id: self.i16_at(0x1E)?,
            // The alarm of the car is given by another command
            // (`GIVE_CAR_ALARM`); `ScrFile::cars` marks the cars that have
            // one.
            alarm: false,
        })
    }

    /// The sound object this command places (`SCR_SOUND_DECSET`).
    ///
    /// `SCRCMD_SOUND_DECSET` and `SCRCMD_CREATE_SOUND` have the same layout:
    /// the position (`Fix16`, 16.14 fixed point) at 0x0C, the sound type at
    /// 0x18 and the play type at 0x19 (`ScriptThread::Handle_SOUND_DECSET`
    /// reads them).  `SCRCMD_SOUND` declares the name only and has no data.
    pub fn sound(&self) -> Option<ScrSound> {
        match self.kind() {
            SCRCMD_SOUND_DECSET | SCRCMD_CREATE_SOUND => {}
            _ => return None,
        }
        Some(ScrSound {
            kind: *self.bytes.get(0x18)?,
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
            z: self.fix16(0x14)?,
            // `mPlayType`: 0 = PLAY_FOREVER (`objects::
            // sound_object_type_1_278`), 1 = PLAY_INSTANT
            // (`objects::sound_object_type_2_279`).
            instant: *self.bytes.get(0x19)? != 0,
        })
    }

    /// The info of a zone of the map this command sets (`SCR_MAP_ZONE_SET`).
    ///
    /// The command holds eleven `s16` values from 0x08, and the name of the
    /// zone is the index of the string that `mCmdThis` holds.
    pub fn zone_set(&self) -> Option<ScrZoneSet> {
        if self.kind() != SCRCMD_MAP_ZONE_SET {
            return None;
        }
        let mut values = [0i16; ZONE_INFO_VALUES];
        for (index, value) in values.iter_mut().enumerate() {
            *value = self.i16_at(0x08 + index * 2)?;
        }
        Some(ScrZoneSet {
            // `SCR_MAP_ZONE_SET` has no name field of its own: the name of
            // the zone is the index of the string that `mCmdThis` holds
            // (`Handle_MAP_ZONE_SET` reads it with `FindStringById`).
            name: self.header.cmd_this,
            values,
        })
    }

    /// The info of a gang this command sets (`SCR_SET_GANG_INFO`).
    pub fn gang_info(&self) -> Option<ScrGangInfo> {
        match self.kind() {
            SCRCMD_SET_GANG_INFO1 | SCRCMD_SET_GANG_INFO2 => {}
            _ => return None,
        }
        Some(ScrGangInfo {
            // `SCR_SET_GANG_INFO::mGangname`: the index of the string with
            // the name of the gang.
            name: self.u16_at(0x08)?,
            // `mRemap`: the remap of the members of the gang.
            remap: self.i8_at(0x0A)? as u8,
            // `mWeapon1..3`: the weapons of the gang.
            weapons: [
                *self.bytes.get(0x0B)?,
                *self.bytes.get(0x0C)?,
                *self.bytes.get(0x0D)?,
            ],
            // `mArrowId`: the colour of the gang on the map and the HUD.
            arrow_colour: *self.bytes.get(0x0E)?,
            // `mKillRespectChange`: the respect a kill of a member gives.
            kill_respect: self.i8_at(0x0F)?,
            // `mCarModel` and `mCarRemap`: the car of the gang and its
            // remap (255 is the car's own palette).
            car_model: self.u16_at(0x1C)?,
            car_remap: self.i16_at(0x1E)?,
        })
    }

    /// The kill reaction this command sets (`SET_GANG_RESPECT`).
    pub fn gang_kill_reaction(&self) -> Option<ScrGangKillReaction> {
        match self.kind() {
            SCRCMD_SET_GANG_RESPECT => {}
            _ => return None,
        }
        Some(ScrGangKillReaction {
            // `mIndex`: the gang whose kill reactions are set.
            victim: self.u16_at(0x08)?,
            // `mUnsigned2`: the respect gained per kill.
            value: self.i8_at(0x0A)?,
            // `mUnsigned3`: the gang that gains the respect.
            gainer: self.u16_at(0x0C)?,
        })
    }

    /// The wagons of the train of a station this command sets
    /// (`SCR_SET_STATION`).
    ///
    /// `ScriptThread::SCRCMD_SET_STATION_EMPTY_STATION_505030` fills the
    /// wagon array of the station (`TrainStation::mTrainWagons`): the
    /// passenger coaches first (code 1), then the freight wagons (2), then
    /// the boxcars (3), and writes the sum of the three numbers into
    /// `mWagonsNumber`.  A station whose number is zero spawns no train.
    pub fn train_station(&self) -> Option<ScrTrainStation> {
        match self.kind() {
            SCRCMD_SET_STATION | SCRCMD_SET_EMPTY_STATION => {}
            _ => return None,
        }
        // `SCR_SET_STATION::mPlatform`: the index of the string with the
        // name of the platform zone of the station.
        let platform = self.u16_at(0x08)? as i16;
        let passenger = *self.bytes.get(0x0A)? as usize;
        let freight = *self.bytes.get(0x0B)? as usize;
        let boxcar = *self.bytes.get(0x0C)? as usize;
        let mut wagons = [0u8; TRAIN_WAGON_SLOTS];
        for (index, wagon) in wagons.iter_mut().enumerate() {
            *wagon = if index < passenger {
                1
            } else if index < passenger + freight {
                2
            } else if index < passenger + freight + boxcar {
                3
            } else {
                0
            };
        }
        Some(ScrTrainStation {
            platform,
            wagons,
            // The sum of the three numbers, clamped to the slots of the
            // station: the engine writes the sum unclamped into a byte,
            // but a script that asks for more wagons than the station has
            // slots would run off the end of its array.
            wagon_count: (passenger + freight + boxcar).min(TRAIN_WAGON_SLOTS) as u8,
        })
    }

    /// The crane this command declares (`SCR_CRANE_TARGET_DEC` and its
    /// siblings).
    ///
    /// The layout is the one of `ScriptThread.hpp:283` (`SCR_CRANE_TARGET_DEC`
    /// and `SCR_CRANE_BASIC_DEC` share it): the crane slot at 0x08 (the engine
    /// fills it), the partner declaration at 0x0C, the position at 0x10, the
    /// home rotation at 0x18, the target kind at 0x1A, the target at 0x1C and
    /// 0x24; the basic declaration adds the second target at 0x26 and 0x28.
    /// The `CRANE2TARGET_DEC` of the opcode 39 has the same layout, but the
    /// engine never reads its target fields.
    pub fn crane(&self) -> Option<ScrCrane> {
        match self.kind() {
            SCRCMD_CRANE_BASIC_DEC | SCRCMD_CRANE_TARGET_DEC | SCRCMD_CRANE2TARGET_DEC => {}
            _ => return None,
        }
        let kind = self.kind();
        // `mHomecrane` is the `u32` at 0x0C of the engine; the base pointer
        // indices of the scripts fit in its low half.
        let home_crane = self.u16_at(0x0C)?;
        let target = if kind == SCRCMD_CRANE2TARGET_DEC {
            // The handler of the engine reads the target fields of the
            // opcode 39 not: the crane stays without a target.
            None
        } else {
            Some(ScrCraneTarget {
                x: self.fix16(0x1C)?,
                y: self.fix16(0x20)?,
                rotation_deg: self.u16_at(0x24)? as f32,
                second: self.u16_at(0x1A)? == 1,
            })
        };
        let second = if kind == SCRCMD_CRANE_BASIC_DEC {
            Some(ScrCraneTarget {
                x: self.fix16(0x28)?,
                y: self.fix16(0x2C)?,
                rotation_deg: self.u16_at(0x26)? as f32,
                second: true,
            })
        } else {
            None
        };
        Some(ScrCrane {
            kind,
            index: self.index,
            x: self.fix16(0x10)?,
            y: self.fix16(0x14)?,
            home_rotation_deg: self.u16_at(0x18)? as f32,
            // The engine walks the base pointers from 1 (`ExecOpCode_5061C0`),
            // so the partner 0 names no declaration.
            home_crane: (home_crane != 0).then_some(home_crane as usize),
            target,
            second,
        })
    }

    /// The crusher this command places (`SCR_CRUSHER_BASIC`,
    /// `ScriptThread.hpp:438`): the position at 0x0C.
    pub fn crusher(&self) -> Option<ScrCrusher> {
        if self.kind() != SCRCMD_CRUSHER_BASIC {
            return None;
        }
        Some(ScrCrusher {
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
        })
    }

    /// The switch of a crane this command throws (`ENABLE_CRANE` /
    /// `DISABLE_CRANE`): the index of the base pointer of the declaration of
    /// the crane at 0x08 and whether the crane works.
    pub fn crane_switch(&self) -> Option<(usize, bool)> {
        let crane = self.u16_at(0x08)? as usize;
        match self.kind() {
            SCRCMD_ENABLE_CRANE => Some((crane, true)),
            SCRCMD_DISABLE_CRANE => Some((crane, false)),
            _ => None,
        }
    }

    /// The car list of the crane power-ups (`SCR_TWO_PARAMS` of the opcode
    /// 353): the nineteen car models at 0x08.
    pub fn car_list(&self) -> Option<[u8; 19]> {
        if self.kind() != SCRCMD_DECLARE_CARLIST {
            return None;
        }
        let mut models = [0u8; 19];
        for (index, model) in models.iter_mut().enumerate() {
            *model = *self.bytes.get(0x08 + index)?;
        }
        Some(models)
    }

    /// The power-up of a crane (`SCR_DECLARE_CRANE_POWERUP`): the crane by
    /// its base pointer at 0x08, the generator by its base pointer at 0x0A
    /// and the position of the trigger as three bytes at 0x0C.
    pub fn crane_powerup(&self) -> Option<ScrCranePowerup> {
        if self.kind() != SCRCMD_DO_CRANE_POWERUP {
            return None;
        }
        Some(ScrCranePowerup {
            crane: self.u16_at(0x08)? as usize,
            generator: self.u16_at(0x0A)? as usize,
            x: *self.bytes.get(0x0C)? as f32,
            y: *self.bytes.get(0x0D)? as f32,
            z: *self.bytes.get(0x0E)? as f32,
        })
    }

    /// The conveyor belt this command places (`SCR_CONVEYOR`,
    /// `ScriptThread.hpp:422`).
    ///
    /// The position of the rectangle sits at 0x0C, its size at 0x18 and the
    /// speed of the belt as two signed bytes at 0x20 - the comment of the
    /// engine that puts the speed at 0x18 contradicts the rectangle that
    /// reaches to 0x20, and the level scripts put the speed bytes at 0x20.
    pub fn conveyor(&self) -> Option<ScrConveyor> {
        match self.kind() {
            SCRCMD_CONVEYOR_DECSET1 | SCRCMD_CONVEYOR_DECSET2 => {}
            _ => return None,
        }
        Some(ScrConveyor {
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
            z: self.fix16(0x14)?,
            size_x: self.fix16(0x18)?,
            size_y: self.fix16(0x1C)?,
            speed_x: *self.bytes.get(0x20)? as i8,
            speed_y: *self.bytes.get(0x21)? as i8,
        })
    }

    /// The destructor this command places (`SCR_DESTRUCTOR`,
    /// `ScriptThread.hpp:432`): the rectangle at 0x0C, its size at 0x18.
    pub fn destructor(&self) -> Option<ScrDestructor> {
        match self.kind() {
            SCRCMD_DESTRUCTOR_DECSET1 | SCRCMD_DESTRUCTOR_DECSET2 => {}
            _ => return None,
        }
        Some(ScrDestructor {
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
            z: self.fix16(0x14)?,
            size_x: self.fix16(0x18)?,
            size_y: self.fix16(0x1C)?,
        })
    }

    /// The generator this command places (`SCR_GENERATOR`,
    /// `ScriptThread.hpp:346`).
    pub fn generator(&self) -> Option<ScrGenerator> {
        match self.kind() {
            SCRCMD_GENERATOR_DECSET1
            | SCRCMD_GENERATOR_DECSET2
            | SCRCMD_GENERATOR_DECSET3
            | SCRCMD_GENERATOR_DECSET4 => {}
            _ => return None,
        }
        Some(ScrGenerator {
            index: self.index,
            x: self.fix16(0x0C)?,
            y: self.fix16(0x10)?,
            z: self.fix16(0x14)?,
            rotation_deg: self.u16_at(0x18)? as f32,
            obj_id: self.u16_at(0x1A)?,
            min_delay: self.u16_at(0x1C)?,
            max_delay: self.u16_at(0x1E)?,
            ammo: *self.bytes.get(0x20)?,
        })
    }
}

/// An object placed by a script command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrObject {
    /// The object model (`objects::` in `enums.hpp`).
    pub model: u16,
    /// The position in tiles.
    pub x: f32,
    pub y: f32,
    /// The height in tiles; 255.0 means "snap to the ground".
    pub z: f32,
    /// The rotation in degrees.
    pub rotation_deg: f32,
    /// The parameter of the object (`SCR_OBJ_DATA::field_1C_value_shop_type`).
    ///
    /// The engine uses one byte for several things: it is the shop type of a
    /// shop and the item parameter of a pickup - the number of clips a
    /// weapon pickup gives (`ScriptThread::SCRCMD_OBJ_DECSET_5038D0` stores
    /// it in `Object::field_26`).
    pub param: u8,
}

/// A parked car placed by a script command (`SCR_CAR_DATA_DEC`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrCar {
    /// The car model ID.
    pub model: u16,
    /// The position in tiles.
    pub x: f32,
    pub y: f32,
    /// The height in tiles; 255.0 means "snap to the ground".
    pub z: f32,
    /// The facing in degrees (the engine multiplies it with
    /// `kDegreesToAng16_6F8044` to get the `Ang16`).
    pub rotation_deg: f32,
    /// The car remap palette (`car_remap_enum`).
    pub remap: u8,
    /// The trailer of the car (`mTrailerId`).
    ///
    /// `-1` means no trailer, `-2` a mini car, any other value the model of
    /// the trailer to hitch.  The rebuild parses it; spawning trailers is
    /// not implemented yet.
    pub trailer_id: i16,
    /// The car has an alarm (`GIVE_CAR_ALARM`).
    ///
    /// The alarm of the car rings when the car is stolen or when it takes
    /// damage (`Car::TriggerCarAlarm_43A9F0`).
    pub alarm: bool,
}

/// A sound object placed by a script command (`SCR_SOUND_DECSET`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrSound {
    /// The sound object type (`SCR_SOUND_DECSET::mSoundId`).
    ///
    /// The names of the scripting document (`GTA2 Scripting.doc`) are the
    /// ones of the table of [`crate::sounds::rule`].
    pub kind: u8,
    /// The position in tiles.
    pub x: f32,
    pub y: f32,
    /// The height in tiles.
    pub z: f32,
    /// `PLAY_INSTANT` instead of `PLAY_FOREVER`.
    pub instant: bool,
}

/// A crane the level script declares (`SCR_CRANE_TARGET_DEC` and its
/// siblings).
///
/// `ScriptThread::SCRCMD_CRANE_5041C0` creates one crane per declaration, at
/// the position of the command, with the home rotation of the command; the
/// target fields depend on the opcode (see [`ScrCrane::target`]).  The
/// `home_crane` of the command names the declaration of the partner crane of
/// the pair: the engine links the two (`Crane::SetHomeCrane`) so that the two
/// cranes do not swing at the same time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrCrane {
    /// The opcode of the declaration (37, 38 or 39).
    pub kind: u16,
    /// The index of the base pointer the declaration sits at.
    pub index: usize,
    /// The position of the crane in tiles; the ground height comes from the
    /// map.
    pub x: f32,
    pub y: f32,
    /// The rotation the crane points at when it stands at home, in degrees
    /// (`mHomeRotation`).
    pub home_rotation_deg: f32,
    /// The declaration of the partner crane of the pair, by its base pointer
    /// index (`mHomecrane`); `None` for a crane without a partner.
    pub home_crane: Option<usize>,
    /// The target of the declaration: the first target of a
    /// [`SCRCMD_CRANE_TARGET_DEC`] with `mHomeCranetype` 0, the second target
    /// with `mHomeCranetype` 1, and the first target of a
    /// [`SCRCMD_CRANE_BASIC_DEC`].
    pub target: Option<ScrCraneTarget>,
    /// The second target of a [`SCRCMD_CRANE_BASIC_DEC`] (`mSecondPos`,
    /// `mSecondRotation`).
    pub second: Option<ScrCraneTarget>,
}

/// The drop target of a crane (`Crane::SetTarget1` / `SetTarget2`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrCraneTarget {
    /// The position the hook carries the car to, in tiles.
    pub x: f32,
    pub y: f32,
    /// The rotation the hooked car keeps at the drop, in degrees.
    pub rotation_deg: f32,
    /// Whether this is the second target (`mHomeCranetype` 1).
    pub second: bool,
}

/// A crusher the level script places (`SCR_CRUSHER_BASIC`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrCrusher {
    /// The position of the crusher in tiles; the ground height comes from
    /// the map.
    pub x: f32,
    pub y: f32,
}

/// A destructor the level script places (`SCR_DESTRUCTOR`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrDestructor {
    /// The centre of the rectangle in tiles; a height of 255.0 snaps to the
    /// ground.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// The size of the rectangle in tiles.
    pub size_x: f32,
    pub size_y: f32,
}

/// The power-up of a crane (`SCR_DECLARE_CRANE_POWERUP`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrCranePowerup {
    /// The base pointer index of the declaration of the crane.
    pub crane: usize,
    /// The base pointer index of the declaration of the generator.
    pub generator: usize,
    /// The position the trigger arms at, in tiles; the engine adds a half
    /// tile to the x and the y when it arms the trigger
    /// (`ScriptManager::AddCranePowerupTrigger_511B10`).
    pub x: f32,
    pub y: f32,
    /// The height of the trigger in tiles.
    pub z: f32,
}

/// A conveyor belt the level script places (`SCR_CONVEYOR`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrConveyor {
    /// The centre of the belt in tiles; a height of 255.0 snaps to the
    /// ground.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// The size of the belt in tiles.
    pub size_x: f32,
    pub size_y: f32,
    /// The direction of the belt: one step per axis, -1, 0 or 1
    /// (`mSpeed`, the `s8` the engine packs into the nibbles of the touch
    /// point, `Object::SetConveyorSpeed_529030`).
    pub speed_x: i8,
    pub speed_y: i8,
}

/// A generator the level script places (`SCR_GENERATOR`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrGenerator {
    /// The index of the base pointer the declaration sits at; the crane
    /// power-ups name their generator by it.
    pub index: usize,
    /// The position the generator spawns at in tiles; a height of 255.0
    /// snaps to the ground.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// The rotation of the spawned object in degrees.
    pub rotation_deg: f32,
    /// The model of the object the generator spawns (`mObjId`) - a car model
    /// for the car generators, a pickup model for the weapon and power-up
    /// generators.
    pub obj_id: u16,
    /// The delay range of the spawns in ticks (`mMindelay`, `mMaxdelay`);
    /// the engine divides both by four when the script is loaded
    /// (`GeneratorPool::FinalizeAfterScriptLoad_4C1CD0`) and rolls the cycle
    /// from them (`Generator::next_cycle_4C1AB0`).
    pub min_delay: u16,
    pub max_delay: u16,
    /// The ammo of the spawned pickup (`mAmmo`); 0 leaves the pickup at its
    /// default ammo.
    pub ammo: u8,
}

/// The number of values of a zone info (`SCR_MAP_ZONE_SET`).
pub const ZONE_INFO_VALUES: usize = 11;

/// The info of a zone of the map that a script command sets
/// (`SCR_MAP_ZONE_SET`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrZoneSet {
    /// The index of the string with the name of the zone.
    ///
    /// The names of the zones of the map are in the table of the strings of
    /// the script, and the command names its zone with the index of its
    /// name (`ScriptThread::Handle_MAP_ZONE_SET_504150` reads it with
    /// `FindStringById`).
    pub name: i16,
    /// The eleven values of the info, in the order of [`ScrZoneSet`] and of
    /// `Map_0x370::SetZoneInfo_4DF0F0`: the car density, the good car ratio,
    /// the bad car ratio, the police car ratio, the ped density, the mugger
    /// ratio, the car thief ratio, the elvis ratio, the gang char ratio, the
    /// police ped ratio and the gang car ratio.
    ///
    /// A value of -1 leaves the record of the zone alone.
    pub values: [i16; ZONE_INFO_VALUES],
}

/// The info of a gang that a script command sets (`SCR_SET_GANG_INFO`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrGangInfo {
    /// The index of the string with the name of the gang.
    pub name: u16,
    /// The remap of the members of the gang (`Gang::mRemap`).
    pub remap: u8,
    /// The weapons of the gang: the basic, the angry and the hate one
    /// (`Gang::mWeapon1..3`).
    pub weapons: [u8; 3],
    /// The colour of the gang on the map and the HUD (`Gang::mArrowColour`).
    pub arrow_colour: u8,
    /// The respect a kill of a member gives (`Gang::mKillRespectChange`).
    pub kill_respect: i8,
    /// The car of the gang (`Gang::mGangCarModel`).
    pub car_model: u16,
    /// The remap of the cars of the gang (`Gang::mGangCarRemap`); 255 gives
    /// the car its own palette.
    pub car_remap: i16,
}

/// How the gang named by a `SET_GANG_RESPECT` command reacts to a kill of
/// a member of the other gang named by it
/// (`ScriptThread::SCRCMD_SET_GANG_KILL_REACTION_50AC20`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrGangKillReaction {
    /// The index of the string with the name of the gang whose kill
    /// reactions the command sets (the `mIndex` of the command): when a
    /// member of this gang is killed by the player, the other gang gains
    /// respect.
    pub victim: u16,
    /// The index of the string with the name of the gang that gains the
    /// respect (`mUnsigned3` of the command): its pool index is the index
    /// into the kill reactions of the victim gang.
    pub gainer: u16,
    /// The respect the gainer gang gains per kill, times the kills of the
    /// victim gang (`mUnsigned2`, `Gang::mGangKillReaction`).
    pub value: i8,
}

/// How many wagons a train station holds (`TrainStation::mTrainWagons`).
pub const TRAIN_WAGON_SLOTS: usize = 10;

/// The wagons of the train that serves a station (`SCR_SET_STATION`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScrTrainStation {
    /// The index of the string with the name of the platform zone of the
    /// station.
    pub platform: i16,
    /// The type code of every wagon (`TrainStation::mTrainWagons`): 1 is a
    /// passenger coach (`car_model_enum::TRAIN`), 2 a freight wagon
    /// (`TRAINFB`), 3 a boxcar, 0 an empty slot.  The passenger coaches come
    /// first, then the freight wagons, then the boxcars.
    pub wagons: [u8; TRAIN_WAGON_SLOTS],
    /// How many wagons the train has (`TrainStation::mWagonsNumber`): the
    /// sum of the passenger, freight and boxcar counts of the command.
    pub wagon_count: u8,
}

/// A parsed script file.
pub struct ScrFile<'a> {
    base_pointers: &'a [u8],
    script: &'a [u8],
    strings: &'a [u8],
}

impl<'a> ScrFile<'a> {
    /// Parse a script file.
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        if data.len() < SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN + 2 + STRING_TABLE_LEN {
            return None;
        }
        // `u16 string_table_size` sits between the script data and the
        // strings (`ScriptManager::Load_512330` reads it first and then only
        // walks that many bytes of the table).
        let strings_start = SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN;
        let string_table_size =
            u16::from_le_bytes([data[strings_start], data[strings_start + 1]]) as usize;
        let strings_end = (strings_start + 2 + string_table_size).min(data.len());
        Some(Self {
            base_pointers: &data[..SCRIPT_DATA_OFFSET],
            script: &data[SCRIPT_DATA_OFFSET..SCRIPT_DATA_OFFSET + SCRIPT_DATA_LEN],
            strings: &data[strings_start + 2..strings_end],
        })
    }

    /// The names of the strings of the script: the index of the string and
    /// its name.
    ///
    /// The table is a sequence of variable length records
    /// (`ScriptManager::Load_512330`): nine bytes of header
    /// (`str_table_entry`: the index of the string at 0, the index of the
    /// zone the name belongs to at 2, the type at 4, the length at 8) and
    /// the name behind it, padded with zeros to an even record.
    pub fn strings(&self) -> Vec<(i16, String)> {
        let mut strings = Vec::new();
        let mut offset = 0usize;
        while offset + 9 <= self.strings.len() {
            let index = i16::from_le_bytes([self.strings[offset], self.strings[offset + 1]]);
            let length = self.strings[offset + 8] as usize;
            let end = offset + 9 + length;
            if end > self.strings.len() {
                break;
            }
            // The name is padded with zeros to an even record (the padding
            // is part of the record, not of the name).
            let name: Vec<u8> = self.strings[offset + 9..end]
                .iter()
                .copied()
                .take_while(|byte| *byte != 0)
                .collect();
            strings.push((index, String::from_utf8_lossy(&name).into_owned()));
            offset = end;
        }
        strings
    }

    /// The commands at the base pointers.
    ///
    /// The declarations of a level (the objects, the cars, the characters)
    /// sit at the base pointers, so this finds them all.  The mission logic
    /// hangs off the declarations and is reached by following the `next`
    /// links.
    pub fn commands(&self) -> Vec<ScrCommand<'a>> {
        let mut commands = Vec::new();
        for index in 0..BASE_POINTERS {
            if let Some(command) = self.command_at(index) {
                commands.push(command);
            }
        }
        commands
    }

    /// The command that sits at the base pointer `index`, if there is one.
    ///
    /// The engine reaches the commands of the script the same way: the
    /// `next` link of a command is the index of the next base pointer
    /// (`ScriptThread::Next_5038E0` sets `mNextCmd = pCmd->mCmdNext`).
    pub fn command_at(&self, index: usize) -> Option<ScrCommand<'a>> {
        let bytes = self.base_pointers.get(index * 2..index * 2 + 2)?;
        let offset = u16::from_le_bytes([bytes[0], bytes[1]]) as usize;
        if offset == 0 || offset + 8 > self.script.len() {
            return None;
        }
        let bytes = &self.script[offset..];
        let header = ScrHeader {
            cmd_this: i16::from_le_bytes([bytes[0], bytes[1]]),
            kind: u16::from_le_bytes([bytes[2], bytes[3]]),
            cmd_next: i16::from_le_bytes([bytes[4], bytes[5]]),
            return_value: i16::from_le_bytes([bytes[6], bytes[7]]),
        };
        Some(ScrCommand {
            index,
            offset,
            header,
            bytes,
        })
    }

    /// The commands of the level start block.
    ///
    /// The engine runs the commands of the `LEVELSTART` block when the level
    /// starts (`ScriptThread::Handle_LEVELSTART_5069C0`, the block starts at
    /// the base pointer of `SCRCMD_LEVELSTART` and follows the `next` links
    /// until `SCRCMD_LEVELEND`).  The declarations of the level are *not* in
    /// the block: the engine creates them from the base pointers while it
    /// reads the script (`ScriptThread::ExecOpCode_5061C0`).
    fn level_start(&self) -> Vec<ScrCommand<'a>> {
        let Some(start) = (0..BASE_POINTERS)
            .filter_map(|index| self.command_at(index))
            .find(|command| command.kind() == SCRCMD_LEVELSTART)
        else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        let mut index = start.index;
        // The block is short; the bound only keeps a broken script from
        // walking in circles.
        for _ in 0..BASE_POINTERS {
            let Some(command) = self.command_at(index) else {
                break;
            };
            let next = command.header.cmd_next;
            commands.push(command);
            // `0xFFFF` is the terminator of the script (`ScriptThread::Next`).
            if next < 0
                || next as usize == usize::from(u16::MAX)
                || command.kind() == SCRCMD_LEVELEND
            {
                break;
            }
            index = next as usize;
        }
        commands
    }

    /// The sound objects the script places in the level.
    ///
    /// A `SOUND name = (...)` command is a declaration: the engine creates
    /// the object for the level while it reads the script
    /// (`ScriptThread::ExecOpCode_5061C0`), so the sound is there from the
    /// start.  A `name = CREATE_SOUND (...)` command inside the `LEVELSTART`
    /// block is created when the level starts
    /// (`ScriptThread::Handle_LEVELSTART_5069C0`), so those are the sounds of
    /// the level as well.  A `CREATE_SOUND` inside a mission is only created
    /// while the mission runs, which the rebuild does not do.
    pub fn sounds(&self) -> Vec<ScrSound> {
        let commands = self.commands();
        let mut sounds: Vec<ScrSound> = commands
            .iter()
            .filter(|command| command.kind() == SCRCMD_SOUND_DECSET)
            .filter_map(|command| command.sound())
            .collect();
        // The sounds of the level start block.  The commands of the block are
        // not the declarations, so none of them is a `SOUND_DECSET`; the
        // commands of the declarations are already in the list above, so a
        // command is only added once.
        for command in self.level_start() {
            if let Some(sound) = command.sound() {
                sounds.push(sound);
            }
        }
        sounds
    }

    /// The zones of the map whose info the script sets (`MAP_ZONE_SET`).
    ///
    /// `ScriptThread::ExecOpCode_5061C0` runs the command while it reads the
    /// declarations, so the values are there when the level starts.
    pub fn zone_sets(&self) -> Vec<ScrZoneSet> {
        self.commands()
            .iter()
            .filter_map(|command| command.zone_set())
            .collect()
    }

    /// The gangs of the level whose info the script sets
    /// (`SET_GANG_INFO1` / `SET_GANG_INFO2`).
    pub fn gangs(&self) -> Vec<ScrGangInfo> {
        self.commands()
            .iter()
            .filter_map(|command| command.gang_info())
            .collect()
    }

    /// The kill reactions the script sets (`SET_GANG_RESPECT`).
    pub fn gang_kill_reactions(&self) -> Vec<ScrGangKillReaction> {
        self.commands()
            .iter()
            .filter_map(|command| command.gang_kill_reaction())
            .collect()
    }

    /// The trains of the stations whose wagons the script sets
    /// (`SET_STATION` / `SET_EMPTY_STATION`).
    ///
    /// `ScriptThread::ExecOpCode_5061C0` runs the command while it reads the
    /// declarations, so the wagons are there when the trains spawn
    /// (`PublicTransport::SpawnTrainsFromStations_578860`).  A station the
    /// script never names keeps an empty train and spawns none.
    pub fn train_stations(&self) -> Vec<ScrTrainStation> {
        self.commands()
            .iter()
            .filter_map(|command| command.train_station())
            .collect()
    }

    /// The objects the script places in the level.
    pub fn objects(&self) -> Vec<ScrObject> {
        self.commands()
            .iter()
            .filter_map(|command| command.object())
            .collect()
    }

    /// The parked cars the script places in the level.
    ///
    /// The cars that have an alarm (`GIVE_CAR_ALARM`) are marked: the
    /// command names the car by the index of its declaration in the table of
    /// the base pointers.
    pub fn cars(&self) -> Vec<ScrCar> {
        let commands = self.commands();
        let alarms = self.alarmed_cars(&commands);
        commands
            .iter()
            .filter_map(|command| {
                let car = command.car()?;
                Some(ScrCar {
                    alarm: alarms.contains(&command.index),
                    ..car
                })
            })
            .collect()
    }

    /// The cars that have an alarm (`GIVE_CAR_ALARM`).
    ///
    /// `ScriptThread::Handle_GIVE_CAR_ALARM` (reG2
    /// `Source/ScriptThread.cpp:5658`) gives the alarm to the car whose
    /// declaration the command names:
    ///
    /// ```cpp
    /// SCR_POINTER* pPointer = static_cast<SCR_POINTER*>(gScriptManager->GetBasePointer(gBasePtr->mIndex));
    /// pPointer->mCar->mFlags |= car_flag::CarAlarm;
    /// ```
    ///
    /// The name of the car is the index of its declaration in the table of
    /// the base pointers, which is the index of the command.
    fn alarmed_cars(&self, commands: &[ScrCommand<'a>]) -> Vec<usize> {
        commands
            .iter()
            .filter(|command| command.kind() == SCRCMD_GIVE_CAR_ALARM)
            .filter_map(|command| command.u16_at(0x08).map(|index| index as usize))
            .collect()
    }

    /// The cranes the script declares.
    ///
    /// `ScriptThread::ExecOpCode_5061C0` creates one crane per declaration
    /// while it reads the base pointers, in the order of them - the crane of
    /// the first declaration is the crane 0 of the pool of the engine
    /// (`CranePool::NewCrane_480EC0`).  The base pointer 0 is skipped, like
    /// the engine skips it (the loop of `ExecOpCode` starts at 1).
    pub fn cranes(&self) -> Vec<ScrCrane> {
        self.commands()
            .iter()
            .filter(|command| command.index != 0)
            .filter_map(|command| command.crane())
            .collect()
    }

    /// The switches of the cranes the level start block throws
    /// (`ENABLE_CRANE` / `DISABLE_CRANE`), in the order of the block.
    ///
    /// The engine runs the block when the level starts
    /// (`ScriptThread::Handle_LEVELSTART_5069C0` is a thread that walks the
    /// chain), so the switches of the block are the state of the cranes
    /// before the player can reach them: the crane at (197.5, 245.5) of
    /// `ste` stands disabled in the free play and only a mission thread
    /// enables it.  A switch inside a mission thread is not part of the
    /// level and the rebuild does not run the mission threads.
    pub fn crane_switches(&self) -> Vec<(usize, bool)> {
        self.level_start()
            .iter()
            .filter_map(|command| command.crane_switch())
            .collect()
    }

    /// The crushers the script places.
    pub fn crushers(&self) -> Vec<ScrCrusher> {
        self.commands()
            .iter()
            .filter_map(|command| command.crusher())
            .collect()
    }

    /// The car list of the crane power-ups (`DECLARE_CARLIST`), if the level
    /// has one.
    pub fn car_list(&self) -> Option<[u8; 19]> {
        self.commands()
            .iter()
            .find_map(|command| command.car_list())
    }

    /// The power-ups of the cranes (`DO_CRANE_POWERUP`).
    pub fn crane_powerups(&self) -> Vec<ScrCranePowerup> {
        self.commands()
            .iter()
            .filter_map(|command| command.crane_powerup())
            .collect()
    }

    /// The conveyor belts the script places.
    pub fn conveyors(&self) -> Vec<ScrConveyor> {
        self.commands()
            .iter()
            .filter_map(|command| command.conveyor())
            .collect()
    }

    /// The destructors the script places.
    pub fn destructors(&self) -> Vec<ScrDestructor> {
        self.commands()
            .iter()
            .filter_map(|command| command.destructor())
            .collect()
    }

    /// The generators the script places.
    pub fn generators(&self) -> Vec<ScrGenerator> {
        self.commands()
            .iter()
            .filter_map(|command| command.generator())
            .collect()
    }

    /// The player's spawn (`SCRCMD_PLAYER_PED`), if the level has one.
    ///
    /// The rotation field holds degrees, like the rotation of a parked car:
    /// the engine multiplies it with `kDegreesToAng16_6F8044` (`Ang16(0x4)`)
    /// to get the `Ang16` of the spawned ped.
    pub fn player_start(&self) -> Option<ScrPlayerStart> {
        self.commands()
            .iter()
            .find(|command| command.kind() == SCRCMD_PLAYER_PED)
            .and_then(|command| {
                Some(ScrPlayerStart {
                    x: command.fix16(0x0C)?,
                    y: command.fix16(0x10)?,
                    z: command.fix16(0x14)?,
                    rotation: command.u16_at(0x18)? as f32,
                    remap: *command.bytes.get(0x1A)? as u8,
                })
            })
    }

    /// The ambient light level and the face shading level of the level.
    ///
    /// `SCRCMD_SET_AMBIENT` stores the ambient level as an `s32` in 16.14
    /// fixed point at +8 and the fade time at +12;
    /// `SCRCMD_SET_SHADING_LEV` stores the level as a `u16` at +10.
    pub fn lighting(&self) -> Option<ScrLighting> {
        let mut ambient = None;
        let mut shading_level = 15u8;
        for command in self.commands() {
            match command.kind() {
                SCRCMD_SET_AMBIENT => {
                    let level = command.fix16(0x08)?;
                    let time = command.u16_at(0x0C).unwrap_or(0);
                    if (0.0..=1.0).contains(&level) && time < 10_000 && ambient.is_none() {
                        ambient = Some(level);
                    }
                }
                SCRCMD_SET_SHADING_LEV => {
                    if let Some(level) = command.u16_at(0x0A) {
                        if level <= 255 {
                            shading_level = level as u8;
                        }
                    }
                }
                _ => {}
            }
        }
        ambient.map(|ambient| ScrLighting {
            ambient,
            shading_level,
        })
    }
}

/// The player's spawn in a script (`SCR_PLAYER_PED`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrPlayerStart {
    /// The position in tiles.
    pub x: f32,
    pub y: f32,
    /// The height in tiles; 255.0 means "snap to the ground".
    pub z: f32,
    /// The facing in degrees (the engine multiplies it with
    /// `kDegreesToAng16_6F8044` to get the `Ang16`).
    pub rotation: f32,
    /// The ped remap (skin number).
    pub remap: u8,
}

/// The light settings of a level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrLighting {
    /// The ambient light level, 0..1.
    pub ambient: f32,
    /// The face shading level.
    pub shading_level: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The data of the original game; it is not part of the repository.
    fn base() -> std::path::PathBuf {
        crate::test_data::data_dir()
    }

    /// `SCR_CAR_DATA_DEC::mTrailerId` at offset 0x1E is read: -1 no
    /// trailer, -2 mini car, any other value the model of the trailer.
    #[test]
    fn a_car_has_its_trailer_id() {
        let mut bytes = vec![0u8; 0x20];
        bytes[0x1C..0x1E].copy_from_slice(&66i16.to_le_bytes()); // car model
        bytes[0x1E..0x20].copy_from_slice(&3i16.to_le_bytes()); // trailer id
        let command = ScrCommand {
            index: 0,
            offset: 0,
            header: ScrHeader {
                cmd_this: 0,
                kind: SCRCMD_PARKED_CAR_DECSET_3D,
                cmd_next: 0,
                return_value: 0,
            },
            bytes: &bytes,
        };
        let car = command.car().expect("a parked car");
        assert_eq!(car.model, 66);
        assert_eq!(car.trailer_id, 3);
    }

    /// The level scripts place the objects, the phones, the powerups and the
    /// secret tokens.
    #[test]
    fn the_level_scripts_place_their_objects() {
        // (script, objects, health powerups, secret tokens)
        let cases = [("wil", 273usize, 2usize, 49usize), ("ste", 129, 1, 5)];
        for (name, objects, health, tokens) in cases {
            let data = std::fs::read(base().join(format!("{name}.scr")))
                .unwrap_or_else(|e| panic!("{name}.scr: {e}"));
            let scr = ScrFile::parse(&data).expect("the script must parse");
            let placed = scr.objects();
            assert_eq!(placed.len(), objects, "{name}: objects");
            assert_eq!(
                placed.iter().filter(|o| o.model == 230).count(),
                health,
                "{name}: health powerups"
            );
            assert_eq!(
                placed.iter().filter(|o| o.model == 266).count(),
                tokens,
                "{name}: secret tokens"
            );
        }
    }

    /// The objects sit on the map and their rotation is in degrees.
    #[test]
    fn the_placed_objects_sit_on_the_map() {
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        for object in scr.objects() {
            assert!(
                (0.0..256.0).contains(&object.x) && (0.0..256.0).contains(&object.y),
                "the object is off the map: {object:?}"
            );
            // A height of 255.0 is the engine's "snap to the ground"
            // sentinel (`Char::kFp255_6F7570`).
            assert!(
                object.z < 100.0 || object.z == 255.0,
                "the height is nonsense: {object:?}"
            );
            assert!(
                object.rotation_deg <= 360.0,
                "the rotation is in degrees: {object:?}"
            );
        }
    }

    /// The player's spawn and the lighting come from the script too.
    #[test]
    fn the_script_has_the_player_start_and_the_lighting() {
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let start = scr.player_start().expect("the script must have a player");
        assert_eq!((start.x, start.y), (159.5, 139.5));
        // The script stores the rotation in degrees (the engine multiplies it
        // with `kDegreesToAng16_6F8044` to get the `Ang16`).
        assert_eq!(start.rotation, 180.0);
        assert_eq!(start.remap, 25);
        let lighting = scr.lighting().expect("the script must set the ambient");
        assert!(lighting.ambient > 0.0);
    }

    /// The level scripts place their sound objects.
    ///
    /// `SOUND name = (X, Y, Z) type playtype` is a declaration
    /// (`SCRCMD_SOUND_DECSET`), which the engine creates while it reads the
    /// script, and `name = CREATE_SOUND (...)` inside the `LEVELSTART` block
    /// is created when the level starts.  The other `CREATE_SOUND` commands
    /// belong to the missions, which the rebuild does not run.
    #[test]
    fn the_level_scripts_place_their_sound_objects() {
        // (script, sound objects, the kinds that play)
        let cases = [
            (
                "wil",
                22usize,
                [3u8, 4, 5, 8, 12, 14, 26, 30, 42].as_slice(),
            ),
            (
                "ste",
                33,
                &[4, 8, 10, 14, 16, 17, 26, 28, 30, 42, 43, 44, 46, 47, 48],
            ),
            ("bil", 78, &[7, 8, 9, 11, 15, 16, 17, 30, 41, 45, 49]),
        ];
        for (name, count, kinds) in cases {
            let data = std::fs::read(base().join(format!("{name}.scr"))).unwrap();
            let scr = ScrFile::parse(&data).unwrap();
            let sounds = scr.sounds();
            assert_eq!(sounds.len(), count, "{name}: sound objects");
            let mut used: Vec<u8> = sounds.iter().map(|sound| sound.kind).collect();
            used.sort_unstable();
            used.dedup();
            let mut expected = kinds.to_vec();
            expected.sort_unstable();
            expected.dedup();
            assert_eq!(used, expected, "{name}: the kinds of the sounds");
            // The sounds of the three levels play forever: the mission
            // scripts of ste.scr also create sounds that play once.
            assert!(
                sounds.iter().all(|sound| !sound.instant),
                "{name}: the sounds of the level play forever"
            );
            // They sit on the map.
            for sound in &sounds {
                assert!(
                    (0.0..256.0).contains(&sound.x) && (0.0..256.0).contains(&sound.y),
                    "{name}: the sound is off the map: {sound:?}"
                );
            }
        }
    }

    /// `SCR_SET_STATION` reads as the wagons of the station: the passenger
    /// coaches first, then the freight wagons, then the boxcars
    /// (`SCR_SET_STATION::mPlatform` and the three counts at 0x0A..0x0C).
    #[test]
    fn a_station_command_reads_as_the_wagons_of_its_train() {
        let mut bytes = vec![0u8; 0x10];
        bytes[0x08..0x0A].copy_from_slice(&42u16.to_le_bytes());
        bytes[0x0A] = 2; // passenger coaches
        bytes[0x0B] = 1; // freight wagons
        bytes[0x0C] = 1; // boxcars
        for kind in [SCRCMD_SET_STATION, SCRCMD_SET_EMPTY_STATION] {
            let command = ScrCommand {
                index: 0,
                offset: 0,
                header: ScrHeader {
                    cmd_this: 0,
                    kind,
                    cmd_next: 0,
                    return_value: 0,
                },
                bytes: &bytes,
            };
            let station = command.train_station().expect("a station command");
            assert_eq!(station.platform, 42, "the platform by its string");
            assert_eq!(station.wagons, [1, 1, 2, 3, 0, 0, 0, 0, 0, 0]);
            assert_eq!(station.wagon_count, 4);
        }
        let other = ScrCommand {
            index: 0,
            offset: 0,
            header: ScrHeader {
                cmd_this: 0,
                kind: SCRCMD_SET_AMBIENT,
                cmd_next: 0,
                return_value: 0,
            },
            bytes: &bytes,
        };
        assert!(other.train_station().is_none(), "no station command");
    }

    /// The level scripts give two stations of `wil` a train of three
    /// passenger coaches each, and every station of `ste` a train.
    #[test]
    fn the_level_scripts_set_the_wagons_of_their_trains() {
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let strings: std::collections::HashMap<i16, String> = scr.strings().into_iter().collect();
        let mut named: Vec<(String, u8)> = scr
            .train_stations()
            .iter()
            .map(|station| (strings[&station.platform].clone(), station.wagon_count))
            .collect();
        named.sort();
        assert_eq!(
            named,
            vec![
                ("trak02platform".to_string(), 3),
                ("trak11platform".to_string(), 3),
            ],
            "wil: the stations with a train"
        );
        assert!(
            scr.train_stations()
                .iter()
                .all(|station| station.wagons[..3] == [1, 1, 1]),
            "wil: three passenger coaches a train"
        );

        let data = std::fs::read(base().join("ste.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let stations = scr.train_stations();
        assert_eq!(stations.len(), 6, "ste: every station has a train");
        assert!(
            stations
                .iter()
                .all(|station| station.wagons[..4] == [1, 1, 1, 3]),
            "ste: three passenger coaches and a boxcar a train"
        );
        assert_eq!(
            stations.iter().map(|s| s.wagon_count as u32).sum::<u32>(),
            24,
            "ste: the wagons of the trains"
        );
    }

    /// The level script can give a car an alarm (`GIVE_CAR_ALARM`).
    ///
    /// The command names the car by the index of its declaration in the
    /// table of the base pointers (`ScriptThread::Handle_GIVE_CAR_ALARM`).
    #[test]
    fn the_script_can_give_a_car_an_alarm() {
        let data = std::fs::read(base().join("bil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let cars = scr.cars();
        let alarmed = cars.iter().filter(|car| car.alarm).count();
        assert_eq!(alarmed, 7, "bil.scr gives seven cars an alarm");
        assert!(
            cars.len() > alarmed,
            "most of the cars of bil.scr have no alarm"
        );
    }

    /// The level scripts declare their cranes (`CRANE_TARGET_DEC` and
    /// `CRANE2TARGET_DEC`).
    #[test]
    fn the_level_scripts_declare_their_cranes() {
        // (script, target declarations, crane2target declarations)
        let cases = [("wil", 4usize, 0usize), ("ste", 7, 3), ("bil", 7, 1)];
        for (name, targets, inert) in cases {
            let data = std::fs::read(base().join(format!("{name}.scr"))).unwrap();
            let scr = ScrFile::parse(&data).unwrap();
            let cranes = scr.cranes();
            assert_eq!(
                cranes
                    .iter()
                    .filter(|c| c.kind == SCRCMD_CRANE_TARGET_DEC)
                    .count(),
                targets,
                "{name}: target declarations"
            );
            assert_eq!(
                cranes
                    .iter()
                    .filter(|c| c.kind == SCRCMD_CRANE2TARGET_DEC)
                    .count(),
                inert,
                "{name}: inert declarations"
            );
            for crane in &cranes {
                assert!(
                    (0.0..256.0).contains(&crane.x) && (0.0..256.0).contains(&crane.y),
                    "{name}: the crane is off the map: {crane:?}"
                );
                assert!(
                    crane.home_rotation_deg <= 360.0,
                    "{name}: the home rotation is in degrees: {crane:?}"
                );
                if crane.kind == SCRCMD_CRANE2TARGET_DEC {
                    // The engine reads the target fields of the inert
                    // declaration not (the handler tests the opcodes 38 and
                    // 37 only), so the rebuild drops them as well.
                    assert!(crane.target.is_none(), "{name}: {crane:?}");
                }
            }
        }
    }

    /// The cranes of a pair: the first declaration carries the first target,
    /// the second one the second target and names its partner.
    #[test]
    fn the_cranes_of_a_level_pair_their_declarations() {
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let cranes = scr.cranes();
        let first = cranes.iter().find(|c| c.index == 53).expect("wil bp[53]");
        assert_eq!(first.x, 174.5);
        assert_eq!(first.y, 11.5);
        assert_eq!(first.home_rotation_deg, 270.0);
        let target = first.target.expect("the first target");
        assert!(!target.second);
        assert_eq!((target.x, target.y), (176.5, 9.5));
        assert_eq!(target.rotation_deg, 180.0);
        assert_eq!(first.home_crane, None);

        let second = cranes.iter().find(|c| c.index == 54).expect("wil bp[54]");
        assert_eq!((second.x, second.y), (178.5, 7.5));
        assert_eq!(second.home_crane, Some(53), "the partner is bp[53]");
        let target = second.target.expect("the second target");
        assert!(target.second);
        assert_eq!((target.x, target.y), (181.5, 7.5));
        assert_eq!(target.rotation_deg, 270.0);
    }

    /// The crane power-ups name their crane and their generator by the index
    /// of their declarations, and the car list of the level holds the nineteen
    /// car models of the power-up mapping.
    #[test]
    fn the_crane_powerups_and_the_car_list_parse() {
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let powerups = scr.crane_powerups();
        assert_eq!(powerups.len(), 2, "wil: two crane power-ups");
        let powerup = &powerups[0];
        assert_eq!(powerup.crane, 54, "the power-up of the second crane");
        assert_eq!(powerup.generator, 60);
        assert_eq!((powerup.x, powerup.y, powerup.z), (181.0, 12.0, 3.0));

        let list = scr.car_list().expect("wil: the car list");
        assert_eq!(
            list,
            [8, 37, 37, 18, 18, 18, 18, 5, 70, 36, 0, 2, 12, 50, 56, 42, 13, 1, 29]
        );

        // The generator the power-up names is a declaration of the script.
        let generators = scr.generators();
        assert!(
            generators.iter().any(|g| g.index == 60),
            "the generator of the power-up is declared"
        );
        let generator = generators.iter().find(|g| g.index == 60).unwrap();
        assert_eq!(generator.obj_id, 3);
        assert_eq!((generator.min_delay, generator.max_delay), (40, 160));
    }

    /// The switches of the level start blocks throw the cranes on and off
    /// before the level starts (`DISABLE_CRANE` / `ENABLE_CRANE`).
    #[test]
    fn the_level_start_switches_the_cranes() {
        let data = std::fs::read(base().join("ste.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        assert_eq!(
            scr.crane_switches(),
            vec![(444, false)],
            "ste disables the crane of (197.5, 245.5)"
        );
        let data = std::fs::read(base().join("bil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        assert_eq!(
            scr.crane_switches(),
            vec![(275, false), (276, true)],
            "bil disables its crane at (135.5, 5.5) and enables the inert one"
        );
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        assert!(scr.crane_switches().is_empty(), "wil throws no switch");
    }

    /// The crushers of the levels stand under the first target of the crane
    /// pairs.
    #[test]
    fn the_level_scripts_place_their_crushers() {
        let data = std::fs::read(base().join("ste.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let crushers = scr.crushers();
        assert_eq!(
            crushers.iter().map(|c| (c.x, c.y)).collect::<Vec<_>>(),
            vec![(5.5, 75.5), (240.5, 66.5), (193.5, 226.5)],
            "ste: the crushers under the crane targets"
        );
        let data = std::fs::read(base().join("wil.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        assert_eq!(scr.crushers().len(), 2, "wil: two crushers");
    }

    /// The destructors of the levels stand at the ends of the conveyor
    /// belts of the yards.
    #[test]
    fn the_level_scripts_place_their_destructors() {
        let data = std::fs::read(base().join("ste.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let destructors = scr.destructors();
        assert_eq!(destructors.len(), 8, "ste: eight destructors");
        assert!(
            destructors.iter().any(|d| (d.x, d.y) == (199.5, 221.5)),
            "ste: the destructor at the end of the belt of the third yard"
        );
        assert!(
            destructors.iter().any(|d| (d.x, d.y) == (200.5, 228.5)),
            "ste: the destructor at the end of the sideways belt"
        );
    }

    /// The conveyor belts of the levels: the ste belt beside the crane of
    /// bp[438] is one tile wide, thirteen tiles long and carries the cars to
    /// the south.
    #[test]
    fn the_conveyor_belts_parse() {
        let data = std::fs::read(base().join("ste.scr")).unwrap();
        let scr = ScrFile::parse(&data).unwrap();
        let conveyors = scr.conveyors();
        assert_eq!(conveyors.len(), 6, "ste: six belts");
        let belt = conveyors
            .iter()
            .find(|c| c.x == 9.5 && c.y == 77.5)
            .expect("the belt");
        assert_eq!((belt.size_x, belt.size_y), (1.0, 13.0));
        assert_eq!((belt.speed_x, belt.speed_y), (0, 1));
        assert_eq!(belt.z, 3.0);
        // Every belt of the level sits on the map and moves in one step.
        for belt in &conveyors {
            assert!(
                (0.0..256.0).contains(&belt.x) && (0.0..256.0).contains(&belt.y),
                "the belt is off the map: {belt:?}"
            );
            assert!(
                belt.speed_x.abs() <= 1 && belt.speed_y.abs() <= 1,
                "the belt moves in one step per axis: {belt:?}"
            );
        }
    }
}
