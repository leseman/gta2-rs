# Fonts: STY bitmap fonts vs current TTF (research + plan)

Research notes for using GTA2’s original bitmap fonts from `.sty` files, especially
for replacing the current egui TTF lookalikes (notably menu font usage). This is a
plan document; phase 1 (STY font metadata/glyph lookup in `sty.rs`), phase 2
(bitmap glyph rendering) and phase 3 (menu font substitution) are implemented, the
later phases are not.

## Current implementation (rebuild)

- The **front end menus are drawn with the original bitmap font** of the
  frontend style file - font 4 (white) and font 5 (red) of `data/fstyle.sty` -
  and the selected entry is drawn with the red font
  (`src/game/menu.rs`, `src/game/menu_font.rs`).
  The font is scaled down when a menu does not fit into the 640x480 window.
- The **credits roll is drawn with one font of the same file**: font 9 (the
  small one with the white letters and the red shadow).  The colour of a line
  is not a font of its own: the engine swaps the palette of the font for the
  colour of the line, and the style file holds a palette for every colour of
  the roll that no sprite of the file uses - 24 (blue), 25 (red), 26 (white),
  27 (cyan) and 28 (green).  The text of the roll comes from the GXT entry
  `credits`, which carries the colour of every line (`src/game/credits.rs`).
- The **HUD** is drawn with **font 1 of the style file of the city**
  (`wil`, `bil`, `ste`): the small font (12x25 pixels) that has the lower
  case letters as well (`src/renderer/hud.rs`).  The results screen with its
  score table is obsolete - no menu item leads to it - and was removed.
  - The TrueType font of the original game (`MicrogrammaD-Bold.ttf`) is not
    used any more: it is not ours to publish, and the bitmap font of the
    game is the one that counts.  The characters the bitmap font does not
    have are drawn with the standard font of egui.
  - HUD `renderer/hud.rs`: `INFINITE_AMMO_TEXT = "∞"`, rendered with the
    fallback font of egui (the bitmap font of the game does not have the
    sign, so the standard font draws it).
- `sty.rs` parses the STY structure (sections, SPRB/SPRX/SPRG, FONB, palettes)
  and `sty_font.rs` decodes the glyphs of the fonts into egui textures.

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
| 6 | 579 | 144 | Big white font (42px) of the **city** - not the menu font of the front end. |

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

### The accented characters (character set)

The ASCII part of the fonts ends at glyph 94 (`~`).  The accented characters
follow at glyph 95, and the order is **the same in every font of every style
file** (verified in `wil`/`bil`/`ste` fonts 0/2/5/6 and in `fstyle.sty` fonts
4–13):

| glyph | 95 | 96 | 97 | 98 | 99 | 100 | 101 | 102 | 103 | 104 | 105 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| char | `À` | `Á` | `Â` | `Ä` | `Æ` | `Ç` | `È` | `É` | `Ê` | `Ë` | `Ì` |

| glyph | 106 | 107 | 108 | 109 | 110 | 111 | 112 | 113 | 114 | 115 | 116 | 117 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| char | `Í` | `Î` | `Ï` | `Ò` | `Ó` | `Ô` | `Ö` | `Ù` | `Ú` | `Û` | `Ü` | `ß` |

| glyph | 118 | 119 | 120 | 121 | 122 | 123 | 124 | 125 | 126 | 127 | 128 | 129 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| char | `à` | `á` | `â` | `ä` | `æ` | `ç` | `è` | `é` | `ê` | `ë` | `ì` | `í` |

| glyph | 130 | 131 | 132 | 133 | 134 | 135 | 136 | 137 | 138 | 139 | 140 | 141 | 142 | 143 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| char | `î` | `ï` | `ò` | `ó` | `ô` | `ö` | `ù` | `ú` | `û` | `ü` | `Ñ` | `ñ` | `¿` | `¡` |

The table is in the code as `sty::FONT_CHARSET`, with
`sty::font_charset_char(code)` and `sty::font_charset_glyph(char)`.

The user confirmed the start of the table with a STY viewer on `bil.sty`
font 6 (base 579, size 144): `!` is `font/579` (`sprite/1945`), `%` is
`font/583` (`sprite/1949`), `1` is `font/595` (`sprite/1961`), `E` is
`font/615` (`sprite/1981`) and `Â` is `font/676` (`sprite/2042`).  All five
match `glyph = code - 33` for the ASCII ones and the table above for `Â`
(glyph 97).  A test pins these sprite ids.

**Only some fonts have the whole table.**  The menu fonts of the city styles
(font 6) and of the frontend style (fonts 4–13) have the upper case
characters (glyphs 95–117, 140, 142, 143) and empty slots for the lower case
ones (glyphs 118–139 are 1px wide).  The dialogue font (font 1) has the
lower case characters as well.  So a menu label has to be drawn in upper case;
`sty::font_uppercase()` does that with one character per character (`ß` stays
`ß`, unlike `char::to_uppercase`).

### The codes of the translation files

The GXT files store their text as UTF-16, but the characters outside ASCII
use the code points of the game's character set - the same codes as the
fonts, `code = glyph + 33`.  The table above therefore also decodes the
translations, and the codes are the same in every language:

| code | 0x83 | 0x91 | 0x95 | 0x96 | 0x97 | 0x9a | 0x9e | 0xa8 | 0xac | 0xad | 0xaf | 0xb0 |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| char | `Ä` | `Ö` | `Ü` | `ß` | `à` | `ä` | `é` | `ö` | `ü` | `Ñ` | `¿` | `¡` |

This was read out of the shipped translation files by their context:
`g.gxt` writes `SCHÖNEN` with 0x91, `daß` with 0x96 and `Glückwunsch` with
0xac; `f.gxt` writes `terminé` with 0x9e and `l'hôpital` with 0xa7; `s.gxt`
writes `PUNT.MÁX.` with 0x81 and `¡PIÉRDETE!` with 0xb0.

The old German-only fix table (`game/state.rs`) had several codes wrong: it
read 0x91 as `ö`, 0x95 as `ü` and 0x96 as `ü`, while the files use them for
`Ö`, `Ü` and `ß`, and it left the French, Italian and Spanish codes
undecoded.  The decoder now uses the character set of the fonts for every
language.

The menu strings of the translations are harmless: the German ones use `Ö`
and `Ü` (which the upper case character set has) and the Spanish one uses
`Á`; the French, Italian and Spanish menu strings have no accented
characters at all.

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

**Reverse engineering settles it**: the engine advances the pen of a space by
the **width of the sprite of glyph 77**, read from the `SPRX` entry at run time.
The routine at `0x4bf5d0` reads the width byte of the entry
`font_category_base + font_base + 77` (`0x26c` = `8*77 + 4` for the 8 byte
`SPRX` entries), and the callers at `0x4cb0d5`, `0x4cb0ed` and `0x4cc13b` use
that value as the advance of a space.  The height of a line of text is read the
same way: the routine at `0x4bf630` reads the height byte of the `SPRX` entry
of **glyph 32** (the `A`).

So the advance of a space is a property of the style file, not a constant:

| Font | Glyph 77 width = space advance | Glyph 32 height = line height |
|---|---:|---:|
| `fstyle` 4 / 5 (the menu fonts) | 13 px | 22 px |
| `wil` / `ste` / `bil` 1 (the HUD font) | 12 px | 25 px |
| `wil` / `ste` / `bil` 6 | 25 px | 42 px |

`StyFont::space_advance(font)` and `StyFont::line_height(font)` implement this
(`sty/fonts.rs::font_glyph_size` reads the `SPRX` entry).  The rebuild reads both
from the style file at run time, so the menu font gets the advance of the font
it actually uses.

Independent data: the community text generator (`gtamp.com/text/live/fonts.js`,
based on the PHP generator by T.M. and Cuban-Pete) stores per-character widths
indexed by Windows-1252, and its glyph widths match the STY `SPRX` widths
exactly for the mapped fonts (offset 0).  Its **space widths are separate
constants**, and they are a little narrower than the width of glyph 77:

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
width; a width of 0 would skip the character.  The generator uses its own
constants; the engine uses the width of glyph 77.

Gaps (empty/non-rendered slots) are normal. **Do not hardcode extended slots**
(font 5 indices >= ~95, accented/special characters) without visual confirmation
or RE.

### Style-file caveat (the font ids mean different things per file)

The FONB layout differs by STY file:

| STY | FONB (first values) | Font base/count (SPRB font cat) | Notes |
|---|---|---:|---|
| `wil.sty`, `bil.sty`, `ste.sty` | `[7,144,144,144,1,1,145,144]` | base 1366, count 723 | Matches table above; font 6 base 579 is the big white font of the city. |
| `fstyle.sty` | `[14,140,1,1,140,144,144,144,144,144,144,144,144,144,144]` | base 44, count 1722 | Different set; fonts 4 and 5 are the white and the red font of the front end. |

**Implication:** “font id 6” means different things depending on which `.sty` is
loaded.  A font id is only meaningful together with its **source style file** -
which is why the menu font of the front end is “font 4 of `fstyle.sty`” and
not “font 6”.

### Which font is the menu font (Phase 3 finding)

**Reverse engineering of `gta2.exe` answers this: the menus of the front end
are drawn with font 4 (white) and font 5 (red) of `data\fstyle.sty`.**

The chain of evidence:

- The engine loads the frontend style file `data\fstyle.sty` at start-up
  (`0x456bc7` / `0x456bcd`).
- The loader at `0x4bfcc0` branches on the number of fonts (14 for
  `fstyle.sty`) and writes two font numbers into globals: `0x67066c` = **4**
  (the default menu font, used at `0x453d61` → `[esi+0x11c]`) and
  `0x67064c` = **5** (the selected/red font).
- The renderer of the menu pages at `0x457920` swaps the font number for the
  selected row (`0x457d8f`).
- Every draw path uses the fixed text quad colour `0x38d1b717`, so there is
  **no recolouring at run time**: the red of the selected entry comes from the
  palette of the font itself.

The data confirms the mechanism independently.  Font 4 of `fstyle.sty` has a
white body (`[255,255,255]`) with a grey shadow (`[115,115,115]`); font 5 has
the very same glyph shapes and widths in red (`[255,16,0]` body, `[115,0,0]`
shadow).  Both are 21×22 for the `A`.

Earlier notes in this document claimed the opposite - that the menus use font 6
of the city style file and that the engine recolours the selected entry at run
time.  Both claims were wrong:

- The fonts 0-6 of `wil.sty`, `bil.sty` and `ste.sty` are byte-identical, and
  font 6 is the big white font (42px tall, upper case ASCII only) the **city**
  uses - not the front end.
- The palette of font 6 of the city styles has a red shadow ramp, but no
  red-bodied variant of that palette exists in any of the 16384 physical
  palettes, so a runtime hue change would have been needed - and the engine
  does not do one.

The front end of the original game therefore looks different from the city,
and the rebuild now matches it.

## Current gaps in code

- The menus of the front end use the bitmap font of the frontend style file
  (Phase 3), and so does the credits roll.  The **HUD** uses font 1 of the
  style file of the city.  The results screen with its score table is
  obsolete (no menu item leads to it) and was removed.
- The space advance and the height of a line are read from the style file at
  run time (see "The space character / glyph 77").  Where no style file is
  available, the egui fallback font supplies both.
- The character set of the fonts and the decoding of the translations are in
  the code (`sty::FONT_CHARSET`, `game/state.rs`), so the accented characters
  of the translations can be drawn with the menu font.

## Recommended plan

### Phase 1 — STY font metadata (foundation)

Status: **implemented** in `sty/fonts.rs` (`StyFontInfo`, `fonts`,
`font_glyph_sprite_index`, `parse_font_glyph`, `font_char_glyph`,
`font_char_sprite`) with headless tests for `wil`/`bil`/`ste` and `fstyle`.

1. Add to `sty/fonts.rs`:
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

Status: **implemented** in `src/sty_font.rs`, with headless tests.  The
module reuses the `StyFile` of a style file and caches one egui texture per
`(font, glyph)`, loaded with `NEAREST` and tinted when drawn.  The API is
`StyFont::from_path` / `from_sty`, `font_count`, `glyph_count`,
`has_glyph`, `measure_text` and `draw_text` (painter, position, alignment,
text, `TextStyle`).  A character the font is missing - `∞`, or an empty glyph
slot - is drawn with the egui fallback font of the style, and is logged once
per `(font, char)` in debug builds.  The space has no glyph reachable through
the printable mapping (see "The space character / glyph 77"), so the advance of
a space is a property of the style file: it is read from the `SPRX` entry of
glyph 77, the way the engine reads it.  The glyphs carry the palette colours of
the original game and `TextStyle::color` is multiplied with them: `WHITE` keeps
the original art, other colours darken it.  `TextStyle::color_mode` has a
second mode `Recolor`, which replaces the hue of the glyph and keeps its
brightness; the menus of the original game do not need it, because the frontend
style file holds the red glyphs in a font of its own.

Original notes for the phase:

1. New module (suggested): `src/game/sty_font.rs` (or `renderer/sty_font.rs`).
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

### Phase 3 — Menu font substitution

Goal: replace the lookalike TTF for menu/front-end text with STY bitmap font(s),
starting with the title screen while keeping fallbacks.

Status: **implemented.**

**Decision: font 4 (white) and font 5 (red) of the frontend style file
`data\fstyle.sty`**

Earlier drafts of this plan named font 11 of `fstyle.sty`, then font 6 of the
city style file.  Both were wrong.  The reverse engineering of `gta2.exe`
proves that the engine loads `data\fstyle.sty` at start-up (`0x456bc7`) and
keeps two font numbers for the menus: **4** (white) and **5** (red)
(`0x4bfcf7` / `0x4bfd00`).  The renderer of the menu pages swaps the font for
the selected entry (`0x457d8f`), and the text is always drawn with the fixed
colour `0x38d1b717`, so the red is **not** a runtime recolour - font 5 holds
the same glyphs in red.  See "Which font is the menu font" above.

**What was implemented**

- `src/game/menu_font.rs`: the constants of the menu font
  (`MENU_FONT = 4`, `MENU_SELECTED_FONT = 5`, `MENU_STYLE_FILE = "fstyle.sty"`,
  `MENU_FONT_HEIGHT = 22`, `MENU_SPACE_ADVANCE = 13`, the spacing of the menu),
  the `menu_text_style()` helper and `load_menu_font()`.
- `GameApp::menu_font()`: a lazy cache of the `StyFont` of `fstyle.sty`.  The
  menu font does **not** change with the city, because the original game always
  draws its front end with the frontend style file.
- The space advance and the height of a line are **read from the style file at
  run time** (`StyFont::space_advance` / `StyFont::line_height`), exactly the
  way the engine reads them from the `SPRX` entries of glyph 77 and glyph 32.
  The constants are only the fallback for a missing style file.
- `GameApp::draw_menu()`: the titles and the entries of the menu are drawn
  with the bitmap font.  The font is scaled **down** (never up) until the menu
  fits into the 640x480 window - the save list has nine entries, which do not
  fit at the original size.  The invisible widget behind the text keeps the
  mouse working.
- `GameApp::draw_confirm()`: the title and the two entries are drawn with the
  bitmap font; the question in between stays egui text, because a sentence does
  not fit into the width of the window in the font of the game.
- The **selected entry is red**: it is drawn with font 5 of the style file,
  which carries the red of the original game in its palette.  The white font 4
  is used for every other entry.  Nothing is recoloured at run time.
- The **bespoke front end screens** are drawn with the bitmap font as well:
  the area select, the intro, the name entry, the high scores, the delete
  confirmation, the audio setup, the display setup, the control settings and
  the briefs.
- The **credits roll** is drawn with the font 9 of the same file: the small
  one with the white letters and the red shadow.  The colour of a line is
  the palette the font is drawn with, the way the engine swaps the palette of
  the font for the colour of the line; the style file holds the five
  palettes of the roll (24 blue, 25 red, 26 white, 27 cyan, 28 green), none
  of which is used by a sprite of the file.  The red font 12 of the file is
  **not** used for the roll: its letters have a blue shadow, and the red of
  the menus belongs to the selected entry of a menu (font 5).  The yellow
  font 0 of the file is a different face without any digits, so it is not
  used either.
- The menu falls back to the egui font when the style file is missing, so the
  game still starts without the data files.

**Scope**: every menu drawn by `draw_menu()` - title, play, pause, options,
language setup, the save/load/delete lists and the confirm dialogs - their
titles, the bespoke front end screens listed above and the credits roll.

The TrueType font of the original game is not used: the HUD draws its text
with font 1 of the style file of the city, and the standard egui font is
also the fallback for the characters the bitmap font does not have.

**Tests**

- `sty_font.rs`: the space advance is the width of glyph 77 (13 px for the
  menu fonts of `fstyle.sty`, 25 px for font 6 of the city styles), the height
  of a line is the height of the glyph of `A` (22 px / 42 px), the red font
  holds the same glyphs as the white one - white body `[255,255,255]`, red
  body `[255,16,0]` - and the font of the credits roll (font 9) has a
  palette for every colour of the roll (blue `[59,167,247]`, red
  `[183,35,35]`, white `[255,255,255]`, cyan `[0,230,218]`, green
  `[7,230,0]`).
- `game/tests/frontend.rs`: a headless 640x480 frame paints the menu with the bitmap
  font of the style file (the textures are named `sty_font_...`), the selected
  entry is drawn with the red font (`sty_font_5_...`), the menu of the save
  slots fits into the window, and every front end screen uses the bitmap font
  and fits into the window.

**Still open**: the exact kerning rules of the engine (the rebuild advances
the pen by the width of the glyph, like the community generator does).

### Phase 4 — In-game font usage (later)

- Font 0: big centered messages (“WASTED”, etc.) rendered via bitmap font overlay.
- Font 1: dialogue/subtitles/mission text — needs word wrap, line spacing, baseline,
  and color rules.  The **HUD** already uses it (the clock, the ammo, the money and
  the name of the radio station).
- Font 2/5: catalog and confirm usage before adopting.
- Font 3/4: treat as placeholders unless RE proves otherwise.
- `∞` remains a special case: keep egui/TTF fallback or a dedicated icon; do not
  assume it exists in STY fonts.

### Phase 5 — Optional extraction/debug tooling

- Dump glyph sheets + metadata (font_id, glyph_index, char guess, size, empty,
  sprite index) to PNG/JSON/CSV for cataloging and visual verification.
- Optional BMFont/atlas export for external inspection (easier than generating
  TTF/OTF from bitmaps).

## Character mapping policy

- ASCII: `glyph_index = char_code - 33`, from `!` (glyph 0) to `~` (glyph 94).
- Accented characters: the character set of the fonts (`sty::FONT_CHARSET`),
  glyphs 95 to 143.  The codes of the translation files are the codes of the
  same set, so `code = glyph + 33` holds for them as well.
- Missing glyph: return `None`, then fallback (egui or `?`) — behavior depends
  on UI context (menu vs HUD vs debug).
- Symbols beyond the character set (the infinity sign, arrows, ...): do
  **not** guess.  They fall back to egui.
- `∞` (U+221E): keep the egui fallback path (or a HUD-specific sprite) rather
  than forcing it into STY fonts.
- Upper case: the menu fonts have upper case letters only, so the labels of
  the menu are drawn in upper case (`sty::font_uppercase`).

## Tests and validation

- Unit tests: FONB parsing, bounds checks, known glyph indices for `wil.sty`.
- The sprite ids a STY viewer showed for the menu font of `bil.sty` are pinned
  in a test, and the character set is tested both ways (character to glyph and
  code to character).
- Visual checks: render sample strings (`WASTED`, `PLAY`, `OPTIONS`, `CONTINUE`)
  and compare against original (screenshots/manual).
- Menu regression: selection colors, hover/click hit areas, disabled state,
  navigation still works with bitmap text.
- Missing-char behavior: confirm fallback is acceptable and logged in debug.

## Open questions / RE follow-ups

- ~~Which STY/font id is the authoritative menu font for the current frontend flow?~~
  **Answered**: font 4 (white) and font 5 (red) of `data\fstyle.sty`; the
  engine swaps the font for the selected entry.
- ~~How the engine advances a space.~~
  **Answered**: with the width of the sprite of glyph 77, read from the `SPRX`
  entry at run time (13 px for the menu fonts).  The height of a line is read
  the same way from glyph 32 (the `A`).
- ~~How the engine recolours the selected menu entry red.~~
  **Answered**: it does not recolour anything - the style file holds a second
  font with the red glyphs, and the renderer swaps the font for the selected
  entry.
- `first character` in the official formula: its value/source per font, and
  whether any font uses something other than `!` (33).
- Whether the engine upper cases the text of the menu itself, or whether the
  translations were written in upper case (the German menu strings use `Ö`
  and `Ü`, so the upper case codes are the ones the game uses there).
- Spacing/kerning/baseline rules for each font id.  The rebuild advances the
  pen by the width of the glyph and puts the glyphs on a common baseline.
- Which font the dialogue and the mission texts use, and whether the lower
  case characters of the character set (glyphs 118 to 143) are the ones the
  original game shows for the translations.

## References (in repo)

- `src/sty.rs` — STY parsing, SPRB/SPRX/SPRG, palettes, the cars and the
  objects.
- `src/sty/fonts.rs` — the fonts of the style file (`StyFontInfo`, `fonts`,
  the glyphs).
- `src/sty/sprites.rs` — the sprites of the style file (`parse_sprite`).
- `src/sty/deltas.rs` — the `DELX`/`DELS` chunks (the deltas of the damage).
- `src/sty_font.rs` — the bitmap font of the game and the egui fallback for
  the characters it does not have.
- `src/game/menu.rs` — menu rendering (the bitmap font of `fstyle.sty`).
- `src/renderer/hud.rs` — HUD text with font 1 of the city style (clock, ammo,
  money, the name of the radio station, the `∞` handling).
- `docs/game-re.md` — notes mentioning fonts/HUD.
- `data/*.sty` — `wil/bil/ste/fstyle` font data.