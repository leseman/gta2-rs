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
│   ├── gta2.rs          # Game binary: frontend, session state, platform glue
│   └── gta2/tests.rs    # Binary unit tests (63)
├── lib.rs               # Library module list
├── renderer.rs          # Map renderer: mesh, player, peds, traffic, combat, HUD
├── renderer/tests.rs    # Renderer unit tests (89)
├── map.rs               # Map/collision logic
├── objects.rs           # Game objects
├── radio.rs             # Radio stations as continuous broadcasts (transmitters)
├── weapons.rs           # Weapon system
├── sty.rs               # Style/sprites
├── scr.rs               # Level script (.scr) PARSER - no VM yet
├── save.rs              # Save/load
├── settings.rs          # Settings persistence      (retired Manager)
├── controls.rs          # Input binding tables      (retired Manager)
├── launcher.rs          # Launch/signalling helper  (retired Manager)
├── video.rs             # Video playback            (retired Manager)
├── tile_anim.rs         # Tile animations
└── main.rs              # Retired GTA2 Manager (not built: autobins = false)
```

Unit tests live in a sibling `tests.rs` next to the module they cover, not
inline in the implementation file.  For a crate root (`src/bin/gta2.rs`) the
path must be explicit, because `mod tests;` would otherwise resolve to
`src/bin/tests.rs`:

```rust
#[cfg(test)]
#[path = "gta2/tests.rs"]
mod tests;
```

For a non-root module (`src/renderer.rs`) the `foo.rs` + `foo/` convention
applies and plain `mod tests;` finds `src/renderer/tests.rs`.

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
   (engine side) and `bin/gta2.rs` (game side glue: key handling, menu
   preview, in-car start/stop)
2. The GODOFGTA cheat buffer still lives in `bin/gta2.rs` (~60 lines) - it is
   small enough not to deserve a module of its own yet
3. `GameApp` is still in the binary - too complex to extract safely yet

## Code Quality

### Rust Best Practices
- Use `crate::` for internal imports
- Derive `Debug`, `Clone` where appropriate
- Avoid `Box<dyn FnOnce()>` in derive(Debug) structs
- Use `Option<u32>` not `u32` with sentinel values

### Testing
- Run `cargo test` after every change
- **268 tests should pass** (205 library + 63 binary) - all of them, there are
  no known failures
- Add tests for new modules when possible

## Notes for Future Work

### Planned Refactoring
The source tree is being split up in phases; each phase is one commit and must
keep `cargo test` at 268 passing.

- [x] **Phase A** - Extract the inline `mod tests` blocks into sibling files
      (`src/renderer/tests.rs`, `src/bin/gta2/tests.rs`)
- [ ] **Phase B** - Split `src/renderer.rs` into `src/renderer/`:
      `mesh.rs`, `player.rs`, `peds.rs`, `traffic.rs`, `combat.rs`, `hud.rs`,
      `lighting.rs`.  Each file holds its own `impl MapRenderer` block; private
      items crossing a module boundary need `pub(super)`.  No behaviour change.
- [ ] **Phase C** - Move the game app out of the binary into the library:
      `src/game/{app,state,menu,gameplay,cheats,audio}.rs`, leaving
      `src/bin/gta2.rs` as a ~120 line entry point
- [ ] **Phase D** - Retire the Manager leftovers (`src/main.rs`,
      `src/settings.rs`, `src/controls.rs`, `src/video.rs`, `src/launcher.rs`
      - ~2,315 lines the game cannot reach)
- [ ] **Phase E** - New work, not a split: the mission script VM
      (`src/script_vm.rs`) and the traffic lights (inside `src/traffic.rs`)

### Known Issues
- `TextureHandle` doesn't implement `Debug` (affects `Movie` struct)
- Some `unused` warnings in extracted modules (clean up later)
- `gta2-rs/src/bin/gta2.rs` imports `gta2_rs::controls` but never uses it
  (the game has its own `egui_key_to_dik`); the Manager's `controls` module is
  otherwise unreachable from the game

---

*Last updated: 2026-11-28*
*Related: Radio station display bug fix, game module extraction*