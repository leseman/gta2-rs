//! The tests of the map renderer.
//!
//! The tests are split into files by topic, so that no file grows too
//! large:
//!
//! * `common.rs` - the helpers the test files share: the renderers of the
//!   tests, the maps of the tests and the cars and peds of the tests.
//! * `mesh.rs` - the mesh of the map: the blocks, the faces, the slopes and
//!   the light.
//! * `player.rs` - the player: the movement, the mouse and the punch.
//! * `jump.rs` - the jump and the fall of the player.
//! * `death.rs` - the death of the player, the hospital and the respawn.
//! * `electric.rs` - the floors that kill: the railway tracks and the water.
//! * `hud.rs` - the head up display and the look of the player.
//! * `peds.rs` - the peds of the streets.
//! * `police.rs` - the pursuit of the police: the dispatch of the crews,
//!   the chase and the cop heads.
//! * `shop.rs` - the car shops: the purchases, the respray and the car
//!   weapons.
//! * `cars.rs` - the cars: the driving, the damage, the fire and the wreck.
//! * `skid.rs` - the skid marks of the cars that slide.
//! * `sounds.rs` - the sound objects of the level script.
//! * `horn.rs` - the horn of the cars and the siren of the emergency
//!   vehicles.
//! * `car_sounds.rs` - the other sounds of the cars: the starter motor, the
//!   doors, the air brakes, the tyres and the noise of the traffic.
//! * `combat.rs` - the weapons: the bullets and the power-ups.
//! * `cranes.rs` - the cranes of the level scripts: the pick-up, the carry
//!   and the drop of the cars, the conveyor belts and the power-ups.
//! * `world.rs` - the world around the player: the water, the sea and the
//!   ramps.
//! * `traffic.rs` - the traffic: the spawner, the driving and the cap of
//!   the cars.
//! * `transport.rs` - the bus stops of the level and the bus that serves
//!   them.

mod ambulance;
mod car_sounds;
mod cars;
mod combat;
mod common;
mod cranes;
mod death;
mod electric;
mod gangs;
mod horn;
mod hud;
mod jump;
mod mesh;
mod minimap;
mod peds;
mod player;
mod police;
mod shop;
mod skid;
mod sounds;
mod traffic;
mod transport;
mod world;
