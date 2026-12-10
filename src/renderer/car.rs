//! The car of the player.
//!
//! The player drives a car of the level script: the physics of the car
//! (`CarPhysics`) runs on the logic tick of the game, the keys of the player
//! are the inputs of the driver (`Car::HandleUserInput_4418D0`) and the
//! camera follows the car (`Camera::UpdateFollowCarCamera_4364A0`).
//!
//! The engine's collision of the car with the map and with the other cars
//! is a sweep of the collision shape of the sprite
//! (`Sprite::CheckSpriteMovementRegion_5A2500`,
//! `SpriteGrid::CheckRectForCollisions_477F60`).  The rebuild checks the
//! corners of the car against the walls of the map and against the other
//! cars, and stops the car when it is blocked.

use super::*;
use crate::cars::player::{car_physics, CarInput};
use crate::cars::CarPhysics;

/// How far the car may differ from the ground before it keeps its height.
///
/// The engine has a full slope simulation (`UpdateZFromSlope`,
/// `HandleGravityOnSlope`); the rebuild lets the car follow the ground
/// when the step is small and keeps the height of the car otherwise.
const CAR_MAX_STEP: f32 = crate::map::MAX_STEP_UP;

impl MapRenderer {
    /// The inputs of the driver of the car of the player.
    ///
    /// The gameplay reads the keys of the player every frame and stores them
    /// here; the physics of the car uses them on the logic tick.
    pub fn set_car_input(&mut self, input: CarInput) {
        self.car_input = input;
    }

    /// The physics of a car of a model, if the city has the handling data.
    ///
    /// The handling comes from the `.gci` file of the city
    /// (`ModelPhysics`), the footprint of the car from the `CARI` section
    /// of the style file (`CarInfo_2C::CalculateCarInfo_4542A0`).
    pub(in crate::renderer) fn new_car_physics(
        &self,
        model: u16,
        player_driven: bool,
    ) -> Option<CarPhysics> {
        let handling = self.model_physics.physics_of(model as u8)?;
        let info = self
            .sty_file
            .car_info()?
            .into_iter()
            .find(|c| c.model == model as u8)?;
        Some(car_physics(handling, &info, player_driven))
    }

    /// The car stands still when nobody drives it.
    ///
    /// The engine keeps the state of a car without a driver - it still
    /// simulates in the state 1 of its state machine and rolls down a
    /// slope - but the rebuild does not simulate the cars that nobody
    /// drives, so the physics of a car that the player leaves is dropped and
    /// the car stands still where it is.
    pub(in crate::renderer) fn stop_car(&mut self, index: usize) {
        if let Some(car) = self.parked_cars.get_mut(index) {
            car.physics = None;
        }
    }

    /// The car the player sits in.
    fn player_car(&self) -> Option<(usize, &ParkedCarSprite)> {
        let player = self.player.as_ref()?;
        if !player.in_car {
            return None;
        }
        let index = player.car_index?;
        let car = self.parked_cars.get(index)?;
        Some((index, car))
    }

    /// Drive the car of the player (`Player::DoCarControlInputs_566C30`).
    ///
    /// The step of the physics is one logic tick, like the step of the
    /// engine (`CarPhysics::ProcessCarPhysicsStateMachine_562FE0`).
    pub(in crate::renderer) fn drive_player_car(&mut self, map: &GmpMap) {
        let Some((index, _)) = self.player_car() else {
            return;
        };
        // The car gets its physics when the player gets into it.
        if self.parked_cars[index].physics.is_none() {
            let model = self.parked_cars[index].model;
            let (x, y, rotation) = {
                let car = &self.parked_cars[index];
                (car.x, car.y, car.rotation)
            };
            let mut physics = self.new_car_physics(model, true);
            if let Some(physics) = physics.as_mut() {
                // The car starts where it stands.
                physics.place(x, y, rotation);
            }
            self.parked_cars[index].physics = physics;
        }
        let Some(mut physics) = self.parked_cars[index].physics.take() else {
            return;
        };
        let (half_w, half_h, z) = {
            let car = &self.parked_cars[index];
            (car.half_w, car.half_h, car.z)
        };
        let old = CarBox {
            x: physics.x,
            y: physics.y,
            angle: physics.theta,
            z,
            half_w,
            half_h,
        };

        // The inputs of the driver, then the step of the simulation.
        let input = self.car_input;
        physics.handle_user_inputs(
            input.forward_gas,
            input.foot_brake,
            input.left,
            input.right,
            input.hand_brake,
        );
        physics.step();

        // The collision with the map and with the other cars.
        let new = CarBox {
            x: physics.x,
            y: physics.y,
            angle: physics.theta,
            z,
            half_w,
            half_h,
        };
        if self.car_is_blocked(map, index, old, new) {
            // The car stops where it was (`CarPhysics::
            // ProcessCollisionAndClampVelocity_55F280`).
            physics.x = old.x;
            physics.y = old.y;
            physics.linvel = (0.0, 0.0);
            physics.ang_vel = 0.0;
        }
        // The car follows the ground of the map.
        let mut height = z;
        if let Some(ground) = map.ground_z(physics.x, physics.y) {
            if (ground - z).abs() <= CAR_MAX_STEP {
                height = ground;
            }
        }

        // The sprite of the car is taken from the physics
        // (`CarPhysics::UpdateCarAndTrailerSpriteFromPhysics_5636C0`).
        let car = &mut self.parked_cars[index];
        car.x = physics.x;
        car.y = physics.y;
        car.z = height;
        car.rotation = physics.theta;
        car.physics = Some(physics);

        // The player sits in the car, so the ped follows it, and so does
        // the camera.
        if let Some(player) = self.player.as_mut() {
            player.x = car.x;
            player.y = car.y;
            player.z = car.z;
            player.angle = car.rotation;
        }
        self.camera.center_x = self.parked_cars[index].x;
        self.camera.center_y = self.parked_cars[index].y;
    }

    /// Is the car blocked by a wall or by another car?
    ///
    /// `old` is the place of the car before the step, `new` the place after
    /// it.  The corners of the collision shape of the car are checked
    /// against the walls of the map, and the box of the car against the
    /// boxes of the other cars.
    fn car_is_blocked(&self, map: &GmpMap, index: usize, old: CarBox, new: CarBox) -> bool {
        // The four corners of the car, in the frame of the car.
        for corner in old.corners() {
            let from = old.corner(corner);
            let to = new.corner(corner);
            if map.wall_blocks_move(from.0, from.1, to.0, to.1, old.z) {
                return true;
            }
        }
        // The other cars: the box of the car against the box of the other
        // car.  The engine uses the rotated shapes of the sprites; the
        // rebuild uses the boxes of the `CARI` footprint.
        for (i, other) in self.parked_cars.iter().enumerate() {
            if i == index {
                continue;
            }
            if other.z > old.z + 1.0 || old.z > other.z + 1.0 {
                continue;
            }
            let overlaps = |x: f32, y: f32| {
                (x - other.x).abs() < old.half_w + other.half_w
                    && (y - other.y).abs() < old.half_h + other.half_h
            };
            // The car is only stopped when it drives into the other car.
            if !overlaps(old.x, old.y) && overlaps(new.x, new.y) {
                return true;
            }
        }
        false
    }
}

/// The place and the shape of a car, for the collision checks.
#[derive(Debug, Clone, Copy)]
struct CarBox {
    /// The centre of the car.
    x: f32,
    /// The centre of the car.
    y: f32,
    /// The heading of the car in degrees.
    angle: f32,
    /// The height of the car.
    z: f32,
    /// Half the width of the car.
    half_w: f32,
    /// Half the length of the car.
    half_h: f32,
}

impl CarBox {
    /// The four corners of the collision shape of the car, in the frame of
    /// the car.
    fn corners(&self) -> [(f32, f32); 4] {
        [
            (-self.half_w, -self.half_h),
            (self.half_w, -self.half_h),
            (self.half_w, self.half_h),
            (-self.half_w, self.half_h),
        ]
    }

    /// A corner of the collision shape of the car, in world coordinates.
    fn corner(&self, corner: (f32, f32)) -> (f32, f32) {
        let radians = self.angle.to_radians();
        let (sin, cos) = radians.sin_cos();
        (
            self.x + corner.0 * cos + corner.1 * sin,
            self.y - corner.0 * sin + corner.1 * cos,
        )
    }
}
