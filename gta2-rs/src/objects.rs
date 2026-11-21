//! The code objects of the style file.
//!
//! The map objects (the bins, the cones, the boxes) are listed in the
//! style file's `OBJI` section, but the code objects - the pickups, the
//! phones, the bullets - are hard coded in the game.  The engine keeps
//! them in `gCodeObjectTemplates_6F9038` (`Source/ObjectDefinitions.cpp`)
//! and builds the definitions from it in
//! `ObjectDefinitions::CreateCodeObjectDefinitions_533B30`:
//!
//! ```text
//! u16 sprite_base = 0;
//! for (each template) {
//!     AllocDefinitionWithSprite_5332D0(model, sprite_types_enum::code_obj1_4,
//!                                      sprite_base, template.num_sprites);
//!     sprite_base += template.num_sprites;
//!     ...
//! }
//! ```
//!
//! So the sprites of the code objects follow each other in the style
//! file's code object range, and the sprite index of a model is the sum of
//! the sprite counts of the templates before it.
//!
//! The table is generated from the engine's source with
//! `tools/gen_objects.py`.

/// The behaviour of an object (`object_behavior_type`).
pub mod behavior {
    /// The object does not move.
    pub const STATIC_OBJECT: u8 = 0;
    /// The object blocks the peds.
    pub const STATIC_COLLISION_CHECK: u8 = 1;
    /// The object changes its sprite.
    pub const ANIMATED: u8 = 2;
    /// The object is moved by the physics.
    pub const PHYSICS: u8 = 3;
    /// The object is moved by the physics and changes its sprite.
    pub const PHYSICS_ANIMATED: u8 = 4;
    /// The object can be picked up.
    pub const PICKUP: u8 = 6;
    /// The pickup falls to the ground.
    pub const PICKUP_PHYSICS: u8 = 7;
    /// The behaviour of the pickup templates.
    ///
    /// `ObjectDefinitions::CloneRemappedDefinitions_533C90` turns the
    /// templates of the models 200..=244 into `PICKUP_PHYSICS` or
    /// `PICKUP_PHYSICS_ANIMATED`.
    pub const PICKUP_TEMPLATE: u8 = 8;
    /// The pickup falls to the ground and changes its sprite.
    pub const PICKUP_PHYSICS_ANIMATED: u8 = 9;
    /// The object is a shop.
    pub const SHOP: u8 = 10;
}

/// One code object template (`CodeObjectTemplate`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeObjectTemplate {
    /// The object model (`objects::` in `enums.hpp`).
    pub model: u16,
    /// How many sprites the object uses.
    pub sprites: u8,
    /// The behaviour of the object (`behavior`).
    pub behavior: u8,
    /// What happens when the object is touched.
    pub touch: u8,
    /// The definition the object turns into when it is hit.
    pub impact: u16,
    /// The definition the object turns into.
    pub next: u16,
    /// The sprite category the object uses.
    pub sprite_type: u8,
    /// The layer the object is drawn on.
    pub draw_layer: u8,
    /// The sprite flags.
    pub sprite_flags: u8,
    /// The width of the collision box in tiles.
    pub width: f32,
    /// The height of the collision box in tiles.
    pub height: f32,
    /// The depth of the collision box in tiles.
    pub depth: f32,
    /// The speed of the object, in tiles per tick
    /// (`CodeObjectTemplate::field_24_speed`).
    ///
    /// The bullets use it: the machine gun bullet moves 0.2 tiles per tick,
    /// the rocket 0.4.
    pub speed: f32,
    /// How many ticks a frame of the object is shown
    /// (`CodeObjectTemplate::field_3C_next_frame_max`).
    ///
    /// The engine counts the frames of an animated object up to this
    /// number before it changes to the next one.
    pub frame_max: u8,
    /// How many ticks the object lives
    /// (`CodeObjectTemplate::field_2C_next_definition_timer`).
    ///
    /// The engine counts it down and turns the object into its next
    /// definition when it is over; the bullets have no next definition, so
    /// they disappear.
    pub lifetime: i8,
    /// Does the object use the bullet walls
    /// (`CodeObjectTemplate::field_60_uses_bullet_walls`)?
    ///
    /// `Object::GetMovementRegionSize_5222B0` gives such an object a region
    /// of two tiles instead of one, so the bullets collide with it.
    pub bullet_walls: bool,
}

/// The code object templates, in the order of the engine's table.
///
/// The order matters: the sprites of the code objects follow each other
/// in the style file in exactly this order.
pub const CODE_OBJECT_TEMPLATES: &[CodeObjectTemplate] = &[
    CodeObjectTemplate { model: 149, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 109, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 257, sprites: 1, behavior: 0, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 111, sprites: 5, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 1 },
    CodeObjectTemplate { model: 247, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 5, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 0 },
    CodeObjectTemplate { model: 266, sprites: 1, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 0 },
    CodeObjectTemplate { model: 175, sprites: 5, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 5, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 254, sprites: 3, behavior: 3, touch: 7, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 4, width: 0.0, height: 0.0, depth: 0.0, speed: 0.199951, bullet_walls: true, lifetime: 25, frame_max: 0 },
    CodeObjectTemplate { model: 129, sprites: 0, behavior: 0, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.599976, height: 0.599976, depth: 0.25, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 132, sprites: 0, behavior: 2, touch: 0, impact: 42, next: 42, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 120, frame_max: 1 },
    CodeObjectTemplate { model: 122, sprites: 0, behavior: 0, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 0.03125, depth: 0.25, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 130, sprites: 0, behavior: 10, touch: 6, impact: 131, next: 131, sprite_type: 1, draw_layer: 7, sprite_flags: 0, width: 1.0, height: 1.0, depth: 1.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 131, sprites: 0, behavior: 10, touch: 3, impact: 130, next: 130, sprite_type: 1, draw_layer: 7, sprite_flags: 0, width: 1.0, height: 1.0, depth: 1.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 139, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 200, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 201, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 202, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 203, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 204, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 205, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 206, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 207, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 208, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 209, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 210, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 211, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 212, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 213, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 214, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 215, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 216, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 217, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 218, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 4 },
    CodeObjectTemplate { model: 219, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 220, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 221, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 222, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 223, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 224, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 225, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 226, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 227, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 228, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 229, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 230, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 231, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 232, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 233, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 234, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 235, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 236, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 237, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 238, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 239, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 240, sprites: 8, behavior: 8, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 241, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 242, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 243, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 244, sprites: 1, behavior: 6, touch: 9, impact: 0, next: 0, sprite_type: 4, draw_layer: 7, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 134, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 30, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 252, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 32, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 260, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 32, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 261, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 32, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 262, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 32, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 135, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 10, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 136, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 29, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 140, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 30, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 263, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 31, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 137, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 8.0, height: 8.0, depth: 2.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 258, sprites: 0, behavior: 0, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.599976, height: 0.599976, depth: 0.25, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 142, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 15, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 150, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 17, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 143, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 141, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 167, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 1.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 168, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.015625, height: 1.0, depth: 1.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 169, sprites: 0, behavior: 1, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 1.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 197, sprites: 8, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 29, sprite_flags: 133, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 1 },
    CodeObjectTemplate { model: 114, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 194, sprites: 0, behavior: 3, touch: 8, impact: 194, next: 194, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.25, height: 0.25, depth: 0.25, speed: 1.0, bullet_walls: true, lifetime: 1, frame_max: 0 },
    CodeObjectTemplate { model: 284, sprites: 2, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 11, sprite_flags: 4, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 9 },
    CodeObjectTemplate { model: 183, sprites: 4, behavior: 4, touch: 0, impact: 182, next: 40, sprite_type: 4, draw_layer: 10, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.099976, bullet_walls: true, lifetime: 12, frame_max: 2 },
    CodeObjectTemplate { model: 195, sprites: 0, behavior: 3, touch: 7, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.25, height: 0.25, depth: 0.25, speed: 1.0, bullet_walls: true, lifetime: 1, frame_max: 0 },
    CodeObjectTemplate { model: 199, sprites: 0, behavior: 3, touch: 7, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.25, height: 0.25, depth: 0.25, speed: 3.0, bullet_walls: true, lifetime: 1, frame_max: 0 },
    CodeObjectTemplate { model: 285, sprites: 0, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 283, sprites: 0, behavior: 0, touch: 11, impact: 285, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.5, height: 0.5, depth: 0.5, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 166, sprites: 0, behavior: 1, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.015625, height: 1.414185, depth: 2.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 280, sprites: 0, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 248, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 286, sprites: 8, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 5, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 165, sprites: 0, behavior: 11, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 171, sprites: 0, behavior: 11, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 172, sprites: 0, behavior: 11, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 173, sprites: 0, behavior: 11, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 287, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 288, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 289, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 290, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 291, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 292, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 293, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 161, sprites: 0, behavior: 1, touch: 9, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 138, sprites: 4, behavior: 4, touch: 7, impact: 39, next: 39, sprite_type: 4, draw_layer: 10, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: true, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 112, sprites: 205, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 163, sprites: 1, behavior: 0, touch: 1, impact: 164, next: 164, sprite_type: 4, draw_layer: 1, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 164, sprites: 2, behavior: 2, touch: 6, impact: 185, next: 185, sprite_type: 4, draw_layer: 1, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 10 },
    CodeObjectTemplate { model: 281, sprites: 1, behavior: 0, touch: 11, impact: 282, next: 0, sprite_type: 4, draw_layer: 10, sprite_flags: 0, width: 0.75, height: 0.8125, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 282, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 10, sprite_flags: 0, width: 0.75, height: 0.8125, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 256, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 253, sprites: 4, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 45 },
    CodeObjectTemplate { model: 144, sprites: 4, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 45 },
    CodeObjectTemplate { model: 121, sprites: 4, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 45 },
    CodeObjectTemplate { model: 118, sprites: 4, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 45 },
    CodeObjectTemplate { model: 295, sprites: 8, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 5, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: -1, frame_max: 3 },
    CodeObjectTemplate { model: 128, sprites: 1, behavior: 3, touch: 7, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 4, width: 0.0, height: 0.0, depth: 0.0, speed: 0.399963, bullet_walls: true, lifetime: 50, frame_max: 0 },
    CodeObjectTemplate { model: 192, sprites: 0, behavior: 3, touch: 8, impact: 259, next: 259, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.25, height: 0.25, depth: 0.25, speed: 0.399963, bullet_walls: true, lifetime: 8, frame_max: 0 },
    CodeObjectTemplate { model: 259, sprites: 5, behavior: 2, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 2, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 1 },
    CodeObjectTemplate { model: 148, sprites: 2, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 28, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 170, sprites: 1, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 29, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 255, sprites: 3, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 4, draw_layer: 32, sprite_flags: 4, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 294, sprites: 0, behavior: 0, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 1.0, height: 1.0, depth: 1.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 113, sprites: 0, behavior: 5, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 278, sprites: 0, behavior: 12, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 279, sprites: 0, behavior: 12, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.0, height: 0.0, depth: 0.0, speed: 0.0, bullet_walls: false, lifetime: 0, frame_max: 0 },
    CodeObjectTemplate { model: 198, sprites: 0, behavior: 3, touch: 8, impact: 198, next: 198, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.25, height: 0.25, depth: 0.25, speed: 1.0, bullet_walls: true, lifetime: 1, frame_max: 0 },
    CodeObjectTemplate { model: 251, sprites: 0, behavior: 3, touch: 0, impact: 0, next: 0, sprite_type: 1, draw_layer: 0, sprite_flags: 0, width: 0.25, height: 0.25, depth: 0.25, speed: 0.0, bullet_walls: true, lifetime: 1, frame_max: 0 },];

/// The definition of a code object, with its sprite range resolved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CodeObject {
    /// The template the object is built from.
    pub template: CodeObjectTemplate,
    /// The first sprite of the object, relative to the code object range.
    pub base_sprite: u16,
    /// How many sprites the object has.
    pub num_sprites: u8,
}

/// Look up the definition of a code object model.
pub fn code_object(model: u16) -> Option<CodeObject> {
    let mut base_sprite = 0u16;
    for template in CODE_OBJECT_TEMPLATES {
        if template.model == model {
            return Some(CodeObject {
                template: *template,
                base_sprite,
                num_sprites: template.sprites,
            });
        }
        base_sprite += template.sprites as u16;
    }
    None
}

/// The model whose sprites a bullet uses.
///
/// `ObjectDefinitions::CloneRemappedDefinitions_533C90` clones the
/// definition of the machine gun bullet (254) for the invisible bullet
/// (154), the pistol bullet (265) and the electro baton bullet (277), so
/// all of them use the three sprites of the machine gun bullet.
pub fn bullet_sprite_model(model: u16) -> u16 {
    match model {
        154 | 265 | 277 => 254,
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The weapon pickups and the powerups are code objects with eight
    /// sprites each.
    #[test]
    fn the_pickups_are_code_objects() {
        // The weapon pickups and the powerups; the secret token (266) is
        // picked up as well, but it behaves like a static object.
        for model in [200u16, 201, 230, 231] {
            let object = code_object(model).unwrap_or_else(|| panic!("model {model}"));
            assert!(
                object.template.behavior == behavior::PICKUP_TEMPLATE
                    || object.template.behavior == behavior::PICKUP
                    || object.template.behavior == behavior::PICKUP_PHYSICS
                    || object.template.behavior == behavior::PICKUP_PHYSICS_ANIMATED,
                "model {model} is not a pickup: {:?}",
                object.template
            );
        }
        let token = code_object(266).expect("the secret token");
        assert_eq!(token.template.behavior, behavior::STATIC_COLLISION_CHECK);
    }

    /// The sprites of the code objects follow each other in the table's
    /// order.
    #[test]
    fn the_sprites_follow_the_table() {
        let health = code_object(230).unwrap();
        let armour = code_object(231).unwrap();
        assert_eq!(health.num_sprites, 8);
        assert_eq!(
            armour.base_sprite,
            health.base_sprite + health.num_sprites as u16,
            "the armour follows the health"
        );
    }
}
