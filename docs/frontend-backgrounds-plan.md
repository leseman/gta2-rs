# Frontend backgrounds: original composition + implementation plan

Research notes and an implementation plan for using the original
`data/frontend/*.tga` images as the backgrounds of the rebuild's front end.

This document records how the original game composes the menu screens, the
decisions taken for the rebuild, and the path that was followed to reproduce
them. Font rendering is out of scope here and is tracked separately in
`docs/fonts-plan.md`.

**Status:** the plan has been implemented. The decoder lives in
`src/game/frontend_tga.rs`, the pictures, the design space and the screen
mapping in `src/game/frontend.rs`. `src/game/preview.rs` writes the screens
of the front end as PNG files, so they can be compared with the original
without starting the game:

```text
cargo test --lib write_the_previews -- --ignored
```

The pictures are written into `target/frontend-preview`.

## Bottom line

- The front end is **not one image per screen**. A normal menu screen is a
  **two-piece composite**:
  - a **278×480 left panel** blitted at `(0, 0)`, and
  - a **362×480 right background** blitted at `(278, 0)`.
- The **left panel is swapped while the cursor moves**, based on the currently
  highlighted menu option. The right background normally stays put.
- A handful of "results" screens use a **single 640×480 image** instead.
- Text, arrows and circles are drawn **at runtime on top** of the background.
  They are not baked into the TGAs.
- The original **pins the front end to 640×480** and only switches to the
  configured resolution when gameplay starts.
- The rebuild should therefore treat the front end as a fixed **640×480 design
  space**, aspect-fit and letterboxed into the window, with the whole
  composition scaled by one factor.
- Decode the TGAs **directly**. They are uncompressed 16-bit RGB555 and need no
  conversion step, no `image` crate and no PNG bake.

## Current implementation (rebuild)

- Every front-end screen is drawn with egui text/buttons in
  `src/game/menu.rs` (`draw_menu`, `show_title`, `show_play_menu`,
  `show_high_scores`, `show_results`, `show_credits`, ...).
- No `data/frontend/*.tga` is loaded anywhere in the rebuild.
- There is already a working pattern for painting a full-window texture:
  the intro movie in `src/game/app.rs` (`movie` branch) decodes frames into
  `egui::ColorImage`, uploads a `TextureHandle`, and paints it aspect-fit with
  black bars (`movie_display_size`, `src/game/menu.rs`).
- Sprite/HUD textures already use `egui::TextureOptions::NEAREST`.
- `game_root` and the `data_file()` helper (`src/game/audio.rs`) locate files
  relative to the install, so `data/frontend/<name>.tga` is easy to reach.

## Original engine: how the screens are composed

Reference: `CriminalRETeam/gta2_re`, `Source/Frontend.cpp` (decompiled retail
build) and `Source/winmain.cpp`.

### Render order

`Frontend::Render_4ADFB0` (0x4ADFB0) does, every frame:

```cpp
MakeScreenTableAndSetWindow_5D7D30();
pgbh_BeginScene();
DrawBackground_4B6E10();     // the TGA composition
DrawCurrentState_4ADF50();   // menu text, dialogs, score tables, credits
pgbh_EndScene();
pVid_FlipBuffers(...);
```

So the background is always laid down first and everything else is drawn on
top. Confirmation dialogs keep the current background.

### The two-half rule

`Frontend::DrawBackground_4B6E10` (0x4B6E10) is the whole composition rule:

```cpp
if (screen == GameOver || RedBar || BlueBar || Loading
    || HiScoresDisplay || Credits)
{
    BlitImage(tga[screen.idx], 0, 0, 640, 480, 0, 0);   // full screen
}
else
{
    BlitImage(tga[screen.left],  0, 0, 278, 480,   0, 0); // left panel
    BlitImage(tga[screen.right], 0, 0, 362, 480, 278, 0); // right background
}
```

`pgbh_BlitImage` takes integer source/destination pixels and has no scale
parameter. The TGAs are exactly 278×480, 362×480 or 640×480, so there is no
cropping or stretching. `278 + 362 = 640`.

The split was verified numerically: `2_name.tga`'s rightmost column matches
`2.tga`'s leftmost column on 332 of 480 rows exactly (mean channel difference
14.7/255), which is the seam at `x = 278`.

### Screen → image table

`Frontend::GetTgaIdxsForMenuScreen_4B6B00` (0x4B6B00) maps a `MenuScreen` to
two indices into `tgaArray_61F0C8` (`Source/Frontend.cpp:280`).

Two-piece screens:

| `MenuScreen` | Left (278×480) | Right (362×480) |
|---|---|---|
| `Options_0` | `1_options.tga` | `1.tga` |
| `Play_1` | `1_play.tga` | `1.tga` |
| `Quit_2` | `1_quit.tga` | `1.tga` |
| `BonusAC_3` | `2_bonus1.tga` | `2.tga` |
| `BonusDF_4` | `2_bonus2.tga` | `2.tga` |
| `BonusGI_5` | `2_bonus3.tga` | `2.tga` |
| `ViewHiScore_6` | `2_league.tga` | `2.tga` |
| `PlayArea1_7` | `2_level1.tga` | `2.tga` |
| `PlayArea2_8` | `2_level2.tga` | `2.tga` |
| `PlayArea3_9` | `2_level3.tga` | `2.tga` |
| `EnterPlayerName_10` | `2_name.tga` | `2.tga` |
| `ResumeLoadSave_11` | `2_restart.tga` | `2.tga` |

Full-screen screens (640×480):

| `MenuScreen` | Image | Role |
|---|---|---|
| `HiScoresDisplay_12` | `3_tables.tga` | high-score tables |
| `GameOver_13` | `playerdead.tga` | player died |
| `BlueBar_14` | `mplose.tga` | multiplayer loss |
| `Loading_15` | `gamecomplete.tga` | game complete / nice try |
| `RedBar_16` | `levelcomplete.tga` | area/bonus complete, results, quit, parental |
| `Credits_17` | `credits.tga` + `mask3.tga` | credits roll |

### Selection-driven background

`Frontend::UpdateMenuScreen_4B6780` picks the `MenuScreen` from the **currently
selected option**, not from the page:

- **Start menu** (`MENUPAGE_START_MENU`): selection 0 → `Play_1`,
  1 → `Options_0`, 2 → `Quit_2`. Right side stays `1.tga`; the left artwork
  swaps between `1_play`, `1_options`, `1_quit`.
- **Play page** (`MENUPAGE_PLAY`): selection 0 → `2_name`, 1 → `2_restart`,
  2 → `2_league`, 3 → `2_level1..3` (by area), 4 → `2_bonus1..3` (by area).
  Right side stays `2.tga`.
- High scores → `3_tables`; player dead → `playerdead`; area/bonus/results/
  parental → `levelcomplete`; game complete/nice try → `gamecomplete`;
  credits → `credits`.

The rebuild must therefore re-select the left panel whenever the highlighted
entry changes, not once per screen.

### Foreground drawn at runtime

- **Menu text** comes from the GXT and is drawn at hard-coded 640×480
  coordinates (`Frontend::SetupMenuStringsOptionsElements_4B0220`). Examples:
  - Start menu options at `x = 300`, `y = 250 / 270 / 290`.
  - `GTA2 Vx.y` at `(300, 460)`.
  - Play page options at `x = 300`, `y = 210 / 230 / 250 / 270 / 350`.
- **Arrows and circles** are engine sprites drawn with `DrawFigure_5D7EC0`
  (shape IDs 2, 37, 38, 40, 41). They are not in the frontend TGAs.
- **Credits**: `Frontend::DrawCredits_4B7AE0` scrolls the credit lines over
  `credits.tga` and draws `mask3.tga` (451×144 at `(85, 0)`) **last**. Note that
  `mask3.tga` is an exact copy of the `(85, 0)` 451×144 region of `credits.tga`,
  so this is a masking trick: it paints the header region back over the text to
  hide lines that scroll beneath it.

### Masks and dead assets

The engine loads all 25 table entries at startup (`Load_tgas_4B66B0`), but the
background selector only ever returns the indices above. Loaded but never
blitted in this decompilation:

| File | Notes |
|---|---|
| `3.tga` | third right background; no case returns its index |
| `mask.tga` | exactly the top 362×144 of `2.tga`, and ~99% of the same region of `3_tables.tga` |
| `mask2.tga` | exactly the bottom 362×74 strip shared by `1.tga`/`2.tga`/`3.tga` (and the bottom-right strip of the full-screen images); its content is the bottom-right GTA2 logo |
| `demoinfo.tga` | not drawn by `Frontend.cpp` |
| `old 1.tga` | 24bpp, not even in the table (older asset) |

The masks are therefore not independent art: each one is a crop of an existing
background (a region that could be restored/overwritten), which supports them
being leftovers from an earlier menu design. Treat them as unused in the
rebuild pending further RE and do not build features on them.

The right backgrounds are also closely related: `1.tga` and `2.tga` are
pixel-identical except for a 20-row band at `y = 14..33` (exactly 7240 pixels,
the whole band, differ). `3.tga` differs more broadly. So almost all of the
selection-dependent visual change lives in the 278px left panel, not the right
background.

## Resolution and scaling

The original **does not scale the front end**. `ReadScreenSettings_5D8F70`
(`Source/winmain.cpp:621`) forces `640×480` while `bDoFrontEnd_626B68` is true,
and switches to the configured window/fullscreen resolution only when gameplay
starts. There is no zoom in the TGA path.

The assets are native 640×480; there is no higher-resolution source. For the
rebuild this means:

1. Keep a fixed **640×480 design space**.
2. Aspect-fit it into the window and add black bars (it is 4:3; do not stretch
   to 16:9).
3. Scale **all** coordinates — both blits and text/arrow positions — by one
   common factor.

Recommended hybrid for sharp text at high resolution:

- paint the background art with `NEAREST` into the letterboxed 640×480 rect;
- draw text at native window resolution using the same `design → screen`
  transform, so text stays crisp even at non-integer scale.

Scaling modes to support (a setting, not per screen):

| Mode | Formula | Notes |
|---|---|---|
| Aspect fit (default) | `scale = min(w/640, h/480)` | fills the screen; uneven pixels with `NEAREST` |
| Integer | `scale = floor(min(w/640, h/480))` | pixel-perfect; more letterboxing |
| Stretch | independent x/y | **not recommended**; distorts 4:3 art |

## Rebuild screen mapping

The rebuild's `Screen` enum (`src/game/state.rs`) does not match the original's
`MenuPages`. The rebuild has more screens than the original had, so the extra
ones wear the picture of the screen they belong to. The table below is what
the game does now (`src/game/frontend.rs`).

| Rebuild screen | Original equivalent | Background |
|---|---|---|
| `Title` | start menu | `1.tga` right + `1_play`/`1_options`/`1_quit` left by selection |
| `PlayMenu`, `Intro` | play page | `2.tga` right + `2_name`/`2_restart`/`2_league`/`2_level1..3`/`2_bonus1..3` left by selection |
| `AreaSelect` | play page (area arrows) | `2.tga` + `2_level1..3` by area, `2_bonus1..3` by bonus stage, `2_restart` for back |
| `OptionsMenu` and its sub-pages | start-menu OPTIONS / manager | `1.tga` + `1_options` (static) |
| `LoadGame` / `SaveGame` / `DeleteGame` | resume saved status / save list | `2.tga` + `2_restart` |
| `ViewHighScores` | `HiScoresDisplay` | `3_tables.tga` full, the texts on the black right half |
| `Credits` | `Credits_17` | `credits.tga` full + `mask3.tga` header |
| `Playing`, `Pause` | the game | keep the gameplay frame (no frontend TGA) |
| `MainMenu`, `PausePlayMenu` | play page (pause variant) | `2.tga` + left panel, same as `PlayMenu` |
| `PauseMenu`, `Briefs` | in-game overlay | `2.tga` + left panel (see below) |
| `EditName` | player name entry | `2.tga` + `2_name` |
| confirm dialogs (`QuitConfirm`, `NewGameConfirm`, ...) | delete-player dialog | keep the background of the screen they were opened from |

### The screens the original did not have

The rebuild has screens the original never had. They were dressed as
follows, and the reasons are:

- **`PlayMenu`** (start / load / delete / back) is a sub-menu of the play
  page, so it gets `2.tga` and the panel of the row that is selected.
  "Start new game" and "Delete game" work on the player and get `2_name`;
  "Load game" and "Back" work on the saved games and get `2_restart`.
- **`PausePlayMenu`** (save / start / load / delete / back) follows the same
  rule: the rows about the player get `2_name`, the others `2_restart`.
- **`PauseMenu` and `Briefs`** are opened while the game is running. The
  original drew them over the frozen game frame; the rebuild replaces the
  game screen while the menu is open, so they wear the play page instead:
  `2.tga` with `2_restart` for "Resume game" and "Quit game", `2_name` for
  "Play", `2_level1..3` for "Map", `2_league` for "Stats" and "Briefs", and
  `1_options` for "Options".
  The rebuild shows the map of the area in the left panel while the cursor
  is on "Map" (see `docs/area-map-plan.md`), so the picture of the area is
  only used when the map of the area is not there.
- **`EditName`** is the name entry of the original play page, so it gets
  `2.tga` + `2_name`.
- **The confirm dialogs** are drawn on the picture of the screen they were
  opened from, the way the original drew its delete-player dialog on the
  play page. The delete dialog remembers its screen (`delete_confirm_back`),
  the others use the menu stack.

Options are a rebuild-only expansion: the original leaves to the GTA2 Manager,
so reusing `1.tga` + `1_options` for the internal options screens is a
reasonable, faithful-looking choice.

## Design decisions

1. **Decode TGAs directly.** Do not convert to PNG and do not add `image`.
   The format is uncompressed true-colour, 16bpp RGB555 little-endian, opaque,
   bottom-up, with a 26-byte TGA 2.0 footer (and occasional trailing bytes).
   A decoder is ~40 lines and reuses the existing `ColorImage` → `TextureHandle`
   path.
2. **One 640×480 design space.** All layout constants are in original pixels;
   one `frontend_rect()` + `design_pos()` pair converts to the window.
3. **Compose per frame, cache textures.** Backgrounds are two draw calls; the
   textures are decoded and uploaded once per file and reused.
4. **Central choke point.** Paint the background once in the `CentralPanel`
   dispatch in `app.rs` before calling the screen method, instead of editing
   every `show_*`. Dialogs then naturally sit on top.
5. **Graceful absence.** If `data/frontend/` is missing (demo/manager-only
   install), fall back to the current text-only menus without panicking.
6. **Do not depend on dead assets.** `3.tga`, `mask.tga`, `mask2.tga`,
   `demoinfo.tga`, `old 1.tga` are not part of the plan.

### The format of the files, as it really is

The decoder in `src/game/frontend_tga.rs` follows what the files hold, not
what a Targa file is supposed to hold:

- The header is **18 bytes without the image identification field**: bytes 0-1
  are the colour map type, 2-3 the image type, 4-9 the colour map, 10-11 the
  x origin, 12-13 the width, 14-15 the height, 16 the number of bits per
  pixel and 17 the descriptor. A standard header would be one byte longer and
  would put the colour map type and the image type one byte later.
- Only image type 2 (uncompressed true colour) is used; there is no colour
  map.
- 16 bits per pixel are RGB555, little endian: `R=(v>>10)&31`,
  `G=(v>>5)&31`, `B=v&31`, each widened to eight bits with
  `(c<<3)|(c>>2)`. The pictures are opaque, so the alpha is 255 - even
  though the descriptor of some of them claims an attribute bit and some
  pixels have it set.
- 24 bits per pixel are BGR. Only `old 1.tga` uses them, and that file is
  never loaded; the path is there as a safety net.
- The rows come bottom up unless the descriptor has bit `0x20` set. All the
  shipped files are bottom up.
- Exactly `width * height * bytes_per_pixel` bytes are read after the
  header. What follows - the 26-byte Targa 2.0 footer and, for some files,
  a few more bytes - is ignored.
- The dimensions of the files can be checked against their size: the left
  panels are 278×480 (266924 bytes), the right backgrounds 362×480
  (347564), the full screens 640×480 (614444) and `mask3.tga` is 451×144.

## Phased plan

Each phase is independently shippable and must not regress the current menus.
Phases 1–2 are pure infrastructure and can land without any visible change.

All the phases below have been carried out. The notes after each phase say
what the game does today.

### Phase 0 — Documentation and decisions (this document)

**Goal:** record the findings and freeze the approach.

- Capture the composition rule, screen tables, dead assets and scaling policy.
- Decide: direct TGA decode, fixed 640×480 design space, aspect-fit letterbox,
  central background choke point in `app.rs`.
- Link this document from the other front-end docs if useful.

**Acceptance:** this file exists and matches the decompiled behaviour.

### Phase 1 — TGA decoder (foundation, no UI)

**Goal:** turn `data/frontend/*.tga` bytes into RGBA pixels.

Suggested new module: `src/game/frontend_tga.rs`, wired as `mod frontend_tga;`
in `src/game.rs`.

Tasks:

- `struct TgaImage { width: usize, height: usize, rgba: Vec<u8> }`.
- `fn decode_tga(bytes: &[u8]) -> Option<TgaImage>` supporting:
  - image type 2 (uncompressed true-colour);
  - 16bpp RGB555 (`R=(v>>10)&31`, `G=(v>>5)&31`, `B=v&31`, expanded, `A=255`);
  - 24bpp BGR fallback (for `old 1.tga`, even though it is unused);
  - header ID field skip (`18 + id_len`);
  - bottom-up rows unless descriptor bit `0x20` is set (all current files are
    bottom-up, so flip);
  - trailing data ignored (footer / extra bytes).
- Return `None` (not panic) for malformed/short data.
- Unit tests with synthetic headers; optionally a fixture test that decodes a
  real file when the game data is present.

**Files:** `src/game/frontend_tga.rs`, `src/game.rs`.

**Acceptance:** all 26 files decode; dimensions and a few known pixels match;
malformed input returns `None`.

**Done:** `src/game/frontend_tga.rs` holds `TgaImage` and `decode_tga`, with
tests for the 16 and 24 bit pictures, the row order, the attribute bit, the
trailing bytes and the broken files. A test decodes every file of
`data/frontend` and checks the sizes of the ones that matter.

### Phase 2 — Texture cache and design-space layout

**Goal:** reusable loading and coordinate helpers, still with no screen changes.

Tasks:

- A small cache (e.g. `FrontendTextures` with
  `HashMap<String, egui::TextureHandle>`) that:
  - loads `<game_root>/data/frontend/<name>` via `data_file()`;
  - decodes once, uploads `ColorImage::from_rgba_unmultiplied` with `NEAREST`;
  - returns `Option<&TextureHandle>` and remembers failures (no log spam).
- `frontend_rect(available: Rect) -> Rect`: aspect-fit 640×480, centered.
- `design_pos(rect: Rect, x: f32, y: f32) -> Pos2` and
  `design_scale(rect: Rect) -> f32`.
- Paint helpers: `paint_full(ui, tex, rect)` and
  `paint_two(ui, left, right, rect)` splitting at `x = 278`.
- Unit test for the aspect-fit math (wide window → pillarbox; tall → letterbox;
  exact 4:3 → fill).

**Files:** `src/game/frontend_tga.rs`, `src/game/menu.rs` (layout helpers next
to `movie_display_size`), `src/game/app.rs` (cache field).

**Acceptance:** helpers compile and are tested; nothing visible changes yet.

**Done:** the cache and the helpers live in `src/game/frontend.rs`. The cache
holds the textures of the pictures, remembers the ones it could not read and
throws them away when the egui context is replaced. `frontend_rect()` fits
the 640×480 design space into the window, `design_scale()`, `design_pos()`
and `design_rect()` convert the coordinates, and `paint_picture()` and
`paint_two()` draw the pictures.

### Phase 3 — Static two-piece backgrounds on the main screens

**Goal:** first visible result, with a fixed left panel.

Tasks:

- Add a `paint_frontend_background(ui)` method on `GameApp` and call it once in
  the `CentralPanel` dispatch before `show_title` / `show_play_menu` / etc.
- Black-fill the window, compute `frontend_rect`, then:
  - `Title` and the options screens: `1.tga` right + `1_play` (or `1_options`)
    left;
  - `PlayMenu` / `Intro` / `AreaSelect` / save-list screens: `2.tga` right +
    a static left panel (start with `2_name`).
- Keep the existing egui text/buttons unchanged for now.
- Missing `data/frontend` → do nothing (current look remains).

**Files:** `src/game/app.rs`, `src/game/menu.rs`, `src/game/frontend_tga.rs`.

**Acceptance:** title and play screens show the correct art; window resizing
keeps 4:3 with bars; input and navigation are unchanged.

**Done:** `paint_frontend_background()` is called once in the `CentralPanel`
of `app.rs`, before the screen is drawn. The panel of the front end has no
margin, so the whole window is the design space and the black bars around
the picture show.

### Phase 4 — Selection-driven left panel

**Goal:** reproduce the original "art changes as you move the cursor" behaviour.

Tasks:

- On `Title`: map `menu_selected` (or the active entry) 0/1/2 to
  `1_play` / `1_options` / `1_quit`.
- On `PlayMenu`/`Intro`: map the selected row to `2_name` / `2_restart` /
  `2_league` / `2_level1..3` / `2_bonus1..3`.
- `AreaSelect`: map the selected area to `2_level1..3`.
- Swap only the left texture; the right texture stays cached.
- If a file is missing, keep the right background and draw a plain panel.

**Files:** `src/game/app.rs`, `src/game/menu.rs`, `src/game/frontend_tga.rs`.

**Acceptance:** moving the highlight swaps the left artwork with no per-frame
decode (cache hit); the seam at `x = 278` stays aligned.

**Done:** the panel is picked in `frontend_background()` from the row that is
selected. The bonus stages share three pictures, the way the original does:
A to C get `2_bonus1`, D to F `2_bonus2` and G to I `2_bonus3`.

The screen that starts a new game (`AreaSelect`) has three rows and wears the
picture of the row that is selected: the area row wears `2_level1..3` (by the
area), the row of the bonus stages wears `2_bonus1..3` (by the stage) and the
row of the way back wears `2_restart`, like the other screens that go back.

### Phase 5 — Full-screen screens

**Goal:** high scores, results and credits.

Tasks:

- `ViewHighScores` → `3_tables.tga` full screen.
- `Results` → choose by outcome:
  - player died → `playerdead.tga`;
  - area/bonus complete, quit, multiplayer results, parental → `levelcomplete.tga`;
  - game complete / nice try → `gamecomplete.tga`.
- `Credits`: paint `credits.tga` full screen **behind** the existing
  scrolling `paint_credits`, then paint `mask3.tga` (451×144 at design
  `(85, 0)`) **on top** of the text, matching the original order.
- Confirm dialogs keep the current background.

**Files:** `src/game/app.rs`, `src/game/menu.rs`.

**Acceptance:** each screen uses the right image; the credits header overlays
the scroll; text remains readable.

**Done:** `ViewHighScores` gets `3_tables.tga`, the credits get `credits.tga`
with `mask3.tga` (451×144 at design `(85, 0)`) on top of the scrolling text.
The results screen of the rebuild was removed with the score table, so
`playerdead.tga`, `levelcomplete.tga` and `gamecomplete.tga` are not used; a
screen that needs them can pick them up from the same place.

The roll of the credits is drawn in the black column of `credits.tga`: the
artwork of the picture ends at `x = 120` on the left and starts at `x = 520`
on the right, so the column is 400 pixels wide and the lines are centred in
it. The text of the roll comes from the GXT entry `credits`, the way the
original game reads it (`src/game/credits.rs`): the entry holds the whole
roll, a `*` ends a line and a `#` followed by a letter is the colour of the
line that follows it (`W` white, `C` cyan, `B` blue, `G` green). The lines
of the entry are already narrow enough for the column - the longest one is
28 characters, 315 pixels in the font of the roll - so they are not broken
up. The test `the_credits_lines_fit_between_the_artwork` measures every line
with the font of the style file and keeps them inside the column.

The entry begins with twenty empty lines, but the engine never uses the space
that is stored above the first line of the roll, so the roll starts right
away at the bottom of the screen and the rebuild does the same
(`the_credits_roll_starts_without_a_leading_gap`).

### Phase 6 — Align text and overlays to the 640×480 design space

**Goal:** put text exactly where the original does, and scale it with the art.

This phase overlaps with `docs/fonts-plan.md` Phase 3 (bitmap menu text). Do the
coordinate conversion here; font selection stays in that plan.

Tasks:

- Replace egui's automatic layout offsets with design-space positions from
  `SetupMenuStringsOptionsElements_4B0220`:
  - start menu `x=300`, `y=250/270/290`, version at `(300, 460)`;
  - play page `x=300`, `y=210/230/250/270/350`;
  - the results pages use centered x via `GetCenteredXPos`.
- Draw through `design_pos()` and size text by `design_scale()`.
- Arrows/circles: use the sprite atlas when available; until then draw simple
  triangles/circles at the same design coordinates.
- Keep hover/click hit areas working (they can still be computed in design
  space and transformed).

**Files:** `src/game/menu.rs`, possibly `src/game/menu_font.rs`.

**Acceptance:** text and arrows land on the original positions at any window
size; visual comparison against the original screens.

**Done (partly):** the texts of the menus are no longer drawn over the whole
window but over the black right half of the picture, below the logo of the
game: `menu_area()` in `src/game/frontend.rs` returns the area from design
`(300, 130)` to `(640, 480)`, and the screen is drawn inside it. The title
screen does not write "GTA2" any more, because the logo is part of the
picture. The high scores use the same area: `3_tables.tga` has the logo at
the top and a portrait on the left, and its right half is black, so the
texts of the screen belong there. The exact positions of the original
(`x = 300`, the rows at `y = 250/270/290` and so on) are still open: the rows
of the rebuild differ from the rows of the original, so they would have to be
worked out screen by screen.

### Phase 7 — Robustness, fallbacks and polish

**Goal:** make it safe on every install and tidy the edges.

Tasks:

- No `data/frontend/` → log once (debug) and keep the current text-only menus.
- Corrupt TGA → skip that background, keep the menu usable.
- Optional setting for scaling mode (aspect-fit vs integer).
- Preload the handful of used files if hitch on first open is noticeable;
  otherwise keep lazy loading.
- Document the dead assets in this file (already listed) and do not reference
  them in code.
- Check `old 1.tga` is never loaded; the 24bpp path is only a safety net.

**Acceptance:** runs with and without frontend assets; no panics; no log spam.

**Done:** a picture that is missing or broken is remembered, so it is not
looked for again; the screen keeps its plain background and the menu stays
usable. The pictures are read when they are first needed, so the start of
the game is not held up by them.

### Phase 8 — Optional tooling and regression fixtures

**Goal:** make future changes safe and comparable.

- Dev-only command/feature to compose the 640×480 screens and dump PNGs for
  side-by-side comparison.
- A regression test that checks the `2_name`/`2.tga` seam continuity (the same
  check used during research) if fixtures are available.
- Optional: a manifest test that every file named in the mapping table exists.

**Acceptance:** tooling is off by default and builds without extra crates.

**Done:** `src/game/preview.rs` draws a frame of the game into a picture and
writes it as a PNG file, without any crate: the picture is stored in blocks
that are not compressed, which the readers of PNG understand as well as the
compressed ones. The test `write_the_previews_of_the_front_end` writes the
screens of the front end into `target/frontend-preview`; it is marked
`#[ignore]`, so it only runs when it is asked for:

```text
cargo test --lib write_the_previews -- --ignored
```

The tests of the game check that every screen paints the picture it should,
that moving the cursor swaps the panel, that a dialog keeps the picture of
its screen, that the header of the credits is drawn on top of the roll, that
every line of the roll fits between the artwork of the picture and that every
screen still fits into the window.

## Risks and mitigations

| Risk | Mitigation |
|---|---|
| Missing/renamed files in some installs | graceful fallback to text-only menus; log once |
| Wrong byte order or row order | unit tests on synthetic + real data; pin a known pixel |
| Trailing TGA footer / extra bytes | read exactly `w*h*bytes_per_pixel` after the header, ignore the rest |
| Seam visible at `x = 278` | scale both halves by one factor; never scale them independently |
| Text drifts from the art | one design-space transform for blits and text |
| 16:9 distortion | aspect-fit + letterbox; never stretch by default |
| Non-integer upscale shimmer | prefer `NEAREST` + native-resolution text; offer integer mode |
| Collision with the fonts work | this plan only owns background + coordinates; fonts stay in `fonts-plan.md` |

## Tests and validation

- **Unit:** decoder (16bpp, 24bpp, bottom-up, header ID, trailing bytes,
  malformed), aspect-fit math, seam/pixel spot checks.
- **Integration:** each mapped screen paints the expected texture; resizing
  preserves aspect; selection swaps the left panel; credits order is
  background → text → mask.
- **Visual:** compare `Title`, `PlayMenu`, `ViewHighScores`, `Results`,
  `Credits` against the original at 640×480 and at a scaled window.
- **Regression:** navigation, hover/click, dialogs and the movie path still
  work; no per-frame decode.

## Open questions / RE follow-ups

- Why is `3.tga` loaded but never selected? Cut third menu family, or a code
  path missing from the decompilation?
- `mask.tga` and `mask2.tga` are confirmed crops of existing backgrounds
  (top-right region and bottom logo strip respectively) and are never blitted
  in this decompilation. Were they used by an earlier menu design, or by a code
  path outside `Frontend.cpp`?
- Is `demoinfo.tga` used by a demo/replay path outside `Frontend.cpp`?
- Credits draw order is confirmed as background → text → `mask3`, where
  `mask3` is a copy of the header region of `credits.tga`; any fade/scroll
  timing still to verify.
- Whether the original ever scales the front end on some builds (the decomp
  forces 640×480, but verify against other versions).
- Which sprite indices/atlases provide the menu arrows in the rebuild's asset
  set (needed for Phase 6).

## References

- `CriminalRETeam/gta2_re` — `Source/Frontend.cpp`:
  - `Render_4ADFB0` (0x4ADFB0) — frame order
  - `DrawBackground_4B6E10` (0x4B6E10) — two-piece composition
  - `GetTgaIdxsForMenuScreen_4B6B00` (0x4B6B00) — screen → indices
  - `UpdateMenuScreen_4B6780` — selection-driven screen
  - `DrawMenu_4AD140`, `DrawCredits_4B7AE0`
  - `SetupMenuStringsOptionsElements_4B0220` — text/element coordinates
  - `Load_tgas_4B66B0`, `Load_tga_4B6520` — loading
  - `tgaArray_61F0C8` — the 25-entry table
- `CriminalRETeam/gta2_re` — `Source/winmain.cpp`:
  - `ReadScreenSettings_5D8F70` — forces 640×480 while `bDoFrontEnd_626B68`
- `../data/frontend/` — the 26 TGAs.
- `src/game/menu.rs` — current front end and `movie_display_size`.
- `src/game/app.rs` — `CentralPanel` dispatch and movie painting.
- `src/game/state.rs` — `Screen` enum.
- `src/game/audio.rs` — `data_file()`.
- `docs/fonts-plan.md` — bitmap font work (Phase 6 coordination).
