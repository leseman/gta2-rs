//! The cranes of the level scripts (reG2 `Source/Cranes.cpp`).
//!
//! A level script declares its cranes with the `CRANE_TARGET_DEC` (38) and
//! `CRANE2TARGET_DEC` (39) commands; `ScriptThread::ExecOpCode_5061C0` turns
//! every declaration into a crane of the pool (`CranePool::NewCrane_480EC0`)
//! while it reads the script.  The cranes of the levels stand in pairs: the
//! first declaration of a pair carries the first target (`mHomeCranetype` 0,
//! `Crane::SetTarget1` - the crane picks up any car), the second one the
//! second target (`mHomeCranetype` 1, `Crane::SetTarget2` - the crane picks
//! up the cars with a crushed engine) and names its partner in `mHomecrane`
//! (`Crane::SetHomeCrane`).  A `CRANE2TARGET_DEC` creates a crane without a
//! target: the handler of the engine reads neither of its target fields, so
//! the crane stands still - the level scripts place them as the scenery of a
//! construction site.
//!
//! A crane is twelve code objects (`Crane::InitCrane_4803B0`): the rotor
//! (`objects::crane_rotor_135`), four cable segments (`crane_cables_134`) at
//! the distances 0.5, 1.5, 2.5 and 3.5 tiles along the arm, the arm itself
//! (`crane_arm_252`) and its three further sections (260, 261, 262), the
//! trolley (`263`) that rides along the arm at the hook radius, the
//! counterweight (`crane_counterweight_140`) behind the rotor and the hook
//! (`crane_hook_136`) that hangs below it - plus the invisible base trigger
//! (`crane_base_137`, eight by eight tiles, param = the index of the crane):
//! a car that touches it is offered to the crane
//! (`Car::OnObjectTouched`, reG2 `Source/Car.cpp:3966`).
//!
//! The crane works in the polar frame of its rotor (`Crane::Service_480310`
//! every logic tick): it turns the arm (`mCraneAngle`), rides the trolley
//! (`mHookRadius`, 0.5 to 4 tiles) and lowers the hook (`mHookDepth`) with
//! smooth-approach speeds (`MoveTowardsTargets_47FBA0`) until the hook
//! reaches its target, then it hooks the car (`HookPickupCar_47EF80`), swings
//! to the drop target, lowers the hook and releases the car
//! (`ReleaseHookedCar_47FD10`), and returns home.  A crane with a power-up
//! (`DO_CRANE_POWERUP`, 439) arms its trigger when it releases a car; a car
//! that touches the trigger turns the nearby generator into a power-up
//! generator whose type comes from the place of the car model in the car list
//! of the script (`ScriptManager::SetGeneratorTypeForCar_511A70`).
//!
//! The conveyor belts of the levels (`CONVEYOR_DECSET`, 26/27) stand beside
//! the crane targets: a car the crane drops on a belt is carried away
//! (`CarPhysics::ApplyConveyorPush_559D60`: a step of 1/64 tile per tick per
//! axis and the damaged picture of the car for fifteen ticks).
//!
//! # Rebuild simplifications
//!
//! * The transporter flow of the engine (`TargetTransporter`,
//!   `HookTransporterCargo`, `DropHookedCarOnTransporter` - the cranes take
//!   the cargo off the flatbed trucks and drop cars onto them) is not
//!   implemented: no crane of the level scripts targets a truck transport,
//!   and the job 1 of the hook stays unreachable.
//! * The `nespray` HUD brief of a car the crane cannot lift is not shown
//!   (the rebuild has no HUD brief system, like the shops); the car keeps
//!   its tag, so the crane does not offer it again.
//! * The engine's RNG sprite list that keeps the tags of the dropped and the
//!   nespray cars (`mStrct4`) is a countdown of ninety ticks here.
//! * The drop-position probe checks the cars only (the engine also checks
//!   the movement region of the probe sprite).
//! * The crane sound (`SoundObjectTypeEnum::Crane_15C_8`) is not played.
//! * The `ENABLE_CRANE` (248) and `DISABLE_CRANE` (249) commands throw only
//!   in the level start block, which the rebuild reads: the cranes the
//!   scripts disable there (the one at (197.5, 245.5) of `ste`) stay out of
//!   the free play.  A switch inside a mission thread waits for the mission
//!   logic of the rebuild.
//! * The power-up models: the engine's table (`kDecidePowerupGenTypes`, the
//!   same in the CD and the freeware executable) names the models 65..73 and
//!   94..103, which have no object definition in the game data - spawning
//!   them would run off the end of the definition table.  The rebuild maps
//!   the nineteen places of the car list onto the freeware pickups instead:
//!   the first nine places give the weapon pickups 200..208 with three
//!   spawns, the last ten give the power-ups 230..239 with one spawn
//!   (`set_generator_car_type`).
//! * The base trigger of the engine is an eight by eight tile box; the
//!   rebuild scans the cars around the crane and lets the reach of the hook
//!   (`hook_polar`) decide.

use crate::map::GmpMap;
use crate::scr::{ScrConveyor, ScrCrane, ScrCranePowerup, ScrGenerator};

use super::mesh::{draw_flat_sprite, sprite_layer};
use super::traffic::ParkedCarSprite;
use super::MapRenderer;

/// The models of the crane parts (`objects::` in `enums.hpp`).
const CRANE_CABLES_MODEL: u16 = 134;
const CRANE_ROTOR_MODEL: u16 = 135;
const CRANE_HOOK_MODEL: u16 = 136;
const CRANE_COUNTERWEIGHT_MODEL: u16 = 140;
const CRANE_ARM_MODEL: u16 = 252;
const CRANE_PART_260_MODEL: u16 = 260;
const CRANE_PART_261_MODEL: u16 = 261;
const CRANE_PART_262_MODEL: u16 = 262;
const CRANE_TROLLEY_MODEL: u16 = 263;

/// The models the power-up mapping of the crane gives out.
///
/// The engine's table names the models 65..73 and 94..103, which have no
/// definition in the game data; the rebuild maps the places of the car list
/// onto the freeware pickups: the weapons 200..208 and the power-ups
/// 230..239 (see the module documentation).
const POWERUP_WEAPON_FIRST_MODEL: u16 = 200;
const POWERUP_POWERUP_FIRST_MODEL: u16 = 230;
/// The number of places of the car list that give the weapons (three spawns
/// each); the engine rolls its table with the same split (`< 0x5B`).
const POWERUP_WEAPON_PLACES: usize = 9;
/// The spawns of the weapons and of the power-ups
/// (`ScriptManager::SetGeneratorTypeForCar_511A70`).
const POWERUP_WEAPON_SPAWNS: i32 = 3;
const POWERUP_POWERUP_SPAWNS: i32 = 1;

/// The hook radius of the crane at home (`Crane::kHomeHookRadius`).
const HOME_HOOK_RADIUS: f32 = 2.0;
/// The reach of the hook (`Crane::ComputeHookPolar_448900`: the hook rides
/// between the half tile and the four tiles of the arm).
const MIN_HOOK_RADIUS: f32 = 0.5;
const MAX_HOOK_RADIUS: f32 = 4.0;

/// The smooth-approach speeds of the crane (`Cranes.cpp:44`).
///
/// The arm turns with half a degree per tick squared up to two degrees per
/// tick; the hook (and the car on it) turns with one degree per tick squared
/// up to four; the trolley and the hook depth ride with a sixty-fourth of a
/// tile per tick squared up to a quarter of a tile.
const CRANE_ANGLE_ACCEL: f32 = 0.5;
const CRANE_ANGLE_MAX_SPEED: f32 = 2.0;
const HOOK_AXIAL_ACCEL: f32 = 1.0;
const HOOK_AXIAL_MAX_SPEED: f32 = 4.0;
const HOOK_RADIUS_ACCEL: f32 = 1.0 / 64.0;
const HOOK_RADIUS_MAX_SPEED: f32 = 4.0 / 64.0;
const HOOK_DEPTH_ACCEL: f32 = 1.0 / 64.0;
const HOOK_DEPTH_MAX_SPEED: f32 = 4.0 / 64.0;

/// The hook depth of a drop in place (`Crane::DropInPlaceOrReturnHome`:
/// `mDropHookDepth = kFpTwo`).
const DROP_IN_PLACE_DEPTH: f32 = 2.0;
/// The angle step of the drop retry (`kDropRetryAngleStep`: twenty degrees).
const DROP_RETRY_ANGLE_STEP: f32 = 20.0;
/// The ticks the crane waits before it drops its car in place after a target
/// went invalid (`mReturnDelay = 60`).
const RETURN_DELAY: u8 = 60;
/// The ticks a car keeps its tag of a crane (`mStrct4`, the RNG sprite list
/// of the engine - a countdown here, see the module documentation).
const TAG_TICKS: u32 = 90;
/// The push of a conveyor belt per tick: a sixty-fourth of a tile
/// (`kFP16One64th` of `CarPhysics::ApplyConveyorPush_559D60`).
const CONVEYOR_PUSH: f32 = 1.0 / 64.0;
/// The epsilon of the float comparisons of the state machine (the engine
/// compares its Fix16 values exactly).
const EPS: f32 = 1e-3;
/// The tolerance of the angle comparisons, in degrees.
const ANGLE_EPS: f32 = 0.05;

/// A crane of the level script (`Crane`, reG2 `Source/Cranes.hpp:12`).
pub(super) struct Crane {
    /// The base pointer index of the declaration that created it
    /// (`CRANE_TARGET_DEC` / `CRANE_BASIC_DEC`): the runtime crane
    /// commands (`ENABLE_CRANE` / `DISABLE_CRANE` / `GET_CAR_FROM_CRANE`)
    /// name the crane by it.
    pub(super) decl_index: usize,
    /// The position of the rotor in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The ground height under the rotor (`mGroundZ`): the hook and the car
    /// on it hang below this plane.
    pub(super) ground_z: f32,
    /// The mode of the crane (`mCraneMode`): 0 stands still, 1 picks up any
    /// car to the first target, 2 picks up any car and alternates the load
    /// phases, 3 picks up the cars with a crushed engine to the second
    /// target.
    pub(super) mode: u8,
    /// The load phase of the crane (`mLoadPhase`): 1 or 2.
    pub(super) load_phase: u8,
    /// The rotation the crane points at when it stands at home, in degrees
    /// (`mHomeAngle`).
    pub(super) home_angle: f32,
    /// The crane this crane hands its cargo over to (`mHomeCrane`): the two
    /// cranes of a pair do not swing while the other one is away from home.
    pub(super) home_crane: Option<usize>,
    /// The first target (`mTarget1*`).
    pub(super) target1: Option<CraneTarget>,
    /// The second target (`mTarget2*`).
    pub(super) target2: Option<CraneTarget>,
    /// The power-up of the crane: the index into `crane_powerups`.
    pub(super) powerup: Option<usize>,
    /// The angle of the arm in degrees (`mCraneAngle`).
    pub(super) crane_angle: f32,
    /// The speed of the arm in degrees per tick (`mCraneAngleSpeed`).
    pub(super) crane_angle_speed: f32,
    /// The angle the arm turns to (`mCraneAngleTarget`).
    pub(super) crane_angle_target: f32,
    /// The distance of the trolley from the rotor in tiles (`mHookRadius`).
    pub(super) hook_radius: f32,
    /// The speed of the trolley (`mHookRadiusSpeed`).
    pub(super) hook_radius_speed: f32,
    /// The radius the trolley rides to (`mHookRadiusTarget`).
    pub(super) hook_radius_target: f32,
    /// How far the hook hangs below the ground plane in tiles (`mHookDepth`).
    pub(super) hook_depth: f32,
    /// The speed of the hook depth (`mHookDepthSpeed`).
    pub(super) hook_depth_speed: f32,
    /// The depth the hook lowers to (`mHookDepthTarget`).
    pub(super) hook_depth_target: f32,
    /// The rotation of the hook - and of the car on it - in degrees
    /// (`mHookAxialAngle`).
    pub(super) hook_axial: f32,
    /// The speed of the hook rotation (`mHookAxialAngleSpeed`).
    pub(super) hook_axial_speed: f32,
    /// The rotation the hook turns to (`mHookAngleTarget`).
    pub(super) hook_axial_target: f32,
    /// The job of the hook (`mHookJob`): 0 idle, 1 drop on a transporter (the
    /// rebuild does not implement it), 2, 3 or 4 drop the car at the drop
    /// target.
    pub(super) hook_job: u8,
    /// Whether the crane works on its target (`mIsBusy`).
    pub(super) is_busy: bool,
    /// The ticks the crane waits before it drops its car in place after a
    /// target went invalid (`mReturnDelay`).
    pub(super) return_delay: u8,
    /// Whether the crane is disabled (`mDisabled`; the commands 248/249 are
    /// not wired, see the module documentation).
    pub(super) disabled: bool,
    /// The drop target of the hook (`mDropRadius`, `mDropAngle`, `mDropRot`,
    /// `mDropOffset`, `mDropHookDepth`).
    pub(super) drop: CraneTarget,
    /// The car the crane carries (`mpSpriteOnHook`).
    pub(super) hooked: Option<usize>,
    /// The place of the car on the hook relative to the hook
    /// (`mHookedSpriteOffset`).
    pub(super) hooked_offset: (f32, f32),
    /// The place the car takes while the hook is up
    /// (`mHookedSpriteOffsetTarget`).
    pub(super) hooked_offset_target: (f32, f32),
    /// The car the crane moves to pick up (`mPickupCar`).
    pub(super) pickup: Option<CranePickup>,
    /// The cars the crane has dropped or refused recently (`mStrct4`): the
    /// (car, tick) pairs whose countdown has not run out.
    pub(super) tagged: Vec<(usize, u32)>,
    /// The parts of the crane, in draw order.
    pub(super) parts: Vec<CranePart>,
}

impl Crane {
    /// Whether the crane stands at its home angle (`Crane::IsAtHomeAngle`).
    fn is_at_home_angle(&self) -> bool {
        crate::cars::physics::angle_delta(self.crane_angle, self.home_angle).abs() < ANGLE_EPS
    }
}

/// A drop target of a crane in the polar frame of its rotor
/// (`Crane::SetTarget1_480900` / `SetTarget2_480B60`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CraneTarget {
    /// The distance of the hook from the rotor in tiles (`m...Radius`).
    pub(super) radius: f32,
    /// The angle of the arm at the target in degrees (`m...Angle`).
    pub(super) angle: f32,
    /// The rotation the car keeps at the target in degrees (`m...Rot`).
    pub(super) rot: f32,
    /// The correction between the hook and the target (`m...Offset`): the
    /// target place minus the hook place at the radius and the angle.
    pub(super) offset: (f32, f32),
    /// How far below the ground plane the hook reaches in tiles
    /// (`m...HookDepth`): the ground of the crane minus the ground of the
    /// target.
    pub(super) depth: f32,
}

/// The car a crane moves to pick up (`Crane::SetPickupCarTarget_47F2F0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CranePickup {
    /// The car the crane targets.
    pub(super) car: usize,
    /// The distance of the hook from the rotor at the car in tiles.
    pub(super) radius: f32,
    /// The angle of the arm at the car in degrees.
    pub(super) angle: f32,
    /// The rotation the car keeps on the hook in degrees.
    pub(super) rot: f32,
    /// How far below the ground plane the hook reaches at the car in tiles.
    pub(super) depth: f32,
    /// The place and the rotation of the car when the crane targeted it
    /// (`mPickupCarX/Y/Z/Rot`): the target stays valid while the car stands
    /// still there without a driver and with its doors closed
    /// (`IsPickupCarTargetValid_47F3D0`).
    pub(super) snapshot: (f32, f32, f32, f32),
}

/// The place of a part of the crane along its arm.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum PartDist {
    /// The part stands at the rotor and does not turn with the arm (the
    /// rotor).
    Rotor,
    /// The part stands behind the rotor by this distance (the counterweight
    /// at -0.5).
    Behind(f32),
    /// The part stands at this fixed distance along the arm (the cable
    /// segments, the arm and its sections).
    Along(f32),
    /// The part rides at the hook radius (the trolley).
    Trolley,
    /// The part hangs at the hook radius below the ground plane (the hook).
    Hook,
}

/// A part of a crane: its graphic and its uploaded texture.  The place of a
/// part follows from the state of the crane (the arm angle, the hook radius
/// and depth), so the parts keep no place of their own.
pub(super) struct CranePart {
    /// The place of the part along the arm.
    pub(super) dist: PartDist,
    /// The graphic of the part.
    pub(super) sprite: crate::sty::StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
}

/// A conveyor belt of the level (`SCR_CONVEYOR`, the touch point of the model
/// `objects::conveyor_139`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Conveyor {
    /// The centre of the belt in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The height of the belt in tiles.
    pub(super) z: f32,
    /// The size of the belt in tiles.
    pub(super) size_x: f32,
    pub(super) size_y: f32,
    /// The direction of the belt: one step per axis, -1, 0 or 1
    /// (`Object::SetConveyorSpeed_529030`).
    pub(super) speed_x: i8,
    pub(super) speed_y: i8,
}

/// The power-up of a crane (`SCR_DECLARE_CRANE_POWERUP`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CranePowerupDef {
    /// The crane the power-up belongs to.
    pub(super) crane: usize,
    /// The generator the trigger arms.
    pub(super) generator: usize,
    /// The place of the trigger in tiles (the half tile of the engine is
    /// already added).
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
}

/// A generator of the crane power-ups (`Generator`, reG2
/// `Source/Generators.hpp:19`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CraneGenerator {
    /// The place the generator spawns at in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The rotation of the spawned pickup in degrees.
    pub(super) rotation: f32,
    /// The model of the spawned pickup (`mGenType`): the model of the
    /// declaration until a car turns the generator on, then the model of the
    /// power-up mapping.
    pub(super) obj_id: u16,
    /// The delay range of the spawns in ticks (`mMinDelay`, `mMaxDelay`).
    pub(super) min_delay: u16,
    pub(super) max_delay: u16,
    /// The ticks until the next spawn check (`mCycle` counts down).
    pub(super) cycle: u32,
    /// The spawns the generator has left (`mSpawnsLeft`).
    pub(super) spawns_left: i32,
    /// Whether the generator works (`mSpawnsLeft > 0` in the engine).
    pub(super) active: bool,
}

/// An armed crane power-up trigger: a car that touches it turns the generator
/// on (`car_thread_trigger_action::set_generator_car_type_3`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CraneTrigger {
    /// The place of the trigger in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) z: f32,
    /// The generator the trigger arms.
    pub(super) generator: usize,
}

impl MapRenderer {
    /// Place the cranes, the conveyors, the generators and the power-ups of
    /// the level script.
    ///
    /// `ScriptThread::ExecOpCode_5061C0` creates the cranes while it reads
    /// the base pointers, in the order of them; the power-ups name their
    /// crane and their generator by the index of their declarations, which
    /// resolves here to the places of the pools.
    #[allow(clippy::too_many_arguments)]
    pub fn set_cranes(
        &mut self,
        cranes: &[ScrCrane],
        car_list: Option<[u8; 19]>,
        powerups: &[ScrCranePowerup],
        generators: &[ScrGenerator],
        conveyors: &[ScrConveyor],
        switches: &[(usize, bool)],
        gmp_map: &GmpMap,
    ) {
        self.cranes.clear();
        self.conveyors.clear();
        self.crane_powerups.clear();
        self.crane_generators.clear();
        self.crane_triggers.clear();
        self.car_list = car_list;

        // The generators: dormant until a car turns them on.
        let mut gen_by_bp: Vec<(usize, usize)> = Vec::new();
        for declaration in generators {
            gen_by_bp.push((declaration.index, self.crane_generators.len()));
            let z = if declaration.z == 255.0 {
                gmp_map
                    .ground_z(declaration.x, declaration.y)
                    .unwrap_or(declaration.z)
            } else {
                declaration.z
            };
            self.crane_generators.push(CraneGenerator {
                x: declaration.x,
                y: declaration.y,
                z,
                rotation: declaration.rotation_deg,
                obj_id: declaration.obj_id,
                min_delay: declaration.min_delay,
                max_delay: declaration.max_delay,
                cycle: 0,
                spawns_left: 0,
                active: false,
            });
        }

        // The cranes, in the order of their declarations.
        let mut crane_by_bp: Vec<(usize, usize)> = Vec::new();
        for declaration in cranes {
            let Some(ground_z) = gmp_map.ground_z(declaration.x, declaration.y) else {
                continue;
            };
            crane_by_bp.push((declaration.index, self.cranes.len()));
            // The mode and the load phase follow from the targets the way
            // the engine sets them: `SetTarget1` gives the mode 1 (or 2 when
            // the second target stands already), `SetTarget2` gives the mode
            // 2 (after the first target) or 3 with the load phase 2.
            let mut mode = 0u8;
            let mut load_phase = 1u8;
            if let Some(target) = &declaration.target {
                if target.second {
                    mode = 3;
                    load_phase = 2;
                } else {
                    mode = 1;
                }
            }
            if declaration.second.is_some() {
                if mode == 1 {
                    mode = 2;
                } else if mode != 3 {
                    mode = 3;
                    load_phase = 2;
                }
            }
            let target1 = declaration
                .target
                .as_ref()
                .filter(|target| !target.second)
                .map(|target| crane_target_of(declaration, target, ground_z, gmp_map));
            let target2 = declaration
                .target
                .as_ref()
                .filter(|target| target.second)
                .map(|target| crane_target_of(declaration, target, ground_z, gmp_map))
                .or_else(|| {
                    declaration
                        .second
                        .as_ref()
                        .map(|second| crane_target_of(declaration, second, ground_z, gmp_map))
                });
            let home_crane = declaration
                .home_crane
                .and_then(|bp| crane_by_bp.iter().find(|(b, _)| *b == bp).map(|(_, p)| *p));
            self.cranes.push(Crane {
                decl_index: declaration.index,
                x: declaration.x,
                y: declaration.y,
                ground_z,
                mode,
                load_phase,
                home_angle: declaration.home_rotation_deg,
                home_crane,
                target1,
                target2,
                powerup: None,
                crane_angle: declaration.home_rotation_deg,
                crane_angle_speed: 0.0,
                crane_angle_target: declaration.home_rotation_deg,
                hook_radius: HOME_HOOK_RADIUS,
                hook_radius_speed: 0.0,
                hook_radius_target: HOME_HOOK_RADIUS,
                hook_depth: 0.0,
                hook_depth_speed: 0.0,
                hook_depth_target: 0.0,
                hook_axial: 0.0,
                hook_axial_speed: 0.0,
                hook_axial_target: 0.0,
                hook_job: 0,
                is_busy: false,
                return_delay: RETURN_DELAY,
                disabled: false,
                drop: CraneTarget {
                    radius: 0.0,
                    angle: 0.0,
                    rot: 0.0,
                    offset: (0.0, 0.0),
                    depth: 0.0,
                },
                hooked: None,
                hooked_offset: (0.0, 0.0),
                hooked_offset_target: (0.0, 0.0),
                pickup: None,
                tagged: Vec::new(),
                parts: crane_parts(&self.sty_file, &self.pal_data),
            });
        }

        // The switches of the level start block (`ENABLE_CRANE` /
        // `DISABLE_CRANE`, `ScriptThread::SCRCMD_ENABLE_DISABLE_CRANE_`):
        // the last switch of a crane wins, like the thread of the engine
        // throwing them in the order of the chain.
        for &(bp, enabled) in switches {
            if let Some((_, crane)) = crane_by_bp.iter().find(|(b, _)| *b == bp) {
                self.cranes[*crane].disabled = !enabled;
            }
        }

        // The power-ups: the crane and the generator by their declaration.
        for powerup in powerups {
            let Some((_, crane)) = crane_by_bp.iter().find(|(bp, _)| *bp == powerup.crane) else {
                continue;
            };
            let Some((_, generator)) = gen_by_bp.iter().find(|(bp, _)| *bp == powerup.generator)
            else {
                continue;
            };
            self.cranes[*crane].powerup = Some(self.crane_powerups.len());
            self.crane_powerups.push(CranePowerupDef {
                crane: *crane,
                generator: *generator,
                // The engine adds the half tile when it arms the trigger
                // (`ScriptManager::AddCranePowerupTrigger_511B10`).
                x: powerup.x + 0.5,
                y: powerup.y + 0.5,
                z: powerup.z,
            });
        }

        // The conveyor belts: a height of 255.0 snaps to the ground
        // (`ScriptThread::SCRCMD_CONVEYOR_DECSET1_2_5043A0`).
        for conveyor in conveyors {
            let z = if conveyor.z == 255.0 {
                match gmp_map.ground_z(conveyor.x, conveyor.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                conveyor.z
            };
            self.conveyors.push(Conveyor {
                x: conveyor.x,
                y: conveyor.y,
                z,
                size_x: conveyor.size_x,
                size_y: conveyor.size_y,
                speed_x: conveyor.speed_x,
                speed_y: conveyor.speed_y,
            });
        }
    }

    /// Service the cranes, the conveyors, the power-up triggers and the
    /// generators on the logic tick (`Game::UpdateGame_4B9410` services the
    /// crane pool, the generator pool and the cars in that order).
    pub(super) fn service_cranes(&mut self) {
        self.crane_tick = self.crane_tick.wrapping_add(1);
        for index in 0..self.cranes.len() {
            self.service_crane(index);
        }
        // The cars around the bases are offered to their cranes; the engine
        // fires the offers on the touch of the base trigger while it services
        // the cars.
        self.service_crane_touches();
        self.service_conveyors();
        self.service_crane_triggers();
        self.service_crane_generators();
    }

    /// One crane on the logic tick (`Crane::Service_480310`).
    fn service_crane(&mut self, index: usize) {
        // The tags of the dropped and the refused cars count down.
        let tick = self.crane_tick;
        self.cranes[index]
            .tagged
            .retain(|(_, expiry)| *expiry > tick);
        self.update_crane_targets(index);
        // The crane of a pair waits while its partner swings and it is away
        // from home (`Crane::Service`: the tick runs when there is no home
        // crane, or this crane stands at home, or the home crane does).
        let gated = {
            let crane = &self.cranes[index];
            crane.disabled
                || match crane.home_crane {
                    Some(home) => {
                        !crane.is_at_home_angle()
                            && !self.cranes.get(home).is_some_and(Crane::is_at_home_angle)
                    }
                    None => false,
                }
        };
        if !gated {
            self.update_crane_tick(index);
        }
        // The car on the hook is placed even while the crane waits for its
        // partner (`Crane::Service`: `UpdateOnCraneHook` runs outside the
        // gate) - otherwise the car would hang frozen where the hook left
        // it while the partner swings.
        self.update_hooked_car(index);
    }

    /// The targets of the crane (`Crane::UpdateCraneTargets_47F4C0`).
    fn update_crane_targets(&mut self, index: usize) {
        // The pickup target is valid while the car stands still at its place.
        let pickup_invalid = self.cranes[index]
            .pickup
            .is_some_and(|pickup| !self.pickup_target_valid(&pickup));
        if pickup_invalid {
            self.cranes[index].pickup = None;
            self.cranes[index].return_delay = RETURN_DELAY;
        }
        // The drop position must be clear for the drop jobs; a blocked drop
        // retries at another radius and angle (job 4 keeps its place).
        if matches!(self.cranes[index].hook_job, 2..=4) {
            if self.is_drop_position_clear(index) {
                self.cranes[index].is_busy = true;
            } else {
                self.cranes[index].is_busy = false;
                if self.cranes[index].hook_job != 4 {
                    self.try_next_drop_position(index);
                }
            }
        }
        // The targets of the hook, in the order of the engine: the drop jobs,
        // then the pickup of a car, then the way home.
        let has_pickup_target = self.cranes[index].pickup.is_some() && self.cranes[index].mode >= 1;
        if matches!(self.cranes[index].hook_job, 2..=4) {
            let drop = self.cranes[index].drop;
            self.cranes[index].hook_radius_target = drop.radius;
            self.cranes[index].crane_angle_target = drop.angle;
            self.cranes[index].hook_axial_target = drop.rot;
            self.cranes[index].hooked_offset_target = drop.offset;
            self.cranes[index].hook_depth_target = drop.depth;
        } else if has_pickup_target {
            if let Some(pickup) = self.cranes[index].pickup {
                self.cranes[index].hook_radius_target = pickup.radius;
                self.cranes[index].crane_angle_target = pickup.angle;
                self.cranes[index].hook_axial_target = pickup.rot;
                self.cranes[index].hook_depth_target = pickup.depth;
            }
            self.cranes[index].is_busy = true;
        } else {
            self.cranes[index].is_busy = false;
            if self.cranes[index].return_delay == 0 {
                self.drop_in_place_or_return_home(index);
            } else {
                self.cranes[index].return_delay -= 1;
            }
        }
    }

    /// The validity of a pickup target (`Crane::IsPickupCarTargetValid`).
    fn pickup_target_valid(&self, pickup: &CranePickup) -> bool {
        let Some(car) = self.parked_cars.get(pickup.car) else {
            return false;
        };
        let crushed = car.engine_status == crate::cars::engine::EngineStatus::Crushed;
        if (car.damage.is_destroyed() || car.is_wreck) && !crushed {
            return false;
        }
        // A car another crane carries is gone from the grid of the engine:
        // it is not a target any more.
        if car.on_crane_hook.is_some() {
            return false;
        }
        // The car stands still at the place and the rotation of the snapshot.
        let still = (car.x - pickup.snapshot.0).abs() < EPS
            && (car.y - pickup.snapshot.1).abs() < EPS
            && (car.z - pickup.snapshot.2).abs() < EPS
            && crate::cars::physics::angle_delta(car.rotation, pickup.snapshot.3).abs() < ANGLE_EPS;
        still && !self.car_has_driver(pickup.car, car) && self.car_doors_closed(car)
    }

    /// The tick of the crane: it moves towards its targets and acts when the
    /// hook reaches them (`Crane::UpdateCraneTick_47FD50`).
    fn update_crane_tick(&mut self, index: usize) {
        let moved = self.move_towards_targets(index);
        // The car on the hook follows the move right away, like the engine's
        // `Crane::UpdateCraneSprites`: the car hangs at the place of the hook
        // when the hook acts, so a drop lands exactly at the target.
        self.update_hooked_car(index);
        if !moved {
            return;
        }
        let pickup = self.cranes[index].pickup;
        let mode = self.cranes[index].mode;
        if pickup.is_some() && mode >= 1 {
            self.hook_pickup_car(index);
        } else {
            self.release_hooked_car(index);
        }
    }

    /// Move the arm, the trolley, the hook and the hook depth towards their
    /// targets (`Crane::MoveTowardsTargets_47FBA0`); the return value is the
    /// `bMoved` of the engine: the hook reached its depth at the target.
    fn move_towards_targets(&mut self, index: usize) -> bool {
        // One mutable borrow of the crane: its fields split cleanly then.
        let Some(crane) = self.cranes.get_mut(index) else {
            return false;
        };
        if crane.hook_depth.abs() < EPS {
            smooth_approach(
                crane.hook_radius_target,
                &mut crane.hook_radius_speed,
                &mut crane.hook_radius,
                HOOK_RADIUS_ACCEL,
                HOOK_RADIUS_MAX_SPEED,
            );
            smooth_approach_angle(
                crane.crane_angle_target,
                &mut crane.crane_angle_speed,
                &mut crane.crane_angle,
                CRANE_ANGLE_ACCEL,
                CRANE_ANGLE_MAX_SPEED,
            );
            smooth_approach_angle(
                crane.hook_axial_target,
                &mut crane.hook_axial_speed,
                &mut crane.hook_axial,
                HOOK_AXIAL_ACCEL,
                HOOK_AXIAL_MAX_SPEED,
            );
            if crane.hooked.is_some() {
                crane.hooked_offset = crane.hooked_offset_target;
            }
        }
        let at_targets = (crane.hook_radius - crane.hook_radius_target).abs() < EPS
            && crate::cars::physics::angle_delta(crane.crane_angle, crane.crane_angle_target).abs()
                < ANGLE_EPS
            && crate::cars::physics::angle_delta(crane.hook_axial, crane.hook_axial_target).abs()
                < ANGLE_EPS;
        let lower_hook = at_targets && crane.is_busy;
        let depth_target = if lower_hook {
            crane.hook_depth_target
        } else {
            0.0
        };
        smooth_approach(
            depth_target,
            &mut crane.hook_depth_speed,
            &mut crane.hook_depth,
            HOOK_DEPTH_ACCEL,
            HOOK_DEPTH_MAX_SPEED,
        );
        lower_hook && (crane.hook_depth - depth_target).abs() < EPS
    }

    /// Hook the car the crane moved to (`Crane::HookPickupCar_47EF80`).
    fn hook_pickup_car(&mut self, index: usize) {
        let Some(pickup) = self.cranes[index].pickup.take() else {
            return;
        };
        let car_index = pickup.car;
        let Some(car) = self.parked_cars.get(car_index) else {
            return;
        };
        // One car on the hook at a time, owned by one crane: the cranes of
        // a pair stand close enough that their bases overlap, and a car
        // that flickers in and out of the pickup validity could otherwise
        // be hooked twice - the second hook overwrites the first and the
        // first car stays in the air with nobody placing it.  The engine
        // unlinks the car from the grid at the first hook, so the second
        // crane's touch never fires for it.
        if self.cranes[index].hooked.is_some() || car.on_crane_hook.is_some() {
            self.cranes[index].return_delay = RETURN_DELAY;
            return;
        }
        // The car leaves the world for the hook: the engine unlinks it from
        // the active list, deactivates it and frees its physics
        // (`HookPickupCar`: `UnlinkFromActiveList`, `SetDeactivatedStatus`,
        // `DeAllocateCarPhysicsWithTrailer`).  The rebuild keeps the car and
        // flags it: the car services skip it while `on_crane_hook` stands.
        let hook = self.hook_pos(index);
        let (cx, cy) = (self.parked_cars[car_index].x, self.parked_cars[car_index].y);
        self.parked_cars[car_index].on_crane_hook = Some(index);
        if let Some(physics) = self.parked_cars[car_index].physics.as_mut() {
            physics.linvel = (0.0, 0.0);
            physics.ang_vel = 0.0;
        }
        self.cranes[index].hooked = Some(car_index);
        self.cranes[index].hooked_offset = (cx - hook.0, cy - hook.1);
        // The drop target: the crushed cars of the mode 2 and 3 cranes go to
        // the second target, the other cars to the first one.
        let crushed =
            self.parked_cars[car_index].engine_status == crate::cars::engine::EngineStatus::Crushed;
        let mode = self.cranes[index].mode;
        if (mode == 2 || mode == 3) && crushed {
            if let Some(target) = self.cranes[index].target2 {
                self.cranes[index].drop = target;
            }
        } else if mode != 1 && mode != 2 {
            // The transporter drop of the engine; unreachable in the rebuild
            // (a mode 0 crane never targets a car).
            self.cranes[index].hook_job = 1;
            return;
        } else if let Some(target) = self.cranes[index].target1 {
            self.cranes[index].drop = target;
        }
        self.cranes[index].hook_job = 4;
    }

    /// Release the car on the hook (`Crane::ReleaseHookedCar_47FD10`).
    fn release_hooked_car(&mut self, index: usize) {
        if let Some(powerup) = self.cranes[index].powerup {
            self.arm_crane_powerup(powerup);
        }
        // The drop jobs release the car; job 0 carries nothing and job 1 is
        // the transporter drop of the engine (the module documentation).
        if matches!(self.cranes[index].hook_job, 2..=4) {
            self.drop_hooked_car(index);
        }
    }

    /// Drop the car at the place of the hook
    /// (`Crane::DropHookedCar_47E920`).
    fn drop_hooked_car(&mut self, index: usize) {
        let Some(car_index) = self.cranes[index].hooked.take() else {
            return;
        };
        let job = self.cranes[index].hook_job;
        // The car goes back into the world: the engine re-binds its physics
        // (`SetupCarPhysicsAndSpriteBindingWithTrailer`) and resets its
        // despawn status.  Only this crane's claim is cleared: a drop must
        // never unflag a car another crane carries.
        if let Some(car) = self.parked_cars.get_mut(car_index) {
            if car.on_crane_hook == Some(index) {
                car.on_crane_hook = None;
            }
            if let Some(physics) = car.physics.as_mut() {
                physics.linvel = (0.0, 0.0);
                physics.ang_vel = 0.0;
            }
        }
        // The dropped car keeps its tag, so the crane does not offer it again
        // right away; the mode 2 cranes alternate their load phases instead.
        if job != 3 {
            if self.cranes[index].mode == 2 {
                if self.cranes[index].load_phase == 1 {
                    self.cranes[index].load_phase = 2;
                } else {
                    self.cranes[index].load_phase = 1;
                    self.tag_car(index, car_index);
                }
            } else {
                self.tag_car(index, car_index);
            }
        }
        self.cranes[index].hook_job = 0;
        self.drop_in_place_or_return_home(index);
    }

    /// Drop the car in place or return the hook home
    /// (`Crane::DropInPlaceOrReturnHome_47F170`).
    fn drop_in_place_or_return_home(&mut self, index: usize) {
        let has_car = self.cranes[index].hook_job != 0;
        if has_car {
            self.cranes[index].hook_job = 3;
            let (radius, angle, axial) = (
                self.cranes[index].hook_radius,
                self.cranes[index].crane_angle,
                self.cranes[index].hook_axial,
            );
            self.cranes[index].drop.radius = radius;
            self.cranes[index].drop.angle = angle;
            self.cranes[index].drop.rot = axial;
            self.cranes[index].drop.depth = DROP_IN_PLACE_DEPTH;
            self.cranes[index].hook_radius_target = radius;
            self.cranes[index].crane_angle_target = angle;
            self.cranes[index].hook_axial_target = axial;
            self.cranes[index].hook_depth_target = DROP_IN_PLACE_DEPTH;
        } else {
            self.cranes[index].hook_radius_target = HOME_HOOK_RADIUS;
            self.cranes[index].crane_angle_target = self.cranes[index].home_angle;
            self.cranes[index].hook_axial_target = 0.0;
            self.cranes[index].hook_depth_target = 0.0;
        }
        self.cranes[index].is_busy = false;
    }

    /// The next drop position of a blocked drop
    /// (`Crane::TryNextDropPosition_47FB40`).
    fn try_next_drop_position(&mut self, index: usize) {
        if (self.cranes[index].drop.radius - 2.0).abs() < EPS {
            self.cranes[index].drop.radius = 3.0;
        } else {
            self.cranes[index].drop.radius = 2.0;
            self.cranes[index].drop.angle += DROP_RETRY_ANGLE_STEP;
        }
    }

    /// Whether the drop position is clear (`Crane::IsDropPositionClear`).
    fn is_drop_position_clear(&self, index: usize) -> bool {
        let drop = self.cranes[index].drop;
        let (sin, cos) = drop.angle.to_radians().sin_cos();
        let px = self.cranes[index].x + drop.radius * sin + drop.offset.0;
        let py = self.cranes[index].y + drop.radius * cos + drop.offset.1;
        // The probe has the dimensions of the hooked car; the rebuild checks
        // the cars only (the module documentation).  The hooked car does not
        // block its own drop.
        let (half_w, half_h) = self.cranes[index]
            .hooked
            .and_then(|car| self.parked_cars.get(car))
            .map(|car| (car.half_w, car.half_h))
            .unwrap_or((0.4, 0.4));
        let hooked = self.cranes[index].hooked;
        !self.parked_cars.iter().enumerate().any(|(car_index, car)| {
            Some(car_index) != hooked
                && (car.x - px).abs() < half_w + car.half_w
                && (car.y - py).abs() < half_h + car.half_h
        })
    }

    /// The car on the hook follows the hook (`Crane::UpdateCraneSprites`
    /// places it; `Car::UpdateOnCraneHook` keeps it in the world).
    fn update_hooked_car(&mut self, index: usize) {
        let Some(car_index) = self.cranes[index].hooked else {
            return;
        };
        let (hx, hy) = self.hook_pos(index);
        let (ox, oy) = self.cranes[index].hooked_offset;
        let Some(car) = self.parked_cars.get_mut(car_index) else {
            self.cranes[index].hooked = None;
            return;
        };
        // The car is flagged by this crane or it is not ours any more: a
        // crane that lost its car stops placing it instead of fighting the
        // crane that owns it (or stranding it where it last hung).
        if car.on_crane_hook != Some(index) {
            self.cranes[index].hooked = None;
            return;
        }
        car.x = hx + ox;
        car.y = hy + oy;
        car.z = self.cranes[index].ground_z - self.cranes[index].hook_depth;
        car.rotation = self.cranes[index].hook_axial;
        if let Some(physics) = car.physics.as_mut() {
            physics.x = car.x;
            physics.y = car.y;
            physics.z = car.z;
            physics.theta = car.rotation;
            physics.linvel = (0.0, 0.0);
            physics.ang_vel = 0.0;
        }
    }

    /// The place of the hook at the radius and the arm angle of the crane
    /// (`Crane::ComputeHookPos_47E620`).
    fn hook_pos(&self, index: usize) -> (f32, f32) {
        let crane = &self.cranes[index];
        let (sin, cos) = crane.crane_angle.to_radians().sin_cos();
        (
            crane.x + crane.hook_radius * sin,
            crane.y + crane.hook_radius * cos,
        )
    }

    /// The polar place of a point in the frame of the rotor
    /// (`Crane::ComputeHookPolar_448900`): `None` when the point stands
    /// outside the reach of the hook.
    fn hook_polar(&self, index: usize, x: f32, y: f32) -> Option<(f32, f32)> {
        let crane = &self.cranes[index];
        let dx = x - crane.x;
        let dy = y - crane.y;
        let radius = (dx * dx + dy * dy).sqrt();
        if radius > MAX_HOOK_RADIUS || radius < MIN_HOOK_RADIUS {
            return None;
        }
        // The hook place is the radius times (sin, cos) of the angle, so the
        // angle of the point is atan2(dx, dy).
        Some((radius, dx.atan2(dy).to_degrees()))
    }

    /// Offer a car to a crane (`Crane::PickUpCar_47F930`, fired by the touch
    /// of the base trigger - `Car::OnObjectTouched` sends the car to the
    /// crane its base names).
    fn crane_touch_base(&mut self, index: usize, car_index: usize) {
        // The crane works on one car at a time.
        if self.cranes[index].hooked.is_some() || self.cranes[index].hook_job != 0 {
            return;
        }
        if self.is_tagged(index, car_index) {
            return;
        }
        let Some(car) = self.parked_cars.get(car_index) else {
            return;
        };
        let crushed = car.engine_status == crate::cars::engine::EngineStatus::Crushed;
        // A burnt wreck is nobody's cargo - except the crushed car of the
        // crusher, which the second crane of the pair exists to take
        // (`Crane::IsPickupCarTargetValid` tests the despawn status, the
        // doors and the driver, never the damage; the rebuild keeps its
        // wrecks in the world, so a destroyed car is only offered when its
        // engine is crushed).
        if (car.damage.is_destroyed() || car.is_wreck) && !crushed {
            return;
        }
        let (mode, load_phase) = (self.cranes[index].mode, self.cranes[index].load_phase);
        // The cars the crane picks up depend on its mode
        // (`Crane::PickUpCar`: any car of the mode 1, the cars without a
        // crushed engine of the load phase 1, the crushed cars of the load
        // phase 2).
        let eligible = mode == 1
            || ((mode == 2 || mode == 3) && load_phase == 1 && !crushed)
            || (load_phase == 2 && crushed);
        if !eligible {
            return;
        }
        if self.car_has_driver(car_index, car) || !self.car_doors_closed(car) {
            return;
        }
        if !self.can_be_lifted_by_crane(car) {
            // The engine shows the "nespray" brief and tags the car; the
            // rebuild has no HUD brief (the module documentation).
            self.tag_car(index, car_index);
            return;
        }
        let Some((radius, angle)) = self.hook_polar(index, car.x, car.y) else {
            return;
        };
        if mode == 1 && !self.is_target1_position_clear(index) {
            return;
        }
        // One car at a time: a second car does not replace the target.
        if let Some(pickup) = self.cranes[index].pickup {
            if pickup.car != car_index {
                return;
            }
        }
        let (x, y, z, rotation) = (car.x, car.y, car.z, car.rotation);
        let depth = self.cranes[index].ground_z - z;
        self.cranes[index].pickup = Some(CranePickup {
            car: car_index,
            radius,
            angle,
            rot: rotation,
            depth,
            snapshot: (x, y, z, rotation),
        });
    }

    /// Whether the place of the first target is clear
    /// (`Crane::IsTarget1PositionClear_448150`).
    fn is_target1_position_clear(&self, index: usize) -> bool {
        let Some(target) = self.cranes[index].target1 else {
            return true;
        };
        let (sin, cos) = target.angle.to_radians().sin_cos();
        let px = self.cranes[index].x + target.radius * sin + target.offset.0;
        let py = self.cranes[index].y + target.radius * cos + target.offset.1;
        !self.parked_cars.iter().any(|car| {
            (car.x - px).abs() < 0.4 + car.half_w && (car.y - py).abs() < 0.4 + car.half_h
        })
    }

    /// Whether the crane can lift the car (`Car::CanBeLiftedByCrane_447F00`:
    /// no truck cab, no trailer, no train and no car longer than one block).
    fn can_be_lifted_by_crane(&self, car: &ParkedCarSprite) -> bool {
        if crate::cars::models::is_train_model(car.model) {
            return false;
        }
        if let Some(info) = self.car_info_of(car.model as u8) {
            if info.is_truck_cab() || info.is_trailer() {
                return false;
            }
        }
        // `IsLongerThanOneBlock`: the engine measures the sprite; the rebuild
        // measures the footprint of the car (its length is twice its half
        // height).
        2.0 * car.half_h <= 1.0
    }

    /// Whether the car has a driver (the engine tests `mDriver`; the rebuild
    /// tests the traffic state, the dummy driver and the player).
    fn car_has_driver(&self, car_index: usize, car: &ParkedCarSprite) -> bool {
        car.traffic.is_some()
            || car.driver.is_some()
            || self
                .player
                .as_ref()
                .is_some_and(|player| player.car_index() == Some(car_index))
    }

    /// Whether all doors of the car are closed
    /// (`Car::AreAllDoorsClosed_441A40`).
    fn car_doors_closed(&self, car: &ParkedCarSprite) -> bool {
        (0..crate::cars::doors::DOORS_PER_CAR).all(|index| !car.doors.is_active(index))
    }

    /// Whether the crane tagged the car recently.
    fn is_tagged(&self, index: usize, car_index: usize) -> bool {
        self.cranes[index]
            .tagged
            .iter()
            .any(|(car, _)| *car == car_index)
    }

    /// Tag the car of a crane for a while (`mStrct4.TagSpriteWithRng`).
    fn tag_car(&mut self, index: usize, car_index: usize) {
        let expiry = self.crane_tick + TAG_TICKS;
        self.cranes[index]
            .tagged
            .retain(|(car, _)| *car != car_index);
        self.cranes[index].tagged.push((car_index, expiry));
    }

    /// The cars near the base of a crane are offered to it: the engine fires
    /// `Crane::PickUpCar` on the touch of the base trigger
    /// (`objects::crane_base_137`, eight by eight tiles, param = the index of
    /// the crane).  The rebuild scans the cars around the crane every tick.
    fn service_crane_touches(&mut self) {
        for index in 0..self.cranes.len() {
            if self.cranes[index].disabled {
                continue;
            }
            let (cx, cy, cz) = (
                self.cranes[index].x,
                self.cranes[index].y,
                self.cranes[index].ground_z,
            );
            for car_index in 0..self.parked_cars.len() {
                let Some(car) = self.parked_cars.get(car_index) else {
                    continue;
                };
                if car.on_crane_hook.is_some() {
                    continue;
                }
                if (car.x - cx).abs() > 4.5 || (car.y - cy).abs() > 4.5 {
                    continue;
                }
                if (car.z - cz).abs() > 2.5 {
                    continue;
                }
                self.crane_touch_base(index, car_index);
            }
        }
    }

    /// The conveyor belts carry everything that stands on them a
    /// sixty-fourth of a tile per tick (`CarPhysics::ApplyConveyorPush`
    /// for the cars: the global conveyor velocity is added to the linear
    /// velocity for the movement of the tick and taken away again -
    /// `Field40Add`/`Field40Subtract` - so the belt displaces the car by
    /// exactly the push and never speeds it up; `Char::OnObjectTouched`
    /// for the chars (`mConveyorDx/Dy`, added to the movement and reset;
    /// `Object::HandleCollisionWithObject` for the objects - the pickups
    /// the generators spawn inside the yard ride the belt out).
    ///
    /// # Rebuild simplifications
    ///
    /// * The damaged picture of a car on a belt (`AddDamage(15)` marks it
    ///   for fifteen ticks) is left alone.
    /// * Only the pickups of the models 200..=244 are carried among the
    ///   script objects; no other script object stands on a belt in the
    ///   levels.
    fn service_conveyors(&mut self) {
        for belt in 0..self.conveyors.len() {
            let conveyor = self.conveyors[belt];
            if conveyor.speed_x == 0 && conveyor.speed_y == 0 {
                continue;
            }
            let dx = conveyor.speed_x as f32 * CONVEYOR_PUSH;
            let dy = conveyor.speed_y as f32 * CONVEYOR_PUSH;
            let on_belt = |x: f32, y: f32, z: f32| {
                (z - conveyor.z).abs() < 1.5
                    && (x - conveyor.x).abs() <= conveyor.size_x / 2.0 + 0.25
                    && (y - conveyor.y).abs() <= conveyor.size_y / 2.0 + 0.25
            };
            // The cars: displaced by the push, the physics with them.
            for car_index in 0..self.parked_cars.len() {
                let Some(car) = self.parked_cars.get(car_index) else {
                    continue;
                };
                // The car on a hook is out of the world: the engine removes
                // it from the grid, so the belt does not touch it.
                if car.on_crane_hook.is_some() || !on_belt(car.x, car.y, car.z) {
                    continue;
                }
                // A car that stands still loses its physics in the rebuild
                // (`move_standing_cars` drops it after twenty idle ticks),
                // and the crushed cars the cranes drop on the belts have
                // often none: the belt gives the car a body again, at its
                // place (`Car::SetupCarPhysicsAndSpriteBindingWithTrailer`).
                if car.physics.is_none() {
                    if let Some(mut physics) = super::car::standing_physics(
                        &self.sty_file,
                        &self.model_physics,
                        car.model,
                        car.trailer_link.is_some(),
                    ) {
                        physics.place(car.x, car.y, car.rotation);
                        physics.z = car.z;
                        self.parked_cars[car_index].physics = Some(physics);
                    }
                }
                let car = &mut self.parked_cars[car_index];
                car.x += dx;
                car.y += dy;
                if let Some(physics) = car.physics.as_mut() {
                    physics.x += dx;
                    physics.y += dy;
                }
            }
            // The player on foot is carried with the belt
            // (`Char::OnObjectTouched` of the conveyor).
            if let Some(player) = self.player.as_mut() {
                if player.car_index().is_none()
                    && !player.is_jumping()
                    && !player.is_falling()
                    && on_belt(player.x, player.y, player.z)
                {
                    player.x += dx;
                    player.y += dy;
                }
            }
            // The peds on foot likewise.
            for ped in &mut self.peds {
                if ped.health > 0 && ped.dead_timer == 0 && on_belt(ped.x, ped.y, ped.z) {
                    ped.x += dx;
                    ped.y += dy;
                }
            }
            // The pickups the generators spawn inside the yard ride the
            // belt out (`Object::HandleCollisionWithObject`).
            for object in &mut self.script_objects {
                if (200..=244).contains(&object.model) && on_belt(object.x, object.y, object.z) {
                    object.x += dx;
                    object.y += dy;
                }
            }
        }
    }

    /// Arm the trigger of a crane power-up when the crane releases its car
    /// (`Crane::ReleaseHookedCar` -> `ScriptManager::
    /// AddCranePowerupTrigger_511B10`).
    fn arm_crane_powerup(&mut self, index: usize) {
        let Some(powerup) = self.crane_powerups.get(index) else {
            return;
        };
        self.crane_triggers.push(CraneTrigger {
            x: powerup.x,
            y: powerup.y,
            z: powerup.z,
            generator: powerup.generator,
        });
    }

    /// A car that touches an armed trigger turns its generator on
    /// (`car_thread_trigger_action::set_generator_car_type_3` ->
    /// `ScriptManager::SetGeneratorTypeForCar_511A70`).
    fn service_crane_triggers(&mut self) {
        let mut fired: Vec<(usize, u16)> = Vec::new();
        for (index, trigger) in self.crane_triggers.iter().enumerate() {
            if let Some(car) = self.parked_cars.iter().find(|car| {
                (car.x - trigger.x).abs() < 0.5
                    && (car.y - trigger.y).abs() < 0.5
                    && (car.z - trigger.z).abs() < 1.5
            }) {
                fired.push((index, car.model));
            }
        }
        // The trigger fires once (`FreeTrigger`).
        for (index, model) in fired.into_iter().rev() {
            let generator = self.crane_triggers.remove(index).generator;
            self.set_generator_car_type(model, generator);
        }
    }

    /// The power-up of a car model: the place of the model in the car list of
    /// the script picks the model and the spawns of the generator
    /// (`ScriptManager::SetGeneratorTypeForCar_511A70` with
    /// `kDecidePowerupGenTypes`).
    fn set_generator_car_type(&mut self, model: u16, generator: usize) {
        let (gen_model, spawns) = match self.car_list {
            Some(list) => match list.iter().position(|&car| car == model as u8) {
                // The first nine places give the weapons with three spawns,
                // the last ten the power-ups with one spawn (the engine
                // rolls its table with the same split at 0x5B).
                Some(position) if position < POWERUP_WEAPON_PLACES => (
                    POWERUP_WEAPON_FIRST_MODEL + position as u16,
                    POWERUP_WEAPON_SPAWNS,
                ),
                Some(position) => (
                    POWERUP_POWERUP_FIRST_MODEL + (position - POWERUP_WEAPON_PLACES) as u16,
                    POWERUP_POWERUP_SPAWNS,
                ),
                // A car outside the list gets the first type of the engine
                // (0x41) with three spawns.
                None => (POWERUP_WEAPON_FIRST_MODEL, POWERUP_WEAPON_SPAWNS),
            },
            None => (POWERUP_WEAPON_FIRST_MODEL, POWERUP_WEAPON_SPAWNS),
        };
        if let Some(gen) = self.crane_generators.get_mut(generator) {
            // The roll of the cycle reads the rng of the renderer: the two
            // fields are disjoint, so the borrow of the generator stands.
            let min = (gen.min_delay >> 2) as u32;
            let max = (gen.max_delay >> 2) as u32;
            let span = 4 * max.saturating_sub(min);
            let roll = if span == 0 { 0 } else { self.ped_rng.int(span) };
            gen.obj_id = gen_model;
            gen.spawns_left = spawns;
            gen.active = true;
            gen.cycle = 4 * min + roll;
        }
    }

    /// The next spawn cycle of a generator (`Generator::next_cycle_4C1AB0`):
    /// the engine divides the delays of the script by four when it loads it
    /// (`GeneratorPool::FinalizeAfterScriptLoad_4C1CD0`) and rolls the cycle
    /// from them.
    fn generator_next_cycle(&mut self, min_delay: u16, max_delay: u16) -> u32 {
        let min = (min_delay >> 2) as u32;
        let max = (max_delay >> 2) as u32;
        let span = 4 * max.saturating_sub(min);
        if span == 0 {
            4 * min
        } else {
            4 * min + self.ped_rng.int(span)
        }
    }

    /// The generators spawn their pickups on the logic tick
    /// (`Generator::Service_4C1C50`).
    fn service_crane_generators(&mut self) {
        for index in 0..self.crane_generators.len() {
            let (active, cycle, spawns_left) = {
                let gen = &self.crane_generators[index];
                (gen.active, gen.cycle, gen.spawns_left)
            };
            if !active {
                continue;
            }
            if cycle > 0 {
                self.crane_generators[index].cycle = cycle - 1;
                continue;
            }
            if spawns_left > 0 {
                let gen = self.crane_generators[index];
                self.spawn_crane_powerup(&gen);
                self.crane_generators[index].spawns_left = spawns_left - 1;
                let next = self.generator_next_cycle(gen.min_delay, gen.max_delay);
                self.crane_generators[index].cycle = next;
                if spawns_left - 1 == 0 {
                    self.crane_generators[index].active = false;
                }
            }
        }
    }

    /// The pickup a generator spawns (`Generator::SpawnObject_4C1AB0`): the
    /// rebuild spawns it as a script object, so the player collects it like
    /// the pickups of the level.
    fn spawn_crane_powerup(&mut self, gen: &CraneGenerator) {
        let Some(definition) = crate::objects::code_object(gen.obj_id) else {
            return;
        };
        let sprites = self.code_object_sprites(gen.obj_id);
        if sprites.is_empty() {
            return;
        }
        // The weapon pickups of the generators come with their default ammo:
        // the crane generators of the scripts carry no ammo of their own
        // (`mAmmo = 0`), and a weapon without ammo is of no use.
        let param = if (200..=227).contains(&gen.obj_id) {
            crate::weapons::DEFAULT_AMMO_MARKER
        } else {
            0
        };
        let textures = vec![None; sprites.len()];
        self.script_objects.push(super::mesh::ScriptObjectSprite {
            // A crane power-up: spawned by the rebuild, not by a script
            // command, so no script variable names it.
            var_index: usize::MAX,
            model: gen.obj_id,
            x: gen.x,
            y: gen.y,
            z: gen.z,
            rotation: gen.rotation,
            param,
            sprites,
            textures,
            frame: 0,
            frame_counter: 0,
            frame_max: definition.template.frame_max,
            removal: super::mesh::ObjectRemoval::Live,
        });
    }

    /// Draw the parts of the cranes (`Crane::UpdateCraneSprites_47FE10`
    /// places them: the cable segments and the arm turn with the arm, the
    /// trolley rides at the hook radius, the hook hangs below the ground
    /// plane).
    pub(super) fn render_cranes(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.cranes.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        for crane_index in 0..self.cranes.len() {
            let (x, y, ground_z) = {
                let crane = &self.cranes[crane_index];
                (crane.x, crane.y, crane.ground_z)
            };
            let (angle, radius, depth, axial) = {
                let crane = &self.cranes[crane_index];
                (
                    crane.crane_angle,
                    crane.hook_radius,
                    crane.hook_depth,
                    crane.hook_axial,
                )
            };
            let (sin, cos) = angle.to_radians().sin_cos();
            for part in self.cranes[crane_index].parts.iter_mut() {
                let (px, py, pz, pang) = match part.dist {
                    PartDist::Rotor => (x, y, ground_z, 0.0),
                    PartDist::Behind(d) => (x - d * sin, y - d * cos, ground_z, angle),
                    PartDist::Along(d) => (x + d * sin, y + d * cos, ground_z, angle),
                    PartDist::Trolley => (x + radius * sin, y + radius * cos, ground_z, angle),
                    PartDist::Hook => (x + radius * sin, y + radius * cos, ground_z - depth, axial),
                };
                if sprite_layer(gmp_map, px, py, pz) != layer {
                    continue;
                }
                let sprite = &part.sprite;
                let width = sprite.width as usize;
                let height = sprite.height as usize;
                if width == 0 || height == 0 {
                    continue;
                }
                if part.texture.is_none() {
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
                    part.texture = Some(ui.ctx().load_texture(
                        "crane_part",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
                let Some(texture) = part.texture.as_ref().map(|t| t.id()) else {
                    continue;
                };
                let z = (pz * 64.0).round() / 64.0;
                draw_flat_sprite(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    texture,
                    sprite,
                    px,
                    py,
                    z,
                    pang,
                    1.0,
                );
            }
        }
    }
}

/// The target of a declaration in the polar frame of the rotor
/// (`Crane::SetTarget1_480900` / `SetTarget2_480B60`).
fn crane_target_of(
    declaration: &ScrCrane,
    target: &crate::scr::ScrCraneTarget,
    ground_z: f32,
    gmp_map: &GmpMap,
) -> CraneTarget {
    // The polar place of the target: the engine keeps the radius and the
    // angle it computed and corrects the difference with the offset.
    let dx = target.x - declaration.x;
    let dy = target.y - declaration.y;
    let raw = (dx * dx + dy * dy).sqrt();
    let (radius, angle) = if (MIN_HOOK_RADIUS..=MAX_HOOK_RADIUS).contains(&raw) {
        (raw, dx.atan2(dy).to_degrees())
    } else {
        // `ComputeHookPolar` fails outside the reach: the engine keeps the
        // zero radius and angle of the fresh crane, and the offset below
        // carries the hook to the target all the same.
        (0.0, 0.0)
    };
    let (sin, cos) = angle.to_radians().sin_cos();
    let hook_x = declaration.x + radius * sin;
    let hook_y = declaration.y + radius * cos;
    let target_ground = gmp_map.ground_z(target.x, target.y).unwrap_or(ground_z);
    CraneTarget {
        radius,
        angle,
        rot: target.rotation_deg,
        offset: (target.x - hook_x, target.y - hook_y),
        // The hook depth: the ground of the crane minus the ground of the
        // target.
        depth: ground_z - target_ground,
    }
}

/// The twelve parts of a crane, in draw order
/// (`Crane::InitCrane_4803B0` creates them).
fn crane_parts(
    sty_file: &crate::sty::StyFile,
    pal_data: &Option<crate::sty::PaletteData>,
) -> Vec<CranePart> {
    let mut parts: Vec<CranePart> = Vec::with_capacity(12);
    let mut push = |model: u16, dist: PartDist| {
        let sprite = crate::objects::code_object(model).and_then(|definition| {
            let base = sty_file
                .sprite_graphic_bases()
                .map(|bases| bases[2] as usize + definition.base_sprite as usize)?;
            sty_file.parse_sprite(pal_data, base, crate::sty::SpritePalette::Own)
        });
        if let Some(sprite) = sprite {
            parts.push(CranePart {
                dist,
                sprite,
                texture: None,
            });
        }
    };
    push(CRANE_ROTOR_MODEL, PartDist::Rotor);
    push(CRANE_COUNTERWEIGHT_MODEL, PartDist::Behind(0.5));
    for distance in [0.5, 1.5, 2.5, 3.5] {
        push(CRANE_CABLES_MODEL, PartDist::Along(distance));
    }
    push(CRANE_ARM_MODEL, PartDist::Along(0.5));
    push(CRANE_PART_260_MODEL, PartDist::Along(1.5));
    push(CRANE_PART_261_MODEL, PartDist::Along(2.5));
    push(CRANE_PART_262_MODEL, PartDist::Along(3.5));
    push(CRANE_TROLLEY_MODEL, PartDist::Trolley);
    push(CRANE_HOOK_MODEL, PartDist::Hook);
    parts
}

/// Smooth approach of a value towards its target (`SmoothApproach`, the
/// scalar twin of `SmoothApproachAngle`).
fn smooth_approach(target: f32, speed: &mut f32, value: &mut f32, accel: f32, max_speed: f32) {
    let diff = target - *value;
    if diff > 0.0 {
        if *speed >= 0.0 {
            if *speed + accel <= diff {
                *speed += accel;
                if *speed > max_speed {
                    *speed = max_speed;
                }
            } else {
                *speed = diff;
            }
        } else {
            *speed = 0.0;
        }
    } else if diff < 0.0 {
        if *speed > 0.0 {
            *speed = 0.0;
        } else if *speed - accel >= diff {
            *speed -= accel;
            if *speed < -max_speed {
                *speed = -max_speed;
            }
        } else {
            *speed = diff;
        }
    } else {
        *speed = 0.0;
    }
    *value += *speed;
    // The engine works on exact integers; the floats snap to the target so
    // the state machine converges.
    if (*value - target).abs() < EPS {
        *value = target;
        *speed = 0.0;
    }
}

/// Smooth approach of an angle towards its target along the shortest way
/// (`SmoothApproachAngle`, reG2 `Source/Car.cpp:5611`).
fn smooth_approach_angle(
    target: f32,
    speed: &mut f32,
    angle: &mut f32,
    accel: f32,
    max_speed: f32,
) {
    // Wrap the angle so the target stands within a half circle of it.
    if target - *angle > 180.0 {
        *angle += 360.0;
    } else if target - *angle < -180.0 {
        *angle -= 360.0;
    }
    smooth_approach(target, speed, angle, accel, max_speed);
    *angle = angle.rem_euclid(360.0);
}
