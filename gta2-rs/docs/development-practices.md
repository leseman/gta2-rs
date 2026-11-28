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
├── bin/gta2.rs          # Main entry point (keep minimal)
├── game/                # Gameplay modules
│   ├── mod.rs           # Re-exports
│   ├── state.rs         # Screen, PlayMode, LightingMode, Settings, GXT, HighScore, etc.
│   ├── audio.rs         # Radio stations, music, ambience, SFX
│   ├── cheats.rs        # GODOFGTA cheat handling
│   └── (future: gameplay.rs, menu.rs, app.rs)
├── renderer.rs          # Rendering engine (~10k lines)
├── map.rs               # Map/collision logic
├── objects.rs           # Game objects
├── radio.rs             # Radio stations as continuous broadcasts (transmitters)
├── weapons.rs           # Weapon system
├── sty.rs               # Style/sprites
├── scr.rs               # Script VM
├── settings.rs          # Settings persistence
├── save.rs              # Save/load
├── controls.rs          # Input handling
├── tile_anim.rs         # Tile animations
└── video.rs             # Video/movie playback
```

### When to Create New Files
- **New domain concept**: Radio stations → `radio.rs`, Cheats → `cheats.rs`
- **Shared types used by multiple modules**: Screen enum, Settings → `state.rs`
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
1. Created `game/audio.rs` with station constants and helpers
2. Created `game/cheats.rs` with GODOFGTA logic
3. Created `game/state.rs` with shared enums/structs
4. Kept `GameApp` in main file for now (too complex to extract safely yet)

## Code Quality

### Rust Best Practices
- Use `crate::` for internal imports
- Derive `Debug`, `Clone` where appropriate
- Avoid `Box<dyn FnOnce()>` in derive(Debug) structs
- Use `Option<u32>` not `u32` with sentinel values

### Testing
- Run `cargo test` after every change
- 194 tests should pass (2 pre-existing map failures OK)
- Add tests for new modules when possible

## Notes for Future Work

### Planned Refactoring
- [ ] Extract `GameApp` into `game/app.rs`
- [ ] Extract menu rendering into `game/menu.rs`
- [ ] Extract gameplay logic into `game/gameplay.rs`
- [ ] Thin `bin/gta2.rs` to ~100 lines entry point

### Known Issues
- 2 pre-existing map collision test failures (unrelated to recent changes)
- `TextureHandle` doesn't implement `Debug` (affects `Movie` struct)
- Some `unused` warnings in extracted modules (clean up later)

---

*Last updated: 2026-11-24*
*Related: Radio station display bug fix, game module extraction*