//! The threatening peds of the engine (`gThreateningPedsList`).
//!
//! Every shot fired and every fast car on pavement or field puts its
//! ped on a global list (`Ped::AddThreateningPedToList_46FC70`, reG2
//! `Source/Ped.cpp:11797`); the list survives the tick of the shot plus
//! the next one (`PedManager::PedsService`, reG2
//! `Source/Char_Pool.cpp:656`).  A runner (`run_away_3` - the default
//! reaction of the street peds) whose closest listed ped is within
//! Chebyshev **4** tiles and is armed or in a car gets the flee
//! objective `flee_char_on_foot_till_safe_2` and runs away from it
//! (`Ped::Threat_Reaction_AI`, reG2 `Source/Ped.cpp:5547`); it is safe
//! again more than **6** tiles away (`Police.cpp:459`, `kFpFive`).
//!
//! The rebuild keeps the same shapes: a small list of threats with an
//! expiry, a nearest-threat query for the runner trigger in
//! [`MapRenderer::tick_peds`], and the fast-car scare
//! (`CarPhysics::ScarePedsOnDrivingFast_559C30`, reG2
//! `Source/CarPhysics.cpp:448`: a car with a driver on pavement or
//! field faster than `FastCarMinVelocity` puts its driver on the list).
//!
//! **Rebuild simplifications**: the threat is a place, not a ped - the
//! fleeing ped runs from the place of the shot instead of tracking the
//! shooter; the engine's horn clause is left out.

use super::*;

/// The window of a threat, in logic ticks: the list of the engine
/// survives the tick of the shot plus the next one.
pub(in crate::renderer) const THREAT_WINDOW: u32 = 2;

/// The range at which a runner notices a threat, in tiles
/// (Chebyshev; `Ped.cpp:5553`).
pub(in crate::renderer) const THREAT_RANGE: f32 = 4.0;

/// The distance at which a fleeing runner is safe again, in tiles
/// (Chebyshev; `Police.cpp:459`, `kFpFive_6FECFC`).
pub(in crate::renderer) const THREAT_SAFE_DISTANCE: f32 = 6.0;

/// The speed above which a car scares the peds around it, in tiles per
/// logic tick (`FastCarMinVelocity = Fix16(0x1EB)` is the squared
/// speed, reG2 `Source/CarPhysics.cpp:91`, so the square root is
/// about 0.087).
pub(in crate::renderer) const FAST_CAR_MIN_SPEED: f32 = 0.0866;

/// The flee voice a bullet of this model triggers: the gun family
/// (pistol, SMG, shotgun, rocket) is 3, the other weapons
/// (flamethrower, grenade, molotov) are 2
/// (`Ped.cpp:5560`: the threat "has a gun" vs "melee/other weapon").
pub(in crate::renderer) fn bullet_threat_voice(model: u16) -> u8 {
    use crate::weapons::bullet;
    match model {
        bullet::FLAMETHROWER | bullet::GRENADE | bullet::MOVING_MOLOTOV => 2,
        _ => 3,
    }
}

/// The closest active threat within `range` tiles (Chebyshev) of a
/// place - the scan the runner branch of `Ped::Threat_Reaction_AI`
/// does (`Ped.cpp:5553`).  `now` is the current logic tick; a threat
/// is active while its `until` is beyond it.
pub(in crate::renderer) fn nearest_threat(
    threats: &[Threat],
    now: u32,
    x: f32,
    y: f32,
    range: f32,
) -> Option<&Threat> {
    threats
        .iter()
        .filter(|threat| threat.until > now)
        .filter(|threat| (threat.x - x).abs().max((threat.y - y).abs()) <= range)
        .min_by(|a, b| {
            let da = (a.x - x).abs().max((a.y - y).abs());
            let db = (b.x - x).abs().max((b.y - y).abs());
            da.total_cmp(&db)
        })
}

/// A ped the street peds run from: a shot fired or a fast car, at a
/// place, with the flee voice it triggers.
#[derive(Debug, Clone, Copy)]
pub(in crate::renderer) struct Threat {
    /// The place of the threat in tiles.
    pub(in crate::renderer) x: f32,
    pub(in crate::renderer) y: f32,
    /// The flee voice of the threat: 1 = a car, 2 = another weapon,
    /// 3 = a gun (`Ped.cpp:5560`).
    pub(in crate::renderer) voice: u8,
    /// The logic tick the threat expires at.
    pub(in crate::renderer) until: u32,
}

impl MapRenderer {
    /// Put a ped on the list of the threatening peds
    /// (`Ped::AddThreateningPedToList_46FC70`).
    pub(in crate::renderer) fn add_threat(&mut self, x: f32, y: f32, voice: u8) {
        self.threats.push(Threat {
            x,
            y,
            voice,
            until: self.logic_ticks.saturating_add(THREAT_WINDOW),
        });
    }

    /// Drop the threats that expired.
    pub(in crate::renderer) fn expire_threats(&mut self) {
        self.threats
            .retain(|threat| threat.until > self.logic_ticks);
    }
}

/// `CarPhysics::ScarePedsOnDrivingFast_559C30` (reG2
/// `Source/CarPhysics.cpp:448`): does a car with a driver that drives
/// on pavement or field faster than `FastCarMinVelocity` put its
/// driver on the list of the threatening peds, so the street peds run
/// from it?  The block under the car decides: a road does not scare
/// (cars belong there), pavement and field do.
pub(in crate::renderer) fn car_scares_peds(
    map: &GmpMap,
    x: f32,
    y: f32,
    z: f32,
    speed: f32,
    driven: bool,
) -> bool {
    if !driven || speed <= FAST_CAR_MIN_SPEED {
        return false;
    }
    let level = (z - 1.0).floor() as i32;
    map.block_at(x.floor() as i32, y.floor() as i32, level)
        .is_some_and(|block| matches!(block.block_type(), BlockType::Pavement | BlockType::Field))
}
