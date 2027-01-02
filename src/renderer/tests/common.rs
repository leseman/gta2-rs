//! The helpers the test files of the renderer share.

use crate::map::TileAnimation;
use crate::renderer::combat::Bullet;
use crate::renderer::hud::MESSAGE_PRIORITY_NORMAL;
use crate::renderer::lighting::LightGrid;
use crate::renderer::mesh::{ScriptObjectSprite, ATLAS_COLS, ATLAS_HEIGHT, ATLAS_WIDTH, TILE_PX};
use crate::renderer::peds::{Ped, PedKind, PedRng, PedSpriteSet, PED_GRAPHIC_CIVILIAN};
use crate::renderer::player::{FrameAnim, PlayerFrame, GAME_TICK};
use crate::renderer::traffic::arrows::{
    BLOCK_ARROW_LEFT, BLOCK_ARROW_RIGHT, ROAD_LEFT, ROAD_RIGHT, ROAD_UP,
};
use crate::renderer::traffic::spawn::TRAFFIC_SPAWN_DISTANCE;
use crate::renderer::traffic::{CarKind, ParkedCarSprite, TrafficModels};
use crate::renderer::*;
use std::collections::{HashMap, VecDeque};

pub(super) fn point_in_triangle(
    p: egui::Pos2,
    a: egui::Pos2,
    b: egui::Pos2,
    c: egui::Pos2,
) -> bool {
    let d1 = (p.x - b.x) * (a.y - b.y) - (a.x - b.x) * (p.y - b.y);
    let d2 = (p.x - c.x) * (b.y - c.y) - (b.x - c.x) * (p.y - c.y);
    let d3 = (p.x - a.x) * (c.y - a.y) - (c.x - a.x) * (p.y - a.y);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

pub(super) fn one_block_map(block: BlockInfo) -> GmpMap {
    use crate::map::Column;
    let mut base = vec![[0u16; 256]; 256];
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    base[128][128] = 1;
    columns[128 * 256 + 128] = Some(Column {
        height: 1,
        offset: 0,
        block_ids: vec![1],
    });
    GmpMap {
        base,
        columns,
        // Block 0 is never referenced; block 1 is the one drawn.
        blocks: vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            block,
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    }
}

/// A single column with a pavement at level 1 and a roof at level 3.
///
/// The player stands on the pavement (`z = 2.0`, so `sprite_layer` is 1)
/// and must be masked by the roof's layer-3 block.
pub(super) fn tunnel_map() -> GmpMap {
    let mut base = vec![[0u16; 256]; 256];
    let mut columns: Vec<Option<crate::map::Column>> = vec![None; 256 * 256];
    base[128][128] = 1;
    columns[128 * 256 + 128] = Some(crate::map::Column {
        height: 4,
        offset: 1,
        // Level 1: pavement, level 2: air, level 3: roof.
        block_ids: vec![1, 0, 2],
    });
    let block = |tile: u16, slope_type: u8| BlockInfo {
        left: tile,
        right: tile,
        top: tile,
        bottom: tile,
        lid: tile,
        arrows: 0,
        slope_type,
    };
    GmpMap {
        base,
        columns,
        blocks: vec![
            block(0, 0),
            block(1, 0x02), // pavement
            block(2, 0x03), // field (roof)
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    }
}

pub(super) fn test_renderer() -> MapRenderer {
    crate::renderer::test_map_renderer()
}

/// A renderer with the real style file of `wil`.
///
/// The explosions need the sprites of the object 112, so the renderer of
/// the tests has no explosion without the style file.
pub(super) fn test_renderer_with_sty() -> MapRenderer {
    let mut renderer = test_renderer();
    let Ok(data) = std::fs::read(crate::test_data::data_file("wil.sty")) else {
        return renderer;
    };
    renderer.sty_file = Arc::new(crate::sty::StyFile::parse(&data).unwrap());
    renderer.pal_data = renderer.sty_file.extract_palette_data();
    // The fonts of the HUD come from the same style file.
    renderer.hud_font = StyFont::from_shared(renderer.sty_file.clone());
    renderer
}

pub(super) fn vertex_tile(mesh: &egui::Mesh, vertex: usize) -> u16 {
    let uv = mesh.vertices[vertex].uv;
    let col = (uv.x * ATLAS_WIDTH as f32).floor() as usize / TILE_PX;
    let row = (uv.y * ATLAS_HEIGHT as f32).floor() as usize / TILE_PX;
    (row * ATLAS_COLS + col) as u16
}

pub(super) fn quad_tile(mesh: &egui::Mesh, quad: usize) -> u16 {
    vertex_tile(mesh, quad * 4)
}

pub(super) fn screen_rect() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(800.0, 600.0))
}

/// The pictures of a frame, by their id.
///
/// Only the pictures the frame uploaded itself are in here; a patch is only
/// a part of a picture, so it is left out.
pub(super) fn frame_pictures(
    output: &egui::FullOutput,
) -> HashMap<egui::TextureId, std::sync::Arc<egui::ColorImage>> {
    output
        .textures_delta
        .set
        .iter()
        .filter_map(|(id, deltas)| {
            deltas
                .iter()
                .find_map(|delta| match &delta.image {
                    egui::epaint::ImageData::Color(image) if delta.pos.is_none() => {
                        Some(std::sync::Arc::clone(image))
                    }
                    _ => None,
                })
                .map(|image| (*id, image))
        })
        .collect()
}

pub(super) fn white_light(x: f32, y: f32, z: f32, radius: f32) -> MapLight {
    MapLight {
        color: [1.0, 1.0, 1.0],
        x,
        y,
        z,
        radius,
        intensity: 1.0,
        on_time: 0,
        off_time: 0,
        jitter: 0,
    }
}

/// A player with a standing frame and the eight jump frames.
pub(super) fn jumping_player_sprites() -> PlayerSprites {
    let frame = |w: u16, h: u16| StySprite {
        width: w,
        height: h,
        pixels: vec![255; w as usize * h as usize * 4],
    };
    PlayerSprites {
        standing: (0..4).map(|_| frame(18, 16)).collect(),
        walk: (0..6).map(|_| frame(22, 16)).collect(),
        run: (0..6).map(|_| frame(20, 18)).collect(),
        walk_weapon: (0..6).map(|_| frame(22, 16)).collect(),
        run_weapon: (0..6).map(|_| frame(20, 18)).collect(),
        fire: (0..1).map(|_| frame(20, 18)).collect(),
        punch: (0..8).map(|_| frame(20, 18)).collect(),
        punch_move: (0..8).map(|_| frame(20, 24)).collect(),
        jump: (0..8).map(|_| frame(20, 20)).collect(),
        fall: (0..17).map(|_| frame(14, 10)).collect(),
        car_door: (0..37).map(|_| frame(18, 16)).collect(),
        knockdown_front: (0..8).map(|_| frame(20, 20)).collect(),
        knockdown_behind: (0..8).map(|_| frame(20, 20)).collect(),
        corpses: (0..5).map(|_| Some(frame(24, 20))).collect(),
        electrocuted: (0..5).map(|_| frame(20, 20)).collect(),
    }
}

/// Run the animation of the ped at the door of a car to its end.
///
/// The ped climbs into a car and out of it in its own time
/// (`Char_Anim_state::Entering_Car_6` and `Char_Anim_state::Exiting_Car_7`),
/// so a test has to let the animation play before the ped is in the car or
/// back on the ground.
pub(super) fn run_car_transition(renderer: &mut MapRenderer, map: &GmpMap) {
    for _ in 0..60 {
        renderer.service_player_car_transition(map);
    }
}

/// A map with the zones of a gang and of a navigation zone.
///
/// The yakuza of `wil` walk in a zone of the type
/// [`crate::map::GANG_ZONE_TYPE`] that is named `yakuzagang`, and the
/// engine reads the densities and the ratios of the navigation zones.
pub(super) fn gang_map() -> GmpMap {
    let mut map = walkable_flat_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::GANG_ZONE_TYPE,
        x: 128,
        y: 128,
        w: 16,
        h: 16,
        name: "yakuzagang".to_string(),
    });
    map.zones.push(crate::map::GmpZone {
        zone_type: 1,
        x: 128,
        y: 128,
        w: 16,
        h: 16,
        name: "yakuzazone".to_string(),
    });
    map.zone_info_indices = vec![0, 0];
    // The default record with the whole share of the peds on the gang: the
    // roll of `SpawnPedestrianAt_46E380` always lands in it, so the tests of
    // the zones are not at the mercy of the random.
    let mut info = ZoneInfo::default();
    info.mugger_ratio = 0;
    info.car_thief_ratio = 0;
    info.elvis_ratio = 0;
    info.gang_char_ratio = 1000;
    info.police_ped_ratio = 0;
    map.zone_infos = vec![info];
    map
}

/// A map with a hospital: the restart zone of `wil` is at (122, 91) 8x9.
pub(super) fn hospital_map() -> GmpMap {
    let mut map = walkable_flat_map();
    map.zones.push(crate::map::GmpZone {
        zone_type: crate::map::RESTART_ZONE_TYPE,
        x: 122,
        y: 91,
        w: 8,
        h: 9,
        name: "restart1".to_string(),
    });
    map
}

/// The fonts of the style file of the city, for the tests.
pub(super) fn wil_fonts() -> StyFont {
    let data = std::fs::read(crate::test_data::data_file("wil.sty")).expect("wil.sty");
    StyFont::from_data(&data).expect("the fonts of wil.sty")
}

/// A bullet used by the wall tests.
pub(super) fn test_bullet(x: f32, y: f32) -> Bullet {
    Bullet {
        x,
        y,
        z: 2.0,
        angle: 90.0,
        speed: 0.2,
        level: 1,
        lifetime: 25,
        model: 254,
        origin_x: x,
        origin_y: y,
        sprite: StySprite {
            width: 2,
            height: 3,
            pixels: vec![255; 2 * 3 * 4],
        },
        texture: None,
        from_player: false,
    }
}

/// A gradient slope block whose faces all carry the bullet bit.
pub(super) fn slope_block(slope_type: u8) -> BlockInfo {
    BlockInfo {
        left: 0x0C00,
        right: 0x0C00,
        top: 0x0C00,
        bottom: 0x0C00,
        lid: 0,
        arrows: 0,
        slope_type,
    }
}

/// Replace the block at (x, y, level) with a new one.
pub(super) fn set_block(map: &mut GmpMap, x: i32, y: i32, level: i32, block: BlockInfo) {
    let id = map.blocks.len() as u16;
    map.blocks.push(block);
    let column = map.columns[(y * 256 + x) as usize]
        .as_mut()
        .expect("the test map has a column everywhere");
    let index = (level - column.offset as i32) as usize;
    column.block_ids[index] = id;
}

pub(super) fn single_block_map(block: BlockInfo) -> GmpMap {
    let mut columns = vec![None; 256 * 256];
    columns[128 * 256 + 128] = Some(crate::map::Column {
        height: 3,
        offset: 2,
        block_ids: vec![1],
    });
    GmpMap {
        base: vec![[0u16; 256]; 256],
        columns,
        blocks: vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            block,
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: Vec::new(),
        zone_infos: Vec::new(),
    }
}

/// A map with a street at the level 1 (its top at z = 2) and a platform at
/// the level `level` on top of it, for the fall tests.
///
/// The cells in `holes` have no platform: a ped that walks there has
/// nothing under its feet and falls down to the street.  The street is on
/// the level 1 because the level 0 is the sea of the map (the notes §28.6).
pub(super) fn platform_map(level: i32, holes: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    for y in 0..256i32 {
        for x in 0..256i32 {
            if holes.contains(&(x, y)) {
                continue;
            }
            // The street on the level 1 and the platform on the level
            // `level`, with the air in between.
            let mut block_ids = vec![1u16];
            for _ in 2..level {
                block_ids.push(0);
            }
            block_ids.push(1);
            map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
                height: (level + 1) as u8,
                offset: 1,
                block_ids,
            });
        }
    }
    map
}

/// A map with a flat, walkable pavement block (level 1, top at z = 2)
/// everywhere, for movement/collision tests.
///
/// The street is on the level 1, like in the real maps: the level 0 is the
/// floor of the map, and that is the sea (the notes, §28.6).  A ped that
/// stands on the level 0 drowns, so the test maps put the ground one level
/// higher.
pub(super) fn walkable_flat_map() -> GmpMap {
    let mut map = one_block_map(BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: 5,
        arrows: 0,
        slope_type: 0x02, // pavement
    });
    for y in 0..256 {
        for x in 0..256 {
            map.columns[y * 256 + x] = Some(crate::map::Column {
                height: 2,
                offset: 1,
                block_ids: vec![1],
            });
        }
    }
    map
}

/// A [`walkable_flat_map`] without the ambient pedestrians: the zone has
/// no pedestrian density, so `spawn_peds` leaves the map to the peds the
/// test places itself - for the tests that count the peds or need a
/// single thief of their own.
pub(super) fn walkable_flat_map_quiet() -> GmpMap {
    let mut map = walkable_flat_map();
    map.zone_infos = vec![crate::map::ZoneInfo {
        ped_density: 0,
        mugger_ratio: 0,
        car_thief_ratio: 0,
        elvis_ratio: 0,
        gang_char_ratio: 0,
        police_ped_ratio: 0,
        ..Default::default()
    }];
    map
}

/// A map with pavement in the north (y < 128) and field in the south
/// (y >= 128), both flat at the same height (a ped stands at z = 2.0), for
/// the tests of the walk back to the pavement.
///
/// The north is pavement (`is_on_pavement` is true there), the south is
/// field (false).  A ped on the field can walk on it (the escape) and
/// heads back to the nearest pavement; a fleeing ped on the pavement can
/// run onto the field to get away.  No ambient peds spawn (ped_density 0).
pub(super) fn pavement_field_map() -> GmpMap {
    use crate::map::Column;
    let flat = |slope_type: u8| BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 5,
        arrows: 0,
        slope_type,
    };
    let mut base = vec![[0u16; 256]; 256];
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            // North (y < 128): pavement (block 1); south: field (block 2).
            let id: u16 = if y < 128 { 1 } else { 2 };
            base[y as usize][x as usize] = 1; // has a column
            columns[y as usize * 256 + x as usize] = Some(Column {
                height: 2,
                offset: 1,
                block_ids: vec![id],
            });
        }
    }
    GmpMap {
        base,
        columns,
        blocks: vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            }, // block 0 = air (never referenced)
            flat(0x02), // block 1 = pavement
            flat(0x03), // block 2 = field
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: vec![crate::map::ZoneInfo {
            ped_density: 0,
            mugger_ratio: 0,
            car_thief_ratio: 0,
            elvis_ratio: 0,
            gang_char_ratio: 0,
            police_ped_ratio: 0,
            ..Default::default()
        }],
    }
}

/// A flat map with a ledge: pavement at height `upper_top` in the north
/// (y < 128), pavement at height 2 in the south - a ped walking south
/// off the edge falls `upper_top - 2` tiles.  No ambient peds spawn.
pub(super) fn ledge_map(upper_top: u8) -> GmpMap {
    use crate::map::Column;
    let flat = |slope_type: u8| BlockInfo {
        left: 0,
        right: 0,
        top: 0,
        bottom: 0,
        lid: 5,
        arrows: 0,
        slope_type,
    };
    let mut base = vec![[0u16; 256]; 256];
    let mut columns: Vec<Option<Column>> = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            base[y as usize][x as usize] = 1;
            // North stacks blocks up to `upper_top`, south one block at
            // level 1 (top at z=2).
            let blocks = if y < 128 {
                vec![1u16; (upper_top - 1) as usize]
            } else {
                vec![1u16]
            };
            let height = blocks.len() as u8 + 1;
            columns[y as usize * 256 + x as usize] = Some(Column {
                height,
                offset: 1,
                block_ids: blocks,
            });
        }
    }
    GmpMap {
        base,
        columns,
        blocks: vec![
            BlockInfo {
                left: 0,
                right: 0,
                top: 0,
                bottom: 0,
                lid: 0,
                arrows: 0,
                slope_type: 0,
            },
            flat(0x02),
        ],
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: vec![crate::map::ZoneInfo {
            ped_density: 0,
            ..Default::default()
        }],
    }
}

pub(super) fn bare_renderer() -> MapRenderer {
    let sty_file = Arc::new(StyFile {
        version: 0,
        sections: Vec::new(),
        tile_groups: crate::sty::TileGroups::default(),
        deltas: crate::sty::DeltaStore::default(),
    });
    MapRenderer {
        sty_file: sty_file.clone(),
        hud_font: StyFont::from_shared(sty_file),
        tiles: Vec::new(),
        texture_cache: TileTextureCache::new(),
        camera: MapCamera::new(),
        player: None,
        lighting: false,
        ambient: 0.3,
        shading_level: 15,
        lights: Vec::new(),
        light_grid: LightGrid::empty(),
        dynamic_lights: Vec::new(),
        tile_animations: TileAnimations::default(),
        map_objects: Vec::new(),
        script_objects: Vec::new(),
        parked_cars: Vec::new(),
        doors: Vec::new(),
        next_group_id: 0,
        group_types: HashMap::new(),
        script_manager: None,
        hud_arrows: crate::renderer::arrows::fresh_hud_arrows(),
        script_arrow_slots: HashMap::new(),
        gang_arrows_placed: false,
        arrow_check_info_phones: false,
        player_var_index: usize::MAX,
        pending_phone_rings: Vec::new(),
        skid_marks: crate::renderer::skid::SkidMarks::new(),
        destroyed_cars: Vec::new(),
        loaded_cargo: Vec::new(),
        weapon_icons: (0..crate::weapons::WEAPON_TYPE_COUNT)
            .map(|_| None)
            .collect(),
        hud_figures: Vec::new(),
        bullets: Vec::new(),
        thrown: Vec::new(),
        dropped: Vec::new(),
        explosions: Vec::new(),
        blasts: Vec::new(),
        electro_arcs: Vec::new(),
        flame_stream: Vec::new(),
        ped_fire_sprites: Vec::new(),
        ped_fire_textures: Vec::new(),
        clock: 0.0,
        pal_data: None,
        tick_accum: 0.0,
        screen_rect: egui::Rect::NOTHING,
        player_aim: None,
        peds: Vec::new(),
        ped_sprites: HashMap::new(),
        ped_spawn_side: 0,
        ped_spawn_index: 0,
        peds_seeded: false,
        ped_rng: PedRng(0x2545_F491),
        dummy_look: None,
        traffic_counter: 0,
        traffic_models: TrafficModels::default(),
        gangs: crate::gangs::Gangs::default(),
        electrocutions: Vec::new(),
        ped_voices: Vec::new(),
        threats: Vec::new(),
        pending_vocal: None,
        pending_pickup_vocal: None,
        pending_pickup_text: None,
        pending_brief_text: VecDeque::new(),
        pending_message_text: VecDeque::new(),
        pickup_text: String::new(),
        pickup_text_timer: 0,
        brief_text: String::new(),
        brief_timer: 0,
        brief_face_idx: 8,
        brief_face_variant: 0,
        brief_anim_text: String::new(),
        brief_face_char: 0,
        brief_anim_ticks: 0,
        message_text: String::new(),
        message_timer: 0,
        message_priority: MESSAGE_PRIORITY_NORMAL,
        brief_gap_timer: 0,
        text_speed: 3,
        voice_cooldown_global: 0,
        voice_cooldown_1: 0,
        voice_cooldown_17: 0,
        voice_cooldown_22: 0,
        elvis_voice_cooldown: 0,
        elvis_voice_timer: 0,
        logic_ticks: 1000,
        transport: Default::default(),
        traffic_lights: Vec::new(),
        traffic_light_phase: 1,
        traffic_light_timer: 100,
        model_physics: crate::cars::CarInfoTable::default(),
        route_graph: crate::map::RouteGraph::default(),
        wanted_level: 0,
        wanted_points: 0,
        wanted_cooldown: 0,
        max_wanted_stars: 6,
        make_all_muggers: false,
        recent_crime: 0,
        kill_score_mult: 1,
        kill_chain: 0,
        last_kill_tick: 0,
        elvis_chain: 0,
        last_elvis_kill_tick: 0,
        total_kills: 0,
        cop_head_anim: 0,
        cop_head_shake: 0,
        cop_head_velocity: -1,
        cop_head_icons: [None, None],
        police_pursuit: None,
        police_pickup_car: None,
        police_pickup_ride: 0,
        secret_tokens_collected: 0,
        collected_tokens: Vec::new(),
        pending_token_sound: false,
        ambulance: crate::renderer::ambulance::AmbulanceService::new(),
        roadblocks: [None, None],
        roadblock_cooldown: 0,
        spawn_block: 0,
        traffic_rng: PedRng(0x7F4A_7C15),
        removed_car_indices: Vec::new(),
        fire_effect_cycle: 0,
        brightness: 1.0,
        radio_station_timer: 0.0,
        radio_station_name: None,
        minimap_enabled: true,
        minimap_only: false,
        minimap_skin: minimap::MinimapSkin::Scanner,
        minimap_image: None,
        minimap_texture: None,
        minimap_pins: Vec::new(),
        minimap_turfs: Vec::new(),
        minimap_explored: minimap::ExploredMinimap::default(),
        minimap_gang_colours: std::collections::HashMap::new(),
        car_names: Vec::new(),
        car_name: None,
        car_name_timer: 0.0,
        footsteps: Vec::new(),
        weapon_sounds: Vec::new(),
        shop_sounds: Vec::new(),
        shop_touch: None,
        selected_car_weapon: None,
        cranes: Vec::new(),
        conveyors: Vec::new(),
        crane_powerups: Vec::new(),
        crane_generators: Vec::new(),
        crane_triggers: Vec::new(),
        car_list: None,
        crane_tick: 0,
        crushers: Vec::new(),
        destructors: Vec::new(),
        engine_sound: None,
        horn_sound: None,
        siren_sound: None,
        door_sounds: Vec::new(),
        starter_sounds: Vec::new(),
        air_brake_sounds: Vec::new(),
        skid_sound: None,
        truck_cornering_sound: None,
        ai_car_sounds: Vec::new(),
        train_sounds: Vec::new(),
        train_one_shots: Vec::new(),
        tank_sounds: Vec::new(),
        tank_tracks_sound: None,
        damage_sound: None,
        alarm_sound: None,
        car_damage_sounds: Vec::new(),
        car_alarm_sounds: Vec::new(),
        car_burning_sounds: Vec::new(),
        script_sounds: crate::renderer::sounds::ScriptSounds::new(),
        script_sound_list: Vec::new(),
        script_sound_events: Vec::new(),
        crash_sounds: Vec::new(),
        splash: false,
        car_input: crate::cars::CarInput::none(),
        trailers: Vec::new(),
        frame_dt: 1.0 / 60.0,
    }
}

/// The tile of the electrified floor in the styles of the game.
///
/// The `SPEC` section of `wil.sty` puts the tiles of the railway tracks in
/// the group 5 (`tile_spec::electrified_floor`).
pub(super) const ELECTRIFIED_TILE: u16 = 332;

/// The tile of the water in the styles of the game.
///
/// The `SPEC` section of every style puts the tiles 608 to 619 in the
/// water group (the group 4); `ste.sty` has the tiles 670 and 671 as well.
pub(super) const WATER_TILE: u16 = 608;

/// A map with a city at level 1 and the sea (the floor of the map) next to
/// it.
///
/// The `sea` tiles have only the block of the floor (level 0) and its lid is
/// the water tile, so the ground there is the water; the `under` tiles have
/// the floor and the city on top of it, so they are a bridge over the water.
pub(super) fn sea_map(sea: &[(i32, i32)], under: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    let water = add_water_block(&mut map);
    for &(x, y) in sea {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 1,
            offset: 0,
            block_ids: vec![water],
        });
    }
    for &(x, y) in under {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 2,
            offset: 0,
            block_ids: vec![water, 1],
        });
    }
    map
}

/// A map with a city at level 1 and a pool of water on the level 1.
///
/// The water of the bonus stage `lorne2h` is on the level 1: the block has
/// the water tile as its lid, so a ped that walks into it drowns.
pub(super) fn pool_map(pool: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    let water = add_water_block(&mut map);
    for &(x, y) in pool {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 2,
            offset: 1,
            block_ids: vec![water],
        });
    }
    map
}

/// Add the block of the water to the map and return its number.
pub(super) fn add_water_block(map: &mut GmpMap) -> u16 {
    map.blocks.push(BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: WATER_TILE,
        arrows: 0,
        slope_type: 0x02, // pavement
    });
    (map.blocks.len() - 1) as u16
}

/// The animation of the water of the maps.
///
/// The engine only drowns a ped in water that the map **animates**
/// (`gtx_0x106C::IsRemappedWaterTile`): the tile of the lid must be remapped
/// to another tile (`gtx_0x106C::IsTileRemapped_5AA850`).  Every map of the
/// game animates the tile 608 - the `ANIM` chunk of the map has it - so the
/// tests do the same.
pub(super) fn water_animation() -> Vec<TileAnimation> {
    vec![TileAnimation {
        base: WATER_TILE,
        frame_rate: 1,
        repeat: 0,
        tiles: (608..620).collect(),
    }]
}

/// A 640x480 view, the size the live tests use.
pub(super) fn ped_screen() -> egui::Rect {
    egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 480.0))
}

/// A pedestrian with the given position, for the movement tests.
pub(super) fn test_ped(x: f32, y: f32, z: f32, angle: f32) -> Ped {
    Ped {
        x,
        y,
        z,
        angle,
        graphic: PED_GRAPHIC_CIVILIAN,
        remap: 27,
        kind: PedKind::Dummy,
        elvis_leader: false,
        health: 100,
        shock: 0,
        electrocuted: 0,
        shock_by_player: false,
        on_fire: false,
        bus_stop: None,
        train_station: None,
        guard_spot: None,
        crew_car: None,
        ambulance: None,
        steal_target: None,
        taxi_target: None,
        taxi_car: None,
        taxi_stopped: 0,
        mug_count: 0,
        dead_timer: 0,
        corpse: None,
        knockdown: None,
        shoved: None,
        falling: None,
        jump: None,
        anim: FrameAnim::new(),
        state: 1,
        timer: 400,
        jitter: 0.0,
        repulsion: 0,
        repulsion_angle: 0.0,
        offscreen: 0,
        flee_from: None,
        flee_always: false,
        hit_by_player: false,
        blame: None,
        blame_ticks: 0,
        stolen_car: None,
        threat_flee: false,
        fight_back: false,
        fight_back_unseen: 0,
        voice_event: 0,
        voice_stamp: 0,
        gang: None,
        weapon: None,
        fire_timer: 0,
        var_index: usize::MAX,
        occupation: 0,
        objective: None,
        objective_status: 0,
        threat_reaction: 0,
        threat_search: 0,
        in_car_var: None,
        group: 0,
        group_leader: false,
        patrol: Vec::new(),
        patrol_index: 0,
        drive_aggressive: false,
        run_speed: 0.8,
        follow_car: None,
        spotted_player: false,
        gang_car_model: 0,
    }
}

/// A parked car with the given collision box, for the movement tests.
pub(super) fn test_car(x: f32, y: f32, half_w: f32, half_h: f32) -> ParkedCarSprite {
    ParkedCarSprite {
        model: 13,
        x,
        y,
        z: 2.0,
        rotation: 0.0,
        // The own palette (255): the fabricated sprite has no remap.
        remap: 255,
        half_w,
        half_h,
        enterable: true,
        sprite: StySprite {
            width: 58,
            height: 58,
            pixels: vec![255; 58 * 58 * 4],
        },
        texture: None,
        damage_sprite: None,
        damage_texture: None,
        traffic: None,
        hijacked: false,
        kind: CarKind::Parked,
        driver: None,
        damage: crate::cars::CarDamage::new(),
        flags: 0,
        alarm: crate::cars::alarm::CarAlarm::new(),
        fire: None,
        is_wreck: false,
        doors: crate::cars::doors::CarDoors::new(2),
        physics: None,
        engine_status: crate::cars::engine::EngineStatus::new(),
        horn: crate::cars::horn::Horn::new(),
        emergency_lights: false,
        trailer_link: None,
        scale: 1.0,
        cargo: None,
        car_weapons: [None; 8],
        bomb_armed: false,
        bomb_timer: 0,
        on_crane_hook: None,
        gang_icon: None,
        turret: None,
        turret_offset: 0.0,
        crash_cooldown: 0,
        var_index: usize::MAX,
        last_speed: 0.0,
    }
}

/// Runs a jump east and returns the spot the player comes down on.
///
/// The spot is the player's position in the tick the jump ends - the
/// ped that stands there is the one the player lands on.
pub(super) fn jump_landing_point(renderer: &mut MapRenderer, map: &GmpMap) -> (f32, f32) {
    let input = PlayerInput {
        forward: true,
        ..Default::default()
    };
    renderer.update_player(
        PlayerInput {
            jump: true,
            ..input
        },
        map,
        0.016,
    );
    let mut before = (0.0, 0.0);
    for _ in 0..120 {
        let player = renderer.player.as_ref().unwrap();
        before = (player.x, player.y);
        renderer.update_player(input, map, GAME_TICK);
        if !renderer.player_is_jumping() {
            return before;
        }
    }
    before
}

/// A style file with a `CARI` section for one car model.
///
/// The `CARI` section holds the footprint of the car and the places of its
/// wheels; the physics needs both (`CarInfo_2C::CalculateCarInfo_4542A0`).
pub(super) fn style_with_car_info(model: u8, w: u8, h: u8, front: i8, rear: i8) -> StyFile {
    style_with_car(model, w, h, front, rear, &[])
}

/// A style file with a `CARI` section for one car model with doors.
///
/// The doors of a car are in the `CARI` section as well: their offsets in
/// the frame of the car (`gtx_0x106C::get_car_door_data`).
pub(super) fn style_with_car(
    model: u8,
    w: u8,
    h: u8,
    front: i8,
    rear: i8,
    doors: &[(i8, i8)],
) -> StyFile {
    let data = car_info_record(model, w, h, front, rear, doors);
    StyFile {
        version: 0,
        sections: vec![crate::sty::StySection {
            section_type: *b"CARI",
            data,
        }],
        tile_groups: crate::sty::TileGroups::default(),
        deltas: crate::sty::DeltaStore::default(),
    }
}

/// A style file with a `CARI` section for the police car.
///
/// The `info_flags` of the police car have the `emergency` bit (0x02): the
/// car has the lights of an emergency vehicle
/// (`Car::IsEmergency_421670`, reG2 `Source/Car.hpp:831`).
pub(super) fn style_with_police_car() -> StyFile {
    let data = car_info_record_with_flags(12, 32, 64, 20, -14, 0x02, &[(0, 0); 2]);
    StyFile {
        version: 0,
        sections: vec![crate::sty::StySection {
            section_type: *b"CARI",
            data,
        }],
        tile_groups: crate::sty::TileGroups::default(),
        deltas: crate::sty::DeltaStore::default(),
    }
}

/// A style file with a `CARI` section for the truck cabs and the container.
///
/// The data is the one of the shipped style file (`wil.sty`): the truck cab
/// `TRUKCAB1` (63) is 40 by 63 pixels with its wheels 20 pixels in front
/// and behind its centre, the truck cab `TRUKCAB2` (64) is 42 by 64 pixels
/// with the same wheels, and the container `TRUKCONT` (65) is 42 by 128
/// pixels with its wheels 32 pixels in front of its centre and 32 pixels
/// behind it.
///
/// The `info_flags` of the cabs is `0x0D` (a truck cab with a roof light)
/// and the one of the container is `0x11` (a trailer).
pub(super) fn style_with_cab_and_trailer() -> StyFile {
    let mut data = car_info_record_with_flags(63, 40, 63, 20, -20, 0x0D, &[(0, 0); 2]);
    data.extend(car_info_record_with_flags(
        64,
        42,
        64,
        20,
        -20,
        0x0D,
        &[(0, 0); 2],
    ));
    data.extend(car_info_record_with_flags(65, 42, 128, 32, -32, 0x11, &[]));
    StyFile {
        version: 0,
        sections: vec![crate::sty::StySection {
            section_type: *b"CARI",
            data,
        }],
        tile_groups: crate::sty::TileGroups::default(),
        deltas: crate::sty::DeltaStore::default(),
    }
}

/// The handling of the truck cabs and the container, as the `nyc.gci` file
/// of the city has it (`ModelPhysics`).
///
/// The mass of the `.gci` file is scaled by 1.1 (`ModelPhysics::
/// ConvertMass_454680`), like the game does when it reads the file.
pub(super) fn truck_handling_of(model: u8) -> crate::cars::ModelPhysics {
    let mut physics = match model {
        // `TRUKCAB1`: the truck that drives alone.
        63 => crate::cars::ModelPhysics {
            model,
            turbo: false,
            value: 40,
            mass: 19.0,
            front_drive_bias: 1.0,
            front_mass_bias: 0.75,
            brake_friction: 1.75,
            turn_in: 0.75,
            turn_ratio: 0.7,
            rear_end_stability: 3.0,
            handbrake_slide_value: 0.1,
            thrust: 0.175,
            max_speed: 0.175,
            anti_strength: 1.0,
            sked_threshold: 0.139,
            gear1_multiplier: 0.45,
            gear2_multiplier: 0.6,
            gear3_multiplier: 1.0,
            gear2_speed: 0.075,
            gear3_speed: 0.108,
        },
        // `TRUKCAB2`: the truck that pulls a trailer.
        64 => crate::cars::ModelPhysics {
            model,
            turbo: false,
            value: 40,
            mass: 19.0,
            front_drive_bias: 0.487,
            front_mass_bias: 0.189,
            brake_friction: 2.0,
            turn_in: 0.0,
            turn_ratio: 0.527,
            rear_end_stability: 2.0,
            handbrake_slide_value: 0.2,
            thrust: 0.3,
            max_speed: 0.165,
            anti_strength: 1.0,
            sked_threshold: 0.139,
            gear1_multiplier: 0.6,
            gear2_multiplier: 0.8,
            gear3_multiplier: 1.0,
            gear2_speed: 0.075,
            gear3_speed: 0.108,
        },
        // `TRUKCONT`: the container of the trailer.
        _ => crate::cars::ModelPhysics {
            model,
            turbo: false,
            value: 60,
            mass: 30.0,
            front_drive_bias: 0.0,
            front_mass_bias: 0.5,
            brake_friction: 0.9,
            turn_in: 0.1,
            turn_ratio: 0.8,
            rear_end_stability: 2.0,
            handbrake_slide_value: 0.2,
            thrust: 0.0,
            max_speed: 0.95,
            anti_strength: 1.0,
            sked_threshold: 0.139,
            gear1_multiplier: 0.6,
            gear2_multiplier: 0.8,
            gear3_multiplier: 1.0,
            gear2_speed: 0.0,
            gear3_speed: 0.0,
        },
    };
    crate::cars::convert_mass(std::slice::from_mut(&mut physics));
    physics
}

/// The record of one car model in the `CARI` section of a style file.
fn car_info_record(model: u8, w: u8, h: u8, front: i8, rear: i8, doors: &[(i8, i8)]) -> Vec<u8> {
    car_info_record_with_flags(model, w, h, front, rear, 0, doors)
}

/// The record of one car model in the `CARI` section of a style file, with
/// the `info_flags` of the model.
fn car_info_record_with_flags(
    model: u8,
    w: u8,
    h: u8,
    front: i8,
    rear: i8,
    info_flags: u8,
    doors: &[(i8, i8)],
) -> Vec<u8> {
    let mut data = vec![
        model,
        1, // the sprite of the car
        w, // the width in pixels
        h, // the height in pixels
        0, // the number of remaps
        0, // the number of passengers
        2, // the wreck model
        1, // the rating
        front as u8,
        rear as u8,
        0,                 // the front window offset
        0,                 // the rear window offset
        info_flags,        // the info flags
        0,                 // the info flags 2
        doors.len() as u8, // the number of doors
    ];
    for &(rx, ry) in doors {
        data.push(rx as u8);
        data.push(ry as u8);
    }
    data
}

/// The handling of a car model, as the `.gci` file of the city has it.
pub(super) fn handling_of(model: u8) -> crate::cars::ModelPhysics {
    crate::cars::ModelPhysics {
        model,
        turbo: false,
        value: 50,
        mass: 16.5,
        front_drive_bias: 1.0,
        front_mass_bias: 0.5,
        brake_friction: 1.75,
        turn_in: 0.145,
        turn_ratio: 0.45,
        rear_end_stability: 1.25,
        handbrake_slide_value: 0.18,
        thrust: 0.152,
        max_speed: 0.245,
        anti_strength: 1.0,
        sked_threshold: 0.065,
        gear1_multiplier: 0.55,
        gear2_multiplier: 0.68,
        gear3_multiplier: 1.0,
        gear2_speed: 0.107,
        gear3_speed: 0.165,
    }
}

/// A renderer with a car the player can drive.
pub(super) fn renderer_with_drivable_car() -> MapRenderer {
    renderer_with_car(13)
}

/// A renderer with a car of the given model that the player can drive.
pub(super) fn renderer_with_car(model: u8) -> MapRenderer {
    let mut renderer = test_renderer();
    renderer.sty_file = Arc::new(style_with_car_info(model, 32, 64, 20, -14));
    renderer.set_model_physics(vec![handling_of(model)]);
    renderer.parked_cars.push(test_car(128.5, 128.5, 0.25, 0.5));
    renderer.parked_cars[0].model = model as u16;
    renderer.set_player(128.5, 128.5, 2.0, 0.0, jumping_player_sprites(), None);
    renderer
        .player_mut()
        .expect("player")
        .set_in_car(true, Some(0));
    renderer
}

/// A renderer with the police car, an emergency vehicle, that the player
/// drives.
///
/// The `info_flags` of the police car have the `emergency` bit: the car has
/// the lights of an emergency vehicle (`Car::IsEmergency_421670`).
pub(super) fn renderer_with_emergency_car() -> MapRenderer {
    let mut renderer = renderer_with_car(12);
    renderer.sty_file = Arc::new(style_with_police_car());
    renderer
}

/// A ped sprite set with one fully opaque frame, for the collision tests.
///
/// The size is the size of a real pedestrian sprite (16x18 pixels).
pub(super) fn test_ped_sprite_set(width: u16, height: u16) -> PedSpriteSet {
    let sprite = StySprite {
        width,
        height,
        pixels: vec![255; width as usize * height as usize * 4],
    };
    PedSpriteSet {
        walk: vec![PlayerFrame::new(sprite.clone())],
        run: vec![PlayerFrame::new(sprite.clone())],
        standing: vec![PlayerFrame::new(sprite.clone())],
        walk_weapon: Vec::new(),
        run_weapon: Vec::new(),
        standing_fire: Vec::new(),
        // No body sprites: the tests that need a dead ped build their own
        // set with them (`renderer_with_sty` reads the real ones).
        corpses: std::iter::repeat_with(|| None)
            .take(crate::renderer::peds::Corpse::ALL.len())
            .collect(),
        knockdown_front: (0..8).map(|_| PlayerFrame::new(sprite.clone())).collect(),
        knockdown_behind: (0..8).map(|_| PlayerFrame::new(sprite.clone())).collect(),
        fall: (0..17).map(|_| PlayerFrame::new(sprite.clone())).collect(),
        electrocuted: (0..5).map(|_| PlayerFrame::new(sprite.clone())).collect(),
    }
}

/// An object the level script places, for the pickup tests.
pub(super) fn test_script_object(model: u16, x: f32, y: f32) -> ScriptObjectSprite {
    ScriptObjectSprite {
        var_index: usize::MAX,
        model,
        x,
        y,
        z: 2.0,
        rotation: 0.0,
        param: 0,
        sprites: vec![StySprite {
            width: 4,
            height: 4,
            pixels: vec![255; 4 * 4 * 4],
        }],
        textures: vec![None],
        frame: 0,
        frame_counter: 0,
        frame_max: 0,
        removal: super::super::mesh::ObjectRemoval::Live,
    }
}

/// A bullet at the given spot, for the ped collision tests.
pub(super) fn test_ped_bullet(x: f32, y: f32, z: f32, angle: f32, model: u16) -> Bullet {
    Bullet {
        x,
        y,
        z,
        angle,
        speed: 0.2,
        level: 0,
        lifetime: 25,
        model,
        origin_x: x,
        origin_y: y,
        sprite: StySprite {
            width: 2,
            height: 3,
            pixels: vec![255; 2 * 3 * 4],
        },
        texture: None,
        from_player: false,
    }
}

/// The pictures that a frame uploads.
///
/// The textures of a frame are applied by the renderer of the game; the
/// test drops them, so the delta is cleared before it goes.
pub(super) fn uploaded_pictures(output: &mut egui::FullOutput) -> Vec<Vec<egui::Color32>> {
    let pictures = output
        .textures_delta
        .set
        .values()
        .flat_map(|deltas| deltas.iter())
        .map(|delta| match &delta.image {
            egui::ImageData::Color(image) => image.pixels().to_vec(),
        })
        .collect();
    output.textures_delta.clear();
    pictures
}

/// The pixels of a picture of the style file as the colours of egui.
pub(super) fn picture_colours(pixels: &[u8]) -> Vec<egui::Color32> {
    let mut colours = Vec::with_capacity(pixels.len() / 4);
    for rgba in pixels.chunks(4) {
        colours.push(match rgba {
            [r, g, b, a] => egui::Color32::from_rgba_unmultiplied(*r, *g, *b, *a),
            _ => egui::Color32::TRANSPARENT,
        });
    }
    colours
}

/// A map for the traffic tests.
///
/// Every position of `roads` is a road tile at level 1 (its top is at
/// z = 2.0) with the given arrows; every other position is pavement at
/// level 0.
pub(super) fn traffic_map(roads: &[(i32, i32, u8)]) -> GmpMap {
    use crate::map::Column;
    // The block table: the air, the pavement and one road block per
    // arrow value.
    let mut blocks = vec![
        BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 0,
            arrows: 0,
            slope_type: 0, // block 0 = air (never used)
        },
        BlockInfo {
            left: 1,
            right: 2,
            top: 3,
            bottom: 4,
            lid: 5,
            arrows: 0,
            slope_type: 2, // block 1 = pavement (ground at z=0)
        },
    ];
    let mut road_blocks: Vec<(u8, u16)> = Vec::new();
    for &(_, _, arrows) in roads {
        if road_blocks.iter().any(|(a, _)| *a == arrows) {
            continue;
        }
        let id = blocks.len() as u16;
        blocks.push(BlockInfo {
            left: 0,
            right: 0,
            top: 0,
            bottom: 0,
            lid: 5,
            arrows,
            slope_type: 1, // a road
        });
        road_blocks.push((arrows, id));
    }
    // The road tile of every column.
    let mut road_ids = vec![0u16; 256 * 256];
    for &(x, y, arrows) in roads {
        let id = road_blocks
            .iter()
            .find(|(a, _)| *a == arrows)
            .expect("the block of the road")
            .1;
        road_ids[y as usize * 256 + x as usize] = id;
    }
    let mut base = vec![[0u16; 256]; 256];
    let mut columns = vec![None; 256 * 256];
    for y in 0..256i32 {
        for x in 0..256i32 {
            base[y as usize][x as usize] = 1; // has a column
            let road = road_ids[y as usize * 256 + x as usize];
            let column = if road == 0 {
                Column {
                    height: 1,
                    offset: 0,
                    block_ids: vec![1], // just pavement at z=0
                }
            } else {
                Column {
                    height: 2,
                    offset: 0,
                    block_ids: vec![1, road], // pavement at z=0, road at z=1
                }
            };
            columns[y as usize * 256 + x as usize] = Some(column);
        }
    }
    GmpMap {
        base,
        columns,
        blocks,
        lights: Vec::new(),
        tile_animations: Vec::new(),
        map_objects: Vec::new(),
        zones: Vec::new(),
        zone_info_indices: vec![0; 256 * 256],
        zone_infos: vec![crate::map::ZoneInfo {
            car_density: 500,
            good_car_ratio: 300,
            bad_car_ratio: 300,
            police_car_ratio: 100,
            gang_car_ratio: 0,
            ped_density: 0,
            mugger_ratio: 0,
            car_thief_ratio: 0,
            elvis_ratio: 0,
            gang_char_ratio: 0,
            police_ped_ratio: 0,
        }],
    }
}

/// A map with a road on the level 1 (its top at z = 2.0) and pavement
/// everywhere else, for the traffic tests.
///
/// The road is at y = 121 (where the spawner checks) and has a green
/// arrow to the left, so a car that spawns on the right edge drives west.
pub(super) fn road_map() -> GmpMap {
    let roads: Vec<(i32, i32, u8)> = (0..256).map(|x| (x, 121, BLOCK_ARROW_LEFT)).collect();
    traffic_map(&roads)
}

/// A renderer with a player in the middle of the road and the car models
/// the traffic may use.
pub(super) fn traffic_renderer() -> MapRenderer {
    let mut renderer = test_renderer();
    renderer.set_player(100.0, 120.5, 2.0, 90.0, jumping_player_sprites(), None);
    renderer.screen_rect = ped_screen();
    renderer.traffic_models.good = vec![13]; // model 13 is a standard car
    renderer.traffic_models.bad = vec![14];
    renderer.traffic_models.average = vec![15];
    renderer
}

/// A car with a traffic state, for the traffic tests.
pub(super) fn traffic_car(
    x: f32,
    y: f32,
    half_w: f32,
    half_h: f32,
    direction: u8,
) -> ParkedCarSprite {
    let mut car = test_car(x, y, half_w, half_h);
    let angle = match direction {
        ROAD_UP => 180.0,
        ROAD_RIGHT => 90.0,
        ROAD_LEFT => 270.0,
        _ => 0.0,
    };
    car.rotation = angle;
    car.traffic = Some(crate::renderer::traffic::TrafficState::new(
        direction, 0.2, 0.0,
    ));
    // A traffic car is a recycled car (`car_kind::recycled_1`).
    car.kind = CarKind::Recycled;
    car
}

/// Ticks the traffic until a car appears and returns the number of cars.
///
/// The density of the zone decides how many ticks pass between two cars,
/// so a test that wants a car has to wait for it.
pub(super) fn tick_until_traffic(renderer: &mut MapRenderer, map: &GmpMap, ticks: usize) -> usize {
    for _ in 0..ticks {
        renderer.tick_traffic(map);
        if renderer.traffic_car_count() > 0 {
            break;
        }
    }
    renderer.traffic_car_count()
}

/// A map with a short road on the right edge of the view, with the green
/// arrow to the right.
///
/// The car of the camera appears on the edge of the view that is in the
/// direction the camera looks (`SpawnTrafficCarFacing_583260`).  The road is
/// three tiles wide, because the rectangle of a car that drives to the right
/// is one and a half times the height of the car.
pub(super) fn facing_road_map(renderer: &MapRenderer) -> GmpMap {
    let view = renderer.view_bounds(2.0);
    let x = (view.2 + TRAFFIC_SPAWN_DISTANCE).floor() as i32;
    let y = ((view.1 + view.3) / 2.0).floor() as i32;
    let roads: Vec<(i32, i32, u8)> = (-1..=1).map(|dx| (x + dx, y, BLOCK_ARROW_RIGHT)).collect();
    traffic_map(&roads)
}

/// A traffic RNG whose first case is the wanted one.
///
/// `MakeTrafficForCurrCamera_5832C0` picks one of five cases with the RNG.
pub(super) fn traffic_rng_for_case(case: u32) -> PedRng {
    let mut seed = 1u32;
    loop {
        let mut rng = PedRng(seed);
        if rng.int(5) == case {
            return PedRng(seed);
        }
        seed += 1;
    }
}

/// The speed of the first traffic car.
pub(super) fn last_speed(renderer: &MapRenderer) -> f32 {
    renderer.parked_cars[0]
        .traffic
        .as_ref()
        .expect("the traffic state")
        .speed
}

/// A style file with one car model that has doors.
///
/// The `CARI` section holds the footprint of the car, its flags and the
/// place of its doors (`gtx_0x106C::get_car_door_data`).
pub(super) fn sty_with_car_doors(model: u8, doors: &[(i8, i8)]) -> Arc<StyFile> {
    Arc::new(style_with_car(model, 32, 64, 20, -14, doors))
}

/// A size-1 slope block on `walkable_flat_map`, pavement; `direction`
/// which way it rises (`SlopeDirection`), at every tile.
pub(super) fn slope_map(direction: SlopeDirection) -> GmpMap {
    let mut map = walkable_flat_map();
    let slope_idx = match direction {
        SlopeDirection::North => 41,
        SlopeDirection::South => 42,
        SlopeDirection::West => 43,
        SlopeDirection::East => 44,
    };
    // The `SlopeDirection` names are the engine's; `slope_gradient` maps
    // `idx 41..=44`; `slope_idx<<2 | pavement`.  Replace block id 1.
    let slope_byte = (slope_idx << 2) | 2;
    // Check the direction name against `slope_gradient`.
    let decoded = slope_gradient(slope_byte).expect("slope");
    assert_eq!(decoded.direction, direction);
    map.blocks[1].slope_type = slope_byte;
    map
}

/// A flat road map with `arrows` on every block.
pub(super) fn arrow_road_map(arrows: u8) -> GmpMap {
    let mut map = walkable_flat_map();
    // `block_id` 1 at level 1 holds the pavement; make it a road with
    // arrows (keep the slope bits, set the type to road).
    map.blocks[1].slope_type = (map.blocks[1].slope_type & !3) | 1;
    map.blocks[1].arrows = arrows;
    map
}

/// A stand-alone physics of a standard car for the unit tests.
pub(super) fn test_car_physics() -> crate::cars::CarPhysics {
    let model = handling_of(13);
    let info = crate::cars::CarInfo::calculate(&model, 32, 64, 20, -14);
    crate::cars::CarPhysics::new(&model, info, true)
}

/// A map with an electrified floor: the railway tracks of the maps are the
/// tiles of the `SPEC` group 5 (`tile_spec::electrified_floor`).
pub(super) fn track_map(track: &[(i32, i32)]) -> GmpMap {
    let mut map = walkable_flat_map();
    // A block whose lid tile is in the electrified group of the style.
    map.blocks.push(BlockInfo {
        left: 1,
        right: 2,
        top: 3,
        bottom: 4,
        lid: ELECTRIFIED_TILE,
        arrows: 0,
        slope_type: 0x02, // pavement
    });
    let track_block = (map.blocks.len() - 1) as u16;
    for &(x, y) in track {
        map.columns[y as usize * 256 + x as usize] = Some(crate::map::Column {
            height: 2,
            offset: 1,
            block_ids: vec![track_block],
        });
    }
    map
}
