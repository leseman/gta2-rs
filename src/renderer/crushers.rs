//! The crushers of the level scripts (reG2 `Source/Crushers.cpp`).
//!
//! A level script declares its crushers with the `CRUSHER_BASIC` (40)
//! commands (`ScriptThread::Handle_CRUSHER_BASIC_5045A0` ->
//! `CrusherPool::CreateCrusher_488820`): one per crane pair, under the first
//! target of the mode 1 crane.  A crusher is the invisible central spot
//! (`objects::crusher_central_spot_143`, its param the index of the crusher;
//! a car that touches it is sent to the crusher, `Car::OnObjectTouched`),
//! four pistons (`objects::crusher_piston_142`) that close in from the sides
//! and from top and bottom, and their four static bases
//! (`objects::crusher_piston_base_150`) just over a tile out
//! (`Crusher::InitCrusher_4885A0`).
//!
//! `Crusher::CrushCar_488310` takes the car when the crusher stands idle:
//! the side pistons close (the width `mW` from 0.9375 to 0.5625 tiles at a
//! sixty-fourth of a tile per tick) and set the car off when they meet
//! (`HandleCarExplosion` of the type `item_19`), the pistons open again, the
//! top and bottom pistons close (the height `mH` the same way) and mark the
//! engine of the car crushed (`car_engine_status::crushed_7` - the state the
//! second crane of the pair picks up, `Crane::IsEngineCrushed`), and the
//! pistons open to idle, leaving a compact package of a car.  While a piston
//! is within the car it shrinks the picture of the car
//! (`Car::CarShrinkSprite`).
//!
//! The conveyor belts of the yard end at destructors
//! (`SCR_DESTRUCTOR`, `objects::destructor_141`): the crushed car the
//! second crane drops on the belt is carried to the end of the belt and
//! despawns there (`Car::OnObjectTouched`: `DespawnSoon` on a car without
//! a driver).
//!
//! # Rebuild simplifications
//!
//! * The shrink of the picture is a uniform scale here (the engine shrinks
//!   the width and the height of the sprite separately).
//! * The explosion of the side pistons is the rebuild's `explode_car` (the
//!   score credit of the exploder ped of the engine is not reproduced).
//! * The crusher sound (`SoundObjectTypeEnum::Crusher_30_9`) is not played.
//! * The spot is one by one tile (`crusher_central_spot_143`): a car the
//!   crane drops on the centre touches it at once; the rebuild scans the
//!   cars around the centre every tick like the crane bases.

use crate::map::GmpMap;
use crate::scr::{ScrCrusher, ScrDestructor};

use super::mesh::{draw_flat_sprite, sprite_layer};
use super::MapRenderer;

/// The models of the crusher parts (`objects::` in `enums.hpp`).
const CRUSHER_PISTON_MODEL: u16 = 142;
const CRUSHER_PISTON_BASE_MODEL: u16 = 150;

/// The distances of the pistons (`Crusher::kCrusherOpenDist` 0x3C00 and
/// `kCrusherClosedDist` 0x2400, raw Fix16 units of 1/16384: 0.9375 and
/// 0.5625 tiles).
const OPEN_DIST: f32 = 0.9375;
const CLOSED_DIST: f32 = 0.5625;
/// The distance of the piston bases from the centre (`kCrusherPistonBaseDist`
/// 0x4800).
const BASE_DIST: f32 = 1.125;
/// The depth of a piston (`kCrusherPistonHalfDepth` 0x1C00).
const PISTON_HALF_DEPTH: f32 = 0.4375;
/// The speed of the pistons per logic tick (`kCrusherSpeed` 0x100: a
/// sixty-fourth of a tile).
const CRUSHER_SPEED: f32 = 1.0 / 64.0;
/// The smallest scale of a car picture the pistons shrink it to.
const SHRINK_MIN: f32 = 0.25;
/// The epsilon of the distance comparisons (the engine compares its Fix16
/// values exactly).
const EPS: f32 = 1e-3;

/// The states of a crusher (`CrusherStates`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CrusherState {
    /// `Idle_0`: the pistons stand open.
    Idle,
    /// `CrushW_1`: the side pistons close.
    CrushW,
    /// `UnCrushW_2`: the side pistons open again.
    UnCrushW,
    /// `CrushH_3`: the top and bottom pistons close.
    CrushH,
    /// `UnCrushH_4`: the top and bottom pistons open again.
    UnCrushH,
}

/// A crusher of the level script (`Crusher`, reG2 `Source/Crushers.hpp`).
pub(super) struct Crusher {
    /// The centre of the crusher in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The ground height under the centre.
    pub(super) ground_z: f32,
    /// The state of the crusher.
    pub(super) state: CrusherState,
    /// The distance of the side pistons from the centre (`mW`).
    pub(super) w: f32,
    /// The distance of the top and bottom pistons from the centre (`mH`).
    pub(super) h: f32,
    /// The car being crushed (`mpCarBeingCrushed`).
    pub(super) car: Option<usize>,
    /// The piston graphics: the four pistons that move and their four bases.
    pub(super) parts: Vec<CrusherPart>,
}

/// A part of a crusher: which of the eight it is, its graphic and its
/// texture.  The place of a piston follows from the width and the height of
/// the crusher.
pub(super) struct CrusherPart {
    /// Which part of the crusher this is.
    pub(super) role: CrusherRole,
    /// The graphic of the part.
    pub(super) sprite: crate::sty::StySprite,
    /// The uploaded texture.
    pub(super) texture: Option<egui::TextureHandle>,
}

/// A part of a crusher (`Crusher::InitCrusher_4885A0` creates the pistons at
/// the angles 0, 270, 180 and 90 degrees and their bases outside them).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CrusherRole {
    /// The piston above the centre (`mPistonTop`, at `y - mH`).
    PistonTop,
    /// The piston right of the centre (`mPistonRight`, at `x + mW`).
    PistonRight,
    /// The piston below the centre (`mPistonBottom`, at `y + mH`).
    PistonBottom,
    /// The piston left of the centre (`mPistonLeft`, at `x - mW`).
    PistonLeft,
    /// The bases, three tiles out on the four sides.
    BaseTop,
    BaseRight,
    BaseBottom,
    BaseLeft,
}

impl Crusher {
    /// The place and the rotation of a part (`Crusher::Service_488350` places
    /// the pistons every tick at the distances `mW` and `mH`).
    fn part_place(&self, role: CrusherRole) -> (f32, f32, f32) {
        match role {
            CrusherRole::PistonTop => (self.x, self.y - self.h, 0.0),
            CrusherRole::PistonRight => (self.x + self.w, self.y, 270.0),
            CrusherRole::PistonBottom => (self.x, self.y + self.h, 180.0),
            CrusherRole::PistonLeft => (self.x - self.w, self.y, 90.0),
            CrusherRole::BaseTop => (self.x, self.y - BASE_DIST, 0.0),
            CrusherRole::BaseRight => (self.x + BASE_DIST, self.y, 270.0),
            CrusherRole::BaseBottom => (self.x, self.y + BASE_DIST, 180.0),
            CrusherRole::BaseLeft => (self.x - BASE_DIST, self.y, 90.0),
        }
    }
}

/// A destructor of the level script (`SCR_DESTRUCTOR`, the touch point of
/// the model `objects::destructor_141`): at the end of a conveyor belt a
/// driverless car that touches it despawns (`Car::OnObjectTouched`:
/// `DespawnSoon`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Destructor {
    /// The centre of the rectangle in tiles.
    pub(super) x: f32,
    pub(super) y: f32,
    /// The height of the rectangle in tiles.
    pub(super) z: f32,
    /// The size of the rectangle in tiles.
    pub(super) size_x: f32,
    pub(super) size_y: f32,
}

impl MapRenderer {
    /// Place the crushers of the level script.
    ///
    /// `ScriptThread::ExecOpCode_5061C0` creates them while it reads the
    /// base pointers, in the order of them; the central spot of a crusher
    /// carries its index as its param.
    pub fn set_crushers(&mut self, crushers: &[ScrCrusher], gmp_map: &GmpMap) {
        self.crushers.clear();
        for declaration in crushers {
            let Some(ground_z) = gmp_map.ground_z(declaration.x, declaration.y) else {
                continue;
            };
            self.crushers.push(Crusher {
                x: declaration.x,
                y: declaration.y,
                ground_z,
                state: CrusherState::Idle,
                w: OPEN_DIST,
                h: OPEN_DIST,
                car: None,
                parts: crusher_parts(&self.sty_file, &self.pal_data),
            });
        }
    }

    /// Place the destructors of the level script.
    ///
    /// `ScriptThread::SCRCMD_DESTRUCTOR_DECSET_504530` turns the rectangle
    /// of the command into the touch point; a height of 255.0 snaps to the
    /// ground.
    pub fn set_destructors(&mut self, destructors: &[ScrDestructor], gmp_map: &GmpMap) {
        self.destructors.clear();
        for declaration in destructors {
            let z = if declaration.z == 255.0 {
                match gmp_map.ground_z(declaration.x, declaration.y) {
                    Some(z) => z,
                    None => continue,
                }
            } else {
                declaration.z
            };
            self.destructors.push(Destructor {
                x: declaration.x,
                y: declaration.y,
                z,
                size_x: declaration.size_x,
                size_y: declaration.size_y,
            });
        }
    }

    /// Service the crushers on the logic tick (`CrusherPool::
    /// CrushersService_4887F0`, serviced after the cranes).
    pub(super) fn service_crushers(&mut self) {
        for index in 0..self.crushers.len() {
            self.service_crusher(index);
        }
    }

    /// The destructors take what the belts carry to them:
    ///
    /// * a car without a driver despawns (`Car::OnObjectTouched`:
    ///   `objects::destructor_141` calls `DespawnSoon`),
    /// * a char on foot dies (`Char::OnObjectTouched` of the destructor:
    ///   `get_ped()->Kill()` - the player who rides a belt to its end
    ///   dies there, like the peds of the yard),
    /// * an object whose definition the destructor destroys is
    ///   deallocated (`Object::HandleCollisionWithObject`: the pickups
    ///   of the models 200..=244 carry the flag in their templates).
    ///
    /// **A rebuild simplification**: the car despawn is at once, where
    /// the engine counts `DespawnSoon` down; the car leaves the world
    /// (no picture, no collision, no physics) and stays in the pool,
    /// like the wrecks of the rebuild.
    pub(super) fn service_destructors(&mut self) {
        if self.destructors.is_empty() {
            return;
        }
        let in_rect = |destructors: &[Destructor], x: f32, y: f32, z: f32| {
            destructors.iter().any(|destructor| {
                (x - destructor.x).abs() <= destructor.size_x / 2.0 + 0.25
                    && (y - destructor.y).abs() <= destructor.size_y / 2.0 + 0.25
                    && (z - destructor.z).abs() < 1.5
            })
        };
        let player_car = self.player.as_ref().and_then(|player| player.car_index());
        for car_index in 0..self.parked_cars.len() {
            let Some(car) = self.parked_cars.get(car_index) else {
                continue;
            };
            if car.traffic.is_some()
                || car.driver.is_some()
                || Some(car_index) == player_car
                || car.on_crane_hook.is_some()
                || self
                    .crushers
                    .iter()
                    .any(|crusher| crusher.car == Some(car_index))
            {
                continue;
            }
            if in_rect(&self.destructors, car.x, car.y, car.z) {
                let car = &mut self.parked_cars[car_index];
                car.scale = 0.0;
                car.z = -100.0;
                car.physics = None;
            }
        }
        // The player on foot dies at the destructor (`Char::
        // OnObjectTouched`); `kill` spares the invulnerable player.
        if let Some(player) = self.player.as_mut() {
            if player.car_index().is_none()
                && !player.is_dead()
                && in_rect(&self.destructors, player.x, player.y, player.z)
            {
                player.kill();
            }
        }
        // The peds on foot die there too.
        for ped in &mut self.peds {
            if ped.health > 0
                && ped.dead_timer == 0
                && in_rect(&self.destructors, ped.x, ped.y, ped.z)
            {
                ped.die(super::peds::PedDeath::Killed, None, &mut self.ped_rng);
            }
        }
        // The pickups the belts carry to the end are deallocated
        // (`mDestroyedByDestructor` of their templates).
        self.script_objects.retain(|object| {
            !(200..=244).contains(&object.model)
                || !in_rect(&self.destructors, object.x, object.y, object.z)
        });
    }

    /// One crusher on the logic tick (`Crusher::Service_488350`, and the
    /// touch of its central spot).
    fn service_crusher(&mut self, index: usize) {
        if self.crushers[index].state == CrusherState::Idle {
            self.crushing_touch(index);
            return;
        }
        let Some(car_index) = self.crushers[index].car else {
            self.crushers[index].state = CrusherState::Idle;
            return;
        };
        match self.crushers[index].state {
            CrusherState::Idle => {}
            CrusherState::CrushW => {
                self.crushers[index].w -= CRUSHER_SPEED;
                if self.crushers[index].w <= CLOSED_DIST + EPS {
                    self.crushers[index].w = CLOSED_DIST;
                    self.crushers[index].state = CrusherState::UnCrushW;
                    // The side pistons set the car off
                    // (`Car::HandleCarExplosion` of the type `item_19`).
                    self.explode_car(car_index);
                }
                let (half_w, _) = self.car_half_extents(car_index);
                if self.crushers[index].w - PISTON_HALF_DEPTH <= half_w {
                    self.shrink_car(car_index);
                }
            }
            CrusherState::UnCrushW => {
                self.crushers[index].w += CRUSHER_SPEED;
                if self.crushers[index].w >= OPEN_DIST - EPS {
                    self.crushers[index].w = OPEN_DIST;
                    self.crushers[index].state = CrusherState::CrushH;
                }
            }
            CrusherState::CrushH => {
                self.crushers[index].h -= CRUSHER_SPEED;
                if self.crushers[index].h <= CLOSED_DIST + EPS {
                    self.crushers[index].h = CLOSED_DIST;
                    // The engine marks the engine of the car crushed
                    // (`car_engine_status::crushed_7`): the second crane of
                    // the pair picks the car up from here.
                    if let Some(car) = self.parked_cars.get_mut(car_index) {
                        car.engine_status = crate::cars::engine::EngineStatus::Crushed;
                    }
                    self.crushers[index].state = CrusherState::UnCrushH;
                }
                let (_, half_h) = self.car_half_extents(car_index);
                if self.crushers[index].h - PISTON_HALF_DEPTH <= half_h {
                    self.shrink_car(car_index);
                }
            }
            CrusherState::UnCrushH => {
                self.crushers[index].h += CRUSHER_SPEED;
                if self.crushers[index].h >= OPEN_DIST - EPS {
                    self.crushers[index].h = OPEN_DIST;
                    self.crushers[index].car = None;
                    self.crushers[index].state = CrusherState::Idle;
                }
            }
        }
    }

    /// The touch of the central spot (`Car::OnObjectTouched` sends the car
    /// to `CrusherPool::CrushCarWithCrusher_4887D0`):
    /// `Crusher::CrushCar_488310` takes the car when the crusher stands
    /// idle, the car is not despawning or shrunk away, and its engine is
    /// not crushed already.  The rebuild scans the cars around the centre.
    fn crushing_touch(&mut self, index: usize) {
        let (cx, cy, cz) = (
            self.crushers[index].x,
            self.crushers[index].y,
            self.crushers[index].ground_z,
        );
        for car_index in 0..self.parked_cars.len() {
            let Some(car) = self.parked_cars.get(car_index) else {
                continue;
            };
            // A car on a crane hook is off the grid (`Crane::
            // HookPickupCar`): the spot does not see it.  A car another
            // crusher takes is taken already.
            if car.on_crane_hook.is_some()
                || car.engine_status == crate::cars::engine::EngineStatus::Crushed
                || self
                    .crushers
                    .iter()
                    .any(|crusher| crusher.car == Some(car_index))
            {
                continue;
            }
            if (car.x - cx).abs() < 0.5 + car.half_w
                && (car.y - cy).abs() < 0.5 + car.half_h
                && (car.z - cz).abs() < 1.5
            {
                self.crushers[index].car = Some(car_index);
                self.crushers[index].state = CrusherState::CrushW;
                return;
            }
        }
    }

    /// The half extents of a car, or the defaults of a car that is gone.
    fn car_half_extents(&self, car_index: usize) -> (f32, f32) {
        self.parked_cars
            .get(car_index)
            .map(|car| (car.half_w, car.half_h))
            .unwrap_or((0.5, 0.5))
    }

    /// Shrink the picture of the car a piston (`Car::CarShrinkSprite`).
    fn shrink_car(&mut self, car_index: usize) {
        if let Some(car) = self.parked_cars.get_mut(car_index) {
            car.scale = (car.scale - CRUSHER_SPEED).max(SHRINK_MIN);
        }
    }

    /// Draw the parts of the crushers (the pistons at their distances, the
    /// bases three tiles out; the spot is invisible).
    pub(super) fn render_crushers(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.crushers.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        for crusher_index in 0..self.crushers.len() {
            let ground_z = self.crushers[crusher_index].ground_z;
            // The places of the parts, computed before the parts borrow.
            let places: Vec<(f32, f32, f32)> = self.crushers[crusher_index]
                .parts
                .iter()
                .map(|part| self.crushers[crusher_index].part_place(part.role))
                .collect();
            for (part, &(px, py, pang)) in self.crushers[crusher_index]
                .parts
                .iter_mut()
                .zip(places.iter())
            {
                if sprite_layer(gmp_map, px, py, ground_z) != layer {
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
                        "crusher_part",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
                let Some(texture) = part.texture.as_ref().map(|t| t.id()) else {
                    continue;
                };
                let z = (ground_z * 64.0).round() / 64.0;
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

/// The eight parts of a crusher, in draw order (`Crusher::InitCrusher`
/// creates the four pistons at the distances of `mW`/`mH` and their bases).
fn crusher_parts(
    sty_file: &crate::sty::StyFile,
    pal_data: &Option<crate::sty::PaletteData>,
) -> Vec<CrusherPart> {
    let mut parts: Vec<CrusherPart> = Vec::with_capacity(8);
    let mut push = |model: u16, role: CrusherRole| {
        let sprite = crate::objects::code_object(model).and_then(|definition| {
            let base = sty_file
                .sprite_graphic_bases()
                .map(|bases| bases[2] as usize + definition.base_sprite as usize)?;
            sty_file.parse_sprite(pal_data, base, crate::sty::SpritePalette::Own)
        });
        if let Some(sprite) = sprite {
            parts.push(CrusherPart {
                role,
                sprite,
                texture: None,
            });
        }
    };
    push(CRUSHER_PISTON_MODEL, CrusherRole::PistonTop);
    push(CRUSHER_PISTON_MODEL, CrusherRole::PistonRight);
    push(CRUSHER_PISTON_MODEL, CrusherRole::PistonBottom);
    push(CRUSHER_PISTON_MODEL, CrusherRole::PistonLeft);
    push(CRUSHER_PISTON_BASE_MODEL, CrusherRole::BaseTop);
    push(CRUSHER_PISTON_BASE_MODEL, CrusherRole::BaseRight);
    push(CRUSHER_PISTON_BASE_MODEL, CrusherRole::BaseBottom);
    push(CRUSHER_PISTON_BASE_MODEL, CrusherRole::BaseLeft);
    parts
}
