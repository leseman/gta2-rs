# GTA2 Game (gta2.exe) Reverse-Engineering Notes

> **Status**: **Active / Current Reference**
>
> These notes cover the original `gta2.exe` game engine reverse-engineering. They are directly relevant to the `gta2-rs` Rust rebuild.## 13. Controls tab — full decode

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
* `src/game/gameplay.rs`: reads `[control] "6"` (`Settings::jump_dik`,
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

### 15.7 The camera of a fast car

The camera of the original game moves away from the car of the player when
the car drives fast, and it moves in front of it, so that the player sees
the road ahead.  `Camera::UpdateFollowCarCamera_4364A0` (Camera.cpp:641)
puts the camera at `Max(car.z - 2, 1)` with the zoom `kDefaultZoom` and
calls `Camera::ApplyCarVelocityCameraOffset_436200` (Camera.cpp:303) before
it sets the target:

```cpp
vel = pCar->GetLinearVelocity() * kFpSixteen;   // 16
speed = vel.GetLength_41E260();
if (speed > kFpOneAndHalf)                      // 1.5
{
    *pOutZ += speed;                            // the camera is higher
    if (!train && !tank)
    {
        angle = vel.GetAngle();                 // atan2(x, y)
        dist = (diagonal) ? Fix16(240) : Fix16(180);
        radius = dist * (Fix16(8) - car.z + *pOutZ) / mScreenScale.y;
        offset.FromPolar_41E210(radius, angle);
        *pOutX += offset.x;
        *pOutY += offset.y;
    }
}
```

The speed of the engine is the speed of the car times 16, so the camera
moves away above **0.094 tiles per tick** (2.8 tiles per second).  The
distance in front of the car is 180 pixels straight ahead and 240 pixels on
the diagonal, turned into tiles with the screen scale of the engine
(`640 * zoom`); a trailer cab scales it by 0.75 and the suspicion of the
camera (`mSuspicion`, at most 80) scales it down.

The camera eases towards its target (`Camera::Update_435FF0`,
Camera.cpp:546): the place of the camera with `SmoothApproach_4F7540` (the
speed of the camera grows by 1/64 per tick and is at most
`mCurPos.mZ * 3/16`), its height with `SmoothApproachClamped_4F75D0` (the
height may rise by 5/8 per tick and falls by 1/640), and the manual height
of the camera (`mTargetElevation`, `Camera::IncreaseElevation_4357F0`) is
added to the height of the target.

The rebuild ports this in `src/renderer/camera.rs`
(`MapCamera::follow_car`, `car_velocity_camera_offset`,
`smooth_approach`, `smooth_approach_clamped`), and the camera of the car
of the player calls it after the step of the physics
(`src/renderer/car.rs`).

## 16. Frame pacing: why the ped crawled until the mouse moved

A symptom that looked like a speed bug but was a timing bug: the ped
walked very slowly when the mouse was still, and at the right speed (and
smoothly) as soon as the mouse was moved.

### 16.1 The cause

Two things in the rebuild's frame loop fought each other:

1. `GameApp::update` (`src/game/app.rs`) asked egui for a repaint only every
   200 ms while the game was running:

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
    pNext = GetEffectiveBlock_4DFE60(x, y + 1, z);
    if (!pNext)
    {
        field_36E_bBlockedByTerrain = true;
        break;                                  // nothing to step onto
    }
    if (IS_AIR_TYPE(pNext->field_B_slope_type))
    {
        field_36E_bBlockedByTerrain = true;
        break;                                  // air below the step
    }
    if (bReportStepUp) *pSlopeZDelta = 1;
    return false;                               // step up: allowed
}
if (pBlock->field_6_bottom & block_face::wall)
{
    break;                                      // the slope's own face
}
```

So for a slope whose **gradient level is 0** - the top step, the one that
reaches the full height of its block - the move is decided by the block
*above the target* (which is where the ped ends up), and the wall bit on
the slope's high-side face is skipped.  When the target has no level above
it, the ped steps onto the target itself, which then has to exist and must
not be air.  For the lower steps of the same slope the bit is still
honoured.

Two details of the engine's lookup matter:

* `GetEffectiveBlock_4DFE60(x, y, z)` returns the block record of every
  level *inside* the column - the "air" levels (block number 0) included -
  and `NULL` only outside it.  The rebuild's `GmpMap::has_level` does the
  same.
* the slope byte of the "air" block is 0, so `IS_AIR_TYPE` is true for it:
  a level that exists but holds air is not a target to step onto.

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
* the ped **lands on the level above**, so the faces at its current level
  - the slope's own high-side wall *and* the target's wall - are below its
  new position and cannot block it.  Only the faces of the level above
  are consulted;
* the target is either a column with a level at `z + 1` (the engine looks
  the block record up) or - when it has no such level - a block at `z`
  that exists and is not air.

The rebuild implements this in `GmpMap::wall_blocks_move` /
`wall_blocks_crossing` / `step_up_allowed`: the crossed boundary is checked
per axis, and for a step up the checks at the ped's current level are
skipped while the checks at the level above remain.

### 18.4 The three map cases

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

**The ramp of the bonus stage `lorne2h`** - the third case, and the one
that needed the full rule.  The player walks north from (118,126) to
(118,125) to reach the top of the joint block:

```
(118,127) L3 north slope (0x06), z = 3.0 -> 3.5, no walls
(118,126) L2 placeholder (0xFC)
          L3 north slope (0x0A), z = 3.5 -> 4.0, north face WALL
(118,125) L3 pavement (lid 64), z = 4.0, no walls
          (the column ends here - there is no level 4)
```

The slope at (118,126) is the top step of the north slope and carries a
wall bit on its north face - the face the player has to cross.  The
target (118,125) has *no* level above its pavement, so the engine's first
case (the block above the target) does not apply: the second case does -
the target itself is there and it is not air, so the step up is allowed.

The rebuild used to stop the player at the wall of the ramp, because it
only knew the first case of the engine's rule: the target had no level
above it, so the rebuild treated the move as an ordinary one and honoured
the wall bit of the slope's own face.

### 18.5 Result

The ped walks up the slopes onto the platform (z = 5) and onto the field
(z = 6), and the railings and the platform edges still keep it where it
belongs.  The player also walks up the ramp of the `lorne2h` bonus stage
onto the pavement of the joint block (z = 4).  Tests: seven unit tests in
`src/map.rs` (step up, wall on the target above, wall below the step up,
lower step of a slope, the top step without a level above the target, a
step up without a target and the ramp of the bonus stage) and one against
the real `lorne2h` map in `src/map/tests.rs`.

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
* `src/game/gameplay.rs`: `load_map` hands the map's animations to the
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
angle) in `src/game/app.rs`.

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
* `src/game/gameplay.rs`: the fall frames (the local ped sprites 239..255) are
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
* `src/game/gameplay.rs`: the four standing, six walking and six running frames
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
looks at the key press events of the frame (`src/game/app.rs`:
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
* `src/game/gameplay.rs`: the 16 punch frames are decoded with the player's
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
from the modifiers (`dik_down` in `src/game/app.rs`).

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
* `src/game/gameplay.rs`: the level's script is read and its objects placed.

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
  before the health does, like in GTA San Andreas - but the accident takes
  it away, like in the original (§28.9).
* **Money** - the engine's score (`Player::AddScore_41DC40`); the rebuild
  never lets it go below zero.
* **Power-ups** - the timed power-ups the player has collected
  (`Player::powerups`, §28.9).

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

The text of the HUD is drawn with **font 1** of the style file of the
city (`wil`, `bil`, `ste`): the small font (12x25 pixels) that has the
lower case letters as well.  The other fonts of the city are the big
in-game font (font 0), the font of the cars (font 2) and the font of the
streets (font 5); the menu font of the front end is font 4 of
`fstyle.sty` (§33.5).

The style file of the city is shared with the fonts of the HUD, so the
data of the file is not copied (`MapRenderer::sty_file` is an
`Arc<StyFile>`).

The characters the font does not have - the infinity sign of the infinite
ammo, for example - are drawn with the fallback font of egui, so the text
never disappears.

### 28.4 The death and the hospital

The player dies when the health reaches zero.  The game then takes the
player to the hospital and puts them back on their feet:

* the **restart zones** of the GMP map are the hospitals.  They are the
  zones of the type 16 (`gmp_map_zone`), and the maps call them
  `restart1` … `restart6` (`wil`), `restart1` … `restart4` (`ste`) and
  `restart_game1` … `restart_game4` (`bil`).  `wil` has one for each of
  its six districts;
* the player is taken to the restart zone **nearest** to the place of the
  accident.  The spot inside the zone is the tile with a ground that is
  nearest to the middle of the zone; the pavement is preferred, so the
  player does not come back inside a building;
* the player comes back with a **full health**, **without the weapons**
  (the hospital takes them away) and **on foot**;
* the **armour and the power-ups are gone** too - in the original the
  armour is a power-up with a timer, so the accident takes it away
  (§28.9);
* the **clock of the day jumps forward by eight hours** - the hospital
  costs the player eight hours (§28.9);
* the **cars that were destroyed are back** - the level's parked cars are
  there again (§28.9);
* the player is **invulnerable for five seconds** - the world is still
  dangerous when they come back, so the hospital gives them a short grace
  period (§28.10).

The rebuild does not show the "WASTED!" message of the original yet, and
it does not play the sound of the death.  The message and the sound are
the text `WASTED!` and the sample of the original game - both are still
missing (see the notes §36.9).

The **missions and the kill frenzies do not fail yet**: the rebuild does
not run the level scripts (the script VM is not implemented), so there is
no mission to fail.  When the script VM comes, the death has to fail the
mission the player is on and the kill frenzy they are in - the two are
the next things to add (§28.9).

### 28.5 The fall hurts

A ped that falls from a height is hurt when it lands
(`Char::state_8_5520A0` ends the fall).  The engine's fall animation tells
how hard the landing was: the frames 10 to 13 are the "took damage" art
and the frames 14 to 16 are the "lethal fall" art (§22.3).  The damage
itself is not in the notes, so the rebuild picks its own numbers:

* a drop of up to **one tile** does no damage - the jump is about a tile
  high, so the jump and the kerbs never hurt;
* every tile over that costs **25 health**, so a drop of two tiles costs
  25 and a drop of four tiles costs 75;
* a drop of **five tiles or more is fatal** - the damage reaches the
  maximum health of 100.  That is the biggest fall a map can hold: the
  lowest ground is the street on the level 1 and the highest is the roof
  on the level 6 (the level 0 is the sea and the level 7 stays empty,
  see §28.6).

The **armour does not help** against a fall: the damage goes to the health
(`Player::take_fall_damage`), like the engine, where the armour is a
power-up and not a pool.

The height of the drop is the distance between the place the ped fell from
and the place it lands on.  The player remembers the height when the fall
starts (`Player::fall_start_z`), so a jump off a building is measured from
the roof and not from the middle of the jump.

### 28.6 The water

The map is a three dimensional array of blocks, 256 x 256 x 8.  Which of the
blocks are water is not a property of the map but of the **style file**: the
`SPEC` section of the style lists the **surface groups** of the tiles.

* The engine reads the section as a list of tile groups (`FUN_004c00a0`):
  the first list is the group 2, the second the group 3, ... the ninth the
  group 10.  Every list is a sequence of tile numbers (`u16`) that ends with
  a zero.
* The engine turns the lists into a table: it keeps the group of a tile at
  `style + 0x6c + tile * 4` (`FUN_004c0040`) and the ped looks the group of
  a tile up with `FUN_00462fd0`.
* The **group 4 is the water** in every style of the game:

  | Style | The tiles of the water |
  |---|---|
  | `wil.sty` | 608..619 |
  | `ste.sty` | 608..619, 670, 671 |
  | `bil.sty` | 608..619 |

  (`fstyle.sty` has no `SPEC` section at all.)

The ped asks for the group of the block it stands on: `FUN_00465650` gets
the block at the coordinate of the ped, reads its **lid tile** and returns
the group of that tile (`FUN_00462fd0`).  The ped keeps the group at
`ped + 0x254`, and the sound of the steps follows it (`FUN_0041b0d0`: the
groups 1 and 3, the groups 2 and 10, the groups 5, 6, 8 and 9 and the
group 7 have their own sound, the group 4 is the water).

The **level of the block does not matter**, only the tile of its lid:

* the sea of `wil` is on the level 0 (4942 blocks with the lid 608);
* the water of the bonus stage `lorne2h` is on the **level 1** (612 blocks
  with the lid 608).  The stage uses the style of the first city
  (`test1.seq`), so the tile 608 is the water there as well;
* `ste` has water on the levels 0 to 4 and `bil` on the levels 0 to 5.

The city therefore stands on the **level 1**: the streets of `wil` are the
level 1 blocks and the player starts at `z = 2.0` (§28.1).  The level 7 is
the roof of the map and must stay empty, so the highest ground of a map is
the level 6 (`z = 7.0`) and the lowest is the level 1 (`z = 2.0`).  The
player is not allowed out of the range 1..254 in x and y, so there is a one
block buffer of empty map all around the outside.

The official scripting reference describes the blocks of the level 0 in the
same way: they have a lid but no sides, they cannot be slopes and they are
automatically treated as water.  The engine does that with the tile groups,
so the rule holds on every level.

The rebuild drowns the player like this:

* `MapRenderer::is_water` asks for the block **one level below** the ped -
  `GetBlock(x, y, (zpos - 1).ToInt())`, and `zpos.ToInt()` when `zpos <= 0` -
  and looks at the **lid tile** of that block;
* the tile must be in the **water group** of the style *and* it must be a
  tile that the map **remaps**: `gtx_0x106C::IsRemappedWaterTile`
  (gtx_0x106C.hpp:214) wants the group 4 *and* `IsTileRemapped`
  (gtx_0x106C.cpp:272: `mTile->mTileMapping[tile_idx] != tile_idx`).  Only
  the tile animations (`ANIM` chunk, `TileAnim::ApplyCurrentFrame_5BC150`
  -> `gtx_0x106C::SetTileRemap_5AA930`) and the door pool remap tiles, so
  the **static** water of a style (the tiles 670 and 671 of `ste.sty`) does
  not drown in the engine - and the animated water does not drown while its
  first frame is shown, because that frame is the base tile itself;
* the **health goes to zero** - the water is an instant death
  (`Player::drown`).  The armour does not help against it either;
* the check runs on the logic tick, so it also catches a player who drives
  into the sea: the ped sits in the car and the position of the car is the
  position of the player.

A ped that walks over the edge of the street falls one tile into the sea
and drowns there; a player on a bridge over the sea is safe, because the
block below their feet is the bridge and not the sea below it.  A ped on
the **ramp into the sea** (a slope block with the water tile as its lid and
air below it) does not drown: the block one level below the ped is the air
under the ramp, not the water.  The rebuild used to ask for the block the
ped stood on and drowned the player on those ramps - the "death on a low
tile" of the bonus stage `ste` (the tiles (138,3), (165,3), (100,5) and
(100,6)).

The pedestrians of the city do not drown yet - the rebuild only checks the
player.

### 28.7 The bullets hit the player

The player is hit by the bullets like every pedestrian: the engine uses the
same path for the player and for the civilians
(`Ped::HandlePedHitByObject_45D000` → `Ped::TakeDamage_45CE50`), so the
picture of the player is the hit area and the damage is the same:

| Bullet model | Weapon | Damage |
|---|---|---|
| 265 (`pistol_bullet`) | pistol | 50 |
| other | any other bullet | 25 |

The rebuild hits the player like this:

* the bullet has to cross the **picture of the player**
  (`Player::current_sprite`), not a box around it: only the opaque pixels
  of the sprite are solid, the same way the pedestrians are hit (§34.5);
* the bullet has to be on the same **floor** as the player: its height is
  between the feet of the player and a tile above them;
* the whole path of the bullet is swept, not only the spot the bullet is
  on: the bullets move a fifth of a tile per tick and the player is
  smaller than that;
* the one that is met **first** along the path takes the hit - a bullet
  that crosses a pedestrian and the player takes the one it meets first;
* the **armour takes the damage first** and the health the rest
  (`Player::take_damage`), like in GTA San Andreas - the engine's armour
  is a power-up and not a pool (§28.1), so this is a rebuild extension;
* the player is **not hit by their own bullet**: the rocket launcher
  spawns its rocket on the spot of the player, so without this the player
  would shoot themselves in the back.

The death of the player is not a special case: the health goes to zero
and the next tick takes the player to the hospital (§28.4).

### 28.8 The car explodes and kills the player inside

The cars are hit by the bullets like the pedestrians and the player: the
car is a flat sprite in the ground plane (`Sprite::Draw_59EFF0`), so only
the opaque pixels of its picture are solid and the bullet has to cross it.

A car that is hit loses its health, and a car without health **explodes**.
The explosion kills the **player that is inside the car** - the car is the
worst place to be when it goes up.

The rebuild does this like this:

* every car has a **health pool** of 100 (`CAR_MAX_HEALTH`), the same scale
  as the health of a pedestrian.  The engine's cars have a damage value and
  burn when it is full, but the numbers are not in the notes, so the
  rebuild picks its own - the bullet does the same damage to the car as to
  a pedestrian (50 for the pistol bullet, 25 for the others);
* the bullets that hit the same car in the same tick add their damage up;
* the car **explodes** (`MapRenderer::damage_car`) and leaves the world:
  the engine leaves a burning wreck, but the rebuild has no wreck art yet;
* the player inside the car **dies** (`Player::kill`) - the health goes to
  zero and the next tick takes the player to the hospital (§28.4);
* the car index of the player shifts when a car in front of it is gone.

The **blast does not hurt anything else yet**: the pedestrians next to the
car and the player who stands beside it are safe.  That is the next thing
to add.

### 28.9 The death takes the pickups away

The accident takes the **pickups** away from the player.  In the original
the armour is a power-up with a timer (`Player::CollectPowerUp_564D60`:
`power_up_indices::Armor_3` sets a timer of 10), so every power-up the
player has is gone when they come back from the hospital.

The rebuild does this in `Player::revive`:

| Pickup | After the death |
|---|---|
| the health | full again (the hospital heals the player) |
| the armour | **gone** - it was a power-up |
| the weapons | **gone** - the hospital takes them away |
| the power-ups | **gone** - their timers are cleared (the ones that never wear off stay, §33.5) |
| the money | **stays** - the player did not spend it |
| the kill frenzies | stay - the rebuild does not have them yet |
| the GTA2 tokens | stay - the rebuild does not track them yet |

#### The power-ups

The power-ups are the objects **228 to 240**.  The official scripting guide
of the game (the Word document `notes/GTA2 Scripting.doc`) lists the
collect types, and the model of a collectable is its type plus 200:

| Model | Collect type | The effect |
|---|---|---|
| 228 | `COLLECT_28` - the multiplier | the score multiplier (not in the rebuild yet) |
| 229 | `COLLECT_29` - the life | an extra life (not in the rebuild yet) |
| 230 | `COLLECT_30` - the health | the health pool of the player |
| 231 | `COLLECT_31` - the armour | the armour pool of the player |
| 232 | `COLLECT_32` - the get out of jail free card | frees the player from the jail (not in the rebuild yet) |
| 233 | `COLLECT_33` - the police bribe | bribes the police (not in the rebuild yet) |
| 234 | `COLLECT_34` - the invulnerability | the health of the player does not change |
| 235 | `COLLECT_35` - the double damage | the bullets of the player do double damage |
| 236 | `COLLECT_36` - the double fire rate | the weapons of the player reload twice as fast |
| 237 | `COLLECT_37` - the electrify | not in the rebuild yet |
| 238 | `COLLECT_38` - the respect | not in the rebuild yet |
| 239 | `COLLECT_39` - the invisibility | the player is invisible (drawn grey) |
| 240 | `COLLECT_40` - the temporary gang powerup | the multiplayer only powerup |

The picture of the pickups confirms the list: the model 228 is a gold
multiplication sign, the model 233 a dollar sign (the bribe), the model
237 a lightning bolt (the electrify) and the models 241 to 244 are the
letters of the "collectable" letters.

The rebuild keeps the **timed** power-ups in `Player::powerups`
(`src/renderer/powerups.rs`): every one of them has a timer that counts
down, and the power-up is over when the timer is over.  The four effects
that the rebuild can show are the invulnerability (the health of the player
does not change), the double damage (the bullets of the player do twice the
damage), the double fire rate (the reload timer of the weapon is halved)
and the invisibility (the sprite of the player is drawn grey).

The **duration** is the rebuild's own: the engine keeps the durations in
its table of the power-up indices and the parameter of the pickup is the
index in that table.  The table is not in the notes yet, so every
power-up lasts 30 seconds in the rebuild (`POWERUP_DURATION`).

A power-up can also be **infinite**: it never wears off.  The cheat codes
of the game give the player such a power-up (§33.5), so the `PowerUps` of
the player has a flag for every power-up that is infinite
(`PowerUps::set_infinite`).

The power-ups are **not saved**: they wear off in half a minute, so a save
slot does not keep them.

#### The eight hours

The hospital costs the player **eight hours** of the day: the clock of the
game jumps forward by eight hours (480 minutes) when the player comes back
(`DEATH_HOURS`).  The clock wraps around, so a death at 23:00 brings the
player to 07:00.

#### The cars that were destroyed

A car that was destroyed (§28.8) is gone from the world, but the **level's
parked cars are back** when the player comes back from the hospital
(`MapRenderer::restore_destroyed_cars`): the rebuild keeps the destroyed
cars aside and puts them back with their health.  The **traffic cars are
not restored** - the traffic brings new ones.

### 28.10 The grace period after the respawn **[rebuild extension]**

The player comes back from the hospital into a world that is still
dangerous: the bullet that killed them may still be flying, the
pedestrians do not stop and the cars drive on.  The rebuild gives the
player a short **grace period**: for **five seconds** after the respawn
the attacks of the world do nothing (`RESPAWN_INVINCIBILITY`).

This is a **rebuild extension**.  The original game has no documented
grace period, and the notes have no field for one: the engine's player
structure (`Player::field_28_wasted_or_busted` and the power-up timers)
holds nothing that would protect a player who just came back.  Five
seconds is the rebuild's own choice - long enough to walk away from the
place of the accident, short enough that it does not matter.

The grace period is **not** the invulnerability power-up: the death takes
the power-ups away (§28.9), so the grace period is a field of its own
(`Player::respawn_invulnerability`) that the hospital fills and the logic
tick counts down.

What the grace period does:

| | during the grace period |
|---|---|
| the bullets of the pedestrians | do nothing |
| the explosions | do nothing |
| the explosion of the car the player is in | does not kill the player |
| the sea | **still kills** - the water is an instant death, not an attack |
| the falls | **still hurt** - the fall damage is the map, not an attack |

The `Player::is_invulnerable` method is the one that answers the question
for the attacks of the world: it is true while the invulnerability power-up
lasts and while the grace period has time left.

The **invulnerability power-up** is stronger than the grace period: the
health of the player does not change at all while it lasts, so the sea and
the falls cannot hurt the player either.  The cheat code `RSJABBER` gives
the player such a power-up that never wears off (§33.5).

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
| 3 | `shocker` (the electro gun) | 15 | `car_bomb` |
| 4 | `molotov` | 16 | `oil_stain` |
| 5 | `grenade` | 17 | `car_mines` |
| 6 | `shotgun` | 18 | `car_smg` |
| - | *the electro baton* (see below) | 19 | `tank_main_gun` |
| 8 | `flamethrower` | 20 | `fire_truck_gun` |
| 9 | `silence_smg` | 21 | `fire_truck_flamethrower` |
| 10 | `dual_pistol` | 22 | `army_gun_jeep` |
| 11 | `weapon_11` | 23 | `weapon_0x17` |

The weapons from `car_bomb` (15) on are the weapons of the vehicles
(`WeaponManager::is_car_weapon_433820`: `kind >= 15`); the ped carries the
first fifteen.

#### The electro gun and the electro baton

The number 3 is the **electro gun** - the engine calls it the `shocker`
(`Weapon::shocker_5E06B0` beams at the peds around the player), but the
game calls it the electro gun: that is the name in the GXT (the list of the
"House Of Guns": "Pistol", "S-Uzi Machine Gun", "Rocket Launcher",
**"ElectroGun"**, "Molotov Cocktails", "Grenades", "Shotgun",
"ElectroBaton", "Flamethrower", "Silenced S-Uzi Machine Gun", "Dual
Pistol") and it is the icon in the HUD, the user sprite 88 (78x40 px, the
virtual palette `sprite/1281`).

The number 7 was the **electro baton** (`weapon_type::electro_batton`) - a
legacy weapon the game never used:

* its icon is the user sprite 92 (71x11 px, the virtual palette
  `sprite/1285`),
* **no level places its pickup** - the weapon pickups are the models 200 to
  227 and the model 207 (the electro baton) is in none of the 87 level
  scripts, while the model 203 (the electro gun) is in `bil.scr`,
  `res-6p.scr` and `ste.scr`,
* the game never hands it out.

The rebuild has no electro baton: the number 7 is a hole in the weapon
list and the weapons after it keep their number of the engine, so the
icons and the save games stay right.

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
  name one (pistol 10, smg 10, rocket 5, electro gun 20, molotov 5, grenade
  5, shotgun 10, flamethrower 20, silenced smg 10, dual pistol 10).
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

The official scripting guide of the game (the Word document
`notes/GTA2 Scripting.doc`) names the collect types: the model of a
collectable is its type plus 200, so the model 200 is the pistol
(`COLLECT_00`), the model 230 is the health pickup (`COLLECT_30`) and the
model 235 is the double damage power-up (`COLLECT_35`).  The full list of
the power-ups is in §28.9.

For the **power-ups** the parameter is not the ammo: it is the index in
the table of the power-up indices of the engine (`power_up_indices`), and
the table holds the duration of every power-up.  The table is not in the
notes yet, so the rebuild picks its own duration (§28.9).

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
  shown as "K.F.".  The rebuild shows the infinity sign instead: the game
  font (`MicrogrammaD-Bold.ttf`) does not have the character U+221E, so the
  fallback font behind it draws it (§33.5).

The user sprites are part of the style file of the level (the `SPRB` user
range; in `wil.sty` the 173 user sprites start at the index 1193), so the
rebuild decodes the icon from the style file of the level it plays.

The rebuild draws the icon next to the clock with the clips underneath it,
as part of the San Andreas style HUD of the notes §28 - the original puts
the weapon in the bottom right corner.  The icon and its ammo are at the top
of the column and the bars and the money below them, so that nothing
overlaps; the name of the radio station is at the top left of the screen,
where it cannot sit on top of the weapon.

### 31.6 What is still missing

* The pickup animation of a weapon (the notes §29 and §30).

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
  three sprites - the tracer of 2x3 pixels.  The rebuild never shoots the
  bullet 277: the electro baton is a legacy weapon (§33.1).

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

* The muzzle flash (`gParticle_8_6FD5E8->GunMuzzelFlash_53E970`) and the
  sound of the shots are not in the rebuild.
* The bullets hit the pedestrians, the player and the cars (§28.7, §28.8).
  They do not hit the objects of the level script, and the explosions do
  not hurt anything around them yet.

### 33. Throwing and beaming: the molotov, the grenade and the electro gun **[implemented in gta2-manager-rs]**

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

### 33.2 The beam of the electro gun

`Weapon::shocker_5E06B0` chains the shock to the peds around the player
(`Weapon::ChainShockTargets_5DFB60`).

The rebuild gives the electro gun the firing mode `Firing::Beam`.

### 33.3 What is still missing

* The beam of the electro gun (`Weapon::DrawElectricArc_5DE910`) and the
  chain shock are computed for the targets - the pedestrians do not fight
  back yet, so the electro gun has no target to beam at.

### 33.4 A weapon without ammo is not carried

When firing drops the ammo of a weapon below one (`Weapon::HasAmmo_4A4F80`
- the ammo is counted in rounds, ten make a clip), the rebuild removes the
weapon from the list of the player's weapons, so it cannot be carried or
selected again until a pickup gives it ammo once more; the ped is unarmed
(`Player::GetCurrPlayerWeapon_5648F0`) when the emptied weapon was the one
in the hands.

### 33.5 The cheat codes **[rebuild extension]**

The original game has no cheat codes: the strings are not in the
executable (`gta2.exe`), so the codes below are the rebuild's own.

The codes are typed on the keyboard during the game.  The typed letters are
read from the egui key and text events (`game/cheats.rs`), the codes are
not case sensitive and they are matched in order: the letters of a code
have to follow each other, but a letter that does not fit any code only
starts the code over.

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

The maximum ammo is the capacity of the weapon (`max_ammo_capacity_5FF75C`):
99 clips for every weapon the ped can hold.  The weapons the engine never
hands out (the unnamed weapons 11 to 14) stay out of the player's list.

The infinite ammo is the engine's own value
(`Weapon::set_infinite_ammo_4A4F90` - 0xFFFF rounds).  The HUD shows the
infinity sign for such a weapon; the engine writes "K.F." there (§31.5).

The score is capped at $9,999,999 (`Player::score`): neither a cheat nor a
pickup can push it past the maximum.

#### The codes that change the world

Three of the codes change the dummy peds - the ordinary civilians that
spawn on the edges of the view (§34.4).  They are the codes of the original
game: the PC version of GTA2 expects them as the name of the player, so
they are not in the executable either - the strings of the other codes
(`GODOFGTA`, `IAMDAVEJ`, ...) are not in `gta2.exe` as well.  The rebuild
takes them from the manual of the game.

| code | graphic | remap | look |
|---|---|---|---|
| `BUCKFAST` | `civilian_0` (0) | 17 (`ped_remap_mugger`) | red shirt, white sleeves |
| `NEKKID` | `civilian_0` (0) | 26 | light skin, no clothes |
| `LASVEGAS` | `character_1` (158) | 12 (`ped_remap_elvis`) | white suit |

The remap is the palette of the ped, so it is the only thing that has to
change: the sprite of the ped is drawn with the palette of the remap.  The
remap 26 is the only one of the ped palettes that has no other colour
besides the skin tones - the shirt of the sprite is drawn with the colour
of the skin in it, so the ped looks naked.

The rebuild types the codes during the game, so they change the peds that
come after: the peds that are already on the screen keep their own look.
The code `NOMORECHEATING` undoes the codes that were entered before: the
dummy peds are ordinary again and the infinite ammo of `VOLTFEST` and
`FLAMEON` is taken away (the weapon is full instead).  The money the player
has earned stays - it may have been spent already.

#### The codes that give a power-up

Three of the codes give the player a power-up that never wears off.  They
are the codes of the original game: the PC version of GTA2 expects them as
the name of the player, so they are not in the executable either - the
strings of the other codes (`GODOFGTA`, `IAMDAVEJ`, ...) are not in
`gta2.exe` as well.  The rebuild takes them from the manual of the game.

| code | power-up | effect |
|---|---|---|
| `SCHURULZ` | the double damage (`COLLECT_35`, the model 235) | the bullets of the player do double damage |
| `RSJABBER` | the invulnerability (`COLLECT_34`, the model 234) | the health of the player does not change |
| `HUNSRUS` | the invisibility (`COLLECT_39`, the model 239) | the player is invisible |

A power-up of the game wears off after 30 seconds (`POWERUP_DURATION`,
§28.9).  A power-up of a cheat code does not wear off at all: the
`PowerUps` of the player has a flag for every power-up that is infinite
(`PowerUps::set_infinite`), so the power-up is active even when its timer
is over.

The power-up of the cheat codes stays on when the player goes to another
area (the player entity is built again for the new area) and when the
player comes back from the hospital (the death takes the power-ups away,
but not the ones that never wear off).  The code `NOMORECHEATING` takes the
power-ups away again.

The invulnerability does not only stop the bullets: the health of the
player does not change at all, so the water and the falls cannot hurt the
player either (§28.9).  The invisibility makes the player invisible: the
peds of the world do not notice them.  The rebuild has no hostile peds yet,
so only the look of the player changes - the sprite of the player is drawn
in grey instead of its own colours (`renderer/player/anim.rs`: `grey_pixels`).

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
that hit a ped damage it (`Ped::TakeDamage_45CE50`) and are removed.  The
damage depends on the bullet's object model:

| Bullet model | Weapon | Damage to ped |
|---|---|---|
| 265 (`pistol_bullet`) | pistol | 50 |
| other | any other bullet | 25 |

The hit area of a bullet is the **sprite of the pedestrian**, not a box
around it: the pedestrian is a flat sprite in the ground plane
(`Sprite::Draw_59EFF0`), its pixels are 1/64 of a tile and only the opaque
ones are solid.  The civilian sprites of the game are 14 to 22 pixels wide
and 10 to 22 pixels high - a quarter of a tile - and only about a third of
their area is opaque, so the picture of the pedestrian is a small blob with
the transparent space around it.

The whole path of the bullet is swept against the sprite, not only the spot
the bullet is on: the bullets move a fifth of a tile per tick (the rocket
four tenths) and the pedestrian is smaller than that, so a shot that flies
over a pedestrian would miss it without the sweep.  The bullet has to be on
the same floor as the pedestrian - its height is between the pedestrian's
feet and a tile above them.

The **player is hit the same way** - the picture of the player is the hit
area and the damage is the same (see §28.7).  The player is not hit by
their own bullet.  The **cars are hit** the same way and a car without
health explodes (§28.8).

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
* A cheat code can give the dummy peds another look (`BUCKFAST`, `NEKKID`,
  `LASVEGAS`, §33.5): the remap of the ped is taken from the cheat instead
  of the random one.  The kind of the ped stays a dummy, so the "one at a
  time" limits of the special peds are not affected.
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

The flags of a car model are two bytes.  `info_flags` holds the bits of the
engine's `car_info_flag` namespace (`Source/gtx_0x106C.hpp:77-89`):

| bit | name | what it means |
|---|---|---|
| 0x02 | `emergency` | the lights of a police car or an ambulance; these cars are kept out of the respray (`ScriptThread.cpp:4765`) |
| 0x04 | `roof_light` | a light on the roof of the car (`Car.hpp:885`) |
| 0x08 | `truck_cab` | the car can pull a trailer (`car_info::IsTruckCab`, 0x41FEA0) |
| 0x10 | `trailer` | the model is a trailer: it cannot be entered and it has a hitch point (`car_info::IsTrailer`, 0x41FF00) |
| 0x20 | `taxi_light` | the sign of a taxi (`Car.hpp:897`) |
| 0x40 | `bottom_roof_light` | a light at the bottom of the roof (`Car.hpp:903`) |
| 0x80 | `top_roof_lights` | the lights on the top of the roof (`Car.hpp:909`) |

`info_flags_2` holds the bits of `car_info_flag2` (`gtx_0x106C.hpp:92-99`):
`heavy` 0x01 (the car crushes the other cars, `car_info::IsHeavy`) and
`popup_headlights` 0x02 (`Car.hpp:879`).

The rebuild had the first four bits shifted by one (it used 0x01, 0x02, 0x04
and 0x08 for the emergency lights, the roof lights, the "for hire" lights and
the roof decal) and it did not know the taxi light, the two roof light bits
or the `info_flags_2` byte.  The bits have the names and the values of the
engine now (`CarInfoFlag`, `CarInfoFlag2` in `src/sty.rs`).

### 35.5 Entering a car

The player enters the car in front of him with the enter key
(`Player::HandleControls_5668D0` uses
`CarManager::GetNearestFrontVehicle_445210`).  A car can only be entered
when it is not a trailer: `Car::IsEnterable_445360` refuses a car whose
`info_flags` have the `trailer` bit (`Car::IsTrailerInfo_421640`).  The
container (the model 65) and the truck trailer (the model 66) have that bit
(0x11), the truck cabs (the models 63, 64) have the `truck_cab` bit and can
be entered.

A car that drives has a driver, and the player who gets into it takes the car
away from that driver: see §37.7.

### 35.6 What the rebuild implements

* The parked cars of the level script are parsed (`ScrFile::cars`), placed on
  the ground and drawn with their own sprite and their own remap.
* Every car model gets its own sprite through the counting scheme of
  `BuildCarInfoContainer_5AA9A0`; the rotation comes from the script in
  degrees.
* The cars block the player and the pedestrians: the collision box is the
  `CARI` `w`/`h` footprint.
* The enter key gets the player into the nearest car and out of it again;
  a trailer (the container) cannot be entered.  The doors of the car decide
  where the player steps out (§37.9), the ped climbs into the car and out of
  it (§37.22) and the door of the car opens when the player gets into it
  (§37.21).

Not implemented yet: the walk of the ped to the door of the car, the engine
sound, the trailers of the truck cabs and the traffic cars.

## 36. Collision, pushing and the jump **[reworked in gta2-manager-rs]**

### 36.1 The collision box sizes

The rebuild used a 0.8 × 0.8 tile box for both peds and the player.  That is
four times too big — the engine's dummy peds get a collision shape of
`gDummyW` × `gDummyW` tiles (`kFpPoint2_678488` = `Fix16(0xCCC, 0)` = 0.2)
and the player the same size (`gCharB4_WorldCollisionOffset_6FD8D8` = 0.2,
see `char.cpp` line 510).  Two peds bump into each other when their centres
are less than 0.2 tiles apart.

The rebuild's ped/player query (`ped_blocks_move_index`) was changed to use a
half extent of `PED_HALF_SIZE = 0.1` instead of 0.4.

### 36.1.1 The bullets hit the sprite, not a box

The bullet test (`bullet_hits_ped`) used a box of `PED_HALF_SIZE + 0.6` -
a box of 1.4 x 1.4 tiles around every pedestrian.  The reason was the
tunneling: the bullets move a fifth of a tile per tick and the pedestrians
are only a quarter of a tile wide, so a test of the bullet's spot alone
would let the shots fly through them.

The box was the wrong answer - the shots hit the empty space around the
pedestrians.  The rebuild now sweeps the **whole path** of the bullet
against the **sprite** of the pedestrian (`segment_hits_sprite` in
`src/renderer/mesh.rs`): the path is walked in half-pixel steps and the
pixel under every step is tested, so a shot hits exactly the picture the
player sees and nothing else.  The sweep keeps the shots hitting the
pedestrians they fly over.

The rotation is the inverse of the one the sprite is drawn with
(`sprite_world_corners`), so the hit area and the picture agree in every
direction - the test `the_sprite_hit_area_is_the_drawn_rectangle` checks
that against the corners of the drawn rectangle.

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
| bullet vs ped | the sprite of the ped | same | fixed in rework (§36.1.1) |

## 37. The traffic cars: roads, spawning and driving **[partly implemented in gta2-rs]**

The facts in this section come from the decompiled engine sources of the
public RE projects `CriminalRETeam/gta2_re` (the files `Source/Car.cpp`,
`Source/CarAI.cpp`, `Source/Fix16_Rect.cpp`, `Source/RouteFinder.cpp` and
`Source/map_0x370.cpp`, every function marked with the address it has in
the original `10.5.exe`) and `reG2-project/reG2`.  The rebuild follows
them; §37.6 says how far it has got.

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

The engine has two enums for the four directions and they number left and
right the other way round (`map_0x370.hpp`): `gmp_arrow_direction` has
`LEFT_3 = 3` and `RIGHT_4 = 4`, while `road_direction` has `right_3 = 3`
and `left_4 = 4`.  The *meanings* agree: the green right arrow (0x02) is
the direction `road_direction::right_3` (3) and the green left arrow
(0x01) is `road_direction::left_4` (4).  `Fix16_Rect::
EveryTileMatchesArrowType_59DFB0` makes that mapping explicit:

| `road_direction` | angle | green nibble that has to match |
|---|---|---|
| 1 = up | 180 | `0x04` (`green_up_4`) |
| 2 = down | 0 | `0x08` (`green_down_8`) |
| 3 = right | 90 | `0x02` (`green_right_2`) |
| 4 = left | 270 | `0x01` (`green_left_1`) |

The comparison is an **exact** one: the whole green nibble has to be equal
to the wanted arrow, so a tile with the green arrows "up and down" does not
match "up".  89.7 % of the 14 058 road blocks of `wil.gmp` at level 1 have
exactly one green arrow, which fits that rule.

`Map_0x370::GetArrowDirectionFromBlock_4E5FC0` returns the direction of a
block: it looks at the arrows in the order **right, down, left, up** and
takes the first one it finds.  It counts the red arrows as well
(`HasBlockDesiredArrow_588CA0` with the type `green_or_red_3`), and its
second argument flips the result: with `bDontFlip = true` the direction of
the arrow is returned, with `false` the opposite one.  The traffic AI
always asks with `true`.

### 37.2 The traffic spawner

`TrafficSpawner::GenerateTraffic_583670` runs once per tick and iterates the
player's cameras.  For every camera that follows something,
`MakeTrafficForCurrCamera_5832C0`:

1. refuses to spawn when 16 recycled cars exist
   (`field_28_recycled_cars + field_40_proto_recycled_cars != 16`);
2. computes a density scale from the camera's padded view bounds:
   `(width * height) / 86 * wanted_traffic_scale`, where the scale is 1.0 for
   no wanted level, 0.6 at police_3, 0.8 at police_2/fbi and 0.4 at
   swat/army.  The padded bounds are the view bounds plus three quarters of
   a tile on every side (`Camera::UpdateBoundaries_435B90`);
3. rolls `rng(5)` and walks the four edges of the view in the order of the
   rolled case.  Every case has its own order and its own side of the view
   (`field_8_spawn_side`, 0 or 1) to start on:

   | case | side | the edges it tries | the car of the camera |
   |---|---|---|---|
   | 0 | 1 | top, bottom, left, right | after the four edges |
   | 1 | 0 | bottom, left, right | before the top edge |
   | 2 | 1 | left, right | before the top and the bottom edge |
   | 3 | 0 | right | before the top, the bottom and the left edge |
   | 4 | 1 | - | before all four edges |

   The edges are the spawn types of `SpawnTrafficCar_582480`: 1 = top, 2 =
   bottom, 3 = right, 4 = left.  Every edge comes with the direction the
   car drives in: top = down, bottom = up, left = right, right = left.

   The **car of the camera** is the fallback
   `TrafficSpawner::SpawnTrafficCarFacing_583260`: it spawns a car on the
   edge of the view that is in the direction the camera looks
   (`Ang16::GetAngleFace(mCam->ComputeTargetFacingAngle())`, the same
   number for the edge and for the arrow).  The engine only uses it when the
   owner of the camera moves (`mCam->ReturnOwnerVelocity() > 0`) and the
   wanted level is below `cop_level_enum::police_3`
   (`Car.cpp:7142-7193`).

`SpawnTrafficCar_582480(spawn_type, arrow_direction, blocked_direction)`:

1. gives up when 16 recycled cars exist
   (`mRecycledCars + mProtoRecycledCars == 16`), the direction is the blocked
   one or spawning is blocked (`field_54_spawn_block > 0`);
2. takes the car model's collision box (`w`/`h` pixels through
   `PixelsToFix16`), swaps the width and the height for the horizontal
   directions (`SwapIf3or4_41FE40`) and scales them by 1.5 along the
   driving axis;
3. draws the roll that picks the lane of the car (`DAT_006FF8C4`, 0..99)
   **once**, before it walks along the edge;
4. starts 5 tiles outside the view edge (`kFpFive_6FF6D4`) and one tile
   before its first corner, and walks along the edge until
   `IsInsideCameraEdge_582360` says that it has left the view.  On the
   first side the walk stops one tile before the far corner of the view,
   on the second side one tile after it;
5. looks for a block whose surface is a road (type 1), that is not a
   gradient slope (`IsFlatRoadAt_583870`), and whose rectangle - the
   rectangle of the car itself - lies completely on tiles with the wanted
   arrow (`Fix16_Rect::EveryTileMatchesArrowType_59DFB0`);
6. counts the road lanes next to the tile: the two lanes towards the lower
   coordinates and the two towards the higher ones.  The lanes are the
   tiles of the road that lie side by side across it, and
   `GetLaneOffset_5838E0` gives their distance from the middle of the
   road: -2, -1, 0, +1 and +2 tiles;
7. picks the lane of the car from the speed band and the roll of step 3:
   a fast car takes the outer lane (when the roll is above 2), the middle of
   the road (the rolls 1 and 2) or the inner lane (the roll 0), a medium
   one the middle of the road (the rolls above 1) or the inner lane, and a
   slow one always the inner lane (`Car.cpp:7648-7688`).  The speed band
   comes from the top speed of the car model
   (`GetRandomTrafficSpeed_583750`): a top speed of 0.3 or more is fast
   (0.3 .. 0.4 tiles per
   logic tick), one of 0.2 or more is medium (0.2 .. 0.3) and everything
   below is slow (0.03 .. 0.2).  A car that stands on a road of a single
   tile gets the speed of a slow car (`GetRandomTrafficSpeed(0.03)`,
   `Car.cpp:7625`);
8. refuses to spawn when the zone's `car_density` is 0, when the model
   category is `k_traffic_none` or when the spawn rect is blocked
   (`CheckRectForCollisions_477F60`, `IsRectBlockedByMap_59DE80`,
   `RectOverlapsZone_59DF20`, `IsRectVisibleToAnyPlayer_4B9B10`; the zone
   type checked is `traffic_light`, type 2);
9. spawns the car with `CarManager::SpawnCarAtCorrectZ_WithScale(x, y,
   angle, model, 1.0)` at the tile centre (`floor(x) + 0.5`), gives it a
   random remap (`Car::AssignRandomRemap_43A7D0`, `num_remaps + 1` rolls
   including "no remap"), a driver ped (`Car::SpawnDriverPed`;
   `PedManager::CreateDummyDriver`: `dummy_driver_4`, in-car/driving,
   health 100, target door 0), AI control (`Car::InitCarAIControl_440590`),
   starts the engine and stores `max_speed` in `field_74_max_speed`.

There is **no roll that decides whether the car appears at all**: the number
the engine draws (`DAT_006FF8C4`) only picks the lane of the car.  A car
appears whenever the spawner finds a tile that fits.

The traffic cars are counted in two counters of the `CarManager`:
`mRecycledCars` (`car_kind::recycled_1`) and `mProtoRecycledCars`
(`car_kind::proto_recycled_2`).  A car that the player takes away from its
driver moves from the first counter to the second one
(`Car::MarkProtoRecycled`, `Car.cpp:6523`), and both counters count
against the limit of 16 cars (`CanAllocateCarOfKind`, `Car.cpp:1738`).

The model comes from `CarManager::SelectTrafficCarModel_444AB0`: the zone's
ratios pick good / bad / police / gang / average cars.  The lists are built
by `CarManager::DistributeCarsByRating_444980` from the `CARI` `rating`
byte - a rating below 10 is a "bad" car (added `rating % 10` times), 10..19
"average", 20..29 "good" and 99 keeps the model out of the traffic.

The same function computes the **spawn threshold** of the player: the car
density of the zone (0..1000) and the density scale of the view give a
number from 0 to 99, and `100 - density` is the number of ticks between two
cars (`Player::field_682_traffic_spawn_threshold`).  The counter
(`Player::field_680_traffic_spawn_counter`) grows every tick
(`Player::Service_5687F0`) and is reset when a car appears.

### 37.3 The driving AI

`Car::PoolUpdate_443170` calls `CarAI::AI_Service_453BB0` for every car
that has physics, an AI and a driver that is not the player:

* `AI_Service` reads the car's rotation into `field_10_angle`, turns it
  into a compass direction with `Ang16::GetAngleFace_4F78F0` and calls
  `UpdateDriving_453470`;
* `UpdateDriving` brakes when the AI is halted (`Car::DoBrake_43A950`,
  `Car::DoBrakeAndHandbrake_43A970`), otherwise it calls
  `UpdateDrivingAI_452DF0`;
* `UpdateDrivingAI` reads the block under the car, gets its arrow
  direction (`GetArrowDirectionFromBlock_4E5FC0`), scans ahead for
  obstacles (`ScanAheadForObstacles_452060`), handles collisions
  (`ManageCollisions_452A20`), optionally runs the chase state machine and
  then calls `ManageTrafficCarDirection_448CE0`;
* `ManageTrafficCarDirection` steers the car towards the arrow direction:
  it probes half a car length ahead, follows the green arrows, avoids the
  red ones and turns at junctions with
  `CarAI::TrySetTargetDirectionFromArrows_447D40` and
  `CarAI::GoToBlock_447CA0` (`PlanTurnAtNextJunction_447710`,
  `DoShortcutsUsingJunctions_447970`, `ChooseRandomTurn_4537D0`);
* the result is a set of inputs (gas, brake, left, right, handbrake) that
  the AI writes into the physics of the car (`mIsForwardGasOn`,
  `mIsFootBrakeOn`, `mIsCoasting`, `mIsHandBrakeOn`, `mTurnDirection`).
  The traffic AI does **not** use the input path of the player:
  `Car::HandleUserInput_4418D0` -> `CarPhysics::HandleUserInputs_55A860` is
  only called for the car of the player (`Player.cpp`) and for the cars of
  the scripts (`Car.cpp:2336`), because `HandleUserInputs` turns the brake
  into the reverse gear and the accelerator into the brake of a car that
  drives backwards.

The lane keeping is explicit: `CarAI::FollowRoadDirection_44A1F0` steers
towards the middle of the road - the lane centre is the 0.4..0.6 part of
the tile, with +-10 and +-4 degree thresholds - and
`CarAI::AlignToLaneCenter_44AF00` moves between the lanes.  It uses
`Car::CountConsecutiveArrowBlocks_4410D0`, which counts how many arrow
blocks lie ahead of the car in the direction of travel, to know when a lane
change is finished.

`FollowRoadDirection` has a quirk: the `lane_angle` and the `travel_angle`
of its branches are both the constant `kAng0`, and the arithmetic of
`Ang16` normalises into 0..1439, so the branches for the roads that drive
north and east always take the same turn (`TurnAntiClockwise`), whatever
the error of the heading of the car is.  The rebuild steers to the middle
of the lane the other way when the car is on the other side of it (the
car steers right when it is at 0.4 or less of the tile and left when it is
at 0.6 or more), which is what the branch means.  The rest of the sixteen
branches of the function (the four roads times the four directions of the
car, with the `mAngle > kAng45`, `kAng270` and `kAng180` tests and the
`bTurning` cases) is ported as it is.

The obstacles are found by probing: `ScanAheadForObstacles_452060` moves
the car's sprite forward (1.75 tiles ahead, and one tile ahead when nothing
is there; while the car turns it probes one tile in the direction of the
turn) and asks `gSpriteGrid_1->FindCollidingSpritePreferType` what is in the
way.  `CarAI::ReactToNearbyCar_451980`, `ReactToNearbyObject_451FA0`
(roadblock 21 and pedestrian crossing marker 122) and
`ReactToNearbyPed_451FF0` react to it: the car brakes, uses the handbrake
above a speed of 0.4 and honks (`Car::TryHonkHorn_4416D0`).

The speed control is at the end of `ScanAheadForObstacles_452060`: the car
accelerates below the speed it wants (`mMaxSpeed`, the band of
`GetRandomTrafficSpeed_583750`, 0.03 to 0.4 tiles per tick) and coasts
above it.  While one of the flags `0x80` (the car turns), `0x0100` (the car
changes its lane), `0x0400` (`bFlag10`, the direction assist) or `0x4000`
(`bTargetSetFromArrows`, the arrows of the road ask for a turn) is set, the
car is limited to the slow speed of 0.06 tiles per tick: it brakes with the
handbrake above 0.1, with the brake above 0.09 and coasts above the slow
speed.  `bFlag10` is set at the start of every
`ManageTrafficCarDirection_448CE0` and cleared only when the car points
exactly along the road and it is in the middle of its lane, so a car that
drives straight down an arrowed road is slow.

The coast of the engine is not a neutral state: it sets `mIsCoasting`, and
`CarPhysics::ApplyDriveForce_5615D0` sets the force of the wheel to zero
when it is set.  **A car that coasts cannot steer** - it keeps its speed and
its direction and slides out of its lane in every turn.  This is the reason
why the traffic of the original game drives slowly on the arrowed roads: it
is not only the limit of 0.06 tiles per tick, it is also the grip of the
tyres.

The flags of the turn of the engine are read the way the engine reads them:
`SetTurnLeft` is the flag of a turn to the *right* of the driver.
`PlanTurnAtNextJunction_447710` sets it for a car that drives north and
turns east (`CarAI.cpp:186`), and `TrySetTargetDirectionFromArrows_447D40`
reads the arrow on the right hand of the driver for it (`CarAI.cpp:425`).

The order of the steps of `UpdateDrivingAI_452DF0` matters: the car that
looks for the road is handled first, then the obstacles and the speed
control (which uses the flags of the last tick), then the collisions and
finally `ManageTrafficCarDirection_448CE0`, so the road has the last word
about the steering wheel.

The routes between the junctions come from a separate system,
`RouteFinder` (`Source/RouteFinder.cpp`): `Load_RGEN_588B30` reads the
junction graph of the city (the junctions and the horizontal and vertical
segments), `FindSegmentJunction_589000` and its two helpers find the
segments, `HasBlockDesiredArrow_588CA0` and
`HasBlockArrowInRoadDirection_588DE0` filter them by the arrow type, and
the search (`InitSearch_589480`, `ExpandNode_5899C0`,
`SearchToDest_589E20`, `StartRoute_58A190`) gives the list of junctions
that `CarAI` walks (`mRouteIdx`, `mRoutePos`).

The junction graph is **not** a separate file of the city: it is the `RGEN`
chunk of the `.gmp` file of the map.  `Map_0x370::load_rgen_4E94A0` reads
the chunk while it loads the map and hands it to
`RouteFinder::Load_RGEN_588B30`, which reads three arrays and three counts
out of it: 545 junctions of 16 bytes (0x2210), 545 horizontal and 545
vertical segments of 8 bytes (0x1108 each) and the three counts at 0x4420
(the junctions), 0x4422 (the horizontal segments) and 0x4424 (the vertical
segments).  The payload of the chunk is 0x4426 bytes and **every** map of
the game has it - there is no `.rgen` file in an official installation.
The walk over the junctions ends at the first one whose bounds are empty,
and the count of the chunk agrees with it (`wil.gmp`: 312 junctions, 366
horizontal and 365 vertical segments).

`CarAI::UpdateStateMachine_44E560` is the police / gang chase state
machine (follow behind, move left, alongside, ...) - it only runs for cars
that chase something and is not needed for ordinary traffic.  It turns the
ordinary traffic steering off (`sCurrCarAIAllowTrafficSteering`), so that
the two systems do not fight over the wheel.

The AI never reads the traffic lights.  `CarManager::mLightStateA` and
`mLightStateB` are toggled by `CarManager::ToggleTrafficLightState`
(`ToggleTrafficLightState_4C39F0`) but nothing reads them, and `CarAI`
does not know the phase of the light.  The cars stop for the roadblock and
for the pedestrian crossing marker, not for the colour of the light.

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
(`UpdateCarAndTrailerSpriteFromPhysics_5636C0`).  The order inside the step
is `HandleUserInputs_55A860`, `ApplyThrottleInput_562480`,
`ApplyBrakePhysics_5624F0`, `UpdateSteeringAngle_562560`,
`ComputeEngineTorque_561970`, `CalculateFrontWheelForce_561E50`,
`CalculateRearWheelForce_5620D0`, the accumulation of the forces
(`mForceAccum`, `mTorqueAccum`, `mLinearAccel`, `mAngularAccel`), the
gear dependent limit (`EnforceGearSensitiveMaxSpeed_562D00`) and
`ApplyMovementStep_560F20`.

The numbers of the simulation are **not** in the game files but in the
`.gci` file of the city (`data/nyc.gci`): every car model has its mass,
thrust, top speed, brake friction, steering and gear multipliers.  The
engine reads it with `CarInfoTable::LoadModelPhysics_4546D0` into
`ModelPhysics` (`mMass` 0x4, `mThrust` 0x24, `mMaxSpeed` 0x28,
`mAntiStrngth` 0x2C, `mGear1Multiplier` 0x34, ..., `mGear3Speed` 0x44;
the struct is 0x48 bytes).  The file is a tokenized text stream: the
engine reads it with `CarInfoTable::LoadFromGciFile_454A00` ->
`parse_gci_file_430A30` -> `ReadToken_430B10`, and the derived values
(wheel offsets, moment of inertia, centre of mass, half and fifth thrust,
the rear drive bias and the skid limits) are computed by
`ModelPhysics::ConvertMass_454680`, `CarInfoTable::ConvertAllMass_4549C0`,
`CarInfo_2C::CalculateCarInfo_4542A0` and
`CarInfoTable::CalculateAllCarInfo_454850`.  The top speed of the model is
what the traffic spawner uses to pick the speed band of a car.

The rebuild ports this step to `src/cars/physics.rs` (`CarInfo` for the
`CarInfo_2C`, `CarPhysics` for the simulation).  The differences are the
fixed point arithmetic (`Fix16` has 14 fractional bits, the rebuild computes
in `f32`), the angles (`Ang16` counts four units per degree, the rebuild
keeps the heading in degrees and the angles of the simulation in radians),
the separation of the centre of mass (`mCm1`) and the contact point
(`mCp1`), which the rebuild uses one point for, and the parts of the step
that need the map (the slopes, the air state, the collision sweep), which
are not part of the port yet.

### 37.5 The damage of the cars

The damage of a car is a 16 bit value and not a health of 100:
`Car::AccumulateDamage_43DA90` scales the incoming damage with the
`mAntiStrngth` of the model and clamps `mDamage` to 32000; `IsMaxDamage()`
is `mDamage == 32001`.  The thresholds are 16000 (a fire effect of size 1,
`mDamageLevel` 3), 25000 (a fire effect of size 2, `mDamageLevel` 4), 31500
(`Car::PrepareForExplosion_43C1C0`) and 32000
(`Car::HandleCarExplosion_43D840`).  A collision does
`Car::ApplyImpactDamage_43D5D0`, which is `damage * 200` scaled by the anti
strength, and `GetDamageFactorOnSpeed_439EE0` makes the impact depend on the
speed.  When the car explodes, `Car::KillContainedPeds_43DB80` kills the
driver and the passengers.

A car that is damaged enough does not keep its shape: `Car::
StartWreckCountdown_441380` starts a countdown of 50 ticks,
`Car::CountDownToWreck_441360` ticks it down and
`Car::TurnToWreck_4436A0` switches the sprite to the wreck model
(`pCarInfo->wreck + car_model_enum::WRECK0`).

The dents, the broken doors and the broken lights are **not** separate
sprites drawn on top of the car.  The style file has a `DELX` chunk (the
index) and a `DELS` chunk (the pixel data); the engine reads them with
`gtx_0x106C::load_delta_index_5AAD80` -> `load_delx_5AAB30` ->
`build_delta_container` and `gtx_0x106C::load_delta_store_5AADD0`, and
`DamageAreaFlags::ApplyDamageDeltas_48F820` merges the delta pixels into
the sprite mask (the deltas of the right hand side are applied mirrored).
The mask is cached by `SpriteMaskCache::FindCachedMask_48F600`.  The bits
that select the deltas are `CarDeltaBitsEnum` (`Source/enums.hpp:3-48`):
the four corners, the windshield, the brake lights, the headlights, the
roof lights and the four doors of each side (bits 0..31).

§37.17 has the details: the weapon table, the anti strength of the models
of `nyc.gci`, the places of the car that a crash marks, the place of the
fire and the layout of the two chunks.

### 37.6 What this means for the rebuild

Everything the traffic needs is already parsed: the map has the road blocks
and their arrows, the `CARI` chunk has the footprints, remaps and ratings,
and the zones carry `car_density` and the model ratios.  The parked cars
of the level script are already drawn and collide; the traffic adds a
movement model on top of them.

What the rebuild does today (see `docs/cars-traffic-plan.md` for the plan
of the rest):

* the traffic is spawned from the four edges of the view, five tiles
  outside it, in the order of the engine's five cases, with the engine's
  density formula and its spawn threshold (`src/renderer/traffic/spawn.rs`);
  the five cases also use the fallback of the engine, the car that drives in
  the direction the camera looks (`SpawnTrafficCarFacing_583260`), and the
  traffic cars are counted in the two counters of the engine
  (`mRecycledCars`, `mProtoRecycledCars`);
* the tiles of the car's rectangle have to carry the wanted green arrow,
  the whole green nibble has to be equal to it
  (`src/renderer/traffic/arrows.rs`);
* the car takes one of the five lanes of the road and gets a speed of the
  band of its top speed; per-model `mMaxSpeed`, `mThrust`, gear and handling
  values are read from `nyc.gci` (`ModelPhysics`), but only `mMaxSpeed`
  currently influences the traffic speed band;
* the traffic drives with the **physics of the car** and not with a
  kinematic movement: the AI writes the pedals and the steering wheel of
  the car (`src/renderer/traffic/ai.rs`), the physics of the car moves it
  (`src/cars/physics.rs`), the collision with the map and with the other
  cars stops it and the car that no player can see any more is recycled
  (`src/renderer/traffic/drive.rs`);
* the AI is a port of the engine's `CarAI`: the cardinal direction of the
  heading (`Ang16::GetAngleFace`), the arrows of the road in front of the
  car (`CheckRoadAhead_448770`, `TrySetTargetDirectionFromArrows_447D40`),
  the lane keeping (`ManageTrafficCarDirection_448CE0`, the lane centre is
  the 0.4..0.6 part of the tile), the obstacles in the way
  (`ScanAheadForObstacles_452060`, 1.75 and one tile ahead) and the speed
  control at the end of it (the flags `0x80`, `0x0100`, `0x0400` and
  `0x4000` limit the car to 0.06 tiles per tick);
* the traffic does **not** coast: the coast of the engine takes the grip of
  the tyres away (`ApplyDriveForce_5615D0`), so a car that coasts slides
  out of its lane in every turn.  The rebuild releases the accelerator
  instead and lets the drag of the car slow it down (§37.3);
* the turn of a traffic car starts before the corner, as far ahead of it as
  the radius of the turn of the car: the turn of the physics of the rebuild
  is much wider than the circle of the wheels of the car (the radius of the
  turn of the models of `nyc.gci` is between 0.6 and 2.9 tiles), so the
  radius is measured with the physics of the car when it is built
  (`CarPhysics::measure_turn_radius`).  The rebuild also keeps the lane of
  the turn and steers the car into it, where the engine ends the turn when
  the cardinal direction of the heading of the car is the direction it
  drives to (up to 45 degrees off);
* the obstacles are compared as rotated boxes (the separating axis
  theorem), like the engine compares the rotated shapes of the sprites
  (`FindCollidingSpritePreferType`);
* the camera of the car moves away from it when the car drives fast
  (`Camera::ApplyCarVelocityCameraOffset_436200`): above the speed of 1.5
  (0.094 tiles per tick) the camera is raised by the speed of the car and
  moves in front of it, along its velocity (`src/renderer/camera.rs`), with
  the smoothing of the engine (`SmoothApproach_4F7540` and
  `SmoothApproachClamped_4F75D0`);
* the route finder is a port of the engine's `RouteFinder`: the junction
  graph comes from the `RGEN` chunk of the map file
  (`src/map/parse.rs::parse_route_graph`), the search keeps the quirks of the
  engine (the cost is the cost of the parent plus the length of the link
  plus the distance to the destination, a junction is marked as visited
  when it enters the open list, the neighbours are tried in the order north,
  south, west, east) and the route of a car is stored in the order of the
  drive (`src/renderer/traffic/route.rs`);
* the traffic has its own random number stream, so that it does not change
  the behaviour of the pedestrians;
* the **physics of a car is ported** (`src/cars/physics.rs`): the state of
  the engine's `CarPhysics` and its step - the inputs of the driver, the
  throttle, the brake, the steering, the engine torque with the gears, the
  forces of the front and the rear wheel, the drag, the limit of the speed
  and the movement - run in `f32` tiles per logic tick.  The numbers come
  from the `ModelPhysics` of `nyc.gci` and from the footprint of the `CARI`
  section (`CarInfo_2C::CalculateCarInfo_4542A0`), and the player drives a
  parked car with it (`src/cars/player.rs`, `src/renderer/car.rs`);
* the player can **take a car away from its driver** (§37.7): the AI of the
  car is gone, the car keeps its speed and becomes the physics of the player,
  the driver gets out and runs away, and the player gets the score of the
  car.

What is still missing: real driver peds (the driver of a stolen car runs
away, but the drivers of the traffic cars are still only a record), the lane
change of the engine
(`DetectCarAhead_44D1D0`, `AlignToLaneCenter_44AF00`), the distance bands
and the heading tests of `ReactToNearbyCar_451980`, the objects of the map
(the roadblocks and the pedestrian crossing markers), the police and gang
cars (the chase state machine `UpdateStateMachine_44E560`), the traffic
lights and the engine sound.  The collision of the car with the **map** is
the test of the engine (§37.13): the collision shape of the car against the
faces of the blocks.  The collision between the **cars** is one way and uses
axis-aligned boxes: the car of the player stops the traffic, but the
traffic drives through the car of the player, because the rebuild does not
give the impulse to the other car.  The trailers are missing too.

The plan for all of this is in `docs/cars-traffic-plan.md`; the phases 3
to 7 of that plan are written against the functions of the decompiled
sources and name their addresses.  Two of the findings change the scope
of the plan:

* the original cars do **not** stop at a red light - the traffic lights
  are a rendering, a phase and a pedestrian crossing effect, and the AI
  reacts to the crossing marker and to the roadblocks (§37.3);
* the damage of a car is a value from 0 to 32000 with fixed thresholds,
  and the dents and the broken lights are pixel deltas of the style file
  and not overlay sprites (§37.5).

Two facts about the game data shape the rest of the plan:

* the junction graph of the `RouteFinder` is the **`RGEN` chunk of the
  `.gmp` file of the map**, not a separate file: the engine reads it while
  it loads the map (`Map_0x370::load_rgen_4E94A0` ->
  `RouteFinder::Load_RGEN_588B30`) and every shipped map has it (§37.3);
* the wreck models and the damage deltas of the cars live in the **style
  file** (`CARI.wreck`, the `DELX`/`DELS` chunks); both are already decoded
  by the STY viewer project, which is the reference for them.

### 37.7 Taking a car away from its driver

A car that drives has a driver, and the player who gets into it takes the car
away from that driver.  The engine does that in four steps.

**The car belongs to the player.**  `Car::AssignDriver` (`Car.cpp:4339`) calls
`SetDriver` and `InitCarAIControl`; `InitCarAIControl` (`Car.cpp:4272`)
allocates the AI of the car **only when the driver is not the player**
(`pDriver->GetPedType() != ped_type::player_2`).  `AssignDriver` then calls
`DeAllocateAI` (`Car.cpp:4345`) for the player, so the car has no AI any more:
the traffic AI of the car is gone the moment the player is its driver.  The
car keeps its physics, its place and its speed.

**The driver becomes a robbed driver.**  The animation of the ped that gets
into the car is in `char.cpp`: the frame 9 of the animation
`Char_Anim_state::Entering_Car_6` is the frame that steals the car, and it
looks at the driver of the car (`char.cpp:1035`).  A dummy driver
(`ped_ocupation_enum::dummy_driver_4`, the driver of the traffic cars) is
replaced by a new ped (`PedManager::SpawnRunAwayGuy`, `Char_Pool.cpp:949`)
with the occupation `robbed_driver_10` and the threat reaction
`threat_reaction_enum::run_away_3`; a real driver (`ped_ocupation_enum::
driver`) only changes its occupation.  `Ped::SpawnDriverRunAway`
(`Ped.cpp:1422`) does the same for the cars that have doors.

**The score.**  `Ped::EnterCarStateMachine` awards the score of the car when
the animation reaches the frame 4 (`Ped.cpp:9913`):
`PlayerScoreTracker::AwardCarHijackedScore` (`PlayerScoreTracker.cpp:954`)
takes the value of the model of the car from the `.gci` file
(`GetCarScoreValue`, `PlayerScoreTracker.cpp:400`: `mValue` of the model) and
adds it to the score of the player.  A car without a driver gives no score.

**The steering of the car changes.**  `CarPhysics::UpdateSteeringAngle`
(`CarPhysics.cpp:3407`) branches on `mpCar->mPedType != ped_type::player_2`:
the AI turns the wheels by the whole turn ratio of the model
(`GetTrailerAwareTurnRatio`), while the steering of the player gets weaker
with the speed (`speed_factor = 0.6 - speed²`, at least 0.25).

The car of the player is an obstacle for the traffic like every other car: the
traffic asks the sprite grid for the sprites in its way
(`ScanAheadForObstacles_452060`, `FindCollidingSpritePreferType`), and the car
of the player is a car sprite in the grid.

### 37.8 What the rebuild does with it

The rebuild takes the car away from its driver in
`MapRenderer::hijack_car` (`src/renderer/car.rs`), which
`MapRenderer::toggle_car` calls when the player gets into a car that drives:

* the traffic state of the car is dropped, so the traffic loop does not drive
  it any more and does not step its physics a second time (the engine frees
  the AI of the car, `Car::DeAllocateAI`);
* the dummy driver of the car is dropped (`Car::ClearDriver`);
* the physics of the car keeps its place, its heading and its speed, and
  becomes the physics of the player: the flag `player_driven` makes the
  steering get weaker with the speed
  (`CarPhysics::UpdateSteeringAngle_562560`);
* the driver gets out of the car and runs away from it: the rebuild spawns a
  pedestrian with the occupation `robbed_driver_10` and the threat reaction
  `run_away_3` (`PedManager::SpawnRunAwayGuy`), which runs away from the car
  until it is four tiles away from it;
* the player gets the score of the car: the value of the model in the `.gci`
  file (`PlayerScoreTracker::AwardCarHijackedScore`);
* the car of the player is an obstacle for the traffic, so the traffic brakes
  for it instead of driving into it.

A car that the player took is not the parked car of the level script: it is
not brought back when the player comes back from the hospital (the traffic
brings a new car instead).

### 37.9 The doors of the cars

The `CARI` section of the style file holds the doors of every car model:
after the number of the doors come the doors themselves, two bytes each -
the offset of the door in the frame of the car (`gtx_0x106C::
get_car_door_data`, `Source/gtx_0x106C.hpp:293`).  The offsets are sprite
pixels (`gPixelsToFix16`: a pixel is a 64th of a tile), the `x` of a door is
the side of the car (positive is the left side) and its `y` is the length of
the car (positive is the front).

The doors of the cars of `wil.sty`:

| model | width | doors (x, y in pixels) |
|---|---|---|
| 0 (alfa) | 32 | (16, 3), (-16, 3) |
| 3 (apc) | 48 | (23, 13), (-23, 13), (64, -43) |
| 9 (CAR9) | 34 | (17, 8), (-17, 8), (17, 6), (-17, -6) |
| 11 (BUS) | 40 | (84, 24), (-84, 24), (-84, -21) |
| 54 (TANK) | 40 | none |
| 59..61 (the train) | | none or two |
| 72..81 (the wrecks) | | none |

The engine has two functions for the place of a door:

* `Car::GetDoorWorldPos_43b420` uses the offset of the door as it is;
* `Car::GetDoorWorldPosition_43b5a0` (`Car.cpp:2809`) moves the offset first:
  an offset of a whole tile to the side is a door in the middle of the car
  (the boot of a car with three doors), so the engine brings it back to the
  middle (`x -= 1` or `x += 1`); then the door is moved away from the middle
  of the car: the door 0 gets 1/8 of a tile to the left, the doors 1 and 3
  get 1/8 of a tile to the right, and the door 2 gets 1/8 of a tile to the
  back when it is in the middle of the car.  The offset is then rotated with
  the heading of the car (`Ang16::RotateVector_41FC90`) and the place of the
  car is added to it.

The second function is the one the game uses: `Car::IsDoorAccessible_43AFE0`,
`Car::IsStoppedWithPavementAtDoor_43B140`, `Ped::ExitCarStateMachine_46C250`
and the animation of a ped that gets into a car all call it.

**Getting in.**  `Player::HandleControls_5668D0` looks for the car in front of
the player (`CarManager::GetNearestFrontVehicle_445210`) and sets the target
door to 0.  `Ped::EnterCarStateMachine_46BDC0` then asks
`Ped::FindUsableCarDoor_467090` for a door: the doors are tried from the
target door on and the first door that `Car::IsDoorAccessible_43AFE0` accepts
is used.  A door is accessible when

* the door is in the tile of the car or in a tile next to it
  (`PathFinder::TestMoveToAdjacentTile_5540E0`);
* the rectangle between the door and the middle of the car is not blocked by
  the map (`Fix16_Rect::IsRectBlockedByMap_59DE80`), does not hit a diagonal
  wall (`Map_0x370::RectHitsDiagonalWall`) and no other sprite stands in it
  (`SpriteGrid::CheckRectForCollisions_477F60`, the car itself excluded).

When no door is free, the player does not get into the car.

**Getting out.**  `Player::HandleControls_5668D0` only lets the player leave a
car that stands still (`Car::CanExitCar_43AF10` ->
`CarPhysics::IsNearlyStopped_5636E0`: the speed of the car is below 3/16 of
a tile per tick).  `Ped::ExitCarStateMachine_46C250` asks
`FindUsableCarDoor` for a door again: the pedestrian appears at the place of
the door, on the ground above the place of the car
(`Map_0x370::FindGroundZAboveCoord`), and turns with the car.  When no door
is free, the pedestrian appears in the middle of the car.

**The driver that gets out.**  When the player takes a car from its driver,
the driver is pulled out of the car (`Ped::PullDriverOutOfCarStateMachine_
46B2F0`): the engine looks for an accessible door and walks the driver to it.

### 37.10 What the rebuild does with the doors

The rebuild has the doors of the cars (`src/cars/doors.rs`):

* `door_offset` and `door_world_position` are the port of
  `Car::GetDoorWorldPosition_43b5a0`: the wrap of a door in the middle of the
  car, the move to the side of the car and the rotation with the heading of
  the car;
* `MapRenderer::car_door_positions` (`src/renderer/car.rs`) gives the places
  of the doors of a car in the world, `MapRenderer::door_is_accessible` is
  the port of `Car::IsDoorAccessible_43AFE0` and
  `MapRenderer::usable_car_door` the port of `FindUsableCarDoor`;
* the player steps out of the door of the car (`Ped::ExitCarStateMachine_46C250`)
  and stands on the ground there, and the driver of a car that the player took
  gets out of a door as well (`Ped::PullDriverOutOfCarStateMachine_46B2F0`);
* the player may not get into a car whose doors are all blocked, and may not
  leave a car that drives (`Car::CanExitCar_43AF10`).

The differences to the engine:

* the rebuild does not walk the player to the door: it puts the player into
  the car at once (the walk of the ped to the door is not implemented, the
  animation of the ped at the door of the car is, §37.22).  The door of the
  car opens when the player gets into it and closes again when the player is
  inside the car (§37.21);
* the check of the door uses the walls of the map and the other cars, not the
  full `IsRectBlockedByMap` port;
* a car whose model is not in the `CARI` section (a style file without car
  models) has no doors: the player gets into it and out of it as before.

### 37.11 The slopes and the height of a car

Besides the plane of a block, `CarPhysics` keeps a z simulation
(`mCp3`, `mZVel`, `mAirZVel`, `mSurfaceType`, `mCurrentSlopeLength`,
`mCurrentSlopeLeftTiles`, `mCurrentTileZ`, `mSbw`, `mTpa`; `mCp1` the
point in front of the middle of the car; `mCm1` its centre of mass).

**The surface type** (`car_surface_type`): `flat_surface_0`,
`slope_northwards_1`, `slope_southwards_2`, `slope_westwards_3`,
`slope_eastwards_4`, `no_block_5`, `air_surface_6`, `remapped_water_tile_7`, `water_surface_8`, `water_tile_9`.  Which way a slope rises is
`gmp_map_slope::mGradientDirection`; `mGradientSize` is 1, 2 or 8 steps
per tile; `mGradientLevel` which step of the slope a block is;
`Map_0x370::UpdateZFromSlopeAtCoord_4E5BF0` puts a point at `z` onto the
lid of a slope.  The rendered slopes of `map.rs` are `SlopeGradient`
(`lower`/`higher` at the low and high edges of the cell; `slope_gradient`
returns `None` for diagonal-wall and partial blocks); `slope_size_level`
returns `mGradientSize`/`mGradientLevel`.  A size-1 slope rises one tile
over its cell, a size-2 slope a half tile, a size-8 slope an eighth.

**Which surface.**  `CarPhysics::ProcessGroundCollisionAndSurfaceType_1315` runs after the movement: it checks `Map_0x370::IsZOnGround_4E4DB0`
and reads `Map_0x370::GetBlockSurfaceType_49EBE0` at
`mCp1.ToInt()`, `mCp3.ToInt()` (minus `kFpOne` when `mCp3.GetFracValue() == 0`); when nothing is under the car `mSurfaceType` becomes
`air_surface_6`, when `GetBlockSurfaceType` answers `no_block_5` the
previous type is kept; `mCurrentSlopeLength`, `mCurrentSlopeLeftTiles`,
`mCurrentTileZ` are set from the block.  When `IsZOnGround` is false,
the car's four corner `CheckCornerZCollisions` are pushed apart
(`ApplyImpulseWithTrailerRedirect`, 1/50 per corner), and a water tile
checks `Sprite::GetWaterCornerMask` for `water_surface_8`.  When in the
air `mAirZVel` (slowest `-kFP16Eighth`, `kFP16Eighth` = 1/8) is lowered
by `kFP16One64th` (1/64) per tick; `mAirZVel` otherwise keeps its value.

**Gravity on slopes.**  `CarPhysics::HandleGravityOnSlope_55AA00`, called
from `ApplyInputsAndIntegratePhysics_562F30` before `UpdateLinearAndAngularAccel`: on `mSurfaceType` `slope_northwards_1`,
`slope_southwards_2`, `slope_westwards_3`, `slope_eastwards_4`, when
`mCurrentSlopeLength == 1`, no `mIsFootBrakeOn`, no `mIsHandBrakeOn`,
not a train, a force `kFpPoint04` (`Fix16(0x28F,0)`, 0.04) in the
downhill direction - south (+y) on `slope_northwards_1`, north (-y) on
`slope_southwards_2`, east (+x) on `slope_westwards_3`, west (-x) on
`slope_eastwards_4`.  The force is `ApplyForceScaledByMass`; the
acceleration it makes is `kFpPoint04`.  `HandleGravityOnSlope` returns
at once when `mCurrentSlopeLength != 1` or braking.

**The z update.**  `CarPhysics::UpdateZPhysics_55AD90`, called from
`ApplyMovementStep_560F20`→`SyncZWithTrailer_55B3F0` with `dt = kFpOne`
(one logic tick; `sRemainingTimeStep` restores the saved `mZVel`,
`mAirZVel`, `mCp3`, `mCp1`, ...):

* `mSurfaceType == air_surface_6`: `mCp3` clamped to `kMaxZ`
  (`kFP16Eight - kFP16One64th`, 8 - 1/64); `map_z =
  FindGroundZBelowCoord(mCp1, mCp3 - kFP16One64th)`; `zpos = mCp3 +
  mAirZVel * dt`, stopped at `map_z`, clamped to `kMaxZ`.  `mAirZVel`
  output is `mZVel`, `mZVel /= dt`.
* `mSurfaceType == remapped_water_tile_7 / water_surface_8`: `zpos =
  mCp3`.
* otherwise `zpos = FindGroundZForCoord(mCp1)`; `kFP16Zero` and no block
  become `kFpOne`.  When `zpos >= mCp3 + kFP16Half` (half a tile): the
  car does not teleport up; unless on a slope inside its own level
  (`mSurfaceType` slope, `zpos.GetFracValue() != kFP16Zero`, `zpos <=
  mCp3 + kFpOne`), `zpos = FindGroundZBelowCoord(mCp1, zpos -
  kFP16One64th)`; when `zpos > mCp3`, `zpos =
  GetGroundZBelowCoord(mCp1, zpos - kFP16One64th)` if that is
  `> kFP16Zero`; `zpos >= mCp3 + kFpOne` resets `zpos = mCp3`.  When
  `zpos <= mCp3 - kFP16Half` (the ground drops half a tile) or
  `zpos < mCp3 && mSbw && mTpa`, `mAirZVel =
  ComputeSlopeCorrection(&out_y)`, `zpos = mCp3 + out_y`, `mAirZVel /=
  dt`, `zpos` clamped to `kMaxZ`.  Then `mZVel = zpos - mCp3`, `mCp3 =
  zpos`, `mZVel /= dt`.

**`ComputeSlopeCorrection_55AB50`.**  `sub_point = mCp1 - sCp1`, `x_val`
its x, `y_val` its y.  `slope_northwards_1`: `y_val = -y_val; x_val =
y_val`.  `slope_southwards_2`: `x_val = y_val`.  `slope_westwards_3`:
`x_val = -x_val`.  `slope_eastwards_4`: `x_val` unchanged.  Otherwise
out `kFP16Zero`, return `kFP16Zero`.  `slope_val`: `mCurrentSlopeLength == 1` `kFP16One`, `== 2` `kSlopeGradient2`, `== 8` `kSlopeGradient8`,
else `kFP16Zero`.  `lower = x_val * slope_val`.  When
`mCurrentSlopeLeftTiles == 0`, `lower > kFP16Zero`, and
`static_cast<u8>(mCp3.ToInt()) == mCurrentTileZ` or `mSbw && mTpa`:
`*pOutY = max(lower, kFpOne - mCp3.GetFracValue())`, return `lower`;
otherwise `*pOutY = lower`, return `lower`.  (Trailer
`Car_Door`/trailer cab checks on `lower` are not ported.)

**Map queries.**  `FindGroundZForCoord` returns the top of the highest
non-air block in the column, `UpdateZFromSlopeAtCoord` adjusts a slope
with `lower = max(lower, kFP16One64th)`, `lower + (higher-lower) *
t`; `FindGroundZBelowCoord_4E4D40` scans for the highest non-air block
at or below `z-1`, slope-adjusted; `GetGroundZBelowCoord_4E5030` as
`FindGroundZBelowCoord` but returns `kFP16Zero` when nothing is found;
`FindGroundZBelowCoord` returns `kFpOne` when nothing is found;
`FindGroundZForCoord` returns `kFP16Zero`.

**Rebuild port** (`src/cars/slope.rs`, `renderer/car.rs`, called from
`drive_player_car` and `renderer/traffic/drive.rs::move_traffic`, after
`CarPhysics::step`, which moved x/y and theta; the caller runs
`process_ground_collision_and_surface_type`, then `physics.step()`, then
`update_z_after_move`, which runs `update_z_physics` with `mSurfaceType`
from the start of the tick and `query` read at the place the car moved
to; `mAirZVel` output `air_z_vel`, `mZVel` output `z_vel`, `mCp3`
`CarPhysics::z`, synced with `ParkedCarSprite::z`):

* `CarSurfaceType`, `CarSurface`, `slope_gravity`, `compute_slope_correction`, `update_z_physics`, `ZQuery`, `ZUpdate`, `SLOPE_GRAVITY`,
  `ONE_64TH`, `FALL_SPEED_LIMIT`, `K_FP_POINT_HALF`, `K_FP_ONE`,
  `K_MAX_Z`, `SLOPE_GRADIENT_2` (internal), `SLOPE_GRADIENT_8`
  (internal);
* `query_car_surface`, `process_ground_collision_and_surface_type`,
  `update_z_after_move`, `is_z_on_ground`, `slope_kind`.

Differences to the engine (documented simplifications):

* no fixed point; `f32`;
* `mSbw`, `mTpa`, `mOilSpinDir`, `mBlockSpec`, `mAirZVel`-related
  corner pushes (`CheckCornerZCollisions`, `GetWaterCornerMask`), water
  tiles `remapped_water_tile_7` + `water_tile_9` (mapped to `Water`;
  `water_tile_9` reads `no_block` in `GetBlockSurfaceType` in the
  engine; `water_tile_9` stays `Flat` in the rebuild), trailer handling
  in `ComputeSlopeCorrection`, `SyncZWithTrailer`, trains
  (`UpdateRailwayZPositionThunk`, `IsTrainModel`);
* `mSurfaceType` is read at the start of the tick instead of at the end
  of the previous tick; `query.ground_z` etc. are read at the place the
  car moved to;
* `ComputeSlopeCorrection` `mCp3.ToInt()` check uses `floor`; no
  `kFpOne` clamp of `mCp3` output except `kMaxZ`;
* `FindGroundZBelowCoord` / `GetGroundZBelowCoord` reads are simplified
  (scan `block_at`, `walkable_top`, `slope_gradient`, slope
  `relative.max(kFP16One64th)`, `mCp3`-independent); `IsZOnGround`
  checks `block_at(z-1)` non-air, `z == kFpOne`, `walkable_top == z`
  instead of `CheckCornerZCollisions`;
* collision restores `x`, `y`, `linvel`, `ang_vel` but not `mCp3`.

### 37.12 Arrow-steer assist

`CarPhysics::ApplyArrowSteerAssist_5626F0`, called in states 1 and 2
after `EnforceGearSensitiveMaxSpeed` (and `Field40Add`, which does
nothing for the player) before `ApplyMovementStep`, when:

* `mBf24::bArrowSteerAssist` or no `CarAI` (`pAi`);
* `mPointingAngRad == kFP16Zero`;
* `IsGasPedalPressedEnough` - `mGasPedal >= kFP16Two` (`MinGasPedal
  Pressure`; `kFP16Two` = 2; the player; nothing for AI which needs
  `mGasPedal >= kFP16Zero`);
* `IsVelocityAlignedWithHeading_40F840`;
* `mLinvel1` not null;
* `mOilSpinDir == 0`;
* `Map_0x370::GetBlock(mCp1.x.ToInt(), mCp1.y.ToInt(), (mCp3 - kFpOne).
  ToInt())` is not null, `GET_BLOCK_TYPE(mSlopeType) == ROAD`
  (`block_type::road_1`), and
  * `mArrows & block_arrow::horizontal_mask` (0x33, `green_left_1` /
    `green_right_2` / `red_left_10` / `red_right_20`; left or right):
    * `kAngFix16QuarterCircle - kAngFix16TwentyFiveDegrees < theta_fp <
      kAngFix16QuarterCircle + kAngFix16TwentyFiveDegrees` →
      `gArrowSteerAngVel = kAngFix16QuarterCircle - theta_fp`
    * `kAngFix16ThreeQuarterCircle - kAngFix16TwentyFiveDegrees <
      theta_fp < kAngFix16ThreeQuarterCircle + kAngFix16TwentyFive
      Degrees` → `gArrowSteerAngVel = kAngFix16ThreeQuarterCircle -
      theta_fp`
  * else `mArrows & block_arrow::vertical_mask` (0xCC; up or down):
    * `kAngFix16HalfCircle - kAngFix16TwentyFiveDegrees < theta_fp <
      kAngFix16HalfCircle + kAngFix16TwentyFiveDegrees` →
      `gArrowSteerAngVel = kAngFix16HalfCircle - theta_fp`
    * `theta_fp > kAngFix16FullCircle - kAngFix16TwentyFiveDegrees` →
      `gArrowSteerAngVel = kAngFix16FullCircle - theta_fp`
    * `theta_fp < kAngFix16TwentyFiveDegrees` → `gArrowSteerAngVel =
      -theta_fp`

`theta_fp = Ang16::Ang16_to_Fix16(mTheta)`.  `kAngFix16OneDegree` =
1° in radians, `kAngFix16TwentyFiveDegrees` = 25°, `kAngFix16Quarter
Circle` = 90°, `kAngFix16HalfCircle` = 180°, `kAngFix16ThreeQuarter
Circle` = 270°, `kAngFix16FullCircle` = 360°.  When `gArrowSteerAngVel`
`!= kFP16Zero`, clamp its magnitude to `Car::GetMaxTurnRate`:
`kFpPoint26 * Car::GetCarLinearSpeed` (0x10A4 / 16384; 0.26) when
`gtx_0x106C->get_car_info(mCarInfoIdx)->h <= 64`, else `kFpPoint13 *
Car::GetCarLinearSpeed` (0x852 / 16384; 0.13); `Car::GetCarLinearSpeed`
is `mLinvel1` length; then `mAngVelRad += gArrowSteerAngVel`.  `h` /
`w` are `CARI` (`gtx_0x106C::car_info`); `block_arrow` `green_*` /
`red_*` `horizontal_mask` / `vertical_mask` (`map_0x370.hpp:22`).
`gArrowSteerAngVel` (0x6FE0B0) is global, reset each call; a HUD
"snap" message is not ported.  `mCp1` is `mCm1 + rotated
(-mCenterOfMassOffset)`.

**Rebuild port** (`renderer::car::arrow_steer_ang_vel`,
`CarPhysics::step_with_arrow_steer_assist`, `renderer::traffic::drive::
move_traffic`): traffic `arrow_steer_assist = true`, `mOilSpinDir`
false; `car_height_px` = `CARI::h`; `mPointingAngRad`, `mGasPedal`,
`mTheta`, `mAngVelRad`, `mLinvel1`, `mCp3` read from `CarPhysics`;
`f32` radians; `BLOCK_ARROW_LEFT` 0x1 etc. (`renderer::traffic::
arrows`) match `block_arrow`.  The scan `(mCp3 - kFpOne).floor()`.

**The player-driven car (`renderer::car::drive_player_car`) uses plain
`CarPhysics::step`, not arrow-steer assist**: the car of the player is
not held to roads or arrow markers; it keeps complete freedom.  Only
traffic cars use `ApplyArrowSteerAssist`.  *(User-tested 2026-12-12:
arrow correction interferes with driving; arrow-steer does not apply to
a car the player drives.)*

### 37.13 The collision of a car with the map

**The engine's rule.**  A car is a sprite, and the sprite asks the map
whether it may move: `Sprite::CheckSpriteMovementRegion_5A2500`
(sprite.cpp:2198) -> `Map_0x370::IsMovementRegionBlocked_4E4460` ->
`Map_0x370::IsTileBlockedForSprite_4E1E00` (map_0x370.cpp:1860).  The
collision **level** of the car is `mZpos.ToInt()` - the level the height of
the car is in - and the face mask of the car is `gFaceCollisionMask` =
1024 = `block_face::wall` (0x400).  The bits 0x1000 (`flat`) and 0x800
(`bullet_wall`) do not stop a car.

**The shape of the car is a rectangle, the faces of the map are lines.**
The corners of the collision shape of the sprite are rotated with its
heading (`SpriteShape::UpdateRotatedBoundingBox_5A3550`, sprite.cpp:2500;
`Fix16_Point::RotateByAngle`: `x' = x cos + y sin`, `y' = -x sin + y cos`),
and the shape is tested against the faces of the blocks:

* a **horizontal** face (the north and the south face of a block) is a
  horizontal line: `Sprite::CheckBBoxScanlineIntersection_5A0970`
  (sprite.cpp:1740) asks the four edges of the shape for their
  intersection with it (`ComputeScanlineIntersectionY`, sprite.cpp:436);
* a **vertical** face (the west and the east face of a block) is a vertical
  line: `Sprite::HitTestVerticalLine_5A0EF0` (sprite.cpp:1838) does the
  same (`ComputeScanlineIntersectionX`, sprite.cpp:472).

So a car that drives along a wall hits it with its **side** and not only
with its four corners - this is what the rebuild was missing.

**The region of the car.**  The bounding box of the rotated shape is the
region of the car (`SpriteShape::SetCurrentRect_5A4D90`, sprite.cpp:2628 ->
`Fix16_Rect::DoSetCurrentRect`, Fix16_Rect.cpp:19: the bounds of the shape
rounded down into the globals `gSpriteGrid_left`, `gSpriteGrid_right`,
`gSpriteGrid_top` and `gSpriteGrid_bottom`).
`Map_0x370::IsMovementRegionBlocked_4E4460` (map_0x370.cpp:2255) asks
`IsTileBlockedForSprite_4E1E00` about

* the tile the car is in, with the region `tile_x - 1 .. tile_x + 1` (the
  width) or `tile_y - 1 .. tile_y + 1` (the length), when the car is wide
  or long;
* the tile at the edge of the region (the east, the west, the south or the
  north edge), with the level of that edge - the level the neighbour of the
  top step of a slope is looked up (`sEastTileZ`, `sWestTileZ`,
  `sSouthTileZ`, `sNorthTileZ`, the statics of map_0x370.cpp);
* the tile the car is in, with the whole region, when the car is small.

`Map_0x370::IsTileBlockedForSprite_4E1E00` looks at the **destination**
tile and at its **neighbours**, and it has three rules for the slopes that
the rebuild did not know:

* the face of the **top step** of a slope (the gradient level 0) on its
  **high side** is the face of the block **above** the slope - the face of
  the slope itself is ignored;
* the faces **across** the gradient never block: the north and south faces
  of an east/west slope and the east and west faces of a north/south slope;
* the neighbour on the high side of a top step is looked up **one level
  higher** than the level of the car.

The diagonal neighbours are the corners of the region: the north west,
north east, south west and south east blocks are only asked when both of
the region conditions hold (`sWestTileZ <= sNorthTileZ` and the like), and
they are looked up at the higher of the two levels.

`Map_0x370::GetEffectiveBlock_4DFE60` (map_0x370.cpp:794) answers the
lookup: a **partial** block (the slope bits 0xD4..=0xF4) is air for the
collision, a **tridiagonal** block (the slope bits 0xC4..=0xD0) is a
**solid** block (all of its faces are walls, the engine's `sBlockInfo2`).

**A car in the air** is tested against every wall of the area around it:
`Map_0x370::IsTileBlockedForSprite_4E1E00` asks
`Map_0x370::SpriteHitsBlockFacesInArea_4E1A30` (map_0x370.cpp:1779) when
the car is not on the ground (`Map_0x370::IsZOnGround_4E4DB0`,
map_0x370.cpp:2771) and not on a gradient slope
(`Map_0x370::IsGradientSlopeAt`, map_0x370.hpp:740).

**The order of the tick.**  The engine moves the car and updates its
height **before** it tests the collision:
`CarPhysics::ApplyMovementStep_2895` (CarPhysics.cpp:2895) moves x and y
and calls `UpdateZPhysics_55AD90`, and only then comes
`CarPhysics::SweepTestMovementForCollision` (CarPhysics.cpp:1485).  The
walls are therefore the walls of the level the car is in **after** the
move, and the car is tested at its new place.

The case of the bonus stage `ste` that the user found: the ramp at
(179,243) is an east gradient of size 2 on the level 1 (the gradient level
0, so it is the top step).  Its own high side (the east face) carries the
wall bit, but the block **above** it (the level 2) has no wall on that
face, so the engine lets the car descend the ramp - the rebuild stopped the
car there.

**The rebuild** (`src/renderer/car_collision.rs`): the port of
`IsMovementRegionBlocked_4E4460`, `IsTileBlockedForSprite_4E1E00` and
`SpriteHitsBlockFacesInArea_4E1A30`, with the rotated corners of the car
(`renderer::car::CarBox::world_corners`) tested against the faces of the
blocks (`hits_horizontal`, `hits_vertical`), the blocks of the map read as
the collision sees them (`GmpMap::effective_block`, the port of
`GetEffectiveBlock_4DFE60`) and the gradient of a block
(`map::block_gradient`).  The module is called from
`renderer::car::car_collision_blocks` for the car of the player and for the
traffic, after the height of the car was updated
(`renderer::car::update_z_after_move`).

**The car under a deck.**  The engine only looks at the **wall bits** of
the faces, so a car can drive into a block without walls - and then it is
*under the deck*: `CarPhysics::UpdateZPhysics_55AD90` keeps the height of
the car when the ground above it is more than `kFP16Half` (half a tile)
higher (`zpos >= mCp3 + kFP16Half` does not lift the car), so the car
drives on under the deck.

The engine does **not** know whether the block under the car has a **lid
tile**: the tile is only drawn, the collision of the car only looks at the
wall bits (`IsTileBlockedForSprite_4E1E00` with the mask 1024) and the
height of the car follows the ground (`FindGroundZForCoord` ignores the
lid tile as well).  A road that runs under another road is therefore a
road the car drives on.

The user found this on the bonus stage `ste`: at (115,217) and at
(130,240) a road of the level 1 (the top at z=2.0) runs under a road of
the level 2 (the top at z=3.0).  The block under the car has no lid tile
there - the road above it is drawn over it - and the rebuild stopped the
car with its rule of the **floor** (`renderer::car_collision::car_without_floor`,
`renderer::car::car_under_map`).  The rule is not in the engine and is
gone: the car drives under the over-road.

The same is true of the tunnel under the road of the row y=242..243: the
field of the level 0 (the top at z=1.0) runs under the road of the level 1
and the block at (129,242) has no lid tile, so the car drove on in the
tunnel.

The same is true of the railway at (120,136): the tracks are a tile of
their own (the level 2, the top at z=3.0) and the railway runs on the
deck above them (the level 3, the top at z=4.0, the flat bit 0x1000 but
no wall bit), so the car drives south into the railway, down the ramp at
(120,140) into the tunnel (the level 1, the top at z=2.0) and out at
z=1.0.  The rebuild had stopped the car at y=137.5 with the rule of the
floor; the engine drives it through the tunnel.

**The rebuild** (`src/renderer/car.rs::drive_player_car`,
`src/renderer/traffic/drive.rs::move_traffic`): the car is stopped by the
collision with the walls of the map and with the other cars only.  The
height of the car is updated first (`update_z_after_move`), so the walls
are the walls of the level the car is in after the move.

### 37.14 The emergency radio

The police cars and the other emergency vehicles of the engine do not have
a radio station: they have the **emergency channel**.

* `sound_obj::IsPoliceOrServiceVehicle_57F090` (sound_obj.cpp:7917) is
  true for the models `apc` 3, `COPCAR` 12, `FIRETRUK` 17, `GUNJEEP` 22,
  `JEEP` 30, `MEDICAR` 34, `SWATVAN` 52, `TANK` 54 and `EDSELFBI` 84.
* `sound_obj::ChooseRadioEmitterForVehicle_57E6C0` (sound_obj.cpp:7448)
  sets `mMainVariant = 0` and `mActiveEmitterIdx[0] = 101` for them.
* `cSampleManager::PlayVocal` (cSampleManager.cpp:947) builds the name of
  the sample: `GTAudio\` + the number + ("A" when it is **not** the main
  variant) + ".WAV".  The channel 101 is not the main variant, so the
  sample is `GTAudio\101A.wav` (the file in the shipped data is
  `GTAudio/101a.wav`).
* `sound_obj::CycleRadioStation` (sound_obj.cpp:7831) refuses to change the
  station in those cars.
* The channel 101 plays with a fixed radio volume of 115.

**The rebuild** (`src/cars/models.rs`: `is_police_or_service_vehicle`;
`src/game/audio.rs`: `EMERGENCY_RADIO_CHANNEL` = 101, `EMERGENCY_RADIO_FILE`
= "101a.wav", `EMERGENCY_RADIO_NAME` = "Emergency radio",
`player_car_is_emergency`, `emergency_radio_path`, `start_emergency_radio`):
the car of the player plays the emergency channel instead of a station, the
button that changes the station does nothing in it, and the HUD shows the
name of the emergency radio.

### 37.15 The crew of the emergency vehicles

The engine puts the right ped into the emergency vehicles:

* the police (`Police::SpawnCrewInCar`): the occupation `police`
  (`ped_ocupation_enum::police` = 24) and `mThreatReaction =
  react_as_emergency_1`;
* the fire brigade (`Firefighters.cpp:171`): the occupation `fireman` = 38;
  the engine sets only the occupation and leaves the art of the ped at its
  default - the rebuild gives the ped the remap of the engine
  (`ped_remap_enum::ped_remap_fireman` = 14), so the player sees a fireman
  (a rebuild extension);
* the ambulance (`AmbulanceService.cpp:318`): the occupation `paramedic_23`
  = 23, the remap `ped_remap_medic` and the graphic `civilian_0`;
* the FBI crew: the remap `ped_remap_zaibatsu` (8) and the graphic
  `character_1`;
* the driver of a stolen APC, JEEP or TANK: the graphic `cop_2` and the
  remap `ped_remap_army`.

The remaps are `blue_police` 0, `army` 4, `zaibatsu` 8, `fireman` 14 and
`medic` 16; the occupations are `paramedic_23` 23, `police` 24, `swat` 25,
`fbi` 26, `army_army` 27, `tank_driver` 36 and `fireman` 38.

**The rebuild** (`src/renderer/peds.rs`: `PedKind::Emergency`,
`EmergencyOccupant::{Cop,Fireman,Paramedic,Army,Fbi}`,
`emergency_occupant(model)`, `spawn_robbed_driver`): the driver that the
player takes out of an emergency vehicle is the crew of that vehicle - a
cop out of the police car, a fireman out of the fire truck and a paramedic
out of the ambulance.

### 37.16 The glitches of the bonus stage `ste`

The user tested the bonus stage `ste` and found four places where the car
of the player (and the traffic cars) did not behave like in the game:

1. the car **struggled on the ramp** at (117,129) - it could not get down
   the ramp to the west;
2. the car **jumped off the high ramp** at (121,150), went through the
   **wall of the building** at (122,158) and ended up **under the map**;
3. the cars could get **partly inside a wall** - and under the map with it;
4. the car got **stuck under the pedestrian bridge** at (118,186) - the
   bridge is one level higher and the car fits below it; the traffic cars
   were stuck there as well.

After the first round the user found two more places, both of them a road
that runs under another road: the car could not drive south under the
over-road at (115,217) and it could not drive to (130,242).  The cause was
the rule of the floor (§37.13), which is not in the engine.

All the glitches had the same two causes.

**The corner check was not the shape of the car.**  The rebuild moved the
four corners of the car from their old place to their new place and asked
the map whether the line between them crossed a wall.  The engine tests
the **whole** collision shape of the car against the faces of the map
(§37.13), so a car that drives along a wall hits it with its side and a
car that drives into a wall stops **before** it is inside it.  The rebuild
now ports the engine's test: the rotated rectangle of the car is tested
against the horizontal and the vertical faces of the blocks
(`renderer::car_collision`).

**The order of the tick was wrong.**  The rebuild tested the collision
with the height the car had **before** the move and updated the height
afterwards.  The engine moves the car, updates its height
(`UpdateZPhysics_55AD90`) and only then tests the collision, so the car is
tested against the walls of the level it is in after the move.  A car that
comes down from the high ramp in the air is therefore tested against the
walls of the level it falls into - the wall of the building at (122,158)
stops it.

The rule of the "solid ceiling" was replaced by the rule of the floor: the
car had to have a **floor** under its wheels - the block it stands on had
to have a lid tile.  That rule was too coarse in the other direction: it
stopped the car under the **over-roads** of the stage, where a road of the
level 1 runs under a road of the level 2 (at (115,217) and at (130,240)).
The engine has no such rule (§37.13): the tile is only drawn, the
collision only looks at the wall bits and the height of the car follows
the ground.  The rule of the floor is gone; the car drives under the
over-road and through the tunnel under the railway.

The regressions of the four places are in `src/renderer/slope_tests.rs`:
`the_car_drives_down_the_ramp_at_117_129`,
`the_car_does_not_drive_through_the_building_wall`,
`the_car_drives_under_the_footbridge`,
`the_car_drives_through_the_tunnel_under_the_railway`,
`the_car_drives_under_the_over_road_at_115_217`,
`the_car_drives_under_the_over_road_at_130_240`,
`the_car_drives_in_the_tunnel_under_the_road_at_130_242` and
`the_car_does_not_get_partly_inside_a_wall` (the nose of the car stops at
the line of the wall, it does not cross it).

### 37.17 The damage of the cars, in detail

This section collects the facts of the damage of the cars that the rebuild
needs; §37.5 has the short version.  The paths are relative to the root of
`reG2`.

#### The damage value

`Car::AccumulateDamage_43DA90` (`Source/Car.cpp:3689`) is the only place
where the damage of a car grows:

```
damage = floor(mAntiStrngth * Fix16(incoming_damage));
if (damage == 0 && mAntiStrngth != 0) damage = 1;
mDamage += damage;
if (mDamage < 0 || mDamage > 32000) mDamage = 32000;
```

The stages of the fire follow the damage:

| the damage | what happens |
|---|---|
| 16000 | `mDamageLevel` 3, the small flame (`SpawnDamageFireEffect(1, ...)`) |
| 25000 | `mDamageLevel` 4, the big flame (`SpawnDamageFireEffect(2, ...)`) |
| 31500 | `Car::PrepareForExplosion_43C1C0` (`Source/Car.cpp:3187`): the lights go out |
| 32000 | `Car::HandleCarExplosion_43D840` (`Source/Car.cpp:3596`): the car explodes |
| 32001 | `mDamage = 32001` (`IsMaxDamage()`): the car is destroyed and cannot be entered |

`Car::GetDamageFactorOnSpeed_439EE0` (`Source/Car.cpp:1957`) is `(32001 -
mDamage) / 16000` when the damage is 16000 or more, and 1.0 otherwise: a
burning car is slower and a car of 32000 cannot move at all.

#### The anti strength

`Car::GetAntiStrength_43A1D0` (`Source/Car.cpp:2026`) reads `mAntiStrngth`
of the model out of the `.gci` file of the city.  The values of `nyc.gci`:

| the anti strength | the models |
|---|---|
| 0.25 | 54 (the tank) |
| 0.5 | 3, 4, 52 |
| 0.75 | 7, 11, 32, 33 |
| 0.8 | 10, 14 |
| 1.0 | every other model |
| 1.25 | 16, 36 |

So a rocket (32000 damage) destroys a normal car, leaves a car of 0.5 with
16000 (it burns) and the tank with 8000 (it does not even burn), and a
machine gun bullet (800) needs 40 hits for a normal car.

#### The damage of the weapons

`Car::HandleCarHitByObject_43F130` (`Source/Car.cpp:4091`):

| the object | the damage | the flag that stops it |
|---|---|---|
| `rocket_bullet_128`, `moving_molotov_138` | 32000 | `car_flag::Rocketproof` (0x200) |
| `fire_hitting_194` | 100 | `car_flag::Flameproof` (0x400) |
| `pistol_bullet_265` | 1600 | `car_flag::Bulletproof` (0x100) |
| every other bullet (the machine gun 254, the shotgun 192, the invisible bullets 154/159/193, the flame thrower's bullet 195) | 800 | `car_flag::Bulletproof` (0x100) |

The damage is multiplied with `Car::GetDamageMultiplier_45CF90`
(`Source/Car.cpp:4072`), which is 2 with the double damage power-up.

The flags of the cars (`Source/car_flags.hpp`) are set by the level script
(`ScriptThread.cpp:5679`), so a car of the script can be bulletproof,
rocketproof or flameproof.  `car_flag::NoCollisionDamage` (0x8) is the flag
that makes a crash harmless.

#### The damage of a crash

`CarPhysics::ComputeCollisionImpulse_55F3B0` (`Source/CarPhysics.cpp:2229`)
computes the impulse of the crash; `Car::ApplyImpactDamage_43D5D0`
(`Source/Car.cpp:1918`) turns it into the damage of the car:
`AccumulateDamage((impulse * 200).ToInt(), &kZeroPoint)`.

The engine marks the **place** of the car that the crash hit, so that the
picture of the car shows the damage.  `Car::TryDamageArea_43D2C0`
(`Source/Car.cpp:3520`) calls `Car::DamageArea_43CF30`
(`Source/Car.cpp:3442`), and the places are the four corners of the car and
the windshield.

The number of the place is the number of the script (`miss2_0x11C`), and it
is **not** the number of the bit: `Car::IsAreaDamaged_43D1C0`
(`Source/Car.cpp:3491`) says so in a comment, and the jump table of
`DamageArea_43CF30` agrees:

| the number of the script | the place | the bit that is set |
|---|---|---|
| 0 | the bottom right corner | `BottomRightDamage_2` |
| 1 | the bottom left corner | `BottomLeftDamage_3` |
| 2 | the top right corner | `TopRightDamage_1` |
| 3 | the top left corner | `TopLeftDamage_0` |
| 4 | the windshield | `WindshieldDamage_4` |

The corners are the corners of the **picture** of the car, not the corners of
the car itself; the next section explains why.

`DamageArea` also clears the bits of the headlights, the brake lights and the
doors that the place belongs to, and the roof lights of the car go out
(`Car::ResetTopRightRoofLight_43C310`, `Car::ResetTopLeftRoofLight_43C470`)
when the car has top roof lights.

The places are set by the crashes (`Source/CarPhysics.cpp:2524`, `:2674`,
`:2675`, `:2785`) and by the script - **not** by the weapons.

#### The corners of the picture of a car

The picture of a car in the style file is a view of the car from above with
the **front of the car at the bottom** of the picture; in such a view the
**right side of the car is on the left of the picture**.  The deltas of the
style file show it:

| the delta | what it is | where it is in the picture |
|---|---|---|
| 6 | `FrontRightHeadlight_6` | the last rows, on the right |
| 5 | `BackRightBrakeLight_5` | the first rows, on the right |
| 4 | `WindshieldDamage_4` | the middle, in front of the middle |
| 0 to 3 | the four corners | the four quarters of the picture |

The names of the deltas are the names of the **picture**: the delta 6 is the
headlight of the right side of the picture, and that is the headlight of the
**left** side of the car.  The engine mirrors the delta for the other side
of the car (`DamageAreaFlags::ApplyDamageDeltas_48F820`,
`Source/sprite.cpp:355`: the bits 22 to 31 use the delta of the bit minus 17,
mirrored), so the "FrontLeftHeadlight_23" is the mirror image of the delta 6.

The glass of the rear window is in the first rows of the picture, and the
rear window of the model 0 of `wil.sty` is 19 pixels behind the middle of the
car (`rear_window_offset` = -19), which is the row 13 of a picture of 64 rows.
The front is at the bottom of the picture in the same way: the front window
of the model 0 is 12 pixels in front of the middle (`front_window_offset` =
12), which is the row 44, and the windscreen delta (the delta 4) covers the
rows 34 to 46.

The frame of the engine is the frame of the car: the local +x is the **left**
side of the car and the local +y is its **front**.

* the angle of the car is 0 when it drives to the south and 90 when it
  drives to the east (`Ang16::PolarToCartesian_41FC20`), and the engine
  turns the car to the left by growing the angle, so the local +x is the
  left side of the car;
* the doors 0 and 2 are the doors of the left side (`Car::IsStoppedWithPavementAtDoor_43B140`
  asks for the pavement at the angle `mRotation + 90`, which is the left side
  of the car) and their x offset in the `CARI` data is positive: the doors of
  the model 0 are 16 pixels to the left and to the right of the middle of the
  car, and the car is 32 pixels wide;
* the front wheels have a positive y (`CarPhysics::UpdateWheelSkidEffects`,
  `Source/CarPhysics.cpp:1842`) and the front window a positive one as well
  (`Car::SpawnDamageFireEffect_43B870`).

The engine draws the picture of the sprite without turning it
(`Sprite::Draw_59EFF0`, `Source/sprite.cpp:1171`: the texture's (0,0) is the
corner (-w/2, -h/2) of the shape, and the corner 1 of the shape is the
corner (w/2, -h/2) with the texture's (width, 0)), so the first row of the
picture is at the rear of the car and its first column on the right side of
the car.

The corners of the collision shape of the car (`SpriteShape::UpdateRotatedBoundingBox_5A3550`,
`Source/sprite.cpp:2500`) are the corners of the picture: the corner 0 is the
place (-w/2, -h/2), the top left corner of the picture.  `Car::TryDamageArea_43D2C0`
sends the corner 0 to the area `DamageArea(3)`, the "TopLeft", and so on: the
names of the areas are the names of the picture:

| the corner of the collision shape | the corner of the car | the area of the engine | the bit |
|---|---|---|---|
| 0 | the rear right | `TopLeft` | `TopLeftDamage_0` |
| 1 | the rear left | `TopRight` | `TopRightDamage_1` |
| 2 | the front left | `BottomRight` | `BottomRightDamage_2` |
| 3 | the front right | `BottomLeft` | `BottomLeftDamage_3` |

So a crash on the front left side of the car is the "BottomRight" area of the
engine, and the dent shows in the bottom right corner of the picture - which
is the front left of the car, where the crash happened.

#### The fire of the car

`Car::SpawnDamageFireEffect_43B870` (`Source/Car.cpp:2970`) attaches the
fire to the sprite of the car, so the fire follows the car while it drives.
The explosion of the fire is `Car::GetFireExplosionType_43BB90`
(`Source/Car.cpp:3050`):

| the size of the fire | the explosion |
|---|---|
| 1 | `explosion_type::car_fire_level1_12` |
| 2 | `explosion_type::car_fire_level2_13` |
| 3 | `explosion_type::car_fire_level3_14` |

The place of the fire is the place of the hit when there is one, and the
window of the car otherwise:

* the small flame (the size 1) sits at the **rear** window of the car
  (`Get_rear_window_offset`), on the side of the car when the fire cycle of
  the car manager is 0 or 2 and in the middle of the car otherwise;
* the big fire (the size 2) sits at the **front** window of the car on the
  other side (`-Get_half_width`), or at the rear window when the cycle is 0
  or 3;
* `Get_half_width` (`Source/Car.cpp:2964`) is `0.4 * gPixelsToFix16.list[w]`,
  that is 0.4 times the width of the car in tiles.

`gCarManager_6C->mFireEffectCycle` (`Source/Car.cpp:3042`) counts from 0 to
3 and moves on with every fire that starts, so the fires of the cars of the
street alternate between the sides of the cars.

The sprites of the fire are the sprites of the object 112: the particle of
the small flame and of the big fire is the sprite 148 to 162
(`Particle_4C::UpdateDirectedBurstSweep_state_4` and
`Particle_4C::UpdateDirectedBurst_state_13_14_36`), the fire of the wreck is
the sprite 97 to 103 (`Particle_4C::UpdateCircularBurst_state_5`).

#### The wreck

`Car::HandleCarExplosion_43D840` (`Source/Car.cpp:3596`):

1. `Car::StartWreckCountdown_441380` (`Source/Car.cpp:4794`) sets
   `mWreckCountdown = 50`;
2. the explosion `explosion_type::item_19` is spawned;
3. `Car::KillContainedPeds_43DB80` (`Source/Car.cpp:3744`) kills the driver
   and the passengers;
4. `mDamage = 32001`.

**The car stays in the world.**  `Car::CountDownToWreck_441360`
(`Source/Car.cpp:4767`) counts down and `Car::TurnToWreck_4436A0`
(`Source/Car.cpp:4780`) switches the sprite to the wreck model
(`pCarInfo->wreck + car_model_enum::WRECK0` = 72), copies the visual shape to
the collision shape, clears the damaged places and calls `Car::SpawnFire`
(`Source/Car.cpp:3069`), which burns the wreck with the explosion
`explosion_type::car_fire_4`.

#### The deltas of the style file

The `DELX` chunk is the index of the deltas and the `DELS` chunk is their
data.

`DELX`: every record is a `delta_entry` (`Source/gtx_0x106C.hpp:63`):

```c
struct delta_entry
{
    s16 mWhichSprite; // 0x0
    u8 mDeltaCount;   // 0x2
    u8 mPad3;         // 0x3
    s16 mDelta[2];    // 0x4: the length of the data of every delta
};
```

The record is `4 + 2 * mDeltaCount` bytes long (`gtx_0x106C::load_delx_5AAB30`,
`Source/gtx_0x106C.cpp:408`).

`DELS`: the data of the deltas is a series of `delta_store_entry`
(`Source/gtx_0x106C.hpp:161`):

```c
struct delta_store_entry
{
    u16 mOffset; // 0x0: the distance from the end of the previous run
    u8 mLen;    // 0x2
    u8 mData[1]; // 0x3
};
```

The pixels of a sprite are stored with a stride of 256 bytes
(`sprite_index::CopyPixels_5ABB00`, `Source/gtx_0x106C.cpp:1303`), and the
deltas are written over that layout:

* `sprite_delta::ApplyToPixels_5ABA00` (`Source/gtx_0x106C.cpp:1175`) walks
  the runs from the left: the position moves by the offset of the run, the
  bytes of the run are copied and the position moves on by the length of the
  run;
* `sprite_delta::ApplyMirroredToPixels_5ABA40`
  (`Source/gtx_0x106C.cpp:1219`) walks them from the right: the position
  starts at the last pixel of the first row and the bytes of the run are
  written backwards.

`DamageAreaFlags::ApplyDamageDeltas_48F820` (`Source/sprite.cpp:355`) walks
the bits of the damage mask: the bits 0 to 21 are the deltas of the sprite
itself and the bits 22 to 31 are the **mirror images** of the deltas 5 to 14.

73 of the 83 cars of `wil.sty` have the deltas of their damage; the cars
have 11 to 21 deltas.

#### What the rebuild does with it

The damage lives in `src/cars/damage.rs` (`CarDamage`, `DamageArea`,
`area_bit`, `car_flag`, `weapon_damage`, `wall_impulse`, `car_impulse`), the
deltas of the style file in `src/sty/deltas.rs` (`DeltaStore`, `SpriteDelta`,
`DeltaRun`) and `src/sty/sprites.rs` (`StyFile::apply_damage_deltas`) and the effects in
`src/renderer/traffic.rs` (`damage_car`, `damage_car_hit`,
`impact_damage_car`, `explode_car`, `count_down_wrecks`, `turn_to_wreck`,
`repair_car`) and `src/renderer/combat.rs` (`spawn_car_fire`).

The rebuild draws the picture of a damaged car with the deltas over it
(`ParkedCarSprite::damage_sprite`), so the dents, the broken doors and the
broken lights of the car show up where the crash happened.

#### The picture of a damaged car

The engine writes the deltas over the picture of the car itself
(`DamageAreaFlags::ApplyDamageDeltas_48F820`, `Source/sprite.cpp:355`), so
the sprite of the car carries its dents from then on: every path that draws
the car draws the damage with it.  The fire of the car is a sprite of its
own that is drawn over the picture of the car.

The rebuild keeps the picture of the whole car and the picture of the damaged
car apart, so every path that draws a car has to ask for the picture
(`ParkedCarSprite::picture`).

The car of the player is drawn with the player (`MapRenderer::render_player`),
not with the other cars: the car of the player is drawn over the peds of its
layer, and the fire of the car (`renderer::mesh::draw_car_fire`) has to be
drawn over the picture of the car.

The user found the gap: the damage of the car of the player was only visible
while the player was out of the car, and the fire of the car was hidden
behind a second picture of the car.  The regressions are
`the_car_of_the_player_shows_the_damage` and
`the_fire_of_the_car_of_the_player_is_drawn` in `src/renderer/tests/cars.rs`.

The gaps: the blast damage of an explosion on the cars around it
(`Object_5C`), the damage of the script (`miss2_0x11C`) and the repair of the
cars by the script (`Car::RemoveAllDamage_43A600`) are not in.

### 37.18 The u-turn of the traffic at (107,119) of `ste.gmp`

The user found a traffic car that drove north on the road at x = 107..108 of
the bonus stage `ste.gmp`, turned around at (107,119) and drove south again.
The tile (107,119) and its neighbour (108,119) carry the green arrows "up and
left" (`0x05`), and there is no road to the west there.

**The map of the place.**  The road runs from x = 105 to x = 108: the tiles
x = 105 and x = 106 carry the arrow "down" (`0x08`, the lane of the traffic
that drives south) and the tiles x = 107 and x = 108 carry the arrow "up"
(`0x04`).  Every row between the junctions has the plain arrows, except the
row y = 119, where the two tiles of the northbound carriageway carry the
stray arrow "left" as well.  The `RGEN` graph of the stage knows three
junctions on this road:

- the junction 102 at (105,107)..(108,108) with a road to the north (78), to
  the south (112) and to the west (101), but none to the east;
- the junction 112 at (105,111)..(108,114) with a road to the north (102), to
  the south (123) and to the east (105), but **none to the west**: the road
  that leaves the junction to the west does not exist, the pavement starts at
  x = 104;
- the junction 123 at (105,127)..(108,130) with a road to the north (112) and
  to the west (130).

The tiles of the junction 112 are (106,111) and (106,112) with "left and
down" (`0x09`), (107,111) and (107,112) with "up and left" (`0x05`), (107,113)
and (107,114) with "up and right" (`0x06`) and (105,113) and (105,114) with
"right and down" (`0x0A`).  The lane that drives west comes from the east
(x = 109..112), crosses the junction and ends by turning south at (105,111).

**The engine can do it.**  `CarAI::TrySetTargetDirectionFromArrows_447D40`
(`Source/CarAI.cpp:414`) reads the arrows of the block in front of the car and
nothing else:

- the case of the car that drives north (`:420-461`) takes the turn the car
  has planned (`IsTurnLeft` is the turn to the **right** of the driver, so it
  reads the arrow "right" and sets the target "east"; `IsTurnRight` reads the
  arrow "left" and sets the target "west");
- the case of the car that drives west (`:555-592`) sets the target "south"
  when the green arrows of the block are exactly "down" (`0x08`).

`CarAI::ChooseRandomTurn_4537D0` (`Source/CarAI.cpp:5099`) picks the turn of
the car at random every time the block half a tile ahead of it is a road
(`CheckRoadAhead_448770`, `Source/CarAI.cpp:922-930`), and the flag of the
turn stays until the turn is over (`ClearSteeringIfTurning_4538B0`,
`Source/CarAI.cpp:5115`).  So the chain of the u-turn is:

1. the car plans the turn to the west (the random turn) and the block
   (108,119) has the arrow "left": the target of the car is "west";
2. the car turns west and crosses the lane of the oncoming traffic;
3. the block (105,119) has the arrow "down" and nothing else: the target of
   the car is "south" - the car drives back the way it came.

The arrows of a block mark the lanes that **pass through** it, and a lane may
end in a block whose arrows still carry it: the westbound lane of the
junction 112 crosses (108,111), (107,111) and (106,111) and ends by turning
south at (105,111).  A block with an arrow is therefore no proof that the
road goes that way.

**The route of the rebuild.**  The rebuild uses the route of the map
(`RouteFinder::FindOffScreenRoute_58A130`) for the ordinary traffic as well,
and it planned the turn at the next junction with it
(`CarAI::PlanTurnAtNextJunction_447710`, `Source/CarAI.cpp:158`).  The engine
only uses the route for the cars that follow one (the police) and for the
spawner (`CarManager::SpawnCarOnRoadNetwork`, `Source/Car.cpp:1179`), which
drives the route **backwards**: the engine stores it reversed
(`RouteFinder::StoreRouteReversed_589F70`) and the spawner puts the car at
the far end of it.  The rule of the engine for the first step of the search,
`RouteFinder::InitSearchWithDirection_5895C0` (`Source/RouteFinder.cpp:712`),
is the rule of that spawner: a car that drives north takes the link to the
south when the junction has one.  The route of the rebuild therefore led
**back** to the camera, and `PlanTurnAtNextJunction` planned the turn of the
car in the wrong direction.

#### What the rebuild does with it

The rebuild asks the road network before it turns (`src/renderer/traffic/ai.rs`):

- at a junction of the `RGEN` graph the car may only take the roads of the
  junction - the link of the junction in the direction of the turn has to be
  open;
- outside a junction the lane in the direction of the turn has to be there:
  the next tile **and** the one behind it have to be roads that carry the
  green arrow of the turn.  One tile is not enough: the tile (107,119) of
  `ste.gmp` carries the stray arrow "left" as well, but the tile behind it -
  (106,119) - is the lane of the traffic that drives south.

The rule refuses the u-turn at (107,119): the lane to the west does not
continue.

The rebuild also refuses the turn that leaves a junction through the arm the
car came from (`turn_is_a_u_turn`): a car that drives north turns west in the
junction 102 and then south in the same junction, so that it ends up in the
lane of the oncoming traffic.  The engine has no such rule.

The route of the rebuild now leads the way the car drives: the first step of
the search is the link in the direction of the car (`InitSearchWithDirection`
is the rule of the spawner, the rebuild uses the route to plan the turn at
the next junction), and the position in the route is only counted up when
the car has **passed** the junction, so that the junction ahead of the car
stays the junction it plans its turn at.

The deviations from the engine are listed in `docs/cars-traffic-plan.md`
(Phase 4).  The regressions are in `src/renderer/traffic/ai.rs`:
`the_road_decides_if_a_turn_is_possible` and
`the_traffic_drives_on_at_the_stray_arrow_of_ste`.

### 37.19 The sweep of the movement of a car

The engine does not move a car in one go and ask afterwards whether it hit
something.  The movement of the tick is a **sweep**: the car is moved in
small steps, the collision is tested after every step, and the car is left
just before the collision.

**The loop of the movement.**  `CarPhysics::StepMovementAndCollisions_55E470`
(reG2 `Source/CarPhysics.cpp:1926`):

```cpp
while (sRemainingTimeStep >= kFP16Eighth)
{
    gCollisionTarget.Reset();
    this->mZVel = 0;
    save_physics_state();
    ApplyMovementStep(kFpOne_6FE210);
    UpdateTrailerPhysicsFromTowingCar();
    if (SweepTestMovementForCollision(&hit_step, &no_hit_step))
    {
        bCollided = true;
        ...
        BinarySearchCollisionTime(hit_step, no_hit_step);
        ReplayAndDispatchCollision(hit_step, no_hit_step);
    }
    sRemainingTimeStep = (sRemainingTimeStep * (kFpOne_6FE210 - no_hit_step));
    ...
}
```

The state of the car is saved before the movement
(`save_physics_state`), so the sweep can put the car back and move it
again.  `ApplyMovementStep_560F20` (`:2895`) moves the car by a **part** of
the step of the tick - the parameter is the time scale - and it updates the
height of the car as well (`SyncZWithTrailer` -> `UpdateZPhysics_55AD90`).

**How many steps the sweep needs.**  `CarPhysics::ComputeRequiredSweepSteps_55A6A0`
(`:795`):

```cpp
Fix16 steps = MaxByValue_55A6A0((Fix16::Max3_55EEE0(Fix16::Abs(sSavedCm1.x - sCm1.x),
                                                      Fix16::Abs(sSavedCm1.y - sCm1.y),
                                                      Fix16::Abs(sSavedCp3 - sCp3)) /
                                  mpCar->GetMinDimension(),
                              Ang16::NormalizeAngleDeltaScaled(sTheta, sSavedTheta, kAng45_6FE058));
```

The car moves at most its own smallest dimension in one step
(`Car::GetMinDimension_43A5B0`, `Source/Car.cpp:2150`: the smaller of the
width and the length of the `CARI` footprint) and turns at most 45 degrees
in one step (`Ang16::NormalizeAngleDeltaScaled_405B60`, `Source/ang16.cpp:43`).

**The sweep itself.**  `CarPhysics::SweepTestMovementForCollision_55C3B0`
(`:1485`): the steps are `1 / steps` of the movement; every step puts the
car back to the saved state, moves it by the part of the movement and asks
`CarPhysics::TestCollision_55C150` (`:1460`):

```cpp
if (!pCarSprite->CheckSpriteMovementRegion() && !pCarSprite->QuerySpriteCollision(sprite_types_enum::none_0))
```

- the walls of the map: `Sprite::CheckSpriteMovementRegion_5A2500` ->
  `Map_0x370::IsMovementRegionBlocked_4E4460` ->
  `Map_0x370::IsTileBlockedForSprite_4E1E00`;
- the other sprites of the world: `Sprite::QuerySpriteCollision` ->
  `SpriteGrid::CheckRectForCollisions_477F60` (`Source/SpriteGrid.cpp:285`).
  The grid asks the bounding rectangle of the sprite first
  (`Fix16_Rect::AABB_Intersects`) and then the shapes themselves with the
  separating axis theorem (`Sprite::IntersectsRectSAT`,
  `Source/SpriteGrid.cpp:713`), so two cars are compared with their
  **rotated** shapes.

**The moment of the collision.**  `CarPhysics::BinarySearchCollisionTime_55C560`
(`:1536`) makes three steps of bisection between the last free part of the
movement and the first part that hit something.  Then
`CarPhysics::ReplayAndDispatchCollision_55D290` (`:1694`) puts the car at
the last free part of the movement and hands the collision over to
`CarPhysics::DispatchCollision_55CA70` (`:1648`), which applies the
response: the impulse of the crash
(`CarPhysics::ComputeCollisionImpulse_55F3B0`, `:2229`), the damage
(`Car::ApplyImpactDamage_43D5D0`) and the sound of the crash
(`gCollisionSoundQueue->AddCollision`).

#### What the rebuild does with it

The rebuild sweeps the movement of the car the same way
(`src/renderer/car_sweep.rs`):

- `required_sweep_steps` is `ComputeRequiredSweepSteps` (the distance of
  the movement and the turn of the car, against the smallest dimension of
  the car);
- `move_and_collide` is `StepMovementAndCollisions` with the loop of
  `ProcessCollisionAndClampVelocity` around it; `sweep_test` is
  `SweepTestMovementForCollision` with the three steps of bisection of
  `BinarySearchCollisionTime`; the car is left at the last free part of the
  movement and the crash is dispatched there (see §37.20);
- the collision itself is the one of the rebuild: the collision shape of
  the car against the walls of the map (`renderer/car_collision.rs`) and
  the rotated boxes of the cars against each other (the separating axis
  theorem, like `Sprite::IntersectsRectSAT`).

The deviations from the engine:

- the height of the car is not updated in every step of the sweep.  The
  engine updates it in every movement step (`ApplyMovementStep` ->
  `SyncZWithTrailer` -> `UpdateZPhysics`); the rebuild updates it once,
  after the whole movement, and uses that height for every step of the
  sweep;
- the distance of the sweep does not count the change of the height
  (`Fix16::Abs(sSavedCp3 - sCp3)` in `ComputeRequiredSweepSteps`).

The regressions are `the_car_drives_up_to_the_wall` and
`the_car_drives_up_to_the_other_car` in `src/renderer/tests/cars.rs`.

### 37.20 The response of a car to a collision

A car that hits something does not stop dead in the engine: the crash gives
the car the **impulse** of the crash and the car drives on with the rest of
the tick.  A car that hits a wall at an angle keeps its speed along the wall
and slides along it; two cars that hit each other push each other away.

**The loop of the tick.**  `CarPhysics::ProcessCollisionAndClampVelocity_55F280`
(reG2 `Source/CarPhysics.cpp:2152`):

```cpp
while (1)
{
    sRemainingTimeStep = kFpOne_6FE210;
    stepResult = StepMovementAndCollisions();
    const char_type prevStepResult = stepResult;

    if (movementApplied)
    {
        if (sRemainingTimeStep == kFpOne_6FE210)
        {
            this->mLinvel1.reset();
            this->mAngVelRad = kFP16Zero_6FE20C;
        }
        break;
    }

    this->mSbw = 0;

    if (sRemainingTimeStep != kFpOne_6FE210 || !stepResult)
    {
        break;
    }

    if (IsAccelerationOrReverseOn())
    {
        movementApplied = ApplyMovementCommand();
        if (movementApplied)
        {
            UpdateLinearAndAngularAccel();
            IntegrateAndClampVelocities();
            continue;
        }
    }

    stepResult = prevStepResult;
    break;
}
```

- the movement of the tick is done in `StepMovementAndCollisions` (§37.19);
  the part of the movement that was free is taken off the time of the tick
  (`sRemainingTimeStep = sRemainingTimeStep * (1 - no_hit_step)`), so the car
  drives on with the rest of the tick;
- at most two crashes are dispatched in a tick (`max_hits` in
  `StepMovementAndCollisions`);
- a car that cannot move at all (the remaining time of the tick is still 1)
  and that drives (`IsAccelerationOrReverseOn_55A180`) gets the command of
  the engine (`CarPhysics::ApplyMovementCommand_55F240`, `:2132`): a car
  that hit a wall is **nudged** away from it
  (`CarPhysics::ApplyVerticalEdgeNudge_55EC30`, `:2003`,
  `CarPhysics::ApplyHorizontalEdgeNudge_55EF20`, `:2051`) and the movement
  is tried again, a car that hit another car is **turned** away from it
  (`CarPhysics::ApplyTurningForce_55F020`, `:2094`) and the tick ends.

**The normal and the point of the crash.**  The crash is dispatched by
`CarPhysics::DispatchCollision_55CA70` (`:1648`):

- a **wall**: `CarPhysics::HandleMapBoundaryCollisionY_55C5C0` (`:1556`) and
  `CarPhysics::HandleMapBoundaryCollisionX_55C820` (`:1602`).  The normal of
  the crash is the axis of the face of the wall, from the wall to the car
  (`sCollisionNormal.SetXY(Fix16(0), mCp1.y - gCollisionTarget.mHsegY)`),
  the point of the crash is the corner of the shape of the car that is
  nearest to the face (`Sprite::GetNearestHorizontalEdgeToCoordinate_5A0A70`,
  `Source/sprite.cpp:1761`, `Sprite::GetNearestVerticalEdgeToCoordinate_5A1030`,
  `:1854`).  When the shape of the car crosses the face, the point of the
  crash is the end of the face that is nearest to the car and the normal is
  a unit vector away from the wall;
- **another car**: `Sprite::FindCollisionIntersectionPoint_5A2710`
  (`Source/sprite.cpp:2265`): the corners of the shape of one car that lie
  inside the shape of the other car are the point of the crash - one corner
  is the point of the crash, two corners are the middle between them; when
  no corner of a car lies inside the other car, the point of the crash is
  the middle between the two cars.  The normal of the crash is the centre of
  mass of the car minus the point of the crash
  (`sCollisionNormal = ThisCoM - CollisionIntersectionPoint`).

**The impulse of the crash.**  `CarPhysics::ComputeCollisionImpulse_55F3B0`
(`:2229`):

```cpp
if (RelativeVelocity.IsNull() || DistToCollision_ByRef.IsNull())
{
    return kZeroPoint;
}

Fix16 OwnerMassFactor = kFpOne_6FE210 / OwnerMass;
DistOrthogonalToCollision = (CollisionIntersectPoint - CoM_related).Rotate90CCW();
DirectionFromCoM_to_Collision = DistToCollision_ByRef.NormalizeSafe();

Fix16 VelocityFactor = -(kFpOne_6FE210 + offset) * DotProduct(RelativeVelocity, DirectionFromCoM_to_Collision);

Fix16 MassFactor;
if (TargetMass == kFP16MinusOne) // infinite mass
{
    MassFactor = DotProduct(DirectionFromCoM_to_Collision, DirectionFromCoM_to_Collision) * OwnerMassFactor
        + SquareFix16(DotProduct(DistOrthogonalToCollision, DirectionFromCoM_to_Collision)) / OwnerMomOfInertia;
}
else
{
    Fix16 TargetMassFactor = kFpOne_6FE210 / TargetMass;
    Fix16_Point TargetOrthogonal = (CollisionIntersectPoint - TargetCoM).Rotate90CCW();

    MassFactor = (DotProduct(DirectionFromCoM_to_Collision, DirectionFromCoM_to_Collision)
                      .Multiply(OwnerMassFactor.Add(TargetMassFactor))
                      .Add(SquareFix16(DotProduct(DistOrthogonalToCollision, DirectionFromCoM_to_Collision))
                                   .Divide(OwnerMomOfInertia)))
                  .Add(SquareFix16(DotProduct(TargetOrthogonal, DirectionFromCoM_to_Collision)).Divide(TargetMomOfInertia));
}

Fix16 ImpulseScale = VelocityFactor.Divide(MassFactor);
Impulse = DirectionFromCoM_to_Collision.Multiply(ImpulseScale);
```

- the bounce of the crash is the last parameter (`offset`): 0.25 for a wall
  (`kFP16Quarter_6FE1A8`, `CarPhysics::HandleWorldCollision_55FD00`, `:2485`)
  and 0.5 for another car (`kFP16Half_6FE0D0`,
  `CarPhysics::HandleCarCollision_55FF20`, `:2530`);
- a wall has an infinite mass (`kFP16MinusOne`): only the car moves;
- the moment of inertia of the car is in the impulse, so a crash at the side
  of the car turns it as well.

**The impulse is given to the car.**
`CarPhysics::ApplyImpactForcesAndDamage_55FA60` (`:2399`):

- the impulse is only applied when it is strong enough:
  `ImpulseIntensity / CalculateMass() > kFpPoint01_6FE37C`;
- the impulse is a force on the point of the crash
  (`CarPhysics::ApplyForceWithTrailerRedirect_55F740` ->
  `CarPhysics::ApplyForceAndIntegrate_55F7A0` ->
  `CarPhysics::ApplyForceAtPoint_55F930`): the force is added to
  `mForceAccum`, the torque around the centre of mass to `mTorqueAccum`, and
  the velocities are integrated (`UpdateLinearAndAngularAccel_560EB0`,
  `IntegrateAndClampVelocities_5610B0`);
- the handbrake of a car that is not driven by the player is released
  (`ClearHandBrake_421260`);
- the other car of the crash gets the impulse the other way round
  (`ImpulseForce.Negated()`), so the two cars push each other away.

**The nudge of a car that cannot move.**
`CarPhysics::ApplyVerticalEdgeNudge_55EC30` and
`CarPhysics::ApplyHorizontalEdgeNudge_55EF20` push the car away from the
wall (`ApplyForceScaledByMass_55F9A0` with `kFpOne64th` of the normal of the
crash) and turn it by one degree (`ApplyAngularImpulse_55F970` with
`kAngFix16OneDegree`), away from the wall, depending on the heading of the
car (a car that drives backwards is nudged as if it drove forwards).
`CarPhysics::ApplyTurningForce_55F020` pushes the car away from the other
car and turns it away from it: the force is `kAiWallTurnForce` and the
torque `kAiWallTurnTorque` for the traffic and `kPlayerWallTurnForce` and
`kPlayerWallTurnTorque` for the car of the player.

#### What the rebuild does with it

The response is in `src/renderer/car_response.rs`, the loop of the tick in
`src/renderer/car_sweep.rs`:

- `wall_crash` is `HandleMapBoundaryCollisionY` / `HandleMapBoundaryCollisionX`
  with `HandleWorldCollision`: the normal and the point of the crash come
  from `renderer::car_collision::wall_contact`
  (`Sprite::GetNearestHorizontalEdgeToCoordinate` /
  `Sprite::GetNearestVerticalEdgeToCoordinate`), the relative velocity is the
  velocity of the point of the car (`CarPhysics::
  ComputeRelativePointVelocity_561130`, `CarPhysics::point_velocity`);
- `car_crash` is `HandleCarCollision`: the point of the crash comes from
  `renderer::car_collision::car_contact`
  (`Sprite::FindCollisionIntersectionPoint`), the normal is the centre of
  mass of the car minus the point of the crash and the other car gets the
  impulse the other way round;
- `compute_impulse` is `ComputeCollisionImpulse`;
- `apply_impact` is `ApplyImpactForcesAndDamage` (the impulse is applied to
  the car at the point of the crash, `CarPhysics::apply_impulse_at`, and the
  handbrake of a car that is not driven by the player is released);
- `apply_movement_command` is `ApplyMovementCommand` with
  `horizontal_edge_nudge`, `vertical_edge_nudge` and `turning_force`;
- `move_and_collide` is the loop of `ProcessCollisionAndClampVelocity` around
  the loop of `StepMovementAndCollisions`: the remaining time of the tick, the
  two crashes of a tick, the nudge of a car that cannot move and the retry.

The deviations from the engine:

- the crash into a **ped** or an **object** (`CarPhysics::ProcessPedImpact`,
  `CarPhysics::HandleObjectCollision_5606C0`) is not ported: the rebuild
  only knows walls and cars;
- the sound of the crash (`gCollisionSoundQueue->AddCollision`) is missing;
- the crush of cars (`SetCrushFlag`), the `mSbw` flag, the bounce of a car
  in the air (`mAirZVel`) and the trailers are not modelled;
- the impulse is applied to the car of the player and to the other car of the
  crash, but a car without physics (a parked car of the map) does not move:
  the rebuild has no physics for a parked car.

The regressions are `the_car_slides_along_the_wall`,
`two_cars_push_each_other_away` and `the_car_pushes_the_other_car_away` in
`src/renderer/tests/cars.rs`.

### 37.21 The doors of a car

Every door of a car is a small state machine of its own (`Car_Door`, reG2
`Source/Car_10.hpp`): the door opens in four animation frames and closes
again in four ticks.  The frames of the door are **delta sprites** of the
style file, so the open door is drawn over the picture of the car.

**The state machine.**  `Car_Door::Service_439DA0` (reG2
`Source/Car_10.cpp:61`) runs on the logic tick of every car of the world
(`Car::ServiceDoors_441B00`, `Car.cpp:5176`):

```cpp
switch (mState)
{
    case car_door_state::opening_2:
        AnimateOpening(pDeltaMask);
        break;
    case car_door_state::closing_3:
        AnimateClosing(pDeltaMask);
        break;
    case car_door_state::close_requested_5:
        mState = car_door_state::about_to_close_4;
        break;
    case car_door_state::about_to_close_4:
        mState = car_door_state::closing_3;
        break;
    case car_door_state::open_1:
        if (mStayOpenTimer > 0)
        {
            mStayOpenTimer--;
        }
        else
        {
            Close();
        }
        break;
    default:
        break;
}
```

- the states are `car_door_state` (`Source/car_door_state.hpp`): `inactive_0`
  (the car has no such door), `open_1`, `opening_2`, `closing_3`,
  `about_to_close_4`, `close_requested_5` and `closed_6`;
- `Car_Door::Init_439E40` puts a door that the car has into the state
  `closed_6`; the doors the car does not have are reset to `inactive_0`
  (`Car::InitDoors_441A70`).  The number of the doors is in the `CARI`
  section of the style file;
- `Car_Door::Open_439E60` starts the opening (with a delay of four ticks
  before the first frame) and keeps a door that is open open for another 50
  ticks (`mStayOpenTimer`);
- `Car_Door::Close_439EA0` asks the door to close; the door waits two ticks
  (`close_requested_5` -> `about_to_close_4` -> `closing_3`) and then closes
  in four ticks, one frame per tick (`Car_Door::AnimateClosing_439D40`);
- `Car::OpenAllDoors_43B380` and `Car::CloseAllDoors_43B3D0` open and close
  every door of the car (the engine uses them for the buses and the trains,
  `PublicTransport.cpp:363`).

**The frames of the door.**  `Car_Door::AnimateOpening_439CD0`
(`Source/Car_10.cpp:14`) shows the four frames of the door, every frame for
three ticks (`mFrameDelay` = 2 after the first frame, the delay of four
ticks before it):

```cpp
if (mFrameDelay == 0)
{
    if (mAnimationFrame != 0)
    {
        *pDeltaMask &= ~(1 << (mFirstDeltaIdx + mAnimationFrame - 1));
    }
    *pDeltaMask |= 1 << (mAnimationFrame + mFirstDeltaIdx);
    mFrameDelay = 2;
    mAnimationFrame++;
}
```

The frame of the door is a bit of the **mask of the deltas** of the car
(`Car::mDamagedAreas`): the same mask that holds the dents of the car, the
broken lights and the popup headlights.  The deltas of the style file
(`DELX`/`DELS`) are drawn over the picture of the car with this mask
(`DamageAreaFlags::ApplyDamageDeltas_48F820`, reG2 `Source/sprite.cpp:355`),
so the door of a car is drawn like a dent.

The first delta of every door is `kDoorFirstDeltaIdx_61A808`
(`Source/Car_10.cpp:5`):

| door | deltas | the bits of the mask |
|---|---|---|
| 0 | 7 to 10 | `CarDeltaBitsEnum::BottomRightDoor1_7` to `BottomRightDoor4_10` |
| 1 | 24 to 27 | `BottomLeftDoor1_24` to `BottomLeftDoor4_27` |
| 2 | 11 to 14 | `TopRightDoor1_11` to `TopRightDoor4_14` |
| 3 | 28 to 31 | `TopLeftDoor1_28` to `TopLeftDoor4_31` |

**When does a door open?**  The door of the ped that gets into a car opens
at the start of the entering animation (`Char::UpdateAnimState_546360`, reG2
`Source/char.cpp:1167`):

```cpp
else if (mFrameTimer == 5 && mAnimationFrame == 0)
{
    Car_Door* pDoor = mTargetCar->GetDoor(mpPed->get_target_car_door());
    if (!mFlagsBf.bDoorOffsetLarge)
    {
        pDoor->Open();
        pDoor->set_ped(mpPed);
    }
}
```

The door closes again when the ped is inside the car - not by a `Close()`
of the ped, but by the door itself: a door that is open and whose timer is
over asks to close (`Car_Door::Service_439DA0`).  A door of a car with a
door offset of a whole tile (`Car::IsDoorOffsetLarge_43B540`, the door in
the middle of the car) opens when the ped gets out of the car as well
(`char.cpp:1220`); for every other car the ped steps out of a closed door.

#### What the rebuild does with it

The state machine is in `src/cars/doors.rs` (`CarDoor`, `CarDoors`,
`DoorState`), the service of the doors in `src/renderer/car.rs`
(`MapRenderer::service_car_doors`):

- `CarDoor::service` is `Car_Door::Service` with
  `Car_Door::AnimateOpening` and `Car_Door::AnimateClosing`: the frame of
  the door is a bit of the mask of the deltas of the car
  (`CarDamage::areas`);
- `MapRenderer::service_car_doors` is `Car::ServiceDoors`: the picture of
  the car is rebuilt when the mask changes
  (`MapRenderer::rebuild_damage_sprite`, `DamageAreaFlags::ApplyDamageDeltas`);
- the door of the player opens when the player gets into the car
  (`MapRenderer::open_car_door`).

The deviations from the engine:

- the **animation of the ped** was missing at first: the engine's ped walks
  to the door of the car (`Ped::EnterCarStateMachine_46BDC0`), opens the door
  and climbs into the car (`Char_Anim_state::Entering_Car_6`,
  `CarDoorAlignmentSolver`); the rebuild put the player into the car at
  once, so the door opened and closed without the ped.  The animation of the
  ped is in the rebuild now, see §37.22;
- the ped of the door (`Car_Door::set_ped`) is not kept: it has no effect
  on the animation of the door;
- the door of the ped is not opened when the ped gets out of the car (the
  engine opens it only for a car with a door offset of a whole tile).

The regressions are `the_door_of_a_car_opens_in_four_frames`,
`the_door_of_a_car_closes_again`,
`a_door_that_is_opened_again_stays_open` (in `src/cars/doors.rs`),
`the_door_of_the_car_opens_when_the_player_gets_in` and
`the_picture_of_the_car_shows_the_open_door` (in
`src/renderer/tests/cars.rs`).

### 37.22 The ped at the door of a car

The engine's ped does not jump into a car: it walks to the door, opens the
door and climbs into the car (`Char_Anim_state::Entering_Car_6`), and it
climbs out of the car again when it leaves it
(`Char_Anim_state::Exiting_Car_7`).  Both animations put the ped in the
world with `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`), and both
have their own art in the sprite set of the ped.

**The walk to the door.**  The walk comes before the animation:
`Ped::EnterCarStateMachine_46BDC0` (reG2 `Source/Ped.cpp:9773`) is the
state machine of the objective `enter_car_as_driver_35`, and it walks the
ped to the car:

- the target of the walk is the **middle of the car** (`Ped.cpp:5232`:
  `mMoveTargetX/Y` is the place of the sprite of the car);
- the distance to the target is `gDistanceToTarget`: the **bigger** of the
  two distances on the axes (`Fix16::Max`, `Ped.cpp:5261`), so the distance
  is the one of a square and not the one of a circle;
- the ped walks while the car is more than a tile away
  (`kFpOne_678798`) and gives up when the car is more than four tiles
  away (`kFpFour`, `Ped.cpp:9800`);
- the ped **runs into the car**: the collision with the car stops it, and
  the animation of getting in starts when the ped is **at the car**
  (`kFpFiveThirtySeconds` = 5/32 of a tile away from the middle of the
  car, `Ped.cpp:9831`).  The ped does not stop a tile away from the car
  and jump to the door;
- the ped walks with the **run** speed: the state machine calls
  `UseRunOrJumpSpeed` (`Ped.cpp:9852`), which sets the velocity to
  `gRunOrJumpSpeed_6FD7D0` = 4/64 of a tile per logic tick **at once** -
  there is no ramp on this path (`Char::UpdateFleeOrRunning_5504F0`,
  `char.cpp:4809`);
- the ped **snaps its rotation** to the direction of the car and walks along
  it in the same tick: a ped that is going to enter a car skips the turn
  rate limiter of `Char::GetNextRotationToward_550F60`
  (`IsPedGoingToEnterCar` -> `bSnapRotation`, `char.cpp:4835-4838` and
  `4909-4912`).  The angle is the one of the move target
  (`Ped::UpdateFacingAngle`, `Ped.cpp:3690`).  So the ped does not curve
  towards the car, it turns to it at once and runs straight to it;
- the ped shows the **run** art while it walks: the animation follows the
  velocity (`Char::CheckCollisionsAndUpdateAnim_54DD70`, `char.cpp:3339`),
  and the run speed is above the limit of the walk art
  (`k_CollisionRepulsionSpeed_6FD7BC` = 1/32 of a tile per tick);
- a ped that **waits at the door of a car that drives** keeps the run speed
  and the run art (`Char::UpdateEnteringCar_551A00`, `char.cpp:5451`): it
  runs on the spot until the car stands still;
- the engine's ped walks a **path**: `Ped::UpdateMovementTowardsTarget`
  (`Ped.cpp:6885`) asks the pathfinder for the tiles of the way
  (`PathFinder::ComputePath`) and walks from tile centre to tile centre;
- the **door has to be free**: `Ped::FindUsableCarDoor_467090`
  (`Ped.cpp:6793`) only accepts a door of a car that drives slower than
  `kFpPoint2` (0.2 of a tile per logic tick) and that a pedestrian can
  reach (`Car::IsDoorAccessible_43AFE0`);
- a movement key **cancels the walk**: `Player::DoPedControlInputs_566C80`
  (`Source/Player.cpp:1560`) calls `Ped::CancelEnterCarObjective_45C5C0`
  (`Ped.cpp:1402`) when the player presses a direction, so the player has
  the control of the ped again.  The animation of the ped is not cancelled
  by that - the objective is only cancelled while the ped still walks;
- the **camera** follows the ped while it walks to the car and the **car**
  while the ped climbs in or out of it (`Camera::UpdateFollowPedCamera_436540`,
  `Source/Camera.cpp:664`);
- the car the player gets into is the **nearest car in front** of the ped:
  `CarManager::GetNearestFrontVehicle_445210` (`Source/Car.cpp:976`) moves
  the ped half a tile forward and looks for the nearest car in the sprite
  grid.

**The place of the ped.**  `CarDoorAlignmentSolver` works in the frame of
the car: it takes the offset of the door out of the `CARI` section, moves it
to the side of the car (the same way `Car::GetDoorWorldPosition_43b5a0`
does) and shifts it by the amount that the phase of the animation needs.
At the end the vector is turned with the heading of the car
(`Ang16::RotateVector_41FC90`) and the place of the car is added to it.

- the distance of the ped from its centre is `gCharB4_WorldCollisionOffset`
  = 0.2 tiles;
- the doors 0 and 2 are on the left side of the car, the doors 1 and 3 on its
  right side;
- a door whose offset is a whole tile to the side is a door **in the middle**
  of the car: the engine brings it back to the middle of the car and
  remembers that the offset was past the tile
  (`Car::IsDoorOffsetLarge_43B540`);
- the phase 99 is the ped that is pulled out of a car
  (`Char_Anim_state::Getting_pulled_out_of_car_8`).

**The animation of getting in.**  `Char_Anim_state::Entering_Car_6` (reG2
`Source/char.cpp:923`) has nine frames, and the frame timer is bumped at
the top of `Char::UpdateAnimState_546360` (`char.cpp:698`) and the frame
advances at its end, when the timer is past the limit of the frame
(`mFrameTimer > frame_limit`):

| frame | the phase (the place of the ped) | the sprite | the ticks |
|---|---|---|---|
| 0 | 0 | `baseId + 24 + frame` | 6 (the limit is 5) |
| 1 to 3 | the frame | `baseId + 24 + frame` | 4 (the limit is 3) |
| 4 to 7 | the frame | `baseId + 28 + frame` | 2 (the limit is 1) |
| 8 | - | - | the ped sits behind the wheel |

- the **door opens** in the fifth tick of the first frame
  (`mFrameTimer == 5 && mAnimationFrame == 0`, `char.cpp:1167`);
- a ped that gets into a car whose door is **already open** does not walk to
  the door: it climbs into the car in the frame 4
  (`mFrameTimer == 1 && pDoor->IsStateActive()`, `char.cpp:942`);
- the **carjacking** is a part of the same animation: the frames 9 to 12
  pull the driver out of the car (`char.cpp:1031`, the sprite
  `baseId + 19 + frame`, the limit is 2), and the animation continues in the
  frame 4 (`mAnimationFrame == 13` -> `4`, `char.cpp:1162`);
- the height of the ped is the ground **above** the height of the car
  (`Map_0x370::FindGroundZAboveCoord_4E4E50`, `Source/map_0x370.cpp:2661`),
  which is the height of the car itself when the ground below the ped is a
  block and not a slope.

**The animation of getting out.**  `Char_Anim_state::Exiting_Car_7` (reG2
`Source/char.cpp:1211`):

| frame | the phase (the place of the ped) | the sprite | the ticks |
|---|---|---|---|
| 0 | 7 | `baseId + 36 - frame` | 4 (the limit is 3) |
| 1 | 6 | `baseId + 35` | 4 |
| 2 | 5 | `baseId + 34` | 4 |
| 3 | 4 | `baseId + 33` | 4 |
| 4 to 7 | 0 to 3 | `baseId + 24 + frame` | 2 (the limit is 1) |
| 8 | - | - | the ped is on the ground, the door closes |

The door of an ordinary car is **not** opened while the ped gets out: it is
closed at the end of the animation (`char.cpp:1356`).  Only the door of a
car with a door in the middle of it opens (and stays open), because the ped
climbs through it (`char.cpp:1220`).

**A door in the middle of the car.**  When the offset of the door is a
whole tile to the side (`Car::IsDoorOffsetLarge_43B540`), the engine uses
another variant of both animations: the ped climbs through the door in the
middle of the car, the entering animation uses the phases 7 to 4
(`7 - mAnimationFrame`), the exiting one the phases 0 to 7 (the frame), the
sprite is `baseId + frame` (the walking art of the ped), the limit of the
frame is 1 (getting in) or 0 (getting out) and the door opens at once.

#### What the rebuild does with it

- the place of the ped is `src/cars/door_alignment.rs`
  (`door_alignment`, `door_offset_is_large`): a port of
  `CarDoorAlignmentSolver` with the conventions of the rebuild (the angles
  in degrees, the offsets in 1/64 of a tile);
- the state of the animation is `src/renderer/player/car.rs`
  (`CarTransition`, `CarAnimState`): the car, the door of the car, the frame
  of the animation and the ticks it has been shown;
- the **walk to the door** is `MapRenderer::service_player_walk_to_car`: the
  ped **snaps its rotation** to the direction of the car and runs straight
  to it with the run speed of the engine
  (`Char::UpdateFleeOrRunning_5504F0`: `bSnapRotation` for a ped that is
  going to enter a car).  The ped runs **into the car** - the collision
  with the car stops it - and the animation of getting in starts when the
  ped is at the car (`kFpFiveThirtySeconds` = 5/32 of a tile away from the
  middle of the car).  A ped that waits at the door of a car that drives
  keeps the run art, and the ped gives up when the car is more than four
  tiles away or when the ped cannot move any more;
- a movement key **cancels the walk** (`Player::DoPedControlInputs_566C80` ->
  `Ped::CancelEnterCarObjective_45C5C0`), so the player has the control of
  the ped again;
- the car the player gets into is `MapRenderer::car_near`: the nearest car
  in front of the ped within four tiles
  (`CarManager::GetNearestFrontVehicle_445210`);
- the camera follows the ped while it walks to the car and the **car** while
  the ped climbs in or out (`Camera::UpdateFollowPedCamera_436540`);
- the animation itself is `MapRenderer::service_player_car_transition`: it
  runs on the logic tick of the game, moves the ped to the place of the
  phase of the frame, draws the art of the frame, opens the door of the car
  in the fifth tick of the first frame and closes it at the end of the
  animation of getting out;
- the art of the ped at the door is in the sprite set of the player
  (`gameplay.rs`: `PLAYER_CAR_DOOR_PED`, the whole range from the base of
  the ped, because the variant for a door in the middle of the car uses the
  walking art).

The deviations from the engine:

- the **walk to the door is straight**: the engine's ped uses a pathfinder
  (`Ped::UpdateMovementTowardsTarget`), the rebuild walks towards the car
  and lets the walls of the map stop it.  A ped that cannot move any more
  gives up on the car - the engine's ped gives up when its pathfinder finds
  no path;
- a ped that waits at the door of a car that **drives** waits there until
  the car stands still; the engine's ped gives up on the car at once
  (`Ped::FindUsableCarDoor_467090`) and does not run to a car that drives
  too fast at all;
- a car that drives away from its **driver** is taken at once: the rebuild
  does not make the ped chase a car that drives faster than it can run
  (`gRunOrJumpSpeed_6FD7D0` = 4/64 of a tile per logic tick);
- the driver of a car that the player takes is pulled out of the car at the
  **start** of the animation and not in the frame 9: the car of the traffic
  would drive away for the half second of the carjacking and leave the
  player behind.  The art of the carjacking (the frames 9 to 12) is played
  all the same;
- the ped of the door (`Car_Door::set_ped`) is not kept.

The regressions are `the_ped_walks_to_the_door_of_the_car`,
`the_ped_runs_up_to_the_car_before_it_climbs_in`,
`the_ped_faces_the_car_when_it_walks_to_it`,
`the_player_can_walk_away_while_the_ped_walks_to_the_car`,
`the_ped_waits_at_the_door_of_a_car_that_drives`,
`the_player_cannot_get_into_a_car_that_is_too_far_away`,
`the_ped_gives_up_on_a_car_that_drives_away`,
`the_ped_climbs_into_the_car`,
`the_ped_climbs_out_of_the_car`,
`the_player_cannot_get_into_the_car_while_the_ped_climbs_in` and
`the_ped_climbs_into_a_car_whose_door_is_open` (in
`src/renderer/tests/cars.rs`), and the places of the ped in
`src/cars/door_alignment.rs`.

### 37.23 The sound of the engine of the car

The sound of the engine of the car of the player is the sound of the original
game: a **loop** that plays while the engine of the car runs and whose pitch
and loudness follow the speed of the car.

**The state of the engine.**  Every car of the original game has an engine
with a state (`car_engine_status`, reG2 `Source/Car.hpp:60`), and
`Car::UpdateEngineStatus_441520` (reG2 `Source/Car.cpp:4885`) moves it on
every logic tick:

- a new car has its engine **off** (`off_1`, `Car.cpp:6666`);
- the accelerator or the reverse gear starts it (`starting_4`,
  `CarPhysics::IsAccelerationOrReverseOn` = `mIsForwardGasOn ||
  mIsBackwardGasOn`);
- on the next tick the engine **runs** (`on_3`) and the headlights come on;
- a car that is destroyed (`destroying_5`) ends with a destroyed engine
  (`destroyed_6`), a car that is crushed (`crushed_7`) stays crushed.

The engine of the cars of the traffic runs from the start
(`Car::StartEngine_426E00`).

**The sound.**  `sound_obj::HandleCarEngineSound_4157C0` (reG2
`Source/sound_obj.cpp:2050`) queues the sound of the engine of every car that
is within 36 tiles, and `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`
(reG2 `Source/sound_obj.cpp:2140`) computes its pitch; the sound manager
updates the sample that plays (`sound_obj.cpp:4432-4499`, `AdjustPlaybackRate`
at `:4065`), so there is one voice per car.

- the **sound** is the one of the model of the car
  (`sound_obj::samp_idx_for_model_417AC0`, reG2 `Source/sound_obj.cpp:2439`):
  the compact cars have the sound 4, the sports cars the sound 5, the saloons
  the sound 6, the vans and the pickups the sound 7, the trucks and the buses
  the sound 8 and every other car the sound 3.  A car that is scaled (a toy
  car) has the sound 9;
- the **pitch** (`mRate`) follows the accelerator while the car stands still
  (`round(22000 * gas / 5) + 8000`) and the gears of the car while it drives
  (`round(16000 * speed / gear2) + 12000`, `round(16000 * (speed - gear2) /
  (gear3 - gear2)) + 14600`, `round((speed - gear3) / (max - gear3) * 8000) +
  16000`); a tank and a car in reverse have a plain pitch
  (`round(16000 * speed / max) + 12000`);
- the **loudness** (`mnEmittingVolume`, 0..63) follows the accelerator and the
  gears in the same way (`round(35 * gas / 5) + 25`, ...); a car without a top
  speed is quiet (20);
- the numbers of the engine are the ones of the **model**
  (`gCarInfo_48->mMaxSpeed`, `mGear2Speed`, `mGear3Speed`), so the damage of
  the car does not change the sound of its engine;
- a car **in the air** has its pitch doubled (`Car::IsCarInAir_43A3C0`,
  `mSurfaceType == air_surface_6`);
- the sound manager hands the volume of the sound and the volume of the sound
  effects of the settings to the sound driver
  (`(emittingVol * mSfxVol) >> 7`, `sound_obj.cpp:4659`).

**The sound of the tyres is not the sound of the engine.**  The skidding of
the tyres is a **different** sound: `sound_obj::HandleCarTireScrubSound` (reG2
`Source/sound_obj.cpp:2999`) and `sound_obj::Type_10_HandleCarSkidSound`
(`:3084`) play the sound 22 (`SFX_SKIDDING_ROAD_1`) when the wheels are locked
(`mDriveWheelsLockedQ`) or when the car skids (`mFrontSkid` / `mRearSkid` over
`mSkidThreshhold1/2`), and the pitch of that sound depends on the surface
under the car (`mBlockSpec`).  The rebuild has the skids and the limits, but
not the locked wheels and not the surface group of the block, so the sound of
the tyres is a separate item.

**The note of the plan.**  The plan of the traffic
(`docs/cars-traffic-plan.md`) named `ShowSpeedRevsDamage_5597B0` (reG2
`Source/CarPhysics.cpp:332`) as the source of the engine sound.  That is the
**debug display** of the speed, the gear, the pedals and the damage of the
car: it draws them on the HUD (`gHud_2B00->mTexts.DisplayText`) and it is
called from `Player::ShowDebugInfo` (`Source/Player.cpp:1677`) when the cheat
`bDo_show_instruments` is on.  It has nothing to do with the sound.

#### What the rebuild does with it

- the state of the engine is `src/cars/engine.rs` (`EngineStatus`): the state
  machine of `Car::UpdateEngineStatus_441520`, one state per car
  (`ParkedCarSprite::engine_status`);
- the sound of the engine is `src/cars/engine.rs` (`engine_sound`,
  `engine_rate`, `engine_volume`): the formulas of the engine, the sound of
  the model of the car (`EngineSample::of_model`) and the numbers of the model
  of the car (`ModelPhysics::max_speed`, `gear2_speed`, `gear3_speed`);
- the renderer tells the game the sound of the engine of the car of the player
  (`MapRenderer::engine_sound`): the state of the engine and the sound are
  updated in `MapRenderer::drive_player_car`, on the logic tick of the game;
- the game plays the sound (`GameApp::update_engine_sound` in
  `src/game/audio.rs`): the sample comes from the bank of the city
  (`SfxPlayer::sample_of`), the loop is a voice of the mixer
  (`SoundMixer::start_loop_mono`, `LoopVoice`), its pitch follows the rate of
  the engine (`LoopVoice::set_rate`: the rate of the engine divided by the
  rate of the samples) and its loudness the volume of the engine
  (`LoopVoice::set_gain`: the volume of the engine (0..63) divided by 63,
  times the volume of the sound effects of the settings);
- the **loop points** of the sound come from the bank: the record of the
  index file of a bank is the record of the engine
  (`cSampleManager::SdtEntry`, reG2 `Source/cSampleManager.hpp:6`): the
  offset of the sound, its length, its rate, the distance its start is moved
  by at random, the start of its loop and the end of its loop (`-1` = the end
  of the sound).  The rebuild reads the fields in that order now
  (`src/game/sfx/bank.rs`); the sounds of the engines (3 to 9) loop over their
  whole length.

The deviations from the engine:

- the sound of the engine of the car of the player is played **in the middle**
  (no panning, no distance): the sound of the original game is a sound of the
  world (`mbIs2D = false`), it is panned and made quieter with the distance
  to the car (`ComputePan`, `ComputeEmittingVolume`);
- the engine of a car that **nobody drives** makes no sound: in the original
  game the engine of a car keeps running when the player leaves it (the state
  of the engine stays `on_3`), and the sound of the cars of the traffic is a
  separate item (`sound_obj::HandleAICarEngineSound`, reG2
  `Source/sound_obj.cpp:2820`, the sound 0);
- the sound of the engine that **starts** (`HandleCarEngineStartSound`,
  `sound_obj.cpp:2956`, the sounds 1 and 2), the sound of the **damage** of
  the car (`HandleCarDamageSound`, `:2350`, the sound 21) and the sound of the
  **tyres** are not ported.

The regressions are `the_engine_of_a_car_starts_with_the_accelerator`,
`the_engine_makes_no_sound_while_it_is_off`,
`the_sound_of_the_engine_follows_the_model_of_the_car`,
`the_pitch_of_the_engine_follows_the_accelerator`,
`the_pitch_of_the_engine_follows_the_gears`,
`the_pitch_of_the_engine_of_a_car_in_the_air_is_doubled` (in
`src/cars/engine.rs`), `the_sound_of_the_engine_follows_the_speed_of_the_car`
and `the_sound_of_the_engine_stops_when_the_player_leaves_the_car` (in
`src/renderer/tests/cars.rs`), and the loop of the mixer in
`src/game/mixer.rs`.

### 37.24 The pitch of the engine: the rate of the samples

The rate of the engine (`mRate`) is an **absolute rate in Hz**, not a factor:
the engine hands the rate to the sound driver and the driver plays the
sample of the bank at that rate.  The samples of the banks are 22050 Hz
(`cSampleManager::SdtEntry::mPlayBackRate`), so the pitch of the sound of the
engine is `mRate / 22050` times the pitch of the sample itself.

The reG2 port shows the same thing: the 3D path hands the rate to
`InitialiseChannel3D` and `SetChannel3DFrequency` (`cSampleManager.cpp:633`
and `:680`, called from `sound_obj.cpp:4628`), and the compatibility layer
sets `AL_PITCH = playback_rate / s->mRate` (`port/compat/src/miles3d.cpp:572`),
so the effective rate of the playback is the rate that was asked for.

**The bug.**  The loop of the mixer of the rebuild (`LoopedSamples` in
`src/game/mixer.rs`) resamples the samples of the bank itself: it reads them
at the rate of the device and moves its position by `step()` frames of the
source for every frame that is played.  The position is counted in frames of
the **source** (22050 Hz), while one frame that is played lasts `1 /
device_rate` of a second, so the source has to be read at `speed *
sample_rate` frames per second and

    step = speed * sample_rate / device_rate

The rebuild had the ratio the other way round
(`speed * device_rate / sample_rate`), so the source was read at
`speed * device_rate² / sample_rate²` frames per second: on a device at
48000 Hz and with the samples of the bank at 22050 Hz that is **4.74 times
too fast**, which is about **2.24 octaves too high**.  On a device at the
rate of the samples (22050 Hz) the two formulas are the same, so the test
that came with the mixer could not see the bug.

The sound does not go through the resampler of rodio: the source tells rodio
that its rate is the rate of the device (`LoopedSamples::sample_rate`), so
the mixer of rodio passes the samples through unchanged
(`rodio::source::UniformSourceIterator` with the same rate on both sides,
`rodio::src/source/uniform.rs:38`) and the rebuild does the resampling
itself.

The regressions are `the_sound_is_read_at_the_rate_of_its_samples_on_any_device`
and `the_pitch_of_a_looped_sound_is_the_pitch_that_was_asked_for` (in
`src/game/mixer.rs`).  The second one measures the pitch of a tone of 100 Hz
in the samples of the bank, on devices at 22050, 44100 and 48000 Hz: with the
old formula the tone is heard at 400 Hz on a device at 44100 Hz.

### 37.25 The engine is silent while the game is paused

A menu over the running game pauses the world: the city ambience and the
radio of the car stop there too (`MusicTrack::Paused` in
`src/game/audio.rs`), so the engine of the car of the player has to stop as
well.  The rebuild kept the loop of the engine playing behind the menu.

The fix stops the voice of the engine and forgets it
(`GameApp::silence_engine_sound` in `src/game/audio.rs`); the loop starts
again when the player resumes the game, because the renderer tells the game
the sound of the engine on every logic tick and the voice is missing then
(`GameApp::update_engine_sound`).

The regressions are `the_engine_of_the_car_is_silent_while_the_game_is_paused`
and `the_engine_of_the_car_stops_when_the_player_leaves_the_car` (in
`src/game/tests/audio.rs`).

### 37.26 The trailer of a truck

A trailer is **not** a special kind of car in the original game: the cab and
the trailer are two ordinary cars, and the engine keeps them together with a
small relationship object (`Trailer`, reG2 `Source/Car.hpp:346`).  The
relationship holds the two cars and the state of the hitch; it has no picture
and no model of its own, because the cab and the trailer are two ordinary
cars with their own sprite, their own model, their own damage and their own
doors.  The pool of the engine holds ten of them (`TrailerPool`, reG2
`Source/Car.hpp:1498`).

The rebuild keeps the same shape: `MapRenderer::trailers` holds the pairs and
`MapRenderer::parked_cars` holds the cars; `ParkedCarSprite::trailer_link` is
the place of the pair in the list (`src/renderer.rs`,
`src/renderer/traffic.rs`).

#### The place of the trailer when it is born

`CarManager::SpawnCabAndTrailer` (0x446530, reG2 `Source/Car.cpp:1552`) puts
the cab at its place and the trailer behind it.  The place of the trailer
comes from `SpawnCabAndTrailerHelper` (0x408370, reG2 `Source/Car.cpp:1516`):

* the hitch of the cab is `sTrailerHitchOffset` (0, -30/64 of a tile) behind
  the centre of the cab, turned by the heading of the cab;
* the centre of the trailer is `sTrailerCabOffset` (0, +47/64 of a tile) in
  front of the hitch, turned the same way;
* so the trailer stands **77/64 of a tile behind the cab**, with the heading
  of the cab.

Both cars are put on the ground of their own place
(`CarManager::SpawnCarAtCorrectZ`), so the trailer of a cab on a slope stands
at the height of the ground under the trailer.

The rebuild does the same (`src/cars/trailer.rs::spawn_pose`,
`src/renderer.rs::build_trailer`).

#### The trailer follows the cab

The cab owns the physics: only the physics of the cab runs
(`Trailer::ServicePhysics`, reG2 `Source/Car.cpp:6897`), and the place of the
trailer is **derived** from the place of the cab on every tick
(`Trailer::UpdateTrailerAlignment`, 0x407CE0, reG2 `Source/Car.cpp:6852`):

1. the **rear wheel station** of the trailer is the place the hitch pulls
   (`Car::GetRearWheelOffset`, reG2 `Source/Car.cpp:2004`, the offset of the
   rear wheels of the model, 32/64 of a tile behind the centre of the
   container);
2. the **new heading** of the trailer is the direction from that station to
   the hitch of the cab, clamped to a quarter circle around the heading of
   the cab (`ClampAngleAroundTarget`, reG2 `Source/fix16.cpp:273`); the flag
   `mHitchAngleClamped` remembers that the hitch is bent;
3. the **centre** of the trailer is the hitch minus `sTrailerCabOffset`,
   turned by the new heading;
4. the trailer stands at the **height of the cab** (`mCp3`).

There is one more rule in the same function: when the hitch does not pull the
trailer sideways (the new heading is the heading the trailer already has) and
the cab drives along its own heading
(`CarPhysics::IsVelocityAlignedWithHeading_40F840`), the trailer turns
towards the heading of the cab, but at most at the turn rate of the cab
(`Car::GetMaxTurnRate_440510`, reG2 `Source/Car.cpp:4246`: 0.26 of the speed
of the cab when the cab is 64 pixels high or less, 0.13 when it is higher).
The rebuild does this too (`src/cars/trailer.rs::align_trailer`).

The engine has **no** spring, no damper and no axle for the trailer: the
hitch is a rigid point and the trailer is dragged behind the cab.  The
rebuild does not invent one either.

#### The pair is heavier than the cab

The physics of the cab knows the trailer (`CarPhysics::mpTrailer`):

* `CarPhysics::CalculateMass_559FF0` (reG2 `Source/CarPhysics.cpp:561`): the
  mass of the pair is the sum of the two masses;
* `CarPhysics::GetEffectiveMomentOfInertia_55A050` (`:575`): the moment of
  inertia of the pair is the sum of the two;
* `CarPhysics::ComputeCombinedCenterOfMass_559EC0` (`:539`): the centre of
  mass of the pair is between the centre of mass of the cab and the one of
  the trailer, weighted by the two masses;
* `CarPhysics::GetTrailerAwareTurnRatio_55A100` (`:601`): the wheels of a cab
  that pulls a trailer turn 2.5 times further (`kFpTwoAndHalf`);
* `CarPhysics::EnforceTrailerControlLimits_559B50` (`:399`): while the hitch
  is bent, the reverse gear becomes the foot brake and the steering is
  cancelled when the accelerator is not pressed.

The rebuild has the same five rules (`src/cars/physics.rs`:
`TrailerLoad`, `mass`, `moment_of_inertia`, `center_of_mass_offset`,
`info_turn_ratio` and `enforce_trailer_control_limits`).

The handling of the cab **changes** with the trailer
(`Car::GetCarModelForPhysics_43A850`, reG2 `Source/Car.cpp:2238`):
`TRUKCAB1` (63) with a trailer drives with the handling of `TRUKCAB2` (64)
and `TRUKCAB2` without a trailer drives with the handling of `TRUKCAB1`.  The
numbers come from `nyc.gci` (the mass is the mass of the file times 1.1):

| model | mass | thrust | turn ratio | top speed |
|---|---|---|---|---|
| 63 `TRUKCAB1` | 20.9 | 0.175 | 0.7 | 0.175 |
| 64 `TRUKCAB2` | 20.9 | 0.3 | 0.527 | 0.165 |
| 65 `TRUKCONT` | 33 | 0 | - | 0.95 |

The stronger thrust of `TRUKCAB2` is not a detail: the force of the engine of
the truck has to beat the dead zone of the engine
(`Fix16_Point::ApplyDeadZone`: a force whose two parts add up to less than
1/256 is thrown away) with the mass of the container.  With the data of the
game the loaded pair starts to move only after about **13 ticks** of held
accelerator (the gas pedal has to reach 3.5 of its 5).  That is the
behaviour of the original game, not a defect of the rebuild.

#### Picking a trailer up

`Car::TryHitchTrailer_442810` (reG2 `Source/Car.cpp:5764`) is called for
every truck cab that has no trailer (`Source/Car.cpp:6093`).  The engine
collects the trailers of the world in `gTrailerHitchCandidates` while it
tests the collisions (`Source/Car.cpp:2455`) and then compares the two
hitches:

* `offset = hitch_this - hitch_car` and `hitch_dist = |offset|`;
* the trailer is in reach when `hitch_dist < kHitchPullDist` (8/64 of a
  tile) **and** the difference of the heights is less than `kHitchPullDist`
  as well;
* while the flag `car_flag::TrailerDetached` (0x1, reG2
  `Source/car_flags.hpp:11`) is set, the cab does not take the trailer
  again; the flag is cleared when the trailer is too far away or when there
  is no trailer at all;
* a trailer nearer than `kHitchAttachDist` (3/64 of a tile) is hitched at
  once (`Car::AttachTrailer_4427A0`, reG2 `Source/Car.cpp:5730`) and the
  headlights of the cab flash;
* a trailer that is nearer but not that near is **pulled** towards the cab:
  the engine sets the velocity of the trailer towards the hitch
  (`CarPhysics::SetVelocityTowardTarget`, reG2 `Source/CarPhysics.cpp:659`)
  and the trailer slides 1/64 of a tile per tick towards it.

The rebuild does the same for the truck of the player
(`MapRenderer::try_hitch_trailers`, `src/renderer/car.rs`), with one
difference: the engine looks for the trailer whose **picture** touches the
picture of the cab (the sprite grid has no counterpart in the rebuild), so the
rebuild looks for the trailer whose hitch is the nearest one.

#### The flatbed and the small car

The script command of a car (`ScriptThread::SCRCMD_CAR_DECSET_503BC0`, reG2
`Source/ScriptThread.cpp:490`) reads the model of the trailer from
`mTrailerId` (the field at the offset `0x1E` of the record):

* `-1` is no trailer at all;
* `-2` is a **small car**: `CarManager::SpawnCar_426AC0` spawns the car with
  the scale 0.5, so it is half as big as the other cars (the engine also
  locks it and sets the flag `car_flag::MiniCar`);
* any other value is the model of the trailer.  A flatbed (`TRUKTRNS`, 66) is
  the exception: it does not pull a trailer, it **carries** its cargo.  The
  engine spawns the cargo as a car of its own and attaches its picture to the
  picture of the flatbed, turned by 180 degrees (`Sprite::AttachSprite`, reG2
  `Source/ScriptThread.cpp:540` and `Source/sprite.cpp:2441`).  The rebuild
  draws the cargo the same way (`src/renderer/mesh.rs`).

A trailer cannot be entered: the `trailer` bit of the `info_flags` of the
model (`CARI`) refuses it (`Car::IsEnterable_445360`).

#### What the rebuild does not do

* the traffic of the rebuild does not pull trailers, and only the truck of
  the player looks for a trailer that stands near its hitch;
* the detaching of a trailer (`Car::DoDetachTrailer_4418A0` and
  `Car::FlashAndDetachTrailer_4418B0`, reG2 `Source/Car.cpp:5054` and
  `:5063`) is not ported, so the flag `car_flag::TrailerDetached` is never
  set by the game;
* the headlights of the cab do not flash when a trailer is hitched (the
  rebuild has no headlights of the cars);
* the small car of the script is half as big, but it is not locked and the
  flag `car_flag::MiniCar` is not set.

#### The tests

The geometry of the trailer is tested in `src/cars/trailer.rs` (the place of
the trailer behind the cab, the two hitches, the turn towards the hitch, the
clamp of the heading, the turn rate of the cab and the remap of the
handling).  The physics of the pair is tested in `src/cars/physics.rs` (the
mass, the inertia, the centre of mass, the turn ratio, the slower
acceleration and the limits of a bent hitch).  The world is tested in
`src/renderer/tests/cars.rs` (the trailer of a car of the script, the small
car, the flatbed with its cargo, the trailer that follows the cab, the
handling of the truck that pulls a trailer, the hitching of the trailer that
stands near the hitch of the truck, the pull of a trailer that is too far
away and the flag of a detached trailer).

### 37.27 Two cars that touch each other

The user found that two cars that touch each other get stuck, catch fire and
explode.  The reason is a rule of the engine that the rebuild did not have:
**a car without a driver is a car with a physics**.

#### The physics of a car without a driver

The physics of a car is not there from the start: it is allocated when the car
is hit (`Car::SetupCarPhysicsAndSpriteBindingWithTrailer_43BCA0`, reG2
`Source/Car.cpp:3101`, called from `CarPhysics::HandleCarCollision_55FF20`,
reG2 `Source/CarPhysics.cpp:2541`) or when somebody drives it
(`Car::InitCarAIControl_440590`, reG2 `Source/Car.cpp:4272`).  A car of the
level script that nobody has touched yet has no physics at all.

A car that **has** a physics is serviced on every tick, whoever drives it:

* `CarManager::CarsService_446790` (reG2 `Source/Car.cpp:1659`) walks the pool
  of the cars (`gCar_BC_Pool->mPool.UpdatePool()`);
* every car of the pool calls `Car::Service_442190`, which calls
  `Car::ServicePhysics_442190` (reG2 `Source/Car.cpp:5439`);
* that calls `CarPhysics::ProcessCarPhysicsStateMachine_562FE0` (reG2
  `Source/CarPhysics.cpp:3708`).

A car without a driver is in the **state 1** of that state machine (reG2
`Source/CarPhysics.cpp:3725`): the pedals are free and the steering wheel
stands still, but the car keeps its speed, it rolls down a slope and a crash
pushes it away.  That is what lets the cars of the world drive apart after a
crash.

When the car without a driver stands still for 20 ticks
(`CarPhysics::UpdateLastMovementTimer_562FA0`, reG2
`Source/CarPhysics.cpp:3687`), the engine **frees** its physics
(`Car::ServicePhysics_442190`: `DeAllocateCarPhysicsWithTrailer` when the car
has no driver).  The car keeps its place and it gets a new physics when it is
hit again.

#### The damage of a crash

Both cars of a crash take the damage of the crash.  `CarPhysics::
HandleCarCollision_55FF20` (reG2 `Source/CarPhysics.cpp:2530`) computes the
impulse of the crash, gives it to the two cars the other way round
(`ApplyImpactForcesAndDamage`, reG2 `Source/CarPhysics.cpp:2641`) and calls
`Car::ApplyImpactDamage_43D5D0` for **both** cars (reG2
`Source/CarPhysics.cpp:2628` and `:2652`).  The damage is the impulse of the
crash times 200 (`Car::AccumulateDamage_43DA90`, reG2
`Source/Car.cpp:3689`); the car catches fire at 16000 and explodes at 32000.

A car that hits the **same** car twice in one tick does not crash twice:
`CarPhysics::StepMovementAndCollisions_55E470` (reG2
`Source/CarPhysics.cpp:1944`) remembers the sprites it has hit
(`hit_sprites`) and puts the car back where it was
(`restore_saved_physics_state`) when it hits one of them again.

#### What the rebuild does now

The rebuild had no physics for the cars that nobody drives
(`ParkedCarSprite::physics` was `None` and such a car was never simulated),
so the car of the player pushed into the same parked car on **every** tick:
every tick was a crash with damage, and the damage grew until the car caught
fire and exploded.  The rebuild now:

* simulates the cars that nobody drives (`MapRenderer::move_standing_cars`,
  `src/renderer/car_standing.rs`), with the state 1 of the engine: no gas, no
  steering, but the car keeps its speed and rolls down a slope;
* gives a car that is hit the physics of its model
  (`src/renderer/car_sweep.rs::dispatch`, the place of the car comes from its
  sprite);
* gives **both** cars of a crash the damage of the crash
  (`src/renderer/car.rs::drive_player_car`, `src/renderer/car_standing.rs`,
  `src/renderer/traffic/drive.rs`);
* crashes only once when a car hits the same car twice in one tick
  (`src/renderer/car_sweep.rs::move_and_collide`);
* frees the physics of a car without a driver that stands still for 20 ticks
  (`CarPhysics::update_last_movement_timer`, `src/cars/physics.rs`).

The trailer of a cab is not simulated on its own: its place is the place of
its cab (`Trailer::UpdateTrailerAlignment_407CE0`, see §37.26).

#### The tests

The regressions are in `src/renderer/tests/cars.rs`:
`a_parked_car_is_pushed_away_and_takes_the_same_damage`,
`a_bump_does_not_set_the_cars_on_fire`,
`the_cars_drive_apart_after_a_crash` and
`the_player_and_a_traffic_car_push_each_other_away`.

## 38. The credits roll **[implemented in gta2-rs]**
The roll of the credits is not hard-coded in the original game: it is read
from the GXT file and parsed at run time.

### 38.1 The text of the roll

The entry `credits` of the GXT file (the key is at `0x56EC94`) holds the whole
roll of the original game as one string of 9774 characters.  The routine at
`0x449D70` parses it:

- `*` ends a line.  A `*` at the **start** of a line is an empty line: it
  draws nothing but adds 20 points to the position of the roll
  (`addl $0x14,%edi` at `0x449DC7`).
- `#` followed by a letter is the colour of the line that follows it:
  `W` is 0 (white), `C` is 1 (cyan), `B` is 2 (blue), `G` is 3 (green) and
  every other letter is 4 (red).  The colour of `C` is computed with the
  `subw $0x43` / `negw` trick at `0x449E06`.
- A line without a colour code is white.
- The white space **between** the lines is skipped, the white space inside of
  a line is kept: the routine at `0x449D30` that reads the characters skips
  the spaces only when it is asked to.
- The roll holds at most 600 lines of 50 characters; the records are 108
  bytes long and the array of them sits at the offset `0xEDFA` of the front
  end object.

The English entry of the original game has 508 lines of text and 273 empty
lines; the longest line is 28 characters.

#### The empty lines at the start of the roll

The entry begins with **twenty empty lines**, but they do not delay the roll.
The space of a line is stored in the record of the line that follows it
(`movw %di,0x4(%esi)` at `0x449E28`, the field `+4` of the record), and both
routines of the roll read the space of the line **after** the one they draw:

- the routine that scrolls the roll (`0x453480`) raises the index of the
  record first (`incw 0x1eb24(%esi)` at `0x453508`) and only then adds the
  space of the new record (`movw 0xee00(%esi,%eax,4),%cx` at `0x453527`);
- the routine that draws the roll (`0x453590`) draws the record at the
  current position and adds the space of the **next** record before it draws
  it (`movw 0xee00(%edx,%ecx,4),%ax` at `0x4537B6`).

The space of the first record is therefore never used: the roll starts with
the first line of text at the bottom of the screen and the empty lines at its
start are ignored.

### 38.2 The font and the palettes of the roll

The roll is drawn with **font 9** of `data\fstyle.sty`: the small one, 16x18
pixels, with white letters and a red shadow.  The colour of a line is not a
font of its own - the engine swaps the **palette** of the font for the colour
of the line.  The routine at `0x482410` turns the colour of the line into
the number of the palette, and the front end style file holds a set of
palettes for the roll that **no sprite of the file uses**:

| Physical palette | Colour of the body of the letter |
| ---------------- | ------------------------------- |
| 24 | blue `[59,167,247]` |
| 25 | red `[183,35,35]` |
| 26 | white `[255,255,255]` with a red shadow |
| 27 | cyan `[0,230,218]` |
| 28 | green `[7,230,0]` |

The red font 12 of the style file is **not** used for the roll: its letters
have a blue shadow (the ramp of its palette starts with `[59,159,239]`), and
the red of the menus belongs to the selected entry of a menu (font 5).

### 38.3 What the rebuild implements

`src/game/credits.rs` parses the entry of the GXT file with the semantics of
the engine, `src/sty_font.rs` can draw a glyph with another physical palette
(`TextStyle::with_palette`), and `src/game/menu/intro.rs` draws the roll with the
font 9 and the palette of the colour of every line.  The font of the roll is
18 pixels high and the engine gives every empty line 20 points, so a line of
the roll is 20 points high.  Like the engine, the rebuild ignores the space
that is stored above the first line of the roll, so the empty lines at the
start of the entry do not delay the roll.


