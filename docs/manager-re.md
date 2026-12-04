# ARCHIVED: GTA2 Manager (gta2manager.exe) Reverse-Engineering Notes

> **Status**: **Archived / Historical Reference Only**
>
> The separate `gta2manager.exe` launcher was reverse-engineered and then **removed** from the project. The game (`gta2-rs`) now reads/writes `gta2.toml` directly instead of using the Wine registry. These notes remain for historical context on the original manager's behavior.# GTA2 — `gta2manager.exe` reverse-engineering notes

> **Current Status (2026-11-21)**: The separate `gta2-manager-rs` launcher has been **removed**. Settings are now integrated directly into the game binary (`gta2-rs`). The game reads/writes `gta2.toml` directly instead of using the Wine registry. These notes remain as historical reference for the original `gta2manager.exe` reverse-engineering.

Working notes from static analysis of the GTA2 settings/launcher front-end.
Every address below was read out of the binary (Ghidra 12.1.4 via REA, plus
`objdump -d --arch=i386` on a copy for regions Ghidra did not recognize as
functions). Claims marked **[confirmed]** are direct reads; **[inferred]** are
reasoning on top of reads.

---

## 1. Target

| | |
|---|---|
| File | `gta2manager.exe` |
| SHA-256 | `2c47cc172860f5fb8fd05f4bc9465c322efabfa392c44ecab57ce1222b9f71cb` |
| Format | PE32, i386, GUI subsystem, MFC 4.x |
| Size | 495 616 bytes |
| Link timestamp | 2004-04-29 16:27:48 |
| Image base | `0x400000` |
| Entry point RVA | `0x166fd` |
| `WinMain` | `FUN_00428d72` |

File provenance (2026-11-03): the analyzed `gta2manager.exe` lives in the
original install (`~/Documents/GTA2`, mounted read-only as `/target` in the
REA docker); `gta2.exe` there (v11.44 Vike patch) has SHA-256
`dd5381c7297bc13151bed8d129fa04a267114f92707c096772ebdd5a6cdca5a2`. The
install is **not** part of this repository — the data of the original game is
copyrighted and is never committed.  It is used read-only: the game and the
tests find it through `GTA2_GAME_ROOT` or the `game_root` key of `gta2.toml`.

Sections (VA / size):

| Section | VA | VSize |
|---|---|---|
| `.text` | `0x401000` | `0x36AF4` |
| `.rdata` | `0x438000` | `0xC9D2` |
| `.data` | `0x445000` | `0xAA54` |
| `.rsrc` | `0x450000` | `0x2EA1C` |

Ghidra found 1 967 procedures and 1 358 strings.

The singleton application object lives at **`0x44b278`** (`theApp`)
**[confirmed]** — `movl $0x44b278,%ecx` at `0x435f21` and `0x437acd`.
Notable members used further down:

* `theApp+0x1f0` — current working directory (`GetCurrentDirectoryA`)
* `theApp+0x2f0` — `"<cwd>\GTA2.EXE"` launch path

Both filled by `FUN_0040c3d5` (**[confirmed]**):

```
0x40c3d5  lea 0x1f0(esi),edi ; GetCurrentDirectoryA(0x100, edi)
0x40c3ef  add 0x2f0,esi
0x40c3f7  strcpy-like(esi, edi)          ; "cwd"
0x40c402  append(esi, "\\")              ; 0x43aea0
0x40c40d  append(esi, "GTA2.EXE")        ; 0x43ae94
```

---

## 2. Registry layer

Root: `HKEY_CURRENT_USER\SOFTWARE\DMA Design Ltd\GTA2\<section>`.
The manager only ever addresses **section ids 0–5** **[confirmed]**.

| id | section | path string |
|---|---|---|
| 0 | `Debug` | `0x43ba88` |
| 1 | `Screen` | `0x43baac` |
| 2 | `Control` | `0x43bad0` |
| 3 | `Network` | `0x439448` |
| 4 | `Sound` | `0x43baf8` |
| 5 | `Option` | `0x43bb1c` |
| (6) | `Options` | `0x43bb48` — only referenced by `FUN_00410e50` (key deletion), see below |

`FUN_00410e50(section)` deletes an entire section:
`RegDeleteKeyA(HKEY_CURRENT_USER, "SOFTWARE\DMA Design Ltd\GTA2\<name>")`.
Sections 0–4 map to `Debug`/`Screen`/`Control`/`Network`/`Sound`, but **section 5
maps to `Options` (plural) instead of `Option`** — a bug in the original code, so
the `Option` key can never be reset this way. Its only call site passes `0`, i.e.
it deletes the `Debug` key at startup (see §8.4).

Key open/create: `FUN_00410a61(section, PHKEY out, int create)`
— access `0xF003F` on `HKEY_CURRENT_USER` (`0x80000001`); it first tries
`RegOpenKeyExA`, and if that fails **and** `create != 0` it calls
`RegCreateKeyExA` (empty class string `0x438860`). Return value is **1 = key
already existed, 0 = newly created / failed**, so callers that only need the
handle use the out-parameter, not the result. `section > 5` returns 0 at once.

The `section` argument is an **integer id**, not an HKEY: the function writes the
opened handle back over its own first argument slot, and the callers then use
that slot as the `hKey`. The value helpers below take the section id as their
first argument; every call site also loads the registry singleton `0x44bc88`
into `ECX` (they are class methods, but the object is never dereferenced).

On **key creation** the same function seeds defaults **[confirmed]**:

| section | value | type | default |
|---|---|---|---|
| 4 Sound | `CDVol` | DWORD | `0x7f` |
| 4 Sound | `SFXVol` | DWORD | `0x7f` |
| 3 Network | `PlayerName` | SZ | `GetComputerNameA()` |
| 3 Network | `show_player_names` | DWORD | `1` |
| 3 Network | `protocol_selected` | DWORD | `0` |
| 5 Option | `Language` | SZ | `"e"` |

Debug / Screen / Control keys are created empty.

### 2.1 Helper table

| Address | Signature (semantic) | Notes |
|---|---|---|
| `FUN_00410a61` | `bool key(section, PHKEY, create)` | see above |
| `FUN_00410d02` | `bool value_exists(section, name)` | `RegQueryValueExA` presence test, any type |
| `FUN_00410d53` | `DWORD get_dword(section, name)` | reads 4 bytes regardless of type; 0 on failure |
| `FUN_00410da5` | `void get_string(section, name, buf)` | up to `0x100`; missing key ⇒ fills `"     "` (`0x43bb40`) |
| `FUN_00410df7` | `bool get_string_buffer(section, name, buf[0x100])` | |
| `FUN_00410e9e` | `bool set_blob(section, name, data, len)` | writes pair, see 2.2 |
| `FUN_00410f88` | `bool get_blob(section, name, expect_len, buf)` | length-checked |
| `FUN_0041102c` | `DWORD blob_len(section, name)` | reads `<name>s` |
| `FUN_004110a9` | `void del_value(section, name)` | `RegDeleteValueA` |
| `FUN_004110d7` | `void set_dword(section, name, value)` | `REG_DWORD` (type 4) |
| `FUN_00411112` | `void ensure_dword(section, name)` | if absent: create `REG_DWORD` **0** |
| `FUN_00411161` | `void create_key(section)` | |
| `FUN_00411183` | `void del_blob_pair(section, name)` | deletes `<name>s` and `<name>d` |
| `FUN_00410a26` | `void set_string(section, name, char*)` | `REG_SZ` (type 1) |

### 2.2 Blob convention **[confirmed]**

`FUN_00410e9e(section, name, data, len)` does:

1. `<name>` + `"s"` (fmt `"%ss"` @ `0x43bb74`) → `REG_DWORD` = byte length
2. `<name>` + `"d"` (fmt `"%sd"` @ `0x43bb70`) → `REG_BINARY` (type 3), `len` bytes

`FUN_00410f88` reads `<name>s`, compares it to the caller's expected size, and
only then reads `<name>d` (size mismatch ⇒ failure).

`FUN_00411183` deletes both halves of the pair.

---

## 3. Screen page (section 1)

Load/init: `FUN_00408346` (`OnInitDialog`-equivalent) **[confirmed]**.
Boolean storage is normalised: `member = (regvalue == 1)`, and when the value is
absent the page writes `1` and enables the option.

| value | type | member | load site | default when absent |
|---|---|---|---|---|
| `start_mode` | DWORD | `+0x299` | `0x40834d` | 0 |
| `special_recognition` | DWORD | `+0x219` | `0x40843c` | 1 (written at `0x408471`) |
| `exploding_on` | DWORD | `+0x21d` | `0x408477` | 1 (written at `0x4084ac`) |
| `do_play_movie` | DWORD | `+0x221` | `0x408388` | 1 (written at `0x4083c3`) |
| `lighting` | DWORD | `+0x29d` | `0x4083c9` | 1 (written at `0x4083fb`) |
| `max_frame_rate` | DWORD | `+0x215` | `0x408401` | 1 (written at `0x408436`) |
| `full_height` (0x439b9c) | DWORD | `+0x269` | `0x40851d` | — |
| `full_width` (0x439ba8) | DWORD | `+0x265` | `0x40850a` | — |
| `window_height` (0x439bb4) | DWORD | `+0x271` | `0x4084f7` | — |
| `window_width` (0x439bc4) | DWORD | `+0x26d` | `0x4084e4` | — |
| `videodevice` (0x439be0) | DWORD | `+0x28d` | `0x408ef4` | — |
| `renderdevice` (0x439bec) | DWORD | `+0x291` | `0x408f0f` | — |
| `curr_dll_id` (0x439bd4) | DWORD | `+0x295` | `0x408f22` | — |
| `videoname` | SZ | — | `0x408f4f` | — |
| `rendername` | SZ | — | `0x408fa5` | — |
| `gamma` (0x439f50) | DWORD | `+0x2a2` | `FUN_00409e63`; default `0xa` written at `0x409ff6` | 0xa |

Resolution save — `FUN_00408974` (block `0x4089b2`–`0x408a32`) **[confirmed]**:

```
i = first index (0..count at +0x279) with list[0x275][i*16 + 8] == selected mode
entry  = &list[0x275][ i * 16 ]
width  = entry[0] ; height = entry[4]

if (start_mode != 0) {   // member 0x299
    member[0x265] = width ; member[0x269] = height
    set_dword(1, "full_width",   width)    // 0x4089ea
    set_dword(1, "full_height",  height)   // name pushed at 0x4089f1, call 0x408a2a
} else {
    member[0x26d] = width ; member[0x271] = height
    set_dword(1, "window_width",  width)   // 0x408a1a
    set_dword(1, "window_height", height)  // name pushed at 0x408a21, call 0x408a2a
}
```

So only **one** pair is written per save, according to `start_mode`. The
in-memory members keep both pairs (`+0x265/+0x269` full, `+0x26d/+0x271` window).

Implementation note: `special_recognition` and `exploding_on` are each read
*twice* — first as a raw DWORD (`0x408361`, `0x408374`), then again through the
existence check that normalises to 0/1 and supplies the default (`0x40843b`,
`0x408476`). The second read is the one that survives, so the stored flag is
always 0/1 even if the registry holds e.g. `2`.

### 3.1 Device save — `FUN_00408ee6` **[confirmed]**

```
set_dword(1, "videodevice",  this+0x28d)
set_dword(1, "renderdevice", this+0x291)
set_dword(1, "curr_dll_id",  this+0x295)
```

Then it resolves the device entry (`FUN_00408b67`) and writes **string** values,
translating renderer DLL names for `gta2.exe`:

| stored name | written to `rendername` |
|---|---|
| `polygon.dll` | `softdll.dll` |
| `d3dpoly.dll` | `d3ddll.dll` |
| `3dfxpoly.dll` | `3dfx.dll` |
| anything else | value not written |

`videoname` receives the device name at `entry+4`; `rendername` receives the
`entry+0x11` DLL name (after translation).

### 3.2 `start_mode`

Two radio-style handlers write it directly **[confirmed]**:

* `FUN_004096f8` — `member[0x299]=1`, `member[0xd4]=1`, `set_dword(1,"start_mode",1)`
* `FUN_00409726` — `member[0x299]=0`, `member[0xd4]=0`, `set_dword(1,"start_mode",0)`

Both call `FUN_00409475` first (refreshes the resolution/device combos).

Meaning: the resolution save (`FUN_00408974`, §3) writes `full_width`/`full_height`
only when `start_mode != 0`, and `window_width`/`window_height` when it is 0 —
so **1 = fullscreen, 0 = windowed** **[inferred, high confidence]**.

### 3.3 Per-control handlers

| Handler | Value | Semantics |
|---|---|---|
| `0x408b3c` | `max_frame_rate` | toggle member `0x215`, write new 0/1 |
| `0x408b83` | `lighting` | radio: write `0` |
| `0x408b97` | `lighting` | radio: write `1` |
| `0x408c9f` | `special_recognition` | toggle member `0x219` |
| `0x408cca` | `exploding_on` | toggle member `0x21d` |
| `0x408cf5` | `do_play_movie` | toggle member `0x221` |

Note the asymmetry: the checkbox handlers flip the in-memory member and write
the new value; the two `lighting` radio handlers do **not** touch the member,
they just write 0 / 1.

### 3.4 Gamma

`FUN_00409e63` (462 bytes) loads it **[confirmed]**:

```
if (value_exists(1, "gamma"))  member[+0x2a2] = get_dword(1, "gamma")
else { set_dword(1, "gamma", 0xa); member[+0x2a2] = 0xa; }   // 0x409fed–0x409ffb
```

Default = **10**. The slider (control `0x532`) is *inverted*: handler
`FUN_00409b8e` stores `member[+0x2a2] = 0x1e - position`, so the displayed
range is 0–30 with 30 at the bottom. The registry value is the gamma value
itself, not the slider position.

### 3.5 Lighting — Noon/Dusk **[confirmed]** (2026-11-03, Video tab implemented)

The Screen page's one user-facing lighting control; registry key
`Screen\lighting` (member `+0x29d`, notes §3).

**Manager side [confirmed]** (dialog `0x99`, radios inside the lighting
groupbox):

* visible radio `0x51a` = label key `"noon"` (caption source `0x439F10`,
  resolved through the caption helper) → message-map handler
  `FUN_00408B83` → `set_dword(1, "lighting", 0)`;
* visible radio `0x51d` = label key `"dusk"` (caption source `0x439F18`) →
  handler `FUN_00408B97` → `set_dword(1, "lighting", 1)`;
* radio handlers never touch the in-memory member (the asymmetry vs. the
  checkbox handlers, §3.3);
* the page-init caption loop (on-init virtual, `0x4088xx` region) wires captions
  from the same translation keys to controls `0x518..0x520`
  (`light`, `framrat`, `dispmod`, `dusk`, `noon`) — consistent with the radios
  `0x51A`/`0x51D`;
* the hidden `0x54E`/`0x54F` units (`BS_RADIOBUTTON|WS_GROUP`, no `WS_VISIBLE`)
  are *not* the live pair — the visible pair is `0x51A`/`0x51D`.

**Engine consumer — `gta2.exe`, `FUN_004CB1D0` / `FUN_004C6DA0` — noon vs dusk
[confirmed]** (function at `0x4cb1d0` holding the registry reads of
`max_frame_rate`, `min_frame_rate`, `lighting`, `exploding_on`):

```
iVar1 = FUN_004B5660("lighting", 1)
if (iVar1 == 0) { DAT_0067358C = 0; }
else            { DAT_0067358C = 0x8000; }
DAT_00595011 = (iVar1 != 0);          // dusk pass enabled flag
...
FUN_004C6DA0: if (DAT_00595011 != 0) { (renderer thunk)([0x5952F4])(*(float*)0x3F800000); }
```

`FUN_004C6DA0` therefore calls the renderer entry **`gbh_SetAmbient`** (imported
name from `d3ddll.dll` at `0xE01D50`, via the thunk slot `0x5952F4`) with `1.0f`
when the flag is set. `gbh_SetAmbient` computes `ambient = arg * 255.0` and
stores it in the renderer global `0xE10838` (`fmul [0xE0D100]` where
`[0xE0D100] = 255.0`). When the flag is clear the ambient re-program is skipped.

**Draw sites** (`0x46C29F`, `0x46C7CF`, …): the renderer draw calls
(`call [0x5952D0]` = `gbh_DrawQuadClipped` / `gbh_DrawTriangle` etc.) receive
`DAT_0067358C | extra` — i.e. with `lighting != 0` the `0x8000` bit is OR-ed
into every primitive's draw flags (dynamic-lighting pass); with `lighting == 0`
the flag is plain.

**Final semantics**:

| `Screen\lighting` | manager radio | engine behaviour |
|---|---|---|
| `0` | `Noon` (`0x51A`) | flag `0`, no ambient re-program ⇒ flat, full-bright rendering |
| `1` (absent-key default) | `Dusk` (`0x51D`) | flag `0x8000` + `gbh_SetAmbient(1.0)` ⇒ dusk/night lighting pass |

So the original default (key absent ⇒ manager writes `1` at `0x4083FB`) is
**Dusk**, and the rebuild must default `[video] lighting` to `true` (dusk) to
match.

### 3.6 Gamma — slider `0x532` **[confirmed]** (2026-11-03, Video tab implemented)

Registry key `Screen\gamma` (member `+0x2a2`, notes §3); manager load
`FUN_00409E63` **[confirmed]**: missing key ⇒ write default `10` (`0x409ff6`);
present ⇒ `member[+0x2a2] = get_dword(1, "gamma")`.

Slider handler `FUN_00409B8E` **[confirmed]**: stores
`member[+0x2a2] = 0x1e - position` (i.e. gamma = 30 − slider position), slider
range 0–30 with the gamma value at the bottom; the *registry* holds the gamma
value itself (not the position).

Rebuild: `[video] gamma` (u32, game-facing, default 10, range 0..=30 — the
slider binds it directly; the Win32 position inversion lives only in the
slider→value mapping, exactly as in the original).

### 3.8 Special Recognition — `Screen\special_recognition` **[confirmed plumbing, DEFERRED]** (2026-11-04)

Checkbox handler `FUN_00408C9F` **[confirmed]**: toggles member `+0x219` and
writes the new 0/1 via `set_dword(1, "special_recognition", v)` (key ptr
`0x439C38`, call `FUN_004110D7`). Load/normalise in `FUN_00408346`
(`0x40843c`): raw DWORD read first (`0x408361`), then the existence check that
normalises to 0/1 with default **1** (written at `0x408471`).

Engine consumer **not yet decoded**: the Screen-page applier `FUN_004CB1D0`
(`gta2.exe` @ `0x4cb1d0`) reads only `exploding_on` (`0x575800`),
`lighting` (`0x575810`), `min_frame_rate` (`0x57581c`), `max_frame_rate`
(`0x57582c`) via `FUN_004B5660` — the `special_recognition` key does not appear
in any traced engine read (the string is absent from `gta2.exe` entirely).
End behaviour unresolved.

**Rebuild decision (user, 2026-11-04): DEFERRED** — no checkbox in the UI, but
the value is persisted unconditionally (`[video] special_recognition`, default
`true` = registry `1`) so the future rebuilt `gta2.exe` never sees a missing
key. A future engine patch is the likelier place to wire actual behaviour.

### 3.9 Play Movie — `Screen\do_play_movie` **[confirmed plumbing, DEFERRED]** (2026-11-04)

Checkbox handler `FUN_00408CF5` **[confirmed]**: toggles member `+0x221` and
writes the new 0/1 via `set_dword(1, "do_play_movie", v)` (key ptr `0x439C18`).
Load/normalise in `FUN_00408346` (`0x408388`): default **1** when absent
(written at `0x4083C3`).

Engine side **[confirmed strings]**: `gta2.exe` carries the key
(`do_play_movie` @ file off `0x1836a0`) plus the Bink playback paths
`data\movie\preintro.bik` / `data\movie\intro.bik` and the errors
*"Couldn't open bink for playing movie"* / *"Couldn't open bink buffer for
playing movie"* (`0x18152c`/`0x181554`) — the flag gates the intro-movie
playback path.

**Rebuild decision (user, 2026-11-04): DEFERRED** — no checkbox in the UI
(legacy option; old video cards without Bink support were the reason it
existed). The value is persisted unconditionally (`[video] do_play_movie`,
default `true` = registry `1`). Future plan: the rebuilt intro movie becomes
**skippable by pressing a button**, which supersedes the on/off toggle.

**Rebuild implementation (2026-11-05, Rust manager/game rebuild)**: the rebuilt
`gta2` (egui) now plays the intro movie itself via ffmpeg CLI decoding:

* movie files: `<game_root>/data/movie/preintro.bik` and
  `<game_root>/data/movie/intro.bik` — the **original** Bink movies of the
  game (the intro is 640x480, 14.984 fps, Bink video + Bink audio (RDFT),
  1:50).  They are played in the order of the original game.  ffmpeg decodes
  Bink as well, so the Windows-only Bink decoder (`binkw32.dll`) is not
  needed.  The converted copy `intro.mp4` is only used when the original is
  not there (`intro_movie_paths()` in `game/audio.rs`);
* `movie_start` spawns `ffmpeg -hide_banner -loglevel error -i <bik> -f rawvideo
  -pix_fmt rgba pipe:1`, probes size and frame rate via ffprobe, stores
  `Child` + width/height;
* `movie_update` `read_exact` from child stdout into RGBA buffer, builds
  `egui::ColorImage::from_rgba_unmultiplied` → `Context::load_texture` →
  `ui.image`; the frames are read at the frame rate of the movie, measured
  from the moment it started (`movie_frame_time()`), so the picture and the
  sound stay in step;
* the sound of the movie is extracted to a temp WAV with ffmpeg and played with
  `afplay` (`start_movie_audio()`), before the picture starts, so both start
  at the same moment;
* `movie_skip` (ESC/ENTER while playing) kills child, returns to title screen;
* starts only when `screen == Title && !movie.started && settings.do_play_movie`.

### 3.10 Exploding scores — `Screen\exploding_on` **[confirmed, DEFERRED]** (2026-11-04)

Checkbox handler `FUN_00408CCA` **[confirmed]**: toggles member `+0x21d` and
writes the new 0/1 via `set_dword(1, "exploding_on", v)` (key ptr `0x439C28`).
Load/normalise in `FUN_00408346` (`0x408477`): raw DWORD read first
(`0x408374`), then the existence check that normalises to 0/1 with default
**1** (written at `0x4084AC`).

Engine consumer **[confirmed]** (`gta2.exe`): `FUN_004CB1D0` @ `0x4cb268`
reads the key (`0x575800`, default `1`) and stores
`DAT_005EAD5D = (val != 1)` — an **inverted "exploding disabled" flag**
(default `exploding_on = 1` ⇒ flag clear ⇒ exploding active). A debug-key
handler toggles the byte in memory (`0x459366`: `test al,al; sete cl`), and
the consumer at `0x45a605` skips its `call 0x4b98b0` when the flag is set
(i.e. when exploding is off).

**Rebuild decision (user, 2026-11-04): DEFERRED** — no checkbox in the UI;
the value is persisted unconditionally (`[video] exploding_on`, default
`true` = registry `1`) so the future rebuilt `gta2.exe` never sees a missing
key.

### 3.11 Full Screen vs Window — `Screen\start_mode` **[confirmed, IMPLEMENTED]** (2026-11-04)

**Message map** (manager, WM_COMMAND records `msg=0x111`, notify `0x35`,
stride 0x18, table in `.rdata`): record @ file `0x39a70` (VA `0x43da70`)
binds control **`0x519` → `FUN_004096F8`**; record @ `0x39a88` binds
control **`0x518` → `FUN_00409726`**. Same table binds the known handlers
(`0x520`→`0x408b3c` max_frame_rate, `0x51a`→`0x408b83` lighting 0,
`0x51d`→`0x408b97` lighting 1, `0x564`→`0x408c9f` special_recognition,
`0x566`→`0x408cca` exploding_on, `0x568`→`0x408cf5` do_play_movie) — full
cross-check against §3.3 passed.

**Dialog `0x99`**: `0x518` button (145,168 88x10) and `0x519` button
(145,179 88x10), both `BS_AUTORADIOBUTTON` (style `0x9`), inside group box
`0x51f` (137,155 119x39, caption key `dispmod` = "Display Mode"). Template
captions are empty — runtime-set.

**Handlers** [confirmed]: `FUN_004096F8` (`0x4096f8`): member `+0x299 = 1`,
`call 0x409475` (shared refresh), `set_dword(1, "start_mode", 1)`
(key ptr `0x439c4c`), member `+0xd4 = 1`. `FUN_00409726` (`0x409726`):
same but value **0** (`andl $0x0` / `push $0x0`). So the two radios differ
only in the stored value: **1 vs 0**.

**Captions** [confirmed]: page-init code (e.g. `0x40986a`/`0x409898`) calls
`fetch_text(token)` (`0x411416`) + `SetDlgItemText` (`0x42571f`):
control `0x518` ← token `0x439f28` = **`"fullscr"`**; control `0x519` ←
`0x439f30` = **`"window"`**. The tokens are `char[8]` entries in a table at
`.rdata` (file `0x39ec8`: `video, domovie, expltxt, expl, recog2, recog,
screen, framrat, light, noon, dusk, dispmod, fullscr, window, multi,
maxfram`). The captions live in **`data\bob_*.gxt`** — a GBLE/TKEY/TDAT
container: `GBLE` magic, u16, `TKEY` + size, 12-byte records
(u32 data-offset + `char key[8]`), then `TDAT` + size + UTF-16LE strings.
`bob_e.gxt` (English): `fullscr` = **"Full Screen"**, `window` = **"Window"**,
`screen` = "Screen Mode", `dispmod` = "Display Mode", `framrat` = "Frame
Rate Control", `maxfram` = "Frame Rate Limiter", `light` = "Lighting",
`noon` = "Noon", `dusk` = "Dusk", `expltxt` = "Exploding Scores",
`expl` = "Display Options", `recog` = "Special Recognition",
`recog2` = "Having video problems?", `domovie` = "Play Movie",
`nocards` = "No suitable graphics cards could be found.".
(Note: my first pointer search used a wrong section delta `0x434000`;
correct `.rdata` delta is `0x400000`, which is why the tokens looked
unreferenced.)

**Radio↔value mapping** [confirmed]: refresh `FUN_00408AC8` region
(`0x408acc`: `cmpl %ebx, 0xc(%esp)`): arg nonzero ⇒ `SendDlgItemMessage`
(`0x4256c6`, msg `0xF1` BM_SETCHECK) checks `0x519`, unchecks `0x518`;
arg zero ⇒ checks `0x518`, unchecks `0x519`. Since `0x519` = "Window" and
its handler writes 1: **`start_mode = 1` ⇒ Window, `0` ⇒ Full Screen.**

**Default** [confirmed]: `FUN_00408346` @ `0x40834c`: `push $0x439c4c;
incl %ebx (=1); push %ebx; call 0x410d53` — read dword with default **1**
into member `+0x299`. The same function then reads `special_recognition`
(`0x439c38` → `+0x219`), `exploding_on` (`0x439c28` → `+0x21d`),
`do_play_movie` (`0x439c18` → `+0x221`) — consistent with §3.3/§3.8–§3.10.

**Engine (gta2.exe)** [confirmed]: string `start_mode` @ VA `0x57584c`
(.rdata, adjacent to the §3 key cluster).
* `0x4cb347` (registry-load chain `FUN_004CB290`): `push 1; push 0x57584c;
  call 0x4b5660` — read with default **1** → global **`0x595014`**. Same
  chain also reads `full_height` (`0x575858`, default 0x1e0 → `0x6732e0`),
  `full_width` (`0x575864`, default 0x280 → `0x6732e8`),
  `window_height` (`0x575870`, default 0x1e0 → `0x673578`) — resolution
  keys for the next task.
* getter `0x4cb520`: `cmp dword ptr [0x595014], 0x1; sete al; ret` —
  literally "is windowed" ⇒ 1 = windowed, 0 = full screen.
* setter `FUN_004CB4D0` (`0x4cb4d0`): `[0x595014] = arg` + write key
  (`0x4b5700`); toggle `FUN_004CB4F0` (`0x4cb4f0`):
  `[0x595014] = (val != 1)` + write.
* fallback `0x4cc669`: on a windowed-mode setup failure path the engine
  calls `0x4cb570` then **forces `start_mode = 1` and writes the key**
  (`0x4cc66e`–`0x4cc684`); error string
  "Failed to set fullscreen videomode: %d" (for the full-screen path).

**Rebuild decision (user, 2026-11-04): IMPLEMENTED** as a "Screen Mode"
radio pair in the Video tab — `start_mode = true` = Window (default,
registry 1), `false` = Full Screen; written on click like the original
handlers. UI order mirrors the dialog: Full Screen top, Window bottom.

### 3.12 D3D/HAL + resolutions — renderer cards & mode wiring **[investigation 2026-11-05]**

**Video page control inventory** [confirmed from dialog `0x99` + caption
assign sequence]: the Screen page carries in addition to the sections
3.5 through 3.11 items:

* combos `0x515` (video card) and `0x4FD` (renderer), resolution listbox
  `0x517`; radios group `0x51F` (box caption token `0x439F20` = "Display
  Mode"); panel group `0x55E` (box caption token `0x439EF8` = "Screen Mode")
  containing combos + listbox + radios.
* group `0x521` (caption `0x439F08` = "Lighting"), group `0x55C` (caption
  `0x439F00` = "Frame Rate Control"), group `0x567` (caption `0x439EE0` =
  "Display Options") with checkboxes `0x564`/`0x566`/`0x568`.

**Renderer card enumeration** [confirmed]:

* Card ctor + Glide probe + Direct3D probe in manager functions around
  `0x40859F` to `0x4087F8` (Glide card "3Dfx Glide" + `dmaglide.dll` /
  `3dfxpoly.dll`; Direct3D group with per-device cards, name = device
  description, `dmavideo.dll` / `d3dpoly.dll`; "Direct3D" caption @
  `0x439CB8`).
* Glide probe (`FUN_00408660`, `@0x408660`): LoadLibraryA("glide2x.dll" @
  0x439CAC) then GetProcAddress("_grSstQueryBoards@4" @ 0x439C98) then
  GrSstQueryBoards then FreeLibrary, returning boards >= 1 - **unreachable
  on modern hardware** (no Glide hardware) [confirmed].
* Software: `FUN_00408EE6` (`0x408EE6`) writes `videodevice` / `renderdevice` /
  `curr_dll_id` and re-runs the detector; engine renderer dispatch compares
  the registry strings against thunk DLL names: `softdll.dll` -> kind 1
  (`0x4CB491`, sets `[0x673580] = 1`), `3dfx.dll` -> kind 2 (`0x4CB4BB`, sets
  `[0x673580] = 2`), fall-through = Direct3D; init `FUN_004CC5C0` (`0x4CC5C0`).

**Renderer registry keys** [confirmed]: manager writes `rendername` (`0x439CFC`
/ `0x5758B4`), `videoname` (`0x439D2C` / `0x5758A8`), `videodevice` (`0x439BE0` /
`0x5758C0`), `renderdevice` (`0x439BEC` / `0x5758CC`), `curr_dll_id`
(`0x439BD4`, manager-only); engine reads `videoname` / `rendername` (globals
`0x6732F0` / `0x673478`), `videodevice` / `renderdevice` (`0x673588` / `0x673470`).

**Resolution vs mode wiring** [confirmed, cross-file]: listbox `FUN_00408974`
writes the `full_*` pair when `start_mode != 0` (windowed), else the `window_*`
pair (full screen); engine `FUN_004CC5C0` dispatches windowed ->
`FUN_004CB570` (full pair, 640x480 fallback) / full screen -> `FUN_004CB730`
(window pair, 640x480 fallback); engine forced-windowed fallback
(`0x4CC669` - `0x4CC684`); defaults 640x480 (`0x4CB2CB`).

**Legacy status and deferral** [decision 2026-11-05]: D3D/HAL + resolution
options are **legacy for modern hardware** (Glide unreachable; only Direct3D
or software remain). The future rebuilt `gta2.exe` can therefore defer the
D3D/HAL UI; the deferred keys are now persisted unconditionally in the
rebuild (`rendername`, `videoname`, `videodevice`, `renderdevice`) with
defaults, mirroring the sections 3.8-3.10 pattern - so the future game never
sees a missing key.

### 3.13 Screen Resolution — listbox `0x517` **[implemented 2026-11-05]**

The resolution listbox (`0x517`) handler `FUN_00408974` writes the `full_*`
pair when `start_mode != 0` (windowed, via `Screen\full_width` /
`Screen\full_height`) and the `window_*` pair when `start_mode == 0`
(full screen, via `Screen\window_width` / `Screen\window_height`);
engine `FUN_004CC5C0` dispatches windowed → `FUN_004CB570` (full pair, 640x480
fallback) / full screen → `FUN_004CB730` (window pair, 640x480 fallback).

**Rebuild implementation (2026-11-05):** Video tab now has a "Screen
Resolution" combo (`RESOLUTION_OPTIONS`, modern resolutions from 800x600 to
3840x2160 — no very low modes on modern hardware). On change it writes the
chosen (w, h) into the pair matching the current mode (`start_mode`) and
persists via the standard `gta2.toml` save. Defaults: full 640x480 /
window 640x480.

---

## 4. Control page (section 2)

Save: `FUN_0040143e` **[confirmed]**

```
if (FUN_00401209(this))                 // page has live data
  for (i = 0; i < 0xb; ++i)             // 0..10 inclusive
    wsprintfA(buf, "%d", i)
    set_dword(2, buf, *(uint16*)(this + 0x526f + 2*i))
```

So the manager writes **indices 0–10 only**. `"11"` exists in
`gta2_install.reg` but is never written by `gta2manager.exe` — presumably a
`gta2.exe`-only binding.

Binding table at `0x447320`, 11 entries × 16 bytes **[confirmed]**:

```
struct { uint32 id; uint32 id2; char name[8]; }   // id/id2 are resource ids
```

| idx | name | reg default (`gta2_install.reg`) | DIK code **[inferred]** |
|---|---|---|---|
| 0 | `forward` | `0xC8` | `DIK_UP` |
| 1 | `back` | `0xD0` | `DIK_DOWN` |
| 2 | `left` | `0xCB` | `DIK_LEFT` |
| 3 | `right` | `0xCD` | `DIK_RIGHT` |
| 4 | `attack` | `0x1D` | `DIK_LCONTROL` |
| 5 | `enter` | `0x1C` | `DIK_RETURN` |
| 6 | `jump` | `0x39` | `DIK_SPACE` |
| 7 | `prev` | `0x2C` | `DIK_Z` |
| 8 | `next` | `0x2D` | `DIK_X` |
| 9 | `special` | `0x0F` | `DIK_TAB` |
| 10 | `spec2` | `0x38` | `DIK_LALT` |
| (11) | — | `0x36` | `DIK_RSHIFT` (not written by the manager) |

Values are DirectInput `DIK_*` scancodes, not virtual-key codes — the defaults
match GTA2's stock key layout exactly. **[inferred]** from the `dinput.h` table;
the manager itself treats them as opaque 16-bit values.

Key names are localised through `FUN_00401ea4` (strings come from the language
DLL, e.g. `"Btn %d"`-style entries at `0x47c270`, `0x47cba2`).

---

## 5. Sound page (section 4)

Page object class vtable `0x439890`, dialog id `0x8f` (7 controls, 264x282,
`MS Sans Serif` 8pt; template texts are VC resources-editor placeholders —
real captions come from the language DLL, key `"sound"`). Page constructor
`FUN_00407edc` (property-page id `0x8f`) **[confirmed]**.

**Dialog template [from `.rsrc` parse, dialogs.txt]** (file ids `0x4b5..0x4b8`,
`0x560`, `0x74`, `0x56a`):

| id | class | rect | style | use |
|---|---|---|---|---|
| `0x4b5` | trackbar (vert) | (42,19 25x93) | `0x5001000b` | SFX volume |
| `0x4b8` | trackbar (vert) | (139,19 25x93) | `0x5001000b` | CD volume |
| `0x4b6` | groupbox | (7,6 96x118) | `0x50000007` | caption ← GXT `"sfxvol"` |
| `0x4b7` | groupbox | (102,6 96x118) | `0x50000007` | caption ← GXT `"cdvol"` |
| `0x560` | static | (7,234 249x41) | `0x5000100e` | page footer |
| `0x74` | custom `ic` | (128,83 116x97) | `0x001a005f` | artwork/picture |
| `0x56a` | checkbox `BS_CHECKBOX` | (14,140 72x10) | `0x50010003` | "3D Sound Enabled", caption ← GXT `"3dtxt"` |

| value | type | member | notes |
|---|---|---|---|
| `CDVol` | DWORD | `+0x90` | 0..0x7f; 0x7f = **full volume** |
| `SFXVol` | DWORD | `+0x94` | 0..0x7f; 0x7f = full volume |
| `do_3d_sound` | DWORD | `+0x84` | presence flag — see below |

### 5.1 Volume values and slider mapping **[confirmed]** (`soundpage_load_display`
= `FUN_00407d3b`, `soundpage_slider_update` = `0x407c9e`)

* `member = 0x7f − slider_pos`, i.e. slider pos 0 = 0x7f = loudest, pos 0x7f = 0
  = silent. (Earlier draft of this section had the polarity backwards —
  corrected: *larger stored value = louder*.)
* Slider ids: `0x4b5` → `+0x94` (SFXVol), `0x4b8` → `+0x90` (CDVol).
* `soundpage_oninitdialog` (`FUN_00408101`): both sliders
  `SetRange(0, 0x7f)` + `TBM_SETLINESIZE` = 10 (arrow-key step), then positioned.

### 5.2 `do_3d_sound` is a **presence flag**, not a value **[confirmed]**

* Reader `reg_read_value_presence` (`FUN_00410d02`): `RegQueryValueExA`
  success ⇒ returns **1 regardless of the stored DWORD**; failure ⇒ 0.
* Display (`soundpage_load_display`): `BM_SETCHECK` = "value exists". A stored
  `0` still shows *checked*.
* Toggle `soundpage_toggle_3d` (`0x407deb`, eax=&`+0x84`):
  `sete %cl; movl %ecx,(%eax)` → member flips 0↔1, then
  * new = 1 → `reg_ensure_value_present0` (`FUN_00411112`): only if absent,
    `RegSetValueExA(type=4, data=0)` — **written value is always a dummy 0**
    (and this create=1 path also seeds the missing `CDVol`/`SFXVol` = `0x7f`)
  * new = 0 → `reg_delete_value` (`FUN_004110a9`): `RegDeleteValueA`.
* So the manager's mental model: *absent = off, present (any value) = on*.

### 5.3 Fresh-install seeding **[confirmed]** (`reg_open_section` = `FUN_00410a61`)

`reg_create(channel, &key, create)` opens `HKCU\Software\DMA Design Ltd\GTA2\<name>`
(readonly open when create=0; create+seed when create=1 and open failed).
Section ids: 0 `Debug`, 1 `Screen`, 2 `Control`, 3 `Network`, 4 `Sound`,
5 `Option`.create=1 seeds:

* Sound: `CDVol = 0x7f`, `SFXVol = 0x7f`, **no `do_3d_sound`** (⇒ default checkbox
  state = unchecked).
* Network: `PlayerName` = computer name (SZ), `show_player_names = 1`,
  `protocol_selected = 0`.
* Option: `Language` = `"e"` (SZ, via `FUN_00410a26`).

### 5.4 Persistence **[confirmed]**

* Volumes: `soundpage_save` (`FUN_00407ccd`) — a page-save virtual (vtable entry
  `0x4399f8`) — writes `CDVol`/`SFXVol` from members via `reg_write_dword`
  (`FUN_004110d7`). Not called on every slider tick.
* Checkbox: write/delete immediately in the toggle handler (5.2).
* Captions (`soundpage_set_captions` = `FUN_00407f8d`): from language DLL keys
  `"sfxvol"` → `0x4b6`, `"cdvol"` → `0x4b7`, `"3dtxt"` → `0x56a` (plus `"volume"`
  → id `0x4b9` and a `DAT_00439a18` key → `0x567`, both ids absent from the
  template — harmless no-op `SetDlgItemText`s).
* Unresolved: what fills footer `0x560` (shared id across page templates),
  and the final GXT text of `"3dtxt"`.

---

## 5b. gta2.exe — consumption of the Sound registry (audio chain)

Source strings inside `gta2.exe` reveal `registry.cpp` / `game.cpp`; the game's
helpers mirror the manager's one-for-one (same presence trick), confirming a
shared code ancestor.

### 5b.1 Flag bootstrap **[confirmed]** (`sound_engine_apply_3d_flag` = `FUN_00461de0`)

Audio init (and re-apply) does, in order:

1. `cfg_read_sound_flag("do_3d_sound")` (`FUN_004b5000`: open
   `HKCU\...\GTA2\Sound` (`FUN_004b4f90`), `RegQueryValueExA`; **presence ⇒ 1**).
2. push through `sound_engine_set_3d(bool)` (`FUN_00410670` → thunk
   `FUN_00416640`),
3. read back `sound_engine_get_3d()` (`FUN_00410680` → `FUN_004166d0` = member
   `+0x1d` of the sound-engine object), and
4. `cfg_write_or_delete_flag("do_3d_sound", readback)` (`FUN_004b5180`:
   **true → `RegSetValueExA(data=0)`, false → `RegDeleteValueA`** — the exact
   manager semantics, in the game).

⇒ if the engine *refuses* 3D (no suitable provider), the box silently reverts
to off and the registry value is deleted (the manager next shows it unchecked).

### 5b.2 The engine switch **[confirmed]** (`sound_engine_set_3d` = `FUN_00416640`)

```c
char set_3d(char want) {                  // this = sound engine object
  if (!*this) return 0;
  if (want != this->m_3d /*+0x1d*/) {
    if (want) {
      if (!miles_start_3d_provider(&this->m_3d_provider /*+0x1c*/)) {
        miles_restore_2d_output(1);  // fallback
        this->m_3d = 0;  this->cur_provider /*+0x10*/ = 0x10;  return 0; // refused
      }
      this->m_3d = 1;  this->cur_provider = this->m_3d_provider;  return 1;
    } else {
      /* symmetric: switching off 3D back to 2D */
    }
  }
  return 1;
}
```

State: `+0x1d` = "currently 3D", `+0x10` = provider in use (`0x10` = the 2D
fallback constant), `+0x1c` = chosen 3D provider slot.

### 5b.3 Which 3D provider **[confirmed]** (`miles_start_3d_provider` = `FUN_004b72b0`)

* Walks the enumerated Miles 3D provider list (≤ 100, name-pointer array at
  engine+`0x8ad`) `strncmp`-matching **exactly
  `"Microsoft DirectSound3D hardware support"`** (the stock provider name in
  `mss32.dll`).
* Selects it, queries Miles attribute *"Maximum supported samples"*; requires
  **≥ 8** 3D voices (clamped to **16** max), pre-allocates that many
  `AIL_allocate_3D_sample_handle_4` handles.
* Any failure ⇒ `miles_restore_2d_output` (`FUN_004b6f70`):
  `AIL_waveOutClose_4` the 3D output, reopen plain 2D digital handles via
  `FUN_004b6de0(1,0,0x5622)` (22050 Hz) — i.e. **off = non-positional 2D**.

**Meaning of the option:** route in-game SFX through DirectSound3D *hardware*
(voided positions — pan/attenuation per world position relative to the camera)
instead of plain 2D handles. It is a *requested* mode: hardware that cannot
offer ≥ 8 DS3D voices silently stays 2D.

### 5b.4 Adjacent facts **[confirmed]**

* `load_debug_flags` (`FUN_0045196f`) also loads a `do_3d_sound` — but from the
  **`Debug`** section (`FUN_004b51f0`), into `DAT_005ead50`; separate from the
  Sound-section flag (dev-only parallel key).
* `FUN_004b5000/004b53b0` read *registry*, not files — the "registry.cpp"
  assertion string settles the source file.
* **Modern replacement** (for the future `gta2.exe` rebuild): DirectSound3D
  *hardware* buffers no longer exist on macOS; positional audio is implemented
  CPU-side anyway (pan + distance attenuation + optional HRTF). The manager
  therefore only needs to persist the flag; the rebuilt game can honour it
  with a software spatializer — no "modern sound card" capability is required.

### 5b.5 `gta2.toml` mapping

```
[sound]
cd_vol      = 127  # Sound\CDVol DWORD, 0..127, 127 = full (installer seed 0x7f)
sfx_vol     = 127  # Sound\SFXVol DWORD, same scale
do_3d_sound = false  # Sound\do_3d_sound: presence flag — absent/off in orig.
```

### 5b.6 Open questions

* `0x4d0a92` / `0x4d0ab7`: two `PUSH "do_3d_sound"` sites in an unanalyzed
  code island (no owning procedure; reached via jump only). Same call shape as
  read/write-back pairs; likely a duplicated apply path. Decode at leisure.
* Which sound-engine feature uses the **Debug**-section `do_3d_sound`
  (`DAT_005ead50`) — search xrefs later.



## 6. Option / language page (section 5)

| value | type | meaning |
|---|---|---|
| `Language` | SZ | single-character language code, default `"e"` |
| `text_speed` | DWORD | `6 - member[0xd8]` |

* Save `FUN_00404370` **[confirmed]** writes `Language` via `FUN_00410a26`
  (character produced by `FUN_0040423f`) and `text_speed` = `6 - *(this+0xd8)`.
* Init `FUN_0040480d` populates the language combo(s), the text-speed slider
  (control ids `0x464`–`0x46a`, plus `0x55f`) and reads `DAT_00449f20`.
* On startup the app normalises the value: `FUN_0040c5e6` reads `Language`
  (`0x40c5fd`, `0x40c608`), maps the system language to one of the known codes
  (`FUN_00404275` / `FUN_00404329`) and rewrites it at `0x40c684` / `0x40c704`.
* `FUN_00410a61` also seeds `Language="e"` when it creates the `Option` key
  (`0x410af4`).

`FUN_00404370` has 11 call sites (`0x4043ed` … `0x4051bd`) — it is the shared
"persist current language selection" helper, called from each combo/list
notification handler.

### 6.1 Valid language codes and data files

`FUN_00411468` (loader) **[confirmed]**:

```
FUN_00410da5(5, "Language", buf)         // missing key ⇒ "     "
if (buf[0] not in {'e','f','g','s','j','r','i'}) buf[0] = 'e';
textfile  = "data\%c.gxt"  (buf[0])      // 0x43bb90
blobname  = "GBL%c"        (buf[0])      // 0x43bb88
load textfile; read records; dispatch on tag "TDAT"/"TKEY" (§10)
```

So the seven shipped codes are `e f g s j r i`, and `e` is the fallback.
`FUN_00411450` is the initialiser for that structure (two containers + code `'e'`).

---

## 7. Network page (section 3)

Init `FUN_00406973`; save `FUN_004060b9` (679 bytes); "save + launch" duplicate
at `0x406370` (see §9). Localised labels via `FUN_0040674a` (keys `proavai`,
`condata`, `selcom`, `modem`, `gonet`, `showplr`).

| value | type | writer | notes |
|---|---|---|---|
| `PlayerName` | SZ | `0x406a09` (inline `RegSetValueExA`, type 1, inside `FUN_00406973`) | default `GetComputerNameA` at `0x410bf2`; the init path normalises/rewrites it |
| `show_player_names` | DWORD | `0x405dd7` | checkbox |
| `protocol_selected` | DWORD | `0x406464`, `0x406b29` | index into protocol list |
| `UseProtocol` | blob(16) | `0x406124` | GUID (`FUN_00407468`) |
| `UseConnection` | blob | `0x4061db` | service/connection blob |
| `TCPIPAddrString` | blob (UTF-16LE) | `0x406242` | IP address string as wide chars |
| `ModemName` | blob (UTF-16LE) | `0x4062b7` | |
| `ModemNumber` | blob (UTF-16LE) | `0x4062dc` | |
| `COM` | DWORD | `0x406339` | serial port index |
| `Baud` | DWORD | `0x40634d` | |

* `UseProtocol` is written as 16 bytes: `FUN_00410e9e(3, "UseProtocol", buf, 0x10)`.
* When no protocol is selected the save deletes the whole pair:
  `FUN_00411183(3)` (deletes `UseProtocols` + `UseProtocold`).
* `TCPIPAddrString` payload in the shipped `.reg` is `"127.0.0.1"` in UTF-16LE,
  length `0x14` (= 20 bytes, phone-style wide string) **[confirmed by .reg]**.
* The manager never writes `f_limit`, `game_speed`, `game_time_limit`,
  `game_type`, `map_index`, `police` — those are `gta2.exe` values.

### 7.1 Network settings read by gta2.exe at launch **[confirmed]**

The engine reads from the Network registry section (`Software\DMA Design
Ltd\GTA2\Network`, keys @ `0x56E520`/`0x56E548`): `PlayerName` (SZ, read via
the engine registry readers at thunk targets `0x56E018`/`0x56E010` — context
at `FUN_004062C9` / `FUN_0040639E`) and the multiplayer map/game keys
(`GMPFile` 0x56E568, `SCRFile` 0x56E578, `s_limit` 0x56E5B8, `f_limit` 0x56E5C0,
`police` 0x56E5C8, `game_type` 0x56E5D0, `game_speed` 0x56E5DC,
`game_time_limit` 0x56E5E8). The manager-side network items (`CSFXDbgOptions`,
baud slots, `show_player_names`, protocol/connection blobs) are manager-side
wrappers for these game values.

**Rebuild stance (2026-11-05): network tab is OUT OF SCOPE** — no manager UI
or settings are required for the future rebuilt `gta2.exe` to launch: absent
network keys are read with defaults (registry-read pattern, same as §3) and
no launch path was found that depends on network settings being present.

---

## 8. Debug page (section 0)

Constructor: `FUN_0040b996` (`0x40b996`–`0x40c2b7`, 2 338 bytes), page id
`0x81`, vtable `0x43acd8`.

### 8.1 Flag semantics **[confirmed]**

Each flag is read once with `FUN_00410d02` — i.e. **presence, not value**:

```
member = value_exists(0, "<name>") ? 1 : 0
```

This matches `FUN_00411112` / `FUN_004110a9` in the toggle handlers:

```
flip member
if (member != 0) ensure_dword(0, name)      // creates DWORD 0 if absent
else             del_value(0, name)         // removes the value
```

So a Debug flag is **enabled ⇔ the registry value exists**, and its numeric
content is irrelevant (the shipped `.reg` writes `1`, which also works).
Toggling only ever creates the name with value `0` or deletes it.

### 8.2 Full flag map

`off` = member offset in the page object, `ctor` = load site, `toggle` =
UI handler that flips it.

| off | name | ctor | toggle |
|---|---|---|---|
| 0x88 | `constant_replay_save` | 0x40bc1e | 0x40aba6 |
| 0x8c | `play_replay` | 0x40bc08 | 0x40abd2 |
| 0x90 | `do_brian_test` | 0x40bc34 | 0x40abfe |
| 0x94 | `do_test` | 0x40bc4a | 0x40ac2a |
| 0x98 | `do_show_collision_box` | 0x40bc60 | 0x40ac56 |
| 0x9c | `do_show_camera` | 0x40bc76 | 0x40ac82 |
| 0xa0 | `do_show_counters` | 0x40bc8c | 0x40acae |
| 0xa4 | `show_cycle` | 0x40bca2 | 0x40acda |
| 0xa8 | `do_show_input` | 0x40bcb8 | 0x40ad06 |
| 0xac | `do_show_timing` | 0x40bcce | 0x40ad32 |
| 0xb0 | `skip_mission` | 0x40bce4 | 0x40ad5e |
| 0xb4 | `skip_tiles` | 0x40bcfa | 0x40ad8a |
| 0xb8 | `do_iain_test` | 0x40bd10 | 0x40adb6 |
| 0xbc | `do_show_physics` | 0x40bd26 | 0x40ade2 |
| 0xc0 | `do_show_imaginary` | 0x40bd3c | 0x40ae0e |
| 0xc4 | `skip_user` | 0x40bd52 | 0x40ae3a |
| 0xc8 | `skip_recycling` | 0x40bd7e | 0x40ae66 |
| 0xcc | `skip_traffic_lights` | 0x40bd68 | 0x40ae92 |
| 0xdc | `do_show_traffic_lights_info` | 0x40bdaa | 0x40aebe |
| 0xe0 | `limit_recycling` | 0x40bdd6 | 0x40af16 |
| 0xe4 | `do_show_ids` | 0x40bdc0 | 0x40af42 |
| 0xe8 | `no_annoying_chars` | 0x40bdec | 0x40af6e |
| 0xec | `skip_bottom` | 0x40be02 | 0x40af9a |
| 0xf0 | `skip_left` | 0x40be18 | 0x40afc6 |
| 0xf4 | `skip_lid` | 0x40be44 | 0x40aff2 |
| 0xf8 | `skip_right` | 0x40be5a | 0x40b01e |
| 0xfc | `skip_slopes` | 0x40be70 | 0x40b04a |
| 0x100 | `skip_top` | 0x40be86 | 0x40b076 |
| 0x104 | `do_mike` | 0x40be9c | 0x40b0a2 |
| 0x108 | `log_routefinder` | 0x40bec8 | 0x40b0ce |
| 0x10c | `no_long_vehicles` | 0x40bede | 0x40b0fa |
| 0x110 | `skip_particles` | 0x40beb2 | 0x40b126 |
| 0x114 | `show_hidden_faces` | 0x40bef4 | 0x40b152 |
| 0x118 | `get_all_weapons` | 0x40bf0a | 0x40b17e |
| 0x11c | `do_exit_after_replay` | 0x40bf20 | 0x40b1aa |
| 0x120 | `dont_get_car_back` | 0x40bf36 | 0x40b1d6 |
| 0x124 | `do_show_instruments` | 0x40bf4c | 0x40b202 |
| 0x128 | `skip_frontend` | 0x40bf62 | 0x40b22e |
| 0x12c | `do_invulnerable` | 0x40bf78 | 0x40b25a |
| 0x130 | `skip_dummies` | 0x40bd94 | 0x40aeea |
| 0x134 | `show_all_arrows` | 0x40bf8e | 0x40b2a7 |
| 0x138 | `do_show_horn` | 0x40bfa4 | 0x40b2d3 |
| 0x13c | `keep_weapons_after_death` | 0x40bfba | 0x40b2ff |
| 0x140 | `skip_skidmarks` | 0x40bfd0 | 0x40b32b |
| 0x144 | `do_corner_window` | 0x40bfe6 | 0x40b357 |
| 0x148 | `skip_police` | 0x40bffc | 0x40b3af |
| 0x14c | `do_infinite_lives` | 0x40c028 | 0x40b3db |
| 0x150 | `do_show_junc_ids` | 0x40c03e | 0x40b407 |
| 0x154 | `skip_audio` | 0x40c054 | 0x40b433 |
| 0x160 | `do_debug_keys` | 0x40c06a | 0x40b45f |
| 0x164 | `log_random` | 0x40c080 | 0x40b48b |
| 0x16c | `log_input` | 0x40c0ac | 0x40b4b7 |
| 0x170 | `log_directinput` | 0x40c0c2 | 0x40b4e3 |
| 0x174 | `skip_buses` | 0x40c0d8 | 0x40b56a |
| 0x178 | `skip_trains` | 0x40c0ee | 0x40b596 |
| 0x17c | `ignore_replay_header` | 0x40c104 | 0x40b5c2 |
| 0x180 | `skip_quit_confirm` | 0x40c11a | 0x40b5ee |
| 0x184 | `do_sync_check` | 0x40c130 | 0x40b61a |
| 0x188 | `skip_fire_engines` | 0x40c146 | 0x40b646 |
| 0x18c | `show_brief_number` | 0x40c15c | 0x40b672 |
| 0x190 | `skip_ambulance` | 0x40c012 | 0x40b383 |
| 0x194 | `skip_replay_sync_check` | 0x40c172 | 0x40b69e |
| 0x198 | `do_show_object_ids` | 0x40c188 | 0x40b6ca |
| 0x19c | `do_kill_phones_on_answer` | 0x40c19e | 0x40b6f6 |
| 0x1a0 | `do_miss_logging` | 0x40c1b4 | 0x40b722 |
| 0x1a4 | `do_text_id_test` | 0x40c1ca | 0x40b74e |
| 0x1b4 | `skip_draw` | 0x40c1e0 | 0x40b77a |
| 0x1b8 | `do_free_shopping` | 0x40c20c | 0x40ab4e |
| 0x1bc | `do_release_replay` | 0x40c1f6 | 0x40ab7a |
| 0x1c0 | `do_blood` | 0x40c222 | 0x40b7a6 |
| 0x1c4 | `log_random_extra` | 0x40c096 | 0x40b7d2 |

71 flags total (the constructor's final writes go up to `+0x1c4`).

Gaps in the member range are the page's CString fields (§8.3) and a few
non-flag ints.

### 8.3 Debug string / numeric values

Four CString members, each written by its own edit-box notification handler
**[confirmed]**:

| value | type | member | control id | handler |
|---|---|---|---|---|
| `mapname` | SZ | `+0xd0` | `0x439` | `0x40b7fe` |
| `scriptname` | SZ | `+0xd4` | `0x43a` | write at `0x40b8ca` |
| `stylename` | SZ | `+0xd8` | `0x43e` | `0x40b8d1` |
| `savename` | SZ | `+0x158` | `0x52a` | `0x40b907` |

All four are loaded back in the constructor (`FUN_00410df7` + `FUN_00401c65`):
`0x40c22a` → `+0xd0`, `0x40c249` → `+0xd4`, `0x40c262` → `+0xd8`,
`0x40c27b` → `+0x158`.

Other Debug values:

* `replaynum` — DWORD, **read-only** for the manager: the only two xrefs of the
  name (`0x43ab8c`) are reads — `0x40b528` (`FUN_0040b50f`, into `+0x84`) and
  `0x40c294` (constructor, into `+0x84`). It is an input for `gta2.exe`, not a
  manager setting.
* `car` — DWORD, written by the handler at `0x40cc12`
  (`set_dword(0, "car", table[index])`), where `index = this+0x230` and the table
  is at `this+0x292` with a 72-byte (`9*8`) stride.
* `bob_debug_display` — DWORD, **read-only** (presence check only, no writer):
  `FUN_00410d02` at `0x405346` and `0x4058de`.

### 8.4 `bob_debug_display` gates the whole Debug key

`FUN_00405271` (property-sheet setup, called once from app init) does **[confirmed]**:

```
if (value_exists(0, "bob_debug_display")) { ...debug UI setup... }
else { FUN_00410e50(0);  /* RegDeleteKeyA("...\GTA2\Debug") */ ... }
```

So at every manager start, **if `bob_debug_display` is absent the entire `Debug`
key is deleted** — all debug flags are wiped. The shipped `gta2_install.reg`
writes `bob_debug_display=1`, which is what keeps them alive. Since the manager
never writes that value itself, it is an installer/`gta2.exe`-owned switch.
**[inferred]** that the flag means "enable BOB (debug display)" — the mutexes are
`GBH_BOB_MUTEX` / `GBH_COOP_MUTEX`.

---

## 9. Launcher / message flow

* `FUN_00405271` — property-sheet object constructor.
* `FUN_0040c5e6` — app init: creates the `GBH_BOB_MUTEX` (`CreateMutexA`); if the
  `GBH_COOP_MUTEX` already exists **and** the OS version is `< 6.1` it shows the
  localised `"version"` message instead of continuing; otherwise it loads the
  language DLL, registers `"GBH_QUIT_MESSAGE"` (`0x44b23c`) /
  `"GBH_ACTIVATE_MESSAGE"` (`0x44b238`), calls `FUN_0040c3d5` (cwd + exe path)
  and allocates the `0x6c80`-byte app object.
* Window proc at `0x40557c`:
  * `WM_COMMAND` id **1** → `0x405589` → `FUN_004054c8` (launch)
  * id **2** → `0x405507` (shutdown path)
* `FUN_004054c8` **[confirmed]**:
  * `OpenMutexA(0x1F0001, FALSE, "GBH_COOP_MUTEX")` via `FUN_0040c418`
  * if not running: `ShellExecuteA(NULL, NULL, theApp+0x2f0 /* …\GTA2.EXE */,
    NULL, theApp+0x1f0 /* cwd */, SW_SHOWNORMAL /* 1 */)`
  * if already running: `FindWindowA("GTA2")`-based activation path
    (`0x4054d2`–`0x4054ec`), then return
* `0x405507` (id 2): loop over `"GTA2"` windows, `PostMessageA(hwnd, 0, GBH_QUIT_MESSAGE, 0)`
  and a second message with `wParam=2`, then releases/closes the mutex handle
  `0x44b234`.
* Network-page launcher `0x406370` **[confirmed]**:
  1. `FUN_004060b9` (save network page)
  2. `FUN_0040c418` (is GTA2 already running?)
  3. if not: `FindWindowA("GTA2", …)` + foreground logic
  4. logs `"Executing: %s. Work dir: %s"` (`0x439390`)
  5. `ShellExecuteA(0, NULL, theApp+0x2f0, NULL, theApp+0x1f0, 1)`

### 9.1 Rebuild launch milestone (2026-11-05) **[implemented in gta2-manager-rs]**

Since the future rebuilt `gta2.exe` does not exist yet, the first end-to-end
milestone launches the **original** `gta2.exe` through wine, pushing the
persisted settings into the same registry the original reads
(`launcher.rs` in the Rust manager: `reg_writes` -> `wine reg add`, then
`wine <game_root>/gta2.exe`).

Writes performed at launch (v1): `[Sound]` `CDVol`/`SFXVol` + presence-flag
`do_3d_sound`; `[Screen]` `lighting`/`gamma`/`max_frame_rate`/`start_mode`/
`special_recognition`/`do_play_movie`/`exploding_on`/`full_width`/`full_height`/
`window_width`/`window_height`/`rendername`/`videoname`/`videodevice`/
`renderdevice`.

Launch flow (manager app): **Launch Game** button on each settings page
(Welcome / Video / Audio / Control) -> resolve game binary
(`--game-bin` > env `GTA2_GAME_BIN` > default `<game_root>/gta2.exe`) ->
if `.exe`: `wine reg add` writes + `wine <bin>`; else spawn the native
binary directly.

Later-modification stance (2026-11-05): the original exe is the launch target
for now; game-behaviour modifications later (binary patch / injected DLL via
wine, or a rebuilt exe) slot into the same manager->registry->game pipeline
without rework of the launch architecture.

---

## 10. Where the manager differs from `gta2_install.reg`

Values present in the shipped `.reg` that **`gta2manager.exe` never writes**
(they are written by `gta2.exe`, or are leftovers):

| section | values |
|---|---|
| Screen | `min_frame_rate`, `tripple_buffer` (not even in the binary's string table) |
| Control | `"11"` |
| Network | `f_limit`, `game_speed`, `game_time_limit`, `game_type`, `map_index`, `police` |
| Debug | *(none)* — every template value has a writer in the manager except `bob_debug_display` (§8.4) and `replaynum`, which are read-only |

Strings in the binary with **no code reference**: only `"OPTIONS"` (`0x43bb60`).

Other `GTA2\...` path strings are used, but not for registry *reads*:
`SOFTWARE\DMA Design Ltd\GTA2\Options` (`0x43bb48`) is the delete target of
section 5 in `FUN_00410e50` (bug, §2), and `"GBL%c"` (`0x43bb88`) /
`"data\%c.gxt"` (`0x43bb90`) are the language file names built by `FUN_00411468`
(§6). Its `TDAT`/`TKEY` dispatcher (`FUN_004112a6` → `FUN_00411203` /
`FUN_00411280`) is the parser for those files.

---

## 12. Welcome tab (language + text speed) — reconstructed from UI resources

### 12.1 The dialog is `0x8D` [confirmed]

The `.rsrc` RT_DIALOG set (parsed from the resource tree): `0x81` (Debug),
`0x8c` (Physics/car editor), **`0x8d` (Welcome/language page)**, `0x8e`,
`0x8f` (Sound), `0x93` (parse pending), `0x99` (Network), `0x7801` (New/Common
dialog, `MS Shell Dlg`).

`DIALOG 0x8d` (cdit=11, 264x282, `MS Sans Serif` 8) — key controls [confirmed]:

```
0x0532?  — (not in this dialog)
0x55f     groupbox (7..257 x 7..171)     runtime label
0x464/65/66/67 radios 70x28 at (34,19/57/96/135)
0x469     radio    70x28 at (161,19)
0x052f    groupbox                        "Static" (runtime)
0x052e    msctls_trackbar32 (16,191 100x25)
0x0490    static, runtime-filled
0x0491    groupbox, runtime-filled
0xffff    static with localized text (SS_*)
```

The template only *ships* 5 radios (`0x464..67`, `0x469`); `0x468` and `0x46a`
are addressed at runtime (`GetDlgItem` returns NULL, the controls are moved out
of the visible layout). `FUN_004040ff` sets them from pre-loaded CStrings.

### 12.2 Language model

Seven language indices, mapped in BOTH directions between code (FUN_00404275,
`char → idx` for e/f/g/s/j/i/r) and index (FUN_0040423f, `idx → char`):

| idx | char | label (rad⊕string id) |
|---|---|---|
| 1 | `e` | `0x464`, label `LoadString(149)` ("English") |
| 2 | `f` | `0x465`, label `LoadString(150)` ("French") |
| 3 | `g` | `0x466`, label `LoadString(151)` ("German") |
| 4 | `s` | `0x467`, label `LoadString(158)` ("Spanish") |
| 5 | `j` | `0x468`, label `LoadString(159)` ("Japanese") |
| 6 | `i` | `0x469`, label `LoadString(152)` ("Italian") |
| 7 | `r` | `0x46a`, label `LoadString(174)` ("<dummy>", placeholder) |

Mapping confirmed twice (functions read out of `.text`):
`idx→char`: 1→'e' (fallback), 2→'f', 3→'g', 4→'s', 5→'j', 6→'i', 7→'r'
(`FUN_0040423f`); `char→idx`: 'e'→1 'f'→2 'g'→3 's'→4 'j'→5 'i'→6 'r'→7,
anything else → 8 (`FUN_00404275`).

**Language availability** (`FUN_00404329` [confirmed]):

```
fopen(sprintf("data\bob_%c.gxt", lang_char), "rb") != NULL
```

Only languages with a `data\bob_<c>.gxt` file in the app's **current working
directory** (the game install dir) are shown. Unavailable radios get
`ShowWindow(SW_HIDE)` + `MoveWindow(…, 0…)`. Each visible radio is re-laid
top-to-bottom (`SetWindowPos` over a running `local_134[n]` index).

**Selection fallback** — after laying out, the page loops while
`FUN_004041c2(this, DAT_00449f20) == 0` (its radio is not visible) and followed
the permutation chain: 1→2, 2→3, 3→4, 4→6, 5→7, 6→5, 7→1 (i.e. jump to the next
*existing* language). The chain is `1,2,3,4,6,5,7,1` cyclically.

**String label ids** [confirmed] come from the pair-loading
`FUN_004040c4(member, resid)`:

```
(this+0xec, 0x95) → 0x464   # id 149
(this+0xe4, 0x96) → 0x465   # id 150
(this+0xdc, 0x97) → 0x466   # id 151
(this+0x104, 0x9e) → 0x467  # id 158
(this+0xf4, 0x98) → 0x469   # id 152
(this+0xfc, 0x9f) → 0x468   # id 159
(this+0x10c, 0xae) → 0x46a  # id 174
```

The English *label text* is visible in the `.rsrc` RT_STRING blob
(`English/French/German/Spanish/Japanese/Italian/<dummy>/<dummy>`);
the exact numeric ids of the underlying STRINGTABLE slots were not pinned to
individual byte positions in this session (blob length-encoding ambiguity
across leaf boundaries), but their ORDER and the (id,resid) pair mapping in
`FUN_0040480d` are confirmed reads.

### 12.3 Text speed

`text_speed` = `6 - member[0xd8]` — **[confirmed]** by both read and write sites.

Init (`FUN_0040480d`) [confirmed]:

```
if (value_exists(5,"text_speed")) { pos = get_dword(5,"text_speed"); member[0xd8] = 6 - pos; }
if (member[0xd8] == 0 || member[0xd8] > 5) member[0xd8] = 3, text_speed -> 3
else write member 0xd8 = 3 AND set_dword(5,"text_speed",3)
```

Slider `0x052e`: `CSliderCtrl::SetRange(1, 5)`, position = `member[0xd8]`.
Persisting happens at the end of EVERY page load: `FUN_0040480d` ends with
`FUN_00404370(this)` **[confirmed]** — i.e. on page load the app writes
`Language` + `text_speed` back out (normalization / auto-detect).

### 12.4 Persistent values writing (the writer)

`FUN_00404370(this)` [confirmed]:

```
FUN_00410a26(5, "Language", wsprintfA("%c", FUN_0040423f(DAT_00449f20)))
   -> REG_SZ, section 5
FUN_004110d7(5, "text_speed", 6 - *int(this+0xd8))
```

`Language` value is a single char `"e" / "f" / "g" / "s" / "j" / "i" / "r"`.
`text_speed` is a REG_DWORD 1..5, default `3` per `gta2_install.reg`
(`[HKCU\...\GTA2\Option] "text_speed"=dword:00000003`, `"Language"="e"`).

---

---

## 11. Open questions / next steps

1. **Page vtables** — each page object keeps its save method in a `.rdata` vtable
   (sound save `FUN_00407ccd` at `0x4399f8`). Enumerating the Screen / Control /
   Network / Option / Debug vtables would give the complete OK/Apply wiring and
   show whether "Apply" differs from "OK".
2. **`car`** — written at `0x40cc12` from a table in a different dialog object
   (index `+0x230`, table `+0x292`, stride 72). Identify that dialog and the
   table's meaning (car model ids?).
3. **Language auto-detect** — the valid code set is known (`e f g s j r i`, §6.1),
   but the startup path `FUN_0040c5e6` (`0x40c5e6` → `0x40c684`/`0x40c704`) also
   maps the system language id to a code; that table is not yet dumped.
4. **`FUN_00401209`** — guard around the Control-page save; establish what it
   tests (see §13.7: it is "no slot is `0xFFFF`", not a DI-device test).
5. **`gta2.exe` side** — the real payload: confirm which of these registry
   values the game reads and with what defaults (especially Debug presence
   semantics, `start_mode`, `Control` DIK codes (incl. `"11"`), `Language`).
6. ~~**Controller preset tail**~~ — **resolved** (2026-11-03): full handler
   `0x401941..0x401ae7` decoded (objdump) and cross-checked with REA
   decompiles of `FUN_004015CD`/`FUN_0040157E`/`FUN_004011B0`; values in
   §13.5. Implemented in the rebuild's Control tab.

---

