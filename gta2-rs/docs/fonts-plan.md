# Fonts: STY bitmap fonts vs current TTF (research + plan)

Research notes for using GTA2’s original bitmap fonts from `.sty` files, especially
for replacing the current egui TTF lookalikes (notably menu font usage). This is a
plan document; phase 1 (STY font metadata/glyph lookup in `sty.rs`) is implemented,
the later phases are not.

## Current implementation (rebuild)

- UI/menu/HUD text uses **egui with TTF fonts**, not STY bitmap fonts.
  - `gta2-rs/src/game/fonts.rs` loads `MicrogrammaD-Bold.ttf` (searched near exe
    and in common repo locations), registers it as font `microgramma`, and keeps
    fallback fonts behind it (for missing glyphs like `∞`).
  - HUD `renderer/hud.rs`: `INFINITE_AMMO_TEXT = "∞"`, rendered via egui text
    (falls back to TTF fallback fonts because the game font lacks the glyph).
- Menu text is drawn with `egui::RichText` in `gta2-rs/src/game/menu.rs` (many
  `.heading()` calls). There is no STY font renderer or FONB parser in the codebase.
- `sty.rs` already parses STY structure (sections, SPRB/SPRX/SPRG, palettes) and
  has `parse_sprite()` for sprite graphics. It does **not** parse `FONB`.

## STY font format (findings)

### Relevant sections

- **SPRB**: cumulative bases for sprite categories (engine-style conversion).
  - Categories (from `sty.rs` comments): car, ped, code object, map object, user,
    **font**.
  - Observed `wil.sty` / `bil.sty` / `ste.sty`: counts `[77, 474, 552, 90, 173, 723]`,
    bases `[0, 77, 551, 1103, 1193, 1366]`. So **font sprite base = 1366**, **723**
    font sprites total.
- **FONB** (not parsed yet): font metadata.
  - `wil.sty` raw: 16 bytes = 8 × u16: `[7, 144, 144, 144, 1, 1, 145, 144]`.
    - Interpreted as: `font_count = 7`, followed by sizes per font:
      `[144, 144, 144, 1, 1, 145, 144]`.
    - Cumulative glyph bases within the font sprite range:
      `0, 144, 288, 432, 433, 434, 579` (sum 723).
  - This matches the user’s table:

| Font id | Base (within font sprites) | Size | Notes (from inspection) |
|---:|---:|---:|---|
| 0 | 0 | 144 | Big font (e.g. WASTED); large glyphs (~64px height in sampled cases). |
| 1 | 144 | 144 | Dialogue/text font with broad ASCII coverage (~25px sampled). |
| 2 | 288 | 144 | Present; purpose not yet confirmed. |
| 3 | 432 | 1 | Placeholder/block (16×17, mostly filled in sample). |
| 4 | 433 | 1 | Placeholder/block (32×34, mostly filled in sample). |
| 5 | 434 | 145 | ASCII-like base mapping plus extra/high-index glyphs (extended chars). |
| 6 | 579 | 144 | Menu-like font in city styles (used as target for menu substitution). |

### Glyph/sprite encoding

- **SPRX** entry is 8 bytes. Existing `StyFile::parse_sprite()` reads:
  `u32 data_ptr`, `u8 width`, `u8 height` (rows of 256 bytes in `SPRG`, index 0
  transparent). Palette: `SpritePalette::Own` → `sprite_base + global_sprite_index`.
- Global sprite index for a glyph:
  `font_category_base + font_glyph_base(font_id) + glyph_index`
  where `font_category_base` comes from `sprite_graphic_bases()[5]`.

### Glyph-to-character mapping

**`glyph_index = char_code - 33`** for printable characters (verified
visually against `wil.sty` font 6 and `fstyle.sty` font 11):

- Glyph 0 is the exclamation mark `!`, glyph 15 is `0`, glyph 32 is `A`,
  glyph 33 is `B` (the glyphs start at `!`, not at the space).
- Font 0/1/6 and the frontend fonts all follow the same `char_code - 33`
  layout in the sampled styles.

The official STY documentation (section 7, FONB) states the general formula as

```
sprite_index = (character code – first character) + font sprite base + font base
```

where `first character` is a per-font constant. The document **does not define
`first character`** anywhere. The user confirmed in `bil.sty` that the big font
starts at `!`: `font/0` is `!` (17×64, virtual palette `sprite/1366`) and
`font/32` is `A` (33×64, `sprite/1398`). So for the observed fonts
`first character = 33`, which gives `glyph_index = char_code - 33`, i.e. the
same mapping used in the code.

Consequence: with `first character = '!'` (33), a space (char 32) cannot be
produced by the formula at all — its index would be `-1`. The original engine
must handle the space separately from the glyph table (see the next section).

Earlier notes in this document used `char_code - 32` (space at glyph 0);
that was an off-by-one from reading glyph sizes only. Rendering the glyphs
showed the error: glyph 0 is a vertical bar with a gap (`!`), glyph 1 is the
double quote, glyph 25 is the colon, and so on.

### The space character / glyph 77

The fonts do not expose a space through the printable mapping. The obvious
"blank" candidate is **glyph 77** (index 77 under `-33` is the `n` slot), which
is a different thing in each font. Measured from `wil`/`bil`/`ste` (identical)
and `fstyle.sty`:

| Font | Glyph 77 sprite | Size | Pixels | What it is |
|---|---:|---:|---:|---|
| city font 0 | — | 31×64 | 94 | open-bottom `∩` box (missing-glyph placeholder) |
| city font 1 | — | 12×25 | 115 | real lowercase `n` |
| city font 2 | — | 12×30 | 21 | open-bottom `∩` box |
| city font 5 | — | 15×32 | 23 | open-bottom `∩` box |
| city font 6 | global sprite 2022 (`1366+579+77`) | 25×42 | 0 | fully transparent blank |
| fstyle 4/5 | — | 13×22 | 0 | blank |
| fstyle 6/7 | — | 8×14 | 0 | blank |
| fstyle 8 | — | 13×22 | 0 | blank |
| fstyle 9/10 | — | 11×18 | 0 | blank |
| fstyle 11/12/13 | — | 17×29 | 0 | blank |

Observed facts:

- City font 6 and fstyle fonts 4–13 draw glyph 77 as a real-sized, fully
  transparent slot (~0.55–0.6 em: 25×42 for the 42px menu font, 17×29 for the
  29px, 8×14 for the 14px). That is the strongest "dedicated blank slot"
  candidate.
- City fonts 0/2/5 draw glyph 77 as an open-bottom `∩` box (a missing-glyph
  placeholder), and city font 1 draws a real `n`. These fonts are
  uppercase-only / partially filled, so glyph 77 is not a space there.
- Glyph 7 is `(` in fonts 0/1/6; in fonts 2/5 it is only a 2px-wide blank
  placeholder for a missing `(`. So `'` is followed by `(` — there is no space
  slot between them.
- Under `-33`, glyph 77 is the `n` slot, and the official formula cannot reach
  char 32 with `first character = '!'`; there is no evidence that any character
  code maps to glyph 77.

Independent data: the community text generator (`gtamp.com/text/live/fonts.js`,
based on the PHP generator by T.M. and Cuban-Pete) stores per-character widths
indexed by Windows-1252, and its glyph widths match the STY `SPRX` widths
exactly for the mapped fonts (offset 0). Its **space widths are separate
constants and do not equal glyph 77's sprite width**:

| Generator font | STY font | Generator space width | Glyph 77 width |
|---|---|---:|---:|
| `large` | `wil/bil/ste` 0 | 27 | 31 |
| `car` | `wil/bil/ste` 2 | 13 | 12 |
| `street` | `wil/bil/ste` 5 | 14 | 15 |
| `pcwide` | `wil/bil/ste` 6 | 22 | 25 |
| `menu4/5` | `fstyle` 4/5 | 11 | 13 |
| `menu6/7` | `fstyle` 6/7 | 6 | 8 |
| `menu8` | `fstyle` 8 | 11 | 13 |
| `menu9/10` | `fstyle` 9/10 | 9 | 11 |
| `menu11/12/13` | `fstyle` 11–13 | 15 | 17 |

`normal` (space 9) and `ps1` (space 6) match no STY font. The generator's
images also contain a blank strip at x=0 so layout advances by the stored
width; a width of 0 would skip the character.

Conclusion for now: glyph 77 is most likely a **per-font blank/placeholder
slot**, not a universal space glyph. The space is probably a per-font constant
advance in the engine (roughly `glyph77_width - 2..4`, or a hardcoded value),
but that is **not confirmed**. Keep the `StyFont` fallback space advance until
there is engine evidence; do not adopt glyph 77 or the generator's constants as
the space advance without it.

Gaps (empty/non-rendered slots) are normal. **Do not hardcode extended slots**
(font 5 indices >= ~95, accented/special characters) without visual confirmation
or RE.

### Style-file caveat (important for “menu font 6”)

The FONB layout differs by STY file:

| STY | FONB (first values) | Font base/count (SPRB font cat) | Notes |
|---|---|---:|---|
| `wil.sty`, `bil.sty`, `ste.sty` | `[7,144,144,144,1,1,145,144]` | base 1366, count 723 | Matches table above; font 6 base 579 is menu-like in these styles. |
| `fstyle.sty` | `[14,140,1,1,140,144,144,144,144,144,144,144,144,144,144]` | base 44, count 1722 | Different set; sampled menu-like 29px glyphs appear at font ids 11–13. |

**Implication:** “font id 6” means different things depending on which `.sty` is
loaded. Menu substitution must specify the **source style file** and confirm which
font id is the original menu font in that context (frontend uses `fstyle.sty` in
practice? verify).

## Current gaps in code

- STY fonts can be measured and drawn (`sty_font.rs`), but no game screen uses
  them yet: menu/HUD/UI text still goes through egui TTF fonts, with `∞`
  handled by the fallback fonts.
- The space advance is the fallback font's space (see Phase 2).

## Recommended plan

### Phase 1 — STY font metadata (foundation)

Status: **implemented** in `sty.rs` (`StyFontInfo`, `fonts`,
`font_glyph_sprite_index`, `parse_font_glyph`, `font_char_glyph`,
`font_char_sprite`) with headless tests for `wil`/`bil`/`ste` and `fstyle`.

1. Add to `sty.rs`:
   - `StyFontInfo { base: u16, size: u16 }` (or equivalent).
   - `StyFile::fonts() -> Vec<StyFontInfo>` parsing FONB (`u16 count`, then `count` × `u16 size`, cumulative base).
   - `font_glyph_sprite_index(font_id, glyph_index) -> Option<usize>` =
     `sprite_graphic_bases()[5] + font.base + glyph_index` (bounds-checked).
   - Convenience helpers: `font_glyph_sprite_index(font_id, glyph_index)`,
     `parse_font_glyph(pal, font_id, glyph_index)`, `font_char_glyph(font_id, ch)`
     and `font_char_sprite(font_id, ch)` using `ch as u32 - 33`.
2. Tests:
   - Parse `wil.sty`: 7 fonts, expected bases/sizes, sum == SPRB font count,
     known indices (`!` → base sprite, `'A'` → base+579+32 for font 6).
   - Parse `fstyle.sty`: non-empty font list, sensible totals.

### Phase 2 — Bitmap glyph rendering + cache

Status: **implemented** in `gta2-rs/src/sty_font.rs`, with headless tests.  The
module reuses the `StyFile` of a style file and caches one egui texture per
`(font, glyph)`, loaded with `NEAREST` and tinted when drawn.  The API is
`StyFont::from_path` / `from_sty`, `font_count`, `glyph_count`,
`has_glyph`, `measure_text` and `draw_text` (painter, position, alignment,
text, `TextStyle`).  A character the font is missing - `∞`, or an empty glyph
slot - is drawn with the egui fallback font of the style, and is logged once
per `(font, char)` in debug builds.  The space has no glyph reachable through
the printable mapping (see "The space character / glyph 77"); the fallback font
currently supplies its advance, so set the fallback size to the height of the
STY glyphs.  Adopt a measured/constant space advance per font only once engine
behaviour is confirmed.  The glyphs carry the palette colours of the
original game (a red menu font, for example) and `TextStyle::color` is
multiplied with them: `WHITE` keeps the original art, other colours darken
it.  Recolouring a glyph to another hue would need a mask/luminance mode and
is left to Phase 3, once the per-state colours of the original are confirmed.

Original notes for the phase:

1. New module (suggested): `gta2-rs/src/game/sty_font.rs` (or `renderer/sty_font.rs`).
2. Data model:
   - Load `StyFile` + `PaletteData` for the chosen style (e.g. `fstyle.sty` for menu).
   - Cache decoded glyphs as egui textures: key by `(font_id, glyph_index, tint)` or
     cache white RGBA and apply tint via `painter.image(..., tint_color)`.
3. API (conceptual):
   - `measure_text(text, font_id, scale) -> egui::Vec2`
   - `draw_text(ui/painter, pos, text, font_id, scale, color, align) -> Rect`
   - `has_glyph(font_id, char) -> bool`
4. Missing glyph policy:
   - Fallback to egui/TTF for unsupported characters, or draw `?` (configurable).
   - In dev/debug, log once per `(font_id, char)` missing to avoid spam.
5. Performance:
   - Cache textures (or an atlas) per style+font; `NEAREST` sampling.
   - Prefer drawing whole strings in batches when feasible.

### Phase 3 — Menu font substitution (font 6 focus)

Goal: replace the lookalike TTF for menu/front-end text with STY bitmap font(s),
starting with menu font 6 while keeping fallbacks.

1. **Identify the correct source STY + font id**:
   - Confirm whether menus use `fstyle.sty` fonts or `wil/bil/ste.sty` fonts in the
     current flow (frontend vs in-game). This is the main “mapping correctness”
     risk before implementation.
2. **Load font cache in `GameApp`** (e.g. `menu_font_cache: Option<StyFontCache>`),
   loaded from `data/fstyle.sty` at startup (or the confirmed source), with
   graceful fallback if missing.
3. **Add a menu text helper**:
   - `menu_label(...)` / `menu_button_text(...)` that draws STY glyphs, returns
     `Response` for hover/click parity, and applies white/red/gray colors via tint.
4. **Incremental replacement in `game/menu.rs`**:
   - Start with `draw_menu` titles, main menu, options headers, and common labels.
   - Keep egui for: text editing fields, multi-line body text that needs wrapping,
     and any controls where bitmap layout is awkward.
   - Keep TTF fallback global for non-menu screens until parity is validated.
5. **Character normalization** (optional, menu-only):
   - Consider mapping `a-z -> A-Z` if a font only has uppercase glyphs (verify
     visually first). Gate behind a flag/config.

### Phase 4 — In-game font usage (later)

- Font 0: big centered messages (“WASTED”, etc.) rendered via bitmap font overlay.
- Font 1: dialogue/subtitles/mission text — needs word wrap, line spacing, baseline,
  and color rules.
- Font 2/5: catalog and confirm usage before adopting.
- Font 3/4: treat as placeholders unless RE proves otherwise.
- `∞` remains a special case: keep egui/TTF fallback or a dedicated icon; do not
  assume it exists in STY fonts.

### Phase 5 — Optional extraction/debug tooling

- Dump glyph sheets + metadata (font_id, glyph_index, char guess, size, empty,
  sprite index) to PNG/JSON/CSV for cataloging and visual verification.
- Optional BMFont/atlas export for external inspection (easier than generating
  TTF/OTF from bitmaps).

## Character mapping policy (proposed)

- Default: `glyph_index = char_code - 33` for Unicode code points that map into
  the range used by the font (0..143/144/145 depending on font size, starting
  at `!`).
- Missing glyph: return `None`, then fallback (egui or `?`) — behavior depends
  on UI context (menu vs HUD vs debug).
- Extended characters (accented, symbols beyond ASCII block): do **not** guess.
  Build a mapping table only after extraction/verification.
- `∞` (U+221E): keep current TTF fallback path (or a HUD-specific sprite) rather
  than forcing it into STY fonts.

## Tests and validation

- Unit tests: FONB parsing, bounds checks, known glyph indices for `wil.sty`.
- Visual checks: render sample strings (`WASTED`, `PLAY`, `OPTIONS`, `CONTINUE`)
  and compare against original (screenshots/manual).
- Menu regression: selection colors, hover/click hit areas, disabled state,
  navigation still works with bitmap text.
- Missing-char behavior: confirm fallback is acceptable and logged in debug.

## Open questions / RE follow-ups

- Which STY/font id is the authoritative menu font for the current frontend flow?
  (`fstyle.sty` fonts vs city `wil/bil/ste` fonts.)
- `first character` in the official formula: its value/source per font, and
  whether any font uses something other than `!` (33).
- How the engine advances a space: hardcoded constant vs per-font value vs a
  glyph reference. Is glyph 77 ever referenced by a character code?
- Exact extended charset for font 5 (and any extended glyphs in 0/1/2/6).
- Spacing/kerning/baseline/line-height rules for each font id.
- Whether original draws STY fonts with recolor/tint/shadow effects in specific
  contexts (menus, HUD, dialogue).
- Any case conversion or substitution rules (e.g. lowercase → uppercase in menus).

## References (in repo)

- `gta2-rs/src/sty.rs` — STY parsing, SPRB/SPRX/SPRG, `parse_sprite`, palettes.
- `gta2-rs/src/game/fonts.rs` — current TTF loading + fallback fonts.
- `gta2-rs/src/game/menu.rs` — menu rendering (current egui text usage).
- `gta2-rs/src/renderer/hud.rs` — HUD text (clock, money, `∞` handling).
- `gta2-rs/docs/game-re.md` — notes mentioning fonts/HUD.
- `data/*.sty` — `wil/bil/ste/fstyle` font data.