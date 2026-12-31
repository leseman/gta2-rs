//! Tests for the slopes and the levels of the real city maps.
//!
//! The glitches the player found in `ste.gmp` (the bonus stage of the
//! city of the levels) are the reason for this module: a car that gets
//! stuck on a slope, a car that drives under the map through the train
//! tracks and a car that cannot get down a slope.
//!
//! The tests need the data of the original game; without it they do
//! nothing.

use super::traffic::{CarKind, ParkedCarSprite};
use super::*;
use crate::cars::CarInput;
use crate::map::{parse_gmp, slope_gradient, GmpMap};
use crate::sty::StyFile;

/// The map of the bonus stage `ste`.
fn ste_map() -> Option<GmpMap> {
    let data = std::fs::read(crate::test_data::data_file("ste.gmp")).ok()?;
    Some(parse_gmp(&data).expect("the map of ste.gmp"))
}

/// A renderer for the bonus stage `ste` with the handling of the cars.
///
/// The city of the levels is `nyc.gci`; the bonus stage uses the same
/// cars.
fn ste_renderer() -> Option<MapRenderer> {
    let data = std::fs::read(crate::test_data::data_file("ste.sty")).ok()?;
    let sty = StyFile::parse(&data).expect("ste.sty");
    let pal = sty.extract_palette_data();
    let mut renderer = MapRenderer::new(sty, pal).ok()?;
    if let Ok(gci) = std::fs::read(crate::test_data::data_file("nyc.gci")) {
        let mut physics = crate::cars::parse_gci(&gci).expect("nyc.gci");
        crate::cars::convert_mass(&mut physics);
        renderer.set_model_physics(physics);
    }
    // The tile animations of the map: the moving water of the sea is one
    // of them (`ANIM` chunk).
    if let Some(map) = ste_map() {
        renderer.set_tile_animations(&map.tile_animations);
    }
    Some(renderer)
}

/// A car of the model 13 (the `DART`) at the given place.
fn ste_car(x: f32, y: f32, z: f32, rotation: f32) -> ParkedCarSprite {
    ParkedCarSprite {
        model: 13,
        x,
        y,
        z,
        rotation,
        remap: 0,
        half_w: 0.25,
        half_h: 0.5,
        enterable: true,
        sprite: crate::sty::StySprite {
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

/// The player sits in the car the renderer drives.
fn drive(renderer: &mut MapRenderer, x: f32, y: f32, z: f32, rotation: f32) {
    renderer.parked_cars.push(ste_car(x, y, z, rotation));
    renderer.set_player(x, y, z, rotation, player_sprites(), None);
    renderer
        .player_mut()
        .expect("the player")
        .set_in_car(true, Some(0));
    renderer.set_car_input(CarInput {
        forward_gas: true,
        ..Default::default()
    });
}

/// The sprites of the player: the tests do not draw anything, so a plain
/// sprite is enough.
fn player_sprites() -> PlayerSprites {
    let sprite = crate::sty::StySprite {
        width: 16,
        height: 32,
        pixels: vec![255; 16 * 32 * 4],
    };
    PlayerSprites {
        standing: vec![sprite.clone()],
        walk: vec![sprite.clone()],
        run: vec![sprite.clone()],
        walk_weapon: vec![sprite.clone()],
        run_weapon: vec![sprite.clone()],
        fire: vec![sprite.clone()],
        punch: vec![sprite.clone()],
        punch_move: vec![sprite.clone()],
        ..Default::default()
    }
}

/// Drive the car for `ticks` logic ticks and return where it ended up.
fn drive_ticks(renderer: &mut MapRenderer, map: &GmpMap, ticks: usize) -> (f32, f32, f32) {
    for _ in 0..ticks {
        renderer.update_world(map, 1.0 / 30.0);
    }
    let car = &renderer.parked_cars[0];
    (car.x, car.y, car.z)
}

/// The height of the ground of the map at a place.
fn ground(map: &GmpMap, x: f32, y: f32) -> f32 {
    map.ground_z(x, y).unwrap_or(0.0)
}

/// The ped does not drown on the ramp into the sea.
///
/// The ramp at (138, 3) is a slope block with the water tile as its lid and
/// the block below it is air.  The engine asks for the block **one level
/// below** the ped (`Sprite::IsOnWater`, sprite.cpp:557), so it does not
/// drown there - a rule that looks at the block the ped stands on would.
#[test]
fn the_ped_does_not_drown_on_the_ramp_into_the_sea() {
    let (Some(map), Some(renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The ramp is at the level 4, its surface is at 4.5 in the middle of
    // the tile, and the block below it (the level 3) is air.
    let x = 138.5;
    let y = 3.5;
    let z = ground(&map, x, y);
    assert!((z - 4.5).abs() < 0.01, "the ramp is at z=4.5: {z}");
    assert!(
        !renderer.is_water(&map, x, y, z),
        "the ped on the ramp must not drown"
    );
}

/// The ped drowns in the sea.
///
/// The sea of the bonus stage `ste` is on the level 0 (the tile 608 is the
/// moving water of the `ANIM` chunk of the map).
///
/// The water only drowns the ped while the animation shows a frame that is
/// not the base tile: the engine asks whether the tile is **remapped**
/// (`gtx_0x106C::IsTileRemapped_5AA850`), and the first frame of the
/// animation is the base tile itself (`TileAnim::ApplyCurrentFrame_5BC150`
/// maps 608 to 608).
#[test]
fn the_ped_drowns_in_the_sea() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    let x = 16.5;
    let y = 0.5;
    let z = ground(&map, x, y);
    assert!((z - 1.0).abs() < 0.01, "the sea is at z=1: {z}");
    // The first frame of the water animation is the base tile itself.
    assert!(
        !renderer.is_water(&map, x, y, z),
        "the water is not remapped in the first frame of the animation"
    );
    // The frame rate of the water animation is five ticks.
    for _ in 0..5 {
        renderer.tile_animations.update();
    }
    assert!(
        renderer.is_water(&map, x, y, z),
        "the ped in the sea must drown"
    );
}

/// The car drives through the tunnel under the railway.
///
/// The tracks at (120, 136) are a tile of their own (the level 2, the top
/// at z=3.0) and the railway runs on the deck above them (the level 3, the
/// top at z=4.0).  The deck has no wall bits, so the walls of the map do
/// not stop the car - the engine drives it under the deck
/// (`CarPhysics::UpdateZPhysics_55AD90` leaves the car at its height when
/// the ground above it is too high).
///
/// The road goes on under the railway: the ramp at (120,140) leads down to
/// the tunnel (the level 1, the top at z=2.0) and the ground falls to
/// z=1.0 at (120,146).  The engine does not know whether a block has a lid
/// tile - the tile is only drawn - so the car drives on where the map
/// draws nothing.
#[test]
fn the_car_drives_through_the_tunnel_under_the_railway() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car drives south from the tracks into the railway.
    let x = 120.5;
    let y = 136.5;
    let z = ground(&map, x, y);
    assert!((z - 3.0).abs() < 0.01, "the tracks are at z=3: {z}");
    drive(&mut renderer, x, y, z, 0.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 60);
    assert!(
        end_y > 140.0,
        "the car must drive under the railway: it stopped at ({end_x}, {end_y})"
    );
    assert!(
        (end_z - 2.0).abs() < 0.01,
        "the car must be in the tunnel under the railway: it is at z={end_z}"
    );
}

/// The car drives under the road that runs over it at (115, 217).
///
/// The road of the level 1 (the top at z=2.0) runs from the north to the
/// south and the road of the level 2 (the top at z=3.0) crosses it at
/// y=217.  The tile of the level 2 has a flat top face (the tile 110, the
/// bit 0x1000) but no wall bit, so it does not stop a car - the face mask
/// of a car is 1024 (`block_face::wall`).
///
/// The engine leaves the car at its height when the ground above it is
/// more than half a tile higher (`CarPhysics::UpdateZPhysics_55AD90`), so
/// the car drives under the road that runs over it.  The engine does not
/// know whether the block under the car has a lid tile - the tile is only
/// drawn - so the road under the over-road does not stop the car either.
#[test]
fn the_car_drives_under_the_over_road_at_115_217() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car drives south from the road under the over-road.
    let x = 115.5;
    let y = 214.5;
    let z = ground(&map, x, y);
    assert!((z - 2.0).abs() < 0.01, "the road is at z=2: {z}");
    drive(&mut renderer, x, y, z, 0.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 120);
    assert!(
        end_y > 219.0,
        "the car must drive under the over-road: it stopped at ({end_x}, {end_y})"
    );
    assert!(
        (end_z - 2.0).abs() < 0.01,
        "the car must stay on the road: it is at z={end_z}"
    );
}

/// The car drives under the road that runs over it at (130, 240).
///
/// The road of the level 1 (the top at z=2.0) runs under the road of the
/// level 2 (the top at z=3.0) at y=239..241.  The same rule as at
/// (115,217): the engine leaves the car at its height and the tile of the
/// over-road has no wall bit, so the car drives on to (130,242).
#[test]
fn the_car_drives_under_the_over_road_at_130_240() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car drives south from the road under the over-road.
    let x = 130.5;
    let y = 237.5;
    let z = ground(&map, x, y);
    assert!((z - 2.0).abs() < 0.01, "the road is at z=2: {z}");
    drive(&mut renderer, x, y, z, 0.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 60);
    assert!(
        end_y > 242.0,
        "the car must drive under the over-road: it stopped at ({end_x}, {end_y})"
    );
    assert!(
        (end_z - 2.0).abs() < 0.01,
        "the car must stay on the road: it is at z={end_z}"
    );
}

/// The car drives in the tunnel under the road at (130, 242).
///
/// The level 1 of the row y=242..243 is a road that runs over the field of
/// the level 0 (the top at z=1.0), so the field is a tunnel.  The block at
/// (129,242) has no lid tile - the road above it is drawn over it - and
/// the engine does not know that: the car drives on.
#[test]
fn the_car_drives_in_the_tunnel_under_the_road_at_130_242() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car drives east in the tunnel under the road.
    let x = 128.5;
    let y = 242.5;
    let z = 1.0;
    drive(&mut renderer, x, y, z, 90.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 90);
    assert!(
        end_x > 130.0,
        "the car must drive in the tunnel under the road: it stopped at ({end_x}, {end_y})"
    );
    assert!(
        (end_z - 1.0).abs() < 0.01,
        "the car must stay in the tunnel: it is at z={end_z}"
    );
}

/// The car drives under the footbridge at (118, 186).
///
/// The bridge is a deck one level above the road: the road is at the level
/// 1 (the top at z=2.0) and the deck at the level 2 (the top at z=3.0).
/// The car fits under it: the engine leaves the car at the height of the
/// road when the ground above it is too high
/// (`CarPhysics::UpdateZPhysics_55AD90`).
#[test]
fn the_car_drives_under_the_footbridge() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    let x = 118.5;
    let y = 183.5;
    let z = ground(&map, x, y);
    assert!((z - 2.0).abs() < 0.01, "the road is at z=2: {z}");
    drive(&mut renderer, x, y, z, 0.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 120);
    assert!(
        end_y > 187.0,
        "the car must drive under the footbridge: it stopped at ({end_x}, {end_y})"
    );
    assert!(
        (end_z - 2.0).abs() < 0.01,
        "the car must stay on the road: it is at z={end_z}"
    );
}

/// The car does not drive through the wall of the building at (122, 158).
///
/// The building is east of the ramp at (121, 158): its wall is the left
/// face of the block at (122, 158).  The engine tests the collision shape
/// of the car against the faces of the map
/// (`Sprite::CheckSpriteMovementRegion_5A2500`), so the car stops at the
/// wall - also when it comes down from the ramp in the air.
#[test]
fn the_car_does_not_drive_through_the_building_wall() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car drives south from the top of the ramp at (121, 150).
    let x = 121.5;
    let y = 150.5;
    let z = ground(&map, x, y);
    drive(&mut renderer, x, y, z, 0.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 180);
    assert!(
        end_x < 122.0,
        "the car must not drive through the wall: it ended at ({end_x}, {end_y})"
    );
    assert!(
        end_z > 1.0,
        "the car must not end up under the map: it is at z={end_z}"
    );
}

/// The car drives down the ramp at (117, 129) to the west.
///
/// The ramp is a slope that rises to the east: the top step of the slope
/// is at the level 2 and the block above it has the wall of the platform.
/// The engine looks the neighbour of the top step of a slope up one level
/// higher and asks the block **above** the slope for the face on the side
/// the slope rises to (`Map_0x370::IsTileBlockedForSprite_4E1E00`), so the
/// car can drive down the ramp.
#[test]
fn the_car_drives_down_the_ramp_at_117_129() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car starts on the platform at the top of the ramp.
    let x = 118.5;
    let y = 129.5;
    let z = ground(&map, x, y);
    drive(&mut renderer, x, y, z, 270.0);
    let (end_x, _, end_z) = drive_ticks(&mut renderer, &map, 120);
    assert!(
        end_x < 117.0,
        "the car must get down the ramp: it stopped at x={end_x} (z={end_z})"
    );
}

/// The car does not drive under the ramp at (119, 136).
///
/// The ramp is a slope block at the level 3 (the surface from 3.5 to 4.0);
/// the tracks at (120, 136) are one level lower.  A car that drives west
/// from the tracks into the ramp would be inside the ramp - the engine
/// leaves it at the height of the tracks.
#[test]
fn the_car_does_not_drive_under_the_ramp_at_119_136() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    let x = 120.5;
    let y = 136.5;
    let z = ground(&map, x, y);
    drive(&mut renderer, x, y, z, 270.0);
    let (end_x, end_y, end_z) = drive_ticks(&mut renderer, &map, 120);
    let ground_z = ground(&map, end_x, end_y);
    assert!(
        (end_z - ground_z).abs() < 0.5,
        "the car must not be under the ramp: it is at z={end_z}, the ground is at {ground_z} (x={end_x})"
    );
}

/// The car does not get partly inside a wall.
///
/// The engine tests the collision shape of the car against the faces of
/// the map (`Sprite::CheckSpriteMovementRegion_5A2500`), so a car that
/// drives into a wall stops **before** it is inside it.  The rebuild moved
/// the four corners of the car and asked the map whether the line between
/// them crossed a wall, so a car could end up half inside a wall - and
/// under the map with it.
///
/// The wall of the building at (122,158) is the west face of its blocks
/// at the level 1, the level 2 and the level 3.  The car drives east on
/// the ramp at (121,158) (the ground at z=2.75, so the collision level is
/// the level 2) and has to stop west of the wall at x = 122.
#[test]
fn the_car_does_not_get_partly_inside_a_wall() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    let x = 121.0;
    let y = 158.5;
    let z = ground(&map, x, y);
    assert!((z - 2.75).abs() < 0.01, "the ramp is at z=2.75: {z}");
    drive(&mut renderer, x, y, z, 90.0);
    let (end_x, end_y, _) = drive_ticks(&mut renderer, &map, 120);
    // The nose of the car must stay west of the wall at x = 122.
    let (rotation, half_w, half_h) = {
        let car = &renderer.parked_cars[0];
        (car.rotation, car.half_w, car.half_h)
    };
    let shape = super::car::CarBox {
        x: end_x,
        y: end_y,
        angle: rotation,
        z,
        half_w,
        half_h,
    };
    let east = shape
        .world_corners()
        .iter()
        .map(|corner| corner.0)
        .fold(f32::MIN, f32::max);
    assert!(
        end_x > 121.0,
        "the car did not drive to the wall: it stopped at x={end_x}"
    );
    assert!(
        east <= 122.0 + 1e-3,
        "the car is inside the wall: its nose is at x={east}"
    );
}

/// The car drives down the slope at (179, 243) to the west.
///
/// The slope is two steps high and the wall bit of its high side (the
/// face of the block that the slope rises to) must not stop the car:
/// the engine asks the block *above* the slope for that face
/// (`Map_0x370::IsTileBlockedForSprite_4E2A50`).
#[test]
fn the_car_drives_down_the_slope_at_179_243() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // The car starts on the slope, halfway up.
    let x = 179.5;
    let y = 243.5;
    let z = ground(&map, x, y);
    drive(&mut renderer, x, y, z, 270.0);
    let (end_x, _, end_z) = drive_ticks(&mut renderer, &map, 120);
    assert!(
        end_x < 178.5,
        "the car must get down the slope: it stopped at x={end_x} (z={end_z})"
    );
}

/// The car drives up the slope at (116, 128) to the east.
///
/// The slope at (116, 128) and (117, 128) is a two-step gradient that
/// rises to the east; the car must be able to drive over it.
#[test]
fn the_car_drives_up_the_slope_at_116_128() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    let x = 115.5;
    let y = 128.5;
    let z = ground(&map, x, y);
    drive(&mut renderer, x, y, z, 90.0);
    let (end_x, _, end_z) = drive_ticks(&mut renderer, &map, 120);
    assert!(
        end_x > 118.5,
        "the car must drive over the slope: it stopped at x={end_x} (z={end_z})"
    );
}

/// The car stays on the train tracks.
///
/// The tracks at (120, 136) are a tile of their own; the car that drives
/// over them must stay on top of them and not fall under the map.
#[test]
fn the_car_stays_on_the_train_tracks() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    let x = 119.5;
    let y = 136.5;
    let z = ground(&map, x, y);
    drive(&mut renderer, x, y, z, 90.0);
    let (end_x, _, end_z) = drive_ticks(&mut renderer, &map, 60);
    let ground_z = ground(&map, end_x, 136.5);
    assert!(
        (end_z - ground_z).abs() < 0.5,
        "the car must stay on the ground: it is at z={end_z}, the ground is at {ground_z} (x={end_x})"
    );
}

/// The slope at (179, 243) is a gradient that rises to the east.
#[test]
fn the_slope_at_179_243_rises_to_the_east() {
    let Some(map) = ste_map() else {
        return; // The game data is not there.
    };
    let column = map.columns[243 * 256 + 179].as_ref().expect("the column");
    let level = 1usize;
    let block = &map.blocks[column.block_ids[level] as usize];
    let slope = slope_gradient(block.slope_type).expect("a gradient slope");
    assert_eq!(slope.direction, crate::map::SlopeDirection::East);
}

/// The car does not fall through the stairs at (116..117, 134) while
/// creeping up them.
///
/// On `ste.gmp` the stairs are the gradient slopes of (116,134) and
/// (117,134) on the level 2, over the `0xFC` blocks of the level 1
/// under them.  A car that stalls and rolls back on the slope ends a
/// hair off the surface at its centre; the engine keeps the slope
/// surface (`Sprite::IsTouchingSlopeBlock`, the guard at the end of
/// `CarPhysics::UpdateZPhysics_55AD90`), while a centre-only surface
/// test flipped the car to `Air`, and the fall then found the ground
/// *under* the slope - the car dropped through the stairs to the
/// street level inside the slope column and oscillated there.
///
/// The assertion is the support invariant: the car is never under the
/// surface that supports it (`ground_z_below` half a tile above the
/// car), on either lane that used to fall through - eastbound on the
/// lane y=134.75 and southbound on the tile border x=118.
#[test]
fn the_car_does_not_fall_through_the_stairs_at_116_134() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    for (sx, sy, rot) in [(110.5f32, 134.75f32, 90.0f32), (118.0, 124.5, 0.0)] {
        // A fresh car per lane: drive() pushes a new one and seats the
        // player in it.
        renderer.parked_cars.clear();
        let z = ground(&map, sx, sy);
        drive(&mut renderer, sx, sy, z, rot);
        for tick in 1..=420 {
            renderer.update_world(&map, 1.0 / 30.0);
            let car = &renderer.parked_cars[0];
            let support = map.ground_z_below(car.x, car.y, car.z + 0.5);
            assert!(
                car.z >= support - 0.05,
                "the car fell through the stairs on the lane ({sx},{sy}) \
                 at tick {tick}: pos=({:.2},{:.2}) z={:.3} support={support:.3}",
                car.x,
                car.y,
                car.z
            );
        }
    }
}

/// The steepest slope cannot be driven up on engine power alone, but
/// the handbrake held while moving lets the car climb it.
///
/// The slope of (29,4) on `ste.gmp` is a one-step gradient slope
/// (`sb3`, rising eastward from z=3 to z=4 on the level 3): the pull
/// of `CarPhysics::HandleGravityOnSlope_55AA00` beats the thrust of
/// the car, so on gas alone the car stalls at the foot of the slope
/// and rolls back.  With the handbrake held the pull is off and the
/// thrust climbs - the workaround of the original game.  It needs
/// motion: from a standstill the handbrake zeroes the engine torque
/// (`ComputeEngineTorque_561970`), so the car approaches over the
/// `saf` slope west of it that drops eastward to the foot, and the
/// handbrake goes on at speed.
#[test]
fn the_handbrake_lets_a_car_climb_the_steep_slope_at_29_4() {
    let (Some(map), Some(mut renderer)) = (ste_map(), ste_renderer()) else {
        return; // The game data is not there.
    };
    // Gas alone: the car stalls at the foot of the slope.
    drive(&mut renderer, 27.5, 4.5, ground(&map, 27.5, 4.5), 90.0);
    let mut max_x: f32 = 27.5;
    for _ in 0..600 {
        renderer.update_world(&map, 1.0 / 30.0);
        max_x = max_x.max(renderer.parked_cars[0].x);
    }
    assert!(
        max_x < 29.5,
        "on gas alone the car cannot climb the steep slope: it reached x={max_x}"
    );

    // The handbrake held from speed: the car climbs over the slope.
    renderer.parked_cars.clear();
    drive(&mut renderer, 27.5, 4.5, ground(&map, 27.5, 4.5), 90.0);
    let mut hand_on = false;
    for _ in 0..600 {
        if !hand_on {
            let (cx, vel_x) = {
                let car = &renderer.parked_cars[0];
                (
                    car.x,
                    car.physics.as_ref().map(|p| p.linvel.0).unwrap_or(0.0),
                )
            };
            if cx >= 28.3 && vel_x > 0.03 {
                renderer.set_car_input(CarInput {
                    forward_gas: true,
                    hand_brake: true,
                    ..Default::default()
                });
                hand_on = true;
            }
        }
        renderer.update_world(&map, 1.0 / 30.0);
    }
    assert!(hand_on, "the car reached the foot of the slope at speed");
    let car = &renderer.parked_cars[0];
    assert!(
        car.x > 32.0,
        "with the handbrake held the car climbs the steep slope and drives on:          it ended at ({:.2},{:.2})",
        car.x,
        car.y
    );
}
