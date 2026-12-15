# Development Practices for GTA2 Rust Rebuild

## File Organization

### Prevent Large Files
- **Check existing modules first** before adding code to see if it fits an existing `*.rs` file
- **Create new module files** when functionality is distinct and cohesive
- **Target ~500-1000 lines per file** for maintainability
- **Use `src/game/` subdirectory** for gameplay-specific logic (audio, cheats, state, etc.)

### Current Module Structure
```
src/
├── bin/
│   └── gta2.rs          # Thin entry point: args, game root, font, run_native
├── lib.rs               # Library module list
├── test_data.rs         # The game data of the tests (it is not in the repo)
├── game.rs              # The game: the shared imports and the re-exports
├── game/
│   ├── app.rs           # GameApp: the state, its construction, the eframe::App impl
│   ├── state.rs         # Settings, player slots, high scores and the plain types
│   ├── menu.rs          # The front end: title, player, options, credits, results
│   ├── menu/            # `setup` (the sound, the language, the display, the controls) + `area` + `save` + `intro`
│   ├── gameplay.rs      # Starting an area and drawing the running game
│   ├── area_map.rs      # The flat map of the area in the pause menu
│   ├── cheats.rs        # The typed cheat codes
│   ├── audio.rs         # Music, the radio and the intro movie
│   ├── sfx.rs           # The sound banks of the original game (SDT/RAW); plays, caches
│   ├── sfx/             # `bank` (SoundBank, parse_sdt, WAV) + `world` (WorldSfx, footstep_sound)
│   ├── sfx_names.rs     # The names of the sounds of the banks
│   ├── mixer.rs         # The mixer of the sound effects (rodio; SFX only, music/radio separate)
│   ├── paths.rs         # Finding the game data (the game-root probe)
│   ├── fonts.rs         # The font of the game and the fallback fonts
│   └── tests/           # Game unit tests, split by topic (`common`, `frontend`, `intro`, ...)
├── renderer.rs          # MapRenderer: the struct, the public API, the world tick
├── renderer/
│   ├── mesh.rs          # Tile geometry, sprite decoding, the block mesh
│   ├── player.rs        # Player character: movement, animation, physics helpers
│   ├── player/          # `anim` (the animations) + `movement` + `life` + `world` + `render`
│   ├── car.rs           # The car of the player: the drive, the crash and the damage
│   ├── car_collision.rs # The collision shape of the car against the walls of the map
│   ├── car_sweep.rs     # The sweep of the movement of a car (the collision of the engine)
│   ├── car_response.rs  # The response of a car to a collision (the impulse of the crash)
│   ├── peds.rs          # Pedestrian population
│   ├── traffic.rs       # Traffic cars: the types, the damage and the tick
│   ├── traffic/         # `arrows` (the road arrows) + `spawn` (the spawner) + `drive` (the driving)
│   ├── combat.rs        # Bullets, thrown objects, explosions
│   ├── powerups.rs      # The power-ups the player collects
│   ├── lighting.rs      # Face shading and the light grid
│   ├── hud.rs           # Heads-up display
│   └── tests/           # Renderer unit tests, split by topic (`common`, `mesh`, `cars`, ...)
├── map.rs               # Map/collision logic
├── map/                 # `block` (the blocks, the faces, the slopes) + `parse` (the chunk parsers) + `tests`
├── objects.rs           # Game objects
├── radio.rs             # Radio stations as continuous broadcasts (transmitters)
├── weapons.rs           # Weapon system
├── sty.rs               # Style/sprites: the sections, the palettes, the cars, the objects
├── sty/                 # `fonts` (the fonts) + `sprites` (the sprites) + `deltas` (the damage deltas) + `tests`
├── scr.rs               # Level script (.scr) PARSER - no VM yet
├── save.rs              # Save/load
└── tile_anim.rs         # Tile animations
```

The repository is the crate: the sources are in `src/`, the documentation in
`docs/` and the artwork of the window in `assets/`.  The data of the original
game is **not** part of the repository - the tests and the game find it
through `GTA2_GAME_ROOT`, the `game_root` key of `gta2.toml` or the usual
install directories (`src/test_data.rs`, `src/game/paths.rs`).

The Manager's own modules (`settings.rs`, `controls.rs`, `launcher.rs`,
`video.rs` and the `main.rs` binary) were removed in Phase D: the game had
its own settings and key mapping and could not reach any of them.

Unit tests live in a sibling `tests.rs` next to the module they cover, not
inline in the implementation file.  For a crate root (`src/bin/gta2.rs`) the
path must be explicit, because `mod tests;` would otherwise resolve to
`src/bin/tests.rs`:

```rust
#[cfg(test)]
#[path = "gta2/tests.rs"]
mod tests;
```

For a non-root module (`src/renderer.rs`, `src/game.rs`) the `foo.rs` + `foo/`
convention applies and plain `mod tests;` finds `src/renderer/tests.rs` and
`src/game/tests.rs`.

A file of tests that grows past a thousand lines is split into a folder of
files by topic: `src/renderer/tests/` holds `common.rs` (the helpers the
other files share) and one file per topic (`mesh.rs`, `player.rs`, `cars.rs`,
`traffic.rs`, ...), and `src/game/tests/` holds `common.rs` and one file per
topic (`frontend.rs`, `settings.rs`, `radio.rs`, ...).  The parent folder
holds the `mod` declarations and the list of the files in its documentation.

The helpers of a test file are shared with the other test files of the same
folder, so they are `pub(super)` there and the other files reach them with
`use super::common::*;`.  The helpers that the other modules of the game
use (`game_root` and `Frame`) are re-exported by the parent:

```rust
// in game/tests/mod.rs
pub(in crate::game) use common::game_root;
pub(in crate::game) use common::Frame;
```

### Visibility Across Submodules

The `renderer` module and its `renderer/*` submodules are one unit.  Items
that cross a submodule boundary are marked `pub(super)` (which means
`pub(in crate::renderer)` - visible to `renderer` and all of its
descendants, invisible to the rest of the crate):

```rust
// in renderer/peds.rs
pub(super) struct Ped { ... }
pub(super) fn ped_blocks_move_index(...) -> Option<usize> { ... }

// in renderer/player.rs
use super::peds::{Ped, ped_blocks_move_index};
```

The parent module (`renderer.rs`) uses `pub(in crate::renderer)` for the
same thing, because `pub(super)` there would mean the whole crate.

A submodule *of* a submodule (`renderer/traffic/spawn.rs`) needs
`pub(in crate::renderer)` for the items that the rest of the renderer has
to see: `pub(super)` there would only mean "visible in `renderer/traffic`".
The module itself is declared `pub(in crate::renderer) mod spawn;` in the
parent, so that the sibling modules and the tests can reach it:

```rust
// in renderer/traffic.rs
pub(in crate::renderer) mod arrows;
pub(in crate::renderer) mod drive;
pub(in crate::renderer) mod spawn;

// in renderer/traffic/spawn.rs
pub(in crate::renderer) fn spawn_traffic(&mut self, ...) -> bool { ... }
```

The `game` module and its `game/*` submodules work the same way, with
`pub(in crate::game)` in the parent.  The game's `GameApp` is the exception:
it is `pub`, because `src/bin/gta2.rs` constructs it, but its fields stay
`pub(super)` so that the binary only needs the constructor.

Shared imports are re-exported from the parent so that a submodule's
`use super::*;` picks them up:

```rust
// in renderer.rs
pub(in crate::renderer) use crate::map::{GmpMap, ZoneInfo, ...};
```

Types that were public before the split are re-exported so the library's
public API keeps the same paths (`gta2_rs::renderer::Player`):

```rust
pub use self::player::{FallState, Player, PlayerSprites};
```

The same pattern re-exports the game's own items between its submodules, so
that `menu.rs` can call a function that lives in `audio.rs`:

```rust
// in game.rs
pub(in crate::game) use self::app::*;
pub(in crate::game) use self::audio::*;
...
pub use self::app::GameApp;
```

### When to Create New Files
- **New domain concept**: Radio stations -> `radio.rs`; traffic lights ->
  `traffic.rs` (the light controller belongs with the traffic AI and the zone
  lookup it depends on - only split it out once it passes ~600 lines)
- **Shared types used by multiple modules**: Screen enum, Settings -> `state.rs`
- **Cohesive functionality**: All radio/music logic belongs together

### When to Add to Existing Files
- **Minor additions** to existing domain
- **Implementation details** of already-defined types
- **Test utilities** for the same module

## Git Workflow

### Commit After Every Fix
```bash
# After implementing and testing a fix:
git add -A
git commit -m "Fix: [brief description of what was fixed]

- Root cause: [explanation]
- Solution: [what was changed]
- Testing: [how verified]"
```

### Commit Message Format
- **Fix**: Bug fixes
- **Feat**: New features
- **Refactor**: Code reorganization without behavior change
- **Test**: Test additions/changes
- **Docs**: Documentation updates

### Example
```bash
git add -A
git commit -m "Fix: Radio station name stays on screen indefinitely

- Root cause: Timer re-initialized every frame when renderer cleared name
- Solution: Track last rendered station; renderer owns timer countdown
- Testing: 194 tests pass, verified 3-second display in-game"
```

## Bug Fix Process

### 1. Reproduce & Understand
- Add debug output (console + on-screen)
- Identify the exact code path
- Find the root cause (not just symptoms)

### 2. Design Fix
- Minimal change principle
- Single responsibility: who owns the timer?
- Clear ownership: renderer owns countdown, app owns station changes

### 3. Implement & Test
- Build and run tests: `cargo test`
- Run the game binary manually
- Verify fix doesn't regress other features

### 4. Clean Up
- Remove debug code
- Run full test suite
- Commit with descriptive message

## Refactoring Guidelines

### Incremental Extraction
1. **Extract types/constants first** (no behavior change)
2. **Extract pure functions** (easy to test)
3. **Extract modules** with clear boundaries
4. **Update imports** in main file

### Example: Radio Station Fix
1. The station list and the transmitter/playback engine live in `radio.rs`
   (engine side) and `game/audio.rs` (game side glue: key handling, menu
   preview, in-car start/stop)
2. The cheat codes and the buffer that matches them live in
   `game/cheats.rs`
3. `GameApp` lives in `game/app.rs`; the screens that draw it live in
   `game/menu.rs` and `game/gameplay.rs`
## Code Quality

### Rust Best Practices
- Use `crate::` for internal imports
- Derive `Debug`, `Clone` where appropriate
- Avoid `Box<dyn FnOnce()>` in derive(Debug) structs
- Use `Option<u32>` not `u32` with sentinel values
- Run `cargo fmt --all` before committing (`rustfmt` is installed; the tree
  is kept formatted) and `cargo check --workspace --all-targets` to make sure
  the warning counts did not change

### Testing
- Run `cargo test` after every change
- **733 tests should pass** (all in the library: the engine tests and the
  game tests) - all of them, there are no known failures
- Add tests for new modules when possible

### Dependencies
- The dependencies are checked for known vulnerabilities with `cargo audit`
  (the advisories of [RustSec](https://rustsec.org/advisories)).  The check
  runs in the CI as well.
- An advisory that is accepted is listed in `.cargo/audit.toml`, with the
  reason why it is accepted.
- A crate that is yanked in the lock file is fixed with
  `cargo update -p <crate>`.

### Continuous integration

- The workflow `.github/workflows/ci.yml` runs on every push to `main` and on
  every pull request: the job **build** checks the formatting
  (`cargo fmt --all -- --check`), builds the game for Linux
  (`cargo build --release --bin gta2`) and runs clippy, the job **audit**
  checks the dependencies with `cargo audit` (rustsec).  GitHub's CodeQL
  analyses the code on every push as well.  The tests cannot run in the CI:
  they read the data of the original game, which is copyrighted and is not in
  the repository, so they run locally against an install of GTA2:
  `GTA2_GAME_ROOT=~/Documents/GTA2 cargo test`.
- The branch **`main` is protected**: it cannot be force-pushed and it cannot
  be deleted (`allow_force_pushes` and `allow_deletions` are off, for
  everybody, administrators included), and a pull request can only be merged
  when the checks **build**, **audit** and the three **Analyze** checks of
  CodeQL are green and the branch is up to date.  The status checks are
  enforced for everybody but the administrators (`enforce_admins` is off),
  because they would otherwise stop the direct pushes to `main`: the checks
  of a commit that was never pushed cannot exist yet.  The project is
  shipped by pushing to `main`.
- The local resolver of the machine of the author cannot resolve
  `github.com` (`getaddrinfo` fails, `dig` works), so a push needs the
  address of GitHub:
  `git -c http.curloptResolve=github.com:443:<IP> push`.

## Notes for AI assistants

### The Minimax M3.1 Flash model has an image limit

The assistant model **Minimax M3.1 Flash** accepts at most **8 images
per prompt** ("Error: At most 8 image(s) may be provided in one
prompt").  Refrain from producing or reading many images at once:
- read at most a few pictures (well under 8) per request;
- prefer checking data files or printed output over rendering many
  pictures;
- when pictures must be made, convert them and read them in small
  batches (a fresh prompt per batch);
- ask before a screen-shotting or image-generation detour.
(Image input may not be supported at all in some runs; then check the
data itself.)

---

## Notes for Future Work

### Planned Refactoring
The source tree is being split up in phases; each phase is one commit and must
keep `cargo test` at 268 passing.

- [x] **Phase A** - Extract the inline `mod tests` blocks into sibling files
      (`src/renderer/tests.rs`, `src/bin/gta2/tests.rs`)
- [x] **Phase B** - Split `src/renderer.rs` into `src/renderer/`:
      `mesh.rs`, `player.rs`, `peds.rs`, `traffic.rs`, `combat.rs`,
      `lighting.rs`, `hud.rs`.  Each file holds its own `impl MapRenderer`
      block; private items crossing a module boundary are `pub(super)`.
      No behaviour change - verified by rustfmt-ing both the old and the
      new sources and comparing the token stream of all 241 moved items,
      methods and impl blocks (including their effective visibility).
- [x] **Phase C** - Move the game app out of the binary into the library:
      `src/game/{app,state,menu,gameplay,cheats,audio}.rs`, leaving
      `src/bin/gta2.rs` as a 101 line entry point (args, game-root probing,
      font loading, `eframe::run_native`).  The 63 game tests moved with the
      code into `src/game/tests.rs`.  No behaviour change - verified the same
      way: 221 moved items, methods and impl blocks have identical token
      streams; the only intended differences are `GameApp` and
      `GameApp::new` becoming `pub` (the binary needs them) and the one
      `impl GameApp` block becoming four.
- [x] **Phase D** - Retire the Manager leftovers (`src/main.rs`,
      `src/settings.rs`, `src/controls.rs`, `src/video.rs`, `src/launcher.rs`
      - 2,592 lines the game cannot reach; `src/video.rs` was never even
      compiled, because only the unbuilt `src/main.rs` declared it).  The
      31 tests that lived in those modules were rewritten against the live
      game code - the `gta2.toml` format, the control defaults, the key
      mapping and the game-root probe - so the test count stays at 268.
      The game-root probe moved from the binary into `src/game/paths.rs`,
      which makes it testable.
- [ ] **Phase E** - New work, not a split: the mission script VM
      (`src/script_vm.rs`) and the traffic lights (inside `src/traffic.rs`)
- [x] **Phase I** - Split `src/renderer/player.rs` (2188 lines) into
      `src/renderer/player.rs` (the player itself: the struct, the sprites,
      the constants and the weapons), `src/renderer/player/anim.rs` (the
      frames, the states and the timers of the animations),
      `src/renderer/player/movement.rs` (the speeds, the collision and the
      fall), `src/renderer/player/life.rs` (the health, the armour, the
      money and the hospital), `src/renderer/player/world.rs` (the pickups,
      the tick and the respawn) and `src/renderer/player/render.rs` (the
      drawing of the player).  The items that the rest of the renderer
      used (`FrameAnim`, `PlayerFrame`, `fall_step`, the speeds, ...) are
      re-exported by the parent with a glob
      (`pub(in crate::renderer) use anim::*;`), so the paths of the crate
      do not change.  No behaviour change: every moved item is the same
      text and the test count stays at 654.
- [x] **Phase H** - Split `src/sty.rs` (2299 lines) into `src/sty.rs` (the
      style file itself: the sections, the tile groups, the palettes, the
      cars and the objects), `src/sty/fonts.rs` (`StyFontInfo`,
      `FONT_CHARSET`, the glyphs), `src/sty/sprites.rs` (`parse_sprite` and
      the other sprite decoders), `src/sty/deltas.rs` (`DeltaStore`,
      `SpriteDelta`, `DeltaRun` - the `DELX`/`DELS` chunks) and
      `src/sty/tests.rs` (the inline tests moved out).  The one
      `impl StyFile` block became three.  The public paths of the crate
      are the same: `sty/deltas.rs` and `sty/fonts.rs` are re-exported by
      the parent (`pub use deltas::*; pub use fonts::*;`).  No behaviour
      change: every moved item is the same text and the test count stays
      at 654.
- [x] **Phase G** - Split `src/game/menu.rs` (2526 lines) into
      `src/game/menu.rs` (the framework: the entries of a menu, the drawing
      of a menu and the screens that lead to the other ones),
      `src/game/menu/setup.rs` (the sound, the language, the display and the
      controls), `src/game/menu/area.rs` (the screen that picks the area),
      `src/game/menu/save.rs` (the save slots and the questions about them)
      and `src/game/menu/intro.rs` (the intro movie, the high scores, the
      name of the player and the credits).  The one `impl GameApp` block
      became five.  No behaviour change: every moved method is the same
      text and the test count stays at 654.
- [x] **Phase F** - Split the three files that had grown too large:
      `src/renderer/tests.rs` (8946 lines) became `src/renderer/tests/`
      (eleven files by topic), `src/game/tests.rs` (4485 lines) became
      `src/game/tests/` (eight files by topic) and `src/map.rs` (3165 lines)
      became `src/map.rs` + `src/map/block.rs` (the blocks, the faces and
      the slopes) + `src/map/parse.rs` (the chunk parsers) +
      `src/map/tests.rs`.  No behaviour change: every moved item is the
      same text and the test count stays at 654.

### New Work (after the phases)
- The cheat codes became a system of their own: `game/cheats.rs` holds the
  codes, the buffer that matches the typed letters against them and the
  effect of each code.  The codes are listed in `docs/game-re.md` §33.5.

### Known Issues
- `TextureHandle` doesn't implement `Debug` (affects `Movie` struct)
- Some `unused` warnings in extracted modules (clean up later)

---

*Last updated: 2026-12-13*
*Related: Radio station display bug fix, game module extraction (Phase C)*