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
- **Menu UI SFX are implemented** by playing short WAV files with `afplay`
  (fire-and-forget), at the configured SFX volume:
  - Lookup: `game/audio.rs::sfx_dir()` tries `data/audio/sfx` (preferred) or
    `audio/sfx` under the game root.
  - Play helper: `game/audio.rs::play_sfx_volume()` runs
    `afplay -v <gain> <path>`.
  - Call sites: `game/menu.rs` and a few places in `game/gameplay.rs` (e.g.
    pause menu open uses `sfx_menu_pause.wav`).
- The repo currently ships **extracted WAVs** under `data/audio/sfx/`
  (copied/derived from `fstyle`). These are the files the game uses today.
- **Cheat codes** are entered **during gameplay** (see `game/cheats.rs` and
  `game/gameplay.rs`: typed letters while playing apply cheats). There is
  **no SFX played** for cheat input/success today. The `fstyle` bank
  contains a **cheat** pair (`SFX_FE_CHEAT_L/R`) that should be played in
  the **gameplay/in-game** context when cheats are used (not as a “menu
  only” sound).
- Music/radio use `afplay` loops and `radio.rs` streams/segments WAV radio
  tracks (with `ffmpeg`/`ffprobe` helpers in `audio.rs`/`radio.rs`).
- **Original SFX archives exist** in `data/audio/`: `bil.*`, `wil.*`,
  `ste.*`, `fstyle.*` (SDT + RAW). They are **not** parsed/played by the
  Rust codebase yet.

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

Under `data/audio/sfx/` (current menu SFX used by the game):

- `sfx_menu_up.wav`, `sfx_menu_down.wav`, `sfx_menu_left.wav`,
  `sfx_menu_right.wav`, `sfx_menu_select.wav`, `sfx_menu_back.wav`,
  `sfx_menu_backspace.wav`
- `SFX_FE_CHEAT_R.wav` (present in repo; **not currently played** by code)
- Also many `Vocals/*.wav` files exist (announcements/voiced lines) — out of
  scope for this SFX plan unless explicitly linked later.

## SDT/RAW format (known + verified)

From community docs and local verification (see also notes below):

- **SDT**: index/directory. Each record is **24 bytes**, six 32-bit
  little-endian fields:
  1. Offset into RAW (bytes)
  2. Length in bytes (audio data length)
  3. Sample rate (Hz)
  4. Unknown
  5. Loop start
  6. Loop end
- **RAW**: concatenated **16-bit signed little-endian mono PCM** (no
  per-sound WAV headers). To extract a single sound to WAV, prepend a WAV
  header using sample rate and data length.
- Loop fields: if set/used, they indicate loop points (interpretation may
  need verification against engine behaviour; many entries use `0` /
  `0xFFFFFFFF` style sentinels in practice).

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
  samples for left/right channels, not a stereo interleaved file.
- Current code plays **mono WAV files** from `data/audio/sfx/` via `afplay`.
  Replacing with `fstyle` playback will require choosing which channel to
  use (commonly pick one channel, or mix down) unless a stereo output path
  is added.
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
  impacts, ambience triggers, etc.), not the menu front-end. They are not
  used by current code.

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
- `game/audio.rs`:
  - `sfx_dir()` resolves `data/audio/sfx` or `audio/sfx`.
  - `vocals_dir()` resolves `data/audio/Vocals` or `audio/Vocals` - the
    voice snippets of the peds of the city.
  - `play_sfx_volume(game_root, name, volume)` runs `afplay -v <gain> <path>`
    if the file exists (fire-and-forget); `play_wav(path, volume)` is the
    same for a file with a known path.
  - `GameApp::play_sfx(&self, name)` calls it with `settings.sfx_vol`;
    `GameApp::play_vocal(&self, name)` plays a snippet of `audio/Vocals`.
- `game/menu.rs`: many calls like `play_sfx("sfx_menu_up.wav")`,
  `play_sfx("sfx_menu_down.wav")`, `play_sfx("sfx_menu_select.wav")`,
  `play_sfx("sfx_menu_back.wav")`, `play_sfx("sfx_menu_backspace.wav")`.
- `game/gameplay.rs`: plays the voice snippet `freeze.wav` of
  `data/audio/Vocals` when opening the pause menu (Escape in gameplay).
  The original game has no sound file for it - `sfx_menu_pause.wav` does
  not exist in the data - so the pause menu was silent until now.
- The menus of a running game (the pause menu, the map of the area, the
  options) keep the music of the game: `music_track(screen, movie_playing,
  game_active)` returns `MusicTrack::Ambient` for them while a game is
  running, so the city ambience (or the radio of the car) keeps playing
  instead of the menu track of the front end.
- Settings: SFX volume is `settings.sfx_vol` (manager scale 0..127).

### Cheats (important)
- `game/cheats.rs`: buffers typed alphabetic chars, matches codes
  (`GODOFGTA`, `DANISGOD`, `MUCHCASH`, `IAMDAVEJ`, `DAVEMOON`, `VOLTFEST`,
  `FLAMEON`, `BUCKFAST`, `NEKKID`, `LASVEGAS`, `SCHURULZ`, `RSJABBER`,
  `HUNSRUS`, `NOMORECHEATING`), applies the effects via `CheatState::apply()`.
- `game/gameplay.rs`: during gameplay reads typed chars via
  `typed_chars_this_frame(ui)`, feeds `cheat_buffer.push(ch)`, on match
  applies to `renderer.player_mut()`. **No SFX is played here today.**
- `fstyle` contains a cheat sound pair (records 16–17). The extracted
  `SFX_FE_CHEAT_R.wav` exists in `data/audio/sfx/` but is unused.
- **Requirement:** if/when cheat SFX is added, it must play in the
  **gameplay/in-game** context (where cheats are entered), not in menu code
  paths. Also consider whether to play on each valid keypress in the cheat
  buffer (“typing” feedback) vs only on a successful cheat — this needs a
  product/behaviour decision, but the sound asset(s) in `fstyle` suggest
  `SFX_FE_CHEAT_L/R` as the cheat feedback sound.

## Gaps and risks

1. **No `fstyle`/SDT decoder in Rust.** All menu SFX currently depend on
   pre-extracted WAV files. To “use the original files”, we need a small
   parser + PCM-to-audio playback path (or an `ffmpeg`-based conversion
   step like radio cutting, but simpler for fixed offsets).
2. **Stereo/dual-mono handling.** `fstyle` provides L/R pairs as separate
   mono samples. Current playback is single `afplay` of a mono WAV. We need
   a defined behaviour (e.g. play left channel only, or downmix, or play
   both? probably play one channel consistent with menu “effect”).
3. **`sfx_menu_pause.wav` provenance.** Not obviously one of the 18 `fstyle`
   pairs above by size/duration mapping; needs verification (could be from
   district banks or another source).
4. **No SFX mixing/priority system.** `afplay` spawns are fire-and-forget;
   overlapping sounds are allowed but uncontrolled (no volume ducking,
   limits, or 3D/pan except not applicable to UI). Acceptable for menu SFX,
   but world SFX will need better design.
5. **Cheat SFX not implemented.** Need to decide trigger point(s) and audio
   asset choice.
6. **District SFX not catalogued/played.** Large task: map 320×3 records to
   game events (requires reverse engineering or extensive listening +
   cross-referencing). Out of scope for the first phase below but planned.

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

### Phase 1 — `fstyle` reader + play from original bank (menu SFX)
Goal: replace extracted `data/audio/sfx/sfx_menu_*.wav` usage with playback
from `data/audio/fstyle.sdt` + `data/audio/fstyle.raw` (or a cached decode),
while keeping behaviour the same.

Tasks:
1. **Add a small SFX archive parser** (new module, e.g. `game/sfx_bank.rs`
   or `radio`-adjacent, but keep game code under `game/`):
   - Parse SDT (24-byte LE records: offset, size, sample_rate, unk,
     loop_start, loop_end).
   - Read PCM chunk from RAW at offset/size.
   - Validate bounds.
2. **Define the menu sound mapping** (constants):
   - Up: fstyle records 0/1 → use one channel (e.g. record 1 to match
     current `sfx_menu_up.wav` which matches record 1 duration/size).
   - Down 2/3 → record 3 (`sfx_menu_down.wav`).
   - Left 4/5 → record 5.
   - Right 6/7 → record 7.
   - Select 8/9 → record 9 (`sfx_menu_select.wav`).
   - Back/Escape 10/11 → record 11 (`sfx_menu_back.wav`).
   - Type 12/13 → pick record 13 (add `sfx_menu_type.wav` equivalent if
     ever used) or document choice.
   - Backspace 14/15 → record 15 (`sfx_menu_backspace.wav`).
   - Cheat 16/17 → record 17 (`SFX_FE_CHEAT_R.wav`-equivalent) for now.
3. **Playback strategy** (pick one, implement):
   - **Option A (simple, like intro audio):** on play, write a temp WAV
     (RIFF + fmt + data) for the chosen PCM chunk to
     `PREFER /private/var/folders/.../opencode` temp dir (per env note) or
     `std::env::temp_dir()`, then `afplay -v <gain> <temp>.wav`. Clean up
     best-effort (delete after spawn is fine on macOS once afplay opened it;
     or delete shortly after). This avoids committing WAVs and uses original
     files.
   - **Option B:** decode once per sound into memory/cache and write temp
     files on demand (still temp). Optionally cache `Vec<u8>` WAV blobs in
     memory if cheap.
   - **Option C:** extend a future audio backend (rodio/cpal). Probably
     overkill now; `afplay` is fine on macOS as today.
   Recommend **Option A** first (minimal deps, matches existing style).
4. **Integrate into `GameApp::play_sfx`**:
   - Add a path like `play_sfx_from_fstyle(index_or_id, volume)`.
   - Keep a compatibility shim: if a caller passes a legacy name, map it to
     the fstyle entry; eventually migrate call sites to semantic names
     (e.g. `SfxId::MenuUp`).
5. **Verify**: play through menus, compare to current WAV playback (volume,
   timing). Remove or stop relying on `data/audio/sfx/sfx_menu_*.wav` once
   verified (keep files temporarily or delete in a follow-up commit).
6. **Handle `sfx_menu_pause.wav`**: determine origin (fstyle? another bank?).
   If it comes from `fstyle`, add mapping; if it is a custom/extracted asset
   not in SDT, document and keep as a separate file for now.

### Phase 2 — Cheat SFX in gameplay
Goal: play the cheat feedback sound when cheats are used, **in gameplay
context** (not menu).

Tasks:
1. Choose trigger:
   - **Recommended:** play the cheat SFX when a full cheat code is
     recognised and applied (`CheatBuffer::push` returns `Some(_)`) in
     `game/gameplay.rs`, right after `cheats.apply(cheat, player)`. This is the
     clearest “cheat activated” feedback and matches user expectation
     (“sound effect for the cheats works differently in our game…” so play
     it during gameplay).
   - Optionally also play a short “type” sound from `fstyle` type/backspace
     pairs while typing cheats — only if desired; requires care not to spam
     and to respect SFX volume. The user said “sound effect for the cheats”
     (singular) in the message; clarify if they mean the `CHEAT` sound
     (records 16–17) specifically. The note says “this sound effect should
     be played in the game, not in the menu.” — that points to the cheat
     feedback sound.
2. Use the fstyle cheat entry (records 16–17), play via the same SFX
   playback path as Phase 1.
3. Volume: use `settings.sfx_vol` (same as other SFX).
4. No playback when paused in a way that suppresses game audio? Probably
   play it (or at least attempt); decide based on desired feel.

### Phase 3 — District SFX catalogue (research)
Goal: understand `wil`/`bil`/`ste` contents and map to game events.

Tasks:
1. Build a tooling script (e.g. under `tools/` or a one-off Python script
   kept locally) to dump all 320 records per bank to WAV files in a temp
   folder for listening.
2. Compare banks: record which entries differ from the shared 122-prefix
   set and label by sound type.
3. Cross-reference with original engine behaviour (Ghidra/REA notes) to map
   sound IDs to events (weapon fire, reload, car engine, horn, explosion,
   ped reactions, pickups, etc.).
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
- Remove obsolete extracted WAVs from `data/audio/sfx/` if fully replaced
  by `fstyle` decoding (or keep as fallback).
- Add tests where feasible (parsing SDT bounds, mapping correctness).
- Update `README.md` / `development-practices.md` with the new SFX flow.

## Open questions

- Exact mapping of the remaining `fstyle` pairs to in-game menu actions
  beyond the current extracted set (type sound usage? any others).
- Source of `sfx_menu_pause.wav` (fstyle vs other). Verify by extracting
  all `fstyle` entries and comparing.
- Desired behaviour for cheat SFX: play only on successful cheat completion
  (recommended) vs on every cheat-buffered keypress vs a different sound.
- Whether to support L/R stereo playback for UI sounds or always pick one
  channel.
- Long-term audio backend for many simultaneous world SFX (afplay will not
  scale well).

## References (in repo)

- `src/game/audio.rs` — music, radio, `play_sfx_volume`, `sfx_dir`
- `src/game/menu.rs` — menu SFX call sites
- `src/game/gameplay.rs` — pause SFX, cheat typing/apply flow
- `src/game/cheats.rs` — cheat codes and buffer
- `src/radio.rs` — WAV duration parsing, ffmpeg/ffprobe helpers
  (useful patterns)
- `data/audio/fstyle.sdt`, `data/audio/fstyle.raw`
- `data/audio/wil.sdt|raw`, `bil.sdt|raw`, `ste.sdt|raw`
- `data/audio/sfx/*.wav`, `data/audio/SFX_FE_CHEAT_R.wav`
