# gta2-rs

Rust rebuild of GTA2 (1999) — gameplay, rendering, and engine-faithful mechanics.
Some new features, like mouse support, added.

> **This repository contains the code only.**  The data of the original game
> (the maps, the music, the pictures of the front end) is copyrighted by
> DMA Design / Rockstar Games and is *not* part of this repository.  The game
> needs an install of GTA2 to run; see [Running the game](#running-the-game).

## Project Structure

```
gta2-rs/
├── src/                     # All Rust source
│   ├── bin/gta2.rs          # The entry point of the game
│   ├── game/                # The game itself, split by subsystem
│   ├── renderer/            # The map renderer, split by subsystem
│   ├── map.rs  sty.rs  ...  # The parsers of the original formats
│   └── ...
├── assets/
│   └── icon.png             # The artwork of the window and of the dock
├── docs/                    # Documentation
│   ├── game-re.md           # GTA2 game engine RE notes
│   ├── manager-re.md        # GTA2 Manager RE notes (archived)
│   ├── development-practices.md # Project conventions
│   └── frontend-backgrounds-plan.md, fonts-plan.md, sfx-plan.md
├── examples/                # Small tools that poke at the game data
├── tools/                   # Helper scripts
├── Cargo.toml  Cargo.lock
└── target/                  # Cargo build output (not committed)
```

The game data of an install of GTA2 lives outside this repository:

```
GTA2/                        # the install of the original game
├── data/                    # wil.gmp, wil.sty, wil.scr, e.gxt, frontend/, ...
└── player/                  # The save slots and the high scores
```

## Running the game

The game needs an install of GTA2 - the `data/` directory with `wil.gmp`,
`wil.sty`, `wil.scr`, the `.gxt` files and the pictures of the front end.
It is found in this order:

1. `--game-root DIR` - an explicit path on the command line
2. the `GTA2_GAME_ROOT` environment variable
3. the `game_root` key of `gta2.toml`
4. the directory the game was started in (with `data/`, `GTA2/` or `GTA 2/`
   inside)
5. `~/Games/GTA2` and `~/GTA2` - the places the original game is usually
   installed in

So, with the game data in `~/Games/GTA2`:

```sh
cargo run --release --bin gta2
```

or, with the path spelled out:

```sh
cargo run --release --bin gta2 -- --game-root ~/Games/GTA2
```

The settings of the game are written to `gta2.toml` in the working directory
(or next to the game when the game was started from somewhere else); the
`game_root` key in it names the install:

```toml
[game]
game_root = "/Users/you/Games/GTA2"
```

### The intro movie

The game plays the intro movie of the original game - the Bink movies in
`data/movie/` (`preintro.bik` when the install has it, then `intro.bik`) - at
the start.  They are decoded with `ffmpeg`, which knows the Bink video and
the Bink audio, so no extra decoder is needed; when `ffmpeg` is not
installed, the movie is skipped and the game starts at the title screen.
ESC or ENTER skips the movie.

### The sounds of the front end

The sounds of the menus come from the sound bank of the original game -
`data/audio/fstyle.sdt` (the index of the sounds) and `data/audio/fstyle.raw`
(the samples themselves).  The rebuild reads the bank and plays the sounds at
the volume of the audio settings through its own **mixer**: any number of
sounds can play at the same time.  The mixer plays sound effects only;
music and radio are separate and have a volume of their own.  The sound of
a cheat code is played when the code is recognised while the game is
running.

When no audio device can be opened - or the bank is not there - the sound
that was extracted to a WAV file in the temporary folder of the system (or,
as a last resort, in `data/audio/sfx`, which is **not** part of the
original game) is played another way, if that works.

The sound effects and the music can have different volumes
(`sfx_vol` / `cd_vol` in `gta2.toml`, both 0..=127).

### The sounds of the cities

The sounds of the world - the shots, the explosions, the steps, the voices
of the peds - are in the three banks of the cities: `data/audio/wil.sdt` and
`data/audio/wil.raw` (Downtown), `ste` (Residential) and `bil` (Industrial).
The three banks share their numbers, so the same number is the same sound in
every city; only the samples of the sounds that belong to a city are
different in each of them.  The rebuild reads the banks of the cities and
knows the name of every sound.

The sounds played are:

- **Steps of the feet**: which sound a step makes depends on the
  *surface group* of the tile under the ped (`SPEC` in the style file
  of the city), which names the material.  Concrete floors play concrete
  steps; grass, dirt and gravel play grass/gravel steps; metal,
  electrified and metal walls play metal steps; wood plays wooden
  steps; a tile in no group counts as concrete; one of four variants
  of a step is picked per step.  A ped that stands on water - which in
  this rebuild kills - takes no step; a ped in a car takes no steps.
- **Weapons** (all guns): the pistol and the dual pistol, the machine
  gun, the silenced machine gun, the shotgun, the rocket launcher, the
  flame thrower and the electro gun each make their own sound when
  fired; one sound per pull, however many pellets or shots.  Flame
  thrower shots show flames (the flame sprites of the explosions); the
  molotov and the grenade make no sound when they are thrown; the
  rest are silent for now.
- **Explosions**: an explosion (rocket, grenade, car, ...); a thrown
  molotov landing; plays `SFX_SML_EXPLOSION`.
- **A punch that hits** a ped.

The other sounds of the world (hits, impacts, peds, engines, sirens,
pickups, ...) are in the banks and are named (`sfx_names`), but not
played yet.

### When the game cannot find the data

If none of the places above has the data of the original game - the game
was downloaded and the install is somewhere else, or the install was moved
since the last start - the game asks where GTA2 is installed:

* the path can be typed into the field (a `~` stands for the home
  directory),
* **Browse…** opens the folder dialog of the system,
* the usual install directories are offered as shortcuts.

The folder is checked for the `data/` directory, written to `gta2.toml` and
remembered, so the question is asked only once.

### Game Controls
- **Title screen**: Enter on **PLAY** → Intro → **START PLAY IN AREA** → Enter
- **In-game**: WASD/Arrow keys to move, Mouse to aim, Enter to enter car, ESC for settings
- **ESC in-game**: Opens integrated settings (Text/Language, Video, Audio, Controls with key rebinding)

## Build

```sh
cargo build --release --bin gta2        # builds to target/release/gta2
```

The built game is copied to the root of the repository as `gta2` (the file is
not committed), or installed somewhere else with `./install.sh <dir>`.

> The copy goes through a temporary name on purpose: a plain `cp` writes into
> the existing inode and macOS may then refuse to execute the file with
> *SIGKILL (Code Signature Invalid)*. Renaming gives the file a fresh inode.

## Tests

```sh
cargo test                    # everything
cargo test --lib              # the unit tests of the library
```

The tests of the game read the data of the original game, so they need an
install of GTA2 - the same one the game itself uses:

```sh
GTA2_GAME_ROOT=~/Games/GTA2 cargo test
```

The tests of the parsers and of the renderer are skipped when the data is not
there.

### Dependencies

The dependencies of the game are checked for known vulnerabilities with
[cargo-audit](https://rustsec.github.io/cargo-audit/):

```sh
cargo audit
```

The advisories that are accepted are listed in `.cargo/audit.toml`, with the
reason why they are accepted.  The check runs in the CI as well.

## Settings File (`gta2.toml`)

The game uses `gta2.toml` for persistent settings - in the working
directory, or next to the game when it was started from somewhere else:

```toml
[option]
language = "e"    # single char: e f g s j i r  (original Option\Language REG_SZ)
text_speed = 3    # 1..=5, 3 = default          (original Option\text_speed REG_DWORD)

[control]
"0" = 200  # forward   (DIK_UP)      — mirrors Control\"0" REG_DWORD
"1" = 208  # back      (DIK_DOWN)
"2" = 203  # left      (DIK_LEFT)
"3" = 205  # right     (DIK_RIGHT)
"4" = 29   # attack    (DIK_LCONTROL / "ctrl")
"5" = 28   # enter car (DIK_RETURN)
"6" = 57   # jump      (DIK_SPACE)
"7" = 44   # prev weapon (DIK_Z)
"8" = 45   # next weapon (DIK_X)
"9" = 15   # special   (DIK_TAB)
"10" = 56  # special 2  (DIK_LALT)
"11" = 56  # special 2  (DIK_LALT)

[sound]
cd_vol = 127         # Sound\CDVol REG_DWORD: 0..=127, 127 = full volume
sfx_vol = 127        # Sound\SFXVol REG_DWORD, same scale

[video]
lighting = false     # false = Noon, true = Dusk
gamma = 10           # Screen\gamma: REG_DWORD gamma value (0..=30, default 10)
max_frame_rate = true # limiter on ⇒ ~30 FPS cap
start_mode = true    # true = Window, false = Full Screen
do_play_movie = true # intro movie enabled

[game]
game_root = "/Users/you/Games/GTA2"  # the install of the original game
```

Settings are **auto-saved** immediately when changed in the in-game settings menu (ESC during gameplay).
The `game_root` key is written when the player names the install on the
screen that asks for it.

## Cheat Codes

The cheat codes are typed on the keyboard **during the game** (not in the
menu).  They are not case sensitive.

| code | effect |
|---|---|
| `GODOFGTA` | every weapon with the maximum ammo (99 clips) |
| `DANISGOD` | add $200,000 |
| `MUCHCASH` | add $500,000 |
| `IAMDAVEJ` | the score becomes the maximum, $9,999,999 |
| `DAVEMOON` | the pistol, the dual pistol and the machine gun with the maximum ammo (99 clips) |
| `VOLTFEST` | the electro gun with infinite ammo |
| `FLAMEON` | the flamethrower with infinite ammo |
| `BUCKFAST` | the dummy peds are muggers (red shirt, white sleeves) |
| `NEKKID` | the dummy peds are naked (light skin) |
| `LASVEGAS` | the dummy peds are elvises (white suit) |
| `SCHURULZ` | the double damage power-up forever (the bullets do double damage) |
| `RSJABBER` | the invulnerability power-up forever (the health does not change) |
| `HUNSRUS` | the invisibility power-up forever (the player is drawn grey) |
| `NOMORECHEATING` | undo the cheat codes that were entered before |

A weapon with infinite ammo shows the infinity sign (∞) under its icon in
the HUD instead of the number of clips.  The money never goes past
$9,999,999.

The codes that change the world stay on until `NOMORECHEATING` undoes them:
the dummy peds that come after get the new look, the peds that are already
on the screen keep theirs.  The money the player has earned stays.

The power-up codes stay on as well - also when the player goes to another
area or comes back from the hospital.  `NOMORECHEATING` takes the power-ups
away again.

The codes are the rebuild's own - the original game has none (see
`docs/game-re.md` §33.5).

## Architecture

- **The `gta2-rs` crate** — Core library with renderer, map parser, physics, etc.
- **`src/bin/gta2.rs`** — Thin entry point: the command line, the search for
  the game data and `eframe::run_native`.  The game itself lives in the
  library.
- **`src/game.rs` + `src/game/`** — The game, split by subsystem: `app` (the
  `GameApp` state, its construction and the `eframe::App` implementation),
  `state` (settings, player slots, high scores and the other plain types),
  `menu` (the front end: title, player, options, credits, results), `gameplay`
  (starting an area and drawing the running game), `area_map` (the flat map
  of the area in the pause menu), `cheats` (the typed cheat codes), `audio`
  (music, radio and the intro movie), `sfx` (the sound banks of the original
  game: `fstyle.sdt` + `fstyle.raw` of the front end and `wil`, `ste` and
  `bil` of the cities) with `sfx_names` (the names of the sounds),
  `mixer` (playing many sound effects at the same time; music and radio
  are separate; `sfx_vol`, not `cd_vol`), `paths` (finding the game
  data) and `fonts` (the font of the game).  The parent module holds
  the shared imports and re-exports.
- **`src/radio.rs`** — Radio stations as continuous broadcasts (transmitters)
- **`src/renderer.rs` + `src/renderer/`** — The map renderer, split by
  subsystem: `mesh` (tile geometry and the block mesh), `player` (movement and
  animation), `peds` (pedestrians), `traffic` (traffic cars), `combat`
  (bullets, thrown objects, explosions), `lighting` (face shading and the
  light grid) and `hud` (the heads-up display).  The parent module holds
  `MapRenderer` itself and its public API.
- **Unit tests** live in sibling `tests.rs` files next to the module they
  cover (`src/renderer/tests.rs`, `src/game/tests.rs`), not inline in the
  implementation file
- **`docs/game-re.md`** — GTA2 game engine reverse-engineering notes (active)
- **`docs/manager-re.md`** — GTA2 Manager reverse-engineering notes (archived)
- **`docs/development-practices.md`** — Project conventions and workflow

## Development Notes

See [`docs/game-re.md`](docs/game-re.md) for detailed reverse-engineering notes on the original GTA2 engine mechanics.

### Key Features Implemented
- Engine-faithful collision (0.2×0.2 tile ped boxes, CARI-based car extents)
- The ped walks up the slopes: the top step of a slope steps up onto the
  platform next to it, even when the wall bit of the slope's high side is
  in the way - the wall belongs to the level below the ped's destination
  (the ramp of the bonus stage `lorne2h` ends on a pavement whose column
  has no level above it)
- Bullets hit the pedestrian's sprite - the path of the bullet is swept
  against the opaque pixels of the picture, so a shot only hits the ped it
  flies over
- Repulsion-based ped pushing (4 ticks at 1/32 tile/tick)
- Player vs ped: player not blocked, ped repelled sideways
- Ped vs ped: repel away + 16° turn
- Jump extension (max 60 ticks until clear landing spot)
- Traffic car spawning with road arrow scanning
- Parked car parsing, rendering, collision, entry/exit
- Traffic cars drive on road arrows, despawn off-screen
- The player can die: a dead player is taken to the nearest hospital (the
  `restart` zones of the map), comes back with a full health and without
  their weapons
- The death takes the pickups away: the armour and the power-ups are gone
  with the weapons, the money stays, the clock of the day jumps forward by
  eight hours and the destroyed parked cars are back
- The player is invulnerable for five seconds after the respawn: the
  bullets, the explosions and the cars do nothing while the grace period
  lasts (the sea and the falls still kill)
- The power-ups of the levels work: the player collects the objects 228 to
  240 - the invulnerability makes the player immune, the double damage
  doubles the damage of the bullets and the double fire rate halves the
  reload of the weapons
- A fall from a height hurts: every tile over one tile of the drop costs
  25 health, a drop of five tiles is fatal and the armour does not help
- The water drowns the player: the style file tells which tiles are the
  water (the group 4 of the `SPEC` section - the tiles 608 to 619), and the
  player who stands on such a block dies at once and is taken to the
  hospital - the sea of `wil` is on the level 0 and the water of the bonus
  stage `lorne2h` is on the level 1, and a car that drives into the sea
  drowns its driver as well
- The bullets hit the player: a shot that crosses the picture of the
  player hurts it - the armour takes the damage first and the health the
  rest, and the player is not hit by their own bullet
- The bullets hurt the cars too: a car without health explodes, and the
  player inside the car dies with it
- Radio stations as continuous broadcasts: every station is a transmitter
  that starts in the middle of a track, keeps its position in real time
  (also while the player is out of the car) and loops when the track ends
- The map of the area: the `Map` entry of the pause menu opens a flat, top
  down picture of the area, built from the ground of the map file, with the
  player marked and the name of the neighbourhood the player is in.  It is
  an addition of the rebuild - the original game leaves the `Map` entry
  greyed out (`docs/area-map-plan.md`)
- The pause menu pauses the world: the city ambience (or the radio of the
  car) stops while a menu is open and comes back when the player resumes the
  game - the radio picks the track up where it had got to.  The menu says
  "freeze" when it opens

## Legacy Manager (Removed)

The separate `gta2-manager-rs` launcher binary has been **removed**. Settings are now integrated directly into the game binary. The old workflow of "manager → wine registry → original exe" is replaced by the game reading `gta2.toml` directly.

```toml
[option]
language = "e"    # single char: e f g s j i r  (original Option\Language REG_SZ)
text_speed = 3    # 1..=5, 3 = default          (original Option\text_speed REG_DWORD)

[control]
"0" = 200  # forward   (DIK_UP)      — mirrors Control\"0" REG_DWORD
"1" = 208  # back      (DIK_DOWN)
"2" = 203  # left      (DIK_LEFT)
"3" = 205  # right     (DIK_RIGHT)
"4" = 29   # attack    (DIK_LCONTROL / "ctrl")
"5" = 28   # enter car (DIK_RETURN)
"6" = 57   # jump      (DIK_SPACE)
"7" = 44   # prev weapon (DIK_Z)
"8" = 45   # next weapon (DIK_X)
"9" = 15   # special   (DIK_TAB)
"10" = 56  # special 2  (DIK_LALT)
"11" = 54  # DIK_RSHIFT — installer-only value, never rewritten by the
           # manager; kept for the future game

[sound]
cd_vol = 127         # Sound\CDVol REG_DWORD: 0..=127, 127 = full volume
sfx_vol = 127        # Sound\SFXVol REG_DWORD, same scale
do_3d_sound = false  # Sound\do_3d_sound: presence flag in the original;
                     # true = "3D Sound Enabled" (positional SFX)

[video]
lighting = true     # Screen\lighting: true = Dusk (engine dusk/night lighting
                     # pass), false = Noon (flat full-bright daylight)
gamma = 10          # Screen\gamma: REG_DWORD gamma value (0..=30, default 10)
max_frame_rate = true # Screen\max_frame_rate: limiter on ⇒ ~30 FPS cap
start_mode = true   # Screen\start_mode: true = Window, false = Full Screen
                     # (INVERTED: the Window radio writes 1; default = windowed)
special_recognition = true # Screen\special_recognition: deferred (no UI),
                     # persisted so the rebuilt game never sees a missing key
do_play_movie = true # Screen\do_play_movie: deferred (no UI; intro movie
                     # becomes skippable-by-button in the future game instead)
exploding_on = true  # Screen\exploding_on: deferred (no UI; exploding score
                     # popups are on by default)
rendername = "d3ddll.dll"   # Screen\rendername: DEFERRED D3D/HAL (notes 3.12;
                     # default d3ddll.dll; no UI)
videoname = "d3ddll.dll"     # Screen\videoname: DEFERRED D3D/HAL (notes 3.12;
                     # default d3ddll.dll; no UI)
videodevice = 1               # Screen\videodevice: DEFERRED D3D/HAL (notes 3.12;
                     # registry card id, default 1; no UI)
renderdevice = 1              # Screen\renderdevice: DEFERRED D3D/HAL (notes 3.12;
                     # registry card id, default 1; no UI)
full_width = 640             # Screen\full_width: render size when windowed
full_height = 480            # Screen\full_height: render height when windowed
window_width = 640           # Screen\window_width: resolution when full screen
window_height = 480          # Screen\window_height: resolution when full screen
```

This file is the future `gta2.exe` rebuild's canonical settings source; the
fields intentionally mirror the original registry values:

* `language` matches `HKCU\Software\DMA Design Ltd\GTA2\Option\Language`.
* `text_speed` matches `...GTA2\Option\text_speed` (1..=5).
  (The manager *stores* the inverted slider position `6 - text_speed` — the
  slider is laid out so top = slowest — but the game-facing value is what we
  persist.)
* `[control] "0".."11"` match `...GTA2\Control\<n>` — DirectInput scancodes,
  using the 11-slot binding order of the manager's table at `0x447320`.
  `0x8000` flag bit = joystick input (as in `FUN_004015CD`), `0xFFFF` =
  unset (writer guard, `FUN_00401209`).
* `[video] lighting` matches `...GTA2\Screen\lighting` — the Noon/Dusk toggle
  (see below). Missing section/key ⇒ default (dusk), exactly like the original
  manager, which writes the default when the key is absent (`FUN_00408346`).

### What the game reads and writes

The list above is the *original manager's* table.  The game has its own
reader and writer (`src/game/state.rs`) and uses a subset of it:

| section | keys the game uses |
|---|---|
| `[option]` | `language` |
| `[video]` | `lighting_mode`, `lighting` (legacy boolean), `gamma`, `max_frame_rate`, `start_mode`, `do_play_movie`, `full_width`, `full_height`, `window_width`, `window_height` |
| `[sound]` | `cd_vol`, `sfx_vol`, `radio_station` |
| `[control]` | `"0"`,`"1"`,`"2"`,`"3"` (movement), `"4"` (attack), `"6"` (jump), `"7"`,`"8"` (weapons), `"12"`,`"13"` (radio) |

Everything else in the table (`text_speed`, `do_3d_sound`,
`special_recognition`, `exploding_on`, the deferred D3D/HAL keys and the
control slots `"5"`, `"9"`, `"10"`, `"11"`) belonged to the Manager and is
ignored by the game; the game rewrites the file with its own subset when a
setting is changed.

## behaviours copied from the original

Welcome:

* **Availability**: a language row exists only if `data\bob_<code>.gxt` is
  found beneath the game root (`FUN_00404329`).
* **Defaults**: language `'e'`, speed 3, both enforced with the original's
  normalisation rules (`FUN_0040480d`: out-of-range speed ⇒ 3; unknown char
  ⇒ `'e'`).
* **Immediate persistence**: any change writes the settings file at once
  (the original calls `FUN_00404370` from every control handler and even at
  page-load end).

Control (notes §13):

* **11 actions** in the original binding-table order
  (forward/back/left/right/attack/enter/jump/prev/next/special/spec2).
* **Key capture**: click a row, press a key — commited like `FUN_00401d89`'s
  timer tick; **duplicates rejected** like `FUN_004011da` (the capture stays
  armed afterwards, as in the original); Esc cancels.
* **Validity** mirrors `FUN_00402BE2`: F1..F10 and unknown scans are not
  bindable (the original has no names for them). Shift/Ctrl/Alt alone are
  not capturable under egui (they surface as Modifiers, not Key events) —
  in the original they are, and the presets still produce their DIK values.
* **Presets**: `Default Keyboard` == `gta2_install.reg`
  (Up/Down/Left/Right/LCtrl/Return/Space/Z/X/Tab/LAlt), `Classic Keyboard`
  (U/I/Z/X/Space/W/P/LShift/Tab/S/A), `Controller` (handler `0x401941`, fully
  decoded): joystick **up/down/left/right** for movement and joystick
  **buttons 0/1** for attack/enter — stored with the `0x8000` flag exactly as
  the original's joystick setter `FUN_004015CD` does — plus keyboard
  Space/ArrowLeft/ArrowRight/LCtrl/LShift for jump/prev/next/special/spec2.
  The original applies it with no device check (no DirectInput enumeration
  gates the handler); it only *stores* the bindings, the game interprets
  them. The rebuild keeps the same always-clickable behavior.
* **Save guard**: nothing is written while a slot is unset (`FUN_00401209`).
* Every committed binding writes the file immediately (`FUN_0040143e`).

Audio (notes §5, §5b):

* **Two volume sliders** ("Sound Effects" = `SFXVol`, "CD Music" = `CDVol`),
  stored `0..=127` with **127 = full volume**; fresh installs seed 0x7f for
  both (`reg_open_section` create-seeding, notes §5.3). The original UI holds
  the *inverted* slider position (`vol = 0x7f − pos`, `0x407c9e`); the egui
  slider binds the game-facing volume directly (top = full), same visuals.
  Persisted when the drag stops; the original wrote on the page-save virtual
  (`FUN_00407ccd`).
* **3D Sound Enabled** (`do_3d_sound`, checkbox `0x56a`): in the original
  registry this is a *presence flag* — a wizard stores a dummy DWORD 0 and
  both manager (`FUN_00410d02`, `0x407deb`) and game (`FUN_004b5000`,
  `FUN_004b5180`) treat *existence* = enabled, *absence* = off. The rebuild
  stores a plain bool with the same meaning, written immediately on toggle
  (the original also writes/deletes immediately).
* **What 3D sound actually does**: the game asks Miles (`mss32.dll`) for the
  provider literally named *"Microsoft DirectSound3D hardware support"*
  (`FUN_004b72b0`), needs ≥ 8 (max 16) hardware 3D voices, and falls back to
  plain 2D handles at 22050 Hz otherwise — and writes the refusal back into
  the registry (`FUN_00461de0`), which is why the checkbox could re-uncheck
  itself on unsupported hardware.
* **Modern cards**: hardware DS3D buffers are gone, but the audible effect
  (positional pan + distance attenuation) is CPU-side anyway; the future
  `gta2.exe` rebuild implements it in software, so the option is kept
  **clickable** and persisted rather than disabled.

Video (notes §3, §3.5/§3.6):

* **Lighting (Noon/Dusk)** (`[video] lighting`, Screen dialog `0x99`): radios
  `0x51a` (**Noon** → writes `Screen\lighting = 0`) and `0x51d`
  (**Dusk** → writes `Screen\lighting = 1`) via message-map handlers
  `FUN_00408B83` / `FUN_00408B97` — **[confirmed]**. The engine consumer
  (`FUN_004CB1D0` / `FUN_004C6DA0` in `gta2.exe`) — **[confirmed]**: with value
  != 0 the dusk/night pass engages (draw-flag `0x8000` + `gbh_SetAmbient(1.0)`,
  `d3ddll.dll` `@0xE01D50`); with value == 0 the flat, full-bright day pass
  renders instead. The original defaults to **Dusk** when the key is absent
  (manager writes `1`, `FUN_00408346`).
* **Gamma** (`[video] gamma`, Screen dialog `0x532`, handler `FUN_00409B8E`):
  the manager stores the **gamma value** itself (`Screen\gamma = 0x1e - slider
  position`); registry default = **10** (`FUN_00409E63` writes `0xa` when the key
  is absent). The rebuild persists the game-facing value (`0..=30`, default 10)
  directly, so the slider binds it straight through; commit-on-release like the
  original slider semantics.
* **Frame-rate limiter** (`[video] max_frame_rate`, Screen checkbox handler
  `FUN_00408B3C`, engine `FUN_00462A30` + `FUN_0045A460`): enabling writes
  `Screen\max_frame_rate` (registry default `1` = on); the engine then enforces
  a frame interval of **33 ms (`0x21`)** via a `timeGetTime` deadline — a **~30 FPS
  cap**. Disabling (`false`) lets the engine run uncapped (vsync-driven). The
  companion `min_frame_rate` flag (`FUN_004CB1D0` → `DAT_00673598`) defaults off
  and was not implemented yet.
* **Screen Mode (Full Screen / Window)** (`[video] start_mode`, radios
  `0x518`/`0x519`, handlers `FUN_004096F8` / `FUN_00409726`) —
  **[confirmed, IMPLEMENTED]**. Captions come from `data\bob_e.gxt` (GBLE/TKEY/TDAT
  container, UTF-16LE): `fullscr` = "Full Screen", `window` = "Window". The
  stored value is **inverted**: the Full Screen radio writes `start_mode = 0`,
  the Window radio writes `start_mode = 1`; default when the key is absent =
  **1** (windowed) — `FUN_00408346` @ `0x40834c`, and gta2.exe agrees
  (reads the key with default 1 into `0x595014`; getter `0x4cb520` is literally
  `start_mode == 1` = "is windowed"). The rebuild stores `start_mode = true`
  = Window (notes §3.11).
* **Special Recognition** (`[video] special_recognition`, handler `FUN_00408C9F`)
  — **deferred**: no checkbox in the rebuild's UI (engine consumer not yet
  decoded; `FUN_004CB1D0` does not read this key, and the string is absent from
  `gta2.exe`). The value is still persisted — default `true` = registry `1`,
  matching the manager's absent-key default — so the future rebuilt game never
  sees a missing key (notes §3.8).
* **Play Movie** (`[video] do_play_movie`, handler `FUN_00408CF5`) —
  **deferred**: no checkbox in the rebuild's UI. Legacy option (Bink intro
  playback; old video cards without Bink support were the reason it existed —
  `gta2.exe` plays `data\movie\preintro.bik` / `intro.bik` and errors with
  *"Couldn't open bink for playing movie"* when it can't). The value is still
  persisted — default `true` = registry `1` (notes §3.9). Future plan for the
  rebuilt game: the intro movie becomes **skippable by pressing a button**,
  superseding the on/off toggle.
* **Exploding Scores** (`[video] exploding_on`, handler `FUN_00408CCA`) —
  **deferred**: no checkbox in the rebuild's UI. The value is still persisted —
  default `true` = registry `1`, matching the manager's absent-key default — so
  the future rebuilt game never sees a missing key (notes §3.10). Engine side
  fully decoded: `FUN_004CB1D0` @ `0x4cb268` stores it as the inverted
  "exploding disabled" flag `DAT_005EAD5D = (val != 1)`; the consumer at
  `0x45a605` skips its call when exploding is off.

Note: before 3 Nov 2026 this tree's `data/` held no `bob_*.gxt` at all and
the language list was empty — since then it has been filled (full install
copy), and `English French German Spanish Italian` (e/f/g/i/s; no Japanese
`j`) now show up, exactly as `FUN_00404329` reports them.

Video tab implemented: Lighting (Noon/Dusk), Gamma, Frame-rate limiter,
Screen Mode (Full Screen/Window), Screen Resolution (modern resolutions),
plus the deferred `special_recognition` / `do_play_movie` / `exploding_on`
values persisted without UI. The deferred D3D/HAL keys (`rendername`,
`videoname`, `videodevice`, `renderdevice`) are persisted unconditionally
too (notes 3.12) — the renderer choice is legacy for modern hardware (only
Direct3D / software reachable). Network tab remains placeholder.

## Development

```sh
cargo test                    # the gta2.toml settings, the control
                              # bindings, the key mapping, the game-root probe
                              # order, the cheat codes, map collision, the
                              # renderer, radio transmitters and the game
cargo run -- --dump
```

## Legal

The code of this repository is released under the MIT license; see
[LICENSE](LICENSE).

This project is a fan reimplementation of *Grand Theft Auto 2* (1999) by DMA
Design / Rockstar Games.  It is not affiliated with, endorsed by or connected
to DMA Design, Rockstar Games or Take-Two Interactive.  No original game
asset is included here: the maps, the music, the sounds, the movies and the
pictures of the front end are part of an install of the original game and
remain the property of their owners.  Please support the original games.
"""

text = p.read_text() if False else None
