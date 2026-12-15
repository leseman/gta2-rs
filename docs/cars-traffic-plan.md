# Cars and traffic: status and project plan

This document records the current state of the car/traffic implementation, the
gaps against the original engine, the defects that were fixed first, and the
phased plan for the rest.

The engine behaviour is taken from the decompiled sources of the public RE
projects `CriminalRETeam/gta2_re` and `reG2-project/reG2`; see
`docs/game-re.md` §37 for the facts and the addresses of the functions.  Every
function of the plan below is cited with its name, its address in the original
`10.5.exe` and, where it helps, the file and the line of the decompiled
source (the paths are relative to the root of `reG2`).

## Bottom line

Traffic is a **partial implementation**, not an engine-faithful one:

- Parked cars, base car sprites/remaps, collision footprints, basic entry/exit,
  and bullet damage/explosion are implemented.
- The spawning follows the engine: the four edges of the view, five tiles
  outside it, the density formula of the engine, the exact green arrows of the
  road blocks and the five lanes of a road.
- The **physics of a car is implemented** (Phase 3): the `CarPhysics` of the
  engine is ported to `src/cars/physics.rs`, the per-model handling of
  `nyc.gci` and the footprint of the `CARI` section drive it, and the player
  drives a parked car with it (`src/renderer/car.rs`).
- The **traffic drives with the same physics** (Phase 4): the traffic cars get
  a `CarPhysics` of their model, the port of the engine's `CarAI`
  (`src/renderer/traffic/ai.rs`) writes their pedals and their steering wheel,
  and the traffic keeps to its lane, follows the arrows of the road, brakes
  for the cars and the pedestrians in its way and plans its turns with the
  junction graph of the map (`src/renderer/traffic/route.rs`).  The road
  network decides if a turn is possible, so the traffic does not turn into a
  direction the road does not go to and does not drive back the way it came
  (`docs/game-re.md` §37.18).
- The player can **take a car away from its driver**: the AI of the car is
  gone, the car keeps its speed and becomes the physics of the player, the
  driver gets out and runs away, and the player gets the score of the car
  (`MapRenderer::hijack_car` in `src/renderer/car.rs`).
- The **doors of the cars are implemented** (Phase 3): the `CARI` section
  holds the place of every door, the player steps out of the door of the car
  (`Ped::ExitCarStateMachine_46C250`), a car whose doors are all blocked
  cannot be entered (`Car::IsDoorAccessible_43AFE0`) and the player may not
  leave a car that drives (`Car::CanExitCar_43AF10`).  The door of the car
  opens when the player gets into it and closes again on its own
  (`Car_Door::Service_439DA0`, `docs/game-re.md` §37.21).
- The **ped climbs into the car and out of it** (Phase 3): the animation of
  the ped at the door of the car is the engine's animation
  (`Char_Anim_state::Entering_Car_6` and `Char_Anim_state::Exiting_Car_7`)
  with the place of every frame from `CarDoorAlignmentSolver` (reG2
  `Source/Ped.cpp:214`); the door of the car opens in the tick of the engine
  and closes at the end of the animation of getting out
  (`docs/game-re.md` §37.22).
- The **emergency vehicles** have the emergency radio (the channel 101,
  `GTAudio\101A.wav`) instead of a radio station
  (`sound_obj::IsPoliceOrServiceVehicle_57F090`,
  `ChooseRadioEmitterForVehicle_57E6C0`), and the ped that the player takes
  out of them is their crew - a cop, a fireman or a paramedic
  (`Police::SpawnCrewInCar`, `Firefighters.cpp:171`,
  `AmbulanceService.cpp:318`).
- The **collision of a car with the map is the engine's test** (Phase 3): the
  rotated collision shape of the car is tested against the faces of the
  blocks (`Map_0x370::IsTileBlockedForSprite_4E1E00`), the car is tested
  after its height was updated.  The engine has no rule that the car needs
  a floor under its wheels: the car drives under a deck (the over-roads of
  the bonus stage `ste`) and through the tunnel under the railway.
- The **response of a car to a collision is the engine's response** (Phase 3):
  the movement of the car is swept, the crash gives the car the impulse of
  the crash (`CarPhysics::ComputeCollisionImpulse_55F3B0`) and the car drives
  on with the rest of the tick: a car that hits a wall at an angle slides
  along it and two cars that hit each other push each other away
  (`docs/game-re.md` §37.20).
- The **cars that nobody drives are simulated** (Phase 3): a car of the level
  script gets its physics when it is hit, it keeps its speed, it rolls down a
  slope and a crash pushes it away, so the cars of the world drive apart
  instead of sticking to each other (`docs/game-re.md` §37.27).
- The **damage of the cars is the engine's damage** (Phase 5): the damage is
  the 16 bit value of the engine (0..32000), scaled with the anti strength
  of the model of the `.gci` file, the car catches fire at 16000, burns bigger
  at 25000 and explodes at 32000, the people inside it die with it and the
  car burns down to a wreck after 50 ticks.  The picture of a damaged car is
  the picture of the car with the deltas of the style file drawn over it
  (`DELX`/`DELS`); the dent of a crash shows in the corner of the picture
  that the crash hit.
- The traffic still has no scheduled, rendered or controllable driver peds.
  Traffic spawning attaches a lightweight `DriverPed` record; it is not a full
  in-car `Ped`.
- Real driver peds, traffic lights, the chase AI and the engine audio of the
  cars of the traffic are missing (the engine of the car of the player is in,
  `docs/game-re.md` §37.23).  The trailers are in: a truck of the level pulls
  its trailer, the trailer follows the cab and the pair drives with the
  handling of the engine (`docs/game-re.md` §37.26).
- The per-model handling (top speed, thrust, gears, ...) is read from the
  original `nyc.gci` and is used by the physics of the car.

At the time of writing, `cargo test --lib` passes: 733 tests, 0 failures.

## The modules of the traffic

The traffic lives in `src/renderer/traffic.rs` and its submodules, so that no
file grows too large:

| file | what is in it |
|---|---|
| `src/renderer/traffic.rs` | the types (`ParkedCarSprite`, `TrafficState`, `TrafficModels`), the damage of the cars, the removal of a car and the tick that runs the whole traffic system |
| `src/renderer/traffic/arrows.rs` | the road arrows of the map blocks, the `road_direction` values and the lanes of a road |
| `src/renderer/traffic/spawn.rs` | the spawner: the density of the traffic, the edges of the view, the lanes, the car models and the speed bands |
| `src/renderer/traffic/drive.rs` | the driving: the physics of the traffic car, the collision with the map and with the other cars and the cars that leave the view |
| `src/renderer/traffic/ai.rs` | the AI of the traffic: the arrows of the road, the lane keeping, the obstacles in the way and the speed control |
| `src/renderer/traffic/route.rs` | the junction graph of the map (`RGEN`) and the route search of `RouteFinder` |

The phases below add their files to the same place:

| phase | new file | what is in it |
|---|---|---|
| 1 | `src/cars.rs` | the `.gci` parsing (`ModelPhysics`, `CarInfoTable`); the `CARI` fields live in `src/sty.rs` |
| 2 | `src/renderer/traffic/spawn.rs` (grows) | the blocked direction, the spawn rectangle, the visibility and the zone checks |
| 3 | `src/cars/physics.rs` | the `CarPhysics` component: the acceleration, the drag, the steering, the gears and the collision sweep |
| 3 | `src/cars/player.rs` | the controls of the player behind the wheel |
| 3 | `src/cars/doors.rs` | the doors of the cars: the offsets of the `CARI` section and the place of a door in the world |
| 3 | `src/cars/door_alignment.rs` | the place of a ped at the door of a car (`CarDoorAlignmentSolver`) |
| 3 | `src/cars/engine.rs` | the state of the engine of a car (`car_engine_status`) and the sound of the engine of the car of the player |
| 3 | `src/renderer/car.rs` | the car of the player: the physics on the logic tick, the collision with the map and with the other cars, the camera |
| 3 | `src/renderer/car_collision.rs` | the collision of a car with the walls of the map: the region of the car, the faces of the blocks and the rules of the slopes |
| 4 | `src/renderer/traffic/ai.rs` | the AI of the traffic: the arrows of the road, the lane keeping, the obstacles in the way and the speed control |
| 4 | `src/renderer/traffic/route.rs` | the junction graph (`RGEN` chunk of the map) and the route search of `RouteFinder` |
| 5 | `src/cars/damage.rs` | the damage of the cars: the damage scale of the engine, the anti strength of the model, the damage of the weapons, the places of the car that are damaged and the countdown to the wreck |
| 6 | `src/renderer/traffic/lights.rs` | the traffic lights and their phases |

## Capability table

| Area | Status | Evidence | Gap |
|---|---|---|---|
| Road blocks + arrows | Implemented | `map.rs:661-700`, `traffic/arrows.rs` | The red arrows are read by the AI of the traffic (`TrySetTargetDirectionFromArrows_447D40`), but the traffic lights that use them are missing. |
| Zone car density/ratios | Partial | `map.rs`, `traffic/spawn.rs` | `police_car_ratio`, `gang_car_ratio`, `good`, `bad`, `average`, `police` and `gang` model selection are wired; the gang list fills only when gangs exist, and `wanted_level` can scale the density. |
| `CARI` data | Implemented (read) | `sty.rs`, `src/cars.rs`, `src/cars/doors.rs` | The `CARI` fields `passengers`, `wreck`, wheel/window offsets, `info_flags_2`, `doors`, remaps and flags are read; which are *used* by the game is per feature.  The bits of `info_flags` and `info_flags_2` have the names of the engine (`CarInfoFlag`, `CarInfoFlag2`), and the doors are used when the player gets in and out of a car. |
| Script parked cars | Implemented | `scr.rs`, `renderer.rs`, `cars/trailer.rs` | The scripted trailer field `mTrailerId` at offset `0x1E` is parsed and it is used: `-1` is no trailer, `-2` is a small car (half the size) and any other value is the model of the trailer, which is spawned behind the cab (`CarManager::SpawnCabAndTrailer`). |
| Base sprite + remap rendering | Implemented | `mesh.rs:613-657`, `player/render.rs`, `sty/deltas.rs`, `sty/sprites.rs` | The dents, the doors and the broken lights of a damaged car are drawn: the deltas of the style file (`DELX`/`DELS`) are merged into the picture of the car (`DamageAreaFlags::ApplyDamageDeltas_48F820`). |
| Car collision footprint | Implemented | `renderer/car_collision.rs`, `renderer/car.rs`, `renderer/car_sweep.rs`, `renderer/car_response.rs`, `peds.rs`, `docs/game-re.md:2819-2830` | The cars use the rotated box of the `CARI` footprint against the faces of the map (`Map_0x370::IsTileBlockedForSprite_4E1E00`) and against each other (the separating axis theorem, `Sprite::IntersectsRectSAT`); the movement of a car is swept (`CarPhysics::SweepTestMovementForCollision_55C3B0`), so a car stops just before the collision instead of jumping back, and the crash gives the car the impulse of the crash (`CarPhysics::ComputeCollisionImpulse_55F3B0`), so a car slides along a wall and two cars push each other away (`CarPhysics::HandleWorldCollision_55FD00`, `CarPhysics::HandleCarCollision_55FF20`).  The sound of the crash (`CollisionSoundQueue`) and the crash into a ped or an object (`CarPhysics::ProcessPedImpact`, `HandleObjectCollision_5606C0`) are not ported.  The cars that nobody drives are simulated as well (`src/renderer/car_standing.rs`): a car of the level script gets its physics when it is hit, it keeps its speed and a crash pushes it away, so the cars drive apart (`docs/game-re.md` §37.27). |
| Enter/exit | Partial | `renderer.rs`, `cars/doors.rs`, `cars/door_alignment.rs`, `renderer/car.rs`, `renderer/player/car.rs` | `car_near` is the nearest car in front of the ped within four tiles (`CarManager::GetNearestFrontVehicle_445210`; the rebuild has no sprite grid); the **animation of the ped at the door of the car is the engine's animation** (`Char_Anim_state::Entering_Car_6` and `Char_Anim_state::Exiting_Car_7` with `CarDoorAlignmentSolver`, reG2 `Source/Ped.cpp:214`): the ped walks to the door, climbs into the car, the door opens in the tick of the engine and closes at the end of the animation of getting out (`docs/game-re.md` §37.22); the **walk to the door** is the engine's walk too (`Ped::EnterCarStateMachine_46BDC0`): the ped snaps its rotation to the direction of the car and runs straight to it with the run speed of the engine (`Char::UpdateFleeOrRunning_5504F0`: `bSnapRotation` for a ped that is going to enter a car), the ped runs into the car and the animation of getting in starts when the ped is at the car (`kFpFiveThirtySeconds` = 5/32 of a tile away from the middle of the car), the distance is the one of a square (`gDistanceToTarget`), a movement key cancels the walk (`Player::DoPedControlInputs_566C80`), the camera follows the ped while it walks and the car while the ped climbs in or out (`Camera::UpdateFollowPedCamera_436540`), the ped gives up when the car is more than four tiles away (`kFpFour`) and the door of a car that drives cannot be used (`Ped::FindUsableCarDoor_467090`, `kFpPoint2`), so the ped waits at the door of such a car - the walk of the rebuild is straight (the engine's ped uses a pathfinder), the ped runs to a car that drives too fast (the engine's ped gives up on it at once) and a car that drives away from its driver is taken at once; the doors of the car are used for the exit (`Car::GetDoorWorldPosition_43b5a0`, `Ped::ExitCarStateMachine_46C250`), a car whose doors are all blocked cannot be entered (`Car::IsDoorAccessible_43AFE0`) and the player may not leave a car that drives (`Car::CanExitCar_43AF10`); `Car::CanBeEnteredByPed` (`can_be_entered_by_ped`, called from `toggle_car`): an emergency driver (`mThreatReaction` `react_as_emergency_1`) keeps the player out unless `Car::IsMediCar`; `Car::IsDoorLockedForPed` (`mDoorLock`) cannot refuse a car - no `mDoorLock` in the rebuild; `mIsMaxDamage` (`ParkedCarSprite::health == 0`, `Car::IsEnterable`), `mIsCarInAir` (`mSurfaceType == air_surface_6`, `Car::IsCarInAir`), `mIsTrailerInfo`, `mHasSpriteZoom`, `mIsDeactivated`, train checks; `mHasSpriteZoom`, `mIsDeactivated`, train checks not ported.  The player takes a car away from its driver (`hijack_car`): the AI of the car is gone, the car keeps its speed and the driver gets out of a door and runs away. |
| Trailers | Implemented (core) | `src/cars/trailer.rs`, `src/cars/physics.rs`, `src/renderer/car.rs`, `src/renderer.rs`, `docs/game-re.md` §37.26 | The trailer is a second ordinary car with its own picture, its own model and its own damage; the cab and the trailer are kept together in a small relationship object (`Trailer`), the cab owns the physics and the place of the trailer is derived from the place of the cab on every tick (`Trailer::UpdateTrailerAlignment_407CE0`), the pair drives with the combined mass, inertia and centre of mass of the engine (`CarPhysics::CalculateMass_559FF0`), the truck cab that pulls a trailer drives with the handling of `TRUKCAB2` (`Car::GetCarModelForPhysics_43A850`) and the truck of the player picks up a trailer that stands near its hitch (`Car::TryHitchTrailer_442810`).  The trailer cannot be entered (`Car::IsEnterable_445360`).  The traffic of the rebuild does not pull trailers yet, and the detaching of a trailer (`Car::FlashAndDetachTrailer_4418B0`) is not ported. |
| Traffic spawner | Partial | `traffic/spawn.rs` | Density, edges, arrows, 5-tile lane checks, lane slots, blocked direction, map + sprite + zone + visibility rectangle checks, cap, `spawn_block`, random remap incl. own palette, driver, AI/engine flags, speed/model/threshold are in; the two counters of the engine (`mRecycledCars`, `mProtoRecycledCars`), the five cases of `MakeTrafficForCurrCamera` and the fallback `SpawnTrafficCarFacing` are in; the police cars of the engine (`TryBeginRoadblock`, the police crews) are not. |
| Traffic AI | Partial | `traffic/ai.rs`, `traffic/route.rs`, `traffic/drive.rs` | The port of `CarAI` drives the traffic with the physics of the car: the arrows of the road, the lane keeping, the obstacles in the way, the speed control and the turns at the junctions are in; the chase state machine, the traffic lights, the lane change (`DetectCarAhead_44D1D0`), the roadblock objects and the ped reactions are not. |
| Player driving | Partial | `cars/physics.rs`, `cars/player.rs`, `cars/slope.rs`, `renderer/car.rs`, `renderer/car_collision.rs`, `renderer/car_sweep.rs`, `renderer/car_response.rs` | The physics of the engine is ported (throttle, brake, steering, gears, handbrake, engine torque, the wheel forces, the max speed and the movement step), the slopes and the height of the car (`UpdateZPhysics`, `HandleGravityOnSlope`, `mSurfaceType`, `mAirZVel`, `mZVel`); the collision with the map is the engine's test of the collision shape of the car against the faces of the blocks (`IsTileBlockedForSprite_4E1E00`), the movement is swept and the crash gives the car the impulse of the crash (`ComputeCollisionImpulse_55F3B0`), so a car slides along a wall; the sound of the engine of the car follows the speed of the car (`docs/game-re.md` §37.23), a truck of the level pulls its trailer (§37.26).  The car drives under a deck and through a tunnel, as the engine does: the engine does not know whether the block under the car has a lid tile. |
| Damage/destruction | Implemented (core) | `src/cars/damage.rs`, `renderer/traffic.rs`, `renderer/combat.rs`, `renderer/mesh.rs`, `docs/game-re.md` §37.14 | The damage scale of the engine (0..32000), the anti strength of the model, the thresholds of the fire (16000, 25000), the explosion (32000), the wreck after 50 ticks, the death of the people inside the car, the fire of the car and the damage deltas of the style file are in.  The blast damage of the explosion on the cars around it (`Object_5C`), the damage of the script (`miss2_0x11C`) and the repair of the cars by the script (`Car::RemoveAllDamage_43A600`) are not. |
| Driver peds | Partial (state only) | `traffic.rs`, `peds.rs` | `DriverPed::dummy_driver` records `dummy_driver_4`, in-car/driving, health, target door; no real scheduled/rendered `Ped`, `Car::SpawnDriverPed`, `CreateDummyDriver`, gang driver, death, or car-thief stealing. The driver of a car that the player took is a real pedestrian that runs away (`PedManager::SpawnRunAwayGuy`); in an emergency vehicle it is the crew of that vehicle (a cop, a fireman or a paramedic, `PedKind::Emergency`). `PedKind::CarThief` exists but its objective is not implemented. |
| Car radio | Partial | `game/audio.rs`, `cars/models.rs` | The radio of the car of the player is a station of the game; the emergency vehicles play the emergency channel 101 (`GTAudio\101A.wav`) and cannot change it (`IsPoliceOrServiceVehicle_57F090`, `ChooseRadioEmitterForVehicle_57E6C0`); the radio of the other cars is not modelled. |
| Traffic lights | Missing | only static `LGHT` lights in `map.rs:1460-1492` | The engine has `TrafficLights` (reG2 `Source/TrafficLights.cpp`); no game-side light state/phase.  The manager cheat `skip_traffic_lights` is known (`manager-re.md:912`). |
| Engine audio | Partial | `cars/engine.rs`, `game/mixer.rs`, `game/audio.rs`, `docs/game-re.md` §37.23 | The sound of the engine of the car of the player is the engine's sound (`sound_obj::HandleCarEngineSound_4157C0`): the engine starts with the accelerator (`Car::UpdateEngineStatus_441520`), the sound is the one of the model of the car (`samp_idx_for_model_417AC0`) and its pitch and loudness follow the speed of the car (`Type_1_6_InitCarEngineOrDamageSound_416260`); the loop points of the sound come from the bank (`cSampleManager::SdtEntry`).  The rate of the engine is an absolute rate in Hz, so the pitch of the sound is the rate divided by the rate of the samples of the bank (`docs/game-re.md` §37.24), and the engine is silent while the game is paused (§37.25).  The sound of the cars of the traffic (`HandleAICarEngineSound`), the sound of the engine that starts (`HandleCarEngineStartSound`), the sound of the damage of the car (`HandleCarDamageSound`) and the sound of the tyres (`HandleCarTireScrubSound`) are missing. |
| Save/persistence | Deliberately omitted | `gameplay.rs:478-480`, `player/life.rs` | Saves restore progress, not player/car world state. |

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
   (`player.rs`, `audio.rs:620-642`, `renderer.rs:566`). `damage_car` shifts
   indices on removal (`traffic.rs:224-238`), but radio mappings keyed by index
   are not shifted.
   The radio stations now follow the cars that are removed; the stable ids of
   the cars are still to come (Phase 5).

10. **[fixed] Traffic shares the pedestrian RNG.**
     `ped_rng` drives both systems (`traffic.rs:354`, `398`, `480`, `502`,
     `530-536`), so adding traffic changes pedestrian behaviour.
     The traffic has its own stream (`MapRenderer::traffic_rng`).

11. **[fixed] The player cannot control a car that drives.**
    `toggle_car` only sets the flag of the player; the traffic state of the
    car stays, so the AI of the car writes the pedals and the steering wheel
    over the keys of the player and the physics of the car is stepped twice a
    tick (`renderer.rs:619`, `traffic/drive.rs:73`).
    The player takes the car away from its driver now
    (`MapRenderer::hijack_car`): the AI of the car is gone, the car keeps its
    speed and becomes the physics of the player, the driver gets out and runs
    away and the player gets the score of the car (see the end of Phase 4).

12. **[fixed] Cars get stuck on the slopes of the maps.**
    The rebuild used the wall rule of the **peds** for the cars.  The engine
    has its own rule for the cars (`Map_0x370::IsTileBlockedForSprite_4E1E00`):
    the face of the top step of a slope on its high side is the face of the
    block **above** the slope, the faces across the gradient never block and
    the neighbour on the high side of a top step is looked up one level
    higher.  With the rule of the engine the car descends the ramp at
    (179,243) of the bonus stage `ste` (it was stuck there).

13. **[fixed] Cars drive under the map.**
    The engine only looks at the wall bits of the faces, so a car can drive
    into a block without walls - and it stays under the map, because
    `CarPhysics::UpdateZPhysics_55AD90` does not lift a car when the ground
    above it is more than half a tile higher.  On the railway of `ste` the
    car drove under the deck of the tracks.  The rebuild stops the car
    instead (a deliberate deviation, see Phase 3).  **The deviation is
    gone**: the rule of the engine is the only rule (see defect 18).

14. **[fixed] The player drowns on low tiles.**
    The rebuild asked for the block the ped stands on; the engine asks for
    the block **one level below** the ped (`Sprite::IsOnWater`,
    sprite.cpp:557) and wants a water tile that the map **remaps**
    (`gtx_0x106C::IsRemappedWaterTile`).  With the rule of the engine the
    player does not drown on the ramps into the sea of `ste` (the tiles
    (138,3), (165,3), (100,5) and (100,6)) and the static water of a style
    does not drown at all.

15. **[fixed] The collision of the cars with the map was a corner check.**
    The rebuild moved the four corners of the car and asked the map whether
    the line between them crossed a wall.  The engine tests the **whole**
    collision shape of the car against the faces of the map
    (`Sprite::CheckSpriteMovementRegion_5A2500` ->
    `Map_0x370::IsTileBlockedForSprite_4E1E00`), which are lines: a car
    that drives along a wall hits it with its side, and a car that drives
    into a wall stops before it is inside it.  The user found the cars
    partly inside the walls of the bonus stage `ste`.  The engine's test is
    ported now (`src/renderer/car_collision.rs`), with the region of the
    car (`Fix16_Rect::DoSetCurrentRect`), the neighbours of the tile
    (`sNorthTileZ`, `sSouthTileZ`, `sEastTileZ`, `sWestTileZ`), the
    diagonal corners and the rules of the slopes.  The regression is
    `the_car_does_not_get_partly_inside_a_wall` in
    `src/renderer/slope_tests.rs`: the nose of the car stops at the line
    of the wall, it does not cross it.

16. **[fixed] The collision was tested before the height of the car was
    updated.**
    The engine moves the car, updates its height (`UpdateZPhysics_55AD90`)
    and only then tests the collision, so the car is tested against the
    walls of the level it is in **after** the move
    (`CarPhysics::ApplyMovementStep_2895` ->
    `CarPhysics::SweepTestMovementForCollision`).  The rebuild tested the
    walls with the old height and updated the height afterwards, so a car
    that came down from the high ramp of `ste` in the air went through the
    wall of the building at (122,158).

17. **[fixed] The rule of the "solid ceiling" was too coarse.**
    The rule that stopped the car under the map (`solid_ceiling`,
    `car_inside_solid_ground`) also stopped the car under the footbridge
    of `ste` at (118,186) - the deck of the bridge is one level above the
    road - and it let the car into the building at (122,158), where the
    ground is air.  The car now has to have a **floor** under its wheels
    (the block it stands on has to have a lid tile): the car drives under
    the footbridge and stops at the end of the train tracks at (120,138),
    where there is no floor.

18. **[fixed] The rule of the "floor" was not in the engine.**
    The engine does not know whether the block under the car has a **lid
    tile**: the tile is only drawn, the collision of the car only looks at
    the wall bits of the faces (`Map_0x370::IsTileBlockedForSprite_4E1E00`
    with the mask 1024) and the height of the car follows the ground
    (`CarPhysics::UpdateZPhysics_55AD90`).  The rule of the floor stopped
    the car under the over-roads of the bonus stage `ste` - at (115,217)
    and at (130,240) - where the road runs under another road: the block
    under the car has no lid tile there, because the road above it is
    drawn over it.  The user found both places: the car could not drive
    south under the over-road.  The rule is gone; the car drives under the
    over-road and through the tunnel under the railway, as the engine
    does.  The regressions are `the_car_drives_under_the_over_road_at_115_217`,
    `the_car_drives_under_the_over_road_at_130_240`,
    `the_car_drives_in_the_tunnel_under_the_road_at_130_242` and
    `the_car_drives_through_the_tunnel_under_the_railway` in
    `src/renderer/slope_tests.rs`.

19. **[fixed] The traffic makes a u-turn at a block with a stray arrow.**
    The user found a traffic car that drove north on the road at x = 107..108
    of the bonus stage `ste.gmp`, turned around at (107,119) and drove south
    again.  The tiles (107,119) and (108,119) carry the green arrows "up and
    left", but there is no road to the west there.  The engine reads the
    arrows of the block and nothing else
    (`CarAI::TrySetTargetDirectionFromArrows_447D40`), so its traffic can
    turn into a direction the road does not go to and drive back the way it
    came.  The rebuild asks the road network before it turns (the links of
    the junction of the `RGEN` graph, the lane of the turn outside a
    junction) and refuses the turn that leaves a junction through the arm
    the car came from.  The route of the rebuild also leads the way the car
    drives now: the rule of the engine for the first step of the search is
    the rule of the spawner, which drives the route backwards.  The details
    are in `docs/game-re.md` §37.18, the regressions in
    `src/renderer/traffic/ai.rs`.

20. **[fixed] A car that is blocked jumps back to the place it came from.**
    The rebuild moved the car in one go and tested the collision at the end
    of the movement (`renderer/car.rs`, `renderer/traffic/drive.rs`); when
    the car hit a wall or another car, it was put back to the place it
    started the tick at and its speed was taken away.  The engine sweeps
    the movement of the car (`CarPhysics::SweepTestMovementForCollision_55C3B0`,
    `CarPhysics::BinarySearchCollisionTime_55C560`): it moves the car in
    small steps, tests the collision after every step and leaves the car
    just before the collision (`CarPhysics::ReplayAndDispatchCollision_55D290`).
    The sweep is in `src/renderer/car_sweep.rs`; the regressions are
    `the_car_drives_up_to_the_wall` and `the_car_drives_up_to_the_other_car`
    in `src/renderer/tests/cars.rs`.

21. **[fixed] A car that hits something stops dead.**
    The rebuild took the speed of the car away when it hit a wall or another
    car (`renderer/car.rs`, `renderer/traffic/drive.rs`): the car stood still
    against the wall and two cars that met stood still against each other.
    The engine computes the impulse of the crash
    (`CarPhysics::ComputeCollisionImpulse_55F3B0`) and gives it to the car
    (`CarPhysics::ApplyImpactForcesAndDamage_55FA60`): the bounce of a wall
    is 0.25 (`kFP16Quarter`), the bounce of two cars is 0.5 (`kFP16Half`),
    the impulse is perpendicular to the wall and the car drives on with the
    rest of the tick (`CarPhysics::ProcessCollisionAndClampVelocity_55F280`).
    A car that hits a wall at an angle therefore slides along the wall, and
    two cars that hit each other push each other away.  The response is in
    `src/renderer/car_response.rs`, the loop of the tick in
    `src/renderer/car_sweep.rs`; the regressions are
    `the_car_slides_along_the_wall`, `two_cars_push_each_other_away` and
    `the_car_pushes_the_other_car_away` in `src/renderer/tests/cars.rs`.

22. **[fixed] The doors of the cars never open.**
    The rebuild knew the place of every door of every car model
    (`CARI`, `Car::GetDoorWorldPosition_43b5a0`) and used it to decide where
    the player steps out of the car, but the door itself was a picture that
    never changed: the player got into a car and the door of the car stood
    shut.
    The engine gives every door its own state machine (`Car_Door`, reG2
    `Source/Car_10.cpp`): the door opens in four animation frames, every
    frame for three ticks, and closes again in four ticks, one frame per
    tick.  Every frame is a delta sprite of the style file
    (`DELX`/`DELS`) that is drawn over the picture of the car: the frame of
    the door is a bit of the mask of the deltas of the car
    (`Car::mDamagedAreas`), so the door of a car and the dents of a car are
    drawn the same way (`DamageAreaFlags::ApplyDamageDeltas_48F820`).  The
    door of the player opens when the player gets into the car
    (`Char::UpdateAnimState_546360`, the `Entering_Car_6` animation) and
    closes again when the player is inside the car
    (`Car_Door::Service_439DA0`).
    The state machine is in `src/cars/doors.rs`, the service of the doors in
    `src/renderer/car.rs`; the regressions are
    `the_door_of_a_car_opens_in_four_frames`,
    `the_door_of_a_car_closes_again`,
    `the_door_of_the_car_opens_when_the_player_gets_in` and
    `the_picture_of_the_car_shows_the_open_door`.

23. **[fixed] The player jumps into the car instead of climbing into it.**
    The rebuild put the player into the car at once: the ped was never at
    the door of the car, the door opened and closed again without a ped and
    the exit of the car was a jump to the ground next to it.
    The engine's ped walks to the door, opens the door and climbs into the
    car (`Char_Anim_state::Entering_Car_6`), and it climbs out of the car
    again when it leaves it (`Char_Anim_state::Exiting_Car_7`); every frame
    of both animations has its own place in the world, which
    `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`) computes from the
    offset of the door in the `CARI` section, the side of the car the door
    is on and the phase of the animation.
    The place of the ped is in `src/cars/door_alignment.rs`, the state of
    the animation in `src/renderer/player/car.rs` and the animation itself
    in `MapRenderer::service_player_car_transition`; the door of the car
    opens in the fifth tick of the first frame of the animation
    (`char.cpp:1167`) and closes at the end of the animation of getting out
    (`char.cpp:1356`).
    The **walk to the door** is the engine's walk as well
    (`Ped::EnterCarStateMachine_46BDC0`): the ped snaps its rotation to the
    direction of the car and runs straight to it while the car is more than
    a tile away (`Char::UpdateFleeOrRunning_5504F0`: `bSnapRotation` for a
    ped that is going to enter a car).  The ped runs into the car and the
    animation of getting in starts when the ped is at the car
    (`kFpFiveThirtySeconds` = 5/32 of a tile away from the middle of the
    car).  It waits at the door of a car that drives
    (`Ped::FindUsableCarDoor_467090`: the door of a car that drives
    cannot be used) and it gives up when the car is more than four tiles
    away (`kFpFour`).  A movement key cancels the walk
    (`Player::DoPedControlInputs_566C80`).  The camera follows the ped
    while it walks and the car while the ped climbs in or out
    (`Camera::UpdateFollowPedCamera_436540`).  The car the player gets into
    is the nearest car in front of the ped
    (`CarManager::GetNearestFrontVehicle_445210`).
    The walk is in `MapRenderer::service_player_walk_to_car`, the search for
    the car in `MapRenderer::car_near`.  The regressions are
    `the_ped_walks_to_the_door_of_the_car`,
    `the_ped_runs_up_to_the_car_before_it_climbs_in`,
    `the_ped_faces_the_car_when_it_walks_to_it`,
    `the_player_can_walk_away_while_the_ped_walks_to_the_car`,
    `the_ped_waits_at_the_door_of_a_car_that_drives`,
    `the_player_cannot_get_into_a_car_that_is_too_far_away`,
    `the_ped_gives_up_on_a_car_that_drives_away`,
    `the_ped_climbs_into_the_car`,
    `the_ped_climbs_out_of_the_car`,
    `the_player_cannot_get_into_the_car_while_the_ped_climbs_in` and
    `the_ped_climbs_into_a_car_whose_door_is_open`.

24. **[fixed] The walk to the door of the car is not fluent.**
    The ped turned towards the car at the turn rate of the player (12
    degrees per logic tick, `kMaxTurnSpeed_6FE700`), it stopped a tile
    away from the car and jumped to the door, the camera followed the ped
    while it climbed into the car and the player could not walk away while
    the ped walked to the car.
    The engine's ped **snaps its rotation** to the direction of the car
    and runs straight to it (`Char::UpdateFleeOrRunning_5504F0`:
    `bSnapRotation` for a ped that is going to enter a car - the turn rate
    limiter of `Char::GetNextRotationToward_550F60` is not used), it runs
    **into the car** and the animation of getting in starts when the ped
    is at the car (`kFpFiveThirtySeconds` = 5/32 of a tile away from the
    middle of the car, `Ped::EnterCarStateMachine_46BDC0`), the **camera
    follows the car** while the ped climbs in or out
    (`Camera::UpdateFollowPedCamera_436540`) and a **movement key cancels
    the walk** (`Player::DoPedControlInputs_566C80` ->
    `Ped::CancelEnterCarObjective_45C5C0`), so the player has the control
    of the ped again.
    The walk is in `MapRenderer::service_player_walk_to_car`, the camera
    in `MapRenderer::follow_the_car_transition` and the cancel in
    `MapRenderer::update_player`.  The regressions are
    `the_ped_runs_up_to_the_car_before_it_climbs_in`,
    `the_ped_faces_the_car_when_it_walks_to_it` and
    `the_player_can_walk_away_while_the_ped_walks_to_the_car`.

25. **[fixed] The plan named the wrong function as the source of the engine
    sound.**
    The phase named `ShowSpeedRevsDamage_5597B0` (reG2
    `Source/CarPhysics.cpp:332`) as the engine sound of the car.  That
    function is the **debug display** of the speed, the gear, the pedals and
    the damage of the car on the HUD (`gHud_2B00->mTexts.DisplayText`), and
    it is called from `Player::ShowDebugInfo` (`Source/Player.cpp:1677`)
    when the cheat `bDo_show_instruments` is on.  It makes no sound.
    The sound of the engine of the car is
    `sound_obj::HandleCarEngineSound_4157C0` (the loudness) and
    `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260` (the pitch), reG2
    `Source/sound_obj.cpp:2050` and `:2140`, and the state of the engine is
    `Car::UpdateEngineStatus_441520` (reG2 `Source/Car.cpp:4885`).  The
    sound of the **tyres** (`HandleCarTireScrubSound`,
    `Type_10_HandleCarSkidSound`) is a different sound and a separate item.
    The engine sound of the car of the player is in (`docs/game-re.md`
    §37.23).

26. **[fixed] The pitch of the engine was too high, and the engine kept
    playing while the game was paused.**
    The rate of the engine (`mRate`) is an absolute rate in Hz, and the
    samples of the banks are 22050 Hz, so the pitch of the sound of the
    engine is `mRate / 22050` times the pitch of the sample itself (the
    reG2 port sets `AL_PITCH = playback_rate / s->mRate`,
    `port/compat/src/miles3d.cpp:572`).  The loop of the mixer read the
    samples of the source at `speed * device_rate² / sample_rate²` frames
    per second instead of `speed * sample_rate`, so on a device at 48000 Hz
    the engine was played 4.74 times too fast (about 2.24 octaves too
    high).  The engine also kept playing behind the menus of the running
    game, where the world is silent.  The fixes are in `src/game/mixer.rs`
    and `src/game/audio.rs`; see `docs/game-re.md` §37.24 and §37.25.

27. **[fixed] Two cars that touch each other get stuck, catch fire and
    explode.**
    The rebuild gave no physics to the cars that nobody drives
    (`ParkedCarSprite::physics` was `None` and such a car was never
    simulated), so the car of the player pushed into the same parked car on
    **every** tick: every tick was a crash with damage (the impulse times
    200), and the damage grew until the car caught fire (16000) and exploded
    (32000).  The engine gives a car a physics when it is hit
    (`Car::SetupCarPhysicsAndSpriteBindingWithTrailer_43BCA0`, reG2
    `Source/Car.cpp:3101`) or when somebody drives it
    (`Car::InitCarAIControl_440590`), and a car without a driver is in the
    state 1 of the state machine of the engine
    (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`, reG2
    `Source/CarPhysics.cpp:3725`): no gas, no steering, but the car keeps its
    speed and a crash pushes it away, so the cars drive apart.  The engine
    also gives **both** cars of a crash the damage of the crash
    (`CarPhysics::HandleCarCollision_55FF20`, reG2
    `Source/CarPhysics.cpp:2628` and `:2652`) and it crashes only once when a
    car hits the same car twice in one tick
    (`CarPhysics::StepMovementAndCollisions_55E470`, reG2
    `Source/CarPhysics.cpp:1944`).
    The rebuild now simulates the cars that nobody drives
    (`MapRenderer::move_standing_cars`, `src/renderer/car_standing.rs`),
    gives both cars of a crash the damage, and crashes once per contact.
    The physics of a car without a driver that stands still for 20 ticks is
    freed again, like the engine does
    (`Car::ServicePhysics_442190`, reG2 `Source/Car.cpp:5439`).
    See `docs/game-re.md` §37.27.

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
- nine new tests in `src/renderer/tests/` and one in `src/game/tests/`.

### Phase 1 — Data completeness **[mostly done]**

- Parse the missing `CARI` fields: passengers, wreck, wheel/window offsets,
  `info_flags_2`, and doors.
- Parse the scripted trailer field from `SCR_CAR_DATA`.
- Represent green and red arrows separately; preserve slope/gradient checks
  from the engine spawner.
- Read the `.gci` file of the city (`data/nyc.gci`) into a `ModelPhysics`
  table, so that every car model has its top speed, its thrust and its gears.

What Phase 1 added:

- the `CARI` entries carry the fields of the engine's `car_info`
  (`Source/gtx_0x106C.hpp:101-121`): `passengers`, `wreck`, the wheel and
  the window offsets, `info_flags`, `info_flags_2` and the doors;
- the bits of `info_flags` and `info_flags_2` have the names and the values
  of the engine (`car_info_flag` and `car_info_flag2`,
  `Source/gtx_0x106C.hpp:77-99`): `emergency` 0x2, `roof_light` 0x4,
  `truck_cab` 0x8, `trailer` 0x10, `taxi_light` 0x20, `bottom_roof_light`
  0x40, `top_roof_lights` 0x80, `heavy` 0x1 and `popup_headlights` 0x2.
  The rebuild had the bits of the first four shifted by one and the fifth
  one missing; `StyCarInfo` has a helper for every bit now
  (`is_trailer`, `is_truck_cab`, `is_emergency`, `is_heavy`, ...);
- the green and the red arrows are two nibbles of the arrow byte and the
  spawner only reads the green ones (`traffic/arrows.rs`), like
  `Fix16_Rect::EveryTileMatchesArrowType_59DFB0`;
- the `.gci` file of the city is a table of `ModelPhysics` (`src/cars.rs`).

**Not done yet, since we did not implement a police and gang system yet:**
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

What Phase 2 added:

- **the two counters of the engine.**  `CarManager::mRecycledCars` counts
  the traffic cars, `CarManager::mProtoRecycledCars` the cars the player
  took away from their driver (`Car::MarkProtoRecycled`, `Car.cpp:6523`).
  Both count against the limit of 16 cars
  (`MakeTrafficForCurrCamera_5832C0`).  The rebuild had one counter.
- **the five cases of `MakeTrafficForCurrCamera_5832C0`** (`Car.cpp:7144`).
  Every case has its own order of the edges of the view, and the fallback
  `SpawnTrafficCarFacing_583260` - the car that drives in the direction the
  camera looks - sits at a different place in every case.  The fallback is
  only used when the owner of the camera moves
  (`Camera::ReturnOwnerVelocity`) and the wanted level is below police 3.
- **no "chance that the car appears".**  The rebuild rolled a number to
  decide whether a car appears at all (a fast car only 33% of the time).
  The engine has no such roll: the number it draws (`DAT_006FF8C4`) only
  picks the lane of the car (`Car.cpp:7335`, `:7648-7688`).  The traffic of
  the rebuild was therefore much thinner than the traffic of the game.
- **the slow car on a road of one tile.**  `SpawnTrafficCar_582480` gives a
  car that stands on a road of a single tile the speed of a slow car
  (`GetRandomTrafficSpeed(0.03)`, `Car.cpp:7625`).

Still missing for full fidelity:

- the police cars of the engine (`TryBeginRoadblock`, the police crews and
  the bank van of a roadblock, `Car.cpp:7483-7516`);
- the `SpawnTrafficCar` fallback of the engine when the traffic category is
  "none" (`k_traffic_none`);
- render/schedule a separate ped inside the car (driver state is stored on
  the car); original `mSpawnBlock` recycling details;
- full `IsRectBlockedByMap` port (currently matching road + boundary walls +
  diagonal check + slope checks).

### Phase 3 — Driving and physics **[core done]**

Original sources checked: reG2 `Source/CarPhysics.cpp`, `Source/CarInfoTable.cpp`,
`Source/Car.cpp`, `Source/Ped.cpp`, `Source/Char_Pool.cpp`, `Source/Camera.cpp`,
`Source/sprite.cpp`, `Source/map_0x370.cpp`, `Source/SpriteGrid.cpp`.  The
per-model numbers come from `nyc.gci`, **not** from invented constants.

**What is done** (`src/cars/physics.rs`, `src/cars/player.rs`,
`src/renderer/car.rs`):

* `CarInfo` is the engine's `CarInfo_2C`: the moment of inertia, the place of
  the centre of mass, the wheel offsets, the half and fifth thrust, the rear
  drive bias and the skid limits, computed from the `ModelPhysics` of
  `nyc.gci` and the footprint of the `CARI` section
  (`CarInfo_2C::CalculateCarInfo_4542A0`, `ComputeCarMassAndInertia_454410`,
  `ComputeThrustWithTurbo_5618F0`).
* `CarPhysics` holds the state of the simulation and the step: the inputs
  (`HandleUserInputs_55A860`), the throttle (`ApplyThrottleInput_562480`), the
  brake (`ApplyBrakePhysics_5624F0`), the steering (`UpdateSteeringAngle_562560`),
  the engine torque with the gears (`ComputeEngineTorque_561970`), the forces
  of the front and the rear wheel (`CalculateFrontWheelForce_561E50`,
  `CalculateRearWheelForce_5620D0`, `ApplyDriveForce_5615D0`), the
  accumulation (`UpdateLinearAndAngularAccel_560F20`,
  `IntegrateAndClampVelocities_5610B0`), the drag
  (`StabilizeVelocityAtSpeed_562910`), the limit of the speed
  (`EnforceGearSensitiveMaxSpeed_562D00`) and the movement
  (`ApplyMovementStep_560F20`).
* The player drives a parked car with it: the keys of the player are the
  inputs of the driver (`Car::HandleUserInput_4418D0`), the physics runs on the
  30 Hz logic tick of the game and the camera follows the car.
* The map collision: the **collision shape** of the car - the rotated
  rectangle of the `CARI` footprint - is tested against the walls of the
  map, and the box of the car against the boxes of the other cars; a
  blocked car stops.
  The walls of the map are the ones of the engine for the **cars**
  (`Sprite::CheckSpriteMovementRegion_5A2500` ->
  `Map_0x370::IsMovementRegionBlocked_4E4460` ->
  `Map_0x370::IsTileBlockedForSprite_4E1E00`), not the ones of the peds:
  the face of the **top step** of a slope on its high side is the face of
  the block **above** the slope, the faces **across** the gradient never
  block, the neighbour on the high side of a top step is looked up **one
  level higher**, a tridiagonal block is a solid block and a partial block
  is air (`GmpMap::effective_block`, the port of
  `Map_0x370::GetEffectiveBlock_4DFE60`).  The faces of the map are lines
  and the shape of the car is tested against them
  (`Sprite::CheckBBoxScanlineIntersection_5A0970`,
  `Sprite::HitTestVerticalLine_5A0EF0`), so a car that drives along a wall
  hits it with its side and not only with its four corners.
  The port lives in `src/renderer/car_collision.rs`; it is what lets the
  car descend the ramp at (179,243) and the ramp at (117,129) of the
  bonus stage `ste`.
* The collision is tested **after** the height of the car was updated
  (`update_z_after_move`), like the engine
  (`CarPhysics::ApplyMovementStep_2895` -> `UpdateZPhysics_55AD90` ->
  `SweepTestMovementForCollision`): the walls are the walls of the level
  the car is in after the move.
* The collision is a **sweep** of the movement of the car
  (`CarPhysics::SweepTestMovementForCollision_55C3B0`,
  `CarPhysics::BinarySearchCollisionTime_55C560`): the engine moves the car
  in small steps - at most its own smallest dimension and at most 45
  degrees per step (`CarPhysics::ComputeRequiredSweepSteps_55A6A0`) - and
  tests the collision after every step, so a car that drives fast does not
  drive through a thin obstacle.  When a step hits something, the engine
  finds the moment of the collision with three steps of bisection and
  leaves the car just before it (`CarPhysics::ReplayAndDispatchCollision_55D290`).
  The rebuild sweeps the movement the same way
  (`src/renderer/car_sweep.rs`); before the sweep it moved the car in one
  go and put it back to the place it came from when it was blocked.
* The **response** to the collision is the engine's response
  (`src/renderer/car_response.rs`): the crash is dispatched to the wall or
  to the other car (`CarPhysics::DispatchCollision_55CA70`), the normal of
  the crash and the point of the crash come from the engine
  (`CarPhysics::HandleMapBoundaryCollisionY_55C5C0`,
  `CarPhysics::HandleMapBoundaryCollisionX_55C820`,
  `Sprite::GetNearestHorizontalEdgeToCoordinate_5A0A70`,
  `Sprite::GetNearestVerticalEdgeToCoordinate_5A1030`,
  `Sprite::FindCollisionIntersectionPoint_5A2710`), and the impulse of the
  crash is the engine's impulse (`CarPhysics::ComputeCollisionImpulse_55F3B0`):
  the bounce of a wall is 0.25 (`kFP16Quarter`), the bounce of two cars is
  0.5 (`kFP16Half`), a wall has an infinite mass (`kFP16MinusOne`) and the
  turn of the car around its centre of mass is in the impulse.  The impulse
  is given to the car (`CarPhysics::ApplyImpactForcesAndDamage_55FA60`,
  `CarPhysics::ApplyForceAndIntegrate_55F7A0`) and to the other car of the
  crash the other way round, so two cars push each other away.  The car
  drives on with the rest of the tick
  (`CarPhysics::ProcessCollisionAndClampVelocity_55F280`,
  `CarPhysics::StepMovementAndCollisions_55E470`): the remaining time of the
  tick is the time that is left after the part of the movement that was
  free, at most two crashes are dispatched in a tick, and a car that cannot
  move at all is nudged away from the obstacle
  (`CarPhysics::ApplyMovementCommand_55F240`,
  `CarPhysics::ApplyHorizontalEdgeNudge_55EF20`,
  `CarPhysics::ApplyVerticalEdgeNudge_55EC30`) or turned away from the
  other car (`CarPhysics::ApplyTurningForce_55F020`) and the movement is
  tried again.  **Rebuild simplifications:** the crash into a ped or an
  object (`CarPhysics::ProcessPedImpact`,
  `CarPhysics::HandleObjectCollision_5606C0`), the sound of the crash
  (`CollisionSoundQueue`), the crush of cars, the `mSbw` flag, the bounce of
  a car in the air (`mAirZVel`) and the detaching of a trailer are not
  modelled; the
  height of the car is updated once after the whole movement and not after
  every step of the sweep.
* The car drives **under a deck** and through a tunnel, as the engine does:
  the engine only looks at the wall bits of the faces, so a car can drive
  into a block without walls and stays under it
  (`CarPhysics::UpdateZPhysics_55AD90` does not lift a car when the ground
  above it is more than half a tile higher).  The engine does not know
  whether the block under the car has a **lid tile** - the tile is only
  drawn - so the road under the over-roads of the bonus stage `ste` (at
  (115,217) and at (130,240)) and the tunnel under the railway (at
  (120,138)) are roads the car drives on.  The rule of the floor that the
  rebuild had (`renderer::car_collision::car_without_floor`,
  `renderer::car::car_under_map`) is gone.
* The slopes and the height of the car (`src/cars/slope.rs`, applied to the
  player's car in `renderer/car.rs::drive_player_car` and to the traffic in
  `renderer/traffic/drive.rs::move_traffic`, both after the forces of
  `CarPhysics::step_forces`):
  the `car_surface_type` (flat, the four slopes, air, water), which block
  the car stands on read from the map (`query_car_surface`,
  `Map_0x370::GetBlockSurfaceType_49EBE0`, `IsZOnGround_4E4DB0`);
  `ProcessGroundCollisionAndSurfaceType_1315`; `UpdateZPhysics_55AD90`:
  the height follows the lid of the block under the car, on a slope the car
  slides downhill (`HandleGravityOnSlope_55AA00`, `kFpPoint04`, only when
  not braking and the slope has one step, `mCurrentSlopeLength == 1`;
  `ComputeSlopeCorrection_55AB50` with `kSlopeGradient1/2/8`; when the
  ground rises the car does not teleport up a whole block
  (`FindGroundZBelowCoord`); in the air `mAirZVel` grows downwards at
  `kFP16One64th` per tick up to `kFP16Eighth` and the car falls to the
  ground below, clamped to `kMaxZ`.  Water keeps the height.
  **Rebuild simplifications:** no `mSbw` / `mTpa`, `mOilSpinDir`,
  `kFpPoint04` slope gravity applies per tick
  without the engine's fixed-point rounding; `mCp3` (the car height) was
  kept in the renderer in the rebuild and is now `CarPhysics::z`.
* `CarPhysics::ApplyArrowSteerAssist_5626F0` (`arrow_steer_ang_vel` in
  `renderer/car.rs`, called from `step_forces_with_arrow_steer_assist` in
  `CarPhysics`, used by `renderer::traffic::drive::move_traffic`): when
  nothing steers, `mGasPedal >= kFP16Two`, `IsVelocityAlignedWithHeading`,
  not standing still and `mPointingAngRad == kFP16Zero`, on a `ROAD` block
  with `block_arrow::horizontal_mask` (left or right) the heading is
  nudged back onto 90° / 270°, with `block_arrow::vertical_mask` onto
  180° / 0°/360°, when the heading is within `kAngFix16TwentyFiveDegrees`
  (25°); `gArrowSteerAngVel` is clamped to `Car::GetMaxTurnRate`
  (`kFpPoint26` when `CARI` `h <= 64`, else `kFpPoint13`, times
  `Car::GetCarLinearSpeed`, the speed of the car).  `mBf24::bArrowSteerAssist` is `true` for traffic; `mOilSpinDir` is not modelled.
  **The car of the player uses plain `CarPhysics::step_forces`: no
  arrow-steer assist; the player keeps complete freedom, is not held to
  roads or arrows.**
* The doors and the exits (`src/cars/doors.rs`, `src/renderer/car.rs`): the
  `CARI` section holds the place of every door of every car model, and
  `Car::GetDoorWorldPosition_43b5a0` turns the offset of a door into a place
  in the world (the wrap of a door in the middle of the car, the move to the
  side of the car and the rotation with the heading of the car).  The player
  steps out of the door of the car (`Ped::ExitCarStateMachine_46C250`), the
  driver of a car that the player took gets out of a door as well
  (`Ped::PullDriverOutOfCarStateMachine_46B2F0`), the player may not get
  into a car whose doors are all blocked
  (`Car::IsDoorAccessible_43AFE0`) and may not leave a car that drives
  (`Car::CanExitCar_43AF10`).
* The **doors of the car open and close** (`src/cars/doors.rs`,
  `src/renderer/car.rs`): every door of a car is a small state machine
  (`Car_Door`, reG2 `Source/Car_10.cpp`): the door opens in four animation
  frames, every frame for three ticks, and closes again in four ticks, one
  frame per tick.  Every frame is a **delta sprite** of the style file
  (`DELX`/`DELS`) that is drawn over the picture of the car: the frame of
  the door is a bit of the mask of the deltas of the car
  (`Car::mDamagedAreas`), so the door of a car and the dents of a car are
  drawn the same way (`DamageAreaFlags::ApplyDamageDeltas_48F820`).  The
  door of the player opens when the player gets into the car
  (`Char::UpdateAnimState_546360`, the `Entering_Car_6` animation) and
  closes again when the player is inside the car
  (`Car_Door::Service_439DA0`).
* The **ped climbs into the car and out of it** (`src/cars/door_alignment.rs`,
  `src/renderer/player/car.rs`, `src/renderer.rs`): the animation of the ped
  at the door of the car is the engine's animation
  (`Char_Anim_state::Entering_Car_6`, `Char_Anim_state::Exiting_Car_7`):
  the ped walks to the door of the car (the frames 0 to 3), climbs into the
  car (the frames 4 to 7) and sits behind the wheel in the frame 8; getting
  out is the other way round, and the door of the car closes at the end of
  it.  The place of the ped in every frame comes from
  `CarDoorAlignmentSolver` (reG2 `Source/Ped.cpp:214`), the art of the ped
  from the sprite set of the ped (`baseId + 24 + frame` and
  `baseId + 28 + frame` when the ped gets in, `baseId + 36 - frame` and
  `baseId + 24 + frame` when it gets out), and the ticks of every frame from
  the limits of the engine (`frame_limit`).  The door of the car opens in
  the fifth tick of the first frame (`char.cpp:1167`), a ped that gets into
  a car whose door is already open climbs in at once (`char.cpp:942`), and
  the door in the middle of a car (the offset of a whole tile to the side,
  `Car::IsDoorOffsetLarge_43B540`) has its own variant of the animation
  (`docs/game-re.md` §37.22).
* The **ped walks to the door of the car** before it climbs in
  (`src/renderer/player/car.rs`, `src/renderer.rs`): the engine's ped walks
  towards the car while the car is more than a tile away, and it climbs
  into the car when it is at the door
  (`Ped::EnterCarStateMachine_46BDC0`).  The walk is the engine's walk: the
  target is the middle of the car, the distance is the one of a square
  (`gDistanceToTarget` = the bigger of the two distances on the axes), the
  ped **snaps its rotation** to the direction of the car and runs straight
  to it with the run speed of the engine
  (`Char::UpdateFleeOrRunning_5504F0`: `bSnapRotation` for a ped that is
  going to enter a car; `gRunOrJumpSpeed_6FD7D0` = 4/64 of a tile per logic
  tick, set at once).  The ped runs **into the car** - the collision with
  the car stops it - and the animation of getting in starts when the ped is
  at the car (`kFpFiveThirtySeconds` = 5/32 of a tile away from the middle
  of the car), so the ped does not stop a tile away and jump to the door.
  The ped gives up when the car is more than four tiles away (`kFpFour`)
  and the door of a car that drives cannot be used
  (`Ped::FindUsableCarDoor_467090`: `kFpPoint2`), so the ped waits at the
  door of such a car - with the run art, like the engine's ped
  (`Char::UpdateEnteringCar_551A00`).  A movement key cancels the walk
  (`Player::DoPedControlInputs_566C80` -> `Ped::CancelEnterCarObjective_45C5C0`),
  so the player has the control of the ped again.  The camera follows the
  ped while it walks and the car while the ped climbs in or out
  (`Camera::UpdateFollowPedCamera_436540`).  The car the player gets into is
  the nearest car in front of the ped within four tiles
  (`CarManager::GetNearestFrontVehicle_445210`).
  **Rebuild simplifications:** the walk is straight (the engine's ped uses
  a pathfinder, `Ped::UpdateMovementTowardsTarget`), a ped that cannot
  move any more gives up on the car, the ped runs to a car that drives too
  fast (the engine's ped gives up on it at once), and a car that drives away
  from its driver is taken at once (the ped would not catch a car that
  drives faster than it can run).

* The **sound of the engine of the car of the player** (`src/cars/engine.rs`,
  `src/renderer/car.rs`, `src/game/audio.rs`, `src/game/mixer.rs`): the
  engine of a car has a state (`car_engine_status`) and the state machine of
  the engine (`Car::UpdateEngineStatus_441520`) starts it with the
  accelerator and runs it on the next tick.  The sound of the engine is a
  **loop** whose pitch and loudness follow the speed of the car
  (`sound_obj::HandleCarEngineSound_4157C0` and
  `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`); the sound is
  the one of the model of the car
  (`sound_obj::samp_idx_for_model_417AC0`) and the numbers of the engine are
  the ones of the model (`gCarInfo_48->mMaxSpeed`, `mGear2Speed`,
  `mGear3Speed`), so the damage of the car does not change the sound.  A car
  in the air has its pitch doubled (`Car::IsCarInAir_43A3C0`).  The mixer
  plays the loop (`SoundMixer::start_loop_mono`) and the loop points of the
  sound come from the bank of the city - the record of the index file is the
  record of the engine (`cSampleManager::SdtEntry`: the offset, the length,
  the rate, the random displacement, the start of the loop and the end of the
  loop).  **Rebuild simplifications:** the sound is played in the middle (no
  panning, no distance), the engine of a car that nobody drives makes no
  sound (the original game keeps the engine of an abandoned car running), the
  sound of the engine that starts, the sound of the damage of the car and
  the sound of the tyres (`HandleCarTireScrubSound`) are not ported.  See
  `docs/game-re.md` §37.23.

**What is still missing** (the rest of the phase):

* the traffic uses the same physics (`Car::InitCarAIControl_440590`), see
  Phase 4.

The original sources of the phase:

1. **Data.** `ModelPhysics` (`Source/CarInfoTable.hpp:40-68`, size `0x48`):
   `mModel` 0x0, `mTurbo` 0x1, `mValue` 0x2, `mPadding3` 0x3, `mMass` 0x4,
   `mFrontDriveBias` 0x8, `mFrontMassBias` 0xC, `mBrakeFriction` 0x10,
   `mTurnIn` 0x14, `mTurnRatio` 0x18, `mRearEndStability` 0x1C,
   `mHandbrakeSlideValue` 0x20, `mThrust` 0x24, `mMaxSpeed` 0x28,
   `mAntiStrngth` 0x2C, `mSkedThreshold` 0x30, `mGear1Multiplier` 0x34,
   `mGear2Multiplier` 0x38, `mGear3Multiplier` 0x3C, `mGear2Speed` 0x40,
   `mGear3Speed` 0x44.  The file is a tokenized text stream: the engine reads
   it with `CarInfoTable::LoadFromGciFile_454A00` ->
   `parse_gci_file_430A30` -> `ReadToken_430B10` and
   `FloatStrToFix16_431000`, which is what `src/cars.rs::parse_gci` does
   already.  Derived values: `CarInfo_2C` (`Source/CarInfoTable.hpp:70-83`,
   size `0x2C`) with `mMomentOfInertia` 0x0, `mFrontWheelOffset` 0x4,
   `mRearWheelOffset` 0x8, `mCenterOfMassOffset` 0xC, `mHalfThrust` 0x14,
   `mFithThrust` 0x18, `mMaxThrustWithTurbo` 0x1C, `mRearDriveBias` 0x20,
   `mSkidThreshhold1` 0x24, `mSkidThreshhold2` 0x28; computed by
   `ModelPhysics::ConvertMass_454680`, `CarInfoTable::ConvertAllMass_4549C0`,
   `CarInfo_2C::CalculateCarInfo_4542A0` and
   `CarInfoTable::CalculateAllCarInfo_454850`.  Per car: `Car::mScale`,
   `mDamage`, `mCarInfoIdx`, `Car::GetCarModelForPhysics_43A850`,
   `Car::GetAntiStrength_43A1D0`, `CarPhysics::mFrontSkid` 0x84,
   `mRearSkid` 0x88, `mDriveWheelsLockedQ` 0xAC, and the trailer effects.
2. **Inputs.** Route forward-gas, foot-brake, steer-left, steer-right and
   handbrake inputs through `gameplay.rs`; `Car::HandleUserInput_4418D0`
   (`forward_gas_on`, `foot_brake_on`, `left_on`, `right_on`,
   `hand_brake_on`, `now_special_pressed`, `was_special_pressed`, `attack`) ->
   `CarPhysics::HandleUserInputs_55A860`; the state lives in
   `mGasPedal` 0x60, `mBrakePressure` 0x64, `mIsFootBrakeOn` 0x91,
   `mIsHandBrakeOn` 0x92, `mIsForwardGasOn` 0x93, `mIsBackwardGasOn` 0x94,
   `mIsCoasting` 0x95, `mHandBrakeForce` 0xA8, `mTurnDirection` 0xAD.
   Reverse/backward semantics must match the original `Player::HandleControls`
   rather than adding a separate invented input.
3. **Update order.** `CarPhysics::ProcessCarPhysicsStateMachine_562FE0` runs
   the body of the step: `HandleUserInputs_55A860`;
   `ApplyThrottleInput_562480`; `ApplyBrakePhysics_5624F0`;
   `UpdateSteeringAngle_562560`; `ComputeEngineTorque_561970`;
   `CalculateFrontWheelForce_561E50`; `CalculateRearWheelForce_5620D0`;
   force/torque accumulation into `mForceAccum` 0x48, `mTorqueAccum` 0x7C,
   `mLinearAccel` 0x50, `mAngularAccel` 0x80, `mVelReadOnly` 0x0,
   `mLinvel1` 0x40, `mTheta` 0x58, `mAngVelRad` 0x74, `mPointingAngRad` 0x78;
   drag/friction as the original wheel forces produce it, not as a separate
   invented scalar; `EnforceGearSensitiveMaxSpeed_562D00`;
   `ApplyMovementStep_560F20` (the step is the logic tick, so the velocities
   are tiles per logic tick); the sprite is then taken from the physics with
   `UpdateCarAndTrailerSpriteFromPhysics_5636C0`.
4. **Gears.** `mGear1Multiplier`, `mGear2Multiplier`, `mGear3Multiplier`,
   `mGear2Speed`, `mGear3Speed`, `mMaxSpeed`, `mHalfThrust`, `mFithThrust`,
   `mMaxThrustWithTurbo`, `mTurbo`, `IsTurboActive`, `mIsBackwardGasOn`,
   `mIsCoasting`, `mIsHandBrakeOn`.
   (`ShowSpeedRevsDamage_5597B0` is **not** part of this: it is the debug
   display of the speed, the gear, the pedals and the damage of the car on
   the HUD - `Player::ShowDebugInfo`, reG2 `Source/Player.cpp:1677`.  The
   sound of the engine is `sound_obj::HandleCarEngineSound_4157C0` and
   `sound_obj::Type_1_6_InitCarEngineOrDamageSound_416260`, reG2
   `Source/sound_obj.cpp:2050` and `:2140`.)
5. **Map collision + z/slope.** `SpriteGrid::CheckRectForCollisions_477F60`,
   `Sprite::CheckSpriteMovementRegion_5A2500`, `IsMovementRegionBlocked`,
   `SpriteHitsBlockFacesInArea`, the collision sweep, and the slope handling
   (`CheckSlopeTopInSpriteGrid`, `SlopeBordersFlatInSpriteGrid`,
   `UpdateZFromSlope`): `mSurfaceType` 0x98, `mBlockSpec` 0x9C, `mAirZVel` 0x68,
   `mZVel` 0x70, `mCp1` 0x38, `mCp3` 0x6C, `mCm1` 0x30, `mSbw` 0xAA,
   `mTpa` 0xAB, `mCurrentSlopeLength` 0xA5, `mCurrentSlopeLeftTiles` 0xA6,
   `mCurrentTileZ` 0xA7; `mScale`; collision response plus the
   `CollisionSoundQueue` of `sound_obj`.
6. **Camera + exits.** `Ped::EnterCarStateMachine_46BDC0`,
   `Ped::EnterCarAsPassenger_45C7F0`, `Ped::EnterCarByBackDoor_45C7A0`,
   `Ped::ExitCarStateMachine_46C250`, `Ped::LeaveCarThenStop_46BBD0`,
   `Ped::LeaveCarAndFleeFromIt_467BD0`, `Car::GetDoorCount_43B360`,
   `Car::GetDoorWorldPos_43B420`, `Car::GetDoorWorldPosition`,
   `Car::OpenAllDoors`, `Car::CloseAllDoors`, `Car::ServiceDoors_441B00`,
   `CarDoorAlignmentSolver`, `Car_Door`, `Car_10`; `set_target_car_door`;
   `GetNearestFrontVehicle_445210`; `Camera::UpdateFollowCarCamera_4364A0` and
   `Camera::UpdateFollowPedCamera_436540` (`mTargetCar` / `mTargetPed`); exit
   through the original parsed `door_info` plus the adjustments, blocked exits
   and the ped safe-position checks; inside-car rendering.
   **Done:** the place of the doors (`src/cars/doors.rs`,
   `Car::GetDoorWorldPosition_43b5a0`), the doors a pedestrian can reach
   (`Car::IsDoorAccessible_43AFE0`, `Ped::FindUsableCarDoor_467090`), the exit
   through the door (`Ped::ExitCarStateMachine_46C250`), the exit of the
   driver of a stolen car (`Ped::PullDriverOutOfCarStateMachine_46B2F0`) and
   the rule that the player may not leave a car that drives
   (`Car::CanExitCar_43AF10`), the state machine of the doors and their
   pictures (`Car_Door`, `Car::ServiceDoors_441B00`, the `DELX` deltas) and
   the animation of the ped at the door of the car
   (`CarDoorAlignmentSolver`, `Char_Anim_state::Entering_Car_6`,
   `Char_Anim_state::Exiting_Car_7`, `src/cars/door_alignment.rs`,
   `src/renderer/player/car.rs`).
   **Missing:** the passenger, the inside-car rendering and the pathfinder
   of the walk to the door (`Ped::UpdateMovementTowardsTarget`; the rebuild
   walks straight to the car).
   **The camera of the original game moves away from the car when the car
   drives fast**: `Camera::ApplyCarVelocityCameraOffset_436200` takes the
   velocity of the car (`GetLinearVelocity() * kFpSixteen`) and, above the
   speed of 1.5 (0.094 tiles per tick), it raises the camera by the speed of
   the car and moves it in front of the car, along its velocity: 180 pixels
   straight ahead and 240 pixels on the diagonal, turned into tiles with the
   screen scale of the engine (`640 * zoom`).  The rebuild ports this
   (`src/renderer/camera.rs`), together with the smoothing of the engine
   (`SmoothApproach_4F7540` for the place of the camera,
   `SmoothApproachClamped_4F75D0` for its height) and the manual height of
   the camera (`Camera::IncreaseElevation_4357F0`,
   `Camera::DecreaseElevation_435810`, `mTargetElevation`, at most 20 and a
   step of 0.5).
7. **Reuse for traffic.** `Car::InitCarAIControl_440590`,
   `Car::SpawnDriverPed_4405F0` (`PedManager::CreateDummyDriver_470CC0`:
   `dummy_driver_4`, `in_car_10`, `ped2_driving_10`, health 100, target door 0),
   `Car::AddGangDriver_440630` (`PedManager::SpawnGangDriver_470BA0`),
   `Car::SetDriver_43A9A0`, `CarAI::mMaxSpeed`; ordinary traffic uses the same
   `CarPhysics` (Phase 4).
8. **Trailers.** `SCR_CAR_DATA_DEC::mTrailerId`,
   `CarManager::SpawnCabAndTrailer` (`Source/Car.cpp:1552`),
   `SpawnCabAndTrailerHelper` (`Source/Car.cpp:1516`),
   `Car::AttachTrailer_4427A0`, `Car::DetachTrailer_442760`,
   `Car::TryHitchTrailer_442810`, `Car::GetHitchPoint_439FB0`, the cab/trailer
   `mPedType`, `TRUKCAB1`, `TRUKCAB2`, `TRUKTRNS`, `Container`,
   `GetCarModelForPhysics` remaps, `CAR_INFO_FLAG_TRAILER`, `truck_cab`,
   `num_doors`, trailer rendering and the combined mass/inertia; no silently
   invented hitching.
   **Done** (`src/cars/trailer.rs`, `src/cars/physics.rs`,
   `src/renderer/car.rs`, `src/renderer.rs`, `docs/game-re.md` §37.26):
   * The **trailer is an ordinary second car**: it has its own model, its own
     picture, its own damage and its own doors, and it cannot be entered
     (`Car::IsEnterable_445360`).  The cab and the trailer are kept together
     in a small relationship object (`Trailer`, reG2 `Source/Car.hpp:346`),
     which holds no picture and no model of its own.
   * The **cab owns the physics**: only the physics of the cab runs, and the
     place of the trailer is *derived* from the place of the cab on every
     tick (`Trailer::UpdateTrailerAlignment_407CE0`, reG2
     `Source/Car.cpp:6852`): the rear wheel station of the trailer is the
     place the hitch pulls, the new heading of the trailer is the direction
     from that station to the hitch, clamped to a quarter circle around the
     heading of the cab (`ClampAngleAroundTarget`), the centre of the trailer
     is the hitch minus the offset of the cab (`sTrailerCabOffset`) and the
     trailer stands at the height of the cab.
   * The **pair is heavier**: the mass and the moment of inertia of the pair
     are the sums of the two (`CarPhysics::CalculateMass_559FF0`,
     `CarPhysics::GetEffectiveMomentOfInertia_55A050`) and the centre of mass
     of the pair is between the centre of mass of the cab and the one of the
     trailer (`CarPhysics::ComputeCombinedCenterOfMass_559EC0`).  The wheels
     of a cab that pulls a trailer turn 2.5 times further
     (`CarPhysics::GetTrailerAwareTurnRatio_55A100`) and a bent hitch stops
     the reverse gear and the steering
     (`CarPhysics::EnforceTrailerControlLimits_559B50`).
   * The **handling of the cab changes with the trailer**: `TRUKCAB1` with a
     trailer drives with the handling of `TRUKCAB2` and `TRUKCAB2` without a
     trailer with the handling of `TRUKCAB1`
     (`Car::GetCarModelForPhysics_43A850`, reG2 `Source/Car.cpp:2238`).
     This is what lets the loaded pair move at all: the stronger thrust of
     `TRUKCAB2` (0.3 against 0.175) is needed to pass the dead zone of the
     engine with the mass of the container.
   * The **truck of the player picks up a trailer** that stands near its
     hitch (`Car::TryHitchTrailer_442810`, reG2 `Source/Car.cpp:5764`): a
     trailer whose hitch is nearer than `kHitchAttachDist` (3/64 of a tile)
     is hitched at once, a trailer that is nearer than `kHitchPullDist`
     (8/64 of a tile) is pulled towards the cab, and the flag
     `car_flag::TrailerDetached` keeps a detached trailer from being taken
     again until it stands farther away.
   * The **flatbed** (`TRUKTRNS`) is not a cab with a trailer: its cargo is
     attached to its own picture and turned by 180 degrees
     (`ScriptThread::SCRCMD_CAR_DECSET_503BC0`, reG2
     `Source/ScriptThread.cpp:528`), and a trailer id of `-2` is a **small
     car** of half the size (`CarManager::SpawnCar_426AC0`).
   **Missing:** the traffic of the rebuild does not pull trailers, and the
   detaching of a trailer (`Car::FlashAndDetachTrailer_4418B0`) is not
   ported.

### Phase 4 — Traffic AI **[core done]**

Original sources checked: reG2 `Source/CarAI.cpp` and `Source/RouteFinder.cpp`.
The AI is **not** a kinematic follower: it is a physics driver that reads the
map, probes ahead and writes the pedals and the steering wheel of the car.
It does **not** use the input path of the player
(`Car::HandleUserInput_4418D0` / `CarPhysics::HandleUserInputs_55A860`),
because that path turns the brake into the reverse gear and the accelerator
into the brake of a car that drives backwards; the engine's traffic AI
writes the fields of the physics itself.

**What the rebuild does now** (`src/renderer/traffic/ai.rs`,
`src/renderer/traffic/route.rs`, `src/renderer/traffic/drive.rs`):

- Every traffic car gets a `CarPhysics` of its model
  (`CarPhysics::new(&handling, info, false)`, the player-driven flag is off,
  so the steering of the AI does not get weaker with the speed,
  `CarPhysics::UpdateSteeringAngle_562560`).  The AI writes the fields of the
  physics itself (`mIsForwardGasOn`, `mIsFootBrakeOn`, `mIsCoasting`,
  `mIsHandBrakeOn`, `mTurnDirection`), because the traffic AI of the engine
  never uses the input path of the player
  (`Car::HandleUserInput_4418D0` / `CarPhysics::HandleUserInputs_55A860`).
- The chain of the engine is ported: `Ang16::GetAngleFace` gives the
  cardinal direction of the heading, `ScanAheadForObstacles_452060` looks for
  the obstacles 1.75 and one tile ahead, `CheckRoadAhead_448770` reads the
  arrows of the blocks 0.8 (0.4 while the car turns clockwise, 0.2 while it
  drives slowly) and three tiles ahead, `ManageTrafficCarDirection_448CE0`
  keeps the car in its lane (the lane centre is the 0.4..0.6 part of the tile,
  the outer gate is +-10 degrees for the north and +-8 degrees for the other
  directions, the inner dead zone is +-4 degrees) and the speed control at the
  end of `ScanAheadForObstacles` uses the wanted speed of the car
  (`mMaxSpeed`) or the slow speed of 0.06 while the direction assist
  (`bFlag10`), the turn (`bTurning`), the lane change (`bChangingLane`) or
  the arrows (`bTargetSetFromArrows`) are at work - the flags `0x80`,
  `0x0100`, `0x0400` and `0x4000` of the engine.  Above 0.09 tiles per tick
  the car brakes, above 0.1 it brakes with the handbrake.
- The junction graph of the map is the **`RGEN` chunk of the `.gmp` file**:
  every shipped map has it (0x4426 bytes: 545 junctions, 545 horizontal and
  545 vertical segments and three counts), the engine reads it while it loads
  the map (`Map_0x370::load_rgen_4E94A0` -> `RouteFinder::Load_RGEN_588B30`)
  and there is **no separate `.rgen` file** in an official installation.
  `src/map/parse.rs::parse_route_graph` reads it and `src/renderer/traffic/route.rs`
  ports the search of `RouteFinder` (`InitSearch_589480`,
  `InitSearchWithDirection_5895C0`, `ExpandNode_5899C0`,
  `ExpandNodeUnlessOffScreen_589BB0`, `SearchToDest_589E20`,
  `SearchUntilOffScreen_589E70`, `StoreRoute_589EB0`,
  `StoreRouteReversed_589F70`, `FindOffScreenRoute_58A130`) with its quirks
  (the cost is the cost of the parent plus the length of the link plus the
  distance to the destination, a junction is marked as visited when it enters
  the open list, the neighbours are tried in the order north, south, west,
  east).
- The turn at the next junction is planned with the route
  (`CarAI::PlanTurnAtNextJunction_447710`); the engine uses the route only for
  the cars that follow one (the police), the rebuild uses it for the ordinary
  traffic as well and keeps `ChooseRandomTurn_4537D0` as the fallback.  This
  is a **rebuild extension**.
- The cars that no player can see any more are recycled
  (`Car::DespawnSoon_421490`) and the collision with the map and with the
  other cars stops them (`CarPhysics::ProcessCollisionAndClampVelocity_55F280`).

**The u-turn of the traffic at (107,119) of `ste.gmp`** (the follow-up of
Phase 4).  The user found a traffic car that drove north on the road at
x = 107..108, turned around at (107,119) and drove south again.  The tiles
(107,119) and (108,119) carry the green arrows "up and left" (`0x05`), but
there is no road to the west there: the tile (106,119) is the lane of the
traffic that drives south and the pavement starts at x = 104.  The findings of
the original sources and the deviations of the rebuild (the details are in
`docs/game-re.md` §37.18):

- **The arrows of a block are not a proof that the road goes that way.**  The
  arrows mark the lanes that **pass through** the block, and a lane may end
  in a block whose arrows still carry it: the westbound lane of the junction
  112 crosses (108,111), (107,111) and (106,111) and ends by turning south at
  (105,111).  `CarAI::TrySetTargetDirectionFromArrows_447D40`
  (`reG2/Source/CarAI.cpp:414`) reads the arrows of the block and nothing
  else, so the traffic of the engine can drive over the pavement and turn
  back at a block with a stray arrow.  *The rebuild asks the road network
  before it turns* (`turn_is_possible` in `src/renderer/traffic/ai.rs`):
  - at a junction of the `RGEN` graph the car may only take the roads of the
    junction - the link of the junction in the direction of the turn has to be
    open (the junction 112 of `ste.gmp` has no road to the west);
  - outside a junction the lane in the direction of the turn has to be there:
    the next tile **and** the one behind it have to be roads that carry the
    green arrow of the turn.  One tile is not enough: the tile (107,119)
    carries the stray arrow "left" as well, but the tile behind it -
    (106,119) - is the lane of the traffic that drives south.
- **A car may not leave a junction through the arm it came from.**  The
  engine has no such rule: a car that drives north turns west in the junction
  102 and then south in the same junction, so that it ends up in the lane of
  the oncoming traffic - the u-turn moves twelve tiles north.  *The rebuild
  remembers the junction the car drives into and the direction it drives in*
  (`TrafficState::junction_entry`) and refuses the turn that would lead the
  car back the way it came (`turn_is_a_u_turn`).
- **The route of the rebuild leads the way the car drives.**  The rule of the
  engine for the first step of the search,
  `RouteFinder::InitSearchWithDirection_5895C0` (`reG2/Source/RouteFinder.cpp:712`),
  is the rule of the spawner: the engine stores the route reversed
  (`StoreRouteReversed_589F70`) and puts the car at the far end of it
  (`CarManager::SpawnCarOnRoadNetwork`, `reG2/Source/Car.cpp:1179`), so a
  car that drives north takes the link to the south.  The rebuild uses the
  route to plan the turn at the next junction, so *the first step of the
  search is the link in the direction of the car*.  The position in the route
  is only counted up when the car has **passed** the junction, so that the
  junction ahead of the car stays the junction it plans its turn at
  (`advance_route`).
- **The random turn of the engine is kept until the turn is over.**
  `PlanTurnAtNextJunction_447710` clears the flags of the turn before its
  switch, but the ordinary traffic of the engine has no route at all: its
  turn is the random one of `ChooseRandomTurn_4537D0`
  (`reG2/Source/CarAI.cpp:5099`), and the engine keeps it until the turn is
  over (`ClearSteeringIfTurning_4538B0`, `reG2/Source/CarAI.cpp:5115`).  *The
  rebuild keeps the random turn when the route leads straight on*, so that the
  car may still turn where the road allows it.

The regressions are in `src/renderer/traffic/ai.rs`:
`the_road_decides_if_a_turn_is_possible` (the road of `ste.gmp` decides if a
turn is possible) and `the_traffic_drives_on_at_the_stray_arrow_of_ste` (the
traffic of `ste.gmp` drives north to the junction and does not cross the lane
of the oncoming traffic).

**The smoothness of the traffic** (the follow-up of Phase 4).  The first
version of the traffic drove at the top speed of its model, left its lane and
crashed into the map.  The findings of the original sources and the
deviations of the rebuild:

- **The coast of the engine takes the grip of the tyres away.**  The engine
  coasts a car that is faster than it wants to be (`CarAI.cpp:4651` and
  `:4685`), but the coast sets `mIsCoasting`, and
  `CarPhysics::ApplyDriveForce_5615D0` sets the force of the wheel to zero
  when it is set: **a car that coasts cannot steer**.  It keeps its speed and
  its direction and slides out of its lane in every turn.  *The rebuild does
  not coast*: it releases the accelerator and lets the drag of the car
  (`CarPhysics::StabilizeVelocityAtSpeed_562910`) slow it down, so the car
  keeps the grip of its tyres.  The physics itself is not changed, so the car
  of the player coasts like it does in the engine.
- **The direction assist (`bFlag10`) stays on.**  The engine clears the flag
  only when the car points *exactly* along the road (`mAngle == kAng180`) and
  it is in the middle of its lane (the 0.4..0.6 part of the tile), and in
  `FollowRoadDirection_44A1F0`, when the car is not on an arrowed road.  The
  heading of the rebuild is a float that keeps the cardinal value exactly, so
  the flag would be cleared for the whole drive and the car would drive at the
  top speed of its model - too fast for the weak lane keeping of the engine.
  In the engine the heading is a fixed point `Ang16` that is almost never
  exactly cardinal after the first correction of the lane keeping.  *The
  rebuild keeps the assist*, so the traffic drives at the slow speed of the
  engine (0.06 tiles per tick) while it is on an arrowed road.
- **The turn of the physics of the rebuild is wider than the turn of the
  engine.**  The car drifts while it turns, so the turn is much wider than
  the circle of the wheels of the car: the radius of the turn of the models
  of `nyc.gci` is between 0.6 and 2.9 tiles, while the circle of the wheels
  is between 0.3 and 1.2 tiles.  A formula is not close enough (the turn of
  a car with a big turn ratio is wider than the turn of a car with a small
  one, but not in the way the circle says), so the radius is **measured with
  the physics of the car** when the car is built
  (`CarPhysics::measure_turn_radius`, a turn of 90 degrees at the speed of
  the traffic).
- **The turn starts before the corner.**  The engine starts the turn when
  the block 0.8 tiles ahead of the car asks for it (`CheckRoadAhead_448770`,
  `CarAI.cpp:1035`).  With the wide turn of the rebuild the car would drive
  over the pavement next to the corner and end up in the lane of the
  oncoming traffic.  *The rebuild starts the turn when the block about the
  radius of the turn of the car ahead of it asks for it* (the probe is
  `radius - 0.5` tiles ahead), so the car ends up in the middle of the lane
  it drives to.  The price is a short cut of the corner: the car drives over
  the pavement of the corner for a few ticks.
- **The rebuild keeps the lane of the turn.**  The engine ends the turn when
  the cardinal direction of the heading of the car is the direction it drives
  to, so the car can be up to 45 degrees off and a whole tile away from the
  lane it drives to; the lane keeping pulls it back over the next thirty
  tiles.  *The rebuild ends the turn when the heading is within 8 degrees of
  the direction it drives to and the car steers into the middle of the lane
  it drives to* (the lane is the tile of the block that asks for the turn).
- **The obstacles are compared as rotated boxes.**  The engine moves the
  sprite of the car to the probe point and asks the sprite grid for the
  sprites that collide with it (`FindCollidingSpritePreferType`), so the
  rebuild compares the rotated boxes of the cars and of the pedestrians
  (the separating axis theorem) and not the boxes of the world axes.  A car
  in the next lane is no obstacle.
- **The flags of the turn of the engine are read the way the engine reads
  them.**  `SetTurnLeft` is the flag of a turn to the *right* of the driver:
  `PlanTurnAtNextJunction_447710` sets it for a car that drives north and
  turns east (`CarAI.cpp:186`), and `TrySetTargetDirectionFromArrows_447D40`
  reads the arrow on the right hand of the driver for it (`CarAI.cpp:425`).
- **The car that looks for the road.**  `FollowRoadDirection_44A1F0` reaches
  its `default:` case when the road in front of the car has no arrow; the
  engine then looks for the road straight ahead, to the left, to the right
  and behind the car (`mSeekingRoad`, `mSeekRoadTurn`), reverses when the
  road is behind it (`mBf24.bReversing`, `ReverseOrNeutral_453C00`) and
  gives the car up after 200 ticks (`mOffRoadTimer`, `mCar->mAbandoned`).
  The rebuild ports all of it.
- **The lane keeping of `FollowRoadDirection_44A1F0` is symmetrical.**  The
  `lane_angle` and the `travel_angle` of the branches of the engine are both
  the dead constant `kAng0`, and the arithmetic of `Ang16` normalises into
  0..1439, so the branches of the roads that drive north and east always
  turn the same way, whatever the error of the heading of the car is.  *The
  rebuild steers to the other side of the middle of the lane* (right when
  the car is at 0.4 or less of the tile, left when it is at 0.6 or more),
  which is what the branch means.  The other sixteen branches of the
  function (the four roads times the four directions of the car) are ported
  as they are.
- **The speed of the car is the speed of the model.**  The engine gives the
  traffic a speed of 0.03 to 0.4 tiles per tick
  (`GetRandomTrafficSpeed_583750`, the band of the top speed of the model,
  `Car.cpp:7765`), but the limit of 0.06 tiles per tick of the speed control
  keeps the traffic of an arrowed road much slower than that.  The rebuild
  measures the same thing on the map of `wil.gmp`: the traffic drives
  between 0 and 0.067 tiles per tick, with a mean of 0.054, and only the
  cars that look for the road drive a little faster.

**What is still missing** (the rest of the phase):

1. **The lane change.** `DetectCarAhead_44D1D0` looks for a car in the lane
   of the traffic car and `AlignToLaneCenter_44AF00` moves it to the next
   lane; the arrow run length (`Car::CountConsecutiveArrowBlocks_4410D0`,
   `mArrowEnd`) says when the change is finished.  The rebuild keeps its
   lane and does not change it.
2. **The objects of the map.** `ReactToNearbyObject_451FA0` brakes with the
   handbrake for a `roadblock_21` and for a
   `pedestrian_crossing_marker_122`; the rebuild only knows the cars and the
   pedestrians.
3. **The distances of `ReactToNearbyCar_451980`.** The engine coasts for a
   car that is between one and two tiles away, honks
   (`Car::TryHonkHorn_4416D0`) and only brakes for the car that is close;
   the rebuild brakes for every car in its probe box.
4. **Police and gang chase.** `UpdateStateMachine_44E560` is the chase state
   machine (`follow_behind_0`, `follow_behind_2`, `move_left_3`, ...), with
   `UpdateChase_44E0C0`; the police level comes from the wanted level of the
   target ped (`cop_level_enum`), the speed limit from the number of pursuers
   and `MakeAgressiveSirensAndLights_4476F0` switches the sirens on.  The
   chase state machine disables the ordinary traffic steering
   (`sCurrCarAIAllowTrafficSteering`), so the two systems do not fight.
5. **Peds.** The rebuild's peds must react to the moving cars instead of only
   blocking them, as the original peds do (`Ped` threat reactions).
6. **The collision sweep.** `ManageCollisions_452A20` and
   `CarPhysics::ProcessCollisionAndClampVelocity_55F280` sweep the box of
   the car against the sprites; the rebuild compares the axis-aligned boxes
   of the cars (the collision with the **walls** of the map is the engine's
   test of the collision shape, `src/renderer/car_collision.rs`).
   The collision is **one way**: the car of the player stops the traffic, but
   the traffic drives through the car of the player, because the rebuild
   does not push the other car away.  The engine gives the impulse to both
   cars (`mLinvel1` of the car that is hit and the damage of it), so the
   traffic has to be able to hit the player as well - that is the phase of
   the collisions of the cars with each other.
7. **The slopes and the air state.** `UpdateZFromSlope` and
   `HandleGravityOnSlope` put the car on the slope and let it fall; the
   rebuild keeps the height of the car and follows the ground only when the
   step is small.
8. **One heading.** Replace the current `direction`/`rotation` split with the
   single `mAngle` of the original.

**The player takes a car away from its driver** (the follow-up of Phase 4, see
`docs/game-re.md` §37.7).  A traffic car has a driver, so getting into it is
a car theft, and the engine hands the car over to the player:

- `Car::AssignDriver` (`Car.cpp:4339`) calls `DeAllocateAI` (`Car.cpp:4345`)
  when the new driver is the player, and `InitCarAIControl` (`Car.cpp:4272`)
  allocates the AI of a car only for a driver that is not the player.  *The
  rebuild drops the traffic state of the car when the player gets into it*
  (`MapRenderer::hijack_car` in `src/renderer/car.rs`), so the traffic loop
  does not write the pedals of the car any more and does not step its
  physics a second time.
- The car keeps its place, its heading and its speed, and its physics becomes
  the physics of the player: the flag `player_driven` of `CarPhysics` makes
  the steering of the player get weaker with the speed
  (`CarPhysics::UpdateSteeringAngle_562560`).
- The driver of the car gets out and runs away: the engine replaces the dummy
  driver with a new ped (`PedManager::SpawnRunAwayGuy`, `Char_Pool.cpp:949`)
  with the occupation `robbed_driver_10` and the threat reaction
  `run_away_3` (`char.cpp:1051`).  *The rebuild spawns such a pedestrian next
  to the car* (`MapRenderer::spawn_robbed_driver` in
  `src/renderer/peds.rs`); it runs away from the car until it is four tiles
  away from it.
- The player gets the score of the car: `PlayerScoreTracker::
  AwardCarHijackedScore` (`PlayerScoreTracker.cpp:954`) adds the value of the
  model of the car from the `.gci` file (`mValue`).
- The car of the player is an obstacle for the traffic like every other car
  (`ScanAheadForObstacles_452060` asks the sprite grid for the cars in the
  way), so the traffic brakes for it instead of driving into it.

A car that the player took is not the parked car of the level script: it is
not brought back when the player comes back from the hospital (the traffic
brings a new car instead).

### Phase 5 — Damage, occupants and visuals

Original sources checked: reG2 `Source/Car.cpp`, `Source/CarPhysics.cpp`,
`Source/sprite.cpp`, `Source/gtx_0x106C.cpp`, `Source/Explosion.cpp`,
`Source/Particle_4C.cpp`, `Source/Char_Pool.cpp`, `Source/Object_5C.cpp`.

The damage is shipped in six steps; the first five are done.  The occupants
and the stable ids are still to come.

#### Step 1 — The damage scale **[done]**

The original damage is a 16 bit value, not a health of 100:
`Car::AccumulateDamage_43DA90` (reG2 `Source/Car.cpp:3689`) scales the
incoming damage with the `mAntiStrngth` of the model and clamps `mDamage` to
32000; `IsMaxDamage()` is `mDamage == 32001`.  The thresholds are 16000 (fire
effect size 1, `mDamageLevel` 3), 25000 (fire effect size 2, `mDamageLevel`
4), 31500 (`Car::PrepareForExplosion_43C1C0`) and 32000
(`Car::HandleCarExplosion_43D840`).  Collision damage comes from
`Car::ApplyImpactDamage_43D5D0` (`Source/Car.cpp:1918`) (`impulse * 200`) and
`Car::GetDamageFactorOnSpeed_439EE0` (`Source/Car.cpp:1957`).

The model lives in `src/cars/damage.rs`:

| what | engine | rebuild |
|---|---|---|
| the damage of the car | `mDamage` | `CarDamage::damage` (0..32000, 32001 = destroyed) |
| the stage of the fire | `mDamageLevel` | `CarDamage::level` (0, 3, 4) |
| the damaged places | `mDamagedAreas` | `CarDamage::areas` (`CarDeltaBitsEnum`, bits 0..31) |
| the countdown to the wreck | `mWreckCountdown` | `CarDamage::wreck_countdown` |
| the flags of the car | `car_flag` (`Source/car_flags.hpp`) | `damage::car_flag` (`NoCollisionDamage` 0x8, `Bulletproof` 0x100, `Rocketproof` 0x200, `Flameproof` 0x400) |
| the damage of a weapon | `Car::HandleCarHitByObject_43F130` (`Source/Car.cpp:4091`) | `damage::weapon_damage` |
| the impulse of a crash | `CarPhysics::ComputeCollisionImpulse_55F3B0` (`Source/CarPhysics.cpp:2229`) | `renderer::car_response::compute_impulse` |

The **anti strength** of the model comes from the `.gci` file of the city
(`mAntiStrngth`, read in `src/cars.rs`).  Most cars of `nyc.gci` have 1.0, the
models 3, 4 and 52 have 0.5, the tank (the model 54) has 0.25, the models 7,
11, 32 and 33 have 0.75, the models 10 and 14 have 0.8 and the models 16 and
36 have 1.25.  A rocket (32000 damage) therefore destroys a normal car, takes
a normal car of 0.5 to 16000 and the tank to 8000; a machine gun bullet (800)
needs 40 hits for a normal car.

#### Step 2 — The damage of a crash **[done]**

`CarPhysics::ComputeCollisionImpulse_55F3B0` computes the impulse of the
crash and `Car::ApplyImpactDamage_43D5D0` turns it into the damage of the
car.  The rebuild computes the impulse of the crash the way the engine does
(`renderer::car_response::compute_impulse`, with the bounce of the crash, the
mass of the wall and the turn of the car around its centre of mass) and
applies it in `MapRenderer::impact_damage_car`
(`src/renderer/traffic.rs`).

The place of the car that the crash hit is marked as well, so that the
picture of the car shows the damage: `Car::TryDamageArea_43D2C0`
(`Source/Car.cpp:3520`) calls `Car::DamageArea_43CF30` (`Source/Car.cpp:3442`).
The engine marks the place when the crash is hard enough: a crash into a
wall when the car is faster than `FastCarMinVelocity` (0x1EB / 16384) and a
crash into another car when the damage of the crash is bigger than
`kFpPoint3` (0x1333 / 16384 = 0.3).

The place is the **corner of the picture** of the car that the crash hit.  The
picture of a car in the style file is a view from above with the front of the
car at the **bottom** of the picture and the right side of the car on the
left, so the names of the places of the engine ("TopLeft", "TopRight",
"BottomRight", "BottomLeft") are the corners of the picture and not the
corners of the car: a crash on the front left side of the car is the
"BottomRight" place of the engine.  The names of the deltas of the style file
are the names of the picture in the same way: the delta 6 is the
`FrontRightHeadlight_6` of the picture, and that is the headlight of the left
side of the car.  The rebuild takes the corner that the velocity of the car
points at, in the frame of the car (the local +x is the left side of the car
and the local +y is its front), and turns it into the corner of the picture
(`cars::damage::DamageArea::of_local_hit`).  The engine takes instead the
corner of the collision shape that is nearest to the wall
(`Sprite::GetNearestHorizontalEdgeToCoordinate_5A0A70`), which the rebuild
approximates with the direction of the crash.  The details are in
`docs/game-re.md` §37.17.

#### Step 3 — The fire of the car **[done]**

`Car::SpawnDamageFireEffect_43B870` (`Source/Car.cpp:2970`) attaches the fire
to the sprite of the car, so the fire follows the car while it drives.  The
engine has three sizes of fire:

| size | explosion | sprites of the object 112 | where it sits |
|---|---|---|---|
| 1 (the small flame, the damage of 16000) | `explosion_type::car_fire_level1_12` | 148..162 (`Particle_4C::UpdateDirectedBurstSweep_state_4`) | the rear window of the car |
| 2 (the big fire, the damage of 25000) | `explosion_type::car_fire_level2_13` | 148..162 (`Particle_4C::UpdateDirectedBurst_state_13_14_36`) | the front window on the other side |
| 3 (the big fire) | `explosion_type::car_fire_level3_14` | 148..162 | the front window of the car |

Which side the fire is on depends on the fire cycle of the car manager
(`gCarManager_6C->mFireEffectCycle`, `Source/Car.cpp:3042`): the counter
counts from 0 to 3 and moves on with every fire that starts.

A weapon that hits the car puts the fire at the place of the hit: the engine
passes the middle between the place of the bullet and the centre of the car
(`(bullet + car) * kFpHalf`) to `SpawnDamageFireEffect`.

#### Step 4 — The wreck of the car **[done]**

`Car::HandleCarExplosion_43D840` (`Source/Car.cpp:3596`) starts the
countdown of 50 ticks (`Car::StartWreckCountdown_441380`,
`Source/Car.cpp:4794`), kills the people inside the car
(`Car::KillContainedPeds_43DB80`) and sets the damage of the car to 32001.
**The car stays in the world.**  `Car::CountDownToWreck_441360`
(`Source/Car.cpp:4767`) counts down and `Car::TurnToWreck_4436A0`
(`Source/Car.cpp:4780`) switches the sprite to the wreck model
(`pCarInfo->wreck + car_model_enum::WRECK0` = 72), copies the visual shape to
the collision shape, clears the damaged places and burns the wreck
(`Car::SpawnFire_43BBC0`, the explosion `explosion_type::car_fire_4`, the
sprites 97..103 of the object 112, `Particle_4C::UpdateCircularBurst_state_5`).

The player that is inside the car when it explodes dies with it.

#### Step 5 — The damage overlays (DELS/DELX) **[done]**

The deltas are *not* separate sprites drawn on top: the style file has a
`DELX` chunk (the index) and a `DELS` chunk (the pixel data), which the
engine reads with `gtx_0x106C::load_delta_index_5AAD80` ->
`load_delx_5AAB30` -> `build_delta_container` and
`gtx_0x106C::load_delta_store_5AADD0`; the pixels are then merged into the
sprite mask by `DamageAreaFlags::ApplyDamageDeltas_48F820` (the deltas of
the right side are applied mirrored) and cached by
`SpriteMaskCache::FindCachedMask_48F600`.  The damage bits are
`CarDeltaBitsEnum` (`Source/enums.hpp:3-48`): four corner damages, the
windscreen, the brake lights, the headlights, the roof lights and the four
doors of each side (bits 0..31).

The rebuild reads the two chunks in `src/sty/deltas.rs`:

- `DELX`: every record is the number of the sprite (u16), the number of its
  deltas (u8), a pad byte and the length of the data of every delta (u16
  each) - the `delta_entry` of the engine (`Source/gtx_0x106C.hpp:63`).
- `DELS`: every delta is a series of runs, and every run is an offset (u16,
  the distance from the end of the previous run), a length (u8) and the bytes
  of the run - the `delta_store_entry` of the engine
  (`Source/gtx_0x106C.hpp:161`).

The pixels of a sprite are stored with a stride of 256 bytes
(`sprite_index::CopyPixels_5ABB00`, `Source/gtx_0x106C.cpp:1303`), and the
deltas are written over that layout: `sprite_delta::ApplyToPixels_5ABA00`
(`Source/gtx_0x106C.cpp:1175`) writes them from the left, the mirrored
deltas (`sprite_delta::ApplyMirroredToPixels_5ABA40`,
`Source/gtx_0x106C.cpp:1219`) write them from the right.

`DamageAreaFlags::ApplyDamageDeltas_48F820` (`Source/sprite.cpp:355`) walks
the bits of the damage mask: the bits 0 to 21 are the deltas of the sprite
itself, the bits 22 to 31 are the mirror images of the deltas 5 to 14.

73 of the 83 cars of `wil.sty` have the deltas of their damage; the cars
have 11 to 21 deltas.

The deltas are drawn over the picture of the car, so they follow the picture:
the delta 6 (`FrontRightHeadlight_6`) covers the last rows of the picture and
the delta 5 (`BackRightBrakeLight_5`) the first ones, because the picture of
a car has its front at the bottom and its right side on the left (see
`docs/game-re.md` §37.17).

**The picture of a damaged car is drawn by every path that draws a car.**  The
engine writes the deltas over the picture of the car itself, so the sprite of
the car carries its dents from then on.  The rebuild keeps the picture of the
whole car (`ParkedCarSprite::sprite`) and the picture of the damaged car
(`ParkedCarSprite::damage_sprite`) apart, so every path that draws a car asks
for the picture (`ParkedCarSprite::picture`).

The car of the player is drawn with the player (`MapRenderer::render_player`),
not with the other cars: the car of the player is drawn over the peds of its
layer, and the fire of the car (`renderer::mesh::draw_car_fire`) has to be
drawn over the picture of the car.  The user found the gap: the damage of the
car of the player was only visible while the player was out of the car, and
the fire of the car was hidden behind a second picture of the car.

#### Step 6 — The occupants **[to do]**

`Car::SpawnDriverPed_4405F0` takes a spare driver from the pool or creates
one with `PedManager::CreateDummyDriver_470CC0` (`dummy_driver_4`,
`in_car_10`, `ped2_driving_10`, health 100, target door 0),
`Car::AddGangDriver_440630` adds a gang driver and `Car::AttachGangIcon_440660`
its icon, and `Car::KillContainedPeds_43DB80` kills the driver and the
passengers when the car explodes.  The rebuild's `DriverPed` record has to
grow into a scheduled and rendered ped, and the car thief
(`ped_ocupation_enum::car_thief`, `Ped::SetPedClass`) has to steal a car.

**The emergency vehicles have a crew of their own**: the police
(`Police::SpawnCrewInCar`) uses the occupation `police` (24) and
`mThreatReaction = react_as_emergency_1`, the fire brigade
(`Firefighters.cpp:171`) the occupation `fireman` (38) - the engine sets
only the occupation there, the rebuild gives the ped the remap of the
engine (`ped_remap_fireman`) so the player sees a fireman - the ambulance
(`AmbulanceService.cpp:318`) the occupation `paramedic_23` (23) with the
remap `ped_remap_medic` and the graphic `civilian_0`, the FBI crew the
remap `ped_remap_zaibatsu` (8) and the graphic `character_1`, and the
driver of a stolen APC, JEEP or TANK the graphic `cop_2` with the remap
`ped_remap_army`.  The rebuild spawns that crew as the ped that gets out
of the car when the player takes it (`src/renderer/peds.rs`:
`PedKind::Emergency`, `EmergencyOccupant`, `emergency_occupant`).

#### Step 7 — Stable ids **[to do]**

Use the `mCarId` of the original (`Car::mCarId` 0x6C) instead of the vector
index for the player occupancy and the radio state.

### Phase 6 — Traffic lights

Original sources checked: reG2 `Source/TrafficLights.cpp`,
`Source/TrafficLights.hpp`, `Source/Object_5C.cpp`, `Source/LightPool.cpp`,
`Source/Ped.cpp`, `Source/Game.cpp`.

- `TrafficLights::CreateFromMapZones_5C2AC0` reads the map zones of type
  `traffic_light` (type 2) and takes their `x/y/w/h`; up to 100
  `TrafficLight`s.
- `traffic_light_phase` (`Source/TrafficLights.hpp:10-22`):
  `north_south_green_1`, `north_south_amber_2`, `north_south_red_3`,
  `east_west_green_4`, `east_west_amber_5`, `east_west_red_6`,
  `peds_crossing_7`, `all_red_8`.
- The phase timers are `traffic_light_phase_timers_626840`
  (`Source/TrafficLights.cpp:50`): 100, 24, 24, 100, 24, 24, 150 and 80 ticks.
  `TrafficLights::TrafficLightsService_5C2950` counts the timer down, moves to
  the next phase (wrapping after phase 8), and calls
  `TrafficLight::UpdateLightsFromPhase_5C27A0` for every intersection.  When
  phase 5 ends it calls `CarManager::ToggleTrafficLightState` (gta2_re:
  `ToggleTrafficLightState_4C39F0`), which flips `mLightStateA` between 4 and
  3 and `mLightStateB` between 1 and 2.
- Per intersection and side (north/south/east/west) the engine creates the
  objects `objects::traffic_light_hull_170` and
  `objects::traffic_light_lighting_255` (`Source/TrafficLights.cpp:63-130`),
  and the lighting object uses the sprite offsets `red_0`, `green_1`,
  `amber_2` (`Source/TrafficLights.cpp:38`); the lights themselves are
  coloured through the `LightPool`.
- Pedestrian crossings: the crossing trigger is
  `objects::ped_crossing_trigger_258` (`Source/Ped.cpp:1754`), the marker on
  the road is `objects::pedestrian_crossing_marker_122`
  (`Source/enums.hpp:676`); `TrafficLights::ArePedsCrossing` is true in phase
  7 and the peds stop at the crossing.
- `bSkip_traffic_lights` / the `skip_traffic_lights` cheat skips the creation
  and the service of the lights (`Source/Game.cpp:342` and `:580`).
- **Do not invent car-stopping at red lights.**  `CarAI` never reads the
  traffic-light phase: `mLightStateA` / `mLightStateB` are toggled but not
  read anywhere (`grep` over reG2 finds only the writes).  The original
  traffic lights are a rendering, a phase and a pedestrian-crossing effect;
  the cars stop for the *crossing marker* and for roadblocks, not for the
  colour of the light.  Stopping at red is a deliberate rebuild extension, not
  engine-faithful scope.

### Phase 7 — Audio and persistence

Original sources checked: reG2 `Source/sound_obj.cpp`, `Source/sampManager.cpp`,
`Source/Car.cpp`.  Sound effects stay separate from the music and the radio
(`cd_vol` vs `sfx_vol`).

**Audio**

- The car's own sounds: `sound_obj::ProcessCar_412B80` and
  `ProcessOtherCarTypes` pick the sample; `HandleCarEngineSound_4157C0` is the
  engine of the driven car, `HandleAICarEngineSound_418190` the engine of the
  other cars, `Type_1_6_InitCarEngineOrDamageSound_416260` and
  `Type_2_InitAICarEngineSound_4182A0` start them,
  `Type_9_InitCarEngineStartSound_4186D0` is the start of the engine and
  `Type_10_HandleCarSkidSound_418940` the skid.  The engine sound follows
  `Car::mEngineStatus` (`car_engine_status::on_3`),
  `mSpeed`, `mMaxSpeed`, `mGear2Speed`, `mGear3Speed`, `mGasPedal`,
  `mIsBackwardGasOn`, `mScale` and the distance; the sample is played at
  `mRate` 8000 with `mSpeedMultiplier`, `mEmittingVolume` and the 3D
  position.
  **The engine of the driven car is in the rebuild** (Phase 3, `docs/game-re.md`
  §37.23): the state of the engine, the sound of the model of the car, the
  pitch and the loudness that follow the speed of the car, and the loop of
  the mixer that plays it.  The engine of the cars of the traffic, the start
  of the engine, the skid and the other car sounds are not.
- The other car sounds: the collisions
  (`SelectCarCarCollisionSound_412D40` and the object/ped/wall/floor
  variants), the tyre scrub, the horn (`Car::TryHonkHorn_4416D0`), the door
  sounds (`Car::ServiceDoors_441B00`, `Car_Door`), the skid marks
  (`mFrontSkid` 0x84, `mRearSkid` 0x88) and the damage sounds.
- **The emergency radio.**  The police cars and the other emergency
  vehicles have no radio station: `sound_obj::IsPoliceOrServiceVehicle_57F090`
  (sound_obj.cpp:7917) knows the models `apc` 3, `COPCAR` 12, `FIRETRUK` 17,
  `GUNJEEP` 22, `JEEP` 30, `MEDICAR` 34, `SWATVAN` 52, `TANK` 54 and
  `EDSELFBI` 84, and `sound_obj::ChooseRadioEmitterForVehicle_57E6C0`
  (sound_obj.cpp:7448) gives them the emitter 101.  The sample is
  `GTAudio\101A.wav` (`cSampleManager::PlayVocal`, cSampleManager.cpp:947 -
  the "A" is the mark of a variant that is not the main one), the channel
  plays with the fixed radio volume 115 and
  `sound_obj::CycleRadioStation` (sound_obj.cpp:7831) refuses to change the
  station in those cars.  **The rebuild plays the emergency channel in the
  car of the player** (`src/game/audio.rs`: `start_emergency_radio`,
  `cycle_car_radio`, `EMERGENCY_RADIO_CHANNEL` = 101) and shows the name
  "Emergency radio" in the HUD.
- The sample banks come from the shipped `data/` directory; the current
  `game/sfx`, `WorldSfx` and the rodio `Mixer` of the rebuild must not be
  replaced, and the radio/music volume (`cd_vol`) must stay independent of the
  effect volume (`sfx_vol`).

**Persistence**

- The original `ScriptManager::SaveGame` saves the script counters, the
  player data (`Player::CopyPlayerDataToSave`), the objects
  (`Object_5C::SaveObjects_52A500`), the uncollected tokens, the secret tokens
  and the modified map data (`Map_0x370::GetModifiedMapData`); the file is
  `player\plyslot%d.svg` and the scripts drive it with `SCRCMD_SAVE_GAME` /
  `SCRCMD_DO_SAVE_GAME`.  **The car pool is not part of it.**
- The reG2 port adds the world to the save (`PortSaves::FillSave`,
  `PortSaves::Write`, `PortSaves::Read`); if the rebuild ever wants to
  persist the cars, the fields to save are the ones of the original car
  (`mCarInfo`, `mDamage`, `mCarSprite`, `mCarKind`, `mRemap`, `mScale`,
  `mDoor`, `mWreck`, `mTrailer`, `mDamagedAreas`, `mCarInfoIdx`,
  `mCarRadio`, `mTraffic`).
- The current rebuild keeps the saves local-only and restores the progress,
  not the world state.  **Never push a save.**

## Open questions

The questions that were on the list for a Ghidra/REA agent are answered by the
decompiled sources; what is left is:

1. The junction graph of the city is **not** a separate `.rgen` file: it is
   the `RGEN` chunk of the `.gmp` file of the map.  Every shipped map has
   the chunk (0x4426 bytes) and the engine reads it while it loads the map
   (`Map_0x370::load_rgen_4E94A0` -> `RouteFinder::Load_RGEN_588B30`).
   **Decision:** the rebuild reads the chunk
   (`src/map/parse.rs::parse_route_graph`) and ports the search of `RouteFinder`
   (`src/renderer/traffic/route.rs`).  The three counts of the chunk are the
   number of the junctions (`wil.gmp`: 312), of the horizontal segments
   (366) and of the vertical segments (365); the engine walks the fixed array
   of 545 junctions and stops at the first one whose bounds are empty, and
   the count and the empty junction agree in every map of the game.
2. The exact sample numbers and the names of the car sounds in the shipped
   audio banks have to be read out of the `.raw`/`.sdt` files of `data/`.
3. The wreck models are in the style file and are decoded by the STY viewer
   project; what is still open is whether the wreck of **every** car model is
   `wreck + WRECK0` and which `CARI` models have a wreck at all (the `CARI`
   entries of the shipped style files carry a wreck number for every model,
   but the sprite may be missing for some of them).
