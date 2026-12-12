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
use crate::cars::doors::door_world_position;
use crate::cars::player::{car_physics, CarInput};
use crate::cars::CarPhysics;
use crate::renderer::peds::ped_ground;
use crate::sty::door_info;

/// How far the car may differ from the ground before it keeps its height.
///
/// The engine has a full slope simulation (`UpdateZFromSlope`,
/// `HandleGravityOnSlope`); the rebuild lets the car follow the ground
/// when the step is small and keeps the height of the car otherwise.
const CAR_MAX_STEP: f32 = crate::map::MAX_STEP_UP;

/// The speed under which a car counts as stopped (`kFpPoint3`).
///
/// `CarPhysics::IsNearlyStopped_5636E0`: the player may only leave a car
/// that stands still (`Car::CanExitCar_43AF10`).
pub(in crate::renderer) const CAR_NEARLY_STOPPED: f32 = 3.0 / 16.0;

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

    /// The physics of a traffic car.
    ///
    /// The traffic drives with the physics of its model, but the player
    /// does not drive it: the steering of the AI does not get weaker with
    /// the speed (`CarPhysics::UpdateSteeringAngle_562560`).
    ///
    /// The game always has the handling of the car models (`.gci`) and
    /// their footprint (`CARI`); when one of them is missing the rebuild
    /// falls back to the handling of a standard car of the game
    /// (`nyc.gci`, model 13), so that the traffic still drives.
    pub(in crate::renderer) fn new_traffic_physics(
        &self,
        model: u16,
        half_w: f32,
        half_h: f32,
    ) -> CarPhysics {
        if let Some(physics) = self.new_car_physics(model, false) {
            return physics;
        }
        let handling = crate::cars::ModelPhysics {
            model: model as u8,
            mass: 14.5,
            front_drive_bias: 0.75,
            front_mass_bias: 0.5,
            brake_friction: 1.75,
            turn_in: 0.145,
            turn_ratio: 0.45,
            rear_end_stability: 1.25,
            handbrake_slide_value: 0.18,
            thrust: 0.14,
            max_speed: 0.24,
            anti_strength: 1.0,
            sked_threshold: 0.085,
            gear1_multiplier: 0.55,
            gear2_multiplier: 1.0,
            gear3_multiplier: 0.68,
            gear2_speed: 2.0,
            gear3_speed: 1.0,
            ..Default::default()
        };
        // The footprint of the car in pixels (`CARI`).
        let w = (half_w * 128.0).round().clamp(1.0, 255.0) as u8;
        let h = (half_h * 128.0).round().clamp(1.0, 255.0) as u8;
        let info = crate::cars::physics::CarInfo::calculate(&handling, w, h, 20, -14);
        CarPhysics::new(&handling, info, false)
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

    /// Take the car away from the driver that drives it.
    ///
    /// The engine gives the car to the player and the AI of the car is
    /// gone: `Car::AssignDriver` calls `Car::DeAllocateAI` when the new
    /// driver is the player (`Car.cpp:4345`), and the driver of the car
    /// becomes a robbed driver (`char.cpp:1051`).
    ///
    /// The car keeps its place, its heading and its speed: the physics of
    /// the traffic becomes the physics of the player, so the steering of the
    /// player gets weaker with the speed
    /// (`CarPhysics::UpdateSteeringAngle_562560`).
    ///
    /// Returns `true` when the car was driving and the player took it.
    pub(in crate::renderer) fn hijack_car(&mut self, index: usize, map: &GmpMap) -> bool {
        let Some(car) = self.parked_cars.get(index) else {
            return false;
        };
        if car.traffic.is_none() {
            // A parked car has no driver: there is nothing to take away.
            return false;
        }
        // The driver gets out of the car and runs away from the thief
        // (`char.cpp:1051`: `PedManager::SpawnRunAwayGuy`).  The engine
        // pulls the driver out through a door of the car
        // (`Ped::PullDriverOutOfCarStateMachine_46B2F0`).
        let (x, y, z, angle, half_w, half_h) =
            (car.x, car.y, car.z, car.rotation, car.half_w, car.half_h);
        let door = self
            .usable_car_door(map, index)
            .and_then(|door| self.car_door_position(index, door));
        let (px, py) = match door {
            Some((door_x, door_y)) => (door_x, door_y),
            None => {
                let (sin, cos) = angle.to_radians().sin_cos();
                // Just outside of the car's collision box, like the ped
                // that gets out of the car.
                let distance = half_w.max(half_h) + PED_HALF_SIZE;
                (x - cos * distance, y + sin * distance)
            }
        };
        // The AI of the car is deallocated (`Car::DeAllocateAI`) and the
        // dummy driver is gone (`Car::ClearDriver`).
        let car = self.parked_cars.get_mut(index).expect("the car");
        car.traffic = None;
        car.driver = None;
        car.hijacked = true;
        // `Car::MarkProtoRecycled`: the car counts as a car of the player
        // now, not as a traffic car (`CarManager::mProtoRecycledCars`).
        car.kind = CarKind::ProtoRecycled;
        // The physics of the traffic is the physics of the player now.
        if let Some(physics) = car.physics.as_mut() {
            physics.player_driven = true;
        }
        // The driver stands on the ground next to the car: the pavement
        // beside the road is lower than the road the car drives on.
        let ground = ped_ground(map, px, py, z, true).unwrap_or(z);
        self.spawn_robbed_driver(px, py, ground, (angle - 90.0).rem_euclid(360.0), (x, y));
        true
    }

    /// The car the player sits in.
    pub(in crate::renderer) fn player_car(&self) -> Option<(usize, &ParkedCarSprite)> {
        let player = self.player.as_ref()?;
        if !player.in_car {
            return None;
        }
        let index = player.car_index?;
        let car = self.parked_cars.get(index)?;
        Some((index, car))
    }

    /// The doors of a car model (`CARI`).
    ///
    /// The `CARI` entry of a car model holds the offset of every door of
    /// the car in the frame of the car
    /// (`gtx_0x106C::get_car_door_data`).
    pub(in crate::renderer) fn car_model_doors(&self, model: u16) -> Option<Vec<door_info>> {
        let infos = self.sty_file.car_info()?;
        let info = infos.iter().find(|c| c.model == model as u8)?;
        Some(info.doors.clone())
    }

    /// The places of the doors of a car in the world.
    ///
    /// `Car::GetDoorWorldPosition_43b5a0`: the offset of a door is rotated
    /// with the heading of the car and the place of the car is added to it.
    pub(in crate::renderer) fn car_door_positions(&self, index: usize) -> Vec<(f32, f32)> {
        let Some(car) = self.parked_cars.get(index) else {
            return Vec::new();
        };
        let Some(doors) = self.car_model_doors(car.model) else {
            return Vec::new();
        };
        doors
            .iter()
            .enumerate()
            .map(|(door_index, door)| {
                door_world_position(car.x, car.y, car.rotation, door_index, door)
            })
            .collect()
    }

    /// The place of a door of a car in the world.
    pub(in crate::renderer) fn car_door_position(
        &self,
        index: usize,
        door_index: usize,
    ) -> Option<(f32, f32)> {
        self.car_door_positions(index).get(door_index).copied()
    }

    /// Can a pedestrian reach the door of a car?
    ///
    /// `Car::IsDoorAccessible_43AFE0`: the door has to be in the tile of
    /// the car or in a tile next to it
    /// (`PathFinder::TestMoveToAdjacentTile_5540E0`), no wall may stand
    /// between the car and its door, the map must not block the way
    /// (`Fix16_Rect::IsRectBlockedByMap_59DE80`) and no other car may stand
    /// in the way of the door (`SpriteGrid::CheckRectForCollisions_477F60`).
    pub(in crate::renderer) fn door_is_accessible(
        &self,
        map: &GmpMap,
        index: usize,
        door_index: usize,
    ) -> bool {
        let Some(car) = self.parked_cars.get(index) else {
            return false;
        };
        let Some((door_x, door_y)) = self.car_door_position(index, door_index) else {
            return false;
        };
        // The door has to be in the tile of the car or next to it.
        let dx = door_x.floor() as i32 - car.x.floor() as i32;
        let dy = door_y.floor() as i32 - car.y.floor() as i32;
        if dx.abs() > 1 || dy.abs() > 1 {
            return false;
        }
        // A wall between the car and its door blocks the way.
        if map.wall_blocks_move(car.x, car.y, door_x, door_y, car.z) {
            return false;
        }
        // Another car may not stand in the way of the door.
        for (i, other) in self.parked_cars.iter().enumerate() {
            if i == index {
                continue;
            }
            if other.z > car.z + 1.0 || car.z > other.z + 1.0 {
                continue;
            }
            if (door_x - other.x).abs() < other.half_w + PED_HALF_SIZE
                && (door_y - other.y).abs() < other.half_h + PED_HALF_SIZE
            {
                return false;
            }
        }
        true
    }

    /// The door a pedestrian uses to get in or out of a car.
    ///
    /// `Ped::FindUsableCarDoor_467090`: the doors are tried from the first
    /// one on and the first door that a pedestrian can reach is used.
    pub(in crate::renderer) fn usable_car_door(&self, map: &GmpMap, index: usize) -> Option<usize> {
        let doors = self.car_door_positions(index);
        (0..doors.len()).find(|door_index| self.door_is_accessible(map, index, *door_index))
    }

    /// Has the car a door at all?
    ///
    /// The wrecks of the game have no doors (`CARI`) and the engine refuses
    /// to open them.  A car whose model is not in the `CARI` section at all
    /// (a style file without car models) has no doors either, and the
    /// rebuild lets the player get in and out of it as before.
    pub(in crate::renderer) fn car_has_doors(&self, index: usize) -> bool {
        self.parked_cars
            .get(index)
            .is_some_and(|car| self.car_model_doors(car.model).is_some())
    }

    /// The place where a pedestrian steps out of a car.
    ///
    /// `Ped::ExitCarStateMachine_46C250`: the pedestrian steps out of the
    /// first door it can reach and stands on the ground there; when no door
    /// is free it appears in the middle of the car.  A car without doors
    /// (the model is not in the `CARI` section) is left alone: the
    /// pedestrian steps out next to it.
    pub(in crate::renderer) fn car_exit_position(
        &self,
        map: &GmpMap,
        index: usize,
    ) -> Option<(f32, f32, f32)> {
        let car = self.parked_cars.get(index)?;
        if !self.car_has_doors(index) {
            let (sin, cos) = car.rotation.to_radians().sin_cos();
            // Just outside of the car's collision box.
            let distance = car.half_w.max(car.half_h) + PED_HALF_SIZE;
            return Some((car.x - cos * distance, car.y + sin * distance, car.z));
        }
        match self
            .usable_car_door(map, index)
            .and_then(|door| self.car_door_position(index, door))
        {
            Some((door_x, door_y)) => {
                // The pavement beside the road is lower than the road the
                // car stands on.
                let ground = ped_ground(map, door_x, door_y, car.z, true).unwrap_or(car.z);
                Some((door_x, door_y, ground))
            }
            // No door is free: the pedestrian appears in the middle of the
            // car.
            None => Some((car.x, car.y, car.z)),
        }
    }

    /// The angle the camera looks at (`Camera::ComputeTargetFacingAngle`).
    ///
    /// The camera follows the car of the player or the player itself.  A
    /// car that drives backwards is seen from the other side, so the angle
    /// of the camera is the angle of the car plus 180 degrees
    /// (`Camera.cpp:227-275`).
    pub(in crate::renderer) fn camera_target_facing_angle(&self) -> f32 {
        if let Some((_, car)) = self.player_car() {
            // `CarPhysics::mIsBackwardGasOn`: the car is in reverse.
            let reverse = car
                .physics
                .as_ref()
                .is_some_and(|physics| physics.backward_gas);
            if reverse {
                return (car.rotation + 180.0).rem_euclid(360.0);
            }
            return car.rotation;
        }
        self.player
            .as_ref()
            .map(|player| player.angle)
            .unwrap_or(0.0)
    }

    /// Does the owner of the camera move?  (`Camera::ReturnOwnerVelocity`.)
    ///
    /// The engine looks at the speed of the car of the player or at the
    /// speed of the player (`Camera.cpp:278-295`).  The traffic spawner
    /// uses it to decide whether a car may appear in the direction the
    /// camera looks (`MakeTrafficForCurrCamera_5832C0`).
    pub(in crate::renderer) fn camera_owner_is_moving(&self) -> bool {
        if let Some((_, car)) = self.player_car() {
            // `Car::GetCarLinearSpeed`: the speed of the car.
            return car
                .physics
                .as_ref()
                .is_some_and(|physics| physics.speed() > 0.0);
        }
        // `Char::field_38_velocity`: the walking speed of the player.
        self.player
            .as_ref()
            .is_some_and(|player| player.speed > 0.0)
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
        // The player drives the car: the steering of the player gets weaker
        // with the speed (`CarPhysics::UpdateSteeringAngle_562560`).  A car
        // that the player took from its driver keeps the physics of the
        // traffic, so the flag is set here as well.
        physics.player_driven = true;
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
        if car_collision_blocks(&self.parked_cars, map, index, old, new) {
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

        // The velocity of the car decides how far the camera moves away
        // from it (`Camera::ApplyCarVelocityCameraOffset_436200`).
        let velocity = physics.linvel;

        // The sprite of the car is taken from the physics
        // (`CarPhysics::UpdateCarAndTrailerSpriteFromPhysics_5636C0`).
        let car = &mut self.parked_cars[index];
        car.x = physics.x;
        car.y = physics.y;
        car.z = height;
        car.rotation = physics.theta;
        car.physics = Some(physics);

        // The player sits in the car, so the ped follows it, and so does
        // the camera (`Camera::UpdateFollowCarCamera_4364A0`).
        if let Some(player) = self.player.as_mut() {
            player.x = car.x;
            player.y = car.y;
            player.z = car.z;
            player.angle = car.rotation;
        }
        // The camera of a fast car is higher and in front of the car.
        self.camera.follow_car(car.x, car.y, car.z, velocity);
    }

    /// Is the car blocked by a wall or by another car?
    ///
    /// `old` is the place of the car before the step, `new` the place after
    /// it.  The corners of the collision shape of the car are checked
    /// against the walls of the map, and the box of the car against the
    /// boxes of the other cars.
    ///
    /// The traffic uses the same check (`CarPhysics::
    /// ProcessCollisionAndClampVelocity_55F280`), so it lives here and not
    /// in the module of the player's car.
    pub(in crate::renderer) fn car_collision_blocks(
        &self,
        map: &GmpMap,
        index: usize,
        old: CarBox,
        new: CarBox,
    ) -> bool {
        car_collision_blocks(&self.parked_cars, map, index, old, new)
    }
}

/// Is the car blocked by a wall or by another car?
///
/// The traffic uses the same check as the car of the player, so the check
/// is a free function: the traffic moves the cars one after the other and
/// needs the cars of the world while it changes them.
pub(in crate::renderer) fn car_collision_blocks(
    cars: &[ParkedCarSprite],
    map: &GmpMap,
    index: usize,
    old: CarBox,
    new: CarBox,
) -> bool {
    // The four corners of the car, in the frame of the car.
    for corner in old.corners() {
        let from = old.corner(corner);
        let to = new.corner(corner);
        if map.wall_blocks_move(from.0, from.1, to.0, to.1, old.z) {
            return true;
        }
    }
    // The other cars: the box of the car against the box of the other
    // car.  The engine uses the rotated shapes of the sprites
    // (`Sprite::FindCollidingSpritePreferType`), so the rebuild uses the
    // rotated boxes of the `CARI` footprint.
    for (i, other) in cars.iter().enumerate() {
        if i == index {
            continue;
        }
        if other.z > old.z + 1.0 || old.z > other.z + 1.0 {
            continue;
        }
        let other_box = CarBox {
            x: other.x,
            y: other.y,
            angle: other.rotation,
            z: other.z,
            half_w: other.half_w,
            half_h: other.half_h,
        };
        // The car is only stopped when it drives into the other car.
        if !boxes_overlap(&old, &other_box) && boxes_overlap(&new, &other_box) {
            return true;
        }
    }
    false
}

/// Do two boxes of the world overlap?
///
/// The boxes are the footprints of the cars (`CARI`): a rectangle in the
/// frame of the car.  The engine compares the rotated shapes of the
/// sprites (`Sprite::FindCollidingSpritePreferType`), so the rebuild uses
/// the separating axis theorem: the boxes do not overlap when one of the
/// four axes of the boxes separates them.
pub(in crate::renderer) fn boxes_overlap(a: &CarBox, b: &CarBox) -> bool {
    let (a_sin, a_cos) = a.angle.to_radians().sin_cos();
    let (b_sin, b_cos) = b.angle.to_radians().sin_cos();
    // The axes of the boxes: the width of the car and its length.
    let axes = [
        (a_cos, -a_sin),
        (a_sin, a_cos),
        (b_cos, -b_sin),
        (b_sin, b_cos),
    ];
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    for (nx, ny) in axes {
        let distance = (dx * nx + dy * ny).abs();
        let radius_a =
            a.half_w * (a_cos * nx - a_sin * ny).abs() + a.half_h * (a_sin * nx + a_cos * ny).abs();
        let radius_b =
            b.half_w * (b_cos * nx - b_sin * ny).abs() + b.half_h * (b_sin * nx + b_cos * ny).abs();
        if distance > radius_a + radius_b {
            // The axis separates the two boxes.
            return false;
        }
    }
    true
}

/// The place and the shape of a car, for the collision checks.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct CarBox {
    /// The centre of the car.
    pub(in crate::renderer) x: f32,
    /// The centre of the car.
    pub(in crate::renderer) y: f32,
    /// The heading of the car in degrees.
    pub(in crate::renderer) angle: f32,
    /// The height of the car.
    pub(in crate::renderer) z: f32,
    /// Half the width of the car.
    pub(in crate::renderer) half_w: f32,
    /// Half the length of the car.
    pub(in crate::renderer) half_h: f32,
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
