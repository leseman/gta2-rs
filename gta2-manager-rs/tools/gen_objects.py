"""Generate src/objects.rs from the engine's code object template table.

The table lives in `Source/ObjectDefinitions.cpp` of CriminalRETeam/gta2_re
(`gCodeObjectTemplates_6F9038`).  It tells the engine, for every code
object model, how many sprites it uses and how it behaves; the sprites
follow each other in the style file's code object range, so the sprite
index of a model is the sum of the sprite counts of the templates before
it (`ObjectDefinitions::CreateCodeObjectDefinitions_533B30`).

Run:  python3 tools/gen_objects.py
"""

import re
import urllib.request

URL = "https://raw.githubusercontent.com/CriminalRETeam/gta2_re/master/Source/ObjectDefinitions.cpp"

# The Fix16 constants the table uses.
FIX = {
    "kFpZero_6FCE08": 0.0,
    "kFpOne_6FCE0C": 1.0,
    "kFpOne64th_6FCEB0": 256 / 16384,
    "kFpQuarter_6F8FDC": 0.25,
    "kFpPoint6_6F8FF0": 9830 / 16384,
    "kFpPoint2_6F8FE0": 3276 / 16384,
    "kFpQuarter_6F8FAC": 0.25,
    "kFpPoint1_6F8FD8": 1638 / 16384,
    "kFpPoint2_6FC578": 3276 / 16384,
    "kFpHalf_6FC584": 0.5,
    "kFpTwo_6FCE10": 2.0,
    "kFpPoint01_6FCDD8": 163 / 16384,
    "kFpPoint02_6FCDE0": 327 / 16384,
    "kFpPoint4_6F8FE8": 6553 / 16384,
    "kFpThree_6FCE14": 3.0,
    "kFpHalf_6F8FEC": 0.5,
    "kFpSqrt2_6FC5A4": 23170 / 16384,
    "kFpQuarter_6FCED0": 0.25,
    "kFpEight_6FCE28": 8.0,
    "kFpOne64th_6FCEB0 * 2": 512 / 16384,
    "kFpOne64th_6FCEB0 * 8": 8 * 256 / 16384,
    "kFpQuarter_6FCE60": 0.25,
    "-kFpPoint01_6FCDD8": -163 / 16384,
}


def split_args(text):
    """Split the argument list on the commas that separate arguments."""
    args = []
    depth = 0
    current = ""
    for ch in text:
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
        if ch == "," and depth == 0:
            args.append(current)
            current = ""
        else:
            current += ch
    args.append(current)
    return args


def value(arg):
    raw = arg.strip()
    # `kFpOne64th_6FCEB0 * Fix16(48)` and friends (the closing parenthesis
    # belongs to the Fix16 call, not to the template).
    match = re.fullmatch(r"(kFpOne64th_6FCEB0) \* Fix16\((\d+)\)", raw)
    if match:
        return int(match.group(2)) * 256 / 16384
    arg = raw.rstrip(")")
    if re.fullmatch(r"-?\d+", arg):
        return int(arg)
    if arg in FIX:
        return FIX[arg]
    return None


def main():
    source = urllib.request.urlopen(URL).read().decode()
    start = source.index("gCodeObjectTemplates_6F9038,")
    end = source.index(");", start)
    body = " ".join(source[start:end].split("\n"))

    rows = []
    for entry in body.split("CodeObjectTemplate(")[1:]:
        inner = entry.split("COMMA")[0]
        if "DEFINE_GLOBAL" in inner or "MapObjectOverride" in inner:
            continue
        args = [value(a) for a in split_args(inner)]
        if len(args) != 29 or any(a is None for a in args):
            print("skipping", inner[:60])
            continue
        rows.append(args)

    # The fields the rebuild uses: the model, the sprite count, the
    # behaviour, the touch behaviour, the impact and next definitions, the
    # sprite type, the draw layer, the sprite flags, the size, the speed and
    # the "uses bullet walls" flag.
    out = []
    for v in rows:
        out.append(
            "    CodeObjectTemplate {{ model: {}, sprites: {}, behavior: {}, touch: {}, "
            "impact: {}, next: {}, sprite_type: {}, draw_layer: {}, sprite_flags: {}, "
            "width: {}, height: {}, depth: {}, speed: {}, bullet_walls: {}, "
            "lifetime: {}, frame_max: {} }},".format(
                v[0], v[1], v[2], v[6], v[3], v[4], v[14], v[21], v[22],
                fmt(v[18]), fmt(v[19]), fmt(v[20]), fmt(v[9]),
                "true" if v[25] else "false",
                v[11], v[15],
            )
        )

    with open("src/objects.rs", "w") as f:
        f.write(HEADER)
        f.write("\n".join(out))
        f.write(FOOTER)
    print("wrote src/objects.rs with", len(rows), "templates")


def fmt(v):
    if v == int(v):
        return str(int(v)) + ".0"
    return repr(round(v, 6))


HEADER = '''//! The code objects of the style file.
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
'''

FOOTER = '''];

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
'''

if __name__ == "__main__":
    main()
