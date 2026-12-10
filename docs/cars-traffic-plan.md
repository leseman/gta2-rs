# Cars and traffic: status and project plan

This document records the current state of the car/traffic implementation, the
gaps against the original engine, the defects to fix first, a phased plan, and
the questions that need another agent with Ghidra/REA access.

The engine behaviour is taken from the decompiled sources of the public RE
projects `CriminalRETeam/gta2_re` and `reG2-project/reG2`; see
`docs/game-re.md` §37 for the facts and the addresses of the functions.

## Bottom line

Traffic is a **partial implementation**, not an engine-faithful one:

- Parked cars, base car sprites/remaps, collision footprints, basic entry/exit,
  and bullet damage/explosion are implemented.
- The spawning follows the engine: the four edges of the view, five tiles
  outside it, the density formula of the engine, the exact green arrows of the
  road blocks and the five lanes of a road.
- The driving is still a kinematic approximation: the cars follow the arrow of
  their block, but they have no physics, no route finder and no drivers.
- Driving physics, driver peds, traffic lights, wrecks/damaged-car deltas,
  trailers, proper AI, and engine audio are missing.
- The per-model handling (top speed, thrust, gears, ...) can be read from
  the original `nyc.gci`; what is not implemented is *using* it for driving.

At the time of writing, `cargo test --lib` passes: 536 tests, 0 failures.

## The modules of the traffic

The traffic lives in `src/renderer/traffic.rs` and its submodules, so that no
file grows too large:

| file | what is in it |
|---|---|
| `src/renderer/traffic.rs` | the types (`ParkedCarSprite`, `TrafficState`, `TrafficModels`), the damage of the cars, the removal of a car and the tick that runs the whole traffic system |
| `src/renderer/traffic/arrows.rs` | the road arrows of the map blocks, the `road_direction` values and the lanes of a road |
| `src/renderer/traffic/spawn.rs` | the spawner: the density of the traffic, the edges of the view, the lanes, the car models and the speed bands |
| `src/renderer/traffic/drive.rs` | the driving: the arrow of the road, the speed, the collisions and the cars that leave the view |

The phases below add their files to the same place:

| phase | new file | what is in it |
|---|---|---|
| 1 | `src/cars.rs` | the `.gci` parsing (`ModelPhysics`, `CarInfoTable`); the `CARI` fields live in `src/sty.rs` |
| 2 | `src/renderer/traffic/spawn.rs` (grows) | the blocked direction, the spawn rectangle, the visibility and the zone checks |
| 3 | `src/cars/physics.rs` | the `CarPhysics` component: the acceleration, the drag, the steering, the gears and the collision sweep |
| 3 | `src/cars/player.rs` | the controls of the player behind the wheel |
| 4 | `src/renderer/traffic/ai.rs` | the route finder of the AI: the junctions, the red arrows and the lane keeping |
| 5 | `src/cars/damage.rs` | the damage of the cars, the wrecks and the blast damage |
| 6 | `src/renderer/traffic/lights.rs` | the traffic lights and their phases |

## Capability table

| Area | Status | Evidence | Gap |
|---|---|---|---|
| Road blocks + arrows | Implemented | `map.rs:661-700`, `traffic/arrows.rs` | The red arrows are parsed but not used yet (Phase 4). |
| Zone car density/ratios | Partial | `map.rs`, `traffic/spawn.rs` | `police_car_ratio`, `gang_car_ratio`, `good`, `bad`, `average`, `police` and `gang` model selection are wired; the gang list fills only when gangs exist, and `wanted_level` can scale the density. |
| `CARI` data | Implemented (read) | `sty.rs`, `src/cars.rs` | The `CARI` fields `passengers`, `wreck`, wheel/window offsets, `info_flags_2`, `doors`, remaps and flags are read; which are *used* by the game is per feature. |
| Script parked cars | Partial | `scr.rs`, `renderer.rs` | The scripted trailer field `mTrailerId` at offset `0x1E` is parsed; cab+trailer spawning is missing. |
| Base sprite + remap rendering | Implemented | `mesh.rs:613-657`, `player.rs:1977-2023`, `sty.rs:508-514` | Dents/doors/lights from `DELS`/`DELX` are not drawn (`docs/game-re.md:2738-2740`). |
| Car collision footprint | Implemented | `renderer.rs:407-430`, `peds.rs:501-518`, `docs/game-re.md:2819-2830` | Uses axis-aligned half-extents, not rotated boxes. |
| Enter/exit | Partial | `renderer.rs:479-561` | `car_near` is a ±0.8 AABB, not nearest-in-front; entry teleports to car centre; exit is approximate; traffic cars are enterable despite drivers being absent. |
| Trailer non-entry | Partial | `renderer.rs`, `sty.rs`, `scr.rs`, `mesh.rs` | Only CARI `trailer` bit is checked; the scripted trailer model is parsed but cab+trailer spawning is not implemented. |
| Traffic spawner | Partial | `traffic/spawn.rs` | Density, edges, arrows, 5-tile lane checks, lane slots, blocked direction, map + sprite + zone + visibility rectangle checks, cap, `spawn_block`, random remap incl. own palette, driver, AI/engine flags, speed/model/threshold are in; full `mRecycledCars`/`mProtoRecycledCars` accounting and the remaining original `SpawnTrafficCarFacing` / police fallbacks are not. |
| Traffic AI | Partial | `traffic/drive.rs` | Kinematic approximation; no full physics, junction logic, red-arrow avoidance, lights, or chase states. |
| Player driving | Missing | `gameplay.rs:559-564`, `renderer.rs:901-907`, `player.rs:1637-1675` | In-car mode only runs `update_world`; no gas/brake/steer/gears/handbrake/collision physics. |
| Damage/destruction | Partial | `combat.rs:625-655`, `traffic.rs`, `docs/game-re.md:1680-1706` | Health `100` is invented; no burning wreck, blast radius, collision damage, fire, or damaged-car sprites. |
| Driver peds | Missing/stub | `peds.rs:59-60`, `docs/game-re.md:2650-2654` | `PedKind::CarThief` exists but its objective is not implemented; no `SpawnDriverPed`. |
| Traffic lights | Missing | only static `LGHT` lights in `map.rs:1460-1492` | Manager cheat `skip_traffic_lights` is known (`manager-re.md:912`), but no game-side light state/phase. |
| Engine audio | Missing | `game/audio.rs` has radio only | No engine sound tied to car state/speed. |
| Save/persistence | Deliberately omitted | `gameplay.rs:478-480`, `player.rs:1189-1190` | Saves restore progress, not player/car world state. |

## Defects worth fixing before adding features

The first ten defects were found by the review of the traffic; the ones with a
**[fixed]** in front of them are done in Phase 0.

1. **[fixed] Traffic can stop moving entirely.**
   `tick_traffic` returns immediately when the cap is reached
   (`traffic.rs:324-326`) and also returns immediately after a successful spawn
   (`traffic.rs:355-360`). `move_traffic` at line 363 therefore only runs when
   spawning fails and the count is below the cap.
   The movement is now the first step of the tick and always runs.

2. **[fixed] Despawned traffic cars become permanent parked cars.**
   `move_traffic` sets `car.traffic = None` at `traffic.rs:728-734` but leaves
   the car in `parked_cars`. They keep blocking movement and can be entered.
   The cars that left the view are now taken out of the world
   (`MapRenderer::remove_car`), and the player and the radio stations follow
   the cars that shifted their index.

3. **[fixed] Tile lookup uses `.round()` on tile centres.**
   Spawns use `xi + 0.5`, but `road_arrow_at`/movement round that back with
   `car.x.round()` / `car.y.round()` (`traffic.rs:638-640`). In the current test
   map only lane offset `-1` lands on the rounded road row; other lane offsets
   lose their arrow. The passing test at `tests.rs:5614` succeeds because the
   deterministic RNG happens to choose that offset.
   The lookup uses `floor()` now.

4. **[fixed] Lane offset is immediately corrected toward zero.**
   `traffic.rs:680-687` stores a lane offset, then drives `lateral_error` to
   zero. The chosen lane slot is effectively discarded.
   The lane offset is the lane the car drives in now.

5. **[fixed] Movement direction is frozen.**
   The car turns visually via `target_angle` (`traffic.rs:654-671`) but moves
   using the original `traffic.direction` (`traffic.rs:689-692`).
   The car drives along its heading now, so it follows the road it turns onto.

6. **[fixed] Spawner is hard-coded rather than view-driven.**
   Fixed `16×12` tile bounds at `traffic.rs:381-383` and hard-coded scan ranges
   at `410-420`, instead of `view_bounds()` from `renderer.rs:909-918`.
   The spawner walks the edges of `view_bounds()` now, five tiles outside them.

7. **[fixed] Density formula is not the engine formula.**
   `threshold = 100 - density / 5` at `traffic.rs:345-350` is an invention. The
   notes describe `(width * height) / 86 * wanted_scale` plus an `rng(5)`
   attempt loop (`docs/game-re.md:2952-2959`).
   The rebuild uses the formula of the engine, the padded view bounds and the
   spawn threshold of the player.

8. **[fixed] Cap is wrong.**
   `MAX_TRAFFIC_CARS = 12` at `traffic.rs:54-58`; the engine cap is 16
   (`docs/game-re.md:2963`).

9. **Partly fixed: Car vector indices are used as stable identities.**
   Player, radio stations, and debug output reference `parked_cars` by index
   (`player.rs:557`, `audio.rs:620-642`, `renderer.rs:566`). `damage_car` shifts
   indices on removal (`traffic.rs:224-238`), but radio mappings keyed by index
   are not shifted.
   The radio stations now follow the cars that are removed; the stable ids of
   the cars are still to come (Phase 5).

10. **[fixed] Traffic shares the pedestrian RNG.**
    `ped_rng` drives both systems (`traffic.rs:354`, `398`, `480`, `502`,
    `530-536`), so adding traffic changes pedestrian behaviour.
    The traffic has its own stream (`MapRenderer::traffic_rng`).

## Phased plan

### Phase 0 — Fix foundations and make behaviour observable **[done]**

- Separate spawn and movement in `tick_traffic`; never skip movement because a
  spawn succeeded or the cap was reached.
- Use `view_bounds()` for spawn edges; use `floor()` for tile lookup instead of
  `round()`.
- Give traffic its own RNG stream.
- Add deterministic tests for: movement every tick, cap behaviour, all four
  spawn edges, all lane offsets, red/green arrow handling, despawn removal, and
  index stability.
- Update `docs/game-re.md` §37 from "not implemented" to an accurate
  partial-status description.
- Make a plan which modules (files) are required to add, so we don't end up with very large files.

What Phase 0 did:

- the traffic module is split into `traffic.rs`, `traffic/arrows.rs`,
  `traffic/spawn.rs` and `traffic/drive.rs` (the table above);
- the spawner follows the engine: the five cases of
  `MakeTrafficForCurrCamera_5832C0`, the edges of the view five tiles outside
  it, the density formula, the spawn threshold of the player, the exact green
  arrow of the tiles of the car's rectangle, the five lanes of the road, the
  speed bands and the chance that a car appears at all;
- the cars follow the arrow of their block, drive along their heading, brake
  for the cars and the pedestrians in their way and are taken off the road when
  they are too far away from the player;
- the cars that are removed shift the index of the player and of the radio
  stations;
- nine new tests in `src/renderer/tests.rs` and one in `src/game/tests.rs`.

### Phase 1 — Data completeness

- Parse the missing `CARI` fields: passengers, wreck, wheel/window offsets,
  `info_flags_2`, and doors.
- Parse the scripted trailer field from `SCR_CAR_DATA`.
- Represent green and red arrows separately; preserve slope/gradient checks
  from the engine spawner.
- Read the `.gci` file of the city (`data/nyc.gci`) into a `ModelPhysics`
  table, so that every car model has its top speed, its thrust and its gears.
- Use police/gang ratios and wanted-level scaling.

### Phase 2 — Spawner fidelity **[mostly done]**

Implemented:

- documented density formula, padded view, 5-tile-outside scanning, inward
  rectangle scan, 5-tile arrow column, lane slots, blocked direction;
- spawn-rect checks: matching road + exact arrows, map walls, car/ped/player
  collisions, traffic-light zones, visibility against padded view;
- 16-car cap, `spawn_block`, cap release on removal, parked-car separation;
- `AssignRandomRemap`, including the "no remap" choice;
- dummy driver ped (`DriverPed::dummy_driver`), AI control, started engine.

Still missing for full fidelity:

- split `mRecycledCars` + `mProtoRecycledCars` accounting (currently one
  traffic-car count); `DespawnSoon` is represented by removal;
- `SpawnTrafficCarFacing`, `bOwnerMoving`, police-3 fallbacks in
  `MakeTrafficForCurrCamera`, roadblock hooks;
- render/schedule a separate ped inside the car (driver state is stored on
  the car); original `mSpawnBlock` recycling details;
- full `IsRectBlockedByMap` port (currently matching road + boundary walls +
  diagonal check + slope checks);

### Phase 3 — Driving and physics

- Route throttle/brake/steer/handbrake into the in-car path in `gameplay.rs`.
- Introduce a `CarPhysics` component with acceleration, drag, steering, gears,
  collision sweep, and z/slope handling.
- Keep the player/camera attached to the driven car; exit through the parsed
  door positions.
- Reuse this physics for traffic rather than the current kinematic movement.
- Note that car physics are determined in the `nyc.gci` file in the original GTA2 game files.

### Phase 4 — Traffic AI

- Implement arrow-plane target selection, junction turns, red-arrow avoidance,
  halting, obstacle avoidance, and police/gang chase states.
- Make peds react to moving cars instead of only blocking them.
- Replace the current `direction`/`rotation` split with one consistent heading.

### Phase 5 — Damage, occupants and visuals

- Add engine damage constants, burning/wreck sprites, `DELS`/`DELX` damage
  overlays, blast damage to nearby peds/player/cars, and collision damage.
- Model driver visibility, death, and car-thief stealing behaviour.
- Use stable car IDs rather than vector indices for player occupancy and radio
  state.

### Phase 6 — Traffic lights

- Add a traffic-light data source and phase timing; wire the AI to stop at red
  lights.
- Respect the existing `skip_traffic_lights` manager cheat concept.

### Phase 7 — Audio and persistence

- Add engine sound tied to speed/state/gear.
- Decide whether car state should be saved; current behaviour deliberately
  restores progress only.

## Questions for a Ghidra/REA agent

1. Exact layouts/offsets of `Car`, `CarAI`, `CarPhysics`, `TrafficSpawner`, and
   the traffic-light structures.
2. Traffic-light storage, phase timing, map/script source, and how `CarAI`
   queries red/green state.
3. Car damage thresholds, damage sources, burn/wreck sequence, and explosion
   radii/damage.
4. `DELS`/`DELX` selection for dents, doors, lights, and wreck stages.
5. Physics constants: acceleration, drag, gear ratios, max speeds, wheel
   offsets, slip, collision response, skid marks.
6. Exact `SpawnTrafficCar_582480` parameters: view padding, lane-slot
   distribution, RNG streams, visibility/blocking/zone-overlap tests, and
   recycling/despawn rules.
7. `GetNearestFrontVehicle_445210` and door-based enter/exit rules, including
   blocked exits and traffic cars with drivers.
8. Meaning of the remaining `CARI` fields and the `car_model_enum` name table.
9. Police/gang wanted-level scaling and model selection.
10. Save-game fields for car state, if persistence is required.

Most of these questions are answered by the decompiled sources of
`CriminalRETeam/gta2_re`; the ones that are still open are marked in
`docs/game-re.md` §37.
