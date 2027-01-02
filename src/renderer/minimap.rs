//! The minimap in the bottom left corner of the HUD (the port's
//! `PortMinimap`, reG2 `port/src/minimap.cpp` + `minimap_data.cpp`).
//!
//! The original game has no minimap; the reG2 port adds one behind
//! DISPLAY > MINIMAP (off by default there, with the skins SCANNER and
//! RADAR in `MINIMAP STYLE` - **a rebuild deviation**: the rebuild's
//! setting defaults to on, because the feature was asked for).  This
//! module follows the port's shipped behaviour (`port/docs/minimap`,
//! "In the game"):
//!
//! - **The map** is built once per level from the map and the style's
//!   tiles (`BuildMap`, `minimap_data.cpp:326`): 4 texels per block,
//!   each texel the average colour of a 16x16 cell of the block's top
//!   lid tile, turned and flipped as the face word says.  The top lid
//!   is the highest block whose lid tile exists (of the style's 992)
//!   and is not more than 60% see-through above the ground (`TopLid`,
//!   `minimap_data.cpp:248`); blocks with no lid at all show the level's
//!   most common water lid.  Roofs lighten as they rise and a cast
//!   shadow falls to the bottom right (`render_map.py`'s shading).
//! - **The view** is north up, the player (or the car) at the centre
//!   with its arrow facing as it does, 22 blocks across on foot widening
//!   as the view widens (**a rebuild adaptation** of the port's
//!   camera-height rule, 22 blocks + camera height 0..14, clamped to
//!   36: the rebuild derives the width from the actual view).
//! - **Pins** (`DrawMarkers`): the church save point, the car-shop
//!   garages, the cranes and the train stations - shown once their
//!   place is explored (cells of 4x4 blocks marked while in the view,
//!   `PortExplored`), the church always; a pin up to twice the map's
//!   size away already shows at the edge, fading.
//! - **Phones and targets** (`DrawTargets`): off a job, the HUD arrows'
//!   phones as coloured badges where their arrow shows or within twice
//!   the map's size (locked phones - too little respect for the job -
//!   faded); a job's targets as a pink blip, or a triangle when more
//!   than half a block above or below the player, held at the edge and
//!   fading beyond it.
//! - **Gangs** (`DrawTurfs`): each gang's icon (user sprite
//!   `63 + arrow colour`, as the respect meters draw it) on the map's
//!   edge toward its information phone - above the phone once it is in
//!   view - or toward the nearest part of its territory; none while the
//!   player is in its territory.  The scanner skin's lamps light in the
//!   gang's colour (the brighter half of its respect pip, user sprite
//!   `70 + arrow colour`) with the hostile lamp red while the gang
//!   hates the player.
//! - **MINIMAP ONLY**: with the minimap on, the game's arrows round the
//!   player are hidden and phones and targets live on the minimap alone.
//!
//! **A rebuild simplification**: the port's skins are generated art
//! (a police-scanner frame with glass, a round radar ring); the rebuild
//! draws its frames procedurally (a gunmetal plate with lamps, a black
//! ring with an N badge) and its pin badges as coloured diamonds.  The
//! pause menu's full MAP (M) and its waypoint are not part of this
//! feature.  The explored cells are kept in memory for the level
//! (the port saves them with the game; the rebuild's save format has no
//! room for them).

use super::shop::SHOP_OBJECT_MODEL;
use super::*;
use crate::map::{face_flip, face_rotation, GmpZone, GANG_ZONE_TYPE};
use crate::sty::StyTile;

/// The map is 256x256 blocks, 4 texels per block (`kMapBlocks`,
/// `kTexelsPerBlock`, `minimap_internal.hpp`).
pub(super) const MAP_BLOCKS: usize = 256;
const TEXELS_PER_BLOCK: usize = 4;
const MAP_TEXELS: usize = MAP_BLOCKS * TEXELS_PER_BLOCK;
/// The levels of a column the lid search walks (`kLevels` = 8).
const LEVELS: i32 = 8;
/// Tiles a style has (`kStyleTiles` = 992; 1023 marks a diagonal block's
/// three-sided lid and is no picture).
const STYLE_TILES: usize = 992;
/// A lid more transparent than this above the ground lets the one below
/// show (`sTileClear[tile] > 0.6`, `TopLid`).
const CLEAR_LIMIT: f32 = 0.6;
/// The distance from the safe area's edges, in HUD pixels (`kMargin`).
const MARGIN: f32 = 6.0;
/// Blocks across the map on foot and widened (`kMinBlocksAcross` /
/// `kMaxBlocksAcross`, `minimap.cpp`).
pub(super) const MIN_BLOCKS_ACROSS: f32 = 22.0;
pub(super) const MAX_BLOCKS_ACROSS: f32 = 36.0;
/// Pins up to this many times the map's half size away show at its edge
/// (`kPinLeadOut`).
const PIN_LEAD_OUT: f32 = 2.0;
/// A target this far above or below the player shows as a triangle
/// (`kLevelTolerance`, half a block).
const LEVEL_TOLERANCE: f32 = 0.5;
/// A gang that hates the player: its respect at most this
/// (`kHostileRespect` = -20, `DrawLamps`).
const HOSTILE_RESPECT: i32 = -20;
/// The alpha of a phone the player has too little respect for yet
/// (`kLockedAlpha`, `Hud_Arrow::CheckVisibility`'s rule).
const LOCKED_ALPHA: f32 = 0.4;
/// How many logic ticks between pin refreshes (the cranes and the
/// gangs' phones come with the level's script, after the map loads -
/// `kPinRefreshSteps` = 60).
pub(super) const PIN_REFRESH_TICKS: u32 = 60;
/// The empty map's colour (`Rgba(0.04, 0.06, 0.08)` in `DrawMap`), as
/// bytes.
const EMPTY_RGB: (u8, u8, u8) = (10, 15, 20);

/// The skins of the minimap (`kSkins` in `minimap.cpp`, the order of
/// `MINIMAP STYLE`'s names in the port's settings: SCANNER, RADAR).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MinimapSkin {
    /// Frame J, the police scanner: a 100x100 plate, the map a 74x74
    /// square in its hole, lamps in the gang's neighbourhood.
    Scanner,
    /// Frame K, a plain round radar after GTA3's: an 88x88 black ring,
    /// the map a disc of 82.
    Radar,
}

impl MinimapSkin {
    /// The skin of a `minimap_skin` setting (0 the scanner, anything
    /// else the radar - the port clamps the same way).
    pub(super) fn from_index(index: u32) -> Self {
        match index {
            0 => MinimapSkin::Scanner,
            _ => MinimapSkin::Radar,
        }
    }

    /// The frame and hole inset in HUD pixels at 1x (`Skin::mW/mH` and
    /// `mInset` in `minimap.cpp`).
    fn frame(self) -> (f32, f32) {
        match self {
            MinimapSkin::Scanner => (100.0, 100.0),
            MinimapSkin::Radar => (88.0, 88.0),
        }
    }

    fn inset(self) -> f32 {
        match self {
            MinimapSkin::Scanner => 13.0,
            MinimapSkin::Radar => 3.0,
        }
    }

    /// The map a disc in the hole (the radar).
    fn round(self) -> bool {
        matches!(self, MinimapSkin::Radar)
    }
}

/// What a pin marks (`PortMinimap::Pin`'s slot: the save, the garage,
/// the crane, the station).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PinKind {
    /// The church: the save point (the port's save badge).
    Church,
    /// A row of car-shop bays (the port's garage badge).
    Garage,
    /// A crane the level's script set up (the port's crane badge).
    Crane,
    /// A train station's platform (the port's station badge).
    Station,
}

impl PinKind {
    /// The pin's colour (the port's badges are pictograms; the rebuild
    /// draws coloured diamonds - gold for the church, orange for a
    /// garage, yellow for a crane, blue for a station).
    fn colour(self) -> egui::Color32 {
        match self {
            PinKind::Church => egui::Color32::from_rgb(232, 200, 84),
            PinKind::Garage => egui::Color32::from_rgb(243, 140, 40),
            PinKind::Crane => egui::Color32::from_rgb(240, 220, 64),
            PinKind::Station => egui::Color32::from_rgb(92, 162, 250),
        }
    }

    /// Shown whether its place is explored or not (the church always,
    /// `Found` in `minimap_data.cpp`).
    fn always_found(self) -> bool {
        matches!(self, PinKind::Church)
    }
}

/// A place the minimap marks (`PortMinimap::Pin`).
#[derive(Debug, Clone, Copy)]
pub(super) struct MinimapPin {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) kind: PinKind,
}

/// Where the player has been, for the pins (`PortExplored`): the city
/// in cells of 4x4 blocks, each marked once it has been in the
/// minimap's view.  A pin shows once its cell is marked.
#[derive(Debug, Clone)]
pub(super) struct ExploredMinimap {
    /// One bit per cell, 64x64 cells over the 256x256 blocks.
    cells: [bool; 64 * 64],
}

impl Default for ExploredMinimap {
    fn default() -> Self {
        Self {
            cells: [false; 64 * 64],
        }
    }
}

impl ExploredMinimap {
    /// The cell of a place.
    fn cell(x: f32, y: f32) -> Option<usize> {
        let cx = (x / 4.0).floor();
        let cy = (y / 4.0).floor();
        if !(0.0..64.0).contains(&cx) || !(0.0..64.0).contains(&cy) {
            return None;
        }
        Some(cy as usize * 64 + cx as usize)
    }

    /// Mark every cell the square `across` blocks wide centred on
    /// (x, y) touches (`PortExplored::Mark`).
    pub(super) fn mark(&mut self, x: f32, y: f32, across: f32) {
        let half = across / 2.0;
        let x0 = ((x - half) / 4.0).floor().max(0.0) as usize;
        let x1 = ((x + half) / 4.0).floor().min(63.0) as usize;
        let y0 = ((y - half) / 4.0).floor().max(0.0) as usize;
        let y1 = ((y + half) / 4.0).floor().min(63.0) as usize;
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                self.cells[cy * 64 + cx] = true;
            }
        }
    }

    /// Whether the place's cell has been in the view (`IsExplored`).
    pub(super) fn is_explored(&self, x: f32, y: f32) -> bool {
        Self::cell(x, y).is_some_and(|cell| self.cells[cell])
    }
}

/// Whether a pin shows (`Found`, `minimap_data.cpp`): once its place is
/// explored, the church always.
pub(super) fn pin_found(pin: &MinimapPin, explored: &ExploredMinimap) -> bool {
    pin.kind.always_found() || explored.is_explored(pin.x, pin.y)
}

/// The blocks across the map for a view this many tiles wide (the
/// port's `BlocksAcross`: 22 blocks + the camera's height 0..14,
/// clamped to 36; **a rebuild adaptation**: the width scales with the
/// actual view the camera shows, so driving fast widens it the same
/// way).
pub(super) fn blocks_across(view_width_tiles: f32) -> f32 {
    (view_width_tiles * 2.0).clamp(MIN_BLOCKS_ACROSS, MAX_BLOCKS_ACROSS)
}

/// How far past the edge a marker fades (`EdgeAlpha`, `minimap.cpp`):
/// full inside, fading to half from one to five times the map's size.
pub(super) fn edge_alpha(out: f32) -> f32 {
    if out <= 1.0 {
        1.0
    } else if out >= 5.0 {
        0.5
    } else {
        1.0 - 0.5 * (out - 1.0) / 4.0
    }
}

/// The averaged colours of one lid tile (`ReadTile`, `minimap_data.cpp:213`):
/// the share of its texels that are see-through (palette index 0) and
/// its colour in 4x4 cells of 16x16 texels (RGB 0..1, the average of
/// the opaque texels).
#[derive(Clone, Copy)]
struct TileCells {
    clear: f32,
    cells: [[[f32; 3]; TEXELS_PER_BLOCK]; TEXELS_PER_BLOCK],
}

/// The cells of a tile, worked out once (`sTileCells`/`sTileClear`).
#[allow(clippy::needless_range_loop)]
fn tile_cells(
    tiles: &[StyTile],
    cache: &mut [Option<TileCells>],
    tile: usize,
) -> Option<TileCells> {
    if let Some(cells) = cache.get(tile).copied().flatten() {
        return Some(cells);
    }
    let tile_data = tiles.get(tile)?;
    if tile_data.pixels.len() < 64 * 64 * 4 {
        return None;
    }
    let mut cells = TileCells {
        clear: 0.0,
        cells: [[[0.0; 3]; TEXELS_PER_BLOCK]; TEXELS_PER_BLOCK],
    };
    let mut clear = 0u32;
    for cy in 0..TEXELS_PER_BLOCK {
        for cx in 0..TEXELS_PER_BLOCK {
            let mut sum = [0f32; 3];
            let mut n = 0u32;
            for y in cy * 16..(cy + 1) * 16 {
                for x in cx * 16..(cx + 1) * 16 {
                    let at = (y * 64 + x) * 4;
                    if tile_data.pixels[at + 3] == 0 {
                        clear += 1;
                        continue;
                    }
                    sum[0] += tile_data.pixels[at] as f32;
                    sum[1] += tile_data.pixels[at + 1] as f32;
                    sum[2] += tile_data.pixels[at + 2] as f32;
                    n += 1;
                }
            }
            if n > 0 {
                cells.cells[cy][cx] = [
                    sum[0] / (n as f32 * 255.0),
                    sum[1] / (n as f32 * 255.0),
                    sum[2] / (n as f32 * 255.0),
                ];
            }
        }
    }
    cells.clear = clear as f32 / 4096.0;
    if let Some(slot) = cache.get_mut(tile) {
        *slot = Some(cells);
    }
    Some(cells)
}

/// The top lid of a column (`TopLid`, `minimap_data.cpp:248`): its
/// level and face word.  A mostly see-through lid above the ground lets
/// the one below show (tree tops, wires), and so does a lid without a
/// tile of the style.
fn top_lid(
    map: &GmpMap,
    tiles: &[StyTile],
    cache: &mut [Option<TileCells>],
    x: i32,
    y: i32,
) -> Option<(i32, u16)> {
    // Walk the column itself from the top: levels 7 down to 0, the
    // level an entry stands at is the column's offset plus its index.
    let column = map
        .columns
        .get(y as usize * MAP_BLOCKS + x as usize)?
        .as_ref()?;
    for (index, &block_id) in column.block_ids.iter().enumerate().rev() {
        let level = column.offset as i32 + index as i32;
        if !(0..LEVELS).contains(&level) || block_id == 0 {
            continue;
        }
        let Some(block) = map.blocks.get(block_id as usize) else {
            continue;
        };
        let tile = face_tile(block.lid) as usize;
        if tile == 0 || tile >= STYLE_TILES {
            continue;
        }
        let Some(cells) = tile_cells(tiles, cache, tile) else {
            continue;
        };
        if level > 0 && cells.clear > CLEAR_LIMIT {
            continue;
        }
        return Some((level, block.lid));
    }
    None
}

/// The map's colours (`BuildMap`, `minimap_data.cpp:326`): RGBA bytes
/// at 4 texels per block, the empty map's colour where no block stands.
pub(super) fn build_minimap_colours(
    map: &GmpMap,
    tiles: &[StyTile],
    is_water: &dyn Fn(u16) -> bool,
) -> Vec<u8> {
    let mut cache: Vec<Option<TileCells>> = vec![None; STYLE_TILES];
    let mut heights = vec![-1i32; MAP_BLOCKS * MAP_BLOCKS];
    let mut lids = vec![0u16; MAP_BLOCKS * MAP_BLOCKS];
    let mut water = vec![false; MAP_BLOCKS * MAP_BLOCKS];
    for y in 0..MAP_BLOCKS as i32 {
        for x in 0..MAP_BLOCKS as i32 {
            let index = y as usize * MAP_BLOCKS + x as usize;
            if let Some((level, lid)) = top_lid(map, tiles, &mut cache, x, y) {
                heights[index] = level;
                lids[index] = lid;
                water[index] = is_water(face_tile(lid));
            }
        }
    }
    // Blocks with no lid at all (a bonus level's unused part of the
    // grid) show as the level's most common water lid.
    let mut water_lids = vec![0u32; STYLE_TILES];
    let mut sea = 0u16;
    for index in 0..heights.len() {
        if heights[index] >= 0 && water[index] {
            let tile = face_tile(lids[index]) as usize;
            if tile < STYLE_TILES {
                water_lids[tile] += 1;
                if water_lids[tile] > water_lids[face_tile(sea) as usize] {
                    sea = lids[index];
                }
            }
        }
    }
    if sea != 0 {
        for index in 0..heights.len() {
            if heights[index] < 0 {
                heights[index] = 0;
                lids[index] = sea;
            }
        }
    }
    let height_at = |x: i32, y: i32| -> f32 {
        let cx = x.clamp(0, MAP_BLOCKS as i32 - 1) as usize;
        let cy = y.clamp(0, MAP_BLOCKS as i32 - 1) as usize;
        let h = heights[cy * MAP_BLOCKS + cx];
        if h < 0 {
            0.0
        } else {
            h as f32
        }
    };
    let mut pixels = vec![0u8; MAP_TEXELS * MAP_TEXELS * 4];
    for chunk in pixels.as_chunks_mut::<4>().0 {
        chunk[0] = EMPTY_RGB.0;
        chunk[1] = EMPTY_RGB.1;
        chunk[2] = EMPTY_RGB.2;
        chunk[3] = 255;
    }
    for y in 0..MAP_BLOCKS as i32 {
        for x in 0..MAP_BLOCKS as i32 {
            let index = y as usize * MAP_BLOCKS + x as usize;
            if heights[index] < 0 {
                continue;
            }
            let h = height_at(x, y);
            // The cast shadow to the bottom right: a higher block up
            // left throws shade here.
            let mut cast = 0.0f32;
            for k in 1..=2 {
                cast = cast.max(((height_at(x - k, y - k) - h).clamp(0.0, 3.0)) / (3.0 * k as f32));
            }
            // Brighter than the lids' own colours, dark at this size.
            let shade =
                1.25 * (0.85 + 0.045 * (h - 2.0).clamp(0.0, 6.0)) * (1.0 - 0.35 * cast.min(1.0));
            let lid = lids[index];
            let tile = face_tile(lid) as usize;
            let Some(cells) = tile_cells(tiles, &mut cache, tile) else {
                continue;
            };
            let flip = face_flip(lid);
            let turns = face_rotation(lid);
            for ty in 0..TEXELS_PER_BLOCK {
                for tx in 0..TEXELS_PER_BLOCK {
                    // The tile's cell shown here: undo the turns, then
                    // the flip.
                    let (mut cx, mut cy) = (tx as i32, ty as i32);
                    for _ in 0..turns {
                        let ox = cx;
                        cx = cy;
                        cy = TEXELS_PER_BLOCK as i32 - 1 - ox;
                    }
                    if flip {
                        cx = TEXELS_PER_BLOCK as i32 - 1 - cx;
                    }
                    let c = cells.cells[cy as usize][cx as usize];
                    let at = ((y as usize * TEXELS_PER_BLOCK + ty) * MAP_TEXELS
                        + x as usize * TEXELS_PER_BLOCK
                        + tx)
                        * 4;
                    pixels[at] = (c[0] * shade * 255.0).clamp(0.0, 255.0) as u8;
                    pixels[at + 1] = (c[1] * shade * 255.0).clamp(0.0, 255.0) as u8;
                    pixels[at + 2] = (c[2] * shade * 255.0).clamp(0.0, 255.0) as u8;
                    pixels[at + 3] = 255;
                }
            }
        }
    }
    pixels
}

/// Where the minimap is on screen and what it shows
/// (`PortMinimap::View`).
struct MinimapView {
    /// The HUD scale (screen pixels per HUD pixel).
    ui: f32,
    /// The map's hole on screen.
    hole: egui::Rect,
    /// The hole's middle on screen.
    centre: egui::Pos2,
    /// The player there in the world (blocks).
    player_x: f32,
    player_y: f32,
    /// Screen pixels per block.
    ppb: f32,
    round: bool,
    alpha: f32,
}

impl MinimapView {
    /// A world place on screen (`ToScreen`, `minimap.cpp`): held inside
    /// the map less `inset` pixels, `None` when further than `max_out`
    /// times the map's half size.  The returned factor is how many half
    /// sizes away it is (1 at the edge).
    fn to_screen(&self, wx: f32, wy: f32, inset: f32, max_out: f32) -> Option<(egui::Pos2, f32)> {
        let half_w = (self.hole.width() / 2.0 - inset).max(0.001);
        let half_h = (self.hole.height() / 2.0 - inset).max(0.001);
        let dx = (wx - self.player_x) * self.ppb;
        let dy = (wy - self.player_y) * self.ppb;
        let out = if self.round {
            ((dx / half_w).powi(2) + (dy / half_h).powi(2)).sqrt()
        } else {
            (dx.abs() / half_w).max(dy.abs() / half_h)
        };
        if out > max_out {
            return None;
        }
        let k = if out > 1.0 { 1.0 / out } else { 1.0 };
        Some((
            egui::pos2(self.centre.x + dx * k, self.centre.y + dy * k),
            out,
        ))
    }

    /// The map's UV of a screen point (`DrawMap`'s `u`/`w`).
    fn uv(&self, sx: f32, sy: f32) -> (f32, f32) {
        (
            (self.player_x + (sx - self.centre.x) / self.ppb) / MAP_BLOCKS as f32,
            (self.player_y + (sy - self.centre.y) / self.ppb) / MAP_BLOCKS as f32,
        )
    }
}

/// Add a pin, unless one of its kind stands within `apart` blocks
/// (`AddPin`, `minimap_data.cpp`).
fn add_pin(pins: &mut Vec<MinimapPin>, x: f32, y: f32, kind: PinKind, apart: f32) {
    if pins
        .iter()
        .any(|pin| pin.kind == kind && (pin.x - x).abs() < apart && (pin.y - y).abs() < apart)
    {
        return;
    }
    pins.push(MinimapPin { x, y, kind });
}

impl MapRenderer {
    /// A level has loaded: build the minimap's map from the level and
    /// its style, take its gangs' territories and start the explored
    /// cells empty (`PortMinimap::Reset` after the level boots).  The
    /// pins are refreshed on the tick (`refresh_minimap_pins`), because
    /// the cranes and the gangs' phones come with the level's script.
    pub fn set_minimap_map(&mut self, map: &GmpMap) {
        let colours = build_minimap_colours(map, &self.tiles, &|tile| {
            self.sty_file.tile_groups.is_water(tile)
        });
        self.minimap_image = Some(egui::ColorImage::from_rgba_unmultiplied(
            [MAP_TEXELS, MAP_TEXELS],
            &colours,
        ));
        self.minimap_texture = None;
        self.minimap_gang_colours.clear();
        self.minimap_explored = ExploredMinimap::default();
        // The gangs' territories, from the map's gang zones
        // (`FindTurfs`): a zone of the type `Gang_14` names its gang;
        // as the respect meters, a gang without a respect change or an
        // arrow colour is no gang of the player's.
        let mut turfs: Vec<(String, [f32; 4])> = Vec::new();
        for zone in &map.zones {
            if zone.zone_type != GANG_ZONE_TYPE {
                continue;
            }
            let Some(gang) = self.gangs.by_name(&zone.name) else {
                continue;
            };
            if gang.kill_respect == 0 || gang.arrow_colour == 0 {
                continue;
            }
            turfs.push((
                zone.name.clone(),
                [
                    zone.x as f32,
                    zone.y as f32,
                    (zone.x + zone.w) as f32,
                    (zone.y + zone.h) as f32,
                ],
            ));
        }
        self.minimap_turfs = turfs;
        self.refresh_minimap_pins();
    }

    /// The minimap's settings, synced by the game layer every frame
    /// (DISPLAY > MINIMAP, MINIMAP ONLY, MINIMAP STYLE).
    pub fn set_minimap_settings(&mut self, enabled: bool, only: bool, skin: u32) {
        self.minimap_enabled = enabled;
        self.minimap_only = only;
        self.minimap_skin = MinimapSkin::from_index(skin);
    }

    /// Whether the minimap hides the game's arrows this frame
    /// (`HidesArrows`: MINIMAP ONLY with the minimap drawn).
    pub(super) fn minimap_hides_arrows(&self) -> bool {
        self.minimap_enabled && self.minimap_only && self.minimap_image.is_some()
    }

    /// Look for the pins again (`Step` every 60 logic steps): the
    /// church, the garages, the cranes and the train stations.
    pub(super) fn refresh_minimap_pins(&mut self) {
        let mut pins: Vec<MinimapPin> = Vec::new();
        // The church save points (`FindChurches`).
        if let Some(vm) = self.script_manager.as_ref() {
            for (x, y) in vm.church_positions() {
                pins.push(MinimapPin {
                    x,
                    y,
                    kind: PinKind::Church,
                });
            }
        }
        // The garages: the car-shop bays in a row, one pin for the row
        // (`FindGarages`: dedupe within 12 blocks).
        for object in &self.script_objects {
            if object.model == SHOP_OBJECT_MODEL {
                add_pin(&mut pins, object.x, object.y, PinKind::Garage, 12.0);
            }
        }
        // The cranes the level's script set up, at their rotors
        // (`FindCranes`, dedupe within 4 blocks).
        for crane in &self.cranes {
            add_pin(&mut pins, crane.x, crane.y, PinKind::Crane, 4.0);
        }
        // The train stations: their platforms' zones, grouped within
        // 8 blocks (`FindStations`).
        for station in self.transport.train_stations() {
            let platform: &GmpZone = &station.platform;
            add_pin(
                &mut pins,
                platform.x as f32 + platform.w as f32 / 2.0,
                platform.y as f32 + platform.h as f32 / 2.0,
                PinKind::Station,
                8.0,
            );
        }
        self.minimap_pins = pins;
    }

    /// Mark the cells round the player that fit in the minimap's view
    /// as explored (`PortMinimap::Update`, every logic step, shown or
    /// not).
    pub(super) fn mark_minimap_explored(&mut self) {
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (left, _, right, _) = self.view_bounds(player.z);
        let across = blocks_across(right - left);
        self.minimap_explored.mark(player.x, player.y, across);
    }

    /// The colour of a gang's respect pip (`GangColour`,
    /// `minimap_data.cpp`): user sprite `70 + arrow colour`, the
    /// brighter half of its texels at a value of at least 0.85.  Read
    /// from the player's style once per level.
    fn minimap_gang_colour(&mut self, arrow_colour: u8) -> Option<egui::Color32> {
        if let Some(colour) = self.minimap_gang_colours.get(&arrow_colour) {
            return *colour;
        }
        let colour = self.read_gang_pip_colour(arrow_colour);
        self.minimap_gang_colours.insert(arrow_colour, colour);
        colour
    }

    fn read_gang_pip_colour(&self, arrow_colour: u8) -> Option<egui::Color32> {
        let bases = self.sty_file.sprite_graphic_bases()?;
        let sprite = self.sty_file.parse_sprite(
            &self.pal_data,
            bases[4] as usize + 70 + arrow_colour as usize,
            crate::sty::SpritePalette::Own,
        )?;
        let mut texels: Vec<(u32, (f32, f32, f32))> = Vec::new();
        for texel in sprite.pixels.as_chunks::<4>().0 {
            if texel[3] == 0 {
                continue;
            }
            let brightness = texel[0] as u32 + texel[1] as u32 + texel[2] as u32;
            texels.push((
                brightness,
                (
                    texel[0] as f32 / 255.0,
                    texel[1] as f32 / 255.0,
                    texel[2] as f32 / 255.0,
                ),
            ));
        }
        if texels.is_empty() {
            return None;
        }
        let mut sorted: Vec<u32> = texels.iter().map(|texel| texel.0).collect();
        sorted.sort_unstable();
        let median = sorted[sorted.len() / 2];
        let mut sum = [0f32; 3];
        let mut count = 0u32;
        for (brightness, rgb) in &texels {
            if *brightness >= median {
                sum[0] += rgb.0;
                sum[1] += rgb.1;
                sum[2] += rgb.2;
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let mut rgb = [
            sum[0] / count as f32,
            sum[1] / count as f32,
            sum[2] / count as f32,
        ];
        let high = rgb.iter().copied().fold(0.0f32, f32::max);
        if high > 0.0 {
            let value = high.max(0.85);
            for channel in &mut rgb {
                *channel *= value / high;
            }
        }
        Some(egui::Color32::from_rgba_unmultiplied(
            (rgb[0] * 255.0).clamp(0.0, 255.0) as u8,
            (rgb[1] * 255.0).clamp(0.0, 255.0) as u8,
            (rgb[2] * 255.0).clamp(0.0, 255.0) as u8,
            255,
        ))
    }

    /// The rect the minimap covers when it draws (`PortMinimap::Draw`): the
    /// frame at the bottom left of the screen, the port's margin of 6 inside
    /// the screen edge.
    ///
    /// `None` when the minimap is off, or when nothing would draw yet (no
    /// player, or the map texture has not arrived).
    pub(super) fn minimap_frame_rect(&self) -> Option<egui::Rect> {
        if !self.minimap_enabled {
            return None;
        }
        if self.minimap_texture.is_none() && self.minimap_image.is_none() {
            return None;
        }
        self.player.as_ref()?;
        let screen = self.screen_rect();
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return None;
        }
        let scale = screen.width() / 640.0;
        let (frame_w, frame_h) = self.minimap_skin.frame();
        Some(egui::Rect::from_min_size(
            egui::pos2(
                screen.left() + MARGIN * scale,
                screen.bottom() - MARGIN * scale - frame_h * scale,
            ),
            egui::vec2(frame_w * scale, frame_h * scale),
        ))
    }

    /// Draw the minimap at the bottom left of the screen with the HUD
    /// (`PortMinimap::Draw`): the map, the pins, the phones and the
    /// job's targets, the player arrow, the frame and the gang lamps
    /// and icons.  Faded while a brief shows over its corner (the port
    /// fades it to 30% there).
    pub(super) fn draw_minimap(&mut self, ui: &mut egui::Ui) {
        if !self.minimap_enabled {
            return;
        }
        let screen = self.screen_rect();
        if screen.width() < 1.0 || screen.height() < 1.0 {
            return;
        }
        let Some(player) = self.player.as_ref() else {
            return;
        };
        let (player_x, player_y, player_z, heading) = (
            player.x,
            player.y,
            player.z,
            match player.car_index() {
                Some(car_index) => self
                    .parked_cars
                    .get(car_index)
                    .map(|car| car.rotation)
                    .unwrap_or(player.angle),
                None => player.angle,
            },
        );
        // Upload the map texture once.
        if self.minimap_texture.is_none() {
            let Some(image) = self.minimap_image.take() else {
                return;
            };
            self.minimap_texture = Some(ui.ctx().load_texture(
                "minimap",
                image,
                egui::TextureOptions::NEAREST,
            ));
        }
        let Some(texture) = self.minimap_texture.as_ref().map(|texture| texture.id()) else {
            return;
        };
        let skin = self.minimap_skin;
        let scale = screen.width() / 640.0;
        let (frame_w, frame_h) = skin.frame();
        let frame_w = frame_w * scale;
        let frame_h = frame_h * scale;
        let margin = MARGIN * scale;
        let frame_left = screen.left() + margin;
        let frame_top = screen.bottom() - margin - frame_h;
        let inset = skin.inset() * scale;
        let hole = egui::Rect::from_min_size(
            egui::pos2(frame_left + inset, frame_top + inset),
            egui::vec2(frame_w - 2.0 * inset, frame_h - 2.0 * inset),
        );
        let (view_left, _, view_right, _) = self.view_bounds(player_z);
        let across = blocks_across(view_right - view_left);
        // A brief's face and text reach this corner: faded while one
        // shows (the port's 30%).
        let alpha = if self.brief_timer > 0 { 0.3 } else { 1.0 };
        let view = MinimapView {
            ui: scale,
            hole,
            centre: hole.center(),
            player_x,
            player_y,
            ppb: hole.width() / across,
            round: skin.round(),
            alpha,
        };
        let frame_rect = egui::Rect::from_min_size(
            egui::pos2(frame_left, frame_top),
            egui::vec2(frame_w, frame_h),
        );
        let painter = ui.painter_at(screen);
        match skin {
            MinimapSkin::Scanner => {
                // The gunmetal plate under the map.
                painter.rect_filled(
                    frame_rect,
                    egui::CornerRadius::same((4.0 * scale) as u8),
                    egui::Color32::from_rgba_unmultiplied(34, 38, 44, (255.0 * alpha) as u8),
                );
            }
            MinimapSkin::Radar => {
                // The black disc under the map.
                painter.circle_filled(
                    view.centre,
                    hole.width() / 2.0 + 0.5 * scale,
                    egui::Color32::from_rgba_unmultiplied(12, 12, 14, (255.0 * alpha) as u8),
                );
            }
        }
        // The map, clipped to its hole (and, for the disc, to the map's
        // own edge - the fan's rim past the edge takes the empty
        // colour).
        let clipped = painter.with_clip_rect(hole);
        Self::draw_minimap_map(&clipped, &view, texture);
        self.draw_minimap_markers(&clipped, &view, player_z);
        // The player's arrow at the centre (`DrawPlayer`: a heading of
        // 0 faces south, down the map).
        draw_player_arrow(&clipped, &view, heading);
        match skin {
            MinimapSkin::Scanner => {
                // The plate's border and the gang lamps.
                painter.rect_stroke(
                    hole.expand(1.5 * scale),
                    egui::CornerRadius::same((2.0 * scale) as u8),
                    egui::Stroke::new(
                        1.5 * scale,
                        egui::Color32::from_rgba_unmultiplied(151, 143, 117, (255.0 * alpha) as u8),
                    ),
                    egui::StrokeKind::Inside,
                );
                self.draw_minimap_lamps(&painter, &view, frame_left, frame_top, player_x, player_y);
            }
            MinimapSkin::Radar => {
                // The plain black ring and its N badge.
                painter.circle_stroke(
                    view.centre,
                    hole.width() / 2.0 + 1.5 * scale,
                    egui::Stroke::new(
                        3.0 * scale,
                        egui::Color32::from_rgba_unmultiplied(0, 0, 0, (255.0 * alpha) as u8),
                    ),
                );
                let badge = egui::pos2(view.centre.x, hole.top() + 3.0 * scale);
                painter.circle_filled(
                    badge,
                    5.5 * scale,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, (255.0 * alpha) as u8),
                );
                let style = self.hud_style(9.0 * scale, egui::Color32::WHITE);
                self.hud_font
                    .draw_text(&painter, badge, egui::Align2::CENTER_CENTER, "N", &style);
            }
        }
        // Each gang's icon on the frame toward its phone or territory
        // (`DrawTurfs`), over the frame like in the port.
        self.draw_minimap_turfs(&painter, &view);
    }

    /// The map itself (`DrawMap`): the empty colour where the view runs
    /// past the city's edge, the map clipped to its own edge.
    fn draw_minimap_map(painter: &egui::Painter, view: &MinimapView, texture: egui::TextureId) {
        let empty = egui::Color32::from_rgba_unmultiplied(
            EMPTY_RGB.0,
            EMPTY_RGB.1,
            EMPTY_RGB.2,
            (255.0 * view.alpha) as u8,
        );
        let white = egui::Color32::from_white_alpha((255.0 * view.alpha) as u8);
        // The map's edge on screen, held inside the hole.
        let left = hole_left(view).max(view.hole.left());
        let top = hole_top(view).max(view.hole.top());
        let right = hole_right(view).min(view.hole.right());
        let bottom = hole_bottom(view).min(view.hole.bottom());
        if view.round {
            // A fan round the disc, a little past the hole to slide
            // under the frame's ring.
            let sides = 48;
            let radius = view.hole.width() / 2.0 + 0.5 * view.ui;
            let fan = |textured: bool| {
                let mut mesh = egui::Mesh::with_texture(texture);
                let uv_colour = |pos: egui::Pos2| {
                    let (u, v) = view.uv(pos.x, pos.y);
                    egui::epaint::Vertex {
                        pos,
                        uv: egui::pos2(u, v),
                        color: if textured { white } else { empty },
                    }
                };
                mesh.vertices.push(uv_colour(view.centre));
                for i in 0..=sides {
                    let angle = 2.0 * std::f32::consts::PI * i as f32 / sides as f32;
                    mesh.vertices.push(uv_colour(
                        view.centre + egui::vec2(radius * angle.cos(), radius * angle.sin()),
                    ));
                }
                for i in 1..=sides {
                    mesh.add_triangle(0, i, i + 1);
                }
                mesh
            };
            painter.add(egui::Shape::mesh(fan(false)));
            if right > left && bottom > top {
                let map_clip = painter.with_clip_rect(egui::Rect::from_min_max(
                    egui::pos2(left, top),
                    egui::pos2(right, bottom),
                ));
                map_clip.add(egui::Shape::mesh(fan(true)));
            }
        } else {
            painter.rect_filled(view.hole, egui::CornerRadius::ZERO, empty);
            if right > left && bottom > top {
                let (u0, v0) = view.uv(left, top);
                let (u1, v1) = view.uv(right, bottom);
                painter.image(
                    texture,
                    egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom)),
                    egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
                    white,
                );
            }
        }
    }

    /// The pins, the phones and the job's targets (`DrawMarkers` +
    /// `DrawTargets`), clipped to the hole.
    fn draw_minimap_markers(&self, painter: &egui::Painter, view: &MinimapView, player_z: f32) {
        let inset = 4.0 * view.ui;
        // The pins.
        for pin in &self.minimap_pins {
            if !pin_found(pin, &self.minimap_explored) {
                continue;
            }
            let Some((pos, out)) = view.to_screen(pin.x, pin.y, inset, PIN_LEAD_OUT) else {
                continue;
            };
            let alpha = edge_alpha(out) * view.alpha;
            draw_pin(painter, pos, pin.kind.colour(), alpha, view.ui);
        }
        // The HUD arrows' targets.
        let on_mission = self
            .script_manager
            .as_ref()
            .is_some_and(|vm| vm.is_on_mission());
        for arrow in &self.hud_arrows {
            if !arrow.in_use {
                continue;
            }
            let traces = [&arrow.primary, &arrow.secondary];
            for trace in traces {
                if !trace.has_target() {
                    continue;
                }
                let (wx, wy, wz) = trace.aim;
                if let Some(gang_idx) = arrow.gang {
                    // A phone (`DrawTargets`' gang branch): off a job,
                    // where its arrow shows or within twice the map's
                    // size.
                    if on_mission {
                        continue;
                    }
                    let Some((pos, out)) = view.to_screen(wx, wy, 3.0 * view.ui, PIN_LEAD_OUT)
                    else {
                        continue;
                    };
                    if out > 1.0 && !arrow.visible {
                        continue;
                    }
                    let job = (1..=3).contains(&arrow.colour);
                    let locked = !job
                        || self
                            .gangs
                            .all()
                            .get(gang_idx)
                            .is_some_and(|gang| gang.respect as i32 >= arrow.min_respect);
                    let alpha =
                        edge_alpha(out) * view.alpha * if locked { 1.0 } else { LOCKED_ALPHA };
                    draw_phone(painter, pos, arrow.colour, alpha, view.ui);
                } else {
                    // A job's target, at the edge when far.
                    let Some((pos, out)) = view.to_screen(wx, wy, 3.0 * view.ui, f32::INFINITY)
                    else {
                        continue;
                    };
                    let alpha = edge_alpha(out) * view.alpha;
                    let dz = wz - player_z;
                    if dz.abs() <= LEVEL_TOLERANCE {
                        // The pink blip (`TargetColour`).
                        painter.circle_filled(
                            pos,
                            3.0 * view.ui,
                            egui::Color32::from_rgba_unmultiplied(
                                255,
                                89,
                                204,
                                (255.0 * alpha) as u8,
                            ),
                        );
                    } else {
                        draw_triangle(
                            painter,
                            pos,
                            3.5 * view.ui,
                            dz > 0.0,
                            alpha,
                            egui::Color32::from_rgb(255, 89, 204),
                        );
                    }
                }
            }
        }
    }

    /// The scanner skin's lamps (`DrawLamps`): lit in the colour of the
    /// gang whose territory the player stands in, the hostile lamp red
    /// below respect -20, green otherwise.
    fn draw_minimap_lamps(
        &mut self,
        painter: &egui::Painter,
        view: &MinimapView,
        frame_left: f32,
        frame_top: f32,
        player_x: f32,
        player_y: f32,
    ) {
        // The gang of the territory under the player.
        let mut current: Option<&str> = None;
        for (name, rect) in &self.minimap_turfs {
            if player_x >= rect[0]
                && player_x < rect[2]
                && player_y >= rect[1]
                && player_y < rect[3]
            {
                current = Some(name.as_str());
                break;
            }
        }
        let Some(name) = current else {
            return;
        };
        let (colour, respect) = match self.gangs.by_name(name) {
            Some(gang) => (gang.arrow_colour, gang.respect as i32),
            None => return,
        };
        let Some(rgb) = self.minimap_gang_colour(colour) else {
            return;
        };
        let hostile = respect <= HOSTILE_RESPECT;
        let lamp = |painter: &egui::Painter, at: (f32, f32), colour: egui::Color32| {
            painter.circle_filled(
                egui::pos2(frame_left + at.0 * view.ui, frame_top + at.1 * view.ui),
                3.0 * view.ui,
                colour,
            );
        };
        let faded = |colour: egui::Color32| {
            egui::Color32::from_rgba_unmultiplied(
                colour.r(),
                colour.g(),
                colour.b(),
                (255.0 * view.alpha) as u8,
            )
        };
        lamp(painter, (44.0, 6.0), faded(rgb));
        lamp(
            painter,
            (93.0, 8.0),
            faded(if hostile {
                egui::Color32::from_rgb(255, 51, 31)
            } else {
                egui::Color32::from_rgb(77, 255, 64)
            }),
        );
    }

    /// Each gang's icon toward its information phone or territory
    /// (`DrawTurfs`), above the phone once it is in view, held at the
    /// map's edge, none while the player stands in its territory.
    fn draw_minimap_turfs(&mut self, painter: &egui::Painter, view: &MinimapView) {
        let inset = (4.0 + 1.5) * view.ui;
        let step = 9.0 * view.ui;
        let mut placed: Vec<egui::Pos2> = Vec::new();
        // The gangs of the territories, each once, in their order.
        let mut names: Vec<String> = Vec::new();
        for (name, _) in &self.minimap_turfs {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        for name in names {
            // The nearest point of all its zones.
            let (mut best_x, mut best_y, mut best) = (0.0f32, 0.0f32, f32::INFINITY);
            for (turf_name, rect) in &self.minimap_turfs {
                if turf_name.as_str() != name.as_str() {
                    continue;
                }
                let nx = view.player_x.clamp(rect[0], rect[2]);
                let ny = view.player_y.clamp(rect[1], rect[3]);
                let d = (nx - view.player_x).powi(2) + (ny - view.player_y).powi(2);
                if d < best {
                    best = d;
                    best_x = nx;
                    best_y = ny;
                }
            }
            if best < 0.01 {
                continue; // the player is in its territory
            }
            let gang = match self.gangs.by_name(&name) {
                Some(gang) => gang.clone(),
                None => continue,
            };
            let icon = 63 + gang.arrow_colour as usize;
            let phone_at = gang.info_phone.0 != 0.0 || gang.info_phone.1 != 0.0;
            if phone_at {
                if let Some((pos, _)) =
                    view.to_screen(gang.info_phone.0, gang.info_phone.1, 0.0, 0.85)
                {
                    // The phone in view: the icon just above it.
                    self.draw_user_sprite(painter, icon, pos.x, pos.y - 9.0 * view.ui);
                    placed.push(pos);
                    continue;
                }
            }
            let (target_x, target_y) = if phone_at {
                (gang.info_phone.0, gang.info_phone.1)
            } else {
                (best_x, best_y)
            };
            let turn = step / ((view.hole.width() / 2.0 - inset).max(1.0));
            let mut angle = (target_y - view.player_y).atan2(target_x - view.player_x);
            let mut pos = view.centre;
            for tries in 0..=4 {
                for _ in 0..1 {
                    // A point far out that way, held at the edge.
                    if let Some((held, _)) = view.to_screen(
                        view.player_x + 1e4 * angle.cos(),
                        view.player_y + 1e4 * angle.sin(),
                        inset,
                        f32::INFINITY,
                    ) {
                        pos = held;
                    }
                }
                let hit = placed
                    .iter()
                    .find(|p| (p.x - pos.x).abs() < step && (p.y - pos.y).abs() < step);
                match (hit, tries) {
                    (None, _) | (_, 4) => break,
                    (Some(hit_pos), _) => {
                        let away = (angle
                            - (hit_pos.y - view.centre.y).atan2(hit_pos.x - view.centre.x)
                            + std::f32::consts::PI)
                            .rem_euclid(2.0 * std::f32::consts::PI)
                            - std::f32::consts::PI;
                        angle += if away < 0.0 { -turn } else { turn };
                    }
                }
            }
            placed.push(pos);
            self.draw_user_sprite(painter, icon, pos.x, pos.y);
        }
    }
}

/// The screen X of the map's west edge (`DrawMap`'s clamping).
fn hole_left(view: &MinimapView) -> f32 {
    view.centre.x - view.player_x * view.ppb
}
fn hole_right(view: &MinimapView) -> f32 {
    view.centre.x + (MAP_BLOCKS as f32 - view.player_x) * view.ppb
}
fn hole_top(view: &MinimapView) -> f32 {
    view.centre.y - view.player_y * view.ppb
}
fn hole_bottom(view: &MinimapView) -> f32 {
    view.centre.y + (MAP_BLOCKS as f32 - view.player_y) * view.ppb
}

/// A pin's diamond badge (the port's pictogram badges, drawn plainly).
fn draw_pin(painter: &egui::Painter, pos: egui::Pos2, colour: egui::Color32, alpha: f32, ui: f32) {
    let diamond = |scale: f32, colour: egui::Color32| {
        let s = 4.5 * ui * scale;
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(pos.x, pos.y - s),
                egui::pos2(pos.x + s * 0.72, pos.y),
                egui::pos2(pos.x, pos.y + s),
                egui::pos2(pos.x - s * 0.72, pos.y),
            ],
            colour,
            egui::Stroke::NONE,
        ));
    };
    let a = (255.0 * alpha) as u8;
    diamond(1.35, egui::Color32::from_rgba_unmultiplied(10, 10, 12, a));
    diamond(
        1.0,
        egui::Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), a),
    );
}

/// A phone's badge (`DrawPhone`): the arrow's colour - 1 yellow, 2 red,
/// 3 green, else a gang's blue information phone - as a filled disc.
fn draw_phone(painter: &egui::Painter, pos: egui::Pos2, colour: i32, alpha: f32, ui: f32) {
    let rgb = match colour {
        1 => (250, 210, 60),
        2 => (235, 60, 50),
        3 => (70, 200, 90),
        _ => (70, 140, 250),
    };
    let a = (255.0 * alpha) as u8;
    painter.circle_filled(
        pos,
        4.2 * ui,
        egui::Color32::from_rgba_unmultiplied(10, 10, 12, a),
    );
    painter.circle_filled(
        pos,
        3.2 * ui,
        egui::Color32::from_rgba_unmultiplied(rgb.0, rgb.1, rgb.2, a),
    );
}

/// A job target's triangle (`DrawTriangle`): pointing up when the
/// target is above the player, down when below - a black shadow
/// triangle under the pink one.
fn draw_triangle(
    painter: &egui::Painter,
    pos: egui::Pos2,
    size: f32,
    up: bool,
    alpha: f32,
    colour: egui::Color32,
) {
    let dir = if up { -1.0 } else { 1.0 };
    let triangle = |scale: f32, colour: egui::Color32| {
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(pos.x - size * scale, pos.y - dir * size * 0.6 * scale),
                egui::pos2(pos.x + size * scale, pos.y - dir * size * 0.6 * scale),
                egui::pos2(pos.x, pos.y + dir * size * 0.8 * scale),
            ],
            colour,
            egui::Stroke::NONE,
        ));
    };
    let a = (255.0 * alpha) as u8;
    triangle(1.4, egui::Color32::from_rgba_unmultiplied(0, 0, 0, a));
    triangle(
        1.0,
        egui::Color32::from_rgba_unmultiplied(colour.r(), colour.g(), colour.b(), a),
    );
}
/// The player's arrow at the centre (`DrawPlayer`, `minimap.cpp`): a
/// heading of 0 faces south (+y, down the north-up map), 90 east -
/// the ped moves by the sine and cosine of its angle, and the map's
/// screen Y follows the world's.  A white triangle with a dark rim
/// (the port's arrow picture, drawn plainly).
fn draw_player_arrow(painter: &egui::Painter, view: &MinimapView, heading: f32) {
    let (sin, cos) = heading.to_radians().sin_cos();
    let dir = egui::vec2(sin, cos);
    let perp = egui::vec2(cos, -sin);
    let triangle = |tip: f32, base: f32, half: f32, colour: egui::Color32| {
        painter.add(egui::Shape::convex_polygon(
            vec![
                view.centre + dir * tip * view.ui,
                view.centre - dir * base * view.ui + perp * half * view.ui,
                view.centre - dir * base * view.ui - perp * half * view.ui,
            ],
            colour,
            egui::Stroke::NONE,
        ));
    };
    let a = (255.0 * view.alpha) as u8;
    triangle(
        6.2,
        4.6,
        3.9,
        egui::Color32::from_rgba_unmultiplied(10, 10, 12, a),
    );
    triangle(
        5.4,
        3.8,
        3.1,
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, a),
    );
}
