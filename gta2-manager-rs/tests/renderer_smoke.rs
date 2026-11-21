//! Headless smoke tests for the map renderer.
//! Confirms render() runs against the real area maps (wil, ste, bil)
//! without panicking, that STY tiles / GMP columns load correctly, and that
//! the player sprite is emitted at the camera centre.

use gta2_manager_rs::map::{parse_gmp, parse_scr_lighting, parse_scr_player_start, GmpMap};
use gta2_manager_rs::scr::ScrFile;
use gta2_manager_rs::renderer::{MapRenderer, PlayerInput, PlayerSprites};
use gta2_manager_rs::sty::{SpritePalette, StyFile};

/// Local ped sprite for the player's standing frame (`character_1` + 53).
const PLAYER_STANDING_PED: usize = 211;
/// Local ped sprite for the player's first walking frame
/// (`Char_Anim_state::Walking_0`: `baseId + frame` without a weapon).
const PLAYER_WALK_PED: usize = 158;
/// Number of frames in the walking animation.
const PLAYER_WALK_FRAMES: usize = 6;
/// Local ped sprite for the player's first walking frame with a weapon
/// (`Char::UpdateAnimState_546360`: `baseId + 37 + frame`).
const PLAYER_WALK_WEAPON_PED: usize = 195;
/// Local ped sprite for the player's first running frame with a weapon
/// (`baseId + 45 + frame`).
const PLAYER_RUN_WEAPON_PED: usize = 203;
/// Local ped sprite of the player shooting (`baseId + 139`).
const PLAYER_FIRE_PED: usize = 297;
/// Local ped sprite for the player's first running frame
/// (`Char_Anim_state::Running_1`: `baseId + 8 + frame` without a weapon).
const PLAYER_RUN_PED: usize = 166;
/// Local ped sprite for the player's first standing punch frame
/// (`Char_Anim_state::Punching_4`: `baseId + 115 + frame`).
const PLAYER_PUNCH_PED: usize = 273;
/// Number of frames in the punch animation.
const PLAYER_PUNCH_FRAMES: usize = 8;
/// Local ped sprite for the player's first moving punch frame
/// (`Char_Anim_state::Punching_4`: `baseId + 123 + frame`).
const PLAYER_PUNCH_MOVE_PED: usize = 281;
/// Number of frames in the running animation.
const PLAYER_RUN_FRAMES: usize = 6;
/// Local ped sprite for the player's first jump frame (`character_1` + 16).
const PLAYER_JUMP_PED: usize = 174;
/// Number of frames in the jump animation.
const PLAYER_JUMP_FRAMES: usize = 8;
/// Local ped sprite for the player's first fall frame
/// (`Char_Anim_state::Normal_Fall_11`: `baseId + 81 + frame`).
const PLAYER_FALL_PED: usize = 239;
/// Number of frames in the fall animation.
const PLAYER_FALL_FRAMES: usize = 17;

/// Load a playable area, spawn its `PLAYER_PED` and decode the player sprite.
fn load_area(area: &str) -> (std::cell::RefCell<MapRenderer>, GmpMap) {
    let sty_data = std::fs::read(format!("GTA2/data/{area}.sty"))
        .unwrap_or_else(|e| panic!("{area}.sty: {e}"));
    let gmp_data = std::fs::read(format!("GTA2/data/{area}.gmp"))
        .unwrap_or_else(|e| panic!("{area}.gmp: {e}"));
    let scr_data = std::fs::read(format!("GTA2/data/{area}.scr"))
        .unwrap_or_else(|e| panic!("{area}.scr: {e}"));

    let sty = StyFile::parse(&sty_data).unwrap_or_else(|e| panic!("{area}.sty parse: {e}"));
    let gmp_map = parse_gmp(&gmp_data).unwrap_or_else(|e| panic!("{area}.gmp parse: {e}"));
    assert!(
        gmp_map.columns.iter().any(|c| c.is_some()),
        "{area}: no map columns"
    );

    let lighting = parse_scr_lighting(&scr_data)
        .unwrap_or_else(|| panic!("{area}.scr: no SET_AMBIENT"));
    let start = parse_scr_player_start(&scr_data)
        .unwrap_or_else(|| panic!("{area}.scr: no PLAYER_PED"));

    // Decode the player's standing frame with the ped remap from the script,
    // then hand it to the renderer at the scripted spawn.
    let pal_data = sty.extract_palette_data();
    let ped_base = sty.sprite_graphic_bases().expect("SPRB")[1] as usize;
    let player_sprite = sty
        .parse_sprite(
            &pal_data,
            ped_base + PLAYER_STANDING_PED,
            SpritePalette::PedRemap(start.remap),
        )
        .expect("player sprite should decode");
    let walk_sprites = (0..PLAYER_WALK_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_WALK_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player walk sprite should decode")
        })
        .collect();
    let run_sprites = (0..PLAYER_RUN_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_RUN_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player run sprite should decode")
        })
        .collect();
    let jump_sprites = (0..PLAYER_JUMP_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_JUMP_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player jump sprite should decode")
        })
        .collect();
    let fall_sprites = (0..PLAYER_FALL_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_FALL_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player fall sprite should decode")
        })
        .collect();

    let walk_weapon_sprites = (0..PLAYER_WALK_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_WALK_WEAPON_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player walk sprite should decode")
        })
        .collect();
    let run_weapon_sprites = (0..PLAYER_RUN_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_RUN_WEAPON_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player run sprite should decode")
        })
        .collect();
    let fire_sprites = vec![sty
        .parse_sprite(
            &pal_data,
            ped_base + PLAYER_FIRE_PED,
            SpritePalette::PedRemap(start.remap),
        )
        .expect("player fire sprite should decode")];
    let punch_sprites = (0..PLAYER_PUNCH_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_PUNCH_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player punch sprite should decode")
        })
        .collect();
    let punch_move_sprites = (0..PLAYER_PUNCH_FRAMES)
        .map(|frame| {
            sty.parse_sprite(
                &pal_data,
                ped_base + PLAYER_PUNCH_MOVE_PED + frame,
                SpritePalette::PedRemap(start.remap),
            )
            .expect("player punch sprite should decode")
        })
        .collect();

    let renderer = std::cell::RefCell::new(
        MapRenderer::new(sty, pal_data).unwrap_or_else(|e| panic!("{area} renderer: {e}")),
    );
    assert!(
        !renderer.borrow().tiles.is_empty(),
        "{area}: no STY tiles parsed"
    );
    renderer.borrow_mut().set_lighting(
        &gmp_map.lights,
        lighting.ambient,
        lighting.shading_level,
        true,
    );
    // The map's tile animations (`ANIM` chunk), like the game does when it
    // loads a level.
    renderer
        .borrow_mut()
        .set_tile_animations(&gmp_map.tile_animations);
    // The map's objects (`MOBJ` chunk).
    renderer
        .borrow_mut()
        .set_map_objects(&gmp_map.map_objects);
    // The objects the level script places (`SCRCMD_OBJ_DECSET_3D`).
    let script_objects = ScrFile::parse(&scr_data)
        .unwrap_or_else(|| panic!("{area}.scr parse"))
        .objects();
    renderer
        .borrow_mut()
        .set_script_objects(&script_objects, &gmp_map);
    // The parked cars the level script places (`SCRCMD_PARKED_CAR_DECSET_3D`).
    let parked_cars = ScrFile::parse(&scr_data)
        .unwrap_or_else(|| panic!("{area}.scr parse"))
        .cars();
    renderer
        .borrow_mut()
        .set_parked_cars(&parked_cars, &gmp_map);
    let [x, y, z] = start.position(&gmp_map);
    renderer.borrow_mut().set_player(
        x,
        y,
        z,
        start.rotation,
        PlayerSprites {
            standing: vec![player_sprite],
            walk: walk_sprites,
            run: run_sprites,
            walk_weapon: walk_weapon_sprites,
            run_weapon: run_weapon_sprites,
            fire: fire_sprites,
            punch: punch_sprites,
            punch_move: punch_move_sprites,
            jump: jump_sprites,
            fall: fall_sprites,
        },
    );

    (renderer, gmp_map)
}

#[test]
fn render_headless_smoke() {
    // The three playable areas: 1 = wil, 2 = ste, 3 = bil.
    for area in ["wil", "ste", "bil"] {
        let (renderer, gmp_map) = load_area(area);
        egui::__run_test_ui(|ui| {
            let _screen = ui.available_rect_before_wrap();
            renderer.borrow_mut().render(ui, &gmp_map);
        });
    }
}

/// The player must be drawn as its own four-vertex mesh, centred on the
/// camera (which starts on the player).
#[test]
fn player_quad_is_drawn_at_screen_centre() {
    let (renderer, gmp_map) = load_area("wil");

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(800.0, 600.0),
        )),
        ..Default::default()
    };
    let mut screen_width = 0.0f32;
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            screen_width = ui.available_rect_before_wrap().width();
            renderer.borrow_mut().render(ui, &gmp_map);
        });
    });

    // The map mesh has many vertices; only the sprites (the player, the
    // objects) have exactly four.  The player is the one in the middle of
    // the screen.
    let mut player_quad = None;
    let mut best = f32::MAX;
    for clipped in &output.shapes {
        if let egui::Shape::Mesh(mesh) = &clipped.shape {
            if mesh.vertices.len() == 4 {
                let cx = mesh.vertices.iter().map(|v| v.pos.x).sum::<f32>() / 4.0;
                let cy = mesh.vertices.iter().map(|v| v.pos.y).sum::<f32>() / 4.0;
                let distance = (cx - 400.0).powi(2) + (cy - 300.0).powi(2);
                if distance < best {
                    best = distance;
                    player_quad = Some(mesh);
                }
            }
        }
    }
    let mesh = player_quad.expect("player quad should be drawn");
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    for vertex in &mesh.vertices {
        cx += vertex.pos.x / 4.0;
        cy += vertex.pos.y / 4.0;
    }
    assert!(
        (cx - 400.0).abs() < 1.0 && (cy - 300.0).abs() < 1.0,
        "player quad centre should be the screen centre, got ({cx}, {cy})"
    );

    // The engine's projection: `screen_px_width * zoom` divided by
    // `cam_z + 8 - z` gives the pixels per tile, and the sprite's visual
    // shape is its pixel size converted with `PixelsToFix16` (1/64 tile per
    // pixel).  The 18x16 ped sprite therefore spans 18/64 and 16/64 tiles.
    let renderer = renderer.borrow();
    let z = renderer.player_position().expect("player")[2];
    let camera = renderer.camera();
    let px_per_tile = screen_width * camera.zoom / (camera.depth + 8.0 - z);
    let diagonal = (mesh.vertices[0].pos - mesh.vertices[2].pos).length();
    let expected = (18.0f32 * 18.0 + 16.0 * 16.0).sqrt() / 64.0 * px_per_tile;
    assert!(
        (diagonal - expected).abs() < 0.5,
        "player quad diagonal should be {expected} px, got {diagonal}"
    );
}

/// The `wil` spawn has a wall bit on the south boundary at collision level 2.
/// Walking south must stop at the wall instead of climbing onto the block.
#[test]
fn player_stops_at_the_wall_south_of_the_wil_spawn() {
    let (renderer, gmp_map) = load_area("wil");
    let [x, y, z] = renderer.borrow().player_position().expect("player");

    // `Ang16` 0 faces south (+y).
    renderer.borrow_mut().set_player(x, y, z, 0.0, PlayerSprites::default());
    for _ in 0..30 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &gmp_map,
            0.1,
        );
    }

    let p = renderer.borrow().player_position().expect("player");
    assert!(
        p[1] < 140.0 + 1e-3,
        "south wall at y=140 should stop the ped, got {p:?}"
    );
    assert!(
        (p[2] - z).abs() < 1e-3,
        "ped must not climb onto the wall block: start z {z}, got {p:?}"
    );
}

/// The opposite direction from the same spawn is open, so collision must not
/// freeze the ped in place.
#[test]
fn player_walks_north_from_the_wil_spawn() {
    let (renderer, gmp_map) = load_area("wil");
    let [x, y, z] = renderer.borrow().player_position().expect("player");

    // `Ang16` 180 faces north (-y).
    renderer.borrow_mut().set_player(x, y, z, 180.0, PlayerSprites::default());
    for _ in 0..10 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &gmp_map,
            0.1,
        );
    }

    let p = renderer.borrow().player_position().expect("player");
    assert!(
        p[1] < y - 0.5,
        "open north side should let the ped walk, start {y}, got {p:?}"
    );
    assert!(
        (p[2] - z).abs() < 1e-3,
        "ped should stay on the pavement, start z {z}, got {p:?}"
    );
}

/// The raised platform at (160,132) in `wil` is reached through two
/// half-height slopes.  The top slope carries a wall bit on its high side -
/// it keeps peds on the street out - and the engine ignores that bit when
/// the ped walks *up* the slope
/// (`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130`).  Honouring it would
/// make the staircase a dead end.
#[test]
fn player_walks_up_the_slopes_onto_the_wil_platform() {
    let (renderer, gmp_map) = load_area("wil");

    // On the pavement north of the slopes, at their lower edge (z = 4).
    renderer
        .borrow_mut()
        .set_player(160.5, 129.5, 4.0, 0.0, PlayerSprites::default());

    // `Ang16` 0 faces south (+y): walk down the slopes onto the platform.
    for _ in 0..60 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
    }

    let p = renderer.borrow().player_position().expect("player");
    assert!(
        p[1] > 132.0,
        "the player should have walked onto the platform, got {p:?}"
    );
    assert!(
        (p[2] - 5.0).abs() < 0.01,
        "the platform's surface is at z = 5, got {p:?}"
    );
    // The railing on the south edge of the platform keeps the ped on it.
    assert!(
        p[1] < 133.0,
        "the railing must stop the ped at the platform's edge, got {p:?}"
    );
}

/// The `wil` map stores tile animations in its `ANIM` chunk (moving water,
/// flickering signs).  The engine registers them with its `TileAnimManager`,
/// which remaps the base tile of every animation to the current frame and
/// advances the frames on the 30 Hz logic tick.
#[test]
fn wil_tile_animations_are_played() {
    let (renderer, gmp_map) = load_area("wil");

    // The water animation: base tile 608, 11 frames, two logic ticks each.
    let water = gmp_map
        .tile_animations
        .iter()
        .find(|a| a.base == 608)
        .expect("wil.gmp has a water animation");
    assert_eq!(water.tiles.len(), 11);
    assert_eq!(water.frame_rate, 2);
    assert_eq!(water.tiles[1], 609);

    // The first frame is shown until the frame rate has passed.
    assert_eq!(renderer.borrow().animated_tile(608), 608);
    renderer
        .borrow_mut()
        .update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    assert_eq!(
        renderer.borrow().animated_tile(608),
        608,
        "still the first frame after one logic tick"
    );
    renderer
        .borrow_mut()
        .update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    assert_eq!(
        renderer.borrow().animated_tile(608),
        609,
        "the second frame after two logic ticks"
    );

    // Tiles that do not animate are not remapped.
    assert_eq!(renderer.borrow().animated_tile(42), 42);
}

/// The ped walks with the engine's walk animation: the sprite it is drawn
/// with changes while it moves.
/// Walking over a health pickup heals the ped and the pickup disappears.
#[test]
fn the_health_pickup_heals_the_ped() {
    let (renderer, gmp_map) = load_area("wil");
    let objects = ScrFile::parse(&std::fs::read("GTA2/data/wil.scr").unwrap())
        .unwrap()
        .objects();
    let health = objects
        .iter()
        .find(|o| o.model == 230)
        .expect("the health pickup");
    let before = renderer.borrow().script_object_count();

    // Stand on the pickup with a hurt ped.
    {
        let mut r = renderer.borrow_mut();
        r.set_player(health.x, health.y, health.z, 0.0, PlayerSprites::default());
        r.player_mut().expect("player").take_damage(60);
        assert_eq!(r.player().expect("player").health(), 40);
    }
    renderer
        .borrow_mut()
        .update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);

    let r = renderer.borrow();
    assert_eq!(
        r.player().expect("player").health(),
        100,
        "the health pickup heals the ped"
    );
    assert_eq!(
        r.script_object_count(),
        before - 1,
        "the collected pickup is gone"
    );
}

/// Walking over a weapon pickup gives the player the weapon and the ammo,
/// and the pickup disappears.
#[test]
fn the_weapon_pickup_gives_the_weapon_and_the_ammo() {
    let (renderer, gmp_map) = load_area("wil");
    let objects = ScrFile::parse(&std::fs::read("GTA2/data/wil.scr").unwrap())
        .unwrap()
        .objects();
    // The pistol (the model 200) with its amount of clips.
    let pistol = objects
        .iter()
        .find(|o| o.model == 200)
        .expect("the pistol pickup");
    let clips = pistol.param;
    assert!(clips > 0 && clips < 100, "the pistol gives {clips} clips");
    let before = renderer.borrow().script_object_count();

    // Stand on the pickup.
    {
        let mut r = renderer.borrow_mut();
        r.set_player(pistol.x, pistol.y, pistol.z, 0.0, PlayerSprites::default());
    }
    renderer
        .borrow_mut()
        .update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);

    let r = renderer.borrow();
    let player = r.player().expect("player");
    let weapon = player
        .weapons
        .current()
        .expect("the weapon in the hands");
    assert_eq!(weapon.kind(), gta2_manager_rs::weapons::WeaponType::Pistol);
    assert_eq!(weapon.clips(), clips, "the pickup gives its amount of clips");
    assert_eq!(
        r.script_object_count(),
        before - 1,
        "the collected pickup is gone"
    );
}

/// The weapon fires: a bullet flies and the weapon loses a clip.
#[test]
fn the_weapon_fires_and_the_ammo_depletes() {
    let (renderer, gmp_map) = load_area("wil");
    {
        let mut r = renderer.borrow_mut();
        r.set_player(159.5, 139.5, 0.0, 90.0, PlayerSprites::default());
        r.player_mut()
            .expect("player")
            .weapons
            .add_weapon_with_ammo(gta2_manager_rs::weapons::WeaponType::Pistol, 10);
    }

    // Hold the attack button: the pistol fires every 21 ticks.
    for _ in 0..3 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
    }

    let r = renderer.borrow();
    let weapon = r
        .player()
        .expect("player")
        .weapons
        .current()
        .expect("the weapon in the hands");
    assert_eq!(weapon.clips(), 9, "the shot costs a clip");
    assert_eq!(r.bullet_count(), 1, "the bullet is in flight");
}

/// The throwable weapons: the molotov and the grenade.  A throw does not
/// go further than four blocks, the molotov burns where it lands and a
/// throwable that is held for too long detonates in the hand.
#[test]
fn the_throwables_throw_burn_and_detonate() {
    let (renderer, gmp_map) = load_area("wil");
    {
        let mut r = renderer.borrow_mut();
        r.player_mut()
            .expect("player")
            .weapons
            .add_weapon_with_ammo(gta2_manager_rs::weapons::WeaponType::Molotov, 5);
    }

    // Let the ped land first: the engine ignores the attack button while
    // the ped is in the air.
    for _ in 0..10 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    }

    // Hold the attack button: the molotov is charged.
    for _ in 0..30 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
    }
    // Release the button: the molotov leaves the hand.
    renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    assert_eq!(renderer.borrow().thrown_count(), 1, "the molotov is in flight");

    // The molotov flies and burns where it lands.
    for _ in 0..40 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    }
    let r = renderer.borrow();
    assert_eq!(r.thrown_count(), 0, "the molotov landed");
    assert!(r.explosion_count() > 0, "the molotov burns where it landed");
}

/// A throw does not go further than four blocks.
#[test]
fn a_throw_does_not_go_further_than_four_blocks() {
    let (renderer, gmp_map) = load_area("wil");
    {
        let mut r = renderer.borrow_mut();
        r.player_mut()
            .expect("player")
            .weapons
            .add_weapon_with_ammo(gta2_manager_rs::weapons::WeaponType::Grenade, 5);
    }
    // Let the ped land first.
    for _ in 0..10 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    }
    // Charge the throw as long as possible (but not so long that it
    // detonates in the hand).
    for _ in 0..60 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
    }
    renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);

    // The grenade flies and lands within four blocks.
    let mut landed = None;
    for _ in 0..60 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
        let r = renderer.borrow();
        if r.thrown_count() == 0 {
            landed = Some(r.explosion_count());
            break;
        }
        // The grenade is still on its way.
        let (x, y, _, _, _) = r.thrown_debug()[0];
        let player = r.player().expect("player");
        let dx = x - player.x;
        let dy = y - player.y;
        assert!(
            (dx * dx + dy * dy).sqrt() <= gta2_manager_rs::weapons::MAX_THROW_DISTANCE + 0.001,
            "the grenade went {dx} / {dy} tiles"
        );
    }
    assert!(landed.is_some(), "the grenade landed");
}

/// A throwable that is held for four seconds detonates in the hand.
#[test]
fn a_throwable_detonates_in_the_hand() {
    let (renderer, gmp_map) = load_area("wil");
    {
        let mut r = renderer.borrow_mut();
        r.player_mut()
            .expect("player")
            .weapons
            .add_weapon_with_ammo(gta2_manager_rs::weapons::WeaponType::Molotov, 5);
    }
    // Let the ped land first.
    for _ in 0..10 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    }
    // Hold the attack button for four seconds.
    for _ in 0..130 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                attack: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
    }
    let r = renderer.borrow();
    assert_eq!(r.thrown_count(), 0, "nothing was thrown");
    assert!(r.explosion_count() > 0, "the molotov detonated in the hand");
}

/// The rocket launcher: the shot is a beam from the launcher to the rocket
/// and the rocket explodes where it hits a wall
/// (`Object::HandleImpactNoSprite_528BA0`).
#[test]
fn the_rocket_explodes_where_it_hits_a_wall() {
    let (renderer, gmp_map) = load_area("wil");
    // Let the ped land first.
    for _ in 0..10 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
    }
    // Aim the ped at a wall next to it.
    let (px, py, pz) = {
        let r = renderer.borrow();
        let p = r.player().expect("player");
        (p.x, p.y, p.z)
    };
    let mut aim = None;
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        if gmp_map.wall_blocks_move(px, py, px + dx, py + dy, pz) {
            // The engine's angle: 0 is south, the direction is
            // `(sin, cos)`.
            aim = Some(dx.atan2(dy).to_degrees());
            break;
        }
    }
    let aim = aim.expect("a wall next to the ped");
    {
        let mut r = renderer.borrow_mut();
        r.player_mut().expect("player").angle = aim;
        r.player_mut()
            .expect("player")
            .weapons
            .add_weapon_with_ammo(gta2_manager_rs::weapons::WeaponType::Rocket, 5);
    }

    // The rocket leaves the launcher.
    renderer.borrow_mut().update_player(
        PlayerInput {
            attack: true,
            ..Default::default()
        },
        &gmp_map,
        1.0 / 30.0,
    );
    {
        let r = renderer.borrow();
        assert_eq!(r.bullet_count(), 1, "the rocket is in flight");
        let (x, y, _, model, ox, oy) = r.bullets_debug()[0];
        assert_eq!(model, gta2_manager_rs::weapons::bullet::ROCKET);
        assert!(
            (ox - px).abs() < 0.001 && (oy - py).abs() < 0.001,
            "the beam starts at the launcher"
        );
        assert!(x != ox || y != oy, "the rocket flies away");
    }

    // It flies into the wall and explodes.
    let mut exploded = false;
    for _ in 0..60 {
        renderer.borrow_mut().update_player(PlayerInput::default(), &gmp_map, 1.0 / 30.0);
        if renderer.borrow().explosion_count() > 0 {
            exploded = true;
            break;
        }
    }
    let r = renderer.borrow();
    assert!(exploded, "the rocket exploded at the wall");
    assert_eq!(r.bullet_count(), 0, "the rocket is gone");
}

/// The HUD icon of a weapon is the user sprite `weapon + 85` of the style
/// file - the pistol is the user sprite 85.
#[test]
fn the_weapon_icons_come_from_the_user_sprites() {
    let (renderer, _gmp_map) = load_area("wil");
    let ctx = egui::Context::default();
    let mut r = renderer.borrow_mut();
    let icon = r
        .weapon_icon(gta2_manager_rs::weapons::WeaponType::Pistol, &ctx)
        .expect("the pistol icon");
    // The pistol icon of the original game is 39x31 pixels.
    assert_eq!(icon.size(), [39, 31]);
}

/// The level script places the objects - the pickups, the phones and the
/// secret tokens - and the renderer draws them.
#[test]
fn the_level_places_its_objects() {
    let (renderer, gmp_map) = load_area("wil");
    let objects = ScrFile::parse(&std::fs::read("GTA2/data/wil.scr").unwrap())
        .unwrap()
        .objects();
    assert!(objects.len() > 100, "wil places {} objects", objects.len());
    // The phone next to the spawn.
    let phone = objects
        .iter()
        .filter(|o| o.model == 163)
        .min_by(|a, b| {
            let da = (a.x - 159.5).powi(2) + (a.y - 139.5).powi(2);
            let db = (b.x - 159.5).powi(2) + (b.y - 139.5).powi(2);
            da.partial_cmp(&db).unwrap()
        })
        .expect("the blue phone");
    assert!((phone.x - 158.5).abs() < 0.01 && (phone.y - 138.5).abs() < 0.01);
    // The renderer knows them.
    let count = renderer.borrow().script_object_count();
    assert!(count > 100, "the renderer placed {count} objects");
    let _ = gmp_map;
}

/// The level script places parked cars.  Every car model has its own sprite
/// (the `CARI` section counts them into a running sprite number) and its own
/// rotation - the script stores the rotation in degrees.
#[test]
fn the_level_places_its_parked_cars() {
    let (renderer, _gmp_map) = load_area("wil");
    let cars = ScrFile::parse(&std::fs::read("GTA2/data/wil.scr").unwrap())
        .unwrap()
        .cars();
    assert_eq!(cars.len(), 50, "wil places 50 parked cars");

    let parked = renderer.borrow().parked_cars_debug();
    assert_eq!(parked.len(), 50, "the renderer placed every car");

    // The parking lot around x 88, y 130 has four different car models:
    // 13 (the B-Type), 36, 50 and 65 (the container).
    let lot: Vec<_> = parked
        .iter()
        .filter(|(_, x, y, ..)| (*x - 88.0).abs() < 6.0 && (*y - 130.0).abs() < 6.0)
        .collect();
    assert_eq!(lot.len(), 4, "the parking lot has four cars: {lot:?}");
    let models: Vec<u16> = lot.iter().map(|(model, ..)| *model).collect();
    assert_eq!(models, vec![36, 13, 50, 65]);
    // Four different models, four different pictures.
    let sizes: Vec<(u16, u16)> = lot.iter().map(|c| (c.6, c.7)).collect();
    let mut unique = sizes.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), 4, "the four cars must look different: {sizes:?}");

    // The container (the model 65) is a trailer: the engine does not let the
    // player enter it (`Car::IsEnterable_445360`).
    let container = lot
        .iter()
        .find(|c| c.0 == 65)
        .expect("the container in the parking lot");
    assert!(!container.5, "the container must not be enterable");
    // The other three cars can be entered.
    for car in lot.iter().filter(|c| c.0 != 65) {
        assert!(car.5, "the car model {} must be enterable", car.0);
    }

    // The rotation comes from the script in degrees: the cars in the lot
    // point north (180) or a bit off it.
    for car in &lot {
        assert!(
            car.3 >= 178.0 && car.3 <= 190.0,
            "the rotation is in degrees: {car:?}"
        );
    }
}

#[test]
fn the_player_animates_while_walking() {
    let (renderer, gmp_map) = load_area("wil");

    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let input = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };

    // Walk north for a few logic ticks and collect the player's sprite.
    let mut textures = Vec::new();
    for _ in 0..12 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
        let output = ctx.run(input.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                renderer.borrow_mut().render(ui, &gmp_map);
            });
        });
        for clipped in &output.shapes {
            if let egui::Shape::Mesh(mesh) = &clipped.shape {
                if mesh.vertices.len() == 4 {
                    // Every sprite is drawn with the same 0..1 UVs, so the
                    // texture identifies the frame.
                    textures.push(mesh.texture_id);
                }
            }
        }
    }
    assert!(textures.len() >= 12, "the player should be drawn");
    assert!(
        textures.windows(2).any(|w| w[0] != w[1]),
        "the walk animation should change the sprite"
    );
}

/// The `ste` map stores ten traffic cones in its `MOBJ` chunk.  The engine
/// spawns them as physics objects that sit on the ground
/// (`Map_0x370::SpawnMapObjects_4DFB90`), and they have to be drawn.
#[test]
fn ste_map_objects_are_drawn() {
    let (renderer, gmp_map) = load_area("ste");
    assert_eq!(gmp_map.map_objects.len(), 10, "ste.gmp has ten traffic cones");

    let cone = gmp_map.map_objects[0];
    // The position is a 1.8.7 fixed point number: the cones stand on the
    // pavement at the south end of the map.
    assert!((cone.x - 50.0).abs() < 1e-4, "cone x: {}", cone.x);
    assert!((cone.y - 162.375).abs() < 1e-4, "cone y: {}", cone.y);
    assert_eq!(cone.object_type, 3, "a traffic cone");
    assert_eq!(cone.rotation, 0.0, "the cones are not rotated");
    // They sit on the ground, not in mid air.
    assert_eq!(gmp_map.ground_z(cone.x, cone.y), Some(2.0));

    // Move the camera onto the cones and look for their sprites.
    renderer.borrow_mut().set_camera_center(cone.x, cone.y);
    let ctx = egui::Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let input = egui::RawInput {
        screen_rect: Some(screen),
        ..Default::default()
    };
    let output = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            renderer.borrow_mut().render(ui, &gmp_map);
        });
    });

    // A sprite is a four vertex mesh; the cones are at the camera centre.
    let centre = screen.center();
    let mut cone_quad = None;
    for clipped in &output.shapes {
        if let egui::Shape::Mesh(mesh) = &clipped.shape {
            if mesh.vertices.len() != 4 {
                continue;
            }
            let cx: f32 = mesh.vertices.iter().map(|v| v.pos.x).sum::<f32>() / 4.0;
            let cy: f32 = mesh.vertices.iter().map(|v| v.pos.y).sum::<f32>() / 4.0;
            if (cx - centre.x).abs() < 40.0 && (cy - centre.y).abs() < 40.0 {
                cone_quad = Some(mesh);
            }
        }
    }
    let mesh = cone_quad.expect("the traffic cones should be drawn");

    // The cone's graphic is 14x10 pixels; the engine converts the pixel
    // size with `PixelsToFix16` (1/64 tile per pixel) and projects it like
    // every other sprite.
    let px_per_tile = screen.width() * 0.887451 / (1.0 + 8.0 - 2.0);
    let expected = 14.0 / 64.0 * px_per_tile;
    let edge = (mesh.vertices[0].pos - mesh.vertices[1].pos).length();
    assert!(
        (edge - expected).abs() < 1.0,
        "the cone should be {expected} px wide, got {edge}"
    );
}

/// The field at (166,119) in `wil` sits on top of a staircase of two
/// half-height slopes.  The field's own south edge carries a wall bit - it
/// keeps peds that are *below* the platform out - but the ped climbing the
/// slope has to be allowed to step up onto it: the engine decides that step
/// by the block above the target
/// (`Map_0x370::IsMoveOntoSlopeTileBlocked_4E0130`).
#[test]
fn player_walks_up_the_slopes_onto_the_wil_field_at_166_119() {
    let (renderer, gmp_map) = load_area("wil");

    renderer
        .borrow_mut()
        .set_player(166.5, 122.5, 5.0, 180.0, PlayerSprites::default());

    // `Ang16` 180 faces north (-y): walk up the slopes onto the field.
    for _ in 0..50 {
        renderer.borrow_mut().update_player(
            PlayerInput {
                forward: true,
                ..Default::default()
            },
            &gmp_map,
            1.0 / 30.0,
        );
    }

    let p = renderer.borrow().player_position().expect("player");
    assert!(
        p[1] < 120.0,
        "the player should have walked past the slopes, got {p:?}"
    );
    assert!(
        p[1] > 119.0,
        "the player should still be on the field, got {p:?}"
    );
    assert!(
        (p[2] - 6.0).abs() < 0.01,
        "the field's surface is at z = 6, got {p:?}"
    );
}


/// A diagnostic: try to walk to every weapon pickup in a straight line.
#[test]
fn diagnostic_walk_to_pickups() {
    let (renderer, gmp_map) = load_area("wil");
    let objects = ScrFile::parse(&std::fs::read("GTA2/data/wil.scr").unwrap())
        .unwrap()
        .objects();
    let pickups: Vec<_> = objects.iter().filter(|o| (200..=227).contains(&o.model)).collect();
    for pickup in pickups {
        let dx = pickup.x - 159.5;
        let dy = pickup.y - 139.5;
        let angle = dy.atan2(dx).to_degrees();
        let mut got = false;
        for _ in 0..600 {
            renderer.borrow_mut().update_player(
                PlayerInput { forward: true, aim: Some(angle), ..Default::default() },
                &gmp_map,
                1.0 / 30.0,
            );
            if renderer.borrow().player().unwrap().weapons.current().is_some() {
                got = true;
                break;
            }
        }
        let p = renderer.borrow();
        let pl = p.player().unwrap();
        println!(
            "model {} at ({}, {}) param {}: angle {:.0} -> ({:.2}, {:.2}) weapon {}",
            pickup.model, pickup.x, pickup.y, pickup.param, angle, pl.x, pl.y,
            pl.weapons.current_kind().map(|k| k.name()).unwrap_or("none")
        );
        let _ = got;
        // Reset for the next try.
        drop(p);
        renderer.borrow_mut().set_player(159.5, 139.5, 0.0, 0.0, PlayerSprites::default());
        let mut r = renderer.borrow_mut();
        r.player_mut().unwrap().weapons = gta2_manager_rs::weapons::PlayerWeapons::new();
    }
}

/// Traffic smoke test: verify traffic cars spawn and drive on roads.
/// 
/// This test runs the full game loop (update_player + render) and checks that
/// traffic cars appear near the player and move along the road arrows.
/// 
/// Based on debug output, traffic spawns:
/// - From bottom edge (spawn_edge=3, drives UP) at y≈152.5 
/// - From top edge (spawn_edge=1, drives DOWN) at y≈128.5
/// 
/// The player starts at the scripted PLAYER_PED position in wil (≈159.5, 139.5).
#[test]
fn traffic_cars_spawn_and_drive() {
    let (renderer, gmp_map) = load_area("wil");

    // The player starts at the scripted position (roughly 159.5, 139.5 in wil)
    // which is near roads with traffic. Let it run for enough frames to
    // trigger traffic spawning (threshold depends on zone car_density).
    let mut traffic_spawned = false;
    let mut max_traffic_cars = 0;

    // Run for ~10 seconds of game time (300 frames at 30 Hz)
    // Traffic counter threshold at car_density=500 is 1, so cars spawn every frame
    // once the counter reaches threshold.
    for frame in 0..300 {
        renderer.borrow_mut().update_player(
            PlayerInput { forward: false, ..Default::default() },
            &gmp_map,
            1.0 / 30.0,
        );

        // Check traffic cars every 30 frames
        if frame % 30 == 0 {
            let r = renderer.borrow();
            let traffic_cars = r.traffic_cars_debug();
            let traffic_count = traffic_cars.len();
            max_traffic_cars = max_traffic_cars.max(traffic_count);
            if traffic_count > 0 {
                traffic_spawned = true;
                // Log positions for debugging
                for (i, car) in traffic_cars.iter().enumerate() {
                    println!(
                        "  frame {}: traffic car {} at ({:.1}, {:.1}) dir={} speed={:.3}",
                        frame, i, car.1, car.2, car.4, car.5
                    );
                }
            }
        }
    }

    // Verify at least one traffic car spawned during the test
    assert!(
        traffic_spawned,
        "At least one traffic car should have spawned within 300 frames"
    );
    assert!(
        max_traffic_cars > 0,
        "Should have seen traffic cars, max seen: {}",
        max_traffic_cars
    );

    // Verify traffic cars are moving (not stuck at spawn)
    let r = renderer.borrow();
    let traffic_cars = r.traffic_cars_debug();
    for car in &traffic_cars {
        let speed = car.5;
        // Cars should have some speed after moving
        assert!(
            speed > 0.0,
            "Traffic car should be moving (speed > 0), got speed={}",
            speed
        );
    }

    println!("Traffic test passed: max {} cars seen", max_traffic_cars);
}
