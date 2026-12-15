# Rusty GTA2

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

## Running the game

The game needs an install of GTA2.
Upon running the game, it will ask for the target directory of your game files.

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
cargo-audit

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

The codes that change the world stay on until `NOMORECHEATING` undoes them.
The money the player has earned stays.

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

See [`docs/game-re.md`](docs/game-re.md) for detailed reverse-engineering notes 
on the original GTA2 engine mechanics.

### Key Features Implemented
- Menu screen and settings
- Navigating all maps (walking, jumping, falling)
- Guns (with an exception of the Electrogun and Flamethrower)
- Cars, driving, jacking cars, car sounds, radio stations
- Map feature (new!)
- Dynamic lightening (new!)
- Peds

## Legal

The code of this repository is released under the MIT license; see
[LICENSE](LICENSE).

This project is a fan reimplementation of *Grand Theft Auto 2* (1999) by DMA
Design / Rockstar Games.  It is not affiliated with, endorsed by or connected
to DMA Design, Rockstar Games or Take-Two Interactive.  No original game
asset is included here: the maps, the music, the sounds, the movies and the
pictures of the front end are part of an install of the original game and
remain the property of their owners.  Please support the original games.
