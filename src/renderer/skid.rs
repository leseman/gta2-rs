//! The skid marks of the cars.
//!
//! The engine lays a skid mark under every wheel of a car that slides
//! (`CarPhysics::DoSkidmarks_55E260`, reG2 `Source/CarPhysics.cpp:1907`).
//! The mark is an object of the engine: it lies flat on the ground, it is
//! drawn in the layer of the block it lies on and it lives six seconds
//! (`Object::UpdateAnimation_5257D0`).
//!
//! The rebuild keeps the marks of the world in [`MapRenderer::skid_marks`]
//! and draws them with the pictures of the code objects 118, 121, 253 and
//! 144 of the style file.

use std::collections::hash_map::Entry;
use std::collections::HashMap;

use crate::cars::physics::CarPhysics;
use crate::cars::skid::{
    update_wheel_skid_effects, SkidMark, SkidSize, SKID_FRAMES, SKID_MARK_LIMIT,
};
use crate::cars::slope::CarSurfaceType;
use crate::map::{face_tile, BlockType, GmpMap};
use crate::sty::{StyFile, StySprite};

use super::mesh::{draw_flat_sprite, sprite_layer};
use super::MapRenderer;

/// The pictures of the skid marks: the size, the colour and the frame.
type PictureKey = (u8, u8, u8);

/// A picture of a skid mark: the pixels and the texture of the picture.
struct SkidPicture {
    /// The decoded picture.
    sprite: StySprite,
    /// The texture of the picture; it is made when the mark is drawn the
    /// first time.
    texture: Option<egui::TextureHandle>,
}

/// The skid marks of the world.
pub(in crate::renderer) struct SkidMarks {
    /// The marks of the world.
    pub(in crate::renderer) marks: Vec<SkidMark>,
    /// The pictures of the marks.
    pictures: HashMap<PictureKey, SkidPicture>,
}

impl SkidMarks {
    /// No marks at all.
    pub(in crate::renderer) fn new() -> Self {
        SkidMarks {
            marks: Vec::new(),
            pictures: HashMap::new(),
        }
    }
}

/// `Map_0x370::GetSurfaceTypeBelowCoord_4E52A0`: what is under a place of
/// the ground.
///
/// The engine looks at the block below the place: the water when the tile
/// of the block is a tile of the water, a block when the block is not air
/// and nothing at all when there is no block.
pub(in crate::renderer) fn surface_type_below(
    map: &GmpMap,
    sty_file: &StyFile,
    x: f32,
    y: f32,
    z: f32,
) -> CarSurfaceType {
    let block = map.block_at(x.floor() as i32, y.floor() as i32, (z - 1.0).floor() as i32);
    let Some(block) = block else {
        return CarSurfaceType::NoBlock;
    };
    if sty_file.tile_groups.is_water(face_tile(block.lid)) {
        return CarSurfaceType::Water;
    }
    if block.block_type() != BlockType::Air {
        return CarSurfaceType::Flat;
    }
    CarSurfaceType::NoBlock
}

/// `Map_0x370::GetBlockSpec_4E00A0`: the surface group of the block under a
/// place of the ground.
///
/// The groups are the ones of the `SPEC` section of the style file: 1 is
/// no surface, 2 the grass and the dirt, 3 the road junction, 4 the water
/// and 10 the wall of grass and dirt.  The engine turns the road junction
/// into no surface (`GetSpecIgnoringRoadJunction`).
pub(in crate::renderer) fn block_spec(
    map: &GmpMap,
    sty_file: &StyFile,
    x: f32,
    y: f32,
    z: f32,
) -> u8 {
    if !(0.0..8.0).contains(&z) {
        return 0;
    }
    let Some(block) = map.block_at(x.floor() as i32, y.floor() as i32, z.floor() as i32) else {
        return 0;
    };
    if block.lid == 0 {
        return 0;
    }
    let group = sty_file.tile_groups.group(face_tile(block.lid));
    if group == 0 {
        // The tiles that are in no group have the surface "none" (1).
        return 1;
    }
    if group == 3 {
        // The road junction is no surface.
        return 1;
    }
    group
}

/// `CarPhysics::DoSkidmarks_55E260`: the skid marks of a car.
///
/// The engine lays the marks at the end of the step of the physics of the
/// car (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`), so the marks
/// are between the places of two ticks.
///
/// `view` is the rectangle the camera sees; the engine lays the marks only
/// of the cars that a player can see (`Car::IsOnScreenForAnyPlayer`).
pub(in crate::renderer) fn skid_marks_for_car(
    physics: &mut CarPhysics,
    map: &GmpMap,
    sty_file: &StyFile,
    half_w: f32,
    view: (f32, f32, f32, f32),
) -> Vec<SkidMark> {
    let (min_x, min_y, max_x, max_y) = view;
    // The renderer has no screen yet (in the tests): every car is on the
    // screen then.
    let on_screen = if !min_x.is_finite()
        || !max_x.is_finite()
        || !min_y.is_finite()
        || !max_y.is_finite()
        || max_x <= min_x
        || max_y <= min_y
    {
        true
    } else {
        physics.x >= min_x && physics.x <= max_x && physics.y >= min_y && physics.y <= max_y
    };
    // The wheels are at 7/16 of the width of the car
    // (`CarPhysics::UpdateWheelSkidEffects_55DC00`).
    let half_width = half_w * 2.0 * 7.0 / 16.0;
    let z = physics.z;
    let mut surface_below = |x: f32, y: f32| surface_type_below(map, sty_file, x, y, z);
    update_wheel_skid_effects(physics, half_width, on_screen, &mut surface_below)
}

/// The picture of a mark: the engine changes it every 45 ticks.
///
/// The white marks are the clones of the red marks with the remap 5, and
/// the engine gives them another frame time (`ObjectDefinitions::
/// CloneRemappedDefinitions_533C90`, reG2
/// `Source/ObjectDefinitions.cpp:897`).
fn skid_frame(mark: &SkidMark) -> usize {
    (mark.age / mark.colour.frame_max()) as usize % SKID_FRAMES as usize
}

/// The index of the picture of a mark in the style file.
///
/// The pictures of the marks are the code objects 118 (small), 121
/// (medium), 253 (big) and 144 (huge).
fn skid_picture_index(sty_file: &StyFile, size: SkidSize, frame: usize) -> Option<usize> {
    let definition = crate::objects::code_object(size.model())?;
    let bases = sty_file.sprite_graphic_bases()?;
    Some(bases[2] as usize + definition.base_sprite as usize + frame)
}

impl MapRenderer {
    /// A mark of the world joins the other marks.
    ///
    /// The engine stops making marks when the world has 360 of them: the
    /// skid marks are the objects with the limit `instance_limit_kind::
    /// limited_count_2` (`Object_5C::CreateObject_529C00`, reG2
    /// `Source/Object_5C.cpp:3423`).
    pub(in crate::renderer) fn spawn_skid_mark(&mut self, mark: SkidMark) {
        if self.skid_marks.marks.len() >= SKID_MARK_LIMIT {
            return;
        }
        self.skid_marks.marks.push(mark);
    }

    /// The marks of the world get older and the old ones go away.
    ///
    /// The engine takes a mark away when its animation has run through all
    /// the four pictures: the marks of the road live 180 ticks and the
    /// white marks of the water 12 (`Object::UpdateAnimation_5257D0`).
    pub(in crate::renderer) fn age_skid_marks(&mut self) {
        for mark in &mut self.skid_marks.marks {
            mark.age = mark.age.saturating_add(1);
        }
        self.skid_marks
            .marks
            .retain(|mark| mark.age < mark.colour.lifetime());
    }

    /// Draw the skid marks of the world.
    ///
    /// The marks lie flat on the ground, under the cars.
    pub(super) fn render_skid_marks(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.skid_marks.marks.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        let sty_file = self.sty_file.clone();
        // The marks and their pictures are two fields of the same struct, so
        // the marks can be read while the pictures are written.
        let MapRenderer {
            skid_marks,
            pal_data,
            ..
        } = self;
        for mark in &skid_marks.marks {
            if sprite_layer(gmp_map, mark.x, mark.y, mark.z) != layer {
                continue;
            }
            let frame = skid_frame(mark);
            let key: PictureKey = (mark.size as u8, mark.colour as u8, frame as u8);
            let Some(index) = skid_picture_index(&sty_file, mark.size, frame) else {
                continue;
            };
            // The picture of the mark: it is decoded the first time the
            // mark is drawn.
            let picture = match skid_marks.pictures.entry(key) {
                Entry::Occupied(entry) => entry.into_mut(),
                Entry::Vacant(entry) => {
                    let Some(sprite) =
                        sty_file.parse_sprite(pal_data, index, mark.colour.palette())
                    else {
                        continue;
                    };
                    entry.insert(SkidPicture {
                        sprite,
                        texture: None,
                    })
                }
            };
            if picture.texture.is_none() {
                let width = picture.sprite.width as usize;
                let height = picture.sprite.height as usize;
                if width == 0 || height == 0 {
                    continue;
                }
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [width, height],
                    &picture.sprite.pixels,
                );
                picture.texture = Some(ui.ctx().load_texture(
                    format!("skid_mark_{}_{}_{}", key.0, key.1, key.2),
                    image,
                    egui::TextureOptions::NEAREST,
                ));
            }
            let Some(texture) = picture.texture.as_ref().map(|t| t.id()) else {
                continue;
            };
            draw_flat_sprite(
                ui,
                screen,
                &camera,
                screen_scale,
                texture,
                &picture.sprite,
                mark.x,
                mark.y,
                mark.z,
                mark.rotation,
                1.0,
            );
        }
    }
}
