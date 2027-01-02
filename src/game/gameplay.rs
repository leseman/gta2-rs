//! The running game: starting an area or a bonus stage, loading the
//! level and drawing the world the player is in.

use super::*;

/// Local ped sprite for the player's standing frame.
///
/// `PLAYER_PED` spawns `player_2` with `graphic_type character_1` (sprite base
/// 158) and `Char_Anim_state::Standing_2`, whose first frame is offset 53:
/// 158 + 53 + 0 = 211. Ped graphics start at index 1 of the `SPRB` bases.
pub(super) const PLAYER_STANDING_PED: usize = 211;

/// Number of frames in the standing animation.
///
/// `Char_Anim_state::Standing_2` shows `baseId + 53 + frame`
/// (`Char::UpdateAnimState_546360`), so the idle animation is
/// 158 + 53 + 0 ..= 158 + 53 + 3 = 211..=214.
pub(super) const PLAYER_STANDING_FRAMES: usize = 4;

/// Local ped sprite for the player's first walking frame.
///
/// `Char_Anim_state::Walking_0` shows `baseId + weapon_ofs + frame`, and
/// `weapon_ofs` is 0 without a weapon: the walking animation is
/// 158 + 0 + 0 ..= 158 + 0 + 5 = 158..=163.
///
/// (The engine's other walking set, `baseId + 143 + frame`, belongs to the
/// `field_10_char_state == 0` case - the ped aiming a weapon.)
pub(super) const PLAYER_WALK_PED: usize = 158;

/// Number of frames in the walking animation.
pub(super) const PLAYER_WALK_FRAMES: usize = 6;

/// Local ped sprite for the player's first running frame.
///
/// `Char_Anim_state::Running_1` shows `baseId + weapon_ofs + frame + 8`,
/// and `weapon_ofs` is 0 without a weapon: the running animation is
/// 158 + 0 + 8 + 0 ..= 158 + 0 + 8 + 5 = 166..=171.
///
/// (The engine's other running set, `baseId + 135 + frame`, belongs to the
/// `field_10_char_state == 0` case.)
pub(super) const PLAYER_RUN_PED: usize = 166;

/// Number of frames in the running animation.
pub(super) const PLAYER_RUN_FRAMES: usize = 6;

/// Local ped sprite for the player's first walking frame with a weapon.
///
/// `Char::UpdateAnimState_546360` adds the offset `weapon_ofs` = 37 to the
/// sprite id while the ped holds a weapon, so the walk is
/// 158 + 37 + 0 ..= 158 + 37 + 5 = 195..=200.
pub(super) const PLAYER_WALK_WEAPON_PED: usize = 195;

/// Local ped sprite for the player's first running frame with a weapon.
///
/// The engine adds 8 to the weapon offset while the ped runs, so the run is
/// 158 + 45 + 0 ..= 158 + 45 + 5 = 203..=208.
pub(super) const PLAYER_RUN_WEAPON_PED: usize = 203;

/// Local ped sprite of the player shooting while it stands still.
///
/// `Char_Anim_state::Standing_2` shows `baseId + 139` while the ped
/// attacks with a weapon: 158 + 139 = 297.
pub(super) const PLAYER_FIRE_PED: usize = 297;

/// Number of frames of the shooting pose.
pub(super) const PLAYER_FIRE_FRAMES: usize = 1;

/// Local ped sprite for the player's first standing punch frame.
///
/// `Char_Anim_state::Punching_4` shows `baseId + 115 + frame` while the
/// ped stands still, so the punch is 158 + 115 + 0 ..= 158 + 115 + 7 =
/// 273..=280.
pub(super) const PLAYER_PUNCH_PED: usize = 273;

/// Number of frames in the punch animation.
pub(super) const PLAYER_PUNCH_FRAMES: usize = 8;

/// Local ped sprite for the player's first moving punch frame.
///
/// `Char_Anim_state::Punching_4` shows `baseId + 123 + frame` while the
/// ped moves: 158 + 123 + 0 ..= 158 + 123 + 7 = 281..=288.
pub(super) const PLAYER_PUNCH_MOVE_PED: usize = 281;

/// Local ped sprite for the player's first jump frame.
///
/// `Char_Anim_state::Jumping_5` uses `baseId + 16 + frame`
/// (`Char::UpdateAnimState_546360`), so the jump animation is
/// 158 + 16 + 0 ..= 158 + 16 + 7 = 174..=181. The landing pose is
/// `baseId + 23` = 181, i.e. the last jump frame.
pub(super) const PLAYER_JUMP_PED: usize = 174;

/// Number of frames in the jump animation.
pub(super) const PLAYER_JUMP_FRAMES: usize = 8;

/// Local ped sprite for the player's first fall frame.
///
/// `Char_Anim_state::Normal_Fall_11` uses `baseId + 81 + frame`
/// (`Char::UpdateAnimState_546360`), so the fall animation is
/// 158 + 81 + 0 ..= 158 + 81 + 16 = 239..=255.
pub(super) const PLAYER_FALL_PED: usize = 239;

/// Number of frames in the fall animation.
pub(super) const PLAYER_FALL_FRAMES: usize = 17;

/// The first local ped sprite of the ped at the door of a car.
///
/// `Char_Anim_state::Entering_Car_6` shows `baseId + 24 + frame` and
/// `baseId + 28 + frame`, `Char_Anim_state::Exiting_Car_7` shows
/// `baseId + 36 - frame` and then `baseId + 24 + frame`: the art of the ped
/// at the door of a car is 158 + 24 ..= 158 + 36 = 182..=194.
///
/// A door whose offset is a whole tile to the side is a door in the middle
/// of the car: the ped climbs through it with the walking art of the ped
/// (`baseId + frame`, 158..=165, `Car::IsDoorOffsetLarge_43B540`).  The
/// whole range from the base of the ped is loaded, so that the offset of
/// the sprite is also its place in the sprite set.
pub(super) const PLAYER_CAR_DOOR_PED: usize = 158;

/// The number of sprites of the ped at the door of a car.
pub(super) const PLAYER_CAR_DOOR_FRAMES: usize = 37;

/// Local ped sprite for the player's first knockdown frame from the front.
///
/// `Char_Anim_state::Knocked_Down_Hit_Front_15` uses
/// `baseId + 65 + frame` (`Char::UpdateAnimState_546360`), so the fall is
/// 158 + 65 + 0 ..= 158 + 65 + 7 = 223..=230.
pub(super) const PLAYER_KNOCKDOWN_FRONT_PED: usize = 223;

/// Local ped sprite for the player's first knockdown frame from behind.
///
/// `Char_Anim_state::Knocked_Down_Hit_Behind_16` uses
/// `baseId + 73 + frame`, so the fall is
/// 158 + 73 + 0 ..= 158 + 73 + 7 = 231..=238.
pub(super) const PLAYER_KNOCKDOWN_BEHIND_PED: usize = 231;

/// Number of frames in a knockdown fall.
pub(super) const PLAYER_KNOCKDOWN_FRAMES: usize = 8;

/// Local ped sprite for the player's first electrocuted frame.
///
/// `Char_Anim_state::Electrocuted_17` uses `baseId + 151 + frame`
/// (`Char::UpdateAnimState_546360`), so the jolting animation is
/// 158 + 151 + 0 ..= 158 + 151 + 4 = 309..=313.
pub(super) const PLAYER_ELECTROCUTED_PED: usize = 309;

/// Number of frames in the electrocuted animation.
pub(super) const PLAYER_ELECTROCUTED_FRAMES: usize = 5;

/// Default ped remap used by the player (`player_2`), per `SCRCMD_PLAYER_PED`.
pub(super) const PLAYER_REMAP: u8 = 25;

/// Load the renderer and GMP map for the given selection.
///
/// The level's `.scr` is also read because the GMP has no ambient field: the
/// script's `SET_AMBIENT` / `SET_SHADING_LEV` commands define the per-level
/// lighting baseline. `lighting` is the manager's Noon/Dusk setting.
pub(super) fn load_map(
    game_root: &Path,
    selection: MapSelection,
    lighting: bool,
) -> Result<(MapRenderer, GmpMap, Option<PlayerStart>), String> {
    let sty_path = data_file(game_root, &format!("{}.sty", selection.style));
    let gmp_path = data_file(game_root, &format!("{}.gmp", selection.map));
    let scr_path = data_file(game_root, &format!("{}.scr", selection.map));

    let sty_data = std::fs::read(&sty_path)
        .map_err(|e| format!("failed to read {}: {e}", sty_path.display()))?;
    let gmp_data = std::fs::read(&gmp_path)
        .map_err(|e| format!("failed to read {}: {e}", gmp_path.display()))?;

    let sty = StyFile::parse(&sty_data)
        .map_err(|e| format!("failed to parse {}: {e}", sty_path.display()))?;
    let mut gmp_map =
        parse_gmp(&gmp_data).map_err(|e| format!("failed to parse {}: {e}", gmp_path.display()))?;

    // Shipped levels always have a script; fall back to the engine's common
    // values if a custom map has none.
    let scr_data = std::fs::read(&scr_path).ok();
    let scr_lighting = scr_data.as_deref().and_then(parse_scr_lighting);
    let player_start = scr_data.as_deref().and_then(parse_scr_player_start);
    // The objects the level places (`SCRCMD_OBJ_DECSET_3D`): the pickups,
    // the phones and the secret tokens.
    let script_objects: Vec<ScrObject> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.objects())
        .unwrap_or_default();
    // The parked cars the level places (`SCRCMD_PARKED_CAR_DECSET_3D`).
    let parked_cars: Vec<ScrCar> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.cars())
        .unwrap_or_default();
    // The characters the level places (`SCRCMD_CHAR_DECSET_2D`/`3D`):
    // script-created peds standing on foot from the start.
    let script_chars: Vec<crate::scr::ScrChar> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.chars())
        .unwrap_or_default();
    // The doors the level declares (`DOOR_DECLARE_D1_S1` / `D2_S2`).
    let script_doors: Vec<crate::scr::ScrDoor> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| scr.doors())
        .unwrap_or_default();
    // The lights the level declares in the declaration pass (`LIGHT_DEC` /
    // `CREATE_LIGHT2`): the engine creates them while it reads the script
    // (`ExecOpCode_5061C0`).  The runtime kinds (`LIGHT_DECSET2` /
    // `CREATE_LIGHT1`) are created by the VM's threads instead.
    let script_lights: Vec<crate::scr::ScrLight> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| {
            scr.lights()
                .into_iter()
                .filter(|light| {
                    light.kind == crate::scr::SCRCMD_LIGHT_DEC
                        || light.kind == crate::scr::SCRCMD_CREATE_LIGHT2
                })
                .collect()
        })
        .unwrap_or_default();
    // The sound objects the level places (`SOUND` / `CREATE_SOUND`): the
    // engine turns them into objects that play their sound for as long as the
    // level (`sound_obj::ProcessEffectOnlyObject_41E850`).
    let script_sounds: Vec<crate::sounds::SoundObject> = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| {
            scr.sounds()
                .into_iter()
                .map(|sound| crate::sounds::SoundObject {
                    kind: sound.kind,
                    x: sound.x,
                    y: sound.y,
                    z: sound.z,
                    instant: sound.instant,
                })
                .collect()
        })
        .unwrap_or_default();
    // The zones of the map whose info the script sets (`MAP_ZONE_SET`), the
    // gangs of the level (`SET_GANG_INFO`) with their kill reactions
    // (`SET_GANG_RESPECT`) and the wagons of the trains of the stations
    // (`SET_STATION`).
    let (zone_sets, gang_infos, gang_reactions, station_configs, string_names) = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| {
            (
                scr.zone_sets(),
                scr.gangs(),
                scr.gang_kill_reactions(),
                scr.train_stations(),
                scr.strings(),
            )
        })
        .unwrap_or_default();
    // The cranes of the level (`CRANE_TARGET_DEC` / `CRANE2TARGET_DEC`),
    // their conveyor belts (`CONVEYOR_DECSET`), the generators
    // (`GENERATOR_DECSET`), the power-ups of the cranes
    // (`DO_CRANE_POWERUP`) and the car list of the power-ups
    // (`DECLARE_CARLIST`).
    let (
        crane_decls,
        car_list,
        crane_powerups,
        crane_generators,
        conveyor_decls,
        crane_switches,
        crusher_decls,
        destructor_decls,
    ) = scr_data
        .as_deref()
        .and_then(ScrFile::parse)
        .map(|scr| {
            (
                scr.cranes(),
                scr.car_list(),
                scr.crane_powerups(),
                scr.generators(),
                scr.conveyors(),
                scr.crane_switches(),
                scr.crushers(),
                scr.destructors(),
            )
        })
        .unwrap_or_default();
    let gangs =
        crate::gangs::Gangs::of_level(&gmp_map.zones, &gang_infos, &gang_reactions, &string_names);
    // The zones of the traffic lights and of the bus stops of the map.
    let light_zones: Vec<crate::map::GmpZone> = gmp_map
        .zones
        .iter()
        .filter(|zone| zone.zone_type == crate::map::TRAFFIC_LIGHT_ZONE_TYPE)
        .cloned()
        .collect();
    let bus_stop_zones: Vec<crate::map::GmpZone> = gmp_map
        .zones
        .iter()
        .filter(|zone| zone.zone_type == crate::map::BUS_STOP_ZONE_TYPE)
        .cloned()
        .collect();
    let ambient = scr_lighting.map(|s| s.ambient).unwrap_or(0.3);
    let shading_level = scr_lighting.map(|s| s.shading_level).unwrap_or(15);

    // The zones of the map whose info the script sets (`MAP_ZONE_SET`):
    // `ScriptThread::ExecOpCode_5061C0` runs the commands while it reads the
    // script, so the densities and the ratios of the level are the ones of
    // the script, not the defaults of the map.
    for zone_set in &zone_sets {
        if let Some((_, name)) = string_names
            .iter()
            .find(|(index, _)| *index == zone_set.name)
        {
            gmp_map.set_zone_info_by_name(name, &zone_set.values);
        }
    }
    let pal_data = sty.extract_palette_data();
    let player_sprites = {
        let remap = player_start.map(|s| s.remap).unwrap_or(PLAYER_REMAP);
        sty.sprite_graphic_bases()
            .map(|bases| {
                let ped_base = bases[1] as usize;
                let frames = |first: usize, count: usize| {
                    (0..count)
                        .map(|frame| {
                            sty.parse_sprite(
                                &pal_data,
                                ped_base + first + frame,
                                SpritePalette::PedRemap(remap),
                            )
                        })
                        .collect::<Option<Vec<_>>>()
                        .unwrap_or_default()
                };
                // The engine's animations:
                //   Standing_2   baseId + 53  + frame   (4 frames)
                //   Walking_0    baseId + 143 + frame   (6 frames)
                //   Running_1    baseId + 135 + frame   (6 frames)
                //   Jumping_5    baseId + 16  + frame   (8 frames)
                //   Normal_Fall_11 baseId + 81 + frame  (17 frames)
                // with baseId = 158 for `character_1`.
                let standing = frames(PLAYER_STANDING_PED, PLAYER_STANDING_FRAMES);
                let walk = frames(PLAYER_WALK_PED, PLAYER_WALK_FRAMES);
                let run = frames(PLAYER_RUN_PED, PLAYER_RUN_FRAMES);
                let walk_weapon = frames(PLAYER_WALK_WEAPON_PED, PLAYER_WALK_FRAMES);
                let run_weapon = frames(PLAYER_RUN_WEAPON_PED, PLAYER_RUN_FRAMES);
                let fire = frames(PLAYER_FIRE_PED, PLAYER_FIRE_FRAMES);
                let punch = frames(PLAYER_PUNCH_PED, PLAYER_PUNCH_FRAMES);
                let punch_move = frames(PLAYER_PUNCH_MOVE_PED, PLAYER_PUNCH_FRAMES);
                let jump = frames(PLAYER_JUMP_PED, PLAYER_JUMP_FRAMES);
                let fall = frames(PLAYER_FALL_PED, PLAYER_FALL_FRAMES);
                let car_door = frames(PLAYER_CAR_DOOR_PED, PLAYER_CAR_DOOR_FRAMES);
                let knockdown_front = frames(PLAYER_KNOCKDOWN_FRONT_PED, PLAYER_KNOCKDOWN_FRAMES);
                let knockdown_behind = frames(PLAYER_KNOCKDOWN_BEHIND_PED, PLAYER_KNOCKDOWN_FRAMES);
                // The bodies of the dead player, one per `Corpse` of
                // `src/renderer/peds.rs`, in the order of its
                // discriminants: the local sprite `baseId + offset` of
                // `Lying_Pose_14` (80), `Lying_Pose_19` (156),
                // `Lying_Pose_20` (157), `Charred_Corpse_21` (155) and
                // `Lying_Pose_13` (72).
                let corpses = [80usize, 156, 157, 155, 72]
                    .iter()
                    .map(|offset| frames(PLAYER_WALK_PED + offset, 1).into_iter().next())
                    .collect();
                let electrocuted = frames(PLAYER_ELECTROCUTED_PED, PLAYER_ELECTROCUTED_FRAMES);
                PlayerSprites {
                    standing,
                    walk,
                    run,
                    walk_weapon,
                    run_weapon,
                    fire,
                    punch,
                    punch_move,
                    jump,
                    fall,
                    car_door,
                    knockdown_front,
                    knockdown_behind,
                    corpses,
                    electrocuted,
                }
            })
            .unwrap_or_default()
    };
    let mut renderer = MapRenderer::new(sty, pal_data)
        .map_err(|e| format!("failed to create renderer for {}: {e}", selection.style))?;
    // The handling of the car models: `data/nyc.gci` (`ModelPhysics`).
    let gci_path = data_file(game_root, "nyc.gci");
    if let Ok(gci_data) = std::fs::read(&gci_path) {
        let mut physics = crate::cars::parse_gci(&gci_data)
            .map_err(|e| format!("failed to parse {}: {e}", gci_path.display()))?;
        crate::cars::convert_mass(&mut physics);
        renderer.set_model_physics(physics);
    }
    renderer.set_lighting(&gmp_map.lights, ambient, shading_level, lighting);
    // The junction graph of the road network (`RGEN` chunk of the map).
    // The engine reads it while it loads the map
    // (`Map_0x370::load_rgen_4E94A0` -> `RouteFinder::Load_RGEN_588B30`)
    // and the traffic AI plans its turns at the junctions with it.
    if let Some(graph) = crate::map::parse_route_graph(&gmp_data) {
        renderer.set_route_graph(graph);
    }
    // The map's tile animations (`ANIM` chunk): the engine registers them
    // with its `TileAnimManager` when the map is loaded.
    renderer.set_tile_animations(&gmp_map.tile_animations);
    // The map's objects (`MOBJ` chunk): the engine spawns them as physics
    // objects that sit on the ground (`SpawnMapObjects_4DFB90`).
    renderer.set_map_objects(&gmp_map.map_objects);
    renderer.set_script_objects(&script_objects, &gmp_map);
    renderer.set_script_chars(&script_chars, &gmp_map);
    renderer.set_script_doors(&script_doors);
    renderer.set_script_lights(&script_lights);
    // The cranes of the level, their conveyor belts, the generators and the
    // power-ups (`CranePool::NewCrane` and the generator declarations of
    // `ScriptThread::ExecOpCode_5061C0`).
    renderer.set_cranes(
        &crane_decls,
        car_list,
        &crane_powerups,
        &crane_generators,
        &conveyor_decls,
        &crane_switches,
        &gmp_map,
    );
    // The crushers of the level (`CRUSHER_BASIC`): they stand under the
    // first target of the crane pairs; and the destructors at the ends
    // of their conveyor belts (`DESTRUCTOR_DECSET`).
    renderer.set_crushers(&crusher_decls, &gmp_map);
    renderer.set_destructors(&destructor_decls, &gmp_map);
    renderer.set_parked_cars(&parked_cars, &gmp_map);
    renderer.set_script_sounds(&script_sounds);
    renderer.set_gangs(gangs);
    // The automatic gang arrows of the level (`place_gang_phone` for the
    // placed phones, `SetNewGangArrow` for the info phones): both the
    // objects and the gangs are in now.
    renderer.place_automatic_arrows(&gmp_map);
    // The script VM (`ScriptManager`): it runs the level script and the
    // missions from here (`set_script_manager` runs the declaration pass
    // and starts the level thread at `LEVELSTART`).  The mission scripts
    // of the level are preloaded with it (`LoadSubScripts`): the type-21
    // names of the string table, read from `data/<level>/<name>.scr`.
    if let Some(scr_data) = &scr_data {
        if let Some(scr) = ScrFile::parse(scr_data) {
            let mut vm = crate::script::ScriptManager::from_scr(&scr);
            for entry in scr
                .string_entries()
                .iter()
                .filter(|entry| entry.kind == crate::scr::STRING_KIND_MISSION)
            {
                let file_name = entry.name.replace(".mis", ".scr");
                let path = data_file(game_root, &format!("{}/{}", selection.map, file_name));
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Some(mission) = crate::scr::MissionScript::parse(&bytes) {
                        vm.add_mission(&entry.name, mission);
                    }
                }
            }
            renderer.set_player_var_index(
                scr.player_start()
                    .map(|start| start.index)
                    .unwrap_or(usize::MAX),
            );
            // The map's zones for the VM's zone checks
            // (`IS_CHAR_IN_GANG`, `IS_CHAR_IN_ZONE`): synced once, they
            // are static map data.
            vm.set_map_zones(
                gmp_map
                    .zones
                    .iter()
                    .enumerate()
                    .map(|(i, zone)| {
                        let info = gmp_map
                            .zone_info_indices
                            .get(i)
                            .and_then(|&idx| gmp_map.zone_infos.get(idx as usize));
                        crate::script::VMZone {
                            zone_type: zone.zone_type,
                            x: zone.x as i32,
                            y: zone.y as i32,
                            w: zone.w as i32,
                            h: zone.h as i32,
                            name: zone.name.clone(),
                            car_density: info.map_or(500, |i| i.car_density),
                            good_car_ratio: info.map_or(300, |i| i.good_car_ratio),
                            bad_car_ratio: info.map_or(300, |i| i.bad_car_ratio),
                            police_car_ratio: info.map_or(100, |i| i.police_car_ratio),
                            gang_car_ratio: info.map_or(0, |i| i.gang_car_ratio),
                            ped_density: info.map_or(500, |i| i.ped_density),
                            mugger_ratio: info.map_or(50, |i| i.mugger_ratio),
                            car_thief_ratio: info.map_or(40, |i| i.car_thief_ratio),
                        }
                    })
                    .collect(),
            );
            renderer.set_script_manager(vm);
        }
    }
    // The traffic lights of the level: the crossroads of the map
    // (`TrafficLights::CreateFromMapZones_5C2A80`).
    renderer.set_traffic_lights(&light_zones, &gmp_map);
    // The bus stops of the level and the bus that serves them
    // (`PublicTransport::SetupTrainAndBusStops_576890`).
    renderer.set_bus_stops(&bus_stop_zones, &gmp_map);
    // The train stations of the level, with the wagons the script gives
    // them (`PublicTransport::SetupTrainAndBusStops_5794B0` and
    // `InitTrainStations_579440`), and the trains at their stops
    // (`PublicTransport::SpawnTrainsFromStations_578860`).
    renderer.set_train_stations(&gmp_map.zones, &station_configs, &string_names);
    renderer.spawn_trains(&gmp_map);

    // Spawn the player at the scripted `PLAYER_PED` position (not the map
    // centre). `PLAYER_PED` is the authority for both position and facing.
    // Custom maps without a script fall back to the middle of the map.
    let (x, y, z, angle) = match player_start {
        Some(start) => {
            let [x, y, z] = start.position(&gmp_map);
            (x, y, z, start.rotation)
        }
        None => (
            128.0,
            128.0,
            gmp_map.ground_z(128.0, 128.0).unwrap_or(2.0),
            0.0,
        ),
    };
    renderer.set_player(x, y, z, angle, player_sprites, Some(&gmp_map));

    Ok((renderer, gmp_map, player_start))
}

/// Strip the mission markup from a recorded brief line, the way the HUD
/// interprets it live (`strip_mission_codes` + `parse_brief_runs` in
/// `renderer/hud.rs`): a leading gang speaker code (0x216B-0x217A,
/// 0x6800) or `D` mission-type code goes, and every `#` highlight toggle
/// is dropped (the highlighted text itself stays).
fn clean_recorded_brief(text: &str) -> String {
    text.lines()
        .map(|line| {
            let without_code = match line.chars().next() {
                Some(c) if (0x216B..=0x217A).contains(&(c as u32)) || c as u32 == 0x6800 => {
                    line.strip_prefix(c).unwrap_or(line)
                }
                _ => line,
            };
            let without_d = without_code.strip_prefix('D').unwrap_or(without_code);
            without_d.chars().filter(|&c| c != '#').collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

impl GameApp {
    /// The cheat codes that the letters the player typed completed.
    ///
    /// The letters are matched against the codes in order; a code that
    /// completes gives its effect to the player and to the world and is
    /// played the sound of the front end, the way the original game does.
    /// The cheats are entered while the game is running, so the sound is
    /// played here and not in the menus.
    pub(super) fn apply_typed_cheats(&mut self, chars: &[char]) -> Vec<Cheat> {
        let mut fired = Vec::new();
        for ch in chars {
            let Some(cheat) = self.cheat_buffer.push(*ch) else {
                continue;
            };
            fired.push(cheat);
            // The original game says that a cheat code was recognised.
            self.play_sfx_id(SfxId::Cheat);
            if let Some(renderer) = self.map_renderer.as_mut() {
                if let Some(player) = renderer.player_mut() {
                    self.cheats.apply(cheat, player);
                }
                // The dummy peds that come after get the look of the cheat
                // code; the ones that are already on the screen keep theirs.
                renderer.set_dummy_look(self.cheats.dummy_look());
            }
        }
        fired
    }

    /// Start a normal area (0..=2).  Resets the run stats, drops any map that
    /// was loaded before, and lets show_playing load the selected map.
    pub(super) fn start_area(&mut self, area: usize) {
        self.area_cursor = area.min(2);
        self.current_play = PlayMode::Area(self.area_cursor);
        self.current_map = MapSelection::area(self.area_cursor);
        self.begin_run();
        self.game_active = true;
        self.menu_stack.clear();
        self.screen = Screen::Playing;
    }

    /// Start a bonus stage (0..=8, letters A..=I).
    pub(super) fn start_bonus(&mut self, stage: usize) {
        self.bonus_cursor = stage.min(8);
        self.current_play = PlayMode::Bonus(self.bonus_cursor);
        self.current_map = MapSelection::bonus(self.bonus_cursor);
        self.begin_run();
        self.game_active = true;
        self.menu_stack.clear();
        self.screen = Screen::Playing;
    }

    /// Reset the per-run state shared by areas and bonus stages.
    pub(super) fn begin_run(&mut self) {
        self.map_renderer = None;
        self.gmp_map = None;
        // The map of the area belongs to the area that is left.
        self.area_map = None;
        self.map_load_attempted = false;
        self.player_start = None;
        // The car indices are per level, so the stations belong to the level
        // that is being left.
        self.stop_car_radio();
        self.car_radio_stations.clear();
        self.car_radio_station = 0;
        self.car_radio_display_station = None;
        self.radio_station_display_timer = 0.0;
        // The menu/credits tracks must never bleed into gameplay, and every
        // area or bonus stage runs over the same city ambience.
        self.stop_menu_music();
        self.stop_credits_music();
        self.start_ambient_music();
    }

    /// Return to the PLAY / OPTIONS / QUIT screen.
    pub(super) fn back_to_main_menu(&mut self) {
        self.play_sfx_id(SfxId::MenuBack);
        self.stop_ambient_music();
        self.stop_car_radio();
        self.radio_station_display_timer = 0.0;
        self.car_radio_display_station = None;
        self.game_active = false;
        self.menu_stack.clear();
        self.screen = Screen::Title;
        self.title_selected = 0;
        self.menu_selected = 0;
    }

    /// Whether a saved game exists that "RESUME SAVED STATUS" could load.
    /// Saving is not implemented yet, so there is never a saved status.
    pub(super) fn has_saved_status(&self) -> bool {
        false
    }

    /// Whether the player may save: not on a mission and not in a kill
    /// frenzy.  The engine refuses the save while a job runs
    /// (`Handle_DO_SAVE_GAME`, `ScriptThread.cpp:5060`: the `svmiss`
    /// brief, no save); the pause menu greys the entry out while one
    /// does, and while a frenzy does - a frenzy is a job of its own.
    pub(super) fn can_save_game(&self) -> bool {
        !self
            .map_renderer
            .as_ref()
            .is_some_and(|renderer| renderer.is_on_mission() || renderer.is_kill_frenzy_active())
    }

    /// Write the current player progress into a save slot.
    pub(super) fn write_save_slot(&mut self, slot: usize) {
        // The engine refuses the save while a job runs
        // (`Handle_DO_SAVE_GAME`: the `svmiss` brief, no save); the menu
        // entry is greyed out while one does (`can_save_game`).
        if !self.can_save_game() {
            if let Some(renderer) = self.map_renderer.as_mut() {
                if renderer.is_on_mission() {
                    renderer.queue_brief("svmiss");
                }
            }
            self.status = "Cannot save while on a job".to_string();
            return;
        }
        let (script_counters, dead_phones) = self
            .map_renderer
            .as_ref()
            .map(|renderer| renderer.script_save_state())
            .unwrap_or_default();
        // The job progress of the save: the passed missions and the kill
        // frenzies of the stats screen, and the GTA2 tokens collected.
        let (passed_flags, kill_frenzies_passed) = self
            .map_renderer
            .as_ref()
            .map(|renderer| renderer.passed_state())
            .unwrap_or_default();
        let (secret_tokens_collected, collected_tokens) = self
            .map_renderer
            .as_ref()
            .map(|renderer| renderer.secret_token_state())
            .unwrap_or_default();
        // The mission of the slot: the title of the last mission the player
        // launched - the text of its first DISPLAY_MESSAGE, the centred
        // title the mission shows as it launches (the "TUTORIAL!" of
        // `wil_tra`).  A title that does not fit is cut with an ellipsis;
        // the raw mission name is the fallback when the mission has no
        // message yet.
        let mission = self
            .map_renderer
            .as_ref()
            .and_then(|renderer| renderer.last_mission_title_gxt())
            .and_then(|id| self.gxt.get(&id.to_string()))
            .map(|text| truncate_mission_title(text))
            .or_else(|| {
                self.map_renderer
                    .as_ref()
                    .and_then(|renderer| renderer.last_mission_name())
            });
        let (health, armour, score, clock, weapons, current_weapon) =
            if let Some(renderer) = self.map_renderer.as_ref() {
                let clock = renderer.clock;
                if let Some(player) = renderer.player() {
                    let (weapons, current_weapon) = capture_weapons(&player.weapons);
                    (
                        player.health,
                        player.armour,
                        player.score,
                        clock,
                        weapons,
                        current_weapon,
                    )
                } else {
                    (100, 0, 0, clock, Vec::new(), -1)
                }
            } else {
                (100, 0, 0, 0.0, Vec::new(), -1)
            };

        let save = save::SaveGame {
            format: save::SAVE_FORMAT,
            game_version: env!("CARGO_PKG_VERSION").to_string(),
            saved_at_unix: save::now_unix(),
            saved_at: save::now_display(),
            play: saved_play_mode(self.current_play),
            mission,
            health,
            armour,
            score,
            clock,
            weapons,
            current_weapon,
            script_counters,
            dead_phones,
            passed_flags,
            kill_frenzies_passed,
            secret_tokens_collected,
            collected_tokens,
        };

        if let Err(e) = save::write_slot(&self.save_root, slot, &save) {
            eprintln!("gta2: could not save slot {}: {e}", slot + 1);
            self.status = format!("Could not save: {e}");
        }
    }

    /// Start the area/bonus stage stored in a save slot and queue the player
    /// state to be restored once the map has loaded.
    pub(super) fn load_save_slot(&mut self, slot: usize) {
        match save::read_slot(&self.save_root, slot) {
            Ok(Some(save)) => {
                self.pending_load = Some(save.clone());
                match save.play {
                    save::SavedPlayMode::Area(area) => self.start_area(area),
                    save::SavedPlayMode::Bonus(stage) => self.start_bonus(stage),
                }
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("gta2: could not load slot {}: {e}", slot + 1);
                self.status = format!("Could not load: {e}");
            }
        }
    }

    pub(super) fn delete_save_slot(&mut self, slot: usize) {
        if let Err(e) = save::delete_slot(&self.save_root, slot) {
            eprintln!("gta2: could not delete slot {}: {e}", slot + 1);
            self.status = format!("Could not delete: {e}");
        }
    }

    /// Record a brief for the Briefs screen (`Screen::Briefs`) under a
    /// heading - the mission the brief belongs to, or the area's name for
    /// the briefs of the level script itself.  A line that is recorded
    /// already is not recorded again, so a repeated brief does not fill the
    /// list with the same text.  The recorded text is the readable text:
    /// the mission markup the HUD interprets live (the leading gang/`D`
    /// codes and the `#` highlight toggles) is stripped, so the Briefs
    /// screen does not show the signs themselves.
    pub(super) fn record_brief(&mut self, heading: &str, text: &str) {
        let text = clean_recorded_brief(text);
        match self
            .briefs
            .iter_mut()
            .find(|brief| brief.mission == heading)
        {
            Some(brief) => {
                if !brief.lines.iter().any(|line| line == &text) {
                    brief.lines.push(text);
                }
            }
            None => self.briefs.push(Brief {
                mission: heading.to_string(),
                lines: vec![text],
            }),
        }
    }

    /// Draw the in-game (playing) screen.
    pub(super) fn show_playing(&mut self, ui: &mut egui::Ui) {
        let selection = self.current_map;

        // Load the map and renderer for the selected area/bonus stage on first
        // entry. `map_load_attempted` keeps a missing/broken map from being
        // re-read on every frame; starting a game resets it.
        if !self.map_load_attempted {
            self.map_load_attempted = true;
            match load_map(
                &self.game_root,
                self.current_map,
                self.settings.lighting_mode.dusk_at(0.0),
            ) {
                Ok((mut renderer, gmp_map, player_start)) => {
                    // The names of the cars: the GXT text of the game (the
                    // key `car<N>` of every model, `Car::GetCarStr`).  The
                    // HUD shows the name when the player gets into a car
                    // (`Hud::ShowCarName`).
                    renderer.set_car_names(self.gxt.car_names());
                    // The minimap's map of the level, from its blocks and
                    // the style's lid tiles (`PortMinimap::Reset`).
                    renderer.set_minimap_map(&gmp_map);
                    // The map of the area, drawn in the pause menu.  It is
                    // built from the ground of the map file and the tile
                    // graphics of the style file of the city.
                    self.area_map = Some(AreaMap::build(
                        &gmp_map,
                        &renderer.tiles,
                        &renderer.sty_file.tile_groups,
                        self.map_style,
                    ));
                    self.map_renderer = Some(renderer);
                    self.gmp_map = Some(gmp_map);
                    self.player_start = player_start;
                    // Set initial brightness from settings.
                    if let Some(renderer) = self.map_renderer.as_mut() {
                        renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;
                        // The field-of-view cap from the Display Setup setting.
                        renderer.set_field_of_view(self.settings.field_of_view as f32 / 10.0);
                        // The cheat codes stay on when the player goes to
                        // another area.
                        renderer.set_dummy_look(self.cheats.dummy_look());
                        // The power-ups of the cheat codes stay on as well:
                        // the player entity is built again for the new area.
                        if let Some(player) = renderer.player_mut() {
                            self.cheats.apply_to_player(player);
                        }
                        // Upload the texture of every sprite the map was
                        // loaded with - the tile atlas, the map and script
                        // objects, the parked cars, the player and the ped
                        // sprite sets - once, before the first frame is
                        // drawn.  Without this the render loop uploads a
                        // texture in the middle of a frame whenever a new
                        // object comes into view, which is the stutter and
                        // the texture pop-in.
                        let ctx = ui.ctx();
                        renderer.prepare_textures(&ctx);
                    }
                }
                Err(e) => eprintln!("{e}"),
            }
        }

        // A loaded save restores progress once the map and the player
        // entity exist.  Position and car state are deliberately not
        // restored: the player respawns at the level start on foot.
        if self.pending_load.is_some() && self.map_renderer.is_some() {
            if let Some(save) = self.pending_load.take() {
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.clock = save.clock.clamp(0.0, 1439.0);
                    if let Some(player) = renderer.player_mut() {
                        player.health = save.health.clamp(1, 100);
                        player.armour = save.armour.min(100);
                        player.score = save.score;
                        player.weapons = restore_weapons(&save);
                        player.set_in_car(false, None);
                    }
                    // The saved script counters read back and the dead
                    // phones morph dead (`LoadScriptCounters` +
                    // `RestoreAnsweredPhones`).
                    renderer.restore_script_state(&save.script_counters, &save.dead_phones);
                    // The job progress of the save reads back: the missions
                    // and kill frenzies passed (the stats screen) and the
                    // GTA2 tokens - the collected ones do not respawn
                    // (`restore_secret_tokens`).
                    renderer.restore_passed_state(&save.passed_flags, save.kill_frenzies_passed);
                    renderer.restore_secret_tokens(
                        save.secret_tokens_collected,
                        &save.collected_tokens,
                    );
                }
            }
        }

        // Movement uses the Manager-configured controls; the camera follows
        // the player. Zoom/height remain on -/= and PageUp/PageDown.
        //
        // The mouse steers the sprite: the ped turns towards the pointer on
        // the ground, like in a third person game.  The turn keys are used
        // when the pointer is outside the window.
        let aim = self
            .map_renderer
            .as_ref()
            .and_then(|renderer| mouse_aim(ui, renderer));
        let player_input = PlayerInput {
            forward: dik_down(ui, self.settings.move_forward_dik),
            backward: dik_down(ui, self.settings.move_backward_dik),
            strafe_left: dik_down(ui, self.settings.turn_left_dik),
            strafe_right: dik_down(ui, self.settings.turn_right_dik),
            // The engine reacts to the rising edge of the jump bit
            // (`Player::field_8A_hand_brake_or_jump_changed`), so only the
            // key-down frame counts.
            attack: dik_down(ui, self.settings.attack_dik)
                || ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)),
            jump: dik_pressed(ui, self.settings.jump_dik),
            // The same key is the handbrake of the car, and the handbrake
            // counts while it is held (`Player::DoCarControlInputs_566C30`).
            hand_brake: dik_down(ui, self.settings.jump_dik),
            // The weapon buttons cycle through the weapons the player has
            // ammo for (`Player::SelectNextOrPrevWeapon_5649D0`).
            next_weapon: dik_pressed(ui, self.settings.next_weapon_dik),
            prev_weapon: dik_pressed(ui, self.settings.prev_weapon_dik),
            // The special key (the tab key of the original game): the horn of
            // the car, the switch of the emergency lights of the emergency
            // vehicles and the burp and the fart of the ped
            // (`Player::SetInputs_5666F0`, reG2 `Source/Player.cpp:1349`).
            special: dik_down(ui, self.settings.special_dik),
            aim,
        };
        // Footsteps: the player's steps make a sound on the floor they are
        // on.  The sound comes from the bank of the city, the variant is
        // one of the four sounds of a step.
        let mut footsteps = Vec::new();
        // The sounds of weapons and attacks: which weapon was fired, a
        // punch that hit.
        let mut weapon_sounds = Vec::new();
        // The sounds of the car shops: the bank samples 62..67.
        let mut shop_sounds: Vec<u8> = Vec::new();
        // The sound of the engine of the car of the player: it is a loop
        // that plays while the engine of the car runs.
        let mut engine_sound = None;
        // The horn of the car of the player: it is a loop that plays while
        // the driver holds the special key.
        let mut horn_sound = None;
        // The siren of the emergency vehicle of the player: it is a loop that
        // plays while the emergency lights of the car are on.
        let mut siren_sound = None;
        // The tyres of the car of the player that slip: it is a loop that
        // plays while the tyres slip.
        let mut skid_sound = None;
        // The truck of the player that corners: it is a loop that plays
        // while the truck slides.
        let mut truck_cornering_sound = None;
        // The noise of the cars of the traffic: every car that drives by
        // itself has its own loop.
        let mut ai_car_sounds = Vec::new();
        // The loops of the trains and their one-shot sounds (the horn and
        // the voice of the announcer).
        let mut train_sounds = Vec::new();
        let mut train_one_shots = Vec::new();
        // The tracks of the tank of the player: it is a loop that plays
        // while the tank drives.
        let mut tank_tracks_sound = None;
        // The tracks of the tanks of the traffic: every tank that drives by
        // itself has its own loop.
        let mut tank_sounds = Vec::new();
        // The sound of the damage of the car of the player: it is a loop
        // that plays while the engine of the car rattles.
        let mut damage_sound = None;
        // The sound of the alarm of the car of the player: it is a loop that
        // plays while the lights of the car flash.
        let mut alarm_sound = None;
        // The sounds of the damage and of the alarm of the other cars: every
        // car has its own loop.
        let mut car_damage_sounds = Vec::new();
        let mut car_alarm_sounds = Vec::new();
        // The sounds of the cars that burn: every car that burns has its own
        // loop, and the sound goes on while the car burns.
        let mut car_burning_sounds = Vec::new();
        // The places where a character was electrocuted.
        let mut electrocutions = Vec::new();
        // The voices of the peds and the announcer line of this tick.
        let mut ped_voices = Vec::new();
        let mut vocal: Option<&'static str> = None;
        // The vocal of a pickup the player collected this tick.
        let mut pickup_vocal: Option<&'static str> = None;
        // The GXT key of the name of that pickup, for the top centre.
        let mut pickup_text_key: Option<String> = None;
        // A GTA2 token was collected this tick: its jingle plays.
        let mut token_sound = false;
        // The mission message of this tick (the title etc.), resolved from
        // its GXT key below.
        let mut message_text: Option<String> = None;
        // The brief of this tick (a shop purchase and its kin), with its
        // cost parameter, for the bottom of the screen.
        let mut brief_text: Option<(String, i32, Option<String>)> = None;
        // The sounds of the sound objects of the level script: every object
        // has its own loop.
        let mut script_sounds = Vec::new();
        // The sounds of the objects of the script that play now and then.
        let mut script_sound_events = Vec::new();
        // The sounds of the doors, of the starter motors and of the air
        // brakes of the cars: they are short sounds.
        let mut door_sounds = Vec::new();
        let mut starter_sounds = Vec::new();
        let mut air_brake_sounds = Vec::new();
        // The sounds of the crashes of the cars and of the splash of the
        // player: they are short sounds.
        let mut crash_sound = None;
        // The ring of a ringing phone within earshot.
        let mut phone_ring: Option<u8> = None;
        let mut splash = false;
        let dt = self.frame_dt;
        // Set when the player enters or leaves a car this frame.  The radio
        // is started or stopped below, once the renderer borrow is released.
        //
        // The ped does not sit in the car right away: it climbs into the car
        // and out of it (`Char_Anim_state::Entering_Car_6` and
        // `Char_Anim_state::Exiting_Car_7`), so the radio follows the state
        // of the ped and not the key press.
        let mut entered_car = false;
        let mut left_car = false;
        let lighting_mode = self.settings.lighting_mode;
        if let Some(gmp_map) = &self.gmp_map {
            if let Some(renderer) = self.map_renderer.as_mut() {
                renderer.handle_input(ui);

                // The clock of the day: one real second is one in-game minute,
                // so a full day takes 24 minutes.  The clock ticks regardless
                // of whether the player is on foot or in a car.
                renderer.tick_clock(dt);
                // Time-based lighting follows the clock; the fixed modes are
                // constant.  The renderer reads this flag every frame, so the
                // pass can switch between Noon and Dusk mid-level.
                renderer.lighting = lighting_mode.dusk_at(renderer.clock);
                // Apply brightness: gamma 10 (default) = 1.0, range 0..=30 maps
                // to brightness 0.5..1.5 (practical adjustment range).
                renderer.brightness = 0.5 + (self.settings.gamma as f32 / 30.0) * 0.5;

                // Car entry/exit: press Enter near a parked car to enter it;
                // press again to exit.
                let was_in_car = renderer.player().is_some_and(|p| p.in_car());
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    renderer.toggle_car(gmp_map);
                }

                // The world keeps running while the player sits in the car:
                // the pedestrians walk, the bullets fly and the tile
                // animations play.  Only the walking controls are switched
                // off - the attack button fires the selected car weapon
                // (`Player::HandleControls_5668D0` sets `attacking` in a
                // car as well, `Ped::ManageWeapon_46F390` fires the car
                // weapon with it) and the weapon buttons cycle the car
                // weapons (`SelectNextOrPrevWeapon_5649D0`).
                let in_car = renderer.player().is_some_and(|p| p.in_car());
                if in_car {
                    // The keys of the player drive the car: the up key is
                    // the accelerator, the down key the brake (and the
                    // reverse gear while the car stands still), the left
                    // and right keys the steering and the space key the
                    // handbrake (`Car::HandleUserInput_4418D0`).
                    renderer.set_car_input(crate::cars::CarInput {
                        forward_gas: player_input.forward,
                        foot_brake: player_input.backward,
                        left: player_input.strafe_left,
                        right: player_input.strafe_right,
                        hand_brake: player_input.hand_brake,
                        // The special key is the horn of the car and the
                        // switch of the emergency lights of the emergency
                        // vehicles (`Car::HandleSpecialInput_441800`).
                        special: player_input.special,
                    });
                    // The attack and the weapon buttons still belong to the
                    // player: through `update_player` they set `attacking`
                    // and cycle the car weapons (`update_world` alone would
                    // leave both dead, and the attack button dead with
                    // them).  The walking keys are zeroed, so the ped
                    // update of `update_player` moves nothing: the car is
                    // driven by the car input above.
                    renderer.update_player(
                        crate::renderer::PlayerInput {
                            attack: player_input.attack,
                            next_weapon: player_input.next_weapon,
                            prev_weapon: player_input.prev_weapon,
                            ..Default::default()
                        },
                        gmp_map,
                        dt,
                    );
                } else {
                    renderer.update_player(player_input, gmp_map, dt);
                }
                // The ped climbs into the car and out of it: the radio of
                // the car belongs to the ped while it sits in the car.  The
                // state is read after the world tick: the ped sits in the
                // car at the end of the animation of getting in.
                let in_car_now = renderer.player().is_some_and(|p| p.in_car());
                entered_car = in_car_now && !was_in_car;
                left_car = !in_car_now && was_in_car;
                footsteps = renderer.take_footsteps();
                weapon_sounds = renderer.take_weapon_sounds();
                shop_sounds = renderer.take_shop_sounds();
                engine_sound = renderer.engine_sound();
                horn_sound = renderer.horn_sound();
                siren_sound = renderer.siren_sound();
                skid_sound = renderer.skid_sound();
                truck_cornering_sound = renderer.truck_cornering_sound();
                ai_car_sounds = renderer.ai_car_sounds().to_vec();
                tank_sounds = renderer.tank_sounds().to_vec();
                tank_tracks_sound = renderer.tank_tracks_sound();
                damage_sound = renderer.damage_sound();
                alarm_sound = renderer.alarm_sound();
                car_damage_sounds = renderer.car_damage_sounds().to_vec();
                car_alarm_sounds = renderer.car_alarm_sounds().to_vec();
                car_burning_sounds = renderer.car_burning_sounds().to_vec();
                script_sounds = renderer.script_sounds().to_vec();
                script_sound_events = renderer.take_script_sound_events();
                door_sounds = renderer.take_door_sounds();
                train_sounds = renderer.train_sounds().to_vec();
                train_one_shots = renderer.take_train_one_shots();
                starter_sounds = renderer.take_starter_sounds();
                air_brake_sounds = renderer.take_air_brake_sounds();
                crash_sound = renderer.take_crash_sound();
                phone_ring = renderer.take_phone_ring();
                splash = renderer.take_splash();
                // The places where a character was electrocuted on the
                // railway tracks of the level.
                electrocutions = renderer.take_electrocutions();
                ped_voices = renderer.take_ped_voices();
                vocal = renderer.take_pending_vocal();
                pickup_vocal = renderer.take_pickup_vocal();
                pickup_text_key = renderer.take_pickup_text_key();
                token_sound = renderer.take_token_sound();
                message_text = renderer.take_message_text();
                brief_text = renderer.take_brief_text();
            }
        }

        // The cars that the traffic took off the road shift the indices of
        // the cars behind them, so the radio stations have to follow.
        let removed_cars = self
            .map_renderer
            .as_mut()
            .map(|renderer| renderer.take_removed_car_indices())
            .unwrap_or_default();
        for index in removed_cars {
            self.move_car_radio_stations(index);
            // The noise of the cars of the traffic follows the cars: a car
            // that is taken off the road shifts the indices of the cars
            // behind it.
            self.move_ai_car_voices(index);
        }

        // The car radio takes over from the city ambience while the player
        // is driving, and the ambience comes back when they get out.
        self.on_car_state_change(entered_car, left_car);

        // The engine of the car of the player: the sound is a loop that
        // plays while the engine runs.
        self.update_engine_sound(engine_sound);

        // The horn of the car of the player: the sound is a loop that plays
        // while the driver holds the special key.
        self.update_horn_sound(horn_sound);

        // The siren of the emergency vehicle of the player: the sound is a
        // loop that plays while the emergency lights of the car are on.
        self.update_siren_sound(siren_sound);

        // The tyres of the car of the player that slip: the sound is a loop
        // that plays while the tyres slip.
        self.update_skid_sound(skid_sound);

        // The truck of the player that corners: the sound is a loop that
        // plays while the truck slides.
        self.update_truck_cornering_sound(truck_cornering_sound);

        // The noise of the cars of the traffic: every car that drives by
        // itself has its own loop.
        self.update_ai_car_sounds(&ai_car_sounds);

        // The loops of the trains: the engine and the rolling friction
        // of every train that drives.
        self.update_train_sounds(&train_sounds);

        // The horn of a cab and the voice of the announcer: one-shot
        // sounds, already faded by their distance to the player.
        for sound in &train_one_shots {
            let entry = match sound.entry {
                crate::renderer::transport::TRAIN_HORN_ENTRY => WorldSfx::TrainHorn,
                crate::renderer::transport::TRAIN_ARRIVING_ENTRY => WorldSfx::TrainArriving,
                crate::renderer::transport::TRAIN_DEPARTING_ENTRY => WorldSfx::TrainDeparting,
                _ => continue,
            };
            self.play_world_sfx_volume(entry, sound.volume);
        }

        // The tracks of the tank of the player: the sound is a loop that
        // plays while the tank drives.
        self.update_tank_tracks_sound(tank_tracks_sound);

        // The tracks of the tanks of the traffic: every tank that drives by
        // itself has its own loop.
        self.update_tank_sounds(&tank_sounds);

        // The engine of the car of the player rattles when the car takes
        // damage (`sound_obj::HandleCarDamageSound_4174B0`).
        self.update_damage_sound(damage_sound);

        // The alarm of the car of the player rings while the lights of the
        // car flash (`sound_obj::HandleCarAlarmSound_417680`).
        self.update_alarm_sound(alarm_sound);

        // The engine and the alarm of the other cars of the world.
        self.update_car_damage_sounds(&car_damage_sounds);
        self.update_car_alarm_sounds(&car_alarm_sounds);

        // The sound of the cars that burn: the fire of a car lives as long as
        // the car, so the sound goes on while the car burns (`Car::
        // SpawnDamageFireEffect_43B870`).
        self.update_car_burning_sounds(&car_burning_sounds);

        // The sound objects of the level script: their sound plays for as
        // long as the level (`sound_obj::ProcessEffectOnlyObject_41E850`).
        self.update_script_sounds(&script_sounds);
        self.play_script_sound_events(&script_sound_events);

        // The doors of the cars make their sound when they open and when
        // they close (`sound_obj::HandleCarDoorSounds_4182E0`).
        for sound in door_sounds {
            let entry = match sound.entry {
                25 => WorldSfx::CarDoorOpen,
                26 => WorldSfx::CarDoorClose,
                27 => WorldSfx::TruckDoorOpen,
                28 => WorldSfx::TruckDoorClose,
                29 => WorldSfx::AirBrakes,
                _ => WorldSfx::SlidingDoor,
            };
            self.play_world_sfx_volume(entry, sound.volume);
        }

        // The starter motor of a car sounds while its engine starts
        // (`sound_obj::HandleCarEngineStartSound_418610`).
        for sound in starter_sounds {
            self.play_world_sfx_volume(WorldSfx::StarterMotor(sound.entry), sound.volume);
        }

        // The air brakes of a heavy truck or a bus hiss when the vehicle
        // stops (`sound_obj::HandleHeavyVehicleStopSound_417E30`).
        for sound in air_brake_sounds {
            self.play_world_sfx_volume(WorldSfx::AirBrakes, sound.volume);
        }

        // A character that was electrocuted on the railway tracks makes the
        // sound of the electrocution (`sound_obj::HandlePedVoiceEvent`: the
        // sound 58 `SFX_ELECTROCUTED`, the volume 40, heard up to thirty-five
        // tiles).
        for electrocution in electrocutions {
            self.play_world_sfx_volume(WorldSfx::Electrocuted, electrocution.volume);
        }

        // The voices of the peds (`sound_obj::HandlePedVoiceEvent`):
        // samples of the bank of the city with the loudness the
        // renderer resolved from the distance to the player.
        for voice in ped_voices {
            self.play_city_entry(voice.entry, voice.volume);
        }
        // The announcer (`root_sound::PlayVoice`): one streamed vocal
        // of the game ("BUSTED!", "WASTED!").
        if let Some(name) = vocal {
            self.play_vocal(name);
        }
        // The vocal of the pickup the player collected
        // (`sound_obj::PlayPickupVoice`): "PISTOL!", "ARMOUR!", ...
        if let Some(name) = pickup_vocal {
            self.play_vocal(name);
        }
        // The jingle of a GTA2 token collected
        // (`sound_obj::SelectObjectImpactSound`, `sound_obj.cpp:1106-1110`:
        // the sample 34, a 2D sound heard at any distance).
        if token_sound {
            self.play_world_sfx(WorldSfx::SecretToken);
        }
        // The name of that pickup at the top centre of the screen
        // (`Hud_PickupText::ShowPickupText`): the renderer queued its
        // GXT key (`c00` for the pistol, `c31` for the armour, ...).
        if let Some(key) = &pickup_text_key {
            if let Some(text) = self.gxt.get(key) {
                let text = text.to_string();
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.show_pickup_text(&text);
                }
            }
        }
        // The mission message of the tick (`Hud_Message::ShowMessage`):
        // its GXT text, upper-cased and centred on the big font
        // (`LayoutMessage` + `DrawMessage`) — the "TUTORIAL!" title of the
        // training mission and its kin.
        if let Some(key) = &message_text {
            if let Some(text) = self.gxt.get(key) {
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.show_message_text(text);
                }
            }
        }

        // The brief of the tick (`Hud_Brief::SetHudBriefWithCost`): its
        // GXT text with the cost in its `%d`, shown at the bottom of the
        // screen (`Hud_Brief::DrawBrief`).
        if let Some((key, cost, origin)) = &brief_text {
            if let Some(text) = self.gxt.get(key) {
                let text = if *cost >= 0 {
                    text.replace("%d", &cost.to_string())
                } else {
                    text.to_string()
                };
                if let Some(renderer) = self.map_renderer.as_mut() {
                    renderer.show_brief_text(&text);
                }
                // The briefs of the scripts are kept on the Briefs screen,
                // under the heading of their mission (the area's name for
                // the briefs of the level script itself); the car shop
                // answers (`None`) are not kept.
                if let Some(heading) = origin {
                    let heading = if heading.is_empty() {
                        self.current_map
                            .area_name()
                            .unwrap_or(self.current_map.style)
                            .to_string()
                    } else {
                        heading.strip_suffix(".mis").unwrap_or(heading).to_string()
                    };
                    self.record_brief(&heading, &text);
                }
            }
        }

        // The crash of the cars makes the sound of the collision: the sound
        // follows the strength of the crash (`sound_obj::
        // SelectCarCarCollisionSound_412D40`).
        if let Some(sound) = crash_sound {
            let entry = match sound.entry {
                37 => WorldSfx::CollisionCarCarSoft,
                38 => WorldSfx::CollisionCarCarMedium,
                _ => WorldSfx::CollisionCarCarHard,
            };
            self.play_world_sfx_volume(entry, sound.volume);
        }

        // The ringing phone within earshot (every 130 frames while it rings).
        if let Some(volume) = phone_ring {
            self.play_world_sfx_volume(WorldSfx::PhoneRing, volume);
        }

        // The player that falls into the water makes the sound of the
        // splash (`Char::DrownPed`).
        if splash {
            self.play_world_sfx(WorldSfx::Splash);
        }

        // On foot, the special key makes the player burp or fart
        // (`Player::HandleControls_5668D0`: the rising edge of the key sets
        // the voice event 20 of the ped).  The engine picks one of the two
        // sounds at random (`sound_obj::HandlePedVoiceEvent`:
        // `samp = manRandomTable[0] % 2 + 309`).
        let in_car = self.current_car_index().is_some();
        if !in_car && dik_pressed(ui, self.settings.special_dik) {
            self.play_world_sfx(if random_bit() {
                WorldSfx::Fart
            } else {
                WorldSfx::Burp
            });
        }

        for step in footsteps {
            if let Some(sound) = footstep_sound(step.surface, step.variant) {
                self.play_world_sfx(sound);
            }
        }

        // The car shops make their sounds
        // (`sound_obj::PlayCarShopEventSound_413C50`).
        for sample in shop_sounds {
            let sound = match sample {
                62 => WorldSfx::ShopMine,
                63 => WorldSfx::ShopOil,
                64 => WorldSfx::ShopMachineGun,
                65 => WorldSfx::ShopBomb,
                66 => WorldSfx::ShopPlates,
                67 => WorldSfx::ShopRespray,
                _ => continue,
            };
            self.play_world_sfx(sound);
        }

        // The weapons and attacks of the player make their sounds.
        for event in weapon_sounds {
            match event {
                WeaponSound::Fire(kind) => {
                    if let Some(sound) = weapon_sound(kind) {
                        self.play_world_sfx(sound);
                    }
                }
                WeaponSound::PunchHit => {
                    self.play_world_sfx(WorldSfx::PunchHit);
                }
                WeaponSound::Explosion => {
                    self.play_world_sfx(WorldSfx::SmallExplosion);
                }
            }
        }

        // Radio station switching.
        // Radio stations only work when inside a car.
        if in_car {
            if dik_pressed(ui, self.settings.radio_prev_dik) {
                self.cycle_car_radio(-1);
            }
            if dik_pressed(ui, self.settings.radio_next_dik) {
                self.cycle_car_radio(1);
            }
        }

        // The cheat codes are typed on the keyboard.  The letters are read
        // from the egui key and text events and matched against the codes in
        // order; a code that completes gives its effect to the player and to
        // the world.
        let typed_chars = typed_chars_this_frame(ui);
        self.apply_typed_cheats(&typed_chars);

        // Handle Escape to open the in-game pause menu.
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // The pause menu says "freeze" when it opens.  The sound file of
            // the original game for it does not exist, so the voice snippet
            // of the peds is used.
            self.play_vocal("freeze.wav");
            self.menu_stack.clear();
            self.menu_stack.push(Screen::Playing);
            self.screen = Screen::PauseMenu;
            self.menu_selected = 0;
        }

        // Render the map
        // Radio station info: shown when timer > 0 and player is in car.
        // A train is no car for the radio: it has none of its own, so no
        // station name shows while the player rides one.
        let in_car = self.current_car_index().is_some() && !self.player_in_train();
        let station_name = if in_car && self.radio_station_display_timer > 0.0 {
            let station_idx = self.car_radio_station;
            if station_idx == EMERGENCY_RADIO_CHANNEL {
                // The police and the service vehicles listen to the
                // emergency radio (`sound_obj::
                // ChooseRadioEmitterForVehicle_57E6C0`), but its name is
                // not shown: there is no station to name.
                None
            } else {
                let idx = (station_idx % RADIO_SELECTION_COUNT) as usize;
                if idx == RADIO_OFF_IDX as usize {
                    Some(RADIO_OFF_NAME)
                } else {
                    RADIO_STATIONS.get(idx).copied().map(|(_, name)| name)
                }
            }
        } else {
            None
        };

        if let Some(renderer) = self.map_renderer.as_mut() {
            if let Some(gmp_map) = &self.gmp_map {
                // The minimap's settings (DISPLAY > MINIMAP, MINIMAP
                // ONLY, MINIMAP STYLE), live like the lighting mode.
                renderer.set_minimap_settings(
                    self.settings.minimap,
                    self.settings.minimap_only,
                    self.settings.minimap_skin,
                );
                // Set up radio station display info.
                if let Some(ref name) = station_name {
                    renderer.radio_station_timer = self.radio_station_display_timer;
                    renderer.radio_station_name = Some(name.to_string());
                    // Decrement app's timer for next frame.
                    self.radio_station_display_timer =
                        (self.radio_station_display_timer - self.frame_dt).max(0.0);
                } else {
                    renderer.radio_station_timer = 0.0;
                    renderer.radio_station_name = None;
                }

                egui::CentralPanel::default().show(ui, |ui| {
                    renderer.render(ui, gmp_map);
                    renderer.draw_hud(ui);
                });
                return;
            }
        }

        // Fallback placeholder
        ui.heading(&self.label("play", "Play"));
        ui.add_space(8.0);
        ui.label(format!(
            "Map not loaded. Check data/{}.sty and data/{}.gmp.",
            selection.style, selection.map
        ));
        ui.add_space(16.0);
        if ui.button("Return to menu").clicked() {
            self.screen = Screen::Intro;
        }
    }
}
