//! The traffic lights of the level.
//!
//! The maps put a zone of the type `gmp_zone_type::Traffic_light_2` around
//! every crossroads that has lights, and `TrafficLights::
//! CreateFromMapZones_5C2A80` gives every one of them a light: a pole
//! (`objects::traffic_light_hull_170`) on the side of the crossroads and a
//! headlight (`objects::traffic_light_lighting_255`, three sprites: red,
//! green and amber) in front of it, on every side that has a road
//! (`TrafficLight::Init_5C1D00`).
//!
//! One light serves the whole level: `TrafficLightsService_5C2950` moves the
//! phase on every tick and every light takes the colour of the phase.

use super::mesh::{draw_flat_sprite, sprite_layer};
use super::*;
use crate::cars::physics::rotate_vector;

/// The phases of the traffic lights (`traffic_light_phase`).
pub(in crate::renderer) mod phase {
    /// The traffic that goes north and south gets the green.
    pub const NORTH_SOUTH_GREEN: u8 = 1;
    /// The amber of the north and the south.
    pub const NORTH_SOUTH_AMBER: u8 = 2;
    /// The red of the north and the south.
    pub const NORTH_SOUTH_RED: u8 = 3;
    /// The traffic that goes east and west gets the green.
    pub const EAST_WEST_GREEN: u8 = 4;
    /// The amber of the east and the west.
    pub const EAST_WEST_AMBER: u8 = 5;
    /// The red of the east and the west.
    pub const EAST_WEST_RED: u8 = 6;
    /// The pedestrians cross: everything is red.
    ///
    /// The peds only cross in this phase (`TrafficLights::
    /// ArePedsCrossing_5C2A10`), which the rebuild does not do yet.
    #[allow(dead_code)]
    pub const PEDS_CROSSING: u8 = 7;
    /// Everything is red.
    pub const ALL_RED: u8 = 8;
}

/// How long every phase lasts, in ticks
/// (`traffic_light_phase_timers_626840`).
pub(in crate::renderer) const PHASE_TIMERS: [u8; 9] =
    [0x00, 0x64, 0x18, 0x18, 0x64, 0x18, 0x18, 0x96, 0x50];

/// The sprites of a headlight (`traffic_light_sprite_offset`).
mod sprite {
    /// The red light.
    pub const RED: usize = 0;
    /// The green light.
    pub const GREEN: usize = 1;
    /// The amber light.
    pub const AMBER: usize = 2;
}

/// The model of the pole of a traffic light (`objects::traffic_light_hull_170`).
const HULL_MODEL: u16 = 170;

/// The model of the headlight of a traffic light
/// (`objects::traffic_light_lighting_255`).
const HEADLIGHT_MODEL: u16 = 255;

/// The distance of the headlight from the pole, in tiles
/// (`kFpThreeThirtySeconds`).
const HEADLIGHT_OFFSET: f32 = 6.0 / 32.0;

/// The height of the pole and of the headlight above the ground
/// (`kFpTwo`).
const LIGHT_HEIGHT: f32 = 2.0;

/// The headlight of one side of a traffic light.
pub(in crate::renderer) struct Headlight {
    /// The position in tiles.
    pub(in crate::renderer) x: f32,
    pub(in crate::renderer) y: f32,
    pub(in crate::renderer) z: f32,
    /// The rotation in degrees (0 = south, growing counter-clockwise).
    pub(in crate::renderer) rotation: f32,
    /// The three sprites: red, green and amber.
    sprites: Vec<StySprite>,
    /// The uploaded textures, one per sprite.
    textures: Vec<Option<egui::TextureHandle>>,
    /// The sprite that is shown now.
    frame: usize,
}

/// One traffic light of the map: the zone and the headlights of its sides.
pub struct TrafficLight {
    /// The headlight of the north side, when the side has a road.
    north: Option<Headlight>,
    /// The headlight of the south side.
    south: Option<Headlight>,
    /// The headlight of the west side.
    west: Option<Headlight>,
    /// The headlight of the east side.
    east: Option<Headlight>,
}

impl TrafficLight {
    /// The colour of the lights of the north and the south in a phase.
    fn set_north_south(&mut self, frame: usize) {
        for light in [&mut self.north, &mut self.south] {
            if let Some(light) = light.as_mut() {
                light.frame = frame;
            }
        }
    }

    /// The colour of the lights of the east and the west in a phase.
    fn set_east_west(&mut self, frame: usize) {
        for light in [&mut self.east, &mut self.west] {
            if let Some(light) = light.as_mut() {
                light.frame = frame;
            }
        }
    }

    /// The colours of the phase (`TrafficLight::UpdateLightsFromPhase_5C27A0`).
    ///
    /// A side keeps its colour while the other side has the green: the north
    /// and the south turn red and then stay red while the east and the west
    /// go through their green, amber and red.
    pub(in crate::renderer) fn set_phase(&mut self, phase: u8) {
        match phase {
            phase::NORTH_SOUTH_GREEN => self.set_north_south(sprite::GREEN),
            phase::NORTH_SOUTH_AMBER => self.set_north_south(sprite::AMBER),
            phase::NORTH_SOUTH_RED => self.set_north_south(sprite::RED),
            phase::EAST_WEST_GREEN => self.set_east_west(sprite::GREEN),
            phase::EAST_WEST_AMBER => self.set_east_west(sprite::AMBER),
            phase::EAST_WEST_RED => self.set_east_west(sprite::RED),
            _ => {}
        }
    }
}

impl MapRenderer {
    /// The traffic lights of the level.
    pub fn traffic_lights(&self) -> &[TrafficLight] {
        &self.traffic_lights
    }

    /// The traffic lights of the level: the zones of the type
    /// [`crate::map::TRAFFIC_LIGHT_ZONE_TYPE`].
    ///
    /// `TrafficLight::Init_5C1D00` looks at the four sides of the zone: a
    /// side with a road gets a pole and a headlight, a side without one gets
    /// nothing.
    pub fn set_traffic_lights(&mut self, zones: &[crate::map::GmpZone], map: &GmpMap) {
        self.traffic_lights = zones
            .iter()
            .filter(|zone| zone.zone_type == crate::map::TRAFFIC_LIGHT_ZONE_TYPE)
            .filter_map(|zone| self.build_traffic_light(zone, map))
            .collect();
    }

    /// The light of one zone, or `None` when no side of it has a road.
    #[allow(clippy::too_many_arguments)]
    fn build_traffic_light(
        &self,
        zone: &crate::map::GmpZone,
        map: &GmpMap,
    ) -> Option<TrafficLight> {
        let (x, y, w, h) = (zone.x as f32, zone.y as f32, zone.w as f32, zone.h as f32);
        let zpos = map.ground_z(x, y)?;
        let block_z = (zpos.floor() as i32) - 1;
        // `TrafficLight::Init_5C1D00`: the west side looks at the block
        // beyond the south-west corner, the east at the block beyond the
        // north-east one, the north above the middle and the south below it.
        let middle_y = y + (h / 2.0);
        let middle_x = x + (w / 2.0);
        let light = TrafficLight {
            west: self.headlight(
                map,
                (x as i32) - 1,
                (y + h - 1.0) as i32,
                block_z,
                x - 1.0 - HEADLIGHT_OFFSET,
                middle_y,
                zpos,
                270.0,
            ),
            east: self.headlight(
                map,
                (x + w) as i32,
                y as i32,
                block_z,
                x + w + 1.0 + HEADLIGHT_OFFSET,
                middle_y,
                zpos,
                90.0,
            ),
            north: self.headlight(
                map,
                x as i32,
                (y - 1.0) as i32,
                block_z,
                middle_x,
                y - 1.0 - HEADLIGHT_OFFSET,
                zpos,
                180.0,
            ),
            south: self.headlight(
                map,
                (x + w - 1.0) as i32,
                (y + h) as i32,
                block_z,
                middle_x,
                y + h + 1.0 + HEADLIGHT_OFFSET,
                zpos,
                0.0,
            ),
        };
        (light.north.is_some()
            || light.south.is_some()
            || light.west.is_some()
            || light.east.is_some())
        .then_some(light)
    }

    /// The headlight of a side of a crossroads, when the side has a road.
    #[allow(clippy::too_many_arguments)]
    fn headlight(
        &self,
        map: &GmpMap,
        road_x: i32,
        road_y: i32,
        road_z: i32,
        x: f32,
        y: f32,
        zpos: f32,
        rotation: f32,
    ) -> Option<Headlight> {
        let block = map.block_at(road_x, road_y, road_z)?;
        if block.block_type() != BlockType::Road {
            return None;
        }
        let sprites = self.code_object_sprites(HEADLIGHT_MODEL);
        if sprites.len() < 3 {
            return None;
        }
        let z = zpos + LIGHT_HEIGHT;
        Some(Headlight {
            x,
            y,
            z,
            rotation,
            sprites,
            textures: (0..3).map(|_| None).collect(),
            frame: sprite::GREEN,
        })
    }

    /// The phase of the traffic lights moves on (`TrafficLightsService_5C2950`).
    pub(super) fn service_traffic_lights(&mut self) {
        if self.traffic_light_timer == 0 {
            return;
        }
        self.traffic_light_timer -= 1;
        if self.traffic_light_timer > 0 {
            return;
        }
        self.traffic_light_phase += 1;
        if self.traffic_light_phase > phase::ALL_RED {
            self.traffic_light_phase = phase::NORTH_SOUTH_GREEN;
        }
        self.traffic_light_timer = PHASE_TIMERS
            .get(self.traffic_light_phase as usize)
            .copied()
            .unwrap_or(0);
        let phase = self.traffic_light_phase;
        for light in &mut self.traffic_lights {
            light.set_phase(phase);
        }
    }

    /// Draw the poles and the headlights of the traffic lights.
    pub(super) fn draw_traffic_lights(
        &mut self,
        ui: &mut egui::Ui,
        screen: egui::Rect,
        gmp_map: &GmpMap,
        layer: i32,
    ) {
        if self.traffic_lights.is_empty() {
            return;
        }
        let camera = self.camera;
        let screen_scale = self.screen_scale(screen.width());
        let hull = self.code_object_sprites(HULL_MODEL).into_iter().next();
        let mut hull_texture = None;
        for light in &mut self.traffic_lights {
            for headlight in [
                &mut light.west,
                &mut light.east,
                &mut light.north,
                &mut light.south,
            ] {
                let Some(headlight) = headlight.as_mut() else {
                    continue;
                };
                if sprite_layer(gmp_map, headlight.x, headlight.y, headlight.z) != layer {
                    continue;
                }
                let Some(sprite) = headlight.sprites.get(headlight.frame) else {
                    continue;
                };
                let width = sprite.width as usize;
                let height = sprite.height as usize;
                if width == 0 || height == 0 {
                    continue;
                }
                if headlight.textures.len() < headlight.sprites.len() {
                    headlight.textures = (0..headlight.sprites.len()).map(|_| None).collect();
                }
                let Some(slot) = headlight.textures.get_mut(headlight.frame) else {
                    continue;
                };
                if slot.is_none() {
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied([width, height], &sprite.pixels);
                    *slot = Some(ui.ctx().load_texture(
                        "traffic_light",
                        image,
                        egui::TextureOptions::NEAREST,
                    ));
                }
                let Some(texture) = slot.as_ref().map(|t| t.id()) else {
                    continue;
                };
                // The pole stands behind the headlight it belongs to.
                if let Some(hull) = hull.as_ref() {
                    if hull_texture.is_none() {
                        let image = egui::ColorImage::from_rgba_unmultiplied(
                            [hull.width as usize, hull.height as usize],
                            &hull.pixels,
                        );
                        hull_texture = Some(ui.ctx().load_texture(
                            "traffic_light_pole",
                            image,
                            egui::TextureOptions::NEAREST,
                        ));
                    }
                    if let Some(texture) = hull_texture.as_ref().map(|t| t.id()) {
                        let (dx, dy) = rotate_vector((Self::HULL_OFFSET, 0.0), headlight.rotation);
                        draw_flat_sprite(
                            ui,
                            screen,
                            &camera,
                            screen_scale,
                            texture,
                            hull,
                            headlight.x + dx,
                            headlight.y + dy,
                            headlight.z,
                            headlight.rotation,
                            1.0,
                        );
                    }
                }
                draw_flat_sprite(
                    ui,
                    screen,
                    &camera,
                    screen_scale,
                    texture,
                    sprite,
                    headlight.x,
                    headlight.y,
                    headlight.z,
                    headlight.rotation,
                    1.0,
                );
            }
        }
    }

    /// How far the pole stands behind its headlight (tiles).
    ///
    /// `TrafficLight::Init_5C1D00`: the pole stands one tile from the
    /// crossroads and the headlight a little in front of it, on the axis
    /// the light looks along.
    const HULL_OFFSET: f32 = 1.0 + HEADLIGHT_OFFSET;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phases of the lights are the ones of the engine
    /// (`TrafficLightsService_5C2950`), and they go round.
    #[test]
    fn the_phases_of_the_lights_go_round() {
        let mut timers = [0u8; 9];
        for (index, timer) in timers.iter_mut().enumerate() {
            *timer = PHASE_TIMERS[index];
        }
        assert_eq!(timers[phase::NORTH_SOUTH_GREEN as usize], 100);
        assert_eq!(timers[phase::NORTH_SOUTH_AMBER as usize], 24);
        assert_eq!(timers[phase::NORTH_SOUTH_RED as usize], 24);
        assert_eq!(timers[phase::EAST_WEST_GREEN as usize], 100);
        assert_eq!(timers[phase::EAST_WEST_AMBER as usize], 24);
        assert_eq!(timers[phase::EAST_WEST_RED as usize], 24);
        assert_eq!(timers[phase::PEDS_CROSSING as usize], 150);
        assert_eq!(timers[phase::ALL_RED as usize], 80);
    }

    /// A light serves the whole level: every light of the map takes the
    /// colour of the phase.
    ///
    /// The cycle of the engine goes north-south green, amber, red, then
    /// east-west green, amber, red, and the light of a side keeps its colour
    /// while the other side has its green.
    #[test]
    fn the_lights_of_the_level_share_the_phase() {
        let light = |frame: usize| Headlight {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            rotation: 0.0,
            sprites: Vec::new(),
            textures: Vec::new(),
            frame,
        };
        let mut traffic = TrafficLight {
            // `TrafficLight::Init_5C1D00`: the north and the south start
            // green, the east and the west red.
            north: Some(light(sprite::GREEN)),
            south: Some(light(sprite::GREEN)),
            west: Some(light(sprite::RED)),
            east: Some(light(sprite::RED)),
        };
        let frames = |traffic: &TrafficLight| -> [usize; 4] {
            [
                traffic.north.as_ref().unwrap().frame,
                traffic.south.as_ref().unwrap().frame,
                traffic.west.as_ref().unwrap().frame,
                traffic.east.as_ref().unwrap().frame,
            ]
        };
        // (north, south, west, east) in the order of the sprites: 0 red,
        // 1 green, 2 amber.
        let expected: [(u8, [usize; 4]); 6] = [
            (phase::NORTH_SOUTH_GREEN, [1, 1, 0, 0]),
            (phase::NORTH_SOUTH_AMBER, [2, 2, 0, 0]),
            (phase::NORTH_SOUTH_RED, [0, 0, 0, 0]),
            (phase::EAST_WEST_GREEN, [0, 0, 1, 1]),
            (phase::EAST_WEST_AMBER, [0, 0, 2, 2]),
            (phase::EAST_WEST_RED, [0, 0, 0, 0]),
        ];
        for (phase, want) in expected {
            traffic.set_phase(phase);
            assert_eq!(frames(&traffic), want, "the phase {phase}");
        }
        // The peds cross and the all-red phase keep the colours.
        traffic.set_phase(phase::EAST_WEST_GREEN);
        traffic.set_phase(phase::PEDS_CROSSING);
        assert_eq!(frames(&traffic), [0, 0, 1, 1], "the peds cross");
    }
}
