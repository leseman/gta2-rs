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
}
