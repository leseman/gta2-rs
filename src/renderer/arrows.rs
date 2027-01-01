//! The guidance arrows of the HUD (`Hud_Arrow`, `Hud_Arrow_7C_Array`,
//! reG2 `Source/Hud.hpp:378-647`, `Source/Hud.cpp:624-1408`).
//!
//! The engine keeps 17 arrows. Three things allocate them:
//!
//! * **gang phones**: placing a phone object of the models 176..=181 calls
//!   `place_gang_phone`, which finds the gang zone at the phone, derives
//!   the phone colour from the model (yellow 1, red 2, green 3) and the
//!   minimum respect for it (`GetMinRespectForPhoneType`: 40, 80 and -19 -
//!   the engine's 237 stored in a signed `char`), and aims the gang's
//!   arrow at up to two phones of that colour;
//! * **gang info phones**: `SET_GANG_INFO` with a kill-respect change
//!   allocates an arrow at the gang's info-phone position
//!   (`SetNewGangArrow`), suppressed while the gang has a mission-phone
//!   arrow;
//! * **the script**: `POINT_ARROW_AT`/`POINT_ARROW_3D`/`ARROW_COLOUR`/
//!   `REMOVE_ARROW` (the VM queues them, `apply_arrow_commands`).
//!
//! An arrow is serviced every tick (`Hud_Arrow::Service`): its targets'
//	aimed positions are resolved, the visibility rules of
//! `CheckVisibility` run (gang arrows hidden on a mission, out of the
//! gang's territory or under the respect gate; only one gang arrow with
//! its target on screen shows), and its place is eased around the player
//! (`UpdateScreenPos`: on the ray to the target a quarter tile short of
//! it when the target is on screen, on a ring at the slot's minimum
//! radius otherwise, concentric per slot).  `DrawArrow` draws the base
//! user sprite rotated toward the target, with the phone-colour overlay
//! sprite (8/10/9) for the gang phone colours.
//!
//! The rebuild deviations, documented where they bite: a third phone for
//! a gang and colour is dropped instead of the engine's fatal error, a
//! full pool drops the allocation instead of dereferencing null, the
//! colour-5 remap-palette flicker of the level-end arrows is not
//! modelled (there is no user-remap palette in the rebuild)).

use super::*;

/// The arrows of the pool (`Hud_Arrow_7C_Array::mArray[17]`).
pub(super) const MAX_HUD_ARROWS: usize = 17;

/// The base speed the arrow radius eases at (`kArrowBaseRepositionSpeed`).
const ARROW_BASE_SPEED: f32 = 0.0625;
/// The fastest ease (`kArrowMaxRepositionSpeed`).
const ARROW_MAX_SPEED: f32 = 0.1875;
/// The growth of the ease speed per tick (`kArrowRepositionAccel`).
const ARROW_ACCEL: f32 = 0.015625;
/// The offset inside every minimum radius (`kArrowRadiusOffset`).
const ARROW_RADIUS_OFFSET: f32 = 0.4375;
/// The radius step between two slots (`kArrowMinRadiusStep`).
const ARROW_MIN_RADIUS_STEP: f32 = 0.015625;
/// How far short of an on-screen target the arrow sits (`kFpQuarter`).
const ARROW_TARGET_SHORTEN: f32 = 0.25;
/// The frames a two-phone arrow stays on one phone before swapping
/// (`mTargetSwapTimer = 20`).
const PHONE_SWAP_FRAMES: u8 = 20;

/// What one trace of an arrow points at (`ArrowTargetType`): the entity
/// is named by its script variable (the base-pointer index of its
/// declaring command), resolved to a position every tick; a coordinate
/// and an info phone are fixed aims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum ArrowTargetKind {
    /// `Nothing_0`.
    #[default]
    None,
    /// `XYZ_Coord_1`: a fixed aim.
    Coord,
    /// `InfoPhone_5`: a gang's info-phone position (a fixed aim).
    InfoPhone,
    /// `Object_4`: the script object at the variable.
    Object(usize),
    /// `Car_3`: the parked car at the variable.
    Car(usize),
    /// `Ped_2`: the ped at the variable.
    Ped(usize),
}

/// One target slot of an arrow (`ArrowTrace`): what it points at, the
/// awaited position resolved this tick, and whether that position is on
/// screen (`mbIsTargetVisible`).
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ArrowTraceState {
    kind: ArrowTargetKind,
    /// The aim in tiles (`mAimX/Y/Z`): read by the minimap
    /// (`renderer/minimap.rs` draws the phones and targets).
    pub(super) aim: (f32, f32, f32),
    on_screen: bool,
}

impl ArrowTraceState {
    fn fixed(kind: ArrowTargetKind, aim: (f32, f32, f32)) -> Self {
        Self {
            kind,
            aim,
            on_screen: false,
        }
    }

    pub(super) fn has_target(&self) -> bool {
        self.kind != ArrowTargetKind::None
    }
}

/// One arrow of the pool (`Hud_Arrow`).
#[derive(Debug, Clone)]
pub(super) struct HudArrow {
    /// `mGangInfo.mInUse`: the slot is allocated (targets may be gone -
    /// `REMOVE_ARROW` clears them but keeps the slot, like the engine).
    /// Read by the minimap (`renderer/minimap.rs`).
    pub(super) in_use: bool,
    /// `mTargets.mArrowColour`: 1 yellow, 2 red, 3 green (the gang phone
    /// colours), 4 the default, 5 the flashing level-end arrow.
    pub(super) colour: i32,
    /// `mTargets.mArrowSprtIdx`: the base user sprite (the gang's arrow
    /// colour for gang arrows, 0 for script arrows).
    sprite_idx: u16,
    /// `mTargets.mGangInfo.mGang`: the pool index of the gang, for the
    /// gang phone and info-phone arrows.
    pub(super) gang: Option<usize>,
    /// `mTargets.mGangInfo.mMinRespect`: the respect the phone colour
    /// needs (signed, like the engine's `char`).
    pub(super) min_respect: i32,
    pub(super) primary: ArrowTraceState,
    pub(super) secondary: ArrowTraceState,
    /// Whether the secondary trace drives the arrow (`mCurrTarget`).
    current_is_secondary: bool,
    swap_timer: u8,
    /// `mRadiusPos`: the current radius of the arrow around the player.
    radius_pos: f32,
    /// `mMinRadiusPos`: the ring radius off screen (`AllocArrow`:
    /// `0.4375 + 0.015625 * (16 - slot)`).
    min_radius_pos: f32,
    reposition_speed: f32,
    /// The rotation the sprite is drawn with, in degrees: 0 points the
    /// sprite (which points up) at the top of the screen.
    rotation_deg: f32,
    /// `mScreenPosX/Y` of the last service.
    screen_pos: (f32, f32),
    /// `mGangInfo.mIsVisible`, the output of `CheckVisibility`.
    pub(super) visible: bool,
}

impl Default for HudArrow {
    fn default() -> Self {
        Self {
            in_use: false,
            colour: 4,
            sprite_idx: 0,
            gang: None,
            min_respect: 0,
            primary: ArrowTraceState::default(),
            secondary: ArrowTraceState::default(),
            current_is_secondary: false,
            swap_timer: 0,
            radius_pos: 0.0,
            min_radius_pos: 0.0,
            reposition_speed: ARROW_BASE_SPEED,
            rotation_deg: 0.0,
            screen_pos: (0.0, 0.0),
            visible: false,
        }
    }
}

impl HudArrow {
    pub(super) fn has_target(&self) -> bool {
        self.primary.has_target() || self.secondary.has_target()
    }

    /// The output of the last `CheckVisibility`.
    #[cfg(test)]
    pub(super) fn is_visible(&self) -> bool {
        self.visible
    }

    /// The pool index of the arrow's gang, when it is a gang arrow.
    #[cfg(test)]
    pub(super) fn gang_of(&self) -> Option<usize> {
        self.gang
    }

    /// `mArrowColour`.
    #[cfg(test)]
    pub(super) fn colour_of(&self) -> i32 {
        self.colour
    }

    /// The screen place of the last service.
    #[cfg(test)]
    pub(super) fn screen_pos_of(&self) -> (f32, f32) {
        self.screen_pos
    }

    fn current(&self) -> &ArrowTraceState {
        if self.current_is_secondary {
            &self.secondary
        } else {
            &self.primary
        }
    }

    pub(super) fn current_is_info_phone(&self) -> bool {
        self.current().kind == ArrowTargetKind::InfoPhone
    }

    /// The current aim (already resolved this tick).
    fn aim(&self) -> (f32, f32, f32) {
        self.current().aim
    }
}

/// The colour of a phone from its model (`GetPhoneTypeFromObjModel`):
/// 1 yellow, 2 red, 3 green.
fn phone_type_of(model: u16) -> i32 {
    match model {
        178 | 179 => 1,
        176 | 177 => 2,
        180 | 181 => 3,
        _ => 0,
    }
}

/// The minimum respect of a phone colour (`GetMinRespectForPhoneType`,
/// stored in the engine's signed `char mMinRespect`): yellow 40, red 80,
/// and green's 237 wraps to -19 - a green phone arrow is hidden only
/// under -19 of respect.
fn min_respect_of(phone_type: i32) -> i32 {
    match phone_type {
        1 => 40,
        2 => 80,
        3 => 237u8 as i8 as i32,
        _ => 0,
    }
}

/// The 17 free arrows of the pool, fresh (`Hud_Arrow_7C_Array`).
pub(super) fn fresh_hud_arrows() -> Vec<HudArrow> {
    (0..MAX_HUD_ARROWS).map(|_| HudArrow::default()).collect()
}

impl MapRenderer {
    /// Allocate an arrow slot (`AllocArrow`): `Reset` (colour 4, sprite 0,
    /// no gang) and the slot's minimum radius.  `None` when the pool is
    /// full (the engine dereferences the null there; the rebuild drops
    /// the allocation).
    fn alloc_hud_arrow(&mut self) -> Option<usize> {
        let idx = self.hud_arrows.iter().position(|a| !a.in_use)?;
        let arrow = &mut self.hud_arrows[idx];
        *arrow = HudArrow::default();
        arrow.in_use = true;
        arrow.min_radius_pos = ARROW_RADIUS_OFFSET + ARROW_MIN_RADIUS_STEP * (16 - idx) as f32;
        Some(idx)
    }

    /// The slot of a script arrow variable, allocated on first use
    /// (`mArrow` of the variable's slot, lazily `AllocArrow`).
    fn script_arrow_slot(&mut self, var: u16) -> Option<usize> {
        if let Some(&slot) = self.script_arrow_slots.get(&var) {
            return Some(slot);
        }
        let slot = self.alloc_hud_arrow()?;
        self.script_arrow_slots.insert(var, slot);
        Some(slot)
    }

    /// Apply the script arrow commands the VM queued this tick
    /// (`POINT_ARROW_AT`/`POINT_ARROW_3D`/`ARROW_COLOUR`/`REMOVE_ARROW`).
    pub(super) fn apply_arrow_commands(&mut self, commands: Vec<crate::script::ArrowCommand>) {
        use crate::script::{ArrowCommand, ArrowTarget};
        for command in commands {
            match command {
                ArrowCommand::Ensure(var) => {
                    self.script_arrow_slot(var);
                }
                ArrowCommand::Point { var, target } => {
                    if let Some(slot) = self.script_arrow_slot(var) {
                        let trace = match target {
                            ArrowTarget::Coord(x, y, z) => {
                                ArrowTraceState::fixed(ArrowTargetKind::Coord, (x, y, z))
                            }
                            ArrowTarget::Car(v) => ArrowTraceState {
                                kind: ArrowTargetKind::Car(v as usize),
                                ..Default::default()
                            },
                            ArrowTarget::Object(v) => ArrowTraceState {
                                kind: ArrowTargetKind::Object(v as usize),
                                ..Default::default()
                            },
                            ArrowTarget::Ped(v) => ArrowTraceState {
                                kind: ArrowTargetKind::Ped(v as usize),
                                ..Default::default()
                            },
                        };
                        self.hud_arrows[slot].primary = trace;
                    }
                }
                ArrowCommand::Colour { var, colour } => {
                    if let Some(slot) = self.script_arrow_slot(var) {
                        self.hud_arrows[slot].colour = colour as i32;
                    }
                }
                ArrowCommand::Remove(var) => {
                    if let Some(&slot) = self.script_arrow_slots.get(&var) {
                        let arrow = &mut self.hud_arrows[slot];
                        arrow.primary.kind = ArrowTargetKind::None;
                        arrow.secondary.kind = ArrowTargetKind::None;
                    }
                }
            }
        }
    }

    /// `Hud_Arrow_7C_Array::place_gang_phone` for one phone object: the
    /// gang of its zone, its colour from the model, the second phone of
    /// a gang and colour rides the existing arrow as its secondary
    /// target.  Outside every gang zone the phone is skipped (the
    /// engine's fatal error), a third phone of the colour is dropped
    /// (its second).
    pub(super) fn place_one_gang_phone(
        &mut self,
        var: usize,
        model: u16,
        x: f32,
        y: f32,
        map: &GmpMap,
    ) {
        let Some(gang_name) = self
            .gangs
            .at(map, x as i32, y as i32)
            .map(|g| g.name.clone())
        else {
            return;
        };
        let Some(gang_idx) = self.gangs.all().iter().position(|g| g.name == gang_name) else {
            return;
        };
        let sprite_idx = self.gangs.all()[gang_idx].arrow_colour;
        let phone_type = phone_type_of(model);
        let existing = (0..self.hud_arrows.len()).find(|&i| {
            let a = &self.hud_arrows[i];
            a.in_use && a.gang == Some(gang_idx) && a.colour == phone_type && a.has_target()
        });
        match existing {
            Some(slot) => {
                if !self.hud_arrows[slot].secondary.has_target() {
                    self.hud_arrows[slot].secondary = ArrowTraceState {
                        kind: ArrowTargetKind::Object(var),
                        ..Default::default()
                    };
                }
            }
            None => {
                if let Some(slot) = self.alloc_hud_arrow() {
                    let arrow = &mut self.hud_arrows[slot];
                    arrow.primary = ArrowTraceState {
                        kind: ArrowTargetKind::Object(var),
                        ..Default::default()
                    };
                    arrow.colour = phone_type;
                    arrow.gang = Some(gang_idx);
                    arrow.min_respect = min_respect_of(phone_type);
                    arrow.sprite_idx = sprite_idx as u16;
                }
            }
        }
    }

    /// Place the automatic gang arrows (`place_gang_phone` for the placed
    /// phones, `SetNewGangArrow` for the gangs with a kill-respect change
    /// (the declaration pass of the engine, in the rebuild's own order:
    /// the phones in their script order, then the info phones in pool
    /// order).  Once per level; a phone outside every gang zone is
    /// skipped (the engine's fatal error), and a third phone of a gang
    /// and colour is dropped (its second fatal error).
    pub fn place_automatic_arrows(&mut self, map: &GmpMap) {
        if self.gang_arrows_placed {
            return;
        }
        let phones: Vec<(usize, u16, f32, f32)> = self
            .script_objects
            .iter()
            .filter(|o| (176..=181).contains(&o.model))
            .map(|o| (o.var_index, o.model, o.x, o.y))
            .collect();
        for (var, model, x, y) in phones {
            self.place_one_gang_phone(var, model, x, y, map);
        }
        let infos: Vec<(usize, u8, (f32, f32, f32))> = self
            .gangs
            .all()
            .iter()
            .enumerate()
            .map(|(i, g)| (i, g.arrow_colour, g.info_phone))
            .filter(|&(i, _, _)| self.gangs.all()[i].kill_respect != 0)
            .collect();
        for (gang_idx, sprite_idx, (x, y, z)) in infos {
            let z = if z == 255.0 {
                map.ground_z(x, y).unwrap_or(2.0)
            } else {
                z
            };
            if let Some(slot) = self.alloc_hud_arrow() {
                let arrow = &mut self.hud_arrows[slot];
                arrow.primary = ArrowTraceState::fixed(ArrowTargetKind::InfoPhone, (x, y, z));
                arrow.gang = Some(gang_idx);
                arrow.min_respect = 0;
                arrow.sprite_idx = sprite_idx as u16;
            }
        }
        self.gang_arrows_placed = true;
    }

    /// Place the automatic arrows once the gangs are in (the game places
    /// them at load; a renderer whose gangs arrive later places them on
    /// the first tick).
    fn ensure_automatic_arrows(&mut self, map: &GmpMap) {
        if !self.gang_arrows_placed && !self.gangs.all().is_empty() {
            self.place_automatic_arrows(map);
        }
    }

    /// `Hud_Arrow_7C_Array::UpdateArrows`: find the one gang arrow whose
    /// current target was on screen last frame, service every arrow with
    /// a target, then clear the orphaned info-phone arrows if a phone
    /// died this tick.
    pub(super) fn service_hud_arrows(&mut self, map: &GmpMap) {
        self.ensure_automatic_arrows(map);
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (px, py, pz) = (player.x, player.y, player.z);
        let in_car = player.car_index().is_some();
        let on_mission = self.is_on_mission();
        // The gang of the player's territory (`get_gang_curr_location`),
        // nulled inside an arrow-blocker zone.
        let curr_gang: Option<String> = if map
            .zone_of_type_at(px as i32, py as i32, crate::map::ARROW_BLOCKER_ZONE_TYPE)
            .is_some()
        {
            None
        } else {
            self.gangs
                .at(map, px as i32, py as i32)
                .map(|g| g.name.clone())
        };
        let visible_gang_arrow = self.find_visible_gang_arrow();
        for idx in 0..self.hud_arrows.len() {
            if !self.hud_arrows[idx].has_target() {
                continue;
            }
            self.service_arrow(
                idx,
                px,
                py,
                pz,
                in_car,
                on_mission,
                curr_gang.as_deref(),
                visible_gang_arrow,
            );
        }
        if self.arrow_check_info_phones {
            self.clear_orphan_info_arrows();
            self.arrow_check_info_phones = false;
        }
    }

    /// The lowest slot that may show as the visible gang arrow
    /// (`FindVisibleGangArrow`, on last frame's `mbIsTargetVisible`).
    fn find_visible_gang_arrow(&self) -> Option<usize> {
        (0..self.hud_arrows.len()).find(|&i| {
            let a = &self.hud_arrows[i];
            a.has_target() && a.gang.is_some() && a.current().on_screen
        })
    }

    /// `Hud_Arrow::Service`: resolve the targets, swap between two live
    /// phones, test the visibility, and ease the place.
    #[allow(clippy::too_many_arguments)]
    fn service_arrow(
        &mut self,
        idx: usize,
        px: f32,
        py: f32,
        pz: f32,
        in_car: bool,
        on_mission: bool,
        curr_gang: Option<&str>,
        visible_gang_arrow: Option<usize>,
    ) {
        self.resolve_trace(idx, false);
        self.resolve_trace(idx, true);
        // A current trace that lost its target swaps to the other one
        // (`UpdateTargets`); both gone leaves the visibility untouched.
        if !self.hud_arrows[idx].current().has_target() {
            self.hud_arrows[idx].current_is_secondary = !self.hud_arrows[idx].current_is_secondary;
            if !self.hud_arrows[idx].current().has_target() {
                return;
            }
        }
        // Two live phones both on screen: alternate every 20 frames,
        // keeping the shortfall of the radius (`UpdateTargets`).
        {
            let arrow = &self.hud_arrows[idx];
            let both_visible = arrow.primary.has_target()
                && arrow.secondary.has_target()
                && arrow.primary.on_screen
                && arrow.secondary.on_screen;
            if both_visible {
                if arrow.swap_timer > 0 {
                    self.hud_arrows[idx].swap_timer -= 1;
                } else {
                    let (cx, cy, _) = arrow.aim();
                    let distance_1 =
                        ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - arrow.radius_pos;
                    self.hud_arrows[idx].current_is_secondary =
                        !self.hud_arrows[idx].current_is_secondary;
                    let (nx, ny, _) = self.hud_arrows[idx].aim();
                    let distance_2 = ((px - nx).powi(2) + (py - ny).powi(2)).sqrt();
                    let arrow = &mut self.hud_arrows[idx];
                    arrow.radius_pos = distance_2 - distance_1;
                    arrow.swap_timer = PHONE_SWAP_FRAMES;
                }
            }
        }
        let visible = self.arrow_visible(idx, on_mission, curr_gang, visible_gang_arrow);
        self.hud_arrows[idx].visible = visible;
        if visible {
            self.update_arrow_screen_pos(idx, px, py, pz, in_car);
        }
    }

    /// `ArrowTrace::UpdateAimCoordinates` for one trace: entity targets
    /// follow their entity (a dead phone - model 174 - or a vanished
    /// object clears the trace and flags the info-phone orphan sweep; a
    /// ped target resolves to nothing until Phase 5 spawns script peds);
    /// fixed aims stay, and the on-screen flag is recomputed.
    fn resolve_trace(&mut self, idx: usize, secondary: bool) {
        let kind = if secondary {
            self.hud_arrows[idx].secondary.kind
        } else {
            self.hud_arrows[idx].primary.kind
        };
        // Resolve the aim first (the reads borrow the renderer); a dead
        // phone clears the trace and flags the orphan sweep.
        let mut dead_phone = false;
        let resolved: Option<(f32, f32, f32)> = match kind {
            ArrowTargetKind::None => return,
            ArrowTargetKind::Coord | ArrowTargetKind::InfoPhone => {
                let trace = if secondary {
                    &self.hud_arrows[idx].secondary
                } else {
                    &self.hud_arrows[idx].primary
                };
                Some(trace.aim)
            }
            ArrowTargetKind::Object(var) => {
                match self
                    .script_objects
                    .iter()
                    .find(|o| o.var_index == var && o.model != 174)
                {
                    Some(object) => Some((object.x, object.y, object.z)),
                    None => {
                        dead_phone = true;
                        None
                    }
                }
            }
            ArrowTargetKind::Car(var) => self
                .parked_cars
                .iter()
                .find(|c| c.var_index == var)
                .map(|car| (car.x, car.y, car.z)),
            ArrowTargetKind::Ped(var) => self
                .peds
                .iter()
                .find(|p| p.var_index == var && p.health > 0)
                .map(|p| (p.x, p.y, p.z)),
        };
        let on_screen = resolved.is_some_and(|(x, y, z)| self.point_on_screen(x, y, z));
        let trace = if secondary {
            &mut self.hud_arrows[idx].secondary
        } else {
            &mut self.hud_arrows[idx].primary
        };
        match resolved {
            Some(pos) => trace.aim = pos,
            None => trace.kind = ArrowTargetKind::None,
        }
        trace.on_screen = on_screen;
        if dead_phone {
            self.arrow_check_info_phones = true;
        }
    }

    /// `Hud_Arrow::CheckVisibility`: script arrows always show; gang
    /// arrows hide on a mission, a phone arrow only in its gang's
    /// territory with its respect met and as the one visible gang arrow,
    /// and an info-phone arrow only when no mission-phone arrow of the
    /// relevant gang shows.
    fn arrow_visible(
        &self,
        idx: usize,
        on_mission: bool,
        curr_gang: Option<&str>,
        visible_gang_arrow: Option<usize>,
    ) -> bool {
        let arrow = &self.hud_arrows[idx];
        let Some(gang_idx) = arrow.gang else {
            return true;
        };
        if on_mission {
            return false;
        }
        let gang = &self.gangs.all()[gang_idx];
        if arrow.current_is_info_phone() {
            if curr_gang == Some(gang.name.as_str())
                && self.other_visible_arrow_in_gang(idx, gang_idx)
            {
                return false;
            }
            if let Some(curr) = curr_gang {
                if curr != gang.name && self.any_mission_phone_arrow_for(curr) {
                    return false;
                }
            }
            return true;
        }
        if curr_gang != Some(gang.name.as_str()) {
            return false;
        }
        if (gang.respect as i32) < arrow.min_respect {
            return false;
        }
        if visible_gang_arrow.is_some() && visible_gang_arrow != Some(idx) {
            return false;
        }
        true
    }

    /// Any other visible arrow of the same gang
    /// (`IsThereAnyOtherArrowsInSameGang`).
    fn other_visible_arrow_in_gang(&self, idx: usize, gang_idx: usize) -> bool {
        self.hud_arrows.iter().enumerate().any(|(i, a)| {
            i != idx && a.in_use && a.has_target() && a.visible && a.gang == Some(gang_idx)
        })
    }

    /// Any mission-phone arrow (a gang arrow not aimed at an info phone)
    /// for the named gang (`IsThereAnyMissionPhoneArrowForGang`).
    fn any_mission_phone_arrow_for(&self, gang_name: &str) -> bool {
        self.hud_arrows.iter().any(|a| {
            a.has_target()
                && a.gang
                    .is_some_and(|gi| self.gangs.all()[gi].name == gang_name)
                && !a.current_is_info_phone()
        })
    }

    /// `ClearOrphanInfoPhoneArrows`: an info-phone arrow whose gang has
    /// no mission-phone arrow left loses its targets (its phone died).
    fn clear_orphan_info_arrows(&mut self) {
        let orphan_gangs: Vec<usize> = self
            .hud_arrows
            .iter()
            .filter(|a| {
                a.has_target()
                    && a.gang.is_some()
                    && a.current_is_info_phone()
                    && !self.any_mission_phone_arrow_for(&self.gangs.all()[a.gang.unwrap()].name)
            })
            .filter_map(|a| a.gang)
            .collect();
        for arrow in self.hud_arrows.iter_mut() {
            if arrow.gang.is_some_and(|g| orphan_gangs.contains(&g))
                && arrow.current_is_info_phone()
            {
                arrow.primary.kind = ArrowTargetKind::None;
                arrow.secondary.kind = ArrowTargetKind::None;
            }
        }
    }

    /// `Hud_Arrow::UpdateScreenPos`: the rotation toward the aim, and
    /// the radius eased to a quarter tile short of an on-screen target
    /// or to the slot's ring radius (wider in a car) off screen; the
    /// place is the player plus that radius toward the aim, projected.
    fn update_arrow_screen_pos(&mut self, idx: usize, px: f32, py: f32, pz: f32, in_car: bool) {
        let arrow = &self.hud_arrows[idx];
        let (ax, ay, az) = arrow.aim();
        let dx = ax - px;
        let dy = ay - py;
        let distance = dx.hypot(dy);
        let (dir_x, dir_y) = if distance > 0.0 {
            (dx / distance, dy / distance)
        } else {
            (0.0, -1.0)
        };
        let on_screen = arrow.current().on_screen;
        let intended = if on_screen {
            (distance - ARROW_TARGET_SHORTEN).max(0.0)
        } else {
            arrow.min_radius_pos + if in_car { ARROW_RADIUS_OFFSET } else { 0.0 }
        };
        let radius = {
            let arrow = &mut self.hud_arrows[idx];
            arrow.rotation_deg = dir_x.atan2(-dir_y).to_degrees();
            if arrow.radius_pos > intended {
                arrow.radius_pos -= arrow.reposition_speed;
                if arrow.radius_pos <= intended {
                    arrow.radius_pos = intended;
                    arrow.reposition_speed = ARROW_BASE_SPEED;
                } else if arrow.reposition_speed < ARROW_MAX_SPEED {
                    arrow.reposition_speed += ARROW_ACCEL;
                }
            } else if arrow.radius_pos < intended {
                arrow.radius_pos += arrow.reposition_speed;
                if arrow.radius_pos >= intended {
                    arrow.radius_pos = intended;
                    arrow.reposition_speed = ARROW_BASE_SPEED;
                } else if arrow.reposition_speed < ARROW_MAX_SPEED {
                    arrow.reposition_speed += ARROW_ACCEL;
                }
            } else {
                arrow.reposition_speed = ARROW_BASE_SPEED;
            }
            arrow.radius_pos
        };
        let wx = px + dir_x * radius;
        let wy = py + dir_y * radius;
        let wz = if distance > 0.0 && !on_screen {
            pz + (radius / distance) * (az - pz)
        } else {
            az
        };
        let screen = self.screen_rect;
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return;
        }
        let cam_height = self.camera.depth + 8.0;
        let depth = (cam_height - wz).max(0.001);
        let scale = self.screen_scale(screen.width()) / depth;
        let center = screen.center();
        let (center_x, center_y) = (self.camera.center_x, self.camera.center_y);
        self.hud_arrows[idx].screen_pos = (
            (wx - center_x) * scale + center.x,
            (wy - center_y) * scale + center.y,
        );
    }

    /// Draw the serviced arrows (`Hud_Arrow_7C_Array::DrawArrows`): the
    /// base sprite rotated toward its target, then the phone-colour
    /// overlay (yellow 8, red 10, green 9) for the phone colours.  The
    /// level-end flash of colour 5 (the remap palette flicker) is not
    /// modelled - the base sprite is drawn plain.
    pub fn draw_hud_arrows(&mut self, ui: &mut egui::Ui) {
        let screen = self.screen_rect();
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return;
        }
        let painter = ui.painter_at(screen);
        let draws: Vec<(u16, (f32, f32), f32, i32)> = self
            .hud_arrows
            .iter()
            .filter(|a| a.in_use && a.has_target() && a.visible)
            .map(|a| (a.sprite_idx, a.screen_pos, a.rotation_deg, a.colour))
            .collect();
        for (sprite_idx, pos, rotation_deg, colour) in draws {
            let center = egui::pos2(pos.0, pos.1);
            self.draw_user_sprite_rotated(&painter, sprite_idx as usize, center, rotation_deg);
            let overlay = match colour {
                1 => Some(8usize),
                2 => Some(10),
                3 => Some(9),
                _ => None,
            };
            if let Some(overlay) = overlay {
                self.draw_user_sprite_rotated(&painter, overlay, center, rotation_deg);
            }
        }
    }
}
