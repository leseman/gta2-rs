//! Face shading and the dynamic light grid.
//!
//! The engine shades every block face from the ambient level, the global
//! shading level and the static GMP lights.  `LightGrid` buckets the static
//! lights into a coarse grid so the per-face lookup stays cheap.

use super::*;

/// Static per-face brightness bytes produced by the engine's
/// `set_shading_lev_4E9DB0` for the default level 15.
///
/// The four values are the left/west, right/east, top/north and bottom/south
/// face shades; `lid` is indexed by the GMP lid's bits 10-11 (0 = normal,
/// 1-3 = increasing darkness).
#[derive(Debug, Clone, Copy)]
pub(super) struct FaceShading {
    pub(super) west: u8,
    pub(super) east: u8,
    pub(super) north: u8,
    pub(super) south: u8,
    pub(super) lid: [u8; 4],
    /// Diagonal wall facings 45/46/47/48 (`field_10`..`field_13`).
    pub(super) diag_up_left: u8,
    pub(super) diag_up_right: u8,
    pub(super) diag_down_left: u8,
    pub(super) diag_down_right: u8,
    /// Triangular diagonal cut faces 49/50/51/52 (`field_18`..`field_1B`).
    pub(super) tri_up_left: u8,
    pub(super) tri_up_right: u8,
    pub(super) tri_down_left: u8,
    pub(super) tri_down_right: u8,
}

impl FaceShading {
    /// Reproduce `MapRenderer::set_shading_lev_4E9DB0`.
    pub(super) fn from_level(level: u8) -> Self {
        let l = level as i32;
        let mid = (2 * l / 3) as u8;
        let base = (255 - 4 * l) as u8;
        let leva = (5 * (51 - l)) as u8;
        let top = base.wrapping_add(2 * mid);
        let v2_v6 = mid.wrapping_add(base);
        let lev_v6 = leva.wrapping_sub(mid);
        let lev_v6_2 = leva.wrapping_sub(2 * mid);
        Self {
            west: top,
            east: leva.wrapping_sub(3 * mid),
            north: lev_v6,
            south: base,
            // `GetColour_46B5E0` returns -1 (255) for lighting level 0.
            lid: [255, top, base, lev_v6],
            diag_up_left: base,
            diag_up_right: lev_v6_2,
            diag_down_left: v2_v6,
            diag_down_right: lev_v6,
            tri_up_left: v2_v6,
            tri_up_right: lev_v6,
            tri_down_left: top,
            tri_down_right: leva,
        }
    }
}

/// A dynamic light in the world: the engine's `Light` (`Light.hpp`), which
/// the engine registers in its `LightGrid` and submits to the renderer once
/// per frame for the visible area (`LightGrid::SubmitLightsInArea_4D6E50` ->
/// `pgbh_AddLight`, reG2 `Source/Light.cpp:122`).  The renderer shades every
/// block face with the lights around it, but only while the level is lit
/// (`MapRenderer.cpp:3701`: `if (zLayer == 0 && gLighting)`); there is no glow
/// sprite in the engine, and a halo quad at the height of an elevated light
/// would project onto the ground below it.
///
/// The engine creates them for the train cab's headlight
/// (`PublicTransport::SpawnTrainsFromStations_578860`:
/// `NewLight(94, 138, 2, 0xFF8000, 3, 255)` - orange, radius 3 tiles,
/// intensity 255 - attached two tiles ahead of the cab with
/// `PushAttachedSprite`), and a level script can create them too.  The
/// rebuild keeps them in [`MapRenderer::dynamic_lights`], rebuilt every tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::renderer) struct DynamicLight {
    /// The place in tiles.
    pub x: f32,
    pub y: f32,
    pub z: f32,
    /// Linear RGB colour, each channel 0..1 (the engine stores `0xRRGGBB`
    /// in `Light::mArgb`).
    pub color: [f32; 3],
    /// Radius in tiles (`Light::SetRadius`).
    pub radius: f32,
    /// Intensity 0..1 (the engine stores 0..255 in `Light::mIntensity`).
    pub intensity: f32,
}

impl DynamicLight {
    /// The light's contribution at a world position: the same falloff as a
    /// static map light (`Light::mIntensityRadius` over the radius).
    pub(super) fn contribution(&self, pos: [f32; 3]) -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        if self.radius <= 0.0 {
            return sum;
        }
        let dx = pos[0] - self.x;
        let dy = pos[1] - self.y;
        let dz = pos[2] - self.z;
        let d2 = dx * dx + dy * dy + dz * dz;
        if d2 > self.radius * self.radius {
            return sum;
        }
        let att = (self.radius - d2.sqrt()) / self.radius;
        if att <= 0.0 {
            return sum;
        }
        let k = att * self.intensity;
        sum[0] = self.color[0] * k;
        sum[1] = self.color[1] * k;
        sum[2] = self.color[2] * k;
        sum
    }
}

/// Spatial index for static map lights, matching the engine's 64x64 grid of
/// 4x4-tile buckets (`LightGrid`). A light is inserted into every bucket its
/// radius overlaps, so a vertex only has to inspect its own bucket.
pub(super) const LIGHT_GRID_DIM: usize = 64;

pub(super) const LIGHT_BUCKET_TILES: f32 = 4.0;

pub(super) struct LightGrid {
    pub(super) buckets: Vec<Vec<u32>>,
}

impl LightGrid {
    pub(super) fn empty() -> Self {
        Self {
            buckets: vec![Vec::new(); LIGHT_GRID_DIM * LIGHT_GRID_DIM],
        }
    }

    pub(super) fn new(lights: &[MapLight]) -> Self {
        let mut grid = Self::empty();
        for (idx, light) in lights.iter().enumerate() {
            if light.radius <= 0.0 {
                continue;
            }
            let x0 = ((light.x - light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            let x1 = ((light.x + light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            let y0 = ((light.y - light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            let y1 = ((light.y + light.radius) / LIGHT_BUCKET_TILES).floor() as i32;
            for by in y0.max(0)..=y1.min(LIGHT_GRID_DIM as i32 - 1) {
                for bx in x0.max(0)..=x1.min(LIGHT_GRID_DIM as i32 - 1) {
                    grid.buckets[by as usize * LIGHT_GRID_DIM + bx as usize].push(idx as u32);
                }
            }
        }
        grid
    }

    pub(super) fn query(&self, x: f32, y: f32) -> &[u32] {
        let bx = ((x / LIGHT_BUCKET_TILES).floor() as i32).clamp(0, LIGHT_GRID_DIM as i32 - 1);
        let by = ((y / LIGHT_BUCKET_TILES).floor() as i32).clamp(0, LIGHT_GRID_DIM as i32 - 1);
        &self.buckets[by as usize * LIGHT_GRID_DIM + bx as usize]
    }
}

impl MapRenderer {
    /// Sum the static point lights at a world position.
    pub(super) fn light_sum(&self, pos: [f32; 3]) -> [f32; 3] {
        let mut sum = [0.0f32; 3];
        for &idx in self.light_grid.query(pos[0], pos[1]) {
            let Some(light) = self.lights.get(idx as usize) else {
                continue;
            };
            let dx = pos[0] - light.x;
            let dy = pos[1] - light.y;
            let dz = pos[2] - light.z;
            let d2 = dx * dx + dy * dy + dz * dz;
            if d2 > light.radius * light.radius {
                continue;
            }
            let att = (light.radius - d2.sqrt()) / light.radius;
            if att <= 0.0 {
                continue;
            }
            let k = att * light.intensity;
            sum[0] += light.color[0] * k;
            sum[1] += light.color[1] * k;
            sum[2] += light.color[2] * k;
        }
        // The dynamic lights of the world (the train cab's headlight): the
        // engine submits them to the renderer with the static lights
        // (`LightGrid::SubmitLightsInArea`), so they shade the faces the
        // same way.  There are only a few, so a linear scan is enough.
        for light in &self.dynamic_lights {
            let c = light.contribution(pos);
            sum[0] += c[0];
            sum[1] += c[1];
            sum[2] += c[2];
        }
        sum
    }

    /// Per-vertex colour for a face with static shade byte `shade`.
    ///
    /// Noon: `texture * shade/255`.
    /// Dusk: `min(1, ambient + (shade/255)^2 * sum(light))`.
    /// The result is multiplied by `brightness` (default 1.0) for overall
    /// scene brightness adjustment.
    pub(super) fn shade_color(&self, shade: u8, pos: [f32; 3]) -> egui::Color32 {
        let shade = shade as f32 / 255.0;
        let brightness = self.brightness;
        if !self.lighting || self.ambient >= 1.0 {
            let v = (shade * brightness * 255.0).round().clamp(0.0, 255.0) as u8;
            return egui::Color32::from_rgb(v, v, v);
        }
        let sum = self.light_sum(pos);
        let mut rgb = [0u8; 3];
        for c in 0..3 {
            let v = self.ambient + shade * shade * sum[c];
            rgb[c] = (v.min(1.0) * brightness * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        egui::Color32::from_rgb(rgb[0], rgb[1], rgb[2])
    }
}
