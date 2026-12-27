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

use crate::scr::ScrFile;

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
    /// failure on death or arrest (`MissionFailOnDeathOrArrest`); the state
    /// and the flag are written and read there (Phase 3), the bases are
    /// bound here.
    #[allow(dead_code)]
    death_arr_state: u8,
    death_bases: [i16; 3],
    #[allow(dead_code)]
    death_arrest_flag: bool,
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
        }
    }

    /// A VM over a level script: it copies the script image (the VM writes
    /// the counters into its own copy, like the engine's `mScriptData`).
    pub fn from_scr(scr: &ScrFile) -> Self {
        Self::new(scr.base_pointers(), scr.script_data().to_vec())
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

    /// The `s32` at `cmd_off + delta`.
    fn s32_at(&self, cmd_off: usize, delta: usize) -> Option<i32> {
        let d = self.script_data.get(cmd_off + delta..cmd_off + delta + 4)?;
        Some(i32::from_le_bytes([d[0], d[1], d[2], d[3]]))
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
                _ => {}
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

    /// The totals the declaration pass bound (the pause-screen statistics,
    /// Phase 3).
    pub fn totals(&self) -> (i32, i32, [i32; 3]) {
        (self.total_missions, self.total_secrets, self.gang_totals)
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
    }

    /// The number of threads that run now.
    pub fn active_thread_count(&self) -> usize {
        self.threads.iter().filter(|th| th.active).count()
    }

    /// `ScriptManager::ExecuteScriptThreads` (`ScriptManager.cpp:720-737`):
    /// step every live thread once; a thread that reached the end of the
    /// script (or was stopped) is freed.
    pub fn tick(&mut self) {
        let mut freed = Vec::new();
        for t in 0..MAX_THREADS {
            if !self.threads[t].active {
                continue;
            }
            if self.pool_update(t) {
                freed.push(t);
            }
        }
        for t in freed {
            self.threads[t].active = false;
            self.threads[t].gosub.clear();
        }
    }

    /// `ScriptThread::PoolUpdate` (`ScriptThread.cpp:7670-7731`): one
    /// frame of a thread.  Returns whether the thread is done (freed).
    fn pool_update(&mut self, t: usize) -> bool {
        if self.threads[t].stopped {
            return true;
        }
        let Some(hdr) = self.header(self.threads[t].next_cmd as usize) else {
            // The engine logs "accessing nonexistant mission line" and
            // walks on; the rebuild ends the thread rather than panic.
            self.end_cmd(t);
            return true;
        };
        // MissionFailOnDeathOrArrest comes with the missions (Phase 3).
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
            // The world-creation opcodes and everything the VM does not
            // implement yet: the engine steps over them (`default: Next`).
            _ => self.next(t),
        }
    }

    // --- the transfer primitives -------------------------------------------

    /// `ScriptThread::Next` (`ScriptThread.cpp:285-299`): follow the
    /// command's `mCmdNext`; `0xFFFF` ends the thread.  `Next` clears the
    /// one-shot latch.
    fn next(&mut self, t: usize) {
        let next_cmd = self.threads[t].next_cmd;
        let cmd_next = self.header(next_cmd as usize).map_or(THREAD_DONE, |h| h.cmd_next as u16);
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

    // --- the opcodes -------------------------------------------------------

    /// `Handle_LEVELSTART` (`ScriptThread.cpp:1731-1737`).
    fn op_level_start(&mut self, t: usize) {
        self.threads[t].in_level_start = true;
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
        assert_eq!(vm.read_counter(101), 222, "the false condition fell through");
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
}
