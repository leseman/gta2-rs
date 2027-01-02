//! GTA2 map renderer for egui.
//!
//! Renders GMP maps using STY tile graphics with the game's authentic
//! semi-3D radial projection (see `CriminalRETeam/gta2_re`
//! `MapRenderer.cpp`).
//!
//! Projection (MapRenderer::ProjectVert_46BC70):
//!     inv_depth(z) = 1 / (cam_z + 8 - z)
//!     sx = (x - cam_x) * screen_scale * inv_depth(z) + center_x
//!     sy = (y - cam_y) * screen_scale * inv_depth(z) + center_y
//! where `screen_scale = screen_px_width * zoom` is the engine's
//! `Camera::field_60_screen_scale.x` (`Camera::UpdateBoundaries_435B90`).
//! The scale therefore follows the window width: the same number of tiles is
//! on screen at any resolution, so the ped's apparent speed does not depend
//! on the window size.  With the engine's zoom (0.887451) and its street
//! camera height (z = 1) that is 7.89 tiles across a 640 px wide window.
//!
//! Each stored block occupies one world level [z, z+1].  Sides connect the
//! bottom (z) projection to the top (z+1) projection and the lid is drawn on
//! top.  A side is only drawn from the side it faces: the engine's `draw_*`
//! functions cull a face whose projected top/bottom vertices invert, which
//! for a vertical wall is exactly "the camera is behind this wall", and a
//! wall facing away would otherwise paint over a nearer front-facing face
//! (a diagonal cut face, another cell's lid) in the painter's order.
//! `flat` (fence) faces additionally follow the engine's
//! `RenderFlatBlock_4F66C0` rules: the opposite face is mirrored onto the
//! flat face's edge and the normal face is suppressed, so a fence is one
//! two-sided plane instead of two parallel walls.  The two copies are
//! coplanar and face opposite ways, so only the copy facing the camera is
//! emitted; otherwise the away-facing copy bleeds through the transparent
//! parts of the near one.  Painter's algorithm:
//! layers ascending z, cells within a
//! layer sorted far -> near (radial distance from the camera centre to the
//! cell centre), and
//! faces within a block in the engine's order (left, right, top, bottom, lid).
//! Each z-layer is one mesh so sprites can be drawn between layer meshes in
//! the engine's order, preserving painter order exactly.

pub(in crate::renderer) use crate::map::{
    face_flat, face_lighting, face_tile, partial_block_rect, slope_gradient, walkable_top,
    BlockInfo, BlockType, FaceSide, GmpMap, MapLight, SlopeDirection, ZoneInfo,
};
use crate::renderer::hud::MESSAGE_PRIORITY_NORMAL;
pub(in crate::renderer) use crate::sty::{StyFile, StySprite, StyTile};
pub(in crate::renderer) use crate::sty_font::StyFont;
pub(in crate::renderer) use crate::tile_anim::TileAnimations;
pub(in crate::renderer) use eframe::egui;
pub(in crate::renderer) use std::collections::{HashMap, VecDeque};
pub(in crate::renderer) use std::sync::Arc;

mod ambulance;
mod arrows;
mod camera;
mod car;
mod car_collision;
mod car_response;
mod car_standing;
mod car_sweep;
mod combat;
mod cranes;
mod crushers;
mod electric;
mod gang_hud;
mod hud;
mod lighting;
mod mesh;
mod minimap;
mod peds;
mod player;
mod powerups;
mod shop;
mod skid;
mod sounds;
mod threats;
mod traffic;
mod traffic_lights;
pub(super) mod transport;
mod voices;

pub use self::camera::MapCamera;
use self::car::{can_be_entered_by_ped, CAR_ENTER_SPEED, CAR_NEARLY_STOPPED};
use self::combat::{Bullet, Explosion, ThrownObject, WeaponIcon};
use self::lighting::LightGrid;
pub use self::mesh::TileTextureCache;
use self::mesh::{engine_angle, MapObjectSprite, ScriptObjectSprite, VOID_COLOR};
pub use self::peds::DummyLook;
use self::peds::{
    camera_view_bounds, cars_block_move_index, Ped, PedRng, PedSpriteSet, PED_HALF_SIZE,
    PUNCH_REACH,
};
use self::player::{
    car_distance, fall_step, CarAnimState, CarTransition, FrameAnim, PlayerAnim,
    CAR_ENTER_DISTANCE, CAR_ENTER_RANGE, GAME_TICK, PLAYER_WALK_SPEED,
};
pub use self::player::{FallState, Player, PlayerSprites, MAX_SCORE};
use self::powerups::POWERUP_DURATION;
pub use self::powerups::{PowerUp, PowerUps};
use self::skid::SkidMarks;
pub(crate) use self::sounds::ScriptSoundOfTick;
use self::traffic::police::PolicePursuit;
use self::traffic::{CarKind, ParkedCarSprite, TrafficModels};

/// The engine's angle convention (`Ang16`).
///
/// `Ang16` counts four units per degree.  `Ang16::PolarToCartesian_451730`
/// turns an angle into the direction `(sin, cos)`, and the engine uses that
/// direction for the movement:
///
/// * `CarPhysics.cpp`: `field_40_linvel_1.SetFromPolar_41E210(len, sprite_rotation)`
/// * `char.cpp`: `nx = x + sine(rotation) * velocity`
///
/// `ReturnAngleFromRoadDirection_4F7940` maps the road arrow directions onto
/// angles - "up" (north) is 180 degrees, "right" (east) is 90, "down"
/// (south) is 0 and "left" (west) is 270 - and the car spawned on such an
/// arrow drives along it.  So with the world's x axis pointing east and its
/// y axis pointing south:
///
/// | angle | direction | screen |
/// |---|---|---|
/// | 0 | south (+y) | down |
/// | 90 | east (+x) | right |
/// | 180 | north (-y) | up |
/// | 270 | west (-x) | left |
///
/// The angle grows counter-clockwise on the screen.
///
/// The sprite art follows the same rotation: `RotateByAngle_40F6B0` turns
/// the sprite's top edge towards `(-sin, -cos)`, so the sprite's *bottom*
/// edge points along the movement.  The GTA2 ped art is drawn with the ped's
/// head at the bottom of the image (the hair in the middle, the face below
/// it and the trailing foot above it), which is why the head ends up in
/// front of the moving ped.
#[allow(dead_code)]
pub(in crate::renderer) fn angle_convention() {}

/// How far the sound of a crash is heard (tiles).
///
/// `sound_obj::ProcessType6_CollisionSoundQueue_413760` (reG2
/// `Source/sound_obj.cpp:1286`): the sound of a crash is heard up to five
/// tiles (`CalculateDistance(Fix16(5))`).
const CRASH_SOUND_DISTANCE: f32 = 5.0;

/// The ticks the player stays wanted without a new crime before the wanted
/// level is cleared again (30 s at 30 Hz): the engine's cool-down of the
/// first star (`Police.cpp:584`, `mWantedTimer >= 900`).
const WANTED_COOLDOWN_TICKS: u32 = 900;

/// The ticks the recent crime timer runs after a crime (`Ped::
/// SetRecentCrimeTimer`, `Ped.cpp:767`: `mRecentCrimeTimer = 2`).  While it
/// runs, a cop in sight engages the player even below the first star
/// (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6241`), which is how a single
/// crime that is worth less than a star - a punch or a run-over kill of a
/// civilian, 100 points - still brings the police.
pub(in crate::renderer) const RECENT_CRIME_TICKS: u32 = 2;

/// How far the sound of the damage of a car is heard (tiles).
///
/// `sound_obj::HandleCarDamageSound_4174B0` (reG2
/// `Source/sound_obj.cpp:2355`): the sound of the damage of a car is heard
/// up to seven tiles (`VolCalc(vol, Fix16(7), ...)`).
pub(in crate::renderer) const DAMAGE_SOUND_DISTANCE: f32 = 7.0;

/// How far the alarm of a car is heard (tiles).
///
/// `sound_obj::HandleCarAlarmSound_417680` (reG2
/// `Source/sound_obj.cpp:2286`): the alarm of a car is heard up to twelve
/// and a half tiles (`VolCalc(50, Fix16(204800, 0), ...)`, and 204800 is
/// twelve and a half tiles).
pub(in crate::renderer) const ALARM_SOUND_DISTANCE: f32 = 12.5;

/// How far the sound of a burning car is heard (tiles).
///
/// `sound_obj::ProcessOtherObjects` (reG2 `Source/sound_obj.cpp:5606`): the
/// sound of a burning car is heard up to seven tiles
/// (`CalculateDistance(Fix16(49))` - 49 is seven squared - and
/// `VolCalc(volume, Fix16(7), ...)`).
pub(in crate::renderer) const CAR_FIRE_SOUND_DISTANCE: f32 = 7.0;

/// The loudness of a sound of the world at a distance from the player.
///
/// `sound_obj::CalcVolume_41A3F0` (reG2 `Source/sound_obj.cpp:4001`): the
/// loudness of a sound of the world falls off with the square of the
/// distance to the player: the sound is as loud as it is at the place of
/// the sound, and it is gone at the distance that is heard.
///
/// The engine computes it in `sound_obj::VolCalc_419070` (reG2
/// `Source/sound_obj.cpp:3479`); the distance that is heard is the one of
/// the sound itself (the sound of a door is heard up to seven and a half
/// tiles, the sound of a crash up to five tiles).
pub(in crate::renderer) fn sound_volume(
    base_volume: u8,
    distance: f32,
    max_distance: f32,
) -> Option<u8> {
    if max_distance <= 0.0 || distance >= max_distance {
        // The sound is too far away to be heard.
        return None;
    }
    let falloff = (max_distance - distance) / max_distance;
    let volume = (falloff * falloff * base_volume as f32).round();
    let volume = volume.clamp(0.0, 127.0) as u8;
    if volume == 0 {
        return None;
    }
    Some(volume)
}

/// The loudness of the sound of a crash at a distance.
///
/// `sound_obj::ProcessType6_CollisionSoundQueue_413760` (reG2
/// `Source/sound_obj.cpp:1286`): the sound of a crash is heard up to five
/// tiles (`CalculateDistance(Fix16(5))`).
fn crash_volume(base_volume: u8, distance: f32) -> Option<u8> {
    sound_volume(base_volume, distance, CRASH_SOUND_DISTANCE)
}

/// Movement intent for the player, filled from the Manager-configured
/// controls (`[control] "0".."3"`: forward, backward, strafe left, strafe
/// right, and `"6"`: jump).
///
/// The left and right buttons no longer turn the ped - the mouse does that
/// (see [`PlayerInput::aim`]) - they step it sideways, a rebuild extension
/// the original game does not have (see the notes, §25).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerInput {
    pub forward: bool,
    pub backward: bool,
    /// Step to the ped's left: 90° left of its facing.
    pub strafe_left: bool,
    /// Step to the ped's right: 90° right of its facing.
    pub strafe_right: bool,
    /// The attack button is held down (`input_bit::Attack`).
    ///
    /// The engine keeps the ped attacking while the button is held
    /// (`Player::HandleControls_5668D0` calls `Ped::SetAttacking_4A5010`
    /// every tick).  Without a weapon the attack is a punch.
    pub attack: bool,
    /// The jump button was pressed during this frame.
    ///
    /// The engine reacts to the *rising edge* of the jump bit
    /// (`Player::field_8A_hand_brake_or_jump_changed`), so this must only be
    /// set on the frame the key goes down.
    pub jump: bool,
    /// The jump button is held down (`input_bit::HandbrakeJump`).
    ///
    /// The same key is the handbrake of the car
    /// (`Player::DoCarControlInputs_566C30`), and the handbrake counts
    /// while it is held, so the driving needs the held state and not the
    /// rising edge.
    pub hand_brake: bool,
    /// The direction the player sprite should face, in degrees (the
    /// engine's `Ang16` / 4, 0 = south).
    ///
    /// This is the direction of the mouse pointer on the ground plane, so
    /// the ped can be steered with the mouse like in a third person game.
    /// When it is set it takes over from the turn keys.
    pub aim: Option<f32>,
    /// The "next weapon" button was pressed during this frame
    /// (`input_bit::NextWeapon`).
    pub next_weapon: bool,
    /// The "previous weapon" button was pressed during this frame
    /// (`input_bit::PrevWeapon`).
    pub prev_weapon: bool,
    /// The "special" button is held down (`input_bit::Special1`).
    ///
    /// The key is the horn of the car and the switch of the emergency lights
    /// of the emergency vehicles (`Car::HandleSpecialInput_441800`).  On foot
    /// the player burps and farts with it.
    pub special: bool,
}

/// A sound-making event of a weapon or an attack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeaponSound {
    /// A weapon was fired; which sound depends on which weapon.
    Fire(crate::weapons::WeaponType),
    /// A punch hit a ped.
    PunchHit,
    /// An explosion (rocket, grenade, car, ...); a thrown molotov
    /// burning where it lands.
    Explosion,
}

/// A step taken by the player on the floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Footstep {
    /// The surface group of the tile under the ped (`SPEC`, 1..=10; 0 =
    /// the tile is in no group; the group 4 is the water).  Which sound
    /// the steps make follows the group.
    pub surface: u8,
    /// The variant of the sound of the steps, 1..=4; the ped cycles
    /// through them.
    pub variant: u8,
}

/// Renderer for GTA2 maps with authentic semi-3D depth.
pub struct MapRenderer {
    /// The style file of the city.
    ///
    /// The file is shared with the fonts of the HUD, so the data of the file
    /// is not copied.
    pub sty_file: Arc<StyFile>,
    pub tiles: Vec<StyTile>,
    pub(in crate::renderer) texture_cache: TileTextureCache,
    pub(in crate::renderer) camera: MapCamera,
    /// The scripted player character, if the level has a `PLAYER_PED`.
    pub(in crate::renderer) player: Option<Player>,
    /// True = Dusk (dynamic lighting pass), false = Noon (flat shading only).
    pub lighting: bool,
    /// Ambient level from the level script, 0..1.
    pub ambient: f32,
    /// Global face-shading level from the level script (default 15).
    pub shading_level: u8,
    /// Static GMP lights (already parsed from `LGHT`).
    pub(in crate::renderer) lights: Vec<MapLight>,
    pub(in crate::renderer) light_grid: LightGrid,
    /// The dynamic lights of the world (the engine's `Light`, reG2
    /// `Source/Light.hpp`): rebuilt every tick by their producers - the
    /// train cab's headlight for now - and shaded with the static lights
    /// (`light_sum`) while the level is lit.
    pub(in crate::renderer) dynamic_lights: Vec<lighting::DynamicLight>,
    /// The map's tile animations and their playback state (`ANIM` chunk).
    pub(in crate::renderer) tile_animations: TileAnimations,
    /// The map's objects (`MOBJ` chunk) with their decoded sprites.
    pub(in crate::renderer) map_objects: Vec<MapObjectSprite>,
    /// The objects the level script places.
    pub(in crate::renderer) script_objects: Vec<ScriptObjectSprite>,
    /// The parked cars the level script places.
    pub(in crate::renderer) parked_cars: Vec<ParkedCarSprite>,
    /// The script doors of the level (`SET_DOOR_MANUAL` / `OPEN_DOOR` /
    /// `CLOSE_DOOR` / `SET_DOOR_AUTO` / `UPDATE_DOOR` operate on them).
    pub(in crate::renderer) doors: Vec<crate::script::Door>,
    /// The id of the next script ped group (`PedGroup::New` takes one from
    /// the pool); the ids are never reused, so the group membership of the
    /// peds stays index-stable while the ped pool shifts.
    pub(in crate::renderer) next_group_id: u32,
    /// The formation type of each script ped group, by its id
    /// (`PedGroup::mGroupType`, `SET_GROUP_TYPE`): 0 = the members follow
    /// the leader, 1 = chain (each member follows the member before it,
    /// the first the leader).
    pub(in crate::renderer) group_types: HashMap<u32, i16>,
    /// The skid marks of the world (`CarPhysics::DoSkidmarks_55E260`).
    ///
    /// The marks lie on the ground under the cars that slide; they live
    /// six seconds and the world has at most 360 of them.
    pub(in crate::renderer) skid_marks: SkidMarks,
    /// The parked cars that were destroyed.
    ///
    /// The explosion of a car takes it out of the world, but the level's
    /// parked cars are back when the player comes back from the hospital
    /// (the notes §28.9).
    pub(in crate::renderer) destroyed_cars: Vec<ParkedCarSprite>,
    /// The cars loaded on a trailer by `PUT_CAR_ON_TRAILER`:
    /// (the loaded car's variable, the trailer's variable, its model).
    /// Their picture rides on the trailer as cargo; the snapshot still
    /// reports them standing on the trailer (`IS_TRAILER_ATT`).
    pub(in crate::renderer) loaded_cargo: Vec<(u16, u16, u16)>,
    /// The HUD icons of the weapons, decoded from the style file's user
    /// sprites (`Hud_PlayerStats::DrawAmmo_5D6060` draws the user sprite
    /// `weapon + 85`).
    pub(in crate::renderer) weapon_icons: Vec<Option<WeaponIcon>>,
    /// The figures of the HUD that are not the weapons: the arrows of the
    /// gangs and the segments of the bars of respect, decoded from the user
    /// sprites of the style file (`Hud_GangRespectBars::
    /// DrawGangRespectBars_5CFA70`).
    pub(in crate::renderer) hud_figures: Vec<Option<WeaponIcon>>,
    /// The bullets in flight.
    pub(in crate::renderer) bullets: Vec<Bullet>,
    /// The objects the player threw (the molotov, the grenade).
    pub(in crate::renderer) thrown: Vec<ThrownObject>,
    /// The objects dropped from the car of the player (the mines and
    /// the oil slicks of the car shops).
    pub(in crate::renderer) dropped: Vec<crate::renderer::combat::DroppedObject>,
    /// The explosions.
    pub(in crate::renderer) explosions: Vec<Explosion>,
    /// The blasts of the explosions: the engine's damage side of them
    /// (`Explosion::ApplyBlastDamage`), kept apart from the fireball
    /// pictures so the two do not hold each other up.
    pub(in crate::renderer) blasts: Vec<crate::renderer::combat::Blast>,
    /// The segments of the electric arcs of this tick
    /// (`DrawElectricArc_4CCBD0`).
    pub(in crate::renderer) electro_arcs: Vec<crate::renderer::combat::ArcSegment>,
    /// The segments of the flame stream of the flamethrower
    /// (`EmitFlameStreamSegment_53F4C0`).
    pub(in crate::renderer) flame_stream: Vec<crate::renderer::combat::FlameSegment>,
    /// The flame sprites of the fire that burns a ped or the player
    /// (`Char::DrawFlamesAndStartScreamTimer_545430`): the explosion
    /// sprites 96..99 of the object 112, decoded once.
    pub(in crate::renderer) ped_fire_sprites: Vec<crate::sty::StySprite>,
    /// The uploaded textures of the [`ped_fire_sprites`](Self::ped_fire_sprites).
    pub(in crate::renderer) ped_fire_textures: Vec<Option<egui::TextureHandle>>,
    /// The time of the day in minutes since midnight.
    ///
    /// One real second is one in-game minute, like in GTA San Andreas.
    pub clock: f32,
    /// The fonts of the style file: the HUD is drawn with font 1 of them.
    ///
    /// The original game draws the text of the city with the fonts of the
    /// style file of the city (`wil`, `bil`, `ste`), not with a font of its
    /// own (the notes §28.3).
    pub(in crate::renderer) hud_font: StyFont,
    /// The palette data, needed to decode the map object sprites.
    pub(in crate::renderer) pal_data: Option<crate::sty::PaletteData>,
    /// Engine logic ticks accumulated since the last tick update.
    pub(in crate::renderer) tick_accum: f32,
    /// The rectangle the map was last drawn into.
    ///
    /// The mouse position is in window coordinates, so the pointer has to be
    /// moved into this rectangle before it can be unprojected.
    pub(in crate::renderer) screen_rect: egui::Rect,
    /// The aim of the mouse of the last frame (`PlayerInput::aim`,
    /// degrees): while the player drives a tank the turret turns toward
    /// it (`Car::RotateRoofObjectTowardTarget_440C10` with the mouse aim,
    /// the port's twin-stick aiming).  `None` before the first frame.
    pub(in crate::renderer) player_aim: Option<f32>,
    /// The pedestrian population (`PedManager`).
    pub(in crate::renderer) peds: Vec<Ped>,
    /// The decoded ped sprite sets, keyed by `(graphic, remap)`.
    pub(in crate::renderer) ped_sprites: HashMap<(u16, u8), PedSpriteSet>,
    /// The side of the view the next pedestrian spawns on
    /// (`gSpawnSide_6787C8`): 0 = left, 1 = top, 2 = right, 3 = bottom.
    pub(in crate::renderer) ped_spawn_side: i32,
    /// The position along the spawn side (`gSpawnIndex_6787C9`).
    pub(in crate::renderer) ped_spawn_index: i32,
    /// Whether the view was populated with pedestrians at the start of
    /// the area (only when zoomed out past the classic framing; at the
    /// classic framing the edge spawner fills the small view quickly
    /// enough on its own, exactly like the engine).
    pub(in crate::renderer) peds_seeded: bool,
    /// The pedestrian RNG (`gRng_6F6784`).
    pub(in crate::renderer) ped_rng: PedRng,
    /// How the dummy peds are drawn because of a cheat code.
    ///
    /// The peds that are already on the screen keep their own look; the
    /// ones that come after get this one.
    pub(in crate::renderer) dummy_look: Option<DummyLook>,
    /// The traffic spawn counter (`Player::field_680_traffic_spawn_counter`).
    ///
    /// The engine counts up to the zone's traffic density and spends one car
    /// when it reaches it; the rebuild does the same so a dense zone really
    /// gets more cars than a sparse one.
    pub(in crate::renderer) traffic_counter: u16,
    /// The traffic car models that may spawn, sorted by their rating.
    ///
    /// `CarManager::DistributeCarsByRating_444980` builds the three lists
    /// from the `CARI` `rating` byte; the rebuild keeps them together and
    /// picks by the zone's good/bad ratios.
    pub(in crate::renderer) traffic_models: TrafficModels,
    /// The gangs of the level.
    ///
    /// A gang belongs to a zone of the map of the type
    /// [`crate::map::GANG_ZONE_TYPE`], and the level script gives it its
    /// remap, its weapons and its car (`SET_GANG_INFO`, reG2
    /// `Source/Gang.cpp`).  The members of a gang walk where its zone is,
    /// and its cars drive there.
    pub(in crate::renderer) gangs: crate::gangs::Gangs,
    /// The script VM that runs the level script and the missions
    /// (`ScriptManager`): created by the game at level load
    /// (`set_script_manager`), stepped on the logic tick
    /// (`execute_scripts`).
    pub(in crate::renderer) script_manager: Option<crate::script::ScriptManager>,
    /// The GTA2 tokens collected in this level (`GameSession::
    /// mSecretTokensCollected`, reG2 `Source/GameSession.hpp:31`): the
    /// engine clears the count on every level load (`Game.cpp:184`) and
    /// a save restores it, so it is the progress of the level and of
    /// the saves of it; the stats screen shows it (`pbon`, of the 50
    /// hardcoded total, `Hud.cpp:3458-3465`).
    pub(in crate::renderer) secret_tokens_collected: u32,
    /// The declaring variables of the tokens collected, so a loaded
    /// save does not put them back (`restore_secret_tokens`).  This is
    /// the rebuild's stand-in for the engine's `mUncollectedTokens`
    /// array of 50 slots (`Object_5C.hpp:459`, saved at
    /// `ScriptManager.cpp:375-377`): the variables name the tokens of
    /// the level the way the engine's slots name its tokens, without
    /// the cursor of the engine.
    pub(in crate::renderer) collected_tokens: Vec<usize>,
    /// A GTA2 token was collected this tick: the game plays the jingle
    /// of it (`sound_obj::SelectObjectImpactSound`, `sound_obj.cpp:
    /// 1106-1110`: the sample 34 of the bank, a 2D sound).
    pub(in crate::renderer) pending_token_sound: bool,
    /// The guidance arrows of the HUD (`Hud_Arrow_7C_Array`): the pool of
    /// 17, serviced on the tick and drawn by `draw_hud_arrows`.
    pub(in crate::renderer) hud_arrows: Vec<arrows::HudArrow>,
    /// The pool slots of the script arrows, by their arrow variable
    /// (`SCR_POINTER::mArrow` of the `ARROW_DEC` command).
    pub(in crate::renderer) script_arrow_slots: HashMap<u16, usize>,
    /// The script variable of the player's ped (the `PLAYER_PED`
    /// command index): the snapshot the VM checks reads the player
    /// under it.
    pub(in crate::renderer) player_var_index: usize,
    /// Whether the automatic gang arrows were placed for this level
    /// (`place_gang_phone` + `SetNewGangArrow` of the declaration pass).
    pub(in crate::renderer) gang_arrows_placed: bool,
    /// A phone target died this tick: run the info-phone orphan sweep
    /// (`mArrows.mCheckInfoPhones`).
    pub(in crate::renderer) arrow_check_info_phones: bool,
    /// The places of the ringing phones since `take_phone_ring` was called:
    /// the ring every 130 frames of a ringing phone within earshot
    /// (`sound_obj.cpp:5474-5490`).
    pub(in crate::renderer) pending_phone_rings: Vec<(f32, f32)>,
    /// The per-model handling read from the city's `.gci` file
    /// (`nyc.gci`, `ModelPhysics`).
    pub(in crate::renderer) model_physics: crate::cars::CarInfoTable,
    /// The junction graph of the road network (the `RGEN` chunk of the
    /// map).
    ///
    /// The engine's `RouteFinder` reads it while it loads the map
    /// (`RouteFinder::Load_RGEN_588B30`); the traffic AI uses it to plan
    /// the turns at the junctions.
    pub(in crate::renderer) route_graph: crate::map::RouteGraph,
    /// The wanted level of the player (0..=6); it scales the traffic
    /// density down when the police are after the player.  It is the star
    /// count derived from [`MapRenderer::wanted_points`]
    /// (`Ped::get_wanted_star_count`, `Ped.cpp:11048`) and it is what the
    /// cop heads of the HUD draw.
    pub(in crate::renderer) wanted_level: u8,
    /// The wanted points of the player (`Ped::mWantedPoints`), 0..=12000.
    /// The crimes add to them (`Ped::add_wanted_points`, `Ped.cpp:12017`)
    /// and the star count (the wanted level) follows.
    pub(in crate::renderer) wanted_points: i16,
    /// The ticks the player has been wanted without a new crime; at 900
    /// (30 s) the wanted level is cleared again - the engine's cool-down of
    /// the first star (`Police.cpp:584`, `mWantedTimer >= 900`).
    pub(in crate::renderer) wanted_cooldown: u32,
    /// The maximum wanted stars the police answer to
    /// (`Police::mMaxWantedStars`, `CHANGE_POLICE`): the star count is
    /// capped at it.  6 (all of them) by default.
    pub(in crate::renderer) max_wanted_stars: u8,
    /// Whether half of the spawned peds become muggers
    /// (`PedManager::mMakeAllMuggers`, `MAKE_MUGGERS`).
    pub(in crate::renderer) make_all_muggers: bool,
    /// The recent crime timer (`Ped::mRecentCrimeTimer`, `Ped.hpp:1001`):
    /// the ticks left of the crime the player has just committed.  While it
    /// runs, a cop in sight engages the player even below the first star
    /// (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6241`).
    pub(in crate::renderer) recent_crime: u32,
    /// The kill-chain multiplier of the kill score (`PlayerScoreTracker::
    /// mScoreMult`): one to five, up one with every scored kill and back
    /// to one when the chain window passes between kills.
    pub(in crate::renderer) kill_score_mult: u32,
    /// The kills in a row inside the chain window (`PlayerScoreTracker::
    /// mExecutionCount`): twenty chained kills pay the EXPEDITIOUS bonus.
    pub(in crate::renderer) kill_chain: u32,
    /// The logic tick of the last kill (the engine's `mLastKillTime`, the
    /// last `gpRng` draw count).
    pub(in crate::renderer) last_kill_tick: u32,
    /// The Elvises killed in a row inside the chain window
    /// (`PlayerScoreTracker::mNumElvisKilled`): six chained pay the bonus.
    pub(in crate::renderer) elvis_chain: u32,
    /// The logic tick of the last Elvis kill (`mLastElvisKillTime`).
    pub(in crate::renderer) last_elvis_kill_tick: u32,
    /// The kills of the player since the last GENOCIDE bonus
    /// (`PlayerScoreTracker::mTotalKills`): a thousand pay it.
    pub(in crate::renderer) total_kills: u32,
    /// The animation counter of the cop heads: the frame flips every two
    /// ticks (`Hud_CopHead::UpdateHead`, `Hud.cpp:505`).
    pub(in crate::renderer) cop_head_anim: u32,
    /// The shake of the cop heads while the police pursue the player
    /// (`Hud_CopHead::mHeight`, `Hud.cpp:520`): it oscillates between -4
    /// and +4 pixels while the frame flips, and it is 0 when the player is
    /// not pursued (`Police::IsBeingPursued_56F800`).
    pub(in crate::renderer) cop_head_shake: i32,
    /// The direction of the shake of the cop heads: -1 = up, 1 = down
    /// (`Hud_CopHead::mVelocity`, `Hud.cpp:521`).
    pub(in crate::renderer) cop_head_velocity: i32,
    /// The two frames of the cop head (`Hud.cpp:561`: the user sprite 14
    /// and 15 of the style file), decoded and uploaded once.
    pub(in crate::renderer) cop_head_icons: [Option<WeaponIcon>; 2],
    /// The pursuit of the police after the player
    /// (`PolicePursuitTarget`, reG2 `Source/Police_38.hpp:99`); it is
    /// `None` while the player is not wanted
    /// (`Police::RegisterCriminal_56F940` / `pursuit_state::ended_4`).
    pub(in crate::renderer) police_pursuit: Option<PolicePursuit>,
    /// The police car of an arrest (`objectives_enum::
    /// call_police_car_54`, reG2 `Source/Ped.cpp:8695`): the car the
    /// arrested player is taken away in - its index in the pool of the
    /// cars, `None` while no arrest sequence runs.  A gone car leaves
    /// the sequence (`remove_car` rebases it).
    pub(in crate::renderer) police_pickup_car: Option<usize>,
    /// The ticks left of the ride in the police car of an arrest
    /// (`call_police_car_54` runs the player as a passenger for 60
    /// ticks and throws him out of the moving car -
    /// `leave_car_and_stop_33`); counts down from [`PICKUP_RIDE_TICKS`]
    /// while the player rides, 0 when he does not.
    pub(in crate::renderer) police_pickup_ride: u32,
    /// The ambulance service (`AmbulanceService`, reG2
    /// `Source/AmbulanceService.cpp`): the dead peds queue up as patients,
    /// paramedic crews in ambulances drive to them and revive them into
    /// fleeing civilians.
    pub(in crate::renderer) ambulance: ambulance::AmbulanceService,
    /// The roadblocks of the police across the roads
    /// (`Police::mRoadblock1` and `mRoadblock2`, reG2
    /// `Source/Police_38.hpp:143`).
    pub(in crate::renderer) roadblocks: [Option<traffic::police::Roadblock>; 2],
    /// `Police::mRoadblockCooldown`: the ticks until the next roadblock
    /// may begin (`Police::TryBeginRoadblock_577320`).
    pub(in crate::renderer) roadblock_cooldown: u32,
    /// `CarManager::mSpawnBlock`: ticks in which no traffic car may appear.
    pub(in crate::renderer) spawn_block: u32,
    /// The RNG stream of the traffic (`TrafficSpawner`).
    ///
    /// The engine uses one global RNG (`gRng_6F6784`) for everything, but
    /// the rebuild gives the traffic its own stream, so that spawning a
    /// traffic car does not change the pedestrians (see
    /// `docs/cars-traffic-plan.md`, Phase 0).
    pub(in crate::renderer) traffic_rng: PedRng,
    /// The indices of the cars that were removed since the last call of
    /// [`MapRenderer::take_removed_car_indices`].
    ///
    /// The radio station of a car is remembered by its index, so the game
    /// has to move the stations of the cars behind a removed car.
    pub(in crate::renderer) removed_car_indices: Vec<usize>,
    /// The cycle of the fires of the cars (0 to 3).
    ///
    /// `gCarManager_6C->mFireEffectCycle` (reG2 `Source/Car.cpp:3042`):
    /// the counter tells on which side of the car the fire of a car that
    /// catches fire sits, and it moves on with every fire that starts.
    pub(in crate::renderer) fire_effect_cycle: u8,
    /// Brightness adjustment factor for the final render (0.5..1.5, default 1.0).
    /// This is applied as a multiplier to the final color after all lighting
    /// calculations, effectively adjusting overall scene brightness.
    pub brightness: f32,
    /// Time remaining to display the radio station name (0 = hidden).
    pub radio_station_timer: f32,
    /// The current radio station name to display (None when no car radio or timer expired).
    pub radio_station_name: Option<String>,
    /// Whether the minimap shows (`DISPLAY > MINIMAP`, the port's
    /// `PortMinimap` - `renderer/minimap.rs`); synced from the settings
    /// by the game layer.
    pub(in crate::renderer) minimap_enabled: bool,
    /// Whether the minimap replaces the game's arrows (MINIMAP ONLY).
    pub(in crate::renderer) minimap_only: bool,
    /// The skin of the minimap (MINIMAP STYLE: SCANNER or RADAR).
    pub(in crate::renderer) minimap_skin: minimap::MinimapSkin,
    /// The map picture of the level, built at its load
    /// (`minimap::build_minimap_colours`); uploaded to a texture on the
    /// first draw and then dropped.
    pub(in crate::renderer) minimap_image: Option<egui::ColorImage>,
    pub(in crate::renderer) minimap_texture: Option<egui::TextureHandle>,
    /// The pins of the level (`minimap::MinimapPin`): the church, the
    /// garages, the cranes and the train stations, refreshed on the tick.
    pub(in crate::renderer) minimap_pins: Vec<minimap::MinimapPin>,
    /// The gangs' territories by gang name (`FindTurfs`): the zone
    /// rectangles of the type `Gang_14`.
    pub(in crate::renderer) minimap_turfs: Vec<(String, [f32; 4])>,
    /// Where the player has been, for the pins (`PortExplored`), kept
    /// in memory for the level.
    pub(in crate::renderer) minimap_explored: minimap::ExploredMinimap,
    /// The gangs' pip colours by arrow colour, read once per level.
    pub(in crate::renderer) minimap_gang_colours:
        std::collections::HashMap<u8, Option<egui::Color32>>,
    /// The names of the car models by model index (`car_names[model]`):
    /// the GXT text of the game - the key `car<N>` of the model
    /// (`Car::GetCarStr`, reG2 `Source/Car.cpp:1978`:
    /// `sprintf(key, "car%d", mCarInfoIdx)` → `TextTable::Find`).  The
    /// game layer reads them from the text file (`Gxt::car_names`); a car
    /// without an entry (the train) shows no name.
    pub(in crate::renderer) car_names: Vec<Option<String>>,
    /// The name of the car the player got into (`Hud::ShowCarName`,
    /// reG2 `Source/Hud.cpp:2658`): upper case (`StrToUpper`), drawn at
    /// the top centre for [`hud::CAR_NAME_SECONDS`] seconds and hidden
    /// when the player leaves the car (`Car::ClearDriver` →
    /// `Hud::HideCarName`).
    pub(in crate::renderer) car_name: Option<String>,
    /// The seconds left of the car name display (`Hud_CarName::
    /// mDisplayTime` = 120 logic ticks = 4 s at 30 Hz, `Hud.cpp:2660`).
    pub(in crate::renderer) car_name_timer: f32,
    /// The steps of the player taken since `take_footsteps` was called.
    pub(in crate::renderer) footsteps: Vec<Footstep>,
    /// The sounds of weapons and attacks since `take_weapon_sounds`.
    pub(in crate::renderer) weapon_sounds: Vec<WeaponSound>,
    /// The sounds of the car shops since `take_shop_sounds`
    /// (`sound_obj::PlayCarShopEventSound_413C50`): the bank samples
    /// 62..67 of the purchases and resprays.
    pub(in crate::renderer) shop_sounds: Vec<u8>,
    /// The shop the car of the player is touching since the last tick
    /// (its place and parameter), so a shop triggers once per entry
    /// (`Car::HandleShops_443C40` on the touch of the shop object).
    pub(in crate::renderer) shop_touch: Option<(f32, f32, u8)>,
    /// The car weapon selected while the player drives
    /// (`Player::mCurrWeaponIdx` on a car weapon): cycled with the
    /// weapon keys, fired with the attack button.
    pub(in crate::renderer) selected_car_weapon: Option<crate::weapons::WeaponType>,
    /// The cranes of the level script (`CranePool`, reG2
    /// `Source/Cranes.cpp`): they pick the cars up at their bases, swing them
    /// to their targets and drop them - on the conveyor belts that stand
    /// beside the targets.
    pub(in crate::renderer) cranes: Vec<cranes::Crane>,
    /// The conveyor belts of the level script (`objects::conveyor_139`):
    /// they carry the cars along their direction.
    pub(in crate::renderer) conveyors: Vec<cranes::Conveyor>,
    /// The power-ups of the cranes (`SCR_DECLARE_CRANE_POWERUP`).
    pub(in crate::renderer) crane_powerups: Vec<cranes::CranePowerupDef>,
    /// The generators of the crane power-ups (`Generator`): dormant until a
    /// car turns them on.
    pub(in crate::renderer) crane_generators: Vec<cranes::CraneGenerator>,
    /// The armed crane power-up triggers: a car that touches one turns its
    /// generator on.
    pub(in crate::renderer) crane_triggers: Vec<cranes::CraneTrigger>,
    /// The car list of the crane power-ups (`DECLARE_CARLIST`): the nineteen
    /// car models whose place in the list picks the power-up of the crane.
    pub(in crate::renderer) car_list: Option<[u8; 19]>,
    /// The logic tick of the cranes: the countdown of the car tags of the
    /// cranes counts down on it.
    pub(in crate::renderer) crane_tick: u32,
    /// The crushers of the level script (`CrusherPool`, reG2
    /// `Source/Crushers.cpp`): they stand under the first target of the
    /// crane pairs and mark the engine of the car they crush.
    pub(in crate::renderer) crushers: Vec<crushers::Crusher>,
    /// The destructors of the level script (`objects::destructor_141`): at
    /// the ends of the conveyor belts a driverless car despawns.
    pub(in crate::renderer) destructors: Vec<crushers::Destructor>,
    /// The sound of the engine of the car of the player.
    ///
    /// The sound of the engine is a loop: it plays while the engine of the
    /// car runs, and its pitch and its loudness follow the speed of the car
    /// (`sound_obj::HandleCarEngineSound_4157C0`).  It is `None` when the
    /// engine of the car does not run.
    pub(in crate::renderer) engine_sound: Option<crate::cars::engine::EngineSound>,
    /// The sound of the horn of the car of the player.
    ///
    /// The horn is a loop: it plays while the driver holds the special key
    /// (`Car::HandleSpecialInput_441800`).  It is `None` when the horn is
    /// silent.
    pub(in crate::renderer) horn_sound: Option<crate::cars::horn::HornSound>,
    /// The sound of the siren of the car of the player.
    ///
    /// The siren is a loop: it plays while the emergency lights of the car
    /// are on (`sound_obj::HandleSirenActivationSound_4178C0`).
    pub(in crate::renderer) siren_sound: Option<crate::cars::horn::SirenSound>,
    /// The sounds of the doors of the cars since `take_door_sounds` was
    /// called.
    ///
    /// A door makes a sound when it starts to open and when it starts to
    /// close (`sound_obj::HandleCarDoorSounds_4182E0`).
    pub(in crate::renderer) door_sounds: Vec<crate::cars::car_sounds::DoorSound>,
    /// The sounds of the starter motors since `take_starter_sounds` was
    /// called.
    ///
    /// The motor of a car sounds while its engine starts
    /// (`sound_obj::HandleCarEngineStartSound_418610`).
    pub(in crate::renderer) starter_sounds: Vec<crate::cars::car_sounds::StarterSound>,
    /// The sounds of the air brakes since `take_air_brake_sounds` was
    /// called.
    ///
    /// The brakes of a heavy truck or a bus hiss when the vehicle stops
    /// (`sound_obj::HandleHeavyVehicleStopSound_417E30`).
    pub(in crate::renderer) air_brake_sounds: Vec<crate::cars::car_sounds::AirBrakeSound>,
    /// The sound of the tyres of the car of the player that slip.
    ///
    /// The sound is a loop: it plays while the tyres slip
    /// (`sound_obj::HandleCarTireScrubSound_418720`).
    pub(in crate::renderer) skid_sound: Option<crate::cars::car_sounds::SkidSound>,
    /// The sound of the truck of the player that corners.
    ///
    /// The sound is a loop: it plays while the truck slides
    /// (`sound_obj::HandleTruckCorneringAudio_417FD0`).
    pub(in crate::renderer) truck_cornering_sound:
        Option<crate::cars::car_sounds::TruckCorneringSound>,
    /// The noise of the cars of the traffic: the car and its loudness.
    ///
    /// The noise is a loop: it plays while the car drives
    /// (`sound_obj::HandleAICarEngineSound_418190`).
    pub(in crate::renderer) ai_car_sounds: Vec<(usize, crate::cars::car_sounds::AiCarSound)>,
    /// The loop sounds of the trains of this tick: the train, the sound
    /// of the bank and the loudness (`sound_obj::HandleTrainEngineSound`
    /// and `HandleTrainCabRollingFrictionSound`).
    pub(in crate::renderer) train_sounds: Vec<crate::renderer::transport::TrainSound>,
    /// The one-shot sounds of the trains since `take_train_one_shots`:
    /// the horn of a cab that sees the player ahead of it and the voice
    /// that announces a train at the station
    /// (`sound_obj::HandleTrainStationSound_414710`).
    pub(in crate::renderer) train_one_shots: Vec<crate::renderer::transport::TrainOneShot>,
    /// The tracks of the tanks of the traffic: the car and its loudness.
    ///
    /// The tracks are a loop: they sound while the tank drives
    /// (`sound_obj::HandleTankMovementSound_414C50`).
    pub(in crate::renderer) tank_sounds: Vec<(usize, crate::cars::car_sounds::TankTracksSound)>,
    /// The sound of the tracks of the tank of the player.
    ///
    /// The tracks are a loop: they sound while the tank drives
    /// (`sound_obj::HandleTankMovementSound_414C50`).
    pub(in crate::renderer) tank_tracks_sound: Option<crate::cars::car_sounds::TankTracksSound>,
    /// The sound of the damage of the car of the player.
    ///
    /// The sound is a loop: it plays while the engine of the car runs and
    /// the car takes more damage than the 16000 - the damage at which the
    /// car catches fire (`sound_obj::HandleCarDamageSound_4174B0`).
    pub(in crate::renderer) damage_sound: Option<crate::cars::car_sounds::CarDamageSound>,
    /// The sound of the alarm of the car of the player.
    ///
    /// The alarm is a loop: it plays while the lights of the car flash
    /// (`sound_obj::HandleCarAlarmSound_417680`).
    pub(in crate::renderer) alarm_sound: Option<crate::cars::car_sounds::CarAlarmSound>,
    /// The sounds of the damage of the other cars: the car and its sound.
    ///
    /// The engine plays the sound of the damage of every car of the world
    /// (`sound_obj::HandleCarDamageSound_4174B0`).
    pub(in crate::renderer) car_damage_sounds:
        Vec<(usize, crate::cars::car_sounds::CarDamageSound)>,
    /// The sounds of the alarm of the other cars: the car and its sound.
    ///
    /// The engine plays the alarm of every car of the world whose lights
    /// flash (`sound_obj::HandleCarAlarmSound_417680`).
    pub(in crate::renderer) car_alarm_sounds: Vec<(usize, crate::cars::car_sounds::CarAlarmSound)>,
    /// The sounds of the cars that burn: the car and its sound.
    ///
    /// The fire of a car is an explosion of the world, and the explosion
    /// makes the sound of a burning car (`Car::SpawnDamageFireEffect_43B870`).
    /// The fire of the engine lives as long as the car
    /// (`explosion_timer::forever_9999`), so the sound of the burning car
    /// does not stop while the car burns.
    pub(in crate::renderer) car_burning_sounds: Vec<(usize, crate::cars::car_sounds::CarFireSound)>,
    /// The sound objects of the level script (`SOUND` / `CREATE_SOUND`).
    pub(in crate::renderer) script_sounds: sounds::ScriptSounds,
    /// The places where a character was electrocuted since
    /// [`MapRenderer::take_electrocutions`] was called: the electrified
    /// floors of the level (`tile_spec::electrified_floor`).
    pub(in crate::renderer) electrocutions: electric::Electrocutions,
    /// The ped voices of this tick (`sound_obj::HandlePedVoiceEvent`):
    /// the samples the service resolved, for the game to play on the
    /// bank of the city.
    pub(in crate::renderer) ped_voices: Vec<voices::PedVoiceSound>,
    /// The threatening peds of the street (`gThreateningPedsList`): the
    /// shots fired and the fast cars the runners run from, with their
    /// expiry (`threats.rs`).
    pub(in crate::renderer) threats: Vec<threats::Threat>,
    /// The pending announcer line (`sound_obj::mVocals.mPendingVoice`):
    /// one slot, overwritten by a later line; the game plays it as a
    /// vocal WAV and clears it.
    pub(in crate::renderer) pending_vocal: Option<u8>,
    /// The pickup vocal of this tick (`sound_obj::PlayPickupVoice`): the
    /// WAV name of the vocal of the pickup the player just collected, for
    /// the game to play and clear.
    pub(in crate::renderer) pending_pickup_vocal: Option<&'static str>,
    /// The GXT key of the pickup text of this tick (`Hud_PickupText::
    /// ShowPickupText`): the game resolves it in the GXT file and hands
    /// the string back with [`MapRenderer::show_pickup_text`].
    pub(in crate::renderer) pending_pickup_text: Option<String>,
    /// The briefs queued this tick (`Hud_Brief::SetHudBriefWithCost`): their
    /// GXT keys, cost parameters (-1 for a brief without a cost) and the
    /// Briefs-screen heading origin - `None` for the car shop answers
    /// (shown, not kept), `Some(heading)` for the briefs of the scripts
    /// (kept under the heading; empty meaning the level's own).  A
    /// queue instead of a single slot so briefs don't overwrite each other;
    /// the next brief is shown only after the current one's show time plus
    /// a gap has elapsed.
    pub(in crate::renderer) pending_brief_text: VecDeque<(String, i32, Option<String>)>,
    /// The mission messages (`DISPLAY_MESSAGE`) queued for the top-centre
    /// overlay, in the order they came.  The game resolves their GXT text
    /// and hands it back with [`Self::show_message_text`].
    pub(in crate::renderer) pending_message_text: VecDeque<String>,
    /// The pickup text shown at the top centre of the screen
    /// (`Hud_PickupText::mStr`), and how many logic ticks it stays
    /// (`mTimer`, 90 ticks in the engine).
    pub(in crate::renderer) pickup_text: String,
    pub(in crate::renderer) pickup_text_timer: u8,
    /// The brief shown at the bottom of the screen (`Hud_Brief::DrawBrief`):
    /// the resolved text and how many logic ticks it stays.  The engine
    /// times a brief by its length (`mNumChars * mTextSpeed`); the rebuild
    /// scales `BRIEF_TEXT_TICKS` by `text_speed`.
    pub(in crate::renderer) brief_text: String,
    pub(in crate::renderer) brief_timer: u8,
    /// The gap in logic ticks between two consecutive briefs.  Counts down
    /// in `tick_brief_text`; a new brief can only start when both
    /// `brief_timer` and `brief_gap_timer` are zero.
    pub(in crate::renderer) brief_gap_timer: u8,
    /// The face at the left of the brief (`Hud_Brief::mFaceIdx`): the
    /// employer the brief's first character names (8 = neutral).
    pub(in crate::renderer) brief_face_idx: usize,
    /// The face's animation variant 0/1/2 (`mFaceVariant`: talking mouth
    /// or blinking), advanced over the brief's characters every third
    /// tick (`Hud_Brief::UpdateBrief`).
    pub(in crate::renderer) brief_face_variant: u8,
    /// The cleaned brief text the face animation walks (`mStr`).
    pub(in crate::renderer) brief_anim_text: String,
    /// The index of the character the animation last read
    /// (`mFaceAnimCharIdx`) and the ticks since the brief started.
    pub(in crate::renderer) brief_face_char: usize,
    pub(in crate::renderer) brief_anim_ticks: u32,
    /// The mission message overlay (`Hud_Message`, `DISPLAY_MESSAGE`):
    /// the upper-cased text on the big message font (font 0), centred on
    /// the screen, shown for 90 ticks.
    pub(in crate::renderer) message_text: String,
    pub(in crate::renderer) message_timer: u8,
    /// The priority of the message being shown (`mPriority`,
    /// `hud_message_priority.hpp`): a new message replaces it only when
    /// the shown one has expired or is no more important.
    pub(in crate::renderer) message_priority: i32,
    /// Text speed from Options > Display (1 slow … 5 fast, default 3).
    /// Scales how long a brief stays on screen.
    pub text_speed: u32,
    /// The global cooldown of the ped voices 2 and 3
    /// (`sound_obj::Cooldown`).
    pub(in crate::renderer) voice_cooldown_global: u8,
    /// The local cooldown of the flee voice 1
    /// (`sPedVoice1Cooldown`).
    pub(in crate::renderer) voice_cooldown_1: u8,
    /// The local cooldown of the cop bark 17 (`sCopVoice17Cooldown`).
    pub(in crate::renderer) voice_cooldown_17: u8,
    /// The local cooldown of the Elvis bump voice 22
    /// (`sPedVoice22Cooldown`).
    pub(in crate::renderer) voice_cooldown_22: u8,
    /// The cooldown of the Elvis ambient samples
    /// (`sElvisVoiceCooldown`).
    pub(in crate::renderer) elvis_voice_cooldown: i32,
    /// The ticks until the next ambient Elvis bark
    /// (`gElvisVoiceTimer`, `Ped::PoolUpdate`).
    pub(in crate::renderer) elvis_voice_timer: i32,
    /// The logic ticks since the renderer was made: the frame parity
    /// of the mugger voices and the gate of the pain voice are
    /// measured against it.
    pub(in crate::renderer) logic_ticks: u32,
    /// The bus stops of the level and the bus that serves them
    /// (`PublicTransport`, reG2 `Source/PublicTransport.cpp`).
    pub(in crate::renderer) transport: transport::Transport,
    /// The traffic lights of the level: the zones of the type
    /// [`crate::map::TRAFFIC_LIGHT_ZONE_TYPE`] with the headlights of their
    /// sides (`TrafficLights`, reG2 `Source/TrafficLights.cpp`).
    pub(in crate::renderer) traffic_lights: Vec<traffic_lights::TrafficLight>,
    /// The phase of the traffic lights of the level
    /// (`TrafficLights::mPhase`).
    pub(in crate::renderer) traffic_light_phase: u8,
    /// The ticks that are left of the phase (`TrafficLights::mTimer`).
    pub(in crate::renderer) traffic_light_timer: u8,
    /// The sounds of the objects of the script of this tick: the object and
    /// its sound.
    ///
    /// The sound of a sound object of the level is a loop: it plays for as
    /// long as the object lives, which is as long as the level
    /// (`sound_obj::ProcessEffectOnlyObject_41E850`).
    pub(in crate::renderer) script_sound_list: Vec<(usize, sounds::ScriptSoundOfTick)>,
    /// The sounds of the objects of the script that play now and then, since
    /// [`MapRenderer::take_script_sound_events`] was called: the place and
    /// the sound.
    pub(in crate::renderer) script_sound_events: Vec<(f32, f32, sounds::ScriptSoundOfTick)>,
    /// The crashes of the cars since `take_crash_sounds` was called.
    ///
    /// The place of the crash and its sound: the sound of a crash follows
    /// the strength of the crash (`sound_obj::
    /// SelectCarCarCollisionSound_412D40`).
    pub(in crate::renderer) crash_sounds: Vec<(f32, f32, crate::cars::car_sounds::CrashSound)>,
    /// Whether the player fell into the water since `take_splash` was
    /// called.
    ///
    /// The engine drowns a ped that falls into the water, and the drowning
    /// makes the sound of the splash (`Char::DrownPed`).
    pub(in crate::renderer) splash: bool,
    /// The inputs of the driver of the car of the player.
    ///
    /// The gameplay reads the keys of the player every frame and stores them
    /// here; the physics of the car uses them on the logic tick
    /// (`Car::HandleUserInput_4418D0`).
    pub(in crate::renderer) car_input: crate::cars::CarInput,
    /// The cabs that pull a trailer (`Trailer`, reG2 `Source/Car.hpp:346`).
    ///
    /// The engine keeps a pool of ten of them (`TrailerPool`,
    /// reG2 `Source/Car.hpp:1498`); the rebuild keeps a list of the pairs
    /// of the level.  The indices are the places of the two cars in
    /// [`MapRenderer::parked_cars`].
    pub(in crate::renderer) trailers: Vec<TrailerLink>,
    /// Duration of a frame in seconds (used for timer countdown).
    pub frame_dt: f32,
}

/// A cab and the trailer it pulls (`Trailer`, reG2 `Source/Car.hpp:346`).
///
/// The engine keeps the two cars and the state of the hitch in this small
/// object; it has no picture and no model of its own, because the cab and
/// the trailer are two ordinary cars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::renderer) struct TrailerLink {
    /// The place of the cab in the parked cars.
    pub(in crate::renderer) cab: usize,
    /// The place of the trailer in the parked cars.
    pub(in crate::renderer) trailer: usize,
    /// `mHitchAngleClamped`: the hitch is bent, so the cab may not drive
    /// backwards and may not steer (`CarPhysics::
    /// EnforceTrailerControlLimits`, reG2 `Source/CarPhysics.cpp:399`).
    pub(in crate::renderer) hitch_clamped: bool,
}

/// Upload one sprite as an egui texture, or `None` for an empty sprite.
///
/// The texture uses NEAREST sampling so the pixels of the original game stay
/// crisp, exactly like the textures the render functions upload on the fly.
/// This helper exists so the whole map can be uploaded once at load time
/// (see [`MapRenderer::prepare_textures`]) instead of in the middle of a frame.
pub(in crate::renderer) fn upload_sprite(
    ctx: &egui::Context,
    name: &str,
    sprite: &StySprite,
) -> Option<egui::TextureHandle> {
    let width = sprite.width as usize;
    let height = sprite.height as usize;
    if width == 0 || height == 0 {
        return None;
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
    Some(ctx.load_texture(name, image, egui::TextureOptions::NEAREST))
}

/// The renderer's static light of a script light (`SCR_CREATE_LIGHT`):
/// the colour channels and the intensity scaled from bytes, the radius
/// already in tiles.  The flashing shape has no field in the static
/// light (the blink times are carried, as for the GMP lights).
fn map_light_of(light: &crate::scr::ScrLight) -> MapLight {
    MapLight {
        color: [
            ((light.argb >> 16) & 0xFF) as f32 / 255.0,
            ((light.argb >> 8) & 0xFF) as f32 / 255.0,
            (light.argb & 0xFF) as f32 / 255.0,
        ],
        x: light.x,
        y: light.y,
        z: light.z,
        radius: light.radius.max(0.0),
        intensity: light.intensity as f32 / 255.0,
        on_time: light.on_time,
        off_time: light.off_time,
        jitter: 0,
    }
}

impl MapRenderer {
    pub fn new(
        sty_file: StyFile,
        pal_data: Option<crate::sty::PaletteData>,
    ) -> Result<Self, String> {
        let tiles = sty_file.parse_tiles(&pal_data)?;
        let traffic_models = TrafficModels::new(&sty_file);
        // The fonts of the style file: the HUD is drawn with them, so the
        // file is shared with them instead of being copied.
        let sty_file = Arc::new(sty_file);
        let hud_font = StyFont::from_shared(sty_file.clone());
        // Build traffic models before moving sty_file into the struct
        Ok(Self {
            sty_file,
            gangs: crate::gangs::Gangs::default(),
            transport: transport::Transport::default(),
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
            brief_gap_timer: 0,
            brief_face_idx: 8,
            brief_face_variant: 0,
            brief_anim_text: String::new(),
            brief_face_char: 0,
            brief_anim_ticks: 0,
            message_text: String::new(),
            message_timer: 0,
            message_priority: MESSAGE_PRIORITY_NORMAL,
            text_speed: 3,
            voice_cooldown_global: 0,
            voice_cooldown_1: 0,
            voice_cooldown_17: 0,
            voice_cooldown_22: 0,
            elvis_voice_cooldown: 0,
            elvis_voice_timer: 0,
            // Starts well past zero, so a fresh ped's pain stamp (0)
            // reads as long ago and the first shout is not gated.
            logic_ticks: 1000,
            hud_font,
            tiles,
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
            hud_arrows: arrows::fresh_hud_arrows(),
            script_arrow_slots: HashMap::new(),
            gang_arrows_placed: false,
            arrow_check_info_phones: false,
            player_var_index: usize::MAX,
            pending_phone_rings: Vec::new(),
            skid_marks: SkidMarks::new(),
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
            pal_data: pal_data.clone(),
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
            traffic_models,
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
            ambulance: ambulance::AmbulanceService::new(),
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
            script_sounds: sounds::ScriptSounds::new(),
            traffic_lights: Vec::new(),
            traffic_light_phase: traffic_lights::phase::NORTH_SOUTH_GREEN,
            traffic_light_timer: traffic_lights::PHASE_TIMERS[1],
            script_sound_list: Vec::new(),
            script_sound_events: Vec::new(),
            crash_sounds: Vec::new(),
            splash: false,
            car_input: crate::cars::CarInput::none(),
            trailers: Vec::new(),
            frame_dt: 1.0 / 60.0,
        })
    }

    /// Set the per-model car handling (`ModelPhysics`) read from a `.gci`
    /// file.
    pub fn set_model_physics(&mut self, physics: Vec<crate::cars::ModelPhysics>) {
        self.model_physics = crate::cars::CarInfoTable::new(physics);
    }

    /// Set the junction graph of the road network.
    ///
    /// The graph is the `RGEN` chunk of the map file: the engine reads it
    /// while it loads the map (`Map_0x370::load_rgen_4E94A0` ->
    /// `RouteFinder::Load_RGEN_588B30`) and the traffic AI uses it to plan
    /// the turns at the junctions (`CarAI::PlanTurnAtNextJunction_447710`).
    pub fn set_route_graph(&mut self, graph: crate::map::RouteGraph) {
        self.route_graph = graph;
    }

    /// Set the wanted level of the player (0..=6): how hard the police are
    /// after them.  Higher levels mean less ordinary traffic
    /// (`wanted_traffic_scale`).  The points follow the level, so the two
    /// stay in step.
    pub fn set_wanted_level(&mut self, level: u8) {
        self.wanted_level = level.min(6);
        self.wanted_points = Self::wanted_points_for_star(self.wanted_level);
        self.wanted_cooldown = 0;
    }

    /// The wanted points a star count stands for (`cop_level_ped_enum`,
    /// `Source/enums.hpp:186`): the thresholds `Ped::get_wanted_star_count`
    /// (`Ped.cpp:11048`) derives the level from.
    fn wanted_points_for_star(stars: u8) -> i16 {
        const STARS: [i16; 7] = [0, 600, 1600, 3000, 5000, 8000, 12000];
        STARS[(stars as usize).min(6)]
    }

    /// The wanted level (the star count, the cop heads) of the points
    /// (`Ped::get_wanted_star_count`, `Ped.cpp:11048`): 600 points are the
    /// first star, 1600 the second, 3000 the third (the roadblocks), 5000
    /// the SWAT, 8000 the FBI and 12000 the army.
    pub fn wanted_star_count(&self) -> u8 {
        let points = self.wanted_points;
        let stars = if points < 600 {
            0
        } else if points < 1600 {
            1
        } else if points < 3000 {
            2
        } else if points < 5000 {
            3
        } else if points < 8000 {
            4
        } else if points < 12000 {
            5
        } else {
            6
        };
        // `CHANGE_POLICE` caps the stars the police answer to
        // (`Police::mMaxWantedStars`).
        stars.min(self.max_wanted_stars)
    }

    /// Add the wanted points of a crime (`Ped::add_wanted_points`,
    /// `Ped.cpp:12017`): the points are clamped to `[0, 12000]`, the
    /// cool-down restarts and the wanted level (the cop heads) follows.
    pub fn add_wanted_points(&mut self, amount: i32) {
        self.wanted_points = (i32::from(self.wanted_points) + amount).clamp(0, 12000) as i16;
        self.wanted_level = self.wanted_star_count();
        self.wanted_cooldown = 0;
    }

    /// Raise the wanted level to at least the first star (600 points): the
    /// engine's bump for the crimes that make the police notice the player
    /// at all - stealing a police car (`char.cpp:1078`) or crashing into one
    /// (`CarPhysics.cpp:2616`).
    pub fn raise_wanted_to_first_star(&mut self) {
        if i32::from(self.wanted_points) < 600 {
            self.wanted_points = 600;
            self.wanted_level = self.wanted_star_count();
        }
        self.wanted_cooldown = 0;
    }

    /// The player has just committed a crime: the recent crime timer starts
    /// (`Ped::SetRecentCrimeTimer`, `Ped.cpp:767`).  While it runs, a cop in
    /// sight engages the player even below the first star
    /// (`Ped::IsPedAThreat_465D00`, `Ped.cpp:6241`), so a crime that is
    /// worth less than a star still brings the police.
    pub(in crate::renderer) fn set_recent_crime(&mut self) {
        self.recent_crime = RECENT_CRIME_TICKS;
    }

    /// The wanted points killing a ped is worth to the player
    /// (`Ped.cpp:11560`): a member of a gang is worth 1 point, a lawman (the
    /// cop, an emergency crew) 500, an ordinary civilian 100.
    pub(in crate::renderer) fn wanted_points_for_ped(
        kind: crate::renderer::peds::PedKind,
        has_gang: bool,
    ) -> i32 {
        if has_gang {
            1
        } else if matches!(
            kind,
            crate::renderer::peds::PedKind::Cop
                | crate::renderer::peds::PedKind::Emergency(_)
                | crate::renderer::peds::PedKind::Crew(_)
        ) {
            500
        } else {
            100
        }
    }

    /// Block traffic spawning for `ticks` logic ticks
    /// (`CarManager::mSpawnBlock`).
    pub fn set_spawn_block(&mut self, ticks: u32) {
        self.spawn_block = ticks;
    }

    /// Give the dummy peds another look, or take the cheat code away.
    ///
    /// The peds that are already on the screen keep their own look; the ones
    /// that come after are drawn with the new one.
    pub fn set_dummy_look(&mut self, look: Option<DummyLook>) {
        self.dummy_look = look;
    }

    /// How the dummy peds are drawn because of a cheat code.
    pub fn dummy_look(&self) -> Option<DummyLook> {
        self.dummy_look
    }

    /// Load the map's objects (`MOBJ` chunk) and decode their sprites.
    ///
    /// The object type selects a sprite from the style file's map object
    /// range: the engine's
    /// `ObjectDefinitions::CreateMapObjectDefinitions_533300` walks the
    /// `OBJI` section and gives every object type a slice of the map object
    /// sprites, so an object's first sprite is the sum of the sprite counts
    /// of all the entries before it.
    pub fn set_map_objects(&mut self, objects: &[crate::map::MapObject]) {
        self.map_objects.clear();
        for object in objects {
            let Some(index) = self.sty_file.map_object_sprite(object.object_type) else {
                continue;
            };
            let Some(sprite) =
                self.sty_file
                    .parse_sprite(&self.pal_data, index, crate::sty::SpritePalette::Own)
            else {
                continue;
            };
            self.map_objects.push(MapObjectSprite {
                object: *object,
                sprite,
                texture: None,
            });
        }
    }

    /// Place the objects of the level script.
    ///
    /// `ScriptThread::SCRCMD_OBJ_DECSET_5038D0` creates a physics object
    /// for every `SCRCMD_OBJ_DECSET_3D` command; a height of 255.0 means
    /// "snap to the ground" (`Char::kFp255_6F7570`).
    pub fn set_script_objects(&mut self, objects: &[crate::scr::ScrObject], gmp_map: &GmpMap) {
        self.script_objects.clear();
        // A new level's objects: the arrow pool starts fresh and the
        // automatic gang arrows are placed again for them.
        self.hud_arrows = arrows::fresh_hud_arrows();
        self.script_arrow_slots.clear();
        self.gang_arrows_placed = false;
        self.arrow_check_info_phones = false;
        if self.sty_file.sprite_graphic_bases().is_none() {
            return;
        }
        for object in objects {
            if let Some(sprite) = self.build_script_object(object, gmp_map) {
                self.script_objects.push(sprite);
            }
        }
    }

    /// Place the doors the level script declares (`DOOR_DECLARE_D1_S1` /
    /// `D2_S2`): the engine registers one door of its door pool per
    /// declaration, closed and automatic.  The door commands
    /// (`SET_DOOR_MANUAL`, `OPEN_DOOR`, ...) then operate on them by the
    /// base pointer index of the declaration.
    pub fn set_script_doors(&mut self, doors: &[crate::scr::ScrDoor]) {
        self.doors = doors.iter().map(crate::script::Door::declared).collect();
    }

    /// Place the lights the level script declares in its declaration pass
    /// (`LIGHT_DEC` / `CREATE_LIGHT2`: `ScriptThread::CreateLight` in
    /// `ExecOpCode_5061C0`): they join the static lights of the map, after
    /// `set_lighting` has put the GMP lights in (the game calls this
    /// after that).
    pub fn set_script_lights(&mut self, lights: &[crate::scr::ScrLight]) {
        for light in lights {
            self.lights.push(map_light_of(light));
        }
        self.light_grid = LightGrid::new(&self.lights);
    }

    /// Spawn one script light at runtime (`LIGHT_DECSET2` /
    /// `CREATE_LIGHT1` executed by a mission thread): the light joins the
    /// static lights and the grid is rebuilt round it.
    pub(super) fn spawn_script_light(&mut self, light: &crate::scr::ScrLight) {
        self.lights.push(map_light_of(light));
        self.light_grid = LightGrid::new(&self.lights);
    }

    /// Build the sprite of one script object (`SCRCMD_OBJ_DECSET` /
    /// `SCRCMD_CREATE_OBJ`): its decoded frames and its height (255 snaps
    /// to the ground).  `None` when the model has no picture.
    fn build_script_object(
        &self,
        object: &crate::scr::ScrObject,
        gmp_map: &GmpMap,
    ) -> Option<ScriptObjectSprite> {
        let definition = crate::objects::code_object(object.model)?;
        let sprites = self.decode_script_object(object.model);
        if sprites.is_empty() {
            return None;
        }
        let z = if object.z == 255.0 {
            gmp_map.ground_z(object.x, object.y)?
        } else {
            object.z
        };
        let textures = vec![None; sprites.len()];
        Some(ScriptObjectSprite {
            var_index: object.index,
            model: object.model,
            x: object.x,
            y: object.y,
            z,
            rotation: object.rotation_deg,
            param: object.param,
            sprites,
            textures,
            frame: 0,
            frame_counter: 0,
            frame_max: definition.template.frame_max,
            removal: crate::renderer::mesh::ObjectRemoval::Live,
        })
    }

    /// Place the characters of the level script
    /// (`SCRCMD_CHAR_DECSET_2D_3D`: the declaration pass spawns them as
    /// script-created peds standing on foot; a height of 255.0 snaps to
    /// the ground).  The player's own ped is the player's, not one of
    /// these.
    pub fn set_script_chars(&mut self, chars: &[crate::scr::ScrChar], gmp_map: &GmpMap) {
        for ch in chars {
            let z = if ch.z == 255.0 {
                match gmp_map.ground_z(ch.x, ch.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                ch.z
            };
            self.spawn_script_char(
                ch.index,
                ch.x,
                ch.y,
                z,
                ch.rotation_deg,
                ch.remap,
                ch.occupation,
            );
        }
    }

    /// Spawn one entity a `CREATE_*` opcode created this tick
    /// (`SCRCMD_CREATE_CHAR`/`CREATE_CAR`/`CREATE_OBJ`): the VM parsed
    /// the declaration the command carries; the renderer puts the
    /// entity in the world under its script variable.
    pub(super) fn spawn_creation(&mut self, creation: &crate::script::Creation, gmp_map: &GmpMap) {
        use crate::script::Creation;
        match creation {
            Creation::Char {
                var,
                x,
                y,
                z,
                rotation_deg,
                remap,
                occupation,
            } => {
                let z = if *z == 255.0 {
                    match gmp_map.ground_z(*x, *y) {
                        Some(z) => z,
                        None => return,
                    }
                } else {
                    *z
                };
                self.spawn_script_char(
                    *var as usize,
                    *x,
                    *y,
                    z,
                    *rotation_deg,
                    *remap,
                    *occupation,
                );
            }
            Creation::Object {
                var,
                model,
                x,
                y,
                z,
                rotation_deg,
                param,
            } => {
                let object = crate::scr::ScrObject {
                    index: *var as usize,
                    model: *model,
                    x: *x,
                    y: *y,
                    z: *z,
                    rotation_deg: *rotation_deg,
                    param: *param,
                };
                if let Some(sprite) = self.build_script_object(&object, gmp_map) {
                    self.script_objects.push(sprite);
                }
                // A gang phone created at runtime takes its arrow too
                // (`place_gang_phone` from the object creation).
                if (176..=181).contains(model) {
                    self.place_one_gang_phone(*var as usize, *model, *x, *y, gmp_map);
                }
            }
            Creation::Car {
                var,
                model,
                x,
                y,
                z,
                rotation_deg,
                remap,
                trailer_id,
            } => {
                let car = crate::scr::ScrCar {
                    index: *var as usize,
                    model: *model,
                    x: *x,
                    y: *y,
                    z: *z,
                    rotation_deg: *rotation_deg,
                    remap: *remap,
                    trailer_id: *trailer_id,
                    alarm: false,
                };
                self.spawn_script_car(&car, gmp_map);
            }
        }
    }

    /// The sprites of a script object of the given model, the way the engine
    /// draws it: a cloned phone (`CloneDefinition`) shares the sprites of
    /// its source with its remap (`code_object_remap`); the objects the
    /// engine animates are decoded to every one of their frames - the
    /// behaviour rule of `Object::Update` (`Object_5C.cpp:1928-1946`):
    /// `animated_2` and `pickup_animated_8` cycle through
    /// `Object::UpdateAnimation_5257D0`, `physics_animated_4` and
    /// `pickup_physics_animated_9` through
    /// `UpdatePhysicsMovementAndAnimation`, and `CloneRemappedDefinitions_533C90`
    /// turns the pickup templates into the physics pickup variants - while
    /// a static object keeps its single sprite.  The kill frenzy skull
    /// (286) is animated: eight sprites, a frame every three ticks.
    fn decode_script_object(&self, model: u16) -> Vec<crate::sty::StySprite> {
        let Some(definition) = crate::objects::code_object(model) else {
            return Vec::new();
        };
        let Some(bases) = self.sty_file.sprite_graphic_bases() else {
            return Vec::new();
        };
        let palette = match crate::objects::code_object_remap(model) {
            Some(remap) => crate::sty::SpritePalette::CodeObjRemap(remap),
            None => crate::sty::SpritePalette::Own,
        };
        use crate::objects::behavior;
        let animated = matches!(
            definition.template.behavior,
            behavior::ANIMATED
                | behavior::PHYSICS_ANIMATED
                | behavior::PICKUP_TEMPLATE
                | behavior::PICKUP_PHYSICS_ANIMATED
        ) && definition.num_sprites > 1;
        // The engine clears the pixels of palette index 1 - the red
        // background - from the sprites of the gang icons 287 to 293
        // when the definitions are built (`ObjectDefinitions::
        // ClearColour1PixelsOfDefinitions287To293`, reG2
        // `Source/ObjectDefinitions.cpp:1091`), so every picture of those
        // sprites is the cleared one.
        let clear = crate::objects::cleared_sprite_colour(model);
        if animated {
            let base = bases[2] as usize + definition.base_sprite as usize;
            (0..definition.num_sprites as usize)
                .filter_map(|frame| {
                    self.sty_file.parse_sprite_clearing_colour(
                        &self.pal_data,
                        base + frame,
                        palette,
                        clear,
                    )
                })
                .collect()
        } else {
            let index = bases[2] as usize + definition.base_sprite as usize;
            match self
                .sty_file
                .parse_sprite_clearing_colour(&self.pal_data, index, palette, clear)
            {
                Some(sprite) => vec![sprite],
                None => Vec::new(),
            }
        }
    }

    /// Apply the mission cleanup (`MissionCleanupList::MissionCleanUp`):
    /// remove the tracked objects, cars and peds by their script
    /// variables.  A pickup-model object survives unless its entry was
    /// forced (`FORCE_CLEANUP`); a ped entry takes the script ped out
    /// of the world (the engine disbands its group and schedules the
    /// removal - the rebuild has no ped groups yet).
    pub(in crate::renderer) fn apply_mission_cleanup(
        &mut self,
        entries: &[crate::script::CleanupEntry],
    ) {
        use crate::script::CleanupKind;
        // Objects first (by variable index; the pickup ranges survive an
        // unforced entry, as the engine's push filter keeps them out).  A
        // matched object is not removed at once: the engine's
        // `MissionCleanUp` calls `Dealloc()` + `RequestRemovalWhenOffScreen()`
        // (reG2 `Source/ScriptManager.cpp:75`), which sets the removal state
        // to `when_off_screen_2` (`Object_5C.cpp:3009`) - the object stays
        // in the world, still drawn and still collectable, until it leaves
        // the view (`Object::PoolUpdate`, `Object_5C.cpp:1975`).  A forced
        // entry (`FORCE_CLEANUP`) removes it at once, as the engine's
        // `RequestRemoval` does.
        let forced: Vec<usize> = entries
            .iter()
            .filter(|entry| entry.kind == CleanupKind::Object && entry.forced)
            .map(|entry| entry.var as usize)
            .collect();
        if !forced.is_empty() {
            self.script_objects
                .retain(|object| !forced.contains(&object.var_index));
        }
        self.script_objects.iter_mut().for_each(|object| {
            if entries.iter().any(|entry| {
                entry.kind == CleanupKind::Object
                    && entry.var as usize == object.var_index
                    && !entry.forced
                    && !((64..=108).contains(&object.model) || (200..=244).contains(&object.model))
            }) {
                object.removal = crate::renderer::mesh::ObjectRemoval::WhenOffScreen;
            }
        });
        // Cars by variable index, highest pool index first so the removals
        // do not shift the ones still to go.
        let mut cars: Vec<usize> = entries
            .iter()
            .filter(|entry| entry.kind == CleanupKind::Car)
            .filter_map(|entry| {
                self.parked_cars
                    .iter()
                    .position(|car| car.var_index == entry.var as usize)
            })
            .collect();
        cars.sort_unstable_by(|a, b| b.cmp(a));
        cars.dedup();
        for index in cars {
            self.remove_car(index);
        }
        // Peds by variable index.
        self.peds.retain(|ped| {
            !entries
                .iter()
                .any(|entry| entry.kind == CleanupKind::Ped && entry.var as usize == ped.var_index)
        });
    }

    /// Remove the script objects the mission cleanup scheduled once they
    /// leave the view (`Object::PoolUpdate`, reG2 `Source/Object_5C.cpp:
    /// 1975`): an object in the `when_off_screen_2` removal state stays in
    /// the world - drawn and still collectable - while `IsSpriteInAnyPlayer
    /// Bounds` holds it on the screen (`Game.cpp:778`), and is freed once it
    /// is off.  The engine's margin is `kFpZero` (`Object_5C.cpp:1975`), so
    /// the rebuild uses the view bounds with no margin.
    pub(in crate::renderer) fn remove_offscreen_script_objects(&mut self) {
        use crate::renderer::mesh::ObjectRemoval;
        if !self
            .script_objects
            .iter()
            .any(|object| object.removal == ObjectRemoval::WhenOffScreen)
        {
            return;
        }
        let player_z = self.player.as_ref().map_or(2.0, |player| player.z);
        let (min_x, min_y, max_x, max_y) = self.view_bounds(player_z);
        self.script_objects.retain(|object| {
            object.removal != ObjectRemoval::WhenOffScreen
                || (object.x >= min_x
                    && object.x <= max_x
                    && object.y >= min_y
                    && object.y <= max_y)
        });
    }

    /// Morph the script object at the variable `var_index` to the model
    /// `new_model` (`Object::PoolGiveAndQueueObjectType` /
    /// `PoolGiveAndMarkDone`: the phone answers, stops ringing or dies).
    /// A no-op when the object is not there, the model is the same, or the
    /// new model has no sprites.
    pub(in crate::renderer) fn morph_script_object(&mut self, var_index: usize, new_model: u16) {
        let Some(pos) = self
            .script_objects
            .iter()
            .position(|o| o.var_index == var_index)
        else {
            return;
        };
        if self.script_objects[pos].model == new_model {
            return;
        }
        let sprites = self.decode_script_object(new_model);
        if sprites.is_empty() {
            return;
        }
        let object = &mut self.script_objects[pos];
        object.model = new_model;
        object.sprites = sprites;
        object.textures = vec![None; object.sprites.len()];
        object.frame = 0;
    }

    /// Place the parked cars of the level script.
    ///
    /// `ScriptThread::SCRCMD_PARKED_CAR_DECSET_503F80` creates a parked car
    /// for every `SCRCMD_PARKED_CAR_DECSET_3D` command; a height of 255.0
    /// means "snap to the ground".  Car sprites come from the `CARI` section
    /// of the style file (`sprite_graphic_bases()[0] + sprite_index`), where
    /// `sprite_index` is the cumulative sprite number of the car's model.
    ///
    /// A car of the script may pull a trailer (`mTrailerId` of
    /// `SCR_CAR_DATA_DEC`, reG2 `Source/ScriptThread.hpp:65`): the trailer
    /// is a second ordinary car that stands behind the cab
    /// (`CarManager::SpawnCabAndTrailer`, reG2 `Source/Car.cpp:1552`).
    pub fn set_parked_cars(&mut self, cars: &[crate::scr::ScrCar], gmp_map: &GmpMap) {
        self.parked_cars.clear();
        self.trailers.clear();
        for car in cars {
            self.spawn_script_car(car, gmp_map);
        }
    }

    /// Spawn one script car (`SCRCMD_CAR_DECSET` / `SCRCMD_CREATE_CAR`)
    /// with its trailer cargo where the declaration asks (`mTrailerId`:
    /// -1 none, -2 a small car, any other value the trailer model).
    fn spawn_script_car(&mut self, car: &crate::scr::ScrCar, gmp_map: &GmpMap) {
        // `ScriptThread::SCRCMD_CAR_DECSET_503BC0` (reG2
        // `Source/ScriptThread.cpp:498`): a trailer id of -1 means no
        // trailer and -2 a small car (half the size of the other cars);
        // any other value is the model of the trailer.
        let small = car.trailer_id == -2;
        let Some(mut cab) = self.build_parked_car(car, gmp_map) else {
            return;
        };
        if small {
            // `CarManager::SpawnCar_426AC0`: the small car is half as
            // big as the other cars.
            cab.half_w *= 0.5;
            cab.half_h *= 0.5;
            cab.scale = 0.5;
            self.parked_cars.push(cab);
            return;
        }
        let cab_index = self.parked_cars.len();
        // A flatbed (`TRUKTRNS`) carries its cargo on its own picture:
        // the cargo is not a trailer of its own.
        if car.trailer_id >= 0 && car.model == crate::cars::trailer::TRUKTRNS {
            let cargo = self.build_cargo(car);
            cab.cargo = cargo;
            self.parked_cars.push(cab);
            return;
        }
        self.parked_cars.push(cab);
        if car.trailer_id < 0 {
            return;
        }
        let Some(trailer) = self.build_trailer(car, gmp_map) else {
            return;
        };
        let trailer_index = self.parked_cars.len();
        self.parked_cars.push(trailer);
        let link = self.trailers.len();
        self.trailers.push(TrailerLink {
            cab: cab_index,
            trailer: trailer_index,
            hitch_clamped: false,
        });
        self.parked_cars[cab_index].trailer_link = Some(link);
        self.parked_cars[trailer_index].trailer_link = Some(link);
    }

    /// Build the car of a command of the level script.
    ///
    /// Returns `None` when the model of the car has no picture in the style
    /// file.
    fn build_parked_car(
        &self,
        car: &crate::scr::ScrCar,
        gmp_map: &GmpMap,
    ) -> Option<crate::renderer::traffic::ParkedCarSprite> {
        // Look up the car's collision footprint from CARI (w/h in pixels,
        // converted to half-tile extents).
        //
        // `Car::InitSprite` gives the car a collision shape of
        // `gPixelsToFix16.list[w]` x `gPixelsToFix16.list[h]` tiles and
        // `PixelsToFix16Table` converts a pixel with `Fix16(i) / 64`,
        // so the shape is w/64 x h/64 tiles.  The shape's width and
        // height are the *full* extents (`SpriteShape::
        // UpdateRotatedBoundingBox_5A3550` puts the corners at
        // +/-(w/2)), so the half extents are the pixel counts divided
        // by 128.
        let car_info = self
            .sty_file
            .car_info()
            .map(|infos| infos.iter().find(|c| c.model == car.model as u8).cloned())
            .flatten();
        // The palette of the car (`Car::SetCarRemap_43A780`): the script
        // gives the remap -1 (255) for "the car's own palette"
        // (`ScriptThread::SCRCMD_CAR_DECSET_503BC0` skips `SetCarRemap`
        // then), and a car without remaps (`car_info::has_remaps`) keeps
        // its own palette whatever the script asks - the ambulance and
        // the tank have none.  The effective choice is stored in the car:
        // 255 for the own palette, the palette number otherwise.
        //
        // The remap 0 of the script is the own palette as well, not the
        // shared remap palette 0: `Car::SetCarRemap` only calls
        // `Sprite::SetRemap` when `IsNotCurrentRemap` holds, and a fresh
        // sprite's remap is 0 (`Sprite::PoolAllocate`), so asking for
        // remap 0 compares equal and leaves the sprite on its own
        // palette.  The parked police cars of the level scripts ask for
        // remap 0 and keep the white police palette; applying the
        // shared palette 0 instead paints them dark blue.
        let has_remaps = car_info.as_ref().is_some_and(|info| info.num_remaps > 0);
        let effective_remap = if car.remap == 255 || car.remap == 0 || !has_remaps {
            255
        } else {
            car.remap
        };
        let sprite_index = self.sty_file.car_sprite(car.model as u8)?;
        let sprite = self.sty_file.parse_sprite(
            &self.pal_data,
            sprite_index,
            if effective_remap == 255 {
                crate::sty::SpritePalette::Own
            } else {
                crate::sty::SpritePalette::CarRemap(effective_remap)
            },
        )?;
        let half_w = car_info.as_ref().map(|c| c.w as f32 / 128.0).unwrap_or(0.4);
        let half_h = car_info.as_ref().map(|c| c.h as f32 / 128.0).unwrap_or(0.4);
        // `Car::IsEnterable_445360`: a trailer (the `trailer` bit of the
        // `info_flags`) cannot be entered.
        let enterable = car_info.as_ref().map(|c| !c.is_trailer()).unwrap_or(true);
        let z = if car.z == 255.0 {
            gmp_map.ground_z(car.x, car.y)?
        } else {
            car.z
        };
        Some(crate::renderer::traffic::ParkedCarSprite {
            model: car.model,
            x: car.x,
            y: car.y,
            z,
            rotation: car.rotation_deg,
            remap: effective_remap,
            half_w,
            half_h,
            enterable,
            sprite,
            texture: None,
            damage_sprite: None,
            damage_texture: None,
            traffic: None,
            hijacked: false,
            // A car of the level script is a parked car, it does not
            // count against the traffic (`car_kind::parked_car_9`).
            kind: CarKind::Parked,
            driver: None,
            damage: crate::cars::CarDamage::new(),
            // `GIVE_CAR_ALARM` gives the car the alarm
            // (`ScriptThread::Handle_GIVE_CAR_ALARM`, reG2
            // `Source/ScriptThread.cpp:5658`): the flag `car_flag::CarAlarm`
            // (0x80) is set on the car.
            flags: if car.alarm {
                crate::cars::damage::car_flag::CAR_ALARM
            } else {
                0
            },
            alarm: crate::cars::alarm::CarAlarm::new(),
            fire: None,
            is_wreck: false,
            // `Car::InitDoors_441A70`: the doors of the car are closed.
            doors: crate::cars::doors::CarDoors::new(
                car_info.as_ref().map(|c| c.num_doors as usize).unwrap_or(0),
            ),
            // The physics is built when somebody drives the car.
            physics: None,
            // `Car::Car_4395B0`: the engine of a new car is off.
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
            // `SCR_CAR_DATA_DEC::mCarIdx` (0x8) - the variable the script
            // names the car by.  The entity snapshot and the car-by-variable
            // opcodes (`IS_CAR_WRECKED`, `CHANGE_CAR_LOCK`, the cleanup)
            // resolve it; leaving it at `usize::MAX` made every script car
            // invisible to the VM (the tutorial's "Pyromaniac" brief fired on
            // an intact car because `IS_CAR_WRECKED` fell through to its
            // missing-car default).
            var_index: car.index,
            // The car stands still: it has no speed yet.
            last_speed: 0.0,
        })
    }

    /// Build the cargo of a flatbed (`TRUKTRNS`).
    ///
    /// `ScriptThread::SCRCMD_CAR_DECSET_503BC0` (reG2
    /// `Source/ScriptThread.cpp:528`): the cargo is a car of its own, but
    /// only its picture is used: it is attached to the picture of the
    /// flatbed and turned by 180 degrees.
    ///
    /// The cargo keeps the palette of its own model: the remap of the
    /// command belongs to the flatbed (`Car::SetCarRemap_43A780` does not
    /// reach the cargo, because the cargo is not a trailer of the flatbed).
    fn build_cargo(
        &self,
        car: &crate::scr::ScrCar,
    ) -> Option<crate::renderer::traffic::AttachedSprite> {
        let sprite_index = self.sty_file.car_sprite(car.trailer_id as u8)?;
        let sprite = self.sty_file.parse_sprite(
            &self.pal_data,
            sprite_index,
            crate::sty::SpritePalette::Own,
        )?;
        Some(crate::renderer::traffic::AttachedSprite {
            sprite,
            texture: None,
        })
    }

    /// Build the trailer of a car of the level script.
    ///
    /// `CarManager::SpawnCabAndTrailer` (reG2 `Source/Car.cpp:1552`) places
    /// the trailer behind the cab (`SpawnCabAndTrailerHelper`,
    /// `Source/Car.cpp:1516`) and keeps the two cars together in a
    /// `Trailer`.  The trailer is an ordinary car: it has its own model,
    /// its own picture and its own damage.
    fn build_trailer(
        &self,
        car: &crate::scr::ScrCar,
        gmp_map: &GmpMap,
    ) -> Option<crate::renderer::traffic::ParkedCarSprite> {
        let cab = crate::cars::trailer::Pose::new(car.x, car.y, car.rotation_deg);
        let place = crate::cars::trailer::spawn_pose(&cab);
        // The trailer of the script has the remap of the cab
        // (`ScriptThread::SCRCMD_CAR_DECSET_503BC0` calls
        // `Car::SetCarRemap`, which reaches the trailer of the cab).
        let trailer = crate::scr::ScrCar {
            // The trailer is spawned by the cab's command, not named by one.
            index: usize::MAX,
            model: car.trailer_id as u16,
            x: place.x,
            y: place.y,
            z: car.z,
            rotation_deg: place.rotation,
            remap: car.remap,
            trailer_id: -1,
            // The trailer of the cab has no alarm of its own: the level
            // script gives the alarm to the cars that it names, and it
            // names the cab.
            alarm: false,
        };
        let mut trailer = self.build_parked_car(&trailer, gmp_map)?;
        // The trailer stands at the height of the ground at its own place;
        // the engine puts it there as well (`CarManager::SpawnCarAtCorrectZ`).
        trailer.z = match gmp_map.ground_z(trailer.x, trailer.y) {
            Some(z) => z,
            None => trailer.z,
        };
        Some(trailer)
    }

    /// The player, if the level has one.
    pub fn player(&self) -> Option<&Player> {
        self.player.as_ref()
    }

    /// The player, if the level has one.
    pub fn player_mut(&mut self) -> Option<&mut Player> {
        self.player.as_mut()
    }

    /// The names of the car models (`car_names[model]`): the game layer
    /// reads them from the GXT text file of the game (`Gxt::car_names`,
    /// the key `car<N>` of `Car::GetCarStr`).
    pub fn set_car_names(&mut self, names: Vec<Option<String>>) {
        self.car_names = names;
    }

    /// Show the name of the car the player got into (`Car::AssignDriver`
    /// → `Hud::ShowCarName(GetCarStr())`, reG2 `Source/Car.cpp:4365`):
    /// the name of the model from the GXT text, upper case
    /// (`Hud::ShowCarName`: `StrToUpper`, `Hud.cpp:2662`), for
    /// [`hud::CAR_NAME_SECONDS`] seconds.  A car without a GXT entry
    /// (the train) shows no name.
    pub(in crate::renderer) fn show_car_name(&mut self, car_index: usize) {
        let Some(model) = self.parked_cars.get(car_index).map(|car| car.model) else {
            return;
        };
        let Some(Some(name)) = self.car_names.get(model as usize) else {
            return;
        };
        self.car_name = Some(name.to_uppercase());
        self.car_name_timer = hud::CAR_NAME_SECONDS;
    }

    /// Hide the car name (`Car::ClearDriver` → `Hud::HideCarName`,
    /// reG2 `Source/Car.cpp:4397`: `mDisplayTime = 0`, `Hud.hpp:736`).
    pub(in crate::renderer) fn hide_car_name(&mut self) {
        self.car_name = None;
        self.car_name_timer = 0.0;
    }

    /// The model of the car the player is driving (`car_model_enum`).
    ///
    /// The radio of the car depends on it: the police and the service
    /// vehicles listen to the emergency radio channel
    /// (`sound_obj::IsPoliceOrServiceVehicle_57F090`).
    pub fn player_car_model(&self) -> Option<u16> {
        self.player_car().map(|(_, car)| car.model)
    }

    /// A car of the given model for the tests of the other modules.
    ///
    /// The tests of the game need a car of a given model that the player
    /// drives: the radio of the car depends on the model.
    #[cfg(test)]
    pub(crate) fn test_car(&mut self, model: u16) {
        self.parked_cars.push(ParkedCarSprite {
            model,
            x: 128.5,
            y: 128.5,
            z: 2.0,
            rotation: 0.0,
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
            doors: crate::cars::doors::CarDoors::new(0),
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
        });
    }

    /// Advance the in-game clock by `dt` seconds.  Runs regardless of whether
    /// the player is on foot or in a car.
    pub fn tick_clock(&mut self, dt: f32) {
        self.clock = (self.clock + dt).rem_euclid(24.0 * 60.0);
    }

    /// Find the car the player gets into, if any.
    ///
    /// `CarManager::GetNearestFrontVehicle_445210`: the engine looks for
    /// the nearest car in front of the ped - the search starts half a tile
    /// in front of the ped (`Ang16::PolarToCartesian_41FC20`) and spirals
    /// out through the sprite grid.  The rebuild looks for the nearest car
    /// within four tiles of the ped: the engine's ped gives up on a car
    /// that is further away (`Ped::EnterCarStateMachine_46BDC0`, `kFpFour`).
    ///
    /// Returns the index of the car into [`MapRenderer::parked_cars`], or
    /// `None` if no car is close enough.  A trailer (the container) is
    /// never returned: the engine does not let the player enter it
    /// (`Car::IsEnterable_445360`).
    pub fn car_near(&self, x: f32, y: f32, z: f32, facing: f32) -> Option<usize> {
        // The point the search of the engine starts at: half a tile in
        // front of the ped.
        let (sin, cos) = facing.to_radians().sin_cos();
        let (sx, sy) = (x + sin * 0.5, y + cos * 0.5);
        self.parked_cars
            .iter()
            .enumerate()
            .filter(|(_, car)| {
                car.enterable
                    && z >= car.z
                    && z < car.z + 1.0
                    && car_distance(x, y, car.x, car.y) <= CAR_ENTER_RANGE
            })
            // The nearest car to that point is the car of the engine.
            .min_by(|(_, a), (_, b)| {
                let da = (a.x - sx).powi(2) + (a.y - sy).powi(2);
                let db = (b.x - sx).powi(2) + (b.y - sy).powi(2);
                da.total_cmp(&db)
            })
            .map(|(index, _)| index)
    }

    /// Get into the car next to the player, or leave the car.
    ///
    /// The engine's `Player::HandleControls_5668D0` uses the enter key to
    /// get into the nearest car in front of the ped and to leave it again.
    /// The ped does not jump into the car: the animation of the ped at the
    /// door of the car plays first (`Char_Anim_state::Entering_Car_6` and
    /// `Char_Anim_state::Exiting_Car_7`), and the renderer moves the ped
    /// while the animation plays
    /// (`MapRenderer::service_player_car_transition`).
    ///
    /// A car that drives by itself has a driver: the player takes it away
    /// from the driver and has the full control of it (see
    /// [`MapRenderer::hijack_car`]).
    ///
    /// Returns `Some(true)` when the player starts to get into a car,
    /// `Some(false)` when they start to get out, and `None` when nothing
    /// changed (no car nearby or no player).
    pub fn toggle_car(&mut self, map: &GmpMap) -> Option<bool> {
        // The ped is at the door of a car: the animation of the ped has the
        // player until it is over (`Char_Anim_state::Entering_Car_6` and
        // `Char_Anim_state::Exiting_Car_7`), so the enter key does nothing.
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.car_transition.is_some())
        {
            return None;
        }
        // A ped that is paralyzed by the shock, knocked down, shoved or dead
        // does not act at all: it never reaches for the door of a car.  The
        // engine's electrocuted ped stands in `ped_state_2::electrocuted_27`
        // and does nothing (`Char::Update_54C1A0`), and a dead or lying ped
        // is in `Char::UpdateDead_552E90` / `ped_state_2::lying_on_floor_22`.
        // Letting such a ped climb in would freeze the electrocution: the
        // shock only ticks on foot (`tick_world` with `player_active`), so a
        // paralyzed ped in a car would lie jolting forever and never be taken
        // to the hospital.
        if self.player.as_ref().is_some_and(|player| {
            player.down.is_some()
                || player.shoved.is_some()
                || player.electrocuted > 0
                || player.shock >= electric::ELECTROCUTION_THRESHOLD
                || player.is_dead()
                || player.is_jumping()
                || player.is_falling()
        }) {
            return None;
        }
        let in_car = self.player.as_ref().is_some_and(Player::in_car);
        if in_car {
            // Leave the car: the ped steps out of a door of the car.
            let car_index = self.player.as_ref().and_then(|player| player.car_index());
            let index = car_index?;
            let car = self.parked_cars.get(index)?;
            // `Car::CanExitCar_43AF10`: the player may only leave a car that
            // stands still.  A train is left the same way (`leave_train_38`,
            // at a stopped train): the speed of the train counts.
            let moving = car
                .physics
                .as_ref()
                .is_some_and(|physics| physics.speed() >= CAR_NEARLY_STOPPED)
                || (self.transport.is_train_car(index)
                    && self.transport.train_car_speed(index) >= 0.005);
            if moving {
                return None;
            }
            // A train is left only at a station, while its doors are open -
            // the same gate as boarding it.  A train that stands mid-route
            // (it yields for another train at the next station) has its
            // doors closed, so the player stays aboard until the train
            // reaches a station: the door of a car whose door is closed
            // cannot be used (`Ped::FindUsableCarDoor_467090`), and a train
            // is left the way it is boarded (`leave_train_38`, at a stopped
            // train with its doors open).
            if self.transport.is_train_car(index) && !self.transport.train_doors_open(index) {
                return None;
            }
            let (car_x, car_y, car_z, car_rotation) = (car.x, car.y, car.z, car.rotation);
            // The car stands still when nobody drives it.
            self.stop_car(index);
            // `Ped::ExitCarStateMachine_46C250`: the ped steps out of a door
            // of the car.  A train is left onto its platform - the door
            // nearest the platform of the station it stands at - and not
            // onto the tracks on the other side.
            let target = if self.transport.is_train_car(index) {
                self.transport.train_platform_target(index)
            } else {
                None
            };
            let door = match target {
                Some((tx, ty)) => self.closest_usable_car_door(map, index, tx, ty),
                None => self.usable_car_door(map, index),
            };
            let (x, y, z) = self
                .car_exit_position(map, index, target)
                .unwrap_or((car_x, car_y, car_z));
            let angle = car_rotation;
            if let Some(player) = self.player.as_mut() {
                player.x = x;
                player.y = y;
                player.z = z;
                player.angle = angle;
                player.set_in_car(false, None);
                match door {
                    // The ped climbs out of the car
                    // (`Char_Anim_state::Exiting_Car_7`).
                    Some(door) => {
                        player.anim = PlayerAnim::ExitingCar;
                        player.car_transition =
                            Some(CarTransition::Exiting(CarAnimState::exiting(index, door)));
                    }
                    // A car without a door in the `CARI` section: the ped
                    // steps out next to the car, as before.
                    None => player.anim = PlayerAnim::Standing(FrameAnim::new()),
                }
            }
            Some(false)
        } else {
            // `SET_ENTER_STATUS` off (`Player::DisableEnterVehicles`, and
            // all controls off likewise): the player does not get in
            // (getting out above still works).
            if self
                .player
                .as_ref()
                .is_some_and(|player| player.disable_enter_vehicles || player.disable_all_controls)
            {
                return None;
            }
            // Get into the car: the ped walks to the door of the car and
            // climbs in through it (`Ped::EnterCarStateMachine_46BDC0`,
            // `Char_Anim_state::Entering_Car_6`).
            let Some((px, py, pz, facing)) = self.player.as_ref().map(|p| (p.x, p.y, p.z, p.angle))
            else {
                return None;
            };
            let Some(car_index) = self.car_near(px, py, pz, facing) else {
                return None;
            };
            let Some(car) = self.parked_cars.get(car_index) else {
                return None;
            };
            // `Ped::EnterCarStateMachine_46BDC0`: the player needs a door
            // to get into the car (`Ped::FindUsableCarDoor_467090`).  A car
            // whose model has no doors in the `CARI` section is entered as
            // before.  The ped uses the door nearest to it - the one on the
            // side it stands on - not the door across the car.
            let usable_door = self.closest_usable_car_door(map, car_index, px, py);
            if self.car_has_doors(car_index) && usable_door.is_none() {
                return None;
            }
            // `Car::CanBeEnteredByPed_445280`: an emergency driver keeps
            // the player out; a locked door cannot be opened.
            if !can_be_entered_by_ped(car) {
                return None;
            }
            // A train is boarded only while its doors are open - from the
            // moment it stands at its stop tile until they start to close.
            // Once the doors are closed and the train starts to depart the
            // enter key does nothing for it; a moving train is not boarded
            // either (`Car::GetNearestFrontVehicle_445210` returns a wagon
            // only when the lead car stands, and the door of a moving or
            // closed train is not usable, `Ped::FindUsableCarDoor_467090`).
            if self.transport.is_train_car(car_index) && !self.transport.train_doors_open(car_index)
            {
                return None;
            }
            let (x, y, z, angle, model) = (car.x, car.y, car.z, car.rotation, car.model);
            // A car that drives by itself has a driver: the player takes it
            // away from the driver (`Ped::EnterCarStateMachine`, the
            // animation frame 9 of `char.cpp:1051`).  The AI of the car is
            // gone and the player has the full control of it.
            let hijacked = self.hijack_car(car_index, map);
            if hijacked {
                // `PlayerScoreTracker::AwardCarHijackedScore`: the score of
                // a stolen car is the value of its model in the `.gci` file.
                let value = self
                    .model_physics
                    .physics_of(model as u8)
                    .map(|handling| handling.value as u32)
                    .unwrap_or(0);
                if let Some(player) = self.player.as_mut() {
                    player.add_score(value);
                }
            }
            // Stealing an emergency vehicle makes the player wanted: the
            // engine registers the thief of a police car as a criminal and
            // gives him the first star (`char.cpp:1078`,
            // `RegisterCriminal` + `cop_1_stars`).
            if hijacked && crate::cars::models::is_police_or_service_vehicle(model) {
                self.raise_wanted_to_first_star();
            }
            // `Ped::EnterCarStateMachine_46BDC0` (reG2
            // `Source/Ped.cpp:9847`): the alarm of the car rings when the
            // player gets into it - the car is stolen then.  The engine
            // sounds the alarm before the ped sits down, so the car has no
            // driver yet.  Only the first theft sounds it: stepping out
            // and back in again stays quiet.
            self.trigger_car_alarm_when_stolen(car_index);
            // Whether the car had no door and the player sits in it at
            // once (the car name shows below, the climbing animation
            // shows it at its end).
            let mut boarded_at_once = false;
            if let Some(player) = self.player.as_mut() {
                match usable_door {
                    // The ped walks to the door of the car and climbs into
                    // it (`Char_Anim_state::Entering_Car_6`).
                    Some(door) => {
                        // The ped walks to the door of the car when the car
                        // is more than a tile away (`Ped::
                        // EnterCarStateMachine_46BDC0`).  A car that drives
                        // away from its driver is taken at once: the ped
                        // would not catch a car that drives faster than it
                        // can run (`gRunOrJumpSpeed_6FD7D0`).
                        let distance = car_distance(px, py, x, y);
                        if !hijacked && distance > CAR_ENTER_DISTANCE {
                            player.anim = PlayerAnim::Running(FrameAnim::new());
                            player.speed = PLAYER_WALK_SPEED;
                            player.attacking = false;
                            player.attack_edge = false;
                            player.car_transition = Some(CarTransition::Walking {
                                car_index,
                                door_index: door,
                                hijack: false,
                                stuck: 0,
                            });
                        } else {
                            player.anim = PlayerAnim::EnteringCar;
                            player.car_transition = Some(CarTransition::Entering(
                                CarAnimState::entering(car_index, door, hijacked),
                            ));
                        }
                    }
                    // A car without a door in the `CARI` section: the ped
                    // sits in it at once, as before.
                    None => {
                        player.x = x;
                        player.y = y;
                        player.z = z;
                        player.angle = angle;
                        player.set_in_car(true, Some(car_index));
                        boarded_at_once = true;
                    }
                }
            }
            // The car name of the car the player sits in at once shows
            // (`Car::AssignDriver` → `Hud::ShowCarName`); the car that
            // plays the climbing animation shows it when the animation
            // ends (`finish_player_car_transition`).
            if boarded_at_once {
                self.show_car_name(car_index);
            }
            Some(true)
        }
    }

    /// The parked cars of the level: (model, x, y, rotation in degrees, the
    /// remap palette, whether the player may enter it, the sprite's width and
    /// height in pixels).
    pub fn parked_cars_debug(&self) -> Vec<(u16, f32, f32, f32, f32, u8, bool, u16, u16)> {
        self.parked_cars
            .iter()
            .map(|car| {
                (
                    car.model,
                    car.x,
                    car.y,
                    car.z,
                    car.rotation,
                    car.remap,
                    car.enterable,
                    car.sprite.width,
                    car.sprite.height,
                )
            })
            .collect()
    }

    /// How many objects the level script placed.
    pub fn script_object_count(&self) -> usize {
        self.script_objects.len()
    }

    /// Start the map's tile animations (`ANIM` chunk).
    ///
    /// The engine registers them with its `TileAnimManager` when the map is
    /// loaded (`Map_0x370::load_anim_4E9280`); the base tile of every
    /// animation is remapped to the current frame's tile.
    pub fn set_tile_animations(&mut self, animations: &[crate::map::TileAnimation]) {
        self.tile_animations = TileAnimations::new(animations);
    }

    /// The tile that `tile` currently shows.
    ///
    /// The tile animations remap their base tile to the current frame, like
    /// the engine's global tile mapping table
    /// (`gtx_0x106C::SetTileRemap_5AA930`).
    pub fn animated_tile(&self, tile: u16) -> u16 {
        self.tile_animations.remap(tile)
    }

    /// Configure the static lighting model for a loaded map.
    ///
    /// `ambient` and `shading_level` come from the level's `.scr`; `enabled`
    /// is the manager's Noon/Dusk setting (`[video] lighting`).
    pub fn set_lighting(
        &mut self,
        lights: &[MapLight],
        ambient: f32,
        shading_level: u8,
        enabled: bool,
    ) {
        self.lights = lights.to_vec();
        self.light_grid = LightGrid::new(&self.lights);
        self.ambient = ambient;
        self.shading_level = shading_level;
        self.lighting = enabled;
    }

    /// Place the view at a world position (tile coordinates).
    ///
    /// Used to drop the camera on the scripted player spawn when a level
    /// loads.
    pub fn set_camera_center(&mut self, x: f32, y: f32) {
        self.camera.center_x = x;
        self.camera.center_y = y;
    }

    /// The camera (position, zoom and height).
    pub fn camera(&self) -> &MapCamera {
        &self.camera
    }

    /// The rectangle the map was last drawn into.
    ///
    /// The mouse position is reported in window coordinates, so the pointer
    /// has to be moved into this rectangle before it can be unprojected.
    pub fn screen_rect(&self) -> egui::Rect {
        self.screen_rect
    }

    /// The angle the player sprite should face to look at a point on the
    /// screen, in degrees (the engine's `Ang16` / 4, 0 = south).
    ///
    /// `pointer` is a position in the same coordinate space as `screen`
    /// (egui reports the pointer in window coordinates, and the render area
    /// is a rectangle in the same space).  It is unprojected onto the ground
    /// plane at the player's height - the inverse of
    /// `MapRenderer::ProjectVert_46BC70` - so that the ped can be steered
    /// with the mouse.
    ///
    /// `None` when there is no player or when the pointer is on the ped.
    pub fn aim_angle(&self, screen: egui::Rect, pointer: egui::Pos2) -> Option<f32> {
        let player = self.player.as_ref()?;
        let cam_height = self.camera.depth + 8.0;
        let depth = (cam_height - player.z).max(0.001);
        let scale = self.screen_scale(screen.width()) * depth.recip();
        if scale <= 0.0 {
            return None;
        }
        let center = screen.center();
        let wx = (pointer.x - center.x) / scale + self.camera.center_x;
        let wy = (pointer.y - center.y) / scale + self.camera.center_y;
        let dx = wx - player.x;
        let dy = wy - player.y;
        if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
            // The pointer is on the ped: keep the current facing.
            return None;
        }
        // The engine's `Ang16`: the direction is `(sin, cos)` of the angle,
        // so the angle is `atan2(dx, dy)` (see [`angle_convention`]).
        Some(engine_angle(dx, dy))
    }

    /// Spawn the player at the scripted `PLAYER_PED` position and make the
    /// camera follow it.
    ///
    /// `sprites` holds the decoded top-down ped graphics: the standing frame
    /// (local ped 211, i.e. the standing frame of `character_1` with the
    /// player's remap) and the eight jump frames (local ped 174..181).
    /// When the standing frame is `None` the player still exists and moves,
    /// but nothing is drawn.
    pub fn set_player(
        &mut self,
        x: f32,
        y: f32,
        z: f32,
        angle: f32,
        sprites: PlayerSprites,
        map: Option<&GmpMap>,
    ) {
        // Snap to ground (handles slopes) - use ground_z to find absolute ground height
        let mut final_z = z;
        if let Some(map) = map {
            if let Some(gz) = map.ground_z(x, y) {
                let dz = gz - z;
                if dz.abs() <= crate::map::MAX_STEP_UP {
                    final_z = gz;
                }
            }
        }
        self.player = Some(Player::new(x, y, final_z, angle, sprites));
        self.camera.center_x = x;
        self.camera.center_y = y;
    }

    /// Current player position, if a player has been spawned.
    pub fn player_position(&self) -> Option<[f32; 3]> {
        self.player.as_ref().map(Player::position)
    }

    /// The distance from the player to a point of the world (tiles).
    ///
    /// The engine measures the distance of the sounds to the listener
    /// (`sound_obj::ComputeEmitterDistanceSquared_4190B0`).
    pub(in crate::renderer) fn distance_to(&self, x: f32, y: f32) -> f32 {
        let Some(player) = self.player.as_ref() else {
            return f32::MAX;
        };
        ((player.x - x).powi(2) + (player.y - y).powi(2)).sqrt()
    }

    /// The player's facing direction in degrees (the engine's `Ang16` / 4,
    /// 0 = south, see [`angle_convention`]).
    pub fn player_angle(&self) -> Option<f32> {
        self.player.as_ref().map(|p| p.angle)
    }

    /// True while the player ped is airborne (mid-jump).
    pub fn player_is_jumping(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_jumping)
    }

    /// True while the player ped is falling.
    pub fn player_is_falling(&self) -> bool {
        self.player.as_ref().is_some_and(Player::is_falling)
    }

    /// Whether the player rides a train - sits in one of the carriages of
    /// one of the trains of the level.
    ///
    /// A train is no car for the radio: it has no radio of its own (its
    /// sounds are the engine, the rolling friction, the horn and the
    /// announcer - `sound_obj::ProcessTrainCab_413B90`), so the city
    /// ambience goes on while the player rides and no station name shows.
    pub fn player_in_train(&self) -> bool {
        self.player.as_ref().is_some_and(|player| {
            player
                .car_index()
                .is_some_and(|index| self.transport.is_train_car(index))
        })
    }

    /// Whether the player stands inside the collision box of a parked car.
    ///
    /// The jump ignores the parked cars, so the player can come down on
    /// top of one.  The jump is then extended until the player is clear of
    /// the car (see the notes, §36).
    pub(in crate::renderer) fn player_inside_car(&self, player: &Player) -> bool {
        cars_block_move_index(&self.parked_cars, player.x, player.y, player.z).is_some()
    }

    /// Whether the player stands on the electrified floor.
    ///
    /// The jump does not come down on the electrified floor either: the
    /// player that jumps over a train and would land on the electrified
    /// tracks between the train and the platform flies on until the floor
    /// under it is safe (a rebuild extension, like the one over the parked
    /// cars, see the notes §36).  The engine's shock only reaches a ped
    /// that is not jumping (`Char::Update_54C1A0`:
    /// `mCharState != Char_B4_state::Jumping_15`), so the landing on the
    /// electrified floor is the only way the tracks touch a jumping ped.
    pub(in crate::renderer) fn player_over_electrified(
        &self,
        player: &Player,
        map: &GmpMap,
    ) -> bool {
        self.is_electrified(map, player.x, player.y, player.z)
    }

    /// Is the point in the water?
    ///
    /// The engine drowns a ped that stands on a tile of the water group
    /// (`Sprite::IsOnWater`, sprite.cpp:557): the block **one level below**
    /// the sprite is asked for - `GetBlock(x, y, (zpos - 1).ToInt())` - and
    /// its lid tile must be a water tile that the map **animates**:
    /// `gtx_0x106C::IsRemappedWaterTile` wants the water group *and* a
    /// tile that is remapped to another one (the moving water of the
    /// `ANIM` chunk of the map).
    ///
    /// The rule matters on the ramps into the sea: the ramp is a slope
    /// block with the water tile as its lid, and the block below it is
    /// air - so the engine does not drown the ped on the ramp, while a
    /// rule that looks at the block the ped stands on would.
    ///
    /// The static water tiles of a style (tiles that do not animate) do
    /// not drown in the engine either.
    pub(in crate::renderer) fn is_water(&self, map: &GmpMap, x: f32, y: f32, z: f32) -> bool {
        // `Sprite::IsOnWater`: the block below the sprite.
        let level = if z > 0.0 {
            (z - 1.0).floor() as i32
        } else {
            z.floor() as i32
        };
        let Some(block) = map.block_at(x.floor() as i32, y.floor() as i32, level) else {
            return false;
        };
        let tile = face_tile(block.lid);
        if !self.sty_file.tile_groups.is_water(tile) {
            return false;
        }
        // `gtx_0x106C::IsRemappedWaterTile`: only the water that the map
        // animates drowns the ped.
        self.tile_animations.remap(tile) != tile
    }

    /// The surface group of the floor under a point.
    ///
    /// The `SPEC` section of the style file gives every tile a *surface
    /// group*; the ped asks for the group of the **lid tile** of the
    /// block it stands on (`FUN_00465650`).  The return value is the
    /// group, 1..=10; 0 = the tile is in no group; the group 4 is the
    /// water.  A point over no block counts as no group.
    pub(in crate::renderer) fn surface_group(&self, map: &GmpMap, x: f32, y: f32, z: f32) -> u8 {
        let Some(block) = map.block_under(x, y, z) else {
            return 0;
        };
        self.sty_file.tile_groups.group(face_tile(block.lid))
    }

    /// The steps of the player taken since this was called.
    pub fn take_footsteps(&mut self) -> Vec<Footstep> {
        std::mem::take(&mut self.footsteps)
    }

    /// The sounds of weapons and attacks since this was called.
    pub fn take_weapon_sounds(&mut self) -> Vec<WeaponSound> {
        std::mem::take(&mut self.weapon_sounds)
    }

    /// The shop sounds since this was called: the bank samples
    /// 62..67 of `sound_obj::PlayCarShopEventSound_413C50`.
    pub fn take_shop_sounds(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.shop_sounds)
    }

    /// The sound of the engine of the car of the player.
    ///
    /// The sound of the engine is a loop: it plays while the engine of the
    /// car runs, and its pitch and its loudness follow the speed of the car
    /// (`sound_obj::HandleCarEngineSound_4157C0`).  It is `None` when the
    /// engine of the car does not run - the sound stops then.
    pub fn engine_sound(&self) -> Option<crate::cars::engine::EngineSound> {
        self.engine_sound
    }

    /// The sound of the horn of the car of the player.
    ///
    /// The horn is a loop: it plays while the driver holds the special key
    /// (`Car::HandleSpecialInput_441800`, reG2 `Source/Car.cpp:5030`).  It
    /// is `None` when the horn is silent - and when the player is not in a
    /// car.
    pub fn horn_sound(&self) -> Option<crate::cars::horn::HornSound> {
        self.horn_sound
    }

    /// The sound of the siren of the car of the player.
    ///
    /// The siren is a loop: it plays while the emergency lights of the car
    /// are on (`sound_obj::HandleSirenActivationSound_4178C0`, reG2
    /// `Source/sound_obj.cpp:2377`).  It is `None` when the siren is silent.
    pub fn siren_sound(&self) -> Option<crate::cars::horn::SirenSound> {
        self.siren_sound
    }

    /// The sounds of the doors of the cars since this was called.
    ///
    /// A door makes a sound when it starts to open and when it starts to
    /// close (`sound_obj::HandleCarDoorSounds_4182E0`).
    pub fn take_door_sounds(&mut self) -> Vec<crate::cars::car_sounds::DoorSound> {
        std::mem::take(&mut self.door_sounds)
    }

    /// The sounds of the starter motors since this was called.
    ///
    /// The motor of a car sounds while its engine starts
    /// (`sound_obj::HandleCarEngineStartSound_418610`).
    pub fn take_starter_sounds(&mut self) -> Vec<crate::cars::car_sounds::StarterSound> {
        std::mem::take(&mut self.starter_sounds)
    }

    /// The sounds of the air brakes since this was called.
    ///
    /// The brakes of a heavy truck or a bus hiss when the vehicle stops
    /// (`sound_obj::HandleHeavyVehicleStopSound_417E30`).
    pub fn take_air_brake_sounds(&mut self) -> Vec<crate::cars::car_sounds::AirBrakeSound> {
        std::mem::take(&mut self.air_brake_sounds)
    }

    /// The sound of the tyres of the car of the player that slip.
    ///
    /// The sound is a loop: it plays while the tyres slip
    /// (`sound_obj::HandleCarTireScrubSound_418720`).  It is `None` when the
    /// tyres do not slip - the sound stops then.
    pub fn skid_sound(&self) -> Option<crate::cars::car_sounds::SkidSound> {
        self.skid_sound
    }

    /// The sound of the truck of the player that corners.
    ///
    /// The sound is a loop: it plays while the truck slides
    /// (`sound_obj::HandleTruckCorneringAudio_417FD0`).  It is `None` when
    /// the truck does not slide - the sound stops then.
    pub fn truck_cornering_sound(&self) -> Option<crate::cars::car_sounds::TruckCorneringSound> {
        self.truck_cornering_sound
    }

    /// The noise of the cars of the traffic: the car and its loudness.
    ///
    /// The noise is a loop: it plays while the car drives
    /// (`sound_obj::HandleAICarEngineSound_418190`).
    pub fn ai_car_sounds(&self) -> &[(usize, crate::cars::car_sounds::AiCarSound)] {
        &self.ai_car_sounds
    }

    /// The loop sounds of the trains: the train, the sound and the
    /// loudness.  They are rebuilt on every tick of the trains
    /// (`sound_obj::HandleTrainEngineSound_4140C0` and
    /// `HandleTrainCabRollingFrictionSound_4143A0`).
    pub fn train_sounds(&self) -> &[crate::renderer::transport::TrainSound] {
        &self.train_sounds
    }

    /// The one-shot sounds of the trains since the last call
    /// (`sound_obj::HandleTrainStationSound_414710`, the horn of
    /// `Car::TryHonkHorn_4416D0`).
    pub fn take_train_one_shots(&mut self) -> Vec<crate::renderer::transport::TrainOneShot> {
        std::mem::take(&mut self.train_one_shots)
    }

    /// The tracks of the tanks of the traffic: the car and its loudness.
    ///
    /// The tracks are a loop: they sound while the tank drives
    /// (`sound_obj::HandleTankMovementSound_414C50`).
    pub fn tank_sounds(&self) -> &[(usize, crate::cars::car_sounds::TankTracksSound)] {
        &self.tank_sounds
    }

    /// The sound of the tracks of the tank of the player.
    ///
    /// The tracks are a loop: they sound while the tank drives
    /// (`sound_obj::HandleTankMovementSound_414C50`).  They are `None` when
    /// the tank stands still or when its engine does not run.
    pub fn tank_tracks_sound(&self) -> Option<crate::cars::car_sounds::TankTracksSound> {
        self.tank_tracks_sound
    }

    /// The sound of the damage of the car of the player.
    ///
    /// The engine of a car that takes damage rattles (`sound_obj::
    /// HandleCarDamageSound_4174B0`): the sound is a loop, and it plays
    /// while the engine of the car runs and the car takes more damage than
    /// the 16000 - the damage at which the car catches fire.
    pub fn damage_sound(&self) -> Option<crate::cars::car_sounds::CarDamageSound> {
        self.damage_sound
    }

    /// The sound of the alarm of the car of the player.
    ///
    /// The alarm is a loop: it plays while the lights of the car flash
    /// (`sound_obj::HandleCarAlarmSound_417680`).
    pub fn alarm_sound(&self) -> Option<crate::cars::car_sounds::CarAlarmSound> {
        self.alarm_sound
    }

    /// The sounds of the damage of the other cars: the car and its sound.
    ///
    /// The engine plays the sound of the damage of every car of the world
    /// (`sound_obj::HandleCarDamageSound_4174B0`).
    pub fn car_damage_sounds(&self) -> &[(usize, crate::cars::car_sounds::CarDamageSound)] {
        &self.car_damage_sounds
    }

    /// The sounds of the alarm of the other cars: the car and its sound.
    ///
    /// The engine plays the alarm of every car of the world whose lights
    /// flash (`sound_obj::HandleCarAlarmSound_417680`).
    pub fn car_alarm_sounds(&self) -> &[(usize, crate::cars::car_sounds::CarAlarmSound)] {
        &self.car_alarm_sounds
    }

    /// The sounds of the cars that burn: the car and its sound.
    ///
    /// The fire of a car is an explosion of the world, and the explosion
    /// makes the sound of a burning car (`Car::SpawnDamageFireEffect_43B870`).
    /// The fire of the engine lives as long as the car
    /// (`explosion_timer::forever_9999`), so the sound of the burning car
    /// goes on while the car burns.
    pub fn car_burning_sounds(&self) -> &[(usize, crate::cars::car_sounds::CarFireSound)] {
        &self.car_burning_sounds
    }

    /// The places where a character was electrocuted since this was called.
    ///
    /// The sound of the electrocution is played there
    /// (`sound_obj::HandlePedVoiceEvent`: the sound 58 `SFX_ELECTROCUTED`,
    /// the volume 40, heard up to thirty-five tiles).
    pub fn take_electrocutions(&mut self) -> electric::Electrocutions {
        std::mem::take(&mut self.electrocutions)
    }

    /// The sound of the crash of the cars since this was called.
    ///
    /// The engine plays the sound of the crash that is nearest to the player
    /// (`sound_obj::ProcessType6_CollisionSoundQueue_413760`); the rebuild
    /// plays the same sound.  The loudness of the sound falls off with the
    /// distance to the player (`sound_obj::CalcVolume_41A3F0`), so the
    /// loudness of the sound that is returned is the loudness that the
    /// player hears.
    pub fn take_crash_sound(&mut self) -> Option<crate::cars::car_sounds::CrashSound> {
        let crashes = std::mem::take(&mut self.crash_sounds);
        let crash = crashes
            .into_iter()
            .filter_map(|(x, y, sound)| {
                let volume = crash_volume(sound.volume, self.distance_to(x, y))?;
                Some((volume, sound))
            })
            .max_by_key(|(volume, _)| *volume)?;
        Some(crate::cars::car_sounds::CrashSound {
            entry: crash.1.entry,
            // The loudness that the player hears.
            volume: crash.0,
        })
    }

    /// Whether the player fell into the water since this was called.
    ///
    /// The engine drowns a ped that falls into the water, and the drowning
    /// makes the sound of the splash (`Char::DrownPed`).
    pub fn take_splash(&mut self) -> bool {
        std::mem::take(&mut self.splash)
    }

    /// The world's 30 Hz logic tick.
    ///
    /// The engine updates the whole world on its logic tick, no matter what
    /// the player does: the tile animations, the bullets, the thrown objects,
    /// the explosions and the pedestrians keep running while the player sits
    /// in a car.  `player_active` is false while the player is in a car: the
    /// ped is hidden inside it, so it neither walks nor shoots.
    pub(in crate::renderer) fn tick_world(
        &mut self,
        gmp_map: &GmpMap,
        dt: f32,
        player_active: bool,
    ) {
        let dt = dt.clamp(0.0, 0.1);

        // The car name display counts down with the frame: the engine's
        // `Hud::UpdateCarName` decrements `mDisplayTime` (120 logic ticks
        // = 4 s, `Hud.cpp:2670`) every tick until the name is gone.
        self.car_name_timer = (self.car_name_timer - dt).max(0.0);

        // The game logic runs at 30 Hz (`Game::GetFrameDurationMs_4B8BB0`).
        // The tile animations advance on that tick, like the engine's
        // `Game::UpdateGame_4B9410` does, and so does the jump animation.
        self.tick_accum += dt;
        while self.tick_accum >= GAME_TICK {
            self.tick_accum -= GAME_TICK;
            self.tile_animations.update();
            // The cop heads animate on the logic tick: the frame flips every
            // two ticks (`Hud_CopHead::UpdateHead`, `Hud.cpp:505`).
            self.cop_head_anim = self.cop_head_anim.wrapping_add(1);
            // The logic tick counter: the pain-voice gate and the
            // mugger voice parity are measured against it.
            self.logic_ticks = self.logic_ticks.wrapping_add(1);
            // The minimap's explored cells mark every logic step, shown
            // or not (`PortMinimap::Update`); its pins are looked for
            // again every sixty steps, as the cranes and the gangs'
            // phones come with the level's script.
            self.mark_minimap_explored();
            if self.logic_ticks % minimap::PIN_REFRESH_TICKS == 0 {
                self.refresh_minimap_pins();
            }
            // The shake of the cop heads while the police pursue the player
            // (`Hud_CopHead::UpdateHead`, `Hud.cpp:505`: the height of the
            // head moves with its velocity while the frame flips, and it
            // turns between -4 and +4; `Police::IsBeingPursued_56F800`
            // decides whether the heads shake).
            if self.is_being_pursued() {
                if self.cop_head_anim % 2 == 0 {
                    self.cop_head_shake += self.cop_head_velocity;
                    if self.cop_head_shake == -4 {
                        self.cop_head_velocity = 1;
                    } else if self.cop_head_shake == 4 {
                        self.cop_head_velocity = -1;
                    }
                }
            } else {
                self.cop_head_shake = 0;
            }
            // The wanted level cools down: 900 ticks (30 s) without a new
            // crime clear it again (`Police.cpp:584`, the engine's
            // `mWantedTimer >= 900` cool-down).  A new crime restarts the
            // count (`add_wanted_points`).
            if self.wanted_points > 0 {
                self.wanted_cooldown = self.wanted_cooldown.saturating_add(1);
                if self.wanted_cooldown >= WANTED_COOLDOWN_TICKS {
                    self.wanted_points = 0;
                    self.wanted_level = 0;
                    self.wanted_cooldown = 0;
                }
            }
            // The recent crime timer counts down (`Ped::mRecentCrimeTimer`,
            // `Ped.cpp:4447`).
            self.recent_crime = self.recent_crime.saturating_sub(1);
            // The arcs of the electro gun live for one tick; the flame
            // stream lives a few ticks and rises.
            self.electro_arcs.clear();
            self.update_flame_stream();
            // The dynamic lights are rebuilt every tick by their producers
            // (the train cab's headlight for now, `service_trains`); a level
            // script or a burning car can add theirs the same way.
            self.dynamic_lights.clear();
            let mut shots = Vec::new();
            let mut throw = None;
            let mut explode_in_hand = None;
            let mut punch_at: Option<(f32, f32, f32)> = None;
            let mut electro_at: Option<(f32, f32, f32, f32)> = None;
            let mut electrocution_at: Option<(f32, f32)> = None;
            if player_active {
                // The jump only comes down on an open spot: when the ped
                // would land on a parked car or on the electrified floor,
                // the jump is extended and the ped keeps flying until it
                // is clear of both (a rebuild extension, see the notes §36).
                let can_land = match self.player.as_ref() {
                    Some(player) => {
                        !self.player_inside_car(player)
                            && !self.player_over_electrified(player, gmp_map)
                    }
                    None => true,
                };
                // A footstep: which sound it makes depends on the floor
                // under the ped; which variant it has on which step it is.
                let mut step_event = None;
                let in_water = {
                    let (bx, by, bz) = match self.player.as_ref() {
                        Some(player) => (player.x, player.y, player.z),
                        None => (0.0, 0.0, 0.0),
                    };
                    self.is_water(gmp_map, bx, by, bz)
                };
                // Driving with a car weapon selected: the attack button
                // fires that weapon (`service_car_weapons`), not the
                // weapon of the ped - the two must not fire at once.
                let car_weapon_active = self
                    .player
                    .as_ref()
                    .is_some_and(|player| player.car_index().is_some())
                    && self.selected_car_weapon.is_some();
                if let Some(player) = self.player.as_mut() {
                    let steps_before = player.steps_taken;
                    player.tick_anim(can_land);
                    // The shove of a car flies or slides the player and
                    // lands as the impact decided
                    // (`Char::HandleCarImpact_5538A0`).
                    player.tick_shove(gmp_map);
                    // The shock counter of the player
                    // (`Ped::ManageShocking_45BC70`).
                    if player.tick_electrocution() {
                        electrocution_at = Some((player.x, player.y));
                    }
                    // The burning of the player (`Ped::ManageBurning_45BE90`).
                    player.tick_burning(in_water);
                    // `Char::Attack_54DD70`: the punch hits on the tick its
                    // animation enters the contact frame - once per punch
                    // cycle, on the logic tick, not per rendered frame.
                    if player.punch_contact_now() {
                        punch_at = Some((player.x, player.y, player.z));
                    }
                    if player.steps_taken > steps_before {
                        let variant = ((player.steps_taken - 1) % 4 + 1) as u8;
                        step_event = Some(((player.x, player.y, player.z), variant));
                    }
                    // The fall runs on the logic tick, like the engine's falling
                    // state (`Char::state_8_5520A0`).
                    if player.is_falling() {
                        fall_step(gmp_map, &self.parked_cars, player);
                    }
                    // `Ped::ManageWeapon_46F390`: a ped that attacks with a
                    // weapon pulls the trigger every tick - the weapon's reload
                    // timer decides how often that really is a shot.
                    // The ped's weapons stay dormant while a car weapon is
                    // selected (`car_weapon_active`): the attack button drives
                    // that weapon in `service_car_weapons`, not the one in the
                    // ped's hand.
                    if player.attacking && player.has_weapon() && !car_weapon_active {
                        if player.weapons.current_kind()
                            == Some(crate::weapons::WeaponType::ElectroGun)
                        {
                            // The electro gun shocks without shots
                            // (`Weapon::shocker_5E06B0` has no reload): the
                            // jolts run while the button is held, and its
                            // sound is queued on every pull - the engine's
                            // sample 318 is a releasing sound, so the
                            // crackle runs while the trigger is held, hit
                            // or miss (`sound_obj.cpp:6918`).
                            self.weapon_sounds
                                .push(WeaponSound::Fire(crate::weapons::WeaponType::ElectroGun));
                            electro_at = Some((player.x, player.y, player.z, player.angle));
                        }
                        if player.has_throwable() {
                            // The throwable weapons are charged while the button
                            // is held (`Weapon::pull_trigger_5E3670`).
                            player.charge_throw();
                            // The throwable detonates in the hand when the player
                            // holds it for too long.
                            if player.throw_charge == crate::weapons::THROW_IN_HAND_CHARGE {
                                player.throw_charge = -1;
                                let grenade = player.weapons.current().map(|w| w.kind())
                                    == Some(crate::weapons::WeaponType::Grenade);
                                if let Some(weapon) = player.weapons.current_mut() {
                                    weapon.decrement_ammo();
                                    weapon.set_reload_timer(4);
                                    let keep = weapon.has_ammo();
                                    if !keep {
                                        if let Some(kind) = player.weapons.current_kind() {
                                            player.weapons.remove(kind);
                                        }
                                    }
                                }
                                explode_in_hand = Some(grenade);
                            }
                        } else {
                            shots = player.weapons.fire(player.angle);
                            if !shots.is_empty() {
                                // A weapon shot: which sound it makes
                                // depends on which weapon was fired.
                                if let Some(kind) = player.weapons.current_kind() {
                                    self.weapon_sounds.push(WeaponSound::Fire(kind));
                                }
                            }
                            // The double fire rate power-up halves the time
                            // the weapon needs before it fires again.
                            if !shots.is_empty()
                                && player.powerups.is_active(PowerUp::DoubleFireRate)
                            {
                                if let Some(weapon) = player.weapons.current_mut() {
                                    let timer = weapon.reload_timer();
                                    weapon.set_reload_timer(timer / 2);
                                }
                            }
                        }
                    } else if !car_weapon_active && player.has_throwable() {
                        // The button was released: the projectile leaves the
                        // hand (`Weapon::ChuckThrowable_5E34B0`) - the weapon puts
                        // its reload timer back after a throw, and Chuck lets the
                        // next throw when that timer is over.
                        if player.weapons.reload_timer() > 0 {
                            player
                                .weapons
                                .set_reload_timer(player.weapons.reload_timer() - 1);
                        } else {
                            throw = player.release_throw();
                        }
                    }
                }
                // A footstep was taken: which sound it makes, on what.
                if let Some(((x, y, z), variant)) = step_event {
                    let surface = self.surface_group(gmp_map, x, y, z);
                    self.footsteps.push(Footstep { surface, variant });
                }
                // The ped at the door of a car: the animation of the ped
                // that climbs into a car and the one that climbs out of it
                // (`Char_Anim_state::Entering_Car_6` and
                // `Char_Anim_state::Exiting_Car_7`).
                self.service_player_car_transition(gmp_map);
            }
            // The punch of the player hits the peds around it
            // (`Ped::HandleClosePedInteraction_46F720`): checked on
            // every tick of the contact window, landed once per punch.
            if let Some((px, py, pz)) = punch_at {
                if self.apply_player_punch(px, py, pz) {
                    self.weapon_sounds.push(WeaponSound::PunchHit);
                    if let Some(player) = self.player.as_mut() {
                        player.punch_hit_done = true;
                    }
                }
            }
            // The electro gun jolts the peds and cars around the player
            // (`Weapon::shocker_5E06B0`).
            if let Some((px, py, pz, angle)) = electro_at {
                self.apply_electrogun(gmp_map, px, py, pz, angle);
            }
            // The sound of the paralysis of the player.
            if let Some((x, y)) = electrocution_at {
                self.push_electrocution(x, y);
            }
            // The shots leave the ped at its muzzle (`Weapon::pistol_5DD860`).
            for shot in &shots {
                let (sin, cos) = shot.angle.to_radians().sin_cos();
                let (x, y, z) = match self.player.as_ref() {
                    Some(player) => (player.x, player.y, player.z),
                    None => continue,
                };
                self.spawn_bullet(shot, x + sin * shot.muzzle, y + cos * shot.muzzle, z);
                // Every shot puts the shooter on the list of the
                // threatening peds (`Ped::AddThreateningPedToList`), so
                // the street peds near the player run from him.
                self.add_threat(x, y, threats::bullet_threat_voice(shot.model));
            }
            // The thrown object leaves the hand half a tile above the feet
            // (`kFP16Half_706DA8`).
            if let Some(throw) = &throw {
                if let Some(player) = self.player.as_ref() {
                    let angle = player.angle;
                    self.spawn_thrown(throw, player.x, player.y, player.z + 0.5, angle);
                }
            }
            if let Some(grenade) = explode_in_hand {
                if let Some(player) = self.player.as_ref() {
                    let (x, y, z) = (player.x, player.y, player.z);
                    // The explosion of the engine (`explosion_type::small_18`,
                    // `Weapon.cpp:623`): the grenade held too long goes off
                    // in the hand, with its blast.  (The molotov goes off in
                    // the hand in the rebuild only - documented deviation -
                    // and keeps the fire without a blast.)
                    self.spawn_explosion(x, y, z);
                    if grenade {
                        self.spawn_blast(x, y, z, combat::SMALL_BLAST_RADIUS, true);
                    }
                    if !grenade {
                        // The molotov sets the ped on fire as well.
                        self.spawn_fire(x, y, z);
                    }
                }
            }
            self.update_bullets(gmp_map);

            self.update_thrown(gmp_map);
            self.update_explosions();
            // The blast damage of the explosions
            // (`Explosion::ApplyBlastDamage`).
            self.update_blasts();
            self.update_car_fires();
            // The pickups of the level script cycle through their frames
            // (`Object::UpdateAnimation_5257D0`).
            self.update_script_object_anims();
            // The objects the mission cleanup scheduled leave the world once
            // they are off the screen (`Object::PoolUpdate`, reG2
            // `Source/Object_5C.cpp:1975`).
            self.remove_offscreen_script_objects();
            // The name of the collected pickup counts down
            // (`Hud_PickupText::DecrementTimer`), and the brief at the
            // bottom of the screen with it.
            self.tick_pickup_text();
            self.tick_brief_text();
            // The mission message overlay counts down
            // (`Hud_Message::DecrementTimeToShow`).
            self.tick_message();
            // The cars that exploded count down to their wreck
            // (`Car::CountDownToWreck_441360`).
            self.count_down_wrecks();
            // The cars that nobody drives are simulated on the logic tick,
            // like every other car of the world (`Car::ServicePhysics_442190`).
            // They are the oldest cars of the pool of the engine, so they
            // are serviced before the car of the player.
            self.move_standing_cars(gmp_map);
            // The car of the player drives on the logic tick, like every
            // other car of the world (`Car::ServicePhysics_442190`).
            self.drive_player_car(gmp_map);
            // The car shops and the car weapons of the car of the
            // player (`Car::HandleShops_443C40`, the car weapons of
            // `Weapon::pull_trigger_5E3670` on a car weapon).
            self.service_shops();
            // The tanks, gun jeeps and fire trucks get their roof gun,
            // flags and weapon (`Car::PutTankCannonOnRoof_440B10` and
            // kin at their spawn).
            self.service_roof_weapons();
            self.service_car_weapons(gmp_map);
            // The roof guns of the pursuit aim at the player and fire
            // (`Ped::FireAtPlayer`).
            self.service_ai_roof_guns(gmp_map);
            // The armed car bombs count their fuses down on every car
            // of the world, driven or not (`Car::Update` services
            // `mExploderTimer` of every car).
            self.service_car_bombs();
            // The cranes of the level, their conveyor belts, the power-up
            // triggers and the generators (`CranePool::CranesService` and
            // `GeneratorPool::GeneratorsService`, serviced before the cars
            // of the world).
            self.service_cranes();
            // The crushers of the level (`CrusherPool::CrushersService`,
            // serviced with the cranes), and the destructors at the ends
            // of the belts.
            self.service_crushers();
            self.service_destructors();
            self.service_dropped(gmp_map);
            // The truck of the player picks up a trailer that stands near
            // its hitch (`Car::TryHitchTrailer_442810`).
            self.try_hitch_trailers();
            self.tick_peds(gmp_map);
            // The voices of the peds (`sound_obj::HandlePedVoiceEvent`):
            // the events the tick set are resolved to bank samples for
            // the game to play.
            self.service_ped_voices(gmp_map);
            self.tick_traffic(gmp_map);
            // The arrest sequence (`objectives_enum::call_police_car_54`,
            // reG2 `Source/Ped.cpp:8695`): the police car drives in from
            // off the screen, the arrested player boards it, rides and
            // is thrown out of the moving car.  It runs after the
            // traffic so the car has moved.
            self.service_police_pickup(gmp_map);
            // The cars that drove into the peds and the player
            // (`Char::HandleCarImpact_5538A0`).
            self.service_car_ped_impacts();
            // The phones: the ringing ones ring, and the player walking
            // into one answers it (`Char::PhoneTouched` ->
            // `ScriptManager::AnswerPhone`); then the script VM steps
            // (`ScriptManager::ExecuteScriptThreads`, `Game::UpdateGame`).
            self.service_phones();
            self.execute_scripts(gmp_map);
            // The guidance arrows (`Hud::UpdateHUD` services them after
            // the script threads ran).
            self.service_hud_arrows(gmp_map);
            // The skid marks get older and the old ones go away
            // (`Object::UpdateAnimation_5257D0`).
            self.age_skid_marks();
            // The doors of the cars are serviced on the logic tick
            // (`Car::ServiceDoorsLightsAndHorn_4426D0`), so a door that
            // opens closes again on its own.
            self.service_all_car_doors();
            // The alarm of the cars counts down on the logic tick as well
            // (`Car::UpdateLights_441E70`).
            self.service_car_alarms();
            // The sound objects of the level script are serviced on the
            // logic tick as well (`sound_obj::ProcessEffectOnlyObject`).
            self.script_sounds_of_tick();
            // The traffic lights of the level change with the clock of the
            // game (`TrafficLights::TrafficLightsService_5C2950`).
            self.service_traffic_lights();
            // The characters that stand on the electrified floors - the
            // railway tracks of the maps - take a shock
            // (`Char::Update_54C1A0`).
            self.service_electric_floors(gmp_map);
            // The electrify power-up shocks the peds that touch the
            // player (`Ped::ManageShocking_45BC70`).
            self.service_electro_fingers(gmp_map);
            // The bus stops of the level and the bus that serves them
            // (`PublicTransport::BusesService_5793A0`).
            self.service_bus(gmp_map);
            // The trains of the level on their railways
            // (`PublicTransport::PublicTransportService_57A7A0`).
            self.service_trains(gmp_map);

            // The power-ups wear off: their timers run down with the clock
            // of the game.  The timers run while the player is in a car as
            // well.
            // The announcer line of a death that starts this tick
            // ("WASTED!", or "SHOCKING!" over an electrocution - the
            // engine's single pending slot, played by `Player::Wasted`).
            let announce = match self.player.as_ref() {
                Some(player)
                    if player.is_dead() && player.death_left == peds::PLAYER_DEATH_TICKS =>
                {
                    Some(if player.died_electrocuted { 25 } else { 29 })
                }
                _ => None,
            };
            if let Some(line) = announce {
                self.play_voice_line(line);
            }
            if let Some(player) = self.player.as_mut() {
                player.powerups.tick(GAME_TICK);
                // The grace period after the respawn wears off, too.
                player.tick_respawn_invulnerability(GAME_TICK);
                // `Player::Wasted`: the death countdown runs on the logic
                // tick, in a car as well as on foot - the corpse stays on
                // the ground (`PLAYER_DEATH_TICKS`) before the hospital.
                if player.is_dead() && player.death_left > 0 {
                    player.death_left -= 1;
                }
                // `Player::Busted`: the countdown of an arrested ped runs
                // the same way, on the logic tick.
                if player.is_busted() && player.busted_left > 0 {
                    player.busted_left -= 1;
                }
            }

            // The police car of the arrest (`call_police_car_54`) is
            // called two ticks before the countdown ends
            // (`Player.cpp:2081`): it spawns off the screen on the road
            // near the restart point and drives to the arrested player,
            // who is taken aboard when it reaches him.
            if self.player.as_ref().is_some_and(|player| {
                player.is_busted() && player.busted_left == traffic::police::PICKUP_CALL_TICKS
            }) {
                if let Some(at) = self.player.as_ref().and_then(|player| {
                    let (x, y) = gmp_map.restart_point(player.x, player.y)?;
                    let z = gmp_map.ground_z(x, y).unwrap_or(player.z);
                    Some((x, y, z))
                }) {
                    self.start_police_pickup(gmp_map, at);
                }
            }

            // The water kills: the engine drowns a ped that stands on a
            // tile of the water group, and the health goes to zero, so the
            // death is like any other death and the player is taken to the
            // hospital.  The check is outside the branch of the player, so
            // a car that drives into the sea drowns its driver as well.
            let in_water = match self.player.as_ref() {
                Some(player) => self.is_water(gmp_map, player.x, player.y, player.z),
                None => false,
            };
            if in_water {
                if let Some(player) = self.player.as_mut() {
                    // `Char::DrownPed`: the ped that drowns makes the sound
                    // of the splash - but only when it drowns, not every
                    // tick that it stands in the water.
                    let drowning = player.health > 0;
                    player.drown();
                    if drowning {
                        self.splash = true;
                    }
                }
            }
        }
    }

    /// Update the world without the player.
    ///
    /// The engine keeps the world running while the player is in a car, so
    /// the rebuild does the same: the pedestrians walk, the bullets fly and
    /// the tile animations play while the player sits in the car.
    pub fn update_world(&mut self, gmp_map: &GmpMap, dt: f32) {
        // A dead player is taken to the hospital and comes back to life
        // there.  The world keeps running while the player sits in the car,
        // so this is where the death is noticed when the player is driving.
        self.respawn_player(gmp_map);
        // The twin of the death: the arrested player is taken away when
        // his countdown is over (`Player::Busted`).
        self.respawn_busted_player(gmp_map);
        self.tick_world(gmp_map, dt, false);
    }

    /// The world rectangle the camera can see at height `z`.
    pub(in crate::renderer) fn view_bounds(&self, z: f32) -> (f32, f32, f32, f32) {
        camera_view_bounds(&self.camera, self.screen_rect, z)
    }

    /// Whether a world point projects inside the camera's view.
    pub(in crate::renderer) fn point_on_screen(&self, x: f32, y: f32, z: f32) -> bool {
        let (left, top, right, bottom) = self.view_bounds(z);
        x >= left && x <= right && y >= top && y <= bottom
    }

    /// Render the map with authentic semi-3D depth.
    /// Set the cap of the automatic field of view (the Display Setup
    /// setting), in multiples of the classic 640-wide view; 1 is the
    /// engine's fixed framing.  It takes effect on the next drawn frame.
    pub fn set_field_of_view(&mut self, max: f32) {
        self.camera.set_max_field_of_view(max);
    }

    /// Upload the texture of every sprite the map was loaded with, once.
    ///
    /// The map load decodes the tile atlas, the map objects, the script
    /// objects, the parked cars and the player.  Uploading their GPU
    /// textures here - before the first frame is drawn - keeps the render
    /// loop from calling `load_texture` in the middle of a frame, which is
    /// what made new objects pop in and the frame time spike when they
    /// first came into view.  The render functions keep their lazy upload
    /// path only as a fallback for the sprites that appear at run time
    /// (traffic, car fire, combat); for the sprites loaded with the map the
    /// texture slot is already filled by the time they are drawn.
    pub fn prepare_textures(&mut self, ctx: &egui::Context) {
        // The tile atlas of the map: one texture for every tile graphic.
        // The handle is kept in the cache; the render reads it from there.
        let _ = self.texture_cache.atlas(ctx, &self.tiles);

        // The map objects of the `MOBJ` chunk.
        for object in &mut self.map_objects {
            if object.texture.is_none() {
                object.texture = upload_sprite(ctx, "map_object", &object.sprite);
            }
        }

        // The objects the level script places (pickups, phones, tokens):
        // every frame of an animated pickup, so the animation cycle does
        // not upload a frame mid-game.
        for object in &mut self.script_objects {
            for (sprite, texture) in object.sprites.iter().zip(object.textures.iter_mut()) {
                if texture.is_none() {
                    *texture = upload_sprite(ctx, "script_object", sprite);
                }
            }
        }

        // The parked cars of the level script, their damaged picture and
        // the cargo of a flatbed.
        for car in &mut self.parked_cars {
            if car.texture.is_none() {
                car.texture = upload_sprite(ctx, "parked_car", &car.sprite);
            }
            if car.damage_texture.is_none() {
                if let Some(sprite) = car.damage_sprite.as_ref() {
                    car.damage_texture = upload_sprite(ctx, "parked_car_damage", sprite);
                }
            }
            if let Some(cargo) = car.cargo.as_mut() {
                if cargo.texture.is_none() {
                    cargo.texture = upload_sprite(ctx, "car_cargo", &cargo.sprite);
                }
            }
        }

        // The sprite frames of the player.
        if let Some(player) = self.player.as_mut() {
            player.prepare_textures(ctx);
        }

        // The pedestrian sprite sets: the combinations the level can spawn.
        self.prepare_ped_textures(ctx);
    }

    pub fn render(&mut self, ui: &mut egui::Ui, gmp_map: &GmpMap) {
        let ctx = ui.ctx().clone();
        let screen = ui.available_rect_before_wrap();
        // Remember the area: the mouse steering unprojects the pointer into
        // it (see `MapRenderer::aim_angle`).
        self.screen_rect = screen;
        // The automatic field of view: a wider window reveals more of the
        // city at the classic tile size (`MapCamera::apply_auto_zoom`).  The
        // zoom is not changed by hand.
        self.camera.apply_auto_zoom(screen.width());

        // Fill the void background.
        ui.painter_at(screen).rect_filled(screen, 0.0, VOID_COLOR);

        let atlas = self.texture_cache.atlas(&ctx, &self.tiles);
        // Match `MapRenderer::Draw_4F6A20`: for every block level L the engine
        // draws the blocks of L, then the sprites whose `ComputeZLayer` is L,
        // then the blocks of L+1.  Interleaving the meshes and sprites the
        // same way lets a block above the player (a tunnel roof, a bridge)
        // mask it, while a transparent block (fences, stairs) blends over it.
        for layer in 0..7 {
            let mesh = self.build_mesh_layers(gmp_map, screen, atlas.id(), layer..layer + 1);
            ui.painter_at(screen).add(egui::Shape::mesh(mesh));
            self.render_sprites_at_layer(ui, screen, gmp_map, layer);
        }
        // No glow sprite for the dynamic lights: the engine has none - its
        // lights only shade the faces around them (`pgbh_AddLight`).  A
        // halo quad at the height of the light would hang in the air past
        // the edge of an elevated track and project onto the road below.
    }

    /// Handle camera height input.
    ///
    /// Panning is gone: the camera follows the player, and the arrow keys are
    /// the default movement bindings.  The zoom is the automatic field of
    /// view (`MapCamera::apply_auto_zoom`), which follows the window width;
    /// there is no key to change it by hand.
    pub fn handle_input(&mut self, ui: &egui::Ui) {
        let input = ui.input(|i| i.clone());

        // Camera height with PageUp/PageDown (`Camera::IncreaseElevation_4357F0`
        // and `Camera::DecreaseElevation_435810`).
        if input.key_pressed(egui::Key::PageUp) {
            self.camera.increase_elevation();
        }
        if input.key_pressed(egui::Key::PageDown) {
            self.camera.decrease_elevation();
        }
    }
}

#[cfg(test)]
mod slope_tests;
#[cfg(test)]
mod tests;

/// A renderer without a map, for the tests.
///
/// The style file is empty: the renderer has no tiles and no sprites, which
/// is enough for the tests of the movement and of the radio.
#[cfg(test)]
pub(crate) fn test_map_renderer() -> MapRenderer {
    let sty_file = Arc::new(crate::sty::StyFile {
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
        hud_arrows: arrows::fresh_hud_arrows(),
        script_arrow_slots: HashMap::new(),
        gang_arrows_placed: false,
        arrow_check_info_phones: false,
        player_var_index: usize::MAX,
        pending_phone_rings: Vec::new(),
        skid_marks: SkidMarks::new(),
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
        ambulance: ambulance::AmbulanceService::new(),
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
        script_sounds: sounds::ScriptSounds::new(),
        transport: transport::Transport::default(),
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
        brief_gap_timer: 0,
        brief_face_idx: 8,
        brief_face_variant: 0,
        brief_anim_text: String::new(),
        brief_face_char: 0,
        brief_anim_ticks: 0,
        message_text: String::new(),
        message_timer: 0,
        message_priority: MESSAGE_PRIORITY_NORMAL,
        text_speed: 3,
        voice_cooldown_global: 0,
        voice_cooldown_1: 0,
        voice_cooldown_17: 0,
        voice_cooldown_22: 0,
        elvis_voice_cooldown: 0,
        elvis_voice_timer: 0,
        logic_ticks: 1000,
        traffic_lights: Vec::new(),
        traffic_light_phase: traffic_lights::phase::NORTH_SOUTH_GREEN,
        traffic_light_timer: traffic_lights::PHASE_TIMERS[1],
        script_sound_list: Vec::new(),
        script_sound_events: Vec::new(),
        crash_sounds: Vec::new(),
        splash: false,
        car_input: crate::cars::CarInput::none(),
        trailers: Vec::new(),
        frame_dt: 1.0 / 60.0,
    }
}
