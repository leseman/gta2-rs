# gta2-manager-rs

Rust rebuild of the GTA2 Manager (v6.66 / "fingerbob"). Implemented so far:
the **Welcome** tab (language selection + text speed, notes §12), the
**Video** tab (Noon/Dusk lighting, notes §3), the **Audio** tab (volumes + 3D
sound, notes §5/§5b) and the **Control** tab (11-key binding editor, notes
§13), reverse-engineered from `gta2manager.exe` (see
`../notes/gta2-re.md` for the binary-level evidence), plus the first
end-to-end launch milestone: the **Play** button pushes the current settings
into the wine registry and launches the original `gta2.exe` through wine
(`src/launcher.rs`).

## Run

From this folder (`gta2-manager-rs/`):

```sh
cargo run --release              # GUI
cargo run --release -- --dump    # print resolved settings + probe diagnostics
```

### The game root

The manager needs to find the GTA2 install (a directory containing `data/`).
It is resolved in this order:

1. `--game DIR` — used as-is, exactly as given
2. `GTA2_GAME_ROOT` env var — used as-is
3. probe the **current working directory**, then `GTA2`, then `GTA 2` —
   the first one holding a `data/` dir wins; if none does, the cwd is the
   final fallback (and `--dump` prints an advisory note)

This probing is a rebuild extension: the original manager only ever looked
at its own working directory, never one level deeper.

The layout inside this project: `GTA2/` is a **real directory, a full copy**
of a GTA2 install (the original install stays untouched — editing through a
symlink once broke the Wine-run game, so experiments now happen on the copy).
A copy or a symlink work identically here; the probe only needs `data/` to
exist. `cargo run` runs the binary **from the directory you invoke it in**
(it does *not* `cd` into `target/`), so `GTA2/` matches probe #2:

```sh
cargo run --release -- --dump                 # probed ✓ GTA2
```

Pitfalls:

* `--game "/GTA 2"` means a folder at the **filesystem root** (`/GTA 2`) —
  nonexistent. The install tree inside this project is called `GTA2` (no
  space); use `--game GTA2` if you pass the flag at all.
* Leading-slash paths are absolute; relative paths stay relative to the
  cwd, which `cargo run` preserves.
* `--dump` prints every probed candidate with a ✓/✗ verdict, so a wrong
  `--game` is visible immediately.

| flag / env | meaning | default |
|---|---|---|
| `--game DIR` / `GTA2_GAME_ROOT` | install dir whose `data/bob_*.gxt` files decide which languages are offered | probed (cwd, `GTA2`, `GTA 2`) |
| `--settings PATH` / `GTA2_MANAGER_SETTINGS` | where the settings file lives | `gta2.toml` (cwd) |
| `--dump` | print resolved settings (incl. all control bindings) and exit (no UI) | — |

## Launch (first end-to-end milestone)

Every settings page (Welcome / Video / Audio / Control) carries a
**Launch Game** button:

* **Launch Game** — resolves the game binary (`--game-bin PATH` >
  `GTA2_GAME_BIN` > default `<game_root>/gta2.exe`) and launches it: Windows
  `.exe` targets run through wine (with the settings `wine reg add` writes);
  any other binary (the Rust rebuild) is spawned directly (cwd = game root).
  Implemented in `src/launcher.rs` (`resolve_game_bin` + `launch`); the button
  lives in each tab's panel (Welcome in `main.rs`, Video/Audio/Control via
  their `show`).

This milestone launches the **original** `gta2.exe` through wine (unmodified);
the settings flow manager(`gta2.toml`) -> wine registry -> original game is the
seam the future rebuilt `gta2.exe` will eventually read directly.

Requirements for the milestone: a working `wine` on PATH (e.g. `brew install
wine`; the REA docker image has run the game before).

## The Rust game (placeholder, `src/bin/gta2.rs`)

The *game* side of the rebuild lives in the same crate as the manager:

```sh
cargo run --release --bin gta2    # the placeholder game binary
```

Currently **empty scaffolding**: the first screen when opening the game is
recreated — an egui window titled "GTA2" with the intro options **Play /
Options / Quit**. Next steps: wire the buttons to the real engine behaviours,
then the game loop, rendering, audio, etc.

### Installing the rebuilt binaries (`./install.sh`)

After `cargo build --release`, install the two binaries into the unified
directory with

```sh
./install.sh              # -> gta2-unified/gta2 and gta2-unified/gta2-manager-rs
```

**Do not use a plain `cp` for this.** `cp` writes into the destination
inode, and macOS then refuses to execute that file: the process is killed
at launch with

```
SIGKILL (Code Signature Invalid)   /   termination: "Invalid Page"
```

(`~/Library/Logs/DiagnosticReports/gta2-*.ips`). `codesign -v` still says
the file is valid — the embedded ad-hoc signature is fine, it is the
kernel's cached validation of the *old* inode that is stale. Renaming the
new file into place gives it a fresh inode and it is validated from
scratch, which is what `install.sh` does (copy to `<name>.new`, then
`mv`).

The symptom is confusing: the manager reports
`launched Rust GTA2 (pid 12345)` — the process was created and then
killed by the kernel before it could open its window.

## Settings file (`gta2.toml`)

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
cargo test      # 31 tests: registry defaults, dup rule, key-name tables,
                #            presets (incl. Controller), game-root probe
                #            order, sound values, video lighting/gamma/
                #            frame-rate/deferred-flag defaults
cargo run -- --dump
```
