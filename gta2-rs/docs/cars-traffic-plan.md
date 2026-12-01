# Cars and traffic: status and project plan

This document records the current state of the car/traffic implementation, the
gaps against the original engine, the defects to fix first, a phased plan, and
the questions that need another agent with Ghidra/REA access.

Research was done by reading the source and the RE notes only. The game binary
was not launched. No implementation was done as part of this research.

## Bottom line

Traffic is a **partial kinematic prototype**, not an engine-faithful
implementation:

- Parked cars, base car sprites/remaps, collision footprints, basic entry/exit,
  and bullet damage/explosion are implemented.
- Spawning and movement exist, but several control-flow and coordinate bugs
  make them unreliable.
- Driving physics, driver peds, traffic lights, wrecks/damaged-car deltas,
  trailers, proper AI, and engine audio are missing.
- `docs/game-re.md` §37 still says traffic is "not yet implemented"; that is
  stale relative to the code.

At the time of writing, `cargo test` passes: 339 tests, 0 failures. The working
tree is otherwise clean apart from the untracked `notes/GTA2 Scripting.doc`.

## Capability table

| Area | Status | Evidence | Gap |
|---|---|---|---|
| Road blocks + arrows | Implemented | `map.rs:342-363`, `traffic.rs:275-296` | Only first green arrow is used; red arrows ignored. |
| Zone car density/ratios | Partial | `map.rs:106-129`, `map.rs:1228-1234` | `police_car_ratio` and `gang_car_ratio` parsed but unused; `traffic.rs:604-621` uses only good/bad. |
| `CARI` data | Partial | `sty.rs:95-141`, `sty.rs:439-500` | `passengers`, `wreck`, wheel/window offsets, `info_flags_2` and doors are placeholders/zero at `sty.rs:455-463`, `486-495`. |
| Script parked cars | Partial | `scr.rs:131-147`, `renderer.rs:393-455` | Script trailer field at offset `0x1E` is not parsed (`ScrCar` at `scr.rs:173-186`); cab+trailer spawning missing. |
| Base sprite + remap rendering | Implemented | `mesh.rs:613-657`, `player.rs:1977-2023`, `sty.rs:508-514` | Dents/doors/lights from `DELS`/`DELX` are not drawn (`docs/game-re.md:2738-2740`). |
| Car collision footprint | Implemented | `renderer.rs:407-430`, `peds.rs:501-518`, `docs/game-re.md:2819-2830` | Uses axis-aligned half-extents, not rotated boxes. |
| Enter/exit | Partial | `renderer.rs:479-561` | `car_near` is a ±0.8 AABB, not nearest-in-front; entry teleports to car centre; exit is approximate; traffic cars are enterable despite drivers being absent. |
| Trailer non-entry | Partial | `renderer.rs:425-430`, `sty.rs:173-175`, `mesh.rs:127-131` | Only CARI `trailer` bit is checked; scripted trailer model remains unparsed. |
| Traffic spawner | Partial / buggy | `traffic.rs:318-568` | See defects below. |
| Traffic AI | Partial / buggy | `traffic.rs:623-736` | Kinematic approximation; no full physics, junction logic, red-arrow avoidance, lights, or chase states. |
| Player driving | Missing | `gameplay.rs:559-564`, `renderer.rs:901-907`, `player.rs:1637-1675` | In-car mode only runs `update_world`; no gas/brake/steer/gears/handbrake/collision physics. |
| Damage/destruction | Partial | `combat.rs:625-655`, `traffic.rs:178-252`, `docs/game-re.md:1680-1706` | Health `100` is invented; no burning wreck, blast radius, collision damage, fire, or damaged-car sprites. |
| Driver peds | Missing/stub | `peds.rs:59-60`, `docs/game-re.md:2650-2654` | `PedKind::CarThief` exists but its objective is not implemented; no `SpawnDriverPed`. |
| Traffic lights | Missing | only static `LGHT` lights in `map.rs:1460-1492` | Manager cheat `skip_traffic_lights` is known (`manager-re.md:912`), but no game-side light state/phase. |
| Engine audio | Missing | `game/audio.rs` has radio only | No engine sound tied to car state/speed. |
| Save/persistence | Deliberately omitted | `gameplay.rs:478-480`, `player.rs:1189-1190` | Saves restore progress, not player/car world state. |

## Defects worth fixing before adding features

1. **Traffic can stop moving entirely.**
   `tick_traffic` returns immediately when the cap is reached
   (`traffic.rs:324-326`) and also returns immediately after a successful spawn
   (`traffic.rs:355-360`). `move_traffic` at line 363 therefore only runs when
   spawning fails and the count is below the cap.

2. **Despawned traffic cars become permanent parked cars.**
   `move_traffic` sets `car.traffic = None` at `traffic.rs:728-734` but leaves
   the car in `parked_cars`. They keep blocking movement and can be entered.

3. **Tile lookup uses `.round()` on tile centres.**
   Spawns use `xi + 0.5`, but `road_arrow_at`/movement round that back with
   `car.x.round()` / `car.y.round()` (`traffic.rs:638-640`). In the current test
   map only lane offset `-1` lands on the rounded road row; other lane offsets
   lose their arrow. The passing test at `tests.rs:5614` succeeds because the
   deterministic RNG happens to choose that offset.

4. **Lane offset is immediately corrected toward zero.**
   `traffic.rs:680-687` stores a lane offset, then drives `lateral_error` to
   zero. The chosen lane slot is effectively discarded.

5. **Movement direction is frozen.**
   The car turns visually via `target_angle` (`traffic.rs:654-671`) but moves
   using the original `traffic.direction` (`traffic.rs:689-692`).

6. **Spawner is hard-coded rather than view-driven.**
   Fixed `16×12` tile bounds at `traffic.rs:381-383` and hard-coded scan ranges
   at `410-420`, instead of `view_bounds()` from `renderer.rs:909-918`.

7. **Density formula is not the engine formula.**
   `threshold = 100 - density / 5` at `traffic.rs:345-350` is an invention. The
   notes describe `(width * height) / 86 * wanted_scale` plus an `rng(5)`
   attempt loop (`docs/game-re.md:2952-2959`).

8. **Cap is wrong.**
   `MAX_TRAFFIC_CARS = 12` at `traffic.rs:54-58`; the engine cap is 16
   (`docs/game-re.md:2963`).

9. **Car vector indices are used as stable identities.**
   Player, radio stations, and debug output reference `parked_cars` by index
   (`player.rs:557`, `audio.rs:620-642`, `renderer.rs:566`). `damage_car` shifts
   indices on removal (`traffic.rs:224-238`), but radio mappings keyed by index
   are not shifted.

10. **Traffic shares the pedestrian RNG.**
    `ped_rng` drives both systems (`traffic.rs:354`, `398`, `480`, `502`,
    `530-536`), so adding traffic changes pedestrian behaviour.

## Phased plan

### Phase 0 — Fix foundations and make behaviour observable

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

### Phase 1 — Data completeness

- Parse the missing `CARI` fields: passengers, wreck, wheel/window offsets,
  `info_flags_2`, and doors.
- Parse the scripted trailer field from `SCR_CAR_DATA`.
- Represent green and red arrows separately; preserve slope/gradient checks
  from the engine spawner.
- Use police/gang ratios and wanted-level scaling.

### Phase 2 — Spawner fidelity

- Implement the documented density formula, 5-tile-outside scanning, inward
  scan, 5-tile arrow column, lane slots, blocked direction, spawn-rect blocking,
  visibility and zone-overlap checks, and the 16-car cap/recycling rules.
- Use `AssignRandomRemap` semantics, including the "no remap" choice.
- Spawn a driver ped and initialise AI/engine state.

### Phase 3 — Driving and physics

- Route throttle/brake/steer/handbrake into the in-car path in `gameplay.rs`.
- Introduce a `CarPhysics` component with acceleration, drag, steering, gears,
  collision sweep, and z/slope handling.
- Keep the player/camera attached to the driven car; exit through the parsed
  door positions.
- Reuse this physics for traffic rather than the current kinematic movement.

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
