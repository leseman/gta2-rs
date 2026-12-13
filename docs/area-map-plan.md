# The map of the area

**Goal:** show a flat, top down map of the area in the pause menu.

**Status:** the plan has been implemented.  The map is built in
`src/game/area_map.rs`, the screen of the map is `Screen::AreaMap` and the
pause menu offers it.  The pictures of the screens are written by the
ignored test `write_the_previews_of_the_front_end` into
`target/frontend-preview`:

```text
cargo test --lib write_the_previews -- --ignored
```

The original game has no map screen: the `Map` entry of the pause menu is
greyed out and cannot be chosen.  The map of the area is therefore an
addition of the rebuild - it is drawn from the data of the GMP map file, the
way the map is drawn in the game itself, only without the perspective.

The work is split into the phases below.  All of them are done.

## Phase 1 - The picture of the map

`src/game/area_map.rs` builds the picture of the map:

- The map is a grid of 256 x 256 cells and every cell of the GMP map is one
  world unit wide, so the picture has one pixel per cell.
- The ground of a cell is the **lowest** block of its column: the blocks
  above it are the floors of the buildings and the bridges.  A block with the
  number 0 is air and is skipped, so a bridge over the water is drawn as a
  bridge and not as water.
- The colour of a cell comes from the surface type of its ground block
  (`BlockType::Road`, `Pavement`, `Field`) or from the water group of the
  tile graphic the block is covered with (`TileGroups::is_water`).
- Two styles are possible: `MapStyle::Surfaces` gives every surface a colour
  of its own, `MapStyle::Tiles` gives every cell the average colour of the
  tile graphic of its ground.  The first one is easier to read, the second
  one shows the city as it is.
- The colour of a tile graphic is only calculated once for the whole map
  (there are 1024 of them), so the map of an area takes about 150 ms in a
  debug build and much less in a release build.

The pictures of the three areas are written into `target/frontend-preview` by
the ignored test `write_the_maps_of_the_areas`:

```text
cargo test --lib write_the_maps_of_the_areas -- --ignored
```

## Phase 2 - The state of the game

- The map of the area is built when the area is loaded (`game::gameplay::load_map`)
  and is kept in the app (`GameApp::area_map`).
- The map is thrown away when the run ends, so the picture of the area is
  not held while another area is played.
- The way the map is drawn (`GameApp::map_style`) is remembered, so the map
  of the next area is drawn the same way.

## Phase 3 - The screen of the map

- A new screen (`Screen::AreaMap`) is opened from the pause menu.
- The picture of the map is drawn in the design space of the front end
  (640 x 480 pixels) as a square of 480 x 480 pixels on the left of the
  screen, scaled up with the nearest neighbour filter, so the cells of the
  map stay sharp.
- The player is marked with a red dot; the position comes from the renderer.
  The position in the world is the position in the map file, so the cell of
  the player is the cell of the map.
- The name of the area (`Downtown`, `Residential` or `Industrial`), the name
  of the neighbourhood the player is in (`Fruitbat`, `Zarelli`, ...) and the
  legend of the colours are drawn with the bitmap font of the game, the way
  the other screens of the front end do it.
- The name of the neighbourhood comes from the navigation zones of the map
  file: the zones are named after the keys of the translation file, which
  hold the name of the neighbourhood (`m37` is `Fruitbat` in Downtown).
- The key `T` swaps the map between the colours of the surfaces and the
  colours of the city.
- `ESC` and `ENTER` go back to the pause menu.

## Phase 4 - The menu

- The `Map` entry of the pause menu is enabled and opens the screen of the
  map.
- The left panel of the pause menu keeps the picture of the area it had
  before (`2_level*.tga`), like every other row of the menu: the map is
  only shown on the screen of the map.

## Tests

- `area_map.rs`: the picture of the map has the size of the grid, a cell
  without any ground is black.
- `game/tests/frontend.rs`: the pause menu offers the map, the screen of the map goes
  back to the pause menu, the areas have the names of the districts, loading
  an area builds its map (the last one needs the data of the original game,
  so it is ignored).
- The pictures of the screens are written by the ignored test
  `write_the_previews_of_the_front_end` into `target/frontend-preview`:
  `area_map.png`, `area_map_tiles.png` and `pause_menu_map.png`.
