# GTA2 — `gta2manager.exe` reverse-engineering notes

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
original install (`/Users/leseman/Documents/GTA 2`, mounted read-only as
`/target` in the REA docker); `gta2.exe` there (v11.44 Vike patch) has SHA-256
`dd5381c7297bc13151bed8d129fa04a267114f92707c096772ebdd5a6cdca5a2`. The
project tree also keeps a **full copy** of an install at
`GTA2-RE/data/` (a real directory, not a symlink — the user broke
the Wine-run game once by editing through a symlinked install; original
stays untouched for analysis, experiments happen on the copy).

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

* movie file: `<game_root>/data/movie/intro.mp4` (user-supplied MP4 copy of the
  intro; original BIK via `binkw32.dll` remains unavailable for the native
  rebuild — Bink! decoder is Windows-only/proprietary);
* `movie_start` spawns `ffmpeg -hide_banner -loglevel error -i <mp4> -f rawvideo
  -pix_fmt rgba pipe:1`, probes size via ffprobe, stores `Child` + width/height;
* `movie_update` `read_exact` from child stdout into RGBA buffer, builds
  `egui::ColorImage::from_rgba_unmultiplied` → `Context::load_texture` →
  `ui.image`;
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

## 13. Controls tab — full decode

### 13.1 The dialog is `0x93` **[confirmed]**

Ctor at `0x401cc2` pushes resource id **`0x93`** (`0x401cc2: pushl $0x93` Dialog
ctor). `0x8E` is the **Network** page (ctor `0x4064cb` pushes `0x8e`; its
init `FUN_0040674a` labels with GXT keys `proavai/condata/selcom/modem/gonet/
showplr`). `0x93` is the only **DLGTEMPLATEEX** template in the binary
(`dlgVer=1, sig=0xFFFF`, helpID=exStyle=0, style `0x48C00040`, `DS_SETFONT →
WORD pt; face[]` with *weight/italic/charset* present), which is why a classic
DLGTEMPLATE parser produced garbage.

Layout (264×282 dlg units, MS Sans Serif 8, cdit=28):

* 11 rows: key-cell **edit** controls `0x4E7..0x4F0` + `0x539`, action-name
  **statics** `0x4F1..0x4FA` + `0x53A`
* dead 12th row: `0x53B/0x53C` (present in dialog, present in message map —
  thunks at `0x4014a0` push `0x53c` → `FUN_00401369` — but the slot id is NOT
  in the binding table, so selecting it starts a capture whose setter no-ops.
  This is also why the presets run one iteration too far: Default/Classic end
  with `addl $3, %ebp` after `0x539` and "set" `0x53C`, which silently does
  nothing and is why `"11"` never appears in the registry on manager save)
* right-hand cells: `0x525` = Default Keyboard btn, `0x526` = Classic
  Keyboard btn, `0x54B` = Controller btn; groupboxes `0x561`/`0x562`,
  footer static `0x560`.

### 13.2 DDX wiring [confirmed]

`0x405b37..0x405bf0` — control id → dialog-member CString (helper `0x429f60` =
`DDX_Control`): `0x48F`(list)→+0x354, `0x493`→+0x264, `0x495`→+0x2B4?? (see
below), `0x4CB`→+0x124, `0x4CD`→+0x1C4, `0x543`→+0x84, `0x491`→+0x304,
`0x490`→+0x2B4, `0x492`→+0x214, `0x4CA`→+0xD4, `0x4CC`→+0x174. (These are the
Network page's overlapping combos/edits; the Controls page only details below
use `this+0x526F`, `this+0x5285` (CString scratch for the new binding name),
`this+0xE0` (selected cell id), `this+0xE8` (pending-input context),
`this+0xD8` (capture flag), `this+0x20F` (page type byte).)

### 13.3 Binding table `0x447320` (file `0x47320`) **[confirmed]**

11 × 16 bytes `{u32 cell_id; u32 name_id; char gxt_name[8]}`:

| idx | cell | name static | gxt name | Default preset | Classic preset |
|---|---|---|---|---|---|
| 0 | `0x4E7` | `0x4F1` | `forward` | 0xC8 | 0x16 (U) |
| 1 | `0x4E8` | `0x4F2` | `back` | 0xD0 | 0x17 (I) |
| 2 | `0x4E9` | `0x4F3` | `left` | 0xCB | 0x2C (Z) |
| 3 | `0x4EA` | `0x4F4` | `right` | 0xCD | 0x2D (X) |
| 4 | `0x4EB` | `0x4F5` | `attack` | 0x1D (LCtrl) | 0x39 (Space) |
| 5 | `0x4EC` | `0x4F6` | `enter` | 0x1C (Return) | 0x11 (W) |
| 6 | `0x4ED` | `0x4F7` | `jump` | 0x39 (Space) | 0x19 (P) |
| 7 | `0x4EE` | `0x4F8` | `prev` | 0x2C (Z) | 0x2A (LShift) |
| 8 | `0x4EF` | `0x4F9` | `next` | 0x2D (X) | 0x0F (Tab) |
| 9 | `0x4F0` | `0x4FA` | `special` | 0x0F (Tab) | 0x1F (S) |
| 10 | `0x539` | `0x53A` | `spec2` | 0x38 (LAlt) | 0x1E (A) |

Registry `"0".."10"` ↔ this order; matches `gta2_install.reg` for the Default
preset exactly. `"11"` (`0x36` = RShift) is written **only by the installer**;
the manager's table has no 12th entry so it is never rewritten (the dead-cell
artifact in §13.5 also guarantees it).

Table dump bytes (VA `0x447320`, file `0x47320`):
`e7 04 f1 04 "forward" | e8 04 f2 04 "back" | e9 04 f3 04 "left" | ea 04 f4 04
"right" | eb 04 f5 04 "attack" | ec 04 f6 04 "enter" | ed 04 f7 04 "jump" |
ee 04 f8 04 "prev" | ef 04 f9 04 "next" | f0 04 fa 04 "special" |
39 05 3a 05 "spec2"`. Table ends `0x4473D0`; key-name table begins `0x4473F0`.

### 13.4 Code map [confirmed]

| addr | role |
|---|---|
| `0x401146` | enable/disable all cells + 3 preset buttons (arg1 flag) — capture mode locks the page |
| `0x4011b0` | cell id → table index (0 if not in table) |
| `0x4011da` | duplicate check: nonzero **iff** some other slot already holds `key` |
| `0x401209` | save guard: returns nonzero iff **all 11 slots ≠ 0xFFFF** |
| `0x401369` | key-cell click: `this+0xE0` = cell id, start capture (armed via `0x401573 etc.`, timer id **10**) |
| `0x40143e` | save: for i 0..10 write `Control\"i"` = `this[0x526F + 2i]` (uint16) |
| `0x401573 / 0x4013db / 0x401495 ...` | per-cell click thunks (push cell id, jmp `0x401369`) |
| `0x4015cd` | setter used by controller preset: stores `key | 0x8000` (joystick flag), label cell via `0x42571f`, saves |
| `0x40157e` | keyboard setter: stores raw `key`, label cell, saves (`FUN_0040143e`) |
| `0x40162f` | Classic preset handler (§13.5) |
| `0x4017aa` | Default preset handler (§13.5) |
| `0x401941` | Controller preset handler (complete, §13.5) |
| `0x401d89` | capture tick (timer 10): if capture armed, `FUN_004030f3(this+0xE8)` polls pending input; on hit: dup-check → reject (show blank name, stay armed) or commit via `FUN_0040157e`, kill timer, `FUN_00403184(this+0xE8)`, re-enable cells (`FUN_00401146(1)`) |
| `0x401ea4` | rebuild action list: for each row add `GXT(gxt_name)`, then `keydef`→0x525, `keyclas`→0x526, `DAT_00438864` = `joy` → 0x54B |
| `0x402015` | OnInitDialog: caption `GXT("control")`; loop i 0..10: `reg Control\"i"` → validate via `FUN_004031AA/FUN_00402BE2` (invalid ⇒ 0xFFFF); flags labels: `contcur`→`0x561`, `contdef`→`0x562` |
| `0x402639` | `"Joystick Button %d"`-style formatter (`jbtn` GXT key + number) |
| `0x402be2` | key→display-name resolver (§13.6) |
| `0x4031aa` | wrapper: walks up to 32 contexts (`ecx+8 + i*0x277`, i<0x20), calling `FUN_00402BE2(key, out)` on each until one accepts — practical semantics: resolve name for `key` |
| `0x40f7b1/0x40f94d` | extra ent handlers for cells 0x4E7/0x4E8 (code 0x200 EN_RETURN-ish) |

Message map (file `0x38500`+ = VA `0x438500`): 24× {msg,code,id,last,sig,pfn}
entries; `ON_COMMAND(0x111)` handlers:
`0x525→0x4017aa Default, 0x526→0x40162f Classic, 0x54b→0x401941 Controller,
0x4e7..0x4f0/0x539 → per-cell thunks (0x40157c for 0x4e7, 0x4013db for 0x4e8,
0x401495 for 0x539, etc.), 0x53c → 0x4014a0 (dead-cell thunk, no-ops)`.
Cells 0x4E7/0x4E8 additionally have `code=0x200` entries → `0x40f7b1/0x40f94d`.

### 13.5 Presets **[confirmed]**

Handlers store (cell, key) pairs; every set is followed by `FUN_0040143e` (save).
Default (`0x4017aa`) writes exactly `gta2_install.reg` "0".."10"
(0xC8,0xD0,0xCB,0xCD,0x1D,0x1C,0x39,0x2C,0x2D,0x0F,0x38); it iterates with
explicit slot-id pushes and finally `addl $3` → `0x53C` dead cell (no-op).
Classic (`0x40162f`) per §13.3 table. Controller (`0x401941`) **[confirmed,
complete]** — handler spans `0x401941..0x401ae7`; twelve (cell, key) writes
in binding-table order, first six through the joystick setter
`FUN_004015CD` (stores `key | 0x8000`), rest through keyboard setter
`FUN_0040157E` (stores raw); every setter re-checks the cell id against the
table via `FUN_004011B0` (returns index of the 11 slots, 0 = not found ⇒
no-op) and saves immediately (`FUN_0040143e`). Stored values:

| stored | cell (slot) | setter | meaning |
|---|---|---|---|
| `0x80E2` | `0x4E7` fwd | joy | Joystick Up (key `0xE2` pre-flag) |
| `0x80E3` | `0x4E8` back | joy | Joystick Down (`0xE3`) |
| `0x80E0` | `0x4E9` left | joy | Joystick Left (`0xE0`) |
| `0x80E1` | `0x4EA` right | joy | Joystick Right (`0xE1`) |
| `0x8000` | `0x4EB` attack | joy | Joystick Button 0 (key `0x0`) |
| `0x8001` | `0x4EC` enter | joy | Joystick Button 1 (key `0x1`) |
| `0x0039` | `0x4ED` jump | kbd | Space |
| `0x00CB` | `0x4EE` prev | kbd | Arrow Left |
| `0x00CD` | `0x4EF` next | kbd | Arrow Right |
| `0x001D` | `0x4F0` special | kbd | L Ctrl |
| `0x002A` | `0x539` spec2 | kbd | L Shift |
| *(dead)* | `0x53C` | kbd | `0x2C` — no-op via `FUN_004011B0` |

Tail: `0x401ae7  jmp 0x40143e` (whole-table save). No DirectInput/device
check anywhere in the handler — the button applies these values with no
controller attached. Resolver-arg note: the `FUN_004031AA` label resolves
are made before each setter; fwd..right resolve the *unflagged*
`0xE0..0xE3` (accepted by a joystick-type context, §13.6 — flagged form
unnecessary), attack/enter the flagged `0x8000/0x8001`. Values are always
stored unconditionally; names shown in cells may depend on which matching
context answers first.

### 13.6 Key-name / validity — `FUN_00402BE2` **[confirmed]**

`FUN_00402BE2(int key, CString* out)` with `ecx` = dialog `this` (fastcall-ish;
stack: `arg1 = key`, `arg2 = out`). Sets `out` = GXT-lookup result of a
key-name token (via `FUN_00411416`, global `DAT_0044BF70`), returns 1 on a
valid key, 0 otherwise.

Dispatch on the page-type byte `this[+0x20F]`:
* `0x13` → **keyboard** path
* `0x14..0x16` → **joystick** path: `key & 0x7FFF < 0x20` → format number via
  `0x438A8C` (`jbtn`) + `FUN_00402639` ("Joystick Button %d"); else
  `key & 0x7FFF - 0xE0`: 0→`0x438A70 jleft`, 1→`0x438A78 jright`,
  2→`0x438A80 jup`, 3→`0x438A84 jdown`, else invalid.
* other values → invalid (empty `out`, return 0).
  Key `0x0` is always invalid.

**Keyboard path** (scan = key&0xFFFF, no 0x8000):
scans `1..0x3A` select a direct 8-byte ASCII row of the table `0x4473F0[scan]`
(row *is* the GXT token, zero-padded; scan 0 row is zero ⇒ key 0 invalid).

`0x4473F0` rows (scan → token):
1 `kesc`, 2 `k1`, 3 `k2`, 4 `k3`, 5 `k4`, 6 `k5`, 7 `k6`, 8 `k7`, 9 `k8`,
10 `k9`, 0x0B `k0`, 0x0C `kminus`, 0x0D `kequals`, 0x0E `kback`, 0x0F `ktab`,
0x10 `kq`, 0x11 `kw`, 0x12 `ke`, 0x13 `kr`, 0x14 `kt`, 0x15 `ky`, 0x16 `ku`,
0x17 `ki`, 0x18 `ko`, 0x19 `kp`, 0x1A `klbrack`, 0x1B `krbrack`,
0x1C `kreturn`, 0x1D `klctrl`, 0x1E `ka`, 0x1F `ks`, 0x20 `kd`, 0x21 `kf`,
0x22 `kg`, 0x23 `kh`, 0x24 `kj`, 0x25 `kk`, 0x26 `kl`, 0x27 `ksemico`,
0x28 `kapostr`, 0x29 `kgrave`, 0x2A `klshift`, 0x2B `kbacksl`, 0x2C `kz`,
0x2D `kx`, 0x2E `kc`, 0x2F `kv`, 0x30 `kb`, 0x31 `kn`, 0x32 `km`,
0x33 `kcomma`, 0x34 `kperiod`, 0x35 `kslash`, 0x36 `krshift`,
0x37 `knp*`, 0x38 `klalt`, 0x39 `kspace`, 0x3A `kcapita`.
(scan 0 row is zero ⇒ key 0 invalid.)

Extended ranges:
* `0x3B..0x44` (F1..F10) → **invalid** (no token; the original does not name them)
* `0x45` invalid; **`0x46..0x53`**: switch table (14 cases, jump table at
  `0x402EAA`, file `0x2EAA`): `0x46→kscroll`, `0x47→knp7`, `0x48→knp8`,
  `0x49→knp9`, `0x4A→knp-`, `0x4B→knp4`, `0x4C→knp5`, `0x4D→knp6`, `0x4E→knp+`,
  `0x4F→knp1`, `0x50→knp2`, `0x51→knp3`, `0x52→knp0`, `0x53→knp.`.
* `0x54..0x6F` invalid; **`0x70`→`kkana`**; `0x71..0x78` invalid.
* **`0x79..0xD3`**: second dispatch (`eax -= 0x79`; byte-map at `0x402F52`
  → byte→case jump table `0x402EE2`, 28 entries). Scan→token (file-table order,
  verified against DIK_* standards):
  `0x79 kconv`, `0x7B knoconv`, `0x7D kyen`, `0x8D knp=`, `0x90 kcircum`,
  `0x91 kat`, `0x92 k;`, `0x93 k_`, `0x94 kkanji`, `0x95 kstop`, `0x96 kax`,
  `0x97 kunlab`, `0x9C knpent`, `0x9D krctrl`, `0xB3 knp,`, `0xB5 knp/`,
  `0xB8 kralt`, `0xC7 khome`, `0xC8 kup`, `0xC9 kprior`, `0xCB kleft`,
  `0xCD kright`, `0xCF kend`, `0xD0 kdown`, `0xD1 knext`, `0xD2 kinsert`,
  `0xD3 kdelete`. (All consistent with DIK_: 0xC7=HOME, 0xC8=UP, 0xC9=PRIOR,
  0xCB=LEFT, 0xCD=RIGHT, 0xCF=END, 0xD0=DOWN, 0xD1=NEXT, 0xD2=INSERT,
  0xD3=DELETE, 0x9C=NUMPADENTER, 0x9D=RCONTROL, 0xB8=RMENU.)
  NOTE: jump-table entry `jmp[16]` deliberately targets `0x402E7C` (=`kralt`,
  which sits *after* the kinsert/kdelete cases in code order) — do not pair
  case code order with case index.
* everything else invalid.

Note the manager shows no name for F1..F12 — real manager limitation, the
Rust rebuild displays them instead.

### 13.7 Save semantics **[confirmed]**

* `FUN_0040143e` writes `Control\"0".."10"` (section 2) as uint16s, and **the
  save guard `FUN_00401209` skips writes while any slot == `0xFFFF`** —
  until every action is bound (a fresh page with no/invalid registry data
  holds `0xFFFF`s), nothing is persisted. Once every slot is valid, every
  subsequent change is persisted immediately (presets/setters each end in
  `FUN_0040143e`).
* `gta2_install.reg`-seeded installs therefore contain the installer defaults
  (incl. `"11"` = `0x36` RShift) until the user visits and edits the Controls
  page with all slots valid.

### 13.8 `gta2.toml` mapping

```
[control]
# binding_<n> mirrors Control\"<n>"; value = DIK scancode (keyboard), or
# DIK|0x8000 (joystick flag, same encoding as FUN_004015CD). 0xFFFFunset.
"0"  = 200  # forward  (DIK_UP)
"1"  = 208  # back     (DIK_DOWN)
"2"  = 203  # left     (DIK_LEFT)
"3"  = 205  # right    (DIK_RIGHT)
"4"  = 29   # attack   (DIK_LCONTROL)
"5"  = 28   # enter    (DIK_RETURN)
"6"  = 57   # jump     (DIK_SPACE)
"7"  = 44   # prev     (DIK_Z)
"8"  = 45   # next     (DIK_X)
"9"  = 15   # special  (DIK_TAB)
"10" = 56   # spec2    (DIK_LALT)
"11" = 54   # RShift — installer-written, never rewritten by the manager; kept for the game
```

(The Rust launcher stores these as decimal u16 — same numbers as the
`dword:000000c8` etc. of the registry hive.)


---

## 14. Player jump (ped animation + logic) **[implemented in gta2-manager-rs]**

Reverse-engineered from `CriminalRETeam/gta2_re` (`Source/char.cpp`,
`Source/Player.cpp`, `Source/Ped.cpp`, `Source/sprite.cpp`).

### 14.1 The button

`Player::DoPedControlInputs_566C80` (Player.cpp:1600):

```cpp
if (field_7E_now_hand_brake_or_jump_pressed == 1 && field_8A_hand_brake_or_jump_changed)
{
    if (pPed->field_168_game_object && pPed->field_168_game_object->GetCharState_433A80() != Char_B4_state::Jumping_15 &&
        pPed->field_21C_bf.bLeftVehicle == 0)
    {
        pPed->DoJump_433C40();
    }
}
```

* The input bit is `input_bit::HandbrakeJump` (space, also the car
  handbrake).  `field_8A_hand_brake_or_jump_changed` is the **rising
  edge** (`Player.cpp:1290`), so the jump only fires on the key-down
  frame — holding the button does not re-trigger it.
* The jump is refused while the ped is already in
  `Char_B4_state::Jumping_15`, so a second press mid-air is ignored.

### 14.2 Starting the jump

`Char::DoJump_5454D0` (char.cpp:424):

```cpp
field_10_char_state = Char_B4_state::Jumping_15;
field_6C_animation_state = Char_Anim_state::Jumping_5;
field_68_animation_frame = 0;
field_38_velocity = gRunOrJumpSpeed_6FD7D0;
field_8C_jump_base_z = Fix16(field_80_sprite_ptr->field_1C_zpos.ToUInt8());
```

* `gRunOrJumpSpeed_6FD7D0` = `kFP16Four * kFpOne64th` = **4/64 tile per
  logic tick** = 1.875 tiles/s at 30 Hz.  `Char::state_0_54DDF0`
  (char.cpp:3489-3521) holds that velocity for the whole jump, so a
  jumping ped always slides forward along its facing.
* The jump also sets `field_64_jumping` on the player
  (`Ped::StateMachineTick_4626B0`, Ped.cpp:4121), which switches the
  turn acceleration to the jump values.

### 14.3 The animation

`Char::UpdateAnimState_546360`, `case Char_Anim_state::Jumping_5`
(char.cpp:1376-1496).  The tick does, in order:

1. `field_70_frame_timer++` (at the top of the function, char.cpp:687).
2. `field_71_frame_delay = 2` for the player, `1` for other peds;
   frame 5 overrides it to `3`.
3. The frame's own case:
   * frame 0 → `field_54_jump_scale_counter = 0`, z += 0.05
   * frames 1..4 → z += 0.05
   * frame 5 → `field_71_frame_delay = 3`, `field_54_jump_scale_counter = 12`
   * frames 6,7 → falling (z is pulled back towards the ground)
   * frame 8 → **landing**: back to `Char_Anim_state::Standing_2`,
     `field_68_animation_frame = 0`, sprite id `baseId + 23`.
4. `field_54_jump_scale_counter++`.
5. `jumpId = field_68_animation_frame + baseId + 16` — the sprite id is
   picked **before** the frame counter advances, so the last tick of a
   frame still shows the old art.
6. `if (field_70_frame_timer > field_71_frame_delay)` → reset the timer
   and advance the frame.  A frame is therefore shown for
   `delay + 1` ticks.
7. `ApplyScaleToDimensions_59E4C0(...)` — the fake height: the sprite's
   visual shape is scaled by `1 + counter*0.03` while the counter is
   below 12, and by `1 + (25 - counter)*0.03` from 12 to 23.

With `baseId` = 158 for `character_1`, the jump animation is the ped
sprites **174..=181** (`baseId + 16 + frame`), and the landing reuses
181 (`baseId + 23`).

Resulting tick sequence for the player (30 Hz):

```
tick  art  scale          tick  art  scale
  1    0    1.030           14    4    1.390
  2    0    1.030           15    4    1.360
  3    0    1.030           16    5    1.360
  4    1    1.060           17    5    1.360
  5    1    1.090           18    5    1.360
  6    1    1.120           19    5    1.360
  7    2    1.150           20    6    1.330
  8    2    1.180           21    6    1.300
  9    2    1.210           22    6    1.270
 10    3    1.240           23    7    1.240
 11    3    1.270           24    7    1.210
 12    3    1.300           25    7    1.180
 13    4    1.330           26  LAND    -
```

The ped keeps its ground z in the renderer; the engine's z bookkeeping
(`gCharB4_Saved_Zpos`) only drives the fake height, which the sprite
scale already reproduces.

### 14.4 Rebuild implementation

* `src/renderer.rs`: `PlayerSprites { standing, jump }`, `PlayerAnim`,
  `JumpAnim`, `PlayerDraw`, `Player::start_jump` / `tick_anim` /
  `current_frame`, `PlayerInput::jump`, and the 30 Hz tick accumulator
  in `update_player`.
* `src/bin/gta2.rs`: reads `[control] "6"` (`Settings::jump_dik`,
  default `DIK_SPACE` 0x39) and feeds it to `PlayerInput::jump` as a
  key-down edge (`dik_pressed`).

## 15. Walking speed and the screen scale **[implemented in gta2-manager-rs]**

*Why the ped felt too slow*, and why it was not the speed but the
projection.

### 15.1 The engine's walking speed

The player's ped is moved by `Char::state_0_54DDF0` (char.cpp:3480-3600).
The relevant branch (char.cpp:3525-3548):

```cpp
if (field_7C_pPed->GetMoveDirection_45C9B0() > kFP16Zero_6FD9E4)
{
    if (field_38_velocity == kZeroVelocity_6FD7C0)
    {
        this->field_38_velocity = this->field_3C_run_or_jump_speed;
    }
    else
    {
        if (field_38_velocity < field_3C_run_or_jump_speed)
            this->field_38_velocity += kFpOne256th_6FD99C;   // +1/256 tile/tick
        else if (field_38_velocity > field_3C_run_or_jump_speed)
            this->field_38_velocity -= kFpOne256th_6FD99C;
    }
}
```

* `field_3C_run_or_jump_speed` = `gRunOrJumpSpeed_6FD7D0` (char.cpp:70) =
  `Fix16(4) * Fix16(1/64)` = **4/64 tile per logic tick** = 1.89 tiles/s
  at the engine's 33 ms tick.
* The velocity is a *distance per tick* (`Char::ApplyMovement_54CC40`
  adds it straight to the position), so the top speed is 4/64 of a tile
  per 33 ms tick.
* The speed ramps up by `kFpOne256th_6FD99C` = 1/256 tile per tick, i.e.
  **16 ticks (0.53 s)** from standstill to the full walking speed, and it
  is cleared at once when the move direction returns to zero
  (char.cpp:3593).

`Ped::field_1F4_walk_speed` = `kFpOneThirtySecond_678434` (1/32 tile per
tick) and `field_1F0_max_speed` = `kFpOneSixteenth_678448` (1/16 tile per
tick) are the **AI ped** speeds, not the player's.

### 15.2 The engine's turn rate

`Player::HandleControls_5668D0` (Player.cpp:1514-1581) ramps
`field_8_turn_speed` by `field_A_turn_accel` and clamps it:

* `field_A_turn_accel` = `kJumpTurnAccel_6FE74C + (kAng3_6FE750 +
  kJumpTurnAccel_6FE74C)` = 20 `Ang16` per tick (Player.cpp:864).
* `kMaxTurnSpeed_6FE700` = 48 `Ang16` per tick; `Ang16` normalises to
  1440 per circle, so that is **12 degrees per tick = 363.6 degrees/s**,
  reached after 2.4 ticks.
* The rotation itself follows the turn speed once per tick
  (char.cpp:3487 `field_40_rotation += GetTurnSpeed_45C900()`), and the
  turn speed is zeroed when neither turn key is held.

### 15.3 The engine's projection (the real cause)

`Camera::UpdateBoundaries_435B90` (Camera.cpp:371-376):

```cpp
field_60_screen_scale.x = Fix16(field_68_screen_px_width) * field_98_cur_pos.field_C_zoom;
field_60_screen_scale.y = Fix16(640) * field_98_cur_pos.field_C_zoom;
```

and `MapRenderer::ProjectVert_46BC70` (MapRenderer.cpp:139-140):

```cpp
pVert->x = xpos * field_60_screen_scale.x * pVert->z + screen_px_center_x;
pVert->y = ypos * field_60_screen_scale.x * pVert->z + screen_px_center_y;
// pVert->z = 1 / (cam_z + 8 - z)
```

So the screen scale is the **window width times the zoom**: the number of
tiles on the screen does not depend on the resolution.

The camera parameters come from `Camera::UpdateFollowPedCamera_436540`:

* `zpos = Max(pPed->get_cam_z() - 2, 1)` — the camera sits at z = 1 for a
  ped on the street (a street ped stands at z = 2).
* `zoom = kDefaultZoom_6766D4` = `Fix16(0x38CC, 0)` = **0.887451** for a
  living ped.

With that, the street (z = 2) projects at

```
px per tile = screen_px_width * 0.887451 / (1 + 8 - 2) = width / 7.887
```

* 640 px wide  → 81.14 px per tile → **7.89 tiles across**
* 1920 px wide → 243.4 px per tile → 7.89 tiles across (same view, bigger)

The player's speed of 1.875 tiles/s therefore means **0.238 screens per
second** at *any* resolution - that is the "feel" of the original.

### 15.4 What the rebuild did wrong

* The tile size was a fixed `64.0 * zoom` pixels, independent of the
  window width.  At 640 px that showed 10 tiles across (0.20 screens/s),
  but at 1920 px it showed 30 tiles across (0.067 screens/s) - the ped
  crawled across a huge map.  That was the "slow walking" the player
  noticed, not the speed itself.
* The camera height was 5.0 instead of the engine's 1.0 for a street ped,
  which flattened the projection (11.0 instead of 7.0 in the divisor).
* The walking speed was a constant 2.0 tiles/s with no ramp, and the turn
  rate a constant 180 degrees/s.

### 15.5 Rebuild implementation

* `src/renderer.rs`:
  * `MapCamera::new()` now uses the engine's `kDefaultZoom_6766D4`
    (0.887451) and the engine's street camera height (z = 1);
    `MapCamera` got a manual `Default` so it can never end up with a
    zero zoom.
  * `MapRenderer::screen_scale(width)` returns `width * zoom`, i.e. the
    engine's `field_60_screen_scale.x`; the map mesh and the player
    sprite both project through it, so the view is resolution
    independent.
  * `PLAYER_WALK_SPEED` = `(4/64) / GAME_TICK` (1.875 tiles/s) with the
    engine's ramp `PLAYER_SPEED_ACCEL` = 1/256 tile per tick per tick
    (16 ticks to full speed) and an instant stop when the move direction
    is zero.
  * `PLAYER_TURN_SPEED` = 48 `Ang16` per tick (363.6 degrees/s) with
    `PLAYER_TURN_ACCEL` = 20 `Ang16` per tick per tick; the turn speed is
    cleared when no turn key is held.
* Tests: the walking/turning tests now assert the engine's ramp values,
  the partial-block test derives the tile size from the camera, and the
  smoke test derives the expected player quad size from the projection.

### 15.6 Numbers after the change

|                     | engine    | before     | now       |
|---------------------|-----------|------------|-----------|
| zoom                | 0.887451  | 1.0        | 0.887451  |
| camera z (street)   | 1         | 5          | 1         |
| walking speed       | 1.894 t/s | 2.0 t/s    | 1.875 t/s |
| turn rate (max)     | 363.6 d/s | 180 d/s    | 363.6 d/s |
| px per tile @640    | 81.1      | 64         | 81.1      |
| tiles across @640   | 7.89      | 10.0       | 7.89      |
| tiles across @1920  | 7.89      | 30.0       | 7.89      |
| screens crossed / s | 0.240     | 0.20/0.067 | 0.238     |

(The rebuild's logic tick is 1/30 s, the engine's is 33 ms; that 1 %
difference is the only remaining gap in the walking speed.)

## 16. Frame pacing: why the ped crawled until the mouse moved

A symptom that looked like a speed bug but was a timing bug: the ped
walked very slowly when the mouse was still, and at the right speed (and
smoothly) as soon as the mouse was moved.

### 16.1 The cause

Two things in the rebuild's frame loop fought each other:

1. `GameApp::update` asked egui for a repaint only every 200 ms while the
   game was running:

   ```rust
   if self.screen == Screen::Playing {
       ctx.request_repaint_after(std::time::Duration::from_millis(200));
   }
   ```

   egui only redraws when something asks it to, so the game ran at 5
   frames per second unless the mouse generated events.

2. The movement was advanced with egui's `stable_dt`:

   ```rust
   let dt = ui.input(|i| i.stable_dt);
   ```

   `InputState::stable_dt` returns the time since the previous frame *only
   if that frame is less than 1/15 s old*; otherwise it falls back to
   **1/60 s**.  With a 200 ms frame gap every frame therefore advanced
   the simulation by 1/60 s, i.e. the game ran at **1/12 of real time**
   (5 frames/s x 1/60 s = 0.083 s of game time per second).

Moving the mouse produced input events, so egui repainted at the display
rate, `stable_dt` became correct (~16 ms) and the ped suddenly moved at
the right speed - which is exactly what was observed.

### 16.2 The engine

The engine is frame-rate independent: `RunGameFrame_4DA850`
(winmain.cpp:1473) compares `timeGetTime()` against
`gMatchStartTime_6F5A28` and runs the logic when
`Game::GetFrameDurationMs_4B8BB0` (33 ms) has passed.  The renderer
draws every frame (`max_frame_rate` in the video settings).

### 16.3 The fix

* `GameApp::update` now asks for a repaint **every** frame while the game
  is running (`ctx.request_repaint()`), and also for the credits roll
  (an animation).  The menus keep their on-demand repaints.
* The game logic uses the real wall-clock time between frames
  (`GameApp::frame_dt`, from an `Instant`), clamped to 0.1 s so a long
  stall cannot teleport the ped.

### 16.4 Measured

With the fix, the game renders at the display rate (60-250 fps on a
120 Hz screen) and the walking speed was verified end to end in the
running game by logging the ped's position every frame:

```
  t(s)   speed(tiles/s)   engine model (1/256 tile per tick^2)
 0.028      0.110         0.100
 0.111      0.379         0.390
 0.277      0.982         0.974
 0.444      1.567         1.561
 0.611      1.875         1.875   <- full speed after 16 ticks
```

i.e. the ramp and the top speed of `Char::state_0_54DDF0` are reproduced
exactly in the real application.

## 17. macOS: "launched Rust GTA2 (pid ...)" but no window

Not a game bug — the kernel kills the process before it can create its
window.

### 17.1 The symptom

The manager's **Launch Game** button reports

```
launched Rust GTA2 (pid 27859) — cwd /Users/.../gta2-unified
```

but no window ever appears. The process is gone right away.

### 17.2 The cause

`~/Library/Logs/DiagnosticReports/gta2-*.ips` shows:

```json
"exception" : {"type":"EXC_BAD_ACCESS","signal":"SIGKILL (Code Signature Invalid)"},
"termination" : {"namespace":"CODESIGNING","indicator":"Invalid Page"}
```

The crash is in `dyld4::ExternallyViewableState::createMinimalInfo` while
mapping the executable's `__TEXT` page: the kernel refuses to execute the
file.

The binaries are ad-hoc signed by the linker (`flags=0x20002(adhoc,
linker-signed)`), and the signature is embedded in the file, so a copy of
a freshly built binary is valid. The problem is *how* it was copied:

```sh
cp target/release/gta2 gta2-unified/gta2      # in-place, same inode
```

`cp` truncates and rewrites the **existing inode**. The kernel keeps the
code-signature validation of the old file for that inode, the new content
does not match it, and every later `exec` of that path dies with "Invalid
Page". `codesign -v` still reports the file as valid, because the
embedded signature *is* valid - only the kernel's cached decision for the
inode is stale.

Renaming a fresh copy into place gives the file a **new inode**, so it is
validated from scratch and runs normally:

```sh
cp target/release/gta2 gta2-unified/gta2.new
mv gta2-unified/gta2.new gta2-unified/gta2
```

`install.sh` does this for both binaries (the manager and the game).

### 17.3 Notes

* `setup-unified.sh` was never affected: it removes the whole
  `gta2-unified/` directory first, so the binaries always land on fresh
  inodes.
* The same failure killed `git` while it added the 6.8 MB game binary to
  the index (`git-*.ips` reports the same "Code Signature Invalid"), which
  is why `git add`/`git commit` appeared to hang and die with exit code
  137. Adding the binary through `git hash-object --stdin` +
  `git update-index --cacheinfo` avoids reading the file by path.
* The original GTA2 (`gta2.exe` under wine) is unaffected: it is not a
  signed Mach-O binary.

## 18. Slopes: the wall bit on a slope's high side **[implemented in gta2-manager-rs]**

### 18.1 The report

In `wil` the raised platform at cell (160,132) could not be entered: the
ped stopped at the top of the staircase.  The blocks there:

```
(160,132) L2 pavement (lid 83)
          L3 air
          L4 field, lid 87 FLAT          <- the walkable surface, z = 5
          L5 railings: left/top tile 88, right/bottom tile 88 WALL+FLAT
(160,131) L3 "slope is in the block above" (0xFC), bottom face WALL
          L4 half-slope (0x13, rising south), bottom face WALL
(160,130) L3 "above" (0xFC)
          L4 half-slope (0x0F, rising south)
```

The platform is reached from the north through two half-height slopes
(z = 4 -> 4.5 -> 5.0).

### 18.2 The engine's rule

`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130` decides a horizontal move.
For a *slope* the wall bit on the slope's own faces is not simply
honoured - the engine has a separate "step up" case (map_0x370.cpp, the
`path_direction::down_2` branch, mirrored in the other three directions):

```cpp
else if (pSlope->field_2_gradient_level == 0)
{
    pNext = GetEffectiveBlock_4DFE60(x, y + 1, z + 1);
    if (pNext && (pNext->field_4_top & block_face::wall))
    {
        break;                                  // blocked by the target
    }
    if (GetEffectiveBlock_4DFE60(x, y + 1, z + 1))
    {
        if (bReportStepUp) *pSlopeZDelta = 1;
        return false;                           // step up: allowed
    }
    ...
}
if (pBlock->field_6_bottom & block_face::wall)
{
    break;                                      // the slope's own face
}
```

So for a slope whose **gradient level is 0** - the top step, the one that
reaches the full height of its block - the move is decided by the block
*above the target* (which is where the ped ends up), and the wall bit on
the slope's high-side face is skipped.  For the lower steps of the same
slope the bit is still honoured.

GTA2 stores that wall bit on the high side of a slope to keep peds that
are *below* it out: the placeholder block under the slope (slope byte
0xFC, "the slope is in the block above") carries the same bit on the same
face.  In `wil` the top slope at (160,131) has it - and honouring it while
walking up turned the staircase into a dead end.

### 18.3 The rebuild

`GmpMap::wall_blocks_move_at_level` checked the wall bit of the face the
ped is leaving, like every other face.  The engine instead has a separate
"step up" case that *replaces* the normal check:

```cpp
else if (pSlope->field_2_gradient_level == 0)
{
    pNext = GetEffectiveBlock_4DFE60(x, y + 1, z + 1);
    if (pNext && (pNext->field_4_top & block_face::wall))
    {
        break;                                  // blocked by the target
    }
    if (GetEffectiveBlock_4DFE60(x, y + 1, z + 1))
    {
        if (bReportStepUp) *pSlopeZDelta = 1;
        return false;                           // step up: allowed
    }
    ...
}
```

Two conditions and one consequence:

* the cell the ped is leaving holds a **slope that rises in the direction
  of the move** and whose **gradient level is 0** - the top step, the one
  that reaches the full height of its block (`slope.higher == 1.0` in the
  rebuild's `SlopeGradient`);
* the target cell has a **level at `z + 1`** (the engine looks the block
  record up; the rebuild's `GmpMap::has_level` does the same, counting the
  "air" levels the engine also returns);
* the ped **lands on the level above**, so the faces at its current level
  - the slope's own high-side wall *and* the target's wall - are below its
  new position and cannot block it.  Only the faces of the level above
  are consulted.

The rebuild now implements this in `GmpMap::wall_blocks_move` /
`wall_blocks_crossing` / `is_step_up`: the crossed boundary is checked per
axis, and for a step up the checks at the ped's current level are skipped
while the checks at the level above remain.

### 18.4 The two map cases

**The platform at (160,132)** - reached from the north through two
half-height slopes.  The top slope (level 4, slope byte 0x13) carries a
wall bit on its south face; the field north of it does not.  The ped was
stopped at the top of the slope by that bit.

**The field at (166,119)** - reached from the south through two
half-height slopes (level 5, slope bytes 0x0F and 0x13, rising north).
Here it is the *target* that carries the wall: the level 5 field has a
wall on its south edge, so that peds below the platform cannot walk into
its side.  The ped climbing the slope was stopped by that bit.

Both are the same rule: a wall bit that belongs to the level *below* the
ped's destination must not block a step up onto the level above.

### 18.5 Result

The ped walks up the slopes onto the platform (z = 5) and onto the field
(z = 6), and the railings and the platform edges still keep it where it
belongs.  Tests: four unit tests in `src/map.rs` (step up, wall on the
target above, wall below the step up, lower step of a slope) and two
against the real `wil` map in `tests/renderer_smoke.rs`.

## 19. Tile animations (the `ANIM` chunk) **[implemented in gta2-manager-rs]**

### 19.1 The format

The GMP file has an `ANIM` chunk with a list of variable length records
(`gmp_tile_animation`, map_0x370.hpp:244):

```text
u16 base;         // the tile in the map that is remapped to the frames
u8  frame_rate;   // game frames each frame of the animation is shown for
u8  repeat;       // number of plays, 0 = forever
u8  anim_length;  // number of tiles in the animation
u8  unused;
u16 tiles[anim_length];
```

The engine walks the chunk with the record size `6 + 2 * anim_length`
bytes (`Map_0x370::AddTileAnimations_4E9160`).

The chunk is present in every shipped area:

| map   | ANIM bytes | animations |
|-------|-----------|------------|
| wil   | 242       | 11         |
| ste   | 206       | 14         |
| bil   | 1276      | 16         |

For example `wil` has the water (base 608, 11 frames, frame rate 2), a
four frame one (base 745), an eight frame one (base 152) and a number of
flickering signs (bases 731..733, 742, 743, 753, 755, 759).  All of them
have `repeat == 0`, i.e. they loop forever.  5089 cells of `wil` use one
of the animated tiles.

### 19.2 The engine's playback

`TileAnimManager.cpp`:

* `TileAnim::InitFromGmpAnim_5BC190` copies the record; the last frame
  index is `anim_length - 1`.
* `TileAnim::Start_5BC1D0` shows the first frame and arms the timer with
  `frame_rate`.
* `TileAnim::PoolUpdate_5BC1F0` decrements the timer on every game frame
  and advances the animation when it reaches zero; at the end of the
  animation it either loops or stops (`repeat` counts the plays down).
* `TileAnim::ApplyCurrentFrame_5BC150` **remaps** the base tile to the
  current frame's tile:

  ```cpp
  gGtx_0x106C_703DD4->SetTileRemap_5AA930(field_10_base, field_C_ptr->field_6_tiles[field_8_current_frame]);
  ```

  `gtx_0x106C::SetTileRemap_5AA930` writes into the global tile mapping
  table (`field_0_tile_mapping`, the identity for tiles 0..991), so
  *every* use of the base tile in the map shows the same frame - that is
  how the water animates everywhere at once.

The manager is updated from `Game::UpdateGame_4B9410`, i.e. once per
30 Hz logic tick - the same tick the ped's jump animation runs on.

### 19.3 The rebuild

* `src/map.rs`: `parse_tile_animations` reads the `ANIM` chunk into
  `GmpMap::tile_animations: Vec<TileAnimation>`.
* `src/tile_anim.rs` (new): `TileAnimations` holds the playback state and
  the `remap()` lookup, mirroring `TileAnim`.
* `src/renderer.rs`: `MapRenderer::set_tile_animations` starts them with
  the map; the 30 Hz tick of `update_player` advances them; every tile
  lookup (the four side faces, the lid and the triangular faces) goes
  through the remap.
* `src/bin/gta2.rs`: `load_map` hands the map's animations to the
  renderer.

### 19.4 Result

The water, the flickering signs and the other animated tiles now animate
in the rebuild, at the engine's speed (the frame rate counts 30 Hz logic
ticks).  Tests: four unit tests for the playback in `src/tile_anim.rs`, a
mesh level test in `src/renderer.rs` (the drawn tile changes) and one
against the real `wil` map in `tests/renderer_smoke.rs`.

## 20. Mouse steering (rebuild extension) **[implemented in gta2-manager-rs]**

### 20.1 What it does

The player's sprite turns towards the mouse pointer, so the ped can be
steered like in a third person game: the movement keys still move the ped
along its facing, and the facing follows the pointer.

The original GTA2 has no mouse steering - it is a keyboard game with the
tank controls (`Player::HandleControls_5668D0` reads the turn keys).  This
is a rebuild extension, like the rest of the control scheme.

### 20.2 Unprojecting the pointer

The pointer is reported by egui in window coordinates, and the map is
drawn into a `CentralPanel`, so the panel's rectangle (which the renderer
remembers from the last frame) is the frame of reference.  The inverse of
the engine's projection (`MapRenderer::ProjectVert_46BC70`,

```cpp
pVert->z = 1 / (cam_z + 8 - z);
pVert->x = (x - cam_x) * screen_scale.x * pVert->z + center_x;
```

) turns the pointer back into a world position on the ground plane at the
player's height:

```rust
let scale = self.screen_scale(screen.width()) * (cam_height - player.z).recip();
let wx = (pointer.x - center.x) / scale + self.camera.center_x;
let wy = (pointer.y - center.y) / scale + self.camera.center_y;
```

The engine's `Ang16` counts four units per degree and its direction is
`(sin, cos)` of the angle, so the facing is `atan2(dx, dy)` in degrees
(see §24 for the full convention).

### 20.3 The turn

The wanted turn speed is the angle that is still missing times a gain,
limited by the engine's maximum turn rate (`kMaxTurnSpeed_6FE700` = 48
`Ang16` per tick = 363.6 degrees/s), with a small dead zone so a
jittery mouse does not make the sprite twitch.  The engine's turn
*acceleration* ramp (`field_A_turn_accel`) is only used for the turn keys:
a ramped speed fights the proportional one around the target and makes
the sprite oscillate.

While the pointer is over the window the mouse steers and the turn keys
are ignored; without a pointer (the mouse outside the window) the keys
turn the ped as before.

### 20.4 Result

The ped walks where the pointer points: `W` walks along the facing, the
jump carries the ped along the facing as well, and the sprite turns
smoothly into the direction of the pointer.  Tests: the unprojection for
all four directions and the turn convergence in `src/renderer.rs`, and
the whole chain (a real egui pointer event -> the aim -> the ped's
angle) in `src/bin/gta2.rs`.

## 21. Map objects (the `MOBJ` chunk) **[implemented in gta2-manager-rs]**

### 21.1 The format

The GMP file has an `MOBJ` chunk with six byte records
(`gmp_map_object`, map_0x370.hpp):

```text
u16 x;           // the position, 1.8.7 fixed point
u16 y;
u8  rotation;    // Ang8: 0..255 maps the circle onto 0..360 degrees
u8  object_type; // the index into the style file's object info
```

The position is the map's 1.8.7 fixed point format: the upper nine bits
are the block (with a sign) and the lower seven bits the position inside
it.  The engine reads it with `Fix16::ctor_462ED0`, which shifts the
value left by seven and treats it as a `Fix16` (a 2.14 fixed point
number), so the stored value is the position in 1/128 of a tile - the
same format the `LGHT` chunk uses.

The object type indexes the style file's object info: the `OBJI` section
of the `.sty` file lists, for every object type, how many sprites the
object uses.  The engine's
`ObjectDefinitions::CreateMapObjectDefinitions_533300` walks that list
and gives every type a slice of the map object sprites
(`sprite_types_enum::map_obj_5`), so an object's first sprite is the sum
of the sprite counts of all the entries before it.

The shipped maps use very few objects:

| map            | objects | type | what          |
|----------------|---------|------|---------------|
| ste            | 10      | 3    | traffic cones |
| mike1e/h/m     | 8 each  | 21   | roadblocks    |
| wil, bil       | 0       |      |               |

(`objects::cone_3` and `objects::roadblock_21` in the engine's
`objects` enum.)

### 21.2 The engine's behaviour

`Map_0x370::SpawnMapObjects_4DFB90` creates a physics object for every
record:

```cpp
Fix16 x_pos = Fix16::ctor_462ED0(pMapObjects->field_0_x);
Fix16 y_pos = Fix16::ctor_462ED0(pMapObjects->field_2_y);
Ang16 rotation = pMapObjects->field_4_rotation.convert_to_ang16();
rotation.Normalize();
gObject_5C_6F8F84->NewPhysicsObj_5299B0(pMapObjects->field_5_object_type,
                                         x_pos, y_pos,
                                         Map_0x370::FindGroundZForCoord_4E5B60(x_pos, y_pos),
                                         rotation);
```

So the object sits on the ground at its position (the height comes from
the highest block of the column) and is drawn as a flat sprite, rotated
by its angle - exactly like the ped.

### 21.3 The rebuild

* `src/map.rs`: `parse_map_objects` reads the `MOBJ` chunk into
  `GmpMap::map_objects` (`MapObject` with the world position, the
  rotation in degrees and the object type).
* `src/sty.rs`: `map_object_info` reads the `OBJI` section and
  `map_object_sprite` returns the global sprite index of an object type.
* `src/renderer.rs`: `set_map_objects` decodes the sprites,
  `render_map_objects` draws them in the block layer they belong to
  (`sprite_layer`), on the ground (`ground_z`, the engine's
  `FindGroundZForCoord`), rotated by the object's angle.  The flat
  sprite drawing was factored out of the player into `draw_flat_sprite`
  and is now shared.

### 21.4 Result

The traffic cones of `ste` and the roadblocks of the `mike1` bonus stages
are now in the world.  Tests: the `OBJI` sprite ranges in `src/sty.rs`,
and the records, the ground height and the drawn size of the cones
against the real `ste` map in `tests/renderer_smoke.rs`.

## 22. Falling **[implemented in gta2-manager-rs]**

### 22.1 When the ped falls

`Char::state_0_54DDF0` (the walking state) looks at the block under the
ped and 3/16 of a tile ahead of it:

```cpp
    if (block_type == 0 && (field_58_flags & 1) == 0)   // no ground under the ped
    {
        ... the position 3/16 of a tile ahead ...
        if (gCharB4_Saved_Zpos_6FD7FC.GetFracValue() == kFP16Zero_6FD9E4)
            block_type = GetBlockTypeAtCoord_420420(ahead, Saved_Zpos.ToInt() - 1);
        else
            block_type = GetBlockTypeAtCoord_420420(ahead, Saved_Zpos.ToInt());
        if (block_type == AIR)
        {
            if (field_10_char_state != Char_B4_state::Jumping_15)
            {
            start_falling:
                field_6C_animation_state = Char_Anim_state::Normal_Fall_11;
                field_68_animation_frame = 0;
                ...
                field_90_fall_speed = field_38_velocity;
                field_94_fall_z_speed = kFP16Zero_6FD9E4;
                Char::state_8_5520A0();
                return;
            }
            // A jumping ped only starts falling once the jump is over
            if (this->field_68_animation_frame == 7 || this->field_7C_pPed->field_21C_bf.bAttacking)
            {
                this->field_10_char_state = 1;
                field_7C_pPed->ClearAttacking_403A40();
                goto start_falling;
            }
        }
    }
```

So:

* the ped falls when it is **over a hole** (no ground under it) and there
  is none just ahead;
* a **jumping** ped only starts falling once the jump is over - the jump
  itself is a leap over gaps, so the ped flies over them and only falls
  if the other side is not reached;
* the level that is looked at is the one below the ped when its height is
  integral, otherwise the one it is in (a ped on a slope).

The rebuild implements the same rule with `GmpMap::has_ground_at`.  One
difference: a block whose slope lives in the block above (the slope byte
0xFC) counts as ground, because it carries the floor the slope starts
from and that floor is drawn.

### 22.2 The fall

`Char::state_8_5520A0`, the `ped_state_2::falling_19` case, runs on
every logic tick:

```cpp
    ground_z = gMap->FindGroundZBelowCoord_4E4D40(Saved_Xpos, Saved_Ypos, Saved_Zpos);
    if (Saved_Zpos < ground_z || Saved_Zpos >= ground_z + kFP16Eighth_6FDB04)
    {
        // drift forward with the walking speed, then:
        if (field_94_fall_z_speed < kFpPoint1_6FD824) field_94_fall_z_speed += kFpPoint01_6FD9A0;
        field_80_sprite_ptr->field_1C_zpos -= field_94_fall_z_speed;
        if (field_90_fall_speed > kFP16One_6FD9E8) field_90_fall_speed -= kFpPoint2_6FD82C;
    }
    else
    {
        field_80_sprite_ptr->field_1C_zpos = ground_z;   // landed
        ...
    }
```

* the vertical speed starts at zero and grows by `kFpPoint01_6FD9A0`
  (1/100 of a tile) per tick, up to `kFpPoint1_6FD824` (a tenth);
* the ped keeps drifting forward with the speed it was walking with
  (`field_90_fall_speed` = the walking velocity, 4/64 of a tile per tick);
* the ped lands when it is within `kFP16Eighth_6FDB04` (an eighth) above
  the ground below it (`FindGroundZBelowCoord_4E4D40`: the top of the
  highest non-air block at or below the ped).

### 22.3 The animation

`Char_Anim_state::Normal_Fall_11` has a frame delay of 1 (every frame is
shown for two ticks) and runs from frame 0 to 16, showing the sprite
`baseId + 81 + frame` - the local ped sprites **239..255**.  Frames 10 to
13 make the ped take damage and frames 14 to 16 are the "lethal fall"
art; the rebuild leaves the damage out for now.

### 22.4 The rebuild

* `src/map.rs`: `has_ground_at` (the ground test) and `ground_z_below`
  (the engine's `FindGroundZBelowCoord_4E4D40`).
* `src/renderer.rs`: `PlayerAnim::Falling` with its own frames, the
  `FallState` (the two speeds), `fall_step` (the physics, on the 30 Hz
  logic tick) and `falls_ahead` (the trigger).  The feet height now
  follows the ground only when the drop is within a step - a bigger drop
  is the fall's job, and a jump flies over the gap below it.
* `src/bin/gta2.rs`: the fall frames (the local ped sprites 239..255) are
  decoded with the player's remap.

Tests: the fall trigger, the physics, the landing and the animation
frames in `src/renderer.rs`, and the jump that reaches the other side
(and the one that does not).

## 23. The walk animation **[implemented in gta2-manager-rs]**

### 23.1 The engine's animations

`Char::CheckCollisionsAndUpdateAnim_54DD70` picks the animation from the
velocity, every tick:

```cpp
    if (field_38_velocity != kZeroVelocity_6FD7C0)
        this->field_6C_animation_state = field_38_velocity > k_CollisionRepulsionSpeed_6FD7BC;
    else
        this->field_6C_animation_state = Char_Anim_state::Standing_2;
```

`k_CollisionRepulsionSpeed_6FD7BC` is 1/32 of a tile per tick, so the ped
**runs** above that speed and **walks** below it, and **stands** when it is
still.  (The player reaches 4/64 of a tile per tick, so it runs at full
speed and only walks while the speed ramps up.)

The animation cases in `Char::UpdateAnimState_546360` give the sprites
and the frame timing (`field_70_frame_timer` is bumped at the top of the
function, so a frame is shown for `delay + 1` ticks):

| state | sprite | frames shown | ticks per frame |
|---|---|---|---|
| `Standing_2` | `baseId + 53 + frame` | 4 (211..=214) | 9 |
| `Walking_0`  | `baseId + weapon_ofs + frame` | 6 (158..=163) | 3 |
| `Running_1`  | `baseId + weapon_ofs + frame + 8` | 6 (166..=171) | 2 |

`weapon_ofs` is 37 when the ped has a weapon selected and 0 otherwise, so
the sets without a weapon are the local ped sprites 158..=165 (walking)
and 166..=173 (running).  The engine's counters run to 8 frames, but the
no-weapon path clamps them to six - the weapon-carrying variants use all
eight.

**Careful**: the walking and running cases have a second sprite set for
`field_10_char_state == 0` (`baseId + 143 + frame` and
`baseId + 135 + frame`, the local ped sprites 301..=306 and 293..=298).
That is the state of a ped aiming a weapon - those sprites are *not* the
walk cycle, and using them makes the ped look like it is fighting.

### 23.2 The rebuild

* `src/renderer.rs`: `PlayerAnim::Standing`/`Walking`/`Running` with the
  frame counter and timer, the state selection from the velocity and the
  three frame delays.
* `src/bin/gta2.rs`: the four standing, six walking and six running frames
  are decoded with the player's remap.

Tests: the state selection (walk while the speed ramps up, run at full
speed), the frame timing of the walk and the idle animations, and an end
to end test against the real `wil` map that the drawn sprite changes
while the ped walks.

## 24. The angle convention and the ped's facing **[implemented in gta2-manager-rs]**

The rebuild used the wrong angle convention, so the ped walked on the spot
but faced the wrong way - its sprite showed it moonwalking.

### 24.1 The engine's `Ang16`

`Ang16` counts four units per degree.  `Ang16::PolarToCartesian_451730`
turns an angle into the direction `(sin, cos)` and the engine uses exactly
that for the movement:

* `char.cpp`: `nx = x + sine(rotation) * velocity` (and the same for `ny`)
* `CarPhysics.cpp`: `field_40_linvel_1.SetFromPolar_41E210(len, sprite_rotation)`

`ReturnAngleFromRoadDirection_4F7940` maps the road arrow directions onto
angles:

| road direction | angle |
|---|---|
| up (north) | 180 |
| right (east) | 90 |
| down (south) | 0 |
| left (west) | 270 |

A car spawned on an "up" arrow (angle 180) therefore drives to
`(sin 180, cos 180) = (0, -1)`, i.e. towards -y.  With the world's x axis
pointing east and its y axis pointing south (the map's row index grows
downwards), **-y is north (up the screen) and +x is east**.

So the engine's angle is:

| angle | direction | screen |
|---|---|---|
| 0 | south (+y) | down |
| 90 | east (+x) | right |
| 180 | north (-y) | up |
| 270 | west (-x) | left |

The angle grows counter-clockwise on the screen.  (`Ang16::GetAngleFace_4F78F0`
labels the faces "North" for angle 0 and "South" for 180 - the labels in the
decompilation are the wrong way round; the road direction mapping above is
the authority.)

The turn keys confirm the handedness: `Player::DoPedControlInputs_566C80`
adds to `field_8_turn_speed` for the *left* key and subtracts for the right
one, and `char.cpp` does `field_40_rotation += GetTurnSpeed()`, so left
turns the angle up - counter-clockwise.

### 24.2 The sprite art points "down"

`SpriteShape::UpdateRotatedBoundingBox_5A3550` rotates the sprite's
corners with `Fix16_Point::RotateByAngle_40F6B0` (`x' = x cos + y sin`,
`y' = -x sin + y cos`).  The first corner is the sprite's *top* left one and
carries the texture's `(0, 0)`, so the image's row 0 ends up on the side
`(-sin, -cos)` and the image's **last** row on the side `(sin, cos)` - the
side the entity moves towards.

The GTA2 ped art is drawn with the ped's front at the **bottom** of the
image: the trailing foot at the top, then the hair (a wide dark blob), then
the face and the hands (skin tones) at the bottom.  The same is true for
the cars: the style file's `CARI` chunk gives the front and rear wheel
offsets relative to the sprite's centre, and for the first car they are
`front_wheel_offset = 20`, `rear_wheel_offset = -14` - the front axle is in
the sprite's **positive** y, which is the image's bottom and the direction
the car drives.

### 24.3 The bug and the fix

The rebuild used "0 = north, growing towards west" for the player's angle
and moved the ped along `(-sin, -cos)`.  That is the *mirror* of the
engine's convention, and it put the sprite's bottom edge (the ped's front)
behind the movement: the ped walked backwards.

The fix is to use the engine's convention everywhere:

* `src/renderer.rs`: the movement is `v * (sin, cos)` of the angle, the
  look ahead (`falls_ahead`) and the fall drift use the same direction, and
  `aim_angle` returns `atan2(dx, dy)` (`engine_angle`).
* The spawn rotation from the `PLAYER_PED` script is an `Ang16` (4 units
  per degree) and is now used as it is - it was previously mirrored too, so
  the ped also spawned facing the wrong way.
* The map objects' `Ang8` rotation is the same convention.

Tests: `the_ped_sprite_faces_the_way_it_walks` walks the ped in eight
directions and compares the direction of the drawn sprite's bottom edge
with the direction it actually moved; the mouse aim tests use the new
convention.

## 25. Strafing with the left and right buttons **[rebuild extension]**

The original game turns the ped with the left and right buttons
(`Player::DoPedControlInputs_566C80` adds to `field_8_turn_speed` for the
left key and subtracts for the right one, and `char.cpp` does
`field_40_rotation += GetTurnSpeed()`).

In the rebuild the mouse steers the ped (§20), so the two buttons are
free: they now step the ped sideways, 90° to the side of its facing -
the twin-stick arrangement.  The ped keeps facing the mouse while it
sidesteps.

### 25.1 A step, and holding it keeps stepping

The left and right buttons make the ped step to the side of its facing:

* A **press** always covers a full step - a quarter of a tile, about the
  width of the ped - even when the button is released right away.  The
  rebuild reads the key state per frame and remembers the last one, so
  the step starts on the rising edge and the key repeat cannot start a
  second one.
* **Holding** the button keeps the ped side-stepping.
* **Forward or backward together with a strafe** gives the diagonal
  movement of a third person game: the held directions are added and
  normalised, so all eight directions move at the same speed - like the
  original game's eight-way movement.

A side-step is slower than a walk: it uses the engine's *walking* speed
(`k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick, the
threshold between `Char_Anim_state::Walking_0` and
`Char_Anim_state::Running_1`), so the ped plays its normal walk
animation while it sidesteps.  With forward or backward held it runs at
the engine's top speed, like the original.  The original game has no
strafing animation.

### 25.2 The implementation

* `src/renderer.rs`: `PlayerInput::strafe_left` / `strafe_right` replace
  `turn_left` / `turn_right`.  The facing is only changed by the mouse
  aim now; the engine's turn acceleration (`field_A_turn_accel`) is no
  longer used.
* The walking direction is the sum of the held directions - forward and
  backward along the facing, the strafe 90° to the side of it - and is
  normalised.
* `Player::step` holds the direction and the remaining distance of the
  step; the step keeps the ped moving even when the button was released
  before it was used up.
* The step's direction is the facing plus 90° (left) or minus 90°
  (right) - the `Ang16` grows counter-clockwise.
* The jump, the fall and the look ahead for the ledge follow the
  walking direction instead of the facing, because the ped can now move
  sideways.
* `src/controls.rs`: the binding table's "Turn Left"/"Turn Right" are
  called "Strafe Left"/"Strafe Right" (the original names are kept in a
  comment).

### 25.3 A quick tap must not be lost

The movement keys are read from egui's `keys_down`, the list of the keys
that are held down at the end of the frame.  A quick tap can be pressed
*and* released between two frames, and then the key is not in the list
any more - the ped would not move at all.  The original game polls the
keyboard, so such a tap still moves it.  The rebuild therefore also
looks at the key press events of the frame (`src/bin/gta2.rs`:
`dik_down`).

Tests: the left and right buttons make exactly one step to the side (in
three different facings) and do not turn the ped, holding the button
keeps the ped side-stepping, forward plus a strafe moves diagonally at
the same speed as walking straight, every press makes another step, and
the mouse still turns the ped.

## 26. Punching (no weapon) **[implemented in gta2-manager-rs]**

Without a weapon the attack button makes the ped punch.

### 26.1 The engine

`Player::UpdatePlayerInput` reads the attack bit (`input_bit::Attack`,
left control by default) into `field_7C_now_attack_pressed` and
`field_8D_attack_changed` (the changed flag).  `Player::HandleControls_5668D0`
then sets the ped's attacking flag:

```cpp
if (field_7C_now_attack_pressed != 1 || field_28_wasted_or_busted)
    pPed->ClearAttacking_403A40();
else
{
    if (!field_8D_attack_changed)
    {
        if (field_788_curr_weapon_idx == -1)
            pPed->SetAttacking_4A5010();     // no weapon: punch
        ...
    }
    else
    {
        pPed->SetAttacking_4A5010();
    }
}
```

So the ped attacks for as long as the button is held, and without a
weapon selected (`field_788_curr_weapon_idx == -1`) the attack is a
punch.

`Char::CheckCollisionsAndUpdateAnim_54DD70` turns that into the
animation:

```cpp
if (field_7C_pPed->GetAttacking_433CA0() && field_7C_pPed->field_21C_bf.bNoWeapon)
{
    if (this->field_6C_animation_state != Char_Anim_state::Punching_4)
    {
        this->field_6C_animation_state = Char_Anim_state::Punching_4;
        this->field_68_animation_frame = 0;
    }
    else
    {
        field_7C_pPed->HandleClosePedInteraction_45CAA0();
    }
}
else if (this->field_6C_animation_state != Char_Anim_state::Punching_4 || this->field_68_animation_frame == 6)
{
    ... back to walking / running / standing ...
}
```

The punch therefore **plays out even when the button is released**: the
engine only leaves `Punching_4` when the frame reaches 6.

The animation itself (`Char::UpdateAnimState_546360`,
`case Char_Anim_state::Punching_4`) has two sprite sets:

| the ped | sprite | local ped sprites |
|---|---|---|
| stands still | `baseId + 115 + frame` | 273..=280 |
| is moving | `baseId + 123 + frame` | 281..=288 |

Eight frames, and the frame counter advances when the frame timer passes
the delay of 2 ticks, so a frame is shown for three ticks.

### 26.2 The rebuild

* `src/renderer.rs`: `PlayerAnim::Punching_4` with the frame counter and
  the two sprite sets, the state machine of
  `Char::CheckCollisionsAndUpdateAnim_54DD70` (the punch starts on the
  attack, plays out to the frame 6 and then the ped stands or walks
  again) and `PlayerInput::attack`.
* `src/bin/gta2.rs`: the 16 punch frames are decoded with the player's
  remap, and the attack button (`[control] "4"`, left control by
  default) is read.

The punch only happens on the ground: the engine skips the whole
animation block while the ped jumps (`Char_B4_state::Jumping_15`).

**Not implemented yet**: the hit itself.
`Ped::HandleClosePedInteraction_45CAA0` looks for the nearest ped in
front of the pusher and hits it from the animation frame 3 onwards (10
damage to the player, 20 to a pedestrian, and the victim reacts).  The
rebuild has no pedestrians yet, so there is nothing to hit.

### 26.3 A quirk of egui: the modifier keys

The attack button is left control by default, and egui does not report
the modifier keys as key presses - their state is part of the event's
modifiers instead (`src/controls.rs` says the same about capturing
them).  The game therefore reads left control, left shift and left alt
from the modifiers (`dik_down` in `src/bin/gta2.rs`).

## 27. The level script and the level's objects **[implemented in gta2-manager-rs]**

### 27.1 What we had

The rebuild read two commands of the level script (`.scr`) by hand: the
ambient light (`SET_AMBIENT`, opcode 226) and the player's spawn
(`PLAYER_PED`, opcode 5).  Everything else - the objects the level places,
the map zones, the missions - was missing.

### 27.2 The script file

`ScriptManager::Load_512330` reads:

```text
u16 base_pointers[6000];   // the offsets of the commands in the script data
u8  script_data[65536];
u16 string_table_size;
u8  strings[5118];
```

Every command starts with the eight byte header of `SCR_CMD_HEADER`
(`s16 cmd_this, u16 type, s16 cmd_next, s16 return_value`); the payload
behind it depends on the opcode.  The opcodes are the `SCRCMD` enum of
`ScriptManager.hpp` (418 of them).

The declarations of a level (the objects, the cars, the characters, the
missions) sit at the base pointers, so walking those pointers finds them
all - the engine does the same when it runs the level start.  The mission
logic hangs off the declarations and is reached by following the `next`
links.

`src/scr.rs` is the reader: it walks the base pointers and decodes the
commands the rebuild needs.

### 27.3 The objects of a level

The opcodes `SCRCMD_OBJ_DECSET_3D` (16) and its `INT`/`STR` variants place
the objects of a level.  Their payload is `SCR_OBJ_DATA`:

```text
+0x00 s16 cmd_this
+0x02 u16 type
+0x04 s16 cmd_next
+0x06 s16 return_value
+0x08 Object* (filled in at runtime)
+0x0C Fix16 x, +0x10 Fix16 y, +0x14 Fix16 z   (255.0 = snap to the ground)
+0x18 u16 object model
+0x1A u16 rotation in degrees
+0x1C u8  shop type
```

`ScriptThread::SCRCMD_OBJ_DECSET_5038D0` turns every one of them into a
physics object.  The `wil` script places 273 objects: the phones, the
bollards, the powerups (`health_powerup_230`, `armor_powerup_231`, the
get-out-of-jail, the invulnerability and the invisibility pickups), the
weapon pickups (`pistol_weapon_200` ... `flamethrower_weapon_208`) and
the 49 secret tokens (`secret_token_266`).

The map objects (the `MOBJ` chunk of the map file) are a different
thing: the map editor places them in the map, and only `ste` has any.

### 27.4 The code objects

The map objects are listed in the style file's `OBJI` section, but the
code objects - the pickups, the phones, the bullets - are hard coded in
the game.  The engine keeps them in `gCodeObjectTemplates_6F9038`
(`Source/ObjectDefinitions.cpp`) and builds the definitions from it in
`ObjectDefinitions::CreateCodeObjectDefinitions_533B30`:

```cpp
u16 sprite_base = 0;
for (each template) {
    AllocDefinitionWithSprite_5332D0(model, sprite_types_enum::code_obj1_4,
                                     sprite_base, template.num_sprites);
    sprite_base += template.num_sprites;
    ...
}
```

So the sprites of the code objects follow each other in the style file's
code object range, and the sprite index of a model is the sum of the
sprite counts of the templates before it.

`src/objects.rs` holds the table (126 templates); it is generated from
the engine's source with `tools/gen_objects.py`, so it cannot drift
away from the original game.

### 27.5 The rebuild

* `src/scr.rs`: the script reader (`ScrFile`), the command header and the
  object placement (`SCR_OBJ_DATA`).
* `src/objects.rs`: the code object templates and the lookup of a model's
  sprite range.
* `src/renderer.rs`: `set_script_objects` places the objects (a height of
  255.0 snaps to the ground) and draws them like the map objects.
* `src/bin/gta2.rs`: the level's script is read and its objects placed.

Tests: the script of `wil` and `ste` places the objects the engine's
script places, the objects sit on the map, the renderer places them, and
the blue phone next to the spawn is where the script puts it.

## 28. Health, armour and money with a San Andreas style HUD **[rebuild extension]**

### 28.1 The state

The rebuild now keeps the player's health, armour and money:

* **Health** (0..=100) - the engine's `Ped::field_216_health` ✓.
  `Ped::TakeDamage` takes it away and the ped dies at zero ✓.
* **Armour** (0..=100) - in the original the armour is a *power-up* with a
  timer (`Player::CollectPowerUp_564D60`: `power_up_indices::Armor_3` sets
  a timer of 10).  The rebuild makes it a pool that absorbs the damage
  before the health does, like in GTA San Andreas.
* **Money** - the engine's score (`Player::AddScore_41DC40`); the rebuild
  never lets it go below zero.

The health and the armour pickups of the level now work:
`Ped::HandlePickupCollision_45DE80` gives the player the pickup's effect
and frees the object, and the rebuild does the same for the health
(`health_powerup_230`) and the armour (`armor_powerup_231`) ✓.

### 28.2 The clock

The clock of the day counts the in-game minutes and one real second is
one in-game minute, so a full day takes 24 minutes - like in GTA San
Andreas.  It starts at midnight ✓.

### 28.3 The HUD

The heads-up display sits on the right side of the screen, in the
arrangement of GTA San Andreas, but with the original game's font:

* the clock of the day (`00:00`, 24 hours),
* the armour as a bar - hidden while the armour is empty,
* the health as a bar (green, red below 30),
* the money in dollars.

This is a deliberate deviation from the original game, which shows the
armour and the health as small icons at the top left and the score as a
number in the top right.

---

## 29. Weapon pickup animation — `gta2.exe`, current REA/Ghidra session (2026-11-14)

Session opened fresh through REA for this question: `open_binary` on
`/target/gta2.exe` (v11.44 Vike patch, SHA-256 `dd5381c7297bc13151bed8d129fa04a267114f92707c096772ebdd5a6cdca5a2`)
admitted by the Ghidra provider (ghidra 12.1.4, x86 PE32), image base
reported `0x3f0000`, 4906 procedures / 1544 strings inventoried.

### 29.1 The pickup/effect cluster

The only function in the `0x45de10` region that resolves cleanly:

* `FUN_0045de10` @ `0x45de10` — body `0x45de10`–`0x45de9f`, 144 bytes, 9
  basic blocks, 52 assembly instructions. Signature from Ghidra:
  `void FUN_0045de10(uint param_1, uint param_2)` with `in_ECX` as the
  (unnamed) `this`.
* Callees: `FUN_0045da80` @ `0x45da80` (59-byte body, writes
  `[ecx+0x110] = (byte)[ecx+0x11c + idx] >= 0x50`), `FUN_0045dc70` @ `0x45dc70`
  (leaf: `[ecx + idx*324] -> RET`).
* Callers (resolved incoming call refs): `0x426fa0`, `0x427290`, `0x434ff0`,
  `0x43d1c0`.
* Ghidra pseudocode (verbatim):

```
void FUN_0045de10(uint param_1,uint param_2)
{
  char *pcVar1; char cVar2; char cVar3; byte bVar4; int iVar5; char cVar6;
  int in_ECX; char *pcVar7;
  cVar3 = (char)param_2;
  FUN_0045da80(param_1,(short)*(char *)(in_ECX + 0x139) * (short)(char)param_2);
  param_2 = param_2 & 0xffffff00;
  pcVar7 = (char *)(in_ECX + 0x122);
  do {
    iVar5 = FUN_0045dc70(param_2);
    if (*(char *)(in_ECX + 1) != *(char *)(iVar5 + 1)) { ... }
    bVar4 = (char)param_2 + 1; pcVar7 = pcVar7 + 1;
    param_2 = CONCAT31(param_2._1_3_,bVar4);
  } while (bVar4 < 10);
}
```

* Assembly (verbatim): `PUSH ECX ... MOV AL, byte ptr [ESI + 0x139] ;
  IMUL BL ; PUSH EAX ; PUSH EBP ; CALL 0x0045da80 ; ... CALL 0x0045dc70 ;
  ... loop while bVar4 < 0xa`.

### 29.2 Negative results in this session (important)

* `Char::UpdateAnimState_546360` (notes) → Ghidra: **no procedure contains
  0x546360** (`resolve_containing_procedure` → `not_in_procedure`).
* `Char::CheckCollisionsAndUpdateAnim_54DD70` (notes) → Ghidra: **no procedure**
  at `0x54dd70`.
* `Player::CollectPowerUp_564D60` (notes) → Ghidra: **no procedure** at
  `0x564d60`.
* `Player::AddScore_41DC40` (notes) → resolves: `FUN_0041dc40` @ `0x41dc40`, body
  `0x41dc40`–`0x41dc62` (35 bytes).

So the fresh session's auto-analysis produced stripped names only; the
`Class::Method_XXXXXXXX` names in the notes come from the user's own Ghidra
annotations / an earlier session, and the PDB (`gta2.pdb`, GUID
`571a0954-acb2-4e44-ba43-1f8b45a06db7`, age 0x2c, load state **unknown**) did not
supply types.

### 29.3 Open question for the weapon-pickup animation

* Not yet located: a dedicated weapon-pickup animation entry point. The
  candidates are the callers of `FUN_0045de10` (esp. `FUN_00434ff0`, which calls
  `FUN_0045de10(FUN_004219d0(k), k)` with k in {1,5}) and the ped animation
  state machine named in the notes.

Next probes: `procedure_callers` on `FUN_00434ff0` / `FUN_0045de10`,
`procedure_callees` on the callers, then decompile the ped tick
(`Char::state_0_54DDF0` → `FUN_0054ddf0`) and the animation state machine.

---

## 30. Open questions / next steps (appended 2026-11-14)

* Not yet located: a dedicated weapon-pickup animation entry point. The
  candidates are the callers of `FUN_0045de10` (esp. `FUN_00434ff0`, which calls
  `FUN_0045de10(FUN_004219d0(k), k)` with k in {1,5}) and the ped animation
  state machine named in the notes.

Next probes: `procedure_callers` on `FUN_00434ff0` / `FUN_0045de10`,
`procedure_clees` on the callers, then decompile the ped tick
(`Char::state_0_54DDF0` → `FUN_0054ddf0`) and the animation state machine.

---

## 31. The weapon manager **[implemented in gta2-manager-rs]**

### 31.1 The weapon types

The `weapon_type` enum of `enums.hpp` has 24 entries, and the rebuild keeps
them (`src/weapons.rs`):

| # | name | # | name |
|---|------|---|------|
| 0 | `pistol` | 12 | `weapon_12` |
| 1 | `smg` | 13 | `weapon_13` |
| 2 | `rocket` | 14 | `weapon_14` |
| 3 | `shocker` | 15 | `car_bomb` |
| 4 | `molotov` | 16 | `oil_stain` |
| 5 | `grenade` | 17 | `car_mines` |
| 6 | `shotgun` | 18 | `car_smg` |
| 7 | `electro_batton` | 19 | `tank_main_gun` |
| 8 | `flamethrower` | 20 | `fire_truck_gun` |
| 9 | `silence_smg` | 21 | `fire_truck_flamethrower` |
| 10 | `dual_pistol` | 22 | `army_gun_jeep` |
| 11 | `weapon_11` | 23 | `weapon_0x17` |

The weapons from `car_bomb` (15) on are the weapons of the vehicles
(`WeaponManager::is_car_weapon_433820`: `kind >= 15`); the ped carries the
first fifteen.

### 31.2 The ammo

`Weapon::field_0_ammo` counts **rounds**, but ten rounds make a *clip*:

* `Weapon::set_ammo_clips_5DCE20(clips)` → `ammo = clips * 10`.
* `Weapon::add_ammo_capped_5DCE40(to_add)` → adds `to_add * 10` rounds, but
  never more than `max_ammo_capacity_5FF75C[type] * 10`.  It returns
  **false** when the weapon is already full (or has infinite ammo) - then
  the engine does not collect the pickup.
* `max_ammo_capacity_5FF75C[28]` → 99 clips for everything, but 1 for the
  car bomb.
* `default_ammo_5FF778[40]` → the amount a pickup gives when it does not
  name one (pistol 10, smg 10, rocket 5, shocker 20, molotov 5, grenade 5,
  shotgun 10, electro baton 20, flamethrower 20, silenced smg 10, dual
  pistol 10).
* `Weapon::get_ammo_4A4FB0()` → `(ammo + 9) / 10`, the number of **clips**
  the HUD shows; 255 means infinite ammo (`is_infinite_ammo_4A4FA0`:
  `ammo == 0xFFFF`).
* `Weapon::decrement_ammo_4CCA30()` → one clip (10 rounds) away - every
  shot costs a clip.

### 31.3 The pickup

`Ped::HandlePickupCollision_45DE80` handles the pickups of the player:

* the models **200 to 227** are the weapon pickups; the weapon is
  `model - 200` and the ammo is the pickup's parameter;
* the models 228 to 244 are the power-ups (`CollectPowerUp_564D60`), the
  model 266 is the secret token.

The parameter of a pickup is the byte at `+0x1C` of the script command:
`ScriptThread::SCRCMD_OBJ_DECSET_5038D0` stores it in
`Object::field_26` (`ObjectDefinitions.hpp`: *"static pickup (weapons,
health, ...): field_26 is the item parameter, not a ped ref"*).

`Ped::AddWeaponWithAmmo_45DD30(kind, ammo)`:

* the parameter **100** means "the default amount of this weapon"
  (`WeaponManager::get_defalt_ammo_5E3E80`);
* the car weapons need a car, the ped weapons go to
  `Player::AddWeaponWithAmmo_564960`.

`Player::AddWeaponWithAmmo_564960` adds the ammo to the weapon of that type
(`Player::field_718_weapons`) and - **only when the player had no ammo at
all** - puts the weapon into the hands (`field_788_curr_weapon_idx`).  So
the first weapon of the game is picked up automatically, the next ones are
not.

The player starts unarmed and without ammo: the constructor allocates the
weapons 0 to 14 with 0 clips and sets `field_788_curr_weapon_idx = -1`.

The levels put the weapon pickups on the streets and on the platforms with
5 to 50 clips (wil: the machine gun at (166.5, 140.5) with 30 clips, the
pistol at (172.5, 225.5) with 20 clips, ...).

### 31.4 Choosing the weapon

`Player::SelectNextOrPrevWeapon_5649D0(forward, backward)` cycles through
the weapons 0 to 14 that have ammo; the unarmed state (-1) is part of the
cycle.  The buttons are `input_bit::NextWeapon` (0x100) and
`input_bit::PrevWeapon` (0x80); the default bindings of the Manager are X
(next) and Z (previous), which the rebuild uses.

### 31.5 The HUD

`Hud_PlayerStats::DrawAmmo_5D6060` draws

* the **user sprite** `weapon + 85` - the pistol is the user sprite 85, the
  car bomb the user sprite 100 - and
* the number of clips (`get_ammo_4A4FB0`) underneath it; infinite ammo is
  shown as "K.F.".

The user sprites are part of the style file of the level (the `SPRB` user
range; in `wil.sty` the 173 user sprites start at the index 1193), so the
rebuild decodes the icon from the style file of the level it plays.

The rebuild draws the icon next to the clock with the clips underneath it,
as part of the San Andreas style HUD of the notes §28 - the original puts
the weapon in the bottom right corner.

### 31.6 What is still missing

* The pickup animation of a weapon (the notes §29 and §30).
* The bullets do not hurt anybody yet (the notes §32.6).

---

## 32. Shooting: the weapon fires, the animation and the bullets **[implemented in gta2-manager-rs]**

### 32.1 When a ped shoots and when it punches

`Ped::GetWeaponFromPed_46F110` gives the player the weapon that is in the
hands and sets the flag `bNoWeapon` when there is none.  That flag decides
the animation:

* **no weapon** → `Char::CheckCollisionsAndUpdateAnim_54DD70` switches the
  animation to `Char_Anim_state::Punching_4` - the punch (the notes §26);
* **a weapon** → the animation stays `Standing_2` / `Walking_0` /
  `Running_1` and the ped shoots.

`Player::HandleControls_5668D80` keeps the ped attacking while the button
is held, so the weapon fires again and again - the reload timer of the
weapon decides how often that is a real shot.

`Ped::ManageWeapon_46F390` pulls the trigger every tick while the ped
attacks (`Weapon::pull_trigger_5E3670`).

### 32.2 The shooting animation

`Char::UpdateAnimState_546360` picks the sprite of the ped:

* `weapon_ofs` is **37** while the ped holds a weapon, so the walk shows
  `baseId + 37 + frame` (the local ped sprites 195..) and the run shows
  `baseId + 45 + frame` (203..);
* `Char_Anim_state::Standing_2` shows **`baseId + 139`** (the local ped
  sprite 297) while the ped attacks with a weapon - that is the shooting
  pose;
* the punch (`Char_Anim_state::Punching_4`) shows `baseId + 115 + frame`
  (standing) or `baseId + 123 + frame` (moving) and is only used without a
  weapon.

The rebuild uses the same sprites: `PlayerSprites` has the walking and
running frames with a weapon and the shooting frame.

### 32.3 How each weapon fires

| weapon | bullet | shots | reload | ammo per shot |
|--------|--------|-------|--------|---------------|
| pistol (`Weapon::pistol_5DD860`) | `pistol_bullet_265` | 1 | 20 ticks | a clip (10 rounds) |
| machine gun (`Weapon::smg_5DDD20`) | `machine_gun_bullet_254` | 1 | 2 ticks | a round |
| silenced machine gun | `machine_gun_bullet_254` | 1 | 2 ticks | a round |
| shotgun (`Weapon::shotgun_5DD290`) | `shotgun_bullet_192` | 5 (±12°, ±24°) | 40 ticks | a clip |
| dual pistol (`Weapon::dual_pistol_5DDA70`) | `pistol_bullet_265` | 2 (±12°) | 10 ticks | a clip |
| rocket launcher (`Weapon::rocket_5E3850`) | `rocket_bullet_128` | 1 | 50 ticks | a clip |
| flamethrower (`Weapon::flamethrower_5DD0F0`) | `flamethrower_bullet_195` | 1 | 1 tick | a round |

The automatics use `Weapon::DecreaseAmmo_4CCA60` (a single round), the
other weapons `Weapon::decrement_ammo_4CCA30` (a whole clip).  The engine
does **not** look at the ammo before it shoots - an empty weapon still
fires, it just does not get any lighter.

The bullet leaves the ped a quarter of a tile in front of it
(`kFP16Quarter_706CF4`) in the direction of the ped.

### 32.4 The bullets

The bullets are physics objects (`Weapon::spawn_bullet_5DCF60`):

* their speed is the speed of their definition - the machine gun bullet
  moves 0.2 tiles per tick (6 tiles/s), the rocket and the shotgun pellets
  0.4;
* they live `field_65_next_definition_timer` ticks (the machine gun bullet
  25, the rocket 50, the shotgun pellets 8) and then disappear, because
  they have no next definition;
* the pistol bullet (265), the invisible bullet (154) and the electro
  baton bullet (277) are clones of the machine gun bullet
  (`ObjectDefinitions::CloneRemappedDefinitions_533C90`), so they use its
  three sprites - the tracer of 2x3 pixels.

**The bullet walls.** The faces of the map blocks carry a wall bit (bit 10)
and a **bullet bit (bit 11)**: a wall without the bullet bit - a fence -
lets the bullets through.

The test is not made on the raw block.  `IsTileBlockedForSprite_4E1E00`
calls `SpriteHitsBlockFacesInArea_4E1A30` for a sprite that is off the
ground, and that function tests the faces of
`GetEffectiveBlock_4DFE60(x, y, z)` - the block at the bullet's level:

* a **partial block** (slope bits `0xD4..=0xF4` - a step shorter than a
  whole level) is *air*: the bullets fly over the half walls;
* a **diagonal wall** (slope bits `0xC4..=0xD0`) is replaced by a solid
  block whose four faces all collide (`gBlockInfo2_6F6028`);
* a **gradient slope** does not block the faces across its gradient
  (`IsNorthOrSouthGradSlope_4634B0` / `IsWestOrEastGradSlope_4634B0`): the
  bullets fly along the ramp, only the face of its tall edge stops them.

The scan covers the sprite's bounding box, so **both faces of every tile
boundary** are tested - a wall may be drawn on either of the two blocks
that share it (`field_2_right` / `field_0_left`,
`field_6_bottom` / `field_4_top`).  The rebuild's
`map::face_blocks_bullet_at` and `renderer::shot_hits_wall` do the same:
the partial blocks and the slope sides were letting the rockets through a
wall (or stopping them on a half wall) before the rules were added.

The objects of the level that have the flag `uses_bullet_walls`
(`CodeObjectTemplate::field_60_uses_bullet_walls`) also stop the bullets:
`Object::GetMovementRegionSize_5222B0` gives them a region of two tiles
instead of one.

### 32.5 The rocket launcher

`Weapon::rocket_5E3850` spawns `objects::rocket_bullet_128` at the ped's
camera position - `Ped::get_cam_x/y/z`, which is the sprite's own position,
so at the ped's feet - with the aim angle and the ped's velocity, and sets
the reload timer to 50 ticks.  The rebuild draws a beam from the launcher
to the rocket so that the shot is visible.

The rocket is an ordinary bullet until it hits something:
`Object::HandleImpactNoSprite_528BA0` creates an explosion for it and for
the molotov (`CreateExplosion_52A3D0`), and
`GetExplosionTypeForWallSide_528E00` gives the wall impact the small
explosion `explosion_type::small_18`.  The rebuild spawns that explosion
where the rocket stops; its sprites are the frames 20..35 of the object 112
and the fireball grows from a single pixel to the big fireball
(`Particle_4C::PoolUpdate`).

### 32.6 What the rebuild does not do yet

* The bullets do not hurt anybody: there are no peds in the rebuild yet.
* The muzzle flash (`gParticle_8_6FD5E8->GunMuzzelFlash_53E970`) and the
  sound of the shots are not in the rebuild.

### 33. Throwing and beaming: the molotov, the grenade, the shocker and the electro baton **[implemented in gta2-manager-rs]**

### 33.1 The throw of the molotov and the grenade

`Weapon::pull_trigger_5E3670` charges the throw of the molotov and the
grenade while the attack button is held: `Player::IncrementThrowCharge_4CCAB0`
grows the charge (`Player::field_50_throw_charge`) and caps it at 270, and
`Player::GetThrowStrength_4CCAD0` / `GetThrowCharge_4CCAE0` give the
strength (the charge, capped at 60) and the charge itself.

* the molotov (`weapon_type::molotov`) is thrown when the player releases
  the button while charging (`Weapon::ChuckThrowable_5E34B0`);
* the grenade (`weapon_type::grenade`) explodes in the hands of the player
  when the charge reaches 96 (`Weapon::pull_trigger_5E3670`) - the
  "holding the grenade for too long" path - and is thrown the same way
  when the charge is still below.

The thrown object (`Weapon::throwable_5DDFC0`) is a moving object: the
molotov (`objects::moving_molotov_138`) leaves the hands half a tile above
the feet (`kFP16Half_706DA8`) and flies with the speed of the throw, the
grenade (`objects::grenade_obj_183`) leaves the same way.  Both fall with
the gravity of the engine (-1/512) and spin through their sprites; the
grenade explodes when its fuse - `(96 - charge) / 8` - is over, the molotov
burns where it lands.

### 33.2 The beam of the shocker and the electro baton

`Weapon::shocker_5E06B0` chains the shock to the peds around the player
(`Weapon::ChainShockTargets_5DFB60`) and the electro baton
(`Weapon::electro_batton_5E0740`) fires a little bullet
(`objects::electrobaton_bullet_277`).

The rebuild gives the electro baton a bullet of its own
(`Firing::Bullets` of the weapon type, with the muzzle of the baton at
the ped) and the shocker the firing mode `Firing::Beam`.

### 33.3 What is still missing

* The beam of the shocker (`Weapon::DrawElectricArc_5DE910`) and the
  chain shock are computed for the targets - there are no peds in the
  rebuild yet, so the shocker has no target to beam at.
* The bullets do not hurt anybody yet (the notes §32.6).

### 33.4 A weapon without ammo is not carried

When firing drops the ammo of a weapon below one (`Weapon::HasAmmo_4A4F80`
- the ammo is counted in rounds, ten make a clip), the rebuild removes the
weapon from the list of the player's weapons, so it cannot be carried or
selected again until a pickup gives it ammo once more; the ped is unarmed
(`Player::GetCurrPlayerWeapon_5648F0`) when the emptied weapon was the one
in the hands.

### 33.5 The cheat code GODOFGTA

Typing `GODOFGTA` during gameplay gives every weapon the default amount of
ammo - a debug cheat for testing the weapon behaviour.  The typed letters
are read from the egui key and text events and the code is not case
sensitive; the code is matched strictly in order, so any other key (a
movement key for instance) restarts it.

The ammo is the *default* amount of the weapon - the number of clips a
pickup of it gives (`default_ammo_5FF778`): the pistol and the machine
gun 10 clips, the rocket launcher 5, the shocker and the electro baton
and the flamethrower 20, the molotov and the grenade 5, the shotgun 10,
the silenced machine gun 10, the dual pistol 10.

The unnamed weapons 11 to 14 have no default ammo - the engine never hands
them out - so they stay out of the player's list.

### 33.6 The throwing: the distance, the fuse and the fire **[rebuild extension]**

#### The charge of the throw

`Player::IncrementThrowCharge_4CCAB0` adds one to the charge every logic
tick (the weapon pulls the trigger every tick while the button is held,
`Weapon::pull_trigger_5E3670`) and stops at 270.
`Player::GetThrowStrength_4CCAD0` is the charge, at most 60
(`0x3C`).

`Weapon::throwable_5DDFC0` gives the speed of the throw:

* the grenade: `0.01 + (strength / 60) * (1.0 + 0.02)`
* the molotov: `0.02 + (strength / 60) * 1.0`

and the grenade the fuse `(96 - charge) / 8` ticks
(`SetO8Timer_434130`).  The molotov gets a light and a molotov fire
object attached to it (`NewLight_529A40`, `CreateExplosion_52A3D0` with
`explosion_type::molotov_fire_5`) - it burns where it lands.

#### The detonation in the hand

The engine explodes the **grenade** in the hand when the charge is
exactly 96 (`throw_charge == 96` in `Weapon::throwable_5DDFC0`) - the
player holds it for three seconds and a bit.  The rebuild detonates
**both** throwables in the hand after 120 ticks (four seconds), as asked
for, and counts the fuse of the grenade from that charge, so that a
grenade that is thrown late still has a fuse.

#### The distance of the throw

The speed of the engine is a `Fix16` of about one tile per tick, which
throws the object much further than the screen.  The rebuild scales the
speed of the engine, so that the strongest throw reaches four blocks -
the limit of the rebuild (`weapons::MAX_THROW_DISTANCE`); the object
lands when it has travelled that far.

#### The explosion and the fire

The explosion of the engine is a particle system
(`Particle_4C::PoolUpdate`): the particle of the explosion `small_18` uses
the sprite `20 + sub_state` of the object 112, its sub state counts from
0 to 15, the frames in the middle of the animation are shown every tick,
the ones at its ends every other tick, and the particle rises a tile
every 64 frames (`kFpPoint1_6FD2E8`).  The sprite 20 is a single pixel,
the sprite 35 the big fireball.

The fire of a molotov is the fire trail of the explosion
(`Explosion::EmitFireTrail_5`): the small flame sprites 96 to 99 of the
object 112, emitted again and again while the fire burns.  The rebuild
draws them as a few flames next to each other, for three seconds.

---

## 34. The pedestrians: the `ZONE` chunk, the spawner and the dummy AI **[implemented in gta2-manager-rs]**

The pedestrians come from three places: the map's `ZONE` chunk (where they
may spawn and how many), `PedManager` (the spawner that walks the edge of the
camera view) and `Ped`/`Char` (the behaviour and the animation).

### 34.1 The `ZONE` chunk

`Map_0x370::build_zone_list_4E90E0` walks the chunk with variable-length
records:

```
u8 zone_type;   // gmp_zone_type
u8 x, y, w, h;  // tile rectangle, x/y inclusive, w/h in tiles
u8 name_length;
char name[name_length];
```

The next record starts at `name_length + 6` bytes.  `wil.gmp` has **175**
zones at file offset 1 114 992 (size 2 783), of the types 1, 2, 6, 7, 10, 11,
12, 13, 14, 15, 16 and 20.  The first record is `bus3` (type 7, one tile at
105/48); the first navigation zone is `road_yh2` (type 10, 53/169, 4x6).

`gmp_map_zone::ContainsPoint_463020` is `x >= zx && y >= zy && x < zx + w &&
y < zy + h` - the right and bottom edges are exclusive.

The zone types that matter here:

| Value | Name | Use |
|---|---|---|
| 1 | `Navigation_1` | navigation zone, has a zone info record |
| 10 | `Information_10` | navigation zone, has a zone info record |
| 14 | `Gang_14` | a gang's territory (`GetZoneAtPosOfType(x, y, 14)`) |
| 15 | `Local_Navigation_15` | navigation zone, has a zone info record |

### 34.2 The zone info records

`Map_0x370::do_process_loaded_zone_data_4E8E30` gives **only** the navigation
zones (types 1, 10 and 15) an entry in `field_330_pZoneArray`; every other
zone keeps the index 0, and index 0 is the default record that applies
outside every navigation zone.  Zones with the **same name** share one
record: the loop compares `name_length` and the name bytes against every
earlier navigation zone and reuses its index, otherwise it takes
`++zone_count`.  `wil.gmp` has 68 navigation zones but only **51 distinct
names**, so it ends up with 52 records (the default plus 51).

`Map_0x370::GetNavZoneAtPos_4DF5C0` takes the **first** zone of type 1, 10 or
15 (in file order) that contains the point and remembers its index;
`GetZoneInfoAt_4DF890` returns `field_334_pZoneInfo[field_330_pZoneArray[i]]`,
or record 0 when no zone contains the point.

The record (`gmp_zone_info`, `map_0x370.hpp:208`) is 11 `s16`s, all starting
at the engine's defaults:

| Field | Default | Meaning |
|---|---|---|
| `field_0_car_density` | 500 | cars per zone |
| `field_2_goodcar_ratio` | 300 | per mille |
| `field_4_badcar_ratio` | 300 | per mille |
| `field_6_policecar_ratio` | 100 | per mille |
| `field_8_gangcar_ratio` | 0 | per mille |
| `field_A_ped_density` | 500 | pedestrians, see below |
| `field_C_mugger_ratio` | 50 | per mille |
| `field_E_carthief_ratio` | 40 | per mille |
| `field_10_elvis_ratio` | 10 | per mille |
| `field_12_gangchar_ratio` | 200 | per mille |
| `field_14_policeped_ratio` | 40 | per mille |

`wil.scr` only sends `SET_CAR_DENSITY` (103), `SET_BAD_CAR` (105) and
`SET_MUGGER` (108) - it never sends `SET_PED_DENSITY` (107) - so the whole
map keeps the default ped density of 500.  That gives at most `500 / 25 =
20` pedestrians on screen at a time.

### 34.3 The spawner (`PedManager::Dummies_470330` / `SpawnDummies_46EB60`)

`Dummies_470330` runs every tick from `PedsService_4703F0` and only does
anything while `gNumDummyChars_6787E2 < field_0_max_dummy_chars` (50; halved
to 25 once the wanted level is above 3).  For each player camera it sets

* `spawnSideLocked_6787D5` = the camera's owner is moving
  (`ReturnOwnerVelocity_435A20() > 0`),
* `cameraFacingAng_678760` = `ComputeTargetFacingAngle_4358D0()` when locked,
* `spawnCountLimit_6787D6` = 1 when locked, 2 when the owner stands still.

`SpawnDummies_46EB60` then:

1. Takes the camera's view bounds and shrinks them by half a tile
   (`tileLeft = (left - 0.5).ToInt()`, `tileRight = (right + 0.5).ToInt()`,
   likewise top/bottom).
2. When locked, maps the facing to a side with `Ang16::GetAngleFace_4F78F0`:
   north -> side 1 (top), east -> 2 (right), south -> 3 (bottom), west -> 0
   (left).  So the pedestrians appear on the edge the camera is heading for.
3. For `spawnCountLimit` iterations: `bound_max` is the height of the view
   for the left/right sides and its width for the top/bottom sides.  When
   `gSpawnIndex_6787C9 > bound_max` the index restarts at 0 and, unless the
   side is locked, `gSpawnSide_6787C8` advances (0 -> 1 -> 2 -> 3 -> 0).
4. Places the candidate on the side:

   | Side | Position | Rotation (`gSpawnRotation*`) |
   |---|---|---|
   | 0 left | `(tileLeft, tileTop + index)` | `Ang16(360)` = 90 deg (east) |
   | 1 top | `(tileLeft + index, tileTop)` | `Ang16(0)` = 0 deg (south) |
   | 2 right | `(tileRight, tileTop + index)` | `Ang16(1080)` = 270 deg (west) |
   | 3 bottom | `(tileLeft + index, tileBottom)` | `Ang16(720)` = 180 deg (north) |

   `Ang16` counts quarter degrees (1440 per circle), so 360 / 1080 / 720 are
   a quarter / three quarters / half a turn.  The ped always faces **into**
   the view.
5. Adds `GetSpawnJitter()` to both coordinates: `gSpawnJitterScale_678618` =
   `Fix16(256, 0)` = 1/64 of a tile, times `rng(32) + 8`, so 0.125 to 0.609
   tiles.
6. Rejects the candidate unless `1 < x < 254`, `1 < y < 254`, the zone's
   `ped_density / 25` is above `field_6_num_peds_on_screen`,
   `FindPavementBlockForCoord_4E4BB0` finds a pavement,
   `IsPointOnScreen_4B9A80(x, y)` is false (the ped must appear off screen)
   and `IsSlopeB4ToD0At_433430(x, y, zpos + 1)` is false (no diagonal or
   triangular slopes, `0xB4..=0xD0`).
7. Calls `SpawnPedestrianAt_46E380(x, y, zpos + 1, rotation)` and increments
   `gSpawnIndex_6787C9` at the end of every iteration, spawned or not.

`FindPavementBlockForCoord_4E4BB0` walks the column from its highest non-air
block down: an air block is skipped, a pavement is the answer (it returns the
**block level**, and the ped is spawned at `level + 1`), and any other
surface type means "no pavement here" - a pavement under a fence or a roof
does not count.

### 34.4 The kind of pedestrian (`SpawnPedestrianAt_46E380`)

One `rng(1000)` picks the kind from the zone's per-mille ratios, in this
order (the thresholds are cumulative):

| Roll | Kind |
|---|---|
| `< mugger_ratio` | mugger |
| `< mugger + carthief` | car thief |
| `< + elvis` | `rng(50) == 25 ? elvis : dummy` |
| `< + gangchar` | gang member while `gNumberArmedGangMembers < 8`, else dummy |
| `< + policeped` | cop |
| otherwise | dummy |

The mugger, car thief, elvis leader and walking cop are each limited to
**one alive at a time** (`gNumberMuggersSpawned_6787CA` etc.); a second one is
allocated and immediately deallocated (`goto delloc_ret_2`).

The graphics and remaps (`ped_remap_enum`):

| Kind | `graphic_type` | Remap | Notes |
|---|---|---|---|
| mugger | `civilian_0` (0) | `ped_remap_mugger` (17) | `special_ped_4`, area threat search |
| car thief | `civilian_0` (0) | `ped_remap_green_shorts` (15) | `dummy_with_occupation_6` |
| elvis | - | `ped_remap_elvis` (12) | spawns a chain group of 12 |
| gang member | `character_1` (158) | the gang's remap | armed, `pistol`, at most 4 armed |
| cop | `cop_2` (316) | `ped_remap_blue_police` (0) | `Police::SpawnWalkingGuard_570320` |
| dummy | `civilian_0` (0) | `rng(25)`, `< 4 ? +18 : +27` | 18..21 or 31..51 |

The dummy remap gives the four "dummy" colours at 18..21 and the shirt
colours at 31..51.

#### Elvis chain (`SpawnPedChainGroupAt_46DB90`)

When the elvis ratio range is hit, `rng(50) == 25` (a 1-in-50 chance)
spawns an elvis chain instead of a dummy.  The engine's
`SpawnPedChainGroupAt_46DB90(remap=12, followers=5, x, y, z)`:

* Snaps the leader to the tile centre (`floor(x) + 0.5`, `floor(y) + 0.5`)
* Gives the leader `ped_remap_elvis` (12), `graphic_type::character_1`
  (158), `ped_type::special_ped_4`, 100 health
* Spawns 5 followers trailing north-west at `0.1 * (i + 1)` tiles each
  (i = 0..4), all with the same remap and graphic set
* Only one elvis leader may be alive at a time
  (`gNumberElvisLeadersSpawned_6787CC`)

The rebuild implements this in `spawn_elvis_chain`: the leader snaps to
the tile centre, followers trail at 0.1-tile intervals, all use
`PED_GRAPHIC_CHARACTER` (158) with remap 12, and the guard in
`spawn_pedestrian` prevents a second elvis leader while one exists.

### 34.5 The dummy behaviour (`Char`)

The dummy's `Char` starts with `SelectRandomIdleBehavior_54C580`, which only
acts when `field_46_timer` is 0 and switches on the global
`gCharB4_UpdateCounter_6FDB48` (0..20, incremented every tick in
`Char::Update_545720`):

| Counter | State | Animation | Timer |
|---|---|---|---|
| 0..8 | 1 (walk) | `Walking_0` | `rng(400)` |
| 9..14 | 3 (brisk walk) | `Walking_0` | `rng(200)` |
| 15..19 | 4 (run) | `Running_1` | `rng(200)` |
| 20 | 7 (stand still) | `Standing_2` | `rng(200)` |

`Char::TickMovementStateMachine_54C900` sets the velocity of each state:

| State | Velocity | In tiles/tick |
|---|---|---|
| 1 walk | `kFpOne64th_6FD7B8` | 1/64 |
| 3 brisk walk | `k_CollisionRepulsionSpeed_6FD7BC` | 1/32 |
| 4 run | `kFpThreeSixtyFourths_6FD7CC` | 3/64 |
| 7 stand | `kZeroVelocity_6FD7C0` | 0 |

States 3 and 4 fall back to state 1 when their timer runs out.

`Char::ApplyRandomRotationJitter_54C6C0` turns the ped on one tick in 32
(`rng(32) > 22`) by `(rng(16) - 8) / 64` of a circle, i.e. up to 45 degrees,
and flips the sign when the previous jitter pointed the same way, so the ped
wanders instead of spiralling.  When the ped is blocked, the wall veer states
(`Veer_Right_From_Wall_8` / `Veer_Left_From_Wall_9`) turn it by a quarter
circle and send it on.

A dummy that stays off screen for `gPedOffscreenDespawnTime_678656` = **40**
ticks is deallocated (`Ped::StateMachineTick_4626B0`); `UpdateOnScreenCounter`
resets the counter and counts the ped in `gNumPedsOnScreen_6787EC` while it is
on screen.

Pedestrians only walk on pavement (`BlockType::Pavement`, slope_type low bits
= 2).  Grass, roads, slopes and other surfaces are not walkable for ordinary
pedestrians.  The rebuild's `ped_ground` queries `walkable_top` but skips any
block whose type is not pavement, so a ped approaching a non-pavement tile
veers away instead of crossing onto it.

If a ped is pushed onto non-pavement ground by another ped or the player,
they can walk onto any surface to navigate back to pavement (`allow_escape`).
This prevents peds from freezing when pushed onto grass or roads - they keep
walking until they find pavement again.  Fleeing pedestrians (when panicked
by gunfire, etc.) are allowed to run on other tiles - that behaviour is
deferred to a later iteration.

#### Collision

Player-ped and ped-ped collision uses the same 0.8 x 0.8 tile box
(`gDummyW/H`) centered on each ped's position.  When a moving ped would
place itself inside another ped's box, it **pushes** the other ped aside
by 0.1 tiles in the movement direction (`push_ped`), then takes its place.
Walls still block movement entirely and cause the ped to veer a quarter
circle.  A push into a wall is refused and the moving ped veers instead.
The player can walk through a crowd, pushing peds out of the way smoothly.

#### Health and damage

Each ped has a health pool (default 100, `Ped::field_216_health`).  Bullets
that hit a ped's collision box damage it (`Ped::TakeDamage_45CE50`) and are
removed.  The damage depends on the bullet's object model:

| Bullet model | Weapon | Damage to ped |
|---|---|---|
| 265 (`pistol_bullet`) | pistol | 50 |
| other | any other bullet | 25 |

A ped whose health reaches 0 dies and becomes a body on the ground
(`Ped::TakeDamage_45CE50`).  The body stays for `PED_BODY_TIME` ticks
(about 13 seconds at 30 Hz) before being removed.  Health does not
regenerate.

#### Despawn

A ped that stays off screen for `gPedOffscreenDespawnTime_678656` = 40 ticks
is deallocated.  A dead body is removed when its body timer expires,
whichever comes first.

### 34.6 The sprites

The pedestrian sprites live in the second graphic group of the `STY`
(`sprite_graphic_bases()[1]`, base 77 in `wil.sty`).  The global sprite index
is `base + graphic_type + animation offset`:

| Animation | Sprite | Frames | Frame delay |
|---|---|---|---|
| `Walking_0` | `base + weapon_ofs + frame` | 6 | > 2 (3 ticks) |
| `Running_1` | `base + weapon_ofs + frame + 8` | 6 | > 1 (2 ticks) |
| `Standing_2` | `base + 53 + frame` | 4 | > 8 (9 ticks) |

`weapon_ofs` is 0 for an unarmed ped and 37 for an armed one; the rebuild
only draws the unarmed set.  The three graphic types are `civilian_0` (0),
`character_1` (158) and `cop_2` (316), each 158 sprites wide.  The remap is
`SpritePalette::PedRemap(n)`, the `ped_remap_enum` value, which the STY
resolves to `ped_remap_base + n` (3118 in `wil.sty`).

The player is a ped too: `PLAYER_WALK_PED = 158`, `PLAYER_STANDING_PED = 211`
(= 158 + 53), `PLAYER_REMAP = 25`.

### 34.7 What the rebuild implements

* The `ZONE` chunk parses into `GmpZone` records (`map.rs`), with
  `nav_zone_at` / `zone_of_type_at` / `zone_info_at` and the deduplicated
  zone info table from `do_process_loaded_zone_data_4E8E30` (record 0 is the
  default).  `find_pavement_z` and `slope_b4_to_d0_at` are the spawner's
  queries.
* The spawner follows `Dummies_470330` / `SpawnDummies_46EB60`: view-edge
  walking with the side lock and the two-per-tick limit, the quarter-degree
  rotations, the 1/64-tile jitter, the `1..254` bounds, the pavement, the
  on-screen test, the slope rejection and the `ped_density / 25` limit, with
  at most 50 dummies.  It walks the edge **every** tick rather than the
  engine's edge-index carry-over, and it only has one camera.
* `SpawnPedestrianAt_46E380` picks the kind from the ratios, keeps a single
  mugger / car thief / cop alive, and gives the dummy the random 18..21 /
  31..51 remap.  The elvis ratio spawns a chain (`spawn_elvis_chain`): a
  leader snapped to the tile centre with `ped_remap_elvis` (12) and
  `graphic_type::character_1`, followed by 5 elvises trailing north-west at
  0.1-tile intervals; only one elvis leader is alive at a time.
* The dummies walk with the engine's velocities (1/64, 1/32, 3/64 of a tile
  per tick), turn with the ±45 degree jitter and veer a quarter circle when
  a wall blocks them.  The idle behaviour mix is drawn from the RNG instead
  of the global 21-tick counter, and the walk uses `ground_z_near` so peds
  walk off kerbs and across roads like the engine's.
* The peds are drawn as flat sprites with `draw_flat_sprite`, between their
  block layer and the layer above, like the player.

Not implemented yet: the gang members (the GMP has no gang table - the gangs
come from the level script, so the "no gang found" dummy applies), the cop's
weapon and threat handling, the mugger's and car thief's objectives, the
threat search and reactions, pedestrian collision with cars, and the ped
health/damage.

## 35. The parked cars **[implemented in gta2-manager-rs]**

### 35.1 The script command

The level script places the parked cars with the opcodes 425 to 428
(`SCRCMD_PARKED_CAR_DECSET_2D`, `_3D`, `_2D_STR`, `_3D_STR`).  All four use
the same data block, `SCR_CAR_DATA_DEC`:

| Offset | Type | Meaning |
|---|---|---|
| 0x08 | pointer | the car the command creates |
| 0x0C | `Fix16` | the x position |
| 0x10 | `Fix16` | the y position |
| 0x14 | `Fix16` | the z position (255.0 means "snap to the ground") |
| 0x18 | `Ang16` | the rotation (in degrees, see below) |
| 0x1A | `s16` | the remap palette |
| 0x1C | `s16` | the car model |
| 0x1E | `s16` | the trailer model (-1: no trailer, -2: a mini car) |

`ScriptThread::SCRCMD_PARKED_CAR_DECSET_503F80` calls
`SCRCMD_CAR_DECSET_503BC0`, which snaps the height to the ground, turns the
rotation into an `Ang16` and spawns the car with
`CarManager::SpawnCar_426E10` (or `SpawnCabAndTrailer_446530` when the
command has a trailer).  The remap is applied with `Car::SetCarRemap`, the
model with `car_model_enum` (`DART` 13, `GRAHAM` 18, `MESSER` 36, `STYPE` 50,
`TRUKCONT` 65, ...).

`wil.scr` places 50 parked cars.  The parking lot around x 88, y 130 has the
models 36, 13, 50 and 65 - in the original game a Messer, a B-Type, a Stype
and the container.

### 35.2 The rotation is in degrees

The rotation field is *not* an `Ang16` value although the field is typed as
one.  The engine converts it with

```cpp
Ang16 rotation;
rotation.ConvertAndMultiply(&kDegreesToAng16_6F8044, &pCmd->field_18_rot);
```

and `kDegreesToAng16_6F8044` is `Ang16(0x4)` (`ScriptThread.cpp`, the
`DEFINE_GLOBAL_INIT` at the top of the file).  `Ang16::ConvertAndMultiply`
multiplies the two `Ang16` numbers, so the result is `4 * field_18_rot`:
the field holds **degrees** and the `Ang16` counts four units per degree
(1440 units per circle).  The same is true for the rotation of a ped
(`SCRCMD_CHAR_DECSET_2D_3D_503FB0`) and for the player's spawn.

The rebuild divided the field by four, which turned every car into a 45
degree car and made the player face north-east instead of north.

### 35.3 The car sprite: the `CARI` counting scheme

The `CARI` chunk of the style file holds the car models.  An entry is
variable-length: 14 fixed bytes, then `num_remaps` remap bytes, then the
door count and `num_doors` door records of two bytes each.

The second byte of an entry looks like a sprite number, but it is not: it is
a *counter*.  `gtx_0x106C::BuildCarInfoContainer_5AA9A0` walks the whole
section and turns the bytes into a running sprite number:

```cpp
if (pCarInfoIter->sprite)          // the byte is 0 or 1
{
    total_sprite += last_car_sprite;
    last_car_sprite = pCarInfoIter->sprite;
}
pCarInfoIter->sprite = total_sprite;
```

So an entry with a non-zero byte starts a new sprite, and an entry with a
zero byte reuses the number of the entry before it.  `wil.sty` has 83 car
models and 77 car sprites (`SPRB`), which is exactly what the counting
gives: the models 0, 1, 2, ... get the numbers 0, 1, 2, ..., the model 84
(raw byte 0) shares the number of the model before it.

The number is the index inside the car sprite range.  The global sprite index
is `sprite_graphic_bases()[0] + sprite`, the same rule as
`gtx_0x106C::GetSpriteTrueIndex_5AA460` uses for `sprite_types_enum::car_2`.
The rebuild used the raw byte of the entry, so every car got the sprite
number 1 - all parked cars looked the same.

The car picture is the sprite itself; the smaller "delta" pictures of the
style file (`DELS`/`DELX`) are the dents, the doors and the lights that are
drawn on top of it.  The rebuild does not draw the deltas yet.

### 35.4 The collision box and the remap

The collision box comes from the `w` and `h` bytes of the `CARI` entry: they
are pixel counts, the engine converts them with `gPixelsToFix16` (1/64 of a
tile per pixel) and uses them as the full width and height of the shape, so
the half extents are `w / 128` and `h / 128` tiles.  The visual size of the
car is the size of the sprite (the picture is 30x58 pixels for the model 13,
for example).

The remap of the script is the *palette* of the car:
`Car::SetCarRemap` calls `Sprite::SetRemap(remap)`, which switches the
sprite's palette type to `palette_types_enum::car_remaps_3`, and the palette
is `car_remap_base + remap` (3081 in `wil.sty`).  The list of remaps in the
`CARI` entry is a different thing: it holds the palettes the *random* remap
of a traffic car picks from (`Car::AssignRandomRemap_43A7D0`).

### 35.5 Entering a car

The player enters the car in front of him with the enter key
(`Player::HandleControls_5668D0` uses
`CarManager::GetNearestFrontVehicle_445210`).  A car can only be entered
when it is not a trailer: `Car::IsEnterable_445360` refuses a car whose
`info_flags` have the `trailer` bit (`Car::IsTrailerInfo_421640`).  The
container (the model 65) and the truck trailer (the model 66) have that bit
(0x11), the truck cabs (the models 63, 64) have the `truck_cab` bit and can
be entered.

### 35.6 What the rebuild implements

* The parked cars of the level script are parsed (`ScrFile::cars`), placed on
  the ground and drawn with their own sprite and their own remap.
* Every car model gets its own sprite through the counting scheme of
  `BuildCarInfoContainer_5AA9A0`; the rotation comes from the script in
  degrees.
* The cars block the player and the pedestrians: the collision box is the
  `CARI` `w`/`h` footprint.
* The enter key gets the player into the nearest car and out of it again;
  a trailer (the container) cannot be entered.

Not implemented yet: driving the car, the doors, the damage and the deltas,
the engine sound, the trailers of the truck cabs and the traffic cars.

## 36. Collision, pushing and the jump **[reworked in gta2-manager-rs]**

### 36.1 The collision box sizes

The rebuild used a 0.8 × 0.8 tile box for both peds and the player.  That is
four times too big — the engine's dummy peds get a collision shape of
`gDummyW` × `gDummyW` tiles (`kFpPoint2_678488` = `Fix16(0xCCC, 0)` = 0.2)
and the player the same size (`gCharB4_WorldCollisionOffset_6FD8D8` = 0.2,
see `char.cpp` line 510).  Two peds bump into each other when their centres
are less than 0.2 tiles apart.

The rebuild's bullet test (`bullet_hits_ped`) and the ped/player query
(`ped_blocks_move_index`) were changed to use a half extent of `PED_HALF_SIZE = 0.1`
instead of 0.4.

### 36.2 The car collision box

A car's collision shape comes from the `CARI` entry's `w`/`h` bytes.  The
engine converts them with `PixelsToFix16Table` (`Fix16(i) / 64`, i.e. 1 pixel
= 1/64 of a tile, `Car::InitSprite` calls
`AllocCollisionShape_59F950(gPixelsToFix16.list[w], gPixelsToFix16.list[h],
kFpHalf)`), and `SpriteShape::UpdateRotatedBoundingBox_5A3550` places the
corners at +/-(w/2).  So the shape is w/64 × h/64 tiles as a full extent and
its half extents are `w / 128` and `h / 128` tiles — the rebuild previously
used `w / 128` as the *full* extent (`half = w / 128` meant `full = w / 64`,
so the boxes were twice as big as they should be).  The rebuild now uses
`half_w = w / 128.0`, `half_h = h / 128.0`.

### 36.3 The jump skips sprite collisions

`Char::CheckCollisionsAndUpdateAnim_54DD70` skips the sprite-grid collision
check while the ped is jumping: the jumping ped passes over pedestrians,
parked cars and objects.  Only the map walls stop it (`try_move_with_ground`
is called with an empty car list for the jump).  The player never blocks on a
pedestrian — `HandlePedCollision_548BD0` returns early while jumping.

### 36.4 The repulsion model

A ped that is bumped into gets a repulsion for four ticks
(`Char::field_6A_repulsion_timer`, `PED_REPULSION_TIME = 4`).  During that
time the engine turns the ped to the repulsion direction
(`field_74_repulsion_rotation`) and walks it at the repulsion speed
(`k_CollisionRepulsionSpeed_6FD7BC` = `kFpOneThirtySecond` = 1/32 of a tile
per tick, `PED_REPULSION_SPEED`), without letting it change its behaviour.
The rebuild adds `Ped.repulsion` and `Ped.repulsion_angle` and applies that
in `tick_peds`: while repelled the ped walks at `PED_REPULSION_SPEED` in
`repulsion_angle`, and the timer counts down.

### 36.5 Player vs ped — sideways push (rebuild extension)

The engine's `Char::HandlePedCollision_548BD0` pushes the ped directly away
from the player (`atan2_fixed_405320(y, x) + kAng180`), the player is not
blocked and keeps walking.  The rebuild keeps "the player is not blocked",
but pushes the ped to the side of the player's path instead of shoving it
down the street: the ped is pushed to the side it is already walking to,
the other side is tried when that one is blocked, and only when both are
blocked does the ped get pushed away from the player (like the engine does).
The repulsion angle is computed with `ped_repulsion_angle` and set with
`set_ped_repulsion`.

### 36.6 Ped vs ped

When a moving ped overlaps another ped, the blocked ped is given a repulsion
that points away from the mover with the engine's extra 16° turn
(`TurnBy16Deg_548BD0` adds `kAng16_6FD888` = 64 units = 16°).  Both peds
push each other apart — the moving one takes the destination spot, the other
one is repelled.

### 36.7 Landing

When the player lands on a ped (`Char::HandlePedCollision_548BD0`), the ped
is repelled sideways (`land_player` → `ped_repulsion_angle` →
`set_ped_repulsion`), so the player's front is clear.  If the player comes
down on a parked car, `push_player_out_of_car` moves it to the closest side
of the car's collision box (the engine slides the ped along the obstacle,
`Char::ContinueMovementAfterCollision_54B8F0`; the rebuild moves to the
closest edge — a rebuild extension).

### 36.8 Jump extension (rebuild extension)

The engine has no jump extension — the jump runs its fixed number of frames
and lands even on a blocked spot.  The rebuild extends the jump until it
finds an open spot: `JumpAnim.extend` counts the deferred ticks
(`JUMP_MAX_EXTEND = 60`, two seconds at 30 Hz), `tick_anim(can_land)` defers
the landing while `can_land` is false, and `MapRenderer::player_inside_car`
tells whether the player is above a parked car (the landing spot is blocked).

### 36.9 Deviations from the engine

| behaviour | engine | rebuild | notes |
|---|---|---|---|
| player vs ped position | player not blocked | player not blocked | match |
| ped direction when bumped | directly away from player | sideways (free side first) | rebuild extension |
| ped vs ped repulsion | other ped away + 16° | same | match |
| landing on a ped | ped pushed aside | ped pushed to the side | match (sideways per user request) |
| jump length | fixed | extended until open spot | rebuild extension |
| jump over cars/objects | skips sprite collisions | same | match |
| car collision box | half = w/128 tiles | same | fixed in rework |
| ped/player collision box | 0.2 × 0.2 tile | same | fixed in rework |

## 37. The traffic cars: roads, spawning and driving **[investigated, not yet implemented]**

### 37.1 The road blocks and their arrows

Every map block has a slope byte.  Its low two bits are the surface type
(`map_0x370.hpp`):

| value | surface |
|---|---|
| 0 | air |
| 1 | road |
| 2 | pavement |
| 3 | field |

The rebuild already parses this as `BlockType`
(`BlockType::from_slope_byte`), and it parses the block's `arrows` byte as
well.  The arrows are the low nibble (green) and the high nibble (red) of
`gmp_block_info::field_A_arrows`:

| bit | value | meaning |
|---|---|---|
| 0 | 0x01 | green arrow left (west) |
| 1 | 0x02 | green arrow right (east) |
| 2 | 0x04 | green arrow up (north) |
| 3 | 0x08 | green arrow down (south) |
| 4 | 0x10 | red arrow left |
| 5 | 0x20 | red arrow right |
| 6 | 0x40 | red arrow up |
| 7 | 0x80 | red arrow down |

A green arrow shows the way a car may drive, a red arrow the way it must
not.  The direction to angle mapping is
`ReturnAngleFromRoadDirection_4F7940`: up = 180 (north), right = 90 (east),
down = 0 (south), left = 270 (west) - the same convention as §24.
Note that the engine's `road_direction` and the map's `gmp_arrow_direction`
number left and right the other way round (the source says so explicitly).

`Map_0x370::GetArrowDirectionFromBlock_4E5FC0` returns the direction of the
first green arrow it finds (up, right, down or left), so a car can always
tell which way the road it stands on runs.

### 37.2 The traffic spawner

`TrafficSpawner::GenerateTraffic_583670` runs once per tick and iterates the
player's cameras.  For every camera that follows something,
`MakeTrafficForCurrCamera_5832C0`:

1. computes a density scale from the camera's padded view bounds:
   `(width * height) / 86 * wanted_traffic_scale`, where the scale is 1.0 for
   no wanted level, 0.6 at police_3, 0.8 at police_2/fbi and 0.4 at
   swat/army;
2. rolls `rng(5)` and tries `SpawnTrafficCar_582480` from the screen edges
   (spawn type 1 = top, 2 = bottom, 3 = right, 4 = left; the second argument
   is the road direction the car drives in, the third the one it may not)
   until one of them succeeds.

`SpawnTrafficCar_582480(spawn_type, arrow_direction, blocked_direction)`:

1. gives up when 16 recycled cars exist, the direction is the blocked one or
   spawning is blocked;
2. takes the car model's collision box (`w`/`h` pixels through
   `PixelsToFix16`), swaps them for the vertical directions and scales them
   by 1.5 along the driving axis;
3. starts 5 tiles outside the view edge and walks inwards along the edge,
   looking for a block whose surface is a road (type 1), that is not a
   gradient slope, and where the *whole* 5 tile column ahead matches the
   wanted arrow type (`Fix16_Rect::EveryTileMatchesArrowType_59DFB0`);
4. counts the free road ahead (1 to 4 tiles), picks a lane slot
   (`GetLaneOffset_5838E0`: -2, -1, +1 or +2 tiles, 0 for the only tile)
   and a speed band with `GetRandomTrafficSpeed_583750`:
   slow = 0.03 .. 0.2, medium = 0.2 .. 0.3, fast = 0.3 .. 0.4 tiles per
   logic tick;
5. refuses to spawn when the zone's `car_density` is 0, when the model
   category is `k_traffic_none` or when the spawn rect is blocked, visible
   to a player or overlaps another zone;
6. spawns the car with `CarManager::SpawnCarAtCorrectZ_WithScale(x, y,
   angle, model, 1.0)` at the tile centre (`floor(x) + 0.5`), gives it a
   random remap (`Car::AssignRandomRemap_43A7D0`), a driver ped
   (`Car::SpawnDriverPed`), AI control (`Car::InitCarAIControl_440590`),
   starts the engine and stores `max_speed` in `field_74_max_speed`.

The model comes from `CarManager::SelectTrafficCarModel_444AB0`: the zone's
ratios pick good / bad / police / gang / average cars.  The lists are built
by `CarManager::DistributeCarsByRating_444980` from the `CARI` `rating`
byte - a rating below 10 is a "bad" car (added `rating % 10` times), 10..19
"average", 20..29 "good" and 99 keeps the model out of the traffic.

### 37.3 The driving AI

`Car::PoolUpdate_443170` calls `CarAI::AI_Service_453BB0` for every car
that has physics, an AI and a driver that is not the player:

* `AI_Service` reads the car's rotation into `field_10_angle`, turns it
  into a compass direction with `Ang16::GetAngleFace_4F78F0` and calls
  `UpdateDriving_453470`;
* `UpdateDriving` brakes when the AI is halted, otherwise
  `UpdateDrivingAI_452DF0`;
* `UpdateDrivingAI` reads the block under the car, gets its arrow
  direction (`GetArrowDirectionFromBlock_4E5FC0`), scans ahead for
  obstacles, handles collisions and then `ManageTrafficCarDirection_448CE0`;
* `ManageTrafficCarDirection` steers the car towards the arrow direction:
  it probes half a car length ahead, follows the green arrows, avoids the
  red ones and turns at junctions with
  `CarAI::TrySetTargetDirectionFromArrows_447D40`;
* the result is a set of inputs (gas, brake, left, right, handbrake) that
  go into `CarPhysics::HandleUserInputs_55A860` through
  `Car::HandleUserInput_4418D0`.

`CarAI::UpdateStateMachine_44E560` is the police / gang chase state
machine (follow behind, move left, alongside, ...) - it only runs for cars
that chase something and is not needed for ordinary traffic.

### 37.4 The physics

`CarPhysics` is a full rigid-body simulation: linear and angular
acceleration, four wheel drive forces with slip, gear-dependent max speed,
collision sweeps against the map and the other sprites, skid marks, damage.
The time step is one logic tick (`gRemainingTimeStep_6FE198` is 1.0 and
`ApplyMovementStep_560F20` uses it directly), so the car's linear velocity
is in **tiles per logic tick**, which is why the traffic speeds of 0.03 to
0.4 make sense (0.9 to 12 tiles per second at 30 Hz).

`CarPhysics::ProcessCarPhysicsStateMachine_562FE0` runs the whole body of
input, forces, steering, max speed and collision each step; the car's sprite
position and rotation are then taken from the physics
(`UpdateCarAndTrailerSpriteFromPhysics_5636C0`).

### 37.5 What this means for the rebuild

Everything the traffic needs is already parsed: the map has the road blocks
and their arrows, the `CARI` chunk has the footprints, remaps and ratings,
and the zones carry `car_density` and the model ratios.  The parked cars
of the level script are already drawn and collide; the traffic adds a
movement model on top of them.

