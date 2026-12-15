//! The skid marks of the cars.
//!
//! The engine lays a skid mark under every wheel of a car that slides
//! (`CarPhysics::UpdateWheelSkidEffects_55DC00`, reG2
//! `Source/CarPhysics.cpp:1842`).  The mark is an object of the engine: it
//! lies flat on the ground and it lives six seconds
//! (`Object::UpdateAnimation_5257D0`).

use std::sync::Arc;

use super::common::*;
use crate::cars::skid::{SkidColour, SkidMark, SkidSize};
use crate::map::GmpMap;
use crate::renderer::MapRenderer;
use crate::sty::StyFile;

/// The length of a logic tick (`Game::GetFrameDurationMs_4B8BB0`).
const TICK: f32 = 1.0 / 30.0;

/// The `SPEC` section of a style file where the tile 5 is in the group 2
/// (the grass and the dirt).
fn spec_with_dirt() -> Vec<u8> {
    let mut data = Vec::new();
    for group in 0..9 {
        if group == 0 {
            // The first list of the section is the group 2.
            data.extend_from_slice(&5u16.to_le_bytes());
        }
        // The end of a list.
        data.extend_from_slice(&0u16.to_le_bytes());
    }
    data
}

/// A style file with a car model and the dirt under the car.
fn style_with_dirt_under_the_car() -> StyFile {
    let mut sty = style_with_car_info(13, 32, 64, 20, -14);
    sty.tile_groups = crate::sty::TileGroups::from_spec(&spec_with_dirt());
    sty
}

/// The renderer of a car that drives on the dirt.
fn renderer_on_dirt() -> MapRenderer {
    let mut renderer = renderer_with_drivable_car();
    renderer.sty_file = Arc::new(style_with_dirt_under_the_car());
    renderer
}

/// The car drives to the south until it has its speed.
fn drive_to_speed(renderer: &mut MapRenderer, map: &GmpMap) {
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..40 {
        renderer.update_world(map, TICK);
    }
}

/// The driver pulls the handbrake: the drive wheels lock and the car
/// slides (`CarPhysics::ApplyDriveForce_5615D0`: `mDriveWheelsLockedQ`).
fn pull_the_handbrake(renderer: &mut MapRenderer, map: &GmpMap) {
    renderer.set_car_input(crate::cars::CarInput {
        hand_brake: true,
        ..Default::default()
    });
    for _ in 0..10 {
        renderer.update_world(map, TICK);
    }
}

/// The wheels of a car that stands still and gets the gas spin on the spot.
///
/// The engine counts the wheels that spin without grip
/// (`CarPhysics::ApplyDriveForce_5615D0`: `mDriveWheelsLockedQ =
/// ((Abs(slip_speed) / kFpPoint05) * 8)`), so a car that starts with the
/// accelerator pressed leaves a mark under its drive wheels.
#[test]
fn a_car_that_starts_with_the_gas_pressed_leaves_a_burnout() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    renderer.set_car_input(crate::cars::CarInput {
        forward_gas: true,
        ..Default::default()
    });
    for _ in 0..20 {
        renderer.update_world(&map, TICK);
    }
    assert!(
        !renderer.skid_marks.marks.is_empty(),
        "the wheels that spin on the spot leave a mark"
    );
}

/// A car that drives in a straight line leaves no new skid marks.
///
/// The wheels do not slip, so the skid of the wheels stays under the
/// threshold of the model (`CarInfo_2C::mSkidThreshhold1` and
/// `mSkidThreshhold2`).
#[test]
fn a_car_that_drives_straight_leaves_no_skid_marks() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    drive_to_speed(&mut renderer, &map);
    // The car drives at its speed now: the burnout is over.
    let before = renderer.skid_marks.marks.len();
    for _ in 0..20 {
        renderer.update_world(&map, TICK);
    }
    assert_eq!(
        renderer.skid_marks.marks.len(),
        before,
        "a car that drives straight leaves no skid marks: {:?}",
        renderer.skid_marks.marks
    );
}

/// The car that slides leaves skid marks under its wheels.
///
/// The handbrake of the driver locks the drive wheels
/// (`CarPhysics::ApplyDriveForce_5615D0`: `mDriveWheelsLockedQ = 2`), and
/// the locked wheels lay a mark between the place where they stood and the
/// place where they stand now (`CarPhysics::SpawnSkidSegment_55D200`).
#[test]
fn the_handbrake_leaves_skid_marks() {
    let map = walkable_flat_map();
    let mut renderer = renderer_with_drivable_car();
    drive_to_speed(&mut renderer, &map);
    let before = renderer.skid_marks.marks.len();
    pull_the_handbrake(&mut renderer, &map);
    let marks = &renderer.skid_marks.marks;
    assert!(
        marks.len() > before,
        "the sliding car leaves skid marks: {:?}",
        marks
    );
    for mark in &marks[before..] {
        // The car drives to the south, so the marks point to the south.
        assert!(
            mark.rotation < 45.0 || mark.rotation > 315.0,
            "the mark points the way the wheel slid: {}",
            mark.rotation
        );
        assert_eq!(mark.colour, SkidColour::Grey, "the road gets grey marks");
    }
}

/// The marks of the dirt are brown and the marks of the road are grey.
///
/// The engine reads the surface group of the block under the car
/// (`mBlockSpec`): the group 2 (the grass and the dirt) and the group 10
/// (the wall of grass and dirt) give the brown marks, every other surface
/// the grey ones (`CarPhysics::UpdateWheelSkidEffects_55DC00`).
#[test]
fn the_dirt_gets_brown_marks_and_the_road_gets_grey_ones() {
    let map = walkable_flat_map();

    let mut renderer = renderer_with_drivable_car();
    drive_to_speed(&mut renderer, &map);
    assert!(!renderer.skid_marks.marks.is_empty());
    for mark in &renderer.skid_marks.marks {
        assert_eq!(mark.colour, SkidColour::Grey, "the road gets grey marks");
    }

    let mut renderer = renderer_on_dirt();
    drive_to_speed(&mut renderer, &map);
    assert!(!renderer.skid_marks.marks.is_empty());
    for mark in &renderer.skid_marks.marks {
        assert_eq!(mark.colour, SkidColour::Brown, "the dirt gets brown marks");
    }
}

/// The marks of the world go away after six seconds.
///
/// The engine takes a mark away after 180 ticks: the object has four
/// pictures, it changes to the next one every 45 ticks and it is gone when
/// the animation is over (`Object::UpdateAnimation_5257D0`).
#[test]
fn the_skid_marks_go_away_after_six_seconds() {
    let mut renderer = renderer_with_drivable_car();
    renderer.spawn_skid_mark(SkidMark {
        x: 128.0,
        y: 128.0,
        z: 2.0,
        rotation: 0.0,
        size: SkidSize::Small,
        colour: SkidColour::Grey,
        age: 0,
    });
    for _ in 0..179 {
        renderer.age_skid_marks();
    }
    assert_eq!(
        renderer.skid_marks.marks.len(),
        1,
        "the mark lives 180 ticks"
    );
    renderer.age_skid_marks();
    assert!(
        renderer.skid_marks.marks.is_empty(),
        "the mark is gone after 180 ticks"
    );
}

/// The white marks of the water go away much faster.
///
/// The white marks are the clones of the red marks with the remap 5, and
/// the engine gives them another frame time: they change their picture
/// every 3 ticks, so they are gone after 12 ticks
/// (`ObjectDefinitions::CloneRemappedDefinitions_533C90`, reG2
/// `Source/ObjectDefinitions.cpp:897`).
#[test]
fn the_white_marks_of_the_water_go_away_after_twelve_ticks() {
    let mut renderer = renderer_with_drivable_car();
    renderer.spawn_skid_mark(SkidMark {
        x: 128.0,
        y: 128.0,
        z: 2.0,
        rotation: 0.0,
        size: SkidSize::Small,
        colour: SkidColour::White,
        age: 0,
    });
    for _ in 0..11 {
        renderer.age_skid_marks();
    }
    assert_eq!(
        renderer.skid_marks.marks.len(),
        1,
        "the white mark lives 12 ticks"
    );
    renderer.age_skid_marks();
    assert!(
        renderer.skid_marks.marks.is_empty(),
        "the white mark is gone after 12 ticks"
    );
}

/// The pictures of the skid marks are the code objects of the engine.
///
/// The small mark is the code object 118 (4x4 pixels), the medium mark the
/// code object 121 (4x16), the big mark the code object 253 (4x24) and the
/// huge mark the code object 144 (4x36).  Every one of them has four
/// pictures.
#[test]
fn the_pictures_of_the_marks_are_the_code_objects_of_the_engine() {
    let renderer = test_renderer_with_sty();
    let Some(bases) = renderer.sty_file.sprite_graphic_bases() else {
        // The style file of the game is not there.
        return;
    };
    for (model, width, height) in [
        (118u16, 4u16, 4u16),
        (121, 4, 16),
        (253, 4, 24),
        (144, 4, 36),
    ] {
        let definition = crate::objects::code_object(model).expect("the code object");
        assert_eq!(definition.num_sprites, 4, "the mark has four pictures");
        let base = bases[2] as usize + definition.base_sprite as usize;
        for frame in 0..4 {
            let index = base + frame;
            let sprite = renderer
                .sty_file
                .parse_sprite(&renderer.pal_data, index, crate::sty::SpritePalette::Own)
                .expect("the picture of the mark");
            assert_eq!(
                (sprite.width, sprite.height),
                (width, height),
                "the picture of the code object {model} is {width}x{height}"
            );
        }
    }
}

/// The world has at most 360 skid marks.
///
/// The skid marks are the objects with the limit `instance_limit_kind::
/// limited_count_2` (`Object_5C::CreateObject_529C00`, reG2
/// `Source/Object_5C.cpp:3423`).
#[test]
fn the_world_has_at_most_360_skid_marks() {
    let mut renderer = renderer_with_drivable_car();
    for _ in 0..500 {
        renderer.spawn_skid_mark(SkidMark {
            x: 128.0,
            y: 128.0,
            z: 2.0,
            rotation: 0.0,
            size: SkidSize::Small,
            colour: SkidColour::Grey,
            age: 0,
        });
    }
    assert_eq!(
        renderer.skid_marks.marks.len(),
        crate::cars::skid::SKID_MARK_LIMIT,
        "the world stops making marks when it has 360 of them"
    );
}
