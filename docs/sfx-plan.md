# Sound effects: investigation, current status, and plan

This document records what is known about GTA2 sound effects in this repo,
how playback is implemented today, and a phased plan to replace the
currently extracted menu SFX with proper playback from the original
`fstyle` bank (and, later, district SFX from `bil`/`wil`/`ste`).

Research was done by reading source, inspecting files in `data/`, and using
small local scripts. The game binary was not launched for this research.

## Bottom line (current status)

- The game **has no in-game/world SFX playback pipeline** beyond what exists
  for music/radio/intro audio. There is no code that decodes or plays
  effects for weapons, cars, peds, impacts, pickups, etc.
- **Menu UI SFX are played from the sound bank of the original game**
  (`data/audio/fstyle.sdt` + `data/audio/fstyle.raw`):
  - The parser is in `game/sfx.rs`: it reads the 24-byte records of the
    index file, takes the samples of a sound out of the data file and
    decodes them (16-bit signed PCM, or 8-bit unsigned for the cop radio).
  - The sounds of the bank are written to WAV files in the temporary folder
    of the system, one file per sound, and are played with `afplay`
    (fire-and-forget) at the configured SFX volume.
  - The call sites name their sounds (`play_sfx_id(SfxId::MenuUp)`); the
    old file names still work through a compatibility shim.
  - When the bank is not there (an install without the sound banks), the
    extracted WAV files of `data/audio/sfx` are used instead.
- The folder `data/audio/sfx` holds **extracted WAV files that are not part
  of the original game** - they were extracted from the `fstyle` bank by
  hand.  They are byte-identical to the `R` member of each pair of the
  bank (verified by the test `the_sound_of_the_bank_is_the_extracted_sound`),
  so the menus sound the same either way.
- **Cheat codes** are entered **during gameplay** (see `game/cheats.rs` and
  `game/gameplay.rs`: typed letters while playing apply cheats).  The sound
  of the front end (`SFX_FE_CHEAT_R`) is played when a code is recognised,
  in the game and not in a menu.
- Music/radio use `afplay` loops and `radio.rs` streams/segments WAV radio
  tracks (with `ffmpeg`/`ffprobe` helpers in `audio.rs`/`radio.rs`).
- **Original SFX archives exist** in `data/audio/`: `bil.*`, `wil.*`,
  `ste.*`, `fstyle.*` (SDT + RAW).  The bank of the front end is played; the
  banks of the cities are **read** (they are loaded when a sound of a city
  is asked for) and their sounds are **named**, but they are **not played
  yet** - the gameplay code does not ask for them.

## File layout observed

Under `data/audio/`:

| File | Size (observed) | Notes |
|------|------------------|-------|
| `fstyle.sdt` | 432 bytes | 18 records (18 × 24) |
| `fstyle.raw` | 568,120 bytes | 16-bit mono PCM samples concatenated |
| `wil.sdt` | 7,680 bytes | 320 records |
| `wil.raw` | ~5.98 MB | district bank (Downtown-style naming in docs) |
| `bil.sdt` | 7,680 bytes | 320 records |
| `bil.raw` | ~6.00 MB | district bank |
| `ste.sdt` | 7,680 bytes | 320 records |
| `ste.raw` | ~6.00 MB | district bank |

Under `data/audio/sfx/` (the extracted menu SFX; a fallback only - these
files are not part of the original game):

- `sfx_menu_up.wav`, `sfx_menu_down.wav`, `sfx_menu_left.wav`,
  `sfx_menu_right.wav`, `sfx_menu_select.wav`, `sfx_menu_back.wav`,
  `sfx_menu_backspace.wav`
- `SFX_FE_CHEAT_R.wav` (the sound of the cheat; the bank of the original
  game holds it as record 17)
- Also many `Vocals/*.wav` files exist (announcements/voiced lines) — out of
  scope for this SFX plan unless explicitly linked later.

## SDT/RAW format (known + verified)

From community docs and local verification (see also notes below):

- **SDT**: index/directory. Each record is **24 bytes**, six 32-bit
  little-endian fields:
  1. Offset into RAW (bytes)
  2. Length in bytes (audio data length)
  3. Sample rate (Hz)
  4. Loop start (bytes from the beginning of the sound, 0 = none)
  5. Loop end (bytes, 0 = the end of the sound)
  6. `0xFFFFFFFF` (a sentinel; it is there in every record of every bank of
     the original game)
- **RAW**: concatenated **16-bit signed little-endian mono PCM** (no
  per-sound WAV headers). To extract a single sound to WAV, prepend a WAV
  header using sample rate and data length.
- The samples of the **cop radio** are **8-bit unsigned** PCM (silence at
  128).  They are the samples at 5500 Hz - there are 68 of them in every
  district bank and their length in bytes is odd, which shows that they are
  one byte per sample.  Everything else is 16-bit.

Verification (local): parsing `fstyle.sdt` gives 18 entries with sample
rate 22050 Hz and sizes/durations consistent with the extracted
`data/audio/sfx/*.wav` files (same durations/channels/sample widths after
conversion).

### `fstyle` catalogue (parsed)

Parsed from `data/audio/fstyle.sdt` (all 22050 Hz, 16-bit mono PCM length
`size/2` samples):

| # | offset | size | ~duration | Likely mapping (from existing WAV names) |
|---|--------|------|-----------|-------------------------------------------|
| 0 | 0 | 47958 | 1.087s | part of Up pair (L/R related set) |
| 1 | 47958 | 47958 | 1.087s | `sfx_menu_up.wav` (matches duration) |
| 2 | 95916 | 47872 | 1.086s | part of Down pair |
| 3 | 143788 | 47872 | 1.086s | `sfx_menu_down.wav` |
| 4 | 191660 | 23230 | 0.527s | Left pair |
| 5 | 214890 | 23230 | 0.527s | `sfx_menu_left.wav` |
| 6 | 238120 | 22270 | 0.505s | Right pair |
| 7 | 260390 | 22270 | 0.505s | `sfx_menu_right.wav` |
| 8 | 282660 | 17190 | 0.390s | Select/Return pair |
| 9 | 299850 | 17190 | 0.390s | `sfx_menu_select.wav` |
| 10 | 317040 | 14610 | 0.331s | Back/Escape pair |
| 11 | 331650 | 14610 | 0.331s | `sfx_menu_back.wav` |
| 12 | 346260 | 16640 | 0.377s | Type pair |
| 13 | 362900 | 16640 | 0.377s | (no dedicated WAV in `sfx/` today? check repo) |
| 14 | 379540 | 16188 | 0.367s | Backspace pair |
| 15 | 395728 | 16148 | 0.366s | `sfx_menu_backspace.wav` |
| 16 | 411876 | 78122 | 1.771s | Cheat pair |
| 17 | 489998 | 78122 | 1.771s | `SFX_FE_CHEAT_R.wav` present (matches duration/size) |

Notes:
- The pair naming (`_L/_R`) matches the earlier analysis: separate mono
  samples for left/right channels, not a stereo interleaved file.  The
  original game plays both of them at the same time, through the left and
  the right speaker.
- The rebuild plays the **R** member of each pair.  The pairs are not
  byte-identical (the best match of the two waveforms is 9 to 104 samples
  apart), but the R member is the sound that was extracted to the WAV files
  of the front end, so the menus sound as they did before.
- `sfx_menu_pause.wav` was played in `gameplay.rs` when opening the pause
  menu (`play_sfx("sfx_menu_pause.wav")`), but **the file does not exist** in
  `sfx/` - the install has only the eight menu sounds of the table above.
  The pause menu was therefore silent; it now plays the voice snippet
  `freeze.wav` of `data/audio/Vocals` instead.

## District banks (`wil` / `bil` / `ste`)

- Each is 320 SDT records (7,680 bytes). RAW sizes ~6 MB each.
- Local comparison: first **122** records are **byte-identical** across all
  three banks; the first difference is at record **122** (sizes/offsets
  differ per bank in that example). A full catalogue is still needed.
- These banks are the likely source of **in-game/world SFX** (weapons, cars,
  impacts, ambience triggers, etc.), not the menu front-end.  They are not
  used by current code.

### Which bank belongs to which area

The list of the areas is `data/test1.seq` of the original game; it names the
style of every area and every bonus stage:

| Area | Style / bank | Description of `test1.seq` |
|------|---------------|------------------------------|
| 1 | `wil` | City 1 Map (Downtown) |
| 2 | `ste` | City 2 Map (Residential) |
| 3 | `bil` | City 3 Map (Industrial) |
| Bonus A..C | `wil` | City 1 Bonus 1..3 |
| Bonus D..F | `ste` | City 2 Bonus 1..3 |
| Bonus G..I | `bil` | City 3 Bonus 1..3 |

The style of an area has the same name as the bank of the sounds of its
city (`wil.sty` and `wil.sdt`), so the style says which bank belongs to the
area.  The rebuild already knows this: `MapSelection::sound_bank()`
(`game/state.rs`) turns the style of the area into the bank of its sounds,
and the test `every_area_has_a_bank_of_sounds` (`game/tests.rs`) says it for
all three areas and all nine bonus stages.

### The names of the sounds

The banks hold no names - the names live in the tables of the engine.  The
table of the names of the developer (`names/samples.txt` of the SDT player)
is used: the first 320 names are the sounds of the cities (the same list for
`wil`, `ste` and `bil`), the last 18 are the sounds of the front end.  The
table is in the repo now (`game/sfx_names.rs`), so the rebuild can name
every sound of a bank.

The first names of the list:

| # | Name | # | Name |
|---|------|---|------|
| 0 | `SFX_NEAR_CAR_NOISE_1` | 17 | `SFX_WEEDY_HORN` |
| 3 | `SFX_STANDARD_SALOON_ENGINE` | 21 | `SFX_CAR_DAMAGE_1` |
| 9 | `SFX_MODEL_CAR_ENGINE` | 29 | `SFX_AIR_BRAKES` |
| 14 | `SFX_POLICE_SIREN_NORMAL` | 37 | `SFX_COLLISION_CAR_CAR_SOFT` |
| 16 | `SFX_STANDARD_HORN` | 42 | `SFX_BULLET_PED` |

... and the sounds that are used the most: the steps of the feet (194..209,
four for every surface), the explosions (186..188), the weapons (311..319),
the cop radio (69..136, the 8 bit samples).

The catalogue of the sounds the gameplay code may use is `WorldSfx`
(`game/sfx.rs`); the test `the_sounds_of_the_world_have_the_names_of_the_original_game`
says that every sound of the catalogue has the name of the original game, so
the numbers in the catalogue are the right ones.

**What is still missing:** the *when*.  The names say what a sound is, not
which event of the game plays it - that is the part that needs the original
game (or the engine) as evidence.

## How sound is played today (code map)

### Music / radio / intro
- `game/audio.rs`:
  - `MusicTrack` + `music_track()` selects loops per screen.
  - `gtaudio_dir()`, `data_file()`, volume helpers.
  - Loops started/stopped via `ensure_looping_music()` /
    `stop_music_child()` using `afplay -v <gain> ...`.
  - Tracks: `MENU_MUSIC = "D.wav"`, `CREDITS_MUSIC = "A.wav"`,
    `AMBIENT_MUSIC = "12.wav"`, radio files `1.wav`..`11.wav` under
    `GTAudio/`.
  - Car radio uses `radio.rs::Radio` (transmitters, cuts via `ffmpeg`,
    plays via `afplay` segments).
  - Intro movie audio handled separately (the Bink audio of `intro.bik` is
    extracted with ffmpeg to a temp WAV, then `afplay`); the extraction happens
    before the picture starts, so the sound and the picture are in step.

### Menu / UI SFX (current)
- `game/sfx.rs`: the sound banks of the original game.
  - `parse_sdt()` reads the records of an index file (24 bytes each: offset,
    length, sample rate, loop start, loop end, `0xffffffff`).
  - `SoundBank::load()` reads the index file and the data file next to it
    (`fstyle.sdt` + `fstyle.raw`, `wil.sdt` + `wil.raw`, ...).
  - `SoundBank::sample()` takes the samples of a sound out of the data file
    and decodes them: 16-bit signed little endian PCM, or 8-bit unsigned
    (silence at 128) for the cop radio samples at 5500 Hz.
  - `Bank` names the banks of the original game: the front end (`fstyle`) and
    the three cities (`wil`, `ste`, `bil`); `Bank::from_name()` finds the
    bank of a style of an area.
  - `SfxId` names the sounds of the front end and says which record of the
    bank each of them is (the `R` member of the pair, see below).
  - `WorldSfx` is the catalogue of the sounds of the cities: the weapons,
    the explosions, the steps, the engines, the horns, ...  The number of a
    sound is its place in the bank; the three banks of the cities use the
    same numbers.
  - `SfxPlayer` reads a bank when the first sound of it is played (the banks
    of the cities are read only when they are needed) and writes the sounds
    to WAV files in the temporary folder of the system; the files are
    written once and are removed when the game ends.
  - `PlayedSound` says which sound was played (the bank and the number), so
    the tests can see what the game asked for.
- `game/sfx_names.rs`: the names of the sounds of the banks - the 320 names
  of the cities and the 18 names of the front end.
- `game/audio.rs`:
  - `sound_bank_dir()` resolves `data/audio` or `audio` - the folder with
    the banks of the original game.
  - `sfx_dir()` resolves `data/audio/sfx` or `audio/sfx` - the extracted WAV
    files, which are only a fallback.
  - `vocals_dir()` resolves `data/audio/Vocals` or `audio/Vocals` - the
    voice snippets of the peds of the city.
  - `play_sfx_volume(game_root, name, volume)` runs `afplay -v <gain> <path>`
    if the file exists (fire-and-forget); `play_wav(path, volume)` is the
    same for a file with a known path.
  - `GameApp::play_sfx_id(&self, id)` plays a sound of the front end from
    the bank (or from the extracted WAV file when the bank is not there);
    `GameApp::play_sfx(&self, name)` is the compatibility shim for the old
    file names; `GameApp::play_vocal(&self, name)` plays a snippet of
    `audio/Vocals`.
  - `GameApp::play_world_sfx(&self, sound)` plays a sound of the city the
    player is in (the bank comes from `MapSelection::sound_bank()`).  It is
    the way the gameplay code will play the sounds of the world; it is not
    called yet.
- `game/menu.rs`, `game/area_map.rs`, `game/gameplay.rs`: calls like
  `play_sfx_id(SfxId::MenuUp)`, `play_sfx_id(SfxId::MenuDown)`,
  `play_sfx_id(SfxId::MenuSelect)`, `play_sfx_id(SfxId::MenuBack)`,
  `play_sfx_id(SfxId::MenuBackspace)`.
- `game/gameplay.rs`: plays the voice snippet `freeze.wav` of
  `data/audio/Vocals` when opening the pause menu (Escape in gameplay).
  The original game has no sound file for it - `sfx_menu_pause.wav` does
  not exist in the data - so the pause menu was silent until now.
- The menus of a running game (the pause menu, the map of the area, the
  options) pause the world: `music_track(screen, movie_playing,
  game_active)` returns `MusicTrack::Paused` for them while a game is
  running, so the city ambience (or the radio of the car) stops while a
  menu is open.  The sounds come back when the player resumes the game;
  the transmitter of the radio station is paused as well, so the radio
  picks the track up where it had got to instead of jumping ahead.
- Settings: SFX volume is `settings.sfx_vol` (manager scale 0..127).

### Cheats (important)
- `game/cheats.rs`: buffers typed alphabetic chars, matches codes
  (`GODOFGTA`, `DANISGOD`, `MUCHCASH`, `IAMDAVEJ`, `DAVEMOON`, `VOLTFEST`,
  `FLAMEON`, `BUCKFAST`, `NEKKID`, `LASVEGAS`, `SCHURULZ`, `RSJABBER`,
  `HUNSRUS`, `NOMORECHEATING`), applies the effects via `CheatState::apply()`.
- `game/gameplay.rs`: during gameplay reads typed chars via
  `typed_chars_this_frame(ui)` and hands them to
  `GameApp::apply_typed_cheats(&chars)`.  That method feeds the letters to
  `cheat_buffer.push(ch)`, plays `SfxId::Cheat` when a code completes and
  applies the code to `renderer.player_mut()`.
- `fstyle` holds the cheat sound in records 16 (`SFX_FE_CHEAT_L`) and 17
  (`SFX_FE_CHEAT_R`); the rebuild plays record 17.
- The sound is played in the **gameplay/in-game** context (where the
  cheats are entered), not in the menus.  It is played when a code is
  recognised, not on every letter of the code.

## Gaps and risks

1. **Stereo/dual-mono handling.** `fstyle` provides L/R pairs as separate
   mono samples; the original game plays both of them at the same time,
   through the left and the right speaker.  The rebuild plays the `R` member
   of each pair, which is the sound that was extracted to the WAV files of
   the front end, so the menus sound as they did before.  Writing a stereo
   WAV (the `L` sample in the left channel, the `R` sample in the right
   channel) would be the faithful thing to do and is a small change; it is
   not done yet.
2. **`sfx_menu_pause.wav` provenance.** The original game has no sound for
   the pause menu; the rebuild plays the voice snippet `freeze.wav` of
   `data/audio/Vocals` instead.  Nothing to map in the banks.
3. **No SFX mixing/priority system.** `afplay` spawns are fire-and-forget;
   overlapping sounds are allowed but uncontrolled (no volume ducking,
   limits, or 3D/pan except not applicable to UI).  Acceptable for menu
   SFX, but world SFX will need better design: the city has many sounds at
   the same time (footsteps, gunshots, the voices of the peds), and one
   `afplay` process per sound does not scale.  Phase 4 needs a real audio
   backend with a mixer.
4. **District SFX not played yet.** The banks of the cities are read and
   their sounds are named (`game/sfx_names.rs`), and the catalogue of the
   sounds the gameplay code may use is `WorldSfx` (`game/sfx.rs`), but the
   gameplay code does not ask for a sound yet.  What is missing is the *when*:
   which event of the game plays which sound (that needs the original game
   or the engine as evidence), and the playback of many sounds at the same
   time (see the gap above).
5. **The banks of the cities are big.** Each of them is ~6 MB of samples;
   the player keeps the banks it has read in the memory (up to ~18 MB for the
   three cities plus the front end).  The sounds of the cities are read when
   they are needed, so a game that stays in one city reads one of them.

Solved since this document was written:

- The `fstyle`/SDT decoder is in Rust now (`game/sfx.rs`) and the menu SFX
  are played from the bank of the original game.
- The cheat SFX is played when a cheat code is recognised during gameplay.
- The banks of the cities are read as well: the player loads a bank when a
  sound of it is asked for, and `MapSelection::sound_bank()` says which bank
  belongs to which area.
- The sounds of the banks have their names (`game/sfx_names.rs`), so the
  sound of a record can be named in the log and in the file name.

## Process: make SFX part of every new feature

This is the key guardrail so sounds don’t get “forgotten” when implementing
new gameplay (e.g. drivable cars).

### 1. Add an Audio/SFX section to every feature plan/PR

Before a feature is considered done, its plan or PR should include:

```md
## Audio / SFX
- [ ] Events identified (original behaviour / RE / observation)
- [ ] Bank/entry mapped, or marked `unknown` with tracking issue
- [ ] Semantic sound event emitted from gameplay/simulation code
- [ ] Playback implemented (one-shot / loop / 3D / pan / volume as needed)
- [ ] Manual smoke test: audible, correct trigger, no spam, stops correctly
- [ ] Deferred sounds listed explicitly (not silently omitted)
```

Rule: **done = implemented, or explicitly deferred with a tracked gap**.
“No sound yet” must be visible in the plan/doc, not hidden in chat.

### 2. Separate “game event” from “sound file”

Do not scatter `play(bank, index)` calls through gameplay code. Emit semantic
events and resolve them centrally in the audio layer:

```rust
// gameplay/simulation emits intent
audio.emit(SoundEvent::CarEngineStart { car: id });
audio.emit(SoundEvent::CarCollision { car: id, severity });
audio.emit(SoundEvent::CarHorn { car: id, on: true });

// audio layer resolves intent -> bank entry / loop handle
```

Benefits: one place to update when the real SDT entry is found; easier to
test (assert events emitted without running `afplay`).

### 3. Build and maintain an SFX catalog

For district banks (`wil/bil/ste`, 320 records each), maintain a catalog
(e.g. `docs/sfx-catalog.md` or CSV) with columns:

`bank, index, offset, size, sample_rate, duration, loop_start, loop_end,
description, used_by, evidence, confidence`

The **evidence** column matters: “sounds like horn” is low confidence;
“Ghidra call/site plays sound ID Y” or “matches observed original behaviour”
is high confidence. Do not bake guesses into code as facts.

### 4. Use an original-behaviour audio matrix for gameplay features

For a feature like drivable cars, write candidate events up front and confirm
them against the original before/while implementing:

| Candidate event | Trigger | Type | Original evidence | Bank/entry | Status |
|---|---|---|---|---|---|
| Engine idle/loop | car on/in gear | loop, pitch/rpm? | RE/TBD | unknown | deferred |
| Engine rev | throttle | loop param | RE/TBD | unknown | deferred |
| Door/enter/exit | enter/exit | one-shot | RE/TBD | unknown | deferred |
| Collision | impact severity | one-shot | RE/TBD | unknown | deferred |
| Skid/brake | traction loss | loop/one-shot | RE/TBD | unknown | deferred |
| Horn | horn input | loop while held? | RE/TBD | unknown | deferred |
| Explosion/fire | car destroyed | one-shot/loop | RE/TBD | unknown | deferred |

Label unconfirmed items as candidates. Confirm with Ghidra/REA when possible.

### 5. Make gaps visible

When an event is known but unmapped, make it explicit (debug log once, or a
tracked `UnknownMapped`/placeholder event), and record it in the feature doc
or `sfx-plan.md`. Silent omission is the failure mode to avoid.

### 6. Ask the Ghidra/REA agent for audio mapping

For features with complex audio (cars, weapons, peds), RE questions should
include: sound ID -> event mapping, playback parameters (volume, pitch,
loop, pan/distance), and which bank (`bil/wil/ste`/`fstyle`/shared) is used.

## Plan

### Phase 0 — Documentation and bookkeeping (this document)
- Add this file (`docs/sfx-plan.md`).
- Add the “SFX part of every new feature” process (this section).
- Update `docs/development-practices.md` / `README.md` notes later if desired
  (optional).

### Phase 1 — `fstyle` reader + play from original bank (menu SFX) — **done**
Goal: replace extracted `data/audio/sfx/sfx_menu_*.wav` usage with playback
from `data/audio/fstyle.sdt` + `data/audio/fstyle.raw` (or a cached decode),
while keeping behaviour the same.

What was done:
1. **The SFX archive parser** is `game/sfx.rs`:
   - `parse_sdt()` reads the records of the index file (24 bytes each:
     offset, length, sample rate, loop start, loop end, `0xffffffff`).
   - `SoundBank::load()` reads the index file and the data file next to it
     and refuses a file that is not a bank of the original game.
   - `SoundBank::sample()` reads the PCM chunk out of the data file and
     validates the bounds; the 8-bit unsigned samples of the cop radio are
     widened to 16 bit.
2. **The menu sound mapping** is `SfxId::fstyle_entry()`; the `R` member of
   each pair is played (the one that was extracted to the WAV files of the
   front end):
   - Up 0/1 → record 1, Down 2/3 → 3, Left 4/5 → 5, Right 6/7 → 7,
     Select 8/9 → 9, Back/Escape 10/11 → 11, Type 12/13 → 13,
     Backspace 14/15 → 15, Cheat 16/17 → 17.
3. **Playback strategy**: Option A/B — the sounds are decoded from the bank,
   written to WAV files in the temporary folder of the system (one file per
   sound, written once) and played with `afplay -v <gain> <file>`.  The files
   are removed when the game ends.
4. **Integration**: `GameApp::play_sfx_id(SfxId::..)` plays a sound of the
   bank; `GameApp::play_sfx(name)` is the compatibility shim for the old
   file names; the call sites of the menus name their sounds now.
5. **Verification**: the test `the_sound_of_the_bank_is_the_extracted_sound`
   reads the bank of the install and compares every sound with the WAV file
   it was extracted to - they are byte-identical, so the menus sound exactly
   as they did before.  The extracted WAV files stay as a fallback for an
   install without the sound banks.
6. **`sfx_menu_pause.wav`**: the original game has no sound for the pause
   menu; the rebuild plays the voice snippet `freeze.wav` instead.  Nothing
   to map in the banks.

Still open: playing the `L` and the `R` member of a pair at the same time
(stereo), see the gaps above.

### Phase 2 — Cheat SFX in gameplay — **done**
Goal: play the cheat feedback sound when cheats are used, **in gameplay
context** (not menu).

What was done:
1. **The trigger**: `GameApp::apply_typed_cheats(&chars)` in
   `game/gameplay.rs` feeds the typed letters to the cheat buffer; when a
   code completes it plays `SfxId::Cheat` and applies the code to the
   player and to the world.  The sound is played in the game, where the
   cheats are entered, and not in the menus.
2. **The sound** is record 17 of the `fstyle` bank (`SFX_FE_CHEAT_R`), played
   through the same path as the sounds of the menus.
3. **The volume** is `settings.sfx_vol`, the same as the other sounds.
4. The sound is played when a code is recognised, not on every letter of
   the code, so typing a code does not spam the sound.

### Phase 3 — District SFX catalogue (research) — **partly done**
Goal: understand `wil`/`bil`/`ste` contents and map to game events.

What was done:
1. **The names of the sounds** are in the repo (`game/sfx_names.rs`): the 320
   names of the cities (the same list for the three banks) and the 18 names
   of the front end.  Every sound of a bank can be named.
2. **The banks are read**: `SfxPlayer` loads a bank when a sound of it is
   asked for, and `MapSelection::sound_bank()` says which bank belongs to
   which area (and to which bonus stage).
3. **The catalogue of the sounds** the gameplay code may use is `WorldSfx`
   (`game/sfx.rs`) - the weapons, the explosions, the steps of the feet, the
   engines, the horns, the sirens, the collisions, ...  A test says that
   every sound of the catalogue has the name of the original game.

What is still open:
1. Build a tooling script (e.g. under `tools/` or a one-off Python script
   kept locally) to dump all 320 records per bank to WAV files in a temp
   folder for listening.
2. Compare banks: record which entries differ from the shared 122-prefix
   set and label by sound type.
3. Cross-reference with original engine behaviour (Ghidra/REA notes) to map
   sound IDs to events (weapon fire, reload, car engine, horn, explosion,
   ped reactions, pickups, etc.).  **This is the open part:** the names say
   what a sound is, not which event plays it.
4. Document results in `docs/game-re.md` or a new `docs/sfx-re.md`.

### Phase 4 — In-game/world SFX playback (implementation)
Goal: play world SFX during gameplay.

Tasks:
1. Choose an audio backend strategy:
   - Short SFX: `afplay` per sound is brittle for many/overlapping sounds;
     consider `rodio` (Rust) for mixing, or a small native approach. This
     is a larger design change.
   - Looped/environmental sounds: different model (start/stop handles).
2. Define a `SoundEvent`/request API in the renderer/game loop (e.g. emit
   events from `combat.rs`, `traffic.rs`, `player.rs`, pickups).
3. Implement playback for high-value events first (gunshots, explosions,
   car crash/horn, damage, pickups) using mapped `bil`/`wil`/`ste` entries.
4. Respect SFX volume and mute rules; ensure no playback when appropriate
   (e.g. some screens paused?).

### Phase 5 — Polish and cleanup
- The extracted WAVs of `data/audio/sfx/` stay as a fallback for an install
  without the sound banks; they are not part of the original game anyway.
- Tests are in place: the reading of the records of an index file, the
  bounds of the data file, the decoding of the 8-bit samples, the mapping of
  the sounds to the records of the bank, the WAV header, the sound of the
  cheat and the names of the old WAV files, the names of the sounds of the
  banks, the catalogue of the sounds of the cities and the bank of every
  area.
- `README.md` / `development-practices.md` mention the new SFX flow.

## Open questions

- Exact mapping of the remaining `fstyle` pairs to in-game menu actions
  beyond the current extracted set (the type sound is not used yet; the
  original game plays it when a letter is typed).
- Whether to support L/R stereo playback for the sounds of the front end
  (the original game plays both members of a pair at the same time).
- Long-term audio backend for many simultaneous world SFX (afplay will not
  scale well).
- Which event of the game plays which sound of the cities (the names are
  known, the triggers are not).
- The loop points of the banks: 184 of the 320 sounds of a city have them
  (the engines, the sirens, the machines of the industrial area).  The
  rebuild reads them but does not use them yet - a loop needs a playback
  that can stop again.

## References (in repo)

- `src/game/sfx.rs` — the sound banks of the original game (SDT/RAW parser,
  the sounds of the front end, the catalogue of the sounds of the cities,
  the WAV writer)
- `src/game/sfx_names.rs` — the names of the sounds of the banks
- `src/game/audio.rs` — music, radio, `play_sfx_id`, `play_sfx_volume`,
  `sfx_dir`, `sound_bank_dir`
- `src/game/menu.rs` — menu SFX call sites
- `src/game/gameplay.rs` — pause SFX, cheat typing/apply flow
- `src/game/cheats.rs` — cheat codes and buffer
- `src/radio.rs` — WAV duration parsing, ffmpeg/ffprobe helpers
  (useful patterns)
- `data/audio/fstyle.sdt`, `data/audio/fstyle.raw`
- `data/audio/wil.sdt|raw`, `bil.sdt|raw`, `ste.sdt|raw`
- `data/audio/sfx/*.wav`, `data/audio/SFX_FE_CHEAT_R.wav`
